//! Circuit model, deterministic simulation and shot sampling.
//!
//! A [`Circuit`] is a bounded list of gates, measurements, resets and barriers.
//! Simulation is deterministic for a given seed. Step snapshots are recorded
//! only within explicit memory limits so a careless request cannot allocate an
//! unbounded trace.

use crate::complex::Complex;
use crate::error::{CoreError, CoreResult};
use crate::gates::{Gate, GateKind};
use crate::measure::{Histogram, MeasurementOutcome, bits_to_key};
use crate::rng::Rng;
use crate::state::{MAX_QUBITS, StateVector};
use crate::trace::TraceHash;
use std::fmt;

/// Hard cap on operations in one circuit.
pub const MAX_OPS: usize = 4096;
/// Hard cap on classical bits in one circuit.
pub const MAX_CLBITS: usize = 64;
/// Hard cap on qubits named by one barrier.
pub const MAX_BARRIER_QUBITS: usize = 64;
/// Hard cap on sampled shots per request.
pub const MAX_SHOTS: u32 = 100_000;
/// Default maximum number of recorded step snapshots.
pub const MAX_TRACE_STEPS: usize = 512;
/// Full amplitudes are recorded only up to this many qubits.
pub const MAX_STEP_AMPLITUDE_QUBITS: usize = 10;
/// Probabilities are recorded only up to this many qubits.
pub const MAX_STEP_PROBABILITY_QUBITS: usize = 14;

/// One operation in a circuit.
#[derive(Clone, Debug, PartialEq)]
pub enum CircuitOp {
    /// A unitary gate.
    Gate(Gate),
    /// Projective measurement of a qubit into a classical bit.
    Measure {
        /// Qubit to measure.
        qubit: usize,
        /// Classical bit receiving the result.
        cbit: usize,
    },
    /// Measure-and-reset of a qubit.
    Reset {
        /// Qubit to reset.
        qubit: usize,
    },
    /// Compiler/visualization barrier; has no state effect.
    Barrier {
        /// Qubits covered by the barrier.
        qubits: Vec<usize>,
    },
}

impl CircuitOp {
    /// Human-readable label used by APIs and snapshots.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Gate(gate) => gate.label(),
            Self::Measure { qubit, cbit } => format!("measure q[{qubit}] -> c[{cbit}]"),
            Self::Reset { qubit } => format!("reset q[{qubit}]"),
            Self::Barrier { qubits } => {
                let list = qubits
                    .iter()
                    .map(|q| format!("q[{q}]"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("barrier {list}")
            }
        }
    }

    /// Short operation category.
    #[must_use]
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Gate(_) => "gate",
            Self::Measure { .. } => "measure",
            Self::Reset { .. } => "reset",
            Self::Barrier { .. } => "barrier",
        }
    }

    /// Every qubit referenced by the operation.
    #[must_use]
    pub fn qubits(&self) -> Vec<usize> {
        match self {
            Self::Gate(gate) => gate.qubits.clone(),
            Self::Measure { qubit, .. } | Self::Reset { qubit } => vec![*qubit],
            Self::Barrier { qubits } => qubits.clone(),
        }
    }

    /// True for unitary gates.
    #[must_use]
    pub const fn is_gate(&self) -> bool {
        matches!(self, Self::Gate(_))
    }
}

/// A bounded quantum/classical circuit.
#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    num_qubits: usize,
    num_clbits: usize,
    ops: Vec<CircuitOp>,
}

impl Circuit {
    /// Creates an empty circuit.
    pub fn new(num_qubits: usize, num_clbits: usize) -> CoreResult<Self> {
        if num_qubits == 0 || num_qubits > MAX_QUBITS {
            return Err(CoreError::QubitCount {
                requested: num_qubits,
                max: MAX_QUBITS,
            });
        }
        if num_clbits > MAX_CLBITS {
            return Err(CoreError::TooManyClbits {
                count: num_clbits,
                max: MAX_CLBITS,
            });
        }
        Ok(Self {
            num_qubits,
            num_clbits,
            ops: Vec::new(),
        })
    }

    /// Creates a circuit from operations, validating every entry.
    pub fn from_ops(
        num_qubits: usize,
        num_clbits: usize,
        ops: Vec<CircuitOp>,
    ) -> CoreResult<Self> {
        let mut circuit = Self::new(num_qubits, num_clbits)?;
        for op in ops {
            circuit.add_op(op)?;
        }
        Ok(circuit)
    }

