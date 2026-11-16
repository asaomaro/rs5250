//! Checked raw diagnostics for command-server replies; no CCSID decoding or identifier formatting.
//! ACS RemoteCommand.parseMessages / AS400ImplRemote.parseMessage facts: 20261116-native-hostserver-program F7/L10.
use super::{
    error::{ErrorKind, Result},
    limits::{ProgramLimits, Resource},
    wire::Interpretation,
};
use std::{fmt, ops::Range, slice};
/// Closed known envelopes; unknown code points retain their complete record without pretending to be legacy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageFormat {
    Legacy,
    Fields7,
    Fields26,
    Unknown,
}
pub(super) struct Descriptor {
    record: Range<usize>,
    cp: u16,
    format: MessageFormat,
    severity: Option<u32>,
    text_ccsid: Option<u32>,
    substitution_ccsid: Option<u32>,
    fields: [Range<usize>; 26],
    count: usize,
    tail: Range<usize>,
    interpretation: Interpretation,
}
/// Validate one complete record without allocating or borrowing a self-referential owner.
pub(super) fn scan(raw: &[u8], record: Range<usize>, limits: &ProgramLimits) -> Result<Descriptor> {
    let data = raw
        .get(record.clone())
        .ok_or(ErrorKind::InvalidDiagnostic)?;
    if data.len() < 6 {
        return Err(ErrorKind::InvalidDiagnostic.into());
    }
    let cp = u16::from_be_bytes([data[4], data[5]]);
    let mut d = Descriptor {
        record: record.clone(),
        cp,
        format: MessageFormat::Unknown,
        severity: None,
        text_ccsid: None,
        substitution_ccsid: None,
        fields: std::array::from_fn(|_| 0..0),
        count: 0,
        tail: record.start + 6..record.end,
        interpretation: Interpretation::Unsupported,
    };
    match cp {
        // The legacy CP was independently observed on Source DS6 replies, not inferred from its blind fallback.
        0x1102 => {
            if data.len() < 41 {
                return Err(ErrorKind::InvalidDiagnostic.into());
            }
            limits.check(Resource::MessageFields, 6)?;
            let subst = usize::from(u16::from_be_bytes([data[37], data[38]]));
            let text = usize::from(u16::from_be_bytes([data[39], data[40]]));
            let text_start = 41usize.checked_add(subst).ok_or(ErrorKind::Overflow)?;
            let end = text_start.checked_add(text).ok_or(ErrorKind::Overflow)?;
            if end > data.len() {
                return Err(ErrorKind::InvalidDiagnostic.into());
            }
            d.format = MessageFormat::Legacy;
            d.severity = Some(u32::from(u16::from_be_bytes([data[15], data[16]])));
            d.count = 6;
            for (slot, r) in [
                13..15,
                6..13,
                17..27,
                27..37,
                text_start..end,
                41..text_start,
            ]
            .into_iter()
            .enumerate()
            {
                d.fields[slot] = record.start + r.start..record.start + r.end;
            }
            d.tail = record.start + end..record.end;
            d.interpretation = if d.tail.is_empty() {
                Interpretation::Supported
            } else {
                Interpretation::Unsupported
            };
        }
        0x1106 | 0x1107 => {
            let count = if cp == 0x1106 { 7 } else { 26 };
            limits.check(Resource::MessageFields, count)?;
            let mut at = 6usize;
            if cp == 0x1106 {
                if data.len() < 16 {
                    return Err(ErrorKind::InvalidDiagnostic.into());
                }
                d.text_ccsid = Some(read_u32(data, 6)?);
                d.substitution_ccsid = Some(read_u32(data, 10)?);
                d.severity = Some(u32::from(u16::from_be_bytes([data[14], data[15]])));
                at = 16;
                d.format = MessageFormat::Fields7;
            } else {
                d.format = MessageFormat::Fields26;
            }
            for field in &mut d.fields[..count] {
                let length =
                    usize::try_from(read_u32(data, at)?).map_err(|_| ErrorKind::Overflow)?;
                at = at.checked_add(4).ok_or(ErrorKind::Overflow)?;
                let end = at.checked_add(length).ok_or(ErrorKind::Overflow)?;
                if end > data.len() {
                    return Err(ErrorKind::InvalidDiagnostic.into());
                }
                *field = record.start + at..record.start + end;
                at = end;
            }
            d.count = count;
            d.tail = record.start + at..record.end;
            d.interpretation = if d.tail.is_empty() {
                Interpretation::Supported
            } else {
                Interpretation::Unsupported
            };
            if cp == 0x1106 {
                if d.fields[0].len() != 2 {
                    return Err(ErrorKind::InvalidDiagnostic.into());
                }
            } else {
                for (index, width) in [(0, 4), (2, 2), (18, 4), (19, 4), (21, 4), (22, 4)] {
                    if d.fields[index].len() < width {
                        return Err(ErrorKind::InvalidDiagnostic.into());
                    }
                    if d.fields[index].len() > width {
                        d.interpretation = Interpretation::Unsupported;
                    }
                }
                d.severity = Some(read_u32(raw, d.fields[0].start)?);
                d.text_ccsid = Some(read_u32(raw, d.fields[21].start)?);
                d.substitution_ccsid = Some(read_u32(raw, d.fields[22].start)?);
            }
        }
        _ => {}
    }
    Ok(d)
}
/// Read a bounded numeric prefix without retaining a string or external parsing cause.
fn read_u32(data: &[u8], at: usize) -> Result<u32> {
    let end = at.checked_add(4).ok_or(ErrorKind::Overflow)?;
    Ok(u32::from_be_bytes(
        data.get(at..end)
            .ok_or(ErrorKind::InvalidDiagnostic)?
            .try_into()
            .expect("checked numeric width"),
    ))
}
/// One raw diagnostic borrows only its reply owner; all content access is explicit.
pub struct Message<'a> {
    raw: &'a [u8],
    descriptor: &'a Descriptor,
}
impl<'a> Message<'a> {
    /// Inspect which envelope was actually validated.
    pub fn format(&self) -> MessageFormat {
        self.descriptor.format
    }
    /// Inspect the original record code point.
    pub fn code_point(&self) -> u16 {
        self.descriptor.cp
    }
    /// Inspect whether unknown content prevents complete interpretation.
    pub fn interpretation(&self) -> Interpretation {
        self.descriptor.interpretation
    }
    /// Read a validated numeric severity prefix without normalizing unknown values.
    pub fn severity(&self) -> Option<u32> {
        self.descriptor.severity
    }
    /// Keep absent legacy CCSID metadata absent.
    pub fn text_ccsid(&self) -> Option<u32> {
        self.descriptor.text_ccsid
    }
    /// Keep absent legacy substitution CCSID metadata absent.
    pub fn substitution_ccsid(&self) -> Option<u32> {
        self.descriptor.substitution_ccsid
    }
    /// Inspect the envelope's field count, not an inferred universal message schema.
    pub fn field_count(&self) -> usize {
        self.descriptor.count
    }
    /// Borrow raw fields in envelope order (legacy: type,id,file,library,text,substitution).
    pub fn expose_field(&self, index: usize) -> Option<&'a [u8]> {
        if index >= self.descriptor.count {
            return None;
        }
        Some(&self.raw[self.descriptor.fields[index].clone()])
    }
    /// Borrow the complete original LL/CP record, including unknown bytes.
    pub fn expose_record(&self) -> &'a [u8] {
        &self.raw[self.descriptor.record.clone()]
    }
    /// Borrow trailing or wholly unknown payload without dropping it.
    pub fn expose_tail(&self) -> &'a [u8] {
        &self.raw[self.descriptor.tail.clone()]
    }
}
/// Iteration carries no automatically formatted body, job, type or identifier.
pub struct Messages<'a> {
    raw: &'a [u8],
    iter: slice::Iter<'a, Descriptor>,
}
impl<'a> Messages<'a> {
    /// Join validated descriptors to their owning raw bytes without allocation.
    pub(super) fn new(raw: &'a [u8], descriptors: &'a [Descriptor]) -> Self {
        Self {
            raw,
            iter: descriptors.iter(),
        }
    }
}
impl<'a> Iterator for Messages<'a> {
    type Item = Message<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.iter.next().map(|descriptor| Message {
            raw: self.raw,
            descriptor,
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}
impl ExactSizeIterator for Messages<'_> {}
impl fmt::Debug for Message<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Message { redacted }")
    }
}
impl fmt::Display for Message<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Message { redacted }")
    }
}
impl fmt::Debug for Messages<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Messages { redacted }")
    }
}
/// Query only a validation flag while descriptors remain private to the reply owner.
pub(super) fn interpretation(d: &Descriptor) -> Interpretation {
    d.interpretation
}
