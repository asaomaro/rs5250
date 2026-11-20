//! Character conversion for the VT byte stream, separate from terminal controls.
//! The stateful codecs follow WHATWG. Shift_JIS private-use characters and
//! EUC-JP JIS X 0212 use decoder inverses for round trips (research F3).

use std::{fmt, sync::OnceLock};

use encoding_rs::{CoderResult, EUC_JP, EncoderResult, ISO_2022_JP, SHIFT_JIS, UTF_8};
use zeroize::Zeroizing;

pub const MAX_TEXT_BYTES: usize = 16 * 1024;
pub const MAX_DECODE_CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Encoding {
    #[default]
    Utf8,
    ShiftJis,
    EucJp,
    Iso2022Jp,
}

impl Encoding {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::ShiftJis => "shift_jis",
            Self::EucJp => "euc-jp",
            Self::Iso2022Jp => "iso-2022-jp",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "utf-8" => Some(Self::Utf8),
            "shift_jis" => Some(Self::ShiftJis),
            "euc-jp" => Some(Self::EucJp),
            "iso-2022-jp" => Some(Self::Iso2022Jp),
            _ => None,
        }
    }

    pub const fn can_encode(self) -> bool {
        !matches!(self, Self::Iso2022Jp)
    }

    fn implementation(self) -> &'static encoding_rs::Encoding {
        match self {
            Self::Utf8 => UTF_8,
            Self::ShiftJis => SHIFT_JIS,
            Self::EucJp => EUC_JP,
            Self::Iso2022Jp => ISO_2022_JP,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodecError {
    ReceiveOnly,
    Limit,
    Allocation,
}

impl fmt::Display for CodecError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "VT text conversion failed: {self:?}")
    }
}

impl std::error::Error for CodecError {}

pub struct Decoder {
    encoding: Encoding,
    inner: encoding_rs::Decoder,
}

pub struct Decoded {
    text: Zeroizing<String>,
    pub had_replacement: bool,
}

impl Decoded {
    pub fn expose(&self) -> &str {
        &self.text
    }
}

impl fmt::Debug for Decoded {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("Decoded")
            .field("bytes", &self.text.len())
            .field("had_replacement", &self.had_replacement)
            .finish()
    }
}

impl Decoder {
    /// Recognize a UTF-8 BOM only at the start of the stream.
    pub fn new(encoding: Encoding) -> Self {
        Self {
            encoding,
            inner: encoding.implementation().new_decoder_with_bom_removal(),
        }
    }

    /// Preserve incomplete multibyte characters across input chunks.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Decoded, CodecError> {
        self.decode(bytes, false)
    }

    /// Close a character run at EOF or a control-byte boundary. If decoding
    /// resumes, a new BOM is ordinary text because the stream has begun.
    pub fn finish_run(&mut self) -> Result<Decoded, CodecError> {
        let decoded = self.decode(&[], true)?;
        self.inner = self
            .encoding
            .implementation()
            .new_decoder_without_bom_handling();
        Ok(decoded)
    }

    pub(crate) fn complete(&mut self, bytes: &[u8]) -> Result<Decoded, CodecError> {
        self.decode(bytes, true)
    }

    fn decode(&mut self, bytes: &[u8], last: bool) -> Result<Decoded, CodecError> {
        if bytes.len() > MAX_DECODE_CHUNK {
            return Err(CodecError::Limit);
        }
        let limit = self
            .inner
            .max_utf8_buffer_length(bytes.len())
            .ok_or(CodecError::Limit)?;
        let mut text = Zeroizing::new(String::new());
        text.try_reserve_exact(limit)
            .map_err(|_| CodecError::Allocation)?;
        let (progress, consumed, had_replacement) =
            self.inner.decode_to_string(bytes, &mut text, last);
        if progress != CoderResult::InputEmpty || consumed != bytes.len() {
            return Err(CodecError::Limit);
        }
        Ok(Decoded {
            text,
            had_replacement,
        })
    }
}

