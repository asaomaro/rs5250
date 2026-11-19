//! READ facts: DS5250::sendAll/sendAid/checkPendingAid/processReadScreen/processReadScreenEA,
//! processReadScreenToPrintWithGridline and extended grid formatter (F42); Field5250::getFieldContents/getFieldContentsByUnicode.
//! native-display-input F14/F29/F37–F44/D15–D19 separate logical reply bytes from Telnet escaping and public masked text.
mod continued_unicode;
mod selection;

mod print_grid;

use super::{
    effects::{Effect, Effects},
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
    frame::{Frame, FrameField, NlsMarker, Translated},
    limits::{DisplayLimits, Ledger},
};
use crate::{
    model::Bytes,
    protocol::gds,
    screen::{
        error::ScreenResource as R,
        field::{ContinuedSegment, FieldSpec, Shift},
    },
};

/// The request family controls selection and transforms without inventing a public raw formatting API.
#[derive(Clone, Copy)]
enum Family {
    All,
    Modified { cooked: bool },
}
impl Family {
    /// The same field payload supports pending/AID consumers later, while current immediate consumers already use it.
    fn of(kind: u8) -> Result<Self, DisplayError> {
        match kind {
            6 | 0x42 | 0x72 => Ok(Self::All),
            7 | 9 | 0x52 | 0x82 | 0x83 => Ok(Self::Modified {
                cooked: matches!(kind, 9 | 0x52),
            }),
            _ => Err(DisplayError::UnsupportedFeature(
                UnsupportedFeature::Command,
            )),
        }
    }
    /// SBA and trailing-null trimming belong only to modified replies.
    fn modified(self) -> bool {
        matches!(self, Self::Modified { .. })
    }
    /// These families normalize internal nulls and non-Unicode signed data.
    fn cooked(self) -> bool {
        matches!(self, Self::All | Self::Modified { cooked: true })
    }
}
/// Both passes run the same immutable byte visitor, with no retained field text or encoded cache.
trait Sink {
    fn byte(&mut self, value: u8) -> Result<(), DisplayError>;
    fn consumed_choices(&mut self, field: usize) -> Result<(), DisplayError>;
}
/// Count includes the future GDS header before any reply allocation can occur.
struct Count<'a> {
    len: usize,
    limits: &'a DisplayLimits,
    consumed: usize,
}
impl Sink for Count<'_> {
    /// A count exceeding the configured or wire hard bound is a resource failure, not a semantic truncation.
    fn byte(&mut self, _: u8) -> Result<(), DisplayError> {
        let next = self.len.checked_add(1).ok_or(DisplayError::Limit {
            resource: D::ReplyBytes,
            limit: self.limits.limit(D::ReplyBytes),
        })?;
        self.limits.checked_add(D::ReplyBytes, next, 10)?;
        self.len = next;
        Ok(())
    }

    fn consumed_choices(&mut self, _: usize) -> Result<(), DisplayError> {
        self.consumed = self
            .consumed
            .checked_add(1)
            .ok_or(DisplayError::ReplyCapacity)?;
        Ok(())
    }
}
/// Exact output capacity is established before allocation and checked again at every emit.
struct Emit<'a> {
    bytes: Vec<u8>,
    len: usize,
    consumed: &'a mut Vec<usize>,
    consumed_limit: usize,
}
impl Sink for Emit<'_> {
    /// Count/emit disagreement cannot silently grow a private reply buffer.
    fn byte(&mut self, value: u8) -> Result<(), DisplayError> {
        if self.bytes.len() >= self.len {
            return Err(DisplayError::ReplyCapacity);
        }
        self.bytes.push(value);
        Ok(())
    }

    fn consumed_choices(&mut self, field: usize) -> Result<(), DisplayError> {
        if self.consumed.len() == self.consumed_limit {
            return Err(DisplayError::ReplyCapacity);
        }
        self.consumed.push(field);
        Ok(())
    }
}
/// Charge identical byte-emission work in both passes, including headers, SBA and TD metadata.
fn put(sink: &mut impl Sink, value: u8, ledger: &mut Ledger) -> Result<(), DisplayError> {
    ledger.screen.charge(R::Work, 1)?;
    sink.byte(value)
}
/// Protocol words are big-endian; lengths never narrow before their bounded count is known.
fn word(sink: &mut impl Sink, value: usize, ledger: &mut Ledger) -> Result<(), DisplayError> {
    let bytes = u16::try_from(value)
        .map_err(|_| DisplayError::ReplyCapacity)?
        .to_be_bytes();
    put(sink, bytes[0], ledger)?;
    put(sink, bytes[1], ledger)
}
/// Public scalar input and genuine received wire units remain distinct throughout Unicode return walking.
struct Units {
    at: usize,
    left: usize,
    low: Option<u16>,
}
impl Units {
    /// Native source limits reject signed-short overflow instead of reproducing source exceptions/empty loss.
    fn new(spec: &FieldSpec) -> Result<Self, DisplayError> {
        let bytes = spec.max_return_bytes.map_or(spec.len, usize::from);
        if bytes >= 32768 {
            return Err(DisplayError::ReplyCapacity);
        }
        Ok(Self {
            at: spec.start,
            left: bytes / 2,
            low: None,
        })
    }
    /// Walk actual physical ownership, not the public span walker or a declaration-clamped text copy (D15).
    fn next(&mut self, frame: &Frame, ledger: &mut Ledger) -> Result<Option<u16>, DisplayError> {
        if self.left == 0 {
            return Ok(None);
        }
        if let Some(low) = self.low.take() {
            self.left -= 1;
            return Ok(Some(low));
        }
        loop {
            ledger.screen.charge(R::Work, 9)?;
            let cell = frame
                .physical(self.at)
                .map_err(|_| DisplayError::ReplyCapacity)?;
            let (value, step) = match cell.translated {
                Translated::WireUnit(0xffff) => {
                    self.at = self.at.checked_add(1).ok_or(DisplayError::ReplyCapacity)?;
                    continue;
                }
                Translated::WireUnit(unit) => (unit, super::unicode_width::count(unit)),
                Translated::Scalar(ch) => {
                    let mut units = [0; 2];
                    let encoded = ch.encode_utf16(&mut units);
                    if encoded.len() == 2 {
                        if self.left < 2 {
                            return Err(DisplayError::ReplyCapacity);
                        }
                        self.low = Some(encoded[1]);
                        (encoded[0], 2)
                    } else {
                        (encoded[0], super::unicode_width::count(encoded[0]))
                    }
                }
            };
            self.at = self
                .at
                .checked_add(step)
                .ok_or(DisplayError::ReplyCapacity)?;
            self.left -= 1;
            return Ok(Some(value));
        }
    }
}
/// Unicode trimming inspects complete requested units before emitting any TD or transformed bytes.
fn unicode(
    frame: &Frame,
    spec: &FieldSpec,
    family: Family,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let mut scan = Units::new(spec)?;
    let requested = scan.left;
    let mut last = 0;
    let mut count = 0;
    while let Some(unit) = scan.next(frame, ledger)? {
        count += 1;
        if unit != 0 {
            last = count;
        }
    }
    let len = if family.modified() { last } else { requested };
    if family.modified() && len > 0 {
        put(sink, 0x10, ledger)?;
        word(
            sink,
            len.checked_mul(2).ok_or(DisplayError::ReplyCapacity)?,
            ledger,
        )?;
    }
    let mut units = Units::new(spec)?;
    for _ in 0..len {
        let unit = units
            .next(frame, ledger)?
            .ok_or(DisplayError::ReplyCapacity)?;
        word(
            sink,
            usize::from(if unit == 0 && family.cooked() {
                32
            } else {
                unit
            }),
            ledger,
        )?;
    }
    Ok(())
}
/// Plain fields use declared Host bytes regardless of FCW maxReturn; sign processing follows trim order (F37).
fn plain(
    frame: &Frame,
    spec: &FieldSpec,
    family: Family,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let mut len = spec.len;
    if family.modified() {
        while len > 0 {
            ledger.screen.charge(R::Work, 1)?;
            if frame.physical(spec.start + len - 1)?.host != 0 {
                break;
            }
            len -= 1;
        }
    }
    let signed = family.cooked()
        && spec.ffw.shift() == Shift::SignedNumeric
        && (!family.modified() || len == spec.len);
    let mut negative = false;
    if signed && len > 0 {
        ledger.screen.charge(R::Work, 1)?;
        negative = frame.physical(spec.start + len - 1)?.host == 0x60;
        if negative && len == 1 {
            return Err(DisplayError::ReplyCapacity);
        }
        len -= 1;
    }
    for index in 0..len {
        ledger.screen.charge(R::Work, 1)?;
        let mut byte = frame.physical(spec.start + index)?.host;
        if negative && index + 1 == len {
            byte = (byte & 15) | 0xd0;
        }
        if byte == 0 && family.cooked() {
            byte = 0x40;
        }
        put(sink, byte, ledger)?;
    }
    Ok(())
}
/// Modified READ discards only the outer tail of NULs, even across several segments (F5/F14).
fn chain_byte(
    byte: u8,
    zeros: &mut usize,
    family: Family,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    if family.modified() && byte == 0 {
        *zeros += 1;
        return Ok(());
    }
    for _ in 0..std::mem::take(zeros) {
        put(sink, if family.cooked() { 0x40 } else { 0 }, ledger)?;
    }
    put(
        sink,
        if byte == 0 && family.cooked() {
            0x40
        } else {
            byte
        },
        ledger,
    )
}

