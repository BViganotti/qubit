//! Dependency-free JSON value, parser and serializer.
//!
//! The Studio accepts JSON request bodies, so parsing is bounded by input
//! length, node count and nesting depth. Numbers must be finite. Objects retain
//! insertion order; duplicate request keys are rejected for stable responses.

use std::fmt;

/// Maximum nesting depth accepted by the parser.
pub const MAX_JSON_DEPTH: usize = 48;
/// Maximum input size accepted by the parser.
pub const MAX_JSON_BYTES: usize = 2_097_152;
/// Maximum number of values accepted by the parser.
pub const MAX_JSON_NODES: usize = 200_000;

/// Maximum number of keys in one object.
pub const MAX_OBJECT_KEYS: usize = 1024;

/// JSON parse errors with byte positions.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonError {
    /// Input exceeded the byte cap.
    TooLong { len: usize, max: usize },
    /// Input contained invalid UTF-8.
    Utf8,
    /// Input ended unexpectedly.
    UnexpectedEof,
    /// Unexpected byte/character.
    Unexpected { ch: char, pos: usize },
    /// A specific token was expected.
    Expected { what: &'static str, pos: usize },
    /// Invalid number syntax.
    InvalidNumber { pos: usize },
    /// Non-finite numeric result.
    NonFinite { pos: usize },
    /// Control character inside a string.
    ControlInString { pos: usize },
    /// Invalid escape sequence.
    InvalidEscape { pos: usize },
    /// Invalid `\uXXXX` escape.
    InvalidUnicode { pos: usize },
    /// Nesting exceeded the depth cap.
    TooDeep { max: usize },
    /// Node count exceeded the cap.
    TooManyNodes { max: usize },
    /// Object exceeded the key cap.
    TooManyKeys { max: usize },
    /// Duplicate object key.
    DuplicateKey { key: String, pos: usize },
    /// Trailing non-whitespace content.
    Trailing { pos: usize },
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong { len, max } => write!(f, "JSON body has {len} bytes; limit is {max}"),
            Self::Utf8 => f.write_str("JSON body is not valid UTF-8"),
            Self::UnexpectedEof => f.write_str("unexpected end of JSON input"),
            Self::Unexpected { ch, pos } => write!(f, "unexpected {ch:?} at byte {pos}"),
            Self::Expected { what, pos } => write!(f, "expected {what} at byte {pos}"),
            Self::InvalidNumber { pos } => write!(f, "invalid number at byte {pos}"),
            Self::NonFinite { pos } => write!(f, "non-finite number at byte {pos}"),
            Self::ControlInString { pos } => write!(f, "control character in string at byte {pos}"),
            Self::InvalidEscape { pos } => write!(f, "invalid escape at byte {pos}"),
            Self::InvalidUnicode { pos } => write!(f, "invalid unicode escape at byte {pos}"),
            Self::TooDeep { max } => write!(f, "JSON nesting exceeds {max}"),
            Self::TooManyNodes { max } => write!(f, "JSON node count exceeds {max}"),
            Self::TooManyKeys { max } => write!(f, "JSON object has more than {max} keys"),
            Self::DuplicateKey { key, pos } => {
                write!(f, "duplicate JSON key {key:?} at byte {pos}")
            }
            Self::Trailing { pos } => write!(f, "trailing content at byte {pos}"),
        }
    }
}

impl std::error::Error for JsonError {}

/// A JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// JSON null.
    Null,
    /// Boolean.
    Bool(bool),
    /// Finite number.
    Number(f64),
    /// UTF-8 string.
    String(String),
    /// Ordered array.
    Array(Vec<Json>),
    /// Insertion-ordered object with unique keys.
    Object(Vec<(String, Json)>),
}

/// Parses JSON with the default resource limits.
pub fn parse(input: &str) -> Result<Json, JsonError> {
    parse_with_limits(input, MAX_JSON_DEPTH, MAX_JSON_NODES)
}

/// Parses UTF-8 JSON bytes.
pub fn parse_bytes(bytes: &[u8]) -> Result<Json, JsonError> {
    let text = std::str::from_utf8(bytes).map_err(|_| JsonError::Utf8)?;
    parse(text)
}

/// Parses JSON with explicit depth and node limits (clamped to hard caps).
pub fn parse_with_limits(
    input: &str,
    max_depth: usize,
    max_nodes: usize,
) -> Result<Json, JsonError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(JsonError::TooLong {
            len: input.len(),
            max: MAX_JSON_BYTES,
        });
    }
    let mut parser = JsonParser {
        input,
        pos: 0,
        depth_limit: max_depth.clamp(1, MAX_JSON_DEPTH),
        node_limit: max_nodes.clamp(1, MAX_JSON_NODES),
        nodes: 0,
    };
    parser.skip_ws();
    let value = parser.value(0)?;
    parser.skip_ws();
    if parser.pos != input.len() {
        return Err(JsonError::Trailing { pos: parser.pos });
    }
    Ok(value)
}

