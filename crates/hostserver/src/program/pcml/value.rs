//! Flat native values retain compiled-owner affinity; no Java/JS coercion or recursive public value enum.
//! Ownership/absence boundaries: 20261116-native-hostserver-program/04-pcml D15 and architecture C4/C8.
//! Variable caller storage pays retained capacity at admission. Flattening moves owners, never secret text.
use super::{Binding, CompiledNode, CompiledProgram, DataType, DimensionKind, ElementKind, Trim};
use crate::{
    numeric::{Decimal, decimal_shape},
    program::{
        error::{ErrorKind, Result},
        limits::{Budget, Resource},
        values::{Padding, Value, ValueType},
    },
    secret::SecretBytes,
};
use std::fmt;
use zeroize::{Zeroize, Zeroizing};
/// Public shape classification contains no input content or schema names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Scalar,
    Struct,
    Array,
}
struct Entry {
    node: usize,
    parent: Option<usize>,
    first: Option<usize>,
    next: Option<usize>,
    kind: InputKind,
    value: Option<Value>,
}
/// A bounded flat arena; even rejection/drop never follows a caller-created recursive enum chain.
pub struct InputValue<'s> {
    anchor: CompiledNode<'s>,
    entries: Vec<Entry>,
    depth: usize,
}
/// One program's inputs, including explicit absence of fields not supplied by the caller.
pub struct InputValues<'s> {
    program: CompiledProgram<'s>,
    tree: InputValue<'s>,
}
impl<'s> InputValue<'s> {
    /// Transfer a typed scalar after charging all caller-retained variable capacity, even on later type rejection.
    pub fn scalar(node: CompiledNode<'s>, value: Value, budget: &mut Budget) -> Result<Self> {
        budget.charge(Resource::TotalBytes, value_capacity(&value))?;
        Self::scalar_admitted(node, value, budget)
    }
    /// Store an already admitted scalar without double-charging native init allocation.
    fn scalar_admitted(node: CompiledNode<'s>, value: Value, budget: &mut Budget) -> Result<Self> {
        check_scalar(&node, &value)?;
        budget.limits().check(Resource::XmlDepth, 1)?;
        budget.charge(Resource::ArrayElements, 1)?;
        let mut entries = arena::<Entry>(1, budget)?;
        entries.push(Entry {
            node: node.index(),
            parent: None,
            first: None,
            next: None,
            kind: InputKind::Scalar,
            value: Some(value),
        });
        Ok(Self {
            anchor: node,
            entries,
            depth: 1,
        })
    }
    /// Combine provided struct fields; omitted fields stay absent, with requiredness deferred to prepare.
    pub fn structure(
        node: CompiledNode<'s>,
        fields: Vec<Self>,
        budget: &mut Budget,
    ) -> Result<Self> {
        Self::group(node, fields, InputKind::Struct, false, budget)
    }
    /// Combine explicit array elements, preserving dynamic count and empty arrays without zero-index selection.
    pub fn array(node: CompiledNode<'s>, elements: Vec<Self>, budget: &mut Budget) -> Result<Self> {
        Self::group(node, elements, InputKind::Array, false, budget)
    }
    /// Merge child arenas after full shape/capacity/metadata admission; scalar owners are only moved.
    fn group(
        node: CompiledNode<'s>,
        children: Vec<Self>,
        kind: InputKind,
        program: bool,
        budget: &mut Budget,
    ) -> Result<Self> {
        let caller_capacity = children
            .capacity()
            .checked_mul(std::mem::size_of::<Self>())
            .ok_or(ErrorKind::Overflow)?;
        budget.charge(Resource::TotalBytes, caller_capacity)?;
        if kind == InputKind::Array {
            if !is_array(&node) {
                return Err(ErrorKind::InvalidValue.into());
            }
            if let Some(Binding::Literal(n)) = node.dimension(DimensionKind::Count)
                && usize::try_from(n).ok() != Some(children.len())
            {
                return Err(ErrorKind::InvalidValue.into());
            }
        }
        budget
            .limits()
            .check(Resource::ArrayElements, children.len())?;
        let depth = children
            .iter()
            .map(|c| c.depth)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ErrorKind::Overflow)?;
        budget.limits().check(Resource::XmlDepth, depth)?;
        if depth > 32 {
            return Err(ErrorKind::Limit.into());
        }
        let mut count = 1usize;
        for child in &children {
            if !node.same_owner(&child.anchor) {
                return Err(ErrorKind::InvalidValue.into());
            }
            let element = kind == InputKind::Array;
            if element {
                if child.anchor.index() != node.index() || child.entries[0].kind == InputKind::Array
                {
                    return Err(ErrorKind::InvalidValue.into());
                }
                check_payload_kind(&node, child.entries[0].kind)?;
            } else {
                if child
                    .anchor
                    .parent()
                    .is_none_or(|p| p.index() != node.index())
                {
                    return Err(ErrorKind::InvalidValue.into());
                }
                check_field_shape(&child.anchor, child.entries[0].kind)?;
            }
            count = count
                .checked_add(child.entries.len())
                .ok_or(ErrorKind::Overflow)?;
        }
        if !program && kind == InputKind::Struct && !is_struct(&node) {
            return Err(ErrorKind::InvalidValue.into());
        }
        budget.limits().check(Resource::ArrayElements, count)?;
        check_next_node(budget)?;
        // Numeric duplicate detection is O(n log n), with its temporary retained allocation charged first.
        if kind == InputKind::Struct {
            let mut ids = arena::<usize>(children.len(), budget)?;
            ids.extend(children.iter().map(|c| c.anchor.index()));
            ids.sort_unstable();
            if ids.windows(2).any(|p| p[0] == p[1]) {
                return Err(ErrorKind::InvalidValue.into());
            }
        }
        // Children already paid one ArrayElements unit per value node. Rebasing moves them;
        // only this new container adds one unit. New arena/temporary allocations still pay TotalBytes in full.
        budget.charge(Resource::ArrayElements, 1)?;
        let mut entries = arena::<Entry>(count, budget)?;
        entries.push(Entry {
            node: node.index(),
            parent: None,
            first: None,
            next: None,
            kind,
            value: None,
        });
        let mut previous: Option<usize> = None;
        for child in children {
            let offset = entries.len();
            if let Some(p) = previous {
                entries[p].next = Some(offset);
            } else {
                entries[0].first = Some(offset);
            }
            previous = Some(offset);
            for (i, mut entry) in child.entries.into_iter().enumerate() {
                entry.parent = Some(if i == 0 {
                    0
                } else {
                    entry.parent.expect("child parent") + offset
                });
                entry.first = entry.first.map(|n| n + offset);
                entry.next = entry.next.map(|n| n + offset);
                entries.push(entry);
            }
        }
        Ok(Self {
            anchor: node,
            entries,
            depth,
        })
    }
    /// Borrow the root explicitly; scalar values and names are never part of implicit formatting.
    pub fn root(&self) -> InputNode<'_, 's> {
        InputNode {
            tree: self,
            index: 0,
        }
    }
    /// Inspect the complete retained tree size without exposing data.
    pub fn node_count(&self) -> usize {
        self.entries.len()
    }
}
impl<'s> InputValues<'s> {
    /// Bind a set of provided direct parameters to exactly one program/schema without injecting missing values.
    pub fn new(
        program: CompiledProgram<'s>,
        roots: Vec<InputValue<'s>>,
        budget: &mut Budget,
    ) -> Result<Self> {
        let tree = InputValue::group(program.node(), roots, InputKind::Struct, true, budget)?;
        Ok(Self { program, tree })
    }
    /// Re-admit retained input storage under this operation's policy; a caller's construction budget is not authority.
    pub(super) fn readmit(&self, budget: &mut Budget) -> Result<()> {
        budget.limits().check(Resource::XmlDepth, self.tree.depth)?;
        budget
            .limits()
            .check(Resource::ArrayElements, self.tree.entries.len())?;
        let mut bytes = self
            .tree
            .entries
            .capacity()
            .checked_mul(std::mem::size_of::<Entry>())
            .ok_or(ErrorKind::Overflow)?;
        for entry in &self.tree.entries {
            if let Some(value) = &entry.value {
                bytes = bytes
                    .checked_add(value_capacity(value))
                    .ok_or(ErrorKind::Overflow)?;
            }
        }
        // Admission may follow a different Budget than construction (child04 T4/D29).
        budget.charge(Resource::TotalBytes, bytes)
    }
    /// Borrow the affinity handle explicitly; equality requires the same graph and program identity.
    pub fn program(&self) -> &CompiledProgram<'s> {
        &self.program
    }
    /// Iterate only provided parameters; absence is not converted to a default or a zero scalar.
    pub fn roots(&self) -> InputNodes<'_, 's> {
        self.tree.root().children()
    }
    /// Borrow one provided parameter by exact compiled node identity, rejecting foreign owners/programs.
    pub fn get(&self, node: &CompiledNode<'_>) -> Result<Option<InputNode<'_, 's>>> {
        if !self.tree.anchor.same_owner(node)
            || node
                .parent()
                .is_none_or(|p| p.index() != self.tree.anchor.index())
        {
            return Err(ErrorKind::InvalidValue.into());
        }
        Ok(self.roots().find(|n| n.source().index() == node.index()))
    }
    /// Inspect total flat node count, including the synthetic numeric program root.
    pub fn node_count(&self) -> usize {
        self.tree.node_count()
    }
}
/// Borrowed value identity and source metadata, with no content-bearing implicit formatting.
pub struct InputNode<'v, 's> {
    tree: &'v InputValue<'s>,
    index: usize,
}
impl<'v, 's> InputNode<'v, 's> {
    /// Inspect local arena identity; this is not a globally reusable value handle.
    pub const fn index(&self) -> usize {
        self.index
    }
    /// Borrow source identity from the same compiled owner.
    pub fn source(&self) -> CompiledNode<'s> {
        self.tree
            .anchor
            .owner_node(self.entry().node)
            .expect("validated node")
    }
    /// Inspect scalar/struct/array shape without reading its contents.
    pub fn kind(&self) -> InputKind {
        self.entry().kind
    }
    /// Borrow a scalar only on explicit request.
    pub fn value(&self) -> Option<&'v Value> {
        self.entry().value.as_ref()
    }
    /// Borrow the local parent with no recursive owner structure.
    pub fn parent(&self) -> Option<Self> {
        Some(Self {
            tree: self.tree,
            index: self.entry().parent?,
        })
    }
    /// Iterate direct fields/elements only.
    pub fn children(&self) -> InputNodes<'v, 's> {
        InputNodes {
            tree: self.tree,
            next: self.entry().first,
        }
    }
    /// Inspect numeric storage tied to the value owner.
    fn entry(&self) -> &'v Entry {
        &self.tree.entries[self.index]
    }
}
/// A flat linked iterator owns no data and cannot walk into descendants as siblings.
pub struct InputNodes<'v, 's> {
    tree: &'v InputValue<'s>,
    next: Option<usize>,
}
impl<'v, 's> Iterator for InputNodes<'v, 's> {
    type Item = InputNode<'v, 's>;
    fn next(&mut self) -> Option<Self::Item> {
        let index = self.next?;
        self.next = self.tree.entries[index].next;
        Some(InputNode {
            tree: self.tree,
            index,
        })
    }
}
/// Check a future logical node before any temporary/payload allocation; charge it when its arena is admitted.
fn check_next_node(budget: &Budget) -> Result<()> {
    budget.limits().check(
        Resource::ArrayElements,
        budget
            .used(Resource::ArrayElements)
            .checked_add(1)
            .ok_or(ErrorKind::Overflow)?,
    )
}
/// Native allocation helpers admit retained metadata before reserve; failed allocation retains its conservative charge.
fn arena<T>(count: usize, budget: &mut Budget) -> Result<Vec<T>> {
    budget.charge(
        Resource::TotalBytes,
        count
            .checked_mul(std::mem::size_of::<T>())
            .ok_or(ErrorKind::Overflow)?,
    )?;
    let mut out = Vec::new();
    out.try_reserve_exact(count)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    Ok(out)
}
/// Caller variable buffers can contain spare capacity much larger than their logical value.
fn value_capacity(value: &Value) -> usize {
    match value {
        Value::Raw(b) => b.capacity(),
        Value::Text(s) => s.capacity(),
        Value::Decimal(d) => d.storage_capacity(),
        _ => 0,
    }
}
/// Preserve count literal zero as scalar and unresolved references as potentially empty arrays.
fn is_array(node: &CompiledNode<'_>) -> bool {
    matches!(
        node.dimension(DimensionKind::Count),
        Some(Binding::Node(_) | Binding::Literal(1..=u32::MAX))
    )
}
/// Expanded inline and referenced structs share one shape predicate.
fn is_struct(node: &CompiledNode<'_>) -> bool {
    node.source().kind() == ElementKind::Struct
        || node.source().data_type() == Some(DataType::Struct)
}
/// A field carries its own array container, while an array element carries only its scalar/struct payload.
fn check_field_shape(node: &CompiledNode<'_>, kind: InputKind) -> Result<()> {
    if is_array(node) {
        if kind != InputKind::Array {
            return Err(ErrorKind::InvalidValue.into());
        }
        Ok(())
    } else {
        check_payload_kind(node, kind)
    }
}
/// Compare structure shape without interpreting direction, VRM or dynamic dimensions prematurely.
fn check_payload_kind(node: &CompiledNode<'_>, kind: InputKind) -> Result<()> {
    if (is_struct(node) && kind == InputKind::Struct)
        || (!is_struct(node) && kind == InputKind::Scalar)
    {
        Ok(())
    } else {
        Err(ErrorKind::InvalidValue.into())
    }
}
/// Admit exact native scalar types; decimal wire precision is checked once resolved scalar dimensions are supplied.
fn check_scalar(node: &CompiledNode<'_>, value: &Value) -> Result<()> {
    let valid = match (node.source().data_type(), value) {
        (Some(DataType::Char), Value::Text(_)) => true,
        (Some(DataType::Byte), Value::Raw(bytes)) => match node.dimension(DimensionKind::Length) {
            Some(Binding::Literal(n)) => usize::try_from(n).ok() == Some(bytes.len()),
            _ => true,
        },
        (Some(DataType::Int), Value::I16(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(2))
                && node.unsigned_integer() == Some(false)
        }
        (Some(DataType::Int), Value::I32(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(4))
                && node.unsigned_integer() == Some(false)
        }
        (Some(DataType::Int), Value::I64(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(8))
                && node.unsigned_integer() == Some(false)
        }
        (Some(DataType::Int), Value::U16(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(2))
                && node.unsigned_integer() == Some(true)
        }
        (Some(DataType::Int), Value::U32(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(4))
                && node.unsigned_integer() == Some(true)
        }
        (Some(DataType::Int), Value::U64(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(8))
                && node.unsigned_integer() == Some(true)
        }
        (Some(DataType::Float), Value::F32Bits(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(4))
        }
        (Some(DataType::Float), Value::F64Bits(_)) => {
            node.dimension(DimensionKind::Length) == Some(Binding::Literal(8))
        }
        (Some(DataType::Packed | DataType::Zoned), Value::Decimal(d)) => {
            let digits = match node.dimension(DimensionKind::Length) {
                Some(Binding::Literal(n)) => n as u8,
                _ => return Err(ErrorKind::InvalidValue.into()),
            };
            let scale = node.effective_precision().unwrap_or(0) as u8;
            decimal_shape(d, digits, scale)?;
            true
        }
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(ErrorKind::InvalidValue.into())
    }
}
/// A resolved scalar descriptor, not a layout evaluator. Packed/zoned length is digits; other lengths are wire bytes.
pub struct ScalarCodec<'s> {
    node: CompiledNode<'s>,
    kind: ValueType,
    trim: Option<Trim>,
}
impl<'s> ScalarCodec<'s> {
    /// Connect compiled type to the existing exact codec; caller supplies resolved length and effective CCSID.
    /// Resolve a scalar descriptor: length is decimal digits for packed/zoned, wire bytes for other scalar types.
    /// The supplied CCSID is already effective/job-resolved; no dimension evaluation or host lookup occurs here.
    pub fn new(node: CompiledNode<'s>, length: usize, ccsid: u32) -> Result<Self> {
        if length == 0 {
            return Err(ErrorKind::Unsupported.into());
        }
        if let Some(Binding::Literal(n)) = node.dimension(DimensionKind::Length)
            && usize::try_from(n).ok() != Some(length)
        {
            return Err(ErrorKind::InvalidWidth.into());
        }
        let kind = match node.source().data_type() {
            Some(DataType::Char) => ValueType::Text {
                ccsid,
                width: length,
                padding: Padding::Space,
            },
            Some(DataType::Byte) => ValueType::RawBytes { width: length },
            Some(DataType::Int) => match (length, node.unsigned_integer()) {
                (2, Some(false)) => ValueType::I16,
                (4, Some(false)) => ValueType::I32,
                (8, Some(false)) => ValueType::I64,
                (2, Some(true)) => ValueType::U16,
                (4, Some(true)) => ValueType::U32,
                (8, Some(true)) => ValueType::U64,
                _ => return Err(ErrorKind::InvalidWidth.into()),
            },
            Some(DataType::Float) => match length {
                4 => ValueType::F32Bits,
                8 => ValueType::F64Bits,
                _ => return Err(ErrorKind::InvalidWidth.into()),
            },
            Some(DataType::Packed | DataType::Zoned) => {
                if !(1..=31).contains(&length) {
                    return Err(ErrorKind::InvalidDecimal.into());
                }
                let scale = u8::try_from(node.effective_precision().unwrap_or(0))
                    .map_err(|_| ErrorKind::InvalidDecimal)?;
                let digits = length as u8;
                if node.source().data_type() == Some(DataType::Packed) {
                    ValueType::Packed { digits, scale }
                } else {
                    ValueType::Zoned { digits, scale }
                }
            }
            _ => return Err(ErrorKind::InvalidValue.into()),
        };
        kind.width()?;
        if matches!(
            node.source().data_type(),
            Some(DataType::Char | DataType::Byte)
        ) && length == 0
        {
            return Err(ErrorKind::Unsupported.into());
        }
        if let Some(Binding::Literal(declared)) = node.dimension(DimensionKind::Length)
            && usize::try_from(declared).ok() != Some(length)
        {
            return Err(ErrorKind::InvalidWidth.into());
        }
        if node.source().data_type() == Some(DataType::Char)
            && let Some(Binding::Literal(declared)) = node.dimension(DimensionKind::Ccsid)
            && declared != 0
            && declared != ccsid
        {
            return Err(ErrorKind::InvalidValue.into());
        }
        let trim = node.source().trim();
        Ok(Self { node, kind, trim })
    }
    /// Inspect only type/dimension metadata, never a scalar or schema name.
    pub const fn value_type(&self) -> ValueType {
        self.kind
    }
    /// Encode a typed caller value with strict text and exact decimal semantics from the existing owner.
    pub fn encode(&self, value: &Value, budget: &mut Budget) -> Result<SecretBytes> {
        self.kind.encode_owned(value, budget)
    }
    /// Decode exact scalar bytes; explicit trim alone may alter decoded char text.
    pub fn decode(&self, bytes: &[u8], budget: &mut Budget) -> Result<Value> {
        let mut value = self.kind.decode(bytes, budget)?;
        if let Value::Text(text) = &mut value {
            *text = trim_text(std::mem::take(text), self.trim);
        }
        Ok(value)
    }
    /// Interpret an explicit init without copying schema text; absent init remains absent.
    pub(super) fn init(&self, budget: &mut Budget) -> Result<Option<Value>> {
        let Some(text) = self.node.source().expose_attribute("init") else {
            return Ok(None);
        };
        // Bound repeated borrowed lexeme scans independently of storage (child04 D28).
        budget.charge(Resource::PcmlInitBytes, text.len())?;
        let value = match self.kind {
            ValueType::Text { .. } => {
                let mut out = budget.bytes(text.len())?;
                out.copy_from_slice(text.as_bytes());
                Value::Text(Zeroizing::new(
                    String::from_utf8(std::mem::take(&mut *out)).expect("schema UTF8"),
                ))
            }
            ValueType::RawBytes { width } => Value::Raw(byte_init(text, width, budget)?),
            ValueType::I16 => {
                Value::I16(i16::try_from(integer_init(text)?).map_err(|_| ErrorKind::InvalidValue)?)
            }
            ValueType::I32 => {
                Value::I32(i32::try_from(integer_init(text)?).map_err(|_| ErrorKind::InvalidValue)?)
            }
            ValueType::I64 => {
                Value::I64(i64::try_from(integer_init(text)?).map_err(|_| ErrorKind::InvalidValue)?)
            }
            ValueType::U16 => {
                Value::U16(u16::try_from(integer_init(text)?).map_err(|_| ErrorKind::InvalidValue)?)
            }
            ValueType::U32 => {
                Value::U32(u32::try_from(integer_init(text)?).map_err(|_| ErrorKind::InvalidValue)?)
            }
            ValueType::U64 => {
                Value::U64(u64::try_from(integer_init(text)?).map_err(|_| ErrorKind::InvalidValue)?)
            }
            ValueType::F32Bits => {
                Value::F32Bits(super::float_init::f32_bits(text).ok_or(ErrorKind::InvalidValue)?)
            }
            ValueType::F64Bits => {
                Value::F64Bits(super::float_init::f64_bits(text).ok_or(ErrorKind::InvalidValue)?)
            }
            ValueType::Packed { digits, scale } | ValueType::Zoned { digits, scale } => {
                Value::Decimal(decimal_init(text, digits, scale, budget)?)
            }
        };
        self.kind.encoded_len(&value, budget.limits())?;
        Ok(Some(value))
    }
}
impl<'s> InputValue<'s> {
    /// Materialize only an explicit init and admit its scalar arena once; this does not fill omitted caller inputs.
    pub fn from_init(codec: &ScalarCodec<'s>, budget: &mut Budget) -> Result<Option<Self>> {
        if codec.node.source().expose_attribute("init").is_none() {
            return Ok(None);
        }
        budget.limits().check(Resource::XmlDepth, 1)?;
        check_next_node(budget)?;
        let Some(value) = codec.init(budget)? else {
            return Ok(None);
        };
        let node = codec
            .node
            .owner_node(codec.node.index())
            .expect("codec node");
        Self::scalar_admitted(node, value, budget).map(Some)
    }
}
/// Reuse the measured Java BMP decimal alphabet instead of copying a second table into value conversion.
fn digit(c: char) -> Option<u8> {
    let mut bytes = Zeroizing::new([0; 4]);
    let text = c.encode_utf8(&mut *bytes);
    super::parse::integer_token(text)
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| *n < 10)
}
/// Integer init has no whitespace, radix prefixes, truncation or signed/unsigned reinterpretation.
fn integer_init(text: &str) -> Result<i128> {
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() {
        return Err(ErrorKind::InvalidValue.into());
    }
    let mut n = 0i128;
    for c in digits.chars() {
        n = n
            .checked_mul(10)
            .and_then(|n| n.checked_sub(i128::from(digit(c)?)))
            .ok_or(ErrorKind::InvalidValue)?;
    }
    if negative {
        Ok(n)
    } else {
        n.checked_neg().ok_or(ErrorKind::InvalidValue.into())
    }
}
/// Decimal init accepts the measured BMP/exponent syntax, unlike the caller Decimal::parse grammar.
/// It emits numeric digits into the existing Decimal owner and never rounds or changes caller scale semantics.
fn decimal_init(text: &str, precision: u8, scale: u8, budget: &mut Budget) -> Result<Decimal> {
    let (negative, text) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let mut exponent_at = None;
    for (i, c) in text.char_indices() {
        if matches!(c, 'e' | 'E') {
            if exponent_at.is_some() {
                return Err(ErrorKind::InvalidDecimal.into());
            }
            exponent_at = Some(i);
        }
    }
    let (mantissa, exponent) = if let Some(i) = exponent_at {
        (
            &text[..i],
            integer_init(&text[i + 1..]).map_err(|_| ErrorKind::InvalidDecimal)?,
        )
    } else {
        (text, 0)
    };
    let mut count = 0usize;
    let mut fractional = 0usize;
    let mut dot = false;
    let mut leading = 0usize;
    let mut trailing = 0usize;
    let mut nonzero = false;
    for c in mantissa.chars() {
        if c == '.' && !dot {
            dot = true;
            continue;
        }
        let d = digit(c).ok_or(ErrorKind::InvalidDecimal)?;
        count += 1;
        if dot {
            fractional += 1;
        }
        if d == 0 {
            if !nonzero {
                leading += 1;
            }
            trailing += 1;
        } else {
            nonzero = true;
            trailing = 0;
        }
    }
    if count == 0 {
        return Err(ErrorKind::InvalidDecimal.into());
    }
    // Result scale is bounded, not the exponent alone (20261116-native-hostserver-program/04-pcml D19).
    let source_scale = i128::try_from(fractional)
        .map_err(|_| ErrorKind::Overflow)?
        .checked_sub(exponent)
        .and_then(|n| i32::try_from(n).ok())
        .ok_or(ErrorKind::InvalidDecimal)?;
    let shift = i64::from(scale) - i64::from(source_scale);
    let remove = if shift < 0 {
        usize::try_from(-shift).map_err(|_| ErrorKind::PrecisionOverflow)?
    } else {
        0
    };
    if nonzero && remove > trailing {
        return Err(ErrorKind::PrecisionOverflow.into());
    }
    if count == 0 {
        return Err(ErrorKind::InvalidDecimal.into());
    }
    let significant = if nonzero { count - leading - remove } else { 0 };
    let zeros = if nonzero && shift > 0 {
        usize::try_from(shift).map_err(|_| ErrorKind::PrecisionOverflow)?
    } else {
        0
    };
    let coefficient = significant.checked_add(zeros).ok_or(ErrorKind::Overflow)?;
    if coefficient > usize::from(precision) {
        return Err(ErrorKind::PrecisionOverflow.into());
    }
    let length = coefficient.max(usize::from(scale)).max(1);
    let mut out = budget.bytes(length)?;
    if nonzero {
        let prefix = length - coefficient;
        for (at, c) in mantissa.chars().filter(|c| *c != '.').enumerate() {
            let d = digit(c).expect("validated decimal");
            if at >= leading && at < count - remove {
                out[prefix + at - leading] = d;
            }
        }
    }
    Ok(Decimal::new(negative, std::mem::take(&mut *out), scale)?)
}
/// Java Byte.decode supports BMP decimal digits; the byte fallback is deliberately exact, never prefix truncation.
fn byte_token(text: &str) -> Result<u8> {
    let (negative, body) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let (radix, digits) = if body.starts_with("0x") || body.starts_with("0X") {
        (16, &body[2..])
    } else if let Some(body) = body.strip_prefix('#') {
        (16, body)
    } else if body.starts_with('0') && body.len() > 1 {
        (8, &body[1..])
    } else {
        (10, body)
    };
    let decoded = if digits.is_empty() {
        None
    } else {
        digits.chars().try_fold(0i32, |n, c| {
            let d = radix_digit(c)?;
            if d >= radix {
                return None;
            }
            n.checked_mul(i32::from(radix))?.checked_add(i32::from(d))
        })
    };
    if let Some(n) = decoded {
        let signed = if negative { -n } else { n };
        if let Ok(byte) = i8::try_from(signed) {
            return Ok(byte as u8);
        }
    }
    let fallback = if text.starts_with("0x") || text.starts_with("0X") {
        &text[2..]
    } else if (text.starts_with("x'") || text.starts_with("X'")) && text.ends_with('\'') {
        &text[2..text.len() - 1]
    } else {
        text
    };
    if fallback.is_empty() || fallback.len() > 2 || !fallback.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(ErrorKind::InvalidValue.into());
    }
    let mut out = 0u8;
    for b in fallback.bytes() {
        out = out * 16
            + if b.is_ascii_digit() {
                b - b'0'
            } else {
                b.to_ascii_uppercase() - b'A' + 10
            };
    }
    Ok(out)
}
/// Numeric radix acceptance shares BMP Nd and Java's ASCII/fullwidth A-F subset without best-fit conversion.
fn radix_digit(c: char) -> Option<u8> {
    digit(c).or_else(|| match c {
        'a'..='f' => Some(c as u8 - b'a' + 10),
        'A'..='F' => Some(c as u8 - b'A' + 10),
        'ａ'..='ｆ' => Some((c as u32 - 'ａ' as u32) as u8 + 10),
        'Ａ'..='Ｆ' => Some((c as u32 - 'Ａ' as u32) as u8 + 10),
        _ => None,
    })
}
/// Count/validate every token before allocating the fixed-width image; no extra token is silently discarded.
fn byte_init(text: &str, width: usize, budget: &mut Budget) -> Result<SecretBytes> {
    let tokens = || text.split([' ', ',']).filter(|s| !s.is_empty());
    let mut count = 0usize;
    for token in tokens() {
        byte_token(token)?;
        count += 1;
        if count > width {
            return Err(ErrorKind::InvalidValue.into());
        }
    }
    let mut out = budget.bytes(width)?;
    let mut at = 0;
    let mut last = 0;
    for token in tokens() {
        last = byte_token(token).expect("validated byte");
        out[at] = last;
        at += 1;
    }
    out[at..].fill(last);
    Ok(SecretBytes::new(std::mem::take(&mut *out)))
}

