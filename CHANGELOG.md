# Changelog

All notable changes to Qubit are recorded here. This project follows a
hand-maintained changelog; there are no generated release artifacts.

## 0.1.0 — 2026-12-09

First complete local Studio release.

### Core

- Dependency-free complex arithmetic with explicit division edge behavior.
- Dense statevector up to 20 qubits with little-endian basis ordering.
- Gate catalogue: H, X, Y, Z, S, S†, T, T†, Rx, Ry, Rz, U1, U2, U3, CNOT, CY, CZ,
  SWAP, Fredkin and Toffoli.
- Deterministic SplitMix64 measurement and reset.
- Shot histograms with bounded counts and stable ordering.
- Step snapshots with configurable amplitude/probability limits.
- Chained trace hashes that include seed, operations, measurements and final
  amplitudes.
- `SimulationHook` extension point used by noise.

### Noise

- Kraus channels: bit flip, phase flip, depolarizing, amplitude damping.
- Trace-preservation checking (`sum K†K = I`).
- Stochastic quantum trajectories with branch probability records.
- Exact 2×2 density application, purity, entropy, fidelity, coherence and Bloch
  diagnostics.
- Bounded noise schedules and noisy shot histograms.

### QASM

- Bounded lexer with comments, strings, numbers and byte positions.
- Recursive-descent expression evaluator with `pi`, arithmetic, powers and
  functions.
- Parser for `qreg`/`creg`, standard gates, whole-register broadcast, measure,
  reset and barrier.
- Canonical writer with shortest round-tripping parameter formatting.
- Typed errors for unsupported constructs and every limit.

### Optimizer

- Adjacent inverse cancellation with tolerance.
- Conservative commutation across disjoint gates.
- Same-axis rotation merging and exact zero removal.
- Independent full-unitary equivalence up to global phase for up to 8 qubits.
- Explicit `unsupported` result for measured/large circuits.
- Rewrite statistics.

### Studio

- Embedded loopback HTTP/1.1 server with random token auth and HttpOnly cookie.
- Bounded JSON parser/serializer.
- SSE job store and streaming events.
- API for health, examples, validate, format, simulate, trace, optimize and
  jobs.
- Original dark Studio UI: palette, SVG composer, erase/undo, examples,
  transport slider, amplitude/probability inspector, canvas histogram, QASM
  editor, noise panel and checks/diagnostics.
- Auto-open browser launcher with headless environment overrides.
- Security headers, request caps and typed errors.

### Tests and tooling

- 100-circuit independent unitary conformance suite.
- Normalization, measurement, noise, QASM round-trip, optimizer and determinism
  suites.
- 1,000 malformed QASM cases plus randomized JSON/HTTP corpora.
- Headless HTTP/SSE acceptance suite.
- Playwright Studio end-to-end tests.
- Deterministic fuzz harness with six generators.
- Release micro-benchmarks with recorded environment and caveats.

### Known limits

- No real hardware, error correction, tensor networks or full density matrices.
- 20-qubit dense cap; the Studio composer is capped at 8.
- No classical control flow in QASM.
- Equivalence checking is capped at 8 qubits.
- UI state and jobs are in memory only.
