//! Native v2 is current-only (native-display-input D9/architecture); native-display-datastream D6 describes the prior native save boundary.
//! DS5250::processSaveScreen/processCommand and Save5250Net::restoreNetPlanes/restoreNetNulls select state; this module owns its own bounded 48/12/17 binary layout.
use super::{
    DisplayConfig,
    error::{DisplayError, DisplayResource as D},
    frame::{DbcsRole, Frame, FrameField, NlsMarker, PhysicalCell, Translated, UnicodeRole},
    limits::{DisplayLimits, Ledger},
};
use crate::screen::{
    attributes::DisplayAttribute,
    error::ScreenResource as R,
    field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression, SelfCheck, UnicodeField},
    geometry::Geometry,
    model::NavigationState,
    scrollbar::ScrollbarGlyph,
};
const MAGIC: &[u8; 4] = b"N5SF";
const HEADER: usize = 48;
const CELL: usize = 12;
const FIELD: usize = 17;
const FIELD_WORD_WRAP: u8 = 0x04;
const CONTINUATION_ORPHANED: u16 = 0x0800;
const INVALID: DisplayError = DisplayError::InvalidSavedPayload;

mod grid;
mod highlight;
mod mouse;
mod scrollbar;
mod selection;
mod window;

/// Physical chunks are row-strided; their width may cross a row boundary while every flat chunk stays within the plane.
#[derive(Clone, Copy)]
pub(super) struct Region {
    pub(super) row: usize,
    pub(super) col: usize,
    pub(super) depth: usize,
    pub(super) width: usize,
    pub(super) full: bool,
}
impl Region {
    /// Full-area fallback retains full restore semantics independently of the command's partial response framing.
    pub(super) fn full(frame: &Frame) -> Self {
        Self {
            row: 0,
            col: 0,
            depth: frame.geometry.rows(),
            width: frame.geometry.cols(),
            full: true,
        }
    }
    /// Source individual guards select full fallback; actual adopted flat row-strided extent is checked safely.
    pub(super) fn partial(frame: &Frame, bytes: [u8; 5]) -> Result<Self, DisplayError> {
        let row = usize::from(bytes[0]);
        let col = usize::from(bytes[1]);
        let depth = usize::from(bytes[3]);
        let width = usize::from(bytes[4]);
        if row == 0
            || row >= frame.geometry.rows().saturating_sub(2)
            || depth == 0
            || depth >= frame.geometry.rows().saturating_sub(2)
            || col == 0
            || col >= frame.geometry.cols().saturating_sub(6)
            || width == 0
            || width >= frame.geometry.cols().saturating_sub(6)
        {
            return Ok(Self::full(frame));
        }
        let region = Self {
            row: row - 1,
            col: col - 1,
            depth,
            width: width + 6,
            full: false,
        };
        region
            .validate(frame.geometry)
            .map_err(|_| DisplayError::InvalidAddress { offset: 0 })?;
        Ok(region)
    }
    /// All range arithmetic is checked before count, allocation, or row slice access.
    fn validate(self, geometry: Geometry) -> Result<(), DisplayError> {
        if self.depth == 0
            || self.width == 0
            || self.row >= geometry.rows()
            || self.col >= geometry.cols()
        {
            return Err(INVALID);
        }
        let last = self
            .row
            .checked_add(self.depth - 1)
            .and_then(|row| row.checked_mul(geometry.cols()))
            .and_then(|at| at.checked_add(self.col))
            .and_then(|at| at.checked_add(self.width))
            .ok_or(INVALID)?;
        if last > geometry.len() {
            return Err(INVALID);
        }
        if self.full
            && (self.row != 0
                || self.col != 0
                || self.depth != geometry.rows()
                || self.width != geometry.cols())
        {
            return Err(INVALID);
        }
        Ok(())
    }
    /// A count never expands overlapping chunks into hidden spare capacity.
    fn cells(self) -> Result<usize, DisplayError> {
        self.depth.checked_mul(self.width).ok_or(INVALID)
    }
    /// The restore SBA is a protocol transition, not the saved write address.
    pub(super) fn restored_sba(self, geometry: Geometry) -> Result<usize, DisplayError> {
        if self.full {
            Ok(0)
        } else {
            (self.row + self.depth - 1)
                .checked_mul(geometry.cols())
                .and_then(|v| v.checked_add(self.col))
                .and_then(|v| v.checked_add(self.width))
                .map(|end| end % geometry.len())
                .ok_or(INVALID)
        }
    }
}
/// Only selected controls are persisted; runtime MC/latches/lights/external NLS ownership are not cloned.
#[derive(Clone, Copy)]
pub(super) struct Selected {
    pub(super) cursor: usize,
    pub(super) home: usize,
    pub(super) ic: Option<usize>,
    pub(super) message_row: usize,
    pub(super) pending_aid: u8,
    pub(super) master_mdt: bool,
    pub(super) pending_read: u8,
    pub(super) pf: [u8; 3],
    pub(super) row1: DisplayAttribute,
    pub(super) insert: bool,
    pub(super) locked: bool,
    pub(super) cursor_move: bool,
    pub(super) continuation_orphaned: bool,
    pub(super) navigation: NavigationState,
}
/// A borrowed checked plan contains no host-body debug implementation or input-sized allocation.
pub(super) struct Plan<'a> {
    pub(super) geometry: Geometry,
    pub(super) region: Region,
    pub(super) selected: Selected,
    pub(super) field_count: usize,
    pub(super) total: usize,
    compact_cells: bool,
    data: &'a [u8],
    physical_bound: usize,
    ccsid: u32,
    selections: selection::SelectionPlan<'a>,
    scrollbars: scrollbar::ScrollbarPlan<'a>,
    pointer: mouse::PointerPlan<'a>,
    highlight: highlight::Plan<'a>,
    grid: grid::GridPlan<'a>,
    windows: window::WindowPlan<'a>,
}

