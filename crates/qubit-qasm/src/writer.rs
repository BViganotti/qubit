//! Canonical QASM writer for the supported subset.

use qubit_core::{Circuit, CircuitOp};

/// Serializes a circuit to canonical OpenQASM 2.0.
///
/// The writer uses a single `q` quantum register and a single `c` classical
/// register. Gate parameters are printed with Rust's shortest round-tripping
/// `f64` representation, so parse/write/parse preserves exact parameter bits.
#[must_use]
pub fn write(circuit: &Circuit) -> String {
    let mut out = String::new();
    out.push_str("OPENQASM 2.0;\n");
    out.push_str("include \"qelib1.inc\";\n\n");
    out.push_str(&format!("qreg q[{}];\n", circuit.num_qubits()));
    if circuit.num_clbits() > 0 {
        out.push_str(&format!("creg c[{}];\n", circuit.num_clbits()));
    }
    if !circuit.ops().is_empty() {
        out.push('\n');
    }
    for op in circuit.ops() {
        match op {
            CircuitOp::Gate(gate) => {
                out.push_str(gate.kind.name());
                if !gate.params.is_empty() {
                    out.push('(');
                    for (index, parameter) in gate.params.iter().enumerate() {
                        if index > 0 {
                            out.push_str(", ");
                        }
                        out.push_str(&format_number(*parameter));
                    }
                    out.push(')');
                }
                out.push(' ');
                for (index, qubit) in gate.qubits.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format!("q[{qubit}]"));
                }
                out.push_str(";\n");
            }
            CircuitOp::Measure { qubit, cbit } => {
                out.push_str(&format!("measure q[{qubit}] -> c[{cbit}];\n"));
            }
            CircuitOp::Reset { qubit } => {
                out.push_str(&format!("reset q[{qubit}];\n"));
            }
            CircuitOp::Barrier { qubits } => {
                out.push_str("barrier ");
                for (index, qubit) in qubits.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format!("q[{qubit}]"));
                }
                out.push_str(";\n");
            }
        }
    }
    out
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use qubit_core::GateKind;

    #[test]
    fn writes_header_for_empty_circuit() {
        let circuit = Circuit::new(3, 0).unwrap();
        let text = write(&circuit);
        assert!(text.contains("OPENQASM 2.0;"));
        assert!(text.contains("qreg q[3];"));
        assert!(!text.contains("creg"));
        assert_eq!(parse(&text).unwrap(), circuit);
    }

    #[test]
    fn writes_classical_register_when_present() {
        let circuit = Circuit::new(1, 2).unwrap();
        let text = write(&circuit);
        assert!(text.contains("creg c[2];"));
        assert_eq!(parse(&text).unwrap(), circuit);
    }

    #[test]
    fn roundtrips_gates_parameters_and_measurements() {
        let mut circuit = Circuit::new(3, 2).unwrap();
        circuit.add_gate(GateKind::H, vec![0], vec![]).unwrap();
        circuit
            .add_gate(GateKind::Rx, vec![1], vec![0.123_456_789_012_345])
            .unwrap();
        circuit
            .add_gate(GateKind::U3, vec![2], vec![0.1, -0.2, std::f64::consts::TAU])
            .unwrap();
        circuit.add_gate(GateKind::Cx, vec![0, 1], vec![]).unwrap();
        circuit.add_gate(GateKind::Ccx, vec![0, 1, 2], vec![]).unwrap();
        circuit.add_gate(GateKind::Cz, vec![1, 2], vec![]).unwrap();
        circuit.add_gate(GateKind::Swap, vec![0, 2], vec![]).unwrap();
        circuit.add_barrier(vec![0, 1, 2]).unwrap();
        circuit.add_measure(0, 0).unwrap();
        circuit.add_reset(1).unwrap();
        let text = write(&circuit);
        let parsed = parse(&text).unwrap();
        assert_eq!(parsed, circuit);
        assert!(text.contains("rx(0.123456789012345) q[1];"));
        assert!(text.contains("measure q[0] -> c[0];"));
        assert!(text.contains("reset q[1];"));
        assert!(text.contains("barrier q[0], q[1], q[2];"));
    }

    #[test]
    fn zero_and_negative_parameters_roundtrip() {
        let mut circuit = Circuit::new(1, 0).unwrap();
        circuit.add_gate(GateKind::Ry, vec![0], vec![-1.5]).unwrap();
        circuit.add_gate(GateKind::U1, vec![0], vec![0.0]).unwrap();
        let text = write(&circuit);
        let parsed = parse(&text).unwrap();
        assert_eq!(parsed, circuit);
        assert!(text.contains("ry(-1.5)"));
        assert!(text.contains("u1(0)"));
    }

    #[test]
    fn writes_fixed_point_format_precision() {
        assert_eq!(format_number(0.0), "0");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(1.25), "1.25");
    }

    #[test]
    fn roundtrip_preserves_operation_labels() {
        let mut circuit = Circuit::new(2, 1).unwrap();
        circuit.add_gate(GateKind::H, vec![1], vec![]).unwrap();
        circuit.add_measure(1, 0).unwrap();
        let a = write(&circuit);
        let b = write(&parse(&a).unwrap());
        assert_eq!(a, b);
    }
}
