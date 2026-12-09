//! Embedded loopback HTTP/SSE server.
//!
//! The listener binds only to `127.0.0.1`. Every request is authenticated with
//! a per-run random token; the initial browser URL carries the token, the index
//! response plants an HttpOnly cookie, and API calls may also use an
//! `X-Qubit-Token` header. Connections and request bodies are hard-capped.

use crate::api::{self, ApiState};
use crate::assets;
use crate::http::{
    HttpError, MAX_BODY_BYTES, MAX_HEAD_BYTES, Method, Request, Response, parse_request,
};
use crate::json::Json;
use std::fs::File;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Maximum concurrent connections.
pub const MAX_CONNECTIONS: usize = 32;
/// Maximum time to wait for a request to arrive/complete.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum time an SSE stream may stay open.
pub const EVENT_TIMEOUT: Duration = Duration::from_secs(60);

/// Server configuration.
#[derive(Clone, Debug)]
pub struct StudioConfig {
    /// Loopback port; 0 chooses an ephemeral port.
    pub port: u16,
    /// Whether to launch the default browser.
    pub open_browser: bool,
    /// Optional fixed token (tests); random when absent.
    pub token: Option<String>,
    /// Print the URL to stdout.
    pub announce: bool,
}

impl Default for StudioConfig {
    fn default() -> Self {
        Self {
            port: 0,
            open_browser: true,
            token: None,
            announce: true,
        }
    }
}

/// Server startup failures.
#[derive(Debug)]
pub enum ServerError {
    /// Could not bind the loopback listener.
    Bind(std::io::Error),
    /// Could not inspect the bound address.
    Address(std::io::Error),
    /// Could not spawn the accept thread.
    Thread(std::io::Error),
}

impl std::fmt::Display for ServerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bind(error) => write!(f, "could not bind 127.0.0.1: {error}"),
            Self::Address(error) => write!(f, "could not read server address: {error}"),
            Self::Thread(error) => write!(f, "could not start server thread: {error}"),
        }
    }
}

impl std::error::Error for ServerError {}

/// Handle to a running Studio server.
pub struct StudioHandle {
    /// Bound socket address.
    pub addr: SocketAddr,
    /// Per-run authentication token.
    pub token: String,
    /// Browser URL including the token.
    pub url: String,
    state: Arc<ApiState>,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl StudioHandle {
    /// Shared API state (for diagnostics and tests).
    #[must_use]
    pub fn state(&self) -> Arc<ApiState> {
        Arc::clone(&self.state)
    }

    /// Blocks until the accept loop stops.
    pub fn wait(mut self) {
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    /// Requests shutdown and joins the accept loop.
    pub fn shutdown(mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for StudioHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

/// Starts the Studio server. The accept loop runs on a background thread.
pub fn run(config: StudioConfig) -> Result<StudioHandle, ServerError> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, config.port)).map_err(ServerError::Bind)?;
    let addr = listener.local_addr().map_err(ServerError::Address)?;
    if !addr.ip().is_loopback() {
        return Err(ServerError::Bind(std::io::Error::new(
            std::io::ErrorKind::AddrNotAvailable,
            "listener is not loopback",
        )));
    }
    let token = config.token.unwrap_or_else(random_token);
    let state = Arc::new(ApiState::new());
    let shutdown = Arc::new(AtomicBool::new(false));
    let url = format!("http://127.0.0.1:{}/?token={}", addr.port(), token);
    if config.announce {
        println!("Qubit Studio: {url}");
        println!("Serving only on 127.0.0.1. Press Ctrl-C to stop.");
    }
    let state_for_thread = Arc::clone(&state);
    let shutdown_for_thread = Arc::clone(&shutdown);
    let token_for_thread = token.clone();
    let join = thread::Builder::new()
        .name("qubit-accept".to_owned())
        .spawn(move || {
            accept_loop(
                listener,
                state_for_thread,
                token_for_thread,
                shutdown_for_thread,
            );
        })
        .map_err(ServerError::Thread)?;
    if config.open_browser {
        open_browser(&url);
    }
    Ok(StudioHandle {
        addr,
        token,
        url,
        state,
        shutdown,
        join: Some(join),
    })
}

fn accept_loop(
    listener: TcpListener,
    state: Arc<ApiState>,
    token: String,
    shutdown: Arc<AtomicBool>,
) {
    if listener.set_nonblocking(true).is_err() {
        return;
    }
    let active = Arc::new(AtomicUsize::new(0));
    while !shutdown.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                if !peer.ip().is_loopback() {
                    continue;
                }
                let count = active.fetch_add(1, Ordering::SeqCst);
                if count >= MAX_CONNECTIONS {
                    active.fetch_sub(1, Ordering::SeqCst);
                    let mut stream = stream;
                    let _ = stream.write_all(
                        Response::error(503, "too many connections")
                            .serialize(false)
                            .as_slice(),
                    );
                    continue;
                }
                let state = Arc::clone(&state);
                let token = token.clone();
                let active = Arc::clone(&active);
                let spawn = thread::Builder::new()
                    .name("qubit-conn".to_owned())
                    .spawn(move || {
                        let _guard = ConnectionGuard(active);
                        handle_connection(stream, &state, &token);
                    });
                if spawn.is_err() {
                    // The closure owns the stream; dropping it closes the socket.
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(8));
            }
            Err(_) => break,
        }
    }
}

