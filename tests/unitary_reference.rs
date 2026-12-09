//! 100 deterministic circuits compared against an independent reference
//! unitary assembled from explicit gate formulas.

mod common;

use common::{
    EPS, production_unitary, random_circuit, reference_gate_matrix, reference_unitary,
};
use qubit_core::{Circuit, CircuitOp, Gate, GateKind, Rng};

#[test]
fn one_hundred_random_circuits_match_reference_unitary() {
    for case in 0..100u64 {
        let qubits = 2 + (case as usize % 3);
        let gate_count = 6 + (case as usize % 17);
        let mut rng = Rng::new(0xC0FF_EE00 + case);
        let circuit = random_circuit(&mut rng, qubits, gate_count);
        let reference = reference_unitary(&circuit).expect("unitary circuit");
        let production = production_unitary(&circuit).expect("unitary circuit");
        let error = reference.max_diff(&production);
        assert!(
            error <= EPS,
            "case {case} ({qubits} qubits, {gate_count} gates) error {error:e}"
        );
        assert!(reference.is_unitary(1e-9), "reference must be unitary");
        assert!(production.is_unitary(1e-9), "production must be unitary");
    }
}

#[test]
fn analytic_bell_and_ghz_unitaries_match() {
    let mut bell = Circuit::new(2, 0).unwrap();
    bell.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    bell.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    let reference = reference_unitary(&bell).unwrap();
    let production = production_unitary(&bell).unwrap();
    assert!(reference.max_diff(&production) <= EPS);
    assert!((production.get(0, 0).re - 0.5f64.sqrt()).abs() < EPS);
    assert!((production.get(3, 0).re - 0.5f64.sqrt()).abs() < EPS);

    let mut ghz = Circuit::new(3, 0).unwrap();
    ghz.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    ghz.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    ghz.add_gate(GateKind::Cx, vec![1, 2], vec![]).unwrap();
    assert!(reference_unitary(&ghz).unwrap().max_diff(&production_unitary(&ghz).unwrap()) <= EPS);
}

#[test]
fn toffoli_embedding_matches_reference() {
    let mut circuit = Circuit::new(3, 0).unwrap();
    for (control, target) in [(0, 1), (1, 2), (0, 2)] {
        circuit.add_gate(GateKind::H, vec![control], vec![]).unwrap();
        circuit
            .add_gate(GateKind::Ccx, vec![0, 1, 2], vec![])
            .unwrap();
        circuit.add_gate(GateKind::T, vec![target], vec![]).unwrap();
    }
    let reference = reference_unitary(&circuit).unwrap();
    let production = production_unitary(&circuit).unwrap();
    assert!(reference.max_diff(&production) <= EPS);
}

#[test]
fn local_reference_gate_matrices_are_unitary() {
    let cases: &[(GateKind, &[f64])] = &[
        (GateKind::Id, &[]),
        (GateKind::H, &[]),
        (GateKind::X, &[]),
        (GateKind::Y, &[]),
        (GateKind::Z, &[]),
        (GateKind::S, &[]),
        (GateKind::Sdg, &[]),
        (GateKind::T, &[]),
        (GateKind::Tdg, &[]),
        (GateKind::Rx, &[0.7]),
        (GateKind::Ry, &[-1.3]),
        (GateKind::Rz, &[2.4]),
        (GateKind::U1, &[0.4]),
        (GateKind::U2, &[0.2, -0.5]),
        (GateKind::U3, &[0.9, 0.3, -0.2]),
        (GateKind::Cx, &[]),
        (GateKind::Cz, &[]),
        (GateKind::Cy, &[]),
        (GateKind::Swap, &[]),
        (GateKind::Cswap, &[]),
        (GateKind::Ccx, &[]),
    ];
    for (kind, params) in cases {
        let matrix = reference_gate_matrix(*kind, params);
        assert!(matrix.is_unitary(1e-11), "{}", kind.name());
    }
}

#[test]
fn inverse_pair_circuits_match_identity() {
    for kind in [
        GateKind::H,
        GateKind::X,
        GateKind::Y,
        GateKind::Z,
        GateKind::Cx,
        GateKind::Cz,
        GateKind::Swap,
    ] {
        let mut circuit = Circuit::new(3, 0).unwrap();
        let qubits: Vec<usize> = (0..kind.arity()).collect();
        let gate = Gate::new(kind, qubits.clone(), vec![]).unwrap();
        let inverse = gate.inverse().unwrap();
        circuit
            .add_op(CircuitOp::Gate(gate))
            .unwrap();
        circuit
            .add_op(CircuitOp::Gate(inverse))
            .unwrap();
        let production = production_unitary(&circuit).unwrap();
        let identity = common::RefMatrix::identity(8);
        assert!(
            production.max_diff(&identity) <= EPS,
            "{} inverse",
            kind.name()
        );
    }
}
