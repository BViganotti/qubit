# Limitations and fallbacks

Qubit ships the smallest sound behavior when a feature is outside its scope.
This file records those boundaries explicitly. None of them are hidden by fake
results.

## State and memory

- Dense statevector only. The hard cap is 20 qubits (16 MiB of amplitude
  payload). `StateVector::new(21)` returns an error.
- The Studio composer allows 8 qubits for a responsive editor. 9–20 are
  available through QASM/API, subject to the work budget.
- No tensor networks, MPS, Clifford-only shortcuts or distributed simulation.
- Full step amplitudes are recorded only up to 10 qubits in the core and 6 in
  the Studio API. Wider traces keep labels/probabilities or omit amplitudes.
- Core traces retain up to 512 steps; the API lowers this to 128. The
  `steps_truncated` flag is returned.

## Measurement and shots

- Projective measurement only; no POVMs or weak measurement.
- Randomness is deterministic SplitMix64 for reproducibility, not
  cryptographic.
- Measurement uses a normalized branch threshold; near-certain branches are
  clamped at `1e-12` to avoid sampling a zero-probability collapse.
- Shot count is capped at 100,000. The API rejects estimated work above
  400,000,000 state/qubit/gate units.
- Histograms retain at most 256 entries in API responses (with a `truncated`
  flag); the core histogram itself has no artificial key cap beyond `u64`.

## Noise

- Four channels only: bit flip, phase flip, depolarizing, amplitude damping.
- Statevector trajectories are sampled per shot; there is no full many-qubit
  density-matrix evolution.
- Density diagnostics are single-qubit 2×2 only.
- No correlated multi-qubit Kraus channels, non-Markovian noise, crosstalk or
  hardware calibration data.
- A noise schedule is capped at 1,024 events. If Studio expansion exceeds it,
  the API returns a typed error instead of dropping events.
- Channel trace preservation is checked for the known Kraus set. Continuous
  parameter sweeps are tested on a grid, not exhaustively.

## QASM

- OpenQASM 2.0 subset only. No gate definitions, `opaque`, conditionals, loops,
  OpenQASM 3, or arbitrary includes.
- Only `qelib1.inc` is recognized.
- Whole-register broadcasts must have equal shapes; mixing indexed and whole
  operands is rejected.
- Expression functions are limited to `sin`, `cos`, `tan`, `exp`, `ln`, `sqrt`.
- Default caps: 256 KiB source, 100k tokens, 4,096 ops, 20 qubits, 64 clbits,
  depth 32, 64 registers.
- Writer canonicalizes to a single `q`/single `c` register form. Comments and
  original register names are not preserved.

## Optimizer

- Only adjacent cancellation, disjoint commutation to expose cancellation, and
  same-axis rotation merging.
- Does not synthesize arbitrary gates, transpile to a target basis, or cross
  measurements/resets/barriers.
- Equivalence is full-unitary only up to 8 qubits and only for circuits without
  measurement/reset. Larger/measured circuits are reported `unsupported`.
- Global phase is ignored by equivalence, as it is unobservable. The optimizer
  does not use global-phase-changing rewrites in the first place.
- Fixed point is capped at 16 passes; a deliberately adversarial input could in
  principle stop before full saturation, but each executed pass is sound.

## Studio and server

- Single local user, single process, in-memory state only. No database, project
  persistence, accounts or collaboration.
- No TLS. The listener is loopback-only; do not expose it.
- Jobs and event streams are bounded and expire; a reload loses them.
- 32 concurrent connections, one request per connection, 10 s read/write
  timeout, 60 s SSE lifetime.
- Browser support depends on `fetch`, `EventSource`, Canvas and inline SVG.
  Modern Safari/Chrome/Firefox are the intended targets.
- Qubit auto-opens the default browser. On headless systems, use
  `QUBIT_NO_OPEN=1` and the printed URL.
- No service worker, offline install, or desktop packaging beyond the native
  binary.

## Testing and benchmarks

- The 100-circuit unitary suite compares against an independent in-repo
  reference written for tests, not an external oracle.
- Malformed-input tests are a deterministic corpus plus fuzzing; they do not
  enumerate all possible byte strings.
- Playwright is a development dependency, not part of the Rust product or
  runtime.
- Benchmarks are single-machine observations, not cross-machine guarantees.
- Coverage requires the Rust LLVM tools. If the environment lacks them, the
  final report states that instead of inventing a percentage.

## Product shape

- Qubit is not a CLI product. The launcher accepts a few flags/env overrides for
  testing and headless use; normal use is the browser Studio.
- There is no hardware execution, cloud sync, database, CRDT, crash analysis or
  observability integration.
