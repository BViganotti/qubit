//! A bounded OpenQASM 2.0 subset used by the Qubit Studio.
//!
//! The parser accepts quantum programs with `qreg`/`creg`, standard gates,
//! measurements, resets and barriers. Expressions are evaluated with a small
//! recursive-descent evaluator and hard limits on input size and nesting.
//! Unsupported constructs fail with typed errors rather than being ignored.

#![forbid(unsafe_code)]

pub mod error;
pub mod expr;
pub mod lexer;
pub mod parser;
pub mod writer;

pub use error::QasmError;
pub use lexer::{Token, TokenKind, tokenize};
pub use parser::{Limits, parse, parse_with_limits};
pub use writer::write;
