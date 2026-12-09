//! Single-qubit density-matrix diagnostics.
//!
//! Full density matrices for many qubits are deliberately out of scope. Qubit
//! does provide exact single-qubit reduced states, exact channel application to
//! a 2x2 density matrix, purity, entropy, fidelity and Bloch coordinates. This
//! is enough to validate noise channels without pretending to simulate a full
//! density-matrix backend.

use crate::channels::{Channel, ChannelKind, channel_kraus};
use qubit_core::{Complex, CoreError, CoreResult, StateVector};
use std::fmt;

/// A 2x2 density matrix in row-major form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DensityMatrix {
    entries: [[Complex; 2]; 2],
}

impl DensityMatrix {
    /// Constructs a matrix of finite entries. Physical validity is checked by
    /// [`DensityMatrix::is_valid`], not silently enforced here.
    pub fn new(entries: [[Complex; 2]; 2]) -> CoreResult<Self> {
        if entries.iter().flatten().any(|entry| !entry.is_finite()) {
            return Err(CoreError::NonFinite("density matrix entry"));
        }
        Ok(Self { entries })
    }

    /// The all-zero matrix (useful as an accumulator).
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            entries: [[Complex::ZERO; 2]; 2],
        }
    }

    /// Builds the reduced density matrix of one qubit from a statevector.
    pub fn from_state(state: &StateVector, qubit: usize) -> CoreResult<Self> {
        let entries = state.reduced_density(qubit)?;
        Self::new(entries)
    }

    /// Returns one entry, or `None` when out of range.
    #[must_use]
    pub fn get(&self, row: usize, col: usize) -> Option<Complex> {
        self.entries.get(row).and_then(|line| line.get(col)).copied()
    }

    /// Returns all entries.
    #[must_use]
    pub const fn entries(&self) -> [[Complex; 2]; 2] {
        self.entries
    }

    /// Matrix trace `rho00 + rho11`.
    #[must_use]
    pub fn trace(&self) -> Complex {
        self.entries[0][0] + self.entries[1][1]
    }

    /// Trace is within `eps` of one.
    #[must_use]
    pub fn is_normalized(&self, eps: f64) -> bool {
        (self.trace() - Complex::ONE).abs() <= eps
    }

    /// Hermiticity check with absolute tolerance.
    #[must_use]
    pub fn is_hermitian(&self, eps: f64) -> bool {
        self.entries[0][1].approx_eq(self.entries[1][0].conj(), eps)
            && (self.entries[0][0].im).abs() <= eps
            && (self.entries[1][1].im).abs() <= eps
    }

    /// Determinant of the 2x2 matrix.
    #[must_use]
    pub fn determinant(&self) -> Complex {
        self.entries[0][0] * self.entries[1][1] - self.entries[0][1] * self.entries[1][0]
    }

    /// Eigenvalues of a Hermitian matrix, clamped against tiny negative noise.
    #[must_use]
    pub fn eigenvalues(&self) -> [f64; 2] {
        let trace = self.trace().re;
        let determinant = self.determinant().re;
        let discriminant = (trace * trace - 4.0 * determinant).max(0.0);
        let root = discriminant.sqrt();
        [
            (trace + root) / 2.0,
            (trace - root) / 2.0,
        ]
    }

    /// Positive-semidefinite check.
    #[must_use]
    pub fn is_positive_semidefinite(&self, eps: f64) -> bool {
        let eigenvalues = self.eigenvalues();
        eigenvalues[0] >= -eps && eigenvalues[1] >= -eps
    }

    /// Full physical-state check: finite, Hermitian, trace one, PSD.
    #[must_use]
    pub fn is_valid(&self, eps: f64) -> bool {
        self.is_hermitian(eps)
            && self.is_normalized(eps)
            && self.is_positive_semidefinite(eps)
    }

    /// Purity `Tr(rho^2)`, in `[0, 1]` for valid states.
    #[must_use]
    pub fn purity(&self) -> f64 {
        // For a Hermitian 2x2 matrix, Tr(rho^2) = rho00^2 + rho11^2 + 2|rho01|^2.
        self.entries[0][0].re * self.entries[0][0].re
            + self.entries[1][1].re * self.entries[1][1].re
            + 2.0 * self.entries[0][1].norm_sqr()
    }

    /// Von Neumann entropy in bits.
    #[must_use]
    pub fn entropy(&self) -> f64 {
        self.eigenvalues()
            .iter()
            .filter(|lambda| **lambda > 1e-15)
            .map(|lambda| -lambda * lambda.log2())
            .sum()
    }

    /// Fidelity with the pure state `|0>`: `<0|rho|0> = rho00`.
    #[must_use]
    pub fn fidelity_zero(&self) -> f64 {
        self.entries[0][0].re
    }

    /// L1 coherence `2 |rho01|`.
    #[must_use]
    pub fn coherence(&self) -> f64 {
        2.0 * self.entries[0][1].abs()
    }

    /// Bloch vector `[x, y, z]`.
    #[must_use]
    pub fn bloch_vector(&self) -> [f64; 3] {
        let rho01 = self.entries[0][1];
        [
            2.0 * rho01.re,
            -2.0 * rho01.im,
            self.entries[0][0].re - self.entries[1][1].re,
        ]
    }

    /// Mixedness `1 - purity`.
    #[must_use]
    pub fn mixedness(&self) -> f64 {
        1.0 - self.purity()
    }
}

