//! Gate catalogue, gate matrices and unitarity checks.
//!
//! Matrices are row-major. Gate qubit lists are ordered: for `CX` the control
//! comes first, for `CCX` the two controls precede the target. The statevector
//! application routine interprets local bit `j` as `qubits[j]`.

use crate::complex::Complex;
use crate::error::{CoreError, CoreResult};
use crate::state::StateVector;

/// A supported gate name and its fixed arity/parameter shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GateKind {
    /// Identity.
    Id,
    /// Hadamard.
    H,
    /// Pauli X.
    X,
    /// Pauli Y.
    Y,
    /// Pauli Z.
    Z,
    /// Phase sqrt(Z).
    S,
    /// Adjoint of S.
    Sdg,
    /// Fourth-root of Z.
    T,
    /// Adjoint of T.
    Tdg,
    /// X rotation.
    Rx,
    /// Y rotation.
    Ry,
    /// Z rotation.
    Rz,
    /// Phase gate `diag(1, e^{i lambda})`.
    U1,
    /// Two-parameter single-qubit gate.
    U2,
    /// General single-qubit gate.
    U3,
    /// Controlled X.
    Cx,
    /// Controlled Z.
    Cz,
    /// Controlled Y.
    Cy,
    /// Swap.
    Swap,
    /// Controlled swap (Fredkin).
    Cswap,
    /// Toffoli (two controls, one target).
    Ccx,
}

