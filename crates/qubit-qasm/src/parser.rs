//! Bounded recursive-descent parser for the supported OpenQASM 2.0 subset.
//!
//! Supported: `OPENQASM 2.0`, `include "qelib1.inc"`, `qreg`, `creg`, standard
//! gates with angle expressions, whole-register broadcasts, `measure`, `reset`
//! and `barrier`. Gate definitions, conditionals, opaque declarations and
//! OpenQASM 3 features are rejected with typed errors rather than ignored.

use crate::error::QasmError;
use crate::expr::evaluate;
use crate::lexer::{Token, TokenKind, tokenize};
use qubit_core::circuit::{MAX_CLBITS, MAX_OPS};
use qubit_core::{Circuit, CircuitOp, GateKind, MAX_QUBITS};
use std::collections::BTreeMap;

/// Parser resource limits.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Maximum source bytes.
    pub max_input: usize,
    /// Maximum tokens.
    pub max_tokens: usize,
    /// Maximum circuit operations.
    pub max_ops: usize,
    /// Maximum qubits.
    pub max_qubits: usize,
    /// Maximum classical bits.
    pub max_clbits: usize,
    /// Maximum expression recursion.
    pub max_expr_depth: usize,
    /// Maximum register declarations.
    pub max_registers: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input: 262_144,
            max_tokens: 100_000,
            max_ops: MAX_OPS,
            max_qubits: MAX_QUBITS,
            max_clbits: MAX_CLBITS,
            max_expr_depth: 32,
            max_registers: 64,
        }
    }
}

impl Limits {
    fn sanitized(mut self) -> Self {
        self.max_input = self.max_input.clamp(1, 1_048_576);
        self.max_tokens = self.max_tokens.clamp(1, 200_000);
        self.max_ops = self.max_ops.clamp(1, MAX_OPS);
        self.max_qubits = self.max_qubits.clamp(1, MAX_QUBITS);
        self.max_clbits = self.max_clbits.clamp(0, MAX_CLBITS);
        self.max_expr_depth = self.max_expr_depth.clamp(1, 256);
        self.max_registers = self.max_registers.clamp(1, 256);
        self
    }
}

/// Parses a QASM program with default limits.
pub fn parse(source: &str) -> Result<Circuit, QasmError> {
    parse_with_limits(source, &Limits::default())
}

/// Parses a QASM program with explicit limits.
pub fn parse_with_limits(source: &str, limits: &Limits) -> Result<Circuit, QasmError> {
    let limits = limits.clone().sanitized();
    let tokens = tokenize(source, limits.max_input, limits.max_tokens)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        limits,
        registers: BTreeMap::new(),
        num_qubits: 0,
        num_clbits: 0,
        circuit: None,
        seen_operation: false,
    };
    parser.header()?;
    parser.include()?;
    loop {
        let token = parser
            .tokens
            .get(parser.pos)
            .cloned()
            .unwrap_or(Token {
                kind: TokenKind::Eof,
                pos: 0,
            });
        match token.kind {
            TokenKind::Eof => break,
            TokenKind::Ident(ref name) if name == "qreg" || name == "creg" => {
                if parser.seen_operation {
                    return Err(QasmError::InvalidProgram(
                        "register declarations must precede operations",
                    ));
                }
                if name == "qreg" {
                    parser.pos += 1;
                    parser.declare_quantum()?;
                } else {
                    parser.pos += 1;
                    parser.declare_classical()?;
                }
            }
            TokenKind::Ident(ref name) if name == "include" => {
                return Err(QasmError::InvalidProgram("include must precede registers"));
            }
            TokenKind::Ident(_) => {
                parser.seen_operation = true;
                parser.operation()?;
            }
            other => {
                return Err(QasmError::UnexpectedToken {
                    expected: "statement",
                    found: other.describe(),
                    pos: token.pos,
                });
            }
        }
    }
    if parser.num_qubits == 0 {
        return Err(QasmError::InvalidProgram("no qreg declared"));
    }
    parser.finish()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegisterKind {
    Quantum,
    Classical,
}

