//! Shared helpers for cross-crate conformance tests.
//!
//! The reference unitary is built from independently written gate formulas and
//! explicit basis-vector embedding. It is deliberately separate from the
//! production gate matrices so the 100-circuit acceptance suite compares two
//! implementations rather than one implementation with itself.

#![allow(dead_code)]

use qubit_core::{
    Circuit, CircuitOp, Complex, GateKind, MAX_QUBITS, Rng, StateVector,
};

/// Comparison tolerance used by most acceptance tests.
pub const EPS: f64 = 1e-9;

/// A small independent unitary matrix.
#[derive(Clone, Debug)]
pub struct RefMatrix {
    pub side: usize,
    pub data: Vec<Complex>,
}

impl RefMatrix {
    pub fn identity(side: usize) -> Self {
        let mut data = vec![Complex::ZERO; side * side];
        for i in 0..side {
            data[i * side + i] = Complex::ONE;
        }
        Self { side, data }
    }

    pub fn get(&self, row: usize, col: usize) -> Complex {
        self.data[row * self.side + col]
    }

    pub fn set(&mut self, row: usize, col: usize, value: Complex) {
        self.data[row * self.side + col] = value;
    }

    pub fn mul(&self, other: &Self) -> Self {
        assert_eq!(self.side, other.side);
        let mut out = Self {
            side: self.side,
            data: vec![Complex::ZERO; self.data.len()],
        };
        for row in 0..self.side {
            for col in 0..self.side {
                let mut sum = Complex::ZERO;
                for k in 0..self.side {
                    sum += self.get(row, k) * other.get(k, col);
                }
                out.set(row, col, sum);
            }
        }
        out
    }

    pub fn max_diff(&self, other: &Self) -> f64 {
        assert_eq!(self.side, other.side);
        self.data
            .iter()
            .zip(&other.data)
            .map(|(a, b)| (*a - *b).abs())
            .fold(0.0_f64, f64::max)
    }

    pub fn is_unitary(&self, eps: f64) -> bool {
        let mut worst = 0.0_f64;
        for row in 0..self.side {
            for col in 0..self.side {
                let mut sum = Complex::ZERO;
                for k in 0..self.side {
                    sum += self.get(k, row).conj() * self.get(k, col);
                }
                let expected = if row == col { Complex::ONE } else { Complex::ZERO };
                worst = worst.max((sum - expected).abs());
            }
        }
        worst <= eps
    }
}

