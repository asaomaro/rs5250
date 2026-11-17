//! ISO component and wire facts: ACS SQLDate/SQLTime/SQLTimestamp raw conversion,
//! 20261117-native-hostserver-database F42/F43. Calendar/timezone APIs and normalization are unnecessary.
use super::{
    error::{DatabaseErrorKind as ErrorKind, Result},
    limits::OperationWork,
};
use crate::secret::SecretBytes;
use std::fmt;
use ts5250_ebcdic::strict::{StrictCodec, StrictError};
use zeroize::Zeroizing;

/// Validated Gregorian components with no implicit formatting or timezone interpretation.
/// ```compile_fail
/// use ts5250_hostserver::database::temporal::Date;
/// fn duplicate(date: &Date) -> Date { date.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::temporal::Date;
/// fn serialize(date: &Date) { let _ = serde_json::to_string(date); }
/// ```
pub struct Date {
    components: Zeroizing<[u16; 3]>,
}
impl Date {
    /// Consume year/month/day and reject nonexistent dates instead of carrying into another month.
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self> {
        let components = Zeroizing::new([year, u16::from(month), u16::from(day)]);
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let maximum = match month {
            2 => {
                if leap {
                    29
                } else {
                    28
                }
            }
            4 | 6 | 9 | 11 => 30,
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            _ => 0,
        };
        if !(1..=9999).contains(&year) || day == 0 || day > maximum {
            return Err(ErrorKind::InvalidValue.into());
        }
        Ok(Self { components })
    }
    /// Explicitly borrow year/month/day; caller copies are outside this owner's erasure guarantee.
    pub fn components(&self) -> &[u16; 3] {
        &self.components
    }
    /// Emit only validated bounded components into the exact ISO region.
    fn emit(&self, out: &mut [u8]) {
        digits(self.components[0], &mut out[..4]);
        out[4] = b'-';
        digits(self.components[1], &mut out[5..7]);
        out[7] = b'-';
        digits(self.components[2], &mut out[8..10]);
    }
}
/// Clock components retain hour24 literally rather than moving to the next date.
/// ```compile_fail
/// use ts5250_hostserver::database::temporal::Time;
/// fn duplicate(time: &Time) -> Time { time.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::temporal::Time;
/// fn serialize(time: &Time) { let _ = serde_json::to_string(time); }
/// ```
pub struct Time {
    components: Zeroizing<[u8; 3]>,
}
impl Time {
    /// Validate an ISO clock without normalization or leap-second inference.
    pub fn new(hour: u8, minute: u8, second: u8) -> Result<Self> {
        let components = Zeroizing::new([hour, minute, second]);
        if hour > 24 || minute > 59 || second > 59 || (hour == 24 && (minute != 0 || second != 0)) {
            return Err(ErrorKind::InvalidValue.into());
        }
        Ok(Self { components })
    }
    /// Explicitly borrow hour/minute/second.
    pub fn components(&self) -> &[u8; 3] {
        &self.components
    }
    /// Emit SQL ISO dots, retaining hour24 exactly.
    fn emit(&self, out: &mut [u8]) {
        digits(u16::from(self.components[0]), &mut out[..2]);
        out[2] = b'.';
        digits(u16::from(self.components[1]), &mut out[3..5]);
        out[5] = b'.';
        digits(u16::from(self.components[2]), &mut out[6..8]);
    }
}
/// Date/time and zero to twelve numeric fraction digits, including all trailing zeroes.
/// ```compile_fail
/// use ts5250_hostserver::database::temporal::Timestamp;
/// fn duplicate(timestamp: &Timestamp) -> Timestamp { timestamp.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::temporal::Timestamp;
/// fn serialize(timestamp: &Timestamp) { let _ = serde_json::to_string(timestamp); }
/// ```
pub struct Timestamp {
    date: Date,
    time: Time,
    fraction: SecretBytes,
}
impl Timestamp {
    /// Consume exact numeric fraction digits without rounding, truncation, or nanosecond conversion.
    /// Invalid owned digits are erased too; retained spare capacity remains visible to SQL admission.
    pub fn new(date: Date, time: Time, fraction: Vec<u8>) -> Result<Self> {
        let fraction = SecretBytes::new(fraction);
        if fraction.len() > 12 || fraction.expose().iter().any(|&digit| digit > 9) {
            return Err(ErrorKind::InvalidValue.into());
        }
        // Host F43 rejects a nonzero fraction at hour24 rather than normalizing into the next date.
        if time.components()[0] == 24 && fraction.expose().iter().any(|&digit| digit != 0) {
            return Err(ErrorKind::InvalidValue.into());
        }
        Ok(Self {
            date,
            time,
            fraction,
        })
    }
    /// Borrow the validated date owner without copying components.
    pub fn date(&self) -> &Date {
        &self.date
    }
    /// Borrow the validated time owner without normalization.
    pub fn time(&self) -> &Time {
        &self.time
    }
    /// Explicitly borrow exact numeric fraction digits.
    pub fn fraction(&self) -> &[u8] {
        self.fraction.expose()
    }
    /// Inspect retained fractional precision, including trailing zeroes.
    pub fn precision(&self) -> u8 {
        self.fraction.len() as u8
    }
    /// Include spare caller capacity in the enclosing SQL owner admission.
    pub(crate) fn storage_capacity(&self) -> usize {
        self.fraction.capacity()
    }
    /// Emit the exact validated timestamp width; precision0 has no trailing dot.
    fn emit(&self, out: &mut [u8]) {
        self.date.emit(&mut out[..10]);
        out[10] = b'-';
        self.time.emit(&mut out[11..19]);
        if !self.fraction.is_empty() {
            out[19] = b'.';
            for (byte, digit) in out[20..].iter_mut().zip(self.fraction.expose()) {
                *byte = b'0' + digit;
            }
        }
    }
}
macro_rules! redacted { ($($name:ty),*) => { $(
    impl fmt::Debug for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($name), " { redacted }")) } }
    impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($name), " { redacted }")) } }
)* }; }
redacted!(Date, Time, Timestamp);

