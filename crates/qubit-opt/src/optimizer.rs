//! Sound optimizer pipeline with explicit equivalence reporting.

use crate::cancel::cancel;
use crate::commute::commute;
use crate::equiv::{Equivalence, check_equivalence};
use crate::merge::merge;
use qubit_core::{Circuit, CoreResult};

/// Aggregate statistics for an optimization run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptimizationStats {
    /// Operations before optimization.
    pub original_ops: usize,
    /// Operations after optimization.
    pub optimized_ops: usize,
    /// Gate operations removed by cancellation.
    pub cancelled: usize,
    /// Gate operations removed by commute-then-cancel.
    pub commuted: usize,
    /// Rotation pairs merged.
    pub merged: usize,
    /// Rotations removed by an exactly-zero sum.
    pub merged_removed: usize,
    /// Fixed-point passes executed.
    pub passes: usize,
}

impl OptimizationStats {
    /// Number of operations removed in total.
    #[must_use]
    pub const fn removed(&self) -> usize {
        self.original_ops.saturating_sub(self.optimized_ops)
    }
}

/// Optimized circuit plus independent equivalence status.
#[derive(Clone, Debug)]
pub struct OptimizationReport {
    /// Optimized circuit.
    pub circuit: Circuit,
    /// Rewrite statistics.
    pub stats: OptimizationStats,
    /// Unitary comparison when the checker's domain permits it.
    pub equivalence: Equivalence,
}

/// Runs cancellation, commutation and rotation merging to a bounded fixpoint.
pub fn optimize(circuit: &Circuit) -> CoreResult<OptimizationReport> {
    optimize_with_limits(circuit, 16, 8)
}

/// Optimizer with explicit pass and equivalence qubit limits.
pub fn optimize_with_limits(
    circuit: &Circuit,
    max_passes: usize,
    max_equiv_qubits: usize,
) -> CoreResult<OptimizationReport> {
    let max_passes = max_passes.clamp(1, 128);
    let mut current = circuit.clone();
    let mut stats = OptimizationStats {
        original_ops: circuit.len(),
        ..OptimizationStats::default()
    };
    for pass in 0..max_passes {
        let mut changed = false;
        let (merged, merge_stats) = merge(&current)?;
        stats.merged += merge_stats.merged;
        stats.merged_removed += merge_stats.removed;
        if merge_stats.merged > 0 || merge_stats.removed > 0 {
            changed = true;
            current = merged;
        }
        let (cancelled, cancel_stats) = cancel(&current)?;
        stats.cancelled += cancel_stats.removed;
        if cancel_stats.removed > 0 {
            changed = true;
            current = cancelled;
        }
        let (commuted, commute_stats) = commute(&current)?;
        stats.commuted += commute_stats.removed;
        if commute_stats.removed > 0 {
            changed = true;
            current = commuted;
        }
        stats.passes = pass + 1;
        if !changed {
            break;
        }
    }
    stats.optimized_ops = current.len();
    let equivalence = check_equivalence(circuit, &current, max_equiv_qubits)?;
    Ok(OptimizationReport {
        circuit: current,
        stats,
        equivalence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use qubit_core::{Circuit, CircuitOp, Gate, GateKind};

    fn gate(kind: GateKind, qubits: Vec<usize>) -> CircuitOp {
        CircuitOp::Gate(Gate::new(kind, qubits, Vec::new()).unwrap())
    }

    #[test]
    fn optimizes_cancel_and_merge() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![
                gate(GateKind::H, vec![0]),
                gate(GateKind::H, vec![0]),
                CircuitOp::Gate(Gate::rotation(GateKind::Rx, 1, 0.2).unwrap()),
                CircuitOp::Gate(Gate::rotation(GateKind::Rx, 1, 0.3).unwrap()),
            ],
        )
        .unwrap();
        let report = optimize(&c).unwrap();
        assert_eq!(report.stats.original_ops, 4);
        assert_eq!(report.stats.optimized_ops, 1);
        assert_eq!(report.stats.cancelled, 2);
        assert_eq!(report.stats.merged, 1);
        assert!(report.equivalence.is_equivalent(), "{:?}", report.equivalence);
    }

    #[test]
    fn commutes_to_cancel() {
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
        let report = optimize(&c).unwrap();
        assert_eq!(report.stats.optimized_ops, 1);
        assert_eq!(report.stats.commuted, 2);
        assert!(report.equivalence.is_equivalent());
    }

    #[test]
    fn measured_circuits_are_safe_but_unverified() {
        let c = Circuit::from_ops(
            1,
            1,
            vec![
                gate(GateKind::X, vec![0]),
                gate(GateKind::X, vec![0]),
                CircuitOp::Measure { qubit: 0, cbit: 0 },
            ],
        )
        .unwrap();
        let report = optimize(&c).unwrap();
        assert_eq!(report.circuit.len(), 1);
        assert_eq!(report.circuit.measurement_count(), 1);
        assert!(matches!(
            report.equivalence,
            Equivalence::Unsupported { .. }
        ));
    }

    #[test]
    fn no_change_circuit_is_reported() {
        let c = Circuit::from_ops(
            2,
            0,
            vec![gate(GateKind::H, vec![0]), gate(GateKind::Cx, vec![0, 1])],
        )
        .unwrap();
        let report = optimize(&c).unwrap();
        assert_eq!(report.stats.removed(), 0);
        assert_eq!(report.stats.optimized_ops, 2);
        assert!(report.equivalence.is_equivalent());
    }

    #[test]
    fn pass_limits_are_respected() {
        let c = Circuit::from_ops(1, 0, vec![gate(GateKind::H, vec![0])]).unwrap();
        let report = optimize_with_limits(&c, 0, 8).unwrap();
        assert_eq!(report.stats.passes, 1);
        assert_eq!(report.stats.optimized_ops, 1);
    }

    #[test]
    fn rotation_pair_removal_is_exact() {
        let c = Circuit::from_ops(
            1,
            0,
            vec![
                CircuitOp::Gate(Gate::rotation(GateKind::Rz, 0, 0.75).unwrap()),
                CircuitOp::Gate(Gate::rotation(GateKind::Rz, 0, -0.75).unwrap()),
            ],
        )
        .unwrap();
        let report = optimize(&c).unwrap();
        assert!(report.circuit.is_empty());
        assert!(report.equivalence.is_equivalent());
    }

    #[test]
    fn stats_removed_is_saturating() {
        let stats = OptimizationStats {
            original_ops: 2,
            optimized_ops: 5,
            ..OptimizationStats::default()
        };
        assert_eq!(stats.removed(), 0);
    }
}
