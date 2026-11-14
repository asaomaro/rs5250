//! SCSの本文・印字履歴の共有型。I/Oや利用者設定は呼出側が所有する。
pub mod model;
// 20261114-native-scs T2は基盤のみ。private consumerは後続decoder/HTML taskで接続する。
#[allow(dead_code)]
mod budget;
#[allow(dead_code)]
mod text;
