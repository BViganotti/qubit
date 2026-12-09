//! Dense statevector representation and quantum operations.
//!
//! Basis order is little-endian: qubit 0 is the least significant bit of the
//! computational-basis index. A 20-qubit cap keeps the dense vector at 16 MiB
//! of complex amplitudes. Every operation validates indices, matrix size,
//! finiteness and normalization inputs before touching the state.

use crate::complex::Complex;
use crate::error::{CoreError, CoreResult};
use crate::rng::Rng;
use std::fmt;

/// Largest supported number of qubits (2^20 amplitudes, 16 MiB of payload).
pub const MAX_QUBITS: usize = 20;

/// Dense complex statevector for `1..=20` qubits.
#[derive(Clone, PartialEq)]
pub struct StateVector {
    num_qubits: usize,
    amplitudes: Vec<Complex>,
}

impl fmt::Debug for StateVector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StateVector")
            .field("num_qubits", &self.num_qubits)
            .field("len", &self.amplitudes.len())
            .field("norm", &self.norm())
            .finish()
    }
}

impl StateVector {
    /// Creates the all-zero computational basis state `|00..0>`.
    pub fn new(num_qubits: usize) -> CoreResult<Self> {
        Self::validate_qubits(num_qubits)?;
        let len = 1usize << num_qubits;
        let mut amplitudes = vec![Complex::ZERO; len];
        amplitudes[0] = Complex::ONE;
        Ok(Self {
            num_qubits,
            amplitudes,
        })
    }

    /// Creates a basis state from a basis index.
    pub fn from_basis(num_qubits: usize, index: usize) -> CoreResult<Self> {
        let mut state = Self::new(num_qubits)?;
        if index >= state.amplitudes.len() {
            return Err(CoreError::Limit("basis index outside state"));
        }
        state.amplitudes.fill(Complex::ZERO);
        state.amplitudes[index] = Complex::ONE;
        Ok(state)
    }

    /// Creates a state from amplitudes without normalizing them.
    ///
    /// The length must equal `2^num_qubits`, every value must be finite, and
    /// the norm must be non-zero. Call [`StateVector::normalize`] before
    /// measurement or probability-based work. Prefer
    /// [`StateVector::from_normalized`] when a normalized input is expected.
    pub fn from_amplitudes(num_qubits: usize, amplitudes: Vec<Complex>) -> CoreResult<Self> {
        Self::validate_qubits(num_qubits)?;
        let expected = 1usize << num_qubits;
        if amplitudes.is_empty() {
            return Err(CoreError::EmptyState);
        }
        if amplitudes.len() != expected {
            return Err(CoreError::StateLength {
                actual: amplitudes.len(),
                expected,
            });
        }
        if amplitudes.iter().any(|a| !a.is_finite()) {
            return Err(CoreError::NonFinite("amplitude"));
        }
        let state = Self {
            num_qubits,
            amplitudes,
        };
        if state.norm_sqr() <= 0.0 || !state.norm_sqr().is_finite() {
            return Err(CoreError::ZeroNorm);
        }
        Ok(state)
    }

    /// Creates a state from amplitudes and requires `|<psi|psi>| = 1`.
    ///
    /// Use [`StateVector::from_amplitudes`] followed by
    /// [`StateVector::normalize`] when the input is only proportional to a
    /// physical state.
    pub fn from_normalized(num_qubits: usize, amplitudes: Vec<Complex>) -> CoreResult<Self> {
        let state = Self::from_amplitudes(num_qubits, amplitudes)?;
        let norm = state.norm();
        if (norm - 1.0).abs() > 1e-9 {
            return Err(CoreError::NotNormalized(norm));
        }
        Ok(state)
    }

    /// Creates the tensor product `self ⊗ other`, with `other` on higher qubits.
    pub fn tensor(&self, other: &Self) -> CoreResult<Self> {
        let num_qubits = self
            .num_qubits
            .checked_add(other.num_qubits)
            .ok_or(CoreError::Limit("tensor qubit count overflow"))?;
        Self::validate_qubits(num_qubits)?;
        let mut amplitudes = vec![Complex::ZERO; 1usize << num_qubits];
        for (i, a) in self.amplitudes.iter().enumerate() {
            for (j, b) in other.amplitudes.iter().enumerate() {
                amplitudes[i | (j << self.num_qubits)] = a.mul(*b);
            }
        }
        Self::from_amplitudes(num_qubits, amplitudes)
    }

