//! Qualified job conditions and OLJB0200 rows. Opaque IBM job identifiers stay on the wire.
use super::NameSelection;
use crate::program::{
    error::{ErrorKind as E, Result},
    names::ObjectName,
};
use std::fmt;
use zeroize::Zeroizing;

/// A job number's leading zeroes are part of its six-byte identity.
pub struct JobNumber(Zeroizing<[u8; 6]>);
impl JobNumber {
    /// Admit six ASCII digits before encoding or using a returned job identity.
    pub fn new(number: &str) -> Result<Self> {
        let value: [u8; 6] = number.as_bytes().try_into().map_err(|_| E::InvalidValue)?;
        if !value.iter().all(u8::is_ascii_digit) {
            return Err(E::InvalidValue.into());
        }
        Ok(Self(Zeroizing::new(value)))
    }

    /// Borrow all six digits, including leading zeroes.
    pub fn expose(&self) -> &str {
        std::str::from_utf8(&*self.0).expect("validated six ASCII digits")
    }
}
impl fmt::Debug for JobNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JobNumber { redacted }")
    }
}

/// IBM i job type as accepted by OLJS0200 and returned by OLJB0200.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobType {
    Autostart,
    Batch,
    Interactive,
    SubsystemMonitor,
    SpooledReader,
    System,
    SpooledWriter,
    StartControlProgram,
}

#[cfg(feature = "client")]
impl JobType {
    pub(super) const fn wire_code(self) -> &'static str {
        match self {
            Self::Autostart => "A",
            Self::Batch => "B",
            Self::Interactive => "I",
            Self::SubsystemMonitor => "M",
            Self::SpooledReader => "R",
            Self::System => "S",
            Self::SpooledWriter => "W",
            Self::StartControlProgram => "X",
        }
    }

    pub(super) fn from_code(code: u8) -> Result<Self> {
        match code {
            b'A' => Ok(Self::Autostart),
            b'B' => Ok(Self::Batch),
            b'I' => Ok(Self::Interactive),
            b'M' => Ok(Self::SubsystemMonitor),
            b'R' => Ok(Self::SpooledReader),
            b'S' => Ok(Self::System),
            b'W' => Ok(Self::SpooledWriter),
            b'X' => Ok(Self::StartControlProgram),
            _ => Err(E::InvalidRecord.into()),
        }
    }
}

/// Explicit selection applies within the authenticated job's existing permissions.
#[derive(Debug)]
pub struct JobFilter {
    pub name: NameSelection,
    pub user: NameSelection,
    pub number: Option<JobNumber>,
    pub job_type: Option<JobType>,
}
impl Default for JobFilter {
    fn default() -> Self {
        Self {
            name: NameSelection::All,
            user: NameSelection::All,
            number: None,
            job_type: None,
        }
    }
}

/// The current job resolves its exact qualified identity on the same leased command socket.
#[derive(Debug)]
pub enum JobQuery {
    Matching(JobFilter),
    Current,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobStatus {
    Active,
    JobQueue,
    OutputQueue,
}

/// Information status is independent of the job's identity and primary status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobInformation {
    Available {
        status: Option<JobStatus>,
        job_type: Option<JobType>,
        subtype: Option<char>,
    },
    Unavailable,
}

/// A basic job row, excluding the host's internal identifier.
#[derive(Debug)]
pub struct JobEntry {
    pub name: ObjectName,
    pub user: ObjectName,
    pub number: JobNumber,
    pub information: JobInformation,
}