impl Plan<'_> {
    pub(super) fn grid_bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        self.grid
            .retained_bytes(self.geometry, self.region.full, limits)
    }

    pub(super) fn selection_bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        limits.checked_add(
            D::RetainedBytes,
            self.selections.retained_bytes(),
            self.scrollbars.retained_bytes(),
        )
    }

    pub(super) fn window_bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        self.windows.retained_bytes(limits)
    }
}
/// Decode arrays become candidate scratch ownership only after the whole borrowed payload is valid.
pub(super) struct Decoded {
    pub(super) geometry: Geometry,
    pub(super) region: Region,
    pub(super) selected: Selected,
    pub(super) cells: Box<[PhysicalCell]>,
    pub(super) fields: Box<[FrameField]>,
    grid: grid::DecodedGrids,
    windows: crate::screen::window::WindowSet,
    selections: super::selection::SelectionSet,
    mouse: super::mouse::Mouse,
    pointer_first: Option<usize>,
    highlight_focus: Option<super::highlight::Focus>,
}
/// No dynamic wire diagnostic is constructed on malformed native bytes.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Cursor<'a> {
    /// Checked slicing advances only after the whole width exists.
    fn bytes(&mut self, count: usize) -> Result<&'a [u8], DisplayError> {
        let end = self.at.checked_add(count).ok_or(INVALID)?;
        let data = self.bytes.get(self.at..end).ok_or(INVALID)?;
        self.at = end;
        Ok(data)
    }
    /// Byte metadata has no text fallback.
    fn byte(&mut self) -> Result<u8, DisplayError> {
        Ok(self.bytes(1)?[0])
    }
    /// The format fixes endianness independently of host alignment.
    fn word(&mut self) -> Result<u16, DisplayError> {
        let b = self.bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    /// Scalars and declared lengths are checked before narrowing to usize/u16.
    fn dword(&mut self) -> Result<u32, DisplayError> {
        let b = self.bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
}
/// Exact-capacity emission refuses overflow before Vec growth can escape the reservation.
struct Emit {
    bytes: Vec<u8>,
    limit: usize,
}
impl Emit {
    /// The caller has already reserved this one owned output buffer.
    fn new(len: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(len),
            limit: len,
        }
    }
    /// Never silently grow beyond the counted wire width.
    fn bytes(&mut self, data: &[u8]) -> Result<(), DisplayError> {
        if data.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(INVALID);
        }
        self.bytes.extend_from_slice(data);
        Ok(())
    }
    /// Every ordinal is explicit native format metadata, not a Rust enum layout.
    fn byte(&mut self, value: u8) -> Result<(), DisplayError> {
        self.bytes(&[value])
    }
    /// Reject an unrepresentable state instead of truncating an index.
    fn word(&mut self, value: usize) -> Result<(), DisplayError> {
        self.bytes(&u16::try_from(value).map_err(|_| INVALID)?.to_be_bytes())
    }
    /// Fixed scalar/length values retain all their bits.
    fn dword(&mut self, value: u32) -> Result<(), DisplayError> {
        self.bytes(&value.to_be_bytes())
    }
    /// Moving the exact buffer creates no second body allocation.
    fn finish(self) -> Result<Box<[u8]>, DisplayError> {
        if self.bytes.len() != self.limit {
            return Err(INVALID);
        }
        Ok(self.bytes.into_boxed_slice())
    }
}
/// Fixed-width counts cannot overflow into a small allocation or bypass SavedBytes.
fn size(region: Region, fields: usize, limits: &DisplayLimits) -> Result<usize, DisplayError> {
    let cells = limits.checked_product(D::SavedBytes, region.cells()?, CELL)?;
    let field = limits.checked_product(D::SavedBytes, fields, FIELD)?;
    limits.checked_add(
        D::SavedBytes,
        HEADER,
        limits.checked_add(D::SavedBytes, cells, field)?,
    )
}
/// Scalar and unit tags are deliberately disjoint so lone wire surrogates remain private.
fn cell_read(c: &mut Cursor<'_>) -> Result<PhysicalCell, DisplayError> {
    let host = c.byte()?;
    let marker = c.byte()?;
    let attribute = DisplayAttribute::new(c.byte()?).map_err(|_| INVALID)?;
    let flags = c.byte()?;
    let scrollbar = match flags >> 2 {
        0 => None,
        tag => Some(ScrollbarGlyph::from_tag(tag).ok_or(INVALID)?),
    };
    let nls = match c.byte()? {
        0 => None,
        1 => Some(NlsMarker::Begin),
        2 => Some(NlsMarker::End),
        _ => return Err(INVALID),
    };
    let dbcs = match c.byte()? {
        0 => DbcsRole::None,
        1 => DbcsRole::Lead,
        2 => DbcsRole::Trail,
        3 => DbcsRole::Broken,
        4 => DbcsRole::FieldOnly,
        5 => DbcsRole::FieldPure,
        6 => DbcsRole::FieldEither,
        7 => DbcsRole::FieldOpen,
        8 => DbcsRole::ShiftOut,
        9 => DbcsRole::ShiftIn,
        _ => return Err(INVALID),
    };
    let unicode = match c.byte()? {
        0 => None,
        1 => Some(UnicodeRole::One),
        2 => Some(UnicodeRole::Lead),
        3 => Some(UnicodeRole::Trail),
        4 => Some(UnicodeRole::EncodedByte),
        _ => return Err(INVALID),
    };
    let tag = c.byte()?;
    let value = c.dword()?;
    let translated = match tag {
        0 => Translated::Scalar(char::from_u32(value).ok_or(INVALID)?),
        1 => Translated::WireUnit(u16::try_from(value).map_err(|_| INVALID)?),
        _ => return Err(INVALID),
    };
    if let Some(glyph) = scrollbar
        && (glyph.paint.wire(glyph.axis).to_be_bytes()[1] != host
            || !matches!(translated, Translated::Scalar(_))
            || unicode.is_some()
            || marker != 0)
    {
        return Err(INVALID);
    }
    let marker = if marker == 0 {
        None
    } else {
        let attr = DisplayAttribute::new(marker).map_err(|_| INVALID)?;
        if marker != host || flags & 2 == 0 {
            return Err(INVALID);
        }
        Some(attr)
    };
    Ok(PhysicalCell {
        host,
        scrollbar,
        marker,
        attribute,
        input_mdt: flags & 1 != 0,
        field_attribute: flags & 2 != 0,
        nls,
        dbcs,
        unicode,
        translated,
    })
}
/// Field caches are rebuilt after restore; only declaration and actual Either activation are serialized.
fn field_read(c: &mut Cursor<'_>, physical: usize) -> Result<FrameField, DisplayError> {
    let start = usize::from(c.word()?);
    let len = usize::from(c.word()?);
    let ffw = Ffw::new(c.word()?);
    let dbcs = match c.byte()? {
        0 => DbcsType::None,
        1 => DbcsType::Only,
        2 => DbcsType::Pure,
        3 => DbcsType::Either,
        4 => DbcsType::Open,
        _ => return Err(INVALID),
    };
    let continued = match c.byte()? {
        0 => ContinuedSegment::None,
        1 => ContinuedSegment::First,
        2 => ContinuedSegment::Middle,
        3 => ContinuedSegment::Last,
        _ => return Err(INVALID),
    };
    let tag = c.byte()?;
    let target = usize::from(c.word()?);
    let progress = match (tag, target) {
        (0, 0) => Progression::None,
        (1, 0) => Progression::Sequential,
        (2, 1..) => Progression::To(target),
        _ => return Err(INVALID),
    };
    let ccsid = c.word()?;
    let max_return = c.word()?;
    let self_check = match c.byte()? {
        0 => None,
        1 => Some(SelfCheck::Mod10),
        2 => Some(SelfCheck::Mod11),
        _ => return Err(INVALID),
    };
    let active = c.byte()?;
    if active & !(3 | FIELD_WORD_WRAP) != 0 || (active & 1 != 0 && dbcs != DbcsType::Either) {
        return Err(INVALID);
    }
    let spec = FieldSpec {
        start,
        len,
        input_len: len,
        ffw,
        attribute: DisplayAttribute::default(),
        dbcs,
        continued,
        progress,
        unicode: (ccsid != 0).then_some(UnicodeField { ccsid }),
        max_return_bytes: (max_return != 0).then_some(max_return),
        self_check,
    };
    spec.validate_physical_shape(physical)
        .map_err(|_| INVALID)?;
    Ok(FrameField {
        order: 0,
        spec,
        either_active: active & 1 != 0,
        exit_ready: active & 2 != 0,
        word_wrap: active & FIELD_WORD_WRAP != 0,
        pointer_aid: None,
        highlight: None,
    })
}
fn is_simple_ascii_cell(c: PhysicalCell) -> Option<u8> {
    if c.marker.is_none()
        && !c.input_mdt
        && !c.field_attribute
        && c.scrollbar.is_none()
        && c.nls.is_none()
        && c.dbcs == DbcsRole::None
        && c.unicode.is_none()
        && let Translated::Scalar(ch) = c.translated
        && ch.is_ascii()
    {
        return Some(ch as u8);
    }
    None
}

fn encode_cells_compact(
    cells: &[PhysicalCell],
    region: Region,
    cols: usize,
) -> Result<Vec<u8>, DisplayError> {
    let mut flat = Vec::with_capacity(region.cells()?);
    for row in region.row..region.row + region.depth {
        let at = row * cols + region.col;
        flat.extend_from_slice(&cells[at..at + region.width]);
    }
    let mut out = Vec::with_capacity(flat.len().min(4096));
    let mut i = 0;
    while i < flat.len() {
        let cell = flat[i];
        let mut rep = 1usize;
        while i + rep < flat.len() && rep < usize::from(u16::MAX) && flat[i + rep] == cell {
            rep += 1;
        }
        if rep >= 2 {
            out.push(0);
            out.extend_from_slice(&(rep as u16).to_be_bytes());
            let mut tmp = Emit::new(CELL);
            cell_write(&mut tmp, cell)?;
            out.extend_from_slice(&tmp.finish()?);
            i += rep;
            continue;
        }
        if let Some(first_ascii) = is_simple_ascii_cell(cell) {
            let attr = cell.attribute.raw();
            let mut run = vec![(cell.host, first_ascii)];
            let mut j = i + 1;
            while j < flat.len() && run.len() < usize::from(u8::MAX) {
                if j + 1 < flat.len() && flat[j] == flat[j + 1] {
                    break;
                }
                let next = flat[j];
                if next.attribute.raw() != attr {
                    break;
                }
                let Some(ascii) = is_simple_ascii_cell(next) else {
                    break;
                };
                run.push((next.host, ascii));
                j += 1;
            }
            out.push(1);
            out.push(attr);
            out.push(run.len() as u8);
            for (host, ascii) in run {
                out.push(host);
                out.push(ascii);
            }
            i = j;
            continue;
        }
        out.push(2);
        let mut tmp = Emit::new(CELL);
        cell_write(&mut tmp, cell)?;
        out.extend_from_slice(&tmp.finish()?);
        i += 1;
    }
    Ok(out)
}

fn read_cells_compact(
    c: &mut Cursor<'_>,
    expected: usize,
    mut out: Option<&mut Vec<PhysicalCell>>,
) -> Result<(), DisplayError> {
    let mut produced = 0usize;
    while produced < expected {
        match c.byte()? {
            0 => {
                let count = usize::from(c.word()?);
                if count < 2 || produced.checked_add(count).is_none_or(|n| n > expected) {
                    return Err(INVALID);
                }
                let cell = cell_read(c)?;
                if let Some(ref mut vec) = out {
                    for _ in 0..count {
                        vec.push(cell);
                    }
                }
                produced += count;
            }
            1 => {
                let attribute = DisplayAttribute::new(c.byte()?).map_err(|_| INVALID)?;
                let count = usize::from(c.byte()?);
                if count == 0 || produced.checked_add(count).is_none_or(|n| n > expected) {
                    return Err(INVALID);
                }
                for _ in 0..count {
                    let host = c.byte()?;
                    let ascii = c.byte()?;
                    if !ascii.is_ascii() {
                        return Err(INVALID);
                    }
                    if let Some(ref mut vec) = out {
                        vec.push(PhysicalCell {
                            host,
                            scrollbar: None,
                            marker: None,
                            attribute,
                            input_mdt: false,
                            field_attribute: false,
                            nls: None,
                            dbcs: DbcsRole::None,
                            unicode: None,
                            translated: Translated::Scalar(char::from(ascii)),
                        });
                    }
                }
                produced += count;
            }
            2 => {
                let cell = cell_read(c)?;
                if let Some(ref mut vec) = out {
                    vec.push(cell);
                }
                produced += 1;
            }
            _ => return Err(INVALID),
        }
    }
    Ok(())
}

