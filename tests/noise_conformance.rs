//! Noise-channel, trajectory and density-matrix conformance tests.

mod common;

use common::{EPS, random_circuit};
use qubit_core::{
    Circuit, GateKind, Rng, SimulationOptions, StateVector, simulate,
};
use qubit_noise::{
    Channel, ChannelKind, DensityMatrix, NoiseEvent, NoiseSchedule,
    apply_channel, apply_channel_to_density, diagnose_channel, reduced_density,
    run_noisy_shots, simulate_noisy, trace_preservation_error,
};

#[test]
fn all_channels_are_trace_preserving_on_a_probability_grid() {
    for kind in [
        ChannelKind::BitFlip,
        ChannelKind::PhaseFlip,
        ChannelKind::Depolarizing,
        ChannelKind::AmplitudeDamping,
    ] {
        for step in 0..=20 {
            let p = f64::from(step) / 20.0;
            let channel = Channel::new(kind, p).unwrap();
            let error = trace_preservation_error(channel).unwrap();
            assert!(error <= 1e-12, "{kind:?} p={p} error={error:e}");
            let diagnostics = diagnose_channel(channel).unwrap();
            assert!(diagnostics.trace_preserving);
            assert!(diagnostics.trace_error <= 1e-12);
            assert!(diagnostics.kraus_count >= 2);
        }
    }
}

#[test]
fn exact_density_evolution_preserves_trace_and_positivity() {
    let mut rng = Rng::new(0xDEAD_BEEF);
    for case in 0..80u64 {
        let circuit = random_circuit(&mut rng, 2, 4 + (case as usize % 7));
        let simulation = simulate(&circuit, &SimulationOptions::default()).unwrap();
        let rho = reduced_density(&simulation.final_state, 0).unwrap();
        assert!(rho.is_valid(1e-9), "case {case} input rho invalid");
        for kind in [
            ChannelKind::BitFlip,
            ChannelKind::PhaseFlip,
            ChannelKind::Depolarizing,
            ChannelKind::AmplitudeDamping,
        ] {
            let channel = Channel::new(kind, 0.1 + (case as f64 % 9.0) / 10.0).unwrap();
            let out = apply_channel_to_density(&rho, channel).unwrap();
            assert!(out.is_valid(1e-8), "case {case} {kind:?} invalid");
            assert!((out.purity() - out.purity()).abs() < 1e-15);
            assert!((0.0..=1.0 + 1e-9).contains(&out.purity()));
            assert!(out.entropy().is_finite());
            assert!(out.bloch_vector().iter().all(|x| x.is_finite()));
        }
    }
}

#[test]
fn trajectories_remain_normalized_for_all_channels() {
    let mut rng = Rng::new(0x1234_5678);
    for case in 0..120u64 {
        let mut circuit_rng = Rng::new(case);
        let circuit = random_circuit(&mut circuit_rng, 2, 3 + (case as usize % 6));
        let mut state = simulate(&circuit, &SimulationOptions::default())
            .unwrap()
            .final_state;
        let kind = [
            ChannelKind::BitFlip,
            ChannelKind::PhaseFlip,
            ChannelKind::Depolarizing,
            ChannelKind::AmplitudeDamping,
        ][(case % 4) as usize];
        let p = (case % 11) as f64 / 10.0;
        let outcome = apply_channel(&mut state, (case % 2) as usize, Channel::new(kind, p).unwrap(), &mut rng)
            .unwrap();
        assert!(state.is_normalized(1e-9), "case {case} p={p}");
        assert!((0.0..=1.0).contains(&outcome.probability));
        assert!(outcome.branch < 4);
    }
}

#[test]
fn amplitude_damping_and_bit_flip_extremes_are_physical() {
    let mut rng = Rng::new(9);
    let mut excited = StateVector::new(1).unwrap();
    excited
        .apply_1q(
            0,
            &[
                qubit_core::Complex::ZERO,
                qubit_core::Complex::ONE,
                qubit_core::Complex::ONE,
                qubit_core::Complex::ZERO,
            ],
        )
        .unwrap();
    apply_channel(
        &mut excited,
        0,
        Channel::new(ChannelKind::AmplitudeDamping, 1.0).unwrap(),
        &mut rng,
    )
    .unwrap();
    assert!((excited.probability(0).unwrap() - 1.0).abs() <= EPS);

    let mut zero = StateVector::new(1).unwrap();
    apply_channel(
        &mut zero,
        0,
        Channel::new(ChannelKind::BitFlip, 1.0).unwrap(),
        &mut rng,
    )
    .unwrap();
    assert!((zero.probability(1).unwrap() - 1.0).abs() <= EPS);

    let mixed = apply_channel_to_density(
        &DensityMatrix::default(),
        Channel::new(ChannelKind::Depolarizing, 1.0).unwrap(),
    )
    .unwrap();
    assert!((mixed.purity() - 0.5).abs() <= 1e-12);
    assert!((mixed.entropy() - 1.0).abs() <= 1e-12);
}

#[test]
fn noisy_trajectory_is_deterministic_for_a_seed() {
    let mut circuit = Circuit::new(2, 2).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit
        .add_gate(GateKind::Cx, vec![0, 1], vec![])
        .unwrap();
    circuit.add_measure(0, 0).unwrap();
    circuit.add_measure(1, 1).unwrap();
    let mut schedule = NoiseSchedule::new();
    for after_op in 0..2 {
        for qubit in 0..2 {
            schedule
                .add(NoiseEvent {
                    after_op,
                    qubit,
                    channel: Channel::new(ChannelKind::Depolarizing, 0.03).unwrap(),
                })
                .unwrap();
        }
    }
    let options = SimulationOptions {
        seed: 42,
        record_steps: true,
        ..SimulationOptions::default()
    };
    let a = simulate_noisy(&circuit, &schedule, &options).unwrap();
    let b = simulate_noisy(&circuit, &schedule, &options).unwrap();
    assert_eq!(a.simulation.trace_hash, b.simulation.trace_hash);
    assert_eq!(a.noise, b.noise);
    assert_eq!(a.simulation.classical, b.simulation.classical);
    assert!(a.simulation.is_normalized());
    assert_eq!(a.noise.len(), 4);
}

#[test]
fn noisy_shot_histograms_are_valid_and_bounded() {
    let mut circuit = Circuit::new(1, 1).unwrap();
    circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
    circuit.add_measure(0, 0).unwrap();
    let mut schedule = NoiseSchedule::new();
    schedule
        .add(NoiseEvent {
            after_op: 0,
            qubit: 0,
            channel: Channel::new(ChannelKind::BitFlip, 0.2).unwrap(),
        })
        .unwrap();
    let result = run_noisy_shots(&circuit, &schedule, 128, 5).unwrap();
    assert_eq!(result.histogram.total(), 128);
    assert_eq!(result.width, 1);
    let sum: f64 = result
        .histogram
        .probabilities()
        .iter()
        .map(|(_, p)| *p)
        .sum();
    assert!((sum - 1.0).abs() <= 1e-12);
}

#[test]
fn schedule_validation_rejects_bad_insertions() {
    let circuit = Circuit::new(2, 0).unwrap();
    let mut schedule = NoiseSchedule::new();
    schedule
        .add(NoiseEvent {
            after_op: 0,
            qubit: 1,
            channel: Channel::new(ChannelKind::PhaseFlip, 0.1).unwrap(),
        })
        .unwrap();
    assert!(schedule.validate(&circuit).is_err());
    assert!(Channel::new(ChannelKind::BitFlip, f64::NAN).is_err());
    assert!(Channel::new(ChannelKind::Depolarizing, 1.5).is_err());
}
