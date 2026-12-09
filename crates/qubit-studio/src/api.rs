//! Studio JSON API: validation, simulation, traces, optimization and SSE jobs.

use crate::assets;
use crate::http::{Method, Request, Response};
use crate::jobs::JobStore;
use crate::json::{self, Json};
use qubit_core::circuit::{MAX_OPS, MAX_SHOTS, MAX_TRACE_STEPS};
use qubit_core::{
    Circuit, CircuitOp, Histogram, Simulation, SimulationOptions, VERSION,
};
use qubit_noise::{
    Channel, NoiseRecord, NoiseSchedule, NoisySimulation, simulate_noisy,
    run_shots_with_optional_noise,
};
use qubit_opt::{Equivalence, optimize_with_limits};
use qubit_qasm::{self, QasmError};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

/// Shared API state.
pub struct ApiState {
    /// Process start time.
    pub started: Instant,
    /// Bounded SSE jobs.
    pub jobs: JobStore,
    /// Version string embedded at compile time.
    pub version: &'static str,
}

impl Default for ApiState {
    fn default() -> Self {
        Self::new()
    }
}

impl ApiState {
    /// Creates empty API state.
    #[must_use]
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            jobs: JobStore::new(),
            version: VERSION,
        }
    }
}

/// Routes one authenticated API request.
#[must_use]
pub fn handle(request: &Request, state: &Arc<ApiState>) -> Response {
    let result = match (request.method, request.path.as_str()) {
        (Method::Get, "/api/health") => Ok(health(state)),
        (Method::Get, "/api/examples") => Ok(examples()),
        (Method::Post, "/api/validate") => validate_request(request),
        (Method::Post, "/api/format") => format_request(request),
        (Method::Post, "/api/simulate") => simulate_request(request, false),
        (Method::Post, "/api/trace") => simulate_request(request, true),
        (Method::Post, "/api/optimize") => optimize_request(request),
        (Method::Post, "/api/jobs") => jobs_request(request, state),
        (method, path) => {
            if path.starts_with("/api/") && (method == Method::Get || method == Method::Post) {
                Err(ApiError::new(405, "request", "method not allowed"))
            } else {
                Err(ApiError::new(404, "request", "not found"))
            }
        }
    };
    match result {
        Ok(response) => response,
        Err(error) => error.response(),
    }
}

fn health(state: &Arc<ApiState>) -> Response {
    let json = Json::object()
        .with("ok", true)
        .with("name", "qubit-studio")
        .with("version", state.version)
        .with("uptime_ms", state.started.elapsed().as_millis() as u64)
        .with(
            "limits",
            Json::object()
                .with("qubits", 20u64)
                .with("core_ops", MAX_OPS as u64)
                .with("shots", u64::from(MAX_SHOTS))
                .with("trace_steps", MAX_TRACE_STEPS as u64)
                .with("body_bytes", json::MAX_JSON_BYTES as u64),
        )
        .with(
            "features",
            Json::array([
                "statevector",
                "gates",
                "measurement",
                "noise",
                "qasm",
                "optimizer",
                "unitarity",
                "traces",
                "sse",
            ]),
        );
    Response::json(200, &json)
}

fn examples() -> Response {
    let list = assets::EXAMPLES
        .iter()
        .map(|example| {
            Json::object()
                .with("id", example.id)
                .with("name", example.name)
                .with("description", example.description)
                .with("qasm", example.qasm)
        })
        .collect::<Vec<_>>();
    Response::json(200, &Json::object().with("ok", true).with("examples", Json::Array(list)))
}

fn validate_request(request: &Request) -> Result<Response, ApiError> {
    let body = parse_body(request)?;
    let source = source(&body)?;
    let circuit = parse_circuit(source)?;
    Ok(Response::json(200, &validate_json(&circuit)))
}

fn format_request(request: &Request) -> Result<Response, ApiError> {
    let body = parse_body(request)?;
    let source = source(&body)?;
    let circuit = parse_circuit(source)?;
    Ok(Response::json(
        200,
        &Json::object()
            .with("ok", true)
            .with("qasm", qubit_qasm::write(&circuit)),
    ))
}

fn simulate_request(request: &Request, force_trace: bool) -> Result<Response, ApiError> {
    let body = parse_body(request)?;
    let payload = simulation_body(&body, force_trace)?;
    Ok(Response::json(200, &payload))
}