/// Whole-payload validation precedes all decoded array allocations; a trailing command remains borrowed by the dispatcher.
pub(super) fn plan<'a>(
    bytes: &'a [u8],
    config: DisplayConfig,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    available_physical: usize,
) -> Result<Plan<'a>, DisplayError> {
    let mut c = Cursor { bytes, at: 0 };
    if c.bytes(4)? != MAGIC {
        return Err(INVALID);
    }
    let version = c.byte()?;
    let compact_cells = match version {
        2 => false,
        3 => true,
        _ => return Err(INVALID),
    };
    let full = match c.byte()? {
        0 => true,
        1 => false,
        _ => return Err(INVALID),
    };
    if usize::from(c.word()?) != HEADER {
        return Err(INVALID);
    }
    let total = usize::try_from(c.dword()?).map_err(|_| INVALID)?;
    limits.check(D::SavedBytes, total)?;
    c.bytes = bytes.get(..total).ok_or(INVALID)?;
    if c.dword()? != config.ccsid {
        return Err(INVALID);
    }
    let rows = usize::from(c.word()?);
    let cols = usize::from(c.word()?);
    if !matches!((rows, cols), (24, 80) | (27, 132)) {
        return Err(INVALID);
    }
    if (rows, cols) == (27, 132) && config.alternate != crate::terminal_type::ScreenSize::Size27x132
    {
        return Err(INVALID);
    }
    let geometry = Geometry::new(rows, cols, &limits.screen)?;
    let physical_bound = available_physical.max(geometry.len());
    let region = Region {
        row: usize::from(c.word()?),
        col: usize::from(c.word()?),
        depth: usize::from(c.word()?),
        width: usize::from(c.word()?),
        full,
    };
    region.validate(geometry)?;
    let field_count = usize::from(c.word()?);
    limits.screen.check(R::Fields, field_count)?;
    if field_count > 600 {
        return Err(INVALID);
    }
    if !compact_cells && total < size(region, field_count, limits)? {
        return Err(INVALID);
    }
    if compact_cells {
        let min_size = limits.checked_add(
            D::SavedBytes,
            HEADER,
            limits.checked_product(D::SavedBytes, field_count, FIELD)?,
        )?;
        if total < min_size {
            return Err(INVALID);
        }
    }
    let flags = c.word()?;
    if flags
        & !(31
            | grid::SOURCE_FLAG
            | grid::VISIBLE_FLAG
            | window::FLAG
            | selection::FLAG
            | selection::HOST_AID_FLAG
            | scrollbar::FLAG
            | mouse::FLAG
            | highlight::FLAG
            | CONTINUATION_ORPHANED)
        != 0
    {
        return Err(INVALID);
    }
    let cursor = usize::from(c.word()?);
    let home = usize::from(c.word()?);
    let ic = c.word()?;
    let message_row = usize::from(c.word()?);
    if cursor >= geometry.len()
        || home >= geometry.len()
        || (ic != u16::MAX && usize::from(ic) >= geometry.len())
        || message_row == 0
        || message_row > rows
    {
        return Err(INVALID);
    }
    let pending_aid = c.byte()?;
    // Choice definitions can specify a host AID outside the public key vocabulary (selection D5).
    if selection::is_host_aid(pending_aid) != (flags & selection::HOST_AID_FLAG != 0) {
        return Err(INVALID);
    }
    let pending_read = c.byte()?;
    if !matches!(pending_read, 0 | 6 | 7 | 9 | 0x42 | 0x52 | 0x82) {
        return Err(INVALID);
    }
    let pf = [c.byte()?, c.byte()?, c.byte()?];
    let row1 = DisplayAttribute::new(c.byte()?).map_err(|_| INVALID)?;
    if c.word()? != 0 {
        return Err(INVALID);
    }
    let selected = Selected {
        cursor,
        home,
        ic: (ic != u16::MAX).then_some(usize::from(ic)),
        message_row,
        pending_aid,
        master_mdt: flags & 16 != 0,
        pending_read,
        pf,
        row1,
        insert: flags & 1 != 0,
        locked: flags & 2 != 0,
        cursor_move: flags & 4 != 0,
        continuation_orphaned: flags & CONTINUATION_ORPHANED != 0,
        navigation: NavigationState {
            cursor_progress: flags & 8 != 0,
        },
    };
    ledger.screen.charge(R::Work, total)?;
    if compact_cells {
        read_cells_compact(&mut c, region.cells()?, None)?;
    } else {
        for _ in 0..region.cells()? {
            cell_read(&mut c)?;
        }
    }
    let field_table_start = c.at;
    let mut open_chain = None;
    for _ in 0..field_count {
        let field = field_read(&mut c, physical_bound)?;
        let spec = field.spec;
        if spec.continued == ContinuedSegment::None {
            continue;
        }
        if selected.continuation_orphaned {
            return Err(INVALID);
        }
        match (spec.continued, open_chain) {
            (ContinuedSegment::First, None) => open_chain = Some(field.word_wrap),
            (ContinuedSegment::Middle, Some(wrap)) if wrap == field.word_wrap => {}
            (ContinuedSegment::Last, Some(wrap)) if wrap == field.word_wrap => open_chain = None,
            _ => return Err(INVALID),
        }
    }
    let field_table = &c.bytes[field_table_start..c.at];
    let grid = grid::GridPlan::parse(&mut c, geometry, region, flags, limits, ledger)?;
    let windows = window::WindowPlan::parse(&mut c, geometry, flags, limits)?;
    let selections = selection::SelectionPlan::parse(&mut c, geometry, field_count, flags, ledger)?;
    let scrollbars = scrollbar::ScrollbarPlan::parse(
        &mut c,
        geometry,
        flags,
        field_count + selections.count(),
        field_count + selections.fields(),
        ledger,
    )?;
    let pointer =
        mouse::PointerPlan::parse(&mut c, flags, geometry, region, field_count, pending_aid)?;
    let highlight =
        highlight::Plan::parse(&mut c, flags, field_table, geometry, physical_bound, ledger)?;
    if c.at != total {
        return Err(INVALID);
    }
    Ok(Plan {
        geometry,
        region,
        selected,
        field_count,
        total,
        compact_cells,
        data: &bytes[..total],
        physical_bound,
        ccsid: config.ccsid,
        selections,
        scrollbars,
        pointer,
        highlight,
        grid,
        windows,
    })
}
/// Decode repeats only the validated immutable bytes after reserving the actual two owned arrays.
pub(super) fn decode(
    plan: Plan<'_>,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Decoded, DisplayError> {
    let count = plan.region.cells()?;
    ledger.reserve(limits.checked_product(D::WorkingBytes, count, size_of::<PhysicalCell>())?)?;
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        plan.field_count,
        size_of::<FrameField>(),
    )?)?;
    ledger
        .screen
        .charge(R::Work, count.checked_add(plan.field_count).ok_or(INVALID)?)?;
    let mut c = Cursor {
        bytes: plan.data,
        at: HEADER,
    };
    let mut cells = Vec::with_capacity(count);
    if plan.compact_cells {
        read_cells_compact(&mut c, count, Some(&mut cells))?;
    } else {
        for _ in 0..count {
            cells.push(cell_read(&mut c)?);
        }
    }
    let mut fields = Vec::with_capacity(plan.field_count);
    for _ in 0..plan.field_count {
        fields.push(field_read(&mut c, plan.physical_bound)?);
    }
    let mut selections = plan
        .selections
        .decode(plan.geometry, plan.ccsid, &mut fields, ledger)?;
    plan.scrollbars
        .decode(plan.geometry, &mut fields, &mut selections, ledger)?;
    plan.pointer.decode_fields(&mut fields, ledger)?;
    plan.highlight.decode_fields(&mut fields, ledger)?;
    Ok(Decoded {
        geometry: plan.geometry,
        region: plan.region,
        selected: plan.selected,
        cells: cells.into_boxed_slice(),
        fields: fields.into_boxed_slice(),
        grid: plan.grid.decode(plan.geometry, limits, ledger)?,
        windows: plan.windows.decode(limits, ledger)?,
        selections,
        mouse: plan.pointer.mouse,
        pointer_first: plan.pointer.first,
        highlight_focus: plan.highlight.focus,
    })
}
/// Explicit ordinal encoding avoids binding persisted data to Rust's enum discriminants.
fn cell_write(e: &mut Emit, c: PhysicalCell) -> Result<(), DisplayError> {
    e.byte(c.host)?;
    e.byte(c.marker.map_or(0, DisplayAttribute::raw))?;
    e.byte(c.attribute.raw())?;
    // Restore the physical glyph provenance even if the registered scrollbar is outside the saved region.
    e.byte(
        u8::from(c.input_mdt)
            | u8::from(c.field_attribute) << 1
            | c.scrollbar.map_or(0, ScrollbarGlyph::tag) << 2,
    )?;
    e.byte(match c.nls {
        None => 0,
        Some(NlsMarker::Begin) => 1,
        Some(NlsMarker::End) => 2,
    })?;
    e.byte(match c.dbcs {
        DbcsRole::None => 0,
        DbcsRole::Lead => 1,
        DbcsRole::Trail => 2,
        DbcsRole::Broken => 3,
        DbcsRole::FieldOnly => 4,
        DbcsRole::FieldPure => 5,
        DbcsRole::FieldEither => 6,
        DbcsRole::FieldOpen => 7,
        DbcsRole::ShiftOut => 8,
        DbcsRole::ShiftIn => 9,
    })?;
    e.byte(match c.unicode {
        None => 0,
        Some(UnicodeRole::One) => 1,
        Some(UnicodeRole::Lead) => 2,
        Some(UnicodeRole::Trail) => 3,
        Some(UnicodeRole::EncodedByte) => 4,
    })?;
    match c.translated {
        Translated::Scalar(ch) => {
            e.byte(0)?;
            e.dword(u32::from(ch))
        }
        Translated::WireUnit(unit) => {
            e.byte(1)?;
            e.dword(u32::from(unit))
        }
    }
}
/// Derived input extent and physical attribute are rebuilt rather than becoming two saved truths.
fn field_write(e: &mut Emit, f: &FrameField) -> Result<(), DisplayError> {
    let s = &f.spec;
    e.word(s.start)?;
    e.word(s.len)?;
    e.word(usize::from(s.ffw.raw()))?;
    e.byte(match s.dbcs {
        DbcsType::None => 0,
        DbcsType::Only => 1,
        DbcsType::Pure => 2,
        DbcsType::Either => 3,
        DbcsType::Open => 4,
    })?;
    e.byte(match s.continued {
        ContinuedSegment::None => 0,
        ContinuedSegment::First => 1,
        ContinuedSegment::Middle => 2,
        ContinuedSegment::Last => 3,
    })?;
    let (tag, target) = match s.progress {
        Progression::None => (0, 0),
        Progression::Sequential => (1, 0),
        Progression::To(n) => (2, n),
    };
    e.byte(tag)?;
    e.word(target)?;
    e.word(usize::from(s.unicode.map_or(0, |u| u.ccsid)))?;
    e.word(usize::from(s.max_return_bytes.unwrap_or(0)))?;
    e.byte(match s.self_check {
        None => 0,
        Some(SelfCheck::Mod10) => 1,
        Some(SelfCheck::Mod11) => 2,
    })?;
    e.byte(
        u8::from(f.either_active)
            | (u8::from(f.exit_ready) << 1)
            | (u8::from(f.word_wrap) * FIELD_WORD_WRAP),
    )
}
/// Resolve only pending translation on a budgeted snapshot, preserving the live protocol owner (D31).
pub(super) fn encode(
    frame: &Frame,
    region: Region,
    config: DisplayConfig,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Box<[u8]>, DisplayError> {
    region.validate(frame.geometry)?;
    let grid = grid::Encoding::prepare(frame, region, limits, ledger)?;
    let windows_size = window::size(&frame.windows, limits)?;
    let selection_size = selection::size(frame, limits)?;
    let scrollbar_size = scrollbar::size(frame, limits)?;
    let pointer = mouse::Encoding::prepare(frame, region, ledger)?;
    let pointer_size = pointer.size(limits)?;
    let highlight = highlight::Encoding::prepare(frame, ledger)?;
    let highlight_size = highlight.size(limits)?;
    let mut snapshot = frame.scratch_standalone(limits, ledger)?;
    super::text::translate(&mut snapshot, config.ccsid, ledger)?;
    super::write::finalize(&mut snapshot, ledger)?;
    let compact_cells = encode_cells_compact(&snapshot.cells, region, frame.geometry.cols())?;
    let base_size = limits.checked_add(
        D::SavedBytes,
        limits.checked_add(D::SavedBytes, HEADER, compact_cells.len())?,
        limits.checked_product(D::SavedBytes, frame.fields.len(), FIELD)?,
    )?;
    let total = limits.checked_add(D::SavedBytes, base_size, grid.size(limits)?)?;
    let total = limits.checked_add(D::SavedBytes, total, windows_size)?;
    let total = limits.checked_add(D::SavedBytes, total, selection_size)?;
    let total = limits.checked_add(D::SavedBytes, total, scrollbar_size)?;
    let total = limits.checked_add(D::SavedBytes, total, pointer_size)?;
    let total = limits.checked_add(D::SavedBytes, total, highlight_size)?;
    ledger.screen.charge(
        R::Work,
        limits
            .screen
            .checked_product(R::Work, frame.windows.items.len(), 4)?,
    )?;
    frame
        .windows
        .validate(frame.geometry)
        .map_err(|_| INVALID)?;
    ledger.reserve(total)?;
    ledger.screen.charge(R::Work, total)?;
    let mut e = Emit::new(total);
    e.bytes(MAGIC)?;
    e.byte(3)?;
    e.byte(u8::from(!region.full))?;
    e.word(HEADER)?;
    e.dword(u32::try_from(total).map_err(|_| INVALID)?)?;
    e.dword(config.ccsid)?;
    e.word(frame.geometry.rows())?;
    e.word(frame.geometry.cols())?;
    e.word(region.row)?;
    e.word(region.col)?;
    e.word(region.depth)?;
    e.word(region.width)?;
    e.word(frame.fields.len())?;
    let c = &frame.controls;
    let flags = u16::from(c.insert_mode)
        | u16::from(c.keyboard_locked && !c.unlock_pending) << 1
        | u16::from(c.cursor_move_input) << 2
        | u16::from(frame.navigation.cursor_progress) << 3
        | u16::from(c.master_mdt) << 4
        | grid.flags()
        | (u16::from(windows_size != 0) * window::FLAG)
        | (u16::from(selection_size != 0) * selection::FLAG)
        | (u16::from(scrollbar_size != 0) * scrollbar::FLAG)
        | (u16::from(pointer_size != 0) * mouse::FLAG)
        | (u16::from(highlight_size != 0) * highlight::FLAG)
        | (u16::from(selection::is_host_aid(c.pending_aid)) * selection::HOST_AID_FLAG)
        | (u16::from(frame.continuation_orphaned) * CONTINUATION_ORPHANED);
    e.word(usize::from(flags))?;
    e.word(c.cursor)?;
    e.word(c.home)?;
    e.word(c.ic.unwrap_or(usize::from(u16::MAX)))?;
    e.word(c.message_row)?;
    e.byte(c.pending_aid)?;
    e.byte(c.pending_read)?;
    e.bytes(&c.pf_keys)?;
    e.byte(frame.row1_default.raw())?;
    e.word(0)?;
    e.bytes(&compact_cells)?;
    for field in &snapshot.fields {
        field_write(&mut e, field)?;
    }
    grid.emit(frame, region, &mut e)?;
    window::emit(&frame.windows, &mut e)?;
    selection::emit(frame, &mut e)?;
    scrollbar::emit(frame, &mut e)?;
    if pointer_size != 0 {
        pointer.emit(frame, &mut e)?;
    }
    if highlight_size != 0 {
        highlight.emit(frame, &mut e)?;
    }
    e.finish()
}
/// Restore selected controls without importing live MC/latch/light/external-NLS state from the saved object.
pub(super) fn restore(
    decoded: Decoded,
    frame: &mut Frame,
    config: DisplayConfig,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    limits.screen.check(R::Cells, decoded.geometry.len())?;
    let window_bytes = size_of_val(&*decoded.windows.items);
    let selection_bytes = decoded.selections.owned_bytes();
    ledger.check_retained_with_visuals(
        frame.physical_len().max(decoded.geometry.len()),
        decoded.fields.len(),
        decoded.grid.retained_bytes(decoded.region.full, limits)?,
        window_bytes,
        selection_bytes,
    )?;
    // Even a full active save leaves inactive runtime cells untouched; resolve the actual interval before overwriting its context (D31/D33).
    super::text::translate(frame, config.ccsid, ledger)?;
    frame.resize_flat(decoded.geometry, decoded.fields.len(), limits, ledger)?;
    frame.mouse = decoded.mouse;
    frame.windows = decoded.windows;
    ledger.set_windows(window_bytes);
    ledger.set_selections(selection_bytes);
    decoded
        .grid
        .restore(frame, decoded.region, decoded.fields.len(), limits, ledger)?;
    ledger.screen.charge(R::Work, decoded.cells.len())?;
    let mut at = 0;
    for row in decoded.region.row..decoded.region.row + decoded.region.depth {
        let start = row * frame.geometry.cols() + decoded.region.col;
        frame.cells[start..start + decoded.region.width]
            .copy_from_slice(&decoded.cells[at..at + decoded.region.width]);
        at += decoded.region.width;
    }
    frame.fields = decoded.fields;
    frame.dirty = None;
    let s = decoded.selected;
    frame.navigation = s.navigation;
    frame.continuation_orphaned = s.continuation_orphaned;
    frame.row1_default = s.row1;
    let c = &mut frame.controls;
    c.cursor = s.cursor;
    c.highlight_focus = decoded.highlight_focus;
    c.home = s.home;
    c.ic = s.ic;
    c.message_row = s.message_row;
    c.set_pending_aid(s.pending_aid, None);
    c.pending_aid_first = decoded.pointer_first;
    c.master_mdt |= s.master_mdt;
    c.pending_read = s.pending_read;
    c.read_pending = s.pending_read != 0;
    c.pf_keys = s.pf;
    c.insert_mode = s.insert;
    c.keyboard_locked = s.locked;
    c.cursor_move_input = s.cursor_move;
    c.write_address = decoded.region.restored_sba(decoded.geometry)?;
    c.restored = true;
    if !c.cleared_in_record {
        c.cleared = false;
    }
    super::field::restore_fields(frame, ledger)?;
    // Saved regions limit ordinary cells. ACS repaints the complete live selection catalog (F11/F14).
    for field in &decoded.selections.fields {
        super::selection::paint::draw(frame, field, config.ccsid, ledger)?;
    }
    frame.selections = decoded.selections;
    super::write::finalize(frame, ledger)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{datastream::DisplayState, terminal_type::ScreenSize};
    /// Tests use the same native constructor as real callers, with no serialized legacy fixture.
    fn native_state() -> DisplayState {
        DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size27x132,
            },
            DisplayLimits::default(),
        )
        .unwrap()
    }
    /// Begin an independent bounded operation without borrowing protocol body into diagnostics.
    fn ledger() -> Ledger {
        Ledger::new(DisplayLimits::default(), 0).unwrap()
    }
    /// Every physical typed role, scalar/unit representation and orphan survives native writer/reader.
    #[test]
    fn physical_roles_and_selected_state_roundtrip_without_runtime_context() {
        let mut state = native_state();
        let f = &mut state.frame;
        let roles = [
            DbcsRole::None,
            DbcsRole::Lead,
            DbcsRole::Trail,
            DbcsRole::Broken,
            DbcsRole::FieldOnly,
            DbcsRole::FieldPure,
            DbcsRole::FieldEither,
            DbcsRole::FieldOpen,
            DbcsRole::ShiftOut,
            DbcsRole::ShiftIn,
        ];
        for (i, role) in roles.into_iter().enumerate() {
            f.cells[i].dbcs = role;
            f.cells[i].host = 0xc1;
            f.cells[i].translated = Translated::Scalar('\u{2000b}');
        }
        for (i, role) in [
            UnicodeRole::One,
            UnicodeRole::Lead,
            UnicodeRole::Trail,
            UnicodeRole::EncodedByte,
        ]
        .into_iter()
        .enumerate()
        {
            f.cells[20 + i].unicode = Some(role);
            f.cells[20 + i].translated = Translated::WireUnit(0xd800 + i as u16);
        }
        f.cells[30].nls = Some(NlsMarker::Begin);
        f.cells[31].nls = Some(NlsMarker::End);
        f.controls.cursor = 71;
        f.controls.home = 63;
        f.controls.ic = Some(70);
        f.controls.insert_mode = true;
        f.controls.pending_read = 0x42;
        f.controls.pending_aid = 0xf1;
        f.controls.keyboard_locked = true;
        f.controls.unlock_pending = true;
        f.controls.pf_keys = [129, 64, 2];
        f.navigation.cursor_progress = true;
        let bytes = encode(
            f,
            Region::full(f),
            state.config,
            &state.limits,
            &mut ledger(),
        )
        .unwrap();
        assert!(bytes.len() < 4096);
        let mut target = native_state();
        target.frame.controls.mc = Some(500);
        target.frame.controls.read_imm = 114;
        target.frame.controls.message_waiting = true;
        target.frame.ext_nls_active = true;
        let mut l = ledger();
        let p = plan(&bytes, target.config, &target.limits, &mut l, 0).unwrap();
        assert_eq!(p.total, bytes.len());
        let d = decode(p, &target.limits, &mut l).unwrap();
        restore(d, &mut target.frame, target.config, &target.limits, &mut l).unwrap();
        assert!(
            target
                .frame
                .cells
                .iter()
                .zip(f.cells.iter())
                .all(|(a, b)| a == b)
        );
        let c = &target.frame.controls;
        assert_eq!((c.cursor, c.home, c.ic), (71, 63, Some(70)));
        assert_eq!(
            (c.pending_read, c.read_pending, c.pending_aid),
            (0x42, true, 0xf1)
        );
        assert!(c.insert_mode);
        assert!(!c.keyboard_locked);
        assert_eq!(c.mc, Some(500));
        assert_eq!(c.read_imm, 114);
        assert!(c.message_waiting && target.frame.ext_nls_active);
        assert_eq!(c.write_address, 0);
    }
    /// Every cut, reserved bit, enum ordinal, scalar and binding failure is a fixed error before decode allocations.
    #[test]
    fn strict_native_payload_rejects_all_cuts_and_invalid_tags() {
        let s = native_state();
        let bytes = encode(
            &s.frame,
            Region::full(&s.frame),
            s.config,
            &s.limits,
            &mut ledger(),
        )
        .unwrap();
        for cut in 0..bytes.len() {
            assert!(
                plan(&bytes[..cut], s.config, &s.limits, &mut ledger(), 0).is_err(),
                "cut {cut}"
            );
        }
        for (at, value) in [
            (0, 0),
            (4, 4),
            (5, 2),
            (7, 49),
            (15, 38),
            (31, 128),
            (46, 1),
            (48, 3),
            (48 + 3 + 3, 4),
            (48 + 3 + 4, 3),
            (48 + 3 + 5, 10),
            (48 + 3 + 6, 5),
            (48 + 3 + 7, 2),
        ] {
            let mut bad = bytes.to_vec();
            bad[at] = value;
            assert!(
                plan(&bad, s.config, &s.limits, &mut ledger(), 0).is_err(),
                "at {at}"
            );
        }
        let mut bad = bytes.to_vec();
        bad[48 + 3 + 8..48 + 3 + 12].copy_from_slice(&0x110000u32.to_be_bytes());
        assert!(plan(&bad, s.config, &s.limits, &mut ledger(), 0).is_err());
    }
    /// SavedBytes zero/exact/one-less is a native payload bound, independent of GDS wrapping.
    #[test]
    fn saved_byte_limit_is_exact_and_snapshot_resolution_does_not_mutate_live() {
        let mut s = native_state();
        s.frame.cells[0].host = 0xc1;
        s.frame.dirty = Some((0, 1));
        let total = encode(
            &s.frame,
            Region::full(&s.frame),
            s.config,
            &s.limits,
            &mut ledger(),
        )
        .unwrap()
        .len();
        for (limit, ok) in [(0, false), (total - 1, false), (total, true)] {
            let limits = DisplayLimits {
                max_saved_bytes: limit,
                ..s.limits
            };
            let result = encode(
                &s.frame,
                Region::full(&s.frame),
                s.config,
                &limits,
                &mut ledger(),
            );
            assert_eq!(result.is_ok(), ok);
            assert!(matches!(
                s.frame.cells[0].translated,
                Translated::WireUnit(0)
            ));
            assert_eq!(s.frame.dirty, Some((0, 1)));
            if let Ok(bytes) = result {
                let mut l = ledger();
                let p = plan(&bytes, s.config, &limits, &mut l, 0).unwrap();
                let d = decode(p, &limits, &mut l).unwrap();
                assert!(matches!(d.cells[0].translated, Translated::Scalar('A')));
            }
        }
    }
    /// Flat row-strided chunks can cross row edges; the final flat cell remains a strict safety boundary.
    #[test]
    fn partial_regions_use_flat_bounds_and_preserve_unselected_cells() {
        let mut s = native_state();
        s.frame.cells[75].host = 0xc1;
        s.frame.cells[75].translated = Translated::Scalar('A');
        let r = Region::partial(&s.frame, [1, 73, 0, 2, 7]).unwrap();
        assert!(!r.full);
        assert_eq!((r.col, r.width, r.cells().unwrap()), (72, 13, 26));
        let bytes = encode(&s.frame, r, s.config, &s.limits, &mut ledger()).unwrap();
        let mut target = native_state();
        target.frame.cells[500].host = 0xc2;
        target.frame.cells[500].translated = Translated::Scalar('B');
        let mut l = ledger();
        let d = decode(
            plan(&bytes, s.config, &s.limits, &mut l, 0).unwrap(),
            &s.limits,
            &mut l,
        )
        .unwrap();
        restore(d, &mut target.frame, s.config, &s.limits, &mut l).unwrap();
        assert_eq!(target.frame.cells[75].host, 0xc1);
        assert_eq!(target.frame.cells[500].host, 0xc2);
        assert_eq!(target.frame.controls.write_address, 165);
        assert!(
            Region {
                row: 23,
                col: 79,
                depth: 1,
                width: 2,
                full: false
            }
            .validate(s.frame.geometry)
            .is_err()
        );
        assert!(Region::partial(&s.frame, [0, 1, 0, 1, 1]).unwrap().full);
    }
}

