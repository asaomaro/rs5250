//! Fixed family strides and signed dimensions are validated before any scalar mapping.
use super::*;

#[derive(Default, Clone, Copy)]
pub(super) struct Totals {
    pub(super) records: usize,
    metadata: usize,
    columns: usize,
    markers: usize,
}
impl Totals {
    /// Admit total metadata work/index size across every CP, not only each individual format.
    pub(super) fn extra(
        &mut self,
        count: usize,
        role: Option<DescriptorRole>,
        work: &OperationWork<'_>,
    ) -> Result<()> {
        self.metadata = add(self.metadata, count)?;
        match role {
            Some(DescriptorRole::Columns) => self.columns = add(self.columns, count)?,
            Some(DescriptorRole::Markers) => self.markers = add(self.markers, count)?,
            None => {}
        }
        self.check(work)
    }
    pub(super) fn check(&self, work: &OperationWork<'_>) -> Result<()> {
        work.limits()
            .check(Resource::MetadataFields, self.metadata)?;
        work.limits().check(Resource::Columns, self.columns)?;
        work.limits().check(Resource::Markers, self.markers)
    }
}
/// Actual DBBaseReplyDS dispatch assigns role and family; package/variable rows are separate CPs.
pub(super) fn dispatch(code: u16) -> Option<(FormatShape, DescriptorRole)> {
    Some(match code {
        0x3805 => (FormatShape::Original, DescriptorRole::Columns),
        0x3808 => (FormatShape::Original, DescriptorRole::Markers),
        0x380c => (FormatShape::Extended, DescriptorRole::Columns),
        0x380d => (FormatShape::Extended, DescriptorRole::Markers),
        0x3812 => (FormatShape::Super, DescriptorRole::Columns),
        0x3813 => (FormatShape::Super, DescriptorRole::Markers),
        _ => return None,
    })
}
pub(super) fn is_metadata(code: u16) -> bool {
    dispatch(code).is_some() || matches!(code, 0x3811 | 0x380b)
}
/// First pass checks all native boundaries before any second-pass type mapping or allocation.
pub(super) fn validate(
    code: u16,
    bytes: &[u8],
    totals: &mut Totals,
    work: &mut OperationWork<'_>,
) -> Result<()> {
    if !is_metadata(code) {
        return Ok(());
    }
    totals.records = add(totals.records, 1)?;
    totals.extra(1, None, work)?;
    charge(work, bytes.len())?;
    if let Some((shape, role)) = dispatch(code) {
        if bytes.is_empty() {
            return Ok(());
        }
        let header = header(bytes, shape)?;
        work.limits().check(Resource::RowBytes, header.stride)?;
        totals.extra(header.count, Some(role), work)?;
        let mut width = 0;
        for index in 0..header.count {
            let field = field(bytes, shape, index)?;
            width = add(width, field.native.width())?;
            if width > header.stride {
                return Err(Kind::InvalidLength.into());
            }
            if !is_array(field.native, field.flags) {
                work.limits()
                    .check(Resource::ValueBytes, field.native.width())?;
            }
            let count = walk_texts(bytes, shape, index, |_| Ok(()), work)?;
            totals.extra(count, None, work)?;
        }
    } else if code == 0x3811 {
        supplemental::validate(bytes, totals, work)?;
    }
    Ok(())
}
struct Header {
    count: usize,
    stride: usize,
    fixed_end: usize,
}
/// Negative count/stride cannot become a huge unsigned length or wrap into valid empty metadata.
fn header(bytes: &[u8], shape: FormatShape) -> Result<Header> {
    let (base, stride) = family(shape);
    span(bytes, 0, base)?;
    let (count, record) = if shape == FormatShape::Original {
        (positive(i16_at(bytes, 4)?)?, positive(i16_at(bytes, 6)?)?)
    } else {
        (positive(i32_at(bytes, 4)?)?, positive(i32_at(bytes, 12)?)?)
    };
    let fixed_end = add(base, mul(count, stride)?)?;
    span(bytes, 0, fixed_end)?;
    Ok(Header {
        count,
        stride: record,
        fixed_end,
    })
}
struct Field {
    native: NativeScalarMetadata,
    parameter: u8,
    word: u16,
    flags: Option<u32>,
    hint: Option<i32>,
    maximum: Option<i32>,
}
/// Read only the chosen family's fixed offsets; description-word bits never choose its stride.
fn field(bytes: &[u8], shape: FormatShape, index: usize) -> Result<Field> {
    let (base, stride) = family(shape);
    let at = add(base, mul(index, stride)?)?;
    span(bytes, at, stride)?;
    let original = shape == FormatShape::Original;
    let width = if original {
        positive(i16_at(bytes, add(at, 4)?)?)?
    } else {
        positive(i32_at(bytes, add(at, 4)?)?)?
    };
    let scale_at = if original { 6 } else { 8 };
    let scale = i16_at(bytes, add(at, scale_at)?)?;
    let precision = i16_at(bytes, add(at, scale_at + 2)?)?;
    let ccsid = u16_at(bytes, add(at, scale_at + 4)?)?;
    Ok(Field {
        native: NativeScalarMetadata::new(
            u16_at(bytes, add(at, 2)?)?,
            ccsid,
            width,
            precision,
            scale,
        ),
        parameter: bytes[add(at, scale_at + 6)?],
        word: u16_at(bytes, at)?,
        flags: if shape == FormatShape::Super {
            Some(u32_at(bytes, add(at, 21)?)?)
        } else {
            None
        },
        hint: if original {
            None
        } else {
            Some(i32_at(bytes, add(at, 17)?)?)
        },
        maximum: if original {
            None
        } else {
            Some(i32_at(bytes, add(at, 26)?)?)
        },
    })
}
/// Build only after the envelope-wide structural pass, charging each independent native owner.
pub(super) fn build(
    raw: RawRegion,
    shape: FormatShape,
    role: DescriptorRole,
    context: MetadataContext,
    backing_policy: BackingPolicy,
    actual: &mut Totals,
    work: &mut OperationWork<'_>,
) -> Result<DescriptorSet> {
    charge(work, raw.len())?;
    let header = header(raw.expose(), shape)?;
    let lease = owner_lease::<DescriptorSet>(raw.ledger(), work)?;
    let mut fields = PaidVec::new(header.count, raw.ledger(), work)?;
    actual.extra(fields.items.capacity() - header.count, Some(role), work)?;
    work.limits()
        .check(role_resource(role), fields.items.capacity())?;
    let mut offset = 0;
    for index in 0..header.count {
        let input = field(raw.expose(), shape, index)?;
        let count = walk_texts(raw.expose(), shape, index, |_| Ok(()), work)?;
        let mut texts = PaidVec::new(count, raw.ledger(), work)?;
        actual.extra(texts.items.capacity() - count, None, work)?;
        walk_texts(
            raw.expose(),
            shape,
            index,
            |entry| {
                texts.items.push(entry);
                Ok(())
            },
            work,
        )?;
        // Scalar constructors may validate a constant-sized charset alphabet in addition to dimensions.
        charge(work, 256)?;
        let class = mapping::map(input.native, input.flags, context);
        fields.items.push(ColumnDescriptor {
            native: input.native,
            offset,
            parameter_type: input.parameter,
            description_word: input.word,
            flags: input.flags,
            class,
            locator_hint: input.hint,
            locator_maximum: input.maximum,
            texts,
        });
        offset = add(offset, input.native.width())?;
    }
    let token = i32_at(raw.expose(), 0)?;
    Ok(DescriptorSet {
        raw,
        shape,
        role,
        token,
        stride: header.stride,
        physical_width: offset,
        fixed_end: header.fixed_end,
        context,
        backing_policy,
        fields,
        _lease: lease,
    })
}
/// Fixed names retain an empty name as present; Super absence differs from an empty name LLCP.
fn walk_texts(
    bytes: &[u8],
    shape: FormatShape,
    index: usize,
    mut visit: impl FnMut(TextIndex) -> Result<()>,
    work: &mut OperationWork<'_>,
) -> Result<usize> {
    let (base, stride) = family(shape);
    let at = add(base, mul(index, stride)?)?;
    if shape == FormatShape::Super {
        let length = positive(i32_at(bytes, add(at, 36)?)?)?;
        if length == 0 {
            return Ok(0);
        }
        let offset = positive(i32_at(bytes, add(at, 32)?)?)?;
        let start = add(at, offset)?;
        span(bytes, start, length)?;
        return walk_nested(bytes, start..add(start, length)?, false, visit, work);
    }
    let length_at = add(
        at,
        if shape == FormatShape::Original {
            20
        } else {
            30
        },
    )?;
    let length = positive(i16_at(bytes, length_at)?)?;
    if length > 30 {
        return Err(Kind::InvalidLength.into());
    }
    let text = add(length_at, 4)?;
    span(bytes, text, length)?;
    charge(work, length)?;
    visit(TextIndex {
        code_point: None,
        raw: length_at..add(text, length)?,
        text: Some(text..add(text, length)?),
        encoding: text::Encoding::Name(i16_at(bytes, add(length_at, 2)?)?),
    })?;
    Ok(1)
}
/// Each matched name uses its own LL, avoiding Source's first-nested-record length information loss.
pub(super) fn walk_nested(
    bytes: &[u8],
    region: Range<usize>,
    supplemental: bool,
    mut visit: impl FnMut(TextIndex) -> Result<()>,
    work: &mut OperationWork<'_>,
) -> Result<usize> {
    span(bytes, region.start, region.len())?;
    charge(work, region.len())?;
    let mut at = region.start;
    let mut count = 0;
    while at < region.end {
        if region.end - at < 6 {
            return Err(Kind::InvalidLength.into());
        }
        let length = usize::try_from(u32_at(bytes, at)?).map_err(|_| Kind::Overflow)?;
        if length < 6 {
            return Err(Kind::InvalidLength.into());
        }
        let end = add(at, length)?;
        if end > region.end {
            return Err(Kind::InvalidLength.into());
        }
        let code = u16_at(bytes, add(at, 4)?)?;
        let (text, encoding) = if (!supplemental && matches!(code, 0x3840 | 0x3841))
            || (supplemental && code == 0x3902)
        {
            if length < 8 {
                return Err(Kind::InvalidLength.into());
            }
            let ccsid = i16_at(bytes, add(at, 6)?)?;
            (
                Some(add(at, 8)?..end),
                if supplemental {
                    text::Encoding::Label(ccsid)
                } else {
                    text::Encoding::Name(ccsid)
                },
            )
        } else if supplemental && matches!(code, 0x3900 | 0x3901 | 0x3904) {
            (Some(add(at, 6)?..end), text::Encoding::Server)
        } else {
            (None, text::Encoding::Opaque)
        };
        visit(TextIndex {
            code_point: Some(code),
            raw: at..end,
            text,
            encoding,
        })?;
        count = add(count, 1)?;
        at = end;
    }
    Ok(count)
}
fn family(shape: FormatShape) -> (usize, usize) {
    match shape {
        FormatShape::Original => (8, 54),
        FormatShape::Extended => (16, 64),
        FormatShape::Super => (16, 48),
    }
}
fn is_array(native: NativeScalarMetadata, flags: Option<u32>) -> bool {
    native.sql_type() & 0xfffe == 10000 || flags.is_some_and(|bits| bits & 0x4000_0000 != 0)
}
pub(super) fn add(a: usize, b: usize) -> Result<usize> {
    a.checked_add(b).ok_or_else(|| Kind::Overflow.into())
}
pub(super) fn mul(a: usize, b: usize) -> Result<usize> {
    a.checked_mul(b).ok_or_else(|| Kind::Overflow.into())
}
pub(super) fn positive(value: impl Into<i64>) -> Result<usize> {
    usize::try_from(value.into()).map_err(|_| Kind::InvalidLength.into())
}
pub(super) fn span(bytes: &[u8], start: usize, length: usize) -> Result<&[u8]> {
    bytes
        .get(start..add(start, length)?)
        .ok_or_else(|| Kind::InvalidLength.into())
}
pub(super) fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_be_bytes(
        span(bytes, at, 2)?.try_into().map_err(|_| Kind::Internal)?,
    ))
}
pub(super) fn i16_at(bytes: &[u8], at: usize) -> Result<i16> {
    Ok(u16_at(bytes, at)? as i16)
}
pub(super) fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(
        span(bytes, at, 4)?.try_into().map_err(|_| Kind::Internal)?,
    ))
}
pub(super) fn i32_at(bytes: &[u8], at: usize) -> Result<i32> {
    Ok(u32_at(bytes, at)? as i32)
}
