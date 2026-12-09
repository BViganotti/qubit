//! Kraus-operator noise channels and stochastic quantum trajectories.
//!
//! Each channel is defined by a small set of Kraus operators `K_i` satisfying
//! `sum_i K_i^dag K_i = I`. A trajectory samples branch `i` with probability
//! `||K_i psi||^2`, applies it and renormalizes. This is a real quantum
//! trajectory, not a classical ad-hoc perturbation.

use qubit_core::circuit::{MAX_SHOTS, run_shots};
use qubit_core::{
    bits_to_key, simulate_with_hook, Circuit, Complex, CoreError, CoreResult, GateMatrix,
    Histogram, HookEvent, Rng, Simulation, SimulationHook, SimulationOptions, StateVector,
};
use std::fmt;

/// Supported noise channel families.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelKind {
    /// Flip `|0>` and `|1>` with probability `p`.
    BitFlip,
    /// Apply Z with probability `p`.
    PhaseFlip,
    /// Apply X, Y or Z with probability `p/4` each, identity otherwise.
    Depolarizing,
    /// Amplitude damping with decay probability `gamma`.
    AmplitudeDamping,
}

impl ChannelKind {
    /// Canonical machine name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::BitFlip => "bit_flip",
            Self::PhaseFlip => "phase_flip",
            Self::Depolarizing => "depolarizing",
            Self::AmplitudeDamping => "amplitude_damping",
        }
    }

    /// Parses a machine name, accepting a few UI-friendly aliases.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "bit_flip" | "bitflip" | "bf" => Some(Self::BitFlip),
            "phase_flip" | "phaseflip" | "pf" => Some(Self::PhaseFlip),
            "depolarizing" | "depolarize" | "depol" => Some(Self::Depolarizing),
            "amplitude_damping" | "amplitude_damping_gamma" | "ampdamp" | "ad" => {
                Some(Self::AmplitudeDamping)
            }
            _ => None,
        }
    }

    /// Name of the parameter (`p` or `gamma`).
    #[must_use]
    pub const fn parameter_name(self) -> &'static str {
        match self {
            Self::AmplitudeDamping => "gamma",
            _ => "p",
        }
    }
}

impl fmt::Display for ChannelKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A configured noise channel with a probability in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    /// Channel family.
    pub kind: ChannelKind,
    /// Error probability (called `gamma` for amplitude damping).
    pub probability: f64,
}

impl Channel {
    /// Creates a channel, rejecting NaN/out-of-range probabilities.
    pub fn new(kind: ChannelKind, probability: f64) -> CoreResult<Self> {
        if !probability.is_finite() || !(0.0..=1.0).contains(&probability) {
            return Err(CoreError::InvalidParameter(
                "noise probability must be in [0, 1]",
            ));
        }
        Ok(Self { kind, probability })
    }

    /// Parses `name` with an explicit probability.
    pub fn parse(name: &str, probability: f64) -> CoreResult<Self> {
        let kind = ChannelKind::from_name(name)
            .ok_or(CoreError::InvalidParameter("unknown noise channel"))?;
        Self::new(kind, probability)
    }

    /// Builds the channel's Kraus operators.
    pub fn kraus(self) -> CoreResult<Kraus> {
        channel_kraus(self)
    }

    /// Human-readable label.
    #[must_use]
    pub fn label(self) -> String {
        format!("{}({})", self.kind.name(), self.probability)
    }
}

/// A complete Kraus decomposition.
#[derive(Clone, Debug)]
pub struct Kraus {
    operators: Vec<GateMatrix>,
}

impl Kraus {
    /// Constructs a Kraus set from 1..=4 single-qubit matrices.
    pub fn new(operators: Vec<GateMatrix>) -> CoreResult<Self> {
        if operators.is_empty() || operators.len() > 4 {
            return Err(CoreError::InvalidGate("Kraus set must have 1..=4 operators"));
        }
        if operators.iter().any(|op| op.side() != 2) {
            return Err(CoreError::InvalidGate("Kraus operators must be single-qubit"));
        }
        Ok(Self { operators })
    }

    /// Borrows the operators.
    #[must_use]
    pub fn operators(&self) -> &[GateMatrix] {
        &self.operators
    }

    /// Number of Kraus operators.
    #[must_use]
    pub fn len(&self) -> usize {
        self.operators.len()
    }

