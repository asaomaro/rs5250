//! Spool identities cross the QGY and NetPrint services without carrying either service's resource handles.
#[cfg(feature = "client")]
pub(crate) mod print_wire;
mod transfer;
use crate::{
    lists::JobNumber,
    program::{
        error::{ErrorKind as E, Result},
        names::ObjectName,
    },
    secret::SecretBytes,
};
use std::fmt;
#[cfg(feature = "client")]
pub(crate) use transfer::RawSpoolAttribute;
pub use transfer::{SpoolAttributes, SpoolDecodeError, SpoolReadOptions};
use zeroize::Zeroizing;

/// The host's local CYYMMDD and HHMMSS identify a file without a time-zone conversion.
pub struct SpoolCreatedAt(Zeroizing<[u8; 13]>);
impl SpoolCreatedAt {
    /// Validate the complete calendar and clock before making them part of a NetPrint identity.
    pub fn new(date: &str, time: &str) -> Result<Self> {
        let date: &[u8; 7] = date.as_bytes().try_into().map_err(|_| E::InvalidValue)?;
        let time: &[u8; 6] = time.as_bytes().try_into().map_err(|_| E::InvalidValue)?;
        if !matches!(date[0], b'0' | b'1') || !date.iter().chain(time).all(u8::is_ascii_digit) {
            return Err(E::InvalidValue.into());
        }
        let year = 1900 + u16::from(date[0] - b'0') * 100 + u16::from(two(&date[1..3]));
        let days = [
            31,
            if year.is_multiple_of(400) || year.is_multiple_of(4) && !year.is_multiple_of(100) {
                29
            } else {
                28
            },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        let month = two(&date[3..5]);
        let day = two(&date[5..]);
        if !(1..=12).contains(&month)
            || !(1..=days[usize::from(month - 1)]).contains(&day)
            || two(&time[..2]) >= 24
            || two(&time[2..4]) >= 60
            || two(&time[4..]) >= 60
        {
            return Err(E::InvalidValue.into());
        }
        let mut value = Zeroizing::new([0; 13]);
        value[..7].copy_from_slice(date);
        value[7..].copy_from_slice(time);
        Ok(Self(value))
    }

    /// Borrow the exact host-local date used in the identity.
    pub fn date(&self) -> &str {
        std::str::from_utf8(&self.0[..7]).expect("validated ASCII date")
    }

    /// Borrow the exact host-local time used in the identity.
    pub fn time(&self) -> &str {
        std::str::from_utf8(&self.0[7..]).expect("validated ASCII time")
    }
}
fn two(digits: &[u8]) -> u8 {
    (digits[0] - b'0') * 10 + digits[1] - b'0'
}
impl fmt::Debug for SpoolCreatedAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpoolCreatedAt { redacted }")
    }
}

/// The fully qualified eight-part identity admitted by the ACS NPCPIDSplF path (spool research F4).
pub struct SpoolId {
    file: ObjectName,
    number: i32,
    job_name: ObjectName,
    job_user: ObjectName,
    job_number: JobNumber,
    system: ObjectName,
    created: SpoolCreatedAt,
}
impl SpoolId {
    /// Admit one exact file number. The IBM i first, last, and only selectors are unsuitable for this ID.
    pub fn new(
        file: ObjectName,
        number: i32,
        job_name: ObjectName,
        job_user: ObjectName,
        job_number: JobNumber,
        system: ObjectName,
        created: SpoolCreatedAt,
    ) -> Result<Self> {
        if number <= 0 {
            return Err(E::InvalidValue.into());
        }
        Ok(Self {
            file,
            number,
            job_name,
            job_user,
            job_number,
            system,
            created,
        })
    }

    pub fn file(&self) -> &ObjectName {
        &self.file
    }

    pub const fn number(&self) -> i32 {
        self.number
    }

    pub fn job_name(&self) -> &ObjectName {
        &self.job_name
    }

    pub fn job_user(&self) -> &ObjectName {
        &self.job_user
    }

    pub fn job_number(&self) -> &JobNumber {
        &self.job_number
    }

    pub fn system(&self) -> &ObjectName {
        &self.system
    }

    pub const fn created(&self) -> &SpoolCreatedAt {
        &self.created
    }
}
impl fmt::Debug for SpoolId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpoolId { redacted }")
    }
}

/// The spool's ten-byte form or user-data field. The chosen host CCSID also limits encoded width.
pub struct SpoolText(SecretBytes);
impl SpoolText {
    /// Admit bounded user text before the client checks its exact wire width.
    pub fn new(text: &str) -> Result<Self> {
        Self::check(text)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(text.len())
            .map_err(|_| E::AllocationFailed)?;
        bytes.extend_from_slice(text.as_bytes());
        Ok(Self(SecretBytes::new(bytes)))
    }

    #[cfg(feature = "client")]
    pub(crate) fn from_decoded(bytes: SecretBytes) -> Result<Self> {
        Self::check(std::str::from_utf8(bytes.expose()).map_err(|_| E::InvalidText)?)?;
        Ok(Self(bytes))
    }

