//! SF facts: ACS DS5250.processWriteToDisplay / FFT5250.checkNewField; 20261115-native-display-datastream F14/F25.
//! Retained fields can preserve an old length; new metadata is not reapplied to a reused definition.
use super::{
    commands::Reader,
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
    frame::{Frame, FrameField, PhysicalCell},
    limits::{DisplayLimits, Ledger},
};
use crate::{
    screen::{
        attributes::DisplayAttribute,
        error::{ScreenError, ScreenResource as R},
        field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression, SelfCheck, UnicodeField},
    },
    terminal_type::is_dbcs_ccsid,
};

/// Read all controls before changing scratch metadata, then distinguish exact reuse, forward reuse and creation.
pub(super) fn start_field(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    offset: usize,
    ccsid: u32,
) -> Result<usize, DisplayError> {
    let mut ffw = 0;
    let mut dbcs = DbcsType::None;
    let mut progress = Progression::None;
    let mut ccsid_value = 0u16;
    let mut max_return = 0u16;
    let mut self_check = None;
    if reader.peek(ledger)? >= 0x40 {
        ffw = reader.word(ledger)?;
        let mut count = 0;
        while reader.peek(ledger)? >= 0x80 {
            count = limits.checked_add(D::FieldControls, count, 1)?;
            let control = reader.word(ledger)?;
            let high = (control >> 8) as u8;
            let low = control as u8;
            match high {
                0x82 => {
                    dbcs = if is_dbcs_ccsid(ccsid) {
                        match low {
                            0 => DbcsType::Only,
                            0x20 => DbcsType::Pure,
                            0x40 => DbcsType::Either,
                            0x80 => DbcsType::Open,
                            _ => {
                                return Err(DisplayError::UnsupportedFeature(
                                    UnsupportedFeature::FieldControl,
                                ));
                            }
                        }
                    } else {
                        DbcsType::None
                    };
                }
                0x88 => {
                    progress = if low == 0 {
                        Progression::Sequential
                    } else {
                        Progression::To(usize::from(low))
                    }
                }
                0x90 => ccsid_value = (ccsid_value & 255) | (u16::from(low) << 8),
                0x91 => ccsid_value = (ccsid_value & 0xff00) | u16::from(low),
                0x92 => max_return = (max_return & 255) | (u16::from(low) << 8),
                0x93 => max_return = (max_return & 0xff00) | u16::from(low),
                0xb1 => {
                    self_check = match low {
                        0x40 => Some(SelfCheck::Mod11),
                        0xa0 => Some(SelfCheck::Mod10),
                        _ => {
                            return Err(DisplayError::UnsupportedFeature(
                                UnsupportedFeature::FieldControl,
                            ));
                        }
                    }
                }
                _ => {
                    return Err(DisplayError::UnsupportedFeature(
                        UnsupportedFeature::FieldControl,
                    ));
                }
            }
        }
    }
    let attribute = DisplayAttribute::new(reader.byte(ledger)?)
        .map_err(|_| DisplayError::InvalidField { offset })?;
    let declared = usize::from(reader.word(ledger)?);
    let start = if frame.controls.row1_col0 {
        0
    } else {
        frame
            .controls
            .write_address
            .checked_add(1)
            .ok_or(DisplayError::InvalidField { offset })?
    };
    if start >= frame.cells.len() {
        return Err(DisplayError::InvalidField { offset });
    }
    let mut preserve_plane = false;
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        let len = effective_input_len(frame, &field.spec, ledger)?;
        if start >= field.spec.start && start - field.spec.start < len {
            preserve_plane = true;
            break;
        }
    }
    let mut selected = None;
    for (id, field) in frame.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if field.spec.start == start {
            selected = Some((id, true));
            break;
        }
        if field.spec.start > start
            && matches!(
                field.spec.continued,
                ContinuedSegment::None | ContinuedSegment::First
            )
        {
            selected = Some((id, false));
            break;
        }
    }
    let actual_len = if let Some((id, exact)) = selected {
        if exact {
            frame.fields[id].spec.ffw = Ffw::new(ffw);
        }
        frame.fields[id].spec.len
    } else {
        let spec = FieldSpec {
            start,
            len: declared,
            input_len: declared,
            ffw: Ffw::new(ffw),
            attribute,
            dbcs,
            continued: ContinuedSegment::None,
            progress,
            unicode: if ccsid_value == 0 {
                None
            } else {
                Some(UnicodeField { ccsid: ccsid_value })
            },
            max_return_bytes: if max_return == 0 {
                None
            } else {
                Some(max_return)
            },
            self_check,
        };
        spec.validate_for_creation(&frame.geometry)
            .map_err(|_| DisplayError::InvalidField { offset })?;
        let count = frame
            .fields
            .len()
            .checked_add(1)
            .ok_or(DisplayError::InvalidField { offset })?;
        let cap = limits.screen.max_fields.min(600);
        if count > cap {
            return Err(ScreenError::Limit {
                resource: R::Fields,
                limit: cap,
            }
            .into());
        }
        ledger.check_retained(frame.cells.len(), count)?;
        ledger.reserve(limits.checked_product(
            D::WorkingBytes,
            count,
            size_of::<FrameField>(),
        )?)?;
        ledger.screen.charge(R::Work, count)?;
        let mut fields = Vec::with_capacity(count);
        fields.extend_from_slice(&frame.fields);
        fields.push(FrameField {
            spec,
            either_active: false,
        });
        frame.fields = fields.into_boxed_slice();
        if progress != Progression::None {
            frame.navigation.cursor_progress = true;
        }
        declared
    };
    if ffw != 0 {
        super::write::init_keyboard(frame);
    }
    ledger.screen.charge(R::Work, 2)?;
    if frame.controls.row1_col0 {
        frame.row1_default = attribute;
        frame.cells[0].marker = None;
        frame.cells[0].input_mdt = false;
        frame.cells[0].field_attribute = false;
    } else {
        let at = frame.controls.write_address;
        let old_mdt = frame.cells[at].input_mdt && preserve_plane;
        let old = frame.cells[at];
        if old.dbcs != super::frame::DbcsRole::None {
            super::text::track(frame, 0, frame.cells.len() - 1)?;
        }
        frame.cells[at] = PhysicalCell {
            host: attribute.raw(),
            unicode: old.unicode,
            translated: super::frame::Translated::Scalar(' '),
            nls: old.nls,
            dbcs: super::frame::DbcsRole::None,
            input_mdt: old_mdt,
            field_attribute: true,
            marker: Some(attribute),
            attribute,
        };
    }
    let kind = selected.map_or(dbcs, |(id, _)| frame.fields[id].spec.dbcs);
    let id = selected.map_or(frame.fields.len() - 1, |(id, _)| id);
    let initialized_len = effective_input_len(frame, &frame.fields[id].spec, ledger)?;
    let retained_start = frame.fields[id].spec.start;
    match kind {
        DbcsType::Only => {
            super::text::put_shift(frame, retained_start, 14, ledger)?;
            super::text::put_shift(frame, retained_start + initialized_len - 1, 15, ledger)?;
            super::text::set_pairs(
                frame,
                retained_start + 1,
                initialized_len.saturating_sub(2),
                ledger,
            )?;
        }
        DbcsType::Pure => {
            frame.cells[retained_start].nls = Some(super::frame::NlsMarker::Begin);
            frame.cells[retained_start + initialized_len - 1].nls =
                Some(super::frame::NlsMarker::End);
            super::text::set_pairs(frame, retained_start, initialized_len, ledger)?;
        }
        _ => (),
    }
    if start > 0 {
        frame.cells[start - 1].dbcs = match kind {
            DbcsType::Only => super::frame::DbcsRole::FieldOnly,
            DbcsType::Pure => super::frame::DbcsRole::FieldPure,
            DbcsType::Either => super::frame::DbcsRole::FieldEither,
            DbcsType::Open => super::frame::DbcsRole::FieldOpen,
            DbcsType::None => super::frame::DbcsRole::None,
        };
    }
    if start > 0 {
        let final_ffw = if let Some((id, _)) = selected {
            frame.fields[id].spec.ffw.raw()
        } else {
            ffw
        };
        if final_ffw & 0x0800 != 0 {
            frame.cells[start - 1].input_mdt = true;
        }
    }
    frame.controls.write_address = start;
    frame.controls.row1_col0 = false;
    let terminator = start
        .checked_add(actual_len)
        .ok_or(DisplayError::InvalidField { offset })?;
    if terminator < frame.cells.len()
        && !frame.cells[terminator].field_attribute
        && !frame.cells[terminator].input_mdt
    {
        let attr = DisplayAttribute::default();
        let old = frame.cells[terminator];
        if old.dbcs != super::frame::DbcsRole::None {
            super::text::track(frame, 0, frame.cells.len() - 1)?;
        }
        frame.cells[terminator] = PhysicalCell {
            host: attr.raw(),
            unicode: old.unicode,
            translated: super::frame::Translated::Scalar(' '),
            nls: old.nls,
            dbcs: super::frame::DbcsRole::None,
            input_mdt: false,
            field_attribute: true,
            marker: Some(attr),
            attribute: attr,
        };
    }
    start
        .checked_add(declared)
        .ok_or(DisplayError::InvalidField { offset })
}

