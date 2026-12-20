//! Automatic OS printer dispatch:
//! - Linux & macOS (`T13.auto-print-linux`, CUPS): `lp` with `0600` temp files, RAII cleanup,
//!   `--` option termination, null stdio, and timeout/cancel kill+reap.
//! - Windows (`T13.auto-print-windows`): native Win32 Spooler API (`winspool.drv`)
//!   with bounded 64 KiB chunks, timeout/cancel `AbortPrinter`, and RAII `ClosePrinter`.

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use crate::settings::validate_printer_name;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::AtomicU64,
};
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use std::{sync::atomic::Ordering, time::Instant};
use std::{sync::atomic::AtomicBool, time::Duration};

pub(super) const DEFAULT_PRINT_TIMEOUT: Duration = Duration::from_secs(30);
const MIN_PRINT_TIMEOUT_MS: u64 = 100;
const MAX_PRINT_TIMEOUT_MS: u64 = 30_000;
#[cfg(any(target_os = "linux", target_os = "macos"))]
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[cfg(any(target_os = "linux", target_os = "macos"))]
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OsPrintError {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    Cancelled,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    InvalidPrinterName,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    EmptyPayload,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    TempFileFailed,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    SpawnFailed,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    NonZeroExit,
    #[cfg(target_os = "windows")]
    OpenPrinterFailed,
    #[cfg(target_os = "windows")]
    SpoolerFailed,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    TimedOut,
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct TempFileGuard {
    path: PathBuf,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Dispatches rendered SCS PDF bytes to the specified OS printer.
pub(super) fn print_pdf_bytes(
    printer: &str,
    pdf_bytes: &[u8],
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), OsPrintError> {
    dispatch_os(printer, pdf_bytes, "pdf", false, cancelled, timeout)
}

/// Dispatches host-transformed (HPT) raw bytes to the specified OS printer.
pub(super) fn print_raw_bytes(
    printer: &str,
    raw_bytes: &[u8],
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), OsPrintError> {
    dispatch_os(printer, raw_bytes, "prn", true, cancelled, timeout)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn dispatch_os(
    _printer: &str,
    _bytes: &[u8],
    _ext: &str,
    _raw: bool,
    _cancelled: &AtomicBool,
    _timeout: Duration,
) -> Result<(), OsPrintError> {
    Err(OsPrintError::UnsupportedPlatform)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn dispatch_os(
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(target_os = "windows")]
const WINDOWS_WRITE_CHUNK: usize = 64 * 1024;

#[cfg(target_os = "windows")]
trait WindowsSpooler {
    type Handle;
    fn open(&self, printer: &str) -> Result<Self::Handle, OsPrintError>;
    fn start_doc(
        &self,
        handle: &mut Self::Handle,
        doc_name: &str,
        datatype: &str,
    ) -> Result<(), OsPrintError>;
    fn start_page(&self, handle: &mut Self::Handle) -> Result<(), OsPrintError>;
    fn write(&self, handle: &mut Self::Handle, chunk: &[u8]) -> Result<usize, OsPrintError>;
    fn end_page(&self, handle: &mut Self::Handle) -> Result<(), OsPrintError>;
    fn end_doc(&self, handle: &mut Self::Handle) -> Result<(), OsPrintError>;
    fn abort(&self, handle: &mut Self::Handle);
    fn close(&self, handle: Self::Handle);
}

#[cfg(target_os = "windows")]
struct SpoolHandleGuard<'a, S: WindowsSpooler> {
    spooler: &'a S,
    handle: Option<S::Handle>,
}

#[cfg(target_os = "windows")]
impl<'a, S: WindowsSpooler> SpoolHandleGuard<'a, S> {
    fn new(spooler: &'a S, handle: S::Handle) -> Self {
        Self {
            spooler,
            handle: Some(handle),
        }
    }

    fn handle_mut(&mut self) -> &mut S::Handle {
        self.handle.as_mut().expect("spool handle active")
    }
}

#[cfg(target_os = "windows")]
impl<S: WindowsSpooler> Drop for SpoolHandleGuard<'_, S> {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            self.spooler.close(handle);
        }
    }
}