fn optimize_request(request: &Request) -> Result<Response, ApiError> {
    let body = parse_body(request)?;
    let source = source(&body)?;
    let circuit = parse_circuit(source)?;
    let max_passes = optional_usize(&body, "passes", 16, 1, 128)?;
    let max_equiv = optional_usize(&body, "equiv_qubits", 8, 1, 8)?;
    let report = optimize_with_limits(&circuit, max_passes, max_equiv)
        .map_err(|error| ApiError::new(400, "optimizer", error.to_string()))?;
    let optimized = qubit_qasm::write(&report.circuit);
    let json = Json::object()
        .with("ok", true)
        .with("qasm", optimized)
        .with("changed", report.circuit != circuit)
        .with("stats", optimization_stats_json(&report.stats))
        .with("equivalence", equivalence_json(&report.equivalence))
        .with("before", circuit_json(&circuit))
        .with("after", circuit_json(&report.circuit));
    Ok(Response::json(200, &json))
}

fn jobs_request(request: &Request, state: &Arc<ApiState>) -> Result<Response, ApiError> {
    let body = parse_body(request)?;
    let id = state
        .jobs
        .create()
        .ok_or_else(|| ApiError::new(429, "limit", "too many live jobs"))?;
    let job_id = id.clone();
    let state_clone = Arc::clone(state);
    let body_clone = body.clone();
    let spawn = thread::Builder::new()
        .name(format!("qubit-job-{id}"))
        .spawn(move || run_job(&job_id, &body_clone, &state_clone));
    if let Err(error) = spawn {
        state.jobs.finish(&id);
        return Err(ApiError::new(500, "internal", format!("could not start job: {error}")));
    }
    let json = Json::object()
        .with("ok", true)
        .with("id", id)
        .with("events", "/api/events");
    Ok(Response::json(200, &json))
}

fn run_job(id: &str, body: &Json, state: &Arc<ApiState>) {
    state.jobs.push(
        id,
        Json::object()
            .with("type", "progress")
            .with("stage", "queued")
            .with("percent", 5u64),
    );
    state.jobs.push(
        id,
        Json::object()
            .with("type", "progress")
            .with("stage", "simulating")
            .with("percent", 25u64),
    );
    match simulation_body(body, true) {
        Ok(payload) => {
            state.jobs.push(
                id,
                Json::object()
                    .with("type", "progress")
                    .with("stage", "sampling")
                    .with("percent", 80u64),
            );
            state.jobs.push(
                id,
                Json::object()
                    .with("type", "result")
                    .with("result", payload),
            );
            state.jobs.push(
                id,
                Json::object()
                    .with("type", "done")
                    .with("ok", true),
            );
        }
        Err(error) => {
            state.jobs.push(
                id,
                Json::object()
                    .with("type", "error")
                    .with("kind", error.kind)
                    .with("error", error.message),
            );
            state.jobs.push(
                id,
                Json::object()
                    .with("type", "done")
                    .with("ok", false),
            );
        }
    }
    state.jobs.finish(id);
}

#[derive(Clone, Debug)]
struct Prepared {
    circuit: Circuit,
    schedule: NoiseSchedule,
    seed: u64,
    shots: u32,
    include_steps: bool,
    max_steps: usize,
}

fn prepare(body: &Json, force_trace: bool) -> Result<Prepared, ApiError> {
    let source = source(body)?;
    let circuit = parse_circuit(source)?;
    let schedule = noise_schedule(body.get("noise"), &circuit)?;
    let seed = optional_seed(body, "seed", 7)?;
    let shots = optional_usize(body, "shots", 1024, 1, MAX_SHOTS as usize)? as u32;
    let include_steps = force_trace || optional_bool(body, "trace", false)?;
    let max_steps = optional_usize(body, "max_steps", 128, 1, 128)?;
    let state_dim = 1u64 << circuit.num_qubits();
    let gate_work = (circuit.gate_count() as u64).saturating_add(1);
    let work = state_dim
        .saturating_mul(u64::from(shots))
        .saturating_mul(gate_work);
    if work > 400_000_000 {
        return Err(ApiError::new(
            413,
            "limit",
            "estimated simulation work exceeds the request budget; reduce qubits or shots",
        ));
    }
    Ok(Prepared {
        circuit,
        schedule,
        seed,
        shots,
        include_steps,
        max_steps,
    })
}

fn simulation_body(body: &Json, force_trace: bool) -> Result<Json, ApiError> {
    let prepared = prepare(body, force_trace)?;
    let start = Instant::now();
    let options = SimulationOptions {
        seed: prepared.seed,
        record_steps: prepared.include_steps,
        max_steps: prepared.max_steps,
        amplitude_qubit_limit: 6,
        probability_qubit_limit: 10,
    };
    let noisy = simulate_noisy(&prepared.circuit, &prepared.schedule, &options)
        .map_err(|error| ApiError::new(400, "simulation", error.to_string()))?;
    let shots_result = run_shots_with_optional_noise(
        &prepared.circuit,
        &prepared.schedule,
        prepared.shots,
        prepared.seed,
    )
    .map_err(|error| ApiError::new(400, "simulation", error.to_string()))?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let mut json = simulation_json(
        &prepared.circuit,
        &noisy,
        &shots_result.histogram,
        shots_result.width,
        &prepared.schedule,
        prepared.seed,
        prepared.shots,
        prepared.include_steps,
        elapsed_ms,
    )?;
    if prepared.include_steps {
        json = json.with("steps", steps_json(&noisy.simulation));
    }
    Ok(json)
}

