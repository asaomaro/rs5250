//! GUIから独立した比較用sidecarの所有。
//!
//! Nodeのmainへ既存APIを委譲し、起動完了だけを専用ログから受け取る。
//! 起動途中の失敗もRAIIで回収し、stdinの寿命パイプで親異常死も伝える。
//! 移行元: packages/server/src/main.ts のmain/serve、移行workのdesignを参照。

pub mod arguments;
mod http;

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

const POLL: Duration = Duration::from_millis(25);
const LOG_LIMIT: u64 = 256 * 1024;

#[derive(Debug)]
pub struct LaunchError {
    pub kind: &'static str,
    message: &'static str,
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}
impl std::error::Error for LaunchError {}

/// 外部のI/Oエラー本文を公開せず、呼出元が分類できる結果を作る。
fn error(kind: &'static str, message: &'static str) -> LaunchError {
    LaunchError { kind, message }
}

#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub source_root: PathBuf,
    pub data_dir: PathBuf,
    pub node: OsString,
    pub bootstrap: PathBuf,
    pub startup_timeout: Duration,
}

/// 自分が起動したNodeだけを保持する。共有サーバーへattachする機能は持たない。
pub struct RunningServer {
    child: Child,
    log: PathBuf,
    port: u16,
}

impl RunningServer {
    /// 空の専用データで起動し、自分の子のlistenとHTTP応答を検証して返す。
    pub fn start(options: &LaunchOptions) -> Result<Self, LaunchError> {
        Self::start_cancellable(options, &AtomicBool::new(false))
    }

