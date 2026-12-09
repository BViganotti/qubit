//! Independent unitary equivalence checking for small circuits.
//!
//! The checker builds the full `2^n x 2^n` unitary by simulating every basis
//! input with the core engine, then compares two unitaries up to a global
//! phase. It is intentionally limited to 8 qubits and to circuits without
//! measurement, reset or other non-unitary operations. Larger circuits return
//! an explicit [`Equivalence::Unsupported`] instead of a guessed answer.

use qubit_core::{
    Circuit, CircuitOp, Complex, CoreError, CoreResult, StateVector,
};

/// Default maximum qubits for full unitary comparison.
pub const MAX_EQUIV_QUBITS: usize = 8;

/// Result of an equivalence check.
#[derive(Clone, Debug, PartialEq)]
pub enum Equivalence {
    /// Unitaries agree up to a global phase.
    Equivalent {
        /// Worst absolute entry error.
        max_error: f64,
        /// Number of qubits compared.
        qubits: usize,
    },
    /// Unitaries differ beyond tolerance.
    NotEquivalent {
        /// Worst absolute entry error.
        max_error: f64,
        /// Number of qubits compared.
        qubits: usize,
    },
    /// Circuit shape is outside the checker's sound domain.
    Unsupported {
        /// Human-readable reason.
        reason: &'static str,
    },
}

impl Equivalence {
    /// True only for a positive comparison.
    #[must_use]
    pub const fn is_equivalent(&self) -> bool {
        matches!(self, Self::Equivalent { .. })
    }

    /// Short status word for APIs and UI.
    #[must_use]
    pub const fn status(&self) -> &'static str {
        match self {
            Self::Equivalent { .. } => "equivalent",
            Self::NotEquivalent { .. } => "not_equivalent",
            Self::Unsupported { .. } => "unsupported",
        }
    }
}

/// Checks two circuits for unitary equivalence up to a global phase.
pub fn check_equivalence(
    first: &Circuit,
    second: &Circuit,
    max_qubits: usize,
) -> CoreResult<Equivalence> {
    let max_qubits = max_qubits.clamp(1, MAX_EQUIV_QUBITS);
    if first.num_qubits() != second.num_qubits() {
        return Ok(Equivalence::Unsupported {
            reason: "circuits have different qubit counts",
        });
    }
    let qubits = first.num_qubits();
    if qubits > max_qubits {
        return Ok(Equivalence::Unsupported {
            reason: "circuit exceeds equivalence qubit limit",
        });
    }
    if !is_unitary_circuit(first) || !is_unitary_circuit(second) {
        return Ok(Equivalence::Unsupported {
            reason: "circuit contains measurement or reset",
        });
    }
    let a = unitary(first)?;
    let b = unitary(second)?;
    Ok(compare(&a, &b, qubits))
}

fn is_unitary_circuit(circuit: &Circuit) -> bool {
    circuit.ops().iter().all(|op| match op {
        CircuitOp::Gate(_) | CircuitOp::Barrier { .. } => true,
        CircuitOp::Measure { .. } | CircuitOp::Reset { .. } => false,
    })
}

fn unitary(circuit: &Circuit) -> CoreResult<Vec<Complex>> {
    let qubits = circuit.num_qubits();
    let side = 1usize << qubits;
    let mut data = vec![Complex::ZERO; side * side];
    for column in 0..side {
        let mut state = StateVector::from_basis(qubits, column)?;
        for op in circuit.ops() {
            match op {
                CircuitOp::Gate(gate) => gate.apply(&mut state)?,
                CircuitOp::Barrier { .. } => {}
                CircuitOp::Measure { .. } | CircuitOp::Reset { .. } => {
                    return Err(CoreError::Internal(
                        "non-unitary operation reached unitary builder",
                    ));
                }
            }
        }
        for row in 0..side {
            let amplitude = state
                .amplitude(row)
                .ok_or(CoreError::Internal("missing unitary amplitude"))?;
            data[row * side + column] = amplitude;
        }
    }
    Ok(data)
}

