//! Gate identities and analytic state checks.

mod common;

use common::EPS;
use qubit_core::{
    Circuit, CircuitOp, Complex, Gate, GateKind, SimulationOptions, StateVector,
    simulate,
};
use qubit_opt::{Equivalence, check_equivalence};

fn circuit(gates: &[(GateKind, Vec<usize>, Vec<f64>)]) -> Circuit {
    let mut circuit = Circuit::new(3, 0).unwrap();
    for (kind, qubits, params) in gates {
        circuit.add_gate(*kind, qubits.clone(), params.clone()).unwrap();
    }
    circuit
}

fn equivalent(a: &Circuit, b: &Circuit) {
    match check_equivalence(a, b, 8).unwrap() {
        Equivalence::Equivalent { max_error, .. } => assert!(max_error <= 1e-9),
        other => panic!("expected equivalent, got {other:?}\n{a:?}\n{b:?}"),
    }
}

#[test]
fn pauli_and_hadamard_square_to_identity() {
    for kind in [GateKind::H, GateKind::X, GateKind::Y, GateKind::Z, GateKind::Id] {
        let mut c = Circuit::new(1, 0).unwrap();
        c.add_gate(kind, vec![0], vec![]).unwrap();
        c.add_gate(kind, vec![0], vec![]).unwrap();
        equivalent(&c, &Circuit::new(1, 0).unwrap());
    }
}

#[test]
fn phase_gate_chains_match() {
    let identity = Circuit::new(3, 0).unwrap();
    let z = circuit(&[(GateKind::Z, vec![0], vec![])]);
    let s2 = circuit(&[(GateKind::S, vec![0], vec![]), (GateKind::S, vec![0], vec![])]);
    equivalent(&s2, &z);
    let t4 = circuit(&[
        (GateKind::T, vec![0], vec![]),
        (GateKind::T, vec![0], vec![]),
        (GateKind::T, vec![0], vec![]),
        (GateKind::T, vec![0], vec![]),
    ]);
    equivalent(&t4, &z);
    let s_pair = circuit(&[(GateKind::S, vec![0], vec![]), (GateKind::Sdg, vec![0], vec![])]);
    equivalent(&s_pair, &identity);
    let t_pair = circuit(&[(GateKind::T, vec![0], vec![]), (GateKind::Tdg, vec![0], vec![])]);
    equivalent(&t_pair, &identity);
    let u1_pi = circuit(&[(GateKind::U1, vec![0], vec![std::f64::consts::PI])]);
    equivalent(&u1_pi, &z);
}

#[test]
fn rotation_special_values_match_global_phase() {
    let x = circuit(&[(GateKind::X, vec![0], vec![])]);
    let rx = circuit(&[(GateKind::Rx, vec![0], vec![std::f64::consts::PI])]);
    equivalent(&rx, &x);
    let y = circuit(&[(GateKind::Y, vec![0], vec![])]);
    let ry = circuit(&[(GateKind::Ry, vec![0], vec![std::f64::consts::PI])]);
    equivalent(&ry, &y);
    let rz_pi = circuit(&[(GateKind::Rz, vec![0], vec![std::f64::consts::PI])]);
    let z = circuit(&[(GateKind::Z, vec![0], vec![])]);
    equivalent(&rz_pi, &z);
    let u2 = circuit(&[(GateKind::U2, vec![0], vec![0.3, -0.4])]);
    let u3 = circuit(&[(GateKind::U3, vec![0], vec![std::f64::consts::FRAC_PI_2, 0.3, -0.4])]);
    equivalent(&u2, &u3);
}