    /// GUI／CLIの終了要求を起動待ち中にも受け、途中の子も回収する。
    pub fn start_cancellable(
        options: &LaunchOptions,
        cancelled: &AtomicBool,
    ) -> Result<Self, LaunchError> {
        if !(Duration::from_millis(100)..=Duration::from_secs(120))
            .contains(&options.startup_timeout)
        {
            return Err(error("options", "起動待ち時間の指定が不正です"));
        }
        let root = options
            .source_root
            .canonicalize()
            .map_err(|_| error("source", "移行元ディレクトリを確認できません"))?;
        let main = root.join("packages/server/dist/main.js");
        let web = root.join("packages/web-ui/dist");
        if !main.is_file() || !web.join("index.html").is_file() {
            return Err(error("source", "移行元のビルド成果物がありません"));
        }
        let bootstrap = options
            .bootstrap
            .canonicalize()
            .map_err(|_| error("bootstrap", "起動用ファイルを確認できません"))?;
        let data = new_data_path(&options.data_dir, &root)?;
        create_private_dir(&data)
            .map_err(|_| error("data", "新しい専用データ領域を作成できません"))?;
        // 全保存先を明示し、Electronで漏れていたmacrosのcwd依存も持ち込まない。
        let profiles = data.join("profiles.json");
        use std::io::Write;
        private_file(&profiles)
            .and_then(|mut f| f.write_all(b"{\"systems\":[],\"sessions\":[]}"))
            .map_err(|_| error("data", "空の設定を作成できません"))?;
        let log = data.join("sidecar.log");
        let log_file = private_file(&log).map_err(|_| error("data", "起動ログを作成できません"))?;
        let log_copy = log_file
            .try_clone()
            .map_err(|_| error("data", "起動ログを準備できません"))?;
        let mut command = Command::new(&options.node);
        command.env_clear();
        // 開発シェルのNODE_OPTIONSや接続先・秘密を比較環境へ継承しない。
        for key in [
            "PATH",
            "SystemRoot",
            "SYSTEMROOT",
            "WINDIR",
            "TEMP",
            "TMP",
            "TMPDIR",
            "HOME",
            "USERPROFILE",
            "LANG",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let child = command
            .arg(bootstrap)
            .arg(main)
            .arg("--http")
            .arg("0")
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--web-root")
            .arg(web)
            .arg("--profiles")
            .arg(profiles)
            .arg("--connections")
            .arg(data.join("connections.json"))
            .arg("--macros")
            .arg(data.join("macros.json"))
            .current_dir(&data)
            .stdin(Stdio::piped())
            .stdout(log_copy)
            .stderr(log_file)
            .spawn()
            .map_err(|_| error("spawn", "Nodeサーバーを起動できません"))?;
        let mut server = Self {
            child,
            log,
            port: 0,
        };
        // この後の?もDropを通る。ready前に失敗しても所有する子を残さない。
        server.wait_ready(options.startup_timeout, cancelled)?;
        Ok(server)
    }

    /// 検証したloopbackのURLだけを返す。
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// プロセスツリーの計測に使う、所有している子のPIDを返す。
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// 子が終了したかを確認する。終了状態はChildが保持する。
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// 自分の子へ終了を要求し、猶予後に強制停止して必ずwaitする。
    pub fn shutdown(&mut self) -> io::Result<()> {
        if self.child.try_wait()?.is_some() {
            return Ok(());
        }
        // pipeのEOFは親の通常終了と異常終了で共通の通知になる。
        self.child.stdin.take();
        #[cfg(unix)]
        {
            // SAFETY: 未reapの所有する子のPID。終了との競合時もPIDは再利用されない。
            unsafe {
                libc::kill(self.child.id() as libc::pid_t, libc::SIGTERM);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if self.child.try_wait()?.is_some() {
                return Ok(());
            }
            thread::sleep(POLL);
        }
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }

    /// ログとHTTPを別々に確認し、無関係なhealth応答を起動成功にしない。
    fn wait_ready(&mut self, timeout: Duration, cancelled: &AtomicBool) -> Result<(), LaunchError> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if cancelled.load(Ordering::Relaxed) {
                return Err(error("cancelled", "サーバーの起動を取り消しました"));
            }
            if self
                .child
                .try_wait()
                .map_err(|_| error("child", "サーバーの状態を取得できません"))?
                .is_some()
            {
                return Err(error("child", "サーバーが起動途中で終了しました"));
            }
            let metadata =
                fs::metadata(&self.log).map_err(|_| error("log", "起動ログを確認できません"))?;
            if metadata.len() > LOG_LIMIT {
                return Err(error("log", "起動ログが上限を超えました"));
            }
            // metadata取得後の増加にも上限を掛け、子の書込みと競合しても全量を読まない。
            let mut bytes = Vec::new();
            File::open(&self.log)
                .and_then(|file| file.take(LOG_LIMIT + 1).read_to_end(&mut bytes))
                .map_err(|_| error("log", "起動ログを確認できません"))?;
            if bytes.len() as u64 > LOG_LIMIT {
                return Err(error("log", "起動ログが上限を超えました"));
            }
            if let Some(port) = ready_port(&bytes) {
                self.port = port;
                match http::check(port, deadline) {
                    Ok(()) => {
                        if self
                            .child
                            .try_wait()
                            .map_err(|_| error("child", "サーバーの状態を取得できません"))?
                            .is_none()
                        {
                            return Ok(());
                        }
                        return Err(error("child", "サーバーが起動確認中に終了しました"));
                    }
                    Err(failure)
                        if matches!(
                            failure.kind(),
                            io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
                        ) =>
                    {
                        return Err(error("health", "サーバーの起動確認応答が不正です"));
                    }
                    Err(_) => {}
                }
            }
            thread::sleep(POLL);
        }
        Err(error("timeout", "サーバーの起動を待ちきれませんでした"))
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// 既存設定を読まず拒否し、symlinkを解決して移行元への書込みも防ぐ。
fn new_data_path(path: &Path, source: &Path) -> Result<PathBuf, LaunchError> {
    if path.exists() {
        return Err(error("data", "データ領域は新しいパスを指定してください"));
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| error("data", "現在のディレクトリを確認できません"))?
            .join(path)
    };
    let parent = absolute
        .parent()
        .ok_or_else(|| error("data", "データ領域の親がありません"))?
        .canonicalize()
        .map_err(|_| error("data", "データ領域の親を確認できません"))?;
    let name = absolute
        .file_name()
        .ok_or_else(|| error("data", "データ領域の名前が不正です"))?;
    let result = parent.join(name);
    if result.starts_with(source) {
        return Err(error("data", "移行元の中にはデータを作成できません"));
    }
    Ok(result)
}

/// Unixでは初回作成時からprivateにし、chmodまでの公開窓を作らない。
fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// 新規専用ファイルだけを作り、既存ファイルの上書きやsymlink追従を避ける。
fn private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create_new(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// JSONの完成行だけから既存mainのlisten通知を受ける。一般のport属性は信用しない。
fn ready_port(bytes: &[u8]) -> Option<u16> {
    let text = std::str::from_utf8(bytes).ok()?;
    for line in text
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
    {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value
            .get("msg")
            .and_then(Value::as_str)
            .is_some_and(|msg| msg.starts_with("5250 MCP/Web server started"))
            && value.get("host").and_then(Value::as_str) == Some("127.0.0.1")
        {
            let port = u16::try_from(value.get("port")?.as_u64()?).ok()?;
            if port != 0 {
                return Some(port);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_record_requires_expected_shape_and_complete_line() {
        let valid = "{\"msg\":\"5250 MCP/Web server started (localhost only)\",\"host\":\"127.0.0.1\",\"port\":1234}\n";
        assert_eq!(ready_port(valid.as_bytes()), Some(1234));
        assert_eq!(
            ready_port(format!("null\n{{}}\nnot-json\n{valid}").as_bytes()),
            Some(1234)
        );
        assert_eq!(ready_port(valid.trim_end().as_bytes()), None);
        for value in [
            "null",
            "[]",
            "42",
            "\"x\"",
            "{}",
            "{\"port\":1234}",
            "{\"msg\":[],\"host\":\"127.0.0.1\",\"port\":1234}",
            "{\"msg\":\"5250 MCP/Web server started\",\"host\":\"0.0.0.0\",\"port\":1234}",
            "{\"msg\":\"5250 MCP/Web server started\",\"host\":\"127.0.0.1\",\"port\":0}",
            "{\"msg\":\"5250 MCP/Web server started\",\"host\":\"127.0.0.1\",\"port\":65536}",
        ] {
            assert_eq!(ready_port(format!("{value}\n").as_bytes()), None);
        }
    }
}
