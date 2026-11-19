//! Native saved-grid tails are independent of the existing character and field layout.

use super::{Cursor, Emit, INVALID, Region};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource},
        frame::Frame,
        limits::{DisplayLimits, Ledger},
    },
    screen::{
        error::ScreenResource::Work,
        geometry::Geometry,
        grid::{GRID_PLACEMENTS, GridCell, GridPlane, GridStroke},
    },
};

pub(super) const SOURCE_FLAG: u16 = 0x0020;
pub(super) const VISIBLE_FLAG: u16 = 0x0040;
const EDGE_MASK: u8 = 0x0f;

impl Region {
    /// Use the existing flat region; a valid saved row can extend into the next physical row.
    fn contains_displayed(self, geometry: Geometry, index: usize) -> bool {
        let cols = geometry.cols();
        let start = self.row * cols + self.col;
        index
            .checked_sub(start)
            .is_some_and(|offset| offset / cols < self.depth && offset % cols < self.width)
    }
}

fn cell_at(cells: &[GridCell], index: usize) -> GridCell {
    cells.get(index).copied().unwrap_or_default()
}

struct Run {
    start: usize,
    count: usize,
    cell: GridCell,
}

fn runs(cells: usize, at: impl Fn(usize) -> GridCell) -> impl Iterator<Item = Run> {
    let mut index = 0;
    std::iter::from_fn(move || {
        while index < cells {
            let start = index;
            let cell = at(index);
            index += 1;
            if cell.is_empty() {
                continue;
            }
            while index < cells && at(index) == cell {
                index += 1;
            }
            return Some(Run {
                start,
                count: index - start,
                cell,
            });
        }
        None
    })
}

#[derive(Clone, Copy)]
struct Measure {
    size: usize,
    runs: usize,
}
impl Measure {
    fn count(
        runs: impl Iterator<Item = Run>,
        limits: &DisplayLimits,
    ) -> Result<Self, DisplayError> {
        let mut length = 2;
        let mut count = 0;
        for run in runs {
            let size = 5 + 2 * run.cell.mask().count_ones() as usize;
            length = limits.checked_add(DisplayResource::SavedBytes, length, size)?;
            count += 1;
        }
        Ok(Self {
            size: length,
            runs: count,
        })
    }

    fn emit(self, runs: impl Iterator<Item = Run>, writer: &mut Emit) -> Result<(), DisplayError> {
        writer.word(self.runs)?;
        for run in runs {
            writer.word(run.start)?;
            writer.word(run.count)?;
            writer.byte(run.cell.mask())?;
            for (direction, anchored) in GRID_PLACEMENTS {
                if let Some(stroke) = run.cell.get_stroke(direction, anchored) {
                    writer.byte(stroke.color)?;
                    writer.byte(stroke.line_style)?;
                }
            }
        }
        Ok(())
    }
}

pub(super) struct Encoding {
    source: Option<Measure>,
    visible: Option<Measure>,
}

impl Encoding {
    pub(super) fn prepare(
        frame: &Frame,
        region: Region,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let source = frame.grid.cells();
        let visible = frame.visible_grid();
        let geometry = frame.geometry;
        let source_section = if source.is_empty() {
            None
        } else {
            // Both the measure and the later emission scan the complete source area.
            ledger
                .screen
                .charge(Work, limits.screen.checked_product(Work, source.len(), 4)?)?;
            Some(Measure::count(
                runs(source.len(), |index| source[index]),
                limits,
            )?)
        };
        let mut visible_section = None;
        if !std::ptr::eq(source, visible) {
            let area = |index| region.contains_displayed(geometry, index);
            ledger.screen.charge(
                Work,
                limits
                    .screen
                    .checked_product(Work, geometry.len(), 2 * GRID_PLACEMENTS.len())?,
            )?;
            let differs = (0..geometry.len()).any(|index| {
                cell_at(source, index).select_visible(index, geometry, area)
                    != cell_at(visible, index).select_visible(index, geometry, area)
            });
            if differs {
                ledger.screen.charge(
                    Work,
                    limits.screen.checked_product(
                        Work,
                        visible.len(),
                        4 * GRID_PLACEMENTS.len(),
                    )?,
                )?;
                visible_section = Some(Measure::count(
                    runs(visible.len(), |index| {
                        visible[index].select_visible(index, geometry, area)
                    }),
                    limits,
                )?);
            }
        }
        Ok(Self {
            source: source_section,
            visible: visible_section,
        })
    }

