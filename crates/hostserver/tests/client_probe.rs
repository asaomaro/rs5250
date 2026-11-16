#![cfg(feature = "client")]
//! Blackbox tests execute the built example with no tool PATH or caller configuration.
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
const OUTPUT_LIMIT: usize = 65_536;
const INVALID: &[u8] = b"{\"version\":1,\"error\":\"invalid_request\"}";

/// Locate only the prebuilt native example beside this test artifact.
fn binary() -> PathBuf {
    let name = if cfg!(windows) {
        "hostserver_client_probe.exe"
    } else {
        "hostserver_client_probe"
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
    /// Own an empty child working directory without inspecting caller configuration.
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "ts5250-hostserver-client-probe-{}-{}",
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
/// Drain both child pipes concurrently while bounding retained output.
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
        "client probe wrote unexpected files"
    );
    Output {
        code: status.code().expect("native exit code"),
        stdout: out,
        stderr: err,
    }
}

/// Safe native schema inputs use only loopback or an admitted name; no caller environment is consulted.
fn configuration(signon: u16, central: u16) -> Value {
    json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],"ports":{"signon":signon,"central":central},"timeout_ms":2000})
}
/// Keep all credentials synthetic, including secret canary checks.
fn credential(kind: &str) -> Value {
    let mut op =
        json!({"kind":kind,"user":[85,83,69,82],"password":[112,97,115,115,119,111,114,100]});
    if kind == "connect" {
        op["service"] = json!("central");
    }
    op
}
/// Serialize no intermediate input to disk; the child receives one bounded stdin document.
fn run(config: Value, operations: Vec<Value>) -> Output {
    run_bytes(
        serde_json::to_vec(&json!({"version":1,"config":config,"operations":operations})).unwrap(),
        &[],
        false,
    )
}
/// Both native exit status and a complete JSON document are required to accept a receipt.
fn document(output: Output, code: i32) -> Value {
    assert_eq!(output.code, code);
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).expect("one complete native result")
}
/// Check fixed schema rejection without echoing malformed or credential inputs on assertion failure.
fn invalid(input: Vec<u8>) {
    let out = run_bytes(input, &[], false);
    assert_eq!(out.code, 2);
    assert!(out.stdout == INVALID);
    assert!(out.stderr.is_empty());
}
/// Independent peer framing is bounded and diagnostic assertions contain header numbers only.
fn request(stream: &mut std::net::TcpStream, id: u16, correlation: u32) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut header = [0; 20];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(u16::from_be_bytes(header[18..20].try_into().unwrap()), id);
    assert_eq!(
        u32::from_be_bytes(header[12..16].try_into().unwrap()),
        correlation
    );
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((20..=8192).contains(&len));
    let mut bytes = header.to_vec();
    bytes.resize(len, 0);
    stream.read_exact(&mut bytes[20..]).unwrap();
    bytes
}
/// Synthetic peer replies use explicit numeric header semantics, not the client implementation.
fn reply(
    server: u16,
    id: u16,
    correlation: u32,
    template: &[u8],
    params: &[(u16, Vec<u8>)],
) -> Vec<u8> {
    let len = 20 + template.len() + params.iter().map(|(_, v)| 6 + v.len()).sum::<usize>();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(len as u32).to_be_bytes());
    bytes.extend_from_slice(&0u16.to_be_bytes());
    bytes.extend_from_slice(&server.to_be_bytes());
    bytes.extend_from_slice(&0u32.to_be_bytes());
    bytes.extend_from_slice(&correlation.to_be_bytes());
    bytes.extend_from_slice(&(template.len() as u16).to_be_bytes());
    bytes.extend_from_slice(&id.to_be_bytes());
    bytes.extend_from_slice(template);
    for (cp, value) in params {
        bytes.extend_from_slice(&((6 + value.len()) as u32).to_be_bytes());
        bytes.extend_from_slice(&cp.to_be_bytes());
        bytes.extend_from_slice(value);
    }
    bytes
}
/// Four attributes include a synthetic server seed so either anonymous or password bootstrap can consume them.
fn attrs() -> Vec<u8> {
    reply(
        0xe009,
        0xf003,
        0,
        &[0; 4],
        &[
            (0x1101, 0x00070501u32.to_be_bytes().to_vec()),
            (0x1102, 18u16.to_be_bytes().to_vec()),
            (0x1119, vec![2]),
            (0x1103, vec![8, 7, 6, 5, 4, 3, 2, 1]),
        ],
    )
}
/// A successful close request has no response, and must be followed by a real peer EOF.
fn endjob(stream: &mut std::net::TcpStream, id: u16) {
    let bytes = request(stream, id, 0);
    assert_eq!(bytes.len(), 20);
    let mut byte = [0; 1];
    assert_eq!(stream.read(&mut byte).unwrap(), 0);
}

