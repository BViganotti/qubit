# HTTP API

All endpoints are served on the authenticated loopback Studio. Send the token
as `X-Qubit-Token`, `?token=`, or the `qubit_token` cookie. Errors have the
shape:

```json
{"ok": false, "error": "message", "kind": "qasm", "status": 400}
```

`kind` is one of `request`, `qasm`, `noise`, `simulation`, `optimizer`,
`limit` or `internal`.

## GET `/api/health`

```json
{
  "ok": true,
  "name": "qubit-studio",
  "version": "0.1.0",
  "uptime_ms": 1234,
  "limits": {
    "qubits": 20,
    "core_ops": 4096,
    "shots": 100000,
    "trace_steps": 512,
    "body_bytes": 2097152
  },
  "features": ["statevector", "gates", "measurement", "noise", "qasm",
               "optimizer", "unitarity", "traces", "sse"]
}
```

## GET `/api/examples`

```json
{"ok": true, "examples": [
  {"id": "bell", "name": "Bell pair", "description": "...", "qasm": "OPENQASM 2.0; ..."}
]}
```

## POST `/api/validate`

Request:

```json
{"qasm": "OPENQASM 2.0; qreg q[2]; creg c[2]; h q[0]; cx q[0],q[1]; measure q -> c;"}
```

Response:

```json
{
  "ok": true,
  "qasm": "canonical QASM",
  "circuit": {
    "num_qubits": 2,
    "num_clbits": 2,
    "ops": 4,
    "gates": 2,
    "measurements": 2,
    "has_measurements": true,
    "histogram_width": 2
  },
  "operations": [
    {"type": "gate", "kind": "h", "qubits": [0], "params": [], "label": "h"},
    {"type": "measure", "qubit": 0, "cbit": 0, "label": "measure q[0] -> c[0]"}
  ]
}
```

`operations` is what the composer uses to reconstruct an editable circuit.
Barriers, resets and all gate parameters are included.

## POST `/api/format`

Request `{"qasm": "..."}`; response `{"ok": true, "qasm": "canonical..."}`.

## POST `/api/simulate`

Request:

```json
{
  "qasm": "OPENQASM 2.0; qreg q[2]; creg c[2]; h q[0]; cx q[0],q[1]; measure q -> c;",
  "shots": 1024,
  "seed": 7,
  "trace": true,
  "max_steps": 128,
  "noise": [
    {"channel": "bit_flip", "probability": 0.02, "qubits": [0, 1]}
  ]
}
```

- `shots` 1..100000 (default 1024).
- `seed` number or decimal string; default 7.
- `trace` captures step snapshots (default false).
- `max_steps` 1..128.
- `noise` is optional. Without `after_op`/`qubit`, an entry expands to the
  selected qubits after every gate touching them. With `after_op` and `qubit`,
  it is a single insertion.

Response fields:

```json
{
  "ok": true,
  "seed": 7,
  "shots": 1024,
  "circuit": { "...": "as in validate" },
  "stats": {
    "state_norm": 1.0,
    "trace_hash": "edca139d867f16d7",
    "elapsed_ms": 0.43,
    "seed": 7,
    "shots": 1024,
    "unitarity_checked": 2,
    "unitarity_max_error": 2.2e-16,
    "unitary": true,
    "probabilities_truncated": false,
    "steps_truncated": false,
    "steps": 4
  },
  "probabilities": [
    {"index": 0, "bits": "00", "p": 1.0}
  ],
  "histogram": {
    "total": 1024,
    "distinct": 2,
    "width": 2,
    "truncated": false,
    "entries": [
      {"key": "0", "bits": "00", "count": 510, "p": 0.498}
    ]
  },
  "measurements": [
    {"qubit": 0, "value": 0, "probability_one": 0.5}
  ],
  "classical": [0, 0],
  "amplitudes": [[1.0, 0.0], [0.0, 0.0]],
  "steps": [
    {
      "index": 0,
      "operation": "h",
      "kind": "gate",
      "norm": 1.0,
      "classical": [0, 0],
      "hash": "e319...",
      "amplitudes": [[0.707, 0.0], [0.707, 0.0]],
      "probabilities": [0.5, 0.5]
    }
  ],
  "noise": {
    "events": 2,
    "records": [
      {"after_op": 0, "qubit": 0, "channel": "bit_flip",
       "configured_probability": 0.02, "branch": 0, "branch_probability": 0.98}
    ],
    "by_channel": {"bit_flip": 2},
    "trace_preserving": true
  },
  "limits": {"amplitude_qubits": 6, "probability_qubits": 10, "max_steps": 128}
}
```

`amplitudes` are present only for up to 8 qubits. Probabilities are full up to
10 qubits; above that the top 32 are returned and `probabilities_truncated` is
true. Histogram entries are capped at 256 and flagged `truncated`.

The backend rejects very large shot/qubit requests with HTTP 413 before doing
unbounded work.

## POST `/api/trace`

Same body as simulate, but trace capture is forced. This is what the step slider
uses. The response is the same shape with `steps` always present (possibly
capped or truncated for wide states).

## POST `/api/optimize`

Request:

```json
{"qasm": "OPENQASM 2.0; qreg q[1]; h q[0]; h q[0];", "passes": 16, "equiv_qubits": 8}
```

Response:

```json
{
  "ok": true,
  "qasm": "OPENQASM 2.0;\n...",
  "changed": true,
  "stats": {
    "original_ops": 2, "optimized_ops": 0, "removed": 2,
    "cancelled": 2, "commuted": 0, "merged": 0,
    "merged_removed": 0, "passes": 1
  },
  "equivalence": {"status": "equivalent", "max_error": 0.0, "qubits": 1},
  "before": {"num_qubits": 1, "num_clbits": 0, "...": "..."},
  "after": {"num_qubits": 1, "num_clbits": 0, "...": "..."}
}
```

Equivalence is `unsupported` for measured circuits, circuits over 8 qubits, or
different widths. It is never fabricated.

## POST `/api/jobs`

Request is the same as `/api/simulate`; `trace` is forced on for the job path.

```json
{"ok": true, "id": "a3f1...", "events": "/api/events"}
```

A worker thread runs the simulation and stores events. Up to 64 jobs and 512
events per job are retained. HTTP 429 is returned when the job store is full.

## GET `/api/events?id=...`

Server-Sent Events. Each message is a single `data:` JSON line:

```
data: {"type":"progress","stage":"queued","percent":5}

data: {"type":"progress","stage":"simulating","percent":25}

data: {"type":"result","result": { "...simulate response..." }}

data: {"type":"done","ok":true}
```

On failure:

```
data: {"type":"error","kind":"qasm","error":"..."}
data: {"type":"done","ok":false}
```

The stream closes after done or after 60 seconds. Unknown/expired job ids
produce a final `error` event.

## Static routes

- `GET /`, `/index.html` — Studio page, plants the auth cookie.
- `GET /style.css` — embedded CSS.
- `GET /app.js` — embedded JS.
- `GET /favicon.svg` — embedded SVG.
- `HEAD` is supported for static assets.

All require authentication. Unknown routes return 404. Known routes with the
wrong method return 405.
