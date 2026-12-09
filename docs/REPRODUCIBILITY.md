# Reproducibility

Qubit is designed so a local run can be repeated from the repository without
network access. This page records the exact commands and environment used for
the final verification run.

## Toolchain

- Rust stable `1.100.1` (workspace `rust-version = 1.75`).
- Cargo `1.100.1`.
- Node `26.14.0` only for Playwright development tests; not required to build or
  run the product.
- Playwright `1.65.2` with Chromium for the browser acceptance run.
- OS for the recorded run: macOS Apple Silicon (`aarch64`).

## Build

```sh
cargo build --release
```

The workspace has no external crate dependencies. `Cargo.lock` contains only
workspace packages. The Studio binary is `target/release/qubit`.

## Tests

```sh
cargo test
cargo test --release
cargo test --workspace
```

The root `qubit-conformance` package hosts the cross-crate tests. Unit tests
live in each crate. Playwright is separate:

```sh
cargo build -p qubit-studio
cd tests/playwright
npm install
npx playwright test
```

`npm install` is development-only and is not part of the runtime product.

## Fuzzing

```sh
cargo run --release -p qubit-fuzz -- 100000 51B17F00
```

The harness is deterministic. A different seed changes the corpus; the same
seed and iteration count replay the same cases. Failures are printed with case
numbers and the process exits non-zero.

## Benchmarks

```sh
cargo run --release -p qubit-bench
```

Benchmark results are machine-specific. The recorded run and environment are in
[docs/BENCHMARKS.md](BENCHMARKS.md). Do not compare numbers across different
machines without labeling the environment.

## Coverage

Coverage is produced with the LLVM tools shipped in the Rust toolchain:

```sh
RUSTFLAGS="-C instrument-coverage" \
LLVM_PROFILE_FILE="target/coverage/%p-%m.profraw" \
cargo test --workspace

llvm-profdata merge -sparse target/coverage/*.profraw \
  -o target/coverage.profdata

llvm-cov report <instrumented binaries...> \
  --instr-profile=target/coverage.profdata
```

The exact final numbers are recorded in `FINAL_REPORT.md`. If a future
environment lacks `llvm-profdata`/`llvm-cov`, the report must say the coverage
run was unavailable instead of guessing.

## Determinism checks

The test suite asserts:

- identical seed produces identical states, classical registers, step hashes,
  shot histograms and noise branch records;
- concurrent simulations agree;
- different seeds produce different traces for measurement circuits;
- changing a gate changes the final trace hash;
- QASM writer output is canonical and idempotent;
- JSON key order is insertion order and stable.

## Environment variables

| Variable | Purpose |
|---|---|
| `QUBIT_PORT` | fixed loopback port for headless runs |
| `QUBIT_TOKEN` | fixed token for tests; not for daily use |
| `QUBIT_NO_OPEN` | do not auto-open a browser |

No other environment variables affect simulation behavior. The token and port
are the only server configuration inputs at runtime.

## Recorded commit

The final report records the commit hash at verification time. Since the report
itself is committed, the hash refers to the tree before the report commit; this
is expected.
