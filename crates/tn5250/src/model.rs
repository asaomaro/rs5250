//! 20261114-native-tn5250-wire design「文字・byte・エラーと予算」の共有型。
//! byte/変数のDebugは値を伏せ、baseのエラー語彙と原因の所有を維持する。
use std::{error::Error, fmt};
use ts5250_base::errors::{As400Error, ErrorCode};

/// 孤立surrogateも保持する文字列。保存時のUSV変換は呼出側が明示する。
pub type Utf16 = Vec<u16>;

/// callerへ所有を渡すbyte列。Debugへ実レコードや認証byteを出さない。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Bytes(Vec<u8>);
impl Bytes {
    /// callerが既に所有するVecを移す。新規cloneや暗黙の符号化は行わない。
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
    /// 値の明示利用だけを許し、診断出力への自動展開はしない。
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
    /// 後続transport/consumerへ割当済みbufferの所有を渡す。
    pub fn into_vec(self) -> Vec<u8> {
        self.0
    }
}
impl fmt::Debug for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bytes").field("len", &self.0.len()).finish()
    }
}
impl From<Vec<u8>> for Bytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(bytes)
    }
}

/// NEW-ENVIRONの入力値。raw優先とNone/空の意味はenvironmentの所有する契約。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct UserVar {
    pub name: Utf16,
    pub value: Option<Utf16>,
    pub raw: Option<Vec<u8>>,
}
impl fmt::Debug for UserVar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserVar")
            .field("name_units", &self.name.len())
            .field("value_units", &self.value.as_ref().map(Vec::len))
            .field("raw_bytes", &self.raw.as_ref().map(Vec::len))
            .finish()
    }
}

/// 論理使用量の種別。異なる寿命のcounterを一括resetしないための閉じた集合。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Resource {
    InputBytes,
    RecordBytes,
    SubnegotiationBytes,
    AuthStashBytes,
    OutgoingBytes,
    Events,
    ConfigRawBytes,
    ConfigTextUnits,
    UserVariables,
    NvtOutputBytes,
}
impl Resource {
    /// 設定値と検査対象を同じ集合から列挙する。
    pub const ALL: [Self; 10] = [
        Self::InputBytes,
        Self::RecordBytes,
        Self::SubnegotiationBytes,
        Self::AuthStashBytes,
        Self::OutgoingBytes,
        Self::Events,
        Self::ConfigRawBytes,
        Self::ConfigTextUnits,
        Self::UserVariables,
        Self::NvtOutputBytes,
    ];
}

/// 受信を閉じるかはengineの操作境界が決める（20261114-native-tn5250-wire D5/D6）。
pub enum WireError {
    Base(As400Error),
    LimitExceeded { resource: Resource, limit: usize },
    InvalidConfig { field: &'static str },
    Closed,
    StaleAuth,
}
impl WireError {
    /// base所有の語彙で上位層へ失敗の分類を返す。
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Base(error) => error.code(),
            Self::LimitExceeded { .. } | Self::StaleAuth => ErrorCode::ProtocolError,
            Self::InvalidConfig { .. } => ErrorCode::ConfigError,
            Self::Closed => ErrorCode::SessionClosed,
        }
    }
}
impl From<As400Error> for WireError {
    fn from(error: As400Error) -> Self {
        Self::Base(error)
    }
}
impl fmt::Debug for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // 元のmessage/causeに外部値があってもDebugへ自動的に混ぜない。
            Self::Base(error) => f.debug_tuple("Base").field(&error.code()).finish(),
            Self::LimitExceeded { resource, limit } => f
                .debug_struct("LimitExceeded")
                .field("resource", resource)
                .field("limit", limit)
                .finish(),
            Self::InvalidConfig { .. } => f.write_str("InvalidConfig"),
            Self::Closed => f.write_str("Closed"),
            Self::StaleAuth => f.write_str("StaleAuth"),
        }
    }
}
impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // GDS/readerの公開エラー文言は原因を含めず保持する。
            Self::Base(error) => error.fmt(f),
            Self::LimitExceeded { resource, limit } => {
                write!(f, "TN5250 {resource:?} limit exceeded ({limit})")
            }
            Self::InvalidConfig { .. } => f.write_str("Invalid TN5250 configuration"),
            Self::Closed => f.write_str("TN5250 session closed"),
            Self::StaleAuth => f.write_str("Stale TN5250 authentication token"),
        }
    }
}
impl Error for WireError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Base(error) => Some(error),
            _ => None,
        }
    }
}

/// caller所有のseed/計算結果。失敗も明示seedを持ち、plaintext fallbackを要求しない。
pub enum AuthOutcome {
    Ready {
        client_seed: [u8; 8],
        substitute: Vec<u8>,
    },
    Failed {
        client_seed: [u8; 8],
    },
}
impl fmt::Debug for AuthOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ready { substitute, .. } => f
                .debug_struct("Ready")
                .field("substitute_bytes", &substitute.len())
                .finish(),
            Self::Failed { .. } => f.write_str("Failed"),
        }
    }
}