    pub(super) fn flags(&self) -> u16 {
        (u16::from(self.source.is_some()) * SOURCE_FLAG)
            | (u16::from(self.visible.is_some()) * VISIBLE_FLAG)
    }

    pub(super) fn size(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        limits.checked_add(
            DisplayResource::SavedBytes,
            self.source.map_or(0, |measure| measure.size),
            self.visible.map_or(0, |measure| measure.size),
        )
    }

    pub(super) fn emit(
        self,
        frame: &Frame,
        region: Region,
        writer: &mut Emit,
    ) -> Result<(), DisplayError> {
        if let Some(source) = self.source {
            let cells = frame.grid.cells();
            source.emit(runs(cells.len(), |index| cells[index]), writer)?;
        }
        if let Some(visible) = self.visible {
            let cells = frame.visible_grid();
            let geometry = frame.geometry;
            visible.emit(
                runs(cells.len(), |index| {
                    cells[index].select_visible(index, geometry, |position| {
                        region.contains_displayed(geometry, position)
                    })
                }),
                writer,
            )?;
        }
        Ok(())
    }
}

struct Section<'a> {
    bytes: &'a [u8],
    runs: usize,
}

impl<'a> Section<'a> {
    fn plan(
        reader: &mut Cursor<'a>,
        geometry: Geometry,
        region: Option<Region>,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let start = reader.at;
        let runs = usize::from(reader.word()?);
        if runs > geometry.len() || (runs == 0 && region.is_none()) {
            return Err(INVALID);
        }
        let mut min = 0;
        for _ in 0..runs {
            let run = read_run(reader)?;
            let end = run.start.checked_add(run.count).ok_or(INVALID)?;
            if run.count == 0 || run.start < min || end > geometry.len() {
                return Err(INVALID);
            }
            if region.is_none() && run.cell.mask() & !EDGE_MASK != 0 {
                return Err(INVALID);
            }
            if let Some(region) = region {
                ledger.screen.charge(
                    Work,
                    limits
                        .screen
                        .checked_product(Work, run.count, GRID_PLACEMENTS.len())?,
                )?;
                for index in run.start..end {
                    if run.cell.select_visible(index, geometry, |position| {
                        region.contains_displayed(geometry, position)
                    }) != run.cell
                    {
                        return Err(INVALID);
                    }
                }
            }
            min = end;
        }
        Ok(Self {
            bytes: &reader.bytes[start..reader.at],
            runs,
        })
    }

    fn decode(
        self,
        geometry: Geometry,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<GridPlane, DisplayError> {
        if self.runs == 0 {
            return Ok(GridPlane::default());
        }
        ledger.reserve(plane_bytes(limits, geometry)?)?;
        ledger.screen.charge(
            Work,
            limits.screen.checked_product(Work, geometry.len(), 5)?,
        )?;
        let mut result = GridPlane::new(geometry.len());
        let mut reader = Cursor {
            bytes: self.bytes,
            at: 2,
        };
        for _ in 0..self.runs {
            let run = read_run(&mut reader)?;
            for index in run.start..run.start + run.count {
                result.replace_cell(index, run.cell);
            }
        }
        Ok(result)
    }
}

fn read_run(reader: &mut Cursor<'_>) -> Result<Run, DisplayError> {
    let start = usize::from(reader.word()?);
    let count = usize::from(reader.word()?);
    let mask = reader.byte()?;
    if mask == 0 {
        return Err(INVALID);
    }
    let mut cell = GridCell::default();
    for (bit, (direction, anchored)) in GRID_PLACEMENTS.into_iter().enumerate() {
        if mask & (1 << bit) != 0 {
            let stroke = GridStroke {
                color: reader.byte()?,
                line_style: reader.byte()?,
            };
            cell = cell.with_stroke(direction, anchored, Some(stroke));
        }
    }
    Ok(Run { start, count, cell })
}

pub(super) struct GridPlan<'a> {
    source: Option<Section<'a>>,
    visible: Option<Section<'a>>,
}
impl<'a> GridPlan<'a> {
    pub(super) fn parse(
        reader: &mut Cursor<'a>,
        geometry: Geometry,
        region: Region,
        flags: u16,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let source = (flags & SOURCE_FLAG != 0)
            .then(|| Section::plan(reader, geometry, None, limits, ledger))
            .transpose()?;
        let visible = (flags & VISIBLE_FLAG != 0)
            .then(|| Section::plan(reader, geometry, Some(region), limits, ledger))
            .transpose()?;
        Ok(Self { source, visible })
    }

