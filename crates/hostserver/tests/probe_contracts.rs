//! Build hostserver examples first; only that owned native child is executed, never a PATH-selected program.
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
const INPUT_LIMIT: usize = 1_048_576;
const OUTPUT_LIMIT: usize = 65_536;
const INVALID: &[u8] = b"{\"version\":1,\"error\":\"invalid_request\"}";

fn binary() -> PathBuf {
    let name = if cfg!(windows) {
        "hostserver_probe.exe"
    } else {
        "hostserver_probe"
    };
    let current = std::env::current_exe().unwrap();
    for parent in current.ancestors().skip(1) {
        let candidate = parent.join("examples").join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("build ts5250-hostserver examples before probe contracts");
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "ts5250-hostserver-probe-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("new owned probe directory");
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}
struct Owned(Option<Child>);
impl Drop for Owned {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn drain(mut pipe: impl Read + Send + 'static, limit: usize) -> mpsc::Receiver<(Vec<u8>, bool)> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut result = Vec::new();
        let mut overflow = false;
        let mut chunk = [0; 8192];
        loop {
            let count = pipe.read(&mut chunk).expect("owned pipe read");
            if count == 0 {
                break;
            }
            let retain = count.min(limit.saturating_sub(result.len()));
            result.extend_from_slice(&chunk[..retain]);
            overflow |= retain != count;
        }
        let _ = send.send((result, overflow));
    });
    receive
}
struct Output {
    code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}
/// Keep stdin open for the invalid-argument case to prove rejection happens before any read.
fn run_bytes(input: Vec<u8>, args: &[&str], hold_stdin: bool) -> Output {
    let directory = Directory::new();
    let mut command = Command::new(binary());
    command
        .args(args)
        .current_dir(&directory.0)
        .env_clear()
        .env("PATH", directory.0.join("no-tools"));
    for key in ["SYSTEMROOT", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = Owned(Some(
        command.spawn().expect("owned compiled hostserver probe"),
    ));
    let process = child.0.as_mut().unwrap();
    let stdout = drain(process.stdout.take().unwrap(), OUTPUT_LIMIT + 1);
    let stderr = drain(process.stderr.take().unwrap(), 4096);
    let mut stdin = process.stdin.take().unwrap();
    let (mut held, mut writing) = (None, None);
    if hold_stdin {
        held = Some(stdin);
    } else {
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let result = stdin.write_all(&input);
            drop(stdin);
            let _ = send.send(result);
        });
        writing = Some(receive);
    }
    let timeout = if hold_stdin {
        Duration::from_secs(10)
    } else {
        Duration::from_secs(90)
    };
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.0.as_mut().unwrap().try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "owned hostserver probe exceeded finite deadline"
        );
        thread::sleep(Duration::from_millis(5));
    };
    child.0.take();
    drop(held);
    if let Some(receive) = writing {
        let result = receive
            .recv_timeout(Duration::from_secs(3))
            .expect("owned stdin completion");
        if status.success() {
            result.expect("valid request consumed");
        }
    }
    let (out, out_overflow) = stdout
        .recv_timeout(Duration::from_secs(3))
        .expect("owned stdout completion");
    let (err, err_overflow) = stderr
        .recv_timeout(Duration::from_secs(3))
        .expect("owned stderr completion");
    assert!(!out_overflow && !err_overflow, "bounded child output");
    assert!(out.len() <= OUTPUT_LIMIT);
    assert!(
        fs::read_dir(&directory.0).unwrap().next().is_none(),
        "pure probe wrote unexpected files"
    );
    Output {
        code: status.code().expect("native exit code"),
        stdout: out,
        stderr: err,
    }
}
fn request(operations: Vec<Value>) -> Value {
    json!({"version":1,"operations":operations})
}
fn run(value: Value) -> Output {
    run_bytes(serde_json::to_vec(&value).unwrap(), &[], false)
}
fn document(output: Output, code: i32) -> Value {
    assert_eq!(output.code, code);
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).expect("one complete result document")
}
fn reject_bytes(input: Vec<u8>) {
    let output = run_bytes(input, &[], false);
    assert_eq!(output.code, 2);
    assert_eq!(output.stdout, INVALID);
    assert!(output.stderr.is_empty());
}
fn reject(value: Value) {
    reject_bytes(serde_json::to_vec(&value).unwrap());
}
fn minimal_frame() -> Vec<u8> {
    vec![
        0, 0, 0, 20, 0, 0, 224, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 112, 3,
    ]
}
fn substitute(level: u8) -> Value {
    let rows: Value = serde_json::from_str(include_str!("data/acs-authentication.json")).unwrap();
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| {
            r["level"] == level
                && r["user_units"] == json!([85, 83, 69, 82])
                && r["exception"].is_null()
        })
        .unwrap();
    json!({"kind":"substitute","user":row["user_units"],"password":row["password_units"],"level":level,"client_seed":[1,2,3,4,5,6,7,8],"server_seed":[8,7,6,5,4,3,2,1],"expected":row["substitute"]})
}

