//! Immutable span truth is shared with publication; later edits preserve complete scalar/wire occupation (native-display-input D7/F30).
use super::super::{error::DisplayError, frame::Frame, limits::Ledger};
use crate::screen::{error::ScreenResource as R, model::Columns};
/// Only complete role/text correspondence forms a span; partial overwritten cells retain their independent values (20261115-native-display-datastream D25).
fn pair_with(
    read: &impl Fn(usize) -> Option<super::super::frame::PhysicalCell>,
    index: usize,
) -> bool {
    use super::super::frame::{DbcsRole as D, UnicodeRole as U};
    let Some(cell) = read(index) else {
        return false;
    };
    let Some(next) = index.checked_add(1).and_then(read) else {
        return false;
    };
    cell.dbcs == D::Lead
        && next.dbcs == D::Trail
        && cell.translated == next.translated
        && matches!(
            (cell.unicode, next.unicode),
            (Some(U::Lead), Some(U::Trail))
                | (None | Some(U::EncodedByte), None | Some(U::EncodedByte))
        )
}
/// A supplementary wire pair combines two complete unit pairs; a codec supplementary scalar remains a two-column glyph.
fn four_with(
    read: &impl Fn(usize) -> Option<super::super::frame::PhysicalCell>,
    index: usize,
) -> bool {
    use super::super::frame::{Translated as T, UnicodeRole as U};
    let Some(second) = index.checked_add(2) else {
        return false;
    };
    if !pair_with(read, index) || !pair_with(read, second) {
        return false;
    }
    let (Some(first), Some(last)) = (read(index), read(second)) else {
        return false;
    };
    matches!((first.translated,last.translated,first.unicode,last.unicode),
        (T::WireUnit(high),T::WireUnit(low),Some(U::Lead),Some(U::Lead))
        if (0xd800..=0xdbff).contains(&high) && (0xdc00..=0xdfff).contains(&low))
}
fn pair_cells(cells: &[super::super::frame::PhysicalCell], index: usize) -> bool {
    pair_with(&|at| cells.get(at).copied(), index)
}
fn four_cells(cells: &[super::super::frame::PhysicalCell], index: usize) -> bool {
    four_with(&|at| cells.get(at).copied(), index)
}

