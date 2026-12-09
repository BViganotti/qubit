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

#[test]
fn unitary_circuits_preserve_inner_products() {
    use common::random_circuit;
    use qubit_core::{Rng, StateVector};

    let mut rng = Rng::new(0x71E5);
    let circuit = random_circuit(&mut rng, 3, 14);
    let mut a = StateVector::from_basis(3, 1).unwrap();
    let mut b = StateVector::from_basis(3, 0).unwrap();
    let b_circuit = random_circuit(&mut rng, 3, 6);
    for op in b_circuit.ops() {
        if let qubit_core::CircuitOp::Gate(gate) = op {
            gate.apply(&mut b).unwrap();
        }
    }
    let mut before = Complex::ZERO;
    for i in 0..a.len() {
        before += a.amplitude(i).unwrap().conj() * b.amplitude(i).unwrap();
    }
    for op in circuit.ops() {
        if let qubit_core::CircuitOp::Gate(gate) = op {
            gate.apply(&mut a).unwrap();
            gate.apply(&mut b).unwrap();
        }
    }
    let mut after = Complex::ZERO;
    for i in 0..a.len() {
        after += a.amplitude(i).unwrap().conj() * b.amplitude(i).unwrap();
    }
    assert!((after - before).abs() <= 1e-11, "before={before:?} after={after:?}");
}

#[test]
fn marginals_match_reduced_density_diagonals() {
    use common::random_circuit;
    use qubit_core::{Rng, SimulationOptions, simulate};

    for case in 0..20u64 {
        let mut rng = Rng::new(0x2200 + case);
        let circuit = random_circuit(&mut rng, 4, 12);
        let state = simulate(&circuit, &SimulationOptions::default())
            .unwrap()
            .final_state;
        for qubit in 0..4 {
            let p1 = state.probability_one(qubit).unwrap();
            let rho = state.reduced_density(qubit).unwrap();
            assert!((rho[1][1].re - p1).abs() <= 1e-12, "case {case} qubit {qubit}");
            assert!((rho[0][0].re + rho[1][1].re - 1.0).abs() <= 1e-12);
            assert!((rho[0][1] - rho[1][0].conj()).abs() <= 1e-12);
        }
    }
}

#[test]
fn entanglement_entropy_of_bell_and_product_states() {
    use qubit_core::{Circuit, GateKind, SimulationOptions, simulate};
    use qubit_noise::DensityMatrix;

    let mut bell = Circuit::new(2, 0).unwrap();
    bell.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    bell.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    let state = simulate(&bell, &SimulationOptions::default())
        .unwrap()
        .final_state;
    let rho = DensityMatrix::from_state(&state, 0).unwrap();
    assert!((rho.entropy() - 1.0).abs() <= 1e-12);
    assert!((rho.purity() - 0.5).abs() <= 1e-12);

    let product = StateVector::new(2).unwrap();
    let rho = DensityMatrix::from_state(&product, 1).unwrap();
    assert!(rho.entropy().abs() <= 1e-12);
    assert!((rho.purity() - 1.0).abs() <= 1e-12);
}

#[test]
fn trace_step_hashes_advance_and_snapshots_stay_normalized() {
    use qubit_core::{Circuit, GateKind, SimulationOptions, simulate};
    use std::collections::HashSet;

    let mut circuit = Circuit::new(2, 1).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    circuit.add_gate(GateKind::Rz, vec![1], vec![0.3]).unwrap();
    circuit.add_measure(1, 0).unwrap();
    let simulation = simulate(
        &circuit,
        &SimulationOptions {
            seed: 88,
            record_steps: true,
            ..SimulationOptions::default()
        },
    )
    .unwrap();
    assert_eq!(simulation.steps.len(), 4);
    let mut hashes = HashSet::new();
    for step in &simulation.steps {
        assert!((step.norm - 1.0).abs() <= 1e-12);
        assert!(hashes.insert(step.hash.value()) || step.index == 0);
    }
    assert!(hashes.len() >= 3);
    assert!(!hashes.contains(&simulation.trace_hash.value()));
}

#[test]
fn barriers_do_not_change_probabilities_or_shot_histograms() {
    use qubit_core::{Circuit, GateKind, SimulationOptions, run_shots, simulate};

    let mut plain = Circuit::new(3, 3).unwrap();
    plain.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    plain.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    plain.add_gate(GateKind::Ry, vec![2], vec![0.4]).unwrap();
    plain.add_measure(2, 2).unwrap();
    let mut barred = plain.clone();
    barred.add_barrier_all().unwrap();
    let a = simulate(&plain, &SimulationOptions { seed: 5, ..Default::default() }).unwrap();
    let b = simulate(&barred, &SimulationOptions { seed: 5, ..Default::default() }).unwrap();
    for index in 0..8 {
        assert!((a.final_state.probability(index).unwrap() - b.final_state.probability(index).unwrap()).abs() <= 1e-12);
    }
    let shots_a = run_shots(&plain, 200, 5).unwrap();
    let shots_b = run_shots(&barred, 200, 5).unwrap();
    assert_eq!(shots_a.histogram, shots_b.histogram);
}