    /// Number of qubits.
    #[must_use]
    pub const fn num_qubits(&self) -> usize {
        self.num_qubits
    }

    /// Number of classical bits.
    #[must_use]
    pub const fn num_clbits(&self) -> usize {
        self.num_clbits
    }

    /// Operations in program order.
    #[must_use]
    pub fn ops(&self) -> &[CircuitOp] {
        &self.ops
    }

    /// Mutable operations. Mutating callers must keep indices and caps valid;
    /// prefer [`Circuit::from_ops`] for wholesale replacement.
    pub fn ops_mut(&mut self) -> &mut Vec<CircuitOp> {
        &mut self.ops
    }

    /// Number of operations.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// True when the circuit has no operations.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Number of unitary gates.
    #[must_use]
    pub fn gate_count(&self) -> usize {
        self.ops.iter().filter(|op| op.is_gate()).count()
    }

    /// Number of measurements.
    #[must_use]
    pub fn measurement_count(&self) -> usize {
        self.ops
            .iter()
            .filter(|op| matches!(op, CircuitOp::Measure { .. }))
            .count()
    }

    /// True when any classical measurement exists.
    #[must_use]
    pub fn has_measurements(&self) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, CircuitOp::Measure { .. }))
    }

    /// Width of the histogram key: classical bits if measured, else qubits.
    #[must_use]
    pub fn histogram_width(&self) -> usize {
        if self.has_measurements() {
            self.num_clbits
        } else {
            self.num_qubits
        }
    }

    /// Adds one validated operation.
    pub fn add_op(&mut self, op: CircuitOp) -> CoreResult<()> {
        if self.ops.len() >= MAX_OPS {
            return Err(CoreError::TooManyOps {
                count: self.ops.len() + 1,
                max: MAX_OPS,
            });
        }
        match &op {
            CircuitOp::Gate(gate) => {
                gate.validate_width(self.num_qubits)?;
            }
            CircuitOp::Measure { qubit, cbit } => {
                self.check_qubit(*qubit)?;
                if *cbit >= self.num_clbits {
                    return Err(CoreError::ClbitIndex {
                        index: *cbit,
                        num_clbits: self.num_clbits,
                    });
                }
            }
            CircuitOp::Reset { qubit } => self.check_qubit(*qubit)?,
            CircuitOp::Barrier { qubits } => {
                if qubits.len() > MAX_BARRIER_QUBITS {
                    return Err(CoreError::Limit("too many qubits in barrier"));
                }
                for &qubit in qubits {
                    self.check_qubit(qubit)?;
                }
            }
        }
        self.ops.push(op);
        Ok(())
    }

    /// Adds a gate from its parts.
    pub fn add_gate(
        &mut self,
        kind: GateKind,
        qubits: Vec<usize>,
        params: Vec<f64>,
    ) -> CoreResult<()> {
        let gate = Gate::new(kind, qubits, params)?;
        self.add_op(CircuitOp::Gate(gate))
    }

    /// Adds a measurement.
    pub fn add_measure(&mut self, qubit: usize, cbit: usize) -> CoreResult<()> {
        self.add_op(CircuitOp::Measure { qubit, cbit })
    }

    /// Adds a reset.
    pub fn add_reset(&mut self, qubit: usize) -> CoreResult<()> {
        self.add_op(CircuitOp::Reset { qubit })
    }

    /// Adds a barrier over all qubits.
    pub fn add_barrier_all(&mut self) -> CoreResult<()> {
        let qubits = (0..self.num_qubits).collect();
        self.add_op(CircuitOp::Barrier { qubits })
    }

    /// Adds a barrier over selected qubits.
    pub fn add_barrier(&mut self, qubits: Vec<usize>) -> CoreResult<()> {
        self.add_op(CircuitOp::Barrier { qubits })
    }

    fn check_qubit(&self, qubit: usize) -> CoreResult<()> {
        if qubit >= self.num_qubits {
            return Err(CoreError::QubitIndex {
                index: qubit,
                num_qubits: self.num_qubits,
            });
        }
        Ok(())
    }

    /// Re-validates every operation. Useful after deliberate mutation through
    /// [`Circuit::ops_mut`].
    pub fn validate(&self) -> CoreResult<()> {
        let mut scratch = Circuit::new(self.num_qubits, self.num_clbits)?;
        for op in &self.ops {
            scratch.add_op(op.clone())?;
        }
        Ok(())
    }
}

