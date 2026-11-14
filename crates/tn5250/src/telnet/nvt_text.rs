//! Original anchor: packages/tn5250/src/telnet/nvt-text.ts::nvtTextToWtd.
//! ACS facts: NVT5250::address1st/address2nd/NVT_initialize_outbound/NVT_terminate_outbound;
//! NVT::NVT_process_outbound. Byte table and 3072 observations are saved in this work.
//! One walker counts then emits so output rejection never partially advances the caller's cursor.
use crate::protocol::constants::{ESC, command, order};
use crate::{Resource, WireError, WireLimits};

// ACS-specific 95-byte fact; the general CP037 codec differs for five printable symbols.
const A_TO_E: [u8; 95] = [
    0x40, 0x4f, 0x7f, 0x7b, 0x5b, 0x6c, 0x50, 0x7d, 0x4d, 0x5d, 0x5c, 0x4e, 0x6b, 0x60, 0x4b, 0x61,
    0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0x7a, 0x5e, 0x4c, 0x7e, 0x6e, 0x6f,
    0x7c, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6,
    0xd7, 0xd8, 0xd9, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0x4a, 0xe0, 0x5a, 0x5f, 0x6d,
    0x79, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96,
    0x97, 0x98, 0x99, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xc0, 0xbb, 0xd0, 0xa1,
];

/// Signed linear cursor; Java-style remainder deliberately preserves positions before the origin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NvtCursor {
    pub pos: i32,
}

/// An allocation-free counter or the bounded materializer, using identical checked increments.
struct Output<'a> {
    bytes: Option<&'a mut Vec<u8>>,
    length: usize,
    limits: &'a WireLimits,
}
impl Output<'_> {
    /// Inspect the entire increment before extending storage, also in the counting pass.
    fn push(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        self.length =
            self.limits
                .checked_add(Resource::NvtOutputBytes, self.length, bytes.len())?;
        if let Some(output) = &mut self.bytes {
            output.extend_from_slice(bytes);
        }
        Ok(())
    }
    /// Count a blank row without looping or allocating in the preflight pass.
    fn repeat(&mut self, byte: u8, count: usize) -> Result<(), WireError> {
        self.length = self
            .limits
            .checked_add(Resource::NvtOutputBytes, self.length, count)?;
        if let Some(output) = &mut self.bytes {
            output.extend(std::iter::repeat_n(byte, count));
        }
        Ok(())
    }
}
/// Normalize only where the original address operation does; early wrap would change ENQ alignment.
fn address(pos: &mut i128, cols: i128, size: i128) -> [u8; 2] {
    *pos %= size;
    [(*pos / cols + 1) as u8, (*pos % cols + 1) as u8]
}
/// Share every byte rule between preflight and emission; i128 contains any slice-length cursor growth.
fn walk(
    input: &[u8],
    start: i32,
    cols: u16,
    rows: u16,
    output: &mut Output<'_>,
) -> Result<i32, WireError> {
    let cols_wide = i128::from(cols);
    // Validated u8-sized geometry bounds the product and all address arithmetic.
    let screen = cols_wide * i128::from(rows);
    let mut pos = i128::from(start);
    output.push(&[ESC, command::WRITE_TO_DISPLAY, 0, 8])?;
    output.push(&[order::SBA])?;
    output.push(&address(&mut pos, cols_wide, screen))?;
    if pos == 0 {
        output.push(&[0x40, order::SBA])?;
        output.push(&address(&mut pos, cols_wide, screen))?;
    }
    for &byte in input {
        match byte {
            32..=126 => {
                output.push(&[A_TO_E[usize::from(byte - 32)]])?;
                pos += 1;
            }
            8 => {
                pos -= 1;
                output.push(&[order::SBA])?;
                output.push(&address(&mut pos, cols_wide, screen))?;
            }
            5 => {
                let remainder = pos % 8;
                let blanks = if remainder < 0 {
                    -remainder
                } else {
                    8 - remainder
                };
                output.repeat(0x40, blanks as usize)?;
                pos += blanks;
            }
            10..=12 => {
                pos = (pos + cols_wide) % screen;
                let kept = pos;
                pos -= pos % cols_wide;
                output.push(&[order::SBA])?;
                output.push(&address(&mut pos, cols_wide, screen))?;
                output.repeat(0x40, usize::from(cols))?;
                pos = kept;
                output.push(&[order::SBA])?;
                output.push(&address(&mut pos, cols_wide, screen))?;
            }
            13 => {
                pos -= pos % cols_wide;
                output.push(&[order::SBA])?;
                output.push(&address(&mut pos, cols_wide, screen))?;
            }
            _ => {}
        }
    }
    output.push(&[order::IC])?;
    output.push(&address(&mut pos, cols_wide, screen))?;
    // address bounded pos to +/-65024, so this conversion does not truncate a valid position.
    Ok(pos as i32)
}
/// Validate input/geometry and count the complete output before allocating or committing cursor state.
pub fn nvt_text_to_wtd(
    input: &[u8],
    cursor: &mut NvtCursor,
    cols: u16,
    rows: u16,
    limits: &WireLimits,
) -> Result<Vec<u8>, WireError> {
    if !(1..=255).contains(&cols) || !(1..=255).contains(&rows) {
        return Err(WireError::InvalidConfig { field: "geometry" });
    }
    limits.check(Resource::InputBytes, input.len())?;
    let mut count = Output {
        bytes: None,
        length: 0,
        limits,
    };
    let next = walk(input, cursor.pos, cols, rows, &mut count)?;
    let mut bytes = Vec::with_capacity(count.length);
    let mut emit = Output {
        bytes: Some(&mut bytes),
        length: 0,
        limits,
    };
    let emitted_next = walk(input, cursor.pos, cols, rows, &mut emit)?;
    debug_assert_eq!(emitted_next, next);
    cursor.pos = next;
    Ok(bytes)
}
