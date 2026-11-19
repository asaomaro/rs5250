//! 参照: 原版packages/tn5250/src/telnet/telnet.ts::TelnetOptions/handleSubnegotiation。
//! ACS NVT5250::getHostDeviceOptionsのUSER正規化は20261114-native-tn5250-wire D22に従う。
//! 設定の入力量と実保持量を分け、認証秘密を必要な経路だけへ残す。
//! 20261115-native-fresh-install D2: 認証はNone/Substituteのみ。device領域を二重課金しない。
use super::device_name::{DeviceNameEnv, DeviceNameGenerator};
use crate::limits::Budget;
use crate::text::{java_trim, trim_end_ascii_spaces, uppercase, uppercase_length};
use crate::{Resource, UserVar, Utf16, WireError, WireLimits};
use std::fmt;

/// 認証は外部でsubstituteを計算する明示経路だけを受理する。
#[derive(Default)]
pub enum AuthMode {
    #[default]
    None,
    Substitute {
        user: Utf16,
        password: Utf16,
    },
    /// The application supplies a validated proof; the wire engine never receives its password.
    Provider {
        user: Utf16,
    },
}
impl fmt::Debug for AuthMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Substitute { .. } => f.write_str("Substitute { .. }"),
            Self::Provider { .. } => f.write_str("Provider { .. }"),
        }
    }
}
/// 入力はすべて明示値。環境変数・OS情報・ファイルを読み込まない。
pub struct TelnetOptions {
    pub terminal_type: Utf16,
    pub device_name: Option<Utf16>,
    pub device_env: DeviceNameEnv,
    pub kbd_type: Option<Utf16>,
    pub code_page: Option<u32>,
    pub char_set: Option<u32>,
    pub user_vars: Vec<UserVar>,
    pub send_conf_rec: bool,
    pub associated_printer: Option<Utf16>,
    pub auth: AuthMode,
}
impl TelnetOptions {
    /// 端末型番だけを受け、認証None/CONF有効の既定を作る。
    pub fn new(terminal_type: Utf16) -> Self {
        Self {
            terminal_type,
            device_name: None,
            device_env: DeviceNameEnv::default(),
            kbd_type: None,
            code_page: None,
            char_set: None,
            user_vars: vec![],
            send_conf_rec: true,
            associated_printer: None,
            auth: AuthMode::None,
        }
    }
}
impl fmt::Debug for TelnetOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelnetOptions")
            .field("terminal_units", &self.terminal_type.len())
            .field("user_variables", &self.user_vars.len())
            .field("auth", &self.auth)
            .finish()
    }
}
/// 有効性判定後の経路だけを公開し、秘密の値をgetter/Debugへ混ぜない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreparedAuthKind {
    None,
    Substitute,
}
pub(crate) enum PreparedAuth {
    None,
    Substitute { user: Utf16 },
}
impl PreparedAuth {
    pub(crate) fn user(&self) -> Option<&[u16]> {
        match self {
            Self::None => None,
            Self::Substitute { user } => Some(user),
        }
    }
    fn kind(&self) -> PreparedAuthKind {
        match self {
            Self::None => PreparedAuthKind::None,
            Self::Substitute { .. } => PreparedAuthKind::Substitute,
        }
    }
}
struct AuthShape<'a> {
    kind: PreparedAuthKind,
    user: &'a [u16],
    user_len: usize,
}
impl<'a> AuthShape<'a> {
    fn new(auth: &'a AuthMode, limits: &WireLimits) -> Result<Self, WireError> {
        let (user, strict) = match auth {
            AuthMode::None => return Ok(Self::disabled()),
            AuthMode::Substitute { user, password } => {
                if trim_end_ascii_spaces(password).is_empty() || java_trim(password).len() > 128 {
                    return Ok(Self::disabled());
                }
                (user.as_slice(), false)
            }
            AuthMode::Provider { user } => (user.as_slice(), true),
        };
        let user = java_trim(user);
        if user.is_empty() {
            return Self::invalid_user(strict);
        }
        // 有効性の10unit判定を先に完了し、不適格値のuppercaseを確保しない。
        // 元の全入力は既にconfigured総量で検査済み。ここは長さだけを数える。
        let count_limits = WireLimits {
            max_config_text_units: usize::MAX,
            ..*limits
        };
        let user_len = uppercase_length(user, &count_limits, false)?;
        if user_len > 10 {
            return Self::invalid_user(strict);
        }
        Ok(Self {
            kind: PreparedAuthKind::Substitute,
            user,
            user_len,
        })
    }
    fn disabled() -> Self {
        Self {
            kind: PreparedAuthKind::None,
            user: &[],
            user_len: 0,
        }
    }
    fn invalid_user(strict: bool) -> Result<Self, WireError> {
        if strict {
            Err(WireError::InvalidConfig {
                field: "authentication user",
            })
        } else {
            Ok(Self::disabled())
        }
    }
    fn prepare(self, limits: &WireLimits) -> Result<PreparedAuth, WireError> {
        match self.kind {
            PreparedAuthKind::None => Ok(PreparedAuth::None),
            PreparedAuthKind::Substitute => Ok(PreparedAuth::Substitute {
                user: uppercase(self.user, limits, false)?,
            }),
        }
    }
}
/// 正規化済みの設定。Substituteはpasswordを保持せず、deviceは単一ownerへmoveする。
pub struct PreparedOptions {
    pub(crate) terminal_type: Utf16,
    pub(crate) device: Option<DeviceNameGenerator>,
    pub(crate) kbd_type: Option<Utf16>,
    pub(crate) code_page: Option<u32>,
    pub(crate) char_set: Option<u32>,
    pub(crate) user_vars: Vec<UserVar>,
    pub(crate) send_conf_rec: bool,
    pub(crate) associated_printer: Option<Utf16>,
    pub(crate) auth: PreparedAuth,
    pub(crate) limits: WireLimits,
    retained_without_device: usize,
}
impl PreparedOptions {
    /// 全入力を借用集計し、正規化後の総量を検査してから動的値を作る。
    pub fn new(mut options: TelnetOptions, limits: WireLimits) -> Result<Self, WireError> {
        let mut input = Budget::new(limits);
        input.charge_user_variables(&options.user_vars)?;
        for value in [
            Some(&options.terminal_type),
            options.device_name.as_ref(),
            options.kbd_type.as_ref(),
            options.associated_printer.as_ref(),
            options.device_env.session.as_ref(),
            options.device_env.computer.as_ref(),
            options.device_env.user.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            input.charge(Resource::ConfigTextUnits, value.len())?;
        }
        match &options.auth {
            AuthMode::None => {}
            AuthMode::Provider { user } => input.charge(Resource::ConfigTextUnits, user.len())?,
            AuthMode::Substitute { user, password } => input.charge_all(&[
                (Resource::ConfigTextUnits, user.len()),
                (Resource::ConfigTextUnits, password.len()),
            ])?,
        }
        let auth = AuthShape::new(&options.auth, &limits)?;
        let associated = options
            .associated_printer
            .as_ref()
            .is_some_and(|v| !java_trim(v).is_empty());
        let mut retained = Budget::new(limits);
        retained.charge_user_variables(&options.user_vars)?;
        for length in [
            options.terminal_type.len(),
            options.kbd_type.as_ref().map_or(0, Vec::len),
            if associated {
                options.associated_printer.as_ref().map_or(0, Vec::len)
            } else {
                0
            },
            auth.user_len,
        ] {
            retained.charge(Resource::ConfigTextUnits, length)?;
        }
        let retained_without_device = retained.used(Resource::ConfigTextUnits);
        let device = if let Some(pattern) = options.device_name.take() {
            Some(DeviceNameGenerator::with_reserved_units(
                pattern,
                options.device_env,
                limits,
                retained_without_device,
            )?)
        } else {
            None
        };
        let auth = auth.prepare(&limits)?;
        Ok(Self {
            terminal_type: options.terminal_type,
            device,
            kbd_type: options.kbd_type,
            code_page: options.code_page,
            char_set: options.char_set,
            user_vars: options.user_vars,
            send_conf_rec: options.send_conf_rec,
            associated_printer: if associated {
                options.associated_printer
            } else {
                None
            },
            auth,
            limits,
            retained_without_device,
        })
    }
    /// TERMINAL-TYPEの回答用。符号化はこのowned snapshotを借用する。
    pub fn terminal_type(&self) -> &[u16] {
        &self.terminal_type
    }
    /// 外部cryptoへ要求するかを決める公開分類。資格情報の値は返さない。
    pub fn auth_kind(&self) -> PreparedAuthKind {
        self.auth.kind()
    }
    /// 現在の装置名だけを借用し、問い合わせで先に採番しない。
    pub fn device_name(&self) -> Option<&[u16]> {
        self.device.as_ref().and_then(DeviceNameGenerator::current)
    }
    /// 特殊装置名の採番可否を問い合わせる。固定名は再試行候補を生成しない。
    pub fn can_retry_device_name(&self) -> bool {
        self.device
            .as_ref()
            .is_some_and(DeviceNameGenerator::can_retry)
    }
    /// deviceのreservedに含まれる通常設定を再加算せず、実保持総量を返す。
    pub fn retained_text_units(&self) -> usize {
        self.device.as_ref().map_or(
            self.retained_without_device,
            DeviceNameGenerator::retained_text_units,
        )
    }
}
impl fmt::Debug for PreparedOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedOptions")
            .field("auth", &self.auth_kind())
            .field("user_variables", &self.user_vars.len())
            .field("retained_text_units", &self.retained_text_units())
            .finish()
    }
}