impl GateKind {
    /// Canonical lowercase name used by QASM and the Studio.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::H => "h",
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
            Self::S => "s",
            Self::Sdg => "sdg",
            Self::T => "t",
            Self::Tdg => "tdg",
            Self::Rx => "rx",
            Self::Ry => "ry",
            Self::Rz => "rz",
            Self::U1 => "u1",
            Self::U2 => "u2",
            Self::U3 => "u3",
            Self::Cx => "cx",
            Self::Cz => "cz",
            Self::Cy => "cy",
            Self::Swap => "swap",
            Self::Cswap => "cswap",
            Self::Ccx => "ccx",
        }
    }

    /// Number of target qubits.
    #[must_use]
    pub const fn arity(self) -> usize {
        match self {
            Self::Cx | Self::Cz | Self::Cy | Self::Swap => 2,
            Self::Cswap | Self::Ccx => 3,
            _ => 1,
        }
    }

    /// Number of angle parameters.
    #[must_use]
    pub const fn param_count(self) -> usize {
        match self {
            Self::Rx | Self::Ry | Self::Rz | Self::U1 => 1,
            Self::U2 => 2,
            Self::U3 => 3,
            _ => 0,
        }
    }

    /// Parses a canonical gate name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "id" | "i" => Some(Self::Id),
            "h" => Some(Self::H),
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            "s" => Some(Self::S),
            "sdg" => Some(Self::Sdg),
            "t" => Some(Self::T),
            "tdg" => Some(Self::Tdg),
            "rx" => Some(Self::Rx),
            "ry" => Some(Self::Ry),
            "rz" => Some(Self::Rz),
            "u1" | "p" => Some(Self::U1),
            "u2" => Some(Self::U2),
            "u3" => Some(Self::U3),
            "cx" | "cnot" => Some(Self::Cx),
            "cz" => Some(Self::Cz),
            "cy" => Some(Self::Cy),
            "swap" => Some(Self::Swap),
            "cswap" | "fredkin" => Some(Self::Cswap),
            "ccx" | "toffoli" => Some(Self::Ccx),
            _ => None,
        }
    }

    /// True when the gate is its own inverse for every parameter set.
    #[must_use]
    pub const fn is_self_inverse(self) -> bool {
        matches!(
            self,
            Self::Id | Self::H | Self::X | Self::Y | Self::Z | Self::Cx | Self::Cz
                | Self::Cy | Self::Swap | Self::Cswap | Self::Ccx
        )
    }

    /// Returns the inverse gate when it is representable in the catalogue.
    #[must_use]
    pub fn inverse(self, params: &[f64]) -> Option<Gate> {
        if params.len() != self.param_count() || params.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let (kind, new_params) = match self {
            Self::Id | Self::H | Self::X | Self::Y | Self::Z | Self::Cx | Self::Cz
            | Self::Cy | Self::Swap | Self::Cswap | Self::Ccx => (self, Vec::new()),
            Self::S => (Self::Sdg, Vec::new()),
            Self::Sdg => (Self::S, Vec::new()),
            Self::T => (Self::Tdg, Vec::new()),
            Self::Tdg => (Self::T, Vec::new()),
            Self::Rx => (Self::Rx, vec![-params[0]]),
            Self::Ry => (Self::Ry, vec![-params[0]]),
            Self::Rz => (Self::Rz, vec![-params[0]]),
            Self::U1 => (Self::U1, vec![-params[0]]),
            Self::U2 => (Self::U2, vec![
                std::f64::consts::PI - params[1],
                std::f64::consts::PI - params[0],
            ]),
            Self::U3 => (Self::U3, vec![-params[0], -params[2], -params[1]]),
        };
        let qubits = (0..kind.arity()).collect();
        Gate::new(kind, qubits, new_params).ok()
    }

    /// Builds the gate's matrix for the given parameters.
    pub fn matrix(self, params: &[f64]) -> CoreResult<GateMatrix> {
        if params.len() != self.param_count() {
            return Err(CoreError::InvalidParameter("wrong parameter count"));
        }
        if params.iter().any(|p| !p.is_finite()) {
            return Err(CoreError::NonFinite("gate parameter"));
        }
        let matrix = match self {
            Self::Id => matrix2(Complex::ONE, Complex::ZERO, Complex::ZERO, Complex::ONE),
            Self::H => {
                let s = 1.0 / 2f64.sqrt();
                matrix2(
                    Complex::real(s),
                    Complex::real(s),
                    Complex::real(s),
                    Complex::real(-s),
                )
            }
            Self::X => matrix2(Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO),
            Self::Y => matrix2(Complex::ZERO, Complex::imaginary(-1.0), Complex::I, Complex::ZERO),
            Self::Z => matrix2(Complex::ONE, Complex::ZERO, Complex::ZERO, Complex::real(-1.0)),
            Self::S => matrix2(Complex::ONE, Complex::ZERO, Complex::ZERO, Complex::I),
            Self::Sdg => matrix2(Complex::ONE, Complex::ZERO, Complex::ZERO, Complex::imaginary(-1.0)),
            Self::T => matrix2(
                Complex::ONE,
                Complex::ZERO,
                Complex::ZERO,
                Complex::exp_i(std::f64::consts::FRAC_PI_4),
            ),
            Self::Tdg => matrix2(
                Complex::ONE,
                Complex::ZERO,
                Complex::ZERO,
                Complex::exp_i(-std::f64::consts::FRAC_PI_4),
            ),
            Self::Rx => {
                let (s, c) = (params[0] / 2.0).sin_cos();
                matrix2(
                    Complex::real(c),
                    Complex::imaginary(-s),
                    Complex::imaginary(-s),
                    Complex::real(c),
                )
            }
            Self::Ry => {
                let (s, c) = (params[0] / 2.0).sin_cos();
                matrix2(
                    Complex::real(c),
                    Complex::real(-s),
                    Complex::real(s),
                    Complex::real(c),
                )
            }
            Self::Rz => {
                let (s, c) = (params[0] / 2.0).sin_cos();
                matrix2(
                    Complex::new(c, -s),
                    Complex::ZERO,
                    Complex::ZERO,
                    Complex::new(c, s),
                )
            }
            Self::U1 => matrix2(Complex::ONE, Complex::ZERO, Complex::ZERO, Complex::exp_i(params[0])),
            Self::U2 => {
                let (phi, lambda) = (params[0], params[1]);
                let s = 1.0 / 2f64.sqrt();
                matrix2(
                    Complex::real(s),
                    Complex::exp_i(lambda).scale(-s),
                    Complex::exp_i(phi).scale(s),
                    Complex::exp_i(phi + lambda).scale(s),
                )
            }
            Self::U3 => {
                let (theta, phi, lambda) = (params[0], params[1], params[2]);
                let (s, c) = (theta / 2.0).sin_cos();
                matrix2(
                    Complex::real(c),
                    Complex::exp_i(lambda).scale(-s),
                    Complex::exp_i(phi).scale(s),
                    Complex::exp_i(phi + lambda).scale(c),
                )
            }
            Self::Cx => {
                let mut data = vec![Complex::ZERO; 16];
                // Local bit 0 is the control, bit 1 the target. Flip bit 1
                // when bit 0 is set: 0->0, 1->3, 2->2, 3->1.
                data[0] = Complex::ONE;
                data[13] = Complex::ONE;
                data[10] = Complex::ONE;
                data[7] = Complex::ONE;
                GateMatrix::new(4, data)?
            }
            Self::Cz => {
                let mut data = vec![Complex::ZERO; 16];
                for i in [0usize, 5, 10] {
                    data[i] = Complex::ONE;
                }
                data[15] = Complex::real(-1.0);
                GateMatrix::new(4, data)?
            }
            Self::Cy => {
                // Local bit 0 = control, bit 1 = target. Apply Y only on the
                // control=1 block: |1,0> -> i|1,1>, |1,1> -> -i|1,0>.
                let mut data = vec![Complex::ZERO; 16];
                data[0] = Complex::ONE;
                data[10] = Complex::ONE;
                data[13] = Complex::I;
                data[7] = Complex::imaginary(-1.0);
                GateMatrix::new(4, data)?
            }
            Self::Swap => {
                let mut data = vec![Complex::ZERO; 16];
                for i in [0usize, 6, 9, 15] {
                    data[i] = Complex::ONE;
                }
                GateMatrix::new(4, data)?
            }
            Self::Cswap => {
                // Local bit 0 = control, bits 1/2 = swapped targets.
                let mut data = vec![Complex::ZERO; 64];
                for i in 0..8 {
                    data[i * 8 + i] = Complex::ONE;
                }
                // Remove the four control=1 diagonal entries and replace them
                // with the target-swap mapping.
                data[9] = Complex::ZERO;
                data[27] = Complex::ZERO;
                data[45] = Complex::ZERO;
                data[63] = Complex::ZERO;
                // |1,0,0> <-> |1,1,0>.
                data[3 * 8 + 1] = Complex::ONE;
                data[1 * 8 + 3] = Complex::ONE;
                // |1,0,1> <-> |1,1,1>.
                data[7 * 8 + 5] = Complex::ONE;
                data[5 * 8 + 7] = Complex::ONE;
                GateMatrix::new(8, data)?
            }
            Self::Ccx => {
                let mut data = vec![Complex::ZERO; 64];
                for i in 0..8 {
                    data[i * 8 + i] = Complex::ONE;
                }
                data[3 * 8 + 3] = Complex::ZERO;
                data[7 * 8 + 7] = Complex::ZERO;
                data[3 * 8 + 7] = Complex::ONE;
                data[7 * 8 + 3] = Complex::ONE;
                GateMatrix::new(8, data)?
            }
        };
        Ok(matrix)
    }
}

