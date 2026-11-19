//! DBCS continuation uses the width written and the source bytes consumed as separate quantities
//! (ACS ENPTUI5250::processWriteData, continued-format F7/F8/F13).

use super::chain;
use crate::{
    datastream::{
        control,
        error::{DisplayError, DisplayResource as D},
        field::host_byte_capacity,
        frame::Frame,
        limits::Ledger,
        structured::WRITE_DATA_LENGTH,
        write,
    },
    screen::{error::ScreenResource as R, field::ContinuedSegment},
    terminal_type::is_dbcs_ccsid,
};

struct Chunk<'a> {
    start: usize,
    body: &'a [u8],
    width: usize,
    reopen: bool,
    close: bool,
}

impl<'a> Chunk<'a> {
    fn plan(
        start: usize,
        capacity: usize,
        rest: &'a [u8],
        dbcs: bool,
        reopen: bool,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let shift = usize::from(reopen);
        let width = capacity.min(rest.len().saturating_add(shift));
        let data = &rest[..width - shift];
        let mut consumed = data.len();
        let mut close = false;
        if dbcs {
            let mut shifted = reopen;
            let mut lead = false;
            for (index, &byte) in data.iter().enumerate() {
                ledger.screen.charge(R::Work, 1)?;
                let available = data.len() - index;
                match byte {
                    14 if available <= 3 => {
                        consumed = index;
                        break;
                    }
                    14 => shifted = true,
                    15 => shifted = false,
                    _ if shifted => {
                        lead = !lead;
                        if !lead && matches!(available, 2 | 3) && data[index + 1] != 15 {
                            consumed = index + 1;
                            close = true;
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(Self {
            start,
            body: &data[..consumed],
            width,
            reopen,
            close,
        })
    }

    fn write(
        &self,
        frame: &mut Frame,
        scratch: &mut Vec<u8>,
        ledger: &mut Ledger,
        ccsid: u32,
        offset: usize,
    ) -> Result<(), DisplayError> {
        frame.controls.write_address = self.start;
        frame.controls.row1_col0 = false;
        if self.body.len() == self.width {
            return write::host_bytes(frame, self.body, ledger, ccsid, offset);
        }
        ledger.screen.charge(R::Work, self.width)?;
        scratch.clear();
        if self.reopen {
            scratch.push(14);
        }
        scratch.extend_from_slice(self.body);
        if self.close {
            scratch.push(15);
        }
        scratch.resize(self.width, 0);
        write::host_bytes(frame, scratch, ledger, ccsid, offset)
    }
}

/// Reserve the plan and its largest temporary chunk before erasing any segment or editing the SBA.
pub(in crate::datastream) fn ebcdic(
    frame: &mut Frame,
    id: usize,
    data: &[u8],
    ccsid: u32,
    offset: usize,
    ledger: &mut Ledger,
) -> Result<Option<u32>, DisplayError> {
    let chain = chain(&frame.fields, id, ledger)?;
    let limits = ledger.limits();
    ledger.reserve(limits.checked_product(D::WorkingBytes, chain.len(), size_of::<Chunk>())?)?;
    let mut plan = Vec::with_capacity(chain.len());
    let dbcs = is_dbcs_ccsid(ccsid);
    let mut rest = data;
    let mut reopen = false;
    let mut scratch_width = 0;
    for field in &frame.fields[chain] {
        ledger.screen.charge(R::Work, 1)?;
        let spec = field.spec;
        if spec.continued == ContinuedSegment::None {
            continue;
        }
        let Some(capacity) = host_byte_capacity(spec) else {
            return Ok(Some(WRITE_DATA_LENGTH));
        };
        // A return-length override controls allocation but must not claim the next
        // physical field's cells (wrap-and-unicode F5/F6).
        let capacity = capacity.min(spec.len);
        let chunk = Chunk::plan(spec.start, capacity, rest, dbcs, reopen, ledger)?;
        if chunk.width > frame.cells.len().saturating_sub(spec.start) {
            return Err(DisplayError::InvalidAddress { offset });
        }
        if chunk.body.len() != chunk.width {
            scratch_width = scratch_width.max(chunk.width);
        }
        rest = &rest[chunk.body.len()..];
        reopen = chunk.close;
        plan.push(chunk);
    }
    // An ACS decoder can treat excess bytes as a following WTD order. The bounded WDSF owns them.
    if !rest.is_empty() || reopen {
        return Ok(Some(WRITE_DATA_LENGTH));
    }
    ledger.reserve(scratch_width)?;
    let mut scratch = Vec::with_capacity(scratch_width);
    let sba = frame.controls.write_address;
    let default = frame.controls.row1_col0;
    control::erase_one(
        frame,
        id,
        frame.fields[id].spec.ffw.modified(),
        ccsid,
        ledger,
    )?;
    for chunk in plan {
        chunk.write(frame, &mut scratch, ledger, ccsid, offset)?;
    }
    frame.controls.write_address = sba;
    frame.controls.row1_col0 = default;
    Ok(None)
}