    /// Convenience inverse of [`Kraus::len`]. Always false for a valid set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Maximum absolute deviation of `sum K^dag K` from identity.
    #[must_use]
    pub fn completeness_error(&self) -> f64 {
        let mut sum = [Complex::ZERO; 4];
        for op in &self.operators {
            let product = match op.dagger().mul(op) {
                Ok(product) => product,
                Err(_) => return f64::INFINITY,
            };
            for (slot, value) in sum.iter_mut().zip(product.data()) {
                *slot += *value;
            }
        }
        let identity = [
            Complex::ONE,
            Complex::ZERO,
            Complex::ZERO,
            Complex::ONE,
        ];
        sum.iter()
            .zip(identity)
            .map(|(a, b)| (*a - b).abs())
            .fold(0.0_f64, f64::max)
    }

    /// True when the Kraus set is trace preserving within `eps`.
    #[must_use]
    pub fn is_complete(&self, eps: f64) -> bool {
        self.completeness_error() <= eps
    }
}

/// Builds Kraus operators for a channel.
pub fn channel_kraus(channel: Channel) -> CoreResult<Kraus> {
    let p = channel.probability;
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(CoreError::InvalidParameter(
            "noise probability must be in [0, 1]",
        ));
    }
    let operators = match channel.kind {
        ChannelKind::BitFlip => vec![scaled_identity((1.0 - p).sqrt()), pauli_scale(1, p.sqrt())],
        ChannelKind::PhaseFlip => vec![scaled_identity((1.0 - p).sqrt()), pauli_scale(3, p.sqrt())],
        ChannelKind::Depolarizing => vec![
            scaled_identity((1.0 - 0.75 * p).sqrt()),
            pauli_scale(1, (p / 4.0).sqrt()),
            pauli_scale(2, (p / 4.0).sqrt()),
            pauli_scale(3, (p / 4.0).sqrt()),
        ],
        ChannelKind::AmplitudeDamping => {
            let gamma = p;
            let k0 = matrix(
                Complex::ONE,
                Complex::ZERO,
                Complex::ZERO,
                Complex::real((1.0 - gamma).sqrt()),
            );
            let k1 = matrix(
                Complex::ZERO,
                Complex::real(gamma.sqrt()),
                Complex::ZERO,
                Complex::ZERO,
            );
            vec![k0, k1]
        }
    };
    Kraus::new(operators)
}

fn matrix(a: Complex, b: Complex, c: Complex, d: Complex) -> GateMatrix {
    GateMatrix::new(2, vec![a, b, c, d]).expect("2x2 matrix construction is infallible")
}

fn pauli_scale(which: u8, scale: f64) -> GateMatrix {
    let (a, b, c, d) = match which {
        1 => (Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO),
        2 => (
            Complex::ZERO,
            Complex::imaginary(-1.0),
            Complex::I,
            Complex::ZERO,
        ),
        _ => (Complex::ONE, Complex::ZERO, Complex::ZERO, Complex::real(-1.0)),
    };
    matrix(a.scale(scale), b.scale(scale), c.scale(scale), d.scale(scale))
}

fn scaled_identity(scale: f64) -> GateMatrix {
    matrix(
        Complex::real(scale),
        Complex::ZERO,
        Complex::ZERO,
        Complex::real(scale),
    )
}

/// One sampled channel branch.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelOutcome {
    /// Index of the applied Kraus operator.
    pub branch: usize,
    /// Conditional branch probability.
    pub probability: f64,
}

/// Applies one stochastic channel trajectory to a statevector.
pub fn apply_channel(
    state: &mut StateVector,
    qubit: usize,
    channel: Channel,
    rng: &mut Rng,
) -> CoreResult<ChannelOutcome> {
    let kraus = channel.kraus()?;
    let weights: Vec<f64> = kraus
        .operators()
        .iter()
        .map(|operator| kraus_weight(state, qubit, operator))
        .collect::<CoreResult<_>>()?;
    let total: f64 = weights.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        return Err(CoreError::MeasurementFailed);
    }
    let threshold = rng.next_f64() * total;
    let mut cumulative = 0.0;
    let mut chosen = None;
    for (index, weight) in weights.iter().enumerate() {
        if *weight <= 0.0 {
            continue;
        }
        cumulative += weight;
        chosen = Some(index);
        if threshold < cumulative {
            break;
        }
    }
    let branch = chosen.ok_or(CoreError::MeasurementFailed)?;
    let weight = weights[branch];
    let probability = (weight / total).clamp(0.0, 1.0);
    let operator = &kraus.operators()[branch];
    let data = operator.data();
    state.apply_1q(
        qubit,
        &[data[0], data[1], data[2], data[3]],
    )?;
    state.normalize()?;
    Ok(ChannelOutcome {
        branch,
        probability,
    })
}

