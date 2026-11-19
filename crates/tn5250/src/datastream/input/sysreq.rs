//! PS5250 type-three Sysreq facts and distinct DS/PS format ownership: native-display-input F102–F107/D46–D49.
//! The snapshot preserves native physical information; restoration selects controls explicitly and never rewinds live DS error text.
use super::super::{
    error::{DisplayError, DisplayResource as D},
    frame::{Frame, FrameField},
    limits::{DisplayLimits, Ledger},
    transaction::{Aux, HostFormat, Transaction},
};
use crate::screen::{
    attributes::DisplayAttribute,
    error::ScreenResource as R,
    field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression},
    model::NavigationState,
};

/// A single inline snapshot owns actual physical slices and the original PS format, not an encoded save payload.
pub(in crate::datastream) struct Snapshot {
    pub(in crate::datastream) frame: Frame,
}
impl Snapshot {
    /// Inline headers are already included in DisplayState; nested clones charge only their arrays.
    pub(in crate::datastream) fn scratch(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        Ok(Self {
            frame: self.frame.scratch_contents(limits, ledger)?,
        })
    }
}
/// Open a real temporary input format without invoking host SF's keyboard/read resets.
pub(super) fn open(trial: &mut Transaction, limits: &DisplayLimits) -> Result<(), DisplayError> {
    if trial.aux.sysreq.is_some() {
        return Ok(());
    }
    if trial.aux.message.is_some() {
        super::super::control::acknowledge(
            &mut trial.frame,
            &mut trial.aux.message,
            limits,
            &mut trial.ledger,
            &mut trial.effects,
        )?;
    }
    // The local overlay keeps the live definitions and the unfinished pair (programmable-mouse F14).
    trial.frame.mouse.delayed = None;
    let bytes = trial.frame.sysreq_arrays_bytes(limits)?;
    trial
        .ledger
        .add_aux(bytes, trial.frame.physical_len(), trial.frame.fields.len())?;
    let snapshot = Snapshot {
        frame: trial.frame.copy_for_sysreq(limits, &mut trial.ledger)?,
    };
    trial.frame.controls.highlight_focus = None;
    let cols = trial.frame.geometry.cols();
    let base = (trial.frame.controls.message_row - 1)
        .checked_mul(cols)
        .ok_or(DisplayError::InvalidFrame)?;
    let end = base
        .checked_add(cols)
        .filter(|&n| n <= trial.frame.cells.len())
        .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
    limits.screen.check(R::Fields, 1)?;
    trial.ledger.reserve(size_of::<FrameField>())?;
    trial.ledger.screen.charge(R::Work, cols + 1)?;
    trial
        .frame
        .erase_grid_view(limits, &mut trial.ledger, |target| {
            (base..end).contains(&target)
        })?;
    trial.frame.cells[base..end].fill(super::super::control::blank());
    let attr = DisplayAttribute::new(0x34)?;
    trial.frame.cells[base].host = 0x34;
    trial.frame.cells[base].scrollbar = None;
    trial.frame.cells[base].translated = super::super::frame::Translated::Scalar(' ');
    trial.frame.cells[base].marker = Some(attr);
    trial.frame.cells[base].field_attribute = true;
    for cell in &mut trial.frame.cells[base..end] {
        cell.attribute = attr;
    }
    let spec = FieldSpec {
        start: base + 1,
        len: cols - 2,
        input_len: cols - 2,
        ffw: Ffw::new(0x4000),
        attribute: attr,
        dbcs: DbcsType::None,
        continued: ContinuedSegment::None,
        progress: Progression::None,
        unicode: None,
        max_return_bytes: None,
        self_check: None,
    };
    if matches!(trial.aux.host, HostFormat::Current) {
        trial.aux.host = HostFormat::Snapshot;
    }
    trial.frame.fields = vec![FrameField {
        order: 0,
        spec,
        either_active: false,
        exit_ready: false,
        word_wrap: false,
        pointer_aid: None,
        highlight: None,
    }]
    .into_boxed_slice();
    trial.frame.navigation = NavigationState::default();
    trial.frame.controls.cursor_move_input = false;
    let terminal = base + cols - 1;
    trial.frame.cells[terminal].host = 0x20;
    trial.frame.cells[terminal].scrollbar = None;
    trial.frame.cells[terminal].translated = super::super::frame::Translated::Scalar(' ');
    trial.frame.cells[terminal].marker = Some(DisplayAttribute::default());
    trial.frame.cells[terminal].field_attribute = true;
    trial.frame.cells[terminal].attribute = DisplayAttribute::default();
    trial.frame.controls.cursor = base + 1;
    trial.frame.controls.home = base + 1;
    trial.frame.controls.keyboard_locked = false;
    trial.aux.sysreq = Some(snapshot);
    trial
        .ledger
        .check_retained(trial.frame.physical_len(), trial.frame.fields.len())?;
    Ok(())
}
/// Restore PS only or perform the source's explicit DS rebind; CU/WEC can recover a source-invalid growing overlay before clearing.
pub(in crate::datastream) fn restore(
    frame: &mut Frame,
    aux: &mut Aux,
    synchronize: bool,
    recovery: bool,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<(), DisplayError> {
    let Some(saved) = aux.sysreq.as_ref() else {
        if synchronize {
            aux.synchronize(limits, ledger)?;
        }
        return Ok(());
    };
    if !recovery
        && (frame.geometry.len() > saved.frame.geometry.len()
            || saved.frame.controls.cursor >= frame.geometry.len())
    {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    super::super::text::translate(frame, ccsid, ledger)?;
    let saved = aux.sysreq.as_ref().ok_or(DisplayError::InvalidFrame)?;
    let count = frame
        .physical_len()
        .max(saved.frame.physical_len())
        .max(frame.geometry.len());
    let old_aux = aux.bytes(limits)?;
    let snapshot = aux.sysreq.take().ok_or(DisplayError::InvalidFrame)?;
    let mut saved = snapshot.frame;
    // Any capacity newly visited by the host remains current; snapshot-owned prefix information is restored whole.
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        count,
        size_of::<super::super::frame::PhysicalCell>(),
    )?)?;
    ledger.screen.charge(R::Work, count)?;
    let active = frame.geometry.len();
    let mut cells = Vec::with_capacity(active);
    let mut inactive = Vec::with_capacity(count - active);
    for at in 0..count {
        let cell = if at < saved.physical_len() {
            saved.physical(at)?
        } else {
            frame.physical(at)?
        };
        if at < active {
            cells.push(cell);
        } else {
            inactive.push(cell);
        }
    }
    if synchronize {
        aux.host = HostFormat::Current;
    } else {
        aux.host = match std::mem::take(&mut aux.host) {
            HostFormat::Current => HostFormat::Detached(frame.take_format()),
            HostFormat::Snapshot => HostFormat::Current,
            host @ HostFormat::Detached(_) => host,
        };
    }
    frame.cells = cells.into_boxed_slice();
    frame.inactive = inactive.into_boxed_slice();
    frame.put_format(saved.take_format());
    frame.controls.home = saved.controls.home;
    frame.controls.cursor = saved.controls.cursor;
    frame.controls.highlight_focus = saved.controls.highlight_focus.filter(|focus| {
        focus.anchor < active && (!focus.hide_cursor || focus.field_start < active)
    });
    frame.controls.insert_mode = saved.controls.insert_mode;
    frame.controls.keyboard_locked = saved.controls.keyboard_locked;
    frame.controls.master_mdt |= saved.controls.master_mdt;
    // Current actual translation was resolved before restoring the canonical prefix; retained tail values are no cache.
    frame.dirty = None;
    let new_aux = aux.bytes(limits)?;
    if old_aux >= new_aux {
        ledger.remove_aux(old_aux - new_aux)?;
    } else {
        ledger.add_aux(new_aux - old_aux, frame.physical_len(), frame.fields.len())?;
    }
    frame.restore_grid_view(saved.grid, saved.geometry, limits, ledger)?;
    ledger.check_retained(frame.physical_len(), frame.fields.len())?;
    Ok(())
}
/// Enter consumes the current PS first field's Host bytes, which may have been replaced by network restore.
pub(super) fn enter(
    trial: &mut Transaction,
    limits: &DisplayLimits,
    ccsid: u32,
) -> Result<(), DisplayError> {
    let field = trial
        .frame
        .fields
        .first()
        .ok_or(DisplayError::ReplyCapacity)?;
    let count = field
        .spec
        .max_return_bytes
        .filter(|&n| n != 0)
        .map_or(field.spec.len, usize::from);
    if count > field.spec.len {
        return Err(DisplayError::ReplyCapacity);
    }
    let start = field.spec.start;
    let mut length = count;
    while length > 0 {
        trial.ledger.screen.charge(R::Work, 1)?;
        if trial.frame.physical(start + length - 1)?.host != 0 {
            break;
        }
        length -= 1;
    }
    trial.ledger.reserve(length)?;
    trial.ledger.screen.charge(R::Work, length)?;
    let mut body = Vec::with_capacity(length);
    for at in start..start + length {
        let byte = trial.frame.physical(at)?.host;
        body.push(if byte == 0 { 0x40 } else { byte });
    }
    super::aid::header(trial, 4, &body, limits)?;
    restore(
        &mut trial.frame,
        &mut trial.aux,
        true,
        false,
        limits,
        &mut trial.ledger,
        ccsid,
    )?;
    super::super::write::finalize(&mut trial.frame, &mut trial.ledger)
}