/// A continuing FFT field returns one body. A deferred SI lets the next segment remove the
/// SI/SO pair only when no maximum-return padding separates it (F6/F14).
fn continued_plain(
    frame: &Frame,
    fields: &[FrameField],
    id: usize,
    family: Family,
    ccsid: u32,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use crate::screen::field::DbcsType;

    let chain = super::continued::chain(fields, id, ledger)?;
    let mut zeros = 0;
    let mut pending_si = None;
    let mut final_join = false;
    let mut projection = continued_unicode::PlainProjection::new(ccsid, fields[id].spec.dbcs);
    for field in &fields[chain] {
        ledger.screen.charge(R::Work, 1)?;
        let spec = field.spec;
        if spec.continued == ContinuedSegment::None {
            continue;
        }
        let width = super::field::host_byte_capacity(spec)
            .filter(|&width| width >= spec.len)
            .ok_or(DisplayError::ReplyCapacity)?;
        let merge = pending_si.is_some()
            && matches!(spec.dbcs, DbcsType::Only | DbcsType::Open)
            && frame.physical(spec.start)?.host == 14;
        final_join = merge;
        if let Some(shift_in) = pending_si.take() {
            if merge {
                continued_unicode::PlainProjection::validate_shift(shift_in)?;
                continued_unicode::PlainProjection::validate_shift(frame.physical(spec.start)?)?;
            } else {
                projection.accept(shift_in, ledger)?;
                chain_byte(15, &mut zeros, family, sink, ledger)?;
            }
        }
        ledger.screen.charge(R::Work, width)?;
        for offset in usize::from(merge)..width {
            let cell = if offset < spec.len {
                frame.physical(spec.start + offset)?
            } else {
                super::control::blank()
            };
            if offset + 1 == width && cell.host == 15 {
                pending_si = Some(cell);
            } else {
                projection.accept(cell, ledger)?;
                chain_byte(cell.host, &mut zeros, family, sink, ledger)?;
            }
        }
    }
    if let Some(shift_in) = pending_si {
        projection.accept(shift_in, ledger)?;
        chain_byte(15, &mut zeros, family, sink, ledger)?;
    }
    projection.finish()?;
    // ACS returns the last segment's full allocation, including the cells freed by its join (F6).
    if final_join && !family.modified() {
        put(sink, 0x40, ledger)?;
        put(sink, 0x40, ledger)?;
    }
    Ok(())
}

