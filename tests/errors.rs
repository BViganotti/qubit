//! Error-surface tests: typed failures, bounds and messages.

use qubit_core::{Circuit, CoreError, Gate, GateKind, StateVector};

#[test]
fn statevector_errors_are_typed_and_displayable() {
    let error = StateVector::new(0).unwrap_err();
    assert!(matches!(error, CoreError::QubitCount { .. }));
    assert!(!error.to_string().is_empty());
    let error = StateVector::from_amplitudes(2, vec![qubit_core::Complex::ONE; 3]).unwrap_err();
    assert!(matches!(error, CoreError::StateLength { .. }));
    let error = StateVector::from_amplitudes(
        1,
        vec![qubit_core::Complex::ZERO, qubit_core::Complex::ZERO],
    )
    .unwrap_err();
    assert!(matches!(error, CoreError::ZeroNorm));
    let error = StateVector::new(21).unwrap_err();
    assert!(matches!(error, CoreError::QubitCount { .. }));
}

#[test]
fn circuit_and_gate_errors_are_rejected() {
    let mut circuit = Circuit::new(2, 1).unwrap();
    assert!(circuit.add_gate(GateKind::Cx, vec![0, 0], vec![]).is_err());
    assert!(circuit.add_measure(2, 0).is_err());
    assert!(circuit.add_measure(0, 1).is_err());
    assert!(circuit.add_reset(9).is_err());
    assert!(Gate::new(GateKind::Cx, vec![0], vec![]).is_err());
    assert!(Gate::new(GateKind::Rx, vec![0], vec![f64::NAN]).is_err());
    assert!(Gate::new(GateKind::H, vec![0], vec![1.0]).is_err());
    let mut state = StateVector::new(1).unwrap();
    assert!(state
        .apply_matrix(&[0], &[qubit_core::Complex::ONE])
        .is_err());
    assert!(state.apply_1q(0, &[qubit_core::Complex::ONE; 4]).is_ok());
}
