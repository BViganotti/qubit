# QASM subset

Qubit implements a deliberately bounded subset of OpenQASM 2.0. It is not a
full OpenQASM implementation, and unsupported constructs fail with a typed
error instead of being ignored.

## Grammar accepted

```
program     := "OPENQASM" "2.0" ";" include* declaration* statement*
include     := 'include' "qelib1.inc" ";"
declaration := ("qreg" | "creg") IDENT "[" INTEGER "]" ";"
statement   := gate | measure | reset | barrier
gate        := IDENT params? argument ("," argument)* ";"
params      := "(" expression ("," expression)* ")"
argument    := IDENT ("[" INTEGER "]")?
measure     := "measure" argument "->" argument ";"
reset       := "reset" argument ";"
barrier     := "barrier" argument ("," argument)* ";"
```

Comments `// ...` and `/* ... */` are accepted. Strings support the standard
escapes.

## Declarations

- `qreg` and `creg` must precede operations.
- Names are unique across both register kinds.
- Register sizes are positive integers.
- Total qubits are capped at 20 in the core (the Studio composer uses 8).
- Total classical bits are capped at 64.

Registers resolve to numeric offsets. `qreg a[2]; qreg b[2];` means `a[0]=0`,
`a[1]=1`, `b[0]=2`, `b[1]=3`.

## Whole-register broadcast

- `h q;` applies H to every qubit in `q`.
- `cx a, b;` requires `a` and `b` to be whole registers of equal size and
  applies CNOT elementwise.
- `measure q -> c;` requires equal-size whole registers and maps them in order.
- Mixing an indexed operand with a whole-register operand is rejected for gates
  and measurements. This keeps expansion unambiguous.
- `barrier q[0], q;` collects unique qubits in listed order.

## Expressions

Angle expressions support:

- decimal and scientific literals,
- `pi`,
- `+ - * / ^`,
- unary signs,
- parentheses,
- `sin`, `cos`, `tan`, `exp`, `ln`, `sqrt`.

The evaluator is recursive descent with a depth limit (default 32). Division by
zero, unknown identifiers, non-finite results and malformed parentheses are
errors. `^` is right-associative. Examples:

```
rx(pi/2) q[0];
ry(-2*pi/5) q[1];
u3(0.1, sin(pi/2), sqrt(4)) q[0];
```

## Measurement and reset

```
measure q[0] -> c[0];
measure q -> c;
reset q[2];
reset q;
```

The parser checks that the source is a `qreg` and the destination is a `creg`.
Index bounds are checked at parse time.

## Gates

The parser accepts all gates listed in [GATES.md](GATES.md), including aliases
`p`, `cnot` and `toffoli`. Gate parameter counts and qubit arities are checked
before adding operations. Duplicate qubits in one gate are rejected by the
circuit model.

## Writer

`write(&circuit)` produces canonical QASM:

- header and `qelib1.inc` include,
- one `qreg q[n]`,
- one `creg c[m]` when `m > 0`,
- operation lines in circuit order,
- shortest round-tripping `f64` formatting for parameters.

Parsing the writer output yields an equal circuit. The conformance suite checks
this over 100 random circuits, including measurements, resets and barriers.

## Hard limits

| Limit | Default |
|---|---:|
| Source bytes | 262,144 |
| Tokens | 100,000 |
| Operations | 4,096 |
| Qubits | 20 |
| Classical bits | 64 |
| Expression depth | 32 |
| Registers | 64 |

The lexer also enforces absolute maxima of 1 MiB and 200,000 tokens if a caller
raises the default limits.

## Unsupported

- `gate` and `opaque` definitions.
- `if`, loops and classical control flow.
- OpenQASM 3 syntax.
- Arbitrary includes (`qelib1.inc` only).
- Chunked or nested language constructs beyond the grammar above.

These return `QasmError::Unsupported` or a specific syntax error with a byte
position. They are never silently dropped.

## Errors

Errors are typed (`QasmError`) and implement `Display`. Examples:

- input/token/operation limits,
- unexpected character, unterminated string/comment,
- invalid number or register size,
- unknown gate/register,
- qubit out of range,
- register shape mismatch,
- expression too deep,
- invalid version.

The Studio maps them to HTTP 400 with `kind: "qasm"` and the message.