fn compare(a: &[Complex], b: &[Complex], qubits: usize) -> Equivalence {
    if a.len() != b.len() || a.is_empty() {
        return Equivalence::Unsupported {
            reason: "unitary matrices have incompatible shapes",
        };
    }
    let mut phase = Complex::ONE;
    let mut found = false;
    for (left, right) in a.iter().zip(b) {
        if left.norm_sqr() > 1e-24 {
            let denominator = left.norm_sqr();
            phase = Complex::new(
                (right.re * left.re + right.im * left.im) / denominator,
                (right.im * left.re - right.re * left.im) / denominator,
            );
            found = true;
            break;
        }
    }
    if !found || phase.norm_sqr() < 0.5 {
        return Equivalence::NotEquivalent {
            max_error: f64::INFINITY,
            qubits,
        };
    }
    let mut worst = 0.0_f64;
    for (left, right) in a.iter().zip(b) {
        let difference = (*right - phase.mul(*left)).abs();
        if difference > worst {
            worst = difference;
        }
    }
    if worst <= 1e-9 {
        Equivalence::Equivalent {
            max_error: worst,
            qubits,
        }
    } else {
        Equivalence::NotEquivalent {
            max_error: worst,
            qubits,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qubit_core::GateKind;

    fn circuit(gates: &[(GateKind, Vec<usize>, Vec<f64>)]) -> Circuit {
        let mut circuit = Circuit::new(2, 0).unwrap();
        for (kind, qubits, params) in gates {
            circuit.add_gate(*kind, qubits.clone(), params.clone()).unwrap();
        }
        circuit
    }

    fn check(a: &Circuit, b: &Circuit) -> Equivalence {
        check_equivalence(a, b, MAX_EQUIV_QUBITS).unwrap()
    }

    #[test]
    fn identical_circuits_are_equivalent() {
        let a = circuit(&[
            (GateKind::H, vec![0], vec![]),
            (GateKind::Cx, vec![0, 1], vec![]),
        ]);
        assert!(check(&a, &a).is_equivalent());
    }

    #[test]
    fn cancellation_is_equivalent_to_identity() {
        let a = circuit(&[(GateKind::H, vec![0], vec![]), (GateKind::H, vec![0], vec![])]);
        let b = Circuit::new(2, 0).unwrap();
        let result = check(&a, &b);
        assert!(result.is_equivalent(), "{result:?}");
    }

    #[test]
    fn global_phase_is_ignored() {
        let x = circuit(&[(GateKind::X, vec![0], vec![])]);
        let rx = circuit(&[(GateKind::Rx, vec![0], vec![std::f64::consts::PI])]);
        assert!(check(&x, &rx).is_equivalent());
        let z = circuit(&[(GateKind::Z, vec![0], vec![])]);
        let rz = circuit(&[(GateKind::Rz, vec![0], vec![std::f64::consts::PI])]);
        assert!(check(&z, &rz).is_equivalent());
        let u1 = circuit(&[(GateKind::U1, vec![0], vec![std::f64::consts::PI])]);
        assert!(check(&z, &u1).is_equivalent());
    }

    #[test]
    fn different_unitaries_are_not_equivalent() {
        let x = circuit(&[(GateKind::X, vec![0], vec![])]);
        let y = circuit(&[(GateKind::Y, vec![0], vec![])]);
        assert!(!check(&x, &y).is_equivalent());
        let cx = circuit(&[(GateKind::Cx, vec![0, 1], vec![])]);
        let reversed = circuit(&[(GateKind::Cx, vec![1, 0], vec![])]);
        assert!(!check(&cx, &reversed).is_equivalent());
    }

    #[test]
    fn barriers_are_ignored() {
        let mut a = circuit(&[(GateKind::H, vec![0], vec![])]);
        let b = a.clone();
        a.add_barrier_all().unwrap();
        assert!(check(&a, &b).is_equivalent());
    }

    #[test]
    fn measurements_make_check_unsupported() {
        let mut a = circuit(&[(GateKind::H, vec![0], vec![])]);
        a = Circuit::from_ops(
            2,
            1,
            vec![
                a.ops()[0].clone(),
                CircuitOp::Measure { qubit: 0, cbit: 0 },
            ],
        )
        .unwrap();
        let b = circuit(&[(GateKind::H, vec![0], vec![])]);
        assert!(matches!(
            check(&a, &b),
            Equivalence::Unsupported { .. }
        ));
    }

    #[test]
    fn different_widths_and_large_circuits_are_unsupported() {
        let a = circuit(&[]);
        let mut b = Circuit::new(3, 0).unwrap();
        b.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        assert!(matches!(check(&a, &b), Equivalence::Unsupported { .. }));
        assert!(matches!(
            check_equivalence(&a, &a, 0).unwrap(),
            Equivalence::Unsupported { .. }
        ));
        // A 9-qubit identity is deliberately over the default limit.
        let nine = Circuit::new(9, 0).unwrap();
        assert!(matches!(
            check_equivalence(&nine, &nine, 8).unwrap(),
            Equivalence::Unsupported { .. }
        ));
    }

    #[test]
    fn equivalence_reports_error_bounds() {
        let a = circuit(&[(GateKind::Rx, vec![0], vec![0.25])]);
        let b = circuit(&[(GateKind::Rx, vec![0], vec![0.25 + 1e-6])]);
        match check(&a, &b) {
            Equivalence::NotEquivalent { max_error, .. } => assert!(max_error > 1e-9),
            other => panic!("expected not equivalent, got {other:?}"),
        }
    }

    #[test]
    fn status_words_are_stable() {
        assert_eq!(
            Equivalence::Equivalent {
                max_error: 0.0,
                qubits: 1
            }
            .status(),
            "equivalent"
        );
        assert_eq!(
            Equivalence::NotEquivalent {
                max_error: 1.0,
                qubits: 1
            }
            .status(),
            "not_equivalent"
        );
        assert_eq!(
            Equivalence::Unsupported { reason: "x" }.status(),
            "unsupported"
        );
    }
}