fn kraus_weight(state: &StateVector, qubit: usize, operator: &GateMatrix) -> CoreResult<f64> {
    if qubit >= state.num_qubits() {
        return Err(CoreError::QubitIndex {
            index: qubit,
            num_qubits: state.num_qubits(),
        });
    }
    let data = operator.data();
    if data.len() != 4 {
        return Err(CoreError::InvalidGate("Kraus operator is not 2x2"));
    }
    let mask = 1usize << qubit;
    let mut weight = 0.0;
    for index in 0..state.len() {
        if index & mask != 0 {
            continue;
        }
        let a = state
            .amplitude(index)
            .ok_or(CoreError::Internal("state index missing"))?;
        let b = state
            .amplitude(index | mask)
            .ok_or(CoreError::Internal("state index missing"))?;
        let out0 = data[0].mul(a) + data[1].mul(b);
        let out1 = data[2].mul(a) + data[3].mul(b);
        weight += out0.norm_sqr() + out1.norm_sqr();
    }
    if !weight.is_finite() {
        return Err(CoreError::NonFinite("Kraus branch weight"));
    }
    Ok(weight)
}

/// One noise insertion point in a circuit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseEvent {
    /// Apply after this zero-based operation index.
    pub after_op: usize,
    /// Qubit affected by the channel.
    pub qubit: usize,
    /// Channel configuration.
    pub channel: Channel,
}

/// Hard cap on events in a schedule.
pub const MAX_NOISE_EVENTS: usize = 1024;

/// A bounded ordered list of noise insertions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoiseSchedule {
    events: Vec<NoiseEvent>,
}

impl NoiseSchedule {
    /// Creates an empty schedule.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an event, enforcing a hard cap.
    pub fn add(&mut self, event: NoiseEvent) -> CoreResult<()> {
        if self.events.len() >= MAX_NOISE_EVENTS {
            return Err(CoreError::Limit("too many noise events"));
        }
        if !event.channel.probability.is_finite()
            || !(0.0..=1.0).contains(&event.channel.probability)
        {
            return Err(CoreError::InvalidParameter("invalid noise probability"));
        }
        self.events.push(event);
        Ok(())
    }

    /// Borrows events in insertion order.
    #[must_use]
    pub fn events(&self) -> &[NoiseEvent] {
        &self.events
    }

    /// Number of events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// True when no noise is configured.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Validates insertion points and qubits against a circuit.
    pub fn validate(&self, circuit: &Circuit) -> CoreResult<()> {
        for event in &self.events {
            if event.after_op >= circuit.len() {
                return Err(CoreError::Limit("noise insertion point outside circuit"));
            }
            if event.qubit >= circuit.num_qubits() {
                return Err(CoreError::QubitIndex {
                    index: event.qubit,
                    num_qubits: circuit.num_qubits(),
                });
            }
            Channel::new(event.channel.kind, event.channel.probability)?;
        }
        Ok(())
    }

    /// Events whose insertion point is `op_index`.
    pub fn events_after(&self, op_index: usize) -> impl Iterator<Item = &NoiseEvent> {
        self.events
            .iter()
            .filter(move |event| event.after_op == op_index)
    }
}

/// Record of one sampled noise branch.
#[derive(Clone, Debug, PartialEq)]
pub struct NoiseRecord {
    /// Circuit operation after which the noise was applied.
    pub after_op: usize,
    /// Affected qubit.
    pub qubit: usize,
    /// Channel family.
    pub channel: ChannelKind,
    /// Configured probability.
    pub configured_probability: f64,
    /// Applied Kraus branch.
    pub branch: usize,
    /// Conditional branch probability.
    pub branch_probability: f64,
}

