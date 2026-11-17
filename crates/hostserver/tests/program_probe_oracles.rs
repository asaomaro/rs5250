#![cfg(feature = "client")]
//! Public compiled-probe oracles keep argument parsing, whole admission and pure self-check independent of suite fixtures.
use serde_json::{Value, json};
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Use the documented prebuilt native example and an absent tool PATH in each child.
fn binary() -> PathBuf {
    let name = if cfg!(windows) {
        "hostserver_program_probe.exe"
    } else {
        "hostserver_program_probe"
    };
    std::env::current_exe()
        .unwrap()
        .ancestors()
        .skip(1)
        .map(|directory| directory.join("examples").join(name))
        .find(|path| path.is_file())
        .expect("build hostserver client examples before probe contracts")
}

/// Keeping stdin open distinguishes an argument-only path from one that silently starts reading a request.
fn run(input: &[u8], args: &[&str], hold_stdin: bool) -> (i32, Vec<u8>, Vec<u8>) {
    let mut command = Command::new(binary());
    command
        .args(args)
        .env_clear()
        .env("PATH", "/no-node-runtime");
    for key in ["SYSTEMROOT", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    // Ambient credentials and proxies must never supply missing explicit request fields or turn self-check into a connection.
    command
        .env("AS400_HOST", "127.0.0.1")
        .env("AS400_USER", "ENV_CANARY")
        .env("AS400_PASSWORD", "ENV_CANARY_SECRET")
        .env("HTTP_PROXY", "http://127.0.0.1:1")
        .env("ALL_PROXY", "http://127.0.0.1:1");
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    if !hold_stdin {
        pipe.write_all(input).unwrap();
        drop(pipe);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("bounded probe did not finish");
        }
        thread::sleep(Duration::from_millis(2));
    }
    let result = child.wait_with_output().unwrap();
    assert!(result.stdout.len() <= 65536 && result.stderr.len() <= 1024);
    (result.status.code().unwrap(), result.stdout, result.stderr)
}

