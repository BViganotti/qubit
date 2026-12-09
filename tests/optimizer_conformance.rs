//! Optimizer soundness: every rewrite must preserve unitary equivalence and
//! must never move gates across measurements or barriers.

mod common;

use common::{EPS, random_circuit, random_measured_circuit};
use qubit_core::{Circuit, CircuitOp, Gate, GateKind, Rng};
use qubit_opt::{Equivalence, check_equivalence, optimize, optimize_with_limits};

fn gate(kind: GateKind, qubits: Vec<usize>) -> CircuitOp {
    CircuitOp::Gate(Gate::new(kind, qubits, Vec::new()).unwrap())
}

#[test]
fn one_hundred_random_circuits_optimize_with_equivalence() {
    for case in 0..100u64 {
        let mut rng = Rng::new(0x0F71_0000 + case);
        let qubits = 2 + (case as usize % 4);
        let circuit = random_circuit(&mut rng, qubits, 5 + (case as usize % 14));
        let report = optimize(&circuit).unwrap();
        assert!(
            report.equivalence.is_equivalent(),
            "case {case}: {:?}",
            report.equivalence
        );
        assert!(report.stats.optimized_ops <= report.stats.original_ops);
        assert_eq!(report.circuit.num_qubits(), circuit.num_qubits());
        // A fixed point should not produce further rewrites.
        let again = optimize(&report.circuit).unwrap();
        assert_eq!(again.stats.removed(), 0, "case {case} not idempotent");
    }
}

#[test]
fn measured_segments_remain_equivalent() {
    for case in 0..60u64 {
        let mut rng = Rng::new(0x0F72_0000 + case);
        let qubits = 2 + (case as usize % 4);
        let circuit = random_measured_circuit(&mut rng, qubits, 5 + (case as usize % 10));
        let report = optimize(&circuit).unwrap();
        assert_eq!(
            report.circuit.measurement_count(),
            circuit.measurement_count(),
            "case {case} measurements changed"
        );
        assert_eq!(report.circuit.num_clbits(), circuit.num_clbits());
        let original_segments = segments(&circuit);
        let optimized_segments = segments(&report.circuit);
        assert_eq!(original_segments.len(), optimized_segments.len());
        for (index, (before, after)) in original_segments
            .iter()
            .zip(&optimized_segments)
            .enumerate()
        {
            match check_equivalence(before, after, 8).unwrap() {
                Equivalence::Equivalent { .. } => {}
                other => panic!("case {case} segment {index}: {other:?}"),
            }
        }
        if circuit.has_measurements() {
            assert!(matches!(
                report.equivalence,
                Equivalence::Unsupported { .. }
            ));
        } else {
            assert!(report.equivalence.is_equivalent());
        }
    }
}

fn segments(circuit: &Circuit) -> Vec<Circuit> {
    let mut result = Vec::new();
    let mut current = Vec::new();
    for op in circuit.ops() {
        match op {
            CircuitOp::Measure { .. } => {
                result.push(
                    Circuit::from_ops(circuit.num_qubits(), 0, current.clone()).unwrap(),
                );
                current.clear();
            }
            CircuitOp::Gate(_) | CircuitOp::Barrier { .. } => current.push(op.clone()),
            CircuitOp::Reset { .. } => {
                result.push(
                    Circuit::from_ops(circuit.num_qubits(), 0, current.clone()).unwrap(),
                );
                current.clear();
                current.push(op.clone());
                result.push(
                    Circuit::from_ops(circuit.num_qubits(), 0, current.clone()).unwrap(),
                );
                current.clear();
            }
        }
    }
    result.push(Circuit::from_ops(circuit.num_qubits(), 0, current).unwrap());
    result
}

#[test]
fn manual_rewrites_are_exact() {
    let circuit = Circuit::from_ops(
        2,
        0,
        vec![
            gate(GateKind::H, vec![0]),
            gate(GateKind::H, vec![0]),
            gate(GateKind::X, vec![1]),
            gate(GateKind::X, vec![1]),
        ],
    )
    .unwrap();
    let report = optimize(&circuit).unwrap();
    assert!(report.circuit.is_empty());
    assert_eq!(report.stats.cancelled, 4);

    let circuit = Circuit::from_ops(
        2,
        0,
        vec![
            gate(GateKind::X, vec![0]),
            gate(GateKind::H, vec![1]),
            gate(GateKind::X, vec![0]),
        ],
    )
    .unwrap();
    let report = optimize(&circuit).unwrap();
    assert_eq!(report.circuit.len(), 1);
    assert!(report.equivalence.is_equivalent());
}

#[test]
fn measurement_and_barrier_boundaries_block_cancellation() {
    let measured = Circuit::from_ops(
        1,
        1,
        vec![
            gate(GateKind::X, vec![0]),
            CircuitOp::Measure { qubit: 0, cbit: 0 },
            gate(GateKind::X, vec![0]),
        ],
    )
    .unwrap();
    let report = optimize(&measured).unwrap();
    assert_eq!(report.circuit.len(), 3);
    assert_eq!(report.stats.removed(), 0);

    let barred = Circuit::from_ops(
        2,
        0,
        vec![
            gate(GateKind::X, vec![0]),
            CircuitOp::Barrier { qubits: vec![0, 1] },
            gate(GateKind::X, vec![0]),
        ],
    )
    .unwrap();
    let report = optimize(&barred).unwrap();
    assert_eq!(report.circuit.len(), 3);
    assert!(report.equivalence.is_equivalent());
}

#[test]
fn rotation_merging_and_limits_report_cleanly() {
    let circuit = Circuit::from_ops(
        1,
        0,
        vec![
            CircuitOp::Gate(Gate::rotation(GateKind::Rx, 0, 0.2).unwrap()),
            CircuitOp::Gate(Gate::rotation(GateKind::Rx, 0, 0.4).unwrap()),
            CircuitOp::Gate(Gate::rotation(GateKind::Rx, 0, 0.6).unwrap()),
        ],
    )
    .unwrap();
    let report = optimize_with_limits(&circuit, 1, 8).unwrap();
    assert_eq!(report.circuit.len(), 1);
    assert_eq!(report.stats.merged, 2);
    assert!(report.equivalence.is_equivalent());
    assert!(common::reference_unitary(&report.circuit).unwrap().is_unitary(EPS));
}