impl fmt::Display for Circuit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Circuit({} qubits, {} clbits, {} ops)",
            self.num_qubits,
            self.num_clbits,
            self.ops.len()
        )
    }
}

/// Snapshot of the state after one operation.
#[derive(Clone, Debug)]
pub struct StepSnapshot {
    /// Zero-based operation index.
    pub index: usize,
    /// Operation label.
    pub operation: String,
    /// Operation kind (`gate`, `measure`, `reset`, `barrier`).
    pub kind: &'static str,
    /// Norm after the operation.
    pub norm: f64,
    /// Full amplitudes when within the recording limit.
    pub amplitudes: Option<Vec<Complex>>,
    /// Basis probabilities when within the recording limit.
    pub probabilities: Option<Vec<f64>>,
    /// Classical register after the operation.
    pub classical: Vec<u8>,
    /// Measurement/reset record produced by this operation, if any.
    pub measurement: Option<MeasurementOutcome>,
    /// Chained operation-trace hash at this step.
    pub hash: TraceHash,
}

/// Options controlling simulation and step recording.
#[derive(Clone, Debug, PartialEq)]
pub struct SimulationOptions {
    /// Deterministic seed for measurements and resets.
    pub seed: u64,
    /// Whether to capture step snapshots.
    pub record_steps: bool,
    /// Maximum snapshots to retain.
    pub max_steps: usize,
    /// Record amplitudes up to this qubit count.
    pub amplitude_qubit_limit: usize,
    /// Record probabilities up to this qubit count.
    pub probability_qubit_limit: usize,
}

impl Default for SimulationOptions {
    fn default() -> Self {
        Self {
            seed: 0,
            record_steps: false,
            max_steps: MAX_TRACE_STEPS,
            amplitude_qubit_limit: MAX_STEP_AMPLITUDE_QUBITS,
            probability_qubit_limit: MAX_STEP_PROBABILITY_QUBITS,
        }
    }
}

/// Result of one deterministic simulation.
#[derive(Clone, Debug)]
pub struct Simulation {
    /// Final statevector.
    pub final_state: StateVector,
    /// Classical register values at the end.
    pub classical: Vec<u8>,
    /// Measurement records in order.
    pub measurements: Vec<MeasurementOutcome>,
    /// Captured steps (possibly truncated).
    pub steps: Vec<StepSnapshot>,
    /// True when operation count exceeded `max_steps` or retained steps.
    pub steps_truncated: bool,
    /// Final chained trace hash including the final state.
    pub trace_hash: TraceHash,
    /// Seed actually used.
    pub seed: u64,
}

/// Additional event emitted by a simulation hook after an operation.
#[derive(Clone, Debug, PartialEq)]
pub struct HookEvent {
    /// Label appended to the operation description.
    pub label: String,
    /// Optional measurement-like record.
    pub measurement: Option<MeasurementOutcome>,
}

/// Optional extension point applied after every circuit operation.
///
/// The noise crate uses this to insert stochastic channels without duplicating
/// the circuit simulator. Hooks must preserve state normalization and must not
/// mutate the circuit.
pub trait SimulationHook {
    /// Called after operation `op_index` has been applied.
    fn after_operation(
        &mut self,
        state: &mut StateVector,
        op_index: usize,
        rng: &mut Rng,
    ) -> CoreResult<Option<HookEvent>>;
}

struct NoopHook;

impl SimulationHook for NoopHook {
    fn after_operation(
        &mut self,
        _state: &mut StateVector,
        _op_index: usize,
        _rng: &mut Rng,
    ) -> CoreResult<Option<HookEvent>> {
        Ok(None)
    }
}

impl Simulation {
    /// Basis probabilities of the final state.
    #[must_use]
    pub fn probabilities(&self) -> Vec<f64> {
        self.final_state.probabilities()
    }

    /// True when the final state is normalized within tolerance.
    #[must_use]
    pub fn is_normalized(&self) -> bool {
        self.final_state.is_normalized(1e-9)
    }

