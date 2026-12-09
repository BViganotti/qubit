# Qubit — Implementation Plan

Status: ready for one-shot implementation.

## Mission

Qubit is a local browser quantum-circuit simulator and composer: place gates,
simulate the statevector exactly, apply noise, measure, and inspect amplitudes
and probabilities step by step.

No database, no CRDT, no crash analysis, no observability, no CLI product.

## Product shape

- `qubit-core`: complex math, statevector, gates, measurement.
- `qubit-noise`: noise channels and density-matrix-lite diagnostics.
- `qubit-qasm`: QASM subset parser/writer.
- `qubit-opt`: circuit optimization and equivalence checks.
- `qubit-studio`: local loopback HTTP/SSE Studio with embedded assets.
- `examples/`: circuits and algorithms.
- `tests/`, `fuzz/`, `bench/`.

The user-facing product is the Studio and the library. A CLI may exist only for
tests, benchmarks and circuit runs.

## Scope

### In v1
- Complex numbers and statevector up to 20 qubits.
- Standard gates: H, X, Y, Z, S, T, rotations, CNOT, CZ, SWAP, Toffoli.
- Controlled and parameterized gates.
- Measurement with deterministic seeds and histograms.
- Noise channels: bit flip, phase flip, depolarizing, amplitude damping.
- QASM subset import/export.
- Circuit optimizer: gate cancellation, commutation, rotation merging.
- Step-through simulation with amplitudes/probabilities.
- Browser composer, circuit diagram, state inspector, histogram, unitarity checks.
- Deterministic execution and trace hashes.

### Out of v1
- Real quantum hardware, error correction, density matrices for full systems,
  tensor networks, 30+ qubits.
- External quantum libraries.
- Databases, CRDTs, crash analysis, observability.

## Architecture

```
qubit/
  Cargo.toml
  crates/
    qubit-core/
      src/complex.rs
      src/state.rs
      src/gates.rs
      src/measure.rs
    qubit-noise/
      src/channels.rs
      src/diagnostics.rs
    qubit-qasm/
      src/lexer.rs
      src/parser.rs
      src/writer.rs
    qubit-opt/
      src/cancel.rs
      src/commute.rs
      src/merge.rs
      src/equiv.rs
    qubit-studio/
      src/server.rs
      src/json.rs
      src/assets.rs
  assets/
  examples/
  tests/ fuzz/ bench/
```

Rust std only. Own JSON, HTTP/SSE, complex math and UI assets.

## LOC budget (target 15–17k)

| Module | LOC |
|---|---:|
| Complex/statevector | 1,800 |
| Gates/measurement | 2,000 |
| Noise/diagnostics | 1,400 |
| QASM | 1,600 |
| Optimizer/equivalence | 1,800 |
| Studio server/API | 1,200 |
| UI/composer/inspector | 2,400 |
| Tests/fuzz/bench | 1,600 |

## Milestones and commit ranges

### P0 Scaffold (commits 1–8)
Cargo workspace, test harness, README, LICENSE, Makefile, no CI, no crates.

### P1 Core math and state (commits 9–20)
Complex → statevector → normalization → tensor products → deterministic seeds.

### P2 Gates and measurement (commits 21–36)
Single-qubit → controlled → multi-qubit → rotations → measurement → unitarity
tests.

### P3 Noise (commits 37–46)
Bit/phase flip → depolarizing → amplitude damping → trace preservation →
histograms.

### P4 QASM and optimizer (commits 47–60)
QASM parser/writer → round-trip → cancellation → commutation → rotation merge →
equivalence checks.

### P5 Studio (commits 61–76)
HTTP/JSON/SSE → embedded assets → circuit composer → state inspector →
histogram → step-through.

### P6 Hardening (commits 77–92)
100 circuits → analytic unitaries → malformed circuits → benchmarks → docs →
FINAL_REPORT.

## Testing

- 100 circuits match analytic unitary results.
- State remains normalized; measurement probabilities sum to 1.
- Gate identities and inverse pairs hold within tolerance.
- Noise channels preserve trace and produce valid distributions.
- QASM round-trip; optimizer preserves unitary equivalence.
- 1,000 malformed circuits fail cleanly.
- Studio Playwright builds and runs a circuit.

## Acceptance criteria

- Build zero warnings; tests pass.
- Unitarity/normalization/measurement invariants pass.
- QASM round-trip and optimizer equivalence pass.
- Studio runs the full flow.
- No external crates; no external quantum library; no CI; no CLI-only product.

## Risks and fallbacks

- 20-qubit state is memory-heavy: enforce hard caps and report limits.
- Noise fidelity: document channels and validate trace preservation.
- Optimizer correctness: equivalence checks, not visual similarity.