fn field(
    frame: &Frame,
    fields: &[FrameField],
    id: usize,
    family: Family,
    ccsid: u32,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let spec = &fields[id].spec;
    base_address(frame, spec.start, family, sink, ledger)?;
    if spec.continued != ContinuedSegment::None {
        if spec.continued != ContinuedSegment::First {
            return Err(DisplayError::InvalidFrame);
        }
        if spec.unicode.is_some() {
            let range = super::continued::chain(fields, id, ledger)?;
            return continued_unicode::field(frame, &fields[range], family, sink, ledger);
        }
        return continued_plain(frame, fields, id, family, ccsid, sink, ledger);
    }
    if spec.unicode.is_some() {
        unicode(frame, spec, family, sink, ledger)
    } else {
        plain(frame, spec, family, sink, ledger)
    }
}

fn base_address(
    frame: &Frame,
    start: usize,
    family: Family,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    if family.modified() {
        put(sink, 0x11, ledger)?;
        put(
            sink,
            u8::try_from(start / frame.geometry.cols() + 1)
                .map_err(|_| DisplayError::ReplyCapacity)?,
            ledger,
        )?;
        put(
            sink,
            u8::try_from(start % frame.geometry.cols() + 1)
                .map_err(|_| DisplayError::ReplyCapacity)?,
            ledger,
        )?;
    }
    Ok(())
}
/// Vector first/strictly-increasing-next preserves the source enumeration even for unordered retained fields.
fn walk(
    frame: &Frame,
    family: Family,
    aid: ReplyAid,
    ccsid: u32,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
    aux: &super::transaction::Aux,
) -> Result<(), DisplayError> {
    prefix(frame, aid, sink, ledger)?;
    let fields = aux.host_fields(frame)?;
    if matches!(family, Family::All) && !frame.controls.master_mdt {
        return Ok(());
    }
    ledger
        .screen
        .charge(R::Work, frame.selections.fields.len())?;
    if !frame.selections.scrollbars.is_empty()
        || frame.selections.fields.iter().any(|field| field.live)
    {
        return selection::walk(frame, fields, family, ccsid, sink, ledger);
    }
    let Some(first) = fields.first() else {
        return Ok(());
    };
    ledger.screen.charge(R::Work, 1)?;
    let mut selected = if super::continued::read_owner(first)
        && (!family.modified() || first.spec.ffw.modified())
    {
        Some(0)
    } else {
        None
    };
    let mut previous = first.spec.start;
    if selected.is_none() {
        for (id, entry) in fields.iter().enumerate() {
            ledger.screen.charge(R::Work, 1)?;
            if super::continued::read_owner(entry)
                && entry.spec.start > previous
                && (!family.modified() || entry.spec.ffw.modified())
            {
                selected = Some(id);
                break;
            }
        }
    }
    while let Some(id) = selected {
        let spec = &fields[id].spec;
        field(frame, fields, id, family, ccsid, sink, ledger)?;
        previous = spec.start;
        selected = None;
        for (id, entry) in fields.iter().enumerate() {
            ledger.screen.charge(R::Work, 1)?;
            if super::continued::read_owner(entry)
                && entry.spec.start > previous
                && (!family.modified() || entry.spec.ffw.modified())
            {
                selected = Some(id);
                break;
            }
        }
    }
    Ok(())
}
/// A host pointer action can supply a zero AID and a separate first position (programmable-mouse F3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::datastream) enum ReplyAid {
    Key(u8),
    Pointer { code: u8, first: Option<usize> },
}

impl ReplyAid {
    pub(in crate::datastream) fn code(self) -> u8 {
        match self {
            Self::Key(code) | Self::Pointer { code, .. } => code,
        }
    }

    pub(in crate::datastream) fn first_position(self) -> Option<usize> {
        match self {
            Self::Key(_) => None,
            Self::Pointer { first, .. } => first,
        }
    }
}