#[allow(clippy::too_many_arguments)]
fn simulation_json(
    circuit: &Circuit,
    noisy: &NoisySimulation,
    histogram: &Histogram,
    width: usize,
    schedule: &NoiseSchedule,
    seed: u64,
    shots: u32,
    include_steps: bool,
    elapsed_ms: f64,
) -> Result<Json, ApiError> {
    let simulation = &noisy.simulation;
    let state = &simulation.final_state;
    let qubits = circuit.num_qubits();
    let probabilities = state.probabilities();
    let (probability_entries, probabilities_truncated) =
        probability_entries(&probabilities, qubits);
    let amplitudes = if qubits <= 8 {
        Some(Json::Array(
            state
                .amplitudes()
                .iter()
                .map(|value| Json::array([Json::number(value.re), Json::number(value.im)]))
                .collect(),
        ))
    } else {
        None
    };
    let (checked, max_error, unitary) = unitarity_check(circuit);
    let histogram_entries = histogram_entries(histogram, width);
    let measurements = measurements_json(simulation);
    let mut stats = Json::object()
        .with("state_norm", state.norm())
        .with("trace_hash", simulation.trace_hash.to_string())
        .with("elapsed_ms", elapsed_ms)
        .with("seed", seed)
        .with("shots", u64::from(shots))
        .with("unitarity_checked", checked as u64)
        .with("unitarity_max_error", max_error)
        .with("unitary", unitary)
        .with("probabilities_truncated", probabilities_truncated)
        .with("steps_truncated", simulation.steps_truncated);
    if include_steps {
        stats = stats.with("steps", simulation.steps.len() as u64);
    }
    let mut json = Json::object()
        .with("ok", true)
        .with("seed", seed)
        .with("shots", u64::from(shots))
        .with("circuit", circuit_json(circuit))
        .with("stats", stats)
        .with("probabilities", Json::Array(probability_entries))
        .with("histogram", histogram_entries)
        .with("measurements", measurements)
        .with("classical", Json::Array(
            simulation
                .classical
                .iter()
                .map(|bit| Json::number(f64::from(*bit)))
                .collect(),
        ))
        .with("noise", noise_json(&noisy.noise, schedule))
        .with("limits", Json::object()
            .with("amplitude_qubits", 6u64)
            .with("probability_qubits", 10u64)
            .with("max_steps", 128u64));
    if let Some(amplitudes) = amplitudes {
        json = json.with("amplitudes", amplitudes);
    }
    Ok(json)
}

fn probability_entries(probabilities: &[f64], qubits: usize) -> (Vec<Json>, bool) {
    let mut indexed: Vec<(usize, f64)> = probabilities.iter().copied().enumerate().collect();
    let truncated = indexed.len() > 1024;
    if truncated {
        indexed.sort_by(|(index_a, probability_a), (index_b, probability_b)| {
            probability_b
                .partial_cmp(probability_a)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| index_a.cmp(index_b))
        });
        indexed.truncate(32);
        indexed.sort_by_key(|(index, _)| *index);
    }
    let entries = indexed
        .into_iter()
        .map(|(index, probability)| {
            Json::object()
                .with("index", index as u64)
                .with("bits", Histogram::format_key(index as u64, qubits))
                .with("p", probability)
        })
        .collect();
    (entries, truncated)
}

fn histogram_entries(histogram: &Histogram, width: usize) -> Json {
    let mut entries: Vec<(u64, u64)> = histogram.iter().collect();
    let truncated = entries.len() > 256;
    entries.sort_by(|(key_a, count_a), (key_b, count_b)| {
        count_b
            .cmp(count_a)
            .then_with(|| key_a.cmp(key_b))
    });
    entries.truncate(256);
    entries.sort_by_key(|(key, _)| *key);
    let list = entries
        .into_iter()
        .map(|(key, count)| {
            Json::object()
                .with("key", key.to_string())
                .with("bits", Histogram::format_key(key, width))
                .with("count", count)
                .with("p", histogram.probability(key))
        })
        .collect::<Vec<_>>();
    Json::object()
        .with("total", histogram.total())
        .with("distinct", histogram.distinct() as u64)
        .with("width", width as u64)
        .with("truncated", truncated)
        .with("entries", Json::Array(list))
}

