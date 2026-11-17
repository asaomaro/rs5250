//! Exact decimal ownership and allocation-free packed/zoned conversion.
//! AS400PackedDecimal/AS400ZonedDecimal facts: native-hostserver-program F20/N6.
//! Consumers own allocation admission; this kernel has no Program or Database policy.
use crate::secret::SecretBytes;
use std::{error::Error, fmt};
use zeroize::{Zeroize, Zeroizing};

/// Closed failures contain no rejected digits, text, or external causes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumericError {
    InvalidDecimal,
    PrecisionOverflow,
    InvalidWidth,
    OutputTooSmall,
    Overflow,
    AllocationFailed,
}
impl NumericError {
    /// Return a fixed code safe for implicit diagnostics.
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidDecimal => "invalid_decimal",
            Self::PrecisionOverflow => "precision_overflow",
            Self::InvalidWidth => "invalid_width",
            Self::OutputTooSmall => "output_too_small",
            Self::Overflow => "overflow",
            Self::AllocationFailed => "allocation_failed",
        }
    }
}
impl fmt::Display for NumericError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl Error for NumericError {}
pub type Result<T> = std::result::Result<T, NumericError>;

/// Exact decimal digits are numeric 0..9; sign includes negative zero.
///
/// Secret owners cannot be duplicated implicitly.
/// ```compile_fail
/// use ts5250_hostserver::numeric::Decimal;
/// let value = Decimal::new(false, vec![1], 0).unwrap();
/// let copy = value.clone();
/// ```
pub struct Decimal {
    negative: bool,
    digits: SecretBytes,
    scale: u8,
}
impl Decimal {
    /// Consume and erase owned digits even when precision, scale, or syntax is invalid.
    pub fn new(negative: bool, digits: Vec<u8>, scale: u8) -> Result<Self> {
        let digits = SecretBytes::new(digits);
        if digits.is_empty()
            || digits.len() > 63
            || usize::from(scale) > digits.len()
            || digits.expose().iter().any(|&v| v > 9)
        {
            return Err(NumericError::InvalidDecimal);
        }
        Ok(Self {
            negative,
            digits,
            scale,
        })
    }
    /// Parse optional-minus ASCII syntax without rounding, exponent, or whitespace coercion.
    pub fn parse(text: String) -> Result<Self> {
        let text = Zeroizing::new(text);
        let bytes = text.as_bytes();
        let negative = bytes.first() == Some(&b'-');
        let start = usize::from(negative);
        let mut scale = 0u8;
        let mut dot = false;
        let mut count = 0usize;
        for &v in &bytes[start..] {
            if v == b'.' && !dot {
                dot = true;
                continue;
            }
            if !v.is_ascii_digit() {
                return Err(NumericError::InvalidDecimal);
            }
            count = count.checked_add(1).ok_or(NumericError::Overflow)?;
            if dot {
                scale = scale.checked_add(1).ok_or(NumericError::InvalidDecimal)?;
            }
        }
        if count == 0 || count > 63 || bytes.last() == Some(&b'.') {
            return Err(NumericError::InvalidDecimal);
        }
        let mut digits = Zeroizing::new(Vec::new());
        digits
            .try_reserve_exact(count)
            .map_err(|_| NumericError::AllocationFailed)?;
        digits.extend(
            bytes[start..]
                .iter()
                .filter(|&&v| v != b'.')
                .map(|&v| v - b'0'),
        );
        Self::new(negative, std::mem::take(&mut *digits), scale)
    }
    /// Explicitly borrow digits without formatting them.
    pub fn expose_digits(&self) -> &[u8] {
        self.digits.expose()
    }
    /// Charge retained capacity, including unused caller-owned storage.
    pub(crate) fn storage_capacity(&self) -> usize {
        self.digits.capacity()
    }
    /// Inspect the exact scale.
    pub const fn scale(&self) -> u8 {
        self.scale
    }
    /// Inspect the retained sign.
    pub const fn is_negative(&self) -> bool {
        self.negative
    }
}
impl fmt::Debug for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Decimal { redacted }")
    }
}
impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Decimal { redacted }")
    }
}
impl Drop for Decimal {
    fn drop(&mut self) {
        self.negative.zeroize();
        self.scale.zeroize();
    }
}

