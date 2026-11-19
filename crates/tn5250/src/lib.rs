//! TN5250 wireの共有基盤。I/O・時刻・秘密計算は呼出側が所有する。
//! 各純粋APIはraw UTF16と明示予算を使い、他crateの所有型を再輸出しない。
pub mod aid_keys;
pub mod datastream;
pub mod limits;
pub mod model;
pub mod printer;
pub mod protocol;
pub mod screen;
#[cfg(feature = "client")]
pub mod session;
pub mod telnet;
pub mod terminal_type;
pub mod text;

pub use limits::WireLimits;
pub use model::{AuthOutcome, Bytes, Resource, UserVar, Utf16, WireError};
