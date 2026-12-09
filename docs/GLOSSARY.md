# Glossary

- **Amplitude** — complex coefficient of one computational basis state.
- **Basis state** — a single computational configuration such as `|101>`, stored
  at its integer index in the statevector.
- **Bell state** — maximally entangled two-qubit state `(|00> + |11>)/√2`.
- **Bloch vector** — `[x,y,z]` coordinates of a single-qubit state.
- **Check** — the Studio's soundness section: unitarity, norm, hash and limits.
- **Clbit** — classical bit produced by measurement.
- **CNOT / CX** — controlled-X gate.
- **Coherence** — off-diagonal magnitude of a density matrix, `2|rho01|`.
- **Composer** — the clickable circuit grid in the Studio.
- **CSWAP / Fredkin** — controlled swap of two target qubits.
- **Density matrix** — mixed-state description `rho`; Qubit supports 2×2 reduced
  states only.
- **Depolarizing channel** — uniform Pauli error channel with total probability
  `p`.
- **Deterministic seed** — explicit 64-bit input to SplitMix64; same seed and
  operation sequence replay exactly.
- **Equivalence** — two circuits' full unitaries compare equal up to global
  phase, within tolerance, for at most 8 qubits.
- **Fredkin** — see CSWAP.
- **GHZ state** — multi-qubit `(|00…0> + |11…1>)/√2`.
- **Global phase** — unobservable scalar `e^{iφ}` multiplying a whole state.
- **Histogram** — counts of classical outcomes over independent shots.
- **Kraus operator** — one operator `K_i` in a channel decomposition
  `rho -> Σ K_i rho K_i†`.
- **Little-endian basis** — qubit 0 is the least significant index bit.
- **Measurement** — projective collapse of a qubit into 0 or 1.
- **Noise event** — insertion of a channel after a specific operation and on a
  specific qubit.
- **Normalization** — `Σ |amplitude|² = 1`.
- **OpenQASM** — text circuit format; Qubit supports a bounded 2.0 subset.
- **Optimizer** — cancellation, disjoint commutation and rotation merging.
- **Purity** — `Tr(rho²)`; 1 for a pure state, `1/2` for a maximally mixed qubit.
- **QASM** — see OpenQASM.
- **Qubit** — the unit of quantum information; also the product name.
- **Reset** — measure a qubit and flip it if needed so it ends in `|0>`.
- **Shot** — one independent full-circuit simulation.
- **SSE** — Server-Sent Events; the Studio streams job progress and results.
- **Statevector** — dense vector of `2^n` complex amplitudes.
- **Toffoli / CCX** — controlled-controlled-X gate.
- **Trace** — ordered step snapshots and a chained hash for a simulation.
- **Trace preservation** — `Σ K_i†K_i = I`; no probability is lost by a channel.
- **Unitarity** — `U†U = I`; preserves inner products and norm.
- **U3** — general single-qubit gate with three angles.
