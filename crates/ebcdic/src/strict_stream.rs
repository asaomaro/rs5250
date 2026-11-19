//! Incremental strict decoding shares the complete-value scalar walk.
//! See native-hostserver-database architecture C4 for chunk admission and completion.
use crate::{
    codec::{Codec, CodecMode},
    strict::{Kind, Output, StrictCodec, StrictError},
    tables::MbcsTable,
};
use std::fmt;
use zeroize::Zeroizing;

/// Decode one ordered byte stream with a validated codec and at most three carried bytes.
pub struct StrictStreamDecoder {
    codec: StrictCodec,
    state: State,
}

impl StrictStreamDecoder {
    /// Start at the beginning of a stream, using the same configuration as complete values.
    pub fn new(codec: StrictCodec) -> Self {
        Self {
            state: State::initial(codec.kind),
            codec,
        }
    }

    /// Count the UTF-8 bytes completed by this chunk, leaving stream state untouched.
    pub fn decoded_len(&self, bytes: &[u8]) -> Result<usize, StrictError> {
        self.state
            .walk(self.codec.kind, bytes, |_| {})
            .map(|(_, count)| count)
    }

    /// Count a final chunk only if it also completes the carried character and shift state.
    pub fn decoded_len_final(&self, bytes: &[u8]) -> Result<usize, StrictError> {
        let (next, count) = self.state.walk(self.codec.kind, bytes, |_| {})?;
        next.complete(self.codec.kind)?;
        Ok(count)
    }

    /// Decode into caller storage, committing neither output nor state on a failed chunk.
    pub fn decode_into(&mut self, bytes: &[u8], out: &mut [u8]) -> Result<usize, StrictError> {
        let count = self.decoded_len(bytes)?;
        if out.len() < count {
            return Err(StrictError::OutputTooSmall);
        }
        let mut at = 0;
        let (state, written) = self.state.walk(self.codec.kind, bytes, |chunk| {
            out[at..at + chunk.len()].copy_from_slice(chunk);
            at += chunk.len();
        })?;
        self.state = state;
        Ok(written)
    }

    /// Consume the decoder at EOF and reject a partial scalar or an open mixed shift segment.
    pub fn finish(self) -> Result<(), StrictError> {
        self.state.complete(self.codec.kind)
    }
}

impl fmt::Debug for StrictStreamDecoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StrictStreamDecoder")
    }
}

/// Complete values and streams accept the same mappings and final states.
pub(crate) fn decode_complete(
    kind: Kind,
    bytes: &[u8],
    emit: impl FnMut(&[u8]),
) -> Result<usize, StrictError> {
    let (state, count) = State::initial(kind).walk(kind, bytes, emit)?;
    state.complete(kind)?;
    Ok(count)
}

struct State {
    carry: Zeroizing<[u8; 3]>,
    len: usize,
    shifted: bool,
}

impl State {
    fn initial(kind: Kind) -> Self {
        Self::empty(matches!(kind, Kind::Ebcdic(codec) if codec.mode() == CodecMode::Pure))
    }

    fn empty(shifted: bool) -> Self {
        Self {
            carry: Zeroizing::new([0; 3]),
            len: 0,
            shifted,
        }
    }

    fn prefix(&self) -> &[u8] {
        &self.carry[..self.len]
    }

    fn remember(&mut self, bytes: &[u8]) -> Result<(), StrictError> {
        self.carry
            .get_mut(..bytes.len())
            .ok_or(StrictError::InvalidText)?
            .copy_from_slice(bytes);
        self.len = bytes.len();
        Ok(())
    }

    fn complete(&self, kind: Kind) -> Result<(), StrictError> {
        if self.len != 0
            || (self.shifted
                && matches!(kind, Kind::Ebcdic(codec) if codec.mode() == CodecMode::Mixed))
        {
            return Err(StrictError::InvalidText);
        }
        Ok(())
    }

    /// Reuse the committed prefix without mutating it during count, validation or emission.
    fn walk(
        &self,
        kind: Kind,
        bytes: &[u8],
        mut emit: impl FnMut(&[u8]),
    ) -> Result<(Self, usize), StrictError> {
        let mut next = Self::empty(self.shifted);
        let mut output = Output {
            length: 0,
            emit: &mut emit,
        };
        let input = || self.prefix().iter().chain(bytes).copied();
        match kind {
            Kind::Utf8 => utf8(self.prefix(), bytes, &mut next, &mut output)?,
            Kind::Utf16 { little } => utf16(input(), little, &mut next, &mut output)?,
            Kind::Ebcdic(codec) => ebcdic(input(), codec, &mut next, &mut output)?,
            Kind::Latin1 => {
                for &byte in bytes {
                    output.scalar(char::from(byte))?;
                }
            }
            Kind::Sbcs(table) => {
                for &byte in bytes {
                    let ch = mapped_scalar(Some(table.decode(byte)))?;
                    output.scalar(ch)?;
                }
            }
            Kind::Mbcs(table) => mbcs(input(), table, &mut next, &mut output)?,
        }
        Ok((next, output.length))
    }
}

