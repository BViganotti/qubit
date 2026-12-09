# Qubit examples

Every circuit here is valid for the bounded OpenQASM 2.0 subset accepted by
Qubit and is exercised by `tests/examples.rs`.

| File | What it demonstrates | Expected result |
|---|---|---|
| `bell.qasm` | Entanglement and correlated measurement | `00` or `11` |
| `ghz.qasm` | Three-qubit GHZ state | `000` or `111` |
| `grover2.qasm` | One Grover iteration marks `\|11>` | `11` |
| `toffoli.qasm` | Toffoli fan-out | `111` |
| `rotation_lab.qasm` | Continuous single-qubit rotations | variable |
| `phase_kickback.qasm` | Controlled-phase interference | correlated pattern |
| `deutsch.qasm` | Deutsch's algorithm for `f(x)=x` | `1` |
| `bernstein_vazirani.qasm` | Secret string `101` | `101` |

## Run an example

Build the Studio, open the printed URL, choose an example from the selector and
press **Run**. The QASM tab can load any of these files directly.

There is no CLI mode. The library and the headless API are available for tests
and tooling:

```rust
let circuit = qubit_qasm::parse(include_str!("examples/bell.qasm"))?;
let result = qubit_core::run_shots(&circuit, 1024, 7)?;
```
