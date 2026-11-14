//! 参照: 原版packages/base/src/log.ts。I/O先を選ばない共通のログ出口。
//! 20261114-native-base-support architectureに従い、guardはcallbackや旧値Dropへ渡さない。
use std::any::Any;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};

pub type BindingValue = Arc<dyn Any + Send + Sync>;

/// 型と共有identityを保持するlive map。cloneは同じmapを参照する。
#[derive(Clone, Default)]
pub struct LogBindings {
    values: Arc<RwLock<BTreeMap<String, BindingValue>>>,
}

impl LogBindings {
    /// 任意の所有値を追加する。返した旧値のDropもmapのguard外になる。
    pub fn insert<T: Any + Send + Sync>(
        &self,
        key: impl Into<String>,
        value: T,
    ) -> Option<BindingValue> {
        let key = key.into();
        let value: BindingValue = Arc::new(value);
        {
            let mut values = self.values.write().unwrap_or_else(|e| e.into_inner());
            values.insert(key, value)
        }
    }

    /// 値handleを取得する。型不一致時のArc解放もguardを外してから行う。
    pub fn get<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        let value = {
            let values = self.values.read().unwrap_or_else(|e| e.into_inner());
            values.get(key).cloned()
        };
        value.and_then(|value| value.downcast::<T>().ok())
    }

    /// 削除した値を返す。値のDropから同じmapへ再入してよい。
    pub fn remove(&self, key: &str) -> Option<BindingValue> {
        {
            let mut values = self.values.write().unwrap_or_else(|e| e.into_inner());
            values.remove(key)
        }
    }

    /// mapの対応関係とArcを一組で取得する。opaque値の内部状態は凍結しない。
    pub fn snapshot(&self) -> BTreeMap<String, BindingValue> {
        let values = self.values.read().unwrap_or_else(|e| e.into_inner());
        values.clone()
    }
}

/// call期間だけ借用するmessage。孤立UTF16 unitも置換せずに渡す。
#[derive(Debug, Clone, Copy)]
pub enum LogMessage<'a> {
    Text(&'a str),
    Utf16(&'a [u16]),
}

impl<'a> LogMessage<'a> {
    /// 保存や比較に使う完全なunit列を得る。生sliceはコピーしない。
    pub fn to_utf16(self) -> Cow<'a, [u16]> {
        match self {
            Self::Text(text) => Cow::Owned(text.encode_utf16().collect()),
            Self::Utf16(units) => Cow::Borrowed(units),
        }
    }
}

