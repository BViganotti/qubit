# Benchmarks

`qubit-bench` is a reproducible release-mode harness with no external crates.
It times real work and prints machine-readable lines. Results depend on the
machine, compiler, load and thermal state; they are not a universal claim.

## How to run

```sh
cargo run --release -p qubit-bench
cargo run --release -p qubit-bench -- --quick
```

Each measurement includes one warm-up call, then a fixed iteration count. A
checksum is accumulated and black-boxed so the optimizer cannot delete the
work. The harness prints `ns_per_op` computed from the measured elapsed time.

## Recorded run

Environment for this run:

- macOS, Apple Silicon (`aarch64`)
- Rust stable 1.100.1
- release profile: opt-level 3, thin LTO, codegen-units 1

Command: `cargo run --release -p qubit-bench`

| Benchmark | Iterations | Elapsed | ns/op |
|---|---:|---:|---:|
| complex multiply chain (100 ops) | 2,000,000 | 391.2 ms | 195.6 |
| H on 10 qubits | 100 | 0.39 ms | 3,924 |
| H on 14 qubits | 100 | 7.03 ms | 70,257 |
| H on 18 qubits | 20 | 20.71 ms | 1,035,592 |
| simulate 10 qubits, 100 ops | 20 | 9.90 ms | 494,761 |
| run 1,024 Bell shots | 3 | 1.26 ms | 420,292 |
| parse QASM 10q/100 ops | 200 | 4.39 ms | 21,937 |
| write QASM 10q/100 ops | 500 | 2.08 ms | 4,158 |
| noisy trajectory 10q | 100 | 11.88 ms | 118,814 |
| optimize 6q/200 ops + equivalence | 100 | 751.1 ms | 7,511,368 |
| parse studio request JSON | 20,000 | 19.25 ms | 962.5 |
| sample basis, 8 qubits | 200,000 | 29.46 ms | 147.3 |

## Reading the numbers

- Single-qubit application is linear in state size; 18 qubits is 2^18
  amplitudes per call.
- Circuit simulation dominates by design: it allocates/updates the dense state
  for each shot; shots are independent and deterministic.
- Optimizer timing includes an independent full-unitary equivalence check on a
  6-qubit circuit. This is a soundness cost, not a pure rewrite cost. It is
  intentionally not optimized away.
- JSON parsing includes validation/limits.
- The 10-qubit noisy trajectory benchmark applies a Kraus channel and records a
  branch; it is not a full density-matrix update.

## Reproducibility caveats

- The machine was otherwise lightly loaded; no pinning was used.
- `--quick` scales iteration counts by 0.1 and is only for smoke tests.
- No comparison with another simulator is claimed.
- If these numbers are revised, keep the old run and label the environment.

## Memory notes

At 20 qubits the dense state is 1,048,576 complex values, about 16 MiB of
payload plus Vec overhead. A full trace at 20 qubits is not recorded: the core
only copies amplitudes up to 10 qubits and the Studio API up to 6. No benchmark
claims 20-qubit trace performance.
