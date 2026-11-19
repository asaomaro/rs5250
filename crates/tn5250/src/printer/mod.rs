//! Printer GDS owns its job and replies independently of the display or transport.
#[cfg(all(feature = "client", feature = "printer"))]
pub mod client;
#[cfg(all(feature = "client", feature = "printer"))]
pub mod connection;
pub mod core;
#[cfg(feature = "printer")]
pub mod job;
