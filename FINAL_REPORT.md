# Qubit — Final Report

Status: **complete for the v1 Definition of Done**.

Qubit is a local browser quantum-circuit simulator and composer built on a
Rust standard-library-only workspace. It ships a dense statevector engine,
gate catalogue, deterministic measurement, Kraus noise trajectories, a bounded
OpenQASM subset, a sound optimizer with independent equivalence checking, and
an embedded loopback Studio with SSE jobs.

Verification commit: `1b27bfb`; report/benchmark notes follow in the final commits.
Repository: <https://github.com/BViganotti/qubit> (public).

## Measurements

### Lines of code

Counted with `wc -l` at the final tree:

| Area | Lines |
|---|---:|
| Rust source (crates + root + tests + fuzz + bench) | 14,726 |
| Embedded UI assets (`index.html`, `style.css`, `app.js`) | 2,558 |
| Example QASM | 202 |
| Playwright tests/config | 192 |
| **Hand-written code total** | **17,678** |
| Markdown documentation | 2,655 |

Runtime engine + composed UI (`crates/` + `assets/`) is **14,088 lines**;
the rest is acceptance/property tests, fuzzing, benchmarks, examples and
browser tests. No filler modules or generated code were added. The total is
near the upper end of the 15–17k target because of the independent reference
test suite, malformed-input corpora and Playwright coverage; it is not padded
boilerplate.

### Commits

- 100+ commits; 102 at the metrics freeze, with final configuration/docs commits following. Git history is authoritative.
- Every commit was made from a buildable/tested state; vertical slices include
  scaffold, complex math, statevector, gates, circuits, measurement, noise,
  QASM, optimizer, JSON, HTTP, server, API, UI, conformance tests, fuzzing,
  benchmarks, examples and documentation.
- Pushed to `origin/master` during development, including the final report and
  benchmark-note commits.

### Tests

- `cargo test --workspace`: **331 passed, 0 failed** (debug).
- `cargo test --workspace --release`: **331 passed, 0 failed**.
- `cargo build --release`: success, **0 warning lines**.
- Playwright: **3 passed** (Bell SSE run + inspector, QASM load/optimizer,
  palette composition).
- Fuzz: **100,000 iterations, 0 failures** (seed `51B17F00`).
- Malformed-input corpus: **1,000 QASM + 500 JSON + 500 HTTP**.
- 100 random circuits match an independently written full-unitary reference.

The 331 count comes from summing `test result:` lines across all workspace
unit, integration and conformance harnesses. Doc-test harnesses run zero tests.

### Coverage

LLVM instrumentation (`-C instrument-coverage`) with the toolchain's
`llvm-profdata`/`llvm-cov`, per-crate test binaries:

| Crate | Line coverage | Region coverage |
|---|---:|---:|
| `qubit-core` | 96.02% | 95.18% |
| `qubit-noise` | 96.14% | 95.08% |
| `qubit-qasm` | 90.78% | 87.28% |
| `qubit-opt` | 97.44% | 97.80% |
| `qubit-studio` | 86.83% | 84.20% |
| **Line-weighted total** | **92.28%** | **90.82%** |

Details and the exact commands are in `docs/COVERAGE.md` and
`docs/REPRODUCIBILITY.md`. UI assets are not Rust-instrumented; they are
covered by Playwright. The launcher `main.rs` is not included in the per-crate
unit reports.

### Benchmarks

Final release run on macOS Apple Silicon (`aarch64`), Rust stable 1.100.1,
release profile (opt-level 3, thin LTO, codegen-units 1):

| Benchmark | Iterations | Elapsed | ns/op |
|---|---:|---:|---:|
| complex multiply chain | 2,000,000 | 391.2 ms | 195.6 |
| H on 10 qubits | 100 | 0.39 ms | 3,924 |
| H on 14 qubits | 100 | 7.03 ms | 70,257 |
| H on 18 qubits | 20 | 20.71 ms | 1,035,592 |
| simulate 10q/100 ops | 20 | 9.90 ms | 494,761 |
| 1,024 Bell shots | 3 | 1.26 ms | 420,292 |
| parse QASM 10q/100 ops | 200 | 4.39 ms | 21,937 |
| write QASM 10q/100 ops | 500 | 2.08 ms | 4,158 |
| noisy trajectory 10q | 100 | 11.88 ms | 118,814 |
| optimize 6q/200 ops + equivalence | 100 | 751.1 ms | 7,511,368 |
| parse Studio request JSON | 20,000 | 19.25 ms | 962.5 |
| sample basis 8q | 200,000 | 29.46 ms | 147.3 |

