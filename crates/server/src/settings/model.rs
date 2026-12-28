use super::{SavedAssociation, SavedPrinterOptions, SettingsError};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::BTreeMap, net::Ipv6Addr, num::NonZeroU16};
use ts5250_tn3270::{
    geometry::Model,
    terminal::{HostProfile, TerminalOptions},
};
use ts5250_vt::{codec::Encoding, geometry::Size, session::Config, telnet::Options};

/// IDs are opaque keys within a scope and are never used as file paths.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Identifier(String);

impl Identifier {
    /// Preserve the spelling so persistence and permission checks compare the same identity.
    pub fn new(value: &str) -> Result<Self, SettingsError> {
        if !(1..=64).contains(&value.len())
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(SettingsError::InvalidIdentifier);
        }
        Ok(Self(value.to_owned()))
    }

    /// Borrow the approved identifier for an authorized consumer.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Identifier {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(&value).map_err(serde::de::Error::custom)
    }
}

/// Labels can be Unicode and have a bounded UTF-8 representation.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Label(String);

impl Label {
    /// Refuse control characters before a label can be persisted or rendered.
    pub fn new(value: &str) -> Result<Self, SettingsError> {
        if !(1..=128).contains(&value.len()) || value.chars().any(char::is_control) {
            return Err(SettingsError::InvalidLabel);
        }
        Ok(Self(value.to_owned()))
    }

    /// Borrow the label for authorized display.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Label {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(&value).map_err(serde::de::Error::custom)
    }
}

/// Stored transport selection is explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    Plaintext,
    Tls,
}

/// Server names and ports are separate values in every settings scope.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    #[serde(deserialize_with = "deserialize_host")]
    host: String,
    pub port: NonZeroU16,
    pub security: Security,
}

impl Endpoint {
    /// Admit host text only; the connection owner applies its protocol's resolver rules.
    pub fn new(host: &str, port: u16, security: Security) -> Result<Self, SettingsError> {
        validate_host(host)?;
        Ok(Self {
            host: host.to_owned(),
            port: NonZeroU16::new(port).ok_or(SettingsError::InvalidPort)?,
            security,
        })
    }

    /// Borrow the host for an authorized connection or projection.
    pub fn host(&self) -> &str {
        &self.host
    }
}

fn validate_host(host: &str) -> Result<(), SettingsError> {
    if !(1..=253).contains(&host.len())
        || host.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        || host.contains(['/', '\\', '@', '?', '#', '[', ']'])
        || (host.contains(':') && host.parse::<Ipv6Addr>().is_err())
    {
        return Err(SettingsError::InvalidHost);
    }
    Ok(())
}

fn deserialize_host<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let host = String::deserialize(deserializer)?;
    validate_host(&host).map_err(serde::de::Error::custom)?;
    Ok(host)
}

/// TN5250 expands the pattern. Other display types validate a literal name.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct DevicePattern(String);

impl DevicePattern {
    /// Keep the pattern unchanged; its expanded length is checked by the protocol owner.
    pub fn new(value: &str) -> Result<Self, SettingsError> {
        if !(1..=128).contains(&value.len()) || value.chars().any(char::is_control) {
            return Err(SettingsError::InvalidDevicePattern);
        }
        Ok(Self(value.to_owned()))
    }

    /// Borrow the original pattern for the session's protocol owner.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for DevicePattern {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(&value).map_err(serde::de::Error::custom)
    }
}

/// System color accepts either a palette index (1..=8) or a named/CSS color string.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SystemColor {
    Index(u8),
    Name(String),
}

/// Timeout or hold settings accept either numeric minutes or a keyword label such as `"never"`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TimeoutOption {
    Minutes(u32),
    Label(String),
}

/// A configured system provides a connection endpoint to sessions in its own scope.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct System {
    pub id: Identifier,
    pub label: Label,
    #[serde(deserialize_with = "super::deserialize_object")]
    pub endpoint: Endpoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ccsid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spool_ccsid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub katakana_variant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ifs_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sql_initial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<SystemColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signon_user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_signon: Option<bool>,
}

