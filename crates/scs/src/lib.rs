//! SCSの本文・印字履歴の共有型。I/Oや利用者設定は呼出側が所有する。
mod decoder;
pub mod model;
pub use decoder::{ScsDecoder, WarningSink};
mod budget;
#[allow(dead_code)]
mod text;