fn measurements_json(simulation: &Simulation) -> Json {
    Json::Array(
        simulation
            .measurements
            .iter()
            .map(|outcome| {
                Json::object()
                    .with("qubit", outcome.qubit as u64)
                    .with("value", u64::from(outcome.value))
                    .with("probability_one", outcome.probability_one)
            })
            .collect(),
    )
}

fn steps_json(simulation: &Simulation) -> Json {
    Json::Array(
        simulation
            .steps
            .iter()
            .map(|step| {
                let mut value = Json::object()
                    .with("index", step.index as u64)
                    .with("operation", step.operation.clone())
                    .with("kind", step.kind)
                    .with("norm", step.norm)
                    .with("classical", Json::Array(
                        step.classical
                            .iter()
                            .map(|bit| Json::number(f64::from(*bit)))
                            .collect(),
                    ))
                    .with("hash", step.hash.to_string());
                if let Some(amplitudes) = &step.amplitudes {
                    value = value.with(
                        "amplitudes",
                        Json::Array(
                            amplitudes
                                .iter()
                                .map(|amplitude| {
                                    Json::array([Json::number(amplitude.re), Json::number(amplitude.im)])
                                })
                                .collect(),
                        ),
                    );
                }
                if let Some(probabilities) = &step.probabilities {
                    value = value.with(
                        "probabilities",
                        Json::Array(
                            probabilities
                                .iter()
                                .map(|probability| Json::number(*probability))
                                .collect(),
                        ),
                    );
                }
                if let Some(measurement) = step.measurement {
                    value = value.with(
                        "measurement",
                        Json::object()
                            .with("qubit", measurement.qubit as u64)
                            .with("value", u64::from(measurement.value))
                            .with("probability_one", measurement.probability_one),
                    );
                }
                value
            })
            .collect(),
    )
}

fn unitarity_check(circuit: &Circuit) -> (usize, f64, bool) {
    let mut checked = 0usize;
    let mut max_error = 0.0_f64;
    for op in circuit.ops() {
        if let CircuitOp::Gate(gate) = op {
            checked += 1;
            if let Ok(matrix) = gate.matrix() {
                let report = matrix.unitarity();
                max_error = max_error.max(report.max_error);
            } else {
                return (checked, f64::INFINITY, false);
            }
        }
    }
    (checked, max_error, max_error <= 1e-9)
}

fn noise_json(records: &[NoiseRecord], schedule: &NoiseSchedule) -> Json {
    let mut by_channel = Json::object();
    for event in schedule.events() {
        let name = event.channel.kind.name();
        let current = by_channel
            .get(name)
            .and_then(Json::as_f64)
            .unwrap_or(0.0);
        by_channel = by_channel.with(name, current + 1.0);
    }
    let record_list = records
        .iter()
        .take(64)
        .map(|record| {
            Json::object()
                .with("after_op", record.after_op as u64)
                .with("qubit", record.qubit as u64)
                .with("channel", record.channel.name())
                .with("configured_probability", record.configured_probability)
                .with("branch", record.branch as u64)
                .with("branch_probability", record.branch_probability)
        })
        .collect::<Vec<_>>();
    Json::object()
        .with("events", schedule.len() as u64)
        .with("records", Json::Array(record_list))
        .with("by_channel", by_channel)
        .with("trace_preserving", true)
}

fn validate_json(circuit: &Circuit) -> Json {
    Json::object()
        .with("ok", true)
        .with("qasm", qubit_qasm::write(circuit))
        .with("circuit", circuit_json(circuit))
        .with("operations", operations_json(circuit))
}

fn circuit_json(circuit: &Circuit) -> Json {
    Json::object()
        .with("num_qubits", circuit.num_qubits() as u64)
        .with("num_clbits", circuit.num_clbits() as u64)
        .with("ops", circuit.len() as u64)
        .with("gates", circuit.gate_count() as u64)
        .with("measurements", circuit.measurement_count() as u64)
        .with("has_measurements", circuit.has_measurements())
        .with("histogram_width", circuit.histogram_width() as u64)
}

