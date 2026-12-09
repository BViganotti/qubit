//! Recursive-descent evaluator for QASM angle expressions.
//!
//! Supports numbers, `pi`, `+ - * / ^`, unary signs, parentheses and the
//! functions `sin`, `cos`, `tan`, `exp`, `ln`, `sqrt`. Every call is bounded by
//! a depth limit and rejects non-finite intermediate results.

use crate::error::QasmError;
use crate::lexer::{Token, TokenKind};

/// Evaluates one expression starting at `start`, returning its value and the
/// index of the first token after the expression.
pub fn evaluate(
    tokens: &[Token],
    start: usize,
    max_depth: usize,
) -> Result<(f64, usize), QasmError> {
    if start >= tokens.len() {
        return Err(QasmError::UnexpectedEof {
            expected: "expression",
        });
    }
    let mut parser = ExprParser {
        tokens,
        pos: start,
        max_depth: max_depth.clamp(1, 256),
        depth: 0,
    };
    let value = parser.expression()?;
    if !value.is_finite() {
        return Err(QasmError::InvalidProgram("expression is not finite"));
    }
    Ok((value, parser.pos))
}

struct ExprParser<'a> {
    tokens: &'a [Token],
    pos: usize,
    max_depth: usize,
    depth: usize,
}

impl ExprParser<'_> {
    fn expression(&mut self) -> Result<f64, QasmError> {
        self.enter()?;
        let mut value = self.term()?;
        loop {
            match self.peek() {
                TokenKind::Symbol('+') => {
                    self.pos += 1;
                    value += self.term()?;
                }
                TokenKind::Symbol('-') => {
                    self.pos += 1;
                    value -= self.term()?;
                }
                _ => break,
            }
            if !value.is_finite() {
                return Err(QasmError::InvalidProgram("expression overflow"));
            }
        }
        self.leave();
        Ok(value)
    }

    fn term(&mut self) -> Result<f64, QasmError> {
        self.enter()?;
        let mut value = self.unary()?;
        loop {
            match self.peek() {
                TokenKind::Symbol('*') => {
                    self.pos += 1;
                    value *= self.unary()?;
                }
                TokenKind::Symbol('/') => {
                    self.pos += 1;
                    let divisor = self.unary()?;
                    if divisor == 0.0 {
                        return Err(QasmError::InvalidProgram("division by zero"));
                    }
                    value /= divisor;
                }
                _ => break,
            }
            if !value.is_finite() {
                return Err(QasmError::InvalidProgram("expression overflow"));
            }
        }
        self.leave();
        Ok(value)
    }

    fn unary(&mut self) -> Result<f64, QasmError> {
        self.enter()?;
        let value = match self.peek() {
            TokenKind::Symbol('-') => {
                self.pos += 1;
                -self.unary()?
            }
            TokenKind::Symbol('+') => {
                self.pos += 1;
                self.unary()?
            }
            _ => self.power()?,
        };
        self.leave();
        Ok(value)
    }

    fn power(&mut self) -> Result<f64, QasmError> {
        self.enter()?;
        let base = self.primary()?;
        let value = if matches!(self.peek(), TokenKind::Symbol('^')) {
            self.pos += 1;
            // Right-associative: 2^3^2 = 2^(3^2).
            let exponent = self.unary()?;
            base.powf(exponent)
        } else {
            base
        };
        self.leave();
        if !value.is_finite() {
            return Err(QasmError::InvalidProgram("expression is not finite"));
        }
        Ok(value)
    }

    fn primary(&mut self) -> Result<f64, QasmError> {
        self.enter()?;
        let token = self
            .tokens
            .get(self.pos)
            .ok_or(QasmError::UnexpectedEof {
                expected: "expression",
            })?
            .clone();
        let value = match token.kind {
            TokenKind::Number(value) => {
                self.pos += 1;
                value
            }
            TokenKind::Ident(name) => {
                self.pos += 1;
                if name == "pi" {
                    std::f64::consts::PI
                } else if matches!(
                    name.as_str(),
                    "sin" | "cos" | "tan" | "exp" | "ln" | "sqrt"
                ) {
                    self.expect_symbol('(')?;
                    let argument = self.expression()?;
                    self.expect_symbol(')')?;
                    match name.as_str() {
                        "sin" => argument.sin(),
                        "cos" => argument.cos(),
                        "tan" => argument.tan(),
                        "exp" => argument.exp(),
                        "ln" => argument.ln(),
                        "sqrt" => argument.sqrt(),
                        _ => unreachable!("function name was checked"),
                    }
                } else {
                    return Err(QasmError::InvalidProgram(
                        "unknown identifier in expression",
                    ));
                }
            }
            TokenKind::Symbol('(') => {
                self.pos += 1;
                let value = self.expression()?;
                self.expect_symbol(')')?;
                value
            }
            other => {
                return Err(QasmError::UnexpectedToken {
                    expected: "expression",
                    found: other.describe(),
                    pos: token.pos,
                });
            }
        };
        self.leave();
        if !value.is_finite() {
            return Err(QasmError::InvalidProgram("expression is not finite"));
        }
        Ok(value)
    }

    fn expect_symbol(&mut self, symbol: char) -> Result<(), QasmError> {
        let token = self
            .tokens
            .get(self.pos)
            .ok_or(QasmError::UnexpectedEof {
                expected: "symbol",
            })?
            .clone();
        if token.kind == TokenKind::Symbol(symbol) {
            self.pos += 1;
            Ok(())
        } else {
            Err(QasmError::UnexpectedToken {
                expected: "expected symbol",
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

    fn enter(&mut self) -> Result<(), QasmError> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(QasmError::TooDeep { max: self.max_depth });
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    fn eval(source: &str) -> Result<f64, QasmError> {
        let tokens = tokenize(source, 4096, 4096)?;
        evaluate(&tokens, 0, 32).map(|(value, _)| value)
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-12, "expected {b}, got {a}");
    }

    #[test]
    fn numbers_and_pi() {
        close(eval("3.5").unwrap(), 3.5);
        close(eval("pi").unwrap(), std::f64::consts::PI);
        close(eval("2 * pi").unwrap(), std::f64::consts::TAU);
    }

    #[test]
    fn precedence_and_parentheses() {
        close(eval("1 + 2 * 3").unwrap(), 7.0);
        close(eval("(1 + 2) * 3").unwrap(), 9.0);
        close(eval("10 - 2 - 3").unwrap(), 5.0);
        close(eval("16 / 4 / 2").unwrap(), 2.0);
        close(eval("2 ^ 3 ^ 2").unwrap(), 512.0);
        close(eval("-2^2").unwrap(), -4.0);
        close(eval("(-2)^2").unwrap(), 4.0);
    }

    #[test]
    fn functions_work() {
        close(eval("sin(pi/2)").unwrap(), 1.0);
        close(eval("cos(0)").unwrap(), 1.0);
        close(eval("sqrt(9)").unwrap(), 3.0);
        close(eval("exp(0)").unwrap(), 1.0);
        close(eval("ln(exp(1))").unwrap(), 1.0);
    }

    #[test]
    fn stops_at_separator() {
        let tokens = tokenize("0.5, 0.25", 4096, 4096).unwrap();
        let (value, pos) = evaluate(&tokens, 0, 32).unwrap();
        close(value, 0.5);
        assert_eq!(tokens[pos].kind, TokenKind::Symbol(','));
    }

    #[test]
    fn rejects_invalid_forms() {
        assert!(eval("1/0").is_err());
        assert!(eval("sqrt(-1)").is_err());
        assert!(eval("foo").is_err());
        assert!(eval("sin 1").is_err());
        assert!(eval("(1+2").is_err());
        assert!(eval("1 +").is_err());
        assert!(eval("").is_err());
        assert!(eval("2^1000000").is_err());
    }

    #[test]
    fn enforces_depth_limit() {
        assert!(eval(&("(".repeat(40) + "1" + &")".repeat(40))).is_err());
        assert!(eval(&("-".repeat(40) + "1")).is_err());
    }
}