#[cfg(test)]
mod query_facts {
    use super::*;
    use crate::{
        datastream::{
            DisplayState,
            effects::{Effect, QueryKind},
        },
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    /// Numeric query facts establish read clearing and reply intent identity without pretending to generate capability bytes.
    #[test]
    fn verified_query_controls_match_all_26_numeric_cases() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-query.json")).unwrap();
        let rows = data["cases"].as_array().unwrap();
        assert_eq!(rows.len(), 26);
        let mut counts = [0; 3];
        for row in rows {
            let config = DisplayConfig {
                ccsid: row["ccsid"].as_u64().unwrap() as u32,
                alternate: ScreenSize::Size24x80,
            };
            let mut state = DisplayState::new(config, DisplayLimits::default()).unwrap();
            let hex = row["input_hex"].as_str().unwrap();
            let body: Vec<u8> = hex
                .as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
                .collect();
            let result =
                state.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap());
            if row["sense_code"] != 0 {
                let applied = result.unwrap();
                let [Effect::SendRecord(reply)] = applied.effects.as_ref() else {
                    panic!("compound effect in a single negative reply case");
                };
                let parsed = crate::protocol::gds::parse_record(reply.as_slice()).unwrap();
                assert!(parsed.flags.err);
                assert_eq!(parsed.opcode, 0);
                assert_eq!(
                    u32::from_be_bytes(parsed.data.try_into().unwrap()),
                    row["sense_code"].as_u64().unwrap() as u32
                );
                assert_eq!(state.frame.controls.pending_read, 0);
                assert!(!state.frame.controls.read_pending);
                counts[2] += 1;
                continue;
            }
            let applied = result.unwrap();
            assert_eq!(
                state.frame.controls.pending_read,
                row["pending_read"].as_u64().unwrap() as u8
            );
            assert!(!state.frame.controls.read_pending);
            let queries: Vec<_> = applied
                .effects
                .iter()
                .filter_map(|e| {
                    if let Effect::QueryRequest(kind) = e {
                        Some(*kind)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(queries.len(), row["sentCount"].as_u64().unwrap() as usize);
            if queries.is_empty() {
                counts[1] += 1;
            } else {
                counts[0] += 1;
                let id = row["id"].as_str().unwrap();
                assert_eq!(
                    queries[0],
                    if id.starts_with("device_") {
                        QueryKind::DeviceCapabilities
                    } else if id.starts_with("unicode_") {
                        QueryKind::Unicode
                    } else {
                        QueryKind::CharsetSummary
                    }
                );
            }
            assert!(
                !applied
                    .effects
                    .iter()
                    .any(|e| matches!(e, Effect::SendRecord(_)))
            );
        }
        assert_eq!(counts, [14, 10, 2]);
    }
    /// Every complete non-six query72 length is source-defined no-reply and releases an existing READ.
    #[test]
    fn query72_non_reply_lengths_clear_pending_read_without_reply_intents() {
        use crate::protocol::gds::{RecordOptions, build_record};
        let record = |body: &[u8]| build_record(2, body, RecordOptions::default()).unwrap();
        for length in [4_usize, 5, 7, 8, 20, 255] {
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 939,
                    alternate: ScreenSize::Size27x132,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            state.apply_record(&record(&[4, 0x42, 0, 0])).unwrap();
            assert_eq!(state.frame.controls.pending_read, 0x42);
            assert!(state.frame.controls.read_pending);
            let mut body = vec![4, 0xf3];
            body.extend_from_slice(&u16::try_from(length).unwrap().to_be_bytes());
            body.extend_from_slice(&[0xd9, 0x72]);
            // A response bit must be inspected only by the length-six branch.
            body.extend(std::iter::repeat_n(0x80, length - 4));
            let applied = state.apply_record(&record(&body)).unwrap();
            assert!(applied.effects.is_empty());
            assert_eq!(state.frame.controls.pending_read, 0);
            assert!(!state.frame.controls.read_pending);
        }
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::*;
    use crate::{datastream::DisplayState, terminal_type::ScreenSize};
    /// Independent metadata includes unresolved progress and max-return without a Unicode field.
    #[test]
    fn fields_preserve_native_metadata_either_state_and_declared_privacy() {
        let limits = DisplayLimits::default();
        let config = DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        };
        let mut state = DisplayState::new(config, limits).unwrap();
        let spec = FieldSpec {
            start: 10,
            len: 8,
            input_len: 4,
            ffw: Ffw::new(0x4800),
            attribute: DisplayAttribute::default(),
            dbcs: DbcsType::Either,
            continued: ContinuedSegment::First,
            progress: Progression::To(255),
            unicode: None,
            max_return_bytes: Some(128),
            self_check: Some(SelfCheck::Mod11),
        };
        state.frame.fields = vec![FrameField {
            order: 0,
            spec,
            either_active: true,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
        }]
        .into_boxed_slice();
        let mut l = Ledger::new(limits, 0).unwrap();
        let bytes = encode(
            &state.frame,
            Region::full(&state.frame),
            config,
            &limits,
            &mut l,
        )
        .unwrap();
        assert_eq!(bytes.len(), 48 + 15 + 17);
        let d = decode(
            plan(&bytes, config, &limits, &mut l, 0).unwrap(),
            &limits,
            &mut l,
        )
        .unwrap();
        let f = &d.fields[0];
        assert!(f.either_active);
        assert_eq!(f.spec.start, 10);
        assert_eq!(f.spec.len, 8);
        assert_eq!(f.spec.ffw.raw(), 0x4800);
        assert_eq!(f.spec.progress, Progression::To(255));
        assert_eq!(f.spec.max_return_bytes, Some(128));
        assert!(f.spec.unicode.is_none());
        assert_eq!(f.spec.self_check, Some(SelfCheck::Mod11));
        let field_base = bytes.len() - FIELD;
        for at in [
            field_base + 6,
            field_base + 7,
            field_base + 8,
            field_base + 15,
            field_base + 16,
        ] {
            let mut bad = bytes.to_vec();
            bad[at] = 255;
            assert!(
                plan(
                    &bad,
                    config,
                    &limits,
                    &mut Ledger::new(limits, 0).unwrap(),
                    0
                )
                .is_err()
            );
        }
    }
    /// Snapshot ownership is reserved in addition to payload bytes, with exact and one-less limits.
    #[test]
    fn canonical_snapshot_working_preflight_is_exact_and_partial_resolves_only_current_dirty() {
        let config = DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        };
        let defaults = DisplayLimits::default();
        let source = DisplayState::new(config, defaults).unwrap();
        let payload = 48 + 15;
        // A standalone canonical clone owns a Frame header, while the enclosing receive transaction separately owns its DisplayState header.
        let exact = size_of::<Frame>() + source.frame.arrays_bytes(&defaults).unwrap() + payload;
        for (max, ok) in [(exact, true), (exact - 1, false)] {
            let limits = DisplayLimits {
                max_working_bytes: max,
                ..defaults
            };
            let result = encode(
                &source.frame,
                Region::full(&source.frame),
                config,
                &limits,
                &mut Ledger::new(limits, 0).unwrap(),
            );
            assert_eq!(result.is_ok(), ok);
        }
        let r = Region::partial(&source.frame, [1, 1, 0, 1, 1]).unwrap();
        let mut l = Ledger::new(defaults, 0).unwrap();
        let bytes = encode(&source.frame, r, config, &defaults, &mut l).unwrap();
        let mut current = DisplayState::new(config, defaults).unwrap();
        current.frame.cells[500].host = 0xc1;
        current.frame.cells[500].translated = Translated::WireUnit(0);
        current.frame.cells[501].host = 0xc2;
        current.frame.cells[501].translated = Translated::Scalar('Z');
        current.frame.dirty = Some((500, 501));
        let d = decode(
            plan(&bytes, config, &defaults, &mut l, 0).unwrap(),
            &defaults,
            &mut l,
        )
        .unwrap();
        restore(d, &mut current.frame, config, &defaults, &mut l).unwrap();
        assert!(matches!(
            current.frame.cells[500].translated,
            Translated::Scalar('A')
        ));
        assert!(matches!(
            current.frame.cells[501].translated,
            Translated::Scalar('Z')
        ));
        assert_eq!(current.frame.dirty, None);
    }
}

#[cfg(test)]
mod retained_tests {
    use super::*;
    use crate::{
        datastream::DisplayState,
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    /// Retained state includes both the deferred body and the single continuation tape, once each.
    #[test]
    fn deferred_body_retained_boundary_is_exact_before_commit() {
        let defaults = DisplayLimits::default();
        let config = DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        };
        let record = build_record(
            2,
            &[4, 3, 1, 1, 0, 1, 1, 4, 0x21, 0xc1, 4, 17, 0, 0, 0xc2],
            RecordOptions::default(),
        )
        .unwrap();
        let exact = super::super::frame::retained_bytes(&defaults, 1920, 0).unwrap()
            + 80 * size_of::<PhysicalCell>()
            + record.len()
            + 8
            + 48
            + 15;
        for (bound, ok) in [(exact, true), (exact - 1, false)] {
            let mut state = DisplayState::new(
                config,
                DisplayLimits {
                    max_retained_bytes: bound,
                    ..defaults
                },
            )
            .unwrap();
            let result = state.apply_record(&record);
            assert_eq!(result.is_ok(), ok);
            if ok {
                assert_eq!(state.owned_bytes().unwrap(), exact);
                assert!(state.pending.as_ref().unwrap().partial.is_some());
                state.acknowledge_message().unwrap();
                assert!(state.pending.is_none());
            } else {
                assert!(state.aux.message.is_none() && state.pending.is_none());
                assert!(state.frame.cells.iter().all(|cell| cell.host == 0));
            }
        }
    }
}

#[cfg(test)]
mod inactive_owner_tests {
    use super::*;
    use crate::{
        datastream::DisplayState,
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    /// Actual inactive storage is included in scratch reservations while public queries remain at current geometry.
    #[test]
    fn visited_inactive_storage_is_bounded_and_unvisited_tail_is_initial_null() {
        let config = DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size27x132,
        };
        let defaults = DisplayLimits::default();
        let mut state = DisplayState::new(config, defaults).unwrap();
        let mut l = Ledger::new(defaults, 0).unwrap();
        let alt = Geometry::new(27, 132, &defaults.screen).unwrap();
        state.frame.resize_flat(alt, 0, &defaults, &mut l).unwrap();
        assert!(
            state.frame.cells[1920..]
                .iter()
                .all(|c| c.host == 0 && matches!(c.translated, Translated::WireUnit(0)))
        );
        state.frame.cells[2000].host = 0xc1;
        state.frame.cells[2000].translated = Translated::Scalar('A');
        state
            .apply_record(&build_record(2, &[4, 0x40], RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(
            (state.frame.cells.len(), state.frame.inactive.len()),
            (1920, 1644)
        );
        assert_eq!(
            state.owned_bytes().unwrap(),
            super::super::frame::retained_bytes(&defaults, 3564, 0).unwrap()
        );
        let exact = state.owned_bytes().unwrap();
        for (max, ok) in [(exact, true), (exact - 1, false)] {
            let limits = DisplayLimits {
                max_working_bytes: max,
                ..defaults
            };
            assert_eq!(
                state
                    .frame
                    .scratch(&limits, &mut Ledger::new(limits, 0).unwrap())
                    .is_ok(),
                ok
            );
        }
        let mut caller = defaults.screen;
        caller.max_cells = 1920;
        assert_eq!(state.screen(&caller).unwrap().geometry().len(), 1920);
        assert!(
            !state
                .screen(&caller)
                .unwrap()
                .text(&caller)
                .unwrap()
                .contains('A')
        );
    }
    /// A full normal restore replaces all active cells, but it must first settle pending state in a non-saved inactive tail.
    #[test]
    fn full_restore_resolves_actual_dirty_before_preserving_inactive_runtime() {
        let config = DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size27x132,
        };
        let defaults = DisplayLimits::default();
        let source = DisplayState::new(config, defaults).unwrap();
        let mut l = Ledger::new(defaults, 0).unwrap();
        let bytes = encode(
            &source.frame,
            Region::full(&source.frame),
            config,
            &defaults,
            &mut l,
        )
        .unwrap();
        let mut state = DisplayState::new(config, defaults).unwrap();
        let alt = Geometry::new(27, 132, &defaults.screen).unwrap();
        state.frame.resize_flat(alt, 0, &defaults, &mut l).unwrap();
        let normal = Geometry::new(24, 80, &defaults.screen).unwrap();
        state
            .frame
            .resize_flat(normal, 0, &defaults, &mut l)
            .unwrap();
        for (offset, host) in [14, 65, 66, 15].into_iter().enumerate() {
            state.frame.physical_mut(2000 + offset).unwrap().host = host;
        }
        state.frame.dirty = Some((2000, 2004));
        let d = decode(
            plan(&bytes, config, &defaults, &mut l, 0).unwrap(),
            &defaults,
            &mut l,
        )
        .unwrap();
        restore(d, &mut state.frame, config, &defaults, &mut l).unwrap();
        assert!(matches!(
            state.frame.physical(2001).unwrap().translated,
            Translated::Scalar('\u{e}')
        ));
        assert!(state.frame.physical(2001).unwrap().dbcs == DbcsRole::Lead);
        assert!(state.frame.physical(2002).unwrap().dbcs == DbcsRole::Trail);
        assert_eq!(state.frame.dirty, None);
    }
}

#[cfg(test)]
mod information_preservation_tests {
    use super::*;
    use crate::{
        datastream::{DisplayState, effects::Effect},
        protocol::gds::{RecordOptions, build_record, parse_record},
        screen::model::{Columns, PublicContent},
        terminal_type::ScreenSize,
    };
    /// Root observed source loss independently; native deliberately retains the final Four glyph and start-zero privacy (D32).
    #[test]
    fn nine_source_loss_facts_have_explicit_information_preserving_native_targets() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/data/display-save-information-loss.json"
        ))
        .unwrap();
        let cases = data["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 9);
        for row in cases {
            assert_eq!(row["zero_grid_initialized"], true);
            assert!(row["exception"].is_null());
            let mode = row["mode"].as_u64().unwrap();
            let limits = DisplayLimits::default();
            let config = DisplayConfig {
                ccsid: row["ccsid"].as_u64().unwrap() as u32,
                alternate: ScreenSize::Size24x80,
            };
            let mut state = DisplayState::new(config, limits).unwrap();
            let input = if mode == 2 {
                vec![4, 17, 0, 0, 17, 1, 0, 29, 64, 0, 39, 0, 4, 193, 194]
            } else {
                vec![
                    4, 17, 0, 0, 17, 24, 77, 21, 0, 12, 0xd9, 0x54, 0x40, 0, 0x34, 0xb0, 0xd8,
                    0x40, 0xdc, 0x0b,
                ]
            };
            state
                .apply_record(&build_record(2, &input, RecordOptions::default()).unwrap())
                .unwrap();
            let before = state
                .screen(&limits.screen)
                .unwrap()
                .text(&limits.screen)
                .unwrap();
            let body = if mode == 1 {
                vec![4, 3, 21, 2, 0, 4, 73]
            } else {
                vec![4, 2]
            };
            let saved = state
                .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            let reply = saved
                .effects
                .iter()
                .find_map(|e| {
                    if let Effect::SendRecord(bytes) = e {
                        Some(bytes.as_slice())
                    } else {
                        None
                    }
                })
                .unwrap();
            let restore = parse_record(reply).unwrap().data.to_vec();
            state
                .apply_record(&build_record(2, &[4, 0x40], RecordOptions::default()).unwrap())
                .unwrap();
            let applied = state
                .apply_record(&build_record(5, &restore, RecordOptions::default()).unwrap())
                .unwrap();
            assert_eq!(applied.screen.text(&limits.screen).unwrap(), before);
            assert_eq!(state.frame.controls.write_address, 0);
            if mode == 2 {
                assert_eq!(row["before"]["row1col0ext"], 0);
                assert_eq!(row["after"]["row1col0ext"], 8);
                assert!(state.frame.row1_default.non_display());
                assert!(!before.contains('A'));
            } else {
                assert_eq!(
                    row["before"]["TextPlane"],
                    serde_json::json!([55360, 55360, 56331, 56331])
                );
                assert_eq!(
                    row["after"]["TextPlane"],
                    serde_json::json!([32, 32, 32, 32])
                );
                assert_eq!(
                    row["after"]["UnicodePlane"],
                    serde_json::json!([0, 0, 0, 0])
                );
                assert_eq!(row["after"]["sba"], 1916);
                let snapshot = applied.screen.snapshot(&limits.screen).unwrap();
                assert!(matches!(
                    snapshot.cells()[1916].content,
                    PublicContent::Glyph {
                        ch: '𠀋',
                        columns: Columns::Four
                    }
                ));
                assert!(matches!(
                    state.frame.cells[1916].translated,
                    Translated::WireUnit(55360)
                ));
                assert!(matches!(
                    state.frame.cells[1918].translated,
                    Translated::WireUnit(56331)
                ));
            }
        }
    }
}

