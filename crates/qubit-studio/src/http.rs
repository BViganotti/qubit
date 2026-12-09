//! Minimal HTTP/1.1 parsing and response serialization for the Studio.
//!
//! Only what the embedded loopback server needs is implemented: one request per
//! connection, GET/POST/HEAD/OPTIONS, a bounded header block, `Content-Length`
//! bodies, percent-decoded query parameters and responses with security
//! headers. Chunked bodies and pipelining are rejected explicitly.

use crate::json::Json;
use std::fmt;

/// Maximum request line plus headers.
pub const MAX_HEAD_BYTES: usize = 65_536;
/// Maximum request body.
pub const MAX_BODY_BYTES: usize = 1_048_576;
/// Maximum number of headers.
pub const MAX_HEADERS: usize = 64;
/// Maximum query pairs.
pub const MAX_QUERY_PAIRS: usize = 32;
/// Maximum decoded path length.
pub const MAX_PATH_CHARS: usize = 512;
/// Maximum query key/value length.
pub const MAX_QUERY_VALUE: usize = 512;

/// HTTP method subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// GET.
    Get,
    /// POST.
    Post,
    /// HEAD.
    Head,
    /// OPTIONS.
    Options,
}

impl Method {
    /// Parses a method token.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "HEAD" => Some(Self::Head),
            "OPTIONS" => Some(Self::Options),
            _ => None,
        }
    }

    /// Canonical method text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Head => "HEAD",
            Self::Options => "OPTIONS",
        }
    }
}

/// Parsed query parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pairs: Vec<(String, String)>,
}

impl Query {
    /// Parses a raw query string without the leading `?`.
    pub fn parse(raw: &str) -> Result<Self, HttpError> {
        if raw.is_empty() {
            return Ok(Self::default());
        }
        let mut pairs = Vec::new();
        for part in raw.split('&') {
            if part.is_empty() {
                continue;
            }
            if pairs.len() >= MAX_QUERY_PAIRS {
                return Err(HttpError::BadRequest("too many query parameters"));
            }
            let (key, value) = match part.split_once('=') {
                Some((key, value)) => (key, value),
                None => (part, ""),
            };
            let key = percent_decode(key)?;
            let value = percent_decode(&value.replace('+', " "))?;
            if key.is_empty() || key.len() > MAX_QUERY_VALUE || value.len() > MAX_QUERY_VALUE {
                return Err(HttpError::BadRequest("query parameter too large"));
            }
            pairs.push((key, value));
        }
        Ok(Self { pairs })
    }

    /// Looks up the first value for a key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// Number of parameters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// True when no parameters were supplied.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

/// Parsed request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Method.
    pub method: Method,
    /// Percent-decoded path.
    pub path: String,
    /// Query parameters.
    pub query: Query,
    /// Lowercase header names with trimmed values.
    pub headers: Vec<(String, String)>,
    /// Raw body bytes.
    pub body: Vec<u8>,
}

impl Request {
    /// Case-insensitive header lookup.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Body decoded as UTF-8.
    pub fn body_str(&self) -> Result<&str, HttpError> {
        std::str::from_utf8(&self.body).map_err(|_| HttpError::BadRequest("body is not UTF-8"))
    }
}

/// HTTP request parse errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    /// Request is valid so far but more bytes are needed.
    Incomplete,
    /// Malformed request.
    BadRequest(&'static str),
    /// Length caps exceeded.
    TooLarge(&'static str),
    /// Unsupported method/version/feature.
    Unsupported(&'static str),
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => f.write_str("incomplete HTTP request"),
            Self::BadRequest(detail) => write!(f, "bad request: {detail}"),
            Self::TooLarge(detail) => write!(f, "request too large: {detail}"),
            Self::Unsupported(detail) => write!(f, "unsupported: {detail}"),
        }
    }
}

impl std::error::Error for HttpError {}

