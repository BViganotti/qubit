# Architecture

Qubit is a Cargo workspace with a browser front end embedded into a single Rust
binary. There are no runtime dependencies, no JavaScript build step, no
external font or asset request, and no network listener beyond loopback.

```
                         ┌─────────────────────────────┐
  browser (127.0.0.1)    │  embedded HTML / CSS / JS   │
  ─────────────────────► │  qubit-studio assets        │
       HTTP + SSE        └──────────────┬──────────────┘
                                        │
                         ┌──────────────▼──────────────┐
                         │  http + json + auth + jobs  │
                         └──────┬──────────────┬───────┘
                                │              │
                  ┌─────────────▼───┐   ┌──────▼────────┐
                  │ qubit-qasm      │   │ qubit-opt     │
                  │ lexer/expr/     │   │ cancel/commute│
                  │ parser/writer   │   │ merge/equiv   │
                  └──────┬──────────┘   └──────┬────────┘
                         │                     │
                  ┌──────▼─────────────────────▼──────┐
                  │             qubit-core            │
                  │ complex · state · gates · circuit │
                  │ measurement · trace · rng         │
                  └──────────────┬────────────────────┘
                                 │
                  ┌──────────────▼────────────────────┐
                  │            qubit-noise            │
                  │ Kraus channels · trajectories     │
                  │ 2×2 reduced density diagnostics   │
                  └───────────────────────────────────┘
```

## Crate boundaries

### `qubit-core`

Pure computation. No I/O, no threads, no file system. It owns:

- `Complex`: 2x `f64`, explicit division-by-zero behavior.
- `StateVector`: little-endian dense amplitudes; qubit 0 is the least
  significant bit. `apply_matrix` embeds local matrices up to five qubits.
- `GateKind`/`Gate`: catalogue, arity, parameter count, inverse, matrix builder.
- `Circuit`: bounded gates/measures/resets/barriers, validation.
- `simulate`: deterministic measurements, resets, step snapshots and trace hash.
- `run_shots`: independent shot simulations and a histogram.
- `SimulationHook`: an extension point used by `qubit-noise`.

### `qubit-noise`

Implements channels as explicit Kraus sets:

- bit flip, phase flip, depolarizing, amplitude damping;
- `sum K†K = I` checking;
- trajectory branch sampling with normalization;
- exact 2×2 density application and purity/entropy/Bloch diagnostics.

It depends on `qubit-core` for the state and gate matrix types, not the other
way around.

### `qubit-qasm`

A hand-written scanner and recursive-descent parser. Tokens carry byte
positions. Expression evaluation is a second bounded recursive descent.
Registers resolve to numeric offsets at parse time; whole-register operations
broadcast deterministically. The writer emits a canonical single-`q`/single-`c`
form.

### `qubit-opt`

Operates on validated circuits and returns a new circuit plus statistics.
Rewrites are deliberately conservative:

- adjacent inverse cancellation;
- scanning a gate left across disjoint gates only;
- adjacent same-axis rotation merging;
- everything stops at measurements, resets, barriers or overlapping gates.

Equivalence is checked independently by building the full unitary for at most
8 qubits and comparing up to global phase. Anything outside that domain is
reported `unsupported`, never assumed correct.

### `qubit-studio`

- `json`: bounded parser/serializer.
- `http`: minimal HTTP/1.1 parser and response writer with security headers.
- `server`: loopback listener, token auth, static assets, SSE streaming.
- `jobs`: bounded in-memory job records and polling.
- `api`: validation, simulation, traces, noise, optimizer and jobs.
- `assets`: compile-time `include_str!` plus built-in examples.
- `main`: environment/flags, then `run` and wait.

## Trust boundaries

| Boundary | Defense |
|---|---|
| Network | bind `127.0.0.1` only; reject non-loopback peers |
| Authentication | 256-bit random token; header/query/HttpOnly cookie; constant-time compare |
| HTTP | 64 KiB headers, 64 headers, 1 MiB body, no chunked bodies |
| JSON | 2 MiB, 48 depth, 200k nodes, duplicate keys rejected |
| QASM | 256 KiB default, 100k tokens, 32 expression depth, 4,096 ops |
| Simulation | 20 qubits, 100k shots, work budget, 512 steps |
| Noise | 1,024 events, probability in `[0,1]` |
| Optimizer | 16 passes, 8-qubit equivalence limit |
| Response | CSP, `nosniff`, `no-referrer`, `no-store`, `Connection: close` |

## Determinism

All randomness comes from SplitMix64 with explicit seeds. A trace hash chains:

1. a version tag and seed,
2. qubit/classical widths,
3. every operation label and measurement/reset value,
4. optional hook labels (noise branches),
5. the final amplitude vector.

Same circuit + seed + noise schedule produces the same hash, state and
classical register. Shot runs derive independent child seeds from a master RNG.

## Memory model

The statevector is the only large allocation. At 20 qubits it is 1,048,576
complex values, 16 MiB of payload. Step snapshots clone full amplitudes only up
to 10 qubits and only for the configured number of steps. The Studio API lowers
the amplitude limit to 6 and steps to 128. Noise schedules and jobs are capped.

## Why no database or external service

The deliverable is a local workbench. Everything needed for one session fits in
memory: circuits are small, traces are bounded, and examples are compiled in.
Durability is intentionally absent; export QASM to keep work.
