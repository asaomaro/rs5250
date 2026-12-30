//! DS5250 WCC/clear/roll/read and PS5250 message-save/ack facts, 20261115-native-display-datastream research F16–F18/F32–F36.
//! All operations run on a private scratch with one ledger; source waits become cooperative progress.
use super::{
    DisplayConfig,
    commands::Reader,
    effects::{Effect, Effects},
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
    frame::{Frame, PhysicalCell},
    limits::{DisplayLimits, Ledger},
    write,
};
use crate::{
    screen::{
        attributes::DisplayAttribute,
        error::ScreenResource as R,
        field::Ffw,
        geometry::Geometry,
        grid::{GRID_PLACEMENTS, GridCell},
    },
    terminal_type::ScreenSize,
};

/// One command borrows the same scratch owner and ledger; nested helpers never create fresh budgets.
pub(super) struct Context<'a> {
    pub(super) frame: &'a mut Frame,
    pub(super) aux: &'a mut super::transaction::Aux,
    pub(super) config: DisplayConfig,
    pub(super) limits: &'a DisplayLimits,
    pub(super) ledger: &'a mut Ledger,
    pub(super) effects: &'a mut Effects,
}

/// The host error identifier outlives the visible message row; neither diagnostics nor native save payloads expose these bytes (input F96/D43).
#[derive(Clone, Copy, Default)]
pub(super) struct ErrorText([u8; 4]);
impl std::fmt::Debug for ErrorText {
    /// Error identifiers are private host contents, including when a later transaction fails.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ErrorText([redacted])")
    }
}
impl ErrorText {
    /// Capture only the WEC bytes actually consumed by its parser; absent digits are zero and the next command is never borrowed.
    fn capture(&mut self, owned: &[u8], ledger: &mut Ledger) -> Result<(), DisplayError> {
        ledger.screen.charge(R::Work, 8)?;
        let mut start = usize::from(owned.first() == Some(&0x13)) * 3;
        if owned
            .get(start)
            .is_some_and(|byte| (0x20..=0x3f).contains(byte))
        {
            start += 1;
        }
        let Some(first) = owned.get(start) else {
            return Ok(());
        };
        if *first == 4 {
            return Ok(());
        }
        let mut value = [0; 4];
        let length = (owned.len() - start).min(4);
        value[..length].copy_from_slice(&owned[start..start + length]);
        self.0 = value;
        Ok(())
    }
    /// Help uses the low nibbles of the captured identifier; this explicit wire method does not participate in Debug.
    pub(super) fn packed(self) -> [u8; 2] {
        [
            (self.0[0] & 15) << 4 | (self.0[1] & 15),
            (self.0[2] & 15) << 4 | (self.0[3] & 15),
        ]
    }
}
/// WEC saves one physical span and the edges presented there, with the old home and pending read.
pub(super) struct SavedMessage {
    pub(super) position: usize,
    pub(super) cells: Box<[PhysicalCell]>,
    grid: Box<[(usize, GridCell)]>,
    home: usize,
    pending_read: u8,
}
impl SavedMessage {
    fn capture(
        frame: &Frame,
        position: usize,
        pending_read: u8,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let cols = frame.geometry.cols();
        let end = position + cols;
        // Only the previous row and preceding column can own an edge displayed in this span.
        let first_owner = position.saturating_sub(cols);
        let visible = frame.visible_grid();
        let owners = visible.get(first_owner..end).unwrap_or_default();
        ledger.screen.charge(
            R::Work,
            limits
                .screen
                .checked_product(R::Work, owners.len(), 2 * GRID_PLACEMENTS.len())?,
        )?;
        let entries = owners.iter().enumerate().filter_map(|(offset, cell)| {
            let owner = first_owner + offset;
            let cell = cell.select_visible(owner, frame.geometry, |target| {
                (position..end).contains(&target)
            });
            (!cell.is_empty()).then_some((owner, cell))
        });
        let grid_cells = entries.clone().count();
        let bytes = Self::storage_bytes(limits, D::RetainedBytes, cols, grid_cells)?;
        ledger.add_aux(bytes, frame.physical_len(), frame.fields.len())?;
        ledger.reserve(bytes)?;
        ledger.screen.charge(R::Work, cols)?;
        let mut grid = Vec::with_capacity(grid_cells);
        grid.extend(entries);
        Ok(Self {
            position,
            cells: frame.cells[position..end].into(),
            grid: grid.into_boxed_slice(),
            home: frame.controls.home,
            pending_read,
        })
    }

