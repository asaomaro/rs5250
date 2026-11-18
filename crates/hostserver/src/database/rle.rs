//! SQL RLE facts: DataStreamCompression and DBBaseRequestDS/DBBaseReplyDS;
//! 20261117-native-hostserver-database/research.md F4/F35/F50 and
//! 20261117-native-hostserver-database/02-wire-formats/decisions.md D24.
//! Payload coding is separate from frame policy. Count and emit share the same walks;
//! callers admit every remaining pass before an infallible emitter touches output.
use super::{
    error::{DatabaseErrorKind as Kind, Result},
    limits::{OperationWork, Resource},
};

const ESCAPE: u8 = 0x1b;

/// Whether a canonical request may use RLE when all measured savings conditions hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestCompression {
    #[default]
    Plain,
    Rle,
}

/// A negotiated reply mode, independent of the attribute setter's scalar value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplyCompression {
    #[default]
    None,
    Rle,
}
impl ReplyCompression {
    /// Admit only implemented negotiated modes; old compression never falls through to RLE.
    pub fn from_negotiated(value: u16) -> Result<Self> {
        match value {
            0 => Ok(Self::None),
            0x3832 => Ok(Self::Rle),
            _ => Err(Kind::UnsupportedCompression.into()),
        }
    }
}

/// Request compression and the request for compressed replies are independent declarations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestPolicy {
    pub request: RequestCompression,
    pub reply: ReplyCompression,
}

/// Count a complete candidate payload, even when frame policy would prefer plain output.
pub fn encoded_len(input: &[u8], work: &mut OperationWork<'_>) -> Result<usize> {
    work.limits().check(Resource::ExpandedBytes, input.len())?;
    let length = candidate_len(input, work)?;
    work.limits().check(Resource::FrameBytes, length)?;
    Ok(length)
}

/// Validate the complete candidate and remaining work before changing any output byte.
pub fn encode_into(input: &[u8], out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
    let length = encoded_len(input, work)?;
    if out.len() < length {
        return Err(Kind::OutputTooSmall.into());
    }
    charge(work, encoding_emit_work(input.len(), length)?)?;
    emit_encoded(input, &mut out[..length]);
    Ok(length)
}

/// Count every complete record and bound its exact expansion before any output allocation.
pub fn decoded_len(input: &[u8], work: &mut OperationWork<'_>) -> Result<usize> {
    work.limits().check(Resource::FrameBytes, input.len())?;
    expanded_len(input, work)
}

/// Require exact declared expansion and preflight output/work before emitting any byte.
pub fn decode_into(
    input: &[u8],
    declared: usize,
    out: &mut [u8],
    work: &mut OperationWork<'_>,
) -> Result<usize> {
    work.limits().check(Resource::ExpandedBytes, declared)?;
    let length = decoded_len(input, work)?;
    if length != declared {
        return Err(Kind::InvalidLength.into());
    }
    if out.len() < length {
        return Err(Kind::OutputTooSmall.into());
    }
    charge(work, decoding_emit_work(input.len(), length)?)?;
    emit_decoded(input, &mut out[..length]);
    Ok(length)
}

/// Request callers apply their original frame cap rather than an unrelated expanded-frame cap.
pub(crate) fn candidate_len(input: &[u8], work: &mut OperationWork<'_>) -> Result<usize> {
    charge(work, encoding_count_work(input.len())?)?;
    encode_walk(input, |_, _| {})
}

/// A count pass visits input records once and admits the resulting expansion separately.
pub(crate) fn expanded_len(input: &[u8], work: &mut OperationWork<'_>) -> Result<usize> {
    charge(work, input.len().checked_add(1).ok_or(Kind::Overflow)?)?;
    let length = decode_walk(input, |_, _| {})?;
    work.limits().check(Resource::ExpandedBytes, length)?;
    charge(work, length)?;
    Ok(length)
}

/// Include lookahead comparisons and a nonzero call cost, including for empty input.
fn encoding_count_work(length: usize) -> Result<usize> {
    length
        .checked_mul(2)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(|| Kind::Overflow.into())
}

/// The emitter repeats the same comparisons and writes the complete candidate once.
pub(crate) fn encoding_emit_work(input: usize, output: usize) -> Result<usize> {
    encoding_count_work(input)?
        .checked_add(output)
        .ok_or_else(|| Kind::Overflow.into())
}

/// Each compressed record and each expanded output byte is admitted before emission.
pub(crate) fn decoding_emit_work(input: usize, output: usize) -> Result<usize> {
    input
        .checked_add(output)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(|| Kind::Overflow.into())
}