/// Cursor coordinates are read at the reply point, before queued-AID WCC cursor movement.
fn prefix(
    frame: &Frame,
    aid: ReplyAid,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let cursor = frame.controls.cursor;
    if cursor >= frame.geometry.len() {
        return Err(DisplayError::InvalidFrame);
    }
    put(sink, (cursor / frame.geometry.cols() + 1) as u8, ledger)?;
    put(sink, (cursor % frame.geometry.cols() + 1) as u8, ledger)?;
    if let Some(first) = aid.first_position() {
        if first >= frame.geometry.len() {
            return Err(DisplayError::InvalidFrame);
        }
        put(sink, 0x80, ledger)?;
        put(sink, (first / frame.geometry.cols() + 1) as u8, ledger)?;
        put(sink, (first % frame.geometry.cols() + 1) as u8, ledger)?;
    }
    put(sink, aid.code(), ledger)
}
/// Direct special keys and SOH-masked Fn keys omit fields; Enter is not the Fn1 byte (F44/D19).
pub(super) fn prefix_only(aid: u8, pf: [u8; 3]) -> bool {
    if matches!(aid, 0xbd | 0x6c | 0x6e | 0x6b | 0xf3 | 0xf6 | 0xf8) {
        return true;
    }
    soh_pf(aid, pf)
}
/// The AID validator exempts only masked function keys from global mandatory refusal.
pub(super) fn soh_pf(aid: u8, pf: [u8; 3]) -> bool {
    let index = match aid {
        0x31..=0x3c => usize::from(aid - 0x31),
        0xb1..=0xbc => 12 + usize::from(aid - 0xb1),
        _ => return false,
    };
    pf[2 - index / 8] & (1 << (index % 8)) != 0
}
/// Both the queued footer and later input AIDs use one reply decision, never a second field serializer.
pub(super) fn aid_reply(
    frame: &mut Frame,
    aid: ReplyAid,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
    aux: &super::transaction::Aux,
) -> Result<(), DisplayError> {
    // Typed input, host choice descriptors and the validated saved decoder are the callers.
    if matches!(aid, ReplyAid::Key(0)) {
        return Err(DisplayError::ReplyCapacity);
    }
    let request = if prefix_only(aid.code(), frame.controls.pf_keys) {
        Request::Prefix(aid)
    } else {
        Request::Field(Family::of(frame.controls.pending_read)?, aid)
    };
    generate(frame, request, ccsid, limits, ledger, effects, aux)?;
    frame.controls.pending_read = 0;
    frame.controls.read_pending = false;
    Ok(())
}
/// Queue drain is after all commands but before WCC2; the entire trial rolls back on any later failure.
pub(super) fn queued_aid(
    frame: &mut Frame,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
    aux: &super::transaction::Aux,
) -> Result<(), DisplayError> {
    if frame.controls.pending_aid != 0 && frame.controls.pending_read != 0 {
        frame.controls.keyboard_locked = true;
        let code = frame.controls.pending_aid;
        let aid = match frame.controls.pending_aid_first {
            Some(first) => ReplyAid::Pointer {
                code,
                first: Some(first),
            },
            None => ReplyAid::Key(code),
        };
        aid_reply(frame, aid, ccsid, limits, ledger, effects, aux)?;
        effects.mark_queued_aid(frame.controls.pending_aid_id);
        frame.controls.set_pending_aid(0, None);
        super::write::preprocess(frame, frame.controls.last_cc2, ledger)?;
    }
    Ok(())
}
/// One formatter identity chooses a real immutable visitor without retaining encoded screen/field copies.
#[derive(Clone, Copy)]
enum Request {
    Field(Family, ReplyAid),
    Screen(u8),
    Prefix(ReplyAid),
}
/// Presentation data used only by screen READs. Field replies keep their canonical owners.
#[derive(Default)]
struct ScreenPlan {
    grid: print_grid::Plan,
    highlight: super::highlight::Layout,
}
/// Count and emit share the exact visitor, including measured row-header quirks (F41–F43/D18).
fn visit(
    frame: &Frame,
    request: Request,
    ccsid: u32,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
    aux: &super::transaction::Aux,
    plan: &ScreenPlan,
) -> Result<(), DisplayError> {
    match request {
        Request::Field(family, aid) => walk(frame, family, aid, ccsid, sink, ledger, aux),
        Request::Screen(kind) => screen(frame, kind, plan, sink, ledger),
        Request::Prefix(aid) => prefix(frame, aid, sink, ledger),
    }
}
/// NLS commands are logical bytes; the wire engine alone owns FF escaping and EOR.
fn nls(sink: &mut impl Sink, marker: NlsMarker, ledger: &mut Ledger) -> Result<(), DisplayError> {
    for byte in [
        0x10,
        0x05,
        match marker {
            NlsMarker::Begin => 0x81,
            NlsMarker::End => 0x80,
        },
    ] {
        put(sink, byte, ledger)?;
    }
    Ok(())
}
/// Each row scan charges inspection even when its trailing Null cells produce no bytes.
fn screen(
    frame: &Frame,
    kind: u8,
    plan: &ScreenPlan,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let grid = matches!(kind, 0x6a | 0x6c);
    let extended = matches!(kind, 0x64 | 0x68 | 0x6c);
    if grid {
        for _ in 0..5 {
            put(sink, 0, ledger)?;
        }
        let border = plan.grid.row(0, ledger)?;
        if !border.is_empty() {
            border.emit(sink, 0, usize::from(extended), ledger)?;
            if extended {
                put(sink, 0xff, ledger)?;
            }
        }
    }
    for (row, cells) in frame.cells.chunks_exact(frame.geometry.cols()).enumerate() {
        let mut host_end = 0;
        let mut preserved_end = 0;
        let mut markers = 0usize;
        if extended {
            for (index, cell) in cells.iter().enumerate() {
                ledger.screen.charge(R::Work, 1)?;
                if cell.host != 0 {
                    host_end = index + 1;
                }
                if cell.host != 0 || cell.nls.is_some() {
                    preserved_end = index + 1;
                }
                if cell.nls.is_some() {
                    markers += 1;
                }
            }
        }
        let last = row + 1 == frame.geometry.rows();
        let emitted = if !extended || (grid && last) {
            cells.len()
        } else {
            preserved_end
        };
        if grid {
            let length = if extended {
                let trim = if last { host_end } else { preserved_end };
                markers
                    .checked_mul(3)
                    .and_then(|n| trim.checked_add(n))
                    .and_then(|n| n.checked_add(1))
                    .ok_or(DisplayError::ReplyCapacity)?
            } else {
                cells.len()
            };
            let border = if last {
                print_grid::Row::empty()
            } else {
                plan.grid.row(row + 1, ledger)?
            };
            border.emit(sink, row + 1, length, ledger)?;
        }
        for (column, cell) in cells[..emitted].iter().enumerate() {
            if extended
                && let Some(marker) = cell.nls
                && (!grid || last || marker == NlsMarker::Begin)
            {
                nls(sink, marker, ledger)?;
            }
            let at = row * frame.geometry.cols() + column;
            put(sink, plan.highlight.host_byte(at, cell), ledger)?;
            if extended && grid && !last && cell.nls == Some(NlsMarker::End) {
                nls(sink, NlsMarker::End, ledger)?;
            }
        }
        if extended {
            put(sink, 0xff, ledger)?;
        }
    }
    Ok(())
}
/// At each real field READ point resolve the trial and emit a complete, budgeted logical record.
pub(super) fn field_read(
    frame: &mut Frame,
    kind: u8,
    aid: u8,
    source: (u32, &super::transaction::Aux),
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
) -> Result<(), DisplayError> {
    let (ccsid, aux) = source;
    generate(
        frame,
        Request::Field(Family::of(kind)?, ReplyAid::Key(aid)),
        ccsid,
        limits,
        ledger,
        effects,
        aux,
    )
}
/// Screen READs intentionally expose private protocol bytes only through an owned SendRecord.
pub(super) fn screen_read(
    frame: &mut Frame,
    kind: u8,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
    aux: &super::transaction::Aux,
) -> Result<(), DisplayError> {
    if !matches!(kind, 0x62 | 0x64 | 0x66 | 0x68 | 0x6a | 0x6c) {
        return Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::Command,
        ));
    }
    generate(
        frame,
        Request::Screen(kind),
        ccsid,
        limits,
        ledger,
        effects,
        aux,
    )
}
/// Common preflight keeps both formatters allocation-free until all body/record/effect owners and work are reserved.
fn generate(
    frame: &mut Frame,
    request: Request,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
    aux: &super::transaction::Aux,
) -> Result<(), DisplayError> {
    super::text::translate(frame, ccsid, ledger)?;
    super::write::finalize(frame, ledger)?;
    let plan = if let Request::Screen(kind) = request {
        ScreenPlan {
            grid: if matches!(kind, 0x6a | 0x6c) {
                print_grid::Plan::prepare(frame, ledger)?
            } else {
                print_grid::Plan::default()
            },
            highlight: super::highlight::Layout::prepare(frame, ledger)?,
        }
    } else {
        ScreenPlan::default()
    };
    let before = ledger.screen.used(R::Work);
    let mut count = Count {
        len: 0,
        limits,
        consumed: 0,
    };
    visit(frame, request, ccsid, &mut count, ledger, aux, &plan)?;
    let work = ledger
        .screen
        .used(R::Work)
        .checked_sub(before)
        .ok_or(DisplayError::InvalidFrame)?;
    let len = count.len;
    let record = limits.checked_add(D::ReplyBytes, len, 10)?;
    ledger
        .screen
        .ensure(R::Work, limits.screen.checked_add(R::Work, work, record)?)?;
    ledger.screen.charge(R::Work, record)?;
    ledger.reserve(len)?;
    ledger.reserve(record)?;
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        count.consumed,
        size_of::<usize>(),
    )?)?;
    let mut consumed = Vec::with_capacity(count.consumed);
    effects.push_generated(limits, ledger, |ledger| {
        ledger.screen.ensure(R::Work, work)?;
        let mut emit = Emit {
            bytes: Vec::with_capacity(len),
            len,
            consumed: &mut consumed,
            consumed_limit: count.consumed,
        };
        visit(frame, request, ccsid, &mut emit, ledger, aux, &plan)?;
        if emit.bytes.len() != len || emit.consumed.len() != count.consumed {
            return Err(DisplayError::ReplyCapacity);
        }
        let record = gds::build_record(
            frame.controls.opcode,
            &emit.bytes,
            gds::RecordOptions {
                flag2: 0x80,
                ..Default::default()
            },
        )
        .map_err(|_| DisplayError::ReplyCapacity)?;
        Ok(Effect::SendRecord(Bytes::new(record)))
    })?;
    // The source consumes automatic choices only when their replies were produced (F15).
    // MDT and the physical plane remain available to a following READ.
    for index in consumed {
        let choices = &mut frame.selections.fields[index].choices;
        ledger.screen.charge(R::Work, choices.len())?;
        for choice in choices.iter_mut().flatten() {
            choice.selected = false;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, DisplayState, frame::FrameField},
        screen::{
            attributes::DisplayAttribute,
            field::{ContinuedSegment, DbcsType, Ffw, Progression, UnicodeField},
        },
        terminal_type::ScreenSize,
    };
    /// Native synthetic owners contain only the known numeric sample; no expected reply is used to create input state.
    pub(super) fn state(ccsid: u32) -> DisplayState {
        DisplayState::new(
            DisplayConfig {
                ccsid,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap()
    }
    /// Retained shape is sufficient; input extent and declared return size remain distinct.
    pub(super) fn spec(
        start: usize,
        len: usize,
        ffw: u16,
        unicode: bool,
        max: Option<u16>,
    ) -> FieldSpec {
        FieldSpec {
            start,
            len,
            input_len: len,
            ffw: Ffw::new(ffw),
            attribute: DisplayAttribute::default(),
            dbcs: DbcsType::None,
            continued: ContinuedSegment::None,
            progress: Progression::None,
            unicode: unicode.then_some(UnicodeField { ccsid: 1200 }),
            max_return_bytes: max,
            self_check: None,
        }
    }
    /// Load only numeric before-state data; no raw getter is added to the public API for test convenience.
    pub(super) fn sample(s: &mut DisplayState, row: &serde_json::Value) {
        s.frame.controls.cursor = row["cursor"].as_u64().unwrap() as usize;
        s.frame.controls.master_mdt = row["masterMDT"].as_bool().unwrap();
        s.frame.controls.opcode = 2;
        for i in 0..row["HostPlane"].as_array().unwrap().len() {
            s.frame.cells[i].host = row["HostPlane"][i].as_u64().unwrap() as u8;
            let value = row["TextPlane"][i].as_u64().unwrap() as u16;
            s.frame.cells[i].translated = if row["UnicodePlane"][i] != 0 || value == 0 {
                Translated::WireUnit(value)
            } else {
                Translated::Scalar(char::from_u32(u32::from(value)).unwrap())
            };
        }
    }
    /// Capture packets are synthetic transport-boundary observations; strip EOR/escape once before comparing logical bodies.
    pub(super) fn expected_body(row: &serde_json::Value) -> Vec<u8> {
        let packet: Vec<u8> = row["sent"][0]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        assert_eq!(&packet[packet.len() - 2..], &[255, 239]);
        let mut logical = Vec::new();
        let mut i = 0;
        while i < packet.len() - 2 {
            logical.push(packet[i]);
            if packet[i] == 255 && packet.get(i + 1) == Some(&255) {
                i += 1;
            }
            i += 1;
        }
        gds::parse_record(&logical).unwrap().data.to_vec()
    }
    /// Move the only owned reply into a test buffer without inspecting private body through Screen.
    pub(super) fn body(effects: Effects) -> Vec<u8> {
        let values = effects.into_boxed();
        assert_eq!(values.len(), 1);
        let Effect::SendRecord(bytes) = &values[0] else {
            panic!("expected real field reply")
        };
        gds::parse_record(bytes.as_slice()).unwrap().data.to_vec()
    }
    /// F14's variant2 declaration is12, not its sampled dynamic end7; field2 host30..33 is explicitly given by root.
    #[test]
    fn forty_eight_source_field_reply_bodies_match_all_families() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-field-read.json")).unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 48);
        for row in rows {
            let mut s = state(37);
            sample(&mut s, &row["before"]);
            let variant = row["variant"].as_u64().unwrap();
            let ffw = row["before"]["fields"][0][2].as_u64().unwrap() as u16;
            let fields = vec![
                FrameField {
                    order: 0,
                    spec: spec(
                        2,
                        if variant == 2 { 12 } else { 4 },
                        ffw,
                        variant == 2,
                        None,
                    ),
                    either_active: false,
                    exit_ready: variant == 1,
                    word_wrap: false,
                    pointer_aid: None,
                    highlight: None,
                },
                FrameField {
                    order: 0,
                    spec: spec(30, 4, 0x4000, false, None),
                    either_active: false,
                    exit_ready: false,
                    word_wrap: false,
                    pointer_aid: None,
                    highlight: None,
                },
            ];
            s.frame.fields = fields.into_boxed_slice();
            s.frame.cells[30].host = 195;
            s.frame.cells[30].translated = Translated::Scalar('C');
            let kind = row["kind"].as_u64().unwrap() as u8;
            let aid = if matches!(kind, 6 | 7 | 0x72 | 0x83) {
                0
            } else {
                0xf1
            };
            let mut l = Ledger::new(s.limits, 0).unwrap();
            let mut effects = Effects::new();
            field_read(
                &mut s.frame,
                kind,
                aid,
                (37, &crate::datastream::transaction::Aux::default()),
                &s.limits,
                &mut l,
                &mut effects,
            )
            .unwrap();
            assert_eq!(
                body(effects),
                expected_body(row),
                "variant {variant} kind {kind}"
            );
        }
    }
    /// F29/F37 separate Unicode requested unit count from plain declared Host bytes, including out-of-declaration sentinel Z.
    #[test]
    fn unicode_and_plain_return_length_numeric_matrices_are_distinct() {
        let mut counts = [0, 0, 0];
        for (source, unicode) in [
            (
                include_str!("../../tests/data/display-unicode-return.json"),
                true,
            ),
            (
                include_str!("../../tests/data/display-plain-return.json"),
                false,
            ),
        ] {
            let data: serde_json::Value = serde_json::from_str(source).unwrap();
            for row in data["rows"].as_array().unwrap() {
                let ccsid = row["ccsid"].as_u64().unwrap() as u32;
                let mut s = state(ccsid);
                sample(&mut s, &row["state"]);
                let max = row["max_return"].as_u64().unwrap() as u16;
                let mut field = spec(2, 6, 0x4800, unicode, (max != 0).then_some(max));
                if unicode {
                    field.unicode = Some(UnicodeField {
                        ccsid: row["field_ccsid"].as_u64().unwrap() as u16,
                    });
                }
                s.frame.fields = vec![FrameField {
                    order: 0,
                    spec: field,
                    either_active: false,
                    exit_ready: false,
                    word_wrap: false,
                    pointer_aid: None,
                    highlight: None,
                }]
                .into_boxed_slice();
                let mut l = Ledger::new(s.limits, 0).unwrap();
                let mut effects = Effects::new();
                let result = field_read(
                    &mut s.frame,
                    0x72,
                    0,
                    (ccsid, &crate::datastream::transaction::Aux::default()),
                    &s.limits,
                    &mut l,
                    &mut effects,
                );
                if unicode && max >= 32768 {
                    assert_eq!(result.unwrap_err(), DisplayError::ReplyCapacity);
                    counts[2] += 1;
                } else {
                    result.unwrap();
                    assert_eq!(body(effects), expected_body(row));
                    counts[usize::from(!unicode)] += 1;
                }
            }
        }
        assert_eq!(counts, [84, 90, 24]);
    }
    /// Scalar supplementary values are atomic; true wire units and U+FFFF scalar/filler retain their separate identities.
    #[test]
    fn unicode_semantic_units_capacity_filler_and_physical_bounds_are_explicit() {
        let mut s = state(1399);
        s.frame.controls.master_mdt = true;
        s.frame.fields = vec![FrameField {
            order: 0,
            spec: spec(2, 4, 0x4800, true, Some(4)),
            either_active: false,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
        }]
        .into_boxed_slice();
        s.frame.cells[2].translated = Translated::Scalar('𠀋');
        let mut l = Ledger::new(s.limits, 0).unwrap();
        let mut e = Effects::new();
        field_read(
            &mut s.frame,
            0x72,
            0,
            (1399, &crate::datastream::transaction::Aux::default()),
            &s.limits,
            &mut l,
            &mut e,
        )
        .unwrap();
        assert_eq!(&body(e)[3..], &[216, 64, 220, 11]);
        s.frame.fields[0].spec.max_return_bytes = Some(2);
        let mut e = Effects::new();
        assert_eq!(
            field_read(
                &mut s.frame,
                0x72,
                0,
                (1399, &crate::datastream::transaction::Aux::default()),
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
                &mut e
            )
            .unwrap_err(),
            DisplayError::ReplyCapacity
        );
        s.frame.cells[2].translated = Translated::WireUnit(0xd840);
        let mut e = Effects::new();
        field_read(
            &mut s.frame,
            0x72,
            0,
            (1399, &crate::datastream::transaction::Aux::default()),
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
            &mut e,
        )
        .unwrap();
        assert_eq!(&body(e)[3..], &[216, 64]);
        s.frame.cells[2].translated = Translated::WireUnit(0xffff);
        s.frame.cells[3].translated = Translated::Scalar('\u{ffff}');
        let mut e = Effects::new();
        field_read(
            &mut s.frame,
            0x72,
            0,
            (1399, &crate::datastream::transaction::Aux::default()),
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
            &mut e,
        )
        .unwrap();
        assert_eq!(&body(e)[3..], &[255, 255]);
        s.frame.fields[0].spec = spec(1919, 1, 0x4800, true, Some(4));
        let mut e = Effects::new();
        assert_eq!(
            field_read(
                &mut s.frame,
                0x72,
                0,
                (1399, &crate::datastream::transaction::Aux::default()),
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
                &mut e
            )
            .unwrap_err(),
            DisplayError::ReplyCapacity
        );
    }
    /// Signed/right-adjusted modified SF uses the semantic exit requirement, not just its explicit bit (F38).
    #[test]
    fn modified_signed_and_right_adjusted_sf_initialize_exit_ready() {
        for ffw in [0x4f00u16, 0x4805, 0x4806] {
            let mut s = state(37);
            let body = [
                4,
                17,
                0,
                8,
                17,
                1,
                2,
                29,
                (ffw >> 8) as u8,
                ffw as u8,
                32,
                0,
                4,
            ];
            s.apply_record(&gds::build_record(2, &body, gds::RecordOptions::default()).unwrap())
                .unwrap();
            assert!(s.frame.fields[0].exit_ready);
            assert!(s.frame.controls.master_mdt);
        }
    }
}

