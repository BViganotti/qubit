//! Reproducible, dependency-free micro-benchmarks for Qubit.
//!
//! The harness times real work with `std::time::Instant` and prints machine
//! readable results. It is not a wall-clock claim about other machines; the
//! checked-in benchmark notes record one run.
//!
//! Usage: `cargo run --release -p qubit-bench [-- --quick]`

use qubit_core::{
    Circuit, Complex, Gate, GateKind, Rng, SimulationOptions, StateVector, run_shots, simulate,
};
use qubit_noise::{Channel, ChannelKind, NoiseEvent, NoiseSchedule, simulate_noisy};
use qubit_opt::optimize;
use qubit_qasm::{parse, write};
use qubit_studio::json;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let quick = std::env::args().any(|argument| argument == "--quick");
    let scale = if quick { 0.1 } else { 1.0 };
    println!(
        "qubit-bench arch={} os={} quick={quick}",
        std::env::consts::ARCH,
        std::env::consts::OS
    );

    bench("complex_mul", scaled(2_000_000, scale), |_| {
        let mut z = Complex::new(0.7, -0.2);
        for i in 0..100 {
            z = z * Complex::new(0.9, 0.01) + Complex::new(i as f64, 0.0);
        }
        black_box(z.re as usize)
    });

    for qubits in [10usize, 14, 18] {
        let mut state = StateVector::new(qubits).unwrap();
        let gate = Gate::one(GateKind::H, 0).unwrap();
        let iterations = scaled(if qubits >= 18 { 20 } else { 100 }, scale);
        bench(&format!("apply_h_{qubits}q"), iterations, |_| {
            gate.apply(&mut state).unwrap();
            black_box(state.amplitude(0).unwrap().re as usize)
        });
    }

    let mut circuit = Circuit::new(10, 0).unwrap();
    for index in 0..100 {
        let qubit = index % 10;
        if index % 3 == 0 {
            circuit.add_gate(GateKind::H, vec![qubit], vec![]).unwrap();
        } else if index % 3 == 1 {
            circuit
                .add_gate(GateKind::Rx, vec![qubit], vec![0.1])
                .unwrap();
        } else if qubit + 1 < 10 {
            circuit
                .add_gate(GateKind::Cx, vec![qubit, qubit + 1], vec![])
                .unwrap();
        }
    }
    bench("simulate_10q_100ops", scaled(20, scale), |_| {
        let result = simulate(&circuit, &SimulationOptions::default()).unwrap();
        black_box(result.final_state.probability(0).unwrap() as usize)
    });

    let mut bell = Circuit::new(2, 2).unwrap();
    bell.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    bell.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    bell.add_measure(0, 0).unwrap();
    bell.add_measure(1, 1).unwrap();
    bench("run_1024_bell_shots", scaled(3, scale), |_| {
        let result = run_shots(&bell, 1024, 7).unwrap();
        black_box(result.histogram.total() as usize)
    });

    let qasm = write(&circuit);
    bench("qasm_parse_10q_100ops", scaled(200, scale), |_| {
        let parsed = parse(&qasm).unwrap();
        black_box(parsed.len())
    });
    bench("qasm_write_10q_100ops", scaled(500, scale), |_| {
        black_box(write(&circuit).len())
    });

    let mut noisy_circuit = Circuit::new(10, 0).unwrap();
    for qubit in 0..10 {
        noisy_circuit.add_gate(GateKind::H, vec![qubit], vec![]).unwrap();
        if qubit + 1 < 10 {
            noisy_circuit
                .add_gate(GateKind::Cx, vec![qubit, qubit + 1], vec![])
                .unwrap();
        }
    }
    let mut schedule = NoiseSchedule::new();
    schedule
        .add(NoiseEvent {
            after_op: 0,
            qubit: 0,
            channel: Channel::new(ChannelKind::Depolarizing, 0.02).unwrap(),
        })
        .unwrap();
    bench("noisy_trajectory_10q", scaled(100, scale), |_| {
        let result = simulate_noisy(&noisy_circuit, &schedule, &SimulationOptions::default()).unwrap();
        black_box(result.noise.len())
    });

    let mut opt_circuit = Circuit::new(6, 0).unwrap();
    let mut rng = Rng::new(1);
    for _ in 0..200 {
        let kind = [
            GateKind::H,
            GateKind::X,
            GateKind::Y,
            GateKind::Z,
            GateKind::Rx,
            GateKind::Ry,
            GateKind::Rz,
            GateKind::Cx,
            GateKind::Cz,
        ][rng.next_below(9) as usize];
        let mut targets = Vec::new();
        let mut available: Vec<usize> = (0..6).collect();
        for _ in 0..kind.arity() {
            let position = rng.next_below(available.len() as u64) as usize;
            targets.push(available.remove(position));
        }
        let params = (0..kind.param_count())
            .map(|_| rng.next_f64() * 0.5)
            .collect();
        opt_circuit.add_gate(kind, targets, params).unwrap();
    }
    bench("optimize_6q_200ops", scaled(100, scale), |_| {
        let report = optimize(&opt_circuit).unwrap();
        black_box(report.stats.optimized_ops)
    });

    let json_source = r#"{"qasm":"OPENQASM 2.0; qreg q[3]; h q[0]; cx q[0],q[1];","shots":1024,"seed":7,"noise":[{"channel":"bit_flip","probability":0.02}],"trace":true}"#;
    bench("json_parse_request", scaled(20_000, scale), |_| {
        black_box(json::parse(json_source).unwrap().as_object().unwrap().len())
    });

    let sample = StateVector::new(8).unwrap();
    let mut rng = Rng::new(3);
    bench("sample_basis_8q", scaled(200_000, scale), |_| {
        black_box(sample.sample_basis(&mut rng).unwrap())
    });
}

fn scaled(base: u64, scale: f64) -> u64 {
    ((base as f64 * scale).round() as u64).max(1)
}

fn bench(name: &str, iterations: u64, mut operation: impl FnMut(u64) -> usize) {
    // Warm up once so first-allocation noise is not attributed to the sample.
    black_box(operation(0));
    let start = Instant::now();
    let mut checksum = 0usize;
    for index in 0..iterations {
        checksum = checksum.wrapping_add(operation(index));
    }
    black_box(checksum);
    let elapsed = start.elapsed();
    let nanos = elapsed.as_nanos() as f64 / iterations as f64;
    println!(
        "{name},iters={iterations},elapsed_ms={:.3},ns_per_op={:.1},checksum={checksum}",
        elapsed.as_secs_f64() * 1000.0,
        nanos
    );
}
