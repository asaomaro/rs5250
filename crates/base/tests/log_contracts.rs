use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ts5250_base::log::{
    ChildLogger, CoreLogger, LOG, LogBindings, LogMessage, LoggerFactory, child_log,
    reset_log_sink, set_log_sink,
};

#[path = "support/log_probe.rs"]
mod log_probe;

const CHILD_MODE: &str = "TS5250_BASE_LOG_CONTRACT_PROBE";
type Hook = Arc<dyn Fn() + Send + Sync>;
type MethodHook = Arc<dyn Fn(&str) + Send + Sync>;
type Extracted = Box<dyn Fn(&[u16])>;

fn fixture() -> &'static Value {
    static VALUE: OnceLock<Value> = OnceLock::new();
    VALUE.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../contracts/base-support/fixtures.json"
        ))
        .unwrap()
    })
}

fn units(value: &Value) -> Vec<u16> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
        .collect()
}

fn key(value: &Value) -> String {
    String::from_utf16(&units(value)).unwrap()
}

fn bindings_from_tag(tag: &Value) -> LogBindings {
    assert_eq!(tag["kind"], "object");
    let bindings = LogBindings::default();
    for entry in tag["entries"].as_array().unwrap() {
        bindings.insert(key(&entry["key"]), entry["value"].clone());
    }
    bindings
}

fn snapshot(bindings: &LogBindings) -> Value {
    let entries: Vec<_> = bindings
        .snapshot()
        .into_iter()
        .map(|(key, value)| {
            let value = value.downcast::<Value>().ok().unwrap();
            json!({"key": key.encode_utf16().collect::<Vec<_>>(), "value": value.as_ref()})
        })
        .collect();
    json!({"kind":"object", "entries":entries})
}

fn emit_units(logger: &ChildLogger, level: &str, message: &[u16]) {
    match level {
        "debug" => logger.debug_utf16(message),
        "info" => logger.info_utf16(message),
        "warn" => logger.warn_utf16(message),
        "error" => logger.error_utf16(message),
        _ => panic!("unexpected fixture method"),
    }
}

#[derive(Clone, Default)]
struct Recorder {
    events: Arc<Mutex<Vec<Value>>>,
    operation: Arc<AtomicUsize>,
}

impl Recorder {
    fn push(&self, mut event: Value) {
        event["operation"] = json!(self.operation.load(Ordering::SeqCst));
        self.events.lock().unwrap().push(event);
    }

    fn factory_calls(&self) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "factory")
            .count()
    }

    fn assert_events(&self, expected: &Value) {
        let events = self.events.lock().unwrap();
        let expected = expected.as_array().unwrap();
        assert_eq!(events.len(), expected.len());
        for (index, (got, expected)) in events.iter().zip(expected).enumerate() {
            assert_eq!(got, expected, "original event {index}");
        }
    }
}

struct RecordedLogger {
    record: Recorder,
    name: &'static str,
    enabled: bool,
    hook: Option<MethodHook>,
}

impl RecordedLogger {
    fn emit(&self, method: &str, message: LogMessage<'_>) {
        self.record.push(json!({"kind":"method", "sink":self.name, "method":method, "message_units":message.to_utf16().as_ref()}));
        if let Some(hook) = &self.hook {
            hook(method);
        }
    }
}

impl CoreLogger for RecordedLogger {
    fn debug(&self, message: LogMessage<'_>) {
        self.emit("debug", message);
    }
    fn info(&self, message: LogMessage<'_>) {
        self.emit("info", message);
    }
    fn warn(&self, message: LogMessage<'_>) {
        self.emit("warn", message);
    }
    fn error(&self, message: LogMessage<'_>) {
        self.emit("error", message);
    }
    fn is_debug_enabled(&self) -> bool {
        self.record.push(json!({"kind":"method", "sink":self.name, "method":"isDebugEnabled", "result":self.enabled}));
        if let Some(hook) = &self.hook {
            hook("isDebugEnabled");
        }
        self.enabled
    }
}

fn factory(
    record: &Recorder,
    name: &'static str,
    enabled: bool,
    before: Option<Hook>,
    hook: Option<MethodHook>,
) -> Arc<LoggerFactory> {
    let record = record.clone();
    Arc::new(move |bindings| {
        record.push(json!({"kind":"factory", "sink":name, "bindings":snapshot(bindings)}));
        if let Some(before) = &before {
            before();
        }
        Arc::new(RecordedLogger {
            record: record.clone(),
            name,
            enabled,
            hook: hook.clone(),
        })
    })
}