/// Explicit trim follows Source's UTF16-unit left-loop boundary, not Rust trim_start or Unicode whitespace.
/// Reuse and erase the decoded allocation (20261116-native-hostserver-program/04-pcml D17).
fn trim_text(mut text: Zeroizing<String>, trim: Option<Trim>) -> Zeroizing<String> {
    if matches!(trim, None | Some(Trim::None)) {
        return text;
    }
    let right = matches!(trim, Some(Trim::Right | Trim::Both));
    let left = matches!(trim, Some(Trim::Left | Trim::Both));
    let bytes = text.as_bytes();
    let mut end = bytes.len();
    if right {
        while end > 0 && matches!(bytes[end - 1], 0 | b' ') {
            end -= 1;
        }
    }
    let mut start = 0usize;
    let mut remaining = text[..end].encode_utf16().count();
    if left {
        while start < remaining && start < end && matches!(bytes[start], 0 | b' ') {
            start += 1;
            remaining -= 1;
        }
    }
    let bytes = Zeroizing::new(std::mem::take(&mut *text).into_bytes());
    let (mut bytes, length) = compact_text_bytes(bytes, start, end);
    bytes.truncate(length);
    Zeroizing::new(
        String::from_utf8(std::mem::take(&mut *bytes)).expect("UTF8 boundary-preserving trim"),
    )
}
/// Keep the original initialized extent available until the moved text's obsolete tail has been erased.
fn compact_text_bytes(
    mut bytes: Zeroizing<Vec<u8>>,
    start: usize,
    end: usize,
) -> (Zeroizing<Vec<u8>>, usize) {
    bytes.copy_within(start..end, 0);
    let length = end - start;
    bytes[length..].zeroize();
    (bytes, length)
}
macro_rules! redacted {($($ty:ty),+)=>{$(impl fmt::Debug for $ty{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("PcmlInput { redacted }")}}impl fmt::Display for $ty{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("PcmlInput { redacted }")}})+};}
redacted!(
    InputValue<'_>,
    InputValues<'_>,
    InputNode<'_, '_>,
    InputNodes<'_, '_>,
    ScalarCodec<'_>
);

