//! Bounded compiled-binary owner; no caller environment, helper process or tool PATH is inherited.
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

#[derive(Clone, Copy)]
pub(super) enum Probe {
    Client,
    Program,
}
/// Locate only one of the two prebuilt native examples beside this test artifact.
fn binary(probe: Probe) -> PathBuf {
    let name = match (probe, cfg!(windows)) {
        (Probe::Client, true) => "hostserver_client_probe.exe",
        (Probe::Client, false) => "hostserver_client_probe",
        (Probe::Program, true) => "hostserver_program_probe.exe",
        (Probe::Program, false) => "hostserver_program_probe",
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
            "ts5250-hostserver-program-probe-{}-{}",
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
pub(super) struct Output {
    pub(super) code: i32,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
}
/// Keep stdin open for the invalid-argument case to prove rejection happens before any read.
pub(super) fn run_bytes(input: Vec<u8>, args: &[&str], hold_stdin: bool) -> Output {
    run_probe_bytes(Probe::Program, input, args, hold_stdin)
}
/// Cross-probe admission tests use the same bounded child owner without changing either production schema.
pub(super) fn run_probe_bytes(
    probe: Probe,
    input: Vec<u8>,
    args: &[&str],
    hold_stdin: bool,
) -> Output {
    let directory = Directory::new();
    let mut command = Command::new(binary(probe));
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
