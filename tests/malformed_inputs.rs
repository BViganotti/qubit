//! Malformed-input hardening.
//!
//! 1,000 malformed/mutated QASM programs must return a typed error or a valid
//! bounded circuit without ever panicking. JSON and HTTP parsers get their own
//! randomized malformed corpora in the same style.

use qubit_core::{Rng, SimulationOptions, simulate};
use qubit_qasm::{Limits, parse_with_limits, write};

const ALPHABET: &[u8] = b"OPENQASM2.0;qregcreg[]()+-*/^,<>\"' \n\tqhcxyzsdgtrlu123456789pi_";

fn random_bytes(rng: &mut Rng, max_len: usize) -> Vec<u8> {
    let len = rng.next_below(max_len as u64 + 1) as usize;
    (0..len)
        .map(|_| ALPHABET[rng.next_below(ALPHABET.len() as u64) as usize])
        .collect()
}

fn small_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_input = 4096;
    limits.max_tokens = 4096;
    limits.max_ops = 32;
    limits.max_qubits = 6;
    limits.max_clbits = 6;
    limits.max_expr_depth = 16;
    limits.max_registers = 8;
    limits
}

fn mutate(base: &str, rng: &mut Rng) -> String {
    let mut bytes = base.as_bytes().to_vec();
    let edits = 1 + rng.next_below(4) as usize;
    for _ in 0..edits {
        let operation = rng.next_below(4);
        let position = if bytes.is_empty() {
            0
        } else {
            rng.next_below(bytes.len() as u64) as usize
        };
        match operation {
            0 if !bytes.is_empty() => {
                bytes[position] = ALPHABET[rng.next_below(ALPHABET.len() as u64) as usize];
            }
            1 => {
                bytes.insert(
                    position.min(bytes.len()),
                    ALPHABET[rng.next_below(ALPHABET.len() as u64) as usize],
                );
            }
            2 if !bytes.is_empty() => {
                bytes.remove(position.min(bytes.len() - 1));
            }
            _ => {
                let keep = if bytes.is_empty() {
                    0
                } else {
                    rng.next_below(bytes.len() as u64 + 1) as usize
                };
                bytes.truncate(keep);
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn one_thousand_malformed_qasm_inputs_fail_without_panicking() {
    let bases = [
        "OPENQASM 2.0; qreg q[2]; creg c[2]; h q[0]; cx q[0], q[1]; measure q -> c;",
        "OPENQASM 2.0; qreg q[1]; rx(pi/2) q[0];",
        "OPENQASM 2.0; include \"qelib1.inc\"; qreg q[3]; ccx q[0], q[1], q[2];",
        "OPENQASM 2.0; qreg q[2]; barrier q; reset q[0];",
    ];
    let mut rng = Rng::new(0xBAD_5EED);
    let limits = small_limits();
    for case in 0..1000u64 {
        let source = if case % 2 == 0 {
            String::from_utf8_lossy(&random_bytes(&mut rng, 220)).into_owned()
        } else {
            let base = bases[(case as usize) % bases.len()];
            mutate(base, &mut rng)
        };
        let result = parse_with_limits(&source, &limits);
        if let Ok(circuit) = result {
            let canonical = write(&circuit);
            let reparsed = parse_with_limits(&canonical, &limits)
                .unwrap_or_else(|error| panic!("case {case} writer output failed: {error}\n{canonical}"));
            assert_eq!(circuit, reparsed, "case {case}");
            let _ = simulate(
                &circuit,
                &SimulationOptions {
                    seed: case,
                    record_steps: true,
                    max_steps: 4,
                    ..SimulationOptions::default()
                },
            );
        }
    }
}

#[test]
fn random_json_inputs_fail_without_panicking() {
    let mut rng = Rng::new(0xBAD_7007);
    for _ in 0..500 {
        let bytes = random_bytes(&mut rng, 300);
        let text = String::from_utf8_lossy(&bytes);
        let _ = qubit_studio::json::parse(&text);
        let _ = qubit_studio::json::parse_bytes(&bytes);
    }
}

#[test]
fn random_http_inputs_fail_without_panicking() {
    let mut rng = Rng::new(0xBAD_8008);
    for _ in 0..500 {
        let bytes = random_bytes(&mut rng, 300);
        let _ = qubit_studio::http::parse_request(&bytes);
    }
}

#[test]
fn truncated_valid_qasm_never_panics() {
    let source = "OPENQASM 2.0; include \"qelib1.inc\"; qreg q[3]; creg c[3]; h q[0]; cx q[0], q[1]; rx(pi/2) q[2]; barrier q; measure q -> c;";
    let limits = small_limits();
    for length in 0..=source.len() {
        let prefix = &source[..length];
        let _ = parse_with_limits(prefix, &limits);
    }
    for length in 0..=source.len() {
        let suffix = &source[length..];
        let _ = parse_with_limits(suffix, &limits);
    }
}

#[test]
fn oversized_inputs_are_rejected_before_real_work() {
    let large = " ".repeat(5000) + "OPENQASM 2.0; qreg q[1];";
    assert!(parse_with_limits(&large, &small_limits()).is_err());
    let many = "h q[0];".repeat(1000);
    assert!(parse_with_limits(&many, &small_limits()).is_err());
    let deep = format!(
        "OPENQASM 2.0; qreg q[1]; rx({}{}1{}) q[0];",
        "(".repeat(50),
        "",
        ")".repeat(50)
    );
    assert!(parse_with_limits(&deep, &small_limits()).is_err());
}
