# Testing and fuzzing

Qubit uses only internal invariants and independently written references. No
external quantum library, oracle, test framework crate or fuzz crate is used.

## Commands

```sh
cargo test                 # debug
cargo test --release       # release-mode behavior
cargo test --workspace     # every crate and conformance test
cargo run --release -p qubit-fuzz -- 100000
cargo run --release -p qubit-bench
```

## Unit tests

Every crate has inline `#[cfg(test)]` tests:

- complex arithmetic, division edge cases, inner products;
- SplitMix64 determinism and range properties;
- statevector validation, application, measurement, reduced density;
- gate matrices, unitarity, inverse pairs, truth tables;
- circuit validation, snapshots, shots and trace hashing;
- Kraus completeness, trajectories, density matrix properties;
- lexer, expression evaluator and parser limits;
- writer round-trips and stable formatting;
- cancellation, commutation, merging and equivalence;
- JSON, HTTP, auth, jobs and SSE server behavior.

The tests are not just happy paths: malformed dimensions, duplicate targets,
non-finite values, zero norms, bad probabilities, oversized inputs and
out-of-range indices are exercised.

## Conformance tests (`tests/`)

### `unitary_reference.rs`

Generates 100 deterministic circuits and builds two full unitaries:

1. a reference built from independently written gate formulas and explicit
   basis embedding in the test helper;
2. the production simulator applied to every basis input.

The maximum entry difference must be `<= 1e-9`, and both matrices must pass an
independent unitarity check. This is the main "100 circuits match analytic
unitary results" acceptance test.

### `invariants.rs`

100 random circuits check normalization, probability sums, finite amplitudes,
step norms, measured-bit ranges and trace reproducibility. Another 100 measured
circuits check histogram totals, empirical probability sums and measurement
record counts.

### `qasm_roundtrip.rs`

100 random measured circuits parse, write, reparse and simulate identically.
The writer is idempotent. Sixty unitary circuits are additionally compared to a
reference unitary after the round-trip. Expressions, broadcasts and built-in
examples are covered.

### `optimizer_conformance.rs`

100 random gate-only circuits are optimized and checked for equivalence. Sixty
measured circuits are split at measurement boundaries; every gate-only segment
is checked independently, and measurement counts/classical widths are preserved.

### `noise_conformance.rs`

Trace-preservation across a channel/probability grid, exact density positivity,
120 normalized trajectories, deterministic noisy runs and valid shot histograms.

### `gate_identities.rs`

Gate squares, phase chains, rotation special values, controlled truth tables,
Bell/GHZ amplitudes and every catalogue inverse pair.

### `measurement_statistics.rs`

20,000-shot Hadamard frequency, Bell correlations, analytic Ry probability,
repeated-measurement idempotence and reset behavior.

### `limits.rs`

Statevector, operation, classical-bit, shot, trace, QASM, JSON, HTTP and noise
caps.

### `determinism.rs`

50 circuits are replayed through simulation, shots, noise, optimizer and writer;
concurrent simulations must produce identical hashes.

### `malformed_inputs.rs`

1,000 malformed or mutated QASM programs plus 500 random JSON and 500 random
HTTP inputs. A panic fails the test. Parsed circuits are revalidated and
round-tripped.

### `examples.rs`

Every checked-in example parses, simulates and produces the advertised
deterministic answer where applicable.

### `studio_headless.rs`

Starts the real loopback server, exercises auth, static assets, validate,
simulate, optimize, format, typed errors, concurrent requests and the full SSE
job flow.

## Playwright

```sh
cargo build -p qubit-studio
cd tests/playwright
npm install
npx playwright test
```

`playwright.config.js` starts the real binary on port 7393 with a fixed test
token and no browser auto-open. Tests:

1. load the Bell demo, run via SSE, verify norm/unitarity/shots, open histogram
   and move the trace slider;
2. load QASM, run the optimizer, verify operations and measured-circuit status;
3. place a gate from the palette and run the resulting superposition.

The tests fail on browser console errors.

## Fuzz harness

`fuzz/src/main.rs` is a deterministic property harness with six generators:

- random/mutated QASM,
- random JSON,
- random HTTP bytes,
- random statevector operations (including invalid ones),
- random noise channels/probabilities,
- random optimizer inputs.

Panics are caught and reported with the iteration number; the process exits
non-zero if any occur. The 3,000-iteration smoke run and the 100,000-iteration
hardening run both completed with zero failures.

## Coverage

Coverage is measured manually with the Rust toolchain's LLVM tools because no
coverage crate is allowed. The commands are recorded in `FINAL_REPORT.md`:

```sh
RUSTFLAGS="-C instrument-coverage" \
LLVM_PROFILE_FILE="target/coverage/%p-%m.profraw" \
cargo test --workspace

llvm-profdata merge -sparse target/coverage/*.profraw -o target/coverage.profdata
llvm-cov report <instrumented test binaries> --instr-profile=target/coverage.profdata
```

The report distinguishes line coverage for the library crates from UI assets,
which are exercised by Playwright rather than Rust coverage instrumentation.

## What is intentionally not claimed

- No claim that every possible malformed input was enumerated.
- No external differential testing against another simulator.
- No randomized property test crate; the generators are explicit and seeded.
- No coverage percentage is reported unless the instrumentation command above
  was actually run on the final tree.