fn mapped_scalar(value: Option<u32>) -> Result<char, StrictError> {
    value
        .and_then(char::from_u32)
        .filter(|ch| *ch != '\u{fffd}')
        .ok_or(StrictError::InvalidText)
}

/// Retain a final lead byte only if a subsequent chunk can complete its table lookup.
fn mbcs(
    mut bytes: impl Iterator<Item = u8>,
    table: &MbcsTable,
    state: &mut State,
    output: &mut Output<'_, impl FnMut(&[u8])>,
) -> Result<(), StrictError> {
    while let Some(first) = bytes.next() {
        let single = table.decode.get(0x10000 | u32::from(first));
        let scalar = if single.is_some() {
            single
        } else if let Some(second) = bytes.next() {
            let pair = u32::from(u16::from_be_bytes([first, second]));
            table.decode.get(0x20000 | pair)
        } else {
            state.remember(&[first])?;
            break;
        };
        output.scalar(mapped_scalar(scalar)?)?;
    }
    Ok(())
}

/// Keep the common path on the caller slice. Only a scalar spanning chunks needs stack assembly.
fn utf8(
    prefix: &[u8],
    mut bytes: &[u8],
    state: &mut State,
    output: &mut Output<'_, impl FnMut(&[u8])>,
) -> Result<(), StrictError> {
    if let Some(lead) = prefix.first() {
        let width: usize = match lead {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return Err(StrictError::InvalidText),
        };
        let required = width
            .checked_sub(prefix.len())
            .ok_or(StrictError::InvalidText)?;
        let taken = required.min(bytes.len());
        let mut assembled = Zeroizing::new([0; 4]);
        assembled[..prefix.len()].copy_from_slice(prefix);
        assembled[prefix.len()..prefix.len() + taken].copy_from_slice(&bytes[..taken]);
        utf8_slice(&assembled[..prefix.len() + taken], state, output)?;
        if taken != required {
            return Ok(());
        }
        bytes = &bytes[taken..];
    }
    utf8_slice(bytes, state, output)
}

fn utf8_slice(
    bytes: &[u8],
    state: &mut State,
    output: &mut Output<'_, impl FnMut(&[u8])>,
) -> Result<(), StrictError> {
    match std::str::from_utf8(bytes) {
        Ok(_) => output.bytes(bytes),
        Err(error) if error.error_len().is_none() => {
            let (valid, partial) = bytes.split_at(error.valid_up_to());
            output.bytes(valid)?;
            state.remember(partial)
        }
        Err(_) => Err(StrictError::InvalidText),
    }
}

/// Carry an odd byte or an unfinished surrogate pair across chunks in either byte order.
fn utf16(
    mut input: impl Iterator<Item = u8>,
    little: bool,
    state: &mut State,
    output: &mut Output<'_, impl FnMut(&[u8])>,
) -> Result<(), StrictError> {
    let read = |pair| {
        if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    };
    while let Some(first) = input.next() {
        let Some(second) = input.next() else {
            return state.remember(&[first]);
        };
        let unit = read([first, second]);
        let scalar = if (0xd800..=0xdbff).contains(&unit) {
            let Some(third) = input.next() else {
                return state.remember(&[first, second]);
            };
            let Some(fourth) = input.next() else {
                return state.remember(&[first, second, third]);
            };
            char::decode_utf16([unit, read([third, fourth])])
                .next()
                .and_then(Result::ok)
        } else {
            char::from_u32(u32::from(unit))
        };
        output.scalar(scalar.ok_or(StrictError::InvalidText)?)?;
    }
    Ok(())
}

/// A carried first byte is already part of a DBCS pair and cannot be a new shift command.
fn ebcdic(
    mut input: impl Iterator<Item = u8>,
    codec: Codec,
    state: &mut State,
    output: &mut Output<'_, impl FnMut(&[u8])>,
) -> Result<(), StrictError> {
    let mixed = codec.mode() == CodecMode::Mixed;
    while let Some(first) = input.next() {
        if mixed && !state.shifted && first == crate::SO {
            state.shifted = true;
            continue;
        }
        if mixed && state.shifted && first == crate::SI {
            state.shifted = false;
            continue;
        }
        let scalar = if state.shifted {
            let Some(second) = input.next() else {
                return state.remember(&[first]);
            };
            codec.pair_scalar(first, second)
        } else {
            codec.single_scalar(first)
        };
        output.scalar(
            scalar
                .and_then(char::from_u32)
                .ok_or(StrictError::InvalidText)?,
        )?;
    }
    Ok(())
}
