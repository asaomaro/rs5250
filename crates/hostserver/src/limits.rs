//! A validated per-frame bound; zero counts are capacities, never an unlimited sentinel.
use crate::error::{Error, ErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireLimits {
    max_frame_bytes: usize,
    max_parameters: u16,
    max_diagnostics: u16,
}
impl WireLimits {
    /// Validate the representable frame domain before a decoder can reserve storage.
    pub fn new(
        max_frame_bytes: usize,
        max_parameters: u16,
        max_diagnostics: u16,
    ) -> Result<Self, Error> {
        if max_frame_bytes < 20 || u32::try_from(max_frame_bytes).is_err() {
            return Err(Error::new(ErrorKind::InvalidLimit));
        }
        Ok(Self {
            max_frame_bytes,
            max_parameters,
            max_diagnostics,
        })
    }
    /// Maximum complete frame bytes, including the fixed header.
    pub const fn max_frame_bytes(self) -> usize {
        self.max_frame_bytes
    }
    /// Maximum LL/CP entries, including unknown and repeated code points.
    pub const fn max_parameters(self) -> u16 {
        self.max_parameters
    }
    /// Maximum diagnostic descriptors for a typed response consumer.
    pub const fn max_diagnostics(self) -> u16 {
        self.max_diagnostics
    }
}
impl Default for WireLimits {
    fn default() -> Self {
        Self {
            max_frame_bytes: 32 * 1024 * 1024,
            max_parameters: 4096,
            max_diagnostics: 64,
        }
    }
}