struct ConnectionGuard(Arc<AtomicUsize>);

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn handle_connection(mut stream: TcpStream, state: &Arc<ApiState>, token: &str) {
    let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT));
    let _ = stream.set_write_timeout(Some(REQUEST_TIMEOUT));
    let _ = stream.set_nodelay(true);
    let request = match read_request(&mut stream) {
        Ok(request) => request,
        Err(error) => {
            let response = http_error_response(&error);
            let _ = stream.write_all(response.serialize(false).as_slice());
            return;
        }
    };
    if request.method == Method::Get && request.path == "/api/events" {
        if !authorized(&request, token) {
            let response = Response::error(401, "unauthorized");
            let _ = stream.write_all(response.serialize(false).as_slice());
            return;
        }
        let Some(job) = request.query.get("id") else {
            let response = Response::error(400, "missing job id");
            let _ = stream.write_all(response.serialize(false).as_slice());
            return;
        };
        stream_events(&mut stream, state, job);
        return;
    }
    let response = route(&request, state, token);
    let head_only = request.method == Method::Head;
    let _ = stream.write_all(response.serialize(head_only).as_slice());
}

fn route(request: &Request, state: &Arc<ApiState>, token: &str) -> Response {
    if !authorized(request, token) {
        return Response::error(401, "unauthorized; open the Studio URL with its token");
    }
    match (request.method, request.path.as_str()) {
        (Method::Get | Method::Head, "/") | (Method::Get | Method::Head, "/index.html") => {
            Response::html(assets::INDEX_HTML).cookie("qubit_token", token)
        }
        (Method::Get | Method::Head, "/style.css") => Response::css(assets::STYLE_CSS),
        (Method::Get | Method::Head, "/app.js") => Response::javascript(assets::APP_JS),
        (Method::Get | Method::Head, "/favicon.svg") => Response {
            status: 200,
            content_type: "image/svg+xml".to_owned(),
            body: assets::FAVICON_SVG.as_bytes().to_vec(),
            extra_headers: Vec::new(),
        },
        (Method::Get, path) if path.starts_with("/api/") => api::handle(request, state),
        (Method::Post, path) if path.starts_with("/api/") => api::handle(request, state),
        (_, "/api/events") => Response::error(405, "method not allowed"),
        (Method::Get | Method::Head, path) if path.starts_with("/api/") => {
            Response::error(405, "method not allowed")
        }
        _ => Response::error(404, "not found"),
    }
}

fn authorized(request: &Request, token: &str) -> bool {
    if let Some(value) = request.header("x-qubit-token") {
        if constant_time_eq(value.as_bytes(), token.as_bytes()) {
            return true;
        }
    }
    if let Some(value) = request.query.get("token") {
        if constant_time_eq(value.as_bytes(), token.as_bytes()) {
            return true;
        }
    }
    if let Some(cookie) = request.header("cookie") {
        for part in cookie.split(';') {
            let part = part.trim();
            if let Some(value) = part.strip_prefix("qubit_token=") {
                if constant_time_eq(value.as_bytes(), token.as_bytes()) {
                    return true;
                }
            }
        }
    }
    false
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in a.iter().zip(b) {
        difference |= left ^ right;
    }
    difference == 0
}