struct JsonParser<'a> {
    input: &'a str,
    pos: usize,
    depth_limit: usize,
    node_limit: usize,
    nodes: usize,
}

impl JsonParser<'_> {
    fn value(&mut self, depth: usize) -> Result<Json, JsonError> {
        if depth > self.depth_limit {
            return Err(JsonError::TooDeep {
                max: self.depth_limit,
            });
        }
        self.nodes = self.nodes.saturating_add(1);
        if self.nodes > self.node_limit {
            return Err(JsonError::TooManyNodes {
                max: self.node_limit,
            });
        }
        self.skip_ws();
        match self.peek() {
            None => Err(JsonError::UnexpectedEof),
            Some('{') => self.object(depth),
            Some('[') => self.array(depth),
            Some('"') => Ok(Json::String(self.string()?)),
            Some('t') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some('f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some('n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some('-') | Some('0'..='9') => self.number(),
            Some(ch) => Err(JsonError::Unexpected {
                ch,
                pos: self.pos,
            }),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.expect('{')?;
        self.skip_ws();
        let mut entries: Vec<(String, Json)> = Vec::new();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Json::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err(JsonError::Expected {
                    what: "object key string",
                    pos: self.pos,
                });
            }
            let key_pos = self.pos;
            let key = self.string()?;
            if entries.iter().any(|(name, _)| *name == key) {
                return Err(JsonError::DuplicateKey {
                    key,
                    pos: key_pos,
                });
            }
            if entries.len() >= MAX_OBJECT_KEYS {
                return Err(JsonError::TooManyKeys {
                    max: MAX_OBJECT_KEYS,
                });
            }
            self.skip_ws();
            self.expect(':')?;
            let value = self.value(depth + 1)?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some('}') {
                        return Err(JsonError::Expected {
                            what: "object value after comma",
                            pos: self.pos,
                        });
                    }
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(Json::Object(entries));
                }
                _ => {
                    return Err(JsonError::Expected {
                        what: "',' or '}'",
                        pos: self.pos,
                    });
                }
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.expect('[')?;
        self.skip_ws();
        let mut values = Vec::new();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Json::Array(values));
        }
        loop {
            values.push(self.value(depth + 1)?);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(']') {
                        return Err(JsonError::Expected {
                            what: "array value after comma",
                            pos: self.pos,
                        });
                    }
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(Json::Array(values));
                }
                _ => {
                    return Err(JsonError::Expected {
                        what: "',' or ']'",
                        pos: self.pos,
                    });
                }
            }
        }
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.expect('"')?;
        let mut value = String::new();
        loop {
            let Some(ch) = self.peek() else {
                return Err(JsonError::UnexpectedEof);
            };
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Ok(value),
                '\\' => value.push(self.escape()?),
                ch if (ch as u32) < 0x20 => {
                    return Err(JsonError::ControlInString { pos: self.pos - 1 });
                }
                ch => value.push(ch),
            }
        }
    }

    fn escape(&mut self) -> Result<char, JsonError> {
        let Some(ch) = self.peek() else {
            return Err(JsonError::UnexpectedEof);
        };
        self.pos += ch.len_utf8();
        match ch {
            '"' => Ok('"'),
            '\\' => Ok('\\'),
            '/' => Ok('/'),
            'b' => Ok('\u{08}'),
            'f' => Ok('\u{0c}'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'u' => self.unicode_escape(),
            _ => Err(JsonError::InvalidEscape { pos: self.pos - 1 }),
        }
    }

    fn unicode_escape(&mut self) -> Result<char, JsonError> {
        let first = self.hex4()?;
        if (0xD800..=0xDBFF).contains(&first) {
            if self.peek() != Some('\\') {
                return Err(JsonError::InvalidUnicode { pos: self.pos });
            }
            self.pos += 1;
            if self.peek() != Some('u') {
                return Err(JsonError::InvalidUnicode { pos: self.pos });
            }
            self.pos += 1;
            let second = self.hex4()?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(JsonError::InvalidUnicode { pos: self.pos });
            }
            let combined = 0x1_0000 + (((first - 0xD800) as u32) << 10) + (second - 0xDC00) as u32;
            char::from_u32(combined).ok_or(JsonError::InvalidUnicode { pos: self.pos })
        } else if (0xDC00..=0xDFFF).contains(&first) {
            Err(JsonError::InvalidUnicode { pos: self.pos })
        } else {
            char::from_u32(first as u32).ok_or(JsonError::InvalidUnicode { pos: self.pos })
        }
    }

    fn hex4(&mut self) -> Result<u16, JsonError> {
        let mut value = 0u16;
        for _ in 0..4 {
            let Some(ch) = self.peek() else {
                return Err(JsonError::UnexpectedEof);
            };
            let digit = ch.to_digit(16).ok_or(JsonError::InvalidUnicode { pos: self.pos })?;
            value = (value << 4) | digit as u16;
            self.pos += 1;
        }
        Ok(value)
    }

    fn number(&mut self) -> Result<Json, JsonError> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.pos += 1;
        }
        match self.peek() {
            Some('0') => {
                self.pos += 1;
                if matches!(self.peek(), Some('0'..='9')) {
                    return Err(JsonError::InvalidNumber { pos: start });
                }
            }
            Some('1'..='9') => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(JsonError::InvalidNumber { pos: start }),
        }
        if self.peek() == Some('.') {
            self.pos += 1;
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(JsonError::InvalidNumber { pos: start });
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(JsonError::InvalidNumber { pos: start });
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.pos += 1;
            }
        }
        let text = &self.input[start..self.pos];
        let value = text
            .parse::<f64>()
            .map_err(|_| JsonError::InvalidNumber { pos: start })?;
        if !value.is_finite() {
            return Err(JsonError::NonFinite { pos: start });
        }
        Ok(Json::Number(value))
    }

    fn literal(&mut self, text: &str) -> Result<(), JsonError> {
        if self.input[self.pos..].starts_with(text) {
            self.pos += text.len();
            Ok(())
        } else {
            Err(JsonError::Expected {
                what: "literal",
                pos: self.pos,
            })
        }
    }

    fn expect(&mut self, ch: char) -> Result<(), JsonError> {
        if self.peek() == Some(ch) {
            self.pos += ch.len_utf8();
            Ok(())
        } else {
            Err(JsonError::Expected {
                what: "expected punctuation",
                pos: self.pos,
            })
        }
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\n' | '\r' | '\t')) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.input[self.pos..].chars().next()
    }
}