/// Parses one complete HTTP request.
pub fn parse_request(bytes: &[u8]) -> Result<Request, HttpError> {
    if bytes.is_empty() {
        return Err(HttpError::Incomplete);
    }
    let head_end = find_head_end(bytes).ok_or(HttpError::Incomplete)?;
    if head_end > MAX_HEAD_BYTES {
        return Err(HttpError::TooLarge("header block"));
    }
    let head = std::str::from_utf8(&bytes[..head_end])
        .map_err(|_| HttpError::BadRequest("header block is not UTF-8"))?;
    let mut lines = head
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line));
    let request_line = lines.next().ok_or(HttpError::BadRequest("missing request line"))?;
    if request_line.len() > 8192 {
        return Err(HttpError::TooLarge("request line"));
    }
    let mut parts = request_line.split_whitespace();
    let method_text = parts.next().ok_or(HttpError::BadRequest("missing method"))?;
    let target = parts.next().ok_or(HttpError::BadRequest("missing target"))?;
    let version = parts.next().ok_or(HttpError::BadRequest("missing version"))?;
    if parts.next().is_some() {
        return Err(HttpError::BadRequest("extra request-line fields"));
    }
    let method = Method::parse(method_text).ok_or(HttpError::Unsupported("method"))?;
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HttpError::Unsupported("HTTP version"));
    }
    if !target.starts_with('/') {
        return Err(HttpError::BadRequest("target must start with /"));
    }
    let (raw_path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    let path = percent_decode(raw_path)?;
    if path.len() > MAX_PATH_CHARS || path.contains("..") || path.contains('\\') {
        return Err(HttpError::BadRequest("invalid path"));
    }
    let query = Query::parse(raw_query)?;

    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(HttpError::TooLarge("too many headers"));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or(HttpError::BadRequest("malformed header"))?;
        let name = name.trim();
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(HttpError::BadRequest("invalid header name"));
        }
        let value = value.trim();
        if value.len() > 4096 {
            return Err(HttpError::TooLarge("header value"));
        }
        headers.push((name.to_ascii_lowercase(), value.to_owned()));
    }

    if headers.iter().any(|(name, _)| name == "transfer-encoding") {
        return Err(HttpError::Unsupported("chunked transfer encoding"));
    }
    if headers
        .iter()
        .filter(|(name, _)| name == "content-length")
        .count()
        > 1
    {
        return Err(HttpError::BadRequest("duplicate content-length"));
    }
    let content_length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .map(|(_, value)| {
            value
                .parse::<usize>()
                .map_err(|_| HttpError::BadRequest("invalid content-length"))
        })
        .transpose()?
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return Err(HttpError::TooLarge("body"));
    }
    let body_start = head_end + delimiter_len(bytes, head_end);
    let available = bytes.len().saturating_sub(body_start);
    if available < content_length {
        return Err(HttpError::Incomplete);
    }
    if available > content_length {
        return Err(HttpError::BadRequest("trailing pipelined data"));
    }
    if method == Method::Get && content_length > 0 {
        return Err(HttpError::BadRequest("GET body is not supported"));
    }
    let body = bytes[body_start..body_start + content_length].to_vec();
    Ok(Request {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn find_head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
        .or_else(|| bytes.windows(2).position(|window| window == b"\n\n"))
}

fn delimiter_len(bytes: &[u8], end: usize) -> usize {
    if bytes.get(end..end + 4) == Some(b"\r\n\r\n") {
        4
    } else {
        2
    }
}

fn percent_decode(input: &str) -> Result<String, HttpError> {
    let mut output = Vec::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(HttpError::BadRequest("truncated percent escape"));
            }
            let high = hex_value(bytes[index + 1])?;
            let low = hex_value(bytes[index + 2])?;
            output.push(high << 4 | low);
            index += 3;
        } else {
            let ch = input[index..]
                .chars()
                .next()
                .ok_or(HttpError::BadRequest("invalid UTF-8 in target"))?;
            let mut buffer = [0u8; 4];
            output.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
            index += ch.len_utf8();
        }
    }
    let decoded = String::from_utf8(output)
        .map_err(|_| HttpError::BadRequest("percent escape is not UTF-8"))?;
    if decoded.chars().any(|ch| ch.is_control()) {
        return Err(HttpError::BadRequest("control character in target"));
    }
    Ok(decoded)
}

fn hex_value(byte: u8) -> Result<u8, HttpError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(HttpError::BadRequest("invalid percent escape")),
    }
}

/// HTTP response with security headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    /// Status code.
    pub status: u16,
    /// Content type.
    pub content_type: String,
    /// Body bytes.
    pub body: Vec<u8>,
    /// Additional headers.
    pub extra_headers: Vec<(String, String)>,
}