#[test]
fn compiled_three_operations_and_all_password_levels_emit_only_safe_receipts() {
    let attrs: Value =
        serde_json::from_str(include_str!("data/acs-attribute-replies.json")).unwrap();
    let mut operations = vec![
        json!({"kind":"frame","bytes":minimal_frame()}),
        json!({"kind":"attributes","bytes":attrs[0]["frame"],"correlation":0}),
    ];
    operations.extend((0..=4).map(substitute));
    let output = run(request(operations));
    assert_eq!(output.code, 0);
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(value.as_object().unwrap().len(), 2);
    let results = value["results"].as_array().unwrap();
    assert_eq!(results.len(), 7);
    assert_eq!(
        results[0],
        json!({"kind":"frame","ok":true,"frame_bytes":20,"parameter_count":0})
    );
    assert_eq!(
        results[1],
        json!({"kind":"attributes","ok":true,"return_code":0,"version":460032,"server_level":18,"password_level":4,"mfa":true,"seed_present":true,"parameter_count":5,"diagnostic_count":0})
    );
    for result in &results[2..] {
        assert_eq!(
            *result,
            json!({"kind":"substitute","ok":true,"matched":true})
        );
    }
    for forbidden in [
        "USER",
        "Password",
        "seed_bytes",
        "digest",
        "substitute_bytes",
        "user_units",
    ] {
        assert!(
            !output
                .stdout
                .windows(forbidden.len())
                .any(|w| w == forbidden.as_bytes())
        );
    }
}

#[test]
fn api_rejections_invalid_utf16_and_comparison_mismatch_are_exit_one_not_schema_errors() {
    let mut invalid_utf16 = substitute(0);
    invalid_utf16["user"] = json!([55296]);
    let mut invalid_password = substitute(0);
    invalid_password["password"] = json!([56320]);
    let mut long_user = substitute(0);
    long_user["user"] = json!(vec![65; 11]);
    let mut long_password = substitute(0);
    long_password["password"] = json!(vec![65; 129]);
    let mut unknown_level = substitute(0);
    unknown_level["level"] = json!(5);
    let mut mismatch = substitute(0);
    mismatch["expected"] = json!([]);
    let output = document(
        run(request(vec![
            json!({"kind":"frame","bytes":[]}),
            invalid_utf16,
            invalid_password,
            long_user,
            long_password,
            unknown_level,
            mismatch,
        ])),
        1,
    );
    let expected = [
        "truncated",
        "invalid_utf16",
        "invalid_utf16",
        "invalid_user_id",
        "invalid_password",
        "unsupported_level",
    ];
    for (result, error) in output["results"].as_array().unwrap().iter().zip(expected) {
        assert_eq!(result["ok"], false);
        assert_eq!(result["error"], error);
        assert_eq!(result.as_object().unwrap().len(), 3);
    }
    assert_eq!(
        output["results"][6],
        json!({"kind":"substitute","ok":true,"matched":false})
    );
}

#[test]
fn attribute_optional_metadata_and_duplicate_or_missing_fields_use_native_classifications() {
    let attrs: Value =
        serde_json::from_str(include_str!("data/acs-attribute-replies.json")).unwrap();
    let operations = [3, 2, 5]
        .into_iter()
        .map(|i| json!({"kind":"attributes","bytes":attrs[i]["frame"],"correlation":0}))
        .collect();
    let output = document(run(request(operations)), 1);
    assert!(output["results"][0]["password_level"].is_null());
    assert_eq!(output["results"][0]["ok"], true);
    assert_eq!(output["results"][1]["error"], "duplicate_parameter");
    assert_eq!(output["results"][2]["error"], "missing_parameter");
    let mut failure = minimal_frame();
    failure[..4].copy_from_slice(&24u32.to_be_bytes());
    failure[16..20].copy_from_slice(&[0, 4, 240, 3]);
    failure.extend_from_slice(&17u32.to_be_bytes());
    let output = document(
        run(request(vec![
            json!({"kind":"attributes","bytes":failure,"correlation":0}),
        ])),
        0,
    );
    let result = &output["results"][0];
    assert_eq!(result["return_code"], 17);
    assert!(
        result["version"].is_null() && result["server_level"].is_null() && result["mfa"].is_null()
    );
}