#[derive(Clone, Copy, Debug)]
struct Register {
    start: usize,
    size: usize,
    kind: RegisterKind,
}

#[derive(Clone, Debug)]
struct RegisterRef {
    name: String,
    index: Option<usize>,
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    limits: Limits,
    registers: BTreeMap<String, Register>,
    num_qubits: usize,
    num_clbits: usize,
    circuit: Option<Circuit>,
    seen_operation: bool,
}

impl Parser {
    fn header(&mut self) -> Result<(), QasmError> {
        let (keyword, pos) = self.expect_ident("OPENQASM")?;
        if keyword != "OPENQASM" {
            return Err(QasmError::UnexpectedToken {
                expected: "OPENQASM",
                found: format!("identifier {keyword:?}"),
                pos,
            });
        }
        let version_token = self.next_token()?;
        let version = match version_token.kind {
            TokenKind::Number(value) => value,
            other => {
                return Err(QasmError::UnexpectedToken {
                    expected: "version number",
                    found: other.describe(),
                    pos: version_token.pos,
                });
            }
        };
        if (version - 2.0).abs() > 1e-12 {
            return Err(QasmError::InvalidVersion(format!("{version}")));
        }
        self.expect_symbol(';')?;
        Ok(())
    }

    fn include(&mut self) -> Result<(), QasmError> {
        if !self.peek_ident_is("include") {
            return Ok(());
        }
        self.pos += 1;
        let token = self.next_token()?;
        let name = match token.kind {
            TokenKind::Str(name) => name,
            other => {
                return Err(QasmError::UnexpectedToken {
                    expected: "include string",
                    found: other.describe(),
                    pos: token.pos,
                });
            }
        };
        if name != "qelib1.inc" {
            return Err(QasmError::Unsupported("only qelib1.inc is available"));
        }
        self.expect_symbol(';')?;
        Ok(())
    }

    fn declare_quantum(&mut self) -> Result<(), QasmError> {
        let (name, _pos) = self.next_ident_token()?;
        let size = self.size_literal("qreg")?;
        self.expect_symbol(';')?;
        self.insert_register(name, size, RegisterKind::Quantum)
    }

    fn declare_classical(&mut self) -> Result<(), QasmError> {
        let (name, _pos) = self.next_ident_token()?;
        let size = self.size_literal("creg")?;
        self.expect_symbol(';')?;
        self.insert_register(name, size, RegisterKind::Classical)
    }

    fn insert_register(
        &mut self,
        name: String,
        size: usize,
        kind: RegisterKind,
    ) -> Result<(), QasmError> {
        if self.registers.contains_key(&name) {
            return Err(QasmError::DuplicateRegister(name));
        }
        if self.registers.len() >= self.limits.max_registers {
            return Err(QasmError::InvalidProgram("too many registers"));
        }
        if size == 0 {
            return Err(QasmError::InvalidRegister {
                name,
                detail: "register size must be positive",
            });
        }
        let start = match kind {
            RegisterKind::Quantum => self.num_qubits,
            RegisterKind::Classical => self.num_clbits,
        };
        let max = match kind {
            RegisterKind::Quantum => self.limits.max_qubits,
            RegisterKind::Classical => self.limits.max_clbits,
        };
        let total = match kind {
            RegisterKind::Quantum => &mut self.num_qubits,
            RegisterKind::Classical => &mut self.num_clbits,
        };
        if size > max.saturating_sub(*total) {
            return Err(QasmError::InvalidRegister {
                name,
                detail: "register exceeds configured total",
            });
        }
        *total += size;
        self.registers.insert(
            name,
            Register {
                start,
                size,
                kind,
            },
        );
        Ok(())
    }

    fn size_literal(&mut self, what: &'static str) -> Result<usize, QasmError> {
        self.expect_symbol('[')?;
        let token = self.next_token()?;
        let size = match token.kind {
            TokenKind::Number(value)
                if value >= 1.0 && value.fract() == 0.0 && value <= 1_000_000.0 =>
            {
                value as usize
            }
            _ => {
                return Err(QasmError::InvalidRegister {
                    name: what.to_owned(),
                    detail: "size must be a positive integer",
                });
            }
        };
        self.expect_symbol(']')?;
        Ok(size)
    }