/// Wire callers have already counted immutable input, checked the exact output span, and paid work.
pub(crate) fn emit_encoded(input: &[u8], out: &mut [u8]) {
    let written = encode_walk(input, |offset, bytes| {
        out[offset..offset + bytes.len()].copy_from_slice(bytes);
    })
    .expect("validated RLE encoding length");
    debug_assert_eq!(written, out.len());
}

/// Count validated every complete record and its checked output span before this second walk.
pub(crate) fn emit_decoded(input: &[u8], out: &mut [u8]) {
    let written = decode_walk(input, |offset, record| match record {
        Decoded::Literal(byte) => out[offset] = byte,
        Decoded::Pair(pair, count) => {
            for chunk in out[offset..offset + count * 2].as_chunks_mut::<2>().0 {
                chunk.copy_from_slice(&pair);
            }
        }
    })
    .expect("validated RLE decoding length");
    debug_assert_eq!(written, out.len());
}

/// Greedy disjoint pairs preserve literal escapes and split runs at the unsigned16 boundary.
fn encode_walk(input: &[u8], mut emit: impl FnMut(usize, &[u8])) -> Result<usize> {
    let mut at = 0usize;
    let mut written = 0usize;
    while at < input.len() {
        if input[at] == ESCAPE {
            append(&mut written, &[ESCAPE, ESCAPE], &mut emit)?;
            at += 1;
            continue;
        }
        let next = at.checked_add(1).ok_or(Kind::Overflow)?;
        if next == input.len() || input[next] == ESCAPE {
            append(&mut written, &input[at..next], &mut emit)?;
            at = next;
            continue;
        }
        let pair = [input[at], input[next]];
        let mut count = 1usize;
        while count < usize::from(u16::MAX) {
            let offset = count
                .checked_mul(2)
                .and_then(|n| at.checked_add(n))
                .ok_or(Kind::Overflow)?;
            let end = offset.checked_add(2).ok_or(Kind::Overflow)?;
            if end > input.len() || input[offset..end] != pair {
                break;
            }
            count = count.checked_add(1).ok_or(Kind::Overflow)?;
        }
        let length = count.checked_mul(2).ok_or(Kind::Overflow)?;
        let end = at.checked_add(length).ok_or(Kind::Overflow)?;
        if length >= 10 {
            let count = (count as u16).to_be_bytes();
            append(
                &mut written,
                &[ESCAPE, pair[0], pair[1], count[0], count[1]],
                &mut emit,
            )?;
        } else {
            append(&mut written, &input[at..end], &mut emit)?;
        }
        at = end;
    }
    Ok(written)
}

/// Advance checked length before calling either the count sink or output sink.
fn append(written: &mut usize, bytes: &[u8], emit: &mut impl FnMut(usize, &[u8])) -> Result<()> {
    let next = written.checked_add(bytes.len()).ok_or(Kind::Overflow)?;
    emit(*written, bytes);
    *written = next;
    Ok(())
}

enum Decoded {
    Literal(u8),
    Pair([u8; 2], usize),
}

/// Zero-count records advance input without output; malformed escapes never borrow a following CP.
fn decode_walk(input: &[u8], mut emit: impl FnMut(usize, Decoded)) -> Result<usize> {
    let mut at = 0usize;
    let mut written = 0usize;
    while at < input.len() {
        let (consumed, produced, record) = if input[at] != ESCAPE {
            (1usize, 1usize, Decoded::Literal(input[at]))
        } else {
            let second = *input.get(at + 1).ok_or(Kind::InvalidLength)?;
            if second == ESCAPE {
                (2, 1, Decoded::Literal(ESCAPE))
            } else {
                let end = at.checked_add(5).ok_or(Kind::Overflow)?;
                let bytes = input.get(at..end).ok_or(Kind::InvalidLength)?;
                let count = usize::from(u16::from_be_bytes([bytes[3], bytes[4]]));
                let length = count.checked_mul(2).ok_or(Kind::Overflow)?;
                (5, length, Decoded::Pair([bytes[1], bytes[2]], count))
            }
        };
        let next = written.checked_add(produced).ok_or(Kind::Overflow)?;
        emit(written, record);
        written = next;
        at = at.checked_add(consumed).ok_or(Kind::Overflow)?;
    }
    Ok(written)
}

/// Native lengths enter all hierarchical work counters through checked conversion.
pub(crate) fn charge(work: &mut OperationWork<'_>, amount: usize) -> Result<()> {
    work.charge(u64::try_from(amount).map_err(|_| Kind::Overflow)?)
}
