//! Deterministic malformed-input and differential fuzz harness (std only).
//!
//! Usage:
//!   cargo run --release -p qubit-fuzz -- [iterations] [seed]
//!
//! Each iteration exercises one of several generators: random/mutated QASM,
//! random JSON, random HTTP, random statevector operations, random gate noise
//! and random optimizer inputs. Panics are caught, reported and make the
//! process exit non-zero. This is intentionally not a coverage-guided fuzzer;
//! it is a reproducible property harness that can run anywhere without a
//! nightly toolchain.

use qubit_core::circuit::MAX_OPS;
use qubit_core::{
    Circuit, Complex, Gate, GateKind, Rng, SimulationOptions, StateVector, simulate,
};
use qubit_noise::{Channel, ChannelKind, apply_channel};
use qubit_opt::optimize;
use qubit_qasm::{Limits, parse_with_limits, write as write_qasm};
use std::panic::{AssertUnwindSafe, catch_unwind};

const ALPHABET: &[u8] = b"OPENQASM2.0;qregcreg[]()+-*/^,<>\"' \n\tqhcxyzsdgtrlu123456789pi_";
const BASES: &[&str] = &[
    "OPENQASM 2.0; qreg q[2]; creg c[2]; h q[0]; cx q[0], q[1]; measure q -> c;",
    "OPENQASM 2.0; qreg q[1]; rx(pi/2) q[0];",
    "OPENQASM 2.0; include \"qelib1.inc\"; qreg q[3]; ccx q[0], q[1], q[2];",
    "OPENQASM 2.0; qreg q[2]; barrier q; reset q[0];",
    "OPENQASM 2.0; qreg q[2]; creg c[1]; u3(0.1, 0.2, 0.3) q[0]; measure q[1] -> c[0];",
];

fn main() {
    let mut args = std::env::args().skip(1);
    let iterations = args
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(10_000);
    let seed = args
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0x51B1_7F00);
    let mut rng = Rng::new(seed);
    let mut failures = 0u64;
    let mut qasm_ok = 0u64;
    let started = std::time::Instant::now();

    for index in 0..iterations {
        let outcome = catch_unwind(AssertUnwindSafe(|| run_case(&mut rng, index)));
        match outcome {
            Ok(Ok(valid_qasm)) => {
                if valid_qasm {
                    qasm_ok += 1;
                }
            }
            Ok(Err(message)) => {
                failures += 1;
                eprintln!("case {index}: {message}");
            }
            Err(payload) => {
                failures += 1;
                let message = payload
                    .downcast_ref::<&str>()
                    .map_or_else(|| "panic".to_owned(), |value| (*value).to_owned());
                eprintln!("case {index}: panic: {message}");
            }
        }
        if failures > 20 {
            eprintln!("stopping after 20 failures");
            break;
        }
    }

    let elapsed = started.elapsed().as_secs_f64();
    println!(
        "qubit-fuzz: iterations={iterations} seed={seed} failures={failures} parsed_qasm={qasm_ok} elapsed={elapsed:.3}s"
    );
    if failures > 0 {
        std::process::exit(1);
    }
}

