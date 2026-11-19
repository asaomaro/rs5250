//! Pure host-server framing. I/O, credential calculation, and service semantics have separate owners.
#![forbid(unsafe_code)]

pub mod auth;
pub mod data_queue;
pub mod database;
pub mod ddm;
pub mod error;
pub mod handshake;
pub mod ifs;
pub mod limits;
pub mod lists;
pub mod numeric;
pub mod portmap;
pub mod program;
pub mod secret;
pub mod spool;
pub mod wire;

#[cfg(feature = "client")]
pub mod client;