fn operations_json(circuit: &Circuit) -> Json {
    Json::Array(
        circuit
            .ops()
            .iter()
            .map(|op| match op {
                CircuitOp::Gate(gate) => Json::object()
                    .with("type", "gate")
                    .with("kind", gate.kind.name())
                    .with("qubits", Json::Array(
                        gate.qubits
                            .iter()
                            .map(|qubit| Json::number(*qubit as f64))
                            .collect(),
                    ))
                    .with("params", Json::Array(
                        gate.params.iter().map(|p| Json::number(*p)).collect(),
                    ))
                    .with("label", gate.label()),
                CircuitOp::Measure { qubit, cbit } => Json::object()
                    .with("type", "measure")
                    .with("qubit", *qubit as u64)
                    .with("cbit", *cbit as u64)
                    .with("label", op.label()),
                CircuitOp::Reset { qubit } => Json::object()
                    .with("type", "reset")
                    .with("qubit", *qubit as u64)
                    .with("label", op.label()),
                CircuitOp::Barrier { qubits } => Json::object()
                    .with("type", "barrier")
                    .with("qubits", Json::Array(
                        qubits
                            .iter()
                            .map(|qubit| Json::number(*qubit as f64))
                            .collect(),
                    ))
                    .with("label", op.label()),
            })
            .collect(),
    )
}

fn optimization_stats_json(stats: &qubit_opt::OptimizationStats) -> Json {
    Json::object()
        .with("original_ops", stats.original_ops as u64)
        .with("optimized_ops", stats.optimized_ops as u64)
        .with("removed", stats.removed() as u64)
        .with("cancelled", stats.cancelled as u64)
        .with("commuted", stats.commuted as u64)
        .with("merged", stats.merged as u64)
        .with("merged_removed", stats.merged_removed as u64)
        .with("passes", stats.passes as u64)
}

fn equivalence_json(equivalence: &Equivalence) -> Json {
    match equivalence {
        Equivalence::Equivalent { max_error, qubits } => Json::object()
            .with("status", "equivalent")
            .with("max_error", *max_error)
            .with("qubits", *qubits as u64),
        Equivalence::NotEquivalent { max_error, qubits } => Json::object()
            .with("status", "not_equivalent")
            .with("max_error", *max_error)
            .with("qubits", *qubits as u64),
        Equivalence::Unsupported { reason } => Json::object()
            .with("status", "unsupported")
            .with("reason", *reason),
    }
}

fn noise_schedule(value: Option<&Json>, circuit: &Circuit) -> Result<NoiseSchedule, ApiError> {
    let Some(value) = value else {
        return Ok(NoiseSchedule::new());
    };
    let entries = value
        .as_array()
        .ok_or_else(|| ApiError::new(400, "noise", "noise must be an array"))?;
    if entries.len() > 32 {
        return Err(ApiError::new(400, "noise", "too many noise entries"));
    }
    let mut schedule = NoiseSchedule::new();
    for entry in entries {
        let object = entry
            .as_object()
            .ok_or_else(|| ApiError::new(400, "noise", "noise entry must be an object"))?;
        let channel_name = object
            .iter()
            .find(|(key, _)| key == "channel")
            .and_then(|(_, value)| value.as_str())
            .ok_or_else(|| ApiError::new(400, "noise", "noise channel is required"))?;
        let probability = object
            .iter()
            .find(|(key, _)| key == "probability")
            .and_then(|(_, value)| value.as_f64())
            .ok_or_else(|| ApiError::new(400, "noise", "noise probability is required"))?;
        let channel = Channel::parse(channel_name, probability)
            .map_err(|error| ApiError::new(400, "noise", error.to_string()))?;
        let after_op = object
            .iter()
            .find(|(key, _)| key == "after_op")
            .map(|(_, value)| {
                value.as_f64().ok_or_else(|| {
                    ApiError::new(400, "noise", "after_op must be a number")
                })
            })
            .transpose()?;
        if let Some(after_op) = after_op {
            if !after_op.is_finite() || after_op < 0.0 || after_op.fract() != 0.0 {
                return Err(ApiError::new(400, "noise", "after_op must be a non-negative integer"));
            }
            let qubit = object
                .iter()
                .find(|(key, _)| key == "qubit")
                .and_then(|(_, value)| value.as_f64())
                .ok_or_else(|| {
                    ApiError::new(400, "noise", "explicit noise needs a qubit")
                })?;
            if !qubit.is_finite() || qubit < 0.0 || qubit.fract() != 0.0 {
                return Err(ApiError::new(400, "noise", "qubit must be a non-negative integer"));
            }
            schedule
                .add(qubit_noise::NoiseEvent {
                    after_op: after_op as usize,
                    qubit: qubit as usize,
                    channel,
                })
                .map_err(|error| ApiError::new(400, "noise", error.to_string()))?;
        } else {
            let selected = match object.iter().find(|(key, _)| key == "qubits") {
                Some((_, value)) => {
                    let list = value.as_array().ok_or_else(|| {
                        ApiError::new(400, "noise", "qubits must be an array")
                    })?;
                    let mut qubits = Vec::with_capacity(list.len());
                    for item in list {
                        let qubit = item.as_f64().ok_or_else(|| {
                            ApiError::new(400, "noise", "qubit must be a number")
                        })?;
                        if !qubit.is_finite() || qubit < 0.0 || qubit.fract() != 0.0 {
                            return Err(ApiError::new(400, "noise", "invalid qubit"));
                        }
                        if qubit as usize >= circuit.num_qubits() {
                            return Err(ApiError::new(400, "noise", "qubit outside circuit"));
                        }
                        qubits.push(qubit as usize);
                    }
                    qubits
                }
                None => (0..circuit.num_qubits()).collect(),
            };
            if selected.is_empty() {
                return Err(ApiError::new(400, "noise", "no qubits selected"));
            }
            for (op_index, op) in circuit.ops().iter().enumerate() {
                if !op.is_gate() {
                    continue;
                }
                let touched = op.qubits();
                for &qubit in &selected {
                    if touched.contains(&qubit) {
                        schedule
                            .add(qubit_noise::NoiseEvent {
                                after_op: op_index,
                                qubit,
                                channel,
                            })
                            .map_err(|error| ApiError::new(400, "noise", error.to_string()))?;
                    }
                }
            }
        }
    }
    schedule
        .validate(circuit)
        .map_err(|error| ApiError::new(400, "noise", error.to_string()))?;
    Ok(schedule)
}

