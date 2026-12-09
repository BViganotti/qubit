# Noise model

Qubit models noise with explicit Kraus operators. For a channel `{K_i}`:

```
sum_i K_i† K_i = I          (trace preservation)
rho' = sum_i K_i rho K_i†   (exact single-qubit density action)
```

A statevector trajectory samples branch `i` with probability
`||K_i |ψ>||²`, applies `K_i`, and renormalizes. This is a real quantum
trajectory: each shot is a pure state and the ensemble reproduces the channel.

The UI applies channels after every gate that touches the selected qubit. The
API can also place a channel explicitly after an operation.

## Channels

### Bit flip

```
K0 = sqrt(1-p) I
K1 = sqrt(p)   X
```

With probability `p`, the qubit is flipped. At `p=1` this is an X.

### Phase flip

```
K0 = sqrt(1-p) I
K1 = sqrt(p)   Z
```

Relative phase is randomized; diagonal probabilities are unchanged.

### Depolarizing

```
K0 = sqrt(1 - 3p/4) I
K1 = sqrt(p/4) X
K2 = sqrt(p/4) Y
K3 = sqrt(p/4) Z
```

`p` is the total probability of a Pauli error. At `p=1` the channel is the
uniform Pauli mixture and maps any single-qubit state to `I/2` in the exact
density picture. A single trajectory remains pure; the ensemble is mixed.

### Amplitude damping

```
K0 = [[1, 0], [0, sqrt(1-γ)]]
K1 = [[0, sqrt(γ)], [0, 0]]
```

`γ` is the decay probability from `|1>` toward `|0>`. At `γ=1`, `|1>` decays to
`|0>`.

## Core API

```rust
let channel = Channel::new(ChannelKind::BitFlip, 0.02)?;
let kraus = channel.kraus()?;
assert!(kraus.is_complete(1e-12));

let mut state = StateVector::new(1)?;
let outcome = apply_channel(&mut state, 0, channel, &mut rng)?;
// outcome.branch, outcome.probability
```

`Kraus::completeness_error` computes the worst deviation of `sum K†K` from
identity. `diagnose_channel` returns the operator count, trace error and a
boolean validity flag.

## Density diagnostics

For a single qubit, Qubit can apply the channel exactly to a 2×2 density matrix
derived from any statevector:

```rust
let rho = reduced_density(&state, 0)?;
let out = apply_channel_to_density(&rho, channel)?;
assert!(out.is_valid(1e-9));
```

`DensityMatrix` supports trace, Hermiticity, positive-semidefiniteness, purity,
von Neumann entropy, fidelity with `|0>`, L1 coherence and Bloch coordinates.
This is deliberately "density-matrix-lite": there is no full many-qubit density
matrix backend.

## Schedules

A `NoiseSchedule` is a bounded list of `NoiseEvent { after_op, qubit, channel }`.
It is validated against the circuit before simulation. The Studio API expands a
channel entry without an explicit `after_op` into events on each selected qubit
after every gate touching that qubit. The expansion is capped at 1,024 events;
the API returns a typed error instead of silently dropping events.

## Studio noise tab

Each channel row has an enable checkbox and a probability slider from 0 to 50%.
The shot run uses those probabilities. The Checks tab reports the number of
configured events and the sampled branch records for the first trajectory.
Shot histograms count the final classical outcomes; they are not a fake
"density matrix".

## Tests

- Every channel is trace-preserving on a 0..1 probability grid.
- Exact density application preserves trace and positivity for random inputs.
- 120 trajectories remain normalized.
- Bit-flip and amplitude-damping extremes are checked.
- Noisy trajectories are deterministic for a seed.
- Noisy shot histograms sum to the requested shot count.
- Schedule validation rejects out-of-range insertions.

See `crates/qubit-noise` and `tests/noise_conformance.rs`.