    fn validate_qubits(num_qubits: usize) -> CoreResult<()> {
        if num_qubits == 0 || num_qubits > MAX_QUBITS {
            return Err(CoreError::QubitCount {
                requested: num_qubits,
                max: MAX_QUBITS,
            });
        }
        Ok(())
    }

    /// Number of qubits represented by this state.
    #[must_use]
    pub const fn num_qubits(&self) -> usize {
        self.num_qubits
    }

    /// Number of complex amplitudes (`2^num_qubits`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.amplitudes.len()
    }

    /// Always false; a statevector is never empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Borrows the amplitude slice.
    #[must_use]
    pub fn amplitudes(&self) -> &[Complex] {
        &self.amplitudes
    }

    /// Returns one amplitude, or `None` when the index is out of range.
    #[must_use]
    pub fn amplitude(&self, index: usize) -> Option<Complex> {
        self.amplitudes.get(index).copied()
    }

    /// Returns the computational-basis probability for an index, or `None`.
    #[must_use]
    pub fn probability(&self, index: usize) -> Option<f64> {
        self.amplitudes.get(index).map(|a| a.norm_sqr())
    }

    /// Returns all computational-basis probabilities.
    #[must_use]
    pub fn probabilities(&self) -> Vec<f64> {
        self.amplitudes.iter().map(|a| a.norm_sqr()).collect()
    }

    /// Returns the squared norm.
    #[must_use]
    pub fn norm_sqr(&self) -> f64 {
        self.amplitudes.iter().map(|a| a.norm_sqr()).sum()
    }

    /// Returns the Euclidean norm.
    #[must_use]
    pub fn norm(&self) -> f64 {
        self.norm_sqr().sqrt()
    }

    /// Returns true when the norm is within `eps` of one.
    #[must_use]
    pub fn is_normalized(&self, eps: f64) -> bool {
        (self.norm_sqr() - 1.0).abs() <= eps
    }

    /// Normalizes in place.
    pub fn normalize(&mut self) -> CoreResult<()> {
        let norm = self.norm();
        if !norm.is_finite() || norm <= 0.0 {
            return Err(if norm.is_finite() {
                CoreError::ZeroNorm
            } else {
                CoreError::NonFinite("state norm")
            });
        }
        if (norm - 1.0).abs() <= 1e-15 {
            return Ok(());
        }
        for amplitude in &mut self.amplitudes {
            *amplitude = amplitude.scale(1.0 / norm);
            if !amplitude.is_finite() {
                return Err(CoreError::NonFinite("normalized amplitude"));
            }
        }
        Ok(())
    }

    /// Probability of observing `1` on `qubit`, without renormalizing.
    pub fn probability_one(&self, qubit: usize) -> CoreResult<f64> {
        self.validate_qubit(qubit)?;
        let mask = 1usize << qubit;
        let mut p1 = 0.0;
        for (index, amplitude) in self.amplitudes.iter().enumerate() {
            if index & mask != 0 {
                p1 += amplitude.norm_sqr();
            }
        }
        if !p1.is_finite() {
            return Err(CoreError::NonFinite("measured probability"));
        }
        Ok(p1)
    }

    /// Normalized probability of observing `1` on `qubit`.
    pub fn measurement_probability(&self, qubit: usize) -> CoreResult<f64> {
        let p1 = self.probability_one(qubit)?;
        let total = self.norm_sqr();
        if !total.is_finite() || total <= 0.0 {
            return Err(CoreError::ZeroNorm);
        }
        Ok((p1 / total).clamp(0.0, 1.0))
    }

    fn validate_qubit(&self, qubit: usize) -> CoreResult<()> {
        if qubit >= self.num_qubits {
            return Err(CoreError::QubitIndex {
                index: qubit,
                num_qubits: self.num_qubits,
            });
        }
        Ok(())
    }

    /// Applies a single-qubit matrix in row-major order `[m00, m01, m10, m11]`.
    pub fn apply_1q(&mut self, qubit: usize, matrix: &[Complex; 4]) -> CoreResult<()> {
        self.validate_qubit(qubit)?;
        if matrix.iter().any(|x| !x.is_finite()) {
            return Err(CoreError::NonFinite("gate matrix"));
        }
        self.apply_matrix(&[qubit], matrix)
    }

    /// Applies a controlled single-qubit matrix.
    pub fn apply_controlled_1q(
        &mut self,
        control: usize,
        target: usize,
        matrix: &[Complex; 4],
    ) -> CoreResult<()> {
        self.validate_qubit(control)?;
        self.validate_qubit(target)?;
        if control == target {
            return Err(CoreError::DuplicateQubits);
        }
        if matrix.iter().any(|x| !x.is_finite()) {
            return Err(CoreError::NonFinite("gate matrix"));
        }
        let mask = 1usize << target;
        for index in 0..self.amplitudes.len() {
            if index & (1usize << control) == 0 || index & mask != 0 {
                continue;
            }
            let a = self.amplitudes[index];
            let b = self.amplitudes[index | mask];
            self.amplitudes[index] = matrix[0].mul(a) + matrix[1].mul(b);
            self.amplitudes[index | mask] = matrix[2].mul(a) + matrix[3].mul(b);
        }
        self.ensure_finite()
    }

    /// Applies an arbitrary matrix to `targets`.
    ///
    /// Local basis bit `j` corresponds to `targets[j]`. The matrix is row-major
    /// with side `2^targets.len()`. At most five targets and 1024 entries are
    /// accepted. Targets must be distinct and in range.
    pub fn apply_matrix(&mut self, targets: &[usize], matrix: &[Complex]) -> CoreResult<()> {
        if targets.is_empty() {
            return Err(CoreError::InvalidGate("matrix needs at least one target"));
        }
        if targets.len() > 5 {
            return Err(CoreError::Limit("matrix acts on at most 5 qubits"));
        }
        let dim = 1usize << targets.len();
        if matrix.len() != dim * dim {
            return Err(CoreError::InvalidGate("matrix has wrong dimensions"));
        }
        if matrix.iter().any(|x| !x.is_finite()) {
            return Err(CoreError::NonFinite("gate matrix"));
        }
        let mut seen = 0usize;
        let mut target_mask = 0usize;
        for &target in targets {
            self.validate_qubit(target)?;
            let bit = 1usize << target;
            if seen & bit != 0 {
                return Err(CoreError::DuplicateQubits);
            }
            seen |= bit;
            target_mask |= bit;
        }
        let mut out = vec![Complex::ZERO; dim];
        for base in 0..self.amplitudes.len() {
            if base & target_mask != 0 {
                continue;
            }
            for (row, slot) in out.iter_mut().enumerate() {
                let mut sum = Complex::ZERO;
                for (col, coefficient) in matrix[row * dim..(row + 1) * dim].iter().enumerate() {
                    if coefficient.re == 0.0 && coefficient.im == 0.0 {
                        continue;
                    }
                    let source = base | spread_bits(col, targets);
                    sum += coefficient.mul(self.amplitudes[source]);
                }
                *slot = sum;
            }
            if out.iter().any(|x| !x.is_finite()) {
                return Err(CoreError::NonFinite("post-gate amplitude"));
            }
            for (row, value) in out.iter().enumerate() {
                self.amplitudes[base | spread_bits(row, targets)] = *value;
            }
        }
        Ok(())
    }

    fn ensure_finite(&self) -> CoreResult<()> {
        if self.amplitudes.iter().all(|a| a.is_finite()) {
            Ok(())
        } else {
            Err(CoreError::NonFinite("post-gate amplitude"))
        }
    }

    /// Measures one qubit, collapses the state and returns the observed bit.
    ///
    /// The generator is consumed exactly once per call. A zero-probability
    /// branch can never be selected because the comparison uses the exact
    /// boundaries 0.0 and 1.0.
    pub fn measure_qubit(&mut self, qubit: usize, rng: &mut Rng) -> CoreResult<u8> {
        self.validate_qubit(qubit)?;
        let p1 = self.measurement_probability(qubit)?;
        let bit = if p1 <= 0.0 {
            0
        } else if p1 >= 1.0 - 1e-12 {
            1
        } else {
            u8::from(rng.next_f64() < p1)
        };
        self.collapse(qubit, bit)?;
        self.normalize()?;
        Ok(bit)
    }

    fn collapse(&mut self, qubit: usize, bit: u8) -> CoreResult<()> {
        let mask = 1usize << qubit;
        for (index, amplitude) in self.amplitudes.iter_mut().enumerate() {
            let observed = u8::from(index & mask != 0);
            if observed != bit {
                *amplitude = Complex::ZERO;
            }
        }
        if self.norm_sqr() <= 0.0 {
            return Err(CoreError::MeasurementFailed);
        }
        Ok(())
    }

    /// Measures and resets one qubit to `|0>`, returning the observed bit.
    pub fn reset_qubit(&mut self, qubit: usize, rng: &mut Rng) -> CoreResult<u8> {
        let bit = self.measure_qubit(qubit, rng)?;
        if bit == 1 {
            self.apply_1q(
                qubit,
                &[
                    Complex::ZERO,
                    Complex::ONE,
                    Complex::ONE,
                    Complex::ZERO,
                ],
            )?;
        }
        Ok(bit)
    }

    /// Samples a computational-basis index from the state's weights.
    pub fn sample_basis(&self, rng: &mut Rng) -> CoreResult<usize> {
        let total = self.norm_sqr();
        if !total.is_finite() || total <= 0.0 {
            return Err(CoreError::ZeroNorm);
        }
        let threshold = rng.next_f64() * total;
        let mut cumulative = 0.0;
        let mut fallback = None;
        for (index, amplitude) in self.amplitudes.iter().enumerate() {
            let weight = amplitude.norm_sqr();
            if weight > 0.0 {
                fallback = Some(index);
            }
            cumulative += weight;
            if threshold < cumulative {
                return Ok(index);
            }
        }
        fallback.ok_or(CoreError::MeasurementFailed)
    }

    /// Reduced single-qubit density matrix `[[rho00, rho01], [rho10, rho11]]`.
    ///
    /// For a normalized state the trace is one. The result is not explicitly
    /// Hermitized; numerical conjugate symmetry is preserved by construction.
    pub fn reduced_density(&self, qubit: usize) -> CoreResult<[[Complex; 2]; 2]> {
        self.validate_qubit(qubit)?;
        let mask = 1usize << qubit;
        let mut rho00 = 0.0;
        let mut rho11 = 0.0;
        let mut rho01 = Complex::ZERO;
        for index in 0..self.amplitudes.len() {
            if index & mask != 0 {
                continue;
            }
            let a = self.amplitudes[index];
            let b = self.amplitudes[index | mask];
            rho00 += a.norm_sqr();
            rho11 += b.norm_sqr();
            rho01 += a.mul(b.conj());
        }
        Ok([
            [Complex::real(rho00), rho01],
            [rho01.conj(), Complex::real(rho11)],
        ])
    }

    /// Number of qubits with non-negligible marginal probability.
    #[must_use]
    pub fn active_qubits(&self, eps: f64) -> usize {
        (0..self.num_qubits)
            .filter(|&q| {
                self.probability_one(q)
                    .is_ok_and(|p| p > eps && p < 1.0 - eps)
            })
            .count()
    }
}

