//! ACS ENPTUISelectionField and its constructors define the major and minor layout (selection F1–F3/F6).

use super::{ScreenChoice, SelectionField, SelectionKind, SelectionScrollbar};
use crate::{
    datastream::{error::DisplayError, limits::Ledger},
    screen::{error::ScreenResource as R, geometry::Geometry},
};

pub(super) const SHAPE: u32 = 0x1005_0113;
pub(super) const BOUNDS: u32 = 0x1005_0112;

pub(in crate::datastream) struct Definition<'a> {
    pub(super) body: &'a [u8],
    pub(super) kind: SelectionKind,
    pub(super) mdt: bool,
    pub(super) cursor_to_input: bool,
    origin: usize,
    geometry: Geometry,
    pub(super) device: u8,
    columns: usize,
    rows: usize,
    width: usize,
    pub(super) padding: usize,
    scroll: Option<(u32, u32)>,
    minors: &'a [u8],
}

pub(super) struct Choice<'a> {
    width: usize,
    new_row: bool,
    available: bool,
    cursorable: bool,
    selected: bool,
    pub(super) text: &'a [u8],
    pub(super) outline: bool,
    pub(super) aid: u8,
    pub(super) mnemonic: Option<u8>,
    pub(super) arrows: u8,
}

struct Minors<'a>(&'a [u8]);
impl<'a> Iterator for Minors<'a> {
    type Item = Result<&'a [u8], u32>;

    fn next(&mut self) -> Option<Self::Item> {
        let len = usize::from(*self.0.first()?);
        let Some(part) = self.0.get(..len).filter(|part| part.len() >= 2) else {
            self.0 = &[];
            return Some(Err(SHAPE));
        };
        self.0 = &self.0[len..];
        Some(Ok(part))
    }
}

#[derive(Clone, Copy)]
struct Plan {
    slots: usize,
    menu_columns: Option<usize>,
}

struct Layout {
    left: usize,
    last: usize,
    scrollbar: Option<SelectionScrollbar>,
}

pub(in crate::datastream) struct Prepared<'a> {
    definition: Definition<'a>,
    plan: Plan,
    layout: Layout,
}

impl Prepared<'_> {
    pub(in crate::datastream) fn retained_bytes(&self) -> usize {
        size_of::<SelectionField>()
            + self.plan.slots * size_of::<Option<ScreenChoice>>()
            + self.definition.body.len()
    }

    pub(in crate::datastream) fn field_count(&self) -> usize {
        1 + usize::from(self.layout.scrollbar.is_some())
    }

    pub(in crate::datastream) fn valid_saved_state(
        &self,
        selected: &[u8],
        focus: Option<usize>,
        increment: u32,
    ) -> bool {
        if selected.len() != self.plan.slots
            || (increment != 0
                && !self
                    .layout
                    .scrollbar
                    .is_some_and(|bar| increment == 1 || increment == u32::from(bar.rows)))
            || focus.is_some_and(|choice| choice >= self.plan.slots)
        {
            return false;
        }
        let mut slot = 0;
        let mut valid = true;
        let layout = self.definition.layout(self.plan, |choice| {
            let selection = selected[slot];
            valid &=
                selection == 0 || (selection == 1 && choice.is_some_and(|choice| choice.available));
            valid &= focus != Some(slot) || choice.is_some_and(|choice| choice.cursorable);
            slot += 1;
        });
        layout.is_ok() && valid
    }

    pub(super) fn cursor_to_input(&self) -> bool {
        self.definition.cursor_to_input
    }

    pub(super) fn covers(&self, at: usize) -> bool {
        let pitch = self.definition.geometry.cols();
        (self.layout.left..=self.layout.last).contains(&at)
            && (self.layout.left % pitch..=self.layout.last % pitch).contains(&(at % pitch))
    }

    pub(super) fn replaces(&self, old: &SelectionField) -> bool {
        let same_format = self.definition.origin == old.origin
            && self.definition.kind == old.kind
            && self.layout.scrollbar.is_some() == old.scrollbar.is_some()
            && self.definition.body.get(9..13) == old.operands.get(9..13);
        same_format || (self.covers(old.left) && self.covers(old.last))
    }

    /// Retained admission comes first, then exactly sized working storage for materialization.
    pub(in crate::datastream) fn build(
        &self,
        order: usize,
        ccsid: u32,
        ledger: &mut Ledger,
    ) -> Result<SelectionField, DisplayError> {
        ledger.reserve(self.retained_bytes() - size_of::<SelectionField>())?;
        ledger.screen.charge(R::Work, self.plan.slots)?;
        let mut choices = Vec::with_capacity(self.plan.slots);
        self.definition
            .layout(self.plan, |choice| choices.push(choice))
            .map_err(|_| DisplayError::InvalidFrame)?;
        if choices.len() != self.plan.slots {
            return Err(DisplayError::InvalidFrame);
        }
        Ok(SelectionField {
            order,
            origin: self.definition.origin,
            left: self.layout.left,
            last: self.layout.last,
            kind: self.definition.kind,
            live: true,
            retain_button_edges: !crate::terminal_type::is_dbcs_ccsid(ccsid),
            mdt: self.definition.mdt,
            scroll_increment: 0,
            choices: choices.into_boxed_slice(),
            scrollbar: self.layout.scrollbar,
            scrollbar_registered: self.layout.scrollbar.is_some(),
            scrollbar_mdt: false,
            operands: self.definition.body.into(),
        })
    }
}

