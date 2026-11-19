//! Printer GDS owns its job and replies independently of the display or transport.
pub mod core;
#[cfg(feature = "printer")]
pub mod job;