/// Unicode input occupation depends on current translated slots, while declared display length remains immutable (D20).
pub(super) fn effective_input_len(
    frame: &Frame,
    spec: &FieldSpec,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    use super::frame::Translated;
    if spec.unicode.is_none() {
        return Ok(spec.len);
    }
    let mut at = spec.start;
    let mut narrow = 0;
    for _ in 0..spec.len / 2 {
        // One slot read plus a conservative bound of eight canonical-table visits.
        ledger.screen.charge(R::Work, 9)?;
        let value = frame
            .cells
            .get(at)
            .ok_or(DisplayError::InvalidFrame)?
            .translated;
        let unit = match value {
            Translated::WireUnit(unit) => unit,
            Translated::Scalar(ch) => {
                let mut units = [0; 2];
                ch.encode_utf16(&mut units)[0]
            }
        };
        if unit == 0xffff {
            at += 1;
            continue;
        }
        let width = super::unicode_width::count(unit);
        if width == 1 {
            narrow += 1;
        }
        at += width;
    }
    Ok(spec.len - narrow)
}
/// Public metadata is a bounded current projection, never a cached input-extent authority for private writes.
pub(super) fn projected_field(
    frame: &Frame,
    spec: &FieldSpec,
    ledger: &mut Ledger,
) -> Result<FieldSpec, DisplayError> {
    let mut field = *spec;
    field.input_len = effective_input_len(frame, spec, ledger)?;
    Ok(field)
}
