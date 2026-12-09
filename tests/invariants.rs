//! Statevector, probability and measurement invariants over deterministic
//! random circuits.

mod common;

use common::{EPS, random_circuit, random_measured_circuit};
use qubit_core::{
    Circuit, Rng, SimulationOptions, run_shots, simulate,
};

#[test]
fn normalized_states_and_probability_mass_over_100_circuits() {
    for case in 0..100u64 {
        let qubits = 1 + (case as usize % 4);
        let mut rng = Rng::new(0x51A7_E000 + case);
        let circuit = random_circuit(&mut rng, qubits, 4 + (case as usize % 13));
        let options = SimulationOptions {
            seed: case,
            record_steps: true,
            max_steps: 64,
            ..SimulationOptions::default()
        };
        let simulation = simulate(&circuit, &options).unwrap();
        let state = &simulation.final_state;
        assert!(
            state.is_normalized(EPS),
            "case {case} norm {}",
            state.norm()
        );
        let probabilities = state.probabilities();
        assert_eq!(probabilities.len(), 1usize << qubits);
        let sum: f64 = probabilities.iter().sum();
        assert!((sum - 1.0).abs() <= EPS, "case {case} p-sum {sum}");
        assert!(probabilities
            .iter()
            .all(|p| p.is_finite() && *p >= 0.0 && *p <= 1.0));
        assert!(state.amplitudes().iter().all(|amplitude| amplitude.is_finite()));
        for step in &simulation.steps {
            assert!((step.norm - 1.0).abs() <= EPS);
            if let Some(probabilities) = &step.probabilities {
                let sum: f64 = probabilities.iter().sum();
                assert!((sum - 1.0).abs() <= 1e-8, "case {case} step {sum}");
            }
            if let Some(amplitudes) = &step.amplitudes {
                assert_eq!(amplitudes.len(), 1usize << qubits);
            }
        }
    }
}

#[test]
fn measurement_histograms_are_consistent_over_100_circuits() {
    for case in 0..100u64 {
        let qubits = 1 + (case as usize % 4);
        let mut rng = Rng::new(0xBEE5_0000 + case);
        let circuit = random_measured_circuit(&mut rng, qubits, 3 + (case as usize % 9));
        let shots = 24;
        let result = run_shots(&circuit, shots, case).unwrap();
        assert_eq!(result.histogram.total(), u64::from(shots));
        assert_eq!(result.width, circuit.histogram_width());
        assert!(result.width <= 8);
        let probabilities = result.histogram.probabilities();
        let sum: f64 = probabilities.iter().map(|(_, p)| *p).sum();
        assert!((sum - 1.0).abs() <= 1e-12, "case {case} histogram sum {sum}");
        assert!(probabilities.iter().all(|(_, p)| p.is_finite() && *p >= 0.0));
        for (key, _) in result.histogram.iter() {
            let bits = qubit_core::Histogram::format_key(key, result.width);
            assert_eq!(bits.len(), result.width);
        }
        let simulation = simulate(
            &circuit,
            &SimulationOptions {
                seed: case,
                ..SimulationOptions::default()
            },
        )
        .unwrap();
        assert!(simulation.is_normalized());
        assert_eq!(
            simulation.measurements.len(),
            circuit.measurement_count()
        );
        assert!(simulation
            .measurements
            .iter()
            .all(|m| m.value <= 1 && (0.0..=1.0).contains(&m.probability_one)));
    }
}

#[test]
fn measurement_probabilities_sum_to_one_for_every_qubit() {
    let mut circuit = Circuit::new(3, 0).unwrap();
    circuit.add_gate(qubit_core::GateKind::H, vec![0], vec![]).unwrap();
    circuit
        .add_gate(qubit_core::GateKind::Ry, vec![1], vec![0.7])
        .unwrap();
    circuit
        .add_gate(qubit_core::GateKind::Cx, vec![0, 2], vec![])
        .unwrap();
    let simulation = simulate(&circuit, &SimulationOptions::default()).unwrap();
    for qubit in 0..3 {
        let probability = simulation.final_state.measurement_probability(qubit).unwrap();
        assert!((simulation
            .final_state
            .probability_one(qubit)
            .unwrap()
            + (1.0 - probability)
            - 1.0)
            .abs()
            <= 1e-12);
    }
}

#[test]
fn trace_hash_is_reproducible_and_seed_sensitive() {
    let mut rng = Rng::new(771);
    let circuit = random_measured_circuit(&mut rng, 3, 8);
    let a = simulate(
        &circuit,
        &SimulationOptions {
            seed: 99,
            record_steps: true,
            ..SimulationOptions::default()
        },
    )
    .unwrap();
    let b = simulate(
        &circuit,
        &SimulationOptions {
            seed: 99,
            record_steps: true,
            ..SimulationOptions::default()
        },
    )
    .unwrap();
    let c = simulate(
        &circuit,
        &SimulationOptions {
            seed: 100,
            ..SimulationOptions::default()
        },
    )
    .unwrap();
    assert_eq!(a.trace_hash, b.trace_hash);
    assert_eq!(a.classical, b.classical);
    assert_eq!(a.steps.len(), b.steps.len());
    assert_ne!(a.trace_hash, c.trace_hash);
}

#[test]
fn basis_states_stay_normalized_under_identity_sequences() {
    for index in 0..16usize {
        let mut circuit = Circuit::new(4, 0).unwrap();
        for qubit in 0..4 {
            if index & (1 << qubit) != 0 {
                circuit.add_gate(qubit_core::GateKind::X, vec![qubit], vec![]).unwrap();
            }
        }
        let simulation = simulate(&circuit, &SimulationOptions::default()).unwrap();
        assert!((simulation.final_state.probability(index).unwrap() - 1.0).abs() <= EPS);
    }
}