/// Reference single-gate local matrix, written from the standard definitions.
pub fn reference_gate_matrix(kind: GateKind, params: &[f64]) -> RefMatrix {
    let side = 1usize << kind.arity();
    let mut m = RefMatrix {
        side,
        data: vec![Complex::ZERO; side * side],
    };
    let h = 1.0 / 2f64.sqrt();
    let c = |re: f64, im: f64| Complex::new(re, im);
    match kind {
        GateKind::Id => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, Complex::ONE);
        }
        GateKind::H => {
            for (r, col, value) in [
                (0, 0, h),
                (0, 1, h),
                (1, 0, h),
                (1, 1, -h),
            ] {
                m.set(r, col, c(value, 0.0));
            }
        }
        GateKind::X => {
            m.set(0, 1, Complex::ONE);
            m.set(1, 0, Complex::ONE);
        }
        GateKind::Y => {
            m.set(0, 1, c(0.0, -1.0));
            m.set(1, 0, c(0.0, 1.0));
        }
        GateKind::Z => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, c(-1.0, 0.0));
        }
        GateKind::S => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, c(0.0, 1.0));
        }
        GateKind::Sdg => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, c(0.0, -1.0));
        }
        GateKind::T => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, Complex::exp_i(std::f64::consts::FRAC_PI_4));
        }
        GateKind::Tdg => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, Complex::exp_i(-std::f64::consts::FRAC_PI_4));
        }
        GateKind::Rx => {
            let (s, co) = (params[0] / 2.0).sin_cos();
            m.set(0, 0, c(co, 0.0));
            m.set(0, 1, c(0.0, -s));
            m.set(1, 0, c(0.0, -s));
            m.set(1, 1, c(co, 0.0));
        }
        GateKind::Ry => {
            let (s, co) = (params[0] / 2.0).sin_cos();
            m.set(0, 0, c(co, 0.0));
            m.set(0, 1, c(-s, 0.0));
            m.set(1, 0, c(s, 0.0));
            m.set(1, 1, c(co, 0.0));
        }
        GateKind::Rz => {
            let (s, co) = (params[0] / 2.0).sin_cos();
            m.set(0, 0, c(co, -s));
            m.set(1, 1, c(co, s));
        }
        GateKind::U1 => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, Complex::exp_i(params[0]));
        }
        GateKind::U2 => {
            let (phi, lambda) = (params[0], params[1]);
            m.set(0, 0, c(h, 0.0));
            m.set(0, 1, Complex::exp_i(lambda).scale(-h));
            m.set(1, 0, Complex::exp_i(phi).scale(h));
            m.set(1, 1, Complex::exp_i(phi + lambda).scale(h));
        }
        GateKind::U3 => {
            let (theta, phi, lambda) = (params[0], params[1], params[2]);
            let (s, co) = (theta / 2.0).sin_cos();
            m.set(0, 0, c(co, 0.0));
            m.set(0, 1, Complex::exp_i(lambda).scale(-s));
            m.set(1, 0, Complex::exp_i(phi).scale(s));
            m.set(1, 1, Complex::exp_i(phi + lambda).scale(co));
        }
        GateKind::Cx => {
            // Local bit 0 = control, bit 1 = target.
            m.set(0, 0, Complex::ONE);
            m.set(3, 1, Complex::ONE);
            m.set(2, 2, Complex::ONE);
            m.set(1, 3, Complex::ONE);
        }
        GateKind::Cz => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 1, Complex::ONE);
            m.set(2, 2, Complex::ONE);
            m.set(3, 3, c(-1.0, 0.0));
        }
        GateKind::Cy => {
            m.set(0, 0, Complex::ONE);
            m.set(2, 2, Complex::ONE);
            m.set(3, 1, c(0.0, 1.0));
            m.set(1, 3, c(0.0, -1.0));
        }
        GateKind::Swap => {
            m.set(0, 0, Complex::ONE);
            m.set(1, 2, Complex::ONE);
            m.set(2, 1, Complex::ONE);
            m.set(3, 3, Complex::ONE);
        }
        GateKind::Cswap => {
            for i in 0..8 {
                m.set(i, i, Complex::ONE);
            }
            m.set(1, 1, Complex::ZERO);
            m.set(3, 3, Complex::ZERO);
            m.set(5, 5, Complex::ZERO);
            m.set(7, 7, Complex::ZERO);
            m.set(3, 1, Complex::ONE);
            m.set(1, 3, Complex::ONE);
            m.set(7, 5, Complex::ONE);
            m.set(5, 7, Complex::ONE);
        }
        GateKind::Ccx => {
            for i in 0..8 {
                if i != 3 && i != 7 {
                    m.set(i, i, Complex::ONE);
                }
            }
            m.set(3, 7, Complex::ONE);
            m.set(7, 3, Complex::ONE);
        }
    }
    m
}

/// Embeds a local gate matrix into the full `2^n` unitary.
pub fn embed_gate(num_qubits: usize, qubits: &[usize], local: &RefMatrix) -> RefMatrix {
    let side = 1usize << num_qubits;
    let mut out = RefMatrix {
        side,
        data: vec![Complex::ZERO; side * side],
    };
    let mut mask = 0usize;
    for &qubit in qubits {
        mask |= 1usize << qubit;
    }
    for column in 0..side {
        let base = column & !mask;
        let mut local_col = 0usize;
        for (j, &qubit) in qubits.iter().enumerate() {
            if column & (1usize << qubit) != 0 {
                local_col |= 1usize << j;
            }
        }
        for row in 0..local.side {
            let value = local.get(row, local_col);
            if value.re == 0.0 && value.im == 0.0 {
                continue;
            }
            let mut global_row = base;
            for (j, &qubit) in qubits.iter().enumerate() {
                if row & (1usize << j) != 0 {
                    global_row |= 1usize << qubit;
                }
            }
            out.set(global_row, column, value);
        }
    }
    out
}

/// Builds the full circuit unitary with the independent reference gate set.
pub fn reference_unitary(circuit: &Circuit) -> Option<RefMatrix> {
    let side = 1usize << circuit.num_qubits();
    let mut total = RefMatrix::identity(side);
    for op in circuit.ops() {
        match op {
            CircuitOp::Gate(gate) => {
                let local = reference_gate_matrix(gate.kind, &gate.params);
                if !local.is_unitary(1e-10) {
                    return None;
                }
                let embedded = embed_gate(circuit.num_qubits(), &gate.qubits, &local);
                total = embedded.mul(&total);
            }
            CircuitOp::Barrier { .. } => {}
            CircuitOp::Measure { .. } | CircuitOp::Reset { .. } => return None,
        }
    }
    Some(total)
}