/// Projection and editing use one role/text predicate without reconstructing glyphs from Unicode display width.
pub(in crate::datastream) fn pair(frame: &Frame, index: usize) -> bool {
    pair_cells(&frame.cells, index)
}
/// Both owners preserve received Four spans separately from native ScalarTwo.
pub(in crate::datastream) fn four(frame: &Frame, index: usize) -> bool {
    four_cells(&frame.cells, index)
}
/// A half-open physical span carries locations only; no copied text or host payload can leak through its diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::datastream) struct Span {
    pub(in crate::datastream) start: usize,
    pub(in crate::datastream) end: usize,
}
/// The same complete Two/Four truth used by projection closes all positions inside a glyph, without wrapping the plane end.
pub(in crate::datastream) fn glyph_span(
    frame: &Frame,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Span, DisplayError> {
    glyph_span_in(&frame.cells, position, ledger)
}
/// Field-local candidates use the same complete glyph predicate before any live state is committed.
fn glyph_span_in(
    cells: &[super::super::frame::PhysicalCell],
    position: usize,
    ledger: &mut Ledger,
) -> Result<Span, DisplayError> {
    glyph_span_with(&|at| cells.get(at).copied(), cells.len(), position, ledger)
}
/// Global erasure can close glyphs across the visited active/inactive storage seam without copying either slice.
pub(in crate::datastream) fn physical_glyph_span(
    frame: &Frame,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Span, DisplayError> {
    glyph_span_with(
        &|at| frame.physical(at).ok(),
        frame.physical_len(),
        position,
        ledger,
    )
}
fn glyph_span_with(
    read: &impl Fn(usize) -> Option<super::super::frame::PhysicalCell>,
    len: usize,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Span, DisplayError> {
    if position >= len {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    } // Four starts and pair predicates have a fixed conservative32-visit cost.
    ledger.screen.charge(R::Work, 32)?;
    for start in position.saturating_sub(3)..=position {
        if four_with(read, start) && position < start + 4 {
            return Ok(Span {
                start,
                end: start + 4,
            });
        }
    }
    for start in position.saturating_sub(1)..=position {
        if pair_with(read, start) && position < start + 2 {
            return Ok(Span {
                start,
                end: start + 2,
            });
        }
    }
    Ok(Span {
        start: position,
        end: position + 1,
    })
}
/// A replacement plan identifies existing whole glyphs to remove and new scalar width, without changing any cell/control/MDT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::datastream) struct EditPlan {
    pub(in crate::datastream) replaced: Span,
    pub(in crate::datastream) columns: Columns,
}
impl EditPlan {
    /// The caller supplies its already-decided writable field extent; T4 does not impose future Unicode expansion or READ policy.
    pub(in crate::datastream) fn replacement(
        frame: &Frame,
        allowed: Span,
        position: usize,
        columns: Columns,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        ledger.screen.charge(R::Work, 8)?;
        if allowed.start >= allowed.end
            || allowed.end > frame.cells.len()
            || position < allowed.start
            || position >= allowed.end
        {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        if columns == Columns::Four {
            return Err(DisplayError::Encoding);
        }
        let first = glyph_span(frame, position, ledger)?;
        let end = first
            .start
            .checked_add(columns.count())
            .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
        let mut replaced = Span {
            start: first.start,
            end: end.max(first.end),
        };
        if replaced.start < allowed.start || replaced.end > allowed.end {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        let mut next = replaced.start;
        while next < replaced.end {
            let span = glyph_span(frame, next, ledger)?;
            replaced.end = replaced.end.max(span.end);
            if replaced.end > allowed.end {
                return Err(DisplayError::InvalidAddress { offset: 0 });
            }
            next = span.end;
        }
        Ok(Self { replaced, columns })
    }
}

// Value buffers are field-local and short-lived; no permanent field text cache or public raw escape is introduced.
/// Domain failures remain payload-free so T8 can attach the correct alarm/help notification after shared transaction checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::datastream) enum Outcome {
    Accepted { completion: Option<usize> },
    Operator { code: u8, cursor: Option<usize> },
    Encoding,
    ReturnCapacity,
    Aid(crate::aid_keys::AidKey),
    HostAid(super::super::reply::ReplyAid),
}
/// Mutable candidate ownership is local to one field; diagnostics expose only count and never the cloned input cells.
pub(super) struct Buffer {
    pub(super) start: usize,
    pub(super) cells: Vec<super::super::frame::PhysicalCell>,
}
impl std::fmt::Debug for Buffer {
    /// A temporary plan is as secret as the live private frame.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Buffer")
            .field("cells", &self.cells.len())
            .finish()
    }
}
impl Buffer {
    /// Count/charge the exact field slice before cloning, so resource rejection cannot allocate a secret-sized scratch.
    pub(super) fn new(
        frame: &Frame,
        start: usize,
        end: usize,
        limits: &super::super::limits::DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let source = frame
            .cells
            .get(start..end)
            .ok_or(DisplayError::InvalidFrame)?;
        let bytes = limits.checked_product(
            super::super::error::DisplayResource::WorkingBytes,
            source.len(),
            size_of::<super::super::frame::PhysicalCell>(),
        )?;
        ledger.reserve(bytes)?;
        ledger.screen.charge(R::Work, source.len())?;
        Ok(Self {
            start,
            cells: source.to_vec(),
        })
    }
    /// An erased glyph cannot leave Unicode/DBCS fragments; attribute propagation remains the existing display owner's responsibility.
    pub(super) fn clear(
        &mut self,
        start: usize,
        end: usize,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        let range = self.range(start, end)?;
        ledger.screen.charge(R::Work, range.len())?;
        for cell in &mut self.cells[range] {
            *cell = null_cell(*cell);
        }
        Ok(())
    }
    /// Glyph payload/roles move together; NLS is physical-position format and stays at each destination (native-display-input D27/F58).
    pub(super) fn left(
        &mut self,
        start: usize,
        end: usize,
        limit: usize,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        let removed = self.range(start, end)?;
        let remaining = self.range(end, limit)?;
        let width = removed.len();
        ledger.screen.charge(R::Work, remaining.len())?;
        for (offset, source) in remaining.enumerate() {
            let destination = removed.start + offset;
            let nls = self.cells[destination].nls;
            let mut value = self.cells[source];
            value.nls = nls;
            self.cells[destination] = value;
        }
        self.clear(limit - width, limit, ledger)
    }
    /// Tail-room checks happen before this primitive; a right shift cannot allocate or retain bytes beyond its bounded owner.
    pub(super) fn right(
        &mut self,
        start: usize,
        amount: usize,
        limit: usize,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        let target = start
            .checked_add(amount)
            .ok_or(DisplayError::InvalidFrame)?;
        let end = limit
            .checked_sub(amount)
            .ok_or(DisplayError::InvalidFrame)?;
        let source = self.range(start, end)?;
        self.range(target, limit)?;
        ledger.screen.charge(R::Work, source.len())?;
        for source in source.rev() {
            let destination = source + amount;
            let nls = self.cells[destination].nls;
            let mut value = self.cells[source];
            value.nls = nls;
            self.cells[destination] = value;
        }
        self.clear(start, target, ledger)
    }
    /// Validate before subtracting a caller's physical positions into the owned field slice.
    pub(super) fn range(
        &self,
        start: usize,
        end: usize,
    ) -> Result<std::ops::Range<usize>, DisplayError> {
        let start = start
            .checked_sub(self.start)
            .ok_or(DisplayError::InvalidFrame)?;
        let end = end
            .checked_sub(self.start)
            .ok_or(DisplayError::InvalidFrame)?;
        if start > end || end > self.cells.len() {
            return Err(DisplayError::InvalidFrame);
        }
        Ok(start..end)
    }
}
/// Nulling preserves display/NLS format but removes obsolete per-glyph metadata rather than leaking an old fragment (D27/F58).
pub(super) fn null_cell(
    old: super::super::frame::PhysicalCell,
) -> super::super::frame::PhysicalCell {
    super::super::frame::PhysicalCell {
        host: 0,
        scrollbar: None,
        nls: old.nls,
        dbcs: super::super::frame::DbcsRole::None,
        unicode: None,
        translated: super::super::frame::Translated::WireUnit(0),
        input_mdt: false,
        field_attribute: false,
        marker: None,
        attribute: old.attribute,
    }
}
/// Source setMDT updates the global master even at start0, while repairing a physical bit only on the false-to-true field transition.
pub(super) fn modified(
    frame: &mut Frame,
    id: usize,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let spec = frame.fields.get(id).ok_or(DisplayError::InvalidFrame)?.spec;
    if !spec.ffw.modified() && spec.start > 0 {
        frame.physical_mut(spec.start - 1)?.input_mdt = true;
    }
    if spec.continued == crate::screen::field::ContinuedSegment::None {
        frame.fields[id].spec.ffw = crate::screen::field::Ffw::new(spec.ffw.raw() | 0x0800);
    } else {
        continued::mark_modified(frame, id, ledger)?;
    }
    frame.controls.master_mdt = true;
    if spec.ffw.requires_exit() {
        frame.fields[id].exit_ready = false;
    }
    Ok(())
}

/// First declared input extent wins; declaration/privacy length and READ return length are separate policies.
pub(in crate::datastream) fn field_at(
    frame: &Frame,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Option<(usize, usize)>, DisplayError> {
    if position >= frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    for (id, field) in frame.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        let len = super::super::field::effective_input_len(frame, &field.spec, ledger)?;
        let end = field
            .spec
            .start
            .checked_add(len)
            .ok_or(DisplayError::InvalidFrame)?;
        if position >= field.spec.start && position < end {
            return Ok(Some((id, end)));
        }
    }
    Ok(None)
}
/// Paths that still require the ordinary editor use this gate until their continued planner is connected.
pub(super) fn supported(field: &super::super::frame::FrameField) -> Result<(), DisplayError> {
    if field.spec.continued != crate::screen::field::ContinuedSegment::None {
        return Err(DisplayError::UnsupportedFeature(
            super::super::error::UnsupportedFeature::FieldControl,
        ));
    }
    Ok(())
}
/// Static field character checks use the shared numeric character vocabulary without the public checker's unrelated codec/return contract.
pub(super) fn character_gate(
    spec: &crate::screen::field::FieldSpec,
    position: usize,
    end: usize,
    value: &super::character::Candidate,
    ledger: &mut Ledger,
) -> Result<Option<u8>, DisplayError> {
    use crate::screen::{
        character_class::{is_alpha, is_digits, is_numeric},
        field::Shift,
    };
    ledger.screen.charge(R::Work, 16)?;
    if value.columns == Columns::Two
        && spec.unicode.is_none()
        && spec.dbcs == crate::screen::field::DbcsType::None
    {
        return Ok(Some(97));
    }
    if spec.ffw.bypass() {
        return Ok(Some(5));
    }
    let failure = match spec.ffw.shift() {
        Shift::AlphaOnly if !is_alpha(value.input) => Some(8),
        Shift::Io => Some(4),
        Shift::DigitsOnly if !is_digits(value.input) => Some(36),
        Shift::NumericOnly if !is_numeric(value.input) => Some(9),
        Shift::SignedNumeric if position == end - 1 && value.input != '\0' => Some(17),
        Shift::SignedNumeric
            if position != end - 1 && value.input != '\0' && !is_digits(value.input) =>
        {
            Some(16)
        }
        _ => None,
    };
    Ok(failure)
}

/// Candidate bytes never call the receive translator: user edits already own their semantic scalar and synchronized roles.
pub(super) fn put_prepared(
    buffer: &mut Buffer,
    position: usize,
    value: super::character::Prepared,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::super::frame::{DbcsRole, Translated, UnicodeRole};
    use super::character::Encoding;
    let width = value.columns.count();
    if width > 2 {
        return Err(DisplayError::Encoding);
    }
    let end = position
        .checked_add(width)
        .ok_or(DisplayError::InvalidFrame)?;
    let range = buffer.range(position, end)?;
    ledger.screen.charge(R::Work, width)?;
    let bytes = match value.encoding {
        Encoding::Sbcs(byte) => [byte, 0],
        Encoding::Dbcs(pair) | Encoding::Unicode(pair) => pair,
    };
    for (index, cell) in buffer.cells[range].iter_mut().enumerate() {
        let mut next = null_cell(*cell);
        next.host = bytes[index];
        next.scrollbar = None;
        next.translated = match (value.display, value.encoding) {
            ('\0', Encoding::Sbcs(_) | Encoding::Dbcs(_)) => Translated::WireUnit(0),
            (display, _) => Translated::Scalar(display),
        };
        if width == 2 {
            next.dbcs = if index == 0 {
                DbcsRole::Lead
            } else {
                DbcsRole::Trail
            };
        }
        if matches!(value.encoding, Encoding::Unicode(_)) {
            next.unicode = Some(if width == 1 {
                UnicodeRole::One
            } else if index == 0 {
                UnicodeRole::Lead
            } else {
                UnicodeRole::Trail
            });
        }
        *cell = next;
    }
    Ok(())
}
/// Write a canonical DBCS Shift-Out (0x0E) or Shift-In (0x0F) cell without exposing raw host bytes.
pub(super) fn put_shift(
    buffer: &mut Buffer,
    position: usize,
    shift_out: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::super::frame::{DbcsRole, Translated};
    let end = position.checked_add(1).ok_or(DisplayError::InvalidFrame)?;
    let range = buffer.range(position, end)?;
    ledger.screen.charge(R::Work, 1)?;
    let cell = &mut buffer.cells[range.start];
    let mut next = null_cell(*cell);
    next.host = if shift_out { 14 } else { 15 };
    next.dbcs = if shift_out {
        DbcsRole::ShiftOut
    } else {
        DbcsRole::ShiftIn
    };
    next.translated = Translated::Scalar(' ');
    next.scrollbar = None;
    *cell = next;
    Ok(())
}
/// Preflight every final write/attribute pass before changing even one original cell or runtime flag.
fn commit_buffer(
    frame: &mut Frame,
    id: usize,
    buffer: Buffer,
    cursor: usize,
    completed: bool,
    limits: &super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    commit_cells(frame, &buffer, limits, ledger)?;
    modified(frame, id, ledger)?;
    frame.controls.cursor = cursor;
    let outcome = complete_field(frame, id, completed);
    super::super::write::finalize(frame, ledger)?;
    Ok(outcome)
}

/// Only the last edit position may satisfy the explicit Field Exit or request automatic completion.
fn complete_field(frame: &mut Frame, id: usize, completed: bool) -> Outcome {
    let requires_exit = frame.fields[id].spec.ffw.requires_exit();
    if completed && requires_exit {
        frame.fields[id].exit_ready = true;
        frame.controls.field_exited = true;
    }
    Outcome::Accepted {
        completion: if completed && !requires_exit {
            Some(id)
        } else {
            None
        },
    }
}

/// One owner preflights copy plus finalization before any live payload changes, for editing and no-MDT validation transforms alike.
fn commit_cells(
    frame: &mut Frame,
    buffer: &Buffer,
    limits: &super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let copy = buffer.cells.len();
    let finalize = limits
        .screen
        .checked_add(R::Work, frame.cells.len(), frame.fields.len())?;
    ledger
        .screen
        .ensure(R::Work, limits.screen.checked_add(R::Work, copy, finalize)?)?;
    ledger.screen.charge(R::Work, copy)?;
    let range = buffer.range(buffer.start, buffer.start + copy)?;
    frame.cells[buffer.start..buffer.start + copy].copy_from_slice(&buffer.cells[range]);
    Ok(())
}
/// Right-adjust and sign cleanup do not set MDT; callers retain the existing master/physical/runtime flags (Source F78/F81).
pub(super) fn commit_unmodified(
    frame: &mut Frame,
    buffer: Buffer,
    limits: &super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    commit_cells(frame, &buffer, limits, ledger)?;
    super::super::write::finalize(frame, ledger)
}

/// A narrow Dup fills the remainder of its chain. Prepare that suffix before publishing its first member.
pub(super) fn commit_dup_suffix(
    frame: &mut Frame,
    id: usize,
    current: Buffer,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::validation::{Control, put_control};

    let chain = continued::Chain::new(frame, id, ledger)?;
    let mut buffer = chain.buffer(frame, ledger)?;
    let original = &chain.segments[chain.current];
    if current.start != original.physical.start || current.cells.len() != original.physical.len() {
        return Err(DisplayError::InvalidFrame);
    }
    ledger.screen.charge(R::Work, current.cells.len())?;
    buffer.cells[original.logical()].copy_from_slice(&current.cells);
    for segment in &chain.segments[chain.current + 1..] {
        ledger.screen.charge(R::Work, 1)?;
        if frame.fields[segment.id].spec.unicode.is_some() {
            fill_unicode_dup(frame, segment, &mut buffer, ledger)?;
        } else {
            for slot in segment.logical() {
                put_control(&mut buffer, slot, Control::Dup, false, false, ledger)?;
            }
        }
    }
    chain.write_cells(frame, &buffer, ledger)?;
    super::super::write::finalize(frame, ledger)
}

/// Each Unicode successor supplies its own editable extent, pair width and return capacity (wrap-and-unicode D4).
fn fill_unicode_dup(
    frame: &Frame,
    segment: &continued::Segment,
    buffer: &mut Buffer,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::validation::{Control, put_control};
    use crate::screen::field::DbcsType;

    let field = frame.fields[segment.id];
    let spec = field.spec;
    let span = data_span(frame, segment.id, ledger)?.map_err(|_| DisplayError::ReplyCapacity)?;
    let structural =
        spec.dbcs == DbcsType::Only || (spec.dbcs == DbcsType::Either && field.either_active);
    let wide = structural || spec.dbcs == DbcsType::Pure;
    let width = if wide { 2 } else { 1 };
    let count = if structural {
        (span.end - span.start) / 2
    } else {
        spec.len / 2
    };
    let target_end = span.start + count * width;
    let budget =
        super::super::field::host_byte_capacity(spec).ok_or(DisplayError::ReplyCapacity)? / 2;
    if field.spec.ffw.bypass()
        || count == 0
        || count + 2 * usize::from(structural) > budget
        || target_end > segment.physical.end
        || structural && target_end != span.end
    {
        return Err(DisplayError::ReplyCapacity);
    }
    let base = segment.base + span.start - segment.physical.start;
    if target_end < span.end {
        buffer.clear(
            base + target_end - span.start,
            base + span.end - span.start,
            ledger,
        )?;
    }
    for slot in (base..base + count * width).step_by(width) {
        put_control(buffer, slot, Control::Dup, wide, true, ledger)?;
    }
    Ok(())
}

/// All field-format consumers share the same actual combined boundary; ordinary Only/Either additionally reserve their first metadata slot.
pub(super) fn data_span(
    frame: &Frame,
    id: usize,
    ledger: &mut Ledger,
) -> Result<Result<Span, u8>, DisplayError> {
    use crate::screen::field::DbcsType;
    let field = frame.fields.get(id).ok_or(DisplayError::InvalidFrame)?;
    let end =
        field.spec.start + super::super::field::effective_input_len(frame, &field.spec, ledger)?;
    let mut span = match dbcs::bounds(frame, id, end, ledger)? {
        Ok(span) => span,
        Err(code) => return Ok(Err(code)),
    };
    if field.spec.unicode.is_none()
        && (field.spec.dbcs == DbcsType::Only
            || (field.spec.dbcs == DbcsType::Either && field.either_active))
    {
        span.start += 1;
    }
    Ok(Ok(span))
}

/// Unicode typing cannot silently lose any meaningful prefix or even a newly typed NUL scalar (native-display-input D25).
pub(super) fn return_fits(
    buffer: &Buffer,
    spec: &crate::screen::field::FieldSpec,
    edited: usize,
    scalar: char,
    input_len: usize,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    use super::super::frame::Translated;
    let bytes = spec.max_return_bytes.map_or(spec.len, usize::from);
    if bytes >= 32768 {
        return Ok(false);
    }
    let budget = bytes / 2;
    let edited_offset = edited
        .checked_sub(buffer.start)
        .ok_or(DisplayError::InvalidFrame)?;
    let limit = input_len.max(
        edited_offset
            .checked_add(scalar.len_utf16())
            .ok_or(DisplayError::ReplyCapacity)?,
    );
    if limit > buffer.cells.len() {
        return Ok(false);
    }
    let mut at = 0;
    let mut units = 0usize;
    let mut meaningful = 0;
    let mut edited_end = None;
    while at < limit {
        ledger.screen.charge(R::Work, 32)?;
        let cell = buffer.cells[at];
        let value = cell.translated;
        let format = cell.marker.is_some() || cell.field_attribute;
        let width = if format {
            1
        } else if four_cells(&buffer.cells, at) {
            4
        } else if pair_cells(&buffer.cells, at) {
            2
        } else {
            1
        };
        if buffer.start + at == edited {
            edited_end = Some(
                units
                    .checked_add(scalar.len_utf16())
                    .ok_or(DisplayError::ReplyCapacity)?,
            );
        }
        let count = if format {
            1
        } else if width == 4 {
            2
        } else {
            match value {
                Translated::WireUnit(0xffff) => 0,
                Translated::WireUnit(_) => 1,
                Translated::Scalar(ch) => ch.len_utf16(),
            }
        };
        units = units
            .checked_add(count)
            .ok_or(DisplayError::ReplyCapacity)?;
        if !format
            && match value {
                Translated::WireUnit(unit) => unit != 0 && unit != 0xffff,
                Translated::Scalar(ch) => {
                    ch != '\0' || spec.continued != crate::screen::field::ContinuedSegment::None
                }
            }
        {
            meaningful = units;
        }
        at += width;
    }
    Ok(meaningful.max(edited_end.ok_or(DisplayError::InvalidFrame)?) <= budget)
}
/// Source room allows trailing Null/ASCII/fullwidth space, but never a SO/SI boundary or a partial glyph.
fn empty_cell(cell: super::super::frame::PhysicalCell) -> bool {
    use super::super::frame::{DbcsRole, Translated};
    !matches!(cell.dbcs, DbcsRole::ShiftOut | DbcsRole::ShiftIn)
        && match cell.translated {
            Translated::Scalar(ch) => matches!(ch, '\0' | ' ' | '\u{3000}'),
            Translated::WireUnit(unit) => matches!(unit, 0 | 32 | 0x3000),
        }
}
/// Inspect complete tail glyphs before cloning or dropping any cell during insertion.
fn tail_room(
    frame: &Frame,
    start: usize,
    end: usize,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let mut at = end;
    while at > start {
        let span = glyph_span(frame, at - 1, ledger)?;
        if span.start < start || span.end > at {
            return Ok(end - at);
        }
        ledger.screen.charge(R::Work, span.end - span.start)?;
        if !frame.cells[span.start..span.end]
            .iter()
            .copied()
            .all(empty_cell)
        {
            break;
        }
        at = span.start;
    }
    Ok(end - at)
}
/// Private character editing has no lock/help dispatcher or notification side effects; T8 owns those gates around this real value operation.
pub(in crate::datastream) fn character(
    frame: &mut Frame,
    ch: char,
    ccsid: u32,
    limits: &super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    use crate::screen::field::{ContinuedSegment, DbcsType, Shift};
    if frame.dirty.is_some() {
        return Err(DisplayError::InvalidFrame);
    }
    let position = frame.controls.cursor;
    let Some((id, end)) = field_at(frame, position, ledger)? else {
        return Ok(Outcome::Operator {
            code: 5,
            cursor: None,
        });
    };
    let field = frame.fields[id];
    let chained = field.spec.continued != ContinuedSegment::None;
    let unicode_chain = chained && continued::has_unicode(frame, id, ledger)?;
    if unicode_chain && frame.controls.insert_mode {
        return unicode_chain::insert(frame, id, end, ch, ccsid, limits, ledger);
    }
    if chained
        && !unicode_chain
        && field.spec.dbcs == DbcsType::None
        && !dbcs::has_inline(frame, id, end, ledger)?
    {
        return continued::character(frame, id, end, ch, ccsid, ledger);
    }
    if chained && !unicode_chain && field.spec.dbcs == DbcsType::Open {
        return dbcs::continued::character(frame, id, end, ch, ccsid, ledger);
    }
    if !unicode_chain && field.spec.dbcs == DbcsType::None {
        supported(&field)?;
    }
    if (field.spec.dbcs != crate::screen::field::DbcsType::None
        || dbcs::has_inline(frame, id, end, ledger)?)
        && let Some(outcome) = dbcs::character(frame, id, end, ch, ccsid, limits, ledger)?
    {
        return Ok(outcome);
    }
    let unicode = field.spec.unicode.is_some();
    let signed = field.spec.ffw.shift() == Shift::SignedNumeric;
    let Some(last) = end.checked_sub(1 + usize::from(signed)) else {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    };
    if unicode && signed && position > last {
        return Ok(Outcome::Operator {
            code: 5,
            cursor: None,
        });
    }
    // ACS uses the current member's enforced end for Unicode completion (wrap-and-unicode F10).
    let successor = if unicode {
        None
    } else {
        super::super::continued::next_member(&frame.fields, id, ledger)?
    };
    if position == last
        && (successor.is_none() || signed)
        && field.spec.ffw.requires_exit()
        && frame.controls.field_exited
    {
        return Ok(Outcome::Operator {
            code: 24,
            cursor: None,
        });
    }
    let value = super::character::classify(ch, &field, ccsid, ledger)?;
    if let Some(code) = character_gate(&field.spec, position, end, &value, ledger)? {
        return Ok(Outcome::Operator { code, cursor: None });
    }
    if frame.controls.insert_mode && position == end - 1 {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let declared_end = field
        .spec
        .start
        .checked_add(field.spec.len)
        .ok_or(DisplayError::InvalidFrame)?;
    let sign = if signed {
        Some(frame.cells[end - 1])
    } else {
        None
    };
    // Unicode glyph replacement may expand through the old sign, moving that complete cell rather than overwriting its value.
    let allowed_end = if unicode {
        declared_end
    } else {
        declared_end - usize::from(signed && position != end - 1)
    };
    let plan = match EditPlan::replacement(
        frame,
        Span {
            start: field.spec.start,
            end: allowed_end,
        },
        position,
        value.columns,
        ledger,
    ) {
        Ok(plan) => plan,
        Err(DisplayError::InvalidAddress { .. }) => {
            return Ok(Outcome::Operator {
                code: 18,
                cursor: None,
            });
        }
        Err(error) => return Err(error),
    };
    let old = glyph_span(frame, position, ledger)?;
    let width = plan.columns.count();
    let start = old.start;
    let mut owned_end = end;
    let mut buffer = Buffer::new(frame, field.spec.start, declared_end, limits, ledger)?;
    if frame.controls.insert_mode {
        let mut data_end = end - usize::from(signed);
        let room = tail_room(frame, start, data_end, ledger)?;
        if room < width {
            if !unicode || room == 0 {
                return Ok(Outcome::Operator {
                    code: 18,
                    cursor: None,
                });
            }
            let extended = data_end
                .checked_add(width - room)
                .ok_or(DisplayError::InvalidFrame)?;
            let limit = declared_end - usize::from(signed);
            if extended > limit {
                return Ok(Outcome::Operator {
                    code: 18,
                    cursor: None,
                });
            }
            ledger.screen.charge(R::Work, extended - data_end)?;
            for at in data_end..extended {
                if !(signed && at == end - 1) && !empty_cell(frame.cells[at]) {
                    return Ok(Outcome::Operator {
                        code: 18,
                        cursor: None,
                    });
                }
            }
            if let Some(mut sign) = sign {
                let at = extended - buffer.start;
                sign.nls = buffer.cells[at].nls;
                buffer.cells[at] = sign;
            }
            data_end = extended;
        }
        owned_end = owned_end.max(data_end + usize::from(signed));
        buffer.right(start, width, data_end, ledger)?;
    } else if unicode {
        let old_width = old.end - old.start;
        if width > old_width {
            let delta = width - old_width;
            let expanded = end.checked_add(delta).ok_or(DisplayError::InvalidFrame)?;
            if expanded > declared_end {
                return Ok(Outcome::Operator {
                    code: 18,
                    cursor: None,
                });
            }
            buffer.right(old.end, delta, expanded, ledger)?;
            owned_end = expanded;
        } else if width < old_width {
            buffer.left(start + width, old.end, end.max(old.end), ledger)?;
            owned_end = end.max(old.end) - (old_width - width);
        }
        buffer.clear(start, start + width, ledger)?;
    } else {
        buffer.clear(plan.replaced.start, plan.replaced.end, ledger)?;
    }
    // ACS reserves insertion room before producing host bytes; keep operator18 ahead of a native Encoding refusal.
    let prepared = match super::character::encode(value, ledger) {
        Ok(value) => value,
        Err(DisplayError::Encoding) => return Ok(Outcome::Encoding),
        Err(error) => return Err(error),
    };
    put_prepared(&mut buffer, start, prepared, ledger)?;
    let proposed = super::super::field::effective_input_len_from(
        &field.spec,
        |at| {
            at.checked_sub(buffer.start)
                .and_then(|i| buffer.cells.get(i))
                .map(|c| c.translated)
        },
        ledger,
    )?;
    if unicode
        && !return_fits(
            &buffer,
            &field.spec,
            start,
            prepared.input,
            proposed.max(owned_end - field.spec.start),
            ledger,
        )?
    {
        return Ok(Outcome::ReturnCapacity);
    }
    // Source recomputes Unicode end after writing without repeating its earlier signed subtraction (F55/F56).
    let proposed_last = field.spec.start + proposed - 1 - usize::from(signed && !unicode);
    let next = start + width;
    let full_sign_nul = !unicode && signed && position == end - 1;
    let mut completed = !full_sign_nul && next > proposed_last;
    let mut cursor = if frame.controls.insert_mode || full_sign_nul {
        next
    } else if completed {
        proposed_last
    } else {
        next
    };
    if completed && let Some(successor) = successor {
        cursor = frame.fields[successor].spec.start;
        completed = false;
    }
    if cursor >= frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    commit_buffer(frame, id, buffer, cursor, completed, limits, ledger)
}
/// Delete/Backspace operate on the same whole glyph span, restoring the caller's cursor automatically on every rejection.
pub(in crate::datastream) fn delete(
    frame: &mut Frame,
    backspace: bool,
    limits: &super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    use crate::screen::field::{ContinuedSegment, DbcsType, Shift};
    if frame.dirty.is_some() {
        return Err(DisplayError::InvalidFrame);
    }
    let original = frame.controls.cursor;
    let position = if backspace {
        match dbcs::backspace_target(frame, original, ledger)? {
            Ok(position) => continued::backspace_target(frame, original, position, ledger)?,
            Err(code) => return Ok(Outcome::Operator { code, cursor: None }),
        }
    } else {
        original
    };
    let Some((id, end)) = field_at(frame, position, ledger)? else {
        return Ok(Outcome::Operator {
            code: 5,
            cursor: None,
        });
    };
    let field = frame.fields[id];
    if field.spec.ffw.shift() == Shift::Io {
        return Ok(Outcome::Operator {
            code: 4,
            cursor: None,
        });
    }
    if field.spec.continued != ContinuedSegment::None && continued::has_unicode(frame, id, ledger)?
    {
        return unicode_chain::delete(frame, id, position, ledger);
    }
    if field.spec.continued != ContinuedSegment::None
        && field.spec.dbcs == DbcsType::None
        && !dbcs::has_inline(frame, id, end, ledger)?
    {
        return continued::delete(frame, id, position, ledger);
    }
    if field.spec.continued != ContinuedSegment::None && field.spec.dbcs != DbcsType::None {
        if field.spec.ffw.bypass() {
            return Ok(Outcome::Operator {
                code: 101,
                cursor: None,
            });
        }
        return match field.spec.dbcs {
            DbcsType::Open => dbcs::continued::delete(frame, id, position, ledger),
            _ => dbcs::fixed::delete(frame, id, position, ledger),
        };
    }
    supported(&field)?;
    if field.spec.ffw.bypass() {
        return Ok(Outcome::Operator {
            code: 101,
            cursor: None,
        });
    }
    if let Some(outcome) = dbcs::delete(frame, id, position, end, limits, ledger)? {
        return Ok(outcome);
    }
    let span = glyph_span(frame, position, ledger)?;
    let declared_end = field.spec.start + field.spec.len;
    if span.start < field.spec.start || span.end > declared_end {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let logical_end = end.max(span.end);
    let mut buffer = Buffer::new(frame, field.spec.start, declared_end, limits, ledger)?;
    buffer.left(span.start, span.end, logical_end, ledger)?;
    commit_buffer(frame, id, buffer, span.start, false, limits, ledger)
}
/// Erase distinctions remain explicit because Source gates/selection differ from Delete and character input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::datastream) enum Erase {
    Eof,
    Field,
    Input,
}
struct EraseStep {
    plan: dbcs::Erasure,
    owner: Option<usize>,
}

struct EraseBatch {
    steps: Vec<EraseStep>,
    writes: usize,
}

impl EraseBatch {
    /// The caller counts the maximum number of distinct physical targets before planning any erase.
    fn new(capacity: usize, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        let limits = ledger.limits();
        ledger.reserve(limits.checked_product(
            super::super::error::DisplayResource::WorkingBytes,
            capacity,
            size_of::<EraseStep>(),
        )?)?;
        Ok(Self {
            steps: Vec::with_capacity(capacity),
            writes: 0,
        })
    }

    /// A continued suffix includes only actual members. MDT belongs to the operation's original member.
    fn add(
        &mut self,
        frame: &Frame,
        id: usize,
        kind: Erase,
        ledger: &mut Ledger,
    ) -> Result<Result<(), u8>, DisplayError> {
        use super::super::continued;
        use crate::screen::field::ContinuedSegment;

        let limits = ledger.limits();
        let range = continued::chain(&frame.fields, id, ledger)?;
        let owner = frame.fields[id].spec.start;
        if owner > 0 {
            frame.physical(owner - 1)?;
        }
        for member in id..range.end {
            let spec = frame.fields[member].spec;
            if member != id && spec.continued == ContinuedSegment::None {
                continue;
            }
            let end = spec.start + super::super::field::effective_input_len(frame, &spec, ledger)?;
            let erase = if member == id { kind } else { Erase::Field };
            let plan = match dbcs::erasure(frame, member, end, erase, ledger)? {
                Ok(plan) => plan,
                Err(code) => return Ok(Err(code)),
            };
            self.writes = limits
                .screen
                .checked_add(R::Work, self.writes, plan.writes())?;
            if self.steps.len() == self.steps.capacity() {
                return Err(DisplayError::InvalidFrame);
            }
            self.steps.push(EraseStep { plan, owner: None });
        }
        self.steps
            .last_mut()
            .ok_or(DisplayError::InvalidFrame)?
            .owner = Some(id);
        Ok(Ok(()))
    }

    /// Only the planned removals are applied, so an overlapping field's untouched bytes cannot be resurrected.
    fn apply(self, frame: &mut Frame, ledger: &mut Ledger) -> Result<(), DisplayError> {
        let limits = ledger.limits();
        let final_work =
            limits
                .screen
                .checked_add(R::Work, frame.cells.len(), frame.fields.len())?;
        ledger.screen.ensure(
            R::Work,
            limits
                .screen
                .checked_add(R::Work, self.writes, final_work)?,
        )?;
        ledger.screen.charge(R::Work, self.writes)?;
        for step in self.steps {
            dbcs::apply_physical_erasure(frame, step.plan)?;
            if let Some(owner) = step.owner {
                modified(frame, owner, ledger)?;
            }
        }
        super::super::write::finalize(frame, ledger)
    }
}

/// Prepare all selected removals before changing memory, including every affected continued segment.
pub(in crate::datastream) fn erase(
    frame: &mut Frame,
    kind: Erase,
    limits: &super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    if frame.dirty.is_some() {
        return Err(DisplayError::InvalidFrame);
    }
    if kind != Erase::Input {
        let Some((id, end)) = field_at(frame, frame.controls.cursor, ledger)? else {
            return Ok(Outcome::Operator {
                code: 5,
                cursor: None,
            });
        };
        let field = frame.fields[id];
        // Current-field buffers own active cells only; global erasure below uses the actual physical owner (D54).
        if field
            .spec
            .start
            .checked_add(field.spec.len)
            .is_none_or(|end| end > frame.cells.len())
        {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        if kind == Erase::Eof && dbcs::blocked_eof(frame, id) {
            return Ok(Outcome::Operator {
                code: 101,
                cursor: None,
            });
        }
        if field.spec.ffw.bypass() {
            return Ok(Outcome::Operator {
                code: 5,
                cursor: None,
            });
        }
        if field.spec.continued != crate::screen::field::ContinuedSegment::None {
            let mut batch = EraseBatch::new(frame.fields.len(), ledger)?;
            if let Err(code) = batch.add(frame, id, kind, ledger)? {
                return Ok(Outcome::Operator { code, cursor: None });
            }
            batch.apply(frame, ledger)?;
            return Ok(Outcome::Accepted { completion: None });
        }
        if field.spec.dbcs != crate::screen::field::DbcsType::None
            || dbcs::has_inline(frame, id, end, ledger)?
        {
            let plan = match dbcs::erasure(frame, id, end, kind, ledger)? {
                Ok(plan) => plan,
                Err(code) => return Ok(Outcome::Operator { code, cursor: None }),
            };
            let mut buffer = Buffer::new(frame, 0, frame.cells.len(), limits, ledger)?;
            ledger.screen.charge(R::Work, plan.writes())?;
            dbcs::apply_erasure(&mut buffer.cells, plan);
            let cursor = frame.controls.cursor;
            return commit_buffer(frame, id, buffer, cursor, false, limits, ledger);
        }
        let start = glyph_span(
            frame,
            if kind == Erase::Field {
                field.spec.start
            } else {
                frame.controls.cursor
            },
            ledger,
        )?
        .start;
        let end_span = glyph_span(frame, end - 1, ledger)?;
        let target_end = end.max(end_span.end);
        let declared_end = field.spec.start + field.spec.len;
        if start < field.spec.start || target_end > declared_end {
            return Ok(Outcome::Operator {
                code: 18,
                cursor: None,
            });
        }
        let mut buffer = Buffer::new(frame, field.spec.start, declared_end, limits, ledger)?;
        buffer.clear(start, target_end, ledger)?;
        let cursor = frame.controls.cursor;
        return commit_buffer(frame, id, buffer, cursor, false, limits, ledger);
    }
    use super::super::continued::read_owner;
    use crate::screen::field::ContinuedSegment;
    let mut count = 0;
    let mut has_continued = false;
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        if read_owner(field) && !field.spec.ffw.bypass() && field.spec.ffw.modified() {
            count += 1;
            has_continued |= field.spec.continued == ContinuedSegment::First;
        }
    }
    let mut batch = EraseBatch::new(
        if has_continued {
            frame.fields.len()
        } else {
            count
        },
        ledger,
    )?;
    for (id, field) in frame.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if read_owner(field)
            && !field.spec.ffw.bypass()
            && field.spec.ffw.modified()
            && let Err(code) = batch.add(frame, id, Erase::Field, ledger)?
        {
            return Ok(Outcome::Operator { code, cursor: None });
        }
    }
    if frame.controls.home >= frame.cells.len() {
        return Err(DisplayError::InvalidFrame);
    }
    batch.apply(frame, ledger)?;
    frame.controls.cursor = frame.controls.home;
    Ok(Outcome::Accepted { completion: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{
            DisplayConfig, DisplayState,
            frame::{DbcsRole, Translated, UnicodeRole},
            limits::DisplayLimits,
        },
        screen::{limits::ScreenLimits, model::PublicContent},
        terminal_type::ScreenSize,
    };
    /// Synthetic physical occupation is independent of source object formats and public mutable state.
    fn state() -> DisplayState {
        DisplayState::new(
            DisplayConfig {
                ccsid: 1399,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap()
    }
    /// Set a complete two-column pair while preserving metadata-only debug and the producer's explicit physical width.
    fn pair_at(frame: &mut Frame, at: usize, text: Translated, unicode: bool) {
        for (i, role) in [DbcsRole::Lead, DbcsRole::Trail].into_iter().enumerate() {
            let cell = &mut frame.cells[at + i];
            cell.host = 64;
            cell.translated = text;
            cell.dbcs = role;
            cell.unicode = if unicode {
                Some(if i == 0 {
                    UnicodeRole::Lead
                } else {
                    UnicodeRole::Trail
                })
            } else {
                None
            };
        }
    }
    /// A real retained format can address both slices; this helper supplies metadata through the normal SF parser.
    fn retained_field_state() -> DisplayState {
        let mut s = state();
        let record = crate::protocol::gds::build_record(
            2,
            &[4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 72, 0, 32, 0, 8],
            crate::protocol::gds::RecordOptions::default(),
        )
        .unwrap();
        s.apply_record(&record).unwrap();
        s.frame.inactive = s.frame.cells[100..108].to_vec().into_boxed_slice();
        s
    }
    /// Global removal follows whole glyphs across storage slices while caret queries stay active-only.
    #[test]
    fn global_erasure_closes_four_across_active_inactive_without_widening_caret_spans() {
        let mut s = retained_field_state();
        // Build the complete owner before splitting its physical storage at the active boundary.
        for (at, unit, role) in [
            (1918, 0xd840, DbcsRole::Lead),
            (1919, 0xd840, DbcsRole::Trail),
            (1920, 0xdc0b, DbcsRole::Lead),
            (1921, 0xdc0b, DbcsRole::Trail),
        ] {
            let cell = s.frame.physical_mut(at).unwrap();
            cell.host = 64;
            cell.translated = Translated::WireUnit(unit);
            cell.dbcs = role;
            cell.unicode = Some(if role == DbcsRole::Lead {
                UnicodeRole::Lead
            } else {
                UnicodeRole::Trail
            });
        }
        s.frame.physical_mut(1920).unwrap().nls =
            Some(super::super::super::frame::NlsMarker::Begin);
        s.frame.fields[0].spec.start = 1918;
        s.frame.fields[0].spec.len = 4;
        s.frame.fields[0].spec.input_len = 4;
        let mut ledger = Ledger::new(s.limits, 0).unwrap();
        assert_eq!(
            physical_glyph_span(&s.frame, 1920, &mut ledger).unwrap(),
            Span {
                start: 1918,
                end: 1922
            }
        );
        assert_eq!(
            glyph_span(&s.frame, 1919, &mut ledger).unwrap(),
            Span {
                start: 1918,
                end: 1920
            }
        );
        assert!(glyph_span(&s.frame, 1920, &mut ledger).is_err());
        s.frame.fields[0].spec.dbcs = crate::screen::field::DbcsType::Pure;
        s.frame.controls.cursor = 1918;
        for kind in [Erase::Field, Erase::Eof] {
            assert!(matches!(
                erase(&mut s.frame, kind, &s.limits, &mut ledger),
                Err(DisplayError::InvalidAddress { offset: 0 })
            ));
            assert_eq!(s.frame.physical(1920).unwrap().host, 64);
        }
        s.frame.fields[0].spec.dbcs = crate::screen::field::DbcsType::None;
        s.frame.controls.cursor = 0;
        assert!(matches!(
            erase(&mut s.frame, Erase::Input, &s.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        for at in 1918..1922 {
            let cell = s.frame.physical(at).unwrap();
            assert_eq!(cell.host, 0);
            assert!(cell.unicode.is_none() && cell.dbcs == DbcsRole::None);
        }
        assert!(
            s.frame.physical(1920).unwrap().nls
                == Some(super::super::super::frame::NlsMarker::Begin)
        );
    }
    /// A later broken glyph must refuse every planned removal and inactive MDT writes remain checked.
    #[test]
    fn inactive_mdt_and_late_broken_global_field_use_checked_physical_ownership() {
        let mut s = retained_field_state();
        let mut last = s.frame.fields[0];
        last.spec.start = 1922;
        last.spec.len = 4;
        last.spec.input_len = 4;
        last.spec.ffw = crate::screen::field::Ffw::new(0x4000);
        s.frame.fields = vec![s.frame.fields[0], last].into_boxed_slice();
        let mut ledger = Ledger::new(s.limits, 0).unwrap();
        modified(&mut s.frame, 1, &mut ledger).unwrap();
        assert!(s.frame.physical(1921).unwrap().input_mdt);
        assert!(s.frame.fields[1].spec.ffw.modified() && s.frame.controls.master_mdt);
        s.frame.fields[1].spec.dbcs = crate::screen::field::DbcsType::Pure;
        s.frame.physical_mut(1922).unwrap().dbcs = DbcsRole::Lead;
        s.frame.cells[2].host = 193;
        assert!(matches!(
            erase(&mut s.frame, Erase::Input, &s.limits, &mut ledger).unwrap(),
            Outcome::Operator { code: 101, .. }
        ));
        assert_eq!(s.frame.cells[2].host, 193);
        assert!(s.frame.physical(1922).unwrap().dbcs == DbcsRole::Lead);
    }
    /// Full scalar Two and genuine wire-unit Four share their exact span truth with the public projection, including row crossing.
    #[test]
    fn scalar_two_wire_four_and_public_projection_use_identical_complete_spans() {
        let mut s = state();
        pair_at(&mut s.frame, 79, Translated::Scalar('漢'), false);
        pair_at(&mut s.frame, 100, Translated::WireUnit(0xd840), true);
        pair_at(&mut s.frame, 102, Translated::WireUnit(0xdc0b), true);
        pair_at(&mut s.frame, 200, Translated::Scalar('𠀋'), true);
        for (at, start, end) in [
            (79, 79, 81),
            (80, 79, 81),
            (100, 100, 104),
            (101, 100, 104),
            (102, 100, 104),
            (103, 100, 104),
            (200, 200, 202),
            (201, 200, 202),
        ] {
            assert_eq!(
                glyph_span(&s.frame, at, &mut Ledger::new(s.limits, 0).unwrap()).unwrap(),
                Span { start, end }
            );
        }
        let screen = s
            .screen(&ScreenLimits::default())
            .unwrap()
            .snapshot(&ScreenLimits::default())
            .unwrap();
        assert!(matches!(
            screen.cells()[79].content,
            PublicContent::Glyph {
                columns: Columns::Two,
                ch: '漢'
            }
        ));
        assert!(matches!(
            screen.cells()[100].content,
            PublicContent::Glyph {
                columns: Columns::Four,
                ch: '𠀋'
            }
        ));
        assert!(matches!(
            screen.cells()[200].content,
            PublicContent::Glyph {
                columns: Columns::Two,
                ch: '𠀋'
            }
        ));
        for at in [80, 101, 102, 103, 201] {
            assert_eq!(screen.cells()[at].content, PublicContent::Trail);
        }
    }
    /// Replacement closes every touched glyph and refuses to cross an allowed field extent rather than dropping a neighboring half.
    #[test]
    fn replacement_is_nonmutating_and_closes_both_ends_inside_bounded_extent() {
        let mut s = state();
        pair_at(&mut s.frame, 79, Translated::Scalar('漢'), false);
        let before = s.frame.cells.clone();
        let plan = EditPlan::replacement(
            &s.frame,
            Span { start: 78, end: 84 },
            80,
            Columns::One,
            &mut Ledger::new(s.limits, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(plan.replaced, Span { start: 79, end: 81 });
        let plan = EditPlan::replacement(
            &s.frame,
            Span { start: 78, end: 84 },
            78,
            Columns::Two,
            &mut Ledger::new(s.limits, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(plan.replaced, Span { start: 78, end: 81 });
        assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
        for allowed in [
            Span { start: 80, end: 84 },
            Span { start: 78, end: 80 },
            Span {
                start: 0,
                end: usize::MAX,
            },
        ] {
            assert!(
                EditPlan::replacement(
                    &s.frame,
                    allowed,
                    80,
                    Columns::One,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .is_err()
            );
        }
        assert_eq!(
            EditPlan::replacement(
                &s.frame,
                Span {
                    start: 0,
                    end: 1920
                },
                1919,
                Columns::Two,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap_err(),
            DisplayError::InvalidAddress { offset: 0 }
        );
        assert_eq!(
            EditPlan::replacement(
                &s.frame,
                Span {
                    start: 0,
                    end: 1920
                },
                2,
                Columns::Four,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap_err(),
            DisplayError::Encoding
        );
    }
    /// Broken role correspondence preserves independent cells, and position/budget bounds are fixed failures without payload.
    #[test]
    fn broken_pairs_and_resource_bounds_never_invent_a_span_or_expose_text() {
        let mut s = state();
        pair_at(&mut s.frame, 2, Translated::Scalar('秘'), false);
        s.frame.cells[3].translated = Translated::Scalar('密');
        let span = glyph_span(&s.frame, 3, &mut Ledger::new(s.limits, 0).unwrap()).unwrap();
        assert_eq!(span, Span { start: 3, end: 4 });
        assert!(!format!("{span:?}").contains("秘密"));
        for work in [0, 31, 32] {
            let limits = DisplayLimits {
                screen: ScreenLimits {
                    max_work: work,
                    ..Default::default()
                },
                ..Default::default()
            };
            assert_eq!(
                glyph_span(&s.frame, 3, &mut Ledger::new(limits, 0).unwrap()).is_ok(),
                work == 32
            );
        }
        assert!(glyph_span(&s.frame, usize::MAX, &mut Ledger::new(s.limits, 0).unwrap()).is_err());
        assert_eq!(
            glyph_span(&s.frame, 1919, &mut Ledger::new(s.limits, 0).unwrap()).unwrap(),
            Span {
                start: 1919,
                end: 1920
            }
        );
    }
}

#[cfg(test)]
#[path = "edit_operation_tests.rs"]
mod operation_tests;

mod continued;
mod dbcs;
mod unicode_chain;
pub(in crate::datastream) mod wrap;