#[test]
fn compiled_probe_runs_attributes_signon_and_service_close_with_safe_metadata_only() {
    let signon = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let service = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let cfg = configuration(
        signon.local_addr().unwrap().port(),
        service.local_addr().unwrap().port(),
    );
    let auth = thread::spawn(move || {
        for index in 0..3 {
            let (mut stream, _) = signon.accept().unwrap();
            request(&mut stream, 0x7003, 0);
            stream.write_all(&attrs()).unwrap();
            if index == 1 {
                let bytes = request(&mut stream, 0x7004, 1);
                assert_eq!(bytes[20], 3);
                stream
                    .write_all(&reply(
                        0xe009,
                        0xf004,
                        1,
                        &[0; 4],
                        &[(0x1114, 37u32.to_be_bytes().to_vec())],
                    ))
                    .unwrap();
            }
            endjob(&mut stream, 0x7006);
        }
    });
    let general = thread::spawn(move || {
        let (mut stream, _) = service.accept().unwrap();
        request(&mut stream, 0x7001, 0);
        let mut template = vec![0; 4];
        template.extend_from_slice(&[1; 8]);
        stream
            .write_all(&reply(0xe000, 0xf001, 0, &template, &[]))
            .unwrap();
        let bytes = request(&mut stream, 0x7002, 0);
        assert!(bytes[20..22] == [3, 1]);
        stream
            .write_all(&reply(0xe000, 0xf002, 0, &[0; 4], &[]))
            .unwrap();
        endjob(&mut stream, 0x1400);
    });
    let out = run(
        cfg,
        vec![
            json!({"kind":"attributes"}),
            credential("verify_signon"),
            credential("connect"),
        ],
    );
    let value = document(out, 0);
    assert_eq!(value.as_object().unwrap().len(), 2);
    assert_eq!(
        value["results"],
        json!([
            {"kind":"attributes","ok":true,"return_code":0,"parameter_count":4,"diagnostic_count":0,"server_version":460033,"server_level":18,"password_level":2,"mfa":null,"seed_present":true,"closed":true},
            {"kind":"verify_signon","ok":true,"return_code":0,"parameter_count":1,"diagnostic_count":0,"server_ccsid":37,"user_present":false,"job_present":false,"closed":true},
            {"kind":"connect","ok":true,"service":"central","return_code":0,"parameter_count":0,"diagnostic_count":0,"user_present":false,"job_present":false,"closed":true}
        ])
    );
    auth.join().unwrap();
    general.join().unwrap();
}

#[test]
fn late_malformed_or_invalid_credential_never_contacts_an_earlier_valid_peer() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut cases = vec![
        json!({"kind":"unknown"}),
        json!({"kind":"attributes","user":[]}),
        json!({"kind":"verify_signon","user":[55296],"password":[65]}),
        json!({"kind":"verify_signon","user":[85],"password":[65],"factor":[]}),
        json!({"kind":"connect","service":"ddm","user":[85],"password":[65]}),
    ];
    let mut long = credential("verify_signon");
    long["password"] = json!(vec![65; 129]);
    cases.push(long);
    for case in cases {
        let input=serde_json::to_vec(&json!({"version":1,"config":configuration(port,port),"operations":[{"kind":"attributes"},case]})).unwrap();
        invalid(input);
        assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
    }
}

