//! Bounded lexer for the OpenQASM subset.

use crate::error::QasmError;

/// One lexed token.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// Token payload.
    pub kind: TokenKind,
    /// Byte offset in the source.
    pub pos: usize,
}

/// Lexical token kinds.
#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    /// Identifier or keyword.
    Ident(String),
    /// Numeric literal.
    Number(f64),
    /// String literal contents.
    Str(String),
    /// Single-character punctuation.
    Symbol(char),
    /// The two-character `->` token.
    Arrow,
    /// End of input marker.
    Eof,
}

impl TokenKind {
    /// Short description for diagnostics.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Ident(text) => format!("identifier {text:?}"),
            Self::Number(value) => format!("number {value}"),
            Self::Str(text) => format!("string {text:?}"),
            Self::Symbol(ch) => format!("symbol {ch:?}"),
            Self::Arrow => "arrow ->".to_owned(),
            Self::Eof => "end of input".to_owned(),
        }
    }
}

/// Hard absolute maximum accepted input length.
pub const ABSOLUTE_MAX_INPUT: usize = 1_048_576;
/// Hard absolute maximum token count.
pub const ABSOLUTE_MAX_TOKENS: usize = 200_000;

/// Lexes source into tokens, enforcing byte and token caps.
pub fn tokenize(input: &str, max_input: usize, max_tokens: usize) -> Result<Vec<Token>, QasmError> {
    let max_input = max_input.clamp(1, ABSOLUTE_MAX_INPUT);
    let max_tokens = max_tokens.clamp(1, ABSOLUTE_MAX_TOKENS);
    if input.len() > max_input {
        return Err(QasmError::InputTooLong {
            len: input.len(),
            max: max_input,
        });
    }
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = input[index..]
            .chars()
            .next()
            .ok_or(QasmError::UnexpectedEof {
                expected: "character",
            })?;
        if ch.is_whitespace() {
            index += ch.len_utf8();
            continue;
        }
        if ch == '/' && bytes.get(index + 1) == Some(&b'/') {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if ch == '/' && bytes.get(index + 1) == Some(&b'*') {
            let start = index;
            index += 2;
            let mut closed = false;
            while index + 1 < bytes.len() {
                if bytes[index] == b'*' && bytes[index + 1] == b'/' {
                    index += 2;
                    closed = true;
                    break;
                }
                index += 1;
            }
            if !closed {
                return Err(QasmError::UnterminatedComment { pos: start });
            }
            continue;
        }
        let pos = index;
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = index;
            index += 1;
            while index < bytes.len() {
                let next = bytes[index] as char;
                if next.is_ascii_alphanumeric() || next == '_' {
                    index += 1;
                } else {
                    break;
                }
            }
            push_token(
                &mut tokens,
                Token {
                    kind: TokenKind::Ident(input[start..index].to_owned()),
                    pos,
                },
                max_tokens,
            )?;
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && bytes.get(index + 1).is_some_and(u8::is_ascii_digit)) {
            let start = index;
            let mut has_digits = false;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
                has_digits = true;
            }
            if index < bytes.len() && bytes[index] == b'.' {
                index += 1;
                while index < bytes.len() && bytes[index].is_ascii_digit() {
                    index += 1;
                    has_digits = true;
                }
            }
            if !has_digits {
                return Err(QasmError::InvalidNumber {
                    text: input[start..index].to_owned(),
                    pos: start,
                });
            }
            if index < bytes.len() && (bytes[index] == b'e' || bytes[index] == b'E') {
                let exp_start = index;
                index += 1;
                if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
                    index += 1;
                }
                let digits_start = index;
                while index < bytes.len() && bytes[index].is_ascii_digit() {
                    index += 1;
                }
                if digits_start == index {
                    return Err(QasmError::InvalidNumber {
                        text: input[exp_start..index].to_owned(),
                        pos: exp_start,
                    });
                }
            }
            let text = &input[start..index];
            let value = text.parse::<f64>().map_err(|_| QasmError::InvalidNumber {
                text: text.to_owned(),
                pos: start,
            })?;
            if !value.is_finite() {
                return Err(QasmError::InvalidNumber {
                    text: text.to_owned(),
                    pos: start,
                });
            }
            push_token(
                &mut tokens,
                Token {
                    kind: TokenKind::Number(value),
                    pos,
                },
                max_tokens,
            )?;
            continue;
        }
        if ch == '"' {
            index += 1;
            let mut value = String::new();
            let mut closed = false;
            while index < bytes.len() {
                let current = input[index..]
                    .chars()
                    .next()
                    .ok_or(QasmError::UnterminatedString { pos })?;
                index += current.len_utf8();
                match current {
                    '"' => {
                        closed = true;
                        break;
                    }
                    '\\' => {
                        let escaped = input[index..]
                            .chars()
                            .next()
                            .ok_or(QasmError::UnterminatedString { pos })?;
                        index += escaped.len_utf8();
                        match escaped {
                            '"' => value.push('"'),
                            '\\' => value.push('\\'),
                            'n' => value.push('\n'),
                            't' => value.push('\t'),
                            'r' => value.push('\r'),
                            other => value.push(other),
                        }
                    }
                    '\n' => {
                        return Err(QasmError::UnterminatedString { pos });
                    }
                    other => value.push(other),
                }
            }
            if !closed {
                return Err(QasmError::UnterminatedString { pos });
            }
            push_token(
                &mut tokens,
                Token {
                    kind: TokenKind::Str(value),
                    pos,
                },
                max_tokens,
            )?;
            continue;
        }
        if ch == '-' && bytes.get(index + 1) == Some(&b'>') {
            push_token(
                &mut tokens,
                Token {
                    kind: TokenKind::Arrow,
                    pos,
                },
                max_tokens,
            )?;
            index += 2;
            continue;
        }
        if matches!(
            ch,
            ';' | ',' | '[' | ']' | '(' | ')' | '{' | '}' | '+' | '-' | '*' | '/' | '^' | '='
        ) {
            push_token(
                &mut tokens,
                Token {
                    kind: TokenKind::Symbol(ch),
                    pos,
                },
                max_tokens,
            )?;
            index += ch.len_utf8();
            continue;
        }
        return Err(QasmError::UnexpectedCharacter { ch, pos });
    }
    push_token(
        &mut tokens,
        Token {
            kind: TokenKind::Eof,
            pos: input.len(),
        },
        max_tokens,
    )?;
    Ok(tokens)
}