#[cfg(test)]
mod trim_ownership_tests {
    use super::*;
    /// Inspect the initialized buffer before truncation through the same safe kernel used by decode.
    #[test]
    fn trim_kernel_erases_removed_bytes_while_the_buffer_is_owned() {
        let bytes = Zeroizing::new(b"  A  ".to_vec());
        let pointer = bytes.as_ptr();
        let capacity = bytes.capacity();
        let (bytes, length) = compact_text_bytes(bytes, 2, 3);
        assert_eq!(bytes.as_ptr(), pointer);
        assert_eq!(bytes.capacity(), capacity);
        assert_eq!(length, 1);
        assert_eq!(bytes.as_slice(), b"A\0\0\0\0");
        let text = Zeroizing::new(String::from("  A  "));
        let pointer = text.as_ptr();
        let trimmed = trim_text(text, Some(Trim::Both));
        assert_eq!(trimmed.as_ptr(), pointer);
        assert_eq!(trimmed.as_str(), "A");
    }
}

/// A decoded shape has no implicit content-bearing representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    Scalar,
    Struct,
    Array,
}
struct OutputEntry {
    node: usize,
    parent: Option<usize>,
    first: Option<usize>,
    last: Option<usize>,
    next: Option<usize>,
    indices: std::ops::Range<usize>,
    kind: OutputKind,
    value: Option<Value>,
}
/// Atomic decoded values own a flat arena and erased index contexts, independent of the separately retained raw reply.
pub struct OutputValues<'s> {
    program: CompiledProgram<'s>,
    entries: Vec<OutputEntry>,
    indices: Zeroizing<Vec<usize>>,
}
impl<'s> OutputValues<'s> {
    /// Borrow the exact schema/program affinity handle.
    pub fn program(&self) -> &CompiledProgram<'s> {
        &self.program
    }
    /// Iterate only parsed direct outputs in declaration order; omitted parseorder fields stay absent.
    pub fn roots(&self) -> OutputNodes<'_, 's> {
        OutputNodes {
            owner: self,
            next: self.entries[0].first,
        }
    }
    /// Inspect total flat nodes including the synthetic program root.
    pub fn node_count(&self) -> usize {
        self.entries.len()
    }
    /// Borrow a unique schema identity/context result; missing/unparsed fields do not acquire defaults.
    pub fn get(
        &self,
        node: &CompiledNode<'_>,
        indices: &[usize],
    ) -> Result<Option<OutputNode<'_, 's>>> {
        if !self.program.node().same_owner(node) {
            return Err(ErrorKind::InvalidValue.into());
        }
        let mut parent = Some(node.owner_node(node.index()).expect("node"));
        let mut same_program = false;
        while let Some(n) = parent {
            if n.index() == self.program.node().index() {
                same_program = true;
                break;
            }
            parent = n.parent();
        }
        if !same_program {
            return Err(ErrorKind::InvalidValue.into());
        }
        Ok(self
            .entries
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, e)| e.node == node.index() && self.indices[e.indices.clone()] == *indices)
            .map(|(index, _)| OutputNode { owner: self, index }))
    }
}
/// Borrow one final value without exposing a partial staging tree during decode.
pub struct OutputNode<'v, 's> {
    owner: &'v OutputValues<'s>,
    index: usize,
}
impl<'v, 's> OutputNode<'v, 's> {
    /// Inspect local value arena identity.
    pub const fn index(&self) -> usize {
        self.index
    }
    /// Borrow the original expanded schema identity.
    pub fn source(&self) -> CompiledNode<'s> {
        self.owner
            .program
            .node()
            .owner_node(self.entry().node)
            .expect("output node")
    }
    /// Inspect shape without formatting names or data.
    pub fn kind(&self) -> OutputKind {
        self.entry().kind
    }
    /// Borrow an actual decoded scalar only on explicit request.
    pub fn value(&self) -> Option<&'v Value> {
        self.entry().value.as_ref()
    }
    /// Borrow the exact positional context; array containers omit their own element index.
    pub fn indices(&self) -> &'v [usize] {
        &self.owner.indices[self.entry().indices.clone()]
    }
    /// Borrow the local result parent.
    pub fn parent(&self) -> Option<Self> {
        Some(Self {
            owner: self.owner,
            index: self.entry().parent?,
        })
    }
    /// Iterate direct result children only.
    pub fn children(&self) -> OutputNodes<'v, 's> {
        OutputNodes {
            owner: self.owner,
            next: self.entry().first,
        }
    }
    /// Read numeric metadata under the final owner's lifetime.
    fn entry(&self) -> &'v OutputEntry {
        &self.owner.entries[self.index]
    }
}
/// Linked iteration never copies a scalar or exposes index contexts implicitly.
pub struct OutputNodes<'v, 's> {
    owner: &'v OutputValues<'s>,
    next: Option<usize>,
}
impl<'v, 's> Iterator for OutputNodes<'v, 's> {
    type Item = OutputNode<'v, 's>;
    fn next(&mut self) -> Option<Self::Item> {
        let index = self.next?;
        self.next = self.owner.entries[index].next;
        Some(OutputNode {
            owner: self.owner,
            index,
        })
    }
}
/// The layout owner knows exact final arena dimensions before any retained Value is moved into it.
pub(super) struct OutputBuilder<'s> {
    values: OutputValues<'s>,
}
impl<'s> OutputBuilder<'s> {
    /// Reserve final metadata once; input/reply work budgets remain cumulative and are never reset here.
    pub(super) fn new(
        program: CompiledProgram<'s>,
        nodes: usize,
        index_count: usize,
        budget: &mut Budget,
    ) -> Result<Self> {
        budget.limits().check(Resource::XmlDepth, 1)?;
        budget.charge(Resource::ArrayElements, nodes)?;
        let entries = arena::<OutputEntry>(nodes, budget)?;
        let indices = Zeroizing::new(arena::<usize>(index_count, budget)?);
        let mut builder = Self {
            values: OutputValues {
                program,
                entries,
                indices,
            },
        };
        builder.push(
            builder.values.program.node().index(),
            None,
            OutputKind::Struct,
            &[],
            None,
        );
        Ok(builder)
    }
    /// Move one validated scalar/shape into already reserved storage; parent links remain numeric.
    pub(super) fn push(
        &mut self,
        node: usize,
        parent: Option<usize>,
        kind: OutputKind,
        indices: &[usize],
        value: Option<Value>,
    ) -> usize {
        let start = self.values.indices.len();
        self.values.indices.extend_from_slice(indices);
        let range = start..self.values.indices.len();
        let index = self.values.entries.len();
        if let Some(p) = parent {
            if let Some(last) = self.values.entries[p].last {
                self.values.entries[last].next = Some(index);
            } else {
                self.values.entries[p].first = Some(index);
            }
            self.values.entries[p].last = Some(index);
        }
        self.values.entries.push(OutputEntry {
            node,
            parent,
            first: None,
            last: None,
            next: None,
            indices: range,
            kind,
            value,
        });
        index
    }
    /// Publish only after all retained scalars have decoded successfully.
    pub(super) fn finish(self) -> OutputValues<'s> {
        self.values
    }
}
redacted!(OutputValues<'_>, OutputNode<'_, '_>, OutputNodes<'_, '_>);