impl Json {
    /// Constructs a number, mapping non-finite input to null.
    #[must_use]
    pub fn number(value: f64) -> Self {
        if value.is_finite() {
            Self::Number(value)
        } else {
            Self::Null
        }
    }

    /// Constructs a string value.
    #[must_use]
    pub fn string(value: impl Into<String>) -> Self {
        Self::String(value.into())
    }

    /// Constructs an array from an iterator of JSON-convertible values.
    #[must_use]
    pub fn array<I, T>(values: I) -> Self
    where
        I: IntoIterator<Item = T>,
        T: Into<Self>,
    {
        Self::Array(values.into_iter().map(Into::into).collect())
    }

    /// Constructs an empty object.
    #[must_use]
    pub const fn object() -> Self {
        Self::Object(Vec::new())
    }

    /// Adds/overwrites a key on an object; non-objects are converted to an
    /// empty object first.
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: impl Into<Self>) -> Self {
        let key = key.into();
        let value = value.into();
        match &mut self {
            Self::Object(entries) => {
                if let Some(slot) = entries.iter_mut().find(|(name, _)| *name == key) {
                    slot.1 = value;
                } else {
                    entries.push((key, value));
                }
                self
            }
            _ => Self::Object(vec![(key, value)]),
        }
    }

    /// Looks up an object key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Object(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Returns a string payload.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    /// Returns a finite number payload.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns a boolean payload.
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns an array payload.
    #[must_use]
    pub fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(values) => Some(values),
            _ => None,
        }
    }

    /// Returns an object payload.
    #[must_use]
    pub fn as_object(&self) -> Option<&[(String, Self)]> {
        match self {
            Self::Object(entries) => Some(entries),
            _ => None,
        }
    }

    /// True for null.
    #[must_use]
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Serializes to compact JSON.
    #[must_use]
    pub fn to_string(&self) -> String {
        let mut out = String::new();
        write_value(self, &mut out, 0);
        out
    }

    /// Serializes with two-space indentation.
    #[must_use]
    pub fn to_pretty(&self) -> String {
        let mut out = String::new();
        write_pretty(self, &mut out, 0);
        out
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string())
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<f64> for Json {
    fn from(value: f64) -> Self {
        Self::number(value)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Self::Number(value as f64)
    }
}

impl From<u64> for Json {
    fn from(value: u64) -> Self {
        Self::Number(value as f64)
    }
}