    /// Message arrays are independently cloned for ack rollback; scalar headers live inside DisplayState.
    pub(super) fn scratch(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let bytes =
            Self::storage_bytes(limits, D::WorkingBytes, self.cells.len(), self.grid.len())?;
        ledger.reserve(bytes)?;
        ledger
            .screen
            .charge(R::Work, self.cells.len() + self.grid.len())?;
        Ok(Self {
            position: self.position,
            cells: self.cells.to_vec().into_boxed_slice(),
            grid: self.grid.clone(),
            home: self.home,
            pending_read: self.pending_read,
        })
    }
    /// Logical ownership excludes allocator overhead and is counted once per retained message.
    pub(super) fn bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        Self::storage_bytes(limits, D::RetainedBytes, self.cells.len(), self.grid.len())
    }

    fn storage_bytes(
        limits: &DisplayLimits,
        resource: D,
        cells: usize,
        grid: usize,
    ) -> Result<usize, DisplayError> {
        let cells = limits.checked_product(resource, cells, size_of::<PhysicalCell>())?;
        let grid = limits.checked_product(resource, grid, size_of::<(usize, GridCell)>())?;
        limits.checked_add(resource, cells, grid)
    }
}
/// FFW and physical MDT bits can differ after overwrites/reuse; reset follows physical truth.
fn reset_mdt(frame: &mut Frame, all: bool, ledger: &mut Ledger) -> Result<(), DisplayError> {
    if frame.fields.is_empty()
        && frame.selections.fields.is_empty()
        && frame.selections.scrollbars.is_empty()
    {
        return Ok(());
    }
    frame.controls.master_mdt = false;
    ledger
        .screen
        .charge(R::Work, frame.selections.fields.len())?;
    // The dedicated FFT entries behave as bypass records for WCC (scrollbar F12/F17).
    for field in &mut frame.selections.fields {
        field.mdt = false;
        field.scrollbar_mdt &= !all;
        frame.controls.master_mdt |= field.scrollbar_mdt;
    }
    ledger
        .screen
        .charge(R::Work, frame.selections.scrollbars.len())?;
    for bar in &mut frame.selections.scrollbars {
        bar.mdt &= !all;
        frame.controls.master_mdt |= bar.mdt;
    }
    // Restored global fields may live in the visited inactive tail (native-display-input D48/D51).
    for id in 0..frame.fields.len() {
        ledger.screen.charge(R::Work, 1)?;
        let spec = frame.fields[id].spec;
        if all || !spec.ffw.bypass() {
            let at = spec.start.saturating_sub(1);
            let cell = frame.physical_mut(at)?;
            if cell.input_mdt {
                cell.input_mdt = false;
                frame.fields[id].spec.ffw = Ffw::new(spec.ffw.raw() & !0x0800);
            }
        }
        frame.controls.master_mdt |= frame.fields[id].spec.ffw.modified();
    }
    Ok(())
}

