//! VT terminal processing. The Telnet layer has no socket or rendering dependencies.
#![forbid(unsafe_code)]

#[cfg(feature = "client")]
pub mod client;
pub mod codec;
pub mod geometry;
pub mod input;
pub mod parser;
pub mod screen;
pub mod session;
pub mod telnet;
pub mod trace;