    /// Classical register as a binary key (bit 0 least significant).
    #[must_use]
    pub fn classical_key(&self) -> u64 {
        bits_to_key(&self.classical)
    }
}

/// Simulates a circuit, applying gates, measurements, resets and barriers.
pub fn simulate(circuit: &Circuit, options: &SimulationOptions) -> CoreResult<Simulation> {
    simulate_with_hook(circuit, options, &mut NoopHook)
}

/// Simulates a circuit with an operation hook (used by noise channels).
pub fn simulate_with_hook(
    circuit: &Circuit,
    options: &SimulationOptions,
    hook: &mut dyn SimulationHook,
) -> CoreResult<Simulation> {
    circuit.validate()?;
    let mut state = StateVector::new(circuit.num_qubits())?;
    let mut classical = vec![0u8; circuit.num_clbits()];
    let mut measurements = Vec::new();
    let mut steps = Vec::new();
    let mut rng = Rng::new(options.seed);
    let mut trace = TraceHash::new();
    trace.mix_str("qubit-simulation-v1");
    trace.mix_u64(options.seed);
    trace.mix_u64(circuit.num_qubits() as u64);
    trace.mix_u64(circuit.num_clbits() as u64);
    let mut truncated = false;

    for (index, op) in circuit.ops().iter().enumerate() {
        let mut record = None;
        match op {
            CircuitOp::Gate(gate) => gate.apply(&mut state)?,
            CircuitOp::Measure { qubit, cbit } => {
                let p1 = state.measurement_probability(*qubit)?;
                let value = state.measure_qubit(*qubit, &mut rng)?;
                classical[*cbit] = value;
                let outcome = MeasurementOutcome::new(*qubit, value, p1)?;
                measurements.push(outcome);
                record = Some(outcome);
            }
            CircuitOp::Reset { qubit } => {
                let p1 = state.measurement_probability(*qubit)?;
                let value = state.reset_qubit(*qubit, &mut rng)?;
                let outcome = MeasurementOutcome::new(*qubit, value, p1)?;
                measurements.push(outcome);
                record = Some(outcome);
            }
            CircuitOp::Barrier { .. } => {}
        }

        trace.mix_str(&op.label());
        if let Some(outcome) = record {
            trace.mix_u64(u64::from(outcome.value));
        }

        let hook_event = hook.after_operation(&mut state, index, &mut rng)?;
        if let Some(event) = &hook_event {
            trace.mix_str(&event.label);
            if let Some(outcome) = event.measurement {
                trace.mix_u64(u64::from(outcome.value));
                measurements.push(outcome);
            }
        }
        if !state.is_normalized(1e-9) {
            return Err(CoreError::Internal("state lost normalization"));
        }

        if options.record_steps {
            if steps.len() < options.max_steps {
                let amplitudes = if circuit.num_qubits() <= options.amplitude_qubit_limit {
                    Some(state.amplitudes().to_vec())
                } else {
                    None
                };
                let probabilities = if circuit.num_qubits() <= options.probability_qubit_limit {
                    Some(state.probabilities())
                } else {
                    None
                };
                let operation = match &hook_event {
                    Some(event) => format!("{} | {}", op.label(), event.label),
                    None => op.label(),
                };
                let hook_measurement = hook_event.as_ref().and_then(|event| event.measurement);
                steps.push(StepSnapshot {
                    index,
                    operation,
                    kind: op.kind_name(),
                    norm: state.norm(),
                    amplitudes,
                    probabilities,
                    classical: classical.clone(),
                    measurement: record.or(hook_measurement),
                    hash: trace,
                });
            } else {
                truncated = true;
            }
        }
    }

    trace.mix_state(state.amplitudes());
    Ok(Simulation {
        final_state: state,
        classical,
        measurements,
        steps,
        steps_truncated: truncated,
        trace_hash: trace,
        seed: options.seed,
    })
}

/// Aggregate result of many independent shots.
#[derive(Clone, Debug)]
pub struct ShotResults {
    /// Number of requested shots.
    pub shots: u32,
    /// Histogram of classical outcomes, or final basis samples when unmeasured.
    pub histogram: Histogram,
    /// Width used to display histogram keys.
    pub width: usize,
    /// Seed used for the master shot stream.
    pub seed: u64,
}