fn read_request(stream: &mut TcpStream) -> Result<Request, HttpError> {
    let limit = MAX_HEAD_BYTES + MAX_BODY_BYTES + 16;
    let mut buffer = Vec::with_capacity(8192);
    loop {
        let mut chunk = [0u8; 8192];
        match stream.read(&mut chunk) {
            Ok(0) => {
                return parse_request(&buffer);
            }
            Ok(count) => {
                buffer.extend_from_slice(&chunk[..count]);
                if buffer.len() > limit {
                    return Err(HttpError::TooLarge("request"));
                }
                match parse_request(&buffer) {
                    Ok(request) => return Ok(request),
                    Err(HttpError::Incomplete) => {}
                    Err(error) => return Err(error),
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(HttpError::BadRequest("request timed out"));
            }
            Err(_) => return Err(HttpError::BadRequest("read failed")),
        }
    }
}

fn http_error_response(error: &HttpError) -> Response {
    match error {
        HttpError::TooLarge(_) => Response::error(413, &error.to_string()),
        HttpError::Unsupported(_) => Response::error(405, &error.to_string()),
        _ => Response::error(400, &error.to_string()),
    }
}

fn stream_events(stream: &mut TcpStream, state: &Arc<ApiState>, job_id: &str) {
    let header = "HTTP/1.1 200 OK\r\n\
Content-Type: text/event-stream; charset=utf-8\r\n\
Cache-Control: no-store\r\n\
Connection: close\r\n\
X-Content-Type-Options: nosniff\r\n\
X-Accel-Buffering: no\r\n\
\r\n";
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }
    let _ = stream.flush();
    let started = Instant::now();
    let mut cursor = 0usize;
    let mut idle_ticks = 0u32;
    loop {
        let poll = state.jobs.poll(job_id, cursor);
        if !poll.found {
            let event = Json::object()
                .with("type", "error")
                .with("error", "job not found or expired");
            let _ = write_sse(stream, &event);
            return;
        }
        if !poll.events.is_empty() {
            idle_ticks = 0;
            for event in &poll.events {
                if write_sse(stream, event).is_err() {
                    return;
                }
                cursor += 1;
            }
            if stream.flush().is_err() {
                return;
            }
        }
        if poll.done && poll.events.is_empty() {
            return;
        }
        if started.elapsed() > EVENT_TIMEOUT {
            let event = Json::object()
                .with("type", "error")
                .with("error", "event stream timed out");
            let _ = write_sse(stream, &event);
            return;
        }
        idle_ticks += 1;
        if idle_ticks % 50 == 0 {
            let _ = stream.write_all(b": keepalive\n\n");
            let _ = stream.flush();
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn write_sse(stream: &mut TcpStream, event: &Json) -> std::io::Result<()> {
    stream.write_all(format!("data: {}\n\n", event.to_string()).as_bytes())
}

/// Generates a 256-bit random token from `/dev/urandom`, with a deterministic
/// fallback that is still process-unique when the device is unavailable.
fn random_token() -> String {
    let mut bytes = [0u8; 32];
    let mut filled = false;
    if let Ok(mut file) = File::open("/dev/urandom") {
        if file.read_exact(&mut bytes).is_ok() {
            filled = true;
        }
    }
    if !filled {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let pid = std::process::id() as u128;
        let address = &bytes as *const u8 as usize as u128;
        let mut state = (time ^ (pid << 32) ^ address).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for byte in &mut bytes {
            state ^= state >> 30;
            state = state.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            state ^= state >> 27;
            *byte = (state & 0xff) as u8;
        }
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn open_browser(url: &str) {
    let result = if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/C", "start", "", url]).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    if result.is_err() {
        eprintln!("Qubit Studio could not open a browser automatically. Open: {url}");
    }
}

/// True when an address is the loopback interface.
#[must_use]
pub fn is_loopback(ip: IpAddr) -> bool {
    ip.is_loopback()
}

/// Builds the default browser URL for a handle.
#[must_use]
pub fn browser_url(addr: &SocketAddr, token: &str) -> String {
    format!("http://127.0.0.1:{}/?token={}", addr.port(), token)
}

/// Needed by `main` to ensure the server address is loopback before opening.
#[must_use]
pub fn local_addr(addr: &SocketAddr) -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;
    use std::time::Instant;

    struct TestServer {
        handle: StudioHandle,
    }

    impl TestServer {
        fn start() -> Self {
            let handle = run(StudioConfig {
                port: 0,
                open_browser: false,
                token: Some("testtoken".to_owned()),
                announce: false,
            })
            .unwrap();
            Self { handle }
        }

        fn request(&self, raw: &str) -> String {
            let mut stream = TcpStream::connect(self.handle.addr).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            stream.write_all(raw.as_bytes()).unwrap();
            let mut response = Vec::new();
            let _ = stream.read_to_end(&mut response);
            String::from_utf8_lossy(&response).into_owned()
        }
    }

    #[test]
    fn index_requires_token_and_plants_cookie() {
        let server = TestServer::start();
        let unauthorized = server.request("GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(unauthorized.contains("401 Unauthorized"));
        let raw = format!(
            "GET /?token=testtoken HTTP/1.1\r\nHost: localhost\r\n\r\n"
        );
        let authorized = server.request(&raw);
        assert!(authorized.starts_with("HTTP/1.1 200 OK"));
        assert!(authorized.contains("Set-Cookie: qubit_token=testtoken"));
        assert!(authorized.contains("QUBIT Studio") || authorized.contains("QUBIT"));
        assert!(authorized.contains("Content-Security-Policy"));
    }

    #[test]
    fn static_assets_accept_cookie() {
        let server = TestServer::start();
        let css = server.request(
            "GET /style.css HTTP/1.1\r\nHost: x\r\nCookie: qubit_token=testtoken\r\n\r\n",
        );
        assert!(css.starts_with("HTTP/1.1 200 OK"));
        assert!(css.contains("text/css"));
        let js = server.request(
            "GET /app.js?token=testtoken HTTP/1.1\r\nHost: x\r\n\r\n",
        );
        assert!(js.starts_with("HTTP/1.1 200 OK"));
        assert!(js.contains("text/javascript"));
    }

    #[test]
    fn api_health_and_simulate() {
        let server = TestServer::start();
        let health = server.request(
            "GET /api/health HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: testtoken\r\n\r\n",
        );
        assert!(health.contains("200 OK"));
        assert!(health.contains("qubit-studio"));
        let body = r#"{"qasm":"OPENQASM 2.0; qreg q[1]; h q[0];","shots":8,"seed":2}"#;
        let raw = format!(
            "POST /api/simulate HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: testtoken\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let response = server.request(&raw);
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("\"histogram\""));
        assert!(response.contains("\"ok\":true"));
    }

    #[test]
    fn unauthorized_api_and_unknown_routes() {
        let server = TestServer::start();
        let unauthorized = server.request("GET /api/health HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(unauthorized.contains("401"));
        let missing = server.request(
            "GET /nope HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: testtoken\r\n\r\n",
        );
        assert!(missing.contains("404 Not Found"));
    }

    #[test]
    fn api_accepts_cookie_authentication() {
        let server = TestServer::start();
        let response = server.request(
            "GET /api/health HTTP/1.1\r\nHost: x\r\nCookie: qubit_token=testtoken\r\n\r\n",
        );
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("qubit-studio"));
        let wrong = server.request(
            "GET /api/health HTTP/1.1\r\nHost: x\r\nCookie: qubit_token=wrong\r\n\r\n",
        );
        assert!(wrong.starts_with("HTTP/1.1 401"));
    }

    #[test]
    fn sse_stream_reaches_done() {
        let server = TestServer::start();
        let body = r#"{"qasm":"OPENQASM 2.0; qreg q[1]; h q[0];","shots":8,"seed":1}"#;
        let create = format!(
            "POST /api/jobs HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: testtoken\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let created = server.request(&create);
        let json_start = created.find("\r\n\r\n").unwrap() + 4;
        let json = crate::json::parse(&created[json_start..]).unwrap();
        let id = json.get("id").and_then(Json::as_str).unwrap();
        let raw = format!(
            "GET /api/events?id={id}&token=testtoken HTTP/1.1\r\nHost: x\r\n\r\n"
        );
        let stream = server.request(&raw);
        assert!(stream.contains("200 OK"));
        assert!(stream.contains("text/event-stream"));
        assert!(stream.contains("\"type\":\"result\""));
        assert!(stream.contains("\"type\":\"done\""));
    }

    #[test]
    fn head_omits_body_and_loopback_helpers_work() {
        let server = TestServer::start();
        let response = server.request(
            "HEAD /style.css HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: testtoken\r\n\r\n",
        );
        assert!(response.contains("Content-Length:"));
        assert!(!response.contains(":root"));
        assert!(is_loopback(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        let local = local_addr(&server.handle.addr);
        assert_eq!(local.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(browser_url(&server.handle.addr, "abc").contains("token=abc"));
    }

    #[test]
    fn constant_time_compare_edges() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn server_stops() {
        let server = TestServer::start();
        let addr = server.handle.addr;
        let started = Instant::now();
        server.handle.shutdown();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err());
    }
}