#[cfg(test)]
mod region_facts {
    use super::*;
    use crate::{datastream::DisplayState, terminal_type::ScreenSize};
    /// Individual fallback guards differ from valid flat row crossing; only plane overflow becomes a native typed safety failure.
    #[test]
    fn all_fourteen_numeric_partial_regions_match_guards_and_flat_extents() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-save-regions.json"))
                .unwrap();
        let cases = data["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 14);
        let state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let mut counts = [0, 0];
        for row in cases {
            let operands = std::array::from_fn(|i| row["operands"][i].as_u64().unwrap() as u8);
            let result = Region::partial(&state.frame, operands);
            if row["exception"].is_null() {
                let region = result.unwrap();
                assert_eq!(
                    (region.row + 1, region.col + 1, region.width, region.depth),
                    (
                        row["SaveStartRow"].as_u64().unwrap() as usize,
                        row["SaveStartCol"].as_u64().unwrap() as usize,
                        row["SaveWidth"].as_u64().unwrap() as usize,
                        row["SaveDepth"].as_u64().unwrap() as usize
                    )
                );
                counts[0] += 1;
            } else {
                assert!(matches!(result, Err(DisplayError::InvalidAddress { .. })));
                counts[1] += 1;
            }
        }
        assert_eq!(counts, [12, 2]);
    }
}

