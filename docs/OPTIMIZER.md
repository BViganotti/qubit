# Optimizer and equivalence

The optimizer is intentionally conservative. It performs only rewrites with a
unitarily-preserving justification and reports an independent equivalence
result for circuits small enough to check.

## Pipeline

`optimize` runs up to 16 fixed-point passes:

1. **Merge rotations** — adjacent same-axis rotations on one qubit.
2. **Cancel** — adjacent inverse gates with identical ordered targets.
3. **Commute** — scan a gate left across disjoint gates to find an inverse
   partner.
4. Repeat while any pass changed something.

Every pass rebuilds a validated `Circuit`, so widths and classical bits are
preserved.

## Rules

### Cancellation

- Self-inverse gates cancel when kind, ordered qubits and parameters match:
  `H, X, Y, Z, Cx, Cz, Swap, Ccx, Id`.
- Other gates cancel against their catalogue inverse within `1e-12`:
  `S/Sdg`, `T/Tdg`, `Rx(θ)/Rx(-θ)`, `Ry`, `Rz`, `U1`, `U2`, `U3`.
- Measurements, resets and barriers break adjacency and are never crossed by
  cancellation.

### Commutation

A gate may scan left across gates whose qubit sets are disjoint. The scan stops
at:

- a gate sharing a target,
- a measurement,
- a reset,
- a barrier,
- the start of the circuit.

If an inverse partner is found, both are removed. The intervening disjoint gates
are left in place; their relative order with the removed pair is irrelevant.
No gate is moved across an operation that can affect measurement statistics.

### Rotation merging

Adjacent `Rx/Ry/Rz/U1` gates on the same qubit merge as:

```
R(a) R(b) -> R(a + b)
```

A sum of exactly `0.0` removes the pair. Angles are not rounded. Non-finite
merged sums are rejected rather than materialized.

## What is not done

- No arbitrary unitary synthesis.
- No gate-set transpilation.
- No peephole rules that rely on global phase being unobservable.
- No crossing measurements, resets, barriers, or noise insertion points.
- No visual "looks shorter so it must be equivalent" claims.

## Equivalence

`check_equivalence(a, b, max_qubits)`:

1. Rejects different qubit counts as unsupported.
2. Rejects circuits with measurements or resets as unsupported.
3. Builds the full unitary by simulating every basis input with the production
   engine.
4. Compares against the other unitary up to a global phase.
5. Returns:

```rust
Equivalence::Equivalent { max_error, qubits }
Equivalence::NotEquivalent { max_error, qubits }
Equivalence::Unsupported { reason }
```

The limit is 8 qubits (a 256×256 complex matrix). Larger circuits return
`Unsupported`. The Studio displays this status verbatim. It never upgrades an
unsupported check to "equivalent".

For measured circuits, the optimizer still rewrites gate-only neighbours and
the Studio reports the equivalence check as unsupported. The conformance suite
splits measured circuits into gate-only segments and checks every segment
independently, so rewrites cannot silently cross a measurement boundary.

## Statistics

The Studio reports:

- original and optimized operation counts,
- removed operations,
- adjacent cancellations,
- commute-then-cancel removals,
- merged rotations,
- fixed-point passes,
- equivalence status and maximum error when available.

## Tests

- 100 random gate-only circuits optimize and compare equivalent.
- 60 random measured circuits preserve measurement counts and per-segment
  unitaries.
- Optimizer output is idempotent on the supported rule set.
- Measurement and barrier boundaries are verified to block cancellation.
- Rotation chains merge and zero sums remove exactly.
