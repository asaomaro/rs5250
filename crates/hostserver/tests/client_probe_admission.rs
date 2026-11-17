#![cfg(feature = "client")]
//! Independent compiled-client checks for semantic field identity and shared numeric-secret admission.
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Resolve only the example that the documented prebuild step produced beside this test artifact.
fn binary() -> PathBuf {
    let name = if cfg!(windows) {
        "hostserver_client_probe.exe"
    } else {
        "hostserver_client_probe"
    };
    std::env::current_exe()
        .unwrap()
        .ancestors()
        .skip(1)
        .map(|directory| directory.join("examples").join(name))
        .find(|path| path.is_file())
        .expect("prebuild hostserver examples")
}

/// A small invalid request must finish before network I/O, with exactly the fixed schema refusal.
fn rejected(input: String) {
    let mut command = Command::new(binary());
    command.env_clear().env("PATH", "/no-node-runtime");
    for key in ["SYSTEMROOT", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("schema refusal did not finish");
        }
        thread::sleep(Duration::from_millis(2));
    }
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        output.stdout,
        b"{\"version\":1,\"error\":\"invalid_request\"}"
    );
    assert!(output.stderr.is_empty());
}

/// Every numeric listener value is synthetic; the host is an owned loopback endpoint, never a live target.
fn config(port: u16) -> String {
    format!(
        "{{\"host\":[49,50,55,46,48,46,48,46,49],\"security\":\"plaintext\",\"ca\":[],\"ports\":{{\"signon\":{port},\"central\":{port}}},\"timeout_ms\":10}}"
    )
}

#[test]
fn escaped_duplicate_shared_configuration_keys_are_rejected_before_an_earlier_operation_connects() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let base = config(port);
    for (needle, replacement) in [
        ("\"host\":[", "\"h\\u006fst\":[49],\"host\":["),
        (
            "\"security\":\"plaintext\"",
            "\"security\":\"plaintext\",\"sec\\u0075rity\":\"plaintext\"",
        ),
        ("\"ca\":[]", "\"ca\":[],\"c\\u0061\":[]"),
        ("\"ports\":{", "\"p\\u006frts\":{},\"ports\":{"),
        (
            "\"timeout_ms\":10",
            "\"timeout_ms\":10,\"timeout_\\u006ds\":10",
        ),
    ] {
        let config = base.replacen(needle, replacement, 1);
        rejected(format!(
            "{{\"version\":1,\"operations\":[{{\"kind\":\"attributes\"}}],\"config\":{config}}}"
        ));
        assert!(
            matches!(listener.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock)
        );
    }
    let config = base.replacen(
        &format!("\"signon\":{port}"),
        &format!("\"signon\":{port},\"s\\u0069gnon\":{port}"),
        1,
    );
    rejected(format!(
        "{{\"version\":1,\"operations\":[{{\"kind\":\"attributes\"}}],\"config\":{config}}}"
    ));
    assert!(matches!(listener.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock));
}

#[test]
fn floating_utf16_secrets_do_not_coerce_into_valid_credentials_or_start_an_earlier_operation() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let config = config(listener.local_addr().unwrap().port());
    // If coerced, each value is a valid ASCII credential; rejection cannot hide behind an invalid surrogate or NUL.
    for (user, password) in [
        ("[85.0]", "[65]"),
        ("[85e0]", "[65]"),
        ("[85]", "[65.0]"),
        ("[85]", "[65e0]"),
    ] {
        rejected(format!(
            "{{\"version\":1,\"config\":{config},\"operations\":[{{\"kind\":\"attributes\"}},{{\"kind\":\"verify_signon\",\"user\":{user},\"password\":{password}}}]}}"
        ));
        assert!(
            matches!(listener.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock)
        );
    }
}
