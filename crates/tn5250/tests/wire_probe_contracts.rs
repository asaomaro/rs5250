//! Black-box checks require an explicit `cargo build -p ts5250-tn5250 --examples` first.
//! Only the owned compiled child runs, with no Node PATH, settings, network, or installed tools.
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
const INPUT_LIMIT: usize = 1_048_576;
const OUTPUT_LIMIT: usize = 8_388_608;
const REJECTED: &[u8] = b"wire_probe: rejected\n";

/// Locate the matching native profile beside the current compiled tests, never by PATH lookup.
fn binary() -> PathBuf {
    let name = if cfg!(windows) {
        "wire_probe.exe"
    } else {
        "wire_probe"
    };
    let exe = std::env::current_exe().unwrap();
    for parent in exe.ancestors().skip(1) {
        let candidate = parent.join("examples").join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "compiled wire_probe missing; run cargo build -p ts5250-tn5250 --examples before these tests"
    );
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ts5250-wire-probe-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).expect("new owned scratch directory");
        Self(dir)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}
struct OwnedChild(Option<Child>);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    overflow: bool,
}
/// Drain pipes concurrently and retain only a fixed amount even when the child regresses.
fn reader(mut pipe: impl Read + Send + 'static, limit: usize) -> mpsc::Receiver<(Vec<u8>, bool)> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut result = Vec::new();
        let mut overflow = false;
        let mut buffer = [0; 8192];
        loop {
            let count = pipe.read(&mut buffer).expect("owned probe pipe read");
            if count == 0 {
                break;
            }
            let retain = count.min(limit.saturating_sub(result.len()));
            result.extend_from_slice(&buffer[..retain]);
            overflow |= retain != count;
        }
        let _ = send.send((result, overflow));
    });
    receive
}
/// Bound process execution and pipe completion, then assert the pure adapter left its scratch cwd empty.
fn run_bytes(input: Vec<u8>, args: &[&str]) -> Output {
    let directory = Directory::new();
    let executable = binary();
    let mut command = Command::new(&executable);
    command.args(args).current_dir(&directory.0).env_clear();
    for key in ["SYSTEMROOT", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .env("PATH", directory.0.join("no-node-or-tools"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = OwnedChild(Some(
        command.spawn().expect("run explicitly compiled probe"),
    ));
    let process = child.0.as_mut().unwrap();
    let stdout = reader(process.stdout.take().unwrap(), OUTPUT_LIMIT + 1);
    let stderr = reader(process.stderr.take().unwrap(), 4096);
    let mut stdin = process.stdin.take().unwrap();
    let (written, write_result) = mpsc::channel();
    thread::spawn(move || {
        let result = stdin.write_all(&input);
        drop(stdin);
        let _ = written.send(result);
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.0.as_mut().unwrap().try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "owned probe exceeded finite deadline"
        );
        thread::sleep(Duration::from_millis(5));
    };
    child.0.take();
    let write = write_result
        .recv_timeout(Duration::from_secs(3))
        .expect("probe stdin writer must finish");
    if status.success() {
        write.expect("successful probe consumed stdin");
    }
    let (stdout, stdout_overflow) = stdout
        .recv_timeout(Duration::from_secs(3))
        .expect("probe stdout must close");
    let (stderr, stderr_overflow) = stderr
        .recv_timeout(Duration::from_secs(3))
        .expect("probe stderr must close");
    assert!(
        fs::read_dir(&directory.0).unwrap().next().is_none(),
        "verification child wrote unexpected files"
    );
    Output {
        status,
        stdout,
        stderr,
        overflow: stdout_overflow || stderr_overflow,
    }
}
fn run(value: Value) -> Output {
    run_bytes(serde_json::to_vec(&value).unwrap(), &[])
}
fn success(value: Value) -> Value {
    let output = run(value);
    assert!(
        output.status.success(),
        "synthetic valid probe job rejected"
    );
    assert!(output.stderr.is_empty(), "success emitted diagnostics");
    assert!(!output.overflow);
    serde_json::from_slice(&output.stdout).expect("one complete JSON document")
}
fn rejected(input: Vec<u8>, args: &[&str]) {
    let output = run_bytes(input, args);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "rejection leaked partial JSON");
    assert_eq!(output.stderr, REJECTED);
    assert!(!output.overflow);
}
fn reject(value: Value) {
    rejected(serde_json::to_vec(&value).unwrap(), &[])
}
fn protocol() -> Value {
    json!({"family":"protocol","op":"build","opcode":0,"data":[]})
}
fn engine(steps: Value) -> Value {
    json!({"family":"engine","options":{"terminal_type":[84]},"steps":steps})
}

#[test]
fn compiled_no_node_probe_covers_all_six_families_and_preserves_known_bytes() {
    let mut startup = vec![0; 37];
    startup[6] = 4;
    startup[15..19].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf2]);
    startup[19] = 0x5b;
    startup[20..27].fill(0x40);
    startup[27] = 0x5b;
    startup[28..37].fill(0);
    let output = success(
        json!({"jobs":[protocol(),{"family":"protocol","op":"build","opcode":0,"data":[],"flag2":128},{"family":"protocol","op":"negative","sense":16909060},{"family":"protocol","op":"parse","bytes":[0,11,18,160,0,0,4,128,128,3,255]},{"family":"device","pattern":[65],"steps":[{"op":"current"},{"op":"next"},{"op":"can_retry"},{"op":"current"}]},{"family":"declaration","ccsid":37,"size":"24x80","transform_to":null},{"family":"startup","bytes":startup},{"family":"nvt","bytes":[],"cursor":0,"cols":80,"rows":24},engine(json!([{"op":"feed","bytes":[65]},{"op":"close"},{"op":"feed","bytes":[]}]))]}),
    );
    let results = output["results"].as_array().unwrap();
    assert_eq!(results.len(), 9);
    assert_eq!(results[0], json!({"bytes":[0,10,18,160,0,0,4,0,0,0]}));
    assert_eq!(
        results[1]["bytes"],
        json!([0, 10, 18, 160, 0, 0, 4, 0, 128, 0])
    );
    assert_eq!(
        results[2]["bytes"],
        json!([0, 14, 18, 160, 0, 0, 4, 128, 0, 0, 1, 2, 3, 4])
    );
    assert_eq!(results[3]["opcode"], 3);
    assert_eq!(results[3]["raw_flag1"], 128);
    assert_eq!(results[3]["flag2"], 128);
    assert_eq!(results[3]["data"], json!([255]));
    assert_eq!(results[3]["flags"]["err"], true);
    assert_eq!(
        results[4],
        json!({"steps":[{"name":null},{"name":[65]},{"can_retry":false},{"name":[65]}]})
    );
    assert_eq!(results[5]["terminal_type"], "IBM-3179-2");
    assert_eq!(results[5]["printer_terminal_type"], "IBM-3812-1");
    assert_eq!(results[5]["dbcs"], false);
    assert_eq!(results[5]["user_vars"].as_array().unwrap().len(), 6);
    assert_eq!(
        results[6],
        json!({"response":{"code":[73,57,48,50],"system":[36],"device":[36]}})
    );
    assert_eq!(
        results[7],
        json!({"bytes":[4,17,0,8,17,1,1,64,17,1,1,19,1,1],"cursor":0})
    );
    let steps = &results[8]["steps"];
    assert_eq!(
        steps[0]["events"],
        json!([{"kind":"nvt_text","bytes":[65]}])
    );
    assert_eq!(steps[0]["dispatched"], 1);
    assert_eq!(steps[0]["discarded"], 0);
    assert_eq!(steps[1]["closed"], true);
    assert_eq!(steps[2]["error"]["kind"], "closed");
}
#[test]
fn engine_tokens_auth_completion_and_dispatch_shutdown_are_explicit() {
    let job = json!({"family":"engine","options":{"terminal_type":[84],"device_name":[68,61],"send_conf_rec":false,"auth":{"kind":"substitute","user":[85],"password":[80]}},"steps":[{"op":"feed","bytes":[255,250,39,1,3,255,240,65]},{"op":"complete_auth","token":0,"outcome":{"kind":"failed","client_seed":[0,0,0,0,0,0,0,0]}},{"op":"complete_auth","token":0,"outcome":{"kind":"failed","client_seed":[0,0,0,0,0,0,0,0]}}]});
    let output = success(json!({"jobs":[job]}));
    let steps = &output["results"][0]["steps"];
    assert_eq!(steps[0]["device_name"], Value::Null);
    assert_eq!(
        steps[0]["events"][0],
        json!({"kind":"auth_request","token":0,"server_seed":null})
    );
    assert_eq!(steps[1]["events"][0]["kind"], "send");
    assert_eq!(
        steps[1]["events"][1],
        json!({"kind":"nvt_text","bytes":[65]})
    );
    assert_eq!(steps[1]["device_name"], json!([68, 48]));
    assert_eq!(steps[2]["error"]["kind"], "stale_auth");
    for control in ["dispatch_close_after", "dispatch_send_failed_after"] {
        let mut feed = json!({"op":"feed","bytes":[65,255,239,255,253,1]});
        feed[control] = json!(0);
        let result = success(
            json!({"jobs":[engine(json!([{"op":"feed","bytes":[255,253,0,255,251,0]},feed,{"op":"feed","bytes":[]}]))]}),
        );
        let steps = &result["results"][0]["steps"];
        assert_eq!(steps[0]["events"].as_array().unwrap().len(), 2);
        assert_eq!(steps[1]["events"].as_array().unwrap().len(), 2);
        assert_eq!(steps[1]["events"][0]["kind"], "record");
        assert_eq!(steps[1]["events"][1]["kind"], "send");
        assert_eq!(steps[1]["dispatched"], 1);
        assert_eq!(steps[1]["discarded"], 1);
        assert_eq!(steps[1]["closed"], true);
        assert_eq!(steps[2]["error"]["kind"], "closed");
    }
}

