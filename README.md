# Qubit

Qubit is a local browser quantum-circuit simulator and composer. It runs a
statevector simulator written in Rust with only the standard library, serves an
original Studio UI from an embedded loopback HTTP server, and keeps every
computation local.

> Status: implementation in progress. See `PLAN.md`, `REQUIREMENTS.md` and
> `FINAL_REPORT.md` (written at completion).

## Build and run

```sh
cargo build --release
cargo run --release -p qubit-studio
```

The launcher binds `127.0.0.1`, prints a one-time URL with an auth token, and
opens the default browser. There is no terminal workflow after launch.

## Workspace

- `qubit-core` — complex arithmetic, statevector, gates, measurement, circuits.
- `qubit-noise` — Kraus channels, trajectories, single-qubit diagnostics.
- `qubit-qasm` — bounded OpenQASM 2.0 subset parser and writer.
- `qubit-opt` — cancellation, commutation, rotation merging, equivalence.
- `qubit-studio` — loopback HTTP/SSE server, JSON, embedded UI.

## Rules

- Rust stable, Cargo workspace, no external crates.
- No network access at runtime, no CDN, no external assets or fonts.
- Soundness first: bounded memory, typed errors, no panics on malformed input.
