//! Headless Studio acceptance tests over the real loopback HTTP/SSE server.

use qubit_studio::json::{Json, parse};
use qubit_studio::{StudioConfig, StudioHandle, run};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const TOKEN: &str = "conformance-token";

fn start() -> StudioHandle {
    run(StudioConfig {
        port: 0,
        open_browser: false,
        token: Some(TOKEN.to_owned()),
        announce: false,
    })
    .expect("server starts")
}

fn http(handle: &StudioHandle, raw: &str) -> String {
    let mut stream = TcpStream::connect(handle.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    String::from_utf8_lossy(&response).into_owned()
}

fn body(response: &str) -> &str {
    response.split_once("\r\n\r\n").map_or("", |(_, body)| body)
}

fn json_body(response: &str) -> Json {
    parse(body(response)).expect("valid JSON response")
}

fn post(handle: &StudioHandle, path: &str, body: &str) -> String {
    http(
        handle,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: localhost\r\nX-Qubit-Token: {TOKEN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}

#[test]
fn health_auth_and_static_assets() {
    let server = start();
    let unauthorized = http(&server, "GET /api/health HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(unauthorized.starts_with("HTTP/1.1 401"));
    let index = http(&server, &format!("GET /?token={TOKEN} HTTP/1.1\r\nHost: x\r\n\r\n"));
    assert!(index.starts_with("HTTP/1.1 200"));
    assert!(index.contains("Set-Cookie: qubit_token="));
    assert!(index.contains("QUBIT"));
    let health = http(
        &server,
        &format!("GET /api/health HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: {TOKEN}\r\n\r\n"),
    );
    let payload = json_body(&health);
    assert_eq!(payload.get("ok"), Some(&Json::Bool(true)));
    assert_eq!(payload.get("version").and_then(Json::as_str), Some("0.1.0"));
    server.shutdown();
}

#[test]
fn simulation_api_is_deterministic_across_requests() {
    let server = start();
    let request = r#"{"qasm":"OPENQASM 2.0; qreg q[2]; creg c[2]; h q[0]; cx q[0],q[1]; measure q -> c;","shots":64,"seed":17,"trace":true}"#;
    let first = post(&server, "/api/simulate", request);
    let second = post(&server, "/api/simulate", request);
    assert!(first.starts_with("HTTP/1.1 200"));
    let a = json_body(&first);
    let b = json_body(&second);
    assert_eq!(
        a.get("stats").and_then(|s| s.get("trace_hash")),
        b.get("stats").and_then(|s| s.get("trace_hash"))
    );
    assert_eq!(
        a.get("histogram").and_then(|h| h.get("total")),
        Some(&Json::Number(64.0))
    );
    assert_eq!(
        a.get("steps").and_then(Json::as_array).map(<[Json]>::len),
        Some(4)
    );
    assert_eq!(
        a.get("stats").and_then(|s| s.get("unitary")).and_then(Json::as_bool),
        Some(true)
    );
    server.shutdown();
}

#[test]
fn validate_optimize_and_format_flow() {
    let server = start();
    let validate = post(
        &server,
        "/api/validate",
        r#"{"qasm":"OPENQASM 2.0; qreg q[2]; h q[0]; h q[0]; x q[1];"}"#,
    );
    assert_eq!(
        json_body(&validate).get("circuit").and_then(|c| c.get("ops")).and_then(Json::as_f64),
        Some(3.0)
    );
    let optimize = post(
        &server,
        "/api/optimize",
        r#"{"qasm":"OPENQASM 2.0; qreg q[2]; h q[0]; h q[0]; x q[1];"}"#,
    );
    let payload = json_body(&optimize);
    assert_eq!(
        payload.get("equivalence").and_then(|e| e.get("status")).and_then(Json::as_str),
        Some("equivalent")
    );
    assert_eq!(
        payload.get("stats").and_then(|s| s.get("optimized_ops")).and_then(Json::as_f64),
        Some(1.0)
    );
    let format = post(&server, "/api/format", r#"{"qasm":"OPENQASM 2.0;qreg q[1];h q[0];"}"#);
    let qasm = json_body(&format).get("qasm").and_then(Json::as_str).unwrap().to_owned();
    assert!(qasm.contains("include \"qelib1.inc\";"));
    server.shutdown();
}

#[test]
fn jobs_stream_over_sse_end_to_end() {
    let server = start();
    let create = post(
        &server,
        "/api/jobs",
        r#"{"qasm":"OPENQASM 2.0; qreg q[2]; creg c[2]; h q[0]; cx q[0],q[1]; measure q -> c;","shots":32,"seed":4}"#,
    );
    let created = json_body(&create);
    let id = created.get("id").and_then(Json::as_str).unwrap();
    let stream = http(
        &server,
        &format!("GET /api/events?id={id}&token={TOKEN} HTTP/1.1\r\nHost: x\r\n\r\n"),
    );
    assert!(stream.contains("text/event-stream"));
    assert!(stream.contains("\"type\":\"result\""));
    assert!(stream.contains("\"type\":\"done\""));
    assert!(stream.contains("\"histogram\""));
    server.shutdown();
}

#[test]
fn errors_are_typed_and_bounded() {
    let server = start();
    let invalid = post(&server, "/api/simulate", r#"{"qasm":"OPENQASM 3.0; qreg q[2];"}"#);
    let payload = json_body(&invalid);
    assert_eq!(payload.get("ok"), Some(&Json::Bool(false)));
    assert_eq!(payload.get("kind").and_then(Json::as_str), Some("qasm"));
    assert!(invalid.starts_with("HTTP/1.1 400"));

    let missing = post(&server, "/api/simulate", r#"{"shots":2}"#);
    assert!(missing.starts_with("HTTP/1.1 400"));

    let wrong_method = http(
        &server,
        &format!("GET /api/simulate HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: {TOKEN}\r\n\r\n"),
    );
    assert!(wrong_method.starts_with("HTTP/1.1 405"));

    let not_found = http(
        &server,
        &format!("GET /nope HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: {TOKEN}\r\n\r\n"),
    );
    assert!(not_found.starts_with("HTTP/1.1 404"));
    server.shutdown();
}

#[test]
fn concurrent_requests_are_handled() {
    let server = start();
    let addr = server.addr;
    let token = TOKEN.to_owned();
    let mut threads = Vec::new();
    for _ in 0..8 {
        let token = token.clone();
        threads.push(std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            stream
                .write_all(
                    format!("GET /api/health HTTP/1.1\r\nHost: x\r\nX-Qubit-Token: {token}\r\n\r\n")
                        .as_bytes(),
                )
                .unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            assert!(response.starts_with("HTTP/1.1 200"));
        }));
    }
    for thread in threads {
        thread.join().unwrap();
    }
    server.shutdown();
}