#[cfg(target_os = "windows")]
fn dispatch_with_spooler<S: WindowsSpooler>(
    spooler: &S,
    printer: &str,
    bytes: &[u8],
    doc_name: &str,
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

    let started = Instant::now();
    let handle = spooler.open(printer)?;
    let mut guard = SpoolHandleGuard::new(spooler, handle);

    if cancelled.load(Ordering::Acquire) {
        return Err(OsPrintError::Cancelled);
    }
    if started.elapsed() >= timeout {
        return Err(OsPrintError::TimedOut);
    }

    spooler.start_doc(guard.handle_mut(), doc_name, "RAW")?;
    if let Err(err) = spooler.start_page(guard.handle_mut()) {
        spooler.abort(guard.handle_mut());
        return Err(err);
    }

    let mut offset = 0usize;
    while offset < bytes.len() {
        if cancelled.load(Ordering::Acquire) {
            spooler.abort(guard.handle_mut());
            return Err(OsPrintError::Cancelled);
        }
        if started.elapsed() >= timeout {
            spooler.abort(guard.handle_mut());
            return Err(OsPrintError::TimedOut);
        }
        let end = (offset + WINDOWS_WRITE_CHUNK).min(bytes.len());
        match spooler.write(guard.handle_mut(), &bytes[offset..end]) {
            Ok(0) => {
                spooler.abort(guard.handle_mut());
                return Err(OsPrintError::SpoolerFailed);
            }
            Ok(written) => {
                let step = written.min(end - offset);
                offset += step;
            }
            Err(err) => {
                spooler.abort(guard.handle_mut());
                return Err(err);
            }
        }
    }

    if let Err(err) = spooler.end_page(guard.handle_mut()) {
        spooler.abort(guard.handle_mut());
        return Err(err);
    }
    if let Err(err) = spooler.end_doc(guard.handle_mut()) {
        spooler.abort(guard.handle_mut());
        return Err(err);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
mod win32_spooler {
    use super::{OsPrintError, WindowsSpooler};
    use std::ffi::c_void;

    #[repr(C)]
    struct DocInfo1W {
        doc_name: *mut u16,
        output_file: *mut u16,
        datatype: *mut u16,
    }

    #[link(name = "winspool")]
    unsafe extern "system" {
        fn OpenPrinterW(
            printer_name: *mut u16,
            handle: *mut *mut c_void,
            default: *mut c_void,
        ) -> i32;
        fn StartDocPrinterW(handle: *mut c_void, level: u32, doc_info: *const DocInfo1W) -> u32;
        fn StartPagePrinter(handle: *mut c_void) -> i32;
        fn WritePrinter(
            handle: *mut c_void,
            buf: *const c_void,
            count: u32,
            written: *mut u32,
        ) -> i32;
        fn EndPagePrinter(handle: *mut c_void) -> i32;
        fn EndDocPrinter(handle: *mut c_void) -> i32;
        fn AbortPrinter(handle: *mut c_void) -> i32;
        fn ClosePrinter(handle: *mut c_void) -> i32;
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) struct Win32Spooler;

    impl WindowsSpooler for Win32Spooler {
        type Handle = *mut c_void;

        fn open(&self, printer: &str) -> Result<Self::Handle, OsPrintError> {
            let mut wide = to_wide_nul(printer);
            let mut handle: *mut c_void = std::ptr::null_mut();
            let ok = unsafe { OpenPrinterW(wide.as_mut_ptr(), &mut handle, std::ptr::null_mut()) };
            if ok == 0 || handle.is_null() {
                return Err(OsPrintError::OpenPrinterFailed);
            }
            Ok(handle)
        }

        fn start_doc(
            &self,
            handle: &mut Self::Handle,
            doc_name: &str,
            datatype: &str,
        ) -> Result<(), OsPrintError> {
            let mut doc_w = to_wide_nul(doc_name);
            let mut type_w = to_wide_nul(datatype);
            let info = DocInfo1W {
                doc_name: doc_w.as_mut_ptr(),
                output_file: std::ptr::null_mut(),
                datatype: type_w.as_mut_ptr(),
            };
            let job_id = unsafe { StartDocPrinterW(*handle, 1, &info) };
            if job_id == 0 {
                return Err(OsPrintError::SpoolerFailed);
            }
            Ok(())
        }

        fn start_page(&self, handle: &mut Self::Handle) -> Result<(), OsPrintError> {
            if unsafe { StartPagePrinter(*handle) } == 0 {
                return Err(OsPrintError::SpoolerFailed);
            }
            Ok(())
        }

        fn write(&self, handle: &mut Self::Handle, chunk: &[u8]) -> Result<usize, OsPrintError> {
            let len = u32::try_from(chunk.len()).map_err(|_| OsPrintError::SpoolerFailed)?;
            let mut written: u32 = 0;
            let ok = unsafe { WritePrinter(*handle, chunk.as_ptr().cast(), len, &mut written) };
            if ok == 0 {
                return Err(OsPrintError::SpoolerFailed);
            }
            Ok(written as usize)
        }

        fn end_page(&self, handle: &mut Self::Handle) -> Result<(), OsPrintError> {
            if unsafe { EndPagePrinter(*handle) } == 0 {
                return Err(OsPrintError::SpoolerFailed);
            }
            Ok(())
        }

        fn end_doc(&self, handle: &mut Self::Handle) -> Result<(), OsPrintError> {
            if unsafe { EndDocPrinter(*handle) } == 0 {
                return Err(OsPrintError::SpoolerFailed);
            }
            Ok(())
        }

        fn abort(&self, handle: &mut Self::Handle) {
            unsafe {
                AbortPrinter(*handle);
            }
        }

        fn close(&self, handle: Self::Handle) {
            unsafe {
                ClosePrinter(handle);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn dispatch_os(
    printer: &str,
    bytes: &[u8],
    ext: &str,
    _raw: bool,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), OsPrintError> {
    let doc_name = if ext == "pdf" {
        "rs5250-report.pdf"
    } else {
        "rs5250-report.prn"
    };
    dispatch_with_spooler(
        &win32_spooler::Win32Spooler,
        printer,
        bytes,
        doc_name,
        cancelled,
        timeout,
    )
}

#[cfg(all(test, target_os = "windows"))]
mod windows_tests {
    use super::*;
    use std::sync::Mutex;

    struct MockSpooler {
        events: Mutex<Vec<String>>,
        written: Mutex<Vec<u8>>,
        fail_write_at: Option<usize>,
        sleep_per_write: Option<Duration>,
        cancel_after_first_write: Option<std::sync::Arc<AtomicBool>>,
        write_calls: Mutex<usize>,
    }

    impl MockSpooler {
        fn new() -> Self {
            Self {
                events: Mutex::new(Vec::new()),
                written: Mutex::new(Vec::new()),
                fail_write_at: None,
                sleep_per_write: None,
                cancel_after_first_write: None,
                write_calls: Mutex::new(0),
            }
        }
    }

    impl WindowsSpooler for MockSpooler {
        type Handle = u32;

        fn open(&self, printer: &str) -> Result<Self::Handle, OsPrintError> {
            self.events.lock().unwrap().push(format!("open:{printer}"));
            Ok(1)
        }

        fn start_doc(
            &self,
            _handle: &mut Self::Handle,
            doc_name: &str,
            datatype: &str,
        ) -> Result<(), OsPrintError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("start_doc:{doc_name}:{datatype}"));
            Ok(())
        }

        fn start_page(&self, _handle: &mut Self::Handle) -> Result<(), OsPrintError> {
            self.events.lock().unwrap().push("start_page".into());
            Ok(())
        }

        fn write(&self, _handle: &mut Self::Handle, chunk: &[u8]) -> Result<usize, OsPrintError> {
            let mut calls = self.write_calls.lock().unwrap();
            *calls += 1;
            let n = *calls;
            drop(calls);

            self.events.lock().unwrap().push(format!("write:{}", chunk.len()));
            if let Some(delay) = self.sleep_per_write {
                std::thread::sleep(delay);
            }
            if self.fail_write_at == Some(n) {
                return Err(OsPrintError::SpoolerFailed);
            }
            self.written.lock().unwrap().extend_from_slice(chunk);
            if n == 1
                && let Some(flag) = &self.cancel_after_first_write
            {
                flag.store(true, Ordering::SeqCst);
            }
            Ok(chunk.len())
        }

        fn end_page(&self, _handle: &mut Self::Handle) -> Result<(), OsPrintError> {
            self.events.lock().unwrap().push("end_page".into());
            Ok(())
        }

        fn end_doc(&self, _handle: &mut Self::Handle) -> Result<(), OsPrintError> {
            self.events.lock().unwrap().push("end_doc".into());
            Ok(())
        }

        fn abort(&self, _handle: &mut Self::Handle) {
            self.events.lock().unwrap().push("abort".into());
        }

        fn close(&self, _handle: Self::Handle) {
            self.events.lock().unwrap().push("close".into());
        }
    }

    #[test]
    fn windows_spooler_normal_pdf_and_raw_order_and_chunked_bytes() {
        let cancel = AtomicBool::new(false);
        let mock_pdf = MockSpooler::new();
        let pdf_payload = vec![b'P'; WINDOWS_WRITE_CHUNK + 123];
        dispatch_with_spooler(
            &mock_pdf,
            "lab-win-prt",
            &pdf_payload,
            "rs5250-report.pdf",
            &cancel,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(
            *mock_pdf.events.lock().unwrap(),
            vec![
                "open:lab-win-prt",
                "start_doc:rs5250-report.pdf:RAW",
                "start_page",
                "write:65536",
                "write:123",
                "end_page",
                "end_doc",
                "close",
            ]
        );
        assert_eq!(*mock_pdf.written.lock().unwrap(), pdf_payload);

        let mock_raw = MockSpooler::new();
        dispatch_with_spooler(
            &mock_raw,
            "lab-win-prt",
            b"\x1bEraw-pcl",
            "rs5250-report.prn",
            &cancel,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(
            *mock_raw.events.lock().unwrap(),
            vec![
                "open:lab-win-prt",
                "start_doc:rs5250-report.prn:RAW",
                "start_page",
                "write:9",
                "end_page",
                "end_doc",
                "close",
            ]
        );
        assert_eq!(*mock_raw.written.lock().unwrap(), b"\x1bEraw-pcl");
    }

    #[test]
    fn windows_spooler_rejects_invalid_empty_and_aborts_on_error_cancel_timeout() {
        let cancel = AtomicBool::new(false);
        let mock = MockSpooler::new();
        assert_eq!(
            dispatch_with_spooler(&mock, "-bad", b"x", "rs5250-report.pdf", &cancel, Duration::from_secs(1)),
            Err(OsPrintError::InvalidPrinterName)
        );
        assert_eq!(
            dispatch_with_spooler(&mock, "ok", b"", "rs5250-report.pdf", &cancel, Duration::from_secs(1)),
            Err(OsPrintError::EmptyPayload)
        );
        assert!(mock.events.lock().unwrap().is_empty());

        // Write failure aborts and closes
        let mut fail_mock = MockSpooler::new();
        fail_mock.fail_write_at = Some(1);
        assert_eq!(
            dispatch_with_spooler(&fail_mock, "ok", b"abc", "rs5250-report.pdf", &cancel, Duration::from_secs(5)),
            Err(OsPrintError::SpoolerFailed)
        );
        let evs = fail_mock.events.lock().unwrap().clone();
        assert!(evs.contains(&"abort".to_owned()) && evs.last().map(String::as_str) == Some("close"));

        // Mid-chunk cancellation aborts and closes
        let cancel_flag = std::sync::Arc::new(AtomicBool::new(false));
        let mut cancel_mock = MockSpooler::new();
        cancel_mock.cancel_after_first_write = Some(cancel_flag.clone());
        let big = vec![b'X'; WINDOWS_WRITE_CHUNK + 16];
        assert_eq!(
            dispatch_with_spooler(&cancel_mock, "ok", &big, "rs5250-report.pdf", &cancel_flag, Duration::from_secs(5)),
            Err(OsPrintError::Cancelled)
        );
        let evs = cancel_mock.events.lock().unwrap().clone();
        assert!(evs.contains(&"abort".to_owned()) && evs.last().map(String::as_str) == Some("close"));

        // Timeout between chunks aborts and closes
        let mut timeout_mock = MockSpooler::new();
        timeout_mock.sleep_per_write = Some(Duration::from_millis(60));
        assert_eq!(
            dispatch_with_spooler(&timeout_mock, "ok", &big, "rs5250-report.pdf", &cancel, Duration::from_millis(30)),
            Err(OsPrintError::TimedOut)
        );
        let evs = timeout_mock.events.lock().unwrap().clone();
        assert!(evs.contains(&"abort".to_owned()) && evs.last().map(String::as_str) == Some("close"));

        // Real Win32 OpenPrinterW rejects nonexistent printer cleanly without touching real printers
        assert_eq!(
            print_pdf_bytes(
                "rs5250-nonexistent-printer-0000",
                b"%PDF-1.4\n%%EOF\n",
                &cancel,
                Duration::from_secs(5),
            ),
            Err(OsPrintError::OpenPrinterFailed)
        );
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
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
