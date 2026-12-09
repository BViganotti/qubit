//! QASM round-trip and canonicalization tests over deterministic circuits.

mod common;

use common::{random_circuit, random_measured_circuit};
use qubit_core::{Circuit, CircuitOp, GateKind, Rng, SimulationOptions, run_shots, simulate};
use qubit_qasm::{Limits, parse, parse_with_limits, write};

#[test]
fn one_hundred_random_circuits_roundtrip_exactly() {
    for case in 0..100u64 {
        let qubits = 1 + (case as usize % 5);
        let mut rng = Rng::new(0x9A50_0000 + case);
        let mut circuit = random_measured_circuit(&mut rng, qubits, 3 + (case as usize % 10));
        if case % 7 == 0 {
            circuit.add_barrier_all().unwrap();
        }
        if case % 11 == 0 {
            circuit.add_reset((case as usize) % qubits).unwrap();
        }
        let text = write(&circuit);
        let parsed = parse(&text).unwrap_or_else(|error| {
            panic!("case {case} failed to parse: {error}\n{text}");
        });
        assert_eq!(parsed, circuit, "case {case}\n{text}");
        assert_eq!(write(&parsed), text, "writer must be canonical");
        let a = simulate(&circuit, &SimulationOptions { seed: case, ..Default::default() }).unwrap();
        let b = simulate(&parsed, &SimulationOptions { seed: case, ..Default::default() }).unwrap();
        assert_eq!(a.trace_hash, b.trace_hash);
        let hist_a = run_shots(&circuit, 16, case).unwrap();
        let hist_b = run_shots(&parsed, 16, case).unwrap();
        assert_eq!(hist_a.histogram, hist_b.histogram);
    }
}

#[test]
fn unitary_circuits_roundtrip_and_preserve_unitaries() {
    for case in 0..60u64 {
        let mut rng = Rng::new(0xABC0_0000 + case);
        let circuit = random_circuit(&mut rng, 2 + (case as usize % 3), 4 + (case as usize % 9));
        let parsed = parse(&write(&circuit)).unwrap();
        assert_eq!(parsed, circuit);
        let reference = common::reference_unitary(&circuit).unwrap();
        let production = common::production_unitary(&parsed).unwrap();
        assert!(reference.max_diff(&production) <= common::EPS);
    }
}

#[test]
fn register_broadcasts_expand_deterministically() {
    let source = "OPENQASM 2.0;\nqreg a[2];\nqreg b[2];\ncreg c[4];\nh a;\ncx a, b;\nmeasure a -> c[0];\n";
    assert!(parse(source).is_err(), "mixed measurement shapes must fail");
    let source = "OPENQASM 2.0;\nqreg a[2];\nqreg b[2];\ncreg c[2];\nh a;\ncx a, b;\nmeasure b -> c;\n";
    let circuit = parse(source).unwrap();
    assert_eq!(circuit.num_qubits(), 4);
    assert_eq!(circuit.gate_count(), 4);
    assert_eq!(circuit.measurement_count(), 2);
    match &circuit.ops()[2] {
        CircuitOp::Gate(gate) => assert_eq!(gate.qubits, vec![0, 2]),
        _ => panic!("expected cx"),
    }
}

#[test]
fn expressions_and_comments_are_evaluated() {
    let source = r#"
        // angle expressions
        OPENQASM 2.0;
        include "qelib1.inc";
        qreg q[2];
        creg c[2];
        rx(pi/3) q[0];
        ry(-2*pi/5) q[1];
        u3(0.1, sin(pi/2), sqrt(4)) q[0];
        cz q[0], q[1];
        barrier q;
        measure q -> c;
    "#;
    let circuit = parse(source).unwrap();
    assert_eq!(circuit.gate_count(), 4);
    assert_eq!(circuit.measurement_count(), 2);
    match &circuit.ops()[0] {
        CircuitOp::Gate(gate) => {
            assert_eq!(gate.kind, GateKind::Rx);
            assert!((gate.params[0] - std::f64::consts::PI / 3.0).abs() <= 1e-12);
        }
        _ => panic!("expected rx"),
    }
}

#[test]
fn empty_registers_and_trailing_operations_roundtrip() {
    let mut circuit = Circuit::new(3, 0).unwrap();
    circuit.add_barrier_all().unwrap();
    let text = write(&circuit);
    assert_eq!(parse(&text).unwrap(), circuit);
    let parsed = parse("OPENQASM 2.0; qreg q[2]; creg c[3];").unwrap();
    assert_eq!(parsed.num_clbits(), 3);
    assert!(parsed.is_empty());
    assert_eq!(write(&parsed), "OPENQASM 2.0;\ninclude \"qelib1.inc\";\n\nqreg q[2];\ncreg c[3];\n");
}

#[test]
fn parse_limits_still_allow_the_examples() {
    let mut limits = Limits::default();
    limits.max_ops = 32;
    limits.max_qubits = 8;
    limits.max_clbits = 8;
    for example in qubit_studio::assets::EXAMPLES {
        let circuit = parse_with_limits(example.qasm, &limits)
            .unwrap_or_else(|error| panic!("{}: {error}", example.id));
        assert!(circuit.num_qubits() <= 8);
        assert!(circuit.len() <= 32);
    }
}

#[test]
fn controlled_y_and_fredkin_roundtrip() {
    let source = "OPENQASM 2.0; qreg q[3]; creg c[3]; cy q[0], q[1]; cswap q[0], q[1], q[2]; measure q -> c;";
    let circuit = parse(source).unwrap();
    assert_eq!(circuit.gate_count(), 2);
    let written = write(&circuit);
    assert!(written.contains("cy q[0], q[1];"));
    assert!(written.contains("cswap q[0], q[1], q[2];"));
    let reparsed = parse(&written).unwrap();
    assert_eq!(reparsed, circuit);
    let simulation = simulate(&circuit, &SimulationOptions::default()).unwrap();
    assert!(simulation.is_normalized());
    let reference = common::reference_unitary(&circuit);
    assert!(reference.is_none(), "measured circuits are not unitary-unit-testable");
}