    pub(super) fn retained_bytes(
        &self,
        geometry: Geometry,
        full: bool,
        limits: &DisplayLimits,
    ) -> Result<usize, DisplayError> {
        let planes = usize::from(self.source.is_some())
            + usize::from(
                full && self
                    .visible
                    .as_ref()
                    .is_some_and(|section| section.runs > 0),
            );
        if planes == 0 {
            Ok(0)
        } else {
            limits.checked_product(
                DisplayResource::RetainedBytes,
                planes,
                plane_bytes(limits, geometry)?,
            )
        }
    }

    pub(super) fn decode(
        self,
        geometry: Geometry,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<DecodedGrids, DisplayError> {
        let source = self
            .source
            .map(|section| section.decode(geometry, limits, ledger))
            .transpose()?
            .unwrap_or_default();
        let visible = self
            .visible
            .map(|section| section.decode(geometry, limits, ledger))
            .transpose()?;
        Ok(DecodedGrids { source, visible })
    }
}

pub(super) struct DecodedGrids {
    source: GridPlane,
    visible: Option<GridPlane>,
}

impl DecodedGrids {
    pub(super) fn retained_bytes(
        &self,
        full: bool,
        limits: &DisplayLimits,
    ) -> Result<usize, DisplayError> {
        let visible = if full {
            self.visible
                .as_ref()
                .map_or(0, |grid| size_of_val(grid.cells()))
        } else {
            0
        };
        limits.checked_add(
            DisplayResource::RetainedBytes,
            size_of_val(self.source.cells()),
            visible,
        )
    }

    pub(super) fn restore(
        self,
        frame: &mut Frame,
        region: Region,
        field_count: usize,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        let geometry = frame.geometry;
        let source_bytes = size_of_val(self.source.cells());
        let visible = if region.full {
            self.visible
        } else {
            let old = frame.visible_grid();
            let source = self.source.cells();
            let restored = self.visible.as_ref().unwrap_or(&self.source).cells();
            if old.is_empty() && source.is_empty() && restored.is_empty() {
                None
            } else {
                let area = |position| region.contains_displayed(geometry, position);
                let merged_at = |index| {
                    let mut cell =
                        cell_at(old, index)
                            .select_visible(index, geometry, |position| !area(position));
                    let incoming = cell_at(restored, index).select_visible(index, geometry, area);
                    for (side, anchored) in GRID_PLACEMENTS {
                        if let Some(stroke) = incoming.get_stroke(side, anchored) {
                            cell = cell.with_stroke(side, anchored, Some(stroke));
                        }
                    }
                    cell
                };
                ledger.screen.charge(
                    Work,
                    limits.screen.checked_product(
                        Work,
                        geometry.len(),
                        3 * GRID_PLACEMENTS.len(),
                    )?,
                )?;
                let mut different = false;
                let mut nonempty = false;
                for index in 0..geometry.len() {
                    let cell = merged_at(index);
                    different |= cell != cell_at(source, index);
                    nonempty |= !cell.is_empty();
                }
                if !different {
                    None
                } else if !nonempty {
                    Some(GridPlane::default())
                } else {
                    let bytes = plane_bytes(limits, geometry)?;
                    let total =
                        limits.checked_add(DisplayResource::RetainedBytes, source_bytes, bytes)?;
                    ledger.check_retained_with_grid(frame.physical_len(), field_count, total)?;
                    ledger.reserve(bytes)?;
                    ledger.screen.charge(
                        Work,
                        limits.screen.checked_product(
                            Work,
                            geometry.len(),
                            3 * GRID_PLACEMENTS.len() + 1,
                        )?,
                    )?;
                    let mut view = GridPlane::new(geometry.len());
                    for index in 0..geometry.len() {
                        view.replace_cell(index, merged_at(index));
                    }
                    Some(view)
                }
            }
        };
        let visible_bytes = visible.as_ref().map_or(0, |grid| size_of_val(grid.cells()));
        let total =
            limits.checked_add(DisplayResource::RetainedBytes, source_bytes, visible_bytes)?;
        ledger.check_retained_with_grid(frame.physical_len(), field_count, total)?;
        frame.replace_saved_grids(self.source, visible, ledger);
        Ok(())
    }
}

fn plane_bytes(limits: &DisplayLimits, geometry: Geometry) -> Result<usize, DisplayError> {
    limits.checked_product(
        DisplayResource::RetainedBytes,
        geometry.len(),
        size_of::<GridCell>(),
    )
}

#[cfg(test)]
mod tests;
