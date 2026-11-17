//! Typed CL construction owns its text from entry and keeps syntax out of caller values.
//! Native grammar/ownership: 20261116-native-hostserver-program/03-command-consumers D14.
//! Metadata admission is conservative: XML preservation never implies local validation support.
use super::{
    definition::{
        AttributeRole, CommandDefinition, CommandLibraryKind, DefinitionNode, ElementKind,
        ValueType,
    },
    error::{ErrorKind, Result},
    limits::{Budget, ProgramLimits, Resource},
    names::validate_object_name,
    values::text_error,
};
use crate::numeric::{Decimal, decimal_shape};
use std::fmt;
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

const MAX_VALUE_DEPTH: usize = 32;
enum Kind {
    Text(Zeroizing<String>),
    Name(Zeroizing<String>),
    Special(Zeroizing<String>),
    Integer(Zeroizing<i64>),
    Decimal(Decimal),
    Qualified(Vec<ClValue>),
    List(Vec<ClValue>),
    Elements(Vec<ClValue>),
}
/// Private recursive kinds can only be created with an already bounded ownership/drop depth.
pub struct ClValue {
    kind: Kind,
    depth: usize,
    nodes: usize,
}
impl ClValue {
    /// Take ownership before text admission; text can never inject unquoted CL syntax.
    pub fn text(text: String, budget: &mut Budget) -> Result<Self> {
        Self::string(text, budget, 0)
    }
    /// Take an unquoted CL NAME parameter value without case folding or syntax escapes.
    pub fn name(name: String, budget: &mut Budget) -> Result<Self> {
        Self::string(name, budget, 1)
    }
    /// Take a safe ASCII token; membership in the definition is checked separately by build.
    pub fn special(token: String, budget: &mut Budget) -> Result<Self> {
        Self::string(token, budget, 2)
    }
    /// Keep numeric bits erased on drop and format them only inside the count/emit walker.
    pub fn integer(value: i64, budget: &mut Budget) -> Result<Self> {
        let value = Zeroizing::new(value);
        budget.charge(Resource::ArrayElements, 1)?;
        Ok(Self {
            kind: Kind::Integer(value),
            depth: 1,
            nodes: 1,
        })
    }
    /// Consume existing exact digits; decimal syntax never passes through floating point.
    pub fn decimal(value: Decimal, budget: &mut Budget) -> Result<Self> {
        budget.charge(Resource::TotalBytes, value.storage_capacity())?;
        budget.charge(Resource::ArrayElements, 1)?;
        Ok(Self {
            kind: Kind::Decimal(value),
            depth: 1,
            nodes: 1,
        })
    }
    /// Keep qualified components distinct from a slash embedded in raw caller syntax.
    pub fn qualified(values: Vec<Self>, budget: &mut Budget) -> Result<Self> {
        Self::group(values, budget, 0)
    }
    /// A repeated value list is distinct from a single element tuple.
    pub fn list(values: Vec<Self>, budget: &mut Budget) -> Result<Self> {
        Self::group(values, budget, 1)
    }
    /// A tuple follows Elem metadata rather than repeating its parent's type.
    pub fn elements(values: Vec<Self>, budget: &mut Budget) -> Result<Self> {
        Self::group(values, budget, 2)
    }
    /// Inspect only validated structural depth, never the held value.
    pub const fn depth(&self) -> usize {
        self.depth
    }
    /// Admit transferred string storage before publishing the erasing owner.
    fn string(text: String, budget: &mut Budget, category: u8) -> Result<Self> {
        let text = Zeroizing::new(text);
        budget.limits().check(Resource::ArgumentBytes, text.len())?;
        budget
            .limits()
            .check(Resource::CommandUnits, text.encode_utf16().count())?;
        match category {
            0 if text.contains('\0') => return Err(ErrorKind::InvalidValue.into()),
            1 => validate_name_value(&text)?,
            2 if !special_token(&text) => return Err(ErrorKind::InvalidValue.into()),
            _ => {}
        }
        budget.charge(Resource::TotalBytes, text.capacity())?;
        budget.charge(Resource::ArrayElements, 1)?;
        let kind = match category {
            0 => Kind::Text(text),
            1 => Kind::Name(text),
            _ => Kind::Special(text),
        };
        Ok(Self {
            kind,
            depth: 1,
            nodes: 1,
        })
    }
    /// Check children before adding a level; a rejected wrapper only drops individually bounded children.
    fn group(values: Vec<Self>, budget: &mut Budget, category: u8) -> Result<Self> {
        if values.is_empty() {
            return Err(ErrorKind::InvalidValue.into());
        }
        budget
            .limits()
            .check(Resource::ArrayElements, values.len())?;
        let depth = values
            .iter()
            .map(|v| v.depth)
            .max()
            .unwrap()
            .checked_add(1)
            .ok_or(ErrorKind::Overflow)?;
        if depth > MAX_VALUE_DEPTH {
            return Err(ErrorKind::Limit.into());
        }
        let nodes = values.iter().try_fold(1usize, |n, v| {
            n.checked_add(v.nodes).ok_or(ErrorKind::Overflow)
        })?;
        budget.limits().check(Resource::ArrayElements, nodes)?;
        let bytes = values
            .capacity()
            .checked_mul(std::mem::size_of::<Self>())
            .ok_or(ErrorKind::Overflow)?;
        budget.charge(Resource::TotalBytes, bytes)?;
        budget.charge(Resource::ArrayElements, 1)?;
        let kind = match category {
            0 => Kind::Qualified(values),
            1 => Kind::List(values),
            _ => Kind::Elements(values),
        };
        Ok(Self { kind, depth, nodes })
    }
}
/// One caller-supplied keyword/value binding; syntax and keyword order belong to the definition.
pub struct ClArgument {
    keyword: Zeroizing<String>,
    value: ClValue,
}
impl ClArgument {
    /// Take the keyword before validation and retain the already erasing value without copying it.
    pub fn new(keyword: String, value: ClValue, budget: &mut Budget) -> Result<Self> {
        let keyword = Zeroizing::new(keyword);
        validate_object_name(&keyword)?;
        budget.charge(Resource::TotalBytes, keyword.capacity())?;
        Ok(Self { keyword, value })
    }
}
/// UTF8 CL has one erasing owner; the eventual wire producer owns actual CCSID encoding.
pub struct BuiltCommand {
    text: Zeroizing<String>,
    ccsid: u32,
    encoded_len: usize,
}
impl BuiltCommand {
    /// Explicitly borrow the completed UTF8 spelling.
    pub fn expose_text(&self) -> &str {
        &self.text
    }
    /// Transfer the existing erasing allocation without cloning the command.
    pub fn into_text(self) -> Zeroizing<String> {
        self.text
    }
    /// Inspect the caller-selected strict encoding.
    pub const fn ccsid(&self) -> u32 {
        self.ccsid
    }
    /// Inspect the allocation-free final strict encoding count.
    pub const fn encoded_len(&self) -> usize {
        self.encoded_len
    }
}
macro_rules! redacted {($($t:ty),*)=>{$(impl fmt::Debug for $t {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($t)," { redacted }"))}}impl fmt::Display for $t{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($t)," { redacted }"))}})*};}
redacted!(ClValue, ClArgument, BuiltCommand);

