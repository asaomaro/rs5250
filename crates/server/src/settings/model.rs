use super::SettingsError;
use std::num::NonZeroU16;

/// IDs are opaque keys within a scope and are never used as file paths.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// Labels can be Unicode and have a bounded UTF-8 representation.
#[derive(Clone, PartialEq, Eq)]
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

/// Stored transport selection is explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Plaintext,
    Tls,
}

/// Server names and ports are separate values in every settings scope.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    host: String,
    pub port: NonZeroU16,
    pub security: Security,
}

impl Endpoint {
    /// Admit host text only; the connection owner applies its protocol's resolver rules.
    pub fn new(host: &str, port: u16, security: Security) -> Result<Self, SettingsError> {
        if !(1..=253).contains(&host.len())
            || host.chars().any(|ch| ch.is_control() || ch.is_whitespace())
            || host.contains(['/', '\\', '@', '?', '#'])
        {
            return Err(SettingsError::InvalidHost);
        }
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

/// The negotiated 5250 name is produced by the protocol's pattern expansion.
#[derive(Clone, PartialEq, Eq)]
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

/// A configured system provides a connection endpoint to sessions in its own scope.
#[derive(Clone, PartialEq, Eq)]
pub struct System {
    pub id: Identifier,
    pub label: Label,
    pub endpoint: Endpoint,
}

/// Display and printer sessions have different consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    Display,
    Printer,
}

/// Session inputs contain only settings that can be used in either scope.
#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    pub id: Identifier,
    pub label: Label,
    pub system: Identifier,
    pub kind: SessionKind,
    pub ccsid: Option<NonZeroU16>,
    pub device: Option<DevicePattern>,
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
}
