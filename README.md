# Qubit

Qubit is a local browser quantum-circuit simulator and composer. It runs a
dense statevector simulator written in Rust using only the standard library,
serves an original Studio UI from an embedded loopback HTTP/SSE server, and
keeps every computation on `127.0.0.1`.

Qubit is **not** a database, CRDT, crash-analysis tool, observability product or
CLI application. The browser Studio is the product; the crates are the engine.

## Quick start

```sh
cargo build --release
cargo run --release -p qubit-studio
```

The launcher:

1. binds a random port on `127.0.0.1`,
2. prints a one-time URL containing a random token,
3. opens the default browser,
4. serves the embedded HTML/CSS/JS with an HttpOnly cookie.

No terminal interaction is needed after launch. There is no network access at
runtime and no external asset, font or CDN.

## What you can do

- Compose circuits with a gate palette and SVG circuit diagram.
- Run H, X, Y, Z, S, T, rotations, U2/U3, CNOT, CY, CZ, SWAP, Fredkin and Toffoli.
- Add measurements, resets and barriers.
- Simulate up to 20 qubits in the core; the Studio composer caps at 8 for a
  responsive editor.
- Inspect amplitudes and basis probabilities at every step of the trace.
- Histogram thousands of shots with a deterministic seed.
- Apply bit-flip, phase-flip, depolarizing and amplitude-damping noise as
  sampled quantum trajectories.
- Import, edit, format and export a bounded OpenQASM 2.0 subset.
- Optimize inverse pairs, commute disjoint gates and merge rotations, with an
  independent unitary-equivalence check for small gate-only circuits.
- Verify gate unitarity, state normalization, trace hashes and channel trace
  preservation in the Checks tab.

## Workspace

| Crate | Responsibility |
|---|---|
| `qubit-core` | complex numbers, statevectors, gates, circuits, measurement, traces |
| `qubit-noise` | Kraus channels, trajectories, 2x2 density diagnostics |
| `qubit-qasm` | bounded lexer, expression evaluator, parser and writer |
| `qubit-opt` | cancellation, commutation, rotation merge, equivalence |
| `qubit-studio` | JSON, HTTP, SSE jobs, API, embedded assets and launcher |
| `qubit-conformance` | root acceptance, invariant, round-trip and malformed-input tests |
| `qubit-fuzz` | deterministic malformed/differential fuzz harness |
| `qubit-bench` | reproducible release micro-benchmarks |

## Soundness rules

- Rust stable, Cargo workspace, no external crates.
- Dense statevectors are capped at 20 qubits.
- Every parser has input, token, depth and operation limits.
- Gate matrices are checked for unitarity; simulation checks normalization.
- Noise uses explicit Kraus operators and checks trace preservation.
- Measurement uses an explicit seed and a replayable trace hash.
- Malformed QASM, JSON and HTTP return typed errors; 1,000 malformed QASM
  inputs are exercised by the test suite.
- No fabricated benchmark or measurement results.

## Testing

```sh
cargo test
cargo test --release
cargo run --release -p qubit-fuzz -- 100000
cargo run --release -p qubit-bench
```

The acceptance suite includes:

- 100 random circuits compared with an independently written full unitary.
- Normalization, probability-mass and measurement-statistics invariants.
- QASM round-trips over 100 circuits, expressions, registers and barriers.
- Optimizer equivalence over 100 circuits plus measured-segment preservation.
- Noise trace preservation and density positivity.
- 1,000 malformed QASM inputs plus randomized JSON/HTTP corpora.
- Headless HTTP/SSE and full Playwright Studio tests.

### Studio end-to-end

```sh
cargo build -p qubit-studio
cd tests/playwright
npm install
npx playwright test
```

The Playwright suite opens the real server, loads the Bell example, runs it via
SSE, checks the state/histogram inspector, composes a gate, loads QASM and runs
the optimizer.

## API sketch

All endpoints require the token (header, query or cookie).

- `GET /api/health`
- `GET /api/examples`
- `POST /api/validate` `{qasm}`
- `POST /api/format` `{qasm}`
- `POST /api/simulate` `{qasm, shots, seed, noise, trace}`
- `POST /api/trace` `{qasm, shots, seed, noise}`
- `POST /api/optimize` `{qasm}`
- `POST /api/jobs` then `GET /api/events?id=...` (SSE)

See [docs/API.md](docs/API.md) for payloads.

## Limits

- 20 qubits core, 8 qubits Studio composer.
- 4,096 circuit operations.
- 100,000 shots per request.
- 512 trace steps in the core, 128 in the Studio API.
- Full trace amplitudes only up to 10 qubits (6 in the API).
- Work-budget rejection for very large shot/qubit combinations.
- No real hardware, error correction, tensor networks or full density matrices.

See [LIMITATIONS.md](LIMITATIONS.md) for details and fallbacks.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Simulation and traces](docs/SIMULATION.md)
- [Gates and measurement](docs/GATES.md)
- [Noise model](docs/NOISE.md)
- [QASM subset](docs/QASM.md)
- [Optimizer and equivalence](docs/OPTIMIZER.md)
- [Studio and security](docs/STUDIO.md)
- [HTTP API](docs/API.md)
- [Testing and fuzzing](docs/TESTING.md)
- [Benchmarks](docs/BENCHMARKS.md)
- [Design notes](docs/DESIGN_NOTES.md)
- [Coverage report](docs/COVERAGE.md)
- [Reproducibility](docs/REPRODUCIBILITY.md)
- [Glossary](docs/GLOSSARY.md)
- [Release checklist](docs/RELEASE_CHECKLIST.md)
- [Acceptance evidence](docs/ACCEPTANCE.md)
- [Contributing](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)
- [Limitations](LIMITATIONS.md)
- [Final report](FINAL_REPORT.md)

## License

MIT. See [LICENSE](LICENSE).
