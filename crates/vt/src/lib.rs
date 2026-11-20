//! VT terminal processing. The Telnet layer has no socket or rendering dependencies.
#![forbid(unsafe_code)]

pub mod codec;
pub mod geometry;
pub mod parser;
pub mod screen;
pub mod telnet;