pub struct Encoded {
    bytes: Zeroizing<Vec<u8>>,
    /// Count substitutions by scalar, without returning the input values.
    pub replacements: usize,
}

impl Encoded {
    pub fn expose(&self) -> &[u8] {
        &self.bytes
    }
}

impl fmt::Debug for Encoded {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("Encoded")
            .field("bytes", &self.bytes.len())
            .field("replacements", &self.replacements)
            .finish()
    }
}

/// Encode an entire input before it is submitted to the Telnet writer.
pub fn encode(text: &str, encoding: Encoding) -> Result<Encoded, CodecError> {
    if !encoding.can_encode() {
        return Err(CodecError::ReceiveOnly);
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err(CodecError::Limit);
    }
    let mut bytes = Zeroizing::new(Vec::new());
    let capacity = if encoding == Encoding::EucJp {
        text.len() * 2
    } else {
        text.len()
    };
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| CodecError::Allocation)?;
    if encoding == Encoding::Utf8 {
        bytes.extend_from_slice(text.as_bytes());
        return Ok(Encoded {
            bytes,
            replacements: 0,
        });
    }

    let mut encoder = encoding.implementation().new_encoder();
    let mut input = Zeroizing::new([0; 4]);
    let mut output = Zeroizing::new([0; 4]);
    let mut replacements = 0;
    for scalar in text.chars() {
        let utf8 = scalar.encode_utf8(&mut input[..]);
        let (result, _, written) =
            encoder.encode_from_utf8_without_replacement(utf8, &mut output[..], false);
        // The encoder has best-fit aliases for these scalars whose wire bytes
        // decode as a different character. Report a substitution instead.
        let best_fit = matches!(scalar, '\u{a5}' | '\u{203e}' | '\u{2212}');
        if result == EncoderResult::InputEmpty && !best_fit {
            bytes.extend_from_slice(&output[..written]);
        } else if encoding == Encoding::ShiftJis
            && let Some(pair) = shift_jis_private_use(scalar)
        {
            bytes.extend(pair);
        } else if encoding == Encoding::EucJp
            && let Some(pair) = jis0212(scalar)
        {
            bytes.extend(pair);
        } else {
            bytes.push(b'?');
            replacements += 1;
        }
    }
    Ok(Encoded {
        bytes,
        replacements,
    })
}

fn shift_jis_private_use(scalar: char) -> Option<[u8; 2]> {
    let code = u32::from(scalar);
    if !(0xe000..=0xe757).contains(&code) {
        return None;
    }
    // WHATWG's decoder maps ten lead bytes with 188 trails each to the
    // private-use run. The trails skip DEL (0x7f).
    let offset = code - 0xe000;
    let lead = 0xf0 + (offset / 188) as u8;
    let trail_offset = (offset % 188) as u8;
    let trail = 0x40 + trail_offset + u8::from(trail_offset >= 0x3f);
    Some([lead, trail])
}

type JisEntry = (char, [u8; 3]);

fn jis0212(scalar: char) -> Option<[u8; 3]> {
    static REVERSE: OnceLock<Box<[JisEntry]>> = OnceLock::new();
    let entries = REVERSE.get_or_init(|| {
        let mut entries = Vec::new();
        for lead in 0xa1..=0xfe {
            for trail in 0xa1..=0xfe {
                let bytes = [0x8f, lead, trail];
                if let Some(text) =
                    EUC_JP.decode_without_bom_handling_and_without_replacement(&bytes)
                {
                    let mut chars = text.chars();
                    if let Some(scalar) = chars.next()
                        && chars.next().is_none()
                    {
                        entries.push((scalar, bytes));
                    }
                }
            }
        }
        entries.sort_unstable();
        entries.dedup_by_key(|(scalar, _)| *scalar);
        entries.into_boxed_slice()
    });
    entries
        .binary_search_by_key(&scalar, |&(value, _)| value)
        .ok()
        .map(|index| entries[index].1)
}

#[cfg(test)]
mod tests;