    fn operation(&mut self) -> Result<(), QasmError> {
        let (name, _pos) = self.next_ident_token()?;
        match name.as_str() {
            "measure" => self.measure_operation(),
            "reset" => self.reset_operation(),
            "barrier" => self.barrier_operation(),
            "gate" | "opaque" | "if" | "while" | "for" | "return" => {
                Err(QasmError::Unsupported("gate definitions and control flow"))
            }
            _ => self.gate_operation(&name),
        }
    }

    fn gate_operation(&mut self, name: &str) -> Result<(), QasmError> {
        let kind = GateKind::from_name(name).ok_or_else(|| QasmError::UnknownGate(name.to_owned()))?;
        let mut params = Vec::new();
        if self.peek_is_symbol('(') {
            self.pos += 1;
            if self.peek_is_symbol(')') {
                self.pos += 1;
            } else {
                loop {
                    let (value, next) = evaluate(&self.tokens, self.pos, self.limits.max_expr_depth)?;
                    self.pos = next;
                    params.push(value);
                    if self.peek_is_symbol(',') {
                        self.pos += 1;
                        continue;
                    }
                    self.expect_symbol(')')?;
                    break;
                }
            }
        }
        if params.len() != kind.param_count() {
            return Err(QasmError::InvalidProgram("gate parameter count mismatch"));
        }
        let mut refs = vec![self.register_ref()?];
        while self.peek_is_symbol(',') {
            self.pos += 1;
            refs.push(self.register_ref()?);
        }
        self.expect_symbol(';')?;
        if refs.len() != kind.arity() {
            return Err(QasmError::InvalidProgram("gate qubit count mismatch"));
        }
        let resolved: Vec<Vec<usize>> = refs
            .iter()
            .map(|reference| self.resolve(reference, RegisterKind::Quantum))
            .collect::<Result<_, _>>()?;
        let all_indexed = refs.iter().all(|reference| reference.index.is_some());
        let all_whole = refs.iter().all(|reference| reference.index.is_none());
        let circuit = self.ensure_circuit()?;
        if kind.arity() == 1 {
            for qubit in &resolved[0] {
                circuit.add_gate(kind, vec![*qubit], params.clone())?;
            }
        } else if all_whole {
            let size = resolved[0].len();
            if resolved.iter().any(|list| list.len() != size) {
                return Err(QasmError::RegisterMismatch {
                    detail: "broadcast registers must have equal size",
                });
            }
            for index in 0..size {
                let qubits = resolved.iter().map(|list| list[index]).collect();
                circuit.add_gate(kind, qubits, params.clone())?;
            }
        } else if all_indexed {
            circuit.add_gate(kind, resolved.iter().map(|list| list[0]).collect(), params)?;
        } else {
            return Err(QasmError::RegisterMismatch {
                detail: "cannot mix indexed and whole-register operands",
            });
        }
        Ok(())
    }

    fn measure_operation(&mut self) -> Result<(), QasmError> {
        let qubit_ref = self.register_ref()?;
        let arrow = self.next_token()?;
        if arrow.kind != TokenKind::Arrow {
            return Err(QasmError::UnexpectedToken {
                expected: "->",
                found: arrow.kind.describe(),
                pos: arrow.pos,
            });
        }
        let clbit_ref = self.register_ref()?;
        self.expect_symbol(';')?;
        let qubits = self.resolve(&qubit_ref, RegisterKind::Quantum)?;
        let clbits = self.resolve(&clbit_ref, RegisterKind::Classical)?;
        let circuit = self.ensure_circuit()?;
        if qubit_ref.index.is_some() && clbit_ref.index.is_some() {
            circuit.add_measure(qubits[0], clbits[0])?;
        } else if qubits.len() == clbits.len()
            && qubit_ref.index.is_none()
            && clbit_ref.index.is_none()
        {
            for (qubit, clbit) in qubits.into_iter().zip(clbits) {
                circuit.add_measure(qubit, clbit)?;
            }
        } else {
            return Err(QasmError::RegisterMismatch {
                detail: "measurement operands must have equal shape",
            });
        }
        Ok(())
    }

