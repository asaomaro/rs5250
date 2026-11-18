//! EBCDICの純粋な文字変換。I/Oとロガー、利用者設定を持たない。
//! 参照: 原版packages/ebcdic/srcのcodec/pure-dbcs/katakana/ccsid-catalog。表の出所はdata/metadata.json。
pub mod catalog;
mod codec;
pub mod katakana;
pub mod strict;
pub mod strict_stream;
mod tables;
mod text;

pub use catalog::{CcsidDescriptor, LineEnding, TEXT_CCSIDS, ccsid_label};
pub use codec::{
    Codec, CodecError, CodecErrorKind, Encoded, SI, SO, codec_for_ccsid, is_pure_dbcs_ccsid,
    pure_dbcs_codec_for_ccsid,
};
pub use katakana::{is_katakana_290_invalid_char, is_katakana_ccsid, katakana_char, latin_char};
pub use text::{
    CcsidText, can_decode_ccsid, can_encode_ccsid, decode_ccsid_text, encode_ccsid_text,
    is_ebcdic_ccsid,
};
