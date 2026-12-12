//! Automatic OS printer dispatch via `lp` on Linux (`T13.auto-print-linux`).
//!
//! Writes bounded payloads to `0600` temp files with RAII cleanup, invokes `lp`
//! with `--` option termination and null stdio, and enforces both timeout and
//! cancellation by killing and reaping the child process.

#[cfg(target_os = "linux")]
use crate::settings::validate_printer_name;
#[cfg(target_os = "linux")]
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};
use std::{sync::atomic::AtomicBool, time::Duration};

pub(super) const DEFAULT_PRINT_TIMEOUT: Duration = Duration::from_secs(30);
const MIN_PRINT_TIMEOUT_MS: u64 = 100;
const MAX_PRINT_TIMEOUT_MS: u64 = 30_000;
#[cfg(target_os = "linux")]
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[cfg(target_os = "linux")]
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OsPrintError {
    #[cfg(target_os = "linux")]
    Cancelled,
    #[cfg(target_os = "linux")]
    InvalidPrinterName,
    #[cfg(target_os = "linux")]
    EmptyPayload,
    #[cfg(target_os = "linux")]
    TempFileFailed,
    #[cfg(target_os = "linux")]
    SpawnFailed,
    #[cfg(target_os = "linux")]
    NonZeroExit,
    #[cfg(target_os = "linux")]
    TimedOut,
    #[cfg(not(target_os = "linux"))]
    UnsupportedPlatform,
}

/// Returns the effective `lp` timeout, clamped to `100..=30_000` ms.
///
/// The optional `TS5250_AUTO_PRINT_TIMEOUT_MS` override can only tighten the
/// timeout (for integration testing) and can never disable or extend beyond 30s.
pub(super) fn effective_print_timeout() -> Duration {
    if let Ok(raw) = std::env::var("TS5250_AUTO_PRINT_TIMEOUT_MS")
        && let Ok(ms) = raw.trim().parse::<u64>()
        && ms > 0
    {
        return Duration::from_millis(ms.clamp(MIN_PRINT_TIMEOUT_MS, MAX_PRINT_TIMEOUT_MS));
    }
    DEFAULT_PRINT_TIMEOUT
}

#[cfg(target_os = "linux")]
struct TempFileGuard {
    path: PathBuf,
}

#[cfg(target_os = "linux")]
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Dispatches rendered SCS PDF bytes to the specified Linux OS printer via `lp`.
pub(super) fn print_pdf_bytes(
    printer: &str,
    pdf_bytes: &[u8],
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), OsPrintError> {
    dispatch_lp(printer, pdf_bytes, "pdf", false, cancelled, timeout)
}

/// Dispatches host-transformed (HPT) raw bytes to the specified Linux OS printer via `lp -o raw`.
pub(super) fn print_raw_bytes(
    printer: &str,
    raw_bytes: &[u8],
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), OsPrintError> {
    dispatch_lp(printer, raw_bytes, "prn", true, cancelled, timeout)
}

#[cfg(not(target_os = "linux"))]
fn dispatch_lp(
    _printer: &str,
    _bytes: &[u8],
    _ext: &str,
    _raw: bool,
    _cancelled: &AtomicBool,
    _timeout: Duration,
) -> Result<(), OsPrintError> {
    Err(OsPrintError::UnsupportedPlatform)
}