/// Wire representation and dimensions; all entry points validate directly constructed descriptors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecimalType {
    Packed { digits: u8, scale: u8 },
    Zoned { digits: u8, scale: u8 },
}
impl DecimalType {
    /// Admit precision and scale before indexing bytes or computing padding.
    fn dimensions(self) -> Result<(usize, u8)> {
        let (digits, scale) = match self {
            Self::Packed { digits, scale } | Self::Zoned { digits, scale } => (digits, scale),
        };
        if !(1..=63).contains(&digits) || scale > digits {
            return Err(NumericError::InvalidDecimal);
        }
        Ok((usize::from(digits), scale))
    }
    /// Validate dimensions and count exact bytes without allocation.
    pub fn width(self) -> Result<usize> {
        let (digits, _) = self.dimensions()?;
        Ok(if matches!(self, Self::Packed { .. }) {
            digits / 2 + 1
        } else {
            digits
        })
    }
    /// Count exact output after validating representability with no truncation.
    pub fn encoded_len(self, value: &Decimal) -> Result<usize> {
        let (digits, scale) = self.dimensions()?;
        decimal_shape(value, digits as u8, scale)?;
        self.width()
    }
    /// Validate value and capacity before changing any caller byte; preserve trailing storage.
    pub fn encode_into(self, value: &Decimal, out: &mut [u8]) -> Result<usize> {
        let width = self.encoded_len(value)?;
        let (digits, scale) = self.dimensions()?;
        let (skip, zeros) = decimal_shape(value, digits as u8, scale)?;
        if out.len() < width {
            return Err(NumericError::OutputTooSmall);
        }
        let significant = &value.expose_digits()[skip..];
        let pad = digits - significant.len() - zeros;
        let packed = matches!(self, Self::Packed { .. });
        let out = &mut out[..width];
        out.fill(if packed { 0 } else { 0xF0 });
        for i in 0..digits {
            let d = if i >= pad && i - pad < significant.len() {
                significant[i - pad]
            } else {
                0
            };
            if packed {
                let nibble = width * 2 - 1 - digits + i;
                out[nibble / 2] |= if nibble.is_multiple_of(2) { d << 4 } else { d };
            } else {
                out[i] |= d;
            }
        }
        let last = &mut out[width - 1];
        if packed {
            *last |= if value.negative { 0xD } else { 0xF };
        } else {
            *last = (*last & 15) | if value.negative { 0xD0 } else { 0xF0 };
        }
        Ok(width)
    }
    /// Validate the entire wire region before a consumer allocates digit storage.
    pub fn decoded_len(self, bytes: &[u8]) -> Result<usize> {
        let width = self.width()?;
        let (digits, _) = self.dimensions()?;
        if bytes.len() != width {
            return Err(NumericError::InvalidWidth);
        }
        let packed = matches!(self, Self::Packed { .. });
        let sign = if packed {
            bytes[width - 1] & 15
        } else {
            bytes[width - 1] >> 4
        };
        if !(0xA..=0xF).contains(&sign) {
            return Err(NumericError::InvalidDecimal);
        }
        // Program's strict precision boundary rejects an otherwise valid nonzero unused nibble.
        if packed && digits.is_multiple_of(2) && bytes[0] >> 4 != 0 {
            return Err(if bytes[0] >> 4 > 9 {
                NumericError::InvalidDecimal
            } else {
                NumericError::PrecisionOverflow
            });
        }
        for i in 0..digits {
            if self.digit(bytes, i, digits) > 9 {
                return Err(NumericError::InvalidDecimal);
            }
        }
        Ok(digits)
    }
    /// Emit validated numeric digits into caller storage and return the retained sign.
    pub fn decode_into(self, bytes: &[u8], out: &mut [u8]) -> Result<bool> {
        let digits = self.decoded_len(bytes)?;
        if out.len() < digits {
            return Err(NumericError::OutputTooSmall);
        }
        for (i, d) in out[..digits].iter_mut().enumerate() {
            *d = self.digit(bytes, i, digits);
        }
        let last = bytes[bytes.len() - 1];
        let sign = if matches!(self, Self::Packed { .. }) {
            last & 15
        } else {
            last >> 4
        };
        Ok(sign == 0xB || sign == 0xD)
    }
    /// Read a digit only after the caller validated descriptor and complete wire width.
    fn digit(self, bytes: &[u8], i: usize, digits: usize) -> u8 {
        if matches!(self, Self::Packed { .. }) {
            let nibble = i + usize::from(digits.is_multiple_of(2));
            if nibble.is_multiple_of(2) {
                bytes[nibble / 2] >> 4
            } else {
                bytes[nibble / 2] & 15
            }
        } else {
            bytes[i] & 15
        }
    }
}
/// Count significant digits plus exact scale extension without rounding.
pub(crate) fn decimal_shape(value: &Decimal, digits: u8, scale: u8) -> Result<(usize, usize)> {
    if !(1..=63).contains(&digits) || scale > digits || value.scale > scale {
        return Err(NumericError::InvalidDecimal);
    }
    let skip = value
        .expose_digits()
        .iter()
        .position(|&d| d != 0)
        .unwrap_or(value.expose_digits().len());
    let zeros = usize::from(scale - value.scale);
    if (value.expose_digits().len() - skip)
        .checked_add(zeros)
        .ok_or(NumericError::Overflow)?
        > usize::from(digits)
    {
        return Err(NumericError::PrecisionOverflow);
    }
    Ok((skip, zeros))
}