#[test]
fn strict_objects_unsigned_numbers_optional_nulls_and_trailing_json_are_rejected() {
    let base = json!({"version":1,"config":configuration(1,1),"operations":[]});
    for field in ["version", "config", "operations"] {
        let mut input = base.clone();
        input.as_object_mut().unwrap().remove(field);
        invalid(serde_json::to_vec(&input).unwrap());
    }
    for field in ["host", "security", "ca"] {
        let mut input = base.clone();
        input["config"].as_object_mut().unwrap().remove(field);
        invalid(serde_json::to_vec(&input).unwrap());
    }
    for field in ["user", "password"] {
        let mut op = credential("verify_signon");
        op.as_object_mut().unwrap().remove(field);
        let mut input = base.clone();
        input["operations"] = json!([op]);
        invalid(serde_json::to_vec(&input).unwrap());
    }
    let mut tls = base.clone();
    tls["config"]["security"] = json!("tls");
    invalid(serde_json::to_vec(&tls).unwrap());
    for (path, value) in [
        ("version", json!(1.0)),
        ("version", json!(-1)),
        ("version", Value::Null),
    ] {
        let mut input = base.clone();
        input[path] = value;
        invalid(serde_json::to_vec(&input).unwrap());
    }
    for (field, value) in [
        ("timeout_ms", json!(-0.0)),
        ("timeout_ms", json!(0)),
        ("timeout_ms", json!(30001)),
        ("timeout_ms", Value::Null),
        ("ports", Value::Null),
        ("host", json!([256])),
        ("host", json!([49.0])),
        ("ca", Value::Null),
        ("unknown", json!(true)),
    ] {
        let mut input = base.clone();
        input["config"][field] = value;
        invalid(serde_json::to_vec(&input).unwrap());
    }
    for value in [json!(0), json!(65536), json!(-1), json!(1.0), Value::Null] {
        let mut input = base.clone();
        input["config"]["ports"]["signon"] = value;
        invalid(serde_json::to_vec(&input).unwrap());
    }
    for op in [
        json!({"kind":"verify_signon","user":[85],"password":[65536]}),
        json!({"kind":"verify_signon","user":[85],"password":[65],"factor":null}),
        json!({"kind":"connect","service":null,"user":[85],"password":[65]}),
    ] {
        let mut input = base.clone();
        input["operations"] = json!([op]);
        invalid(serde_json::to_vec(&input).unwrap());
    }
    // Security is explicit: roots cannot silently turn plaintext into TLS, and TLS never uses an implicit trust source.
    for (security, ca) in [
        (
            json!("plaintext"),
            json!([include_bytes!("data/client_tls/ca.der").to_vec()]),
        ),
        (json!("tls"), json!([])),
        (json!("tls"), json!([[0, 1, 2]])),
        (json!("insecure"), json!([])),
        (Value::Null, json!([])),
    ] {
        let mut input = base.clone();
        input["config"]["security"] = security;
        input["config"]["ca"] = ca;
        invalid(serde_json::to_vec(&input).unwrap());
    }
    let prefix = "{\"version\":1,\"config\":{\"host\":[49],\"security\":\"plaintext\",\"ca\":[],\"ports\":{},\"timeout_ms\":1},\"operations\":[]}";
    for input in [
        prefix.replacen("\"version\":1", "\"version\":1,\"version\":1", 1),
        prefix.replacen("\"host\":[49]", "\"host\":[49],\"host\":[49]", 1),
        prefix.replacen("\"ports\":{}", "\"ports\":{\"signon\":1,\"signon\":2}", 1),
        prefix.replacen(
            "\"operations\":[]",
            "\"operations\":[{\"kind\":\"attributes\",\"kind\":\"attributes\"}]",
            1,
        ),
        format!("{prefix} {{}}"),
        prefix.replacen("\"version\":1", "\"version\":-0", 1),
    ] {
        invalid(input.into_bytes());
    }
}

#[test]
fn input_and_operation_limits_are_bounded_and_arguments_do_not_read_stdin() {
    let empty = json!({"version":1,"config":configuration(1,1),"operations":[]});
    let mut exact = serde_json::to_vec(&empty).unwrap();
    exact.resize(1_048_576, b' ');
    assert_eq!(
        document(run_bytes(exact.clone(), &[], false), 0),
        json!({"version":1,"results":[]})
    );
    exact.push(b' ');
    invalid(exact);
    invalid(serde_json::to_vec(&json!({"version":1,"config":configuration(1,1),"operations":vec![json!({"kind":"attributes"});65]})).unwrap());
    invalid(serde_json::to_vec(&json!({"version":1,"config":configuration(1,1),"operations":vec![credential("verify_signon");17]})).unwrap());
    let out = run_bytes(Vec::new(), &["--unknown"], true);
    assert_eq!(out.code, 2);
    assert!(out.stdout.is_empty());
    assert!(out.stderr == b"hostserver_client_probe: invalid arguments\n");
}