/// Only an owned loopback endpoint and independently authored synthetic credentials appear in the request.
fn request(port: u16) -> Value {
    json!({"version":1,"config":{"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],"ports":{"signon":port,"command":port},"timeout_ms":10},"scenario":"read_only","user":[85],"password":[65],"operation_timeout_ms":10})
}

/// Fixed schema rejection cannot contain a request fragment, external error, or partially executed suite receipt.
fn invalid(input: Vec<u8>) {
    let (code, stdout, stderr) = run(&input, &[], false);
    assert_eq!(code, 2);
    assert_eq!(stdout, b"{\"version\":1,\"error\":\"invalid_request\"}");
    assert!(stderr.is_empty());
}

#[test]
fn self_check_compiles_and_prepares_all_pcml_programs_without_reading_stdin() {
    let (code, stdout, stderr) = run(&[], &["--self-check"], true);
    assert_eq!(code, 0);
    assert!(stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&stdout).unwrap(),
        json!({"version":1,"scenario":"self_check","ok":true,"network":false,"pcml_programs":3})
    );
}

#[test]
fn unknown_or_extra_arguments_finish_without_reading_stdin() {
    for args in [
        vec!["--unknown"],
        vec!["--self-check", "extra"],
        vec!["--self-check", "--self-check"],
    ] {
        let (code, stdout, stderr) = run(&[], &args, true);
        assert_eq!(code, 2);
        assert!(stdout.is_empty());
        assert_eq!(stderr, b"hostserver_program_probe: invalid arguments\n");
    }
}

#[test]
fn every_late_invalid_request_is_rejected_before_connecting_a_valid_explicit_peer() {
    let peer = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    peer.set_nonblocking(true).unwrap();
    let base = request(peer.local_addr().unwrap().port());
    let mut cases = Vec::new();
    for value in [json!(0), json!(30001), json!(1.0), Value::Null] {
        let mut input = base.clone();
        input["operation_timeout_ms"] = value;
        cases.push(input);
    }
    for field in [
        "config",
        "user",
        "password",
        "operation_timeout_ms",
        "scenario",
    ] {
        let mut input = base.clone();
        input.as_object_mut().unwrap().remove(field);
        cases.push(input);
    }
    for (field, value) in [
        ("scenario", json!("outside_scope")),
        ("factor", Value::Null),
        ("password", json!([65.0])),
        ("user", json!([85e0])),
        ("pcml", json!("<pcml version='4.0'/>")),
        ("command", json!("SAMPLE")),
    ] {
        let mut input = base.clone();
        input[field] = value;
        cases.push(input);
    }
    for input in cases {
        invalid(serde_json::to_vec(&input).unwrap());
        assert!(matches!(peer.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock));
    }
    let text = serde_json::to_string(&base).unwrap();
    for (needle, replacement) in [
        (
            "\"scenario\":\"read_only\"",
            r#""scenario":"read_only","sc\u0065nario":"read_only""#,
        ),
        (
            "\"operation_timeout_ms\":10",
            r#""operation_timeout_ms":10,"operation_timeout_\u006ds":10"#,
        ),
        (
            "\"password\":[65]",
            r#""password":[65],"pass\u0077ord":[65]"#,
        ),
    ] {
        assert!(text.contains(needle));
        invalid(text.replacen(needle, replacement, 1).into_bytes());
        assert!(matches!(peer.accept(),Err(error)if error.kind()==std::io::ErrorKind::WouldBlock));
    }
}

#[path = "program_probe/peer.rs"]
mod peer;

/// A complete JOBI0100 prefix stays valid while one opaque identity byte intentionally changes.
fn changed_job(correlation: u32) -> Vec<u8> {
    let mut receiver = vec![0; 128];
    receiver[..4].copy_from_slice(&86u32.to_be_bytes());
    receiver[4..8].copy_from_slice(&86u32.to_be_bytes());
    receiver[8..50].fill(0xa5);
    receiver[8] = 0xa4;
    peer::terminal(
        0x8003,
        0,
        correlation,
        &[(128, receiver), (8, vec![0, 0, 0, 8, 0, 0, 0, 0])],
    )
}

#[test]
fn valid_wire_comparison_mismatches_and_service_api_refusal_stop_without_a_second_attempt() {
    for mode in 0..4 {
        let (config, worker) = peer::start(move |mut stream| {
            peer::request(&mut stream, 0x1003, 2);
            stream.write_all(&peer::job(2)).unwrap();
            peer::request(&mut stream, 0x1002, 3);
            stream
                .write_all(&peer::terminal(0x8002, 0, 3, &[]))
                .unwrap();
            peer::request(&mut stream, 0x1003, 4);
            stream
                .write_all(&if mode == 0 {
                    changed_job(4)
                } else {
                    peer::job(4)
                })
                .unwrap();
            if mode == 0 {
                peer::close(&mut stream);
                return;
            }
            peer::request(&mut stream, 0x1003, 5);
            stream.write_all(&peer::job(5)).unwrap();
            for correlation in 6..=9 {
                peer::request(&mut stream, 0x1003, correlation);
                let value = if mode == 1 && correlation == 8 {
                    1i32
                } else if correlation % 2 == 0 {
                    0
                } else {
                    37
                };
                let mut returned = value.to_be_bytes().to_vec();
                returned.extend_from_slice(&i32::MIN.to_be_bytes());
                let error = if mode == 3 && correlation == 8 {
                    vec![0, 0, 0, 8, 0, 0, 0, 24]
                } else {
                    vec![0; 8]
                };
                let response = if correlation == 6 {
                    peer::getter(correlation, value)
                } else {
                    peer::terminal(0x8003, 0, correlation, &[(8, error), (8, returned)])
                };
                stream.write_all(&response).unwrap();
                if (mode == 1 || mode == 3) && correlation == 8 {
                    peer::close(&mut stream);
                    return;
                }
            }
            peer::retrieval(&mut stream, 10);
            peer::defined_command(&peer::request(&mut stream, 0x1002, 12));
            stream
                .write_all(&peer::expected_definition_refusal(12))
                .unwrap();
            peer::request(&mut stream, 0x1003, 13);
            stream.write_all(&changed_job(13)).unwrap();
            peer::close(&mut stream);
        });
        let (code, output, errors) = run(&peer::input(config), &[], false);
        assert_eq!(code, 1);
        assert!(errors.is_empty());
        let document: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(document["ok"], false);
        assert_eq!(
            document["close"],
            json!({"attempted":true,"ok":true,"failure":null})
        );
        let steps = document["steps"].as_array().unwrap();
        assert_eq!(steps.len(), [3, 7, 11, 7][mode]);
        let last = steps.last().unwrap();
        assert_eq!(
            last["typed"],
            if mode == 3 {
                "api_refusal"
            } else {
                "comparison_mismatch"
            }
        );
        assert_eq!(last["delivery"], "reply_received");
        assert_eq!(last["disposition"], "ready");
        assert_eq!(last["wire_return_code"], 0);
        if mode == 0 || mode == 2 {
            assert_eq!(document["comparisons"]["job_equal"], false);
        } else {
            assert_eq!(document["comparisons"]["job_equal"], true);
            assert_eq!(document["comparisons"]["getters_equal"], false);
        }
        if mode == 3 {
            assert_eq!(last["api_available"], 24);
            assert_eq!(last["api_provided"], 8);
        }
        worker.join().unwrap();
    }
}
