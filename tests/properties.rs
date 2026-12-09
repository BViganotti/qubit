//! Additional property-style tests built on explicit, deterministic generators.

mod common;

use qubit_core::{Complex, StateVector};

#[test]
fn tensor_product_matches_kronecker_reference() {
    let a = StateVector::from_normalized(
        2,
        vec![
            Complex::new(0.6, 0.0),
            Complex::new(0.0, 0.8),
            Complex::ZERO,
            Complex::ZERO,
        ],
    )
    .unwrap();
    let b = StateVector::from_normalized(
        1,
        vec![
            Complex::new(1.0 / 2f64.sqrt(), 0.0),
            Complex::new(0.0, -1.0 / 2f64.sqrt()),
        ],
    )
    .unwrap();
    let combined = a.tensor(&b).unwrap();
    for i in 0..a.len() {
        for j in 0..b.len() {
            let expected = a.amplitude(i).unwrap() * b.amplitude(j).unwrap();
            let actual = combined.amplitude(i | (j << a.num_qubits())).unwrap();
            assert!((actual - expected).abs() <= 1e-12);
        }
    }
    assert!((combined.norm() - 1.0).abs() <= 1e-12);
}
