//! 原版 `packages/base/src/errors.ts::ErrorCode/As400Error` の語彙。
//! 接続・設定・認可を異なるコードで保持し、上位層が対処先を区別できるようにする。
use std::{error::Error, fmt};

macro_rules! error_codes {
    ($($variant:ident => $wire:literal),+ $(,)?) => {
        /// 上位APIで用いる閉じたエラーコード集合。
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ErrorCode { $($variant),+ }
        impl ErrorCode {
            /// 原版との集合比較用。未知コードを既存値へ丸めない。
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// APIで使う大文字のコードを返す。
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $wire),+ }
            }
            /// 完全一致したコードだけを受理する。
            pub fn parse(value: &str) -> Option<Self> {
                match value { $($wire => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}
error_codes! {
    ConnectFailed => "CONNECT_FAILED",
    NegotiationTimeout => "NEGOTIATION_TIMEOUT",
    TlsCertInvalid => "TLS_CERT_INVALID",
    SessionClosed => "SESSION_CLOSED",
    SessionNotFound => "SESSION_NOT_FOUND",
    SessionRejected => "SESSION_REJECTED",
    SessionLimit => "SESSION_LIMIT",
    Unauthenticated => "UNAUTHENTICATED",
    Forbidden => "FORBIDDEN",
    ConfigError => "CONFIG_ERROR",
    FieldProtected => "FIELD_PROTECTED",
    FieldOverflow => "FIELD_OVERFLOW",
    FieldType => "FIELD_TYPE",
    FieldNotFound => "FIELD_NOT_FOUND",
    KeyboardLocked => "KEYBOARD_LOCKED",
    ReadOnlySession => "READ_ONLY_SESSION",
    SessionReserved => "SESSION_RESERVED",
    ProtocolError => "PROTOCOL_ERROR",
    HostServerUnsupported => "HOST_SERVER_UNSUPPORTED",
    UnsupportedType => "UNSUPPORTED_TYPE",
    SqlError => "SQL_ERROR",
    CommandFailed => "COMMAND_FAILED",
    NotFound => "NOT_FOUND",
    AccessDenied => "ACCESS_DENIED",
    AlreadyExists => "ALREADY_EXISTS",
    ResourceBusy => "RESOURCE_BUSY",
    NotEmpty => "NOT_EMPTY",
}

/// messageと原因を分離して保持する。原因をDisplayへ自動的に混ぜない。
#[derive(Debug)]
pub struct As400Error {
    code: ErrorCode,
    message: String,
    cause: Option<Box<dyn Error + Send + Sync>>,
}
impl As400Error {
    /// 原因のないエラーを作る。
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            cause: None,
        }
    }
    /// 元の失敗を標準Errorのsourceで参照できるよう保持する。
    pub fn with_cause(mut self, cause: impl Error + Send + Sync + 'static) -> Self {
        self.cause = Some(Box::new(cause));
        self
    }
    /// 対処先の判別に使うコードを返す。
    pub const fn code(&self) -> ErrorCode {
        self.code
    }
    /// 原因の情報を混ぜていない案内を返す。
    pub fn message(&self) -> &str {
        &self.message
    }
}
impl fmt::Display for As400Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl Error for As400Error {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.cause
            .as_ref()
            .map(|cause| cause.as_ref() as &(dyn Error + 'static))
    }
}

// 参照: 原版errors.ts::describeSocketError。未知のcodeへ推測の説明を足さない。
const SOCKET_HINTS: &[(&str, &str)] = &[
    (
        "EHOSTUNREACH",
        "接続先へ到達できません。ホストが停止しているか、経路が遮断されています",
    ),
    (
        "ENETUNREACH",
        "接続先へ到達できません。ホストが停止しているか、経路が遮断されています",
    ),
    (
        "ETIMEDOUT",
        "応答がありません。ホスト名・ポート番号と、ファイアウォールの許可を確認してください",
    ),
    (
        "ECONNREFUSED",
        "接続を拒否されました。そのポートでサーバーが動いていない可能性があります",
    ),
    (
        "ENOTFOUND",
        "ホスト名を解決できません。名前の綴りと DNS の設定を確認してください",
    ),
    (
        "EAI_AGAIN",
        "ホスト名を解決できません。名前の綴りと DNS の設定を確認してください",
    ),
    (
        "ECONNRESET",
        "接続が切断されました。TLS の要否（平文ポートに TLS で繋いでいないか）を確認してください",
    ),
    ("EPIPE", "接続が閉じられました"),
];

/// 完全一致したsocket codeにだけ、原因と確認先の説明を返す。
pub fn describe_socket_error(code: Option<&str>) -> Option<&'static str> {
    let code = code?;
    SOCKET_HINTS
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, hint)| *hint)
}

/// 生UTF16 codeを同じ表で照合する。未知の孤立unitも別codeへ修復しない。
pub fn describe_socket_error_utf16(code: Option<&[u16]>) -> Option<&'static str> {
    let code = code?;
    SOCKET_HINTS
        .iter()
        .find(|(known, _)| known.encode_utf16().eq(code.iter().copied()))
        .map(|(_, hint)| *hint)
}

/// 既知の説明を元messageへ付ける。空messageや既存の説明も原版どおり保持する。
pub fn with_socket_hint(message: &str, code: Option<&str>) -> String {
    match describe_socket_error(code) {
        Some(hint) => format!("{message} — {hint}"),
        None => message.to_owned(),
    }
}

/// 孤立surrogateを含む元messageを完全に保持して説明を付ける。
pub fn with_socket_hint_utf16(message: &[u16], code: Option<&[u16]>) -> Vec<u16> {
    let mut result = message.to_vec();
    if let Some(hint) = describe_socket_error_utf16(code) {
        result.extend(" — ".encode_utf16());
        result.extend(hint.encode_utf16());
    }
    result
}