/// Erasing sets metadata MDT, but only a false-to-true transition repairs the physical bit for start>0.
fn erase_fields(
    frame: &mut Frame,
    only_mdt: bool,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    for id in 0..frame.fields.len() {
        ledger.screen.charge(R::Work, 1)?;
        if super::continued::read_owner(&frame.fields[id])
            && !frame.fields[id].spec.ffw.bypass()
            && (!only_mdt || frame.fields[id].spec.ffw.modified())
        {
            erase_one(frame, id, true, ccsid, ledger)?;
        }
    }
    Ok(())
}
/// Erase from the addressed segment onward. WCC passes the head; D9/54 can pass a later segment.
pub(super) fn erase_one(
    frame: &mut Frame,
    id: usize,
    modified: bool,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use crate::screen::field::{ContinuedSegment, DbcsType};

    let spec = frame.fields[id].spec;
    if spec.ffw.bypass() {
        return Ok(());
    }
    let shifted = spec.dbcs == DbcsType::Only
        || (spec.dbcs == DbcsType::Either && frame.fields[id].either_active);
    let keep_dbcs = shifted || spec.dbcs == DbcsType::Pure;
    erase_segment(frame, id, shifted, keep_dbcs, false, ledger)?;
    if spec.continued == ContinuedSegment::None {
        if modified {
            frame.controls.master_mdt = true;
            if !spec.ffw.modified() && spec.start > 0 {
                frame.physical_mut(spec.start - 1)?.input_mdt = true;
            }
            frame.fields[id].spec.ffw = Ffw::new(spec.ffw.raw() | 0x0800);
        }
        return Ok(());
    }

    // ACS eraseField_Work clears later DBCS roles only for DBCS sessions (continued-format F17).
    let keep_tail_dbcs = keep_dbcs || !crate::terminal_type::is_dbcs_ccsid(ccsid);
    let chain = super::continued::chain(&frame.fields, id, ledger)?;
    for next in id + 1..chain.end {
        ledger.screen.charge(R::Work, 1)?;
        if frame.fields[next].spec.continued != ContinuedSegment::None {
            erase_segment(frame, next, shifted, keep_tail_dbcs, true, ledger)?;
        }
    }
    if modified {
        frame.controls.master_mdt = true;
        let head = frame.fields[chain.start].spec;
        if (chain.start != id || !head.ffw.modified()) && head.start > 0 {
            frame.physical_mut(head.start - 1)?.input_mdt = true;
        }
        for entry in &mut frame.fields[chain] {
            ledger.screen.charge(R::Work, 1)?;
            if entry.spec.continued != ContinuedSegment::None {
                entry.spec.ffw = Ffw::new(entry.spec.ffw.raw() | 0x0800);
            }
        }
    }
    Ok(())
}