impl Default for DensityMatrix {
    fn default() -> Self {
        Self {
            entries: [
                [Complex::ONE, Complex::ZERO],
                [Complex::ZERO, Complex::ZERO],
            ],
        }
    }
}

impl fmt::Display for DensityMatrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DensityMatrix(trace={}, purity={:.6})", self.trace(), self.purity())
    }
}

/// Builds the reduced density matrix of one qubit.
pub fn reduced_density(state: &StateVector, qubit: usize) -> CoreResult<DensityMatrix> {
    DensityMatrix::from_state(state, qubit)
}

/// Applies a channel exactly to a 2x2 density matrix: `sum K rho K^dag`.
pub fn apply_channel_to_density(
    rho: &DensityMatrix,
    channel: Channel,
) -> CoreResult<DensityMatrix> {
    let kraus = channel_kraus(channel)?;
    let mut result = DensityMatrix::zero();
    for operator in kraus.operators() {
        let data = operator.data();
        let k = [
            [data[0], data[1]],
            [data[2], data[3]],
        ];
        let k_dag = [
            [k[0][0].conj(), k[1][0].conj()],
            [k[0][1].conj(), k[1][1].conj()],
        ];
        let temp = mat_mul(&k, &rho.entries);
        let product = mat_mul(&temp, &k_dag);
        for row in 0..2 {
            for col in 0..2 {
                result.entries[row][col] += product[row][col];
            }
        }
    }
    if !result.trace().is_finite() {
        return Err(CoreError::NonFinite("channel density trace"));
    }
    DensityMatrix::new(result.entries)
}

fn mat_mul(a: &[[Complex; 2]; 2], b: &[[Complex; 2]; 2]) -> [[Complex; 2]; 2] {
    let mut out = [[Complex::ZERO; 2]; 2];
    for (row, line) in out.iter_mut().enumerate() {
        for (col, slot) in line.iter_mut().enumerate() {
            *slot = a[row][0] * b[0][col] + a[row][1] * b[1][col];
        }
    }
    out
}

/// Trace-preservation error `max |sum K^dag K - I|`.
pub fn trace_preservation_error(channel: Channel) -> CoreResult<f64> {
    Ok(channel.kraus()?.completeness_error())
}

/// Summary diagnostics for one channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelDiagnostics {
    /// Channel family.
    pub kind: ChannelKind,
    /// Configured probability.
    pub probability: f64,
    /// Number of Kraus operators.
    pub kraus_count: usize,
    /// Maximum deviation from trace preservation.
    pub trace_error: f64,
    /// True when within `1e-9`.
    pub trace_preserving: bool,
}

