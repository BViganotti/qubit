//! Error-surface tests: typed failures, bounds and messages.

use qubit_core::{Circuit, CoreError, Gate, GateKind, StateVector};

#[test]
fn statevector_errors_are_typed_and_displayable() {
    let error = StateVector::new(0).unwrap_err();
    assert!(matches!(error, CoreError::QubitCount { .. }));
    assert!(!error.to_string().is_empty());
    let error = StateVector::from_amplitudes(2, vec![qubit_core::Complex::ONE; 3]).unwrap_err();
    assert!(matches!(error, CoreError::StateLength { .. }));
    let error = StateVector::from_amplitudes(
        1,
        vec![qubit_core::Complex::ZERO, qubit_core::Complex::ZERO],
    )
    .unwrap_err();
    assert!(matches!(error, CoreError::ZeroNorm));
    let error = StateVector::new(21).unwrap_err();
    assert!(matches!(error, CoreError::QubitCount { .. }));
}

#[test]
fn circuit_and_gate_errors_are_rejected() {
    let mut circuit = Circuit::new(2, 1).unwrap();
    assert!(circuit.add_gate(GateKind::Cx, vec![0, 0], vec![]).is_err());
    assert!(circuit.add_measure(2, 0).is_err());
    assert!(circuit.add_measure(0, 1).is_err());
    assert!(circuit.add_reset(9).is_err());
    assert!(Gate::new(GateKind::Cx, vec![0], vec![]).is_err());
    assert!(Gate::new(GateKind::Rx, vec![0], vec![f64::NAN]).is_err());
    assert!(Gate::new(GateKind::H, vec![0], vec![1.0]).is_err());
    let mut state = StateVector::new(1).unwrap();
    assert!(state
        .apply_matrix(&[0], &[qubit_core::Complex::ONE])
        .is_err());
    assert!(state.apply_1q(0, &[qubit_core::Complex::ONE; 4]).is_ok());
}

#[test]
fn qasm_errors_expose_positions_and_families() {
    use qubit_qasm::parse;

    let cases: &[(&str, &str)] = &[
        ("OPENQASM 3.0; qreg q[1];", "OpenQASM"),
        ("OPENQASM 2.0; qreg q[0];", "register"),
        ("OPENQASM 2.0; qreg q[1]; bogus q[0];", "unknown gate"),
        ("OPENQASM 2.0; qreg q[1]; h q[2];", "outside"),
        ("OPENQASM 2.0; qreg q[1]; rx(1/0) q[0];", "division"),
        ("OPENQASM 2.0; qreg q[1]; h q[0]", "expected"),
        ("OPENQASM 2.0; qreg q[1]; \"unterminated", "unterminated"),
        ("OPENQASM 2.0; qreg q[1]; /* open", "comment"),
    ];
    for (source, needle) in cases {
        let error = parse(source).unwrap_err();
        assert!(!error.to_string().is_empty(), "{source}");
        assert!(
            error.to_string().to_lowercase().contains(&needle.to_lowercase()),
            "source={source:?} error={error}"
        );
    }
}

#[test]
fn noise_errors_are_rejected_at_construction_and_validation() {
    use qubit_core::Rng;
    use qubit_noise::{Channel, ChannelKind, NoiseEvent, NoiseSchedule, apply_channel};

    for probability in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
        assert!(Channel::new(ChannelKind::BitFlip, probability).is_err());
    }
    assert!(Channel::parse("does_not_exist", 0.1).is_err());
    let mut state = StateVector::new(1).unwrap();
    let mut rng = Rng::new(1);
    let channel = Channel::new(ChannelKind::BitFlip, 0.1).unwrap();
    assert!(apply_channel(&mut state, 4, channel, &mut rng).is_err());
    let mut schedule = NoiseSchedule::new();
    schedule
        .add(NoiseEvent {
            after_op: 3,
            qubit: 0,
            channel,
        })
        .unwrap();
    let circuit = Circuit::new(1, 0).unwrap();
    assert!(schedule.validate(&circuit).is_err());
}

#[test]
fn json_errors_are_precise() {
    use qubit_studio::json::{JsonError, parse, parse_with_limits};

    let cases = [
        ("", JsonError::UnexpectedEof),
        ("[1,]", JsonError::Expected {
            what: "array value after comma",
            pos: 3,
        }),
        ("{\"a\":1,\"a\":2}", JsonError::DuplicateKey {
            key: "a".to_owned(),
            pos: 7,
        }),
        ("\"\\ud800\"", JsonError::InvalidUnicode { pos: 7 }),
        ("1e", JsonError::InvalidNumber { pos: 0 }),
        ("[1] trailing", JsonError::Trailing { pos: 4 }),
    ];
    for (source, expected) in cases {
        let error = parse(source).unwrap_err();
        assert_eq!(error, expected, "source={source:?}");
    }
    assert!(matches!(
        parse_with_limits("[1,2,3]", 8, 1).unwrap_err(),
        JsonError::TooManyNodes { .. }
    ));
}

#[test]
fn http_errors_map_to_typed_failures_and_statuses() {
    use qubit_studio::http::{HttpError, parse_request};

    assert_eq!(parse_request(b""), Err(HttpError::Incomplete));
    assert!(matches!(
        parse_request(b"PUT / HTTP/1.1\r\n\r\n"),
        Err(HttpError::Unsupported(_))
    ));
    assert!(matches!(
        parse_request(b"GET / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"),
        Err(HttpError::Unsupported(_))
    ));
    assert!(matches!(
        parse_request(b"GET / HTTP/1.1\r\nBad Header: x\r\n\r\n"),
        Err(HttpError::BadRequest(_))
    ));
    assert!(matches!(
        parse_request(b"GET /%00 HTTP/1.1\r\n\r\n"),
        Err(HttpError::BadRequest(_))
    ));
    let too_large = format!("GET / HTTP/1.1\r\nX-Pad: {}\r\n\r\n", "a".repeat(70_000));
    assert!(matches!(
        parse_request(too_large.as_bytes()),
        Err(HttpError::TooLarge(_))
    ));
}

#[test]
fn studio_api_errors_have_status_and_kind() {
    use qubit_studio::api::{self, ApiState};
    use qubit_studio::http::{Method, Query, Request};
    use qubit_studio::json::parse;
    use std::sync::Arc;

    let state = Arc::new(ApiState::new());
    let request = Request {
        method: Method::Post,
        path: "/api/simulate".to_owned(),
        query: Query::default(),
        headers: Vec::new(),
        body: br#"{"qasm":"OPENQASM 2.0; qreg q[1]; h q[9];"}"#.to_vec(),
    };
    let response = api::handle(&request, &state);
    assert_eq!(response.status, 400);
    let payload = parse(&String::from_utf8(response.body).unwrap()).unwrap();
    assert_eq!(payload.get("ok"), Some(&qubit_studio::json::Json::Bool(false)));
    assert_eq!(payload.get("kind").and_then(qubit_studio::json::Json::as_str), Some("qasm"));

    let wrong_method = Request {
        method: Method::Get,
        path: "/api/simulate".to_owned(),
        query: Query::default(),
        headers: Vec::new(),
        body: Vec::new(),
    };
    assert_eq!(api::handle(&wrong_method, &state).status, 405);
    assert_eq!(api::handle(&Request {
        method: Method::Get,
        path: "/nope".to_owned(),
        query: Query::default(),
        headers: Vec::new(),
        body: Vec::new(),
    }, &state).status, 404);
}
