//! 参照: 原版tcp-keepalive.ts::tcpKeepAliveArgs。
//! 入力を検証するpure層。実socketへの適用と時間単位の変換はtransportが担う。
use std::{error::Error, fmt};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TcpKeepAliveOptions {
    pub initial_delay_ms: Option<f64>,
    pub interval_ms: Option<f64>,
    pub count: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TcpKeepAliveArgs {
    enabled: bool,
    initial_delay_ms: u32,
    interval_ms: u32,
    count: u8,
}

pub const TCP_KEEPALIVE_DEFAULTS: TcpKeepAliveArgs = TcpKeepAliveArgs {
    enabled: true,
    initial_delay_ms: 60000,
    interval_ms: 1000,
    count: 10,
};

impl TcpKeepAliveArgs {
    /// 原版の有効化引数を返す。
    pub const fn enabled(self) -> bool {
        self.enabled
    }
    /// 検証済みの最初の確認までの時間をmsで返す。
    pub const fn initial_delay_ms(self) -> u32 {
        self.initial_delay_ms
    }
    /// 検証済みの再確認間隔をmsで返す。
    pub const fn interval_ms(self) -> u32 {
        self.interval_ms
    }
    /// 応答なしを許容する確認回数を返す。
    pub const fn count(self) -> u8 {
        self.count
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepAliveError {
    Time,
    Count,
}

impl fmt::Display for KeepAliveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Time => "TCP キープアライブの時間は 1000〜32767000 ms の秒単位で指定してください",
            Self::Count => "TCP キープアライブの回数は 1〜127 で指定してください",
        })
    }
}
impl Error for KeepAliveError {}

/// 非finite/小数/秒未満を丸めずに拒否し、時間を回数より先に検証する。
pub fn tcp_keep_alive_args(
    options: TcpKeepAliveOptions,
) -> Result<TcpKeepAliveArgs, KeepAliveError> {
    let initial = options
        .initial_delay_ms
        .unwrap_or(f64::from(TCP_KEEPALIVE_DEFAULTS.initial_delay_ms));
    let interval = options
        .interval_ms
        .unwrap_or(f64::from(TCP_KEEPALIVE_DEFAULTS.interval_ms));
    let count = options
        .count
        .unwrap_or(f64::from(TCP_KEEPALIVE_DEFAULTS.count));
    for value in [initial, interval] {
        if !value.is_finite()
            || value.fract() != 0.0
            || !(1000.0..=32_767_000.0).contains(&value)
            || value % 1000.0 != 0.0
        {
            return Err(KeepAliveError::Time);
        }
    }
    if !count.is_finite() || count.fract() != 0.0 || !(1.0..=127.0).contains(&count) {
        return Err(KeepAliveError::Count);
    }
    // ここまでの有限/整数/範囲検証により、castで意味を切り捨てない。
    Ok(TcpKeepAliveArgs {
        enabled: true,
        initial_delay_ms: initial as u32,
        interval_ms: interval as u32,
        count: count as u8,
    })
}
