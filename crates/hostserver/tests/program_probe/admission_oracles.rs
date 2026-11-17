//! A shared behavioral matrix checks full native admission at both compiled entry points, before any earlier valid work starts.
use super::process::{self, Probe};
use serde_json::{Value, json};
use std::net::TcpListener;
const INPUT_LIMIT: usize = 1_048_576;

#[derive(Clone, Copy)]
enum Route {
    Client,
    ReadOnly,
    Queue,
}
impl Route {
    /// Only fixed product examples and explicit native scenarios can be selected by this test.
    fn probe(self) -> Probe {
        match self {
            Self::Client => Probe::Client,
            _ => Probe::Program,
        }
    }
    /// The earlier attributes operation in the client request must remain unsent after a later invalid credential.
    fn request(self, port: u16) -> Value {
        let config = json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],"ports":{"signon":port,"central":port,"command":port},"timeout_ms":10});
        match self {
            Self::Client => {
                json!({"version":1,"config":config,"operations":[{"kind":"attributes"},{"kind":"verify_signon","user":[85],"password":[65]}]})
            }
            _ => {
                json!({"version":1,"config":config,"scenario":if matches!(self,Self::Queue){"queue"}else{"read_only"},"user":[85],"password":[65],"operation_timeout_ms":10})
            }
        }
    }
    /// Select the credential owner in the route's own new schema without creating a compatibility parser.
    fn credentials(self, value: &mut Value) -> &mut Value {
        match self {
            Self::Client => &mut value["operations"][1],
            _ => value,
        }
    }
}
const ROUTES: [Route; 3] = [Route::Client, Route::ReadOnly, Route::Queue];
/// A listener exists so rejection is observably before connect, rather than a failed lookup masquerading as validation.
fn listener() -> TcpListener {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    listener
}
/// Fixed refusal bytes also prohibit a credential, invalid field fragment or serde diagnostic from escaping.
fn invalid(route: Route, bytes: Vec<u8>, listener: &TcpListener) {
    let result = process::run_probe_bytes(route.probe(), bytes, &[], false);
    assert_eq!(result.code, 2);
    assert!(result.stderr.is_empty());
    assert_eq!(
        result.stdout,
        b"{\"version\":1,\"error\":\"invalid_request\"}"
    );
    assert!(matches!(listener.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock));
}
#[test]
fn both_native_entry_points_reject_secret_container_element_and_optional_factor_shapes_before_connect()
 {
    let listener = listener();
    let port = listener.local_addr().unwrap().port();
    // A positive control proves the generic child selector really launches the client schema.
    let mut empty = Route::Client.request(port);
    empty["operations"] = json!([]);
    let control = process::run_probe_bytes(
        Probe::Client,
        serde_json::to_vec(&empty).unwrap(),
        &[],
        false,
    );
    assert_eq!(control.code, 0);
    assert!(control.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&control.stdout).unwrap(),
        json!({"version":1,"results":[]})
    );
    assert!(matches!(listener.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock));
    for route in ROUTES {
        for field in ["user", "password", "factor"] {
            for value in [
                Value::Null,
                json!(true),
                json!(65),
                json!("SYNTHETIC_SECRET_CANARY"),
                json!({"length":1,"0":65}),
                json!([null]),
                json!([[65]]),
                json!([65536]),
                json!([-1]),
                json!([65.0]),
                json!([0xd800]),
            ] {
                let mut input = route.request(port);
                route.credentials(&mut input)[field] = value;
                invalid(route, serde_json::to_vec(&input).unwrap(), &listener);
            }
        }
        for value in [
            Value::Null,
            json!(true),
            json!(1),
            json!("SYNTHETIC_SECRET_CANARY"),
            json!([]),
        ] {
            invalid(route, serde_json::to_vec(&value).unwrap(), &listener);
        }
    }
}
#[test]
fn shared_configuration_container_shapes_are_closed_before_any_native_route_opens_a_socket() {
    let listener = listener();
    let port = listener.local_addr().unwrap().port();
    for route in ROUTES {
        for field in ["host", "ca", "ports", "security", "timeout_ms"] {
            for value in [
                Value::Null,
                json!(true),
                json!("SYNTHETIC_CONFIG_CANARY"),
                json!({"length":1,"0":49}),
            ] {
                let mut input = route.request(port);
                input["config"][field] = value;
                invalid(route, serde_json::to_vec(&input).unwrap(), &listener);
            }
        }
        for value in [
            Value::Null,
            json!(1),
            json!([]),
            json!("SYNTHETIC_CONFIG_CANARY"),
        ] {
            let mut input = route.request(port);
            input["config"] = value;
            invalid(route, serde_json::to_vec(&input).unwrap(), &listener);
        }
        for value in [
            json!(true),
            json!([]),
            json!({"length":1}),
            json!([49]),
            json!("1"),
        ] {
            let mut input = route.request(port);
            input["config"]["ports"]["command"] = value;
            invalid(route, serde_json::to_vec(&input).unwrap(), &listener);
        }
    }
}
#[test]
fn signed_zero_trailing_documents_and_escaped_shared_duplicates_cannot_start_an_earlier_native_operation()
 {
    let listener = listener();
    let port = listener.local_addr().unwrap().port();
    for route in ROUTES {
        let base = serde_json::to_string(&route.request(port)).unwrap();
        for text in [
            format!("{base} null"),
            format!("{base} {{}}"),
            base.replacen("\"version\":1", "\"version\":-0", 1),
            base.replacen("\"host\":[", "\"h\\u006fst\":[49],\"host\":[", 1),
            base.replacen("\"ca\":[]", "\"ca\":[],\"c\\u0061\":[]", 1),
            base.replacen(
                "\"timeout_ms\":10",
                "\"timeout_ms\":10,\"timeout_\\u006ds\":10",
                1,
            ),
        ] {
            assert_ne!(text, base);
            invalid(route, text.into_bytes(), &listener);
        }
    }
}
#[test]
fn program_input_exact_limit_is_admitted_but_one_additional_whitespace_byte_never_connects() {
    for route in [Route::ReadOnly, Route::Queue] {
        let listener = listener();
        let port = listener.local_addr().unwrap().port();
        let mut input = serde_json::to_vec(&route.request(port)).unwrap();
        input.resize(INPUT_LIMIT, b' ');
        let result = process::run_probe_bytes(route.probe(), input.clone(), &[], false);
        // The deliberately silent loopback peer forces a network timeout after whole-input admission.
        assert_eq!(result.code, 1);
        assert!(result.stderr.is_empty());
        let value: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            value["scenario"],
            if matches!(route, Route::Queue) {
                "queue"
            } else {
                "read_only"
            }
        );
        assert_eq!(value["ok"], false);
        assert_eq!(value["failure"]["error"], "timeout");
        assert!(value["steps"].as_array().unwrap().is_empty());
        if matches!(route, Route::Queue) {
            assert_eq!(
                value["ownership"],
                json!({"creation":"not_created","job":"unconfirmed","remote_unknown":false})
            );
            assert_eq!(value["cleanup"]["attempted"], false);
            assert_eq!(value["cleanup"]["ok"], false);
        }
        let (stream, _) = listener
            .accept()
            .expect("exact-limit input reached only the owned peer");
        drop(stream);
        assert!(
            matches!(listener.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock)
        );
        input.push(b' ');
        invalid(route, input, &listener);
    }
}
