//! Sequential S38OPEN/S38CLOSE follow ACS AS400FileImplBase::createUFCB, DDMRequestDataStream
//! and DDMS38OpenFeedback (DDM F3/F4).
use super::*;
use crate::{
    ddm::{DdmMemberMetadata, DdmMemberName, DdmOpenOptions, DdmRecordLayout},
    program::names::ObjectName,
};
use ts5250_ebcdic::strict::StrictCodec;

pub(crate) const OPEN_FEEDBACK: u16 = 0xd404;
pub(crate) const MESSAGE: u16 = 0xd201;
const DCLNAME: u16 = 0x1136;

pub(crate) struct Selection(Zeroizing<[[u8; 10]; 4]>);

impl Selection {
    pub(crate) fn new(
        name: &DdmMemberName,
        format: &ObjectName,
        codec: StrictCodec,
    ) -> Result<Self> {
        let mut values = Zeroizing::new([[0x40; 10]; 4]);
        let names = [name.file(), name.library(), name.member(), format];
        for (value, name) in values.iter_mut().zip(names) {
            codec
                .encode_into(name.expose(), value)
                .map_err(|_| Error::new(E::InvalidField))?;
        }
        Ok(Self(values))
    }
}

pub(crate) fn declaration(mut correlation: u16) -> Zeroizing<[u8; 8]> {
    let mut name = Zeroizing::new([0xf0; 8]);
    for digit in name.iter_mut().rev() {
        *digit += (correlation % 10) as u8;
        correlation /= 10;
    }
    name
}

pub(crate) fn open_request(
    correlation: u16,
    name: &Selection,
    declaration: &[u8; 8],
    options: DdmOpenOptions,
    limits: WireLimits,
) -> Result<SecretBytes> {
    let mut fields = Zeroizing::new([0; 106]);
    fields[..10].copy_from_slice(&name.0[0]);
    fields[10..12].copy_from_slice(&[0, 0x48]);
    fields[12..22].copy_from_slice(&name.0[1]);
    fields[22..24].copy_from_slice(&[0, 0x49]);
    fields[24..34].copy_from_slice(&name.0[2]);
    fields[46..52].copy_from_slice(&[0x10, 0x12, 0xf0, 0xf1, 0xf0, 0xf0]);
    // Non-SSP sequential write asks for blocked records and one NULL indicator per field.
    fields[56] = 0x20;
    fields[60] = 0x02;
    fields[80..86].copy_from_slice(&[0, 6, 0, 0, 0x3a, 0xc0]);
    fields[86..88].copy_from_slice(&options.blocking_factor().to_be_bytes());
    fields[88..94].copy_from_slice(&[0, 9, 0, 1, 0, 1]);
    fields[94..104].copy_from_slice(&name.0[3]);
    fields[104..106].copy_from_slice(&[0x7f, 0xff]);
    encode_request(
        correlation,
        false,
        0xd011,
        &[(DCLNAME, declaration), (0xd11f, &*fields)],
        limits,
    )
}

pub(crate) fn close_request(
    correlation: u16,
    declaration: &[u8; 8],
    limits: WireLimits,
) -> Result<SecretBytes> {
    encode_request(
        correlation,
        false,
        0xd004,
        &[(DCLNAME, declaration), (0xd121, &[2])],
        limits,
    )
}

/// Interpret fixed fields from the feedback object's body, after its DSS and LL/CP envelope.
pub(crate) fn open_feedback(
    data: &[u8],
    selection: &Selection,
    layout: &DdmRecordLayout,
    options: DdmOpenOptions,
    limits: WireLimits,
) -> Result<DdmMemberMetadata> {
    if data.len() < 90 {
        return Err(Error::new(E::Truncated));
    }
    let word = |offset: usize| u16::from_be_bytes([data[offset], data[offset + 1]]);
    if !matches!(data[0], 0x20 | 0x24 | 0xa0 | 0xa4)
        || data[65] & 0x84 != 0
        || data[79] & 0x80 != 0
        || data[1..11] != selection.0[0]
        || data[11..21] != selection.0[1]
        || data[21..31] != selection.0[2]
    {
        return Err(Error::new(E::UnexpectedReply));
    }
    let record_bytes = word(31);
    let stride_bytes = word(63);
    let record = usize::from(record_bytes);
    let stride = usize::from(stride_bytes);
    let map = stride
        .checked_sub(layout.column_count())
        .filter(|offset| *offset >= record)
        .ok_or(Error::new(E::InvalidLength))?;
    let host_map = usize::from(word(80));
    if record != layout.record_bytes() || (host_map != 0 && host_map != map) {
        return Err(Error::new(E::InvalidLength));
    }
    // The feedback output-buffer field is not a blocking limit in ACS (DDM F4).
    let local_rows = (limits
        .max_frame_bytes()
        .min(DSS_SEGMENT_BYTES)
        .saturating_sub(10)
        / stride) as u16;
    let block_count = options.blocking_factor().min(word(61)).min(local_rows);
    if block_count == 0 {
        return Err(Error::new(E::FrameLimit));
    }
    Ok(DdmMemberMetadata {
        record_bytes,
        stride_bytes,
        null_map_offset: map as u16,
        block_count,
        content_ccsid: word(88),
    })
}

pub(crate) struct Message {
    pub(crate) severity: u16,
    pub(crate) file_missing: bool,
}

/// Diagnostics are structurally checked and only fixed metadata leaves the examination.
pub(crate) fn message(data: &[u8], codec: StrictCodec, limits: WireLimits) -> Result<Message> {
    let mut severity = None;
    let mut file_missing = None;
    let mut text_seen = false;
    for object in DdmObjects::parse(data, usize::from(limits.max_parameters()))? {
        let bytes = object.expose_data();
        match object.code_point() {
            0x1149 => {
                let [high, low]: [u8; 2] =
                    bytes.try_into().map_err(|_| Error::new(E::InvalidLength))?;
                if severity.replace(u16::from_be_bytes([high, low])).is_some() {
                    return Err(Error::new(E::DuplicateParameter));
                }
            }
            0xd112 => {
                let mut message_id = Zeroizing::new([0; 7]);
                if bytes.len() != 7
                    || codec
                        .decode_into(bytes, &mut *message_id)
                        .map_err(|_| Error::new(E::InvalidDiagnostic))?
                        != 7
                {
                    return Err(Error::new(E::InvalidDiagnostic));
                }
                if file_missing.replace(&*message_id == b"CPF9812").is_some() {
                    return Err(Error::new(E::DuplicateParameter));
                }
            }
            0xd116 => {
                if std::mem::replace(&mut text_seen, true) {
                    return Err(Error::new(E::DuplicateParameter));
                }
                let [high, low] = *bytes
                    .first_chunk::<2>()
                    .ok_or(Error::new(E::InvalidDiagnostic))?;
                if usize::from(u16::from_be_bytes([high, low])) > bytes.len() - 2 {
                    return Err(Error::new(E::InvalidDiagnostic));
                }
            }
            _ => {}
        }
    }
    Ok(Message {
        severity: severity.ok_or(Error::new(E::MissingParameter))?,
        file_missing: file_missing.unwrap_or(false),
    })
}