/// Adapter that applies a schedule inside the core simulator.
struct NoiseHook<'a> {
    schedule: &'a NoiseSchedule,
    records: &'a mut Vec<NoiseRecord>,
}

impl SimulationHook for NoiseHook<'_> {
    fn after_operation(
        &mut self,
        state: &mut StateVector,
        op_index: usize,
        rng: &mut Rng,
    ) -> CoreResult<Option<HookEvent>> {
        let mut labels = Vec::new();
        for event in self.schedule.events_after(op_index) {
            let outcome = apply_channel(state, event.qubit, event.channel, rng)?;
            self.records.push(NoiseRecord {
                after_op: op_index,
                qubit: event.qubit,
                channel: event.channel.kind,
                configured_probability: event.channel.probability,
                branch: outcome.branch,
                branch_probability: outcome.probability,
            });
            labels.push(format!(
                "noise({},q[{}],branch={},p={:.3})",
                event.channel.kind.name(),
                event.qubit,
                outcome.branch,
                outcome.probability
            ));
        }
        if labels.is_empty() {
            Ok(None)
        } else {
            Ok(Some(HookEvent {
                label: labels.join("+"),
                measurement: None,
            }))
        }
    }
}

/// Result of a noisy trajectory simulation.
#[derive(Clone, Debug)]
pub struct NoisySimulation {
    /// Underlying core simulation result.
    pub simulation: Simulation,
    /// Noise branches sampled in order.
    pub noise: Vec<NoiseRecord>,
}

/// Simulates a circuit with scheduled noise.
pub fn simulate_noisy(
    circuit: &Circuit,
    schedule: &NoiseSchedule,
    options: &SimulationOptions,
) -> CoreResult<NoisySimulation> {
    schedule.validate(circuit)?;
    let mut records = Vec::new();
    let mut hook = NoiseHook {
        schedule,
        records: &mut records,
    };
    let simulation = simulate_with_hook(circuit, options, &mut hook)?;
    Ok(NoisySimulation { simulation, noise: records })
}

/// Aggregate histogram from noisy shots.
#[derive(Clone, Debug)]
pub struct NoisyShotResults {
    /// Number of shots.
    pub shots: u32,
    /// Outcome histogram.
    pub histogram: Histogram,
    /// Display width.
    pub width: usize,
    /// Seed.
    pub seed: u64,
}

/// Runs independent noisy trajectories and aggregates outcomes.
pub fn run_noisy_shots(
    circuit: &Circuit,
    schedule: &NoiseSchedule,
    shots: u32,
    seed: u64,
) -> CoreResult<NoisyShotResults> {
    if shots == 0 || shots > MAX_SHOTS {
        return Err(CoreError::Limit("shot count outside supported range"));
    }
    schedule.validate(circuit)?;
    let width = circuit.histogram_width();
    let mut master = Rng::new(seed ^ 0x51ED_2701_9E37_79B9);
    let mut histogram = Histogram::new();
    for _ in 0..shots {
        let shot_seed = master.next_u64();
        let options = SimulationOptions {
            seed: shot_seed,
            record_steps: false,
            ..SimulationOptions::default()
        };
        let result = simulate_noisy(circuit, schedule, &options)?;
        let key = if circuit.has_measurements() {
            bits_to_key(&result.simulation.classical)
        } else {
            result.simulation.final_state.sample_basis(&mut master)? as u64
        };
        histogram.record(key);
    }
    Ok(NoisyShotResults {
        shots,
        histogram,
        width,
        seed,
    })
}