/// PS5250::eraseField_Work retains physical flags in subsequent segments while clearing their text.
fn erase_segment(
    frame: &mut Frame,
    id: usize,
    shifted: bool,
    keep_dbcs: bool,
    continuation_tail: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let spec = frame.fields[id].spec;
    let len = super::field::effective_input_len(frame, &spec, ledger)?;
    let (start, end) = if shifted {
        (spec.start + 1, spec.start + len - 1)
    } else {
        (spec.start, spec.start + len)
    };
    ledger.screen.charge(R::Work, end.saturating_sub(start))?;
    for at in start..end {
        let old = frame.physical(at)?;
        let mut cell = blank();
        cell.unicode = old.unicode;
        cell.nls = old.nls;
        if keep_dbcs {
            cell.dbcs = old.dbcs;
        }
        if continuation_tail {
            cell.input_mdt = old.input_mdt;
            cell.field_attribute = old.field_attribute;
        }
        *frame.physical_mut(at)? = cell;
    }
    Ok(())
}
/// Ordinary clear cells carry no rendering marker or residual FieldPlane state.
pub(super) fn blank() -> PhysicalCell {
    PhysicalCell {
        host: 0,
        scrollbar: None,
        unicode: None,
        nls: None,
        dbcs: super::frame::DbcsRole::None,
        translated: super::frame::Translated::WireUnit(0),
        marker: None,
        attribute: DisplayAttribute::default(),
        input_mdt: false,
        field_attribute: false,
    }
}
/// WCC1's group semantics intentionally differ from initKeyboard's broader state reset.
pub(super) fn wcc1(
    frame: &mut Frame,
    byte: u8,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    frame.controls.keyboard_changed = true;
    match byte >> 5 {
        0 => frame.controls.keyboard_changed = false,
        1 => (),
        2 => reset_mdt(frame, false, ledger)?,
        3 => reset_mdt(frame, true, ledger)?,
        4 => erase_fields(frame, true, ccsid, ledger)?,
        5 => {
            erase_fields(frame, false, ccsid, ledger)?;
            reset_mdt(frame, false, ledger)?;
        }
        6 => {
            erase_fields(frame, true, ccsid, ledger)?;
            reset_mdt(frame, false, ledger)?;
        }
        _ => {
            erase_fields(frame, false, ccsid, ledger)?;
            reset_mdt(frame, true, ledger)?;
        }
    }
    if byte >> 5 != 0 {
        frame.controls.keyboard_locked = true;
        frame.controls.set_pending_aid(0, None);
    }
    Ok(())
}
/// WCC effects remain deferred while a following WTD is blocked; they flush only at command-stream completion.
pub(super) fn finish(
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
) -> Result<(), DisplayError> {
    if !frame.controls.preprocessed {
        return Ok(());
    }
    let bits = frame.controls.pending_cc2;
    if bits & 8 != 0 && !frame.controls.error_mode {
        frame.controls.unlock_pending = true;
    }
    if bits & 2 != 0 {
        frame.controls.message_waiting = false;
        effects.push(Effect::MessageWaiting(false), limits, ledger)?;
    }
    if bits & 1 != 0 {
        frame.controls.message_waiting = true;
        effects.push(Effect::MessageWaiting(true), limits, ledger)?;
    }
    // DS5250::processWCC2 publishes the two light transitions before the audible alarm.
    if bits & 4 != 0 {
        effects.push(Effect::Alarm, limits, ledger)?;
    }
    frame.controls.preprocessed = false;
    Ok(())
}
/// DS EOR unlock follows PS-equivalent attribute finalization and cannot occur at a suspended prefix.
pub(super) fn end_of_record(frame: &mut Frame) {
    frame.controls.cleared_in_record = false;
    if frame.controls.unlock_pending {
        frame.controls.keyboard_locked = false;
        frame.controls.unlock_pending = false;
    }
}
/// CF preserves physical markers, low MDT bits, row-one default and independent global progression.
/// CF/SOH mutate the DS-selected table; its alias may belong to the saved PS or a detached host format.
pub(super) fn clear_format(
    frame: &mut Frame,
    aux: &mut super::transaction::Aux,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::transaction::HostFormat;
    let previous = aux.bytes(&ledger.limits())?;
    let current = matches!(aux.host, HostFormat::Current);
    let mut table = if current {
        frame.take_format()
    } else {
        match &mut aux.host {
            HostFormat::Snapshot => aux
                .sysreq
                .as_mut()
                .ok_or(DisplayError::InvalidFrame)?
                .frame
                .take_format(),
            HostFormat::Detached(f) => std::mem::replace(
                f,
                super::frame::FormatTable {
                    fields: Box::new([]),
                    continuation_orphaned: false,
                    navigation: Default::default(),
                    cursor_move_input: false,
                },
            ),
            HostFormat::Current => return Err(DisplayError::InvalidFrame),
        }
    };
    for field in &table.fields {
        use crate::screen::field::ContinuedSegment;
        ledger.screen.charge(R::Work, 1)?;
        match field.spec.continued {
            ContinuedSegment::First | ContinuedSegment::Middle => {
                table.continuation_orphaned = true
            }
            ContinuedSegment::Last => table.continuation_orphaned = false,
            ContinuedSegment::None => {}
        }
        if field.spec.start > 0 {
            let cell = frame.physical_mut(field.spec.start - 1)?;
            if cell.field_attribute || cell.input_mdt {
                cell.field_attribute = true;
            }
        }
    }
    table.fields = Box::new([]);
    table.cursor_move_input = false;
    if current {
        frame.put_format(table);
        frame.controls.highlight_focus = None;
    } else {
        match &mut aux.host {
            HostFormat::Snapshot => aux
                .sysreq
                .as_mut()
                .ok_or(DisplayError::InvalidFrame)?
                .frame
                .put_format(table),
            HostFormat::Detached(f) => *f = table,
            HostFormat::Current => return Err(DisplayError::InvalidFrame),
        }
    }
    let remaining = aux.bytes(&ledger.limits())?;
    if previous > remaining {
        ledger.remove_aux(previous - remaining)?;
    }
    super::selection::retire(frame, ledger)?;
    frame.controls.master_mdt = false;
    frame.controls.ic = None;
    frame.controls.mc = None;
    frame.controls.home = 0;
    frame.controls.pf_keys = [0; 3];
    frame.controls.message_row = frame.geometry.rows();
    write::init_keyboard(frame);
    Ok(())
}
/// Restore only the measured message subset; cursor/lock/insert/fields/IC/MC remain current.
pub(super) fn acknowledge(
    frame: &mut Frame,
    message: &mut Option<SavedMessage>,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
) -> Result<(), DisplayError> {
    let saved = message.as_ref().ok_or(DisplayError::NotAwaitingMessage)?;
    let end = saved
        .position
        .checked_add(saved.cells.len())
        .ok_or(DisplayError::InvalidFrame)?;
    if end > frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    ledger.screen.charge(R::Work, saved.cells.len())?;
    frame.cells[saved.position..end].copy_from_slice(&saved.cells);
    frame.restore_grid_region(saved.position..end, &saved.grid, limits, ledger)?;
    frame.controls.error_mode = false;
    frame.controls.error_help = false;
    frame.controls.error_cols = None;
    frame.controls.cleared = false;
    frame.controls.cleared_in_record = false;
    frame.controls.restored = false;
    frame.controls.home = saved.home;
    if saved.pending_read == 0x42 {
        frame.controls.pending_read = 0x42;
        frame.controls.read_pending = true;
        frame.controls.set_pending_aid(0, None);
    }
    ledger.remove_aux(saved.bytes(limits)?)?;
    *message = None;
    effects.push(Effect::ErrorMessage(false), limits, ledger)?;
    Ok(())
}
/// CU restores the saved region before clearing; any active-message geometry change is outside the supported contract (D16).
fn clear_unit(
    frame: &mut Frame,
    aux: &mut super::transaction::Aux,
    alternate: bool,
    config: DisplayConfig,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
) -> Result<(), DisplayError> {
    super::input::sysreq::restore(frame, aux, true, true, limits, ledger, config.ccsid)?;
    let message = &mut aux.message;
    let (rows, cols) = if alternate && config.alternate == ScreenSize::Size27x132 {
        (27, 132)
    } else {
        (24, 80)
    };
    let geometry = Geometry::new(rows, cols, &limits.screen)?;
    if message.is_some() {
        if geometry != frame.geometry {
            if let Some(saved) = message.take() {
                ledger.remove_aux(saved.bytes(limits)?)?;
            }
            effects.push(Effect::ErrorMessage(false), limits, ledger)?;
        } else {
            acknowledge(frame, message, limits, ledger, effects)?;
        }
    }
    frame.controls.error_mode = false;
    frame.controls.error_help = false;
    frame.controls.error_cols = None;
    super::window::clear(frame, ledger);
    super::selection::clear(frame, ledger);
    frame.mouse = super::mouse::Mouse::default();
    clear_format(frame, aux, ledger)?;
    limits.screen.check(R::RawBytes, geometry.len())?;
    limits.screen.check(R::TextBytes, geometry.len())?;
    frame.resize_flat(geometry, 0, limits, ledger)?;
    ledger.screen.charge(R::Work, geometry.len())?;
    frame.cells.fill(blank());
    frame.row1_default = DisplayAttribute::default();
    frame.cells[0] = PhysicalCell {
        host: 0x20,
        scrollbar: None,
        unicode: None,
        nls: None,
        dbcs: super::frame::DbcsRole::None,
        translated: super::frame::Translated::Scalar(' '),
        marker: Some(frame.row1_default),
        attribute: frame.row1_default,
        input_mdt: false,
        field_attribute: true,
    };
    frame.controls.write_address = 1;
    frame.controls.cursor = 1;
    // clearScreen resets the vertical desired-column hint; CF/IC/native saved restore do not (native-display-input D36/F82).
    frame.controls.vertical_hint = None;
    frame.controls.row1_col0 = false;
    frame.controls.message_row = rows;
    frame.controls.cleared = true;
    frame.controls.cleared_in_record = true;
    frame.controls.restored = false;
    Ok(())
}
/// ROLL copies overlapping physical rows without clearing the vacated part or moving field metadata.
fn roll(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<(), DisplayError> {
    let offset = reader.offset();
    let flags = reader.byte(ledger)?;
    let top = usize::from(reader.byte(ledger)?);
    let bottom = usize::from(reader.byte(ledger)?);
    let count = usize::from(flags & 31);
    if top == 0 || bottom > frame.geometry.rows() || bottom <= top || count > bottom - top {
        return Err(DisplayError::InvalidAddress { offset });
    }
    if count == 0 {
        return Ok(());
    }
    if !frame.controls.cleared_in_record {
        frame.controls.cleared = false;
    }
    frame.controls.restored = false;
    let start = (top - 1) * frame.geometry.cols();
    let end = bottom * frame.geometry.cols();
    let shift = count * frame.geometry.cols();
    ledger.screen.charge(R::Work, end - start - shift)?;
    if flags & 0x80 == 0 {
        for at in start..end - shift {
            let old = frame.cells[at];
            frame.cells[at] = frame.cells[at + shift];
            frame.cells[at].unicode = old.unicode;
            if !crate::terminal_type::is_dbcs_ccsid(ccsid) {
                frame.cells[at].dbcs = old.dbcs;
                frame.cells[at].nls = old.nls;
            }
        }
    } else {
        for at in (start + shift..end).rev() {
            let old = frame.cells[at];
            frame.cells[at] = frame.cells[at - shift];
            frame.cells[at].unicode = old.unicode;
            if !crate::terminal_type::is_dbcs_ccsid(ccsid) {
                frame.cells[at].dbcs = old.dbcs;
                frame.cells[at].nls = old.nls;
            }
        }
    }
    Ok(())
}
/// Immediate alternate READs clear their latch through the actual send path; normal immediate READ remains latched.
fn immediate(
    frame: &mut Frame,
    command: u8,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
    aux: &super::transaction::Aux,
) -> Result<(), DisplayError> {
    if frame.controls.read_imm == 0 {
        frame.controls.read_imm = command;
        super::reply::field_read(frame, command, 0, (ccsid, aux), limits, ledger, effects)?;
        if command == 0x83 {
            frame.controls.read_imm = 0;
        }
    }
    Ok(())
}
/// Dispatch controls; apply keeps saved replies and query intents with their continuation ownership.
pub(super) fn command(
    command: u8,
    reader: &mut Reader<'_>,
    context: &mut Context<'_>,
) -> Result<(), DisplayError> {
    if matches!(command, 0x21 | 0x22) {
        return write_error(reader, command == 0x22, context);
    }
    let Context {
        frame,
        aux,
        config,
        limits,
        ledger,
        effects,
    } = context;
    match command {
        0x40 => clear_unit(frame, aux, false, *config, limits, ledger, effects),
        0x20 => {
            let _ = reader.byte(ledger)?;
            clear_unit(frame, aux, true, *config, limits, ledger, effects)
        }
        0x50 => {
            super::window::clear(frame, ledger);
            clear_format(frame, aux, ledger)
        }
        0x23 => roll(reader, frame, ledger, config.ccsid),
        0x42 | 0x52 | 0x82 => {
            frame.controls.last_cc1 = reader.byte(ledger)?;
            frame.controls.last_cc2 = reader.byte(ledger)?;
            frame.controls.pending_read = command;
            frame.controls.read_pending = true;
            Ok(())
        }
        0x72 | 0x83 => immediate(frame, command, config.ccsid, limits, ledger, effects, aux),
        0x62 | 0x64 | 0x66 | 0x68 | 0x6a | 0x6c => {
            super::reply::screen_read(frame, command, config.ccsid, limits, ledger, effects, aux)
        }
        _ => Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::Command,
        )),
    }
}
/// Validate actual WEC operands before mutation; ErrorText capture separately zero-pads only its owned message bytes (native-display-input F96/D43).
fn validate_error_probe(reader: &Reader<'_>, ledger: &mut Ledger) -> Result<(), DisplayError> {
    let mut ahead = 0;
    if reader.peek_at(0, ledger)? == 0x13 {
        reader.peek_at(2, ledger)?;
        ahead = 3;
    }
    let byte = reader.peek_at(ahead, ledger)?;
    if (0x20..=0x3f).contains(&byte) {
        ahead += 1;
    }
    reader.peek_at(ahead, ledger)?;
    Ok(())
}
/// A single saved row is the explicit supported message model; nested saves are refused rather than overwritten.
fn write_error(
    reader: &mut Reader<'_>,
    extended: bool,
    context: &mut Context<'_>,
) -> Result<(), DisplayError> {
    let Context {
        frame,
        aux,
        config,
        limits,
        ledger,
        effects,
    } = context;
    super::input::sysreq::restore(frame, aux, true, false, limits, ledger, config.ccsid)?;
    if aux.message.is_some() {
        return Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::NestedMessage,
        ));
    }
    let offset = reader.offset();
    let cols = frame.geometry.cols();
    let base = (frame.controls.message_row - 1) * cols;
    let (mut start, end, count, error_cols) = if extended {
        let first = usize::from(reader.byte(ledger)?);
        let last = usize::from(reader.byte(ledger)?);
        if first == 0 || last < first || last > cols {
            return Err(DisplayError::InvalidAddress { offset });
        }
        (
            base + first - 1,
            base + last - 1,
            Some(last - first + 1),
            Some((first as u16, last as u16)),
        )
    } else {
        (base, base + cols, None, None)
    };
    validate_error_probe(reader, ledger)?;
    let owned = reader.window(reader.remaining())?;
    let owned_start = reader.offset();
    let leading_ic = reader.peek(ledger)? == 0x13;
    if start
        .checked_add(cols)
        .is_none_or(|end| end > frame.cells.len())
    {
        start = frame.cells.len() - cols;
    }
    write::finalize(frame, ledger)?;
    let old_sba = frame.controls.write_address;
    let saved_read = frame.controls.pending_read;
    frame.controls.error_mode = true;
    frame.controls.error_help = false;
    frame.controls.error_cols = error_cols;
    frame.controls.cleared = false;
    frame.controls.cleared_in_record = false;
    frame.controls.restored = false;
    write::init_keyboard(frame);
    frame.controls.write_address = start;
    frame.controls.row1_col0 = false;
    let saved = SavedMessage::capture(frame, start, saved_read, limits, ledger)?;
    if end < start || end > frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset });
    }
    ledger.screen.charge(R::Work, end - start)?;
    frame.erase_grid_view(limits, ledger, |target| (start..end).contains(&target))?;
    for cell in &mut frame.cells[start..end] {
        let unicode = cell.unicode;
        *cell = blank();
        cell.unicode = unicode;
    }
    let sense = if let Some(count) = count {
        let count = count + usize::from(leading_ic) * 3;
        let at = reader.offset();
        let mut child = Reader::new(reader.window(count)?, at);
        let sense = write::orders(&mut child, frame, limits, ledger, config.ccsid, true, aux)?;
        reader.advance(child.offset() - at)?;
        if sense.is_none() {
            while reader.remaining() > 0 && reader.peek(ledger)? != 4 {
                reader.byte(ledger)?;
            }
        }
        sense
    } else {
        write::orders(reader, frame, limits, ledger, config.ccsid, true, aux)?
    };
    let consumed = reader
        .offset()
        .checked_sub(owned_start)
        .ok_or(DisplayError::InvalidFrame)?;
    frame
        .controls
        .error_text
        .capture(&owned[..consumed], ledger)?;
    frame.controls.write_address = old_sba;
    aux.message = Some(saved);
    effects.push(Effect::ErrorMessage(true), limits, ledger)?;
    if let Some(sense) = sense {
        effects.defer_sense(sense);
    }
    Ok(())
}

