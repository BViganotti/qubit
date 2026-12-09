# Simulation and traces

## Basis ordering

Qubit uses a dense little-endian basis. For two qubits:

| Index | Binary | `q[1]` | `q[0]` |
|---:|---|---|---|
| 0 | 00 | 0 | 0 |
| 1 | 01 | 0 | 1 |
| 2 | 10 | 1 | 0 |
| 3 | 11 | 1 | 1 |

A state is `[a0, a1, a2, a3]`. The Hadamard on qubit 0 pairs indices `0↔1` and
`2↔3`. The CNOT with control 0 and target 1 swaps amplitudes 1 and 3, because
the control is the low bit and the target is the high bit. This convention is
used consistently by gates, measurement, QASM and the inspector.

## Gate application

`StateVector::apply_matrix(targets, matrix)` interprets local bit `j` as
`targets[j]` and embeds the matrix into the full state:

```
for each base index with all target bits zero:
    for each local row:
        out[row] = Σ matrix[row][col] * amp[base | spread(col)]
    write back
```

At most five targets and 1,024 matrix entries are allowed. Every matrix entry
and every post-gate amplitude is checked for finiteness before the new values
are committed. Single-qubit and controlled helpers use the same validated path.

Gate matrices are constructed from the catalogue and checked for `U†U = I`.
Unitarity tests accept a maximum error of `1e-9`; observed errors are around
`2e-16`.

## Measurement

For qubit `q`, the simulator computes:

- `p1 = Σ_{i: bit q = 1} |a_i|²`
- `total = Σ_i |a_i|²`
- normalized probability `p1 / total`, clamped to `[0, 1]`.

Branch boundaries are handled explicitly:

- if normalized `p1 <= 0`, the result is 0;
- if `p1 >= 1 - 1e-12`, the result is 1;
- otherwise one SplitMix64 `f64` draw selects the branch.

After selecting a branch, amplitudes from the other branch are set to zero and
the state is renormalized. If the selected branch has zero norm, the operation
returns `MeasurementFailed` instead of fabricating a result.

The classical bit is written to the declared `cbit`. Measurement records store
the qubit, observed bit and pre-measurement probability.

## Reset

Reset is measure-and-conditionally-flip:

1. measure the qubit with the same algorithm,
2. if the result is 1, apply X,
3. renormalize.

The observed bit is recorded, but reset does not write a classical bit.

## Shots

`run_shots` repeats the entire circuit with independent derived seeds:

```
master = Rng(seed xor constant)
for shot in 0..shots:
    shot_seed = master.next_u64()
    simulate(circuit, shot_seed)
```

If the circuit has measurements, the histogram key is built from the classical
register (bit 0 least significant). If it has no measurements, the final
computational-basis state is sampled. The histogram stores counts in a
`BTreeMap`, so iteration and JSON order are deterministic.

A request is rejected if `shots == 0` or `shots > 100_000`. The Studio API also
applies a work budget of 400,000,000 approximate state/qubit/gate units.

## Traces

When `record_steps` is enabled, a `StepSnapshot` is captured after each
operation. A snapshot contains:

- operation index, label and kind;
- norm;
- classical register copy;
- measurement/reset record if any;
- chained operation hash;
- optional probabilities (default limit 10 qubits);
- optional full amplitudes (default limit 6 in the API, 10 in the core).

The snapshot count is capped. `steps_truncated` is set when operations exist
beyond the cap. The Studio API sets `max_steps` to 128 and clamps user input.

The UI slider treats step 0 as the initial `|00…0>` state. Step `k` displays the
snapshot after operation `k-1`. If amplitudes were omitted for width or budget
reasons, the inspector falls back to probabilities and clearly shows the
limitation.

## Trace hash

Trace hashing is FNV-1a style, chained over:

```
"qubit-simulation-v1"
seed
num_qubits
num_clbits
for each operation:
    operation label
    measurement/reset value
    hook label and hook measurement (noise)
final amplitudes (length + every real/imaginary bit pattern)
```

The hash is deterministic and independent of whether snapshots were recorded.
Different seeds produce different hashes even for a deterministic circuit,
because the seed is part of the identity of the run. Same circuit, seed and
noise schedule produce the same hash across processes and threads.

## Failure model

- Invalid indices, duplicate targets, non-finite parameters and wrong matrix
  shapes are `CoreError` values.
- Simulation never panics on malformed user input; all public entry points
  return typed errors.
- The Studio maps errors to HTTP 400/413 responses with a `kind` field.
- Tests deliberately feed 1,000 malformed circuits and randomized JSON/HTTP
  bodies; a panic would fail the suite.