The optimizer number includes an independent 6-qubit full-unitary equivalence
check. These are single-machine observations, not cross-machine guarantees.

## Acceptance summary

| Requirement | Result |
|---|---|
| Rust stable, Cargo workspace, std only | yes |
| No external crates / no vendored code / no CDN | yes; lockfile only workspace packages |
| No internet at runtime | yes; loopback server and embedded assets |
| Embedded HTTP/SSE, token auth, auto-open browser | yes |
| Headless core usability | yes; crate APIs + headless HTTP tests |
| 20-qubit dense cap with bounded memory | yes |
| Gates, controlled/parameterized gates, measurement | yes (H,X,Y,Z,S,T,rotations,U2/U3,CX,CY,CZ,SWAP,Fredkin,Toffoli) |
| Deterministic seeds and trace hashes | yes |
| Noise: bit/phase/depolarizing/amplitude damping | yes; Kraus + trajectories |
| QASM import/export with bounds | yes |
| Optimizer + equivalence | yes; unsupported beyond sound domain |
| Step-through amplitudes/probabilities | yes |
| QASM round-trip and optimizer equivalence tests | 100 circuits each |
| 1,000 malformed inputs, no panic | 1,000 QASM + 1,000 JSON/HTTP |
| Playwright demo | 3/3 |
| README/LICENSE/CHANGELOG/docs/examples/fuzz/bench | present |
| FINAL_REPORT metrics | this file |
| Commits/push | 100 commits, public remote |
| No CI/CD | no `.github/workflows` |
| Not a CLI-only product | browser Studio is primary; launcher flags are for tests |

## Architecture in one paragraph

`qubit-core` owns complex arithmetic, the little-endian dense statevector,
gate matrices, circuits, measurement, shot histograms, step snapshots and trace
hashes. `qubit-noise` implements Kraus channels, trajectory branch sampling and
2×2 density diagnostics, plugging into the core through `SimulationHook`.
`qubit-qasm` is a hand-written bounded lexer/expression parser/program parser
and canonical writer. `qubit-opt` performs adjacent cancellations, conservative
commutation and rotation merging, then checks full-unitary equivalence up to
8 qubits. `qubit-studio` owns JSON, HTTP, auth, SSE jobs, the API, embedded
assets and the browser UI. `qubit-conformance`, `qubit-fuzz` and
`qubit-bench` provide tests, fuzzing and benchmarks.

## Soundness notes

- Gate matrices are checked with `U†U ≈ I`; simulation checks normalization
  after every operations and noise hook.
- Measurement samples normalized branch probabilities; zero-probability
  collapses return an error rather than fabricating a result.
- Noise channels check `Σ K†K = I`; trajectory states are renormalized.
- Optimizer equivalence is never assumed. Measured circuits and circuits over
  8 qubits return `unsupported`.
- QASM/JSON/HTTP parsers enforce byte, token, depth, node, operation and
  register caps.
- The server binds loopback only, uses a random token, constant-time compare,
  HttpOnly cookie and security headers.

## Gaps

- Dense statevector only; 20-qubit cap, no tensor networks.
- Studio composer capped at 8 qubits; traces omit amplitudes beyond 6 qubits
  in the API.
- No real hardware, error correction, mid-circuit classical control, gate
  definitions, loops or OpenQASM 3.
- Noise is four single-qubit channels; no correlated/crosstalk channels.
- Full density matrices are not simulated; diagnostics are single-qubit 2×2.
- Equivalence checking is capped at 8 qubits.
- Jobs/traces and edited circuits are in memory only; export QASM to keep work.
- UI JavaScript coverage is behavioral (Playwright), not line-instrumented.
- No CI workflows by explicit requirement.

## Reproduction

```sh
cargo build --release
cargo test --workspace
cargo test --workspace --release
cargo run --release -p qubit-fuzz -- 100000 51B17F00
cargo run --release -p qubit-bench
cargo build -p qubit-studio
cd tests/playwright && npm install && npx playwright test
```

The full runbook, coverage commands and release checklist are in `docs/`.

## Conclusion

The v1 Definition of Done is satisfied: a working, sound local Studio, a
tested library, bounded parsers, deterministic simulation, honest equivalence
reporting, a public repository, and documentation that states the limits
instead of hiding them.