#[cfg(test)]
mod continued_tests {
    use super::*;
    use crate::{
        datastream::{DisplayState, frame::DbcsRole, frame::UnicodeRole},
        protocol::gds::{RecordOptions, build_record},
    };

    #[test]
    fn continued_erase_preserves_sbcs_session_tail_roles() {
        for ccsid in [37, 939] {
            for (alternate, row, col, clear) in [
                (ScreenSize::Size24x80, 5, 10, &[4, 0x40][..]),
                (ScreenSize::Size27x132, 7, 15, &[4, 0x20, 0][..]),
            ] {
                for host_write in [false, true] {
                    let mut state = DisplayState::new(
                        DisplayConfig { ccsid, alternate },
                        DisplayLimits::default(),
                    )
                    .unwrap();
                    let apply = |state: &mut DisplayState, body: &[u8]| {
                        let wire = build_record(2, body, RecordOptions::default()).unwrap();
                        state.apply_record(&wire).unwrap();
                    };
                    let mut body = [clear, &[4, 0x11, 0, 0]].concat();
                    for (r, role, ffw, text) in [(row, 1, 8, 0xc1), (row + 2, 2, 0, 0xc3)] {
                        body.extend_from_slice(&[
                            0x11,
                            r,
                            col - 1,
                            0x1d,
                            0x40 | ffw,
                            0,
                            0x86,
                            role,
                            0x20,
                            0,
                            8,
                            text,
                            text + 1,
                        ]);
                    }
                    for r in [row, row + 2] {
                        body.extend_from_slice(&[
                            0x11,
                            r,
                            col + 2,
                            0x15,
                            0,
                            10,
                            0xd9,
                            0x54,
                            0x40,
                            0,
                            0x04,
                            0xb0,
                            0x30,
                            0x42,
                        ]);
                    }
                    apply(&mut state, &body);
                    let geometry = state.frame.geometry;
                    let at = |r| {
                        geometry
                            .position(usize::from(r - 1), usize::from(col + 1))
                            .unwrap()
                    };
                    let head = at(row);
                    let tail = at(row + 2);
                    assert!(state.frame.cells[head].dbcs == DbcsRole::Lead);
                    assert!(state.frame.cells[tail].dbcs == DbcsRole::Lead);
                    if host_write {
                        apply(
                            &mut state,
                            &[
                                4, 0x11, 0, 0, 0x11, row, col, 0x15, 0, 7, 0xd9, 0x54, 0x80, 0,
                                0xe7,
                            ],
                        );
                    } else {
                        apply(&mut state, &[4, 0x11, 0x80, 0]);
                    }
                    let head_role = if ccsid == 37 && host_write {
                        DbcsRole::Lead
                    } else {
                        DbcsRole::None
                    };
                    assert!(
                        state.frame.cells[head].dbcs == head_role,
                        "head, CCSID {ccsid}, {alternate:?}, D9/54 {host_write}"
                    );
                    let tail_roles = if ccsid == 37 {
                        [DbcsRole::Lead, DbcsRole::Trail]
                    } else {
                        [DbcsRole::None, DbcsRole::None]
                    };
                    for (cell, (dbcs, unicode)) in state.frame.cells[tail..tail + 2].iter().zip(
                        tail_roles
                            .into_iter()
                            .zip([UnicodeRole::Lead, UnicodeRole::Trail]),
                    ) {
                        assert_eq!(cell.host, 0);
                        assert!(
                            cell.dbcs == dbcs,
                            "CCSID {ccsid}, {alternate:?}, D9/54 {host_write}"
                        );
                        assert!(cell.unicode == Some(unicode));
                    }
                }
            }
        }
    }