fn run_case(rng: &mut Rng, index: u64) -> Result<bool, String> {
    match index % 6 {
        0 => fuzz_qasm(rng),
        1 => fuzz_json(rng),
        2 => fuzz_http(rng),
        3 => fuzz_state(rng),
        4 => fuzz_noise(rng),
        _ => fuzz_optimizer(rng),
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_input = 4096;
    limits.max_tokens = 4096;
    limits.max_ops = 64;
    limits.max_qubits = 6;
    limits.max_clbits = 6;
    limits.max_expr_depth = 16;
    limits.max_registers = 8;
    limits
}

fn fuzz_qasm(rng: &mut Rng) -> Result<bool, String> {
    let source = if rng.next_below(2) == 0 {
        random_text(rng, 240)
    } else {
        mutate(BASES[rng.next_below(BASES.len() as u64) as usize], rng)
    };
    let limits = limits();
    match parse_with_limits(&source, &limits) {
        Ok(circuit) => {
            let canonical = write_qasm(&circuit);
            let reparsed = parse_with_limits(&canonical, &limits)
                .map_err(|error| format!("writer output rejected: {error}"))?;
            if reparsed != circuit {
                return Err("writer/parser roundtrip changed the circuit".to_owned());
            }
            simulate(
                &circuit,
                &SimulationOptions {
                    seed: rng.next_u64(),
                    record_steps: true,
                    max_steps: 8,
                    ..SimulationOptions::default()
                },
            )
            .map_err(|error| format!("simulation failed for parsed circuit: {error}"))?;
            Ok(true)
        }
        Err(_) => Ok(false),
    }
}

fn fuzz_json(rng: &mut Rng) -> Result<bool, String> {
    let bytes = random_bytes(rng, 300);
    let text = String::from_utf8_lossy(&bytes);
    let _ = qubit_studio::json::parse(&text);
    let _ = qubit_studio::json::parse_bytes(&bytes);
    Ok(false)
}

fn fuzz_http(rng: &mut Rng) -> Result<bool, String> {
    let bytes = random_bytes(rng, 300);
    let _ = qubit_studio::http::parse_request(&bytes);
    Ok(false)
}

fn fuzz_state(rng: &mut Rng) -> Result<bool, String> {
    let qubits = 1 + rng.next_below(5) as usize;
    let mut state = StateVector::new(qubits).map_err(|error| error.to_string())?;
    for _ in 0..(1 + rng.next_below(8)) {
        let operation = rng.next_below(3);
        match operation {
            0 => {
                let qubit = rng.next_below(qubits as u64 + 1) as usize;
                let angle = (rng.next_f64() * 4.0 - 2.0) * std::f64::consts::PI;
                let kind = [GateKind::Rx, GateKind::Ry, GateKind::Rz][rng.next_below(3) as usize];
                let _ = Gate::rotation(kind, qubit, angle)
                    .and_then(|gate| gate.apply(&mut state));
            }
            1 => {
                let targets = rng.next_below(qubits as u64 + 2) as usize;
                let side = 1usize << targets.min(5);
                let data = (0..side * side)
                    .map(|_| Complex::new(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0))
                    .collect();
                let random = qubit_core::GateMatrix::new(side, data);
                if let Ok(matrix) = random {
                    let targets: Vec<usize> = (0..targets.min(qubits)).collect();
                    let _ = state.apply_matrix(&targets, matrix.data());
                }
            }
            _ => {
                let qubit = rng.next_below(qubits as u64 + 1) as usize;
                let _ = state.measure_qubit(qubit, rng);
            }
        }
    }
    if state.norm_sqr() > 0.0 {
        let norm = state.norm();
        if !norm.is_finite() {
            return Err("state norm became non-finite".to_owned());
        }
    }
    Ok(false)
}

fn fuzz_noise(rng: &mut Rng) -> Result<bool, String> {
    let qubits = 1 + rng.next_below(5) as usize;
    let mut state = StateVector::new(qubits).map_err(|error| error.to_string())?;
    for _ in 0..4 {
        let qubit = rng.next_below(qubits as u64 + 1) as usize;
        let kind = [
            ChannelKind::BitFlip,
            ChannelKind::PhaseFlip,
            ChannelKind::Depolarizing,
            ChannelKind::AmplitudeDamping,
        ][rng.next_below(4) as usize];
        let probability = match rng.next_below(3) {
            0 => -0.1,
            1 => 1.1,
            _ => rng.next_f64(),
        };
        if let Ok(channel) = Channel::new(kind, probability) {
            let _ = apply_channel(&mut state, qubit, channel, rng);
        }
    }
    if !state.is_normalized(1e-8) {
        return Err(format!("trajectory norm drifted: {}", state.norm()));
    }
    Ok(false)
}

fn fuzz_optimizer(rng: &mut Rng) -> Result<bool, String> {
    let qubits = 1 + rng.next_below(4) as usize;
    let mut circuit = Circuit::new(qubits, 0).map_err(|error| error.to_string())?;
    let count = 1 + rng.next_below(12) as usize;
    for _ in 0..count {
        let kinds = [
            GateKind::H,
            GateKind::X,
            GateKind::Y,
            GateKind::Z,
            GateKind::S,
            GateKind::Sdg,
            GateKind::T,
            GateKind::Tdg,
            GateKind::Rx,
            GateKind::Ry,
            GateKind::Rz,
            GateKind::U1,
            GateKind::Cx,
            GateKind::Cz,
            GateKind::Swap,
        ];
        let kind = kinds[rng.next_below(kinds.len() as u64) as usize];
        if kind.arity() > qubits {
            continue;
        }
        let mut available: Vec<usize> = (0..qubits).collect();
        let mut targets = Vec::new();
        for _ in 0..kind.arity() {
            let position = rng.next_below(available.len() as u64) as usize;
            targets.push(available.remove(position));
        }
        let mut params = Vec::new();
        for _ in 0..kind.param_count() {
            params.push((rng.next_f64() * 2.0 - 1.0) * std::f64::consts::PI);
        }
        if circuit.add_gate(kind, targets, params).is_err() {
            continue;
        }
        if circuit.len() >= MAX_OPS {
            break;
        }
    }
    let report = optimize(&circuit).map_err(|error| error.to_string())?;
    if report.stats.optimized_ops > report.stats.original_ops {
        return Err("optimizer grew the circuit".to_owned());
    }
    if !report.equivalence.is_equivalent() && report.equivalence.status() != "unsupported" {
        return Err(format!("optimizer equivalence failed: {:?}", report.equivalence));
    }
    Ok(false)
}

fn random_text(rng: &mut Rng, max_len: usize) -> String {
    String::from_utf8_lossy(&random_bytes(rng, max_len)).into_owned()
}

fn random_bytes(rng: &mut Rng, max_len: usize) -> Vec<u8> {
    let len = rng.next_below(max_len as u64 + 1) as usize;
    (0..len)
        .map(|_| ALPHABET[rng.next_below(ALPHABET.len() as u64) as usize])
        .collect()
}

fn mutate(base: &str, rng: &mut Rng) -> String {
    let mut bytes = base.as_bytes().to_vec();
    let edits = 1 + rng.next_below(4) as usize;
    for _ in 0..edits {
        let operation = rng.next_below(4);
        let position = if bytes.is_empty() {
            0
        } else {
            rng.next_below(bytes.len() as u64) as usize
        };
        match operation {
            0 if !bytes.is_empty() => {
                bytes[position] = ALPHABET[rng.next_below(ALPHABET.len() as u64) as usize];
            }
            1 => bytes.insert(
                position.min(bytes.len()),
                ALPHABET[rng.next_below(ALPHABET.len() as u64) as usize],
            ),
            2 if !bytes.is_empty() => {
                bytes.remove(position.min(bytes.len() - 1));
            }
            _ => {
                let keep = if bytes.is_empty() {
                    0
                } else {
                    rng.next_below(bytes.len() as u64 + 1) as usize
                };
                bytes.truncate(keep);
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
