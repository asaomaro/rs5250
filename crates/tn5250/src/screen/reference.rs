//! ACS FFT5250 next/previous and ECLPS text/ScreenText boundary facts, research F5–F8 and D7.
//! These are pure references: no PS keyboard side effects, SO lookbehind or implicit cursor exception.
use super::{
    error::{ScreenError, ScreenResource as R},
    field::{ContinuedSegment, DbcsType, FieldSpec, Progression},
    limits::{Budget, ScreenLimits},
    model::Screen,
};

/// Standard-list membership is separate from input eligibility: bypass fields still occupy target numbers.
fn standard(field: &FieldSpec) -> bool {
    matches!(
        field.continued,
        ContinuedSegment::None | ContinuedSegment::First
    )
}
/// Charge every declaration visited, including nested lookups, to the same caller budget.
fn field_at(
    screen: &Screen,
    position: usize,
    budget: &mut Budget,
) -> Result<Option<usize>, ScreenError> {
    for (id, field) in screen.fields().iter().enumerate() {
        budget.charge(R::Work, 1)?;
        if position >= field.start && position - field.start < field.input_len {
            return Ok(Some(id));
        }
    }
    Ok(None)
}
/// Pure FFT skips a leading SO except in an Open field; it never wraps past the screen end.
fn input_start(
    screen: &Screen,
    id: Option<usize>,
    budget: &mut Budget,
) -> Result<Option<usize>, ScreenError> {
    let Some(id) = id else { return Ok(None) };
    budget.charge(R::Work, 1)?;
    let field = &screen.fields()[id];
    let start =
        field.start + usize::from(field.dbcs != DbcsType::Open && screen.is_shift_out(field.start));
    screen.geometry().row_col(start)?;
    Ok(Some(start))
}
impl Screen {
    /// Return the first declared containing field; an invalid physical position is not a missing field.
    pub fn field_at(
        &self,
        position: usize,
        limits: &ScreenLimits,
    ) -> Result<Option<usize>, ScreenError> {
        self.geometry().row_col(position)?;
        let mut budget = Budget::new(*limits);
        budget.charge(R::Fields, self.fields().len())?;
        field_at(self, position, &mut budget)
    }
    /// Metadata lookup has no scan or content projection and an absent ID is unambiguous.
    pub fn field(&self, id: usize) -> Option<&FieldSpec> {
        self.fields().get(id)
    }
    /// Follow explicit forward progress, otherwise scan declaration order and use ACS's broader wrap rule.
    pub fn next_input_start(
        &self,
        position: usize,
        limits: &ScreenLimits,
    ) -> Result<Option<usize>, ScreenError> {
        self.geometry().row_col(position)?;
        let mut b = Budget::new(*limits);
        b.charge(R::Fields, self.fields().len())?;
        if let Some(current) = field_at(self, position, &mut b)? {
            let field = &self.fields()[current];
            if !field.ffw.bypass()
                && let Progression::To(target) = field.progress
            {
                let mut number = 0;
                let mut resolved = false;
                for (id, field) in self.fields().iter().enumerate() {
                    b.charge(R::Work, 1)?;
                    if standard(field) {
                        number += 1;
                        if number == target {
                            resolved = true;
                            if !field.ffw.bypass() {
                                return input_start(self, Some(id), &mut b);
                            }
                            break;
                        }
                    }
                }
                if !resolved {
                    return Err(ScreenError::InvalidField);
                }
            }
        }
        for (id, field) in self.fields().iter().enumerate() {
            b.charge(R::Work, 1)?;
            if field.start > position && !field.ffw.bypass() && standard(field) {
                return input_start(self, Some(id), &mut b);
            }
        }
        for (id, field) in self.fields().iter().enumerate() {
            b.charge(R::Work, 1)?;
            if !field.ffw.bypass() {
                return input_start(self, Some(id), &mut b);
            }
        }
        Ok(None)
    }
    /// Resolve incoming progress only at the current start; ordinary reverse scanning keeps definition order.
    pub fn previous_input_start(
        &self,
        position: usize,
        limits: &ScreenLimits,
    ) -> Result<Option<usize>, ScreenError> {
        self.geometry().row_col(position)?;
        let mut b = Budget::new(*limits);
        b.charge(R::Fields, self.fields().len())?;
        if self.navigation().cursor_progress
            && let Some(current) = field_at(self, position, &mut b)?
            && self.fields()[current].start == position
        {
            let mut wanted = 0;
            let mut number = 0;
            for (id, field) in self.fields().iter().enumerate() {
                b.charge(R::Work, 1)?;
                if standard(field) {
                    number += 1;
                    if id == current {
                        wanted = number;
                    }
                }
            }
            for (id, field) in self.fields().iter().enumerate() {
                b.charge(R::Work, 1)?;
                let target = match field.progress {
                    Progression::To(n) => n,
                    _ => 0,
                };
                if standard(field) && !field.ffw.bypass() && target == wanted {
                    return input_start(self, Some(id), &mut b);
                }
            }
        }
        let mut suffix = false;
        for (id, field) in self.fields().iter().enumerate().rev() {
            b.charge(R::Work, 1)?;
            suffix |= field.start < position;
            if suffix && !field.ffw.bypass() && standard(field) {
                return input_start(self, Some(id), &mut b);
            }
        }
        for (id, field) in self.fields().iter().enumerate().rev() {
            b.charge(R::Work, 1)?;
            if !field.ffw.bypass() && standard(field) {
                return input_start(self, Some(id), &mut b);
            }
        }
        Ok(None)
    }
    /// Return masked semantic text without trim, line separators or host-byte interpretation.
    pub fn text(&self, limits: &ScreenLimits) -> Result<String, ScreenError> {
        self.text_range(0, self.geometry().len(), limits)
    }
    /// A row uses a direct physical range so its work cannot hide an uncharged prefix traversal.
    pub fn row_text(&self, row: usize, limits: &ScreenLimits) -> Result<String, ScreenError> {
        let start = self.geometry().position(row, 0)?;
        self.text_range(start, start + self.geometry().cols(), limits)
    }
    /// Count with the same immutable masked walker used for emission before reserving UTF8 storage.
    fn text_range(
        &self,
        start: usize,
        end: usize,
        limits: &ScreenLimits,
    ) -> Result<String, ScreenError> {
        let mut b = Budget::new(*limits);
        b.charge(R::Cells, end - start)?;
        for cell in self.public_range(start, end) {
            b.charge(R::Work, 1)?;
            if let Some(ch) = cell.content.semantic() {
                b.charge(R::TextBytes, ch.len_utf8())?;
            }
        }
        b.charge(R::Work, end - start)?;
        let mut result = String::with_capacity(b.used(R::TextBytes));
        for cell in self.public_range(start, end) {
            if let Some(ch) = cell.content.semantic() {
                result.push(ch);
            }
        }
        Ok(result)
    }
    /// Return separator edge indices from layout only, including hidden column separators.
    pub fn column_separators(
        &self,
        row: usize,
        limits: &ScreenLimits,
    ) -> Result<Vec<usize>, ScreenError> {
        let start = self.geometry().position(row, 0)?;
        let cols = self.geometry().cols();
        let mut b = Budget::new(*limits);
        b.charge(R::Cells, cols)?;
        b.charge(R::Work, 2)?;
        let left = row > 0 && !self.layout(start).1 && self.layout(start - 1).0.column_separator();
        let mut count = usize::from(left);
        for pos in start..start + cols {
            b.charge(R::Work, 1)?;
            if self.layout(pos).0.column_separator() {
                count += 1;
            }
        }
        b.charge(R::Matches, count)?;
        b.charge(R::Work, cols)?;
        let mut result = Vec::with_capacity(count);
        if left {
            result.push(0);
        }
        for col in 0..cols {
            if self.layout(start + col).0.column_separator() {
                result.push(col + 1);
            }
        }
        Ok(result)
    }
}