#[test]
fn host_refusal_receipt_redacts_input_and_raw_identifier_canaries() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        request(&mut stream, 0x7003, 0);
        stream.write_all(&attrs()).unwrap();
        request(&mut stream, 0x7004, 1);
        let mut job = 37u32.to_be_bytes().to_vec();
        job.extend_from_slice(b"RAW-JOB-CANARY");
        stream
            .write_all(&reply(
                0xe009,
                0xf004,
                1,
                &17u32.to_be_bytes(),
                &[(0x111f, job)],
            ))
            .unwrap();
        let mut byte = [0; 1];
        let closed = stream.read(&mut byte);
        assert!(matches!(closed, Ok(0)) || closed.is_err());
    });
    let mut op = credential("verify_signon");
    op["password"] = json!("SECRET-CANARY".encode_utf16().collect::<Vec<_>>());
    op["factor"] = json!("FACTOR-CANARY".encode_utf16().collect::<Vec<_>>());
    let out = run(configuration(port, port), vec![op]);
    let text = std::str::from_utf8(&out.stdout).unwrap();
    for marker in [
        "127.0.0.1",
        "USER",
        "SECRET-CANARY",
        "FACTOR-CANARY",
        "RAW-JOB-CANARY",
        "seed",
        "substitute",
        "digest",
    ] {
        assert!(!text.contains(marker));
    }
    assert_eq!(
        document(out, 1)["results"],
        json!([{"kind":"verify_signon","ok":false,"error":"host_rejected","phase":"authenticate","delivery":"reply_received","closed":true,"host_return_code":17}])
    );
    peer.join().unwrap();
}

#[test]
fn explicit_tls_ca_and_api_timeout_are_receipts_from_the_compiled_consumer() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let peer = thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            let tls = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![rustls::pki_types::CertificateDer::from(
                    include_bytes!("data/client_tls/server.der").to_vec(),
                )],
                rustls::pki_types::PrivateKeyDer::try_from(
                    include_bytes!("data/client_tls/server-key.der").to_vec(),
                )
                .unwrap(),
            )
            .unwrap();
            let (socket, _) = listener.accept().await.unwrap();
            let mut stream = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(tls))
                .accept(socket)
                .await
                .unwrap();
            let mut header = [0; 20];
            stream.read_exact(&mut header).await.unwrap();
            assert!(header[18..20] == [0x70, 3]);
            let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
            assert!(len <= 1024);
            let mut body = vec![0; len - 20];
            stream.read_exact(&mut body).await.unwrap();
            stream.write_all(&attrs()).await.unwrap();
            stream.read_exact(&mut header).await.unwrap();
            assert!(header[12..20] == [0, 0, 0, 0, 0, 0, 0x70, 6]);
            let mut byte = [0; 1];
            let closed = stream.read(&mut byte).await;
            assert!(matches!(closed, Ok(0)) || closed.is_err());
        });
    });
    let mut cfg = configuration(port, port);
    cfg["security"] = json!("tls");
    cfg["ca"] = json!([include_bytes!("data/client_tls/ca.der").to_vec()]);
    let value = document(run(cfg, vec![json!({"kind":"attributes"})]), 0);
    assert_eq!(value["results"][0]["ok"], true);
    peer.join().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        request(&mut stream, 0x7003, 0);
        let mut byte = [0; 1];
        assert_eq!(stream.read(&mut byte).unwrap(), 0);
    });
    let mut cfg = configuration(port, port);
    cfg["timeout_ms"] = json!(100);
    assert_eq!(
        document(run(cfg, vec![json!({"kind":"attributes"})]), 1)["results"],
        json!([{"kind":"attributes","ok":false,"error":"timeout","phase":"attributes","delivery":"possibly_sent","closed":true,"host_return_code":null}])
    );
    peer.join().unwrap();
}