/// A gate instance: kind, ordered qubits and angle parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    /// Gate kind.
    pub kind: GateKind,
    /// Ordered qubit targets.
    pub qubits: Vec<usize>,
    /// Angle parameters.
    pub params: Vec<f64>,
}

impl Gate {
    /// Constructs and validates a gate.
    pub fn new(kind: GateKind, qubits: Vec<usize>, params: Vec<f64>) -> CoreResult<Self> {
        if qubits.len() != kind.arity() {
            return Err(CoreError::InvalidGate("wrong qubit arity"));
        }
        if params.len() != kind.param_count() {
            return Err(CoreError::InvalidParameter("wrong parameter count"));
        }
        if params.iter().any(|p| !p.is_finite()) {
            return Err(CoreError::NonFinite("gate parameter"));
        }
        let mut seen = Vec::with_capacity(qubits.len());
        for &qubit in &qubits {
            if seen.contains(&qubit) {
                return Err(CoreError::DuplicateQubits);
            }
            seen.push(qubit);
        }
        Ok(Self {
            kind,
            qubits,
            params,
        })
    }

    /// Convenience constructor for a non-parameterized single-qubit gate.
    pub fn one(kind: GateKind, qubit: usize) -> CoreResult<Self> {
        Self::new(kind, vec![qubit], Vec::new())
    }