impl Response {
    /// Creates an empty response.
    #[must_use]
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8".to_owned(),
            body: Vec::new(),
            extra_headers: Vec::new(),
        }
    }

    /// JSON response.
    #[must_use]
    pub fn json(status: u16, value: &Json) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8".to_owned(),
            body: value.to_string().into_bytes(),
            extra_headers: Vec::new(),
        }
    }

    /// JSON error object.
    #[must_use]
    pub fn error(status: u16, message: &str) -> Self {
        let value = Json::object()
            .with("error", message)
            .with("status", u64::from(status));
        Self::json(status, &value)
    }

    /// HTML response.
    #[must_use]
    pub fn html(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            content_type: "text/html; charset=utf-8".to_owned(),
            body: body.into().into_bytes(),
            extra_headers: Vec::new(),
        }
    }

    /// JavaScript response.
    #[must_use]
    pub fn javascript(body: &'static str) -> Self {
        Self {
            status: 200,
            content_type: "text/javascript; charset=utf-8".to_owned(),
            body: body.as_bytes().to_vec(),
            extra_headers: Vec::new(),
        }
    }

    /// CSS response.
    #[must_use]
    pub fn css(body: &'static str) -> Self {
        Self {
            status: 200,
            content_type: "text/css; charset=utf-8".to_owned(),
            body: body.as_bytes().to_vec(),
            extra_headers: Vec::new(),
        }
    }

    /// Plain-text response.
    #[must_use]
    pub fn text(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8".to_owned(),
            body: body.into().into_bytes(),
            extra_headers: Vec::new(),
        }
    }

    /// Adds a header; CR/LF are stripped at serialization time.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_headers.push((name.into(), value.into()));
        self
    }

    /// Adds a `Set-Cookie` header with strict loopback-safe defaults.
    #[must_use]
    pub fn cookie(mut self, name: &str, value: &str) -> Self {
        self.extra_headers.push((
            "Set-Cookie".to_owned(),
            format!("{name}={value}; HttpOnly; SameSite=Strict; Path=/"),
        ));
        self
    }

    /// Serializes the response. HEAD responses omit the body.
    #[must_use]
    pub fn serialize(&self, head_only: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.body.len() + 512);
        out.extend_from_slice(
            format!("HTTP/1.1 {} {}\r\n", self.status, reason(self.status)).as_bytes(),
        );
        out.extend_from_slice(format!("Content-Type: {}\r\n", self.content_type).as_bytes());
        out.extend_from_slice(format!("Content-Length: {}\r\n", self.body.len()).as_bytes());
        out.extend_from_slice(b"Connection: close\r\n");
        out.extend_from_slice(b"Cache-Control: no-store\r\n");
        out.extend_from_slice(b"X-Content-Type-Options: nosniff\r\n");
        out.extend_from_slice(b"Referrer-Policy: no-referrer\r\n");
        out.extend_from_slice(
            b"Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n",
        );
        for (name, value) in &self.extra_headers {
            let name = sanitize_header(name);
            let value = sanitize_header(value);
            out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        if !head_only {
            out.extend_from_slice(&self.body);
        }
        out
    }
}