    fn reset_operation(&mut self) -> Result<(), QasmError> {
        let reference = self.register_ref()?;
        self.expect_symbol(';')?;
        let qubits = self.resolve(&reference, RegisterKind::Quantum)?;
        let circuit = self.ensure_circuit()?;
        for qubit in qubits {
            circuit.add_reset(qubit)?;
        }
        Ok(())
    }

    fn barrier_operation(&mut self) -> Result<(), QasmError> {
        let mut unique = Vec::new();
        loop {
            let reference = self.register_ref()?;
            for qubit in self.resolve(&reference, RegisterKind::Quantum)? {
                if !unique.contains(&qubit) {
                    unique.push(qubit);
                }
            }
            if self.peek_is_symbol(',') {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.expect_symbol(';')?;
        let circuit = self.ensure_circuit()?;
        circuit.add_op(CircuitOp::Barrier { qubits: unique })?;
        Ok(())
    }

    fn register_ref(&mut self) -> Result<RegisterRef, QasmError> {
        let (name, _pos) = self.next_ident_token()?;
        let index = if self.peek_is_symbol('[') {
            self.pos += 1;
            let token = self.next_token()?;
            let value = match token.kind {
                TokenKind::Number(value)
                    if value >= 0.0 && value.fract() == 0.0 && value <= 1_000_000.0 =>
                {
                    value as usize
                }
                _ => {
                    return Err(QasmError::InvalidRegister {
                        name,
                        detail: "register index must be a non-negative integer",
                    });
                }
            };
            self.expect_symbol(']')?;
            Some(value)
        } else {
            None
        };
        Ok(RegisterRef { name, index })
    }

    fn resolve(&self, reference: &RegisterRef, kind: RegisterKind) -> Result<Vec<usize>, QasmError> {
        let register = self
            .registers
            .get(&reference.name)
            .copied()
            .ok_or_else(|| QasmError::UnknownRegister(reference.name.clone()))?;
        if register.kind != kind {
            return Err(QasmError::InvalidRegister {
                name: reference.name.clone(),
                detail: "register kind does not match operand",
            });
        }
        if let Some(index) = reference.index {
            if index >= register.size {
                return Err(QasmError::QubitOutOfRange {
                    register: reference.name.clone(),
                    index,
                    size: register.size,
                });
            }
            Ok(vec![register.start + index])
        } else {
            Ok((register.start..register.start + register.size).collect())
        }
    }

    fn ensure_circuit(&mut self) -> Result<&mut Circuit, QasmError> {
        if self.circuit.is_none() {
            if self.num_qubits == 0 {
                return Err(QasmError::InvalidProgram("operation before qreg declaration"));
            }
            self.circuit = Some(Circuit::new(self.num_qubits, self.num_clbits)?);
        }
        self.circuit
            .as_mut()
            .ok_or(QasmError::Internal)
    }

    fn finish(&mut self) -> Result<Circuit, QasmError> {
        let max_ops = self.limits.max_ops;
        let circuit = self.ensure_circuit()?.clone();
        if circuit.len() > max_ops {
            return Err(QasmError::InvalidProgram("operation limit exceeded"));
        }
        Ok(circuit)
    }

    fn expect_ident(&mut self, expected: &'static str) -> Result<(String, usize), QasmError> {
        let token = self.next_token()?;
        match token.kind {
            TokenKind::Ident(name) => Ok((name, token.pos)),
            other => Err(QasmError::UnexpectedToken {
                expected,
                found: other.describe(),
                pos: token.pos,
            }),
        }
    }

    fn next_ident_token(&mut self) -> Result<(String, usize), QasmError> {
        self.expect_ident("identifier")
    }

    fn next_token(&mut self) -> Result<Token, QasmError> {
        let token = self
            .tokens
            .get(self.pos)
            .cloned()
            .ok_or(QasmError::UnexpectedEof { expected: "token" })?;
        if token.kind != TokenKind::Eof {
            self.pos += 1;
        }
        Ok(token)
    }

    fn expect_symbol(&mut self, symbol: char) -> Result<(), QasmError> {
        let token = self.next_token()?;
        if token.kind == TokenKind::Symbol(symbol) {
            Ok(())
        } else {
            Err(QasmError::UnexpectedToken {
                expected: "expected punctuation",
                found: token.kind.describe(),
                pos: token.pos,
            })
        }
    }

    fn peek(&self) -> &TokenKind {
        self.tokens
            .get(self.pos)
            .map_or(&TokenKind::Eof, |token| &token.kind)
    }

    fn peek_ident_is(&self, name: &str) -> bool {
        matches!(self.peek(), TokenKind::Ident(found) if found == name)
    }

    fn peek_is_symbol(&self, symbol: char) -> bool {
        matches!(self.peek(), TokenKind::Symbol(found) if *found == symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qubit_core::{simulate, GateKind, SimulationOptions};

    const BELL: &str = r#"
        OPENQASM 2.0;
        include "qelib1.inc";
        qreg q[2];
        creg c[2];
        h q[0];
        cx q[0], q[1];
        measure q[0] -> c[0];
        measure q[1] -> c[1];
    "#;

    #[test]
    fn parses_bell_program() {
        let circuit = parse(BELL).unwrap();
        assert_eq!(circuit.num_qubits(), 2);
        assert_eq!(circuit.num_clbits(), 2);
        assert_eq!(circuit.len(), 4);
        assert_eq!(circuit.gate_count(), 2);
        assert_eq!(circuit.measurement_count(), 2);
        let sim = simulate(&circuit, &SimulationOptions { seed: 1, ..Default::default() }).unwrap();
        assert_eq!(sim.measurements.len(), 2);
    }

    #[test]
    fn whole_register_broadcasts() {
        let source = "OPENQASM 2.0; qreg q[3]; creg c[3]; h q; x q[1]; measure q -> c;";
        let circuit = parse(source).unwrap();
        assert_eq!(circuit.gate_count(), 4);
        assert_eq!(circuit.measurement_count(), 3);
        assert_eq!(circuit.len(), 7);
    }

    #[test]
    fn multi_qubit_broadcast_requires_equal_sizes() {
        let source = "OPENQASM 2.0; qreg a[2]; qreg b[3]; cx a, b;";
        assert!(parse(source).is_err());
        let source = "OPENQASM 2.0; qreg a[3]; qreg b[3]; cx a, b;";
        let circuit = parse(source).unwrap();
        assert_eq!(circuit.gate_count(), 3);
    }

    #[test]
    fn expressions_are_evaluated_for_gate_parameters() {
        let source = "OPENQASM 2.0; qreg q[1]; rx(pi/2) q[0]; u3(0.1, -0.2, 2*pi) q[0];";
        let circuit = parse(source).unwrap();
        assert_eq!(circuit.gate_count(), 2);
        match &circuit.ops()[0] {
            CircuitOp::Gate(gate) => {
                assert_eq!(gate.kind, GateKind::Rx);
                assert!((gate.params[0] - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
            }
            _ => panic!("expected gate"),
        }
    }

    #[test]
    fn scientific_parameters_keep_their_value() {
        let circuit = parse("OPENQASM 2.0; qreg q[1]; rx(1.5e-3) q[0]; ry(.25) q[0];").unwrap();
        match &circuit.ops()[0] {
            CircuitOp::Gate(gate) => assert_eq!(gate.params[0], 0.0015),
            _ => panic!("expected gate"),
        }
        match &circuit.ops()[1] {
            CircuitOp::Gate(gate) => assert_eq!(gate.params[0], 0.25),
            _ => panic!("expected gate"),
        }
    }

    #[test]
    fn comments_are_ignored() {
        let source = "// top\nOPENQASM 2.0; /* header */ qreg q[1];\n h q[0]; // gate\n";
        let circuit = parse(source).unwrap();
        assert_eq!(circuit.len(), 1);
    }

    #[test]
    fn registers_are_offsets_across_declarations() {
        let source = "OPENQASM 2.0; qreg a[2]; qreg b[2]; creg c[1]; x a[1]; cx b[0], b[1]; measure b[1] -> c[0];";
        let circuit = parse(source).unwrap();
        assert_eq!(circuit.num_qubits(), 4);
        match &circuit.ops()[0] {
            CircuitOp::Gate(gate) => assert_eq!(gate.qubits, vec![1]),
            _ => panic!("expected gate"),
        }
        match &circuit.ops()[1] {
            CircuitOp::Gate(gate) => assert_eq!(gate.qubits, vec![2, 3]),
            _ => panic!("expected gate"),
        }
        match &circuit.ops()[2] {
            CircuitOp::Measure { qubit, cbit } => {
                assert_eq!(*qubit, 3);
                assert_eq!(*cbit, 0);
            }
            _ => panic!("expected measurement"),
        }
    }

    #[test]
    fn reset_and_barrier_parse() {
        let source = "OPENQASM 2.0; qreg q[2]; reset q[0]; barrier q; reset q[1];";
        let circuit = parse(source).unwrap();
        assert_eq!(circuit.len(), 3);
        assert_eq!(circuit.ops()[1], CircuitOp::Barrier { qubits: vec![0, 1] });
    }

    #[test]
    fn rejects_bad_headers_and_declarations() {
        assert!(parse("OPENQASM 3.0; qreg q[1];").is_err());
        assert!(parse("qreg q[1];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[-1];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; qreg q[1];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; creg q[1];").is_err());
        assert!(parse("OPENQASM 2.0; creg c[1];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; qreg r[1];").is_ok());
        assert!(parse("OPENQASM 2.0; qreg q[1]; h q[0]; qreg r[1];").is_err());
    }

    #[test]
    fn rejects_bad_operations() {
        assert!(parse("OPENQASM 2.0; qreg q[1]; bogus q[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; h q[2];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; cx q[0], q[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; rx q[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; h q[0]").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; measure q[0] -> q[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; creg c[1]; measure q -> c[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[2]; barrier q[0], q; ").is_ok());
        assert!(parse("OPENQASM 2.0; qreg q[1]; gate x a {} ").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; if (c==1) x q[0];").is_err());
    }

    #[test]
    fn rejects_bad_expressions() {
        assert!(parse("OPENQASM 2.0; qreg q[1]; rx(1/0) q[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; rx() q[0];").is_err());
        assert!(parse("OPENQASM 2.0; qreg q[1]; rx(pi) q[0];").is_ok());
    }

    #[test]
    fn limits_are_enforced() {
        let mut limits = Limits::default();
        limits.max_ops = 1;
        assert!(parse_with_limits("OPENQASM 2.0; qreg q[1]; h q[0]; x q[0];", &limits).is_err());
        let mut limits = Limits::default();
        limits.max_qubits = 2;
        assert!(parse_with_limits("OPENQASM 2.0; qreg q[3];", &limits).is_err());
        let mut limits = Limits::default();
        limits.max_input = 10;
        assert!(parse_with_limits(BELL, &limits).is_err());
        let mut limits = Limits::default();
        limits.max_expr_depth = 2;
        assert!(parse_with_limits("OPENQASM 2.0; qreg q[1]; rx((1)) q[0];", &limits).is_err());
    }

    #[test]
    fn measurement_whole_register_maps_in_order() {
        let source = "OPENQASM 2.0; qreg q[2]; creg c[2]; x q[0]; measure q -> c;";
        let circuit = parse(source).unwrap();
        assert_eq!(circuit.ops().len(), 3);
        match &circuit.ops()[1] {
            CircuitOp::Measure { qubit, cbit } => {
                assert_eq!(*qubit, 0);
                assert_eq!(*cbit, 0);
            }
            _ => panic!("expected measurement"),
        }
        match &circuit.ops()[2] {
            CircuitOp::Measure { qubit, cbit } => {
                assert_eq!(*qubit, 1);
                assert_eq!(*cbit, 1);
            }
            _ => panic!("expected measurement"),
        }
    }
}