/// Builds the same circuit unitary through the production simulator.
pub fn production_unitary(circuit: &Circuit) -> Option<RefMatrix> {
    let side = 1usize << circuit.num_qubits();
    let mut data = vec![Complex::ZERO; side * side];
    for column in 0..side {
        let mut state = StateVector::from_basis(circuit.num_qubits(), column).ok()?;
        for op in circuit.ops() {
            match op {
                CircuitOp::Gate(gate) => gate.apply(&mut state).ok()?,
                CircuitOp::Barrier { .. } => {}
                CircuitOp::Measure { .. } | CircuitOp::Reset { .. } => return None,
            }
        }
        for row in 0..side {
            data[row * side + column] = state.amplitude(row)?;
        }
    }
    Some(RefMatrix { side, data })
}

/// Deterministic random circuit with unitary gates only.
pub fn random_circuit(rng: &mut Rng, num_qubits: usize, gate_count: usize) -> Circuit {
    let kinds = [
        GateKind::H,
        GateKind::X,
        GateKind::Y,
        GateKind::Z,
        GateKind::S,
        GateKind::Sdg,
        GateKind::T,
        GateKind::Tdg,
        GateKind::Rx,
        GateKind::Ry,
        GateKind::Rz,
        GateKind::U1,
        GateKind::U2,
        GateKind::U3,
        GateKind::Cx,
        GateKind::Cz,
        GateKind::Cy,
        GateKind::Swap,
        GateKind::Cswap,
    ];
    let mut circuit = Circuit::new(num_qubits, 0).expect("valid circuit");
    for _ in 0..gate_count {
        let viable: Vec<GateKind> = kinds
            .iter()
            .copied()
            .filter(|kind| kind.arity() <= num_qubits)
            .collect();
        let kind = viable[rng.next_below(viable.len() as u64) as usize];
        let arity = kind.arity();
        let mut available: Vec<usize> = (0..num_qubits).collect();
        let mut qubits = Vec::with_capacity(arity);
        for _ in 0..arity {
            let index = rng.next_below(available.len() as u64) as usize;
            qubits.push(available.remove(index));
        }
        let mut params = Vec::new();
        for _ in 0..kind.param_count() {
            params.push((rng.next_f64() * 4.0 - 2.0) * std::f64::consts::PI);
        }
        circuit
            .add_gate(kind, qubits, params)
            .expect("generated gate is valid");
    }
    circuit
}

/// Deterministic random circuit with some measurements.
pub fn random_measured_circuit(
    rng: &mut Rng,
    num_qubits: usize,
    gate_count: usize,
) -> Circuit {
    let mut circuit = Circuit::new(num_qubits, num_qubits).expect("valid circuit");
    for _ in 0..gate_count {
        let viable: Vec<GateKind> = [
            GateKind::H,
            GateKind::X,
            GateKind::Y,
            GateKind::Z,
            GateKind::S,
            GateKind::T,
            GateKind::Rx,
            GateKind::Ry,
            GateKind::Rz,
            GateKind::Cx,
            GateKind::Cz,
            GateKind::Swap,
        ]
        .into_iter()
        .filter(|kind| kind.arity() <= num_qubits)
        .collect();
        let kind = viable[rng.next_below(viable.len() as u64) as usize];
        let arity = kind.arity();
        let mut available: Vec<usize> = (0..num_qubits).collect();
        let mut qubits = Vec::with_capacity(arity);
        for _ in 0..arity {
            let index = rng.next_below(available.len() as u64) as usize;
            qubits.push(available.remove(index));
        }
        let mut params = Vec::new();
        for _ in 0..kind.param_count() {
            params.push((rng.next_f64() * 2.0 - 1.0) * std::f64::consts::PI);
        }
        circuit.add_gate(kind, qubits, params).unwrap();
        if rng.next_below(4) == 0 {
            let qubit = rng.next_below(num_qubits as u64) as usize;
            circuit.add_measure(qubit, qubit).unwrap();
        }
    }
    circuit
}

pub fn max_qubits() -> usize {
    MAX_QUBITS
}

pub fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= EPS
}