fn sanitize_header(value: &str) -> String {
    value
        .chars()
        .filter(|ch| *ch != '\r' && *ch != '\n' && *ch != '\0')
        .collect()
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_get_with_query() {
        let raw = b"GET /api/health?token=abc&x=1%202 HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let request = parse_request(raw).unwrap();
        assert_eq!(request.method, Method::Get);
        assert_eq!(request.path, "/api/health");
        assert_eq!(request.query.get("token"), Some("abc"));
        assert_eq!(request.query.get("x"), Some("1 2"));
        assert_eq!(request.header("HOST"), Some("localhost"));
        assert!(request.body.is_empty());
    }

    #[test]
    fn parses_post_body() {
        let raw = b"POST /api/simulate HTTP/1.1\r\nContent-Length: 7\r\nContent-Type: application/json\r\n\r\n{\"a\":1}";
        let request = parse_request(raw).unwrap();
        assert_eq!(request.method, Method::Post);
        assert_eq!(request.body_str().unwrap(), r#"{"a":1}"#);
        assert_eq!(request.header("content-type"), Some("application/json"));
    }

    #[test]
    fn accepts_lf_only_line_endings() {
        let raw = b"GET / HTTP/1.1\nHost: x\n\n";
        assert_eq!(parse_request(raw).unwrap().path, "/");
    }

    #[test]
    fn incomplete_requests_ask_for_more() {
        assert_eq!(parse_request(b""), Err(HttpError::Incomplete));
        assert_eq!(parse_request(b"GET / HTTP/1.1\r\n"), Err(HttpError::Incomplete));
        let head = b"POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nabc";
        assert_eq!(parse_request(head), Err(HttpError::Incomplete));
    }

    #[test]
    fn rejects_bad_request_shapes() {
        let cases: &[&[u8]] = &[
            b"PUT / HTTP/1.1\r\n\r\n",
            b"GET / HTTP/2.0\r\n\r\n",
            b"GET http://x/ HTTP/1.1\r\n\r\n",
            b"GET / HTTP/1.1\r\nBad Header: x\r\n\r\n",
            b"GET / HTTP/1.1\r\nContent-Length: nope\r\n\r\n",
            b"GET / HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc",
            b"GET /.. HTTP/1.1\r\n\r\n",
            b"GET /%zz HTTP/1.1\r\n\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ];
        for raw in cases {
            assert!(parse_request(raw).is_err(), "accepted {:?}", String::from_utf8_lossy(raw));
        }
    }

    #[test]
    fn rejects_duplicate_or_oversized_bodies() {
        let raw = b"POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\nx";
        assert!(parse_request(raw).is_err());
        let header = format!(
            "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY_BYTES + 1
        );
        assert!(matches!(
            parse_request(header.as_bytes()),
            Err(HttpError::TooLarge(_))
        ));
    }

    #[test]
    fn query_limits_and_decoding() {
        assert!(Query::parse("a=1&b=2").is_ok());
        assert!(Query::parse("a=%00").is_err());
        assert!(Query::parse("a=%").is_err());
        assert!(Query::parse("a=%4").is_err());
        assert!(Query::parse("a=%zz").is_err());
        assert!(Query::parse(&"a=1&".repeat(40)).is_err());
        assert!(Query::parse(&format!("a={}", "x".repeat(MAX_QUERY_VALUE + 1))).is_err());
        assert_eq!(Query::parse("a=hello+world").unwrap().get("a"), Some("hello world"));
    }

    #[test]
    fn duplicate_query_keys_keep_first_value() {
        let query = Query::parse("token=first&token=second").unwrap();
        assert_eq!(query.get("token"), Some("first"));
        assert_eq!(query.len(), 2);
    }

    #[test]
    fn responses_include_security_headers_and_body() {
        let response = Response::json(200, &Json::object().with("ok", true))
            .cookie("qubit_token", "abc")
            .header("X-Test", "v\r\nInjected: 1");
        let bytes = response.serialize(false);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("Content-Type: application/json"));
        assert!(text.contains("Cache-Control: no-store"));
        assert!(text.contains("Content-Security-Policy"));
        assert!(text.contains("Set-Cookie: qubit_token=abc; HttpOnly; SameSite=Strict; Path=/"));
        assert!(text.contains("X-Test: vInjected: 1"));
        assert!(text.ends_with(r#"{"ok":true}"#));
    }

    #[test]
    fn head_response_omits_body_but_keeps_length() {
        let response = Response::text(200, "hello");
        let text = String::from_utf8(response.serialize(true)).unwrap();
        assert!(text.contains("Content-Length: 5"));
        assert!(text.ends_with("\r\n\r\n"));
    }

    #[test]
    fn error_response_shape() {
        let response = Response::error(404, "missing");
        let text = String::from_utf8(response.serialize(false)).unwrap();
        assert!(text.starts_with("HTTP/1.1 404 Not Found"));
        assert!(text.contains(r#""status":404"#));
    }

    #[test]
    fn method_and_status_helpers() {
        assert_eq!(Method::parse("GET"), Some(Method::Get));
        assert_eq!(Method::parse("get"), None);
        assert_eq!(Method::Post.as_str(), "POST");
        for status in [200, 201, 204, 400, 401, 403, 404, 405, 413, 415, 429, 500, 503, 599] {
            assert!(!reason(status).is_empty());
        }
    }
}
