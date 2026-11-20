use std::fmt;

use ts5250_base::{
    device_env::{DeviceEnv, device_env_for},
    identifier::is_valid_identifier,
    telnet_environment::{self, EnvironmentError},
};

const DEFAULT_TYPES: [&str; 4] = ["xterm-256color", "xterm", "vt220", "vt100"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidOptions {
    TerminalTypes,
    Ccsid,
    DeviceName,
}

impl fmt::Display for InvalidOptions {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "invalid VT Telnet configuration: {self:?}")
    }
}

impl std::error::Error for InvalidOptions {}

pub(super) struct IbmI {
    pub(super) environment: DeviceEnv,
    pub(super) device: Option<String>,
}

pub struct Options {
    pub(super) types: Vec<String>,
    pub(super) ibm_i: Option<IbmI>,
    pub(super) binary: bool,
}

impl fmt::Debug for Options {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("Options")
            .field("types", &self.types.len())
            .field("ibm_i_profile", &self.ibm_i.is_some())
            .field("binary", &self.binary)
            .finish()
    }
}

impl Options {
    pub fn generic() -> Self {
        Self {
            types: DEFAULT_TYPES.into_iter().map(str::to_owned).collect(),
            ibm_i: None,
            binary: true,
        }
    }

    pub fn ibm_i(ccsid: u32, name: Option<&str>) -> Result<Self, InvalidOptions> {
        if let Some(name) = name
            && (name.trim() != name
                || !name.is_ascii()
                || name.bytes().any(|byte| byte.is_ascii_lowercase())
                || !is_valid_identifier(name))
        {
            return Err(InvalidOptions::DeviceName);
        }
        let environment = device_env_for(ccsid, None).ok_or(InvalidOptions::Ccsid)?;
        Ok(Self {
            types: vec!["VT220".to_owned()],
            ibm_i: Some(IbmI {
                environment,
                device: name.map(str::to_owned),
            }),
            binary: true,
        })
    }

    pub fn with_terminal_types(mut self, names: &[&str]) -> Result<Self, InvalidOptions> {
        if !(1..=8).contains(&names.len()) {
            return Err(InvalidOptions::TerminalTypes);
        }
        for (index, name) in names.iter().enumerate() {
            if !(1..=40).contains(&name.len())
                || !name.bytes().all(|byte| byte.is_ascii_graphic())
                || names[..index]
                    .iter()
                    .any(|prior| prior.eq_ignore_ascii_case(name))
            {
                return Err(InvalidOptions::TerminalTypes);
            }
        }
        self.types = names.iter().map(|name| (*name).to_owned()).collect();
        Ok(self)
    }

    pub fn with_binary(mut self, enabled: bool) -> Self {
        self.binary = enabled;
        self
    }

    pub const fn is_ibm_i(&self) -> bool {
        self.ibm_i.is_some()
    }
}

impl Default for Options {
    fn default() -> Self {
        Self::generic()
    }
}

/// Only the declared device attributes are available to NEW-ENVIRON (F2).
pub(super) fn environment_reply(
    profile: Option<&IbmI>,
    request: &[u8],
) -> Result<zeroize::Zeroizing<Vec<u8>>, EnvironmentError> {
    let environment = profile.map(|profile| profile.environment);
    let page = environment.map(|environment| environment.code_page.to_string());
    let charset = environment.map(|environment| environment.char_set.to_string());
    let variables: [(&[u8], Option<&str>); 4] = [
        (
            b"DEVNAME",
            profile.and_then(|profile| profile.device.as_deref()),
        ),
        (
            b"KBDTYPE",
            environment.map(|environment| environment.kbd_type),
        ),
        (b"CODEPAGE", page.as_deref()),
        (b"CHARSET", charset.as_deref()),
    ];
    telnet_environment::reply(request, &variables)
}
