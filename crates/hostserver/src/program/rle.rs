//! Bounded two-byte-pattern RLE, not zlib. Input plus virtual zeros avoids a max-length plaintext copy.
//! ACS DataStreamCompression / RCCallProgram facts: 20261116-native-hostserver-program F5/N1/N2/N5.
//! Declared output lengths belong to record metadata; only the stream determines actual expansion here.
use super::{
    error::{ErrorKind, Result},
    limits::{Budget, ProgramLimits, Resource},
};
use crate::secret::SecretBytes;
use zeroize::Zeroizing;
const ESC: u8 = 27;

/// Count a compression candidate; choose none when it is empty or would not shorten the logical input.
/// The caller owns cumulative accounting for borrowed buffers; owned variants charge their allocation.
pub fn compressed_len(
    input: &[u8],
    total_plain_len: usize,
    limits: &ProgramLimits,
) -> Result<Option<usize>> {
    check_plain(input, total_plain_len, limits)?;
    let length = compress_walk(input, total_plain_len, |_| {})?;
    Ok((length < total_plain_len).then_some(length))
}
/// Validate and count everything before changing output; unselected candidates leave it untouched.
pub fn compress_into(
    input: &[u8],
    total_plain_len: usize,
    out: &mut [u8],
    limits: &ProgramLimits,
) -> Result<Option<usize>> {
    let Some(length) = compressed_len(input, total_plain_len, limits)? else {
        return Ok(None);
    };
    if out.len() < length {
        return Err(ErrorKind::OutputTooSmall.into());
    }
    let mut at = 0;
    compress_walk(input, total_plain_len, |token| {
        out[at..at + token.len()].copy_from_slice(token);
        at += token.len();
    })?;
    Ok(Some(length))
}
/// Reserve only the shorter encoded representation, under the same cumulative call budget.
pub fn compress_owned(
    input: &[u8],
    total_plain_len: usize,
    budget: &mut Budget,
) -> Result<Option<SecretBytes>> {
    let Some(length) = compressed_len(input, total_plain_len, budget.limits())? else {
        return Ok(None);
    };
    let mut out = budget.bytes(length)?;
    compress_into(input, total_plain_len, &mut out, budget.limits())?;
    Ok(Some(SecretBytes::new(std::mem::take(&mut *out))))
}
/// Validate an entire compressed stream and its actual expansion before allocation or mutation.
pub fn decompressed_len(input: &[u8], limits: &ProgramLimits) -> Result<usize> {
    decompress_walk(input, limits, |_, _| {})
}
/// Expand into an admitted caller region; a malformed late token or insufficient capacity changes nothing.
pub fn decompress_into(input: &[u8], out: &mut [u8], limits: &ProgramLimits) -> Result<usize> {
    let length = decompressed_len(input, limits)?;
    if out.len() < length {
        return Err(ErrorKind::OutputTooSmall.into());
    }
    let mut at = 0;
    decompress_walk(input, limits, |pattern, count| {
        for _ in 0..count {
            out[at..at + pattern.len()].copy_from_slice(pattern);
            at += pattern.len();
        }
    })?;
    Ok(length)
}
/// Allocate exactly the actual expansion; count zero is valid even though an empty compressed stream is not.
pub fn decompress_owned(input: &[u8], budget: &mut Budget) -> Result<SecretBytes> {
    let length = decompressed_len(input, budget.limits())?;
    let mut out = budget.bytes(length)?;
    decompress_into(input, &mut out, budget.limits())?;
    Ok(SecretBytes::new(std::mem::take(&mut *out)))
}
/// Check logical dimensions without materializing the caller's zero-filled suffix.
fn check_plain(input: &[u8], total: usize, limits: &ProgramLimits) -> Result<()> {
    if total < input.len() {
        return Err(ErrorKind::InvalidWidth.into());
    }
    limits.check(Resource::ArgumentBytes, total)?;
    limits.check(Resource::TotalBytes, total)
}
/// Read a validated logical byte, borrowing the real prefix and synthesizing only the zero suffix.
fn plain_byte(input: &[u8], index: usize) -> u8 {
    input.get(index).copied().unwrap_or(0)
}
/// Share scanner alignment and escape decisions between count and emit.
fn compress_walk(input: &[u8], total: usize, mut emit: impl FnMut(&[u8])) -> Result<usize> {
    let mut at = 0usize;
    let mut length = 0usize;
    while at < total {
        let a = plain_byte(input, at);
        let mut token = Zeroizing::new([0u8; 5]);
        let (consumed, written) = if a == ESC {
            token[..2].copy_from_slice(&[ESC, ESC]);
            (1, 2)
        } else if total - at == 1 {
            token[0] = a;
            (1, 1)
        } else {
            let b = plain_byte(input, at + 1);
            if b == ESC {
                token[..3].copy_from_slice(&[a, ESC, ESC]);
                (2, 3)
            } else {
                // Advance by complete pairs even when no run wins; sliding by one changes the wire.
                let mut count = 1usize;
                while count < usize::from(u16::MAX)
                    && count < (total - at) / 2
                    && plain_byte(input, at + count * 2) == a
                    && plain_byte(input, at + count * 2 + 1) == b
                {
                    count += 1;
                }
                if count >= 5 {
                    let count_bytes = (count as u16).to_be_bytes();
                    token.copy_from_slice(&[ESC, a, b, count_bytes[0], count_bytes[1]]);
                    (count * 2, 5)
                } else {
                    token[..2].copy_from_slice(&[a, b]);
                    (2, 2)
                }
            }
        };
        length = length.checked_add(written).ok_or(ErrorKind::Overflow)?;
        emit(&token[..written]);
        // consumed is bounded by the remaining admitted logical bytes, including split runs.
        at = at.checked_add(consumed).ok_or(ErrorKind::Overflow)?;
    }
    Ok(length)
}
/// Interpret tokens without a declared-length hint, checking every addition before expansion.
fn decompress_walk(
    input: &[u8],
    limits: &ProgramLimits,
    mut emit: impl FnMut(&[u8], usize),
) -> Result<usize> {
    if input.is_empty() {
        return Err(ErrorKind::InvalidCompression.into());
    }
    limits.check(Resource::FrameBytes, input.len())?;
    let mut at = 0usize;
    let mut length = 0usize;
    while at < input.len() {
        let (pattern, count, consumed) = if input[at] != ESC {
            (&input[at..at + 1], 1usize, 1usize)
        } else {
            let next = *input.get(at + 1).ok_or(ErrorKind::InvalidCompression)?;
            if next == ESC {
                (&input[at..at + 1], 1, 2)
            } else {
                let token = input.get(at..at + 5).ok_or(ErrorKind::InvalidCompression)?;
                let count = usize::from(u16::from_be_bytes([token[3], token[4]]));
                // The second pattern byte can itself be ESC; only ESC in the first position is reserved.
                (&token[1..3], count, 5)
            }
        };
        let added = pattern
            .len()
            .checked_mul(count)
            .ok_or(ErrorKind::Overflow)?;
        length = length.checked_add(added).ok_or(ErrorKind::Overflow)?;
        limits.check(Resource::ArgumentBytes, length)?;
        limits.check(Resource::TotalBytes, length)?;
        emit(pattern, count);
        at = at.checked_add(consumed).ok_or(ErrorKind::Overflow)?;
    }
    Ok(length)
}
