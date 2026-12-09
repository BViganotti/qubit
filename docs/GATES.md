# Gates, measurement and unitarity

## Catalogue

| Name | QASM | Qubits | Parameters | Matrix / action |
|---|---|---|---:|---|
| Identity | `id` | 1 | 0 | `I` |
| Hadamard | `h` | 1 | 0 | `1/√2 [[1,1],[1,-1]]` |
| Pauli X | `x` | 1 | 0 | `[[0,1],[1,0]]` |
| Pauli Y | `y` | 1 | 0 | `[[0,-i],[i,0]]` |
| Pauli Z | `z` | 1 | 0 | `diag(1,-1)` |
| S | `s` | 1 | 0 | `diag(1,i)` |
| S† | `sdg` | 1 | 0 | `diag(1,-i)` |
| T | `t` | 1 | 0 | `diag(1,e^{iπ/4})` |
| T† | `tdg` | 1 | 0 | `diag(1,e^{-iπ/4})` |
| X rotation | `rx(θ)` | 1 | 1 | `cos(θ/2)I - i sin(θ/2)X` |
| Y rotation | `ry(θ)` | 1 | 1 | `cos(θ/2)I - i sin(θ/2)Y` |
| Z rotation | `rz(θ)` | 1 | 1 | `diag(e^{-iθ/2}, e^{iθ/2})` |
| Phase | `u1(λ)` / `p(λ)` | 1 | 1 | `diag(1,e^{iλ})` |
| U2 | `u2(φ,λ)` | 1 | 2 | `U3(π/2,φ,λ)` |
| U3 | `u3(θ,φ,λ)` | 1 | 3 | standard QASM U3 |
| CNOT | `cx` / `cnot` | 2 | 0 | controlled X |
| CZ | `cz` | 2 | 0 | controlled Z |
| CY | `cy` | 2 | 0 | controlled Y |
| SWAP | `swap` | 2 | 0 | swap two qubits |
| Fredkin | `cswap` / `fredkin` | 3 | 0 | controlled swap |
| Toffoli | `ccx` / `toffoli` | 3 | 0 | controlled-controlled X |

The parser accepts `p` as an alias for `u1`, `cnot` for `cx` and `toffoli` for
`ccx`. The writer emits canonical names.

## Qubit order

For multi-qubit gates, the qubit list order is semantic:

- `cx q[control], q[target]`
- `ccx q[control1], q[control2], q[target]`
- `cz q[a], q[b]` is symmetric
- `swap q[a], q[b]` is symmetric

`Gate::new` rejects duplicate qubits. Circuit construction rejects qubits
outside the declared width.

## Unitarity

Every gate matrix is checked with:

```
U†U ≈ I
max_error = max_ij |(U†U)_ij - I_ij|
unitary   = max_error <= 1e-9
```

The observed max error for all catalogue gates is about `2e-16`. The Studio
checks every gate used in a circuit and reports the worst error with the state
norm.

Known identities exercised by the test suite:

- `H² = X² = Y² = Z² = I`
- `S² = Z`, `T² = S`, `T⁴ = Z`
- `S S† = T T† = I`
- `Rx(π) ≈ X`, `Ry(π) ≈ Y`, `Rz(π) ≈ Z` up to global phase
- `U1(π) = Z`
- `U2(φ,λ) = U3(π/2,φ,λ)`
- `Rx(θ) Rx(-θ) = I`, likewise Ry/Rz/U1
- `U2† = U2(π-λ, π-φ)`
- `U3(θ,φ,λ)† = U3(-θ,-λ,-φ)`

## Measurement and collapse

Projective measurement is described in [SIMULATION.md](SIMULATION.md). Two
details matter for the UI:

1. probabilities are computed from the current state, not cached;
2. after a measurement the state is collapsed and renormalized, so a repeated
   measurement of the same qubit returns the same bit.

Measurement does not pretend to be deterministic. For a superposition, the
seeded RNG chooses the branch. The same seed and operation sequence replay
exactly.

## State inspection

The Studio shows:

- top amplitudes by probability, with basis string, real, imaginary, magnitude
  and probability;
- basis probability bars;
- measurement records with the pre-measurement `p₁`;
- norm and basis dimension;
- trace hash and unitarity check.

For large states, amplitude display is omitted and probability display is
limited to the top 32 entries. The response flags `probabilities_truncated`.