#[test]
fn controlled_gate_truth_tables() {
    let cx = Gate::two(GateKind::Cx, 0, 1).unwrap();
    for start in 0..4usize {
        let mut state = StateVector::from_basis(2, start).unwrap();
        cx.apply(&mut state).unwrap();
        // Qubit 0 is the control and is bit 0 in the basis index.
        let expected = if start & 1 != 0 { start ^ 2 } else { start };
        assert!((state.probability(expected).unwrap() - 1.0).abs() <= EPS);
    }
    let ccx = Gate::three(GateKind::Ccx, 0, 1, 2).unwrap();
    for start in 0..8usize {
        let mut state = StateVector::from_basis(3, start).unwrap();
        ccx.apply(&mut state).unwrap();
        let expected = if start & 0b011 == 0b011 { start ^ 0b100 } else { start };
        assert!((state.probability(expected).unwrap() - 1.0).abs() <= EPS);
    }
    let swap = Gate::two(GateKind::Swap, 0, 1).unwrap();
    for start in 0..4usize {
        let mut state = StateVector::from_basis(2, start).unwrap();
        swap.apply(&mut state).unwrap();
        let expected = ((start & 1) << 1) | ((start >> 1) & 1);
        assert!((state.probability(expected).unwrap() - 1.0).abs() <= EPS);
    }
}

#[test]
fn bell_and_ghz_amplitudes_are_analytic() {
    let mut bell = Circuit::new(2, 0).unwrap();
    bell.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    bell.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    let state = simulate(&bell, &SimulationOptions::default())
        .unwrap()
        .final_state;
    let h = 1.0 / 2f64.sqrt();
    assert!((state.amplitude(0).unwrap().re - h).abs() <= EPS);
    assert!((state.amplitude(3).unwrap().re - h).abs() <= EPS);
    assert!(state.amplitude(1).unwrap().abs() <= EPS);
    assert!(state.amplitude(2).unwrap().abs() <= EPS);

    let mut ghz = Circuit::new(3, 0).unwrap();
    ghz.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    ghz.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    ghz.add_gate(GateKind::Cx, vec![1, 2], vec![]).unwrap();
    let state = simulate(&ghz, &SimulationOptions::default())
        .unwrap()
        .final_state;
    assert!((state.amplitude(0).unwrap().re - h).abs() <= EPS);
    assert!((state.amplitude(7).unwrap().re - h).abs() <= EPS);
    assert!((state.probability(0).unwrap() + state.probability(7).unwrap() - 1.0).abs() <= EPS);
}

#[test]
fn every_gate_inverse_cancels_on_a_real_circuit() {
    let cases: &[(GateKind, &[f64])] = &[
        (GateKind::H, &[]),
        (GateKind::X, &[]),
        (GateKind::Y, &[]),
        (GateKind::Z, &[]),
        (GateKind::S, &[]),
        (GateKind::Sdg, &[]),
        (GateKind::T, &[]),
        (GateKind::Tdg, &[]),
        (GateKind::Rx, &[0.37]),
        (GateKind::Ry, &[-1.1]),
        (GateKind::Rz, &[2.2]),
        (GateKind::U1, &[0.77]),
        (GateKind::U2, &[0.2, -0.5]),
        (GateKind::U3, &[0.4, 0.8, -1.2]),
        (GateKind::Cx, &[]),
        (GateKind::Cz, &[]),
        (GateKind::Swap, &[]),
        (GateKind::Ccx, &[]),
    ];
    for (kind, params) in cases {
        let mut c = Circuit::new(3, 0).unwrap();
        let gate = Gate::new(*kind, (0..kind.arity()).collect(), params.to_vec()).unwrap();
        let inverse = gate.inverse().unwrap();
        c.add_op(CircuitOp::Gate(gate)).unwrap();
        c.add_op(CircuitOp::Gate(inverse)).unwrap();
        equivalent(&c, &Circuit::new(3, 0).unwrap());
    }
}

#[test]
fn complex_amplitudes_stay_finite_and_normalized() {
    let c = circuit(&[
        (GateKind::U3, vec![0], vec![0.3, 0.4, 0.5]),
        (GateKind::Ry, vec![1], vec![0.6]),
        (GateKind::Cz, vec![0, 2], vec![]),
        (GateKind::U2, vec![2], vec![0.1, 0.2]),
    ]);
    let state = simulate(&c, &SimulationOptions::default())
        .unwrap()
        .final_state;
    assert!((state.norm() - 1.0).abs() <= EPS);
    assert!(state
        .amplitudes()
        .iter()
        .all(|value: &Complex| value.is_finite()));
}
