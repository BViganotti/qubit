# Design notes

These are the decisions that shaped Qubit, including alternatives that were
rejected because they would weaken soundness or violate the constraints.

## Dense statevector, not a quantum-library wrapper

A dense `Vec<Complex>` is enough for 20 qubits and makes every invariant easy to
test. Wrapping an external library would violate the no-external-quantum-oracle
rule and make unitarity claims depend on code we cannot inspect. Tensor
networks would extend reach but complicate measurement and trace semantics for
v1.

## Little-endian basis

Qubit 0 as the least significant bit makes `index & (1 << qubit)` trivial and
matches how the simulator loops over amplitudes. The cost is that printed basis
strings read left-to-right by qubit number while integer keys treat qubit 0 as
the low bit. This is documented in every relevant table and used consistently by
the writer, UI and histogram.

## Gate matrices owned by the core

The parser does not know matrix values. It only knows names, arity and parameter
counts. That keeps QASM text from silently defining semantics and lets the
unitariy checker operate on the same matrices the simulator uses.

## Projective measurement with explicit seeds

A deterministic RNG is necessary for replayable traces. A cryptographic RNG
would make debugging and tests harder without helping a local simulator.
Measurement uses normalized branch probabilities and clamps near-certain
branches to avoid sampling a zero-norm collapse due to floating-point drift.

## Noise as trajectories, not fake perturbation

Applying "flip a bit with probability p" directly to amplitudes would not be a
quantum channel. Kraus operators plus branch sampling give correct ensemble
behavior and a measurable trace-preservation invariant. Full density matrices
are out of scope, but 2×2 exact diagnostics let tests check the channel itself.

## Conservative optimizer

The optimizer only performs rules with a local proof:

- inverse cancellation;
- commuting past gates on disjoint qubits;
- adding rotation angles.

Anything more aggressive needs a synthesis/equivalence engine. Instead of
guessing, Qubit checks the full unitary for small circuits and reports
`unsupported` elsewhere. UI status text always distinguishes "equivalent" from
"not checked".

## Bounded parsers everywhere

Every parser is a place where a malicious or accidental input can allocate or
recurse. The JSON, HTTP and QASM parsers all carry explicit limits and return
typed errors. Duplicate JSON keys are rejected rather than silently taking the
last value, which avoids request-smuggling ambiguity. QASM rejects ambiguous
mixed broadcast shapes.

## Own HTTP server

The Studio needs static assets, a few JSON endpoints and SSE. A tiny HTTP/1.1
server is enough; it avoids a framework dependency and keeps request handling
auditable. It intentionally supports one request per connection, no TLS, no
chunked bodies and no pipelining. It binds loopback only.

## Embedded assets, no build step

`include_str!` keeps the binary self-contained and removes npm from the runtime.
The JS is a single deferred file with manual DOM work; there is no framework,
bundler or external font. This makes the product runnable offline and the
supply chain small.

## Bounded jobs and traces

SSE is useful for progress and final results, but unbounded job retention would
be a memory leak. Jobs are capped, events per job are capped and finished jobs
expire. Trace snapshots are likewise capped by width and step count. The UI
shows "truncated" rather than pretending the trace is complete.

## Error handling philosophy

Public fallible APIs return `Result`. Panics are reserved for test assertions
and impossible internal states. Malformed user input is never allowed to reach
an `unwrap` on user-controlled data. When a feature exceeds a limit, the answer
is a typed limit error, not a silent approximation.

## What was deliberately not built

- A database or persistence layer.
- A CRDT/collaboration model.
- Crash analysis or observability integrations.
- A terminal UI or CLI-first workflow.
- Real hardware backends.
- A fake density-matrix backend for many qubits.
- A CI workflow (explicitly disallowed).