/// Runs `shots` independent simulations and returns a histogram.
///
/// If the circuit contains measurements, keys are built from the classical
/// register. Otherwise the final computational-basis state is sampled.
pub fn run_shots(circuit: &Circuit, shots: u32, seed: u64) -> CoreResult<ShotResults> {
    if shots == 0 || shots > MAX_SHOTS {
        return Err(CoreError::Limit("shot count outside supported range"));
    }
    circuit.validate()?;
    let width = circuit.histogram_width();
    if width > 64 {
        return Err(CoreError::Limit("histogram width exceeds 64 bits"));
    }
    let options = SimulationOptions {
        seed,
        record_steps: false,
        ..SimulationOptions::default()
    };
    let mut master = Rng::new(seed ^ 0xA5A5_5A5A_D3C1_B2E7);
    let mut histogram = Histogram::new();
    for _ in 0..shots {
        let shot_seed = master.next_u64();
        let shot_options = SimulationOptions {
            seed: shot_seed,
            ..options.clone()
        };
        let result = simulate(circuit, &shot_options)?;
        let key = if circuit.has_measurements() {
            bits_to_key(&result.classical)
        } else {
            result.final_state.sample_basis(&mut master)? as u64
        };
        histogram.record(key);
    }
    Ok(ShotResults {
        shots,
        histogram,
        width,
        seed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bell_circuit() -> Circuit {
        let mut c = Circuit::new(2, 2).unwrap();
        c.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        c.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
        c.add_measure(0, 0).unwrap();
        c.add_measure(1, 1).unwrap();
        c
    }

    #[test]
    fn new_circuit_limits() {
        assert!(Circuit::new(0, 0).is_err());
        assert!(Circuit::new(MAX_QUBITS + 1, 0).is_err());
        assert!(Circuit::new(2, MAX_CLBITS + 1).is_err());
        let c = Circuit::new(2, 2).unwrap();
        assert!(c.is_empty());
        assert_eq!(c.num_qubits(), 2);
        assert_eq!(c.num_clbits(), 2);
        assert_eq!(format!("{c}"), "Circuit(2 qubits, 2 clbits, 0 ops)");
    }

    #[test]
    fn add_operations_validates_indices() {
        let mut c = Circuit::new(2, 1).unwrap();
        assert!(c.add_gate(GateKind::H, vec![2], vec![]).is_err());
        assert!(c.add_measure(0, 1).is_err());
        assert!(c.add_measure(2, 0).is_err());
        assert!(c.add_reset(2).is_err());
        assert!(c.add_gate(GateKind::Cx, vec![0, 0], vec![]).is_err());
        assert!(c.add_barrier(vec![0, 7]).is_err());
        assert!(c.add_gate(GateKind::H, vec![0], vec![]).is_ok());
        assert_eq!(c.gate_count(), 1);
        assert_eq!(c.len(), 1);
        c.add_barrier_all().unwrap();
        assert_eq!(c.len(), 2);
        assert!(c.validate().is_ok());
    }

    #[test]
    fn op_qubits_and_labels() {
        let gate = CircuitOp::Gate(Gate::one(GateKind::H, 0).unwrap());
        assert_eq!(gate.qubits(), vec![0]);
        assert_eq!(gate.label(), "h");
        assert_eq!(gate.kind_name(), "gate");
        let m = CircuitOp::Measure { qubit: 1, cbit: 2 };
        assert_eq!(m.qubits(), vec![1]);
        assert_eq!(m.label(), "measure q[1] -> c[2]");
        assert_eq!(m.kind_name(), "measure");
        let r = CircuitOp::Reset { qubit: 3 };
        assert_eq!(r.label(), "reset q[3]");
        let b = CircuitOp::Barrier { qubits: vec![0, 1] };
        assert_eq!(b.label(), "barrier q[0],q[1]");
        assert_eq!(b.kind_name(), "barrier");
        assert!(!b.is_gate());
    }

    #[test]
    fn empty_and_identity_simulations() {
        let c = Circuit::new(3, 0).unwrap();
        let sim = simulate(&c, &SimulationOptions::default()).unwrap();
        assert_eq!(sim.final_state.probability(0), Some(1.0));
        assert!(sim.is_normalized());
        assert_eq!(sim.classical_key(), 0);
        assert!(sim.measurements.is_empty());
        let mut c2 = c.clone();
        c2.add_gate(GateKind::Id, vec![0], vec![]).unwrap();
        let sim2 = simulate(&c2, &SimulationOptions::default()).unwrap();
        assert_eq!(sim2.final_state.probability(0), Some(1.0));
    }

    #[test]
    fn bell_state_simulation() {
        let c = bell_circuit();
        let sim = simulate(&c, &SimulationOptions { seed: 7, ..Default::default() }).unwrap();
        let p0 = sim.final_state.probability(0).unwrap();
        let p3 = sim.final_state.probability(3).unwrap();
        assert!((p0 + p3 - 1.0).abs() < 1e-12);
        assert!(p0 > 0.99 || p3 > 0.99);
        assert_eq!(sim.measurements.len(), 2);
        assert_eq!(sim.classical[0], sim.classical[1]);
        assert!(sim.is_normalized());
        assert_eq!(bell_circuit().histogram_width(), 2);

        let mut unmeasured = Circuit::new(2, 0).unwrap();
        unmeasured.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        unmeasured.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
        let sim = simulate(&unmeasured, &SimulationOptions::default()).unwrap();
        assert!((sim.final_state.probability(0).unwrap() - 0.5).abs() < 1e-12);
        assert!((sim.final_state.probability(3).unwrap() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn simulation_is_deterministic_for_seed() {
        let c = bell_circuit();
        let a = simulate(&c, &SimulationOptions { seed: 99, ..Default::default() }).unwrap();
        let b = simulate(&c, &SimulationOptions { seed: 99, ..Default::default() }).unwrap();
        assert_eq!(a.classical, b.classical);
        assert_eq!(a.trace_hash, b.trace_hash);
        let d = simulate(&c, &SimulationOptions { seed: 100, ..Default::default() }).unwrap();
        assert_ne!(a.trace_hash, d.trace_hash);
    }

    #[test]
    fn step_recording_includes_bounded_state() {
        let c = bell_circuit();
        let sim = simulate(
            &c,
            &SimulationOptions {
                seed: 3,
                record_steps: true,
                max_steps: 16,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sim.steps.len(), 4);
        assert!(!sim.steps_truncated);
        let first = &sim.steps[0];
        assert_eq!(first.index, 0);
        assert_eq!(first.operation, "h");
        assert_eq!(first.kind, "gate");
        assert!(first.amplitudes.is_some());
        assert!(first.probabilities.is_some());
        assert!(first.measurement.is_none());
        assert!(sim.steps[2].measurement.is_some());
        assert!((first.norm - 1.0).abs() < 1e-12);
        assert!(first.classical.iter().all(|&b| b == 0));
    }

    #[test]
    fn step_recording_truncates() {
        let c = bell_circuit();
        let sim = simulate(
            &c,
            &SimulationOptions {
                record_steps: true,
                max_steps: 2,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sim.steps.len(), 2);
        assert!(sim.steps_truncated);
    }

    #[test]
    fn large_register_skips_amplitudes_but_keeps_steps() {
        let mut c = Circuit::new(12, 0).unwrap();
        c.add_gate(GateKind::X, vec![0], vec![]).unwrap();
        let sim = simulate(
            &c,
            &SimulationOptions {
                record_steps: true,
                amplitude_qubit_limit: 4,
                probability_qubit_limit: 4,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sim.steps.len(), 1);
        assert!(sim.steps[0].amplitudes.is_none());
        assert!(sim.steps[0].probabilities.is_none());
        assert!((sim.steps[0].norm - 1.0).abs() < 1e-12);
    }

    #[test]
    fn reset_is_recorded() {
        let mut c = Circuit::new(1, 0).unwrap();
        c.add_gate(GateKind::X, vec![0], vec![]).unwrap();
        c.add_reset(0).unwrap();
        let sim = simulate(&c, &SimulationOptions::default()).unwrap();
        assert_eq!(sim.final_state.probability(0), Some(1.0));
        assert_eq!(sim.measurements.len(), 1);
        assert_eq!(sim.measurements[0].value, 1);
    }

    #[test]
    fn barrier_has_no_state_effect() {
        let mut c = Circuit::new(2, 0).unwrap();
        c.add_gate(GateKind::X, vec![0], vec![]).unwrap();
        c.add_barrier_all().unwrap();
        let sim = simulate(&c, &SimulationOptions::default()).unwrap();
        assert_eq!(sim.final_state.probability(1), Some(1.0));
    }

    #[test]
    fn shots_produce_sane_histogram() {
        let mut c = Circuit::new(1, 1).unwrap();
        c.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        c.add_measure(0, 0).unwrap();
        let result = run_shots(&c, 1000, 5).unwrap();
        assert_eq!(result.shots, 1000);
        assert_eq!(result.width, 1);
        assert_eq!(result.histogram.total(), 1000);
        let p0 = result.histogram.probability(0);
        assert!((0.4..=0.6).contains(&p0), "p0={p0}");
        assert_eq!(result.histogram.distinct(), 2);
        let again = run_shots(&c, 1000, 5).unwrap();
        assert_eq!(again.histogram, result.histogram);
    }

    #[test]
    fn shots_without_measurement_sample_final_basis() {
        let mut c = Circuit::new(1, 0).unwrap();
        c.add_gate(GateKind::X, vec![0], vec![]).unwrap();
        let result = run_shots(&c, 10, 1).unwrap();
        assert_eq!(result.width, 1);
        assert_eq!(result.histogram.count(1), 10);
    }

    #[test]
    fn shot_limits_are_enforced() {
        let c = Circuit::new(1, 0).unwrap();
        assert!(run_shots(&c, 0, 0).is_err());
        assert!(run_shots(&c, MAX_SHOTS + 1, 0).is_err());
    }

    #[test]
    fn from_ops_validates() {
        let good = vec![CircuitOp::Gate(Gate::one(GateKind::H, 0).unwrap())];
        assert!(Circuit::from_ops(1, 0, good).is_ok());
        let bad = vec![CircuitOp::Measure { qubit: 1, cbit: 0 }];
        assert!(Circuit::from_ops(1, 1, bad).is_err());
    }

    #[test]
    fn trace_hash_includes_final_state() {
        let mut c = Circuit::new(1, 0).unwrap();
        let a = simulate(&c, &SimulationOptions::default()).unwrap();
        c.add_gate(GateKind::X, vec![0], vec![]).unwrap();
        let b = simulate(&c, &SimulationOptions::default()).unwrap();
        assert_ne!(a.trace_hash, b.trace_hash);
    }

    struct FlipAfterFirst {
        calls: usize,
    }

    impl SimulationHook for FlipAfterFirst {
        fn after_operation(
            &mut self,
            state: &mut StateVector,
            op_index: usize,
            _rng: &mut Rng,
        ) -> CoreResult<Option<HookEvent>> {
            self.calls += 1;
            if op_index == 0 {
                state.apply_1q(
                    0,
                    &[Complex::ZERO, Complex::ONE, Complex::ONE, Complex::ZERO],
                )?;
                Ok(Some(HookEvent {
                    label: "hook:x".to_owned(),
                    measurement: None,
                }))
            } else {
                Ok(None)
            }
        }
    }

    struct FailingHook;

    impl SimulationHook for FailingHook {
        fn after_operation(
            &mut self,
            _state: &mut StateVector,
            _op_index: usize,
            _rng: &mut Rng,
        ) -> CoreResult<Option<HookEvent>> {
            Err(CoreError::Limit("synthetic hook failure"))
        }
    }

    #[test]
    fn hook_errors_propagate() {
        let mut circuit = Circuit::new(1, 0).unwrap();
        circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        let error = simulate_with_hook(
            &circuit,
            &SimulationOptions::default(),
            &mut FailingHook,
        )
        .unwrap_err();
        assert!(matches!(error, CoreError::Limit(_)));
    }

    #[test]
    fn hooks_run_after_operations_and_are_visible() {
        let mut c = Circuit::new(1, 0).unwrap();
        c.add_gate(GateKind::Id, vec![0], vec![]).unwrap();
        let mut hook = FlipAfterFirst { calls: 0 };
        let sim = simulate_with_hook(
            &c,
            &SimulationOptions {
                record_steps: true,
                ..Default::default()
            },
            &mut hook,
        )
        .unwrap();
        assert_eq!(hook.calls, 1);
        assert_eq!(sim.final_state.probability(1), Some(1.0));
        assert!(sim.steps[0].operation.contains("hook:x"));
        assert!(sim.steps[0].kind == "gate");
    }
}
