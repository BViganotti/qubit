//! Adjacent rotation merging on a single qubit.

use qubit_core::{Circuit, CircuitOp, CoreError, CoreResult, Gate, GateKind};

/// Statistics from one merge pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeStats {
    /// Rotations combined into one.
    pub merged: usize,
    /// Rotations removed because the sum was exactly zero.
    pub removed: usize,
}

/// Merges adjacent same-axis rotations `R(a) R(b) -> R(a+b)`.
///
/// Only `Rx`, `Ry`, `Rz` and the exact phase gate `U1` are merged. The pass is
/// adjacent-only; barriers, measurements and other gates break the chain. A
/// merged angle of exactly zero removes the pair. Angles are not rounded.
pub fn merge(circuit: &Circuit) -> CoreResult<(Circuit, MergeStats)> {
    let mut output: Vec<CircuitOp> = Vec::with_capacity(circuit.len());
    let mut stats = MergeStats::default();
    for op in circuit.ops() {
        let CircuitOp::Gate(current) = op else {
            output.push(op.clone());
            continue;
        };
        if !is_mergeable(current) {
            output.push(op.clone());
            continue;
        }
        if let Some(CircuitOp::Gate(previous)) = output.last() {
            if previous.kind == current.kind && previous.qubits == current.qubits {
                let sum = previous.params[0] + current.params[0];
                if !sum.is_finite() {
                    return Err(CoreError::NonFinite("merged rotation angle"));
                }
                if sum == 0.0 {
                    output.pop();
                    stats.removed += 2;
                } else {
                    let merged = Gate::rotation(current.kind, current.qubits[0], sum)
                        .map_err(|_| CoreError::InvalidParameter("merged rotation"))?;
                    output.pop();
                    output.push(CircuitOp::Gate(merged));
                    stats.merged += 1;
                }
                continue;
            }
        }
        output.push(op.clone());
    }
    let result = Circuit::from_ops(circuit.num_qubits(), circuit.num_clbits(), output)?;
    Ok((result, stats))
}

fn is_mergeable(gate: &Gate) -> bool {
    gate.qubits.len() == 1
        && gate.params.len() == 1
        && matches!(
            gate.kind,
            GateKind::Rx | GateKind::Ry | GateKind::Rz | GateKind::U1
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use qubit_core::GateKind;

    fn rot(kind: GateKind, qubit: usize, angle: f64) -> CircuitOp {
        CircuitOp::Gate(Gate::rotation(kind, qubit, angle).unwrap())
    }

    fn plain(kind: GateKind, qubit: usize) -> CircuitOp {
        CircuitOp::Gate(Gate::one(kind, qubit).unwrap())
    }

    #[test]
    fn merges_adjacent_rotations() {
        let c = Circuit::from_ops(
            1,
            0,
            vec![rot(GateKind::Rx, 0, 0.2), rot(GateKind::Rx, 0, 0.3)],
        )
        .unwrap();
        let (out, stats) = merge(&c).unwrap();
        assert_eq!(stats.merged, 1);
        assert_eq!(out.len(), 1);
        match &out.ops()[0] {
            CircuitOp::Gate(gate) => assert!((gate.params[0] - 0.5).abs() < 1e-15),
            _ => panic!("expected gate"),
        }
    }

    #[test]
    fn merges_all_supported_axes() {
        for kind in [GateKind::Rx, GateKind::Ry, GateKind::Rz, GateKind::U1] {
            let c = Circuit::from_ops(
                1,
                0,
                vec![rot(kind, 0, 0.1), rot(kind, 0, 0.2), rot(kind, 0, 0.3)],
            )
            .unwrap();
            let (out, stats) = merge(&c).unwrap();
            assert_eq!(stats.merged, 2);
            assert_eq!(out.len(), 1);
        }
    }

    #[test]
    fn zero_sum_removes_pair() {
        let c = Circuit::from_ops(
            1,
            0,
            vec![rot(GateKind::Ry, 0, 0.25), rot(GateKind::Ry, 0, -0.25)],
        )
        .unwrap();
        let (out, stats) = merge(&c).unwrap();
        assert_eq!(stats.removed, 2);
        assert!(out.is_empty());
    }

    #[test]
    fn different_axes_or_qubits_do_not_merge() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![rot(GateKind::Rx, 0, 0.2), rot(GateKind::Ry, 0, 0.3)],
        )
        .unwrap();
        assert_eq!(merge(&c).unwrap().1.merged, 0);
        let c = Circuit::from_ops(
            2,
            0,
            vec![rot(GateKind::Rx, 0, 0.2), rot(GateKind::Rx, 1, 0.3)],
        )
        .unwrap();
        assert_eq!(merge(&c).unwrap().1.merged, 0);
    }

    #[test]
    fn non_rotation_breaks_chain() {
        let c = Circuit::from_ops(
            1,
            0,
            vec![
                rot(GateKind::Rx, 0, 0.2),
                plain(GateKind::H, 0),
                rot(GateKind::Rx, 0, 0.3),
            ],
        )
        .unwrap();
        assert_eq!(merge(&c).unwrap().1.merged, 0);
    }

    #[test]
    fn measurement_breaks_chain() {
        let c = Circuit::from_ops(
            1,
            1,
            vec![
                rot(GateKind::Rx, 0, 0.2),
                CircuitOp::Measure { qubit: 0, cbit: 0 },
                rot(GateKind::Rx, 0, 0.3),
            ],
        )
        .unwrap();
        assert_eq!(merge(&c).unwrap().1.merged, 0);
    }

    #[test]
    fn metadata_is_preserved() {
        let c = Circuit::from_ops(
            2,
            3,
            vec![rot(GateKind::Rz, 0, 0.1), rot(GateKind::Rz, 0, 0.2)],
        )
        .unwrap();
        let (out, _) = merge(&c).unwrap();
        assert_eq!(out.num_qubits(), 2);
        assert_eq!(out.num_clbits(), 3);
    }
}
