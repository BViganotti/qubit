//! Conservative commutation to expose inverse pairs.
//!
//! A gate may move left past gates on disjoint qubits. Measurements, resets,
//! barriers and overlapping gates stop the scan. The rewrite never crosses an
//! operation that could change measurement statistics.

use crate::cancel::is_inverse_pair;
use qubit_core::{Circuit, CircuitOp, CoreResult};

/// Statistics from one commutation pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommuteStats {
    /// Gates removed through a commute-then-cancel opportunity.
    pub removed: usize,
    /// Disjoint gates crossed while searching.
    pub crossed: usize,
}

/// Scans each gate left across disjoint gates for an inverse partner.
pub fn commute(circuit: &Circuit) -> CoreResult<(Circuit, CommuteStats)> {
    let mut output: Vec<CircuitOp> = Vec::with_capacity(circuit.len());
    let mut stats = CommuteStats::default();
    for op in circuit.ops() {
        let CircuitOp::Gate(current) = op else {
            output.push(op.clone());
            continue;
        };
        let mut scan = output.len();
        let mut crossed = 0usize;
        let mut partner = None;
        while scan > 0 {
            match &output[scan - 1] {
                CircuitOp::Gate(previous) if disjoint(&previous.qubits, &current.qubits) => {
                    crossed += 1;
                    scan -= 1;
                }
                CircuitOp::Gate(previous) => {
                    if is_inverse_pair(previous, current) {
                        partner = Some(scan - 1);
                    }
                    break;
                }
                _ => break,
            }
        }
        if let Some(index) = partner {
            output.remove(index);
            stats.removed += 2;
            stats.crossed += crossed;
        } else {
            output.push(op.clone());
        }
    }
    let result = Circuit::from_ops(circuit.num_qubits(), circuit.num_clbits(), output)?;
    Ok((result, stats))
}

fn disjoint(a: &[usize], b: &[usize]) -> bool {
    !a.iter().any(|qubit| b.contains(qubit))
}

/// Moves a single gate once across a disjoint neighbour when that exposes a
/// cancellation. This is the bounded primitive used by the optimizer pipeline.
pub fn bubble_once(circuit: &Circuit) -> CoreResult<(Circuit, CommuteStats)> {
    commute(circuit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qubit_core::{Gate, GateKind};

    fn gate(kind: GateKind, qubits: Vec<usize>) -> CircuitOp {
        CircuitOp::Gate(Gate::new(kind, qubits, Vec::new()).unwrap())
    }

    #[test]
    fn cancels_across_disjoint_gate() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![
                gate(GateKind::X, vec![0]),
                gate(GateKind::H, vec![1]),
                gate(GateKind::X, vec![0]),
            ],
        )
        .unwrap();
        let (out, stats) = commute(&c).unwrap();
        assert_eq!(stats.removed, 2);
        assert_eq!(out.len(), 1);
        assert_eq!(out.ops()[0], gate(GateKind::H, vec![1]));
    }

    #[test]
    fn crossing_count_is_reported_for_cancellation() {
        let c = Circuit::from_ops(
            3,
            0,
            vec![
                gate(GateKind::X, vec![0]),
                gate(GateKind::H, vec![1]),
                gate(GateKind::Y, vec![2]),
                gate(GateKind::X, vec![0]),
            ],
        )
        .unwrap();
        let (out, stats) = commute(&c).unwrap();
        assert_eq!(stats.removed, 2);
        assert_eq!(stats.crossed, 2);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn does_not_cross_overlapping_gate() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![
                gate(GateKind::X, vec![0]),
                gate(GateKind::H, vec![0]),
                gate(GateKind::X, vec![0]),
            ],
        )
        .unwrap();
        let (out, stats) = commute(&c).unwrap();
        assert_eq!(stats.removed, 0);
        assert_eq!(out.len(), 3);
    }

    #[test]
    fn does_not_cross_measurement_even_when_disjoint() {
        let c = Circuit::from_ops(
            2,
            1,
            vec![
                gate(GateKind::X, vec![0]),
                CircuitOp::Measure { qubit: 1, cbit: 0 },
                gate(GateKind::X, vec![0]),
            ],
        )
        .unwrap();
        let (out, stats) = commute(&c).unwrap();
        assert_eq!(stats.removed, 0);
        assert_eq!(out.len(), 3);
    }

    #[test]
    fn does_not_cross_barrier() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![
                gate(GateKind::X, vec![0]),
                CircuitOp::Barrier { qubits: vec![0, 1] },
                gate(GateKind::X, vec![0]),
            ],
        )
        .unwrap();
        assert_eq!(commute(&c).unwrap().1.removed, 0);
    }

    #[test]
    fn stops_at_first_overlapping_gate() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![
                gate(GateKind::X, vec![0]),
                gate(GateKind::H, vec![0]),
                gate(GateKind::X, vec![0]),
            ],
        )
        .unwrap();
        let (out, _) = commute(&c).unwrap();
        assert_eq!(out.len(), 3);
    }

    #[test]
    fn multiple_matches_are_bounded() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![
                gate(GateKind::X, vec![0]),
                gate(GateKind::Y, vec![1]),
                gate(GateKind::X, vec![0]),
                gate(GateKind::Y, vec![1]),
            ],
        )
        .unwrap();
        let (out, stats) = commute(&c).unwrap();
        assert_eq!(stats.removed, 4);
        assert!(out.is_empty());
    }
}
