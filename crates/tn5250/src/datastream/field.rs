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
                    if is_dbcs_ccsid(ccsid) {
                        return Err(DisplayError::UnsupportedFeature(
                            UnsupportedFeature::DbcsProjection,
                        ));
                    }
                    dbcs = DbcsType::None;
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
    // The current public model ties return length to Unicode; independent non-Unicode limits await T6.
    if ccsid_value == 0 && max_return != 0 {
        return Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::FieldControl,
        ));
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
    ledger.screen.charge(R::Work, frame.fields.len())?;
    let preserve_plane = frame
        .fields
        .iter()
        .any(|f| start >= f.spec.start && start - f.spec.start < f.spec.len);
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
            ffw: Ffw::new(ffw),
            attribute,
            dbcs,
            continued: ContinuedSegment::None,
            progress,
            unicode: if ccsid_value == 0 {
                None
            } else {
                Some(UnicodeField {
                    ccsid: ccsid_value,
                    max_return_bytes: if max_return == 0 {
                        None
                    } else {
                        Some(max_return)
                    },
                })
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
        fields.push(FrameField { spec });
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
        frame.cells[at] = PhysicalCell {
            host: attribute.raw(),
            input_mdt: old_mdt,
            field_attribute: true,
            marker: Some(attribute),
            attribute,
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
        frame.cells[terminator] = PhysicalCell {
            host: attr.raw(),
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
