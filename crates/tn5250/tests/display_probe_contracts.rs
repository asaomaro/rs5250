//! Black-box verification requires an explicit examples build and runs only the owned compiled native child.
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};
use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};
const INPUT_LIMIT: usize = 1_048_576;
const REJECTED: &[u8] = b"display_probe: invalid verification input\n";
/// Find the built example beside the native profile rather than selecting a program from PATH.
fn binary() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    for parent in exe.ancestors().skip(1) {
        let candidate = parent.join("examples").join(if cfg!(windows) {
            "display_probe.exe"
        } else {
            "display_probe"
        });
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("build display_probe first: cargo build -p ts5250-tn5250 --examples");
}
/// Even a failed assertion cannot leave a verification child running.
struct Owned(Child);
impl Drop for Owned {
    /// Reap the owned child even after a deadline or assertion failure.
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// Bound child lifetime and both pipes; submitted input and child diagnostics never appear in assertion messages.
fn run(input: &[u8], args: &[&str]) -> (ExitStatus, Vec<u8>, Vec<u8>) {
    let mut command = Command::new(binary());
    command
        .args(args)
        .env_clear()
        .env("PATH", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    let mut child = Owned(command.spawn().unwrap());
    let mut stdin = child.0.stdin.take().unwrap();
    let input = input.to_vec();
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let stdout = child.0.stdout.take().unwrap();
    let stderr = child.0.stderr.take().unwrap();
    let out = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(8_388_609).read_to_end(&mut bytes).unwrap();
        bytes
    });
    let err = thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.take(4097).read_to_end(&mut bytes).unwrap();
        bytes
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.0.kill();
            panic!("display_probe exceeded finite test deadline");
        }
        thread::sleep(Duration::from_millis(10));
    };
    writer.join().unwrap();
    (status, out.join().unwrap(), err.join().unwrap())
}
/// Schema failures are atomic and use only a fixed message, never serde context or submitted labels.
fn reject(input: &[u8], args: &[&str]) {
    let (status, out, err) = run(input, args);
    assert!(!status.success());
    assert!(out.is_empty());
    assert_eq!(err, REJECTED);
}
/// Real native WTD yields a nonempty masked digest receipt while startup is explicitly routed, not applied.
#[test]
fn compiled_probe_applies_native_records_without_printing_screen_or_raw_payload() {
    let startup = build_record(0, &[0x12], RecordOptions::default()).unwrap();
    let wtd = build_record(2, &[4, 17, 0, 0, 193], RecordOptions::default()).unwrap();
    let input=serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":[{"record":startup},{"record":wtd},{"ack":true}]})).unwrap();
    let (status, out, err) = run(&input, &[]);
    assert!(status.success() && err.is_empty());
    let value: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(value["ok"], true);
    assert_eq!(value["results"][0]["status"], "startup");
    assert!(value["results"][0].get("text_digest").is_none());
    let result = &value["results"][1];
    assert_eq!(result["status"], "applied");
    assert_eq!(result["rows"], 24);
    assert_eq!(result["cols"], 80);
    assert_eq!(result["nonblank_unmasked_cells"], 1);
    assert_eq!(result["one_columns_only"], true);
    assert_eq!(result["text_digest"].as_str().unwrap().len(), 64);
    assert!(result.get("text").is_none() && result.get("record").is_none());
    assert_eq!(value["results"][2]["error"], "not_awaiting_message");
}
/// Stdin has an exact byte bound independent of JSON size and trailing whitespace.
#[test]
fn stdin_exact_limit_and_plus_one_have_no_partial_stdout() {
    let mut input = br#"{"version":1,"ccsid":37,"alternate":2,"steps":[]}"#.to_vec();
    input.resize(INPUT_LIMIT, b' ');
    let (status, out, err) = run(&input, &[]);
    assert!(status.success() && err.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out).unwrap()["results"],
        json!([])
    );
    input.push(b' ');
    reject(&input, &[]);
}
/// Step and record-size limits are separate from the library's typed malformed-record result.
#[test]
fn exact_operation_and_record_limits_are_bounded_before_processing() {
    let startup = build_record(0, &[], RecordOptions::default()).unwrap();
    let mut steps = vec![json!({"record":startup}); 4096];
    let input =
        serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":steps})).unwrap();
    let (status, out, err) = run(&input, &[]);
    assert!(status.success() && err.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out).unwrap()["results"]
            .as_array()
            .unwrap()
            .len(),
        4096
    );
    steps.push(json!({"ack":true}));
    reject(
        &serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":steps})).unwrap(),
        &[],
    );
    for (size, ok) in [(65535, true), (65536, false)] {
        let input = serde_json::to_vec(
            &json!({"version":1,"ccsid":37,"alternate":2,"steps":[{"record":vec![0;size]}]}),
        )
        .unwrap();
        if ok {
            let (status, out, err) = run(&input, &[]);
            assert!(status.success() && err.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&out).unwrap()["results"][0]["status"],
                "error"
            );
        } else {
            reject(&input, &[]);
        }
    }
}
/// Duplicate and unknown fields, type/range aliases, malformed JSON and arguments never echo the input canary.
#[test]
fn strict_schema_and_fixed_diagnostics_reject_ambiguous_or_secret_bearing_inputs() {
    for input in [
        r#"{"version":1,"version":1,"ccsid":37,"alternate":2,"steps":[]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[],"record":[]}] }"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":true,"ack":true}] }"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[],"host":"CANARY-PRIVATE-NOT-PRINTED"}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[1.0]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[-0]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[256]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":false}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":true,"record":[]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":"CANARY-PRIVATE-NOT-PRINTED"}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[]}{}"#,
        "",
    ] {
        reject(input.as_bytes(), &[]);
    }
    reject(
        br#"{"version":1,"ccsid":37,"alternate":2,"steps":[]}"#,
        &["--unknown"],
    );
}
