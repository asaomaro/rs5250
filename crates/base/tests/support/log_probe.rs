//! Rust固有の所有権・thread契約。全probeは親testの期限付きchild内で動く。
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use ts5250_base::log::{
    CoreLogger, LOG, LogBindings, LogMessage, child_log, reset_log_sink, set_log_sink,
};

struct Backend {
    emit: Box<dyn Fn() + Send + Sync>,
    query: Box<dyn Fn() -> bool + Send + Sync>,
}
impl CoreLogger for Backend {
    fn debug(&self, _: LogMessage<'_>) {
        (self.emit)();
    }
    fn info(&self, _: LogMessage<'_>) {
        (self.emit)();
    }
    fn warn(&self, _: LogMessage<'_>) {
        (self.emit)();
    }
    fn error(&self, _: LogMessage<'_>) {
        (self.emit)();
    }
    fn is_debug_enabled(&self) -> bool {
        (self.query)()
    }
}
fn backend(
    emit: impl Fn() + Send + Sync + 'static,
    query: impl Fn() -> bool + Send + Sync + 'static,
) -> Arc<dyn CoreLogger> {
    Arc::new(Backend {
        emit: Box::new(emit),
        query: Box::new(query),
    })
}

pub fn any_values() {
    struct NonClone(AtomicUsize);
    let bindings = LogBindings::default();
    bindings.insert("opaque", NonClone(AtomicUsize::new(7)));
    let value = bindings.get::<NonClone>("opaque").unwrap();
    assert!(bindings.get::<String>("opaque").is_none());
    let snapshot = bindings.snapshot();
    let retained = snapshot["opaque"]
        .clone()
        .downcast::<NonClone>()
        .ok()
        .unwrap();
    assert!(Arc::ptr_eq(&value, &retained));
    let shared = Arc::new(Mutex::new(vec![1_u32]));
    bindings.insert("shared", shared.clone());
    assert!(Arc::ptr_eq(
        bindings
            .get::<Arc<Mutex<Vec<u32>>>>("shared")
            .unwrap()
            .as_ref(),
        &shared
    ));
    shared.lock().unwrap().push(2);
    assert_eq!(
        *bindings
            .get::<Arc<Mutex<Vec<u32>>>>("shared")
            .unwrap()
            .lock()
            .unwrap(),
        [1, 2]
    );
    let clone = bindings.clone();
    clone.insert("added", true);
    assert!(*bindings.get::<bool>("added").unwrap());
    assert!(!snapshot.contains_key("added"));
    value.0.store(9, Ordering::SeqCst);
    assert_eq!(retained.0.load(Ordering::SeqCst), 9);

    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    set_log_sink(Arc::new(move |map| {
        count.fetch_add(1, Ordering::SeqCst);
        if let Some(value) = map.get::<NonClone>("opaque") {
            value.0.fetch_add(1, Ordering::SeqCst);
        }
        backend(|| {}, || false)
    }));
    let logger = child_log(clone);
    logger.clone().debug("first");
    assert!(!logger.is_debug_enabled());
    LOG.info("global");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_eq!(value.0.load(Ordering::SeqCst), 11);
    reset_log_sink();
}