#[test]
fn random_parameter_inverses_multiply_to_identity() {
    use qubit_core::{GateKind, Rng};
    use qubit_opt::cancel::is_inverse_pair;

    let mut rng = Rng::new(0x1A2B3C);
    let kinds = [
        GateKind::Rx,
        GateKind::Ry,
        GateKind::Rz,
        GateKind::U1,
        GateKind::U2,
        GateKind::U3,
    ];
    for case in 0..100 {
        let kind = kinds[case % kinds.len()];
        let params: Vec<f64> = (0..kind.param_count())
            .map(|_| (rng.next_f64() * 4.0 - 2.0) * std::f64::consts::PI)
            .collect();
        let gate = qubit_core::Gate::new(kind, vec![0], params).unwrap();
        let inverse = gate.inverse().unwrap();
        assert!(is_inverse_pair(&gate, &inverse));
        let product = gate.matrix().unwrap().mul(&inverse.matrix().unwrap()).unwrap();
        assert!(product.identity_error() <= 1e-9, "case {case}");
    }
}

#[test]
fn qasm_parameter_formatting_is_bit_exact() {
    use qubit_core::{Circuit, Gate, GateKind, Rng};
    use qubit_qasm::{parse, write};

    let mut rng = Rng::new(0xF64);
    let mut tested = 0;
    while tested < 100 {
        let value = f64::from_bits(rng.next_u64());
        if !value.is_finite() || value == 0.0 {
            continue;
        }
        let mut circuit = Circuit::new(1, 0).unwrap();
        circuit
            .add_op(qubit_core::CircuitOp::Gate(
                Gate::rotation(GateKind::Ry, 0, value).unwrap(),
            ))
            .unwrap();
        let parsed = parse(&write(&circuit)).unwrap();
        let actual = match &parsed.ops()[0] {
            qubit_core::CircuitOp::Gate(gate) => gate.params[0],
            _ => panic!("expected gate"),
        };
        assert_eq!(actual.to_bits(), value.to_bits(), "value={value:e}");
        tested += 1;
    }
}

#[test]
fn uniform_three_qubit_histogram_approaches_three_bits_entropy() {
    use qubit_core::{Circuit, GateKind, run_shots};

    let mut circuit = Circuit::new(3, 3).unwrap();
    for qubit in 0..3 {
        circuit.add_gate(GateKind::H, vec![qubit], vec![]).unwrap();
        circuit.add_measure(qubit, qubit).unwrap();
    }
    let result = run_shots(&circuit, 5000, 31).unwrap();
    assert_eq!(result.histogram.distinct(), 8);
    let entropy = result.histogram.entropy();
    assert!((entropy - 3.0).abs() <= 0.08, "entropy={entropy}");
    let (_, count) = result.histogram.most_common().unwrap();
    assert!(count < 900);
}

#[test]
fn disjoint_gates_commute_exactly() {
    use qubit_core::{Circuit, GateKind, Rng, SimulationOptions, simulate};

    let mut rng = Rng::new(0xC0FFEE);
    for _ in 0..30 {
        let angle_a = rng.next_f64() * std::f64::consts::TAU;
        let angle_b = rng.next_f64() * std::f64::consts::TAU;
        let mut first = Circuit::new(3, 0).unwrap();
        first.add_gate(GateKind::Rx, vec![0], vec![angle_a]).unwrap();
        first.add_gate(GateKind::Ry, vec![2], vec![angle_b]).unwrap();
        first.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
        let mut second = Circuit::new(3, 0).unwrap();
        second.add_gate(GateKind::Ry, vec![2], vec![angle_b]).unwrap();
        second.add_gate(GateKind::Rx, vec![0], vec![angle_a]).unwrap();
        second.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
        let a = simulate(&first, &SimulationOptions::default()).unwrap().final_state;
        let b = simulate(&second, &SimulationOptions::default()).unwrap().final_state;
        for index in 0..8 {
            assert!((a.amplitude(index).unwrap() - b.amplitude(index).unwrap()).abs() <= 1e-12);
        }
    }
}

#[test]
fn json_numbers_roundtrip_f64_bits() {
    use qubit_core::Rng;
    use qubit_studio::json::{Json, parse};

    let mut rng = Rng::new(0x150C);
    let mut tested = 0;
    while tested < 200 {
        let value = f64::from_bits(rng.next_u64());
        if !value.is_finite() || value == 0.0 {
            continue;
        }
        let text = Json::number(value).to_string();
        let parsed = parse(&text).unwrap();
        let number = parsed.as_f64().unwrap();
        assert_eq!(number.to_bits(), value.to_bits(), "text={text}");
        tested += 1;
    }
}

#[test]
fn qasm_expression_precedence_matches_arithmetic() {
    use qubit_core::CircuitOp;
    use qubit_qasm::parse;

    let source = "OPENQASM 2.0; qreg q[1]; rx(1 + 2*3^2/6) q[0];";
    let circuit = parse(source).unwrap();
    match &circuit.ops()[0] {
        CircuitOp::Gate(gate) => assert!((gate.params[0] - 4.0).abs() <= 1e-12),
        _ => panic!("expected gate"),
    }
    let source = "OPENQASM 2.0; qreg q[1]; rx(-(2^3) + sin(pi/2)) q[0];";
    let circuit = parse(source).unwrap();
    match &circuit.ops()[0] {
        CircuitOp::Gate(gate) => assert!((gate.params[0] + 7.0).abs() <= 1e-12),
        _ => panic!("expected gate"),
    }
}