/// Validate the complete definition and all inputs, count syntax, then emit into an exact erasing allocation.
pub fn build(
    definition: &CommandDefinition,
    arguments: &[ClArgument],
    ccsid: u32,
    budget: &mut Budget,
) -> Result<BuiltCommand> {
    check_definition(definition)?;
    let codec = StrictCodec::new(ccsid).map_err(text_error)?;
    budget
        .limits()
        .check(Resource::ArrayElements, arguments.len())?;
    let bytes = arguments
        .len()
        .checked_mul(std::mem::size_of::<usize>())
        .ok_or(ErrorKind::Overflow)?;
    budget.charge(Resource::TotalBytes, bytes)?;
    let mut order = Vec::new();
    order
        .try_reserve_exact(arguments.len())
        .map_err(|_| ErrorKind::AllocationFailed)?;
    order.extend(0..arguments.len());
    order.sort_unstable_by(|a, b| {
        arguments[*a]
            .keyword
            .as_str()
            .cmp(arguments[*b].keyword.as_str())
    });
    if order
        .windows(2)
        .any(|w| arguments[w[0]].keyword.as_str() == arguments[w[1]].keyword.as_str())
    {
        return Err(ErrorKind::InvalidParameter.into());
    }
    let mut count = Writer::new(ccsid, codec, budget.limits(), None);
    walk_command(definition, arguments, &order, &mut count)?;
    let length = count.bytes;
    budget.limits().check(Resource::ArgumentBytes, length)?;
    budget.charge(Resource::TotalBytes, length)?;
    let mut text = Zeroizing::new(String::new());
    text.try_reserve_exact(length)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    let mut writer = Writer::new(ccsid, codec, budget.limits(), Some(&mut text));
    walk_command(definition, arguments, &order, &mut writer)?;
    let encoded_len = codec.encoded_len(&text).map_err(text_error)?;
    Ok(BuiltCommand {
        text,
        ccsid,
        encoded_len,
    })
}
/// Special tokens contain no separators, escapes, substitutions, quotes, or grouping characters.
fn special_token(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|b| {
            b.is_ascii_uppercase()
                || b.is_ascii_digit()
                || matches!(b, b'*' | b'_' | b'$' | b'#' | b'@' | b'-' | b'.')
        })
}
/// Inspect all nodes, including omitted parameters and global conditions, before producing any CL.
fn check_definition(definition: &CommandDefinition) -> Result<()> {
    for xml in definition.document().nodes() {
        let node = definition.node(xml.index()).expect("definition index");
        if node.kind() == ElementKind::Unknown {
            return Err(ErrorKind::Unsupported.into());
        }
        for attribute in node.xml().attributes() {
            admit_attribute(&node, attribute.expose_name(), attribute.expose_value())?;
        }
        if matches!(
            node.value_type(),
            Some(ValueType::Date | ValueType::PathName | ValueType::Unknown)
        ) {
            return Err(ErrorKind::Unsupported.into());
        }
        if matches!(
            node.kind(),
            ElementKind::Parameter | ElementKind::Qualifier | ElementKind::Element
        ) {
            if node.minimum().is_none() || node.maximum().is_none() || node.restricted().is_none() {
                return Err(ErrorKind::Unsupported.into());
            }
            for child in node.children() {
                match child.kind() {
                    ElementKind::Element if node.value_type() == Some(ValueType::Elements) => {}
                    ElementKind::Qualifier if node.value_type() == Some(ValueType::Qualified) => {}
                    ElementKind::Text
                    | ElementKind::SpecialValues
                    | ElementKind::SingleValues
                    | ElementKind::Values
                    | ElementKind::ChoiceProgramText
                    | ElementKind::ChoiceProgramValues => {}
                    _ => return Err(ErrorKind::Unsupported.into()),
                }
            }
            if node.value_type() == Some(ValueType::Elements)
                && !node.children().any(|c| c.kind() == ElementKind::Element)
            {
                return Err(ErrorKind::Unsupported.into());
            }
            match node.value_type() {
                Some(ValueType::Character) if !matches!(node.length(),Some(l) if (1..=5000).contains(&l.units) && l.scale.is_none()) =>
                {
                    return Err(ErrorKind::Unsupported.into());
                }
                Some(ValueType::Name) if !matches!(node.length(),Some(l) if (1..=256).contains(&l.units) && l.scale.is_none()) =>
                {
                    return Err(ErrorKind::Unsupported.into());
                }
                Some(ValueType::Decimal) if !matches!(node.length(),Some(l) if (1..=24).contains(&l.units) && l.scale.unwrap_or(0)<=9 && l.scale.unwrap_or(0)<=l.units) =>
                {
                    return Err(ErrorKind::Unsupported.into());
                }
                _ => {}
            }
        }
    }
    Ok(())
}
/// A single checked sink shares syntax/count decisions; no caller value is formatted into temporary Strings.
struct Writer<'a> {
    ccsid: u32,
    codec: StrictCodec,
    limits: &'a ProgramLimits,
    out: Option<&'a mut String>,
    bytes: usize,
    units: usize,
    parentheses: usize,
}
impl<'a> Writer<'a> {
    /// Start a count pass or an exact emission pass under the same immutable policy.
    fn new(
        ccsid: u32,
        codec: StrictCodec,
        limits: &'a ProgramLimits,
        out: Option<&'a mut String>,
    ) -> Self {
        Self {
            ccsid,
            codec,
            limits,
            out,
            bytes: 0,
            units: 0,
            parentheses: 0,
        }
    }
    /// Preflight representability of each complete UTF8 fragment and keep byte/unit limits checked.
    fn emit(&mut self, text: &str) -> Result<()> {
        self.codec.encoded_len(text).map_err(text_error)?;
        self.bytes = self
            .bytes
            .checked_add(text.len())
            .ok_or(ErrorKind::Overflow)?;
        self.units = self
            .units
            .checked_add(text.encode_utf16().count())
            .ok_or(ErrorKind::Overflow)?;
        self.limits.check(Resource::CommandUnits, self.units)?;
        self.limits.check(Resource::ArgumentBytes, self.bytes)?;
        if let Some(out) = self.out.as_mut() {
            out.push_str(text);
        }
        Ok(())
    }
    /// Count emitted grouping, including the keyword wrapper, independently from input/drop depth.
    fn open(&mut self) -> Result<()> {
        self.parentheses += 1;
        if self.parentheses > 3 {
            return Err(ErrorKind::Limit.into());
        }
        self.emit("(")
    }
    /// Close only syntax generated by this walker.
    fn close(&mut self) -> Result<()> {
        self.parentheses -= 1;
        self.emit(")")
    }
}
/// Match supplied bindings through sorted numeric indices while emitting in original metadata order.
fn walk_command(
    definition: &CommandDefinition,
    arguments: &[ClArgument],
    order: &[usize],
    writer: &mut Writer<'_>,
) -> Result<()> {
    writer.emit(match definition.library_kind() {
        CommandLibraryKind::Literal => definition.expose_command_library(),
        CommandLibraryKind::LibraryList => "*LIBL",
        // Both ACS command routes rejected this command qualifier in child03 D23's controlled jobs.
        CommandLibraryKind::Current => return Err(ErrorKind::Unsupported.into()),
    })?;
    writer.emit("/")?;
    writer.emit(definition.expose_command_name())?;
    let mut matched = 0;
    for parameter in definition.parameters() {
        let keyword = parameter.expose_keyword().expect("parameter keyword");
        let supplied = order
            .binary_search_by(|i| arguments[*i].keyword.as_str().cmp(keyword))
            .ok()
            .map(|p| &arguments[order[p]].value);
        let minimum = parameter.minimum().ok_or(ErrorKind::Unsupported)?;
        let maximum = parameter.maximum().ok_or(ErrorKind::Unsupported)?;
        let Some(value) = supplied else {
            if minimum > 0 {
                return Err(ErrorKind::InvalidParameter.into());
            }
            continue;
        };
        matched += 1;
        writer.emit(" ")?;
        writer.emit(keyword)?;
        writer.open()?;
        let repeated = matches!(&value.kind, Kind::List(_));
        let values = match &value.kind {
            Kind::List(values) => values.as_slice(),
            _ => std::slice::from_ref(value),
        };
        if values.len() < minimum as usize || values.len() > maximum as usize {
            return Err(ErrorKind::InvalidParameter.into());
        }
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                writer.emit(" ")?;
            }
            walk_value(&parameter, value, writer, repeated)?;
        }
        writer.close()?;
    }
    if matched != arguments.len() {
        return Err(ErrorKind::InvalidParameter.into());
    }
    Ok(())
}
/// Check one typed value against its node and emit syntax only at the position owned by that node.
fn walk_value(
    node: &DefinitionNode<'_>,
    value: &ClValue,
    writer: &mut Writer<'_>,
    nested: bool,
) -> Result<()> {
    if matches!(value.kind, Kind::Special(_)) {
        if !allowed_value(node, value)? {
            return Err(ErrorKind::InvalidValue.into());
        }
        return emit_atom(value, writer);
    }
    if node.restricted() == Some(true) && !allowed_value(node, value)? {
        return Err(ErrorKind::InvalidValue.into());
    }
    match (node.value_type(), &value.kind) {
        (Some(ValueType::Character), Kind::Text(text))
        | (Some(ValueType::Name), Kind::Name(text)) => {
            let length = node.length().ok_or(ErrorKind::Unsupported)?;
            if writer.codec.encoded_len(text).map_err(text_error)? > length.units as usize {
                return Err(ErrorKind::InvalidWidth.into());
            }
            check_unprintable(node, text, writer)?;
            emit_atom(value, writer)
        }
        (Some(ValueType::Integer2), Kind::Integer(integer)) => {
            i16::try_from(**integer).map_err(|_| ErrorKind::InvalidValue)?;
            emit_atom(value, writer)
        }
        (Some(ValueType::Integer4), Kind::Integer(integer)) => {
            i32::try_from(**integer).map_err(|_| ErrorKind::InvalidValue)?;
            emit_atom(value, writer)
        }
        (Some(ValueType::Decimal), Kind::Decimal(decimal)) => {
            let length = node.length().ok_or(ErrorKind::Unsupported)?;
            decimal_shape(decimal, length.units as u8, length.scale.unwrap_or(0) as u8)?;
            emit_atom(value, writer)
        }
        (Some(ValueType::Qualified), Kind::Qualified(values)) => {
            let mut qualifiers = node
                .children()
                .filter(|c| c.kind() == ElementKind::Qualifier);
            let mut last = 0;
            for _ in values {
                last = qualifiers.next().ok_or(ErrorKind::InvalidValue)?.index();
            }
            if qualifiers.any(|c| c.minimum().is_none_or(|m| m > 0)) {
                return Err(ErrorKind::InvalidValue.into());
            }
            // CDML starts with object, then optional library; CL values are supplied left to right.
            let qualifiers = node
                .children()
                .rev()
                .filter(|c| c.kind() == ElementKind::Qualifier && c.index() <= last);
            for (i, (qualifier, value)) in qualifiers.zip(values.iter()).enumerate() {
                if qualifier.minimum().is_none_or(|m| m > 1)
                    || qualifier.maximum().is_none_or(|m| m < 1)
                {
                    return Err(ErrorKind::InvalidValue.into());
                }
                if i > 0 {
                    writer.emit("/")?;
                }
                walk_value(&qualifier, value, writer, false)?;
            }
            Ok(())
        }
        (Some(ValueType::Elements), Kind::Elements(values)) => {
            if nested {
                writer.open()?;
            }
            let mut children = node.children().filter(|c| c.kind() == ElementKind::Element);
            for (i, value) in values.iter().enumerate() {
                let child = children.next().ok_or(ErrorKind::InvalidValue)?;
                if i > 0 {
                    writer.emit(" ")?;
                }
                let list = match &value.kind {
                    Kind::List(v) => v.as_slice(),
                    _ => std::slice::from_ref(value),
                };
                let min = child.minimum().ok_or(ErrorKind::Unsupported)? as usize;
                let max = child.maximum().ok_or(ErrorKind::Unsupported)? as usize;
                if list.len() < min || list.len() > max {
                    return Err(ErrorKind::InvalidValue.into());
                }
                let grouped = matches!(&value.kind, Kind::List(_));
                if grouped {
                    writer.open()?;
                }
                for (j, item) in list.iter().enumerate() {
                    if j > 0 {
                        writer.emit(" ")?;
                    }
                    walk_value(&child, item, writer, true)?;
                }
                if grouped {
                    writer.close()?;
                }
            }
            if children.any(|c| c.minimum().is_none_or(|m| m > 0)) {
                return Err(ErrorKind::InvalidValue.into());
            }
            if nested {
                writer.close()?;
            }
            Ok(())
        }
        _ => Err(ErrorKind::InvalidValue.into()),
    }
}
/// IBM PARM's ALWUNPRT NO byte rule is only interpreted for a known SBCS family.
/// UTF/DBCS NO semantics remain unconfirmed; no Unicode byte heuristic discards printable text.
fn check_unprintable(node: &DefinitionNode<'_>, text: &str, writer: &Writer<'_>) -> Result<()> {
    match node.allow_unprintable() {
        Some(true) => Ok(()),
        None if text.chars().any(char::is_control) => Err(ErrorKind::Unsupported.into()),
        None => Ok(()),
        Some(false) => {
            let codec =
                ts5250_ebcdic::codec_for_ccsid(writer.ccsid).map_err(|_| ErrorKind::Unsupported)?;
            if codec.is_dbcs() {
                return Err(ErrorKind::Unsupported.into());
            }
            let mut utf8 = Zeroizing::new([0u8; 4]);
            let mut byte = Zeroizing::new([0u8; 1]);
            for scalar in text.chars() {
                let encoded = scalar.encode_utf8(&mut *utf8);
                let count = writer
                    .codec
                    .encode_into(encoded, &mut *byte)
                    .map_err(text_error)?;
                if count != 1 {
                    return Err(ErrorKind::Unsupported.into());
                }
                if byte[0] <= 0x3f || byte[0] == 0xff {
                    return Err(ErrorKind::InvalidValue.into());
                }
            }
            Ok(())
        }
    }
}
/// CL NAME values have a wider grammar than IBM object/keyword components (IBM PARM; root T3 packet).
fn validate_name_value(value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    let first = |b: u8| b.is_ascii_uppercase() || b"$#@".contains(&b);
    if bytes.is_empty()
        || bytes.len() > 256
        || !first(bytes[0])
        || !bytes[1..]
            .iter()
            .all(|&b| first(b) || b.is_ascii_digit() || matches!(b, b'_' | b'.'))
    {
        return Err(ErrorKind::InvalidName.into());
    }
    Ok(())
}
/// Admit only confirmed informational/inactive metadata, retaining all unconfirmed semantics as Unsupported.
fn admit_attribute(node: &DefinitionNode<'_>, name: &str, value: &str) -> Result<()> {
    use ElementKind::*;
    let allowed = match node.kind() {
        Root if name == "DTDVersion" => value == "1.0",
        Command => match name {
            "Prompt" | "HlpID" | "HlpPnlGrp" | "HlpPnlGrpLib" | "MsgF" | "MsgFLib" | "MaxPos" => {
                true
            }
            "ExecBatch" => matches!(value, "YES" | "NO"),
            "ChgCmdExit" | "RtvCmdExit" => value == "NO",
            _ => node.attribute_role(name) != AttributeRole::Uninterpreted,
        },
        Parameter | Qualifier | Element => match name {
            "Prompt" | "Choice" | "PosNbr" | "Dft" | "PmtCtl" | "ChoicePgm" | "ChoiceLib" => true,
            "KeyParm" | "DspInput" | "AlwVar" | "Expr" | "AlwUnprt" => {
                matches!(value, "YES" | "NO")
            }
            "Full" => value == "NO",
            _ => node.attribute_role(name) != AttributeRole::Uninterpreted,
        },
        ChoiceProgramText => name == "Text",
        _ => node.attribute_role(name) != AttributeRole::Uninterpreted,
    };
    if allowed {
        Ok(())
    } else {
        Err(ErrorKind::Unsupported.into())
    }
}
/// Compare decoded Val to the caller's exact typed spelling; MapTo is left for the host.
fn allowed_value(node: &DefinitionNode<'_>, value: &ClValue) -> Result<bool> {
    for container in node.children().filter(|n| {
        matches!(
            n.kind(),
            ElementKind::Values | ElementKind::SpecialValues | ElementKind::SingleValues
        )
    }) {
        for entry in container
            .children()
            .filter(|n| n.kind() == ElementKind::Value)
        {
            if atom_equals(value, entry.expose_value().expect("Value Val"))? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
/// Exact nonallocating spelling equality avoids temporary plaintext formatting buffers.
fn atom_equals(value: &ClValue, expected: &str) -> Result<bool> {
    match &value.kind {
        Kind::Text(s) | Kind::Name(s) | Kind::Special(s) => Ok(s.as_str() == expected),
        Kind::Integer(integer) => {
            let mut buf = Zeroizing::new([0u8; 20]);
            let s = integer_text(**integer, &mut buf);
            Ok(s == expected)
        }
        Kind::Decimal(decimal) => {
            let mut index = 0usize;
            let mut equal = true;
            decimal_walk(decimal, |s| {
                if expected.as_bytes().get(index..index + s.len()) != Some(s.as_bytes()) {
                    equal = false;
                }
                index += s.len();
                Ok(())
            })?;
            Ok(equal && index == expected.len())
        }
        _ => Ok(false),
    }
}
/// Emit atomic values; quotes are doubled instead of accepting caller syntax or interpolation.
fn emit_atom(value: &ClValue, writer: &mut Writer<'_>) -> Result<()> {
    match &value.kind {
        Kind::Text(text) => {
            writer.emit("'")?;
            for part in text.split_inclusive('\'') {
                writer.emit(part)?;
                if part.ends_with('\'') {
                    writer.emit("'")?;
                }
            }
            writer.emit("'")
        }
        Kind::Name(text) | Kind::Special(text) => writer.emit(text),
        Kind::Integer(integer) => {
            let mut buf = Zeroizing::new([0u8; 20]);
            writer.emit(integer_text(**integer, &mut buf))
        }
        Kind::Decimal(decimal) => decimal_walk(decimal, |s| writer.emit(s)),
        _ => Err(ErrorKind::InvalidValue.into()),
    }
}
/// Format an exact signed integer into an erased stack buffer, including i64::MIN without overflow.
fn integer_text(value: i64, buffer: &mut [u8; 20]) -> &str {
    let mut at = buffer.len();
    let mut magnitude = value.unsigned_abs();
    loop {
        at -= 1;
        buffer[at] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if value < 0 {
        at -= 1;
        buffer[at] = b'-';
    }
    std::str::from_utf8(&buffer[at..]).expect("ASCII integer")
}
/// Render existing exact digits without rounding, exponent syntax or a binary numeric conversion.
fn decimal_walk(decimal: &Decimal, mut emit: impl FnMut(&str) -> Result<()>) -> Result<()> {
    if decimal.is_negative() {
        emit("-")?;
    }
    let digits = decimal.expose_digits();
    let split = digits.len() - usize::from(decimal.scale());
    if split == 0 {
        emit("0")?;
    }
    for (index, &digit) in digits.iter().enumerate() {
        if index == split && decimal.scale() > 0 {
            emit(".")?;
        }
        let b = Zeroizing::new([b'0' + digit]);
        emit(std::str::from_utf8(&*b).expect("digit"))?;
    }
    Ok(())
}
