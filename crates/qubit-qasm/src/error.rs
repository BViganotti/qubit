//! Typed QASM parser errors with source positions.

use qubit_core::CoreError;
use std::error::Error;
use std::fmt;

/// Errors produced by the lexer, expression evaluator and parser.
#[derive(Clone, Debug, PartialEq)]
pub enum QasmError {
    /// Input exceeds the configured byte limit.
    InputTooLong { len: usize, max: usize },
    /// Token count exceeds the configured limit.
    TooManyTokens { count: usize, max: usize },
    /// A character outside the supported alphabet.
    UnexpectedCharacter { ch: char, pos: usize },
    /// A string literal was not closed.
    UnterminatedString { pos: usize },
    /// A block comment was not closed.
    UnterminatedComment { pos: usize },
    /// A numeric literal could not be parsed or was not finite.
    InvalidNumber { text: String, pos: usize },
    /// A specific token was expected.
    UnexpectedToken {
        expected: &'static str,
        found: String,
        pos: usize,
    },
    /// Input ended while a token was expected.
    UnexpectedEof { expected: &'static str },
    /// Expression or block nesting exceeded the configured depth.
    TooDeep { max: usize },
    /// A gate name is not in the supported catalogue.
    UnknownGate(String),
    /// A register name was never declared.
    UnknownRegister(String),
    /// A register name was declared twice.
    DuplicateRegister(String),
    /// A register declaration or index is invalid.
    InvalidRegister { name: String, detail: &'static str },
    /// Qubit index is outside a register.
    QubitOutOfRange {
        register: String,
        index: usize,
        size: usize,
    },
    /// Broadcast operands do not have matching shapes.
    RegisterMismatch { detail: &'static str },
    /// A QASM feature outside the supported subset.
    Unsupported(&'static str),
    /// The header version is not 2.0.
    InvalidVersion(String),
    /// General program-shape error.
    InvalidProgram(&'static str),
    /// Internal invariant failure; indicates a bug, not malformed input.
    Internal,
    /// Error from the circuit model.
    Core(CoreError),
}

impl fmt::Display for QasmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLong { len, max } => {
                write!(f, "QASM input has {len} bytes; limit is {max}")
            }
            Self::TooManyTokens { count, max } => {
                write!(f, "QASM has {count} tokens; limit is {max}")
            }
            Self::UnexpectedCharacter { ch, pos } => {
                write!(f, "unexpected character {ch:?} at byte {pos}")
            }
            Self::UnterminatedString { pos } => write!(f, "unterminated string at byte {pos}"),
            Self::UnterminatedComment { pos } => write!(f, "unterminated comment at byte {pos}"),
            Self::InvalidNumber { text, pos } => {
                write!(f, "invalid number {text:?} at byte {pos}")
            }
            Self::UnexpectedToken {
                expected,
                found,
                pos,
            } => write!(f, "expected {expected} at byte {pos}, found {found}"),
            Self::UnexpectedEof { expected } => {
                write!(f, "unexpected end of input; expected {expected}")
            }
            Self::TooDeep { max } => write!(f, "expression nesting exceeds {max}"),
            Self::UnknownGate(name) => write!(f, "unknown gate {name:?}"),
            Self::UnknownRegister(name) => write!(f, "unknown register {name:?}"),
            Self::DuplicateRegister(name) => write!(f, "duplicate register {name:?}"),
            Self::InvalidRegister { name, detail } => {
                write!(f, "invalid register {name:?}: {detail}")
            }
            Self::QubitOutOfRange {
                register,
                index,
                size,
            } => write!(f, "index {index} is outside register {register}[{size}]"),
            Self::RegisterMismatch { detail } => write!(f, "register shapes do not match: {detail}"),
            Self::Unsupported(feature) => write!(f, "unsupported QASM feature: {feature}"),
            Self::InvalidVersion(version) => write!(f, "unsupported OpenQASM version {version:?}"),
            Self::InvalidProgram(detail) => write!(f, "invalid program: {detail}"),
            Self::Internal => f.write_str("internal QASM parser error"),
            Self::Core(error) => write!(f, "circuit error: {error}"),
        }
    }
}

impl Error for QasmError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Core(error) => Some(error),
            _ => None,
        }
    }
}

impl From<CoreError> for QasmError {
    fn from(value: CoreError) -> Self {
        Self::Core(value)
    }
}
