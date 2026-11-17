//! Pure program admission and exact values; no socket, implicit text normalization or business invocation.
//! Capabilities follow ACS ProgramCall/ServiceProgramCall facts (20261116-native-hostserver-program F8/F20).
pub mod cl;
pub mod definition;
pub mod definition_retrieval;
pub mod error;
pub mod limits;
pub mod message_queue;
pub mod messages;
pub mod names;
pub mod pcml;
pub mod rle;
pub mod service;
pub mod values;
pub mod wire;
pub mod xml;
use crate::secret::SecretBytes;
use error::{ErrorKind, Result};
use limits::{ProgramLimits, Resource};
use std::fmt;
/// Explicit host metadata; high-bit VRM values retain Java's signed comparison semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostCapabilities {
    pub version: u32,
    pub data_stream_level: u16,
    pub job_ccsid: u32,
}
impl HostCapabilities {
    /// Determine the program argument ceiling without treating unknown VRM as a future release.
    pub const fn program_arguments(self) -> usize {
        if self.version as i32 >= 0x0007_0100 {
            255
        } else {
            35
        }
    }
    /// Determine the service ceiling using its distinct strict version threshold.
    pub const fn service_arguments(self) -> usize {
        if self.version as i32 > 0x0007_0200 {
            248
        } else {
            7
        }
    }
    /// Admit all argument dimensions and modes before constructing any request.
    pub fn validate_parameters(
        self,
        parameters: &[Parameter],
        service_modes: Option<&[PassMode]>,
        limits: &ProgramLimits,
    ) -> Result<()> {
        limits.check(Resource::Arguments, parameters.len())?;
        let maximum = if service_modes.is_some() {
            self.service_arguments()
        } else {
            self.program_arguments()
        };
        if parameters.len() > maximum {
            return Err(ErrorKind::UnsupportedCapability.into());
        }
        if service_modes.is_some_and(|m| m.len() != parameters.len()) {
            return Err(ErrorKind::InvalidPassMode.into());
        }
        let mut total = 0usize;
        for (i, p) in parameters.iter().enumerate() {
            if matches!(p, Parameter::Null) && self.data_stream_level < 6 {
                return Err(ErrorKind::UnsupportedCapability.into());
            }
            let (input, output) = p.dimensions()?;
            limits.check(Resource::ArgumentBytes, input)?;
            limits.check(Resource::ArgumentBytes, output)?;
            total = total
                .checked_add(input)
                .and_then(|n| n.checked_add(output))
                .ok_or(ErrorKind::Overflow)?;
            if let Some(modes) = service_modes
                && modes[i] == PassMode::Value32
                && (!matches!(p, Parameter::Input(_)) || input != 4 || parameters.len() > 7)
            {
                return Err(ErrorKind::InvalidPassMode.into());
            }
        }
        limits.check(Resource::TotalBytes, total)
    }
}
/// Service argument passing is separate from input/output usage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassMode {
    Reference,
    Value32,
}
/// Input storage is erased on drop; output capacity is never disguised as an empty input.
pub enum Parameter {
    Input(SecretBytes),
    Output {
        capacity: usize,
    },
    InputOutput {
        input: SecretBytes,
        output_capacity: usize,
    },
    Null,
}
impl Parameter {
    /// Own an input, including an intentionally empty value.
    pub fn input(input: SecretBytes) -> Self {
        Self::Input(input)
    }
    /// Admit a real nonempty output region.
    pub fn output(capacity: usize) -> Result<Self> {
        if capacity == 0 {
            return Err(ErrorKind::InvalidParameter.into());
        }
        Ok(Self::Output { capacity })
    }
    /// Own input and an independently explicit nonempty output region.
    pub fn input_output(input: SecretBytes, output_capacity: usize) -> Result<Self> {
        if output_capacity == 0 {
            return Err(ErrorKind::InvalidParameter.into());
        }
        Ok(Self::InputOutput {
            input,
            output_capacity,
        })
    }
    /// Inspect dimensions while rejecting directly constructed invalid enum values too.
    pub fn dimensions(&self) -> Result<(usize, usize)> {
        match self {
            Self::Input(v) => Ok((v.len(), 0)),
            Self::Output { capacity } if *capacity > 0 => Ok((0, *capacity)),
            Self::InputOutput {
                input,
                output_capacity,
            } if *output_capacity > 0 => Ok((input.len(), *output_capacity)),
            Self::Null => Ok((0, 0)),
            _ => Err(ErrorKind::InvalidParameter.into()),
        }
    }
}
impl fmt::Debug for Parameter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Parameter { redacted }")
    }
}
impl fmt::Display for Parameter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Parameter { redacted }")
    }
}
