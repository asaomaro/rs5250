//! Build display and Telnet options from a single terminal declaration.
use std::time::Duration;

use super::auth::{Authentication, Challenge};
use crate::{
    Utf16, WireLimits,
    datastream::{
        DisplayConfig,
        limits::DisplayLimits,
        query_reply::{DisplayCapabilities, DisplayProfile},
    },
    telnet::{device_name::DeviceNameEnv, options::TelnetOptions},
    terminal_type::terminal_type_for,
};

/// Remaining records held while the display awaits a local acknowledgement or SysReq input.
#[derive(Debug, Clone, Copy)]
pub struct HoldLimits {
    pub records: u8,
    pub bytes: usize,
}
impl Default for HoldLimits {
    fn default() -> Self {
        Self {
            records: 16,
            bytes: 256 * 1024,
        }
    }
}

/// Explicit display settings usable by UI, CLI and native verification callers.
pub struct DisplayOptions {
    pub display: DisplayConfig,
    pub unicode: bool,
    pub profile: DisplayProfile,
    pub device_name: Option<Utf16>,
    /// Optional host printer device advertised during this display's NEW-ENVIRON exchange.
    pub associated_printer: Option<Utf16>,
    pub device_environment: DeviceNameEnv,
    pub keyboard: Option<Utf16>,
    pub code_page: Option<u32>,
    pub character_set: Option<u32>,
    pub wire_limits: WireLimits,
    pub display_limits: DisplayLimits,
    pub hold_limits: HoldLimits,
    /// Native host window double-click interval. Zero or an unavailable value uses 500 ms.
    pub pointer_click_interval: Duration,
    pub authentication: Option<Authentication>,
}
impl DisplayOptions {
    /// Start with standard display, manual sign-on and existing per-owner limits.
    pub fn new(display: DisplayConfig) -> Self {
        Self {
            display,
            unicode: true,
            profile: DisplayProfile::Standard,
            device_name: None,
            associated_printer: None,
            device_environment: DeviceNameEnv::default(),
            keyboard: None,
            code_page: None,
            character_set: None,
            wire_limits: WireLimits::default(),
            display_limits: DisplayLimits::default(),
            hold_limits: HoldLimits::default(),
            pointer_click_interval: Duration::ZERO,
            authentication: None,
        }
    }

    pub(super) fn prepare(
        self,
    ) -> (
        DisplayCapabilities,
        WireLimits,
        DisplayLimits,
        TelnetOptions,
        Option<Challenge>,
    ) {
        let capabilities = DisplayCapabilities {
            ccsid: self.display.ccsid,
            alternate: self.display.alternate,
            unicode: self.unicode,
            profile: self.profile,
        };
        let terminal = terminal_type_for(self.display.ccsid, self.display.alternate);
        let mut wire = TelnetOptions::new(terminal.encode_utf16().collect());
        wire.device_name = self.device_name;
        wire.associated_printer = self.associated_printer;
        wire.device_env = self.device_environment;
        wire.kbd_type = self.keyboard;
        wire.code_page = self.code_page;
        wire.char_set = self.character_set;
        let auth = self.authentication.map(|provider| {
            let (mode, challenge) = provider.into_wire();
            wire.auth = mode;
            challenge
        });
        (
            capabilities,
            self.wire_limits,
            self.display_limits,
            wire,
            auth,
        )
    }
}
