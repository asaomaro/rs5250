//! 20261115-native-fresh-install D2: immutable文字列contextと、一つの任意sinkだけを共有する。
//! callbackと古いsinkのDropをlock外へ出し、ログ処理からの再入を妨げない。
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// contextは値のsnapshot。追加は親やcloneを変更せず新しいcontextを作る。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct LogContext {
    values: Arc<BTreeMap<String, String>>,
}

impl LogContext {
    /// 構造化した文字列値を所有する。任意型やlive参照を受理しない。
    pub fn new(values: BTreeMap<String, String>) -> Self {
        Self {
            values: Arc::new(values),
        }
    }
    /// 子の追加値で同名keyだけを上書きし、元のsnapshotを保持する。
    pub fn with(&self, key: impl Into<String>, value: impl Into<String>) -> Self {
        let mut values = (*self.values).clone();
        values.insert(key.into(), value.into());
        Self::new(values)
    }
    /// sinkが必要な値を明示参照する。contextを変更する入口は公開しない。
    pub fn values(&self) -> &BTreeMap<String, String> {
        &self.values
    }
}

/// 実際の出力/flushは利用側の責務。messageは整形式の&strに統一する。
pub trait LogSink: Send + Sync {
    /// 指定levelの出力可否を返す。利用者コードは共有lockを保持せず実行される。
    fn enabled(&self, level: LogLevel) -> bool;
    /// 有効なmessageと不変contextを受け取る。出力先はsinkが所有する。
    fn log(&self, level: LogLevel, context: &LogContext, message: &str);
}

static SINK: RwLock<Option<Arc<dyn LogSink>>> = RwLock::new(None);

/// 既存loggerも以降のcallから同じ共有sinkを使う。
pub fn set_log_sink(sink: Arc<dyn LogSink>) {
    replace_sink(Some(sink));
}

/// sink無しは無出力、全level無効。既存contextは変更しない。
pub fn reset_log_sink() {
    replace_sink(None);
}

/// 古いsinkのDropも利用者コードなので、write guardを持ったまま実行しない。
fn replace_sink(next: Option<Arc<dyn LogSink>>) {
    let old = {
        let mut current = SINK.write().unwrap_or_else(|poison| poison.into_inner());
        std::mem::replace(&mut *current, next)
    };
    drop(old);
}

/// 有効判定/出力の間も同じsinkを保ち、両callbackをread guard外へ出す。
fn current_sink() -> Option<Arc<dyn LogSink>> {
    SINK.read()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
}

#[derive(Clone, Default)]
pub struct Logger {
    context: LogContext,
}

/// 不変contextを持つloggerを生成する。sinkの呼出しや出力は行わない。
pub fn child_log(context: LogContext) -> Logger {
    Logger { context }
}

pub static LOG: LazyLock<Logger> = LazyLock::new(Logger::default);

impl Logger {
    /// 利用者が遅いmessage生成を避けるために現在のsinkを問い合わせる。
    pub fn enabled(&self, level: LogLevel) -> bool {
        current_sink().is_some_and(|sink| sink.enabled(level))
    }
    /// 同一snapshotのsinkが有効なときだけ出力し、途中のsink切替とは混ぜない。
    pub fn log(&self, level: LogLevel, message: &str) {
        if let Some(sink) = current_sink()
            && sink.enabled(level)
        {
            sink.log(level, &self.context, message);
        }
    }
    /// debug levelで整形式messageを渡す。
    pub fn debug(&self, message: &str) {
        self.log(LogLevel::Debug, message);
    }
    /// info levelで整形式messageを渡す。
    pub fn info(&self, message: &str) {
        self.log(LogLevel::Info, message);
    }
    /// warn levelで整形式messageを渡す。
    pub fn warn(&self, message: &str) {
        self.log(LogLevel::Warn, message);
    }
    /// error levelで整形式messageを渡す。
    pub fn error(&self, message: &str) {
        self.log(LogLevel::Error, message);
    }
}
