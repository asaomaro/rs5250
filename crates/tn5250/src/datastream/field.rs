//! SF/restore facts: ACS DS5250.processWriteToDisplay / FFT5250.checkNewField/setRestoredFFT; native-display-datastream F14/F25/F61/D35.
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
        field::{
            ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression, SelfCheck, Shift, UnicodeField,
        },
    },
    terminal_type::is_dbcs_ccsid,
};

pub(super) const FIELD_DEFINITION_SENSE: u32 = 0x10050125;

/// None is a rejected new continuation definition; the completed WTD prefix remains available.
pub(super) fn start_field(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    offset: usize,
    ccsid: u32,
) -> Result<Option<usize>, DisplayError> {
    let mut ffw = 0;
    let mut dbcs = DbcsType::None;
    let mut progress = Progression::None;
    let mut ccsid_value = 0u16;
    let mut max_return = 0u16;
    let mut self_check = None;
    let mut continuation = None;
    let mut word_wrap = false;
    let mut pointer_aid = None;
    let mut highlight = None;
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
                0x86 if low == 0x80 => word_wrap = true,
                0x86 => continuation = Some(low),
                0x88 => {
                    progress = if low == 0 {
                        Progression::Sequential
                    } else {
                        Progression::To(usize::from(low))
                    }
                }
                0x89 => highlight = Some(super::highlight::Highlight::from_operand(low)?),
                // Zero is an unused FCW and does not erase an earlier nonzero byte (programmable-mouse F8).
                0x8a => {
                    if let Some(aid) = std::num::NonZeroU8::new(low) {
                        pointer_aid = Some(aid);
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
        let continued = match continuation {
            None => ContinuedSegment::None,
            Some(1) => ContinuedSegment::First,
            Some(3) => ContinuedSegment::Middle,
            Some(2) => ContinuedSegment::Last,
            Some(_) => return Ok(None),
        };
        let mut spec = FieldSpec {
            start,
            len: declared,
            input_len: declared,
            ffw: Ffw::new(ffw),
            attribute,
            dbcs,
            continued,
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
        let mut either_active = false;
        if continued == ContinuedSegment::None {
            // Field5250 checks incompatible flags before dropping Wrap on single-row fields (wrap-and-unicode F1).
            if word_wrap
                && (matches!(
                    spec.ffw.shift(),
                    Shift::SignedNumeric | Shift::Io | Shift::NumericOnly | Shift::DigitsOnly
                ) || spec.ffw.dup_enabled()
                    || matches!(spec.ffw.adjust(), 5..=7)
                    || spec.self_check.is_some())
            {
                return Ok(None);
            }
            spec.validate_for_creation(&frame.geometry)
                .map_err(|_| DisplayError::InvalidField { offset })?;
            word_wrap &= start % frame.geometry.cols() + declared > frame.geometry.cols();
        } else {
            if spec.validate_for_creation(&frame.geometry).is_err()
                || spec.ffw.shift() == Shift::SignedNumeric
                || matches!(spec.ffw.adjust(), 5..=7)
                || spec.self_check.is_some()
                || frame.continuation_orphaned
            {
                return Ok(None);
            }
            let head = super::continued::open_head(&frame.fields, ledger)?;
            match (continued, head) {
                (ContinuedSegment::First, None) => {}
                (ContinuedSegment::Middle | ContinuedSegment::Last, Some(head)) => {
                    spec.ffw = head.spec.ffw;
                    spec.dbcs = head.spec.dbcs;
                    spec.progress = head.spec.progress;
                    either_active = head.either_active;
                    word_wrap = head.word_wrap;
                }
                _ => return Ok(None),
            }
        }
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
        ledger.check_retained(frame.physical_len(), count)?;
        ledger.reserve(limits.checked_product(
            D::WorkingBytes,
            count,
            size_of::<FrameField>(),
        )?)?;
        ledger.screen.charge(R::Work, count)?;
        let mut fields = Vec::with_capacity(count);
        fields.extend_from_slice(&frame.fields);
        fields.push(FrameField {
            order: frame.next_format_order()?,
            spec,
            either_active,
            exit_ready: false,
            word_wrap,
            pointer_aid,
            highlight: highlight.filter(|highlight| highlight.valid_for(spec)),
        });
        frame.fields = fields.into_boxed_slice();
        if spec.progress != Progression::None {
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
        set_marker(
            frame,
            frame.controls.write_address,
            attribute.raw(),
            preserve_plane,
            ledger,
        )?;
    }
    let id = selected.map_or(frame.fields.len() - 1, |(id, _)| id);
    let kind = frame.fields[id].spec.dbcs;
    initialize_dbcs(frame, id, ledger)?;
    if start > 0 {
        frame.cells[start - 1].dbcs = field_role(kind);
    }
    if start > 0 {
        let final_ffw = frame.fields[id].spec.ffw.raw();
        if final_ffw & 0x0800 != 0 {
            frame.cells[start - 1].input_mdt = true;
            frame.controls.master_mdt = true;
            if frame.fields[id].spec.ffw.requires_exit() {
                frame.fields[id].exit_ready = true;
            }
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
        set_marker(
            frame,
            terminator,
            DisplayAttribute::default().raw(),
            false,
            ledger,
        )?;
    }
    start
        .checked_add(declared)
        .map(Some)
        .ok_or(DisplayError::InvalidField { offset })
}

/// Field5250::getLength uses the nonzero maximum return length as a signed short.
pub(super) fn host_byte_capacity(spec: FieldSpec) -> Option<usize> {
    spec.max_return_bytes
        .map_or(Some(spec.len), |size| usize::try_from(size as i16).ok())
}

/// Unicode input occupation depends on current translated slots, while declared display length remains immutable (D20).
pub(super) fn effective_input_len(
    frame: &Frame,
    spec: &FieldSpec,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    effective_input_len_from(
        spec,
        |at| frame.physical(at).ok().map(|c| c.translated),
        ledger,
    )
}
/// Editing checks a proposed bounded slice through this same kernel before committing its cells.
pub(super) fn effective_input_len_from(
    spec: &FieldSpec,
    mut translated: impl FnMut(usize) -> Option<super::frame::Translated>,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    use super::frame::Translated;
    if spec.unicode.is_none() {
        return Ok(spec.len);
    }
    let mut at = spec.start;
    let mut narrow = 0;
    let mut remaining = spec.len / 2;
    while remaining > 0 {
        // Full native ScalarTwo carries two UTF16 units in two physical cells (native-display-input D25).
        ledger.screen.charge(R::Work, 9)?;
        let value = translated(at).ok_or(DisplayError::InvalidFrame)?;
        if let Translated::Scalar(ch) = value
            && ch.len_utf16() == 2
        {
            if remaining >= 2 {
                narrow += 2;
            }
            remaining = remaining.saturating_sub(2);
            at = at.checked_add(2).ok_or(DisplayError::InvalidFrame)?;
            continue;
        }
        remaining -= 1;
        let unit = match value {
            Translated::WireUnit(unit) => unit,
            Translated::Scalar(ch) => ch as u16,
        };
        // Only a true received filler has this exception; ScalarFFFF is a meaningful value.
        if matches!(value, Translated::WireUnit(0xffff)) {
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

/// Attribute delimiters carry a flag even when their retained host byte is not an attribute code (restoreFFT D35).
fn set_marker(
    frame: &mut Frame,
    at: usize,
    host: u8,
    preserve_mdt: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let old = frame.physical(at)?;
    ledger.screen.charge(R::Work, 1)?;
    if old.dbcs != super::frame::DbcsRole::None {
        super::text::track(frame, 0, frame.cells.len() - 1)?;
    }
    let marker = DisplayAttribute::new(host).ok();
    *frame.physical_mut(at)? = PhysicalCell {
        host,
        scrollbar: None,
        unicode: old.unicode,
        translated: super::frame::Translated::Scalar(' '),
        nls: old.nls,
        dbcs: super::frame::DbcsRole::None,
        input_mdt: preserve_mdt && old.input_mdt,
        field_attribute: true,
        marker,
        attribute: marker.unwrap_or(old.attribute),
    };
    Ok(())
}
/// SF and restored FFT use the same retained field's current input extent, never the incoming declaration.
fn initialize_dbcs(frame: &mut Frame, id: usize, ledger: &mut Ledger) -> Result<(), DisplayError> {
    let field = frame.fields[id].spec;
    let len = effective_input_len(frame, &field, ledger)?;
    match field.dbcs {
        DbcsType::Only => {
            super::text::put_shift(frame, field.start, 14, ledger)?;
            super::text::put_shift(frame, field.start + len - 1, 15, ledger)?;
            super::text::set_pairs(frame, field.start + 1, len.saturating_sub(2), ledger)?;
        }
        DbcsType::Pure => {
            ledger.screen.charge(R::Work, 2)?;
            frame.physical_mut(field.start)?.nls = Some(super::frame::NlsMarker::Begin);
            frame.physical_mut(field.start + len - 1)?.nls = Some(super::frame::NlsMarker::End);
            super::text::set_pairs(frame, field.start, len, ledger)?;
        }
        _ => (),
    }
    Ok(())
}
/// A marker identifies field form independently of its current pair or shift occupation.
fn field_role(kind: DbcsType) -> super::frame::DbcsRole {
    use super::frame::DbcsRole as Role;
    match kind {
        DbcsType::Only => Role::FieldOnly,
        DbcsType::Pure => Role::FieldPure,
        DbcsType::Either => Role::FieldEither,
        DbcsType::Open => Role::FieldOpen,
        DbcsType::None => Role::None,
    }
}
/// Restoring a global format table is an operation on all fields, including fields outside a partial physical snapshot.
pub(super) fn restore_fields(frame: &mut Frame, ledger: &mut Ledger) -> Result<(), DisplayError> {
    for id in 0..frame.fields.len() {
        ledger.screen.charge(R::Work, 1)?;
        let spec = frame.fields[id].spec;
        if spec.start == 0 {
            if frame.cells[0].field_attribute
                || frame.cells[0].input_mdt
                || frame.cells[0].marker.is_some()
            {
                frame.cells[0].marker = None;
                frame.cells[0].field_attribute = false;
                frame.cells[0].input_mdt = false;
            }
        } else {
            let at = spec.start - 1;
            set_marker(frame, at, frame.physical(at)?.host, true, ledger)?;
            frame.physical_mut(at)?.dbcs = field_role(spec.dbcs);
            if spec.ffw.raw() & 0x0800 != 0 {
                frame.physical_mut(at)?.input_mdt = true;
                frame.controls.master_mdt = true;
            }
        }
        initialize_dbcs(frame, id, ledger)?;
        let length = spec.max_return_bytes.map_or(spec.len, usize::from);
        let target = spec
            .start
            .checked_add(length)
            .ok_or(DisplayError::InvalidFrame)?;
        if target < frame.cells.len()
            && !frame.cells[target].field_attribute
            && !frame.cells[target].input_mdt
            && frame.cells[target].marker.is_none()
        {
            let mut occupied = false;
            for field in &frame.fields {
                ledger.screen.charge(R::Work, 1)?;
                let len = effective_input_len(frame, &field.spec, ledger)?;
                if target + 1 >= field.spec.start && target + 1 - field.spec.start < len {
                    occupied = true;
                    break;
                }
            }
            if !occupied {
                set_marker(
                    frame,
                    target,
                    DisplayAttribute::default().raw(),
                    false,
                    ledger,
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod restore_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, DisplayState},
        terminal_type::ScreenSize,
    };
    /// A direct native field declaration avoids encoding one implementation's expected answer into a source fixture.
    fn spec(start: usize, len: usize) -> FieldSpec {
        FieldSpec {
            start,
            len,
            input_len: len,
            ffw: Ffw::new(0x4000),
            attribute: DisplayAttribute::default(),
            dbcs: DbcsType::None,
            continued: ContinuedSegment::None,
            progress: Progression::None,
            unicode: None,
            max_return_bytes: None,
            self_check: None,
        }
    }
    /// Restored max-return controls only the terminator position, while existing low MDT survives an unmodified saved FFW.
    #[test]
    fn restored_terminators_use_return_length_and_preserve_independent_mdt() {
        let limits = DisplayLimits::default();
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let mut field = spec(10, 6);
        field.max_return_bytes = Some(12);
        state.frame.fields = vec![FrameField {
            order: 0,
            spec: field,
            either_active: false,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
        }]
        .into_boxed_slice();
        state.frame.cells[9].input_mdt = true;
        let mut l = Ledger::new(limits, 0).unwrap();
        restore_fields(&mut state.frame, &mut l).unwrap();
        assert!(state.frame.cells[9].input_mdt && state.frame.cells[9].field_attribute);
        assert_eq!(state.frame.cells[9].host, 0);
        assert!(state.frame.cells[9].marker.is_none());
        assert!(state.frame.cells[16].marker.is_none());
        assert_eq!(state.frame.cells[22].host, 32);
        assert!(state.frame.cells[22].marker.is_some());
    }
    /// A following field or existing physical delimiter suppresses a default terminator even when the host byte is zero.
    #[test]
    fn restored_terminator_does_not_overwrite_adjacent_field_or_existing_physical_flag() {
        let limits = DisplayLimits::default();
        for flag in [false, true] {
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 939,
                    alternate: ScreenSize::Size24x80,
                },
                limits,
            )
            .unwrap();
            let mut fields = vec![FrameField {
                order: 0,
                spec: spec(10, 6),
                either_active: false,
                exit_ready: false,
                word_wrap: false,
                pointer_aid: None,
                highlight: None,
            }];
            if flag {
                state.frame.cells[16].field_attribute = true;
            } else {
                fields.push(FrameField {
                    order: 0,
                    spec: spec(17, 2),
                    either_active: false,
                    exit_ready: false,
                    word_wrap: false,
                    pointer_aid: None,
                    highlight: None,
                });
            }
            state.frame.fields = fields.into_boxed_slice();
            let mut l = Ledger::new(limits, 0).unwrap();
            restore_fields(&mut state.frame, &mut l).unwrap();
            assert_eq!(state.frame.cells[16].host, 0);
            assert!(state.frame.cells[16].marker.is_none());
        }
    }
    /// Start-zero is a real special case: no underflowed marker/MDT or guessed host attribute is inserted.
    #[test]
    fn restored_start_zero_clears_only_physical_flags_and_preserves_saved_row_default() {
        let limits = DisplayLimits::default();
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let attr = DisplayAttribute::new(39).unwrap();
        state.frame.row1_default = attr;
        state.frame.cells[0].host = 39;
        state.frame.cells[0].marker = Some(attr);
        state.frame.cells[0].field_attribute = true;
        state.frame.cells[0].input_mdt = true;
        let mut field = spec(0, 4);
        field.ffw = Ffw::new(0x4800);
        state.frame.fields = vec![FrameField {
            order: 0,
            spec: field,
            either_active: false,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
        }]
        .into_boxed_slice();
        let mut l = Ledger::new(limits, 0).unwrap();
        restore_fields(&mut state.frame, &mut l).unwrap();
        assert_eq!(state.frame.cells[0].host, 39);
        assert!(
            !state.frame.cells[0].field_attribute
                && !state.frame.cells[0].input_mdt
                && state.frame.cells[0].marker.is_none()
        );
        assert!(state.frame.row1_default.non_display());
    }
}
