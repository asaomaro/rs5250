//! Each global-sink scenario gets a bounded child so deadlocks fail without hanging the suite.
use std::{
    collections::BTreeMap,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use ts5250_base::log::{
    LOG, LogContext, LogLevel, LogSink, child_log, reset_log_sink, set_log_sink,
};

const MODE: &str = "TS5250_BASE_NATIVE_LOG_TEST";
type Entry = (LogLevel, BTreeMap<String, String>, String);
#[derive(Default)]
struct Capture {
    entries: Mutex<Vec<Entry>>,
}
impl LogSink for Capture {
    fn enabled(&self, level: LogLevel) -> bool {
        level >= LogLevel::Info
    }
    fn log(&self, level: LogLevel, context: &LogContext, message: &str) {
        self.entries
            .lock()
            .unwrap()
            .push((level, context.values().clone(), message.to_owned()));
    }
}

/// Exercise the immutable context, shared replacement, and actual level filtering directly.
fn basic() {
    reset_log_sink();
    assert!(!LOG.enabled(LogLevel::Error));
    LOG.info("no sink");
    let parent = LogContext::default().with("component", "parent");
    let child = parent
        .with("component", "child")
        .with("session", "synthetic");
    assert_eq!(parent.values().get("component").unwrap(), "parent");
    assert!(!parent.values().contains_key("session"));
    let cloned = child.clone();
    let logger = child_log(child);
    let first = Arc::new(Capture::default());
    set_log_sink(first.clone());
    logger.debug("filtered");
    logger.info("日本😀");
    logger.warn("warning");
    logger.error("error");
    assert!(!logger.enabled(LogLevel::Debug));
    assert!(logger.enabled(LogLevel::Info));
    let entries = first.entries.lock().unwrap().clone();
    assert_eq!(
        entries.iter().map(|e| e.0).collect::<Vec<_>>(),
        [LogLevel::Info, LogLevel::Warn, LogLevel::Error]
    );
    assert_eq!(entries[0].1, *cloned.values());
    assert_eq!(entries[0].2, "日本😀");
    let second = Arc::new(Capture::default());
    set_log_sink(second.clone());
    logger.info("replacement");
    assert_eq!(first.entries.lock().unwrap().len(), 3);
    assert_eq!(second.entries.lock().unwrap()[0].2, "replacement");
    reset_log_sink();
    logger.error("noop again");
    assert!(!logger.enabled(LogLevel::Error));
    assert_eq!(second.entries.lock().unwrap().len(), 1);
}

/// User callbacks may replace the global sink; current calls retain one sink snapshot.
fn reentrant() {
    struct Reentrant {
        enabled: AtomicUsize,
        logged: AtomicUsize,
        next: Arc<Capture>,
    }
    impl LogSink for Reentrant {
        fn enabled(&self, _: LogLevel) -> bool {
            self.enabled.fetch_add(1, Ordering::SeqCst);
            set_log_sink(self.next.clone());
            true
        }
        fn log(&self, _: LogLevel, _: &LogContext, _: &str) {
            self.logged.fetch_add(1, Ordering::SeqCst);
            reset_log_sink();
        }
    }
    let next = Arc::new(Capture::default());
    let sink = Arc::new(Reentrant {
        enabled: AtomicUsize::new(0),
        logged: AtomicUsize::new(0),
        next: next.clone(),
    });
    set_log_sink(sink.clone());
    LOG.info("outer");
    assert_eq!(sink.enabled.load(Ordering::SeqCst), 1);
    assert_eq!(sink.logged.load(Ordering::SeqCst), 1);
    assert!(next.entries.lock().unwrap().is_empty());
    assert!(!LOG.enabled(LogLevel::Info));
}

/// Replaced sink destructors are user code too, including a destructor that installs a new sink.
fn reentrant_drop() {
    struct OnDrop {
        next: Arc<Capture>,
        dropped: Arc<AtomicUsize>,
    }
    impl LogSink for OnDrop {
        fn enabled(&self, _: LogLevel) -> bool {
            true
        }
        fn log(&self, _: LogLevel, _: &LogContext, _: &str) {}
    }
    impl Drop for OnDrop {
        fn drop(&mut self) {
            self.dropped.fetch_add(1, Ordering::SeqCst);
            set_log_sink(self.next.clone());
        }
    }
    let next = Arc::new(Capture::default());
    let count = Arc::new(AtomicUsize::new(0));
    set_log_sink(Arc::new(OnDrop {
        next: next.clone(),
        dropped: count.clone(),
    }));
    reset_log_sink();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    LOG.info("from installed sink");
    assert_eq!(next.entries.lock().unwrap().len(), 1);
    reset_log_sink();
}

/// Panic in callbacks cannot poison the shared lock or prevent subsequent replacement/output.
fn callback_panic() {
    struct Panics {
        on_enabled: bool,
    }
    impl LogSink for Panics {
        fn enabled(&self, _: LogLevel) -> bool {
            if self.on_enabled {
                panic!("synthetic enabled panic")
            }
            true
        }
        fn log(&self, _: LogLevel, _: &LogContext, _: &str) {
            panic!("synthetic output panic")
        }
    }
    for on_enabled in [true, false] {
        set_log_sink(Arc::new(Panics { on_enabled }));
        assert!(std::panic::catch_unwind(|| LOG.info("panic")).is_err());
        let sink = Arc::new(Capture::default());
        set_log_sink(sink.clone());
        LOG.info("recovered");
        assert_eq!(sink.entries.lock().unwrap().len(), 1);
    }
    reset_log_sink();
}

/// Readers share a single sink and immutable contexts without serializing user callbacks under its lock.
fn parallel() {
    let sink = Arc::new(Capture::default());
    set_log_sink(sink.clone());
    let handles: Vec<_> = (0..4)
        .map(|worker| {
            std::thread::spawn(move || {
                let logger = child_log(LogContext::default().with("worker", worker.to_string()));
                for _ in 0..100 {
                    logger.info("parallel");
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let entries = sink.entries.lock().unwrap();
    assert_eq!(entries.len(), 400);
    for worker in 0..4 {
        assert_eq!(
            entries
                .iter()
                .filter(|e| e.1["worker"] == worker.to_string())
                .count(),
            100
        );
    }
    drop(entries);
    reset_log_sink();
}

#[test]
fn native_logger_context_sink_and_lifetime() {
    if let Ok(mode) = std::env::var(MODE) {
        match mode.as_str() {
            "basic" => basic(),
            "reentrant" => reentrant(),
            "drop" => reentrant_drop(),
            "panic" => callback_panic(),
            "parallel" => parallel(),
            _ => panic!("unknown native logger test"),
        }
        return;
    }
    for mode in ["basic", "reentrant", "drop", "panic", "parallel"] {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "native_logger_context_sink_and_lifetime",
                "--nocapture",
            ])
            .env_clear()
            .env(MODE, mode)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for name in ["SystemRoot", "WINDIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let mut child = command.spawn().unwrap();
        let clock = Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success(), "logger scenario {mode}");
                break;
            }
            if clock.elapsed() > Duration::from_secs(5) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("logger scenario timeout: {mode}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
