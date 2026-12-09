# Coverage report

Coverage was measured with the Rust toolchain's LLVM instrumentation
(`-C instrument-coverage`), not with a third-party coverage crate. The exact
commands are in `docs/REPRODUCIBILITY.md`.

## Final measurement

Per-crate unit-test binaries, merged profile, source files restricted to the
crate under test:

| Crate | Lines | Lines hit | Line coverage | Regions | Region coverage | Functions executed |
|---|---:|---:|---:|---:|---:|---:|
| `qubit-core` | 2,363 | 2,269 | 96.02% | 3,379 | 95.18% | 96.60% |
| `qubit-noise` | 881 | 847 | 96.14% | 1,078 | 95.08% | 94.57% |
| `qubit-qasm` | 1,160 | 1,053 | 90.78% | 1,517 | 87.28% | 95.83% |
| `qubit-opt` | 741 | 722 | 97.44% | 1,090 | 97.80% | 96.88% |
| `qubit-studio` | 2,635 | 2,288 | 86.83% | 3,253 | 84.20% | 84.36% |
| **Total (library crates)** | **7,780** | **7,179** | **92.28%** | **10,317** | **90.82%** | **91.91%** |

The aggregate is a line-weighted sum of the per-crate rows, not a single
all-binary invocation. `llvm-cov report` accepts one covered executable per
report; using the Studio test binary alone would hide focused parser/noise/opt
tests, so each crate's own test binary is reported separately.

## What is not covered

- `assets/app.js`, `style.css` and `index.html` are browser code and are not
  instrumented by Rust coverage. They are exercised by the Playwright suite
  (3 tests) and manual browser runs.
- `crates/qubit-studio/src/main.rs` is the thin launcher (argument/env parsing,
  start and wait). It is not part of the unit-test binaries. The server itself is
  covered through `server::tests` and `tests/studio_headless.rs`.
- Root `tests/`, `fuzz/` and `bench/` are test/tooling code and are excluded from
  the table.
- Error formatting branches and rare defensive paths may remain unhit; the
  malformed-input suite and fuzz harness exercise reachable failure paths but
  cannot prove exhaustive branch coverage.

## Reproduce

```sh
rm -rf target/coverage target/coverage-target
mkdir -p target/coverage
RUSTFLAGS="-C instrument-coverage" \
LLVM_PROFILE_FILE="$PWD/target/coverage/%p-%m.profraw" \
CARGO_TARGET_DIR="$PWD/target/coverage-target" \
cargo test --workspace

SYSROOT=$(rustc --print sysroot)
LLVM_PROFDATA=$(find "$SYSROOT" -name llvm-profdata -type f | head -1)
LLVM_COV=$(find "$SYSROOT" -name llvm-cov -type f | head -1)
"$LLVM_PROFDATA" merge -sparse target/coverage/*.profraw -o target/coverage.profdata
```

Then run `llvm-cov report <crate test binary> --instr-profile=...` with an
include regex for that crate. The instrumented test binaries live under
`target/coverage-target/debug/build/<crate>/*/out/`.

## Interpretation

- 92.28% line coverage across the simulator, parsers, optimizer and Studio
  backend is a measurement, not a quality claim.
- The remaining uncovered lines are mostly error formatting, rare limits and
  defensive branches.
- UI behavior is validated by browser tests; Rust line coverage says nothing
  about JavaScript coverage.
- Coverage is not used to justify skipping malformed-input tests or
  property tests.
