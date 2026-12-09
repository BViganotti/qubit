//! Adjacent inverse-pair cancellation.

use qubit_core::{Circuit, CircuitOp, CoreResult, Gate};

/// Statistics from one cancellation pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CancelStats {
    /// Gates removed (always an even number of operations).
    pub removed: usize,
}

/// Removes adjacent gates that are exact inverses of one another.
///
/// Only neighbouring `Gate` operations with identical ordered qubit lists are
/// considered. Measurements, resets and barriers break adjacency. Self-inverse
/// gates (`H`, `X`, `CX`, ...) cancel when their kind and qubits match; other
/// gates cancel when the catalogue inverse matches within `1e-12`.
pub fn cancel(circuit: &Circuit) -> CoreResult<(Circuit, CancelStats)> {
    let mut output = Vec::with_capacity(circuit.len());
    let mut stats = CancelStats::default();
    for op in circuit.ops() {
        let mut cancelled = false;
        if let CircuitOp::Gate(current) = op {
            if let Some(CircuitOp::Gate(previous)) = output.last() {
                if is_inverse_pair(previous, current) {
                    output.pop();
                    stats.removed += 2;
                    cancelled = true;
                }
            }
        }
        if !cancelled {
            output.push(op.clone());
        }
    }
    let result = Circuit::from_ops(circuit.num_qubits(), circuit.num_clbits(), output)?;
    Ok((result, stats))
}

/// True when `first` followed by `second` is the identity on their qubits.
#[must_use]
pub fn is_inverse_pair(first: &Gate, second: &Gate) -> bool {
    if first.qubits != second.qubits {
        return false;
    }
    if first.kind == second.kind && first.kind.is_self_inverse() && first.params == second.params {
        return true;
    }
    let Some(inverse) = first.inverse() else {
        return false;
    };
    if inverse.kind != second.kind {
        return false;
    }
    inverse.params.len() == second.params.len()
        && inverse
            .params
            .iter()
            .zip(&second.params)
            .all(|(a, b)| (a - b).abs() <= 1e-12)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qubit_core::GateKind;

    fn circuit(ops: &[(GateKind, Vec<usize>, Vec<f64>)]) -> Circuit {
        let mut circuit = Circuit::new(2, 1).unwrap();
        for (kind, qubits, params) in ops {
            circuit.add_gate(*kind, qubits.clone(), params.clone()).unwrap();
        }
        circuit
    }

    fn assert_identity_pair(kind: GateKind, params1: Vec<f64>, params2: Vec<f64>) {
        let c = circuit(&[(kind, vec![0], params1), (kind, vec![0], params2)]);
        let (optimized, stats) = cancel(&c).unwrap();
        assert_eq!(stats.removed, 2, "{}", kind.name());
        assert!(optimized.is_empty());
    }

    #[test]
    fn cancels_self_inverse_pairs() {
        for kind in [GateKind::H, GateKind::X, GateKind::Y, GateKind::Z, GateKind::Id] {
            assert_identity_pair(kind, vec![], vec![]);
        }
        let c = circuit(&[
            (GateKind::Cx, vec![0, 1], vec![]),
            (GateKind::Cx, vec![0, 1], vec![]),
        ]);
        assert_eq!(cancel(&c).unwrap().1.removed, 2);
    }

    #[test]
    fn cancels_inverse_rotation_pairs() {
        for kind in [GateKind::Rx, GateKind::Ry, GateKind::Rz, GateKind::U1] {
            assert_identity_pair(kind, vec![0.37], vec![-0.37]);
        }
        let c = circuit(&[
            (GateKind::S, vec![0], vec![]),
            (GateKind::Sdg, vec![0], vec![]),
        ]);
        assert_eq!(cancel(&c).unwrap().1.removed, 2);
    }

    #[test]
    fn does_not_cancel_non_inverse_or_wrong_qubits() {
        let c = circuit(&[(GateKind::H, vec![0], vec![]), (GateKind::X, vec![0], vec![])]);
        assert_eq!(cancel(&c).unwrap().1.removed, 0);
        let c = circuit(&[(GateKind::H, vec![0], vec![]), (GateKind::H, vec![1], vec![])]);
        assert_eq!(cancel(&c).unwrap().1.removed, 0);
        let c = circuit(&[
            (GateKind::Cx, vec![0, 1], vec![]),
            (GateKind::Cx, vec![1, 0], vec![]),
        ]);
        assert_eq!(cancel(&c).unwrap().1.removed, 0);
    }

    #[test]
    fn measurements_and_barriers_block_cancellation() {
        let c = Circuit::from_ops(
            1,
            1,
            vec![
                CircuitOp::Gate(Gate::one(GateKind::X, 0).unwrap()),
                CircuitOp::Measure { qubit: 0, cbit: 0 },
                CircuitOp::Gate(Gate::one(GateKind::X, 0).unwrap()),
            ],
        )
        .unwrap();
        assert_eq!(cancel(&c).unwrap().1.removed, 0);
        let c = Circuit::from_ops(
            1,
            0,
            vec![
                CircuitOp::Gate(Gate::one(GateKind::X, 0).unwrap()),
                CircuitOp::Barrier { qubits: vec![0] },
                CircuitOp::Gate(Gate::one(GateKind::X, 0).unwrap()),
            ],
        )
        .unwrap();
        assert_eq!(cancel(&c).unwrap().1.removed, 0);
    }

    #[test]
    fn preserves_metadata() {
        let c = circuit(&[(GateKind::H, vec![0], vec![])]);
        let (out, _) = cancel(&c).unwrap();
        assert_eq!(out.num_qubits(), c.num_qubits());
        assert_eq!(out.num_clbits(), c.num_clbits());
    }

    #[test]
    fn inverse_predicate_tolerance() {
        let a = Gate::rotation(GateKind::Rx, 0, 0.5).unwrap();
        let b = Gate::rotation(GateKind::Rx, 0, -0.5 + 1e-13).unwrap();
        assert!(is_inverse_pair(&a, &b));
        let c = Gate::rotation(GateKind::Rx, 0, -0.5 + 1e-9).unwrap();
        assert!(!is_inverse_pair(&a, &c));
    }
}