/// Require all ISO characters to map individually to one byte; no inferred metadata codec or fallback.
pub(crate) fn codec(ccsid: u16) -> Result<StrictCodec> {
    if ccsid == 65535 {
        return Err(ErrorKind::UnsupportedCcsid.into());
    }
    let codec = StrictCodec::new(u32::from(ccsid)).map_err(text_error)?;
    for character in ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "-", "."] {
        if codec
            .encoded_len(character)
            .map_err(|_| ErrorKind::UnsupportedCcsid)?
            != 1
        {
            return Err(ErrorKind::UnsupportedCcsid.into());
        }
    }
    Ok(codec)
}
/// Translate fixed codec classifications without retaining rejected wire bytes.
fn text_error(error: StrictError) -> super::error::DatabaseError {
    match error {
        StrictError::Unsupported => ErrorKind::UnsupportedCcsid,
        StrictError::Overflow => ErrorKind::Overflow,
        StrictError::OutputTooSmall => ErrorKind::OutputTooSmall,
        StrictError::InvalidText | StrictError::Unmappable => ErrorKind::InvalidValue,
    }
    .into()
}
/// Admit only the exact timestamp precision/physical-width relation.
pub(crate) fn timestamp_width(precision: u8) -> Result<usize> {
    if precision > 12 {
        return Err(ErrorKind::InvalidValue.into());
    }
    Ok(if precision == 0 {
        19
    } else {
        20 + usize::from(precision)
    })
}
pub(crate) enum TemporalRef<'a> {
    Date(&'a Date),
    Time(&'a Time),
    Timestamp(&'a Timestamp),
}
pub(crate) struct Ascii {
    bytes: Zeroizing<[u8; 32]>,
    length: usize,
}
impl Ascii {
    /// Borrow only the admitted exact ASCII region.
    fn expose(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    /// Internal formatting emits only literal ASCII and bounded decimal digits.
    fn text(&self) -> &str {
        std::str::from_utf8(self.expose()).expect("internally formatted ASCII")
    }
}
pub(crate) struct Plan {
    ascii: Ascii,
    codec: StrictCodec,
}
impl Plan {
    /// Build secret zeroizing ASCII and count the existing strict codec before any output is touched.
    pub fn new(value: TemporalRef<'_>, ccsid: u16, work: &mut OperationWork<'_>) -> Result<Self> {
        let width = match &value {
            TemporalRef::Date(_) => 10,
            TemporalRef::Time(_) => 8,
            TemporalRef::Timestamp(timestamp) => timestamp_width(timestamp.precision())?,
        };
        work.charge((32 + 3 * width) as u64)?;
        let mut ascii = Ascii {
            bytes: Zeroizing::new([0; 32]),
            length: width,
        };
        match value {
            TemporalRef::Date(date) => date.emit(&mut ascii.bytes[..width]),
            TemporalRef::Time(time) => time.emit(&mut ascii.bytes[..width]),
            TemporalRef::Timestamp(timestamp) => timestamp.emit(&mut ascii.bytes[..width]),
        }
        let codec = StrictCodec::new(u32::from(ccsid)).map_err(text_error)?;
        if codec.encoded_len(ascii.text()).map_err(text_error)? != width {
            return Err(ErrorKind::InvalidLength.into());
        }
        Ok(Self { ascii, codec })
    }
    /// Admit UTF8 validation plus both strict codec walks and the emitted physical region first.
    pub fn emit_work(&self) -> u64 {
        (4 * self.ascii.length) as u64
    }
    /// Emit the immutable prevalidated plan without allocating or exposing component formatting.
    pub fn emit(&self, out: &mut [u8]) {
        self.codec
            .encode_into(self.ascii.text(), out)
            .expect("validated temporal codec and capacity");
    }
}
/// Decode a complete single-byte temporal field into bounded zeroizing scratch.
pub(crate) fn decode_ascii(
    bytes: &[u8],
    ccsid: u16,
    work: &mut OperationWork<'_>,
) -> Result<Ascii> {
    let codec = StrictCodec::new(u32::from(ccsid)).map_err(text_error)?;
    work.charge(bytes.len() as u64)?;
    let length = codec.decoded_len(bytes).map_err(text_error)?;
    if length != bytes.len() || length > 32 {
        return Err(ErrorKind::InvalidValue.into());
    }
    work.charge((32 + 3 * length) as u64)?;
    let mut ascii = Ascii {
        bytes: Zeroizing::new([0; 32]),
        length,
    };
    codec
        .decode_into(bytes, &mut ascii.bytes[..length])
        .expect("validated temporal codec and capacity");
    Ok(ascii)
}
pub(crate) enum Parsed<'a> {
    Date(Date),
    Time(Time),
    Timestamp {
        date: Date,
        time: Time,
        fraction: &'a [u8],
    },
}
pub(crate) enum Class {
    Date,
    Time,
    Timestamp,
}
/// Parse exact ISO syntax and calendar components before fraction allocation.
pub(crate) fn parse<'a>(
    ascii: &'a Ascii,
    class: Class,
    precision: u8,
    work: &mut OperationWork<'_>,
) -> Result<Parsed<'a>> {
    work.charge((2 * ascii.length) as u64)?;
    let bytes = ascii.expose();
    match class {
        Class::Date => Ok(Parsed::Date(parse_date(bytes)?)),
        Class::Time => Ok(Parsed::Time(parse_time(bytes)?)),
        Class::Timestamp => {
            if bytes.len() != timestamp_width(precision)?
                || bytes[10] != b'-'
                || (precision > 0 && bytes[19] != b'.')
            {
                return Err(ErrorKind::InvalidValue.into());
            }
            let date = parse_date(&bytes[..10])?;
            let time = parse_time(&bytes[11..19])?;
            let fraction = if precision == 0 {
                &bytes[19..]
            } else {
                &bytes[20..]
            };
            if fraction.iter().any(|byte| !byte.is_ascii_digit()) {
                return Err(ErrorKind::InvalidValue.into());
            }
            if time.components()[0] == 24 && fraction.iter().any(|&byte| byte != b'0') {
                return Err(ErrorKind::InvalidValue.into());
            }
            Ok(Parsed::Timestamp {
                date,
                time,
                fraction,
            })
        }
    }
}
/// Read only a complete YYYY-MM-DD shape, rejecting non-ASCII lookalikes and alternate separators.
fn parse_date(bytes: &[u8]) -> Result<Date> {
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(ErrorKind::InvalidValue.into());
    }
    Date::new(
        number(&bytes[..4])?,
        number(&bytes[5..7])? as u8,
        number(&bytes[8..])? as u8,
    )
}
/// Read only the SQL ISO HH.mm.ss shape, never accepting display-oriented colon normalization.
fn parse_time(bytes: &[u8]) -> Result<Time> {
    if bytes.len() != 8 || bytes[2] != b'.' || bytes[5] != b'.' {
        return Err(ErrorKind::InvalidValue.into());
    }
    Time::new(
        number(&bytes[..2])? as u8,
        number(&bytes[3..5])? as u8,
        number(&bytes[6..])? as u8,
    )
}
/// Validate bounded ASCII digits; all callers supply at most four positions.
fn number(bytes: &[u8]) -> Result<u16> {
    let mut number = 0;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            return Err(ErrorKind::InvalidValue.into());
        }
        number = number * 10 + u16::from(byte - b'0');
    }
    Ok(number)
}
/// Write already validated components into their fixed decimal positions without temporary strings.
fn digits(mut number: u16, out: &mut [u8]) {
    for byte in out.iter_mut().rev() {
        *byte = b'0' + (number % 10) as u8;
        number /= 10;
    }
}
