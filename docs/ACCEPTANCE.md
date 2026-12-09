# Acceptance evidence

This page maps `REQUIREMENTS.md` and `PLAN.md` acceptance criteria to concrete
artifacts and commands. Numbers in this document are from the final verification
run recorded in `FINAL_REPORT.md`.

## Definition of Done

### 1. `cargo build --release` succeeds with zero warnings

Command:

```sh
cargo build --release
```

Result: success, 0 warning lines. Release profile is opt-level 3, thin LTO,
codegen-units 1. Workspace has no third-party dependencies.

### 2. `cargo test` and `cargo test --release` pass

Commands:

```sh
cargo test
cargo test --release
```

Result: both pass. The full workspace run reports 331 passing tests in debug
and 331 in release (doc tests included as separate zero-test harnesses). No
ignored or failed tests.

### 3. Project-specific acceptance tests in PLAN.md pass

- 100 circuits match an independent full-unitary reference:
  `tests/unitary_reference.rs`.
- State remains normalized and measurement probabilities sum to one:
  `tests/invariants.rs`, `tests/measurement_statistics.rs`.
- Gate identities and inverse pairs:
  `crates/qubit-core/src/gates.rs` unit tests, `tests/gate_identities.rs`,
  `tests/properties.rs`.
- Noise channels preserve trace and produce valid distributions:
  `tests/noise_conformance.rs`, `crates/qubit-noise`.
- QASM round-trip and optimizer equivalence:
  `tests/qasm_roundtrip.rs`, `tests/optimizer_conformance.rs`.
- 1,000 malformed circuits fail cleanly:
  `tests/malformed_inputs.rs` (1,000 QASM + 500 JSON + 500 HTTP).
- Studio full flow via Playwright:
  `tests/playwright/studio.spec.js` (3 passing tests).

### 4. 1,000 malformed inputs fail cleanly, never panic

`tests/malformed_inputs.rs::one_thousand_malformed_qasm_inputs_fail_without_panicking`
runs exactly 1,000 QASM inputs. Additional randomized JSON/HTTP corpora run in
the same file. The deterministic fuzz harness also ran 100,000 iterations with
zero failures:

```sh
cargo run --release -p qubit-fuzz -- 100000 51B17F00
```

### 5. Browser Studio opens and demo works via Playwright

Playwright config starts the real binary on loopback with a fixed test token and
no browser auto-open. Tests cover Bell simulation via SSE, state/histogram
inspection, trace stepping, QASM load, optimizer, palette placement and
superposition run. All pass. The server also opens the default browser in normal
use; headless tests suppress that.

### 6. Required documents exist

- `README.md`
- `LICENSE` (MIT)
- `CHANGELOG.md`
- `LIMITATIONS.md`
- `FINAL_REPORT.md`
- `docs/ARCHITECTURE.md`, `SIMULATION.md`, `GATES.md`, `NOISE.md`, `QASM.md`,
  `OPTIMIZER.md`, `STUDIO.md`, `API.md`, `TESTING.md`, `BENCHMARKS.md`,
  `SECURITY.md`, `GLOSSARY.md`, `REPRODUCIBILITY.md`, `DESIGN_NOTES.md`,
  `COVERAGE.md`
- `examples/README.md` and eight-plus example circuits.

### 7. FINAL_REPORT lists LOC, commits, tests, coverage, benchmarks and gaps

`FINAL_REPORT.md` contains those sections with final measured values and
explicit gaps.

### 8. Repo committed and pushed

The repository has a public GitHub remote (`BViganotti/qubit`). Pushes were made
during development. The final verification hash and push state are in the report;
no `PUSH.md` fallback was needed.

### 9. No external crate, no CI, no CLI-only product

- `Cargo.lock` contains only workspace packages.
- No `.github/workflows` directory exists.
- The product is the browser Studio. The launcher has test/headless flags but
  there is no CLI mode; simulation is exposed through the UI and HTTP API.

## PLAN acceptance criteria

| Criterion | Evidence |
|---|---|
| Build zero warnings; tests pass | final build/test logs |
| Unitarity/normalization/measurement invariants | unit + conformance suites |
| QASM round-trip and optimizer equivalence | 100-circuit roundtrip, 100-circuit optimizer equivalence |
| Studio runs the full flow | Playwright 3/3, headless HTTP/SSE tests |
| No external crates, no CI, no CLI-only | workspace/lockfile/tree inspection |

## Additional properties

- 100,000 fuzz iterations, zero failures.
- Coverage: 92.28% line coverage across library crates (see
  `docs/COVERAGE.md`).
- Benchmarks: real release-mode timings for state application, simulation,
  shots, QASM, noise, optimizer, histograms/sampling and JSON.
- Determinism: same-seed state, shot and noise replays; concurrent simulations
  agree; different seeds produce different traces.
- Security: loopback binding, random token, HttpOnly cookie, constant-time
  compare, CSP, request caps and typed errors.

## Known gaps

See `LIMITATIONS.md`. The main gaps are dense-state 20-qubit cap, no hardware,
no full density matrices, no QASM classical control, 8-qubit equivalence limit
and in-memory-only Studio state.
