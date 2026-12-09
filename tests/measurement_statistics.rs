//! Measurement statistics, collapse and histogram acceptance tests.

mod common;

use qubit_core::{
    Circuit, GateKind, Histogram, Rng, SimulationOptions, bits_to_key, run_shots,
    simulate,
};

#[test]
fn hadamard_shot_frequency_is_near_one_half() {
    let mut circuit = Circuit::new(1, 1).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_measure(0, 0).unwrap();
    let result = run_shots(&circuit, 20_000, 0x1234).unwrap();
    let p1 = result.histogram.probability(1);
    assert!((0.47..=0.53).contains(&p1), "p1={p1}");
    assert_eq!(result.histogram.total(), 20_000);
    assert_eq!(result.histogram.distinct(), 2);
}

#[test]
fn bell_measurements_are_perfectly_correlated() {
    let mut circuit = Circuit::new(2, 2).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    circuit.add_measure(0, 0).unwrap();
    circuit.add_measure(1, 1).unwrap();
    let result = run_shots(&circuit, 8_000, 77).unwrap();
    assert_eq!(result.histogram.count(0) + result.histogram.count(3), 8_000);
    assert_eq!(result.histogram.count(1), 0);
    assert_eq!(result.histogram.count(2), 0);
    assert!((result.histogram.probability(0) - 0.5).abs() < 0.03);
}

#[test]
fn rotation_probability_matches_analytic_formula() {
    let theta = 0.9;
    let mut circuit = Circuit::new(1, 1).unwrap();
    circuit
        .add_gate(GateKind::Ry, vec![0], vec![theta])
        .unwrap();
    circuit.add_measure(0, 0).unwrap();
    let analytic = (theta / 2.0).sin().powi(2);
    let result = run_shots(&circuit, 15_000, 4).unwrap();
    let observed = result.histogram.probability(1);
    assert!(
        (observed - analytic).abs() < 0.025,
        "observed={observed} analytic={analytic}"
    );
}

#[test]
fn repeated_measurement_is_idempotent() {
    let mut circuit = Circuit::new(1, 2).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_measure(0, 0).unwrap();
    circuit.add_measure(0, 1).unwrap();
    let result = run_shots(&circuit, 500, 99).unwrap();
    for (key, _) in result.histogram.iter() {
        let bits = qubit_core::key_to_bits(key, 2);
        assert_eq!(bits[0], bits[1], "key={key}");
    }
}

#[test]
fn deterministic_measurements_repeat_for_a_seed() {
    let mut circuit = Circuit::new(3, 3).unwrap();
    for qubit in 0..3 {
        circuit.add_gate(GateKind::H, vec![qubit], vec![]).unwrap();
        circuit.add_measure(qubit, qubit).unwrap();
    }
    let a = run_shots(&circuit, 1000, 123).unwrap();
    let b = run_shots(&circuit, 1000, 123).unwrap();
    assert_eq!(a.histogram, b.histogram);
    let c = run_shots(&circuit, 1000, 124).unwrap();
    assert_ne!(a.histogram, c.histogram);
}

#[test]
fn reset_clears_measurement_outcomes() {
    let mut circuit = Circuit::new(1, 1).unwrap();
    circuit.add_gate(GateKind::X, vec![0], vec![]).unwrap();
    circuit.add_reset(0).unwrap();
    circuit.add_measure(0, 0).unwrap();
    let result = run_shots(&circuit, 100, 1).unwrap();
    assert_eq!(result.histogram.count(0), 100);
    assert_eq!(run_shots(&Circuit::new(1, 0).unwrap(), 10, 1).unwrap().histogram.total(), 10);
}

#[test]
fn histogram_helpers_are_consistent() {
    let mut histogram = Histogram::new();
    histogram.extend(&[0, 1, 1, 2]);
    assert_eq!(histogram.total(), 4);
    assert_eq!(histogram.count(1), 2);
    assert_eq!(Histogram::format_key(bits_to_key(&[1, 0, 1]), 3), "101");
    let probabilities = histogram.probabilities();
    assert!((probabilities.iter().map(|(_, p)| *p).sum::<f64>() - 1.0).abs() <= 1e-12);
    assert_eq!(histogram.most_common(), Some((1, 2)));
}

#[test]
fn sampling_collapses_without_losing_normalization() {
    let mut circuit = Circuit::new(2, 0).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
    let mut rng = Rng::new(5);
    for _ in 0..100 {
        let mut simulation = simulate(
            &circuit,
            &SimulationOptions {
                seed: rng.next_u64(),
                ..SimulationOptions::default()
            },
        )
        .unwrap();
        let bit = simulation.final_state.measure_qubit(0, &mut rng).unwrap();
        assert!(simulation.final_state.is_normalized(1e-9));
        let other = simulation.final_state.measurement_probability(1).unwrap();
        if bit == 0 {
            assert!((other - 0.0).abs() <= 1e-9);
        } else {
            assert!((other - 1.0).abs() <= 1e-9);
        }
    }
}
