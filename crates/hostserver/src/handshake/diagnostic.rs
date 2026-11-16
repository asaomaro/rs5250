//! AS400ImplRemote.parseMessages/parseMessage facts: count plus length-delimited raw fields.
//! Validate the complete borrowed region before allocating descriptors; retain body bytes only in the reply owner.
use crate::{
    error::{Error, ErrorKind},
    limits::WireLimits,
    wire::FrameView,
};
use std::{fmt, ops::Range, slice};

pub(super) struct Descriptor {
    text_ccsid: u32,
    substitution_ccsid: u32,
    severity: u16,
    fields: [Range<usize>; 7],
}

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidDiagnostic)
}
fn take<'a>(data: &'a [u8], cursor: &mut usize, length: usize) -> Result<&'a [u8], Error> {
    let end = cursor.checked_add(length).ok_or_else(invalid)?;
    let bytes = data.get(*cursor..end).ok_or_else(invalid)?;
    *cursor = end;
    Ok(bytes)
}
fn scan(data: &[u8], offset: usize) -> Result<Descriptor, Error> {
    let mut cursor = 0;
    let text_ccsid = u32::from_be_bytes(take(data, &mut cursor, 4)?.try_into().unwrap());
    let substitution_ccsid = u32::from_be_bytes(take(data, &mut cursor, 4)?.try_into().unwrap());
    let severity = u16::from_be_bytes(take(data, &mut cursor, 2)?.try_into().unwrap());
    let mut fields = std::array::from_fn(|_| 0..0);
    for field in &mut fields {
        let length = u32::from_be_bytes(take(data, &mut cursor, 4)?.try_into().unwrap());
        let length = usize::try_from(length).map_err(|_| invalid())?;
        let start = offset.checked_add(cursor).ok_or_else(invalid)?;
        take(data, &mut cursor, length)?;
        *field = start..start.checked_add(length).ok_or_else(invalid)?;
    }
    if fields[0].len() != 2 || cursor != data.len() {
        return Err(invalid());
    }
    Ok(Descriptor {
        text_ccsid,
        substitution_ccsid,
        severity,
        fields,
    })
}

/// Validate count and every message before reserving descriptors, so malformed bodies cannot drive allocation.
pub(super) fn decode(view: &FrameView<'_>, limits: WireLimits) -> Result<Vec<Descriptor>, Error> {
    let mut declared = None;
    let mut count = 0usize;
    for parameter in view.parameters()? {
        match parameter.code_point() {
            0x112a => {
                if declared.is_some() {
                    return Err(Error::new(ErrorKind::DuplicateParameter));
                }
                let bytes = parameter.expose_data();
                if bytes.len() != 2 {
                    return Err(invalid());
                }
                let length = u16::from_be_bytes([bytes[0], bytes[1]]);
                if length > limits.max_diagnostics() {
                    return Err(Error::new(ErrorKind::DiagnosticLimit));
                }
                declared = Some(usize::from(length));
            }
            0x112b => {
                count = count
                    .checked_add(1)
                    .ok_or(Error::new(ErrorKind::DiagnosticLimit))?;
                if count > usize::from(limits.max_diagnostics()) {
                    return Err(Error::new(ErrorKind::DiagnosticLimit));
                }
                scan(parameter.expose_data(), parameter.data_offset())?;
            }
            _ => {}
        }
    }
    if count > 0 && declared.is_none() {
        return Err(Error::new(ErrorKind::MissingParameter));
    }
    if declared.is_some_and(|declared| declared != count) {
        return Err(invalid());
    }
    let mut descriptors = Vec::new();
    descriptors
        .try_reserve_exact(count)
        .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
    for parameter in view.parameters()? {
        if parameter.code_point() == 0x112b {
            descriptors.push(scan(parameter.expose_data(), parameter.data_offset())?);
        }
    }
    Ok(descriptors)
}

/// Borrow one validated diagnostic without decoding its CCSID-specific contents.
pub struct Diagnostic<'a> {
    frame: &'a [u8],
    descriptor: &'a Descriptor,
}
impl Diagnostic<'_> {
    /// Return the declared text CCSID without decoding its bytes.
    pub fn text_ccsid(&self) -> u32 {
        self.descriptor.text_ccsid
    }
    /// Return the independently declared substitution CCSID.
    pub fn substitution_ccsid(&self) -> u32 {
        self.descriptor.substitution_ccsid
    }
    /// Preserve the unsigned two-byte severity value.
    pub fn severity(&self) -> u16 {
        self.descriptor.severity
    }
    fn field(&self, index: usize) -> &[u8] {
        &self.frame[self.descriptor.fields[index].clone()]
    }
    /// The two raw bytes are not assumed to be validated numeric digits.
    pub fn expose_type(&self) -> &[u8] {
        self.field(0)
    }
    /// Explicitly borrow the message identifier.
    pub fn expose_id(&self) -> &[u8] {
        self.field(1)
    }
    /// Preserve file padding rather than adopting the source accessor's trim.
    pub fn expose_file(&self) -> &[u8] {
        self.field(2)
    }
    /// Preserve library padding as received.
    pub fn expose_library(&self) -> &[u8] {
        self.field(3)
    }
    /// Explicitly borrow diagnostic text under text_ccsid.
    pub fn expose_text(&self) -> &[u8] {
        self.field(4)
    }
    /// Explicitly borrow substitution bytes under substitution_ccsid.
    pub fn expose_substitution(&self) -> &[u8] {
        self.field(5)
    }
    /// Explicitly borrow help text under text_ccsid.
    pub fn expose_help(&self) -> &[u8] {
        self.field(6)
    }
}
impl fmt::Debug for Diagnostic<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Diagnostic { redacted }")
    }
}
impl fmt::Display for Diagnostic<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Diagnostic { redacted }")
    }
}

pub struct Diagnostics<'a> {
    frame: &'a [u8],
    descriptors: slice::Iter<'a, Descriptor>,
}
impl<'a> Diagnostics<'a> {
    pub(super) fn new(frame: &'a [u8], descriptors: &'a [Descriptor]) -> Self {
        Self {
            frame,
            descriptors: descriptors.iter(),
        }
    }
}
impl<'a> Iterator for Diagnostics<'a> {
    type Item = Diagnostic<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.descriptors.next().map(|descriptor| Diagnostic {
            frame: self.frame,
            descriptor,
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.descriptors.size_hint()
    }
}
impl ExactSizeIterator for Diagnostics<'_> {}
impl std::iter::FusedIterator for Diagnostics<'_> {}
impl fmt::Debug for Diagnostics<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Diagnostics")
            .field("remaining", &self.len())
            .finish()
    }
}