#[test]
fn every_nested_schema_boundary_rejects_unknown_missing_wrong_shape_and_unreachable_steps() {
    for root in [
        Value::Null,
        json!([]),
        json!(true),
        json!(1),
        json!("jobs"),
        json!({}),
        json!({"jobs":null}),
        json!({"jobs":{}}),
        json!({"jobs":[],"unknown":0}),
        json!({"jobs":[null]}),
    ] {
        reject(root);
    }
    let bad_jobs = vec![
        json!({"family":"unknown"}),
        json!({"family":"startup","bytes":[],"unknown":0}),
        json!({"family":"startup"}),
        json!({"family":"protocol","op":"unknown"}),
        json!({"family":"protocol","op":"build","opcode":0}),
        json!({"family":"protocol","op":"build","opcode":0,"data":[],"flags":{"unknown":false}}),
        json!({"family":"protocol","op":"build","opcode":0,"data":[],"flags":{"err":1}}),
        json!({"family":"protocol","op":"parse","bytes":[],"data":[]}),
        json!({"family":"device","pattern":[65],"env":{"unknown":0},"steps":[]}),
        json!({"family":"device","pattern":[65],"steps":[{"op":"next","unknown":0}]}),
        json!({"family":"device","pattern":[65],"steps":[{"op":"current"}],"retry":0}),
        json!({"family":"device","pattern":[65],"steps":{}}),
        json!({"family":"device","pattern":[65],"limits":{"max_config_text_units":0},"steps":[{"op":"unknown"}]}),
        json!({"family":"declaration","ccsid":37,"size":"80x24"}),
        json!({"family":"declaration","ccsid":37,"size":"24x80","transform_to":"MODEL"}),
        json!({"family":"declaration","ccsid":37}),
        json!({"family":"nvt","bytes":[],"cursor":0,"cols":80}),
        json!({"family":"nvt","bytes":[],"cursor":0,"cols":80,"rows":24,"limits":{"unknown":0}}),
        json!({"family":"engine","options":{},"steps":[]}),
        json!({"family":"engine","options":{"terminal_type":[84],"unknown":0},"steps":[]}),
        json!({"family":"engine","options":{"terminal_type":[84],"auth":{"kind":"none","user":[]}},"steps":[]}),
        json!({"family":"engine","options":{"terminal_type":[84],"auth":{"kind":"substitute","user":[85]}},"steps":[]}),
        json!({"family":"engine","options":{"terminal_type":[84],"auth":{"kind":"unknown"}},"steps":[]}),
        json!({"family":"engine","options":{"terminal_type":[84],"user_vars":[{"name":[88],"unknown":0}]},"steps":[]}),
        json!({"family":"engine","options":{"terminal_type":[84],"user_vars":[{"value":[]}]},"steps":[]}),
        json!({"family":"engine","options":{"terminal_type":[84],"device_env":{"unknown":0}},"steps":[]}),
        engine(json!([{"op":"feed","bytes":[],"unknown":0}])),
        engine(json!([{"op":"close"},{"op":"unknown"}])),
        engine(
            json!([{"op":"feed","bytes":[],"dispatch_close_after":0,"dispatch_send_failed_after":0}]),
        ),
        engine(json!([{"op":"feed","bytes":[],"dispatch_close_after":0}])),
        engine(
            json!([{"op":"complete_auth","token":0,"outcome":{"kind":"failed","client_seed":[0,0,0,0,0,0,0,0]}}]),
        ),
        engine(
            json!([{"op":"complete_auth","token":0,"outcome":{"kind":"failed","client_seed":[0,0,0,0,0,0,0]}}]),
        ),
        engine(
            json!([{"op":"complete_auth","token":0,"outcome":{"kind":"ready","client_seed":[0,0,0,0,0,0,0,0]}}]),
        ),
        engine(
            json!([{"op":"complete_auth","token":0,"outcome":{"kind":"failed","client_seed":[0,0,0,0,0,0,0,0],"substitute":[]}}]),
        ),
        json!({"family":"engine","options":{"terminal_type":[84]},"limits":{"max_config_text_units":0},"steps":[{"op":"unknown"}]}),
        json!({"family":"engine","options":{"terminal_type":[84],"auth":{"kind":"substitute","user":[85],"password":[80]}},"steps":[{"op":"feed","bytes":[255,250,39,1,3,255,240]},{"op":"complete_auth","token":1,"outcome":{"kind":"failed","client_seed":[0,0,0,0,0,0,0,0]}}]}),
    ];
    assert_eq!(bad_jobs.len(), 36);
    // A valid first job must never escape to stdout if a later job is malformed.
    for job in bad_jobs {
        reject(json!({"jobs":[protocol(),job]}));
    }
}
#[test]
fn scalar_domains_reject_nonnumeric_fractional_negativezero_and_out_of_range_values() {
    let mut count = 0;
    for value in [
        json!(null),
        json!(true),
        json!("0"),
        json!([]),
        json!({}),
        json!(-1),
        json!(0.5),
        json!(-0.0),
        json!(1.0),
        json!(256),
    ] {
        reject(json!({"jobs":[{"family":"protocol","op":"build","opcode":value,"data":[]}]}));
        count += 1;
        reject(json!({"jobs":[{"family":"startup","bytes":[value]}]}));
        count += 1;
    }
    for value in [
        json!(null),
        json!(true),
        json!("0"),
        json!([]),
        json!(-1),
        json!(-0.0),
        json!(0.5),
        json!(65536),
    ] {
        reject(json!({"jobs":[{"family":"device","pattern":[value],"steps":[]}]}));
        count += 1;
    }
    for value in [json!(-1), json!(-0.0), json!(0.5), json!(4_294_967_296u64)] {
        reject(json!({"jobs":[{"family":"protocol","op":"negative","sense":value}]}));
        count += 1;
    }
    for value in [
        json!(-0.0),
        json!(0.5),
        json!(-2_147_483_649i64),
        json!(2_147_483_648i64),
    ] {
        reject(json!({"jobs":[{"family":"nvt","bytes":[],"cursor":value,"cols":80,"rows":24}]}));
        count += 1;
    }
    for (cols, rows) in [(0, 24), (80, 0), (256, 24), (80, 256)] {
        reject(json!({"jobs":[{"family":"nvt","bytes":[],"cursor":0,"cols":cols,"rows":rows}]}));
        count += 1;
    }
    for value in [json!(-1), json!(10), json!(256), json!(-0.0), json!(0.5)] {
        reject(
            json!({"jobs":[{"family":"device","pattern":[65],"env":{"start_index":value},"steps":[]}]}),
        );
        count += 1;
    }
    for value in [json!(-1), json!(1), json!(true), json!("0.5")] {
        reject(
            json!({"jobs":[{"family":"device","pattern":[61,61],"env":{"collision_random":value},"steps":[]}]}),
        );
        count += 1;
    }
    for value in [json!(-1), json!(-0.0), json!(0.5), json!(1_048_577)] {
        reject(
            json!({"jobs":[{"family":"startup","bytes":[],"limits":{"max_input_bytes":value}}]}),
        );
        count += 1;
    }
    assert_eq!(count, 53);
    for token in [
        "NaN",
        "Infinity",
        "-Infinity",
        "1e9999",
        "-0",
        "-0.0",
        "-0e0",
        "1e0",
    ] {
        let input = format!(
            "{{\"jobs\":[{{\"family\":\"protocol\",\"op\":\"build\",\"opcode\":{token},\"data\":[]}}]}}"
        );
        rejected(input.into_bytes(), &[]);
    }
    for input in [
        b"".as_slice(),
        b"null trailing",
        b"{\"jobs\":[",
        b"\xff",
        b"{\"jobs\":[]}{}",
    ] {
        rejected(input.to_vec(), &[]);
    }
    rejected(br#"{"jobs":[]}"#.to_vec(), &["--unexpected"]);
}
#[test]
fn exact_stdin_and_operation_limits_are_distinct_from_schema_and_typed_library_errors() {
    let mut exact = br#"{"jobs":[]}"#.to_vec();
    exact.resize(INPUT_LIMIT, b' ');
    let output = run_bytes(exact.clone(), &[]);
    assert!(output.status.success());
    assert_eq!(output.stdout, b"{\"results\":[]}\n");
    assert!(output.stderr.is_empty());
    exact.push(b' ');
    rejected(exact, &[]);
    let exact =
        serde_json::to_vec(&json!({"jobs":[engine(json!(vec![json!({"op":"close"});65535]))]}))
            .unwrap();
    assert!(exact.len() < INPUT_LIMIT);
    let output = run_bytes(exact, &[]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert!(!output.overflow);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["results"][0]["steps"].as_array().unwrap().len(),
        65535
    );
    let over =
        serde_json::to_vec(&json!({"jobs":[engine(json!(vec![json!({"op":"close"});65536]))]}))
            .unwrap();
    assert!(over.len() < INPUT_LIMIT);
    rejected(over, &[]);
    let typed = success(
        json!({"jobs":[{"family":"protocol","op":"parse","bytes":[]},{"family":"device","pattern":[65],"limits":{"max_config_text_units":0},"steps":[]},{"family":"startup","bytes":[1],"limits":{"max_input_bytes":0}},{"family":"nvt","bytes":[65],"cursor":7,"cols":80,"rows":24,"limits":{"max_nvt_output_bytes":0}}]}),
    );
    assert_eq!(typed["results"][0]["error"]["kind"], "base");
    assert_eq!(typed["results"][1]["error"]["kind"], "limit");
    assert_eq!(typed["results"][2]["error"]["resource"], "InputBytes");
    assert_eq!(typed["results"][3]["error"]["resource"], "NvtOutputBytes");
}
#[test]
fn output_budget_covers_engine_trace_and_cross_job_expansion_without_partial_stdout() {
    let request = json!({"op":"feed","bytes":[255,250,24,1,255,240]});
    let make_engine = |count| json!({"jobs":[{"family":"engine","options":{"terminal_type":vec![65u16;65000]},"steps":vec![request.clone();count]}]});
    let below = serde_json::to_vec(&make_engine(32)).unwrap();
    assert!(below.len() < INPUT_LIMIT);
    let output = run_bytes(below, &[]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert!(output.stdout.len() > 6_000_000 && output.stdout.len() <= OUTPUT_LIMIT);
    assert!(!output.overflow);
    let above = serde_json::to_vec(&make_engine(48)).unwrap();
    assert!(above.len() < INPUT_LIMIT);
    rejected(above, &[]);
    let nvt = json!({"family":"nvt","bytes":vec![10;250],"cursor":0,"cols":255,"rows":255});
    let above = serde_json::to_vec(&json!({"jobs":vec![nvt;48]})).unwrap();
    assert!(above.len() < INPUT_LIMIT);
    rejected(above, &[]);
}
#[test]
fn deterministic_bytes_and_parent_environment_survive_repeated_no_node_runs() {
    let path = std::env::var_os("PATH");
    let input = json!({"jobs":[{"family":"device","pattern":[68,61,61],"env":{"collision_random":0.5},"steps":[{"op":"next"},{"op":"next"}]},engine(json!([{"op":"feed","bytes":[255,253,0,255,251,0]},{"op":"send_record","bytes":[255]}]))]});
    let first = run(input.clone());
    let second = run(input);
    assert!(first.status.success() && second.status.success());
    assert_eq!(first.stdout, second.stdout);
    assert!(first.stderr.is_empty() && second.stderr.is_empty());
    assert!(!first.overflow && !second.overflow);
    assert_eq!(std::env::var_os("PATH"), path);
}

#[test]
fn json_numeric_utf16_preserves_lone_units_and_low8_iac_escaping() {
    let output = success(
        json!({"jobs":[{"family":"device","pattern":[55296,65,56320],"steps":[{"op":"current"},{"op":"next"},{"op":"current"}]},{"family":"engine","options":{"terminal_type":[55296,65535]},"steps":[{"op":"feed","bytes":[255,250,24,1,255,240]}]}]}),
    );
    assert_eq!(
        output["results"][0]["steps"],
        json!([{"name":null},{"name":[55296,65,56320]},{"name":[55296,65,56320]}])
    );
    assert_eq!(
        output["results"][1]["steps"][0]["events"],
        json!([{"kind":"send","bytes":[255,250,24,0,0,255,255,255,240]}])
    );
}

#[test]
fn removed_retry_and_plaintext_settings_are_rejected_even_when_well_typed() {
    for retry in [false, true] {
        reject(
            json!({"jobs":[protocol(),{"family":"device","pattern":[65],"retry":retry,"steps":[]}]}),
        );
        reject(
            json!({"jobs":[protocol(),{"family":"engine","options":{"terminal_type":[84],"retry_device_name":retry},"steps":[]}]}),
        );
    }
    reject(
        json!({"jobs":[protocol(),{"family":"engine","options":{"terminal_type":[84],"auth":{"kind":"legacy_cleartext","user":[85],"password":[80]}},"steps":[]}]}),
    );
}

#[test]
fn compiled_fixed_device_declarations_stay_identical_across_requests() {
    // Root's wire-cleanup-evidence.json measures these synthetic names through both ACS paths.
    let request = vec![255, 250, 39, 1, 3, 68, 69, 86, 78, 65, 77, 69, 255, 240];
    let names = ["TERM", "DEV9", "DEV99"];
    let jobs:Vec<_>=names.iter().map(|name| {
        let mut steps=vec![json!({"op":"feed","bytes":[]})];
        steps.extend((0..5).map(|_|json!({"op":"feed","bytes":request})));
        json!({"family":"engine","options":{"terminal_type":[84],"device_name":name.encode_utf16().collect::<Vec<_>>(),"send_conf_rec":false},"steps":steps})
    }).collect();
    let output = success(json!({"jobs":jobs}));
    for (index, name) in names.iter().enumerate() {
        let steps = output["results"][index]["steps"].as_array().unwrap();
        assert_eq!(steps[0]["device_name"], Value::Null);
        let mut expected = vec![255, 250, 39, 0, 3, 68, 69, 86, 78, 65, 77, 69, 1];
        expected.extend(name.as_bytes());
        expected.extend([255, 240]);
        for step in &steps[1..] {
            assert_eq!(step["events"], json!([{"kind":"send","bytes":expected}]));
            assert_eq!(
                step["device_name"],
                json!(name.encode_utf16().collect::<Vec<_>>())
            );
            assert_eq!(step["closed"], false);
        }
    }
}