impl From<u32> for Json {
    fn from(value: u32) -> Self {
        Self::Number(f64::from(value))
    }
}

impl From<i32> for Json {
    fn from(value: i32) -> Self {
        Self::Number(f64::from(value))
    }
}

impl From<i64> for Json {
    fn from(value: i64) -> Self {
        Self::Number(value as f64)
    }
}

impl From<u16> for Json {
    fn from(value: u16) -> Self {
        Self::Number(f64::from(value))
    }
}

impl From<u8> for Json {
    fn from(value: u8) -> Self {
        Self::Number(f64::from(value))
    }
}

fn write_value(value: &Json, out: &mut String, depth: usize) {
    if depth > MAX_JSON_DEPTH {
        out.push_str("null");
        return;
    }
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(number) => {
            if number.is_finite() {
                if *number == 0.0 {
                    out.push('0');
                } else {
                    out.push_str(&format!("{number}"));
                }
            } else {
                out.push_str("null");
            }
        }
        Json::String(text) => write_string(text, out),
        Json::Array(values) => {
            out.push('[');
            for (index, item) in values.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(item, out, depth + 1);
            }
            out.push(']');
        }
        Json::Object(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(item, out, depth + 1);
            }
            out.push('}');
        }
    }
}

fn write_pretty(value: &Json, out: &mut String, depth: usize) {
    if depth > MAX_JSON_DEPTH {
        out.push_str("null");
        return;
    }
    match value {
        Json::Array(values) if !values.is_empty() => {
            out.push_str("[\n");
            for (index, item) in values.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                write_pretty(item, out, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push(']');
        }
        Json::Object(entries) if !entries.is_empty() => {
            out.push_str("{\n");
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                write_string(key, out);
                out.push_str(": ");
                write_pretty(item, out, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push('}');
        }
        other => write_value(other, out, depth),
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessors_work() {
        let value = Json::object()
            .with("text", "hello")
            .with("number", 1.5)
            .with("flag", true)
            .with("array", Json::array([Json::Null, Json::from(2u32)]));
        assert_eq!(value.get("text").and_then(Json::as_str), Some("hello"));
        assert_eq!(value.get("number").and_then(Json::as_f64), Some(1.5));
        assert_eq!(value.get("flag").and_then(Json::as_bool), Some(true));
        assert_eq!(value.get("array").and_then(Json::as_array).map(<[Json]>::len), Some(2));
        assert!(value.get("missing").is_none());
        assert_eq!(value.as_object().map(<[(String, Json)]>::len), Some(4));
        assert!(!value.is_null());
    }

    #[test]
    fn with_overwrites_duplicate_keys() {
        let value = Json::object().with("a", 1.0).with("a", 2.0);
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 1);
        assert_eq!(object[0].1.as_f64(), Some(2.0));
    }

    #[test]
    fn non_finite_numbers_become_null() {
        assert_eq!(Json::number(f64::NAN), Json::Null);
        assert_eq!(Json::number(f64::INFINITY), Json::Null);
        assert_eq!(Json::from(f64::NEG_INFINITY), Json::Null);
    }

    #[test]
    fn compact_serialization_is_stable() {
        let value = Json::object()
            .with("a", Json::array([Json::from(1.0), Json::from(2.5), Json::Null]))
            .with("b", "x\"y\n")
            .with("c", true);
        assert_eq!(
            value.to_string(),
            r#"{"a":[1,2.5,null],"b":"x\"y\n","c":true}"#
        );
        assert_eq!(Json::Null.to_string(), "null");
        assert_eq!(Json::from(false).to_string(), "false");
        assert_eq!(Json::from(-0.0f64).to_string(), "0");
    }

    #[test]
    fn pretty_serialization_indents() {
        let value = Json::object().with("a", Json::array([Json::from(1u32)]));
        let pretty = value.to_pretty();
        assert!(pretty.contains("\n  \"a\": [\n    1\n  ]"));
    }

    #[test]
    fn strings_escape_controls() {
        let value = Json::string("a\u{1}b\tc\\d\"e");
        assert_eq!(value.to_string(), r#""a\u0001b\tc\\d\"e""#);
    }

    #[test]
    fn pretty_and_compact_forms_parse_identically() {
        let value = Json::object()
            .with("array", Json::array([Json::from(1u32), Json::Null]))
            .with("text", "a\nb")
            .with("nested", Json::object().with("ok", true));
        assert_eq!(parse(&value.to_string()).unwrap(), value);
        assert_eq!(parse(&value.to_pretty()).unwrap(), value);
    }

    #[test]
    fn display_uses_compact_form() {
        assert_eq!(format!("{}", Json::from("x")), "\"x\"");
    }

    #[test]
    fn conversions_are_lossless_for_small_integers() {
        assert_eq!(Json::from(42usize).as_f64(), Some(42.0));
        assert_eq!(Json::from(42u64).as_f64(), Some(42.0));
        assert_eq!(Json::from(42u32).as_f64(), Some(42.0));
        assert_eq!(Json::from("x").as_str(), Some("x"));
        assert_eq!(Json::from(String::from("x")).as_str(), Some("x"));
    }

    #[test]
    fn deep_values_do_not_recurse_forever() {
        let mut value = Json::Null;
        for _ in 0..(MAX_JSON_DEPTH + 10) {
            value = Json::Array(vec![value]);
        }
        let text = value.to_string();
        assert!(text.contains("null"));
    }

    #[test]
    fn parses_scalars_and_containers() {
        assert_eq!(parse("null").unwrap(), Json::Null);
        assert_eq!(parse("true").unwrap(), Json::Bool(true));
        assert_eq!(parse("false").unwrap(), Json::Bool(false));
        assert_eq!(parse(" -12.5e2 ").unwrap().as_f64(), Some(-1250.0));
        assert_eq!(parse("\"hi\"").unwrap().as_str(), Some("hi"));
        let value = parse(r#"{"a":[1,2,{"b":null}],"c":true}"#).unwrap();
        assert_eq!(value.get("a").unwrap().as_array().unwrap().len(), 3);
        assert_eq!(value.get("c").unwrap().as_bool(), Some(true));
        assert_eq!(parse("[]").unwrap(), Json::Array(vec![]));
        assert_eq!(parse("{}").unwrap(), Json::Object(vec![]));
    }

    #[test]
    fn parses_escapes_and_unicode() {
        let value = parse(r#""a\"b\\c\/d\n\t\r\b\f\u0041\u00e9\ud83d\ude00""#).unwrap();
        assert_eq!(value.as_str(), Some("a\"b\\c/d\n\t\r\u{08}\u{0c}Aé😀"));
    }

    #[test]
    fn rejects_malformed_json() {
        for source in [
            "",
            " ",
            "tru",
            "01",
            "-",
            "1.",
            "1e",
            "[1,]",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "{\"a\":1} x",
            "\"abc",
            "\"a\nb\"",
            "\"\\q\"",
            "\"\\u12\"",
            "\"\\ud800\"",
            "\"\\udc00\"",
            "[1 2]",
            "{1:2}",
        ] {
            assert!(parse(source).is_err(), "should reject {source:?}");
        }
    }

    #[test]
    fn rejects_duplicate_keys() {
        let error = parse(r#"{"a":1,"a":2}"#).unwrap_err();
        assert!(matches!(error, JsonError::DuplicateKey { .. }));
    }

    #[test]
    fn enforces_depth_node_and_key_limits() {
        let deep = "[".repeat(60) + &"]".repeat(60);
        assert!(matches!(
            parse(&deep).unwrap_err(),
            JsonError::TooDeep { .. }
        ));
        assert!(matches!(
            parse_with_limits("[1,2,3]", 8, 2).unwrap_err(),
            JsonError::TooManyNodes { .. }
        ));
        let mut object = String::from("{");
        for index in 0..(MAX_OBJECT_KEYS + 1) {
            if index > 0 {
                object.push(',');
            }
            object.push_str(&format!("\"k{index}\":0"));
        }
        object.push('}');
        assert!(matches!(
            parse(&object).unwrap_err(),
            JsonError::TooManyKeys { .. }
        ));
    }

    #[test]
    fn parses_bytes_and_rejects_non_utf8() {
        assert_eq!(parse_bytes(br#"{"x":1}"#).unwrap().get("x").and_then(Json::as_f64), Some(1.0));
        assert_eq!(parse_bytes(&[0xff, 0xfe]), Err(JsonError::Utf8));
    }

    #[test]
    fn parsed_values_roundtrip() {
        let source = r#"{"a":[1,2.5,"x",null,false],"b":{"c":"\u00e9"}}"#;
        let value = parse(source).unwrap();
        let reparsed = parse(&value.to_string()).unwrap();
        assert_eq!(value, reparsed);
    }

    #[test]
    fn whitespace_is_allowed_everywhere() {
        let value = parse(" \n\t { \"a\" : [ 1 , 2 ] } \r\n ").unwrap();
        assert_eq!(value.get("a").unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn error_display_is_stable() {
        let error = parse("[").unwrap_err();
        assert!(!error.to_string().is_empty());
        assert!(matches!(error, JsonError::UnexpectedEof));
    }
}