/// 出力とdebug判定は利用側が実装する。baseは出力先やflushを所有しない。
pub trait CoreLogger: Send + Sync {
    fn debug(&self, message: LogMessage<'_>);
    fn info(&self, message: LogMessage<'_>);
    fn warn(&self, message: LogMessage<'_>);
    fn error(&self, message: LogMessage<'_>);
    fn is_debug_enabled(&self) -> bool;
}

pub type LoggerFactory = dyn Fn(&LogBindings) -> Arc<dyn CoreLogger> + Send + Sync + 'static;

static FACTORY: RwLock<Option<Arc<LoggerFactory>>> = RwLock::new(None);

/// 既存handleも以後のcallで新factoryを使う。開始済みcallのsnapshotは変えない。
pub fn set_log_sink(factory: Arc<LoggerFactory>) {
    replace_factory(Some(factory));
}

/// 既定の無出力/debug=falseに戻す。handleやbindingsは破棄しない。
pub fn reset_log_sink() {
    replace_factory(None);
}

/// 旧factoryの解放は、そのDropがset/resetへ再入してもよい位置で行う。
fn replace_factory(next: Option<Arc<LoggerFactory>>) {
    let old = {
        let mut current = FACTORY.write().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *current, next)
    };
    drop(old);
}

#[derive(Clone)]
pub struct ChildLogger {
    bindings: LogBindings,
}

/// 生成時にfactoryを呼ばず、bindingsのlive handleだけを保持する。
pub fn child_log(bindings: LogBindings) -> ChildLogger {
    ChildLogger { bindings }
}

pub static LOG: LazyLock<ChildLogger> = LazyLock::new(|| child_log(LogBindings::default()));

impl ChildLogger {
    /// factory/backendのArcをcall完了まで保ち、内部guardはuser codeより先に解放する。
    fn with_logger<R>(&self, noop: R, call: impl FnOnce(&dyn CoreLogger) -> R) -> R {
        let factory = {
            let current = FACTORY.read().unwrap_or_else(|e| e.into_inner());
            current.clone()
        };
        match factory {
            Some(factory) => {
                let logger = factory(&self.bindings);
                call(logger.as_ref())
            }
            None => noop,
        }
    }

    /// 整形式Unicodeのdebug messageを渡す。enable queryは自動追加しない。
    pub fn debug(&self, message: &str) {
        CoreLogger::debug(self, LogMessage::Text(message));
    }

    /// 生UTF16のdebug messageをそのまま渡す。
    pub fn debug_utf16(&self, message: &[u16]) {
        CoreLogger::debug(self, LogMessage::Utf16(message));
    }

    /// 整形式Unicodeのinfo messageを渡す。
    pub fn info(&self, message: &str) {
        CoreLogger::info(self, LogMessage::Text(message));
    }

    /// 生UTF16のinfo messageをそのまま渡す。
    pub fn info_utf16(&self, message: &[u16]) {
        CoreLogger::info(self, LogMessage::Utf16(message));
    }

    /// 整形式Unicodeのwarn messageを渡す。
    pub fn warn(&self, message: &str) {
        CoreLogger::warn(self, LogMessage::Text(message));
    }

    /// 生UTF16のwarn messageをそのまま渡す。
    pub fn warn_utf16(&self, message: &[u16]) {
        CoreLogger::warn(self, LogMessage::Utf16(message));
    }

    /// 整形式Unicodeのerror messageを渡す。
    pub fn error(&self, message: &str) {
        CoreLogger::error(self, LogMessage::Text(message));
    }

    /// 生UTF16のerror messageをそのまま渡す。
    pub fn error_utf16(&self, message: &[u16]) {
        CoreLogger::error(self, LogMessage::Utf16(message));
    }

    /// 現factoryのdebug判定を一度だけ問い合わせる。
    pub fn is_debug_enabled(&self) -> bool {
        CoreLogger::is_debug_enabled(self)
    }
}

impl CoreLogger for ChildLogger {
    fn debug(&self, message: LogMessage<'_>) {
        self.with_logger((), |logger| logger.debug(message));
    }
    fn info(&self, message: LogMessage<'_>) {
        self.with_logger((), |logger| logger.info(message));
    }
    fn warn(&self, message: LogMessage<'_>) {
        self.with_logger((), |logger| logger.warn(message));
    }
    fn error(&self, message: LogMessage<'_>) {
        self.with_logger((), |logger| logger.error(message));
    }
    fn is_debug_enabled(&self) -> bool {
        self.with_logger(false, |logger| logger.is_debug_enabled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Enabled;
    impl CoreLogger for Enabled {
        fn debug(&self, _: LogMessage<'_>) {}
        fn info(&self, _: LogMessage<'_>) {}
        fn warn(&self, _: LogMessage<'_>) {}
        fn error(&self, _: LogMessage<'_>) {}
        fn is_debug_enabled(&self) -> bool {
            true
        }
    }

    #[test]
    fn private_poisoned_cells_recover_values_and_factory() {
        let bindings = LogBindings::default();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut values = bindings.values.write().unwrap();
            values.insert("before".into(), Arc::new(7_u32));
            panic!("synthetic binding poison");
        }));
        assert!(bindings.values.is_poisoned());
        assert_eq!(*bindings.get::<u32>("before").unwrap(), 7);
        bindings.insert("after", 9_u32);
        assert_eq!(*bindings.get::<u32>("after").unwrap(), 9);
        assert!(bindings.snapshot().contains_key("before"));
        assert!(bindings.remove("before").is_some());
        let _ = std::panic::catch_unwind(|| {
            let _guard = FACTORY.write().unwrap();
            panic!("synthetic factory poison");
        });
        assert!(FACTORY.is_poisoned());
        set_log_sink(Arc::new(|_| -> Arc<dyn CoreLogger> { Arc::new(Enabled) }));
        assert!(LOG.is_debug_enabled());
        reset_log_sink();
        assert!(!LOG.is_debug_enabled());
    }
}