#[cfg(test)]
mod boundary_tests {
    use super::tests::{body, expected_body, sample, spec, state};
    use super::*;
    use crate::{datastream::frame::FrameField, screen::error::ScreenError};
    /// Source Vector first/next semantics preserve bypass data and intentionally differ from sorting unordered retained fields.
    #[test]
    fn sixty_four_numeric_vector_orders_keep_source_first_and_next() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-read-order.json")).unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 64);
        for row in rows {
            let mut s = state(37);
            sample(&mut s, &row["before"]);
            let fields: Vec<_> = row["before"]["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| FrameField {
                    order: 0,
                    spec: spec(
                        v[0].as_u64().unwrap() as usize,
                        1,
                        v[2].as_u64().unwrap() as u16,
                        false,
                        None,
                    ),
                    either_active: false,
                    exit_ready: false,
                    word_wrap: false,
                    pointer_aid: None,
                    highlight: None,
                })
                .collect();
            s.frame.fields = fields.into_boxed_slice();
            for (at, byte) in [(2, 193), (10, 194), (18, 195), (26, 196)] {
                s.frame.cells[at].host = byte;
            }
            let kind = row["kind"].as_u64().unwrap() as u8;
            let aid = if matches!(kind, 6 | 7 | 0x72 | 0x83) {
                0
            } else {
                0xf1
            };
            let mut e = Effects::new();
            field_read(
                &mut s.frame,
                kind,
                aid,
                (37, &crate::datastream::transaction::Aux::default()),
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
                &mut e,
            )
            .unwrap();
            assert_eq!(body(e), expected_body(row));
        }
    }
    /// Signed trim order includes non-digit overpunch and the retained one-slot shape; source negative-one-slot exceptions become capacity errors.
    #[test]
    fn one_hundred_sixty_signed_numeric_targets_cover_trim_and_overpunch() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-signed-read.json"))
                .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 160);
        let mut counts = [0, 0];
        for row in rows {
            let mut s = state(37);
            s.frame.controls.cursor = 2;
            s.frame.controls.master_mdt = true;
            s.frame.controls.opcode = 2;
            let host = row["host"].as_array().unwrap();
            s.frame.fields = vec![FrameField {
                order: 0,
                spec: spec(2, host.len(), 0x4f00, false, None),
                either_active: false,
                exit_ready: true,
                word_wrap: false,
                pointer_aid: None,
                highlight: None,
            }]
            .into_boxed_slice();
            for (i, v) in host.iter().enumerate() {
                s.frame.cells[2 + i].host = v.as_u64().unwrap() as u8;
            }
            let kind = row["kind"].as_u64().unwrap() as u8;
            let aid = if matches!(kind, 6 | 7 | 0x72 | 0x83) {
                0
            } else {
                0xf1
            };
            let mut e = Effects::new();
            let result = field_read(
                &mut s.frame,
                kind,
                aid,
                (37, &crate::datastream::transaction::Aux::default()),
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
                &mut e,
            );
            if row["exception"].is_null() {
                result.unwrap();
                assert_eq!(body(e), expected_body(row));
                counts[0] += 1;
            } else {
                assert_eq!(result.unwrap_err(), DisplayError::ReplyCapacity);
                counts[1] += 1;
            }
        }
        assert_eq!(counts, [150, 10]);
    }
    /// Exact shared costs account for both body and GDS buffers plus the real effect array, before any output allocation.
    #[test]
    fn reply_work_working_effects_and_record_limits_are_independent() {
        let defaults = DisplayLimits::default();
        let size = 3 + 13 + size_of::<Effect>();
        for resource in [D::ReplyBytes, D::WorkingBytes] {
            for exact in [false, true] {
                let mut limits = defaults;
                match resource {
                    D::ReplyBytes => limits.max_reply_bytes = if exact { 13 } else { 12 },
                    D::WorkingBytes => {
                        limits.max_working_bytes = if exact { size } else { size - 1 }
                    }
                    _ => unreachable!(),
                };
                let mut s = state(37);
                let mut e = Effects::new();
                let result = field_read(
                    &mut s.frame,
                    0x72,
                    0,
                    (37, &crate::datastream::transaction::Aux::default()),
                    &limits,
                    &mut Ledger::new(limits, 0).unwrap(),
                    &mut e,
                );
                assert_eq!(result.is_ok(), exact);
                if !exact {
                    assert!(matches!(result,Err(DisplayError::Limit{resource:r,..})if r==resource));
                }
            }
        }
        for max in [1939, 1940] {
            let mut s = state(37);
            let limits = DisplayLimits {
                screen: crate::screen::limits::ScreenLimits {
                    max_work: max,
                    ..defaults.screen
                },
                ..defaults
            };
            let mut e = Effects::new();
            let result = field_read(
                &mut s.frame,
                0x72,
                0,
                (37, &crate::datastream::transaction::Aux::default()),
                &limits,
                &mut Ledger::new(limits, 0).unwrap(),
                &mut e,
            );
            assert_eq!(result.is_ok(), max == 1940);
            if max == 1939 {
                assert!(matches!(
                    result,
                    Err(DisplayError::Screen(ScreenError::Limit {
                        resource: R::Work,
                        ..
                    }))
                ));
            }
        }
        let mut s = state(37);
        let limits = DisplayLimits {
            max_effects: 0,
            ..defaults
        };
        assert!(matches!(
            field_read(
                &mut s.frame,
                0x72,
                0,
                (37, &crate::datastream::transaction::Aux::default()),
                &limits,
                &mut Ledger::new(limits, 0).unwrap(),
                &mut Effects::new()
            ),
            Err(DisplayError::Limit {
                resource: D::Effects,
                ..
            })
        ));
    }
    /// Logical LL=65535 is accepted without Telnet framing; one additional body byte is rejected during count.
    #[test]
    fn complete_reply_wire_hard_limit_is_exact_and_never_truncates_fields() {
        for extra in [0, 1] {
            let mut s = state(37);
            s.frame.controls.master_mdt = true;
            s.frame.fields = (0..37)
                .map(|start| FrameField {
                    order: 0,
                    spec: spec(
                        start,
                        if start == 36 { 722 + extra } else { 1800 },
                        0x4000,
                        false,
                        None,
                    ),
                    either_active: false,
                    exit_ready: false,
                    word_wrap: false,
                    pointer_aid: None,
                    highlight: None,
                })
                .collect::<Vec<_>>()
                .into_boxed_slice();
            let mut e = Effects::new();
            let result = field_read(
                &mut s.frame,
                0x72,
                0,
                (37, &crate::datastream::transaction::Aux::default()),
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
                &mut e,
            );
            if extra == 0 {
                result.unwrap();
                let values = e.into_boxed();
                let Effect::SendRecord(bytes) = &values[0] else {
                    panic!("record required")
                };
                assert_eq!(bytes.as_slice().len(), 65535);
                assert_eq!(&bytes.as_slice()[..2], &[255, 255]);
                assert_eq!(
                    gds::parse_record(bytes.as_slice()).unwrap().data.len(),
                    65525
                );
            } else {
                assert!(matches!(
                    result,
                    Err(DisplayError::Limit {
                        resource: D::ReplyBytes,
                        ..
                    })
                ));
            }
        }
    }
    /// An empty Unicode body contributes only its SBA to a modified reply, even with an open chain.
    #[test]
    fn empty_master_and_unicode_continued_do_not_invent_payload() {
        let mut s = state(37);
        s.frame.fields = vec![FrameField {
            order: 0,
            spec: spec(2, 4, 0x4800, true, Some(1)),
            either_active: false,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
        }]
        .into_boxed_slice();
        for master in [false, true] {
            s.frame.controls.master_mdt = master;
            let mut e = Effects::new();
            field_read(
                &mut s.frame,
                0x72,
                0,
                (37, &crate::datastream::transaction::Aux::default()),
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
                &mut e,
            )
            .unwrap();
            assert_eq!(body(e), [1, 1, 0]);
        }
        let mut e = Effects::new();
        field_read(
            &mut s.frame,
            0x83,
            0,
            (37, &crate::datastream::transaction::Aux::default()),
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
            &mut e,
        )
        .unwrap();
        assert_eq!(body(e), [1, 1, 0, 17, 1, 3]);
        s.frame.fields[0].spec.continued = ContinuedSegment::First;
        let mut e = Effects::new();
        field_read(
            &mut s.frame,
            0x83,
            0,
            (37, &crate::datastream::transaction::Aux::default()),
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
            &mut e,
        )
        .unwrap();
        assert_eq!(body(e), [1, 1, 0, 17, 1, 3]);
    }
}

#[cfg(test)]
#[path = "reply_screen_tests.rs"]
mod screen_tests;
