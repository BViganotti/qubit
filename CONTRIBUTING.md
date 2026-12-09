# Contributing to Qubit

Qubit is a small, opinionated codebase. Contributions are welcome if they keep
the soundness and dependency rules intact.

## Ground rules

- Rust stable, Cargo workspace.
- No external crates, vendored code or runtime downloads.
- No CDN, external fonts, images or remote assets.
- No internet at runtime.
- No CI/CD workflows in this repository.
- Do not turn the product into a CLI, database, CRDT, crash tool or
  observability service.
- Do not fake unitarity, normalization, measurement, noise or benchmark
  results. If a limit blocks a feature, return a typed `unsupported`/limit
  result and document it.

## Before opening a change

1. `cargo test --workspace`
2. `cargo test --workspace --release`
3. `cargo build --release` (zero warnings)
4. `cargo run --release -p qubit-fuzz -- 10000`
5. For UI changes: `cargo build -p qubit-studio` then Playwright.

Every commit should build and pass tests. Commit vertical slices, not broken
intermediate states.

## Code style

- Prefer explicit validation and typed errors over panics.
- Do not add `unwrap`/`expect` on user-controlled values.
- Keep limit constants public and documented.
- Add tests beside new logic and conformance cases when behavior crosses
  crates.
- Use `Result` for fallible parsing and simulation. `expect` is acceptable in
  tests and for static invariant construction, but callers should not be able
  to reach it with malformed input.
- Keep comments about *why* and invariants, not restatements of code.

## Adding a gate

1. Add the variant to `GateKind` with arity/parameter metadata.
2. Build the matrix in `GateKind::matrix` and add an inverse if applicable.
3. Add QASM name aliases in `GateKind::from_name`.
4. Update the reference matrix in `tests/common/mod.rs`.
5. Add unitarity, identity/inverse and truth-table tests.
6. Update `docs/GATES.md` and the Studio palette if it is user-facing.

If the gate cannot be represented soundly (for example, requires classical
control), do not add a fake matrix.

## Adding a noise channel

1. Define Kraus operators in `channel_kraus`.
2. Validate probability range.
3. Add trace-preservation tests on a probability grid.
4. Add exact density behavior tests if meaningful.
5. Document the channel and its parameter in `docs/NOISE.md`.

## Adding a QASM feature

1. Extend the lexer/parser with hard limits.
2. Reject ambiguous shapes rather than guessing.
3. Update the writer and round-trip tests.
4. Add malformed cases to `tests/malformed_inputs.rs` or the fuzz harness.
5. Update `docs/QASM.md`.

## Adding an API route

1. Authenticate (handled centrally in `server::route`).
2. Parse JSON through `qubit_studio::json` with caps.
3. Return `ApiError` with a stable `kind`.
4. Add headless tests in `tests/studio_headless.rs`.
5. Document the payload in `docs/API.md`.

## UI changes

- Keep all assets in `assets/`; no CDN.
- Escape user-visible strings.
- Handle server errors with a toast, not a silent failure.
- Keep the layout usable at 1440×980 and narrower widths.
- Run Playwright and check the browser console for errors.
- Update `docs/STUDIO.md` if the flow changes.

## Benchmarks and fuzzing

Benchmark numbers must come from an actual run on the final tree. Record the
machine and command. Fuzz results must state iterations and seed. Do not
extrapolate.

## License

By contributing you agree that your work is licensed under the MIT license in
this repository.
