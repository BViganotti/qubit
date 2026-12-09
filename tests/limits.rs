//! Hard limit and bounded-memory acceptance tests.

use qubit_core::circuit::{MAX_CLBITS, MAX_OPS, MAX_SHOTS, MAX_TRACE_STEPS};
use qubit_core::{
    Circuit, Complex, GateKind, MAX_QUBITS, Rng, SimulationOptions, StateVector, run_shots,
    simulate,
};
use qubit_noise::{Channel, ChannelKind, NoiseEvent, NoiseSchedule};
use qubit_qasm::{Limits, parse_with_limits};
use qubit_studio::http::{MAX_BODY_BYTES, MAX_HEAD_BYTES, parse_request};
use qubit_studio::json::{MAX_JSON_DEPTH, MAX_JSON_NODES, parse_with_limits as parse_json};

#[test]
fn statevector_caps_are_enforced() {
    assert!(StateVector::new(0).is_err());
    assert!(StateVector::new(MAX_QUBITS + 1).is_err());
    let state = StateVector::new(MAX_QUBITS).unwrap();
    assert_eq!(state.len(), 1 << MAX_QUBITS);
    assert_eq!(state.num_qubits(), 20);
    assert!(state.is_normalized(1e-12));
    let mut too_short = vec![Complex::ONE; 3];
    assert!(StateVector::from_amplitudes(2, too_short.clone()).is_err());
    too_short.push(Complex::ONE);
    assert!(StateVector::from_amplitudes(2, too_short).is_ok());
}

#[test]
fn circuit_operation_and_register_caps_are_enforced() {
    let mut circuit = Circuit::new(2, 0).unwrap();
    for _ in 0..MAX_OPS {
        circuit.add_gate(GateKind::Id, vec![0], vec![]).unwrap();
    }
    assert!(circuit.add_gate(GateKind::Id, vec![0], vec![]).is_err());
    assert!(Circuit::new(1, MAX_CLBITS + 1).is_err());
    let mut full = Circuit::new(1, MAX_CLBITS).unwrap();
    assert!(full.add_measure(0, MAX_CLBITS - 1).is_ok());
    assert!(full.add_measure(0, MAX_CLBITS).is_err());
    assert!(Circuit::new(MAX_QUBITS + 1, 0).is_err());
}

#[test]
fn shot_and_trace_caps_are_enforced() {
    let circuit = Circuit::new(1, 0).unwrap();
    assert!(run_shots(&circuit, 0, 0).is_err());
    assert!(run_shots(&circuit, MAX_SHOTS + 1, 0).is_err());
    assert!(run_shots(&circuit, MAX_SHOTS, 0).is_ok());
    let mut many = Circuit::new(1, 0).unwrap();
    for _ in 0..20 {
        many.add_gate(GateKind::Id, vec![0], vec![]).unwrap();
    }
    let simulation = simulate(
        &many,
        &SimulationOptions {
            record_steps: true,
            max_steps: 5,
            ..SimulationOptions::default()
        },
    )
    .unwrap();
    assert_eq!(simulation.steps.len(), 5);
    assert!(simulation.steps_truncated);
    assert!(MAX_TRACE_STEPS >= 128);
}

#[test]
fn qasm_limits_are_enforced_without_panicking() {
    let mut limits = Limits::default();
    limits.max_input = 128;
    limits.max_tokens = 64;
    limits.max_ops = 3;
    limits.max_qubits = 2;
    limits.max_clbits = 2;
    limits.max_expr_depth = 4;
    limits.max_registers = 2;
    assert!(parse_with_limits(&" ".repeat(129), &limits).is_err());
    assert!(parse_with_limits("OPENQASM 2.0; qreg q[3];", &limits).is_err());
    assert!(parse_with_limits("OPENQASM 2.0; qreg q[1]; h q[0]; x q[0]; y q[0]; z q[0];", &limits).is_err());
    assert!(parse_with_limits("OPENQASM 2.0; qreg q[1]; rx((((1)))) q[0];", &limits).is_err());
    assert!(parse_with_limits("OPENQASM 2.0; qreg a[1]; qreg b[1]; qreg c[1];", &limits).is_err());
    assert!(parse_with_limits("OPENQASM 2.0; qreg q[1]; h q[0];", &limits).is_ok());
}

#[test]
fn json_limits_are_enforced() {
    let deep = "[".repeat(MAX_JSON_DEPTH + 2) + &"]".repeat(MAX_JSON_DEPTH + 2);
    assert!(parse_with_limits(&deep, MAX_JSON_DEPTH, MAX_JSON_NODES).is_err());
    let wide = format!("[{}]", vec!["0"; 20].join(","));
    assert!(parse_with_limits(&wide, 8, 5).is_err());
    assert!(qubit_studio::json::parse(&"x".repeat(qubit_studio::json::MAX_JSON_BYTES + 1)).is_err());
}

#[test]
fn http_limits_are_enforced() {
    let long_header = format!(
        "GET / HTTP/1.1\r\nHost: x\r\nX-Pad: {}\r\n\r\n",
        "a".repeat(MAX_HEAD_BYTES + 10)
    );
    assert!(parse_request(long_header.as_bytes()).is_err());
    let big_body = format!(
        "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY_BYTES + 1
    );
    assert!(parse_request(big_body.as_bytes()).is_err());
    let too_many_headers = format!(
        "GET / HTTP/1.1\r\n{}\r\n",
        (0..100).map(|i| format!("X-{i}: v")).collect::<Vec<_>>().join("\r\n")
    );
    assert!(parse_request(too_many_headers.as_bytes()).is_err());
}

#[test]
fn noise_schedule_caps_are_enforced() {
    let mut schedule = NoiseSchedule::new();
    let mut rng = Rng::new(1);
    let channel = Channel::new(ChannelKind::BitFlip, f64::from(rng.next_below(10) as u32) / 10.0).unwrap();
    for index in 0..1024 {
        schedule
            .add(NoiseEvent {
                after_op: index,
                qubit: 0,
                channel,
            })
            .unwrap();
    }
    assert!(schedule
        .add(NoiseEvent {
            after_op: 0,
            qubit: 0,
            channel,
        })
        .is_err());
}

#[test]
fn gate_matrix_side_limit_is_enforced() {
    let data = vec![Complex::ZERO; 64 * 64];
    assert!(qubit_core::GateMatrix::new(64, data).is_err());
}
