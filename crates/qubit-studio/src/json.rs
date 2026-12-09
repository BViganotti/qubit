//! Dependency-free JSON value, parser and serializer.
//!
//! The Studio accepts JSON request bodies, so parsing is bounded by input
//! length, node count and nesting depth. Numbers must be finite. Objects retain
//! insertion order (last duplicate key wins) for stable responses.

use std::fmt;

/// Maximum nesting depth accepted by the parser.
pub const MAX_JSON_DEPTH: usize = 48;
/// Maximum input size accepted by the parser.
pub const MAX_JSON_BYTES: usize = 2_097_152;
/// Maximum number of values accepted by the parser.
pub const MAX_JSON_NODES: usize = 200_000;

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

    /// Constructs an array from an iterator.
    #[must_use]
    pub fn array(values: impl IntoIterator<Item = Self>) -> Self {
        Self::Array(values.into_iter().collect())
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
}
