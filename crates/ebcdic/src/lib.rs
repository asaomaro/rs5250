//! EBCDICの純粋な文字変換。I/Oとロガー、利用者設定を持たない。
//! 参照: 原版 packages/ebcdic/src/codec.ts。表の出所はdata/metadata.json。
mod codec;
mod tables;

pub use codec::{Codec, CodecError, CodecErrorKind, Encoded, SI, SO, codec_for_ccsid};
