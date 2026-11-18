//! CP3811 offsets start at the outer LLCP, unlike the payload-relative index stored here.
use super::parse::{add, i32_at, mul, positive, span, walk_nested};
use super::*;

pub(super) struct SupplementalSet {
    raw: RawRegion,
    context: MetadataContext,
    backing_policy: BackingPolicy,
    columns: PaidVec<SupplementalColumn>,
    _lease: RetentionLease,
}
struct SupplementalColumn {
    fixed: Range<usize>,
    texts: PaidVec<TextIndex>,
}
/// Supplemental information is separate from format CPs: duplicate sets are never silently merged.
pub struct SupplementalRef<'a> {
    set: &'a SupplementalSet,
}
/// A zero-based borrowed column points into the original CP3811 payload without copying names.
pub struct SupplementalColumnRef<'a> {
    set: &'a SupplementalSet,
    column: &'a SupplementalColumn,
    index: usize,
}
impl SupplementalRef<'_> {
    /// Empty CP differs from a valid header declaring zero columns.
    pub fn has_data(&self) -> bool {
        !self.set.raw.is_empty()
    }
    /// Only a present header carries a declared column count.
    pub fn column_count(&self) -> Option<usize> {
        self.has_data().then_some(self.set.columns.items.len())
    }
    /// Borrow the full supplemental raw owner including unknown header/tail bytes.
    pub fn raw(&self) -> &RawRegion {
        &self.set.raw
    }
    /// Borrow one column by zero-based ordinal; Source's one-based accessor is not exported.
    pub fn column(&self, index: usize) -> Option<SupplementalColumnRef<'_>> {
        self.set
            .columns
            .items
            .get(index)
            .map(|column| SupplementalColumnRef {
                set: self.set,
                column,
                index,
            })
    }
}
impl SupplementalColumnRef<'_> {
    /// Inspect the zero-based ordinal that this fixed supplemental record describes.
    pub const fn index(&self) -> usize {
        self.index
    }
    /// Borrow all sixteen fixed descriptor bytes, including unclassified flags/tail.
    pub fn raw(&self) -> &[u8] {
        &self.set.raw.expose()[self.column.fixed.clone()]
    }
    /// Preserve bitmap bytes without turning arbitrary signed bits into booleans.
    pub fn bitmap_raw(&self) -> &[u8] {
        &self.raw()[..4]
    }
    /// Inspect the ordered count of names, labels and unknown nested records.
    pub fn record_count(&self) -> usize {
        self.column.texts.items.len()
    }
    /// Borrow one nested record without replacing an earlier duplicate label.
    pub fn record(&self, index: usize) -> Option<MetadataTextRef<'_>> {
        self.column.texts.items.get(index).map(|entry| {
            text::view(
                self.set.raw.expose(),
                entry,
                self.set.context.server_ccsid,
                self.set.raw.backing_kind(),
            )
        })
    }
}
impl SupplementalSet {
    pub(super) fn borrow(&self) -> SupplementalRef<'_> {
        SupplementalRef { set: self }
    }
    /// All supplemental columns/nested references count even when they alias the same bytes.
    pub(super) fn check_current_limits(
        &self,
        totals: &mut parse::Totals,
        work: &mut OperationWork<'_>,
    ) -> Result<()> {
        self.backing_policy.check(work)?;
        totals.extra(
            self.columns.items.capacity(),
            Some(DescriptorRole::Columns),
            work,
        )?;
        charge(work, self.columns.items.len())?;
        for column in &self.columns.items {
            totals.extra(column.texts.items.capacity(), None, work)?;
        }
        Ok(())
    }
}
/// Validate every declared nested region even if its label encoding is unsupported.
pub(super) fn validate(
    bytes: &[u8],
    totals: &mut parse::Totals,
    work: &mut OperationWork<'_>,
) -> Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    let count = count(bytes)?;
    totals.extra(count, Some(DescriptorRole::Columns), work)?;
    for index in 0..count {
        let range = variable(bytes, index)?;
        let records = walk_nested(bytes, range, true, |_| Ok(()), work)?;
        totals.extra(records, None, work)?;
    }
    Ok(())
}
/// Supplemental views share the same ledger and preserve all aliases and nested duplicates.
pub(super) fn build(
    raw: RawRegion,
    context: MetadataContext,
    backing_policy: BackingPolicy,
    actual: &mut parse::Totals,
    work: &mut OperationWork<'_>,
) -> Result<SupplementalSet> {
    charge(work, raw.len())?;
    let count = if raw.is_empty() {
        0
    } else {
        count(raw.expose())?
    };
    let lease = owner_lease::<SupplementalSet>(raw.ledger(), work)?;
    let mut columns = PaidVec::new(count, raw.ledger(), work)?;
    actual.extra(
        columns.items.capacity() - count,
        Some(DescriptorRole::Columns),
        work,
    )?;
    for index in 0..count {
        let variable = variable(raw.expose(), index)?;
        let count = walk_nested(raw.expose(), variable.clone(), true, |_| Ok(()), work)?;
        let mut texts = PaidVec::new(count, raw.ledger(), work)?;
        actual.extra(texts.items.capacity() - count, None, work)?;
        walk_nested(
            raw.expose(),
            variable,
            true,
            |entry| {
                texts.items.push(entry);
                Ok(())
            },
            work,
        )?;
        let start = add(10, mul(index, 16)?)?;
        columns.items.push(SupplementalColumn {
            fixed: start..add(start, 16)?,
            texts,
        });
    }
    Ok(SupplementalSet {
        raw,
        context,
        backing_policy,
        columns,
        _lease: lease,
    })
}
fn count(bytes: &[u8]) -> Result<usize> {
    span(bytes, 0, 10)?;
    let count = positive(i32_at(bytes, 0)?)?;
    span(bytes, 10, mul(count, 16)?)?;
    Ok(count)
}
fn variable(bytes: &[u8], index: usize) -> Result<Range<usize>> {
    let at = add(10, mul(index, 16)?)?;
    let length = positive(i32_at(bytes, add(at, 8)?)?)?;
    // A zero-length reference has no addressed bytes; Source does not require its offset to exist.
    if length == 0 {
        return Ok(0..0);
    }
    let outer = positive(i32_at(bytes, add(at, 4)?)?)?;
    let start = outer.checked_sub(6).ok_or(Kind::InvalidLength)?;
    span(bytes, start, length)?;
    Ok(start..add(start, length)?)
}
redacted!(SupplementalRef<'_>, SupplementalColumnRef<'_>);
