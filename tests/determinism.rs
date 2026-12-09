//! Determinism across every layer: simulation, shots, noise, QASM, optimizer,
//! JSON serialization and concurrent execution.

mod common;

use common::random_measured_circuit;
use qubit_core::{Circuit, GateKind, Rng, SimulationOptions, run_shots, simulate};
use qubit_noise::{Channel, ChannelKind, NoiseEvent, NoiseSchedule, simulate_noisy};
use qubit_opt::optimize;
use qubit_qasm::{parse, write};
use qubit_studio::json::Json;

fn noise_schedule() -> NoiseSchedule {
    let mut schedule = NoiseSchedule::new();
    schedule
        .add(NoiseEvent {
            after_op: 0,
            qubit: 0,
            channel: Channel::new(ChannelKind::Depolarizing, 0.05).unwrap(),
        })
        .unwrap();
    schedule
        .add(NoiseEvent {
            after_op: 1,
            qubit: 1,
            channel: Channel::new(ChannelKind::BitFlip, 0.03).unwrap(),
        })
        .unwrap();
    schedule
}

#[test]
fn fifty_circuits_are_bitwise_deterministic_for_a_seed() {
    for case in 0..50u64 {
        let mut rng = Rng::new(0xDE7E_0000 + case);
        let circuit = random_measured_circuit(&mut rng, 3, 8);
        let options = SimulationOptions {
            seed: 0xABCD_EF01,
            record_steps: true,
            ..SimulationOptions::default()
        };
        let a = simulate(&circuit, &options).unwrap();
        let b = simulate(&circuit, &options).unwrap();
        assert_eq!(a.classical, b.classical);
        assert_eq!(a.trace_hash, b.trace_hash);
        assert_eq!(a.steps.len(), b.steps.len());
        assert_eq!(a.final_state.amplitudes(), b.final_state.amplitudes());
        let shots_a = run_shots(&circuit, 64, 42).unwrap();
        let shots_b = run_shots(&circuit, 64, 42).unwrap();
        assert_eq!(shots_a.histogram, shots_b.histogram);
        let noise_a = simulate_noisy(&circuit, &noise_schedule(), &options).unwrap();
        let noise_b = simulate_noisy(&circuit, &noise_schedule(), &options).unwrap();
        assert_eq!(noise_a.simulation.trace_hash, noise_b.simulation.trace_hash);
        assert_eq!(noise_a.noise, noise_b.noise);
        let opt_a = optimize(&circuit).unwrap();
        let opt_b = optimize(&circuit).unwrap();
        assert_eq!(opt_a.circuit, opt_b.circuit);
        assert_eq!(write(&opt_a.circuit), write(&opt_b.circuit));
    }
}

#[test]
fn trace_hash_changes_when_a_gate_changes() {
    let mut circuit = Circuit::new(2, 0).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    let a = simulate(&circuit, &SimulationOptions::default()).unwrap();
    circuit.add_gate(GateKind::Z, vec![1], vec![]).unwrap();
    let b = simulate(&circuit, &SimulationOptions::default()).unwrap();
    assert_ne!(a.trace_hash, b.trace_hash);
    assert_ne!(a.final_state.amplitudes(), b.final_state.amplitudes());
}

#[test]
fn concurrent_simulations_agree() {
    let mut rng = Rng::new(123);
    let circuit = random_measured_circuit(&mut rng, 3, 10);
    let expected = simulate(
        &circuit,
        &SimulationOptions {
            seed: 7,
            record_steps: true,
            ..SimulationOptions::default()
        },
    )
    .unwrap()
    .trace_hash;
    let mut threads = Vec::new();
    for _ in 0..8 {
        let circuit = circuit.clone();
        threads.push(std::thread::spawn(move || {
            simulate(
                &circuit,
                &SimulationOptions {
                    seed: 7,
                    record_steps: true,
                    ..SimulationOptions::default()
                },
            )
            .unwrap()
            .trace_hash
        }));
    }
    for thread in threads {
        assert_eq!(thread.join().unwrap(), expected);
    }
}

#[test]
fn qasm_and_json_are_canonical() {
    let source = "OPENQASM 2.0; qreg q[2]; creg c[1]; h q[0]; cx q[0],q[1]; measure q[0] -> c[0];";
    let circuit = parse(source).unwrap();
    let first = write(&circuit);
    let second = write(&parse(&first).unwrap());
    assert_eq!(first, second);
    let value = Json::object()
        .with("z", 1u64)
        .with("a", Json::array([true, false]))
        .with("m", "text");
    assert_eq!(value.to_string(), value.to_string());
    assert_eq!(
        value.to_string(),
        r#"{"z":1,"a":[true,false],"m":"text"}"#
    );
}

#[test]
fn different_seeds_produce_different_measurement_traces() {
    let mut circuit = Circuit::new(2, 2).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_gate(GateKind::H, vec![1], vec![]).unwrap();
    circuit.add_measure(0, 0).unwrap();
    circuit.add_measure(1, 1).unwrap();
    let mut hashes = std::collections::HashSet::new();
    for seed in 0..32u64 {
        let simulation = simulate(
            &circuit,
            &SimulationOptions {
                seed,
                ..SimulationOptions::default()
            },
        )
        .unwrap();
        hashes.insert(simulation.trace_hash.value());
    }
    assert!(hashes.len() >= 2);
}