    #[test]
    fn display_meta_exposes_soh_message_row_wecw_cols_and_mouse_definitions() {
        use crate::screen::limits::ScreenLimits;

        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let body = [
            0x04, 0x40, // Clear Unit
            0x04, 0x11, 0x00, 0x00, // WTD
            0x01, 0x04, 0x00, 0x00, 0x00, 0x14, // SOH: len=4, data[3]=error_row=20
            0x04, 0x22, 0x05, 0x07, 0xc5, 0xd9, 0xd9, // WECW first=5, last=7, "ERR"
        ];
        let wire = build_record(2, &body, RecordOptions::default()).unwrap();
        let applied = state.apply_record(&wire).unwrap();
        let public = applied.screen.snapshot(&ScreenLimits::default()).unwrap();
        assert_eq!(public.message_row(), 20);
        assert_eq!(public.error_cols(), Some((5, 7)));
        assert!(!public.has_mouse_definitions());

        // Acknowledge WECW -> error_cols clears to None, message_row remains 20.
        let acked = state.acknowledge_message().unwrap();
        let public = acked.screen.snapshot(&ScreenLimits::default()).unwrap();
        assert_eq!(public.message_row(), 20);
        assert_eq!(public.error_cols(), None);

        // Register a programmable mouse definition (WTD + WTD WSF/D9/55 minor).
        let mouse_body = [
            0x04, 0x11, 0x00, 0x00, // WTD
            0x15, 0x00, 0x0b, 0xd9, 0x55, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x70,
        ];
        let wire = build_record(2, &mouse_body, RecordOptions::default()).unwrap();
        let applied = state.apply_record(&wire).unwrap();
        let public = applied.screen.snapshot(&ScreenLimits::default()).unwrap();
        assert!(public.has_mouse_definitions());
    }
}