fn original_sequence() {
    let source = &fixture()["logger"]["sequence"];
    assert_eq!(source["scope"], "rust_replay");
    let bindings: BTreeMap<_, _> = source["initial_bindings"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, tag)| (name.clone(), bindings_from_tag(tag)))
        .collect();
    let mut handles = BTreeMap::from([("default".to_owned(), LOG.clone())]);
    let mut extracted = BTreeMap::<String, Extracted>::new();
    let record = Recorder::default();
    reset_log_sink();
    assert_eq!(source["operations"].as_array().unwrap().len(), 52);
    for (index, operation) in source["operations"].as_array().unwrap().iter().enumerate() {
        record.operation.store(index, Ordering::SeqCst);
        let before = record.factory_calls();
        let handle = operation["handle"].as_str().unwrap_or("");
        let mut result = json!({"operation":index});
        match operation["op"].as_str().unwrap() {
            "create" => {
                handles.insert(
                    handle.to_owned(),
                    child_log(bindings[operation["bindings"].as_str().unwrap()].clone()),
                );
            }
            "set" => {
                let (name, enabled) = match operation["sink"].as_str().unwrap() {
                    "A" => ("A", true),
                    "B" => ("B", false),
                    _ => panic!("unknown fixture sink"),
                };
                set_log_sink(factory(&record, name, enabled, None, None));
            }
            "reset" => reset_log_sink(),
            "emit" => emit_units(
                &handles[handle],
                operation["level"].as_str().unwrap(),
                &units(&operation["message_units"]),
            ),
            "query" => {
                result["query"] = json!(handles[handle].is_debug_enabled());
            }
            "extract" => {
                let logger = handles[handle].clone();
                let level = operation["level"].as_str().unwrap().to_owned();
                extracted.insert(
                    operation["function"].as_str().unwrap().to_owned(),
                    Box::new(move |message| emit_units(&logger, &level, message)),
                );
            }
            "call_extracted" => extracted[operation["function"].as_str().unwrap()](&units(
                &operation["message_units"],
            )),
            "mutate" => {
                let map = &bindings[operation["bindings"].as_str().unwrap()];
                let key = key(&operation["key"]);
                if operation["remove"].as_bool() == Some(true) {
                    drop(map.remove(&key));
                } else {
                    drop(map.insert(key, operation["value"].clone()));
                }
            }
            _ => panic!("unknown fixture operation"),
        }
        result["factory_calls"] = json!(record.factory_calls() - before);
        assert_eq!(result, source["results"][index], "operation {index}");
    }
    assert_eq!(record.events.lock().unwrap().len(), 70);
    record.assert_events(&source["events"]);
    reset_log_sink();

    // Textの便宜入口とraw sliceのtrait入口も、同じ完全unitをsinkへ渡す。
    let record = Recorder::default();
    set_log_sink(factory(&record, "A", false, None, None));
    let logger = child_log(LogBindings::default());
    for level in ["debug", "info", "warn", "error"] {
        match level {
            "debug" => logger.debug("A😀"),
            "info" => logger.info("A😀"),
            "warn" => logger.warn("A😀"),
            "error" => logger.error("A😀"),
            _ => unreachable!(),
        }
    }
    let events = record.events.lock().unwrap();
    assert_eq!(events.len(), 8);
    for event in events.iter().filter(|e| e["kind"] == "method") {
        assert_eq!(event["message_units"], json!([65, 0xd83d, 0xde00]));
    }
    drop(events);
    let raw = [0xd800, 65, 0xdc00];
    assert!(
        matches!(LogMessage::Utf16(&raw).to_utf16(), std::borrow::Cow::Borrowed(slice) if std::ptr::eq(slice.as_ptr(),raw.as_ptr()))
    );
    assert_eq!(
        LogMessage::Text("A😀").to_utf16().as_ref(),
        [65, 0xd83d, 0xde00]
    );
    reset_log_sink();
}

fn original_reentry() {
    for row in fixture()["logger"]["reentry"].as_array().unwrap() {
        let record = Recorder::default();
        let bindings = LogBindings::default();
        bindings.insert(
            "component",
            json!({"kind":"string", "units":"reentry".encode_utf16().collect::<Vec<_>>()}),
        );
        let logger = child_log(bindings);
        let next = factory(&record, "B", false, None, None);
        let nested = logger.clone();
        let reenter: Hook = Arc::new(move || {
            set_log_sink(next.clone());
            nested.info_utf16(&[78, 0xdc00]);
        });
        let (before, hook): (Option<Hook>, Option<MethodHook>) = match row["id"].as_str().unwrap() {
            "factory_reentry" => (Some(reenter), None),
            "method_reentry" => (
                None,
                Some(Arc::new(move |method| {
                    if method == "debug" {
                        reenter();
                    }
                })),
            ),
            _ => panic!("unknown original reentry case"),
        };
        set_log_sink(factory(&record, "A", true, before, hook));
        logger.debug_utf16(&[79, 0xd800]);
        record.operation.store(1, Ordering::SeqCst);
        logger.warn_utf16(&[70, 0xd83d, 0xde00]);
        record.assert_events(&row["events"]);
        reset_log_sink();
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

fn run_child(mode: &str) {
    let mut child = OwnedChild(Some(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "logger_contracts_and_lifetime_probes"])
            .env(CHILD_MODE, mode)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    ));
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(status) = child.0.as_mut().unwrap().try_wait().unwrap() {
            child.0.take();
            assert!(status.success(), "logger child probe failed: {mode}");
            return;
        }
        assert!(
            Instant::now() < deadline,
            "logger child probe timed out: {mode}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn logger_contracts_and_lifetime_probes() {
    if let Some(mode) = std::env::var_os(CHILD_MODE) {
        match mode.to_str().unwrap() {
            "original" => {
                original_sequence();
                original_reentry();
            }
            "any" => log_probe::any_values(),
            "factory_drop" => log_probe::factory_drop(),
            "binding_drop" => log_probe::binding_drop(),
            "threads" => log_probe::threads(),
            "panic" => log_probe::panic_recovery(),
            _ => panic!("unknown logger child mode"),
        }
    } else {
        for mode in [
            "original",
            "any",
            "factory_drop",
            "binding_drop",
            "threads",
            "panic",
        ] {
            run_child(mode);
        }
    }
}