fn parse_body(request: &Request) -> Result<Json, ApiError> {
    if request.body.len() > json::MAX_JSON_BYTES {
        return Err(ApiError::new(413, "request", "JSON body too large"));
    }
    let text = request
        .body_str()
        .map_err(|error| ApiError::new(400, "request", error.to_string()))?;
    json::parse(text).map_err(|error| ApiError::new(400, "request", error.to_string()))
}

fn source(body: &Json) -> Result<&str, ApiError> {
    let object = body
        .as_object()
        .ok_or_else(|| ApiError::new(400, "request", "body must be a JSON object"))?;
    let text = object
        .iter()
        .find(|(key, _)| key == "qasm")
        .and_then(|(_, value)| value.as_str())
        .ok_or_else(|| ApiError::new(400, "request", "qasm string is required"))?;
    if text.len() > 262_144 {
        return Err(ApiError::new(413, "qasm", "QASM source too large"));
    }
    Ok(text)
}

fn parse_circuit(source: &str) -> Result<Circuit, ApiError> {
    qubit_qasm::parse(source).map_err(qasm_error)
}

fn qasm_error(error: QasmError) -> ApiError {
    ApiError::new(400, "qasm", error.to_string())
}

fn optional_usize(
    body: &Json,
    key: &str,
    default: usize,
    min: usize,
    max: usize,
) -> Result<usize, ApiError> {
    let Some(value) = body.get(key) else {
        return Ok(default);
    };
    let number = value
        .as_f64()
        .ok_or_else(|| ApiError::new(400, "request", format!("{key} must be a number")))?;
    if !number.is_finite() || number < min as f64 || number > max as f64 || number.fract() != 0.0 {
        return Err(ApiError::new(400, "request", format!("{key} out of range")));
    }
    Ok(number as usize)
}

fn optional_bool(body: &Json, key: &str, default: bool) -> Result<bool, ApiError> {
    let Some(value) = body.get(key) else {
        return Ok(default);
    };
    value
        .as_bool()
        .ok_or_else(|| ApiError::new(400, "request", format!("{key} must be boolean")))
}

fn optional_seed(body: &Json, key: &str, default: u64) -> Result<u64, ApiError> {
    let Some(value) = body.get(key) else {
        return Ok(default);
    };
    if let Some(number) = value.as_f64() {
        if !number.is_finite() || number < 0.0 || number.fract() != 0.0 {
            return Err(ApiError::new(400, "request", "seed must be a non-negative integer"));
        }
        return Ok(number as u64);
    }
    if let Some(text) = value.as_str() {
        return text
            .parse::<u64>()
            .map_err(|_| ApiError::new(400, "request", "seed string is invalid"));
    }
    Err(ApiError::new(400, "request", "seed must be a number or string"))
}

/// API error with HTTP status and machine-readable kind.
#[derive(Clone, Debug)]
pub struct ApiError {
    /// HTTP status.
    pub status: u16,
    /// Error family (`request`, `qasm`, `noise`, ...).
    pub kind: &'static str,
    /// Human-readable message.
    pub message: String,
}

impl ApiError {
    /// Creates an error.
    #[must_use]
    pub fn new(status: u16, kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            kind,
            message: message.into(),
        }
    }

    /// Converts to a JSON response.
    #[must_use]
    pub fn response(&self) -> Response {
        let json = Json::object()
            .with("ok", false)
            .with("error", self.message.clone())
            .with("kind", self.kind)
            .with("status", u64::from(self.status));
        Response::json(self.status, &json)
    }
}