#[test]
fn missing_unknown_mixed_null_and_numeric_shapes_are_rejected_before_any_result() {
    let valid = substitute(0);
    let first = json!({"kind":"frame","bytes":minimal_frame()});
    for field in [
        "kind",
        "user",
        "password",
        "level",
        "client_seed",
        "server_seed",
        "expected",
    ] {
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove(field);
        reject(request(vec![first.clone(), missing]));
        let mut null = valid.clone();
        null[field] = Value::Null;
        reject(request(vec![first.clone(), null]));
    }
    let mut unknown = valid.clone();
    unknown["SYNTHETIC_PRIVATE_CANARY"] = json!(1);
    reject(request(vec![first.clone(), unknown]));
    for (field, value) in [
        ("kind", json!("unknown")),
        ("user", json!([65536])),
        ("password", json!([-1])),
        ("level", json!(256)),
        ("level", json!(4.0)),
        ("client_seed", json!(vec![0; 7])),
        ("server_seed", json!(vec![0; 9])),
        ("expected", json!(vec![0; 65])),
        ("expected", json!([256])),
        ("user", json!({"x":1})),
    ] {
        let mut bad = valid.clone();
        bad[field] = value;
        reject(request(vec![first.clone(), bad]));
    }
    for bad in [
        json!({"kind":"frame"}),
        json!({"kind":"frame","bytes":null}),
        json!({"kind":"frame","bytes":[1.0]}),
        json!({"kind":"frame","bytes":[],"correlation":0}),
        json!({"kind":"attributes","bytes":[]}),
        json!({"kind":"attributes","bytes":[],"correlation":4294967296u64}),
        json!({"kind":"attributes","bytes":[],"correlation":null}),
    ] {
        reject(request(vec![first.clone(), bad]));
    }
    for bad in [
        json!({}),
        json!({"version":1}),
        json!({"operations":[]}),
        json!({"version":1.0,"operations":[]}),
        json!({"version":2,"operations":[]}),
        json!({"version":1,"operations":null}),
        json!({"version":1,"operations":[],"extra":1}),
        json!([]),
    ] {
        reject(bad);
    }
}

#[test]
fn duplicate_fields_json_trailing_data_and_negative_zero_have_fixed_schema_output() {
    for input in [
        r#"{"version":1,"version":1,"operations":[]}"#,
        r#"{"version":1,"operations":[],"operations":[]}"#,
        r#"{"version":1,"operations":[{"kind":"frame","kind":"frame","bytes":[]}]}"#,
        r#"{"version":1,"operations":[{"kind":"frame","bytes":[],"bytes":[]}]}"#,
        r#"{"version":1,"operations":[{"kind":"attributes","bytes":[],"correlation":0,"correlation":0}]}"#,
        r#"{"version":1,"operations":[{"kind":"substitute","user":[],"user":[],"password":[],"level":0,"client_seed":[0,0,0,0,0,0,0,0],"server_seed":[0,0,0,0,0,0,0,0],"expected":[]}]}"#,
        r#"{"version":1,"operations":[{"kind":"frame","bytes":[-0]}]}"#,
        r#"{"version":1,"operations":[{"kind":"attributes","bytes":[],"correlation":1e0}]}"#,
        r#"{"version":1,"operations":[]} null"#,
        r#"{"version":1,"operations":[{"kind":"frame","bytes":[{"x":0,"x":1}]}]}"#,
    ] {
        reject_bytes(input.as_bytes().to_vec());
    }
    reject_bytes(b"{\"version\":1,\"operations\":[\"SYNTHETIC_PRIVATE_CANARY\"]}".to_vec());
}

#[test]
fn input_and_operation_and_kdf_limits_have_exact_plus_one_boundaries() {
    let mut exact = serde_json::to_vec(&request(vec![])).unwrap();
    exact.resize(INPUT_LIMIT, b' ');
    assert_eq!(
        document(run_bytes(exact.clone(), &[], false), 0),
        json!({"version":1,"results":[]})
    );
    exact.push(b' ');
    reject_bytes(exact);
    let operation = json!({"kind":"frame","bytes":minimal_frame()});
    assert_eq!(
        document(run(request(vec![operation.clone(); 64])), 0)["results"]
            .as_array()
            .unwrap()
            .len(),
        64
    );
    reject(request(vec![operation; 65]));
    let kdf = substitute(4);
    assert_eq!(
        document(run(request(vec![kdf.clone(); 16])), 0)["results"]
            .as_array()
            .unwrap()
            .len(),
        16
    );
    reject(request(vec![kdf; 17]));
}

#[test]
fn invalid_arguments_are_rejected_without_reading_open_stdin() {
    let output = run_bytes(vec![], &["--SYNTHETIC_PRIVATE_CANARY"], true);
    assert_eq!(output.code, 2);
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"hostserver_probe: invalid arguments\n");
}

#[test]
fn repeated_compiled_no_tools_runs_are_deterministic_and_leave_no_files() {
    let job = request(vec![
        substitute(2),
        json!({"kind":"frame","bytes":minimal_frame()}),
    ]);
    let a = run(job.clone());
    let b = run(job);
    assert_eq!(a.code, 0);
    assert_eq!(b.code, 0);
    assert!(a.stderr.is_empty() && b.stderr.is_empty());
    assert!(a.stdout == b.stdout);
}