/// Uses the non-noisy shot runner when a schedule is empty.
pub fn run_shots_with_optional_noise(
    circuit: &Circuit,
    schedule: &NoiseSchedule,
    shots: u32,
    seed: u64,
) -> CoreResult<NoisyShotResults> {
    if schedule.is_empty() {
        let plain = run_shots(circuit, shots, seed)?;
        return Ok(NoisyShotResults {
            shots: plain.shots,
            histogram: plain.histogram,
            width: plain.width,
            seed: plain.seed,
        });
    }
    run_noisy_shots(circuit, schedule, shots, seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qubit_core::{CircuitOp, Gate, GateKind, MeasurementOutcome};

    fn assert_complete(channel: Channel) {
        let kraus = channel.kraus().unwrap();
        let error = kraus.completeness_error();
        assert!(error <= 1e-12, "{} error {error}", channel.label());
        assert!(kraus.is_complete(1e-9));
    }

    #[test]
    fn every_channel_is_trace_preserving() {
        for kind in [
            ChannelKind::BitFlip,
            ChannelKind::PhaseFlip,
            ChannelKind::Depolarizing,
            ChannelKind::AmplitudeDamping,
        ] {
            for p in [0.0, 0.1, 0.25, 0.5, 0.9, 1.0] {
                assert_complete(Channel::new(kind, p).unwrap());
            }
        }
    }

    #[test]
    fn channel_validation_rejects_bad_probabilities() {
        for p in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
            assert!(Channel::new(ChannelKind::BitFlip, p).is_err());
        }
        assert!(Channel::parse("bit_flip", 0.5).is_ok());
        assert!(Channel::parse("nope", 0.5).is_err());
        assert_eq!(ChannelKind::from_name("ampdamp"), Some(ChannelKind::AmplitudeDamping));
        assert_eq!(ChannelKind::from_name("unknown"), None);
        assert_eq!(ChannelKind::BitFlip.parameter_name(), "p");
        assert_eq!(ChannelKind::AmplitudeDamping.parameter_name(), "gamma");
        assert_eq!(Channel::new(ChannelKind::BitFlip, 0.25).unwrap().label(), "bit_flip(0.25)");
    }

    #[test]
    fn bit_flip_extremes() {
        let mut rng = Rng::new(1);
        let mut s = StateVector::new(1).unwrap();
        let out = apply_channel(&mut s, 0, Channel::new(ChannelKind::BitFlip, 0.0).unwrap(), &mut rng)
            .unwrap();
        assert_eq!(out.branch, 0);
        assert_eq!(s.probability(0), Some(1.0));
        let out = apply_channel(&mut s, 0, Channel::new(ChannelKind::BitFlip, 1.0).unwrap(), &mut rng)
            .unwrap();
        assert_eq!(out.branch, 1);
        assert_eq!(s.probability(1), Some(1.0));
    }

    #[test]
    fn phase_flip_changes_relative_phase() {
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
        let mut rng = Rng::new(1);
        apply_channel(&mut s, 0, Channel::new(ChannelKind::PhaseFlip, 1.0).unwrap(), &mut rng)
            .unwrap();
        let a = s.amplitude(0).unwrap();
        let b = s.amplitude(1).unwrap();
        assert!(a.re > 0.0);
        assert!(b.re < 0.0);
    }

    #[test]
    fn amplitude_damping_decays_excited_state() {
        let mut s = StateVector::new(1).unwrap();
        s.apply_1q(
            0,
            &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO],
        )
        .unwrap();
        let mut rng = Rng::new(1);
        let out = apply_channel(
            &mut s,
            0,
            Channel::new(ChannelKind::AmplitudeDamping, 1.0).unwrap(),
            &mut rng,
        )
        .unwrap();
        assert_eq!(out.branch, 1);
        assert_eq!(s.probability(0), Some(1.0));
    }

    #[test]
    fn depolarizing_is_normalized_for_extreme_probability() {
        for seed in 0..50 {
            let mut rng = Rng::new(seed);
            let mut s = StateVector::new(1).unwrap();
            s.apply_1q(
                0,
                &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO],
            )
            .unwrap();
            apply_channel(
                &mut s,
                0,
                Channel::new(ChannelKind::Depolarizing, 1.0).unwrap(),
                &mut rng,
            )
            .unwrap();
            assert!(s.is_normalized(1e-12));
            assert!((s.probability(0).unwrap() + s.probability(1).unwrap() - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn trajectory_statistics_track_probability() {
        let channel = Channel::new(ChannelKind::BitFlip, 0.3).unwrap();
        let mut ones = 0;
        for seed in 0..4000 {
            let mut rng = Rng::new(seed);
            let mut s = StateVector::new(1).unwrap();
            apply_channel(&mut s, 0, channel, &mut rng).unwrap();
            if s.probability(1).unwrap() > 0.9 {
                ones += 1;
            }
        }
        let rate = f64::from(ones) / 4000.0;
        assert!((0.25..=0.35).contains(&rate), "rate={rate}");
    }

    #[test]
    fn schedule_validation_and_lookup() {
        let mut circuit = Circuit::new(2, 0).unwrap();
        circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        let mut schedule = NoiseSchedule::new();
        assert!(schedule.is_empty());
        schedule
            .add(NoiseEvent {
                after_op: 0,
                qubit: 1,
                channel: Channel::new(ChannelKind::BitFlip, 0.1).unwrap(),
            })
            .unwrap();
        assert_eq!(schedule.len(), 1);
        assert!(schedule.validate(&circuit).is_ok());
        assert_eq!(schedule.events_after(0).count(), 1);
        assert_eq!(schedule.events_after(1).count(), 0);
        let mut bad = schedule.clone();
        bad.events[0].after_op = 9;
        assert!(bad.validate(&circuit).is_err());
        let mut bad = schedule.clone();
        bad.events[0].qubit = 9;
        assert!(bad.validate(&circuit).is_err());
    }

    #[test]
    fn multiple_events_on_one_operation_keep_insertion_order() {
        let mut circuit = Circuit::new(2, 0).unwrap();
        circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        circuit.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
        let mut schedule = NoiseSchedule::new();
        for qubit in [1, 0] {
            schedule
                .add(NoiseEvent {
                    after_op: 1,
                    qubit,
                    channel: Channel::new(ChannelKind::PhaseFlip, 0.0).unwrap(),
                })
                .unwrap();
        }
        let result = simulate_noisy(&circuit, &schedule, &SimulationOptions::default()).unwrap();
        assert_eq!(result.noise.len(), 2);
        assert_eq!(result.noise[0].qubit, 1);
        assert_eq!(result.noise[1].qubit, 0);
        assert_eq!(result.noise[0].branch, 0);
    }

    #[test]
    fn noisy_simulation_applies_after_gate() {
        let mut circuit = Circuit::new(1, 0).unwrap();
        circuit.add_gate(GateKind::X, vec![0], vec![]).unwrap();
        let mut schedule = NoiseSchedule::new();
        schedule
            .add(NoiseEvent {
                after_op: 0,
                qubit: 0,
                channel: Channel::new(ChannelKind::BitFlip, 1.0).unwrap(),
            })
            .unwrap();
        let result = simulate_noisy(&circuit, &schedule, &SimulationOptions::default()).unwrap();
        assert_eq!(result.simulation.final_state.probability(0), Some(1.0));
        assert_eq!(result.noise.len(), 1);
        assert_eq!(result.noise[0].branch, 1);
    }

    #[test]
    fn noisy_shots_are_consistent() {
        let mut circuit = Circuit::new(1, 1).unwrap();
        circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        circuit.add_measure(0, 0).unwrap();
        let schedule = NoiseSchedule::new();
        let result = run_shots_with_optional_noise(&circuit, &schedule, 200, 3).unwrap();
        assert_eq!(result.histogram.total(), 200);
        assert_eq!(result.histogram.distinct(), 2);

        let mut schedule = NoiseSchedule::new();
        schedule
            .add(NoiseEvent {
                after_op: 0,
                qubit: 0,
                channel: Channel::new(ChannelKind::BitFlip, 1.0).unwrap(),
            })
            .unwrap();
        let result = run_noisy_shots(&circuit, &schedule, 100, 3).unwrap();
        assert_eq!(result.histogram.total(), 100);
        assert!(run_noisy_shots(&circuit, &schedule, 0, 3).is_err());
    }

    #[test]
    fn noise_hook_rejects_out_of_range_qubit_at_apply_time() {
        let mut s = StateVector::new(1).unwrap();
        let mut rng = Rng::new(1);
        let channel = Channel::new(ChannelKind::BitFlip, 0.5).unwrap();
        assert!(apply_channel(&mut s, 3, channel, &mut rng).is_err());
    }

    #[test]
    fn noise_record_types_compile() {
        let r = NoiseRecord {
            after_op: 0,
            qubit: 0,
            channel: ChannelKind::BitFlip,
            configured_probability: 0.1,
            branch: 0,
            branch_probability: 0.9,
        };
        assert_eq!(r.channel.name(), "bit_flip");
        let _ = MeasurementOutcome::new(0, 0, 0.5).unwrap();
        let _ = Gate::one(GateKind::H, 0).unwrap();
        let _ = CircuitOp::Barrier { qubits: vec![0] };
    }
}
