//! 起動途中の失敗でもNodeを残さないことを、実プロセスで確認する。
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ts5250_desktop_runtime::{LaunchOptions, RunningServer};

static SEQUENCE: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
    source: PathBuf,
}
impl Fixture {
    /// 利用者設定を使わない専用の偽サーバーを作る。
    fn new(mode: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ts5250-runtime-{}-{nonce}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let source = root.join("source");
        fs::create_dir_all(source.join("packages/server/dist")).unwrap();
        fs::create_dir_all(source.join("packages/web-ui/dist")).unwrap();
        fs::write(source.join("packages/web-ui/dist/index.html"), "fixture").unwrap();
        let code = r#"
import http from 'node:http';
import fs from 'node:fs';
export async function main() {
  fs.writeFileSync('child.pid', String(process.pid));
  if (MODE === 'exit') process.exit(7);
  if (MODE === 'wait') return;
  if (MODE === 'flood') { process.stderr.write('x'.repeat(300000)); return; }
  const server = http.createServer((req,res) => {
    const body = req.url === '/healthz'
      ? (MODE === 'bad-health' ? '[]' : '{"status":"ok","sessions":0}')
      : '<html><div id="app"></div><script></script></html>';
    res.writeHead(200, {'content-length': Buffer.byteLength(body)}); res.end(body);
  });
  server.listen(0, '127.0.0.1', () => {
    process.stderr.write('null\n');
    process.stderr.write(JSON.stringify({msg:'5250 MCP/Web server started', host:'127.0.0.1', port:server.address().port})+'\n');
  });
  process.on('SIGTERM', () => { server.close(); process.exit(0); });
}
"#;
        fs::write(
            source.join("packages/server/dist/main.js"),
            format!("const MODE = {mode:?};\n{code}"),
        )
        .unwrap();
        Self { root, source }
    }
    /// 同じfixture内でもdataは新規作成だけを要求する。
    fn options(&self) -> LaunchOptions {
        LaunchOptions {
            source_root: self.source.clone(),
            data_dir: self.root.join("data"),
            node: "node".into(),
            bootstrap: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../scripts/node-sidecar.mjs"),
            startup_timeout: Duration::from_millis(700),
        }
    }
    /// 失敗結果だけでなく、spawn済みのプロセスがreapされたことを見る。
    #[cfg(unix)]
    fn assert_child_gone(&self) {
        let pid: i32 = fs::read_to_string(self.root.join("data/child.pid"))
            .unwrap()
            .parse()
            .unwrap();
        // SAFETY: 0は存在確認だけのシグナルで、対象の状態を変更しない。
        let result = unsafe { libc::kill(pid, 0) };
        assert_eq!(result, -1, "fixture child remains: {pid}");
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn owns_an_ephemeral_server_and_reaps_on_drop() {
    let fixture = Fixture::new("ok");
    let options = fixture.options();
    let server = RunningServer::start(&options).unwrap();
    assert!(server.url().starts_with("http://127.0.0.1:"));
    assert!(server.pid() > 0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&options.data_dir)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(options.data_dir.join("sidecar.log"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    drop(server);
    #[cfg(unix)]
    fixture.assert_child_gone();
}

#[test]
fn startup_failures_reap_the_owned_child() {
    for mode in ["wait", "exit", "bad-health", "flood"] {
        let fixture = Fixture::new(mode);
        let failure = match RunningServer::start(&fixture.options()) {
            Ok(_) => panic!("unexpected success: {mode}"),
            Err(failure) => failure,
        };
        if mode == "bad-health" {
            assert_eq!(failure.kind, "health");
        }
        if mode == "wait" {
            assert_eq!(failure.kind, "timeout");
        }
        #[cfg(unix)]
        fixture.assert_child_gone();
    }
}

#[test]
fn rejects_existing_data_without_changing_it() {
    let fixture = Fixture::new("ok");
    let options = fixture.options();
    fs::create_dir(&options.data_dir).unwrap();
    fs::write(options.data_dir.join("marker"), "original").unwrap();
    assert!(RunningServer::start(&options).is_err());
    assert_eq!(
        fs::read_to_string(options.data_dir.join("marker")).unwrap(),
        "original"
    );
    assert!(!options.data_dir.join("sidecar.log").exists());
}

#[test]
fn rejects_data_inside_source_before_writing() {
    let fixture = Fixture::new("ok");
    let mut options = fixture.options();
    options.data_dir = fixture.source.join("new-data");
    assert!(RunningServer::start(&options).is_err());
    assert!(!options.data_dir.exists());
}