/// Display, printer, and watch sessions have different consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    Display,
    Tn3270,
    Vt,
    Printer,
    #[serde(alias = "dtaqwatch")]
    DtaqWatch,
    #[serde(alias = "msgwatch")]
    MsgWatch,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayHost {
    #[default]
    Generic,
    IbmI,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VtEncoding {
    #[default]
    Utf8,
    ShiftJis,
    EucJp,
}

/// Each options document belongs to exactly one display type.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "protocol", rename_all = "snake_case", deny_unknown_fields)]
pub enum SavedDisplayOptions {
    Tn5250 {
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "super::accounts::deserialize_optional_object"
        )]
        associated_printer: Option<SavedAssociation>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        enhanced: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screen_size: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        katakana_variant: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device_name_retry: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        associated_printer_timeout: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        close_associated_printer_with_last_session: Option<bool>,
    },
    Tn3270 {
        #[serde(default = "default_model")]
        model: u8,
        #[serde(default)]
        host_profile: DisplayHost,
    },
    Vt {
        #[serde(default = "default_rows")]
        rows: u16,
        #[serde(default = "default_columns")]
        columns: u16,
        #[serde(default)]
        encoding: VtEncoding,
        #[serde(default)]
        host_profile: DisplayHost,
    },
}

const fn default_model() -> u8 {
    2
}

const fn default_rows() -> u16 {
    Size::STANDARD.rows()
}

const fn default_columns() -> u16 {
    Size::STANDARD.columns()
}

pub(crate) enum DisplaySpec {
    Tn5250 {
        ccsid: u32,
        device_name: Option<Vec<u16>>,
        associated_printer: Option<SavedAssociation>,
        enhanced: bool,
        screen_size: Option<String>,
        katakana_variant: Option<String>,
    },
    Tn3270(TerminalOptions),
    Vt(Config),
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Saved webhook delivery settings for watch sessions; plaintext secrets are rejected.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedWebhook {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_sec: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_attempts: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_secret: bool,
}

/// Session inputs contain only settings that can be used in either scope.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: Identifier,
    pub label: Label,
    pub system: Identifier,
    pub kind: SessionKind,
    pub ccsid: Option<NonZeroU16>,
    pub device: Option<DevicePattern>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::accounts::deserialize_optional_object"
    )]
    pub display_options: Option<SavedDisplayOptions>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::accounts::deserialize_optional_object"
    )]
    pub printer_options: Option<SavedPrinterOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_alive_options: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_timeout: Option<TimeoutOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_hold: Option<TimeoutOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rescue_action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_start: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name_retry: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pc_command: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub associated_printer_timeout: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_associated_printer_with_last_session: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dtaq_watch: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg_watch: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook: Option<SavedWebhook>,
}