/// Computes channel diagnostics.
pub fn diagnose_channel(channel: Channel) -> CoreResult<ChannelDiagnostics> {
    let kraus = channel_kraus(channel)?;
    let trace_error = kraus.completeness_error();
    Ok(ChannelDiagnostics {
        kind: channel.kind,
        probability: channel.probability,
        kraus_count: kraus.len(),
        trace_error,
        trace_preserving: trace_error <= 1e-9,
    })
}

/// Convenience: apply a channel to a |0> density matrix and return the result.
pub fn channel_on_zero(channel: Channel) -> CoreResult<DensityMatrix> {
    apply_channel_to_density(&DensityMatrix::default(), channel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channels::{Channel, ChannelKind};
    use qubit_core::Rng;

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-12, "expected {b}, got {a}");
    }

    #[test]
    fn zero_state_density_is_valid() {
        let rho = DensityMatrix::default();
        assert!(rho.is_valid(1e-12));
        approx(rho.purity(), 1.0);
        approx(rho.entropy(), 0.0);
        approx(rho.fidelity_zero(), 1.0);
        assert_eq!(rho.bloch_vector(), [0.0, 0.0, 1.0]);
        assert_eq!(rho.get(0, 0), Some(Complex::ONE));
        assert_eq!(rho.get(2, 0), None);
        assert!((rho.trace() - Complex::ONE).abs() < 1e-12);
        assert!(format!("{rho}").starts_with("DensityMatrix(trace=1"));
    }

    #[test]
    fn superposed_state_has_expected_bloch_vector() {
        let mut state = StateVector::new(1).unwrap();
        let h = 1.0 / 2f64.sqrt();
        state
            .apply_1q(
                0,
                &[
                    Complex::real(h),
                    Complex::real(h),
                    Complex::real(h),
                    Complex::real(-h),
                ],
            )
            .unwrap();
        let rho = DensityMatrix::from_state(&state, 0).unwrap();
        assert!(rho.is_valid(1e-12));
        approx(rho.bloch_vector()[0], 1.0);
        approx(rho.bloch_vector()[2], 0.0);
        approx(rho.coherence(), 1.0);
    }

    #[test]
    fn y_state_bloch_sign() {
        let mut state = StateVector::new(1).unwrap();
        state
            .apply_1q(
                0,
                &[
                    Complex::real(1.0 / 2f64.sqrt()),
                    Complex::imaginary(1.0 / 2f64.sqrt()),
                    Complex::imaginary(1.0 / 2f64.sqrt()),
                    Complex::real(1.0 / 2f64.sqrt()),
                ],
            )
            .unwrap();
        let rho = DensityMatrix::from_state(&state, 0).unwrap();
        approx(rho.bloch_vector()[1], 1.0);
    }

    #[test]
    fn bit_flip_produces_classical_mixture() {
        let channel = Channel::new(ChannelKind::BitFlip, 0.25).unwrap();
        let rho = channel_on_zero(channel).unwrap();
        assert!(rho.is_valid(1e-12));
        approx(rho.get(0, 0).unwrap().re, 0.75);
        approx(rho.get(1, 1).unwrap().re, 0.25);
        approx(rho.get(0, 1).unwrap().abs(), 0.0);
        approx(rho.purity(), 0.75 * 0.75 + 0.25 * 0.25);
        assert!(rho.entropy() > 0.0);
    }

    #[test]
    fn phase_flip_flips_coherence() {
        let mut state = StateVector::new(1).unwrap();
        let h = 1.0 / 2f64.sqrt();
        state
            .apply_1q(
                0,
                &[
                    Complex::real(h),
                    Complex::real(h),
                    Complex::real(h),
                    Complex::real(-h),
                ],
            )
            .unwrap();
        let rho = DensityMatrix::from_state(&state, 0).unwrap();
        let flipped = apply_channel_to_density(
            &rho,
            Channel::new(ChannelKind::PhaseFlip, 1.0).unwrap(),
        )
        .unwrap();
        assert!(flipped.is_valid(1e-12));
        approx(flipped.get(0, 1).unwrap().re, -0.5);
        approx(flipped.purity(), 1.0);
    }

    #[test]
    fn full_depolarizing_yields_maximally_mixed_state() {
        let rho = channel_on_zero(Channel::new(ChannelKind::Depolarizing, 1.0).unwrap()).unwrap();
        assert!(rho.is_valid(1e-12));
        approx(rho.get(0, 0).unwrap().re, 0.5);
        approx(rho.get(1, 1).unwrap().re, 0.5);
        approx(rho.purity(), 0.5);
        approx(rho.entropy(), 1.0);
        assert_eq!(rho.bloch_vector(), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn amplitude_damping_reaches_ground_state() {
        let excited = DensityMatrix::new([
            [Complex::ZERO, Complex::ZERO],
            [Complex::ZERO, Complex::ONE],
        ])
        .unwrap();
        let rho = apply_channel_to_density(
            &excited,
            Channel::new(ChannelKind::AmplitudeDamping, 1.0).unwrap(),
        )
        .unwrap();
        assert!(rho.is_valid(1e-12));
        approx(rho.get(0, 0).unwrap().re, 1.0);
        approx(rho.get(1, 1).unwrap().re, 0.0);
    }

    #[test]
    fn partial_amplitude_damping_is_trace_preserving() {
        let excited = DensityMatrix::new([
            [Complex::ZERO, Complex::ZERO],
            [Complex::ZERO, Complex::ONE],
        ])
        .unwrap();
        for p in [0.0, 0.1, 0.5, 0.9, 1.0] {
            let rho = apply_channel_to_density(
                &excited,
                Channel::new(ChannelKind::AmplitudeDamping, p).unwrap(),
            )
            .unwrap();
            assert!(rho.is_valid(1e-12));
            assert!(rho.is_normalized(1e-12));
            approx(rho.purity(), 1.0 - 2.0 * p + 2.0 * p * p);
        }
    }

    #[test]
    fn trace_error_is_zero_for_all_channels() {
        for kind in [
            ChannelKind::BitFlip,
            ChannelKind::PhaseFlip,
            ChannelKind::Depolarizing,
            ChannelKind::AmplitudeDamping,
        ] {
            for p in [0.0, 0.2, 0.7, 1.0] {
                let channel = Channel::new(kind, p).unwrap();
                let error = trace_preservation_error(channel).unwrap();
                assert!(error <= 1e-12, "{kind} p={p}: {error}");
                let diagnostics = diagnose_channel(channel).unwrap();
                assert!(diagnostics.trace_preserving);
                assert!(diagnostics.kraus_count >= 2);
                assert_eq!(diagnostics.kind, kind);
                approx(diagnostics.probability, p);
            }
        }
    }

    #[test]
    fn invalid_density_matrix_is_rejected() {
        assert!(DensityMatrix::new([
            [Complex::new(f64::NAN, 0.0), Complex::ZERO],
            [Complex::ZERO, Complex::ONE]
        ])
        .is_err());
        let non_physical = DensityMatrix::new([
            [Complex::real(2.0), Complex::ZERO],
            [Complex::ZERO, Complex::real(-1.0)],
        ])
        .unwrap();
        assert!(!non_physical.is_valid(1e-9));
        assert!(!non_physical.is_positive_semidefinite(1e-9));
        assert!(non_physical.is_normalized(1e-9));
    }

    #[test]
    fn warm_start_does_not_panic_for_invalid_state_qubit() {
        let state = StateVector::new(1).unwrap();
        assert!(DensityMatrix::from_state(&state, 9).is_err());
    }

    #[test]
    fn mixedness_and_coherence_edges() {
        let rho = DensityMatrix::default();
        approx(rho.mixedness(), 0.0);
        approx(rho.coherence(), 0.0);
        let mut rng = Rng::new(2);
        let mut state = StateVector::new(1).unwrap();
        state
            .apply_1q(
                0,
                &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO],
            )
            .unwrap();
        let _ = rng.next_u64();
        let rho = DensityMatrix::from_state(&state, 0).unwrap();
        approx(rho.fidelity_zero(), 0.0);
        assert!(rho.is_valid(1e-12));
    }
}