fn push_token(tokens: &mut Vec<Token>, token: Token, max_tokens: usize) -> Result<(), QasmError> {
    if tokens.len() >= max_tokens {
        return Err(QasmError::TooManyTokens {
            count: tokens.len() + 1,
            max: max_tokens,
        });
    }
    tokens.push(token);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(source: &str) -> Vec<TokenKind> {
        tokenize(source, 4096, 4096)
            .unwrap()
            .into_iter()
            .map(|token| token.kind)
            .collect()
    }

    #[test]
    fn lexes_keywords_numbers_and_punctuation() {
        let kinds = lex("OPENQASM 2.0; qreg q[2]; rx(pi/2) q[0];");
        assert!(matches!(&kinds[0], TokenKind::Ident(name) if name == "OPENQASM"));
        assert!(matches!(kinds[1], TokenKind::Number(value) if value == 2.0));
        assert_eq!(kinds[2], TokenKind::Symbol(';'));
        assert!(matches!(&kinds[3], TokenKind::Ident(name) if name == "qreg"));
        assert_eq!(kinds[4], TokenKind::Ident("q".to_owned()));
        assert_eq!(kinds[5], TokenKind::Symbol('['));
        assert!(matches!(kinds[6], TokenKind::Number(value) if value == 2.0));
        assert_eq!(kinds[7], TokenKind::Symbol(']'));
        assert_eq!(kinds.last(), Some(&TokenKind::Eof));
    }

    #[test]
    fn lexes_comments_and_whitespace() {
        let kinds = lex("// hello\n h q[0]; /* block */ x q[1];");
        assert!(kinds.iter().any(|kind| matches!(kind, TokenKind::Ident(name) if name == "h")));
        assert!(kinds.iter().any(|kind| matches!(kind, TokenKind::Ident(name) if name == "x")));
        assert!(!kinds.iter().any(|kind| matches!(kind, TokenKind::Ident(name) if name == "hello")));
    }

    #[test]
    fn lexes_strings_and_escapes() {
        let kinds = lex(r#"include "qelib1.inc"; "a\"b""#);
        assert!(matches!(&kinds[1], TokenKind::Str(value) if value == "qelib1.inc"));
        assert!(matches!(&kinds[3], TokenKind::Str(value) if value == "a\"b"));
    }

    #[test]
    fn lexes_arrow() {
        let kinds = lex("measure q[0] -> c[0];");
        assert!(kinds.iter().any(|kind| *kind == TokenKind::Arrow));
    }

    #[test]
    fn supports_exponents_and_leading_dot() {
        let kinds = lex("1.5e-3 .25 2E+4");
        assert!(matches!(kinds[0], TokenKind::Number(v) if (v - 0.0015).abs() < 1e-15));
        assert!(matches!(kinds[1], TokenKind::Number(v) if (v - 0.25).abs() < 1e-15));
        assert!(matches!(kinds[2], TokenKind::Number(v) if (v - 20000.0).abs() < 1e-9));
    }

    #[test]
    fn rejects_bad_characters_and_unterminated_forms() {
        assert!(tokenize("h $ q;", 100, 100).is_err());
        assert!(tokenize("include \"abc", 100, 100).is_err());
        assert!(tokenize("/* abc", 100, 100).is_err());
        assert!(tokenize("1e", 100, 100).is_err());
        assert!(tokenize("h\n\"abc", 100, 100).is_err());
    }

    #[test]
    fn enforces_input_and_token_limits() {
        let long = "h q;".repeat(100);
        assert!(tokenize(&long, 10, 1000).is_err());
        assert!(tokenize("h q[0];", 100, 3).is_err());
    }

    #[test]
    fn token_descriptions_do_not_panic() {
        for kind in [
            TokenKind::Ident("x".to_owned()),
            TokenKind::Number(1.5),
            TokenKind::Str("s".to_owned()),
            TokenKind::Symbol(';'),
            TokenKind::Arrow,
            TokenKind::Eof,
        ] {
            assert!(!kind.describe().is_empty());
        }
    }
}
