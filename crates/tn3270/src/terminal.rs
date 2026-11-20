//! The configured host profile owns device naming and the environment (D1).
use crate::geometry::Model;
use std::fmt;
use ts5250_base::device_env::{DeviceEnv, device_env_for};
use ts5250_ebcdic::codec_for_ccsid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Family {
    Ibm3278,
    Ibm3279,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostProfile {
    Generic,
    IbmI,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalError {
    UnsupportedCcsid,
    MissingIbmIEnvironment,
    InvalidResourceName,
}

impl fmt::Display for TerminalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for TerminalError {}

pub struct TerminalOptions {
    model: Model,
    family: Family,
    extended_stream: bool,
    allow_tn3270e: bool,
    ccsid: u32,
    profile: HostProfile,
    environment: Option<DeviceEnv>,
    name: Option<String>,
}

impl fmt::Debug for TerminalOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TerminalOptions")
            .field("model", &self.model)
            .field("family", &self.family)
            .field("extended_stream", &self.extended_stream)
            .field("ccsid", &self.ccsid)
            .field("profile", &self.profile)
            .field("named_resource", &self.name.is_some())
            .finish()
    }
}

impl TerminalOptions {
    pub fn new(model: Model, ccsid: u32, profile: HostProfile) -> Result<Self, TerminalError> {
        codec_for_ccsid(ccsid).map_err(|_| TerminalError::UnsupportedCcsid)?;
        let environment = match profile {
            HostProfile::Generic => None,
            HostProfile::IbmI => {
                Some(device_env_for(ccsid, None).ok_or(TerminalError::MissingIbmIEnvironment)?)
            }
        };
        Ok(Self {
            model,
            family: Family::Ibm3278,
            extended_stream: true,
            allow_tn3270e: true,
            ccsid,
            profile,
            environment,
            name: None,
        })
    }

    pub fn with_family(mut self, family: Family) -> Self {
        self.family = family;
        self
    }

    pub fn with_extended_stream(mut self, enabled: bool) -> Self {
        self.extended_stream = enabled;
        self
    }

    pub fn with_tn3270e(mut self, enabled: bool) -> Self {
        self.allow_tn3270e = enabled;
        self
    }

    /// Generic names are resource names. IBM i virtual devices use the distinct DEVNAME option.
    pub fn with_name(mut self, name: &str) -> Result<Self, TerminalError> {
        let valid = match self.profile {
            HostProfile::Generic => valid_resource(name.as_bytes()),
            HostProfile::IbmI => {
                (1..=10).contains(&name.len())
                    && name.bytes().all(|byte| {
                        byte.is_ascii_uppercase()
                            || byte.is_ascii_digit()
                            || b"#$@_".contains(&byte)
                    })
            }
        };
        if !valid {
            return Err(TerminalError::InvalidResourceName);
        }
        self.name = Some(name.into());
        Ok(self)
    }

    pub const fn model(&self) -> Model {
        self.model
    }
    pub const fn ccsid(&self) -> u32 {
        self.ccsid
    }
    pub const fn profile(&self) -> HostProfile {
        self.profile
    }
    pub const fn has_extended_stream(&self) -> bool {
        self.extended_stream
    }

    pub(crate) fn permits_tn3270e(&self) -> bool {
        // A named IBM i device must be selected through DEVNAME rather than changing its meaning to CONNECT.
        self.allow_tn3270e && self.device_name().is_none()
    }

    pub(crate) fn resource_name(&self) -> Option<&str> {
        match self.profile {
            HostProfile::Generic => self.name.as_deref(),
            HostProfile::IbmI => None,
        }
    }

    pub(crate) fn device_name(&self) -> Option<&str> {
        match self.profile {
            HostProfile::IbmI => self.name.as_deref(),
            HostProfile::Generic => None,
        }
    }

    pub(crate) const fn environment(&self) -> Option<DeviceEnv> {
        self.environment
    }

    pub(crate) fn terminal_type(&self, tn3270e: bool) -> String {
        let family = if tn3270e || self.family == Family::Ibm3278 {
            3278
        } else {
            3279
        };
        let model = match self.model {
            Model::Two => 2,
            Model::Three => 3,
            Model::Four => 4,
            Model::Five => 5,
        };
        let suffix = if self.extended_stream { "-E" } else { "" };
        format!("IBM-{family}-{model}{suffix}")
    }
}

/// RFC 2355 §7.1.1 bounds names at eight ASCII bytes. Exclude controls and the basic @ separator.
pub(crate) fn valid_resource(name: &[u8]) -> bool {
    (1..=8).contains(&name.len())
        && name
            .iter()
            .all(|&byte| byte.is_ascii_graphic() && byte != b'@')
}