impl<'a> Definition<'a> {
    /// The incoming WDSF owns the complete byte extent before any selection operand is interpreted.
    pub(in crate::datastream) fn parse(
        body: &'a [u8],
        origin: usize,
        geometry: Geometry,
    ) -> Result<Option<Self>, u32> {
        let [
            flags,
            behavior,
            _,
            kind,
            device,
            _,
            _,
            _,
            _,
            width,
            rows,
            columns,
            padding,
            _,
            _,
            _,
            rest @ ..,
        ] = body
        else {
            return Err(SHAPE);
        };
        let attached = behavior & 0x80 != 0;
        let needed = if attached { 8 } else { 0 };
        if rest.len() <= needed {
            return Err(SHAPE);
        }
        if flags & 0xc0 == 0x40 {
            return Ok(None);
        }
        if attached && matches!(kind, 0x01 | 0x11 | 0x12 | 0x41 | 0x51) {
            return Err(BOUNDS);
        }
        let kind = match kind {
            0x01 => SelectionKind::MenuBar,
            0x41 | 0x51 => SelectionKind::PushButtons,
            0x12 | 0x22 | 0x32 => SelectionKind::MultipleChoice,
            _ => SelectionKind::SingleChoice,
        };
        let device = device & 0xf0;
        if *rows == 0
            || *columns == 0
            || *rows > 127
            || *columns > 127
            || (kind == SelectionKind::PushButtons && device == 0)
            || (matches!(
                kind,
                SelectionKind::SingleChoice | SelectionKind::MultipleChoice
            ) && matches!(device, 0x20..=0x60))
        {
            return Err(BOUNDS);
        }
        let scroll = if attached {
            let total = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]);
            let above = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]);
            if total < u32::from(*rows) || above > total - u32::from(*rows) {
                return Err(BOUNDS);
            }
            Some((total, above))
        } else {
            None
        };
        Ok(Some(Self {
            body,
            kind,
            mdt: flags & 1 != 0,
            cursor_to_input: behavior & 0x10 != 0,
            origin,
            geometry,
            device,
            columns: usize::from(*columns),
            rows: usize::from(*rows),
            width: usize::from(*width),
            padding: if *columns == 1 {
                0
            } else {
                usize::from(*padding)
            },
            scroll,
            minors: &rest[needed..],
        }))
    }

    pub(super) fn parts(&self) -> impl Iterator<Item = Result<&'a [u8], u32>> {
        Minors(self.minors)
    }

    pub(super) fn choice(&self, part: &'a [u8]) -> Result<Option<Choice<'a>>, u32> {
        match part[1] {
            1 if !(4..=19).contains(&part.len()) => return Err(SHAPE),
            9 if self.kind == SelectionKind::MenuBar => {
                if !(5..=8).contains(&part.len()) {
                    return Err(SHAPE);
                }
                if part[3] == 0 || part[3] > part[4] || usize::from(part[4]) > self.geometry.cols()
                {
                    return Err(BOUNDS);
                }
                return Ok(None);
            }
            0x10 if part.len() < 4 => return Err(SHAPE),
            0x10 if part.get(4).is_some_and(|byte| byte & 0x80 != 0) => {}
            _ => return Ok(None),
        }
        let flags = part[2];
        let numeric = if flags & 1 != 0 {
            1
        } else {
            usize::from(flags & 2)
        };
        let prefix = 5 + usize::from(flags & 8 != 0) + usize::from(flags & 4 != 0) + numeric;
        let raw = part.len().checked_sub(prefix).ok_or(SHAPE)?;
        let mut width = if self.variable() {
            self.width.min(raw)
        } else {
            self.width
        };
        if self.kind == SelectionKind::PushButtons && self.device != 0x60 && width < self.width {
            width += 2;
        }
        let text = &part[prefix..prefix + raw.min(self.width)];
        Ok(Some(Choice {
            width,
            new_row: self.kind == SelectionKind::MenuBar && flags & 0x20 != 0,
            available: flags & 0x80 == 0,
            cursorable: raw > 0 && part[3] & 0x80 == 0,
            selected: flags & 0xc0 == 0x40,
            text,
            outline: part[3] & 4 == 0,
            aid: if flags & 4 != 0 {
                part[5 + usize::from(flags & 8 != 0)]
            } else {
                0
            },
            mnemonic: if flags & 8 != 0 {
                text.get(usize::from(part[5])).copied()
            } else {
                None
            },
            arrows: part[3] & 0x78,
        }))
    }

    fn variable(&self) -> bool {
        self.kind == SelectionKind::MenuBar || self.rows == 1
    }

    /// A second pass can allocate exactly the visible entries and ACS's internal fillers.
    fn plan(&self) -> Result<Plan, u32> {
        let mut items: usize = 0;
        let mut rows = 1;
        let mut width = 0;
        let mut max = 0;
        for part in Minors(self.minors) {
            if let Some(choice) = self.choice(part?)? {
                if choice.new_row {
                    rows += 1;
                    max = max.max(width);
                    width = 0;
                }
                items += 1;
                width += 1;
            }
        }
        let menu_columns = (rows > 1).then_some(max.max(width));
        let slots = if let Some(columns) = menu_columns {
            rows * columns
        } else if !self.variable() {
            items.div_ceil(self.columns) * self.columns
        } else {
            items
        };
        if slots > self.geometry.len() || rows > self.geometry.rows() {
            return Err(BOUNDS);
        }
        Ok(Plan {
            slots,
            menu_columns,
        })
    }

    pub(in crate::datastream) fn prepare(
        self,
        ledger: &mut Ledger,
    ) -> Result<Result<Prepared<'a>, u32>, DisplayError> {
        let plan = match self.plan() {
            Ok(plan) => plan,
            Err(sense) => return Ok(Err(sense)),
        };
        ledger.screen.charge(R::Work, plan.slots)?;
        Ok(self.layout(plan, |_| {}).map(|layout| Prepared {
            definition: self,
            plan,
            layout,
        }))
    }

    /// Calculate positions in physical columns; only menu choice flags create nonuniform rows.
    fn layout(
        &self,
        plan: Plan,
        mut emit: impl FnMut(Option<ScreenChoice>),
    ) -> Result<Layout, u32> {
        let pitch = self.geometry.cols();
        let choice_field = matches!(
            self.kind,
            SelectionKind::SingleChoice | SelectionKind::MultipleChoice
        );
        self.geometry.row_col(self.origin + 1).map_err(|_| BOUNDS)?;
        let indicator = 2 * usize::from(self.device == 0 && choice_field);
        let attributes =
            if self.kind == SelectionKind::PushButtons && matches!(self.device, 0x40 | 0x50) {
                1
            } else {
                2
            };
        let left = self.origin.checked_sub(indicator).ok_or(BOUNDS)?;
        let mut emitted = 0;
        let mut row = 0;
        let mut column = 0;
        let mut line_width = 0;
        let mut first_width = 0;
        let mut menu_width = 0;
        let mut bottom = self.origin / pitch;
        let mut right = self.origin % pitch;
        for part in Minors(self.minors) {
            let Some(choice) = self.choice(part?)? else {
                continue;
            };
            let wrap = if self.kind == SelectionKind::MenuBar {
                choice.new_row
            } else {
                column == self.columns
            };
            if wrap {
                if let Some(columns) = plan.menu_columns {
                    for _ in column..columns {
                        emit(None);
                        emitted += 1;
                    }
                }
                if row == 0 {
                    first_width = line_width;
                }
                menu_width = menu_width.max(line_width);
                row += 1;
                column = 0;
                line_width = 0;
            }
            let start = self.origin + row * pitch + line_width;
            let text_start = start + 1;
            let text_end = text_start + choice.width;
            self.geometry.row_col(text_end).map_err(|_| BOUNDS)?;
            if self.kind == SelectionKind::MenuBar {
                self.geometry
                    .row_col(text_end + self.padding)
                    .map_err(|_| BOUNDS)?;
            }
            if self.kind == SelectionKind::PushButtons && text_end / pitch != start / pitch {
                return Err(BOUNDS);
            }
            bottom = bottom.max(start / pitch);
            right = right.max((text_end - start / pitch * pitch).min(pitch - 1));
            emit(Some(ScreenChoice {
                origin: start,
                text_start,
                text_length: choice.width as u16,
                available: choice.available,
                cursorable: choice.cursorable,
                selected: choice.selected,
            }));
            emitted += 1;
            let spacing_width = if self.variable() {
                choice.width
            } else {
                self.width
            };
            line_width += spacing_width + attributes + indicator + self.padding;
            column += 1;
        }
        if !self.variable() && column != 0 && column < self.columns {
            let filler = self.columns - column;
            let spacing = self.width + attributes + indicator + self.padding;
            let end =
                self.origin + row * pitch + line_width + (filler - 1) * spacing + self.width + 1;
            self.geometry.row_col(end).map_err(|_| BOUNDS)?;
            right = right.max((end - (self.origin / pitch + row) * pitch).min(pitch - 1));
            line_width += filler * spacing;
        }
        if row == 0 {
            first_width = line_width;
        }
        let left_column = left % pitch;
        let requested =
            first_width.saturating_sub(self.padding) + 2 * usize::from(self.scroll.is_some());
        if choice_field && requested > pitch - left_column {
            // ACS clamps clipped choice bounds to column 80 on either physical model (F17).
            let clipped = 80usize
                .checked_sub(left_column)
                .filter(|&width| width > 1)
                .ok_or(BOUNDS)?;
            right = right.min(left_column + clipped - 1);
        }
        for _ in emitted..plan.slots {
            emit(None);
        }
        let scrollbar = if let Some((total_rows, rows_above)) = self.scroll {
            let width = first_width
                .checked_sub(2 + self.padding + indicator)
                .ok_or(BOUNDS)?;
            let origin = self.origin + width + 1;
            let bar_last = origin + (self.rows - 1) * pitch + 2;
            self.geometry.row_col(bar_last).map_err(|_| BOUNDS)?;
            bottom = bottom.max(bar_last / pitch);
            right = right.max(bar_last % pitch);
            let (thumb_offset, thumb_length) = crate::datastream::scrollbar::initial_thumb(
                crate::screen::scrollbar::ScrollbarAxis::Vertical,
                self.rows as u8,
                total_rows,
                rows_above,
            );
            Some(SelectionScrollbar {
                origin,
                rows: self.rows as u8,
                total_rows,
                rows_above,
                thumb_offset: thumb_offset as u8,
                thumb_length: thumb_length as u8,
            })
        } else {
            None
        };
        if self.kind == SelectionKind::MenuBar {
            let mut separator = None;
            for part in Minors(self.minors) {
                let part = part?;
                if part[1] == 9 {
                    separator = Some(part);
                }
            }
            self.check_menu_bounds(row, menu_width.max(line_width), separator)?;
        }
        Ok(Layout {
            left,
            last: bottom * pitch + right,
            scrollbar,
        })
    }
    /// ACS admits the declaration using flat rectangle endpoints even though the separator paints
    /// at an absolute screen row. Reserve an extra declaration row when minor 09 is present (F24).
    fn check_menu_bounds(
        &self,
        last_row: usize,
        widest_row: usize,
        separator: Option<&[u8]>,
    ) -> Result<(), u32> {
        let pitch = self.geometry.cols();
        let (depth, width) = match separator {
            Some(line) => {
                let visual_end = (last_row + 1) * pitch + usize::from(line[4] - 1);
                self.geometry.row_col(visual_end).map_err(|_| BOUNDS)?;
                (last_row + 1, usize::from(line[4] - line[3]) + 1)
            }
            None => (last_row, widest_row.saturating_sub(self.padding)),
        };
        let last = self.origin + depth * pitch + width.checked_sub(1).ok_or(BOUNDS)?;
        if last <= self.origin {
            return Err(BOUNDS);
        }
        self.geometry.row_col(last).map_err(|_| BOUNDS)?;
        Ok(())
    }
}