impl Session {
    pub(crate) fn display_spec(&self, system: &System) -> Result<Option<DisplaySpec>, SettingsError> {
        use SavedDisplayOptions::{Tn3270, Vt};

        let ccsid = self
            .ccsid
            .map(|ccsid| u32::from(ccsid.get()))
            .or(system.ccsid)
            .unwrap_or(37);
        let name = self.device.as_ref().map(DevicePattern::as_str);
        let spec = match (self.kind, self.display_options.clone()) {
            (SessionKind::Printer | SessionKind::DtaqWatch | SessionKind::MsgWatch, None) => {
                return Ok(None);
            }
            (SessionKind::Display, configured) => {
                // Only inherit the system katakana variant when the session inherits the system CCSID.
                let inherited_katakana = self
                    .ccsid
                    .is_none()
                    .then(|| system.katakana_variant.clone())
                    .flatten();
                let (associated_printer, enhanced, screen_size, katakana_variant) = match configured
                {
                    None => (None, false, None, inherited_katakana),
                    Some(SavedDisplayOptions::Tn5250 {
                        associated_printer,
                        enhanced,
                        screen_size,
                        katakana_variant,
                        ..
                    }) => (
                        associated_printer,
                        enhanced,
                        screen_size,
                        katakana_variant.or(inherited_katakana),
                    ),
                    _ => return Err(SettingsError::InvalidDisplayOptions),
                };
                DisplaySpec::Tn5250 {
                    ccsid,
                    device_name: name.map(|pattern| pattern.encode_utf16().collect()),
                    associated_printer,
                    enhanced,
                    screen_size,
                    katakana_variant,
                }
            }
            (SessionKind::Tn3270, configured) => {
                let (model, host) = match configured {
                    None => (default_model(), DisplayHost::Generic),
                    Some(Tn3270 {
                        model,
                        host_profile,
                    }) => (model, host_profile),
                    _ => return Err(SettingsError::InvalidDisplayOptions),
                };
                let model = match model {
                    2 => Model::Two,
                    3 => Model::Three,
                    4 => Model::Four,
                    5 => Model::Five,
                    _ => return Err(SettingsError::InvalidDisplayOptions),
                };
                let profile = match host {
                    DisplayHost::Generic => HostProfile::Generic,
                    DisplayHost::IbmI => HostProfile::IbmI,
                };
                let mut options = TerminalOptions::new(model, ccsid, profile)
                    .map_err(|_| SettingsError::InvalidDisplayOptions)?;
                if let Some(name) = name {
                    options = options
                        .with_name(name)
                        .map_err(|_| SettingsError::InvalidDisplayOptions)?;
                }
                DisplaySpec::Tn3270(options)
            }
            (SessionKind::Vt, configured) => {
                let (size, encoding, host) = match configured {
                    None => (Size::STANDARD, VtEncoding::Utf8, DisplayHost::Generic),
                    Some(Vt {
                        rows,
                        columns,
                        encoding,
                        host_profile,
                    }) => (
                        Size::new(rows, columns)
                            .map_err(|_| SettingsError::InvalidDisplayOptions)?,
                        encoding,
                        host_profile,
                    ),
                    _ => return Err(SettingsError::InvalidDisplayOptions),
                };
                let telnet = match host {
                    DisplayHost::Generic if self.ccsid.is_none() && name.is_none() => {
                        Options::generic()
                    }
                    DisplayHost::Generic => return Err(SettingsError::InvalidDisplayOptions),
                    DisplayHost::IbmI => Options::ibm_i(ccsid, name)
                        .map_err(|_| SettingsError::InvalidDisplayOptions)?,
                };
                let encoding = match encoding {
                    VtEncoding::Utf8 => Encoding::Utf8,
                    VtEncoding::ShiftJis => Encoding::ShiftJis,
                    VtEncoding::EucJp => Encoding::EucJp,
                };
                DisplaySpec::Vt(Config {
                    size,
                    encoding,
                    telnet,
                    // Retain scrollback history for VT sessions.
                    history_rows: 1000,
                    ..Config::default()
                })
            }
            _ => return Err(SettingsError::InvalidDisplayOptions),
        };
        Ok(Some(spec))
    }
}

/// An independently validated set of systems and their sessions in one scope.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    #[serde(deserialize_with = "super::deserialize_objects")]
    pub systems: Vec<System>,
    #[serde(deserialize_with = "super::deserialize_objects")]
    pub sessions: Vec<Session>,
}