    /// Convenience constructor for a single-parameter rotation.
    pub fn rotation(kind: GateKind, qubit: usize, angle: f64) -> CoreResult<Self> {
        Self::new(kind, vec![qubit], vec![angle])
    }

    /// Convenience constructor for a two-qubit gate.
    pub fn two(kind: GateKind, first: usize, second: usize) -> CoreResult<Self> {
        Self::new(kind, vec![first, second], Vec::new())
    }

    /// Convenience constructor for a three-qubit gate.
    pub fn three(kind: GateKind, first: usize, second: usize, third: usize) -> CoreResult<Self> {
        Self::new(kind, vec![first, second, third], Vec::new())
    }

    /// Builds this gate's matrix.
    pub fn matrix(&self) -> CoreResult<GateMatrix> {
        self.kind.matrix(&self.params)
    }

    /// Validates every qubit against a circuit width.
    pub fn validate_width(&self, num_qubits: usize) -> CoreResult<()> {
        for &qubit in &self.qubits {
            if qubit >= num_qubits {
                return Err(CoreError::QubitIndex {
                    index: qubit,
                    num_qubits,
                });
            }
        }
        Ok(())
    }

    /// Applies this gate to a statevector.
    pub fn apply(&self, state: &mut StateVector) -> CoreResult<()> {
        self.validate_width(state.num_qubits())?;
        let matrix = self.matrix()?;
        state.apply_matrix(&self.qubits, matrix.data())
    }

    /// Returns a short human-readable label, e.g. `rx(0.785)`.
    #[must_use]
    pub fn label(&self) -> String {
        if self.params.is_empty() {
            self.kind.name().to_owned()
        } else {
            let args = self
                .params
                .iter()
                .map(|p| format!("{p:.6}"))
                .collect::<Vec<_>>()
                .join(",");
            format!("{}({args})", self.kind.name())
        }
    }

    /// Gate inverse when representable.
    #[must_use]
    pub fn inverse(&self) -> Option<Self> {
        let inv = self.kind.inverse(&self.params)?;
        Gate::new(inv.kind, self.qubits.clone(), inv.params).ok()
    }
}

/// Square complex matrix used for gate application and verification.
#[derive(Clone, Debug, PartialEq)]
pub struct GateMatrix {
    side: usize,
    data: Vec<Complex>,
}

impl GateMatrix {
    /// Constructs a matrix from row-major data. Side must be a power of two.
    pub fn new(side: usize, data: Vec<Complex>) -> CoreResult<Self> {
        if !side.is_power_of_two() || side < 2 || side > 32 {
            return Err(CoreError::InvalidGate("matrix side must be 2, 4, 8, 16 or 32"));
        }
        if data.len() != side * side {
            return Err(CoreError::InvalidGate("matrix has wrong dimensions"));
        }
        if data.iter().any(|x| !x.is_finite()) {
            return Err(CoreError::NonFinite("gate matrix"));
        }
        Ok(Self { side, data })
    }