#[cfg(test)]
mod restored_field_facts {
    use super::*;
    use crate::{
        datastream::{DisplayState, effects::Effect},
        protocol::gds::{RecordOptions, build_record, parse_record},
        terminal_type::ScreenSize,
    };
    /// The format table is global: partial physical restoration still reinitializes fields outside its saved chunks.
    #[test]
    fn outside_only_and_pure_fields_match_four_numeric_restore_operations() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-restore-fields.json"))
                .unwrap();
        let cases = data["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 4);
        for row in cases {
            let config = DisplayConfig {
                ccsid: row["ccsid"].as_u64().unwrap() as u32,
                alternate: ScreenSize::Size24x80,
            };
            let limits = DisplayLimits::default();
            let mut state = DisplayState::new(config, limits).unwrap();
            let pure = row["pure"] == 1;
            let setup = [
                4,
                17,
                0,
                0,
                17,
                5,
                2,
                29,
                0x48,
                0,
                0x82,
                if pure { 0x20 } else { 0 },
                32,
                0,
                6,
            ];
            state
                .apply_record(&build_record(2, &setup, RecordOptions::default()).unwrap())
                .unwrap();
            let a = state
                .apply_record(
                    &build_record(2, &[4, 3, 1, 1, 0, 2, 5], RecordOptions::default()).unwrap(),
                )
                .unwrap();
            let reply = a
                .effects
                .iter()
                .find_map(|e| {
                    if let Effect::SendRecord(b) = e {
                        Some(b.as_slice())
                    } else {
                        None
                    }
                })
                .unwrap();
            let restore = parse_record(reply).unwrap().data.to_vec();
            state
                .apply_record(
                    &build_record(
                        2,
                        &[
                            4, 0x40, 4, 17, 0, 0, 17, 5, 2, 16, 0, 8, 0, 193, 0, 0, 0, 0, 194, 0,
                        ],
                        RecordOptions::default(),
                    )
                    .unwrap(),
                )
                .unwrap();
            let applied = state
                .apply_record(&build_record(5, &restore, RecordOptions::default()).unwrap())
                .unwrap();
            assert_eq!(state.frame.fields.len(), 1);
            assert_eq!(state.frame.fields[0].spec.ffw.raw(), 0x4800);
            assert!(state.frame.cells[321].field_attribute && state.frame.cells[321].input_mdt);
            assert!(state.frame.cells[321].marker.is_none());
            assert!(state.frame.cells[328].marker.is_some());
            for i in 0..8 {
                let cell = state.frame.cells[321 + i];
                let expected = &row["after"];
                assert_eq!(
                    u64::from(cell.host),
                    expected["HostPlane"][i].as_u64().unwrap()
                );
                let role = match cell.dbcs {
                    DbcsRole::None => 0,
                    DbcsRole::Lead => 192,
                    DbcsRole::Trail => 128,
                    DbcsRole::Broken => 8,
                    DbcsRole::FieldOnly => 8,
                    DbcsRole::FieldPure => 9,
                    DbcsRole::ShiftOut => 32,
                    DbcsRole::ShiftIn => 16,
                    _ => panic!("unexpected role"),
                };
                assert_eq!(role, expected["DBCSPlane"][i].as_u64().unwrap());
                let nls = match cell.nls {
                    None => 0,
                    Some(NlsMarker::Begin) => 129,
                    Some(NlsMarker::End) => 128,
                };
                assert_eq!(nls, expected["NLSPlane"][i].as_u64().unwrap());
                let value = match cell.translated {
                    Translated::Scalar(ch) => u32::from(ch),
                    Translated::WireUnit(unit) => u32::from(unit),
                };
                assert_eq!(
                    u64::from(if value == 0 { 32 } else { value }),
                    expected["TextPlane"][i].as_u64().unwrap()
                );
            }
            let text = applied.screen.text(&limits.screen).unwrap();
            assert_eq!(text.contains('A'), pure);
            assert_eq!(text.contains('B'), pure);
        }
    }
}