impl Configuration {
    pub(super) fn validate(&self) -> Result<(), SettingsError> {
        if self.systems.len() > 1024 || self.sessions.len() > 1024 {
            return Err(SettingsError::StorageLimit);
        }
        let mut systems = BTreeMap::new();
        for system in &self.systems {
            if systems.insert(&system.id, system).is_some() {
                return Err(SettingsError::DuplicateIdentifier);
            }
        }
        let mut sessions = BTreeMap::new();
        for session in &self.sessions {
            let Some(system) = systems.get(&session.system) else {
                return Err(SettingsError::MissingSystem);
            };
            if sessions.insert(&session.id, session).is_some() {
                return Err(SettingsError::DuplicateIdentifier);
            }
            session.display_spec(system)?;
            session.printer_spec(system)?;
        }
        for display in &self.sessions {
            let Some(SavedDisplayOptions::Tn5250 {
                associated_printer: Some(SavedAssociation::Session { session }),
                ..
            }) = &display.display_options
            else {
                continue;
            };
            let printer = sessions
                .get(session)
                .ok_or(SettingsError::InvalidAssociation)?;
            if printer.kind != SessionKind::Printer
                || !systems[&display.system]
                    .endpoint
                    .host()
                    .eq_ignore_ascii_case(systems[&printer.system].endpoint.host())
            {
                return Err(SettingsError::InvalidAssociation);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_bounded_and_cannot_denote_paths() {
        for text in ["", ".", "..", "a/b", "a:b", "ａ", "a b", &"a".repeat(65)] {
            assert!(matches!(
                Identifier::new(text),
                Err(SettingsError::InvalidIdentifier)
            ));
        }
        assert_eq!(
            Identifier::new("Session_A-2").unwrap().as_str(),
            "Session_A-2"
        );
        assert!(Identifier::new(&"a".repeat(64)).is_ok());
    }

    #[test]
    fn labels_and_device_patterns_preserve_accepted_text() {
        assert_eq!(Label::new("文字").unwrap().as_str(), "文字");
        assert!(Label::new(&"界".repeat(42)).is_ok());
        assert!(Label::new(&"界".repeat(43)).is_err());
        assert!(Label::new("row\nnext").is_err());
        assert_eq!(DevicePattern::new("TS=&S").unwrap().as_str(), "TS=&S");
        assert!(DevicePattern::new("device\0").is_err());
    }

    #[test]
    fn endpoints_validate_bounds_and_keep_transport_separate() {
        for host in [
            "",
            "has space",
            "host\0",
            "http://example",
            "user@host",
            "example.test:23",
            "[::1]",
            &"a".repeat(254),
        ] {
            assert!(matches!(
                Endpoint::new(host, 23, Security::Plaintext),
                Err(SettingsError::InvalidHost)
            ));
        }
        assert!(matches!(
            Endpoint::new("example.test", 0, Security::Tls),
            Err(SettingsError::InvalidPort)
        ));
        let endpoint = Endpoint::new("::1", 65_535, Security::Tls).unwrap();
        assert_eq!(endpoint.host(), "::1");
        assert_eq!(endpoint.port.get(), 65_535);
        assert_eq!(endpoint.security, Security::Tls);
    }

    #[test]
    fn watch_sessions_validate_with_optional_payloads_and_reject_terminal_options() {
        let config: Configuration = serde_json::from_value(serde_json::json!({
            "systems": [{
                "id": "ibmi",
                "label": "IBM i",
                "endpoint": { "host": "127.0.0.1", "port": 23, "security": "plaintext" }
            }],
            "sessions": [
                {
                    "id": "dq1",
                    "label": "DTAQ Watch",
                    "system": "ibmi",
                    "kind": "dtaqwatch",
                    "ccsid": null,
                    "device": null,
                    "dtaq_watch": { "library": "QGPL", "name": "MYDQ" },
                    "webhook": { "url": "https://example.test/hook" }
                },
                {
                    "id": "mw1",
                    "label": "MSG Watch",
                    "system": "ibmi",
                    "kind": "msgwatch",
                    "ccsid": null,
                    "device": null,
                    "msg_watch": { "queue": "QSYSOPR" }
                }
            ]
        }))
        .unwrap();
        assert_eq!(config.sessions[0].kind, SessionKind::DtaqWatch);
        assert_eq!(config.sessions[1].kind, SessionKind::MsgWatch);
        assert_eq!(
            serde_json::to_value(SessionKind::DtaqWatch).unwrap(),
            serde_json::json!("dtaq_watch")
        );
        assert_eq!(
            serde_json::to_value(SessionKind::MsgWatch).unwrap(),
            serde_json::json!("msg_watch")
        );
        assert!(config.validate().is_ok());

        let with_display_opts: Configuration = serde_json::from_value(serde_json::json!({
            "systems": [{
                "id": "ibmi",
                "label": "IBM i",
                "endpoint": { "host": "127.0.0.1", "port": 23, "security": "plaintext" }
            }],
            "sessions": [{
                "id": "dq_bad",
                "label": "Bad Watch",
                "system": "ibmi",
                "kind": "dtaq_watch",
                "ccsid": null,
                "device": null,
                "display_options": { "protocol": "tn5250" }
            }]
        }))
        .unwrap();
        assert!(matches!(
            with_display_opts.validate(),
            Err(SettingsError::InvalidDisplayOptions)
        ));

        let with_printer_opts: Configuration = serde_json::from_value(serde_json::json!({
            "systems": [{
                "id": "ibmi",
                "label": "IBM i",
                "endpoint": { "host": "127.0.0.1", "port": 23, "security": "plaintext" }
            }],
            "sessions": [{
                "id": "mw_bad",
                "label": "Bad Watch",
                "system": "ibmi",
                "kind": "msg_watch",
                "ccsid": null,
                "device": null,
                "printer_options": { "output_mode": "capture" }
            }]
        }))
        .unwrap();
        assert!(matches!(
            with_printer_opts.validate(),
            Err(SettingsError::InvalidPrinterOptions)
        ));
    }

    #[test]
    fn saved_webhook_rejects_plaintext_secret_and_unknown_fields() {
        let with_plaintext_secret: Result<Configuration, _> = serde_json::from_value(
            serde_json::json!({
                "systems": [{
                    "id": "ibmi",
                    "label": "IBM i",
                    "endpoint": { "host": "127.0.0.1", "port": 23, "security": "plaintext" }
                }],
                "sessions": [{
                    "id": "dq1",
                    "label": "DTAQ Watch",
                    "system": "ibmi",
                    "kind": "dtaq_watch",
                    "ccsid": null,
                    "device": null,
                    "webhook": {
                        "url": "https://example.test/hook",
                        "secret": "plaintext-must-fail"
                    }
                }]
            }),
        );
        assert!(with_plaintext_secret.is_err());

        let valid: SavedWebhook = serde_json::from_value(serde_json::json!({
            "url": "https://example.test/hook",
            "secret_header": "X-Custom-Secret",
            "secret_env": "MY_HOOK_SECRET",
            "timeout_sec": 10,
            "max_attempts": 3
        }))
        .unwrap();
        assert!(!valid.has_secret);
        let serialized = serde_json::to_value(&valid).unwrap();
        assert!(serialized.get("has_secret").is_none());
    }

    #[test]
    fn katakana_variant_only_inherits_from_system_when_session_ccsid_is_none() {
        let system = System {
            id: Identifier::new("ibmi").unwrap(),
            label: Label::new("IBM i").unwrap(),
            endpoint: Endpoint::new("127.0.0.1", 23, Security::Plaintext).unwrap(),
            ccsid: Some(930),
            spool_ccsid: None,
            katakana_variant: Some("katakana".to_owned()),
            ifs_path: None,
            sql_initial: None,
            color: None,
            signon_user: None,
            auto_signon: None,
        };
        let make_session = |ccsid: Option<u16>, variant: Option<&str>| Session {
            id: Identifier::new("s1").unwrap(),
            label: Label::new("Disp").unwrap(),
            system: Identifier::new("ibmi").unwrap(),
            kind: SessionKind::Display,
            ccsid: ccsid.and_then(NonZeroU16::new),
            device: None,
            display_options: variant.map(|v| SavedDisplayOptions::Tn5250 {
                associated_printer: None,
                enhanced: false,
                screen_size: None,
                katakana_variant: Some(v.to_owned()),
                device_name_retry: None,
                associated_printer_timeout: None,
                close_associated_printer_with_last_session: None,
            }),
            printer_options: None,
            keep_alive: None,
            keep_alive_options: None,
            idle_timeout: None,
            connection_hold: None,
            watermark: None,
            rescue_action: None,
            auto_start: None,
            device_name_retry: None,
            pc_command: None,
            associated_printer_timeout: None,
            close_associated_printer_with_last_session: None,
            dtaq_watch: None,
            msg_watch: None,
            webhook: None,
        };

        // Inherit system.katakana_variant when session.ccsid is None.
        let DisplaySpec::Tn5250 {
            ccsid,
            katakana_variant,
            ..
        } = make_session(None, None)
            .display_spec(&system)
            .unwrap()
            .unwrap()
        else {
            panic!("expected tn5250");
        };
        assert_eq!(ccsid, 930);
        assert_eq!(katakana_variant.as_deref(), Some("katakana"));

        // Do NOT inherit system.katakana_variant when session.ccsid is explicitly set.
        let DisplaySpec::Tn5250 {
            ccsid,
            katakana_variant,
            ..
        } = make_session(Some(37), None)
            .display_spec(&system)
            .unwrap()
            .unwrap()
        else {
            panic!("expected tn5250");
        };
        assert_eq!(ccsid, 37);
        assert_eq!(katakana_variant, None);

        // Explicit session katakana_variant is preserved even when session.ccsid is set.
        let DisplaySpec::Tn5250 {
            ccsid,
            katakana_variant,
            ..
        } = make_session(Some(930), Some("katakana-ex"))
            .display_spec(&system)
            .unwrap()
            .unwrap()
        else {
            panic!("expected tn5250");
        };
        assert_eq!(ccsid, 930);
        assert_eq!(katakana_variant.as_deref(), Some("katakana-ex"));
    }
}
