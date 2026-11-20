//! ACS S38PUTM and S38BUF batch layouts (DDM F4).
use super::*;
use crate::ddm::{DdmMemberMetadata, DdmRecord};

pub(crate) const BATCH_OVERHEAD: usize = 22 + 10;
pub(crate) const WRITE_WIRE_LIMIT: usize = 4 * 1024 * 1024;
pub(crate) const WRITE_FEEDBACK: u16 = 0xd402;

pub(crate) fn batch(
    correlation: u16,
    declaration: &[u8; 8],
    metadata: DdmMemberMetadata,
    rows: &[DdmRecord<'_>],
    limits: WireLimits,
) -> Result<[SecretBytes; 2]> {
    let stride = usize::from(metadata.stride_bytes());
    let body_len = rows
        .len()
        .checked_mul(stride)
        .ok_or(Error::new(E::FrameLimit))?;
    let frame_len = body_len.checked_add(10).ok_or(Error::new(E::FrameLimit))?;
    if rows.is_empty()
        || rows.len() > usize::from(metadata.block_count())
        || frame_len > limits.max_frame_bytes().min(DSS_SEGMENT_BYTES)
    {
        return Err(Error::new(E::FrameLimit));
    }
    let command = encode_request(correlation, true, 0xd013, &[(0x1136, declaration)], limits)?;
    let header = DssHeader::encode(DssKind::Object, correlation, 4 + body_len, false)?;
    let mut buffer = Zeroizing::new(allocate(frame_len)?);
    buffer.extend(header);
    buffer.extend(((4 + body_len) as u16).to_be_bytes());
    buffer.extend(0xd405_u16.to_be_bytes());
    buffer.resize(frame_len, 0);
    let map_offset = usize::from(metadata.null_map_offset());
    for (region, row) in buffer[10..].chunks_exact_mut(stride).zip(rows) {
        // The declared format and verified stride determine the separate map; padding stays zero.
        region[..row.expose_body().len()].copy_from_slice(row.expose_body());
        let end = map_offset + row.expose_null_map().len();
        region[map_offset..end].copy_from_slice(row.expose_null_map());
    }
    Ok([command, SecretBytes::new(std::mem::take(&mut *buffer))])
}