#[cfg(test)]
mod continued_tests {
    use super::*;
    use crate::{
        aid_keys::AidKey,
        datastream::{
            DisplayState,
            apply::Applied,
            effects::Effect,
            input::{InputAction, InputKey},
            transaction::HostFormat,
        },
        protocol::gds::{self, RecordOptions},
        terminal_type::ScreenSize,
    };

    fn state(wide: bool) -> DisplayState {
        let config = if wide {
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size27x132,
            }
        } else {
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            }
        };
        DisplayState::new(config, DisplayLimits::default()).unwrap()
    }

    fn record(body: &[u8]) -> Vec<u8> {
        gds::build_record(2, body, RecordOptions::default()).unwrap()
    }

    fn apply(state: &mut DisplayState, body: &[u8]) -> Applied {
        state.apply_record(&record(body)).unwrap()
    }

    fn segment(state: &mut DisplayState, row: u8, kind: u8, data: [u8; 4]) -> Applied {
        let positions = [
            4, 0x11, 0, 8, 0x11, row, 9, 0x1d, 0x48, 0, 0x86, kind, 0x20, 0, 4,
        ];
        apply(state, &[&positions[..], &data].concat())
    }

    fn wire(applied: &Applied) -> &[u8] {
        let [Effect::SendRecord(reply)] = applied.effects.as_ref() else {
            panic!("missing one logical reply");
        };
        gds::parse_record(reply.as_slice()).unwrap().data
    }

    #[test]
    fn wrap_fcw_follows_single_field_and_continued_definition_rules() {
        for wide in [false, true] {
            for ffw in [0x4300u16, 0x4500, 0x4600, 0x4700, 0x4005, 0x4007, 0x5000] {
                let mut source = state(wide);
                let [high, low] = ffw.to_be_bytes();
                let invalid = apply(
                    &mut source,
                    &[
                        4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, high, low, 0x86, 0x80, 0x20, 0, 4,
                    ],
                );
                assert_eq!(wire(&invalid), &[0x10, 0x05, 0x01, 0x25]);
                assert!(source.frame.fields.is_empty());
            }
            let mut source = state(wide);
            if wide {
                apply(&mut source, &[4, 0x20, 0]);
            }
            let terminator_column = u8::try_from(source.frame.geometry.cols() - 11).unwrap();
            let result = apply(
                &mut source,
                &[
                    4,
                    0x11,
                    0,
                    8,
                    0x11,
                    2,
                    terminator_column,
                    0x1d,
                    0x40,
                    0,
                    0x86,
                    0x80,
                    0x20,
                    0,
                    11,
                    0x11,
                    3,
                    terminator_column,
                    0x1d,
                    0x40,
                    0,
                    0x86,
                    0x80,
                    0x20,
                    0,
                    12,
                    0x11,
                    5,
                    9,
                    0x1d,
                    0x43,
                    0,
                    0x86,
                    0x80,
                    0x86,
                    1,
                    0x20,
                    0,
                    4,
                    0x11,
                    6,
                    9,
                    0x1d,
                    0x40,
                    0,
                    0x86,
                    2,
                    0x20,
                    0,
                    4,
                    0x11,
                    7,
                    9,
                    0x1d,
                    0x40,
                    0,
                    0x86,
                    1,
                    0x20,
                    0,
                    4,
                    0x11,
                    8,
                    9,
                    0x1d,
                    0x40,
                    0,
                    0x86,
                    2,
                    0x86,
                    0x80,
                    0x20,
                    0,
                    4,
                ],
            );
            assert!(result.effects.is_empty());
            assert_eq!(
                source
                    .frame
                    .fields
                    .iter()
                    .map(|field| field.word_wrap)
                    .collect::<Vec<_>>(),
                [false, true, true, true, false, false]
            );
            apply(
                &mut source,
                &[4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x40, 0, 0x20, 0, 5],
            );
            assert!(source.frame.fields[2].word_wrap);
            assert_eq!(source.frame.fields[2].spec.len, 4);
        }
    }

    #[test]
    fn wrap_metadata_survives_full_and_partial_restore_and_refuses_incoherent_flags() {
        use super::FIELD_WORD_WRAP;

        for wide in [false, true] {
            let mut source = state(wide);
            if wide {
                apply(&mut source, &[4, 0x20, 0]);
            }
            apply(
                &mut source,
                &[
                    4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x40, 0, 0x86, 1, 0x86, 0x80, 0x20, 0, 4,
                    0x11, 8, 9, 0x1d, 0x40, 0, 0x86, 2, 0x20, 0, 4,
                ],
            );
            for command in [&[4, 2][..], &[4, 3, 20, 5, 0, 1, 10][..]] {
                let saved = apply(&mut source, command);
                let mut target = state(wide);
                if wide {
                    apply(&mut target, &[4, 0x20, 0]);
                }
                apply(&mut target, wire(&saved));
                assert_eq!(target.frame.fields.len(), 2);
                assert!(target.frame.fields.iter().all(|field| field.word_wrap));
            }
            let saved = apply(&mut source, &[4, 2]);
            let saved_wire = wire(&saved);
            let flags = saved_wire.len() - 2 * FIELD + FIELD - 1;
            for (offset, replacement) in [(flags + FIELD, 0), (flags, FIELD_WORD_WRAP | 8)] {
                let mut malformed = saved_wire.to_vec();
                malformed[offset] = replacement;
                let result = source.apply_record(&record(&malformed));
                assert!(matches!(result, Err(DisplayError::InvalidSavedPayload)));
                assert!(source.frame.fields.iter().all(|field| field.word_wrap));
            }
        }
    }

    #[test]
    fn continued_save_restores_live_and_cleared_unfinished_tables() {
        for wide in [false, true] {
            for cleared in [false, true] {
                let mut source = state(wide);
                if wide {
                    apply(&mut source, &[4, 0x20, 0]);
                }
                segment(&mut source, 5, 1, [0xc1, 0xc2, 0xc3, 0xc4]);
                if cleared {
                    apply(&mut source, &[4, 0x50]);
                }
                let saved = apply(&mut source, &[4, 2]);
                let bytes = wire(&saved);
                let mut target = state(wide);
                apply(&mut target, bytes);
                let value = u16::from_be_bytes([bytes[32], bytes[33]]);
                assert_eq!(value & 0x0800, if cleared { 0x0800 } else { 0 });
                assert_eq!(target.frame.continuation_orphaned, cleared);
                if cleared {
                    let rejected = segment(&mut target, 6, 1, [0xc5; 4]);
                    assert_eq!(wire(&rejected), &[0x10, 0x05, 0x01, 0x25]);
                    assert!(target.frame.fields.is_empty());
                } else {
                    let result = segment(&mut target, 8, 2, [0xc5; 4]);
                    assert!(result.effects.is_empty());
                    let read = apply(&mut target, &[4, 0x83]);
                    assert_eq!(
                        &wire(&read)[3..],
                        &[0x11, 5, 10, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc5, 0xc5, 0xc5]
                    );
                }
            }
        }
    }

    #[test]
    fn continued_snapshot_preflight_rejects_orphans_and_mixed_latches_atomically() {
        let mut source = state(false);
        segment(&mut source, 5, 1, [0xc1; 4]);
        segment(&mut source, 8, 2, [0xc2; 4]);
        let captured = apply(&mut source, &[4, 2]);
        let captured_wire = wire(&captured);
        let first_role = captured_wire.len() - 2 * FIELD + 7;
        for (offset, replacement) in [(first_role, 2), (first_role + FIELD, 1), (32, 0x08)] {
            let mut malformed = captured_wire.to_vec();
            malformed[offset] = replacement;
            let mut target = state(false);
            apply(&mut target, &[4, 0x11, 0, 0, 0xc3]);
            let inputs = [&[4, 0x11, 0, 0, 0xc4][..], &malformed].concat();
            assert!(matches!(
                target.apply_record(&record(&inputs)),
                Err(DisplayError::InvalidSavedPayload)
            ));
            assert_eq!(target.frame.cells[0].host, 0xc3);
            assert!(target.frame.fields.is_empty());
            assert!(!target.frame.continuation_orphaned);
        }
    }

    #[test]
    fn continued_partial_save_and_sysreq_keep_the_correct_format_owner() {
        for wide in [false, true] {
            let mut source = state(wide);
            if wide {
                apply(&mut source, &[4, 0x20, 0]);
            }
            segment(&mut source, 5, 1, [0xc1; 4]);
            segment(&mut source, 8, 2, [0xc2; 4]);
            let captured = apply(&mut source, &[4, 3, 20, 5, 0, 1, 10]);
            let saved = wire(&captured);
            let mut target = state(wide);
            apply(&mut target, saved);
            let result = apply(&mut target, &[4, 0x72]);
            assert_eq!(&wire(&result)[3..], &[0x40; 8]);
            assert_eq!(target.frame.fields.len(), 2);
            let mut target = state(wide);
            if wide {
                apply(&mut target, &[4, 0x20, 0]);
            }
            segment(&mut target, 12, 1, [0xc3; 4]);
            target.frame.controls.keyboard_locked = false;
            target.input(InputAction::Aid(AidKey::SysReq)).unwrap();
            apply(&mut target, saved);
            target.input(InputAction::Key(InputKey::Reset)).unwrap();
            let HostFormat::Detached(owner) = &target.aux.host else {
                panic!("DS table should retain the network-restored format");
            };
            assert_eq!(owner.fields.len(), 2);
            assert!(!owner.continuation_orphaned);
            assert_eq!(target.frame.fields.len(), 1);
            let result = apply(&mut target, &[4, 0x83]);
            assert_eq!(&wire(&result)[3..], &[0x11, 5, 10]);
        }
    }
}