    /// Identity matrix of the given side.
    pub fn identity(side: usize) -> CoreResult<Self> {
        let mut data = vec![Complex::ZERO; side * side];
        for i in 0..side {
            data[i * side + i] = Complex::ONE;
        }
        Self::new(side, data)
    }

    /// Matrix side length.
    #[must_use]
    pub const fn side(&self) -> usize {
        self.side
    }

    /// Row-major data.
    #[must_use]
    pub fn data(&self) -> &[Complex] {
        &self.data
    }

    /// Returns one entry, or `None` when out of range.
    #[must_use]
    pub fn get(&self, row: usize, col: usize) -> Option<Complex> {
        if row >= self.side || col >= self.side {
            return None;
        }
        self.data.get(row * self.side + col).copied()
    }

    /// Conjugate transpose.
    #[must_use]
    pub fn dagger(&self) -> Self {
        let mut data = vec![Complex::ZERO; self.data.len()];
        for row in 0..self.side {
            for col in 0..self.side {
                data[col * self.side + row] = self.data[row * self.side + col].conj();
            }
        }
        Self {
            side: self.side,
            data,
        }
    }

    /// Matrix product `self * other`.
    pub fn mul(&self, other: &Self) -> CoreResult<Self> {
        if self.side != other.side {
            return Err(CoreError::InvalidGate("matrix sides differ"));
        }
        let mut data = vec![Complex::ZERO; self.data.len()];
        for row in 0..self.side {
            for col in 0..self.side {
                let mut sum = Complex::ZERO;
                for k in 0..self.side {
                    sum += self.data[row * self.side + k] * other.data[k * self.side + col];
                }
                data[row * self.side + col] = sum;
            }
        }
        Self::new(self.side, data)
    }

    /// Maximum absolute deviation from the identity.
    #[must_use]
    pub fn identity_error(&self) -> f64 {
        let mut worst = 0.0_f64;
        for row in 0..self.side {
            for col in 0..self.side {
                let expected = if row == col { Complex::ONE } else { Complex::ZERO };
                let diff = (self.data[row * self.side + col] - expected).abs();
                if diff > worst {
                    worst = diff;
                }
            }
        }
        worst
    }

    /// Maximum absolute entry difference from another matrix.
    pub fn max_abs_diff(&self, other: &Self) -> CoreResult<f64> {
        if self.side != other.side {
            return Err(CoreError::InvalidGate("matrix sides differ"));
        }
        Ok(self
            .data
            .iter()
            .zip(&other.data)
            .map(|(a, b)| (*a - *b).abs())
            .fold(0.0_f64, f64::max))
    }

    /// Checks `U^dagger U = I` and returns the worst deviation.
    #[must_use]
    pub fn unitarity(&self) -> UnitarityReport {
        let product = match self.dagger().mul(self) {
            Ok(product) => product,
            Err(_) => {
                return UnitarityReport {
                    side: self.side,
                    max_error: f64::INFINITY,
                    unitary: false,
                };
            }
        };
        let max_error = product.identity_error();
        UnitarityReport {
            side: self.side,
            max_error,
            unitary: max_error <= 1e-9,
        }
    }
}

/// Result of checking `U^dagger U = I`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitarityReport {
    /// Matrix side length.
    pub side: usize,
    /// Maximum absolute entry error of `U^dagger U` versus identity.
    pub max_error: f64,
    /// True when `max_error <= 1e-9`.
    pub unitary: bool,
}