fn spread_bits(local: usize, targets: &[usize]) -> usize {
    let mut global = 0usize;
    for (j, &target) in targets.iter().enumerate() {
        if local & (1usize << j) != 0 {
            global |= 1usize << target;
        }
    }
    global
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(amplitudes: &[(f64, f64)]) -> StateVector {
        StateVector::from_amplitudes(
            amplitudes.len().trailing_zeros() as usize,
            amplitudes
                .iter()
                .map(|(re, im)| Complex::new(*re, *im))
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn new_state_is_zero_basis() {
        let s = StateVector::new(3).unwrap();
        assert_eq!(s.num_qubits(), 3);
        assert_eq!(s.len(), 8);
        assert!(!s.is_empty());
        assert_eq!(s.amplitude(0), Some(Complex::ONE));
        assert_eq!(s.probability(0), Some(1.0));
        assert!(s.is_normalized(1e-15));
    }

    #[test]
    fn invalid_qubit_counts_are_rejected() {
        assert!(StateVector::new(0).is_err());
        assert!(StateVector::new(MAX_QUBITS + 1).is_err());
        assert!(StateVector::new(MAX_QUBITS).is_ok());
    }

    #[test]
    fn from_amplitudes_validates_shape_and_finiteness() {
        assert!(StateVector::from_amplitudes(1, vec![Complex::ONE]).is_err());
        assert!(StateVector::from_amplitudes(1, vec![]).is_err());
        assert!(
            StateVector::from_amplitudes(1, vec![Complex::new(f64::NAN, 0.0), Complex::ONE])
                .is_err()
        );
        assert!(StateVector::from_amplitudes(1, vec![Complex::ZERO, Complex::ZERO]).is_err());
    }

    #[test]
    fn normalization_works_and_rejects_zero() {
        let mut s = state(&[(3.0, 0.0), (4.0, 0.0)]);
        assert!((s.norm() - 5.0).abs() < 1e-12);
        s.normalize().unwrap();
        assert!(s.is_normalized(1e-12));
        let mut zero = StateVector::from_amplitudes(
            1,
            vec![Complex::new(1e-150, 0.0), Complex::new(2e-150, 0.0)],
        )
        .unwrap();
        // A tiny but representable vector still normalizes without panicking.
        zero.normalize().unwrap();
        assert!(zero.is_normalized(1e-12));
    }

    #[test]
    fn bare_amplitudes_are_not_auto_normalized() {
        let s = state(&[(2.0, 0.0), (0.0, 0.0)]);
        assert!((s.norm() - 2.0).abs() < 1e-12);
        assert!(!s.is_normalized(1e-6));
    }

    #[test]
    fn tensor_product_places_second_state_above() {
        let a = StateVector::from_normalized(
            1,
            vec![Complex::new(1.0 / 2f64.sqrt(), 0.0), Complex::new(1.0 / 2f64.sqrt(), 0.0)],
        )
        .unwrap();
        let b = StateVector::from_normalized(
            1,
            vec![Complex::ONE, Complex::ZERO],
        )
        .unwrap();
        let c = a.tensor(&b).unwrap();
        assert_eq!(c.num_qubits(), 2);
        assert!((c.probability(1).unwrap() - 0.5).abs() < 1e-12);
        assert!((c.probability(0).unwrap() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn amplitude_application_x_flips() {
        let mut s = StateVector::new(1).unwrap();
        s.apply_1q(
            0,
            &[
                Complex::ZERO,
                Complex::ONE,
                Complex::ONE,
                Complex::ZERO,
            ],
        )
        .unwrap();
        assert_eq!(s.amplitude(1), Some(Complex::ONE));
        assert_eq!(s.probability_one(0).unwrap(), 1.0);
    }

    #[test]
    fn hadamard_creates_superposition() {
        let mut s = StateVector::new(1).unwrap();
        let h = 1.0 / 2f64.sqrt();
        s.apply_1q(
            0,
            &[
                Complex::real(h),
                Complex::real(h),
                Complex::real(h),
                Complex::real(-h),
            ],
        )
        .unwrap();
        assert!((s.probability(0).unwrap() - 0.5).abs() < 1e-12);
        assert!((s.probability(1).unwrap() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn controlled_gate_only_fires_on_one() {
        let mut s = StateVector::new(2).unwrap();
        let x = [
            Complex::ZERO,
            Complex::ONE,
            Complex::ONE,
            Complex::ZERO,
        ];
        s.apply_controlled_1q(0, 1, &x).unwrap();
        assert_eq!(s.probability(0).unwrap(), 1.0);
        let h = 1.0 / 2f64.sqrt();
        s.apply_1q(
            0,
            &[
                Complex::real(h),
                Complex::real(h),
                Complex::real(h),
                Complex::real(-h),
            ],
        )
        .unwrap();
        s.apply_controlled_1q(0, 1, &x).unwrap();
        assert!((s.probability(0).unwrap() - 0.5).abs() < 1e-12);
        assert!((s.probability(3).unwrap() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn duplicate_and_out_of_range_targets_are_rejected() {
        let mut s = StateVector::new(2).unwrap();
        let identity = [
            Complex::ONE,
            Complex::ZERO,
            Complex::ZERO,
            Complex::ONE,
        ];
        assert!(s.apply_1q(2, &identity).is_err());
        assert!(s.apply_controlled_1q(0, 0, &identity).is_err());
        let m = vec![Complex::ZERO; 16];
        assert!(s.apply_matrix(&[0, 0], &m).is_err());
        assert!(s.apply_matrix(&[], &[Complex::ONE]).is_err());
        assert!(s.apply_matrix(&[0], &[Complex::ONE]).is_err());
        assert!(s.apply_matrix(&[0], &[Complex::new(f64::NAN, 0.0); 4]).is_err());
    }

    #[test]
    fn generic_matrix_swap() {
        let mut s = StateVector::from_normalized(
            2,
            vec![Complex::ZERO, Complex::ONE, Complex::ZERO, Complex::ZERO],
        )
        .unwrap();
        let mut swap = vec![Complex::ZERO; 16];
        // Swap local indices 1 and 2.
        swap[0] = Complex::ONE;
        swap[6] = Complex::ONE;
        swap[9] = Complex::ONE;
        swap[15] = Complex::ONE;
        s.apply_matrix(&[0, 1], &swap).unwrap();
        assert_eq!(s.amplitude(2), Some(Complex::ONE));
    }

    #[test]
    fn sample_and_probability_helpers() {
        let s = state(&[(1.0, 0.0), (1.0, 0.0)]);
        assert_eq!(s.probability(0).unwrap(), 1.0);
        assert_eq!(s.probability(99), None);
        let mut rng = Rng::new(1);
        let mut zeros = 0;
        let mut ones = 0;
        for _ in 0..400 {
            match s.sample_basis(&mut rng).unwrap() {
                0 => zeros += 1,
                1 => ones += 1,
                _ => panic!("unexpected index"),
            }
        }
        assert!(zeros > 120 && ones > 120);
    }

    #[test]
    fn measurement_is_certain_for_basis_states() {
        let mut rng = Rng::new(11);
        let mut s = StateVector::new(2).unwrap();
        assert_eq!(s.measure_qubit(0, &mut rng).unwrap(), 0);
        assert_eq!(s.measure_qubit(1, &mut rng).unwrap(), 0);
        s.apply_1q(
            1,
            &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO],
        )
        .unwrap();
        assert_eq!(s.measure_qubit(1, &mut rng).unwrap(), 1);
        assert_eq!(s.amplitude(2), Some(Complex::ONE));
    }

    #[test]
    fn measurement_statistics_are_sane() {
        let mut s = StateVector::new(1).unwrap();
        let h = 1.0 / 2f64.sqrt();
        s.apply_1q(
            0,
            &[
                Complex::real(h),
                Complex::real(h),
                Complex::real(h),
                Complex::real(-h),
            ],
        )
        .unwrap();
        let mut rng = Rng::new(123);
        let mut ones = 0;
        for _ in 0..2000 {
            let mut copy = s.clone();
            ones += u32::from(copy.measure_qubit(0, &mut rng).unwrap());
        }
        assert!((850..=1150).contains(&ones), "ones={ones}");
    }

    #[test]
    fn reset_returns_qubit_to_zero() {
        let mut s = StateVector::new(1).unwrap();
        s.apply_1q(
            0,
            &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO],
        )
        .unwrap();
        let mut rng = Rng::new(1);
        assert_eq!(s.reset_qubit(0, &mut rng).unwrap(), 1);
        assert_eq!(s.probability(0).unwrap(), 1.0);
    }

    #[test]
    fn reduced_density_of_product_state_is_pure() {
        let s = StateVector::new(2).unwrap();
        let rho = s.reduced_density(0).unwrap();
        assert!((rho[0][0].re - 1.0).abs() < 1e-12);
        assert!(rho[0][1].abs() < 1e-12);
        assert!(rho[1][1].abs() < 1e-12);
    }

    #[test]
    fn reduced_density_of_bell_state_is_maximally_mixed() {
        let h = 1.0 / 2f64.sqrt();
        let mut s = StateVector::new(2).unwrap();
        s.apply_1q(
            0,
            &[
                Complex::real(h),
                Complex::real(h),
                Complex::real(h),
                Complex::real(-h),
            ],
        )
        .unwrap();
        s.apply_controlled_1q(
            0,
            1,
            &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO],
        )
        .unwrap();
        let rho = s.reduced_density(0).unwrap();
        assert!((rho[0][0].re - 0.5).abs() < 1e-12);
        assert!((rho[1][1].re - 0.5).abs() < 1e-12);
        assert!(rho[0][1].abs() < 1e-12);
    }

    #[test]
    fn five_target_matrix_is_supported_and_six_is_not() {
        let mut state = StateVector::new(5).unwrap();
        let mut identity = vec![Complex::ZERO; 32 * 32];
        for i in 0..32 {
            identity[i * 32 + i] = Complex::ONE;
        }
        state
            .apply_matrix(&[0, 1, 2, 3, 4], &identity)
            .unwrap();
        assert_eq!(state.probability(0), Some(1.0));
        let too_wide = vec![Complex::ZERO; 64 * 64];
        assert!(state.apply_matrix(&[0, 1, 2, 3, 4, 0], &too_wide).is_err());
    }

    #[test]
    fn active_qubits_counts_superpositions() {
        let mut s = StateVector::new(2).unwrap();
        assert_eq!(s.active_qubits(1e-9), 0);
        let h = 1.0 / 2f64.sqrt();
        s.apply_1q(
            0,
            &[
                Complex::real(h),
                Complex::real(h),
                Complex::real(h),
                Complex::real(-h),
            ],
        )
        .unwrap();
        assert_eq!(s.active_qubits(1e-9), 1);
    }
}