    fn check(text: &str) -> Result<()> {
        if text.chars().take(11).count() > 10 || text.chars().any(char::is_control) {
            return Err(E::InvalidText.into());
        }
        Ok(())
    }

    /// Borrow a field for display or a new search without logging it.
    pub fn expose(&self) -> &str {
        std::str::from_utf8(self.0.expose()).expect("validated UTF-8")
    }
}
impl fmt::Debug for SpoolText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpoolText { redacted }")
    }
}

#[derive(Debug)]
pub struct SpoolQueue {
    pub name: ObjectName,
    pub library: ObjectName,
}

/// Explicit ownership filter. The default limits the QGY request to the authenticated profile.
#[derive(Debug, Default)]
pub enum SpoolUsers {
    #[default]
    Current,
    Named(ObjectName),
    All,
}

/// A host form qualifier can explicitly request the standard form.
#[derive(Debug, Default)]
pub enum SpoolForm {
    #[default]
    All,
    Standard,
    Exact(SpoolText),
}

/// Constrain names, output queue and form-related attributes in the authenticated host's authorization scope.
#[derive(Debug, Default)]
pub struct SpoolQuery {
    pub users: SpoolUsers,
    pub queue: Option<SpoolQueue>,
    pub status: Option<SpoolStatus>,
    pub form: SpoolForm,
    /// QGY matches the supplied text against both user data and file name.
    pub user_data: Option<SpoolText>,
}

/// Preserve new status codes even when they are unavailable as typed filter selections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpoolStatus {
    Ready,
    Open,
    Closed,
    Saved,
    Writing,
    Held,
    MessageWaiting,
    Pending,
    Printing,
    Finished,
    Sending,
    Deferred,
    Unknown(i32),
}
#[cfg(feature = "client")]
impl SpoolStatus {
    pub(crate) fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Ready,
            2 => Self::Open,
            3 => Self::Closed,
            4 => Self::Saved,
            5 => Self::Writing,
            6 => Self::Held,
            7 => Self::MessageWaiting,
            8 => Self::Pending,
            9 => Self::Printing,
            10 => Self::Finished,
            11 => Self::Sending,
            12 => Self::Deferred,
            other => Self::Unknown(other),
        }
    }

    pub(crate) fn filter(self) -> Result<&'static str> {
        Ok(match self {
            Self::Ready => "*READY",
            Self::Open => "*OPEN",
            Self::Closed => "*CLOSED",
            Self::Saved => "*SAVED",
            Self::Writing => "*WRITING",
            Self::Held => "*HELD",
            Self::MessageWaiting => "*MESSAGE",
            Self::Pending => "*PENDING",
            Self::Printing => "*PRINTER",
            Self::Finished => "*FINISHED",
            Self::Sending => "*SENDING",
            Self::Deferred => "*DEFERRED",
            Self::Unknown(_) => return Err(E::InvalidValue.into()),
        })
    }
}

/// One admitted OSPL0300 row. The user-data and form fields are display values from the host.
#[derive(Debug)]
pub struct SpoolEntry {
    pub id: SpoolId,
    pub queue: SpoolQueue,
    pub status: SpoolStatus,
    pub user_data: SpoolText,
    pub form: SpoolText,
    pub size_bytes: u64,
    pub total_pages: i32,
    pub copies_left: i32,
    pub priority: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_identity_preserves_calendar_and_leading_zeroes() {
        let time = SpoolCreatedAt::new("1000229", "000507").unwrap();
        assert_eq!(time.date(), "1000229");
        assert_eq!(time.time(), "000507");
        assert!(!format!("{time:?}").contains("1000229"));
        for (date, time) in [
            ("0000229", "000000"),
            ("1010229", "000000"),
            ("1261232", "000000"),
            ("1260001", "000000"),
            ("1260101", "240000"),
            ("1260101", "126000"),
            ("1260101", "120060"),
            ("2260101", "120000"),
            ("126010", "000000"),
            ("1260101", "12A000"),
        ] {
            assert!(SpoolCreatedAt::new(date, time).is_err());
        }
        for number in [-1, 0, 1] {
            let name = |value| ObjectName::new(value).unwrap();
            let id = SpoolId::new(
                name("QPRINT"),
                number,
                name("TCPJOB"),
                name("TESTUSER"),
                JobNumber::new("000123").unwrap(),
                name("TESTSYS"),
                SpoolCreatedAt::new("1260101", "120000").unwrap(),
            );
            if number > 0 {
                let id = id.unwrap();
                assert_eq!(id.number(), 1);
                assert_eq!(id.job_number().expose(), "000123");
                assert!(!format!("{id:?}").contains("TESTSYS"));
            } else {
                assert!(id.is_err());
            }
        }
        assert!(SpoolText::new("0123456789").is_ok());
        assert!(SpoolText::new("0123456789A").is_err());
        assert!(SpoolText::new("A\0B").is_err());
    }
}