struct FactoryDrop(Arc<AtomicUsize>);
impl Drop for FactoryDrop {
    fn drop(&mut self) {
        reset_log_sink();
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
pub fn factory_drop() {
    reset_log_sink();
    let completed = Arc::new(AtomicUsize::new(0));
    for replace in [true, false] {
        let token = FactoryDrop(completed.clone());
        // cellだけがfactoryを所有する。余分なArcがDropを遅らせないようにする。
        set_log_sink(Arc::new(move |_| {
            let _keep_alive = &token;
            backend(|| {}, || true)
        }));
        if replace {
            set_log_sink(Arc::new(|_| backend(|| {}, || true)));
        } else {
            reset_log_sink();
        }
        assert!(!LOG.is_debug_enabled());
    }
    assert_eq!(completed.load(Ordering::SeqCst), 2);
}

struct BindingDrop {
    bindings: LogBindings,
    completed: Arc<AtomicUsize>,
}
impl Drop for BindingDrop {
    fn drop(&mut self) {
        drop(self.bindings.insert("from_drop", 42_u32));
        self.completed.fetch_add(1, Ordering::SeqCst);
    }
}
pub fn binding_drop() {
    let bindings = LogBindings::default();
    let completed = Arc::new(AtomicUsize::new(0));
    bindings.insert(
        "old",
        BindingDrop {
            bindings: bindings.clone(),
            completed: completed.clone(),
        },
    );
    let old = bindings.insert("old", 7_u32);
    assert_eq!(completed.load(Ordering::SeqCst), 0);
    drop(old);
    assert_eq!(completed.load(Ordering::SeqCst), 1);
    assert_eq!(*bindings.get::<u32>("from_drop").unwrap(), 42);
    bindings.insert(
        "removed",
        BindingDrop {
            bindings: bindings.clone(),
            completed: completed.clone(),
        },
    );
    let old = bindings.remove("removed");
    assert_eq!(completed.load(Ordering::SeqCst), 1);
    drop(old);
    assert_eq!(completed.load(Ordering::SeqCst), 2);
    assert_eq!(*bindings.get::<u32>("from_drop").unwrap(), 42);
}

pub fn threads() {
    reset_log_sink();
    let bindings = LogBindings::default();
    let logger = child_log(bindings.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let finished_a = Arc::new(AtomicUsize::new(0));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let release_rx = Mutex::new(release_rx);
    let a_calls = calls.clone();
    let a_done = finished_a.clone();
    set_log_sink(Arc::new(move |_| {
        a_calls.fetch_add(1, Ordering::SeqCst);
        entered_tx.send(()).unwrap();
        release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        let done = a_done.clone();
        backend(
            move || {
                done.fetch_add(1, Ordering::SeqCst);
            },
            || true,
        )
    }));
    let old_handle = logger.clone();
    let worker = std::thread::spawn(move || old_handle.debug_utf16(&[0xd800]));
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let b_calls = calls.clone();
    set_log_sink(Arc::new(move |_| {
        b_calls.fetch_add(1, Ordering::SeqCst);
        backend(|| {}, || false)
    }));
    bindings.insert("while_factory_runs", true);
    logger.info("new factory");
    assert_eq!(finished_a.load(Ordering::SeqCst), 0);
    release_tx.send(()).unwrap();
    worker.join().unwrap();
    assert_eq!(finished_a.load(Ordering::SeqCst), 1);
    assert!(!LOG.is_debug_enabled());
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    let workers: Vec<_> = (0..4)
        .map(|thread| {
            let bindings = bindings.clone();
            std::thread::spawn(move || {
                for index in 0..32 {
                    let key = format!("{thread}:{index}");
                    bindings.insert(&key, index);
                    assert_eq!(*bindings.get::<i32>(&key).unwrap(), index);
                    assert!(bindings.snapshot().contains_key(&key));
                }
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(bindings.snapshot().len(), 129);
    reset_log_sink();
}

pub fn panic_recovery() {
    let logger = child_log(LogBindings::default());
    for factory_panics in [true, false] {
        for method in ["debug", "info", "warn", "error", "query"] {
            set_log_sink(Arc::new(move |_| {
                assert!(!factory_panics, "synthetic factory panic");
                backend(
                    || panic!("synthetic method panic"),
                    || panic!("synthetic query panic"),
                )
            }));
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    match method {
                        "debug" => logger.debug_utf16(&[0xd800]),
                        "info" => logger.info_utf16(&[0xd800]),
                        "warn" => logger.warn_utf16(&[0xd800]),
                        "error" => logger.error_utf16(&[0xd800]),
                        "query" => {
                            logger.is_debug_enabled();
                        }
                        _ => unreachable!(),
                    }
                }))
                .is_err()
            );
            reset_log_sink();
            assert!(!logger.is_debug_enabled());
            set_log_sink(Arc::new(|_| backend(|| {}, || true)));
            logger.info("recovered");
            assert!(logger.is_debug_enabled());
        }
    }
    reset_log_sink();
}