#[cfg(target_os = "linux")]
fn dispatch_lp(
    printer: &str,
    bytes: &[u8],
    ext: &str,
    raw: bool,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), OsPrintError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(OsPrintError::Cancelled);
    }
    if !validate_printer_name(printer) {
        return Err(OsPrintError::InvalidPrinterName);
    }
    if bytes.is_empty() {
        return Err(OsPrintError::EmptyPayload);
    }

    let tmp_guard = create_secure_temp(bytes, ext)?;

    if cancelled.load(Ordering::Acquire) {
        return Err(OsPrintError::Cancelled);
    }

    let mut cmd = Command::new("lp");
    cmd.arg("-d").arg(printer);
    if raw {
        cmd.arg("-o").arg("raw");
    }
    cmd.arg("--")
        .arg(&tmp_guard.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = cmd.spawn().map_err(|_| OsPrintError::SpawnFailed)?;
    let started = Instant::now();

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(OsPrintError::NonZeroExit)
                };
            }
            Ok(None) => {
                if cancelled.load(Ordering::Acquire) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(OsPrintError::Cancelled);
                }
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(OsPrintError::TimedOut);
                }
                std::thread::sleep(POLL_INTERVAL);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(OsPrintError::NonZeroExit);
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn create_secure_temp(bytes: &[u8], ext: &str) -> Result<TempFileGuard, OsPrintError> {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    for _ in 0..32 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("rs5250-lp-{pid}-{seq}.{ext}"));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600);
        match opts.open(&path) {
            Ok(mut file) => {
                let guard = TempFileGuard { path };
                file.write_all(bytes)
                    .map_err(|_| OsPrintError::TempFileFailed)?;
                file.sync_all().map_err(|_| OsPrintError::TempFileFailed)?;
                drop(file);
                return Ok(guard);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(OsPrintError::TempFileFailed),
        }
    }
    Err(OsPrintError::TempFileFailed)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    static TEST_PATH_LOCK: Mutex<()> = Mutex::new(());

    struct PathGuard(Option<std::ffi::OsString>);
    impl Drop for PathGuard {
        fn drop(&mut self) {
            match &self.0 {
                Some(prev) => unsafe { std::env::set_var("PATH", prev) },
                None => unsafe { std::env::remove_var("PATH") },
            }
        }
    }

    fn install_fake_lp(dir: &std::path::Path, script_body: &str) -> PathGuard {
        let lp = dir.join("lp");
        fs::write(&lp, script_body).unwrap();
        fs::set_permissions(&lp, fs::Permissions::from_mode(0o755)).unwrap();
        let prev = std::env::var_os("PATH");
        unsafe {
            std::env::set_var("PATH", dir);
        }
        PathGuard(prev)
    }

    #[test]
    fn print_pdf_and_raw_invoke_lp_with_expected_args_and_clean_temp_files() {
        let _lock = TEST_PATH_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let log_args = dir.path().join("args.txt");
        let copied = dir.path().join("payload.bin");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\nfor last; do true; done\n/bin/cp \"$last\" \"{}\"\n",
            log_args.display(),
            copied.display()
        );
        let _guard = install_fake_lp(dir.path(), &script);

        let cancel = AtomicBool::new(false);
        print_pdf_bytes(
            "lab-prt1",
            b"%PDF-1.4\n%%EOF\n",
            &cancel,
            Duration::from_secs(5),
        )
        .unwrap();
        let args: Vec<String> = fs::read_to_string(&log_args)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(args[0], "-d");
        assert_eq!(args[1], "lab-prt1");
        assert_eq!(args[2], "--");
        assert!(args[3].ends_with(".pdf"));
        assert!(
            !std::path::Path::new(&args[3]).exists(),
            "temp pdf must be cleaned up"
        );
        assert_eq!(fs::read(&copied).unwrap(), b"%PDF-1.4\n%%EOF\n");

        print_raw_bytes("lab-prt1", b"\x1bEraw-pcl", &cancel, Duration::from_secs(5)).unwrap();
        let raw_args: Vec<String> = fs::read_to_string(&log_args)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(raw_args[0], "-d");
        assert_eq!(raw_args[1], "lab-prt1");
        assert_eq!(raw_args[2], "-o");
        assert_eq!(raw_args[3], "raw");
        assert_eq!(raw_args[4], "--");
        assert!(raw_args[5].ends_with(".prn"));
        assert!(
            !std::path::Path::new(&raw_args[5]).exists(),
            "temp prn must be cleaned up"
        );
        assert_eq!(fs::read(&copied).unwrap(), b"\x1bEraw-pcl");
    }

    #[test]
    fn print_rejects_invalid_names_empty_payload_nonzero_timeout_and_cancel() {
        let _lock = TEST_PATH_LOCK.lock().unwrap();
        let cancel = AtomicBool::new(false);
        assert_eq!(
            print_pdf_bytes("-bad", b"x", &cancel, Duration::from_secs(1)),
            Err(OsPrintError::InvalidPrinterName)
        );
        assert_eq!(
            print_pdf_bytes("ok", b"", &cancel, Duration::from_secs(1)),
            Err(OsPrintError::EmptyPayload)
        );

        let dir = tempfile::tempdir().unwrap();
        let _fail_guard = install_fake_lp(dir.path(), "#!/bin/sh\nexit 1\n");
        assert_eq!(
            print_pdf_bytes("ok", b"%PDF", &cancel, Duration::from_secs(5)),
            Err(OsPrintError::NonZeroExit)
        );
        drop(_fail_guard);

        let _hang_guard = install_fake_lp(dir.path(), "#!/bin/sh\nexec /bin/sleep 30\n");
        assert_eq!(
            print_pdf_bytes("ok", b"%PDF", &cancel, Duration::from_millis(120)),
            Err(OsPrintError::TimedOut)
        );

        let cancel_flag = std::sync::Arc::new(AtomicBool::new(false));
        let trigger = cancel_flag.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            trigger.store(true, Ordering::SeqCst);
        });
        assert_eq!(
            print_pdf_bytes("ok", b"%PDF", &cancel_flag, Duration::from_secs(10)),
            Err(OsPrintError::Cancelled)
        );
    }
}
