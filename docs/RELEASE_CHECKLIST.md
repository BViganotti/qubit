# Release checklist

Use this list before tagging a Qubit release. It is manual by design; the
repository intentionally has no CI workflows.

## Source and dependency audit

- [ ] `git status` is clean.
- [ ] `Cargo.lock` contains only workspace packages:
      `grep -E '^name = ' Cargo.lock` (ignore `qubit-*`).
- [ ] No `[dependencies]` entries outside the workspace.
- [ ] No `vendor/`, `node_modules/` committed, or downloaded assets in
      `assets/`.
- [ ] No `.github/workflows/` directory.
- [ ] `git grep -n "https://"` shows only documentation/repository links, not
      runtime fetches.
- [ ] `git grep -n "unsafe"` shows only `forbid(unsafe_code)` and prose.

## Build

- [ ] `cargo build --release` succeeds with zero warnings.
- [ ] `cargo build --workspace` succeeds.
- [ ] `cargo fmt --all -- --check` (if rustfmt is installed).
- [ ] `cargo test --workspace` passes.
- [ ] `cargo test --workspace --release` passes.
- [ ] Optional: `cargo clippy --workspace --all-targets` reviewed. The project
      does not gate on every pedantic lint.

## Acceptance

- [ ] `cargo test --test unitary_reference` passes (100 circuits).
- [ ] `cargo test --test malformed_inputs` passes (1,000 QASM).
- [ ] `cargo test --test qasm_roundtrip` passes (100 round-trips).
- [ ] `cargo test --test optimizer_conformance` passes (100 circuits).
- [ ] `cargo test --test studio_headless` passes (HTTP/SSE).
- [ ] `cargo test --test examples` passes.
- [ ] `cargo run --release -p qubit-fuzz -- 100000` exits 0.
- [ ] `cargo run --release -p qubit-bench` completes and output is plausible.
- [ ] Playwright: build Studio, `cd tests/playwright && npx playwright test`
      passes 3/3 with no console errors.

## Studio manual smoke test

- [ ] Launch `target/release/qubit`; browser opens a loopback URL.
- [ ] Bell example loads; Run reaches done; norm is 1; histogram has two
      correlated outcomes.
- [ ] Step slider moves; amplitudes/probabilities update.
- [ ] Palette places H/X/CX; erase removes; undo restores; qubit count changes.
- [ ] QASM tab loads a program and formats it.
- [ ] Optimize reports operations and equivalence/unsupported correctly.
- [ ] Noise tab enables a channel and a rerun stays normalized.
- [ ] Checks tab reports unitarity, trace hash, shots and limits.
- [ ] Opening `/` without the token returns 401.
- [ ] A second tab with the cookie works.
- [ ] Closing/reopening the browser does not require a terminal.

## Documentation

- [ ] README commands still work.
- [ ] CHANGELOG describes the release.
- [ ] LIMITATIONS matches the code caps and UI behavior.
- [ ] docs/API.md matches JSON field names.
- [ ] docs/COVERAGE.md numbers match the latest instrumented run.
- [ ] docs/BENCHMARKS.md numbers match the latest run and environment.
- [ ] FINAL_REPORT.md is current.
- [ ] LICENSE present (MIT).

## Git and publication

- [ ] Every commit builds and tests (release history was constructed that way).
- [ ] At least 90 commits.
- [ ] `origin` points to the public repository.
- [ ] `git push origin master` (or the current branch) succeeds.
- [ ] Tag the release only if the maintainer wants a GitHub release; no CI is
      triggered by design.

## Rollback

The product is a local binary with no migrations or persistent state. Rollback
is checking out the previous tag/commit and rebuilding. Generated browser
downloads (`tests/playwright/node_modules`) can be deleted at any time.