fn matrix2(a: Complex, b: Complex, c: Complex, d: Complex) -> GateMatrix {
    GateMatrix {
        side: 2,
        data: vec![a, b, c, d],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-12;

    fn matrix_of(kind: GateKind, params: &[f64]) -> GateMatrix {
        kind.matrix(params).unwrap()
    }

    fn assert_unitary(kind: GateKind, params: &[f64]) {
        let report = matrix_of(kind, params).unitarity();
        assert!(report.unitary, "{} not unitary: {:?}", kind.name(), report);
        assert!(report.max_error <= 1e-12, "{} error {}", kind.name(), report.max_error);
    }

    #[test]
    fn all_gates_are_unitary() {
        let cases: &[(GateKind, &[f64])] = &[
            (GateKind::Id, &[]),
            (GateKind::H, &[]),
            (GateKind::X, &[]),
            (GateKind::Y, &[]),
            (GateKind::Z, &[]),
            (GateKind::S, &[]),
            (GateKind::Sdg, &[]),
            (GateKind::T, &[]),
            (GateKind::Tdg, &[]),
            (GateKind::Rx, &[0.7]),
            (GateKind::Ry, &[-1.2]),
            (GateKind::Rz, &[2.9]),
            (GateKind::U1, &[0.3]),
            (GateKind::U2, &[0.2, -0.9]),
            (GateKind::U3, &[0.4, 1.1, -2.2]),
            (GateKind::Cx, &[]),
            (GateKind::Cz, &[]),
            (GateKind::Cy, &[]),
            (GateKind::Swap, &[]),
            (GateKind::Cswap, &[]),
            (GateKind::Ccx, &[]),
        ];
        for (kind, params) in cases {
            assert_unitary(*kind, params);
        }
    }

    #[test]
    fn metadata_matches_catalogue() {
        for kind in [
            GateKind::Id, GateKind::H, GateKind::X, GateKind::Y, GateKind::Z,
            GateKind::S, GateKind::Sdg, GateKind::T, GateKind::Tdg, GateKind::Rx,
            GateKind::Ry, GateKind::Rz, GateKind::U1, GateKind::U2, GateKind::U3,
            GateKind::Cx, GateKind::Cz, GateKind::Cy, GateKind::Swap,
            GateKind::Cswap, GateKind::Ccx,
        ] {
            assert_eq!(GateKind::from_name(kind.name()), Some(kind));
            assert_eq!(kind.matrix(&vec![0.25; kind.param_count()]).unwrap().side(), 1 << kind.arity());
            if kind.param_count() == 0 {
                assert!(kind.is_self_inverse() || kind.inverse(&[]).is_some());
            }
        }
        assert_eq!(GateKind::from_name("cnot"), Some(GateKind::Cx));
        assert_eq!(GateKind::from_name("cy"), Some(GateKind::Cy));
        assert_eq!(GateKind::from_name("fredkin"), Some(GateKind::Cswap));
        assert_eq!(GateKind::from_name("toffoli"), Some(GateKind::Ccx));
        assert_eq!(GateKind::from_name("p"), Some(GateKind::U1));
        assert_eq!(GateKind::from_name("bogus"), None);
    }

    #[test]
    fn self_inverse_gates_square_to_identity() {
        for kind in [GateKind::H, GateKind::X, GateKind::Y, GateKind::Z] {
            let m = matrix_of(kind, &[]);
            let product = m.mul(&m).unwrap();
            assert!(product.identity_error() < EPS, "{}", kind.name());
        }
    }

    #[test]
    fn phase_gate_identities() {
        let s = matrix_of(GateKind::S, &[]);
        let t = matrix_of(GateKind::T, &[]);
        let z = matrix_of(GateKind::Z, &[]);
        assert!(s.mul(&s).unwrap().max_abs_diff(&z).unwrap() < EPS);
        assert!(t.mul(&t).unwrap().max_abs_diff(&s).unwrap() < EPS);
        assert!(s.mul(&matrix_of(GateKind::Sdg, &[])).unwrap().identity_error() < EPS);
        assert!(t.mul(&matrix_of(GateKind::Tdg, &[])).unwrap().identity_error() < EPS);
    }

    #[test]
    fn rotations_have_expected_special_values() {
        let id = GateMatrix::identity(2).unwrap();
        for kind in [GateKind::Rx, GateKind::Ry, GateKind::Rz] {
            assert!(matrix_of(kind, &[0.0]).max_abs_diff(&id).unwrap() < EPS);
        }
        let rz_pi = matrix_of(GateKind::Rz, &[std::f64::consts::PI]);
        // Rz(pi) = -i Z; the optimizer may drop this global phase.
        let expected = GateMatrix::new(
            2,
            vec![
                Complex::new(0.0, -1.0),
                Complex::ZERO,
                Complex::ZERO,
                Complex::new(0.0, 1.0),
            ],
        )
        .unwrap();
        assert!(rz_pi.max_abs_diff(&expected).unwrap() < 1e-12);
        let u1_pi = matrix_of(GateKind::U1, &[std::f64::consts::PI]);
        let z = matrix_of(GateKind::Z, &[]);
        assert!(u1_pi.max_abs_diff(&z).unwrap() < 1e-12);
    }

    #[test]
    fn u2_is_u3_at_half_pi() {
        let u2 = matrix_of(GateKind::U2, &[0.3, -0.4]);
        let u3 = matrix_of(GateKind::U3, &[std::f64::consts::FRAC_PI_2, 0.3, -0.4]);
        assert!(u2.max_abs_diff(&u3).unwrap() < EPS);
    }

    #[test]
    fn inverse_pairs_multiply_to_identity() {
        let cases: &[(GateKind, &[f64])] = &[
            (GateKind::S, &[]),
            (GateKind::Sdg, &[]),
            (GateKind::T, &[]),
            (GateKind::Tdg, &[]),
            (GateKind::Rx, &[0.7]),
            (GateKind::Ry, &[-1.2]),
            (GateKind::Rz, &[2.9]),
            (GateKind::U1, &[0.3]),
            (GateKind::U2, &[0.2, -0.9]),
            (GateKind::U3, &[0.4, 1.1, -2.2]),
            (GateKind::H, &[]),
            (GateKind::Cx, &[]),
            (GateKind::Cy, &[]),
            (GateKind::Cswap, &[]),
            (GateKind::Ccx, &[]),
        ];
        for (kind, params) in cases {
            let gate = Gate::new(*kind, (0..kind.arity()).collect(), params.to_vec()).unwrap();
            let inverse = gate.inverse().unwrap();
            let a = gate.matrix().unwrap();
            let b = inverse.matrix().unwrap();
            let product = a.mul(&b).unwrap();
            assert!(product.identity_error() < 1e-9, "{}", kind.name());
        }
    }

    #[test]
    fn gate_validation_rejects_bad_shapes() {
        assert!(Gate::new(GateKind::Cx, vec![0], vec![]).is_err());
        assert!(Gate::new(GateKind::Rx, vec![0], vec![]).is_err());
        assert!(Gate::new(GateKind::Rx, vec![0], vec![f64::NAN]).is_err());
        assert!(Gate::new(GateKind::Cx, vec![0, 0], vec![]).is_err());
        assert!(Gate::new(GateKind::H, vec![0], vec![1.0]).is_err());
        assert!(GateKind::matrix(GateKind::Rx, &[]).is_err());
        assert!(Gate::one(GateKind::H, 0).is_ok());
        assert!(Gate::rotation(GateKind::Rz, 1, 0.5).is_ok());
        assert!(Gate::two(GateKind::Cx, 0, 1).is_ok());
        assert!(Gate::three(GateKind::Ccx, 0, 1, 2).is_ok());
    }

    #[test]
    fn controlled_x_truth_table() {
        let gate = Gate::two(GateKind::Cx, 0, 1).unwrap();
        for (start, expected) in [(0usize, 0usize), (1, 3), (2, 2), (3, 1)] {
            let mut s = StateVector::from_basis(2, start).unwrap();
            gate.apply(&mut s).unwrap();
            assert_eq!(s.probability(expected), Some(1.0), "start={start}");
        }
    }

    #[test]
    fn controlled_z_phase() {
        let mut s = StateVector::new(2).unwrap();
        s.apply_1q(0, &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO]).unwrap();
        s.apply_1q(1, &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO]).unwrap();
        Gate::two(GateKind::Cz, 0, 1).unwrap().apply(&mut s).unwrap();
        assert!((s.amplitude(3).unwrap() + Complex::ONE).abs() < EPS);
    }

    #[test]
    fn controlled_y_and_fredkin_truth_tables() {
        let cy = Gate::two(GateKind::Cy, 0, 1).unwrap();
        for start in 0..4usize {
            let mut state = StateVector::from_basis(2, start).unwrap();
            cy.apply(&mut state).unwrap();
            if start & 1 == 0 {
                assert_eq!(state.probability(start), Some(1.0));
            } else if start == 1 {
                assert!((state.probability(3).unwrap() - 1.0).abs() < EPS);
                assert!((state.amplitude(3).unwrap() - Complex::I).abs() < EPS);
            } else {
                assert!((state.probability(1).unwrap() - 1.0).abs() < EPS);
                assert!((state.amplitude(1).unwrap() + Complex::I).abs() < EPS);
            }
        }
        let cswap = Gate::three(GateKind::Cswap, 0, 1, 2).unwrap();
        for (start, expected) in [(0usize, 0usize), (1, 3), (2, 2), (3, 1), (4, 4), (5, 7), (6, 6), (7, 5)] {
            let mut state = StateVector::from_basis(3, start).unwrap();
            cswap.apply(&mut state).unwrap();
            assert_eq!(state.probability(expected), Some(1.0), "start={start}");
        }
    }

    #[test]
    fn swap_swaps_bits() {
        let gate = Gate::two(GateKind::Swap, 0, 1).unwrap();
        for start in 0..4 {
            let mut s = StateVector::from_basis(2, start).unwrap();
            gate.apply(&mut s).unwrap();
            let expected = ((start & 1) << 1) | ((start >> 1) & 1);
            assert_eq!(s.probability(expected), Some(1.0));
        }
    }

    #[test]
    fn toffoli_only_fires_with_two_controls() {
        let gate = Gate::three(GateKind::Ccx, 0, 1, 2).unwrap();
        for start in 0..8 {
            let mut s = StateVector::from_basis(3, start).unwrap();
            gate.apply(&mut s).unwrap();
            let expected = if start & 0b011 == 0b011 { start ^ 0b100 } else { start };
            assert_eq!(s.probability(expected), Some(1.0), "start={start}");
        }
    }

    #[test]
    fn gate_apply_rejects_width_overflow() {
        let gate = Gate::one(GateKind::H, 3).unwrap();
        let mut s = StateVector::new(2).unwrap();
        assert!(gate.apply(&mut s).is_err());
        assert!(gate.validate_width(2).is_err());
    }

    #[test]
    fn labels_are_stable() {
        assert_eq!(Gate::one(GateKind::H, 0).unwrap().label(), "h");
        assert_eq!(Gate::rotation(GateKind::Rx, 0, 0.5).unwrap().label(), "rx(0.500000)");
        assert_eq!(Gate::new(GateKind::U2, vec![0], vec![0.1, 0.2]).unwrap().label(), "u2(0.100000,0.200000)");
    }

    #[test]
    fn matrix_helpers() {
        let id = GateMatrix::identity(4).unwrap();
        assert_eq!(id.side(), 4);
        assert!(id.identity_error() < EPS);
        assert_eq!(id.get(0, 0), Some(Complex::ONE));
        assert_eq!(id.get(9, 0), None);
        let h = matrix_of(GateKind::H, &[]);
        assert!(h.dagger().max_abs_diff(&h).unwrap() < EPS);
        let bad = GateMatrix::new(3, vec![Complex::ZERO; 9]);
        assert!(bad.is_err());
        assert!(GateMatrix::new(2, vec![Complex::ZERO; 3]).is_err());
    }
}