// Keep the unused imports meaningful for downstream modules and tests.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Query;
    use crate::json::parse;
    use qubit_core::{GateKind, simulate};

    fn state() -> Arc<ApiState> {
        Arc::new(ApiState::new())
    }

    fn request(method: Method, path: &str, body: &str) -> Request {
        Request {
            method,
            path: path.to_owned(),
            query: Query::default(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        }
    }

    fn body(response: Response) -> Json {
        parse(&String::from_utf8(response.body).unwrap()).unwrap()
    }

    fn post(path: &str, body: Json) -> Request {
        request(Method::Post, path, &body.to_string())
    }

    #[test]
    fn health_and_examples() {
        let state = state();
        let health = body(handle(&request(Method::Get, "/api/health", ""), &state));
        assert_eq!(health.get("ok"), Some(&Json::Bool(true)));
        assert!(health.get("limits").is_some());
        let examples = body(handle(&request(Method::Get, "/api/examples", ""), &state));
        assert!(examples
            .get("examples")
            .and_then(Json::as_array)
            .is_some_and(|list| list.len() >= 4));
    }

    #[test]
    fn validate_returns_operations() {
        let state = state();
        let request = post(
            "/api/validate",
            Json::object().with(
                "qasm",
                "OPENQASM 2.0; qreg q[2]; creg c[1]; h q[0]; cx q[0],q[1]; measure q[0] -> c[0];",
            ),
        );
        let payload = body(handle(&request, &state));
        assert_eq!(payload.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(
            payload
                .get("circuit")
                .and_then(|c| c.get("num_qubits"))
                .and_then(Json::as_f64),
            Some(2.0)
        );
        assert_eq!(
            payload
                .get("operations")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(3)
        );
    }

    #[test]
    fn simulate_bell_returns_histogram_and_steps() {
        let state = state();
        let request = post(
            "/api/simulate",
            Json::object()
                .with("qasm", "OPENQASM 2.0; qreg q[2]; creg c[2]; h q[0]; cx q[0],q[1]; measure q -> c;")
                .with("shots", 64)
                .with("seed", 3)
                .with("trace", true),
        );
        let payload = body(handle(&request, &state));
        assert_eq!(payload.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(
            payload.get("histogram").and_then(|h| h.get("total")).and_then(Json::as_f64),
            Some(64.0)
        );
        assert!(payload.get("steps").and_then(Json::as_array).is_some_and(|s| s.len() == 4));
        assert!(payload.get("amplitudes").is_some());
        assert_eq!(
            payload.get("stats").and_then(|s| s.get("unitary")).and_then(Json::as_bool),
            Some(true)
        );
    }

    #[test]
    fn trace_endpoint_forces_steps() {
        let state = state();
        let request = post(
            "/api/trace",
            Json::object()
                .with("qasm", "OPENQASM 2.0; qreg q[1]; h q[0];")
                .with("shots", 8),
        );
        let payload = body(handle(&request, &state));
        assert!(payload.get("steps").and_then(Json::as_array).is_some_and(|s| s.len() == 1));
    }

    #[test]
    fn noisy_simulation_is_reported() {
        let state = state();
        let request = post(
            "/api/simulate",
            Json::object()
                .with("qasm", "OPENQASM 2.0; qreg q[1]; x q[0];")
                .with("noise", Json::array([Json::object()
                    .with("channel", "bit_flip")
                    .with("probability", 1.0)
                    .with("qubits", Json::array([0]))]))
                .with("shots", 16),
        );
        let payload = body(handle(&request, &state));
        assert_eq!(
            payload.get("noise").and_then(|n| n.get("events")).and_then(Json::as_f64),
            Some(1.0)
        );
        assert!(payload
            .get("noise")
            .and_then(|n| n.get("records"))
            .and_then(Json::as_array)
            .is_some_and(|records| !records.is_empty()));
    }

    #[test]
    fn optimize_reports_equivalence() {
        let state = state();
        let request = post(
            "/api/optimize",
            Json::object().with("qasm", "OPENQASM 2.0; qreg q[1]; h q[0]; h q[0];"),
        );
        let payload = body(handle(&request, &state));
        assert_eq!(payload.get("changed"), Some(&Json::Bool(true)));
        assert_eq!(
            payload
                .get("equivalence")
                .and_then(|e| e.get("status"))
                .and_then(Json::as_str),
            Some("equivalent")
        );
        assert_eq!(
            payload.get("qasm").and_then(Json::as_str).map(|q| q.contains("h q")),
            Some(false)
        );
    }

    #[test]
    fn format_is_canonical() {
        let state = state();
        let request = post(
            "/api/format",
            Json::object().with("qasm", "OPENQASM 2.0;qreg q[1];h q[0];"),
        );
        let payload = body(handle(&request, &state));
        let qasm = payload.get("qasm").and_then(Json::as_str).unwrap();
        assert!(qasm.contains("include \"qelib1.inc\";"));
        assert!(qasm.contains("h q[0];"));
    }

    #[test]
    fn bad_inputs_return_typed_errors() {
        let state = state();
        let cases = [
            post("/api/validate", Json::object().with("qasm", "not qasm")),
            post("/api/simulate", Json::object().with("qasm", "OPENQASM 2.0; qreg q[1]; h q[9];")),
            post("/api/simulate", Json::object().with("qasm", "OPENQASM 2.0; qreg q[1];")
                .with("noise", Json::array([Json::object()
                    .with("channel", "bogus")
                    .with("probability", 0.5)]))),
            post("/api/simulate", Json::object()),
            request(Method::Get, "/api/simulate", ""),
            request(Method::Get, "/nope", ""),
        ];
        for request in cases {
            let response = handle(&request, &state);
            assert!(response.status >= 400, "status {}", response.status);
            let payload = body(response);
            assert_eq!(payload.get("ok"), Some(&Json::Bool(false)));
        }
    }

    #[test]
    fn expanded_noise_events_hit_the_schedule_cap() {
        let state = state();
        let mut qasm = String::from("OPENQASM 2.0; qreg q[8];\n");
        for _ in 0..400 {
            qasm.push_str("ccx q[0], q[1], q[2];\n");
        }
        let request = post(
            "/api/simulate",
            Json::object()
                .with("qasm", qasm)
                .with("shots", 1)
                .with("noise", Json::array([Json::object()
                    .with("channel", "bit_flip")
                    .with("probability", 0.01)])),
        );
        let response = handle(&request, &state);
        assert_eq!(response.status, 400);
        let payload = body(response);
        assert_eq!(payload.get("kind").and_then(Json::as_str), Some("noise"));
    }

    #[test]
    fn wide_state_probabilities_are_truncated_and_amplitudes_omitted() {
        let state = state();
        let request = post(
            "/api/simulate",
            Json::object()
                .with("qasm", "OPENQASM 2.0; qreg q[12]; h q[0];")
                .with("shots", 4),
        );
        let payload = body(handle(&request, &state));
        assert!(payload.get("amplitudes").is_none());
        assert_eq!(
            payload
                .get("stats")
                .and_then(|s| s.get("probabilities_truncated"))
                .and_then(Json::as_bool),
            Some(true)
        );
        assert_eq!(
            payload.get("probabilities").and_then(Json::as_array).map(<[Json]>::len),
            Some(32)
        );
    }

    #[test]
    fn work_budget_rejects_huge_request() {
        let state = state();
        let request = post(
            "/api/simulate",
            Json::object()
                .with("qasm", "OPENQASM 2.0; qreg q[20];")
                .with("shots", 100000),
        );
        let response = handle(&request, &state);
        assert_eq!(response.status, 413);
    }

    #[test]
    fn jobs_create_and_complete() {
        let state = state();
        let request = post(
            "/api/jobs",
            Json::object()
                .with("qasm", "OPENQASM 2.0; qreg q[1]; h q[0];")
                .with("shots", 8)
                .with("seed", 1),
        );
        let payload = body(handle(&request, &state));
        let id = payload.get("id").and_then(Json::as_str).unwrap().to_owned();
        let deadline = Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let poll = state.jobs.poll(&id, 0);
            if poll.found && poll.done {
                assert!(poll.events.iter().any(|event| {
                    event.get("type").and_then(Json::as_str) == Some("result")
                }));
                break;
            }
            assert!(Instant::now() < deadline, "job did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn seed_accepts_number_and_string() {
        assert_eq!(optional_seed(&Json::object().with("seed", 7), "seed", 0).unwrap(), 7);
        assert_eq!(
            optional_seed(&Json::object().with("seed", "123"), "seed", 0).unwrap(),
            123
        );
        assert!(optional_seed(&Json::object().with("seed", -1), "seed", 0).is_err());
        assert!(optional_seed(&Json::object().with("seed", "x"), "seed", 0).is_err());
    }

    #[test]
    fn measurements_json_is_used() {
        let mut circuit = Circuit::new(1, 1).unwrap();
        circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        circuit.add_measure(0, 0).unwrap();
        let simulation = simulate(&circuit, &SimulationOptions::default()).unwrap();
        let json = measurements_json(&simulation);
        assert_eq!(json.as_array().map(<[Json]>::len), Some(1));
    }
}
