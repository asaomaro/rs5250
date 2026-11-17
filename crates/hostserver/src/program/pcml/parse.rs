//! Parse structure and explicit metadata without inventing defaults or copying secret names.
//! ACS PcmlData/PcmlDocNode/PcmlProgram facts: 20261116-native-hostserver-program/04-pcml D1/D2.
//! Type-specific widths, scope, references, usage inheritance and VRM intervals belong to compilation.
use super::super::{
    error::{ErrorKind, Result},
    limits::{Budget, Resource},
    xml::{self, Document},
};
use std::fmt;

/// Supported document editions; no newer version is silently interpreted as version four.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Version {
    V1,
    V2,
    V3,
    V4,
}
/// Arena classification includes preserved XML whitespace nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    Pcml,
    Program,
    Struct,
    Data,
    Whitespace,
}
/// Initial supported types; admission here does not establish legal execution dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    Char,
    Int,
    Packed,
    Zoned,
    Float,
    Byte,
    Struct,
}
/// Omitted usage is distinct from explicit inheritance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Input,
    Output,
    InputOutput,
    Inherit,
}
/// Explicit trimming only; an absent attribute remains absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trim {
    None,
    Right,
    Left,
    Both,
}
/// Passing mode is separate from parameter direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassBy {
    Reference,
    Value,
}
/// Explicit service return convention without a supplied default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnValue {
    Void,
    Integer,
}
/// A checked numeric literal or an unresolved name borrowed from the XML semantic owner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dimension<'a> {
    Literal(u32),
    Reference(&'a str),
}
/// Ancestor origin references are not integer-value dependency edges.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OffsetFrom<'a> {
    Literal(i32),
    Ancestor(&'a str),
}
#[derive(Clone, Copy)]
enum Number {
    Literal(u32),
    Reference,
}
#[derive(Clone, Copy)]
enum Origin {
    Literal(i32),
    Ancestor,
}
struct Descriptor {
    kind: ElementKind,
    data_type: Option<DataType>,
    usage: Option<Usage>,
    trim: Option<Trim>,
    pass_by: Option<PassBy>,
    return_value: Option<ReturnValue>,
    dimensions: [Option<Number>; 5],
    origin: Option<Origin>,
    precision: Option<u32>,
    epccsid: Option<u32>,
    threadsafe: Option<bool>,
}
const DIMENSIONS: [&str; 5] = ["count", "length", "ccsid", "offset", "outputsize"];
/// One consumed raw/semantic XML owner plus numeric descriptors indexed by XML node identity.
pub struct PcmlSchema {
    document: Document,
    descriptors: Vec<Descriptor>,
    version: Version,
}
impl PcmlSchema {
    /// Validate the complete grammar before charging/reserving the additional metadata arena.
    /// Document storage was admitted by the XML owner and is deliberately not charged twice.
    pub fn parse(document: Document, budget: &mut Budget) -> Result<Self> {
        let root = document.root();
        if kind(&root)? != ElementKind::Pcml {
            return Err(ErrorKind::InvalidPcml.into());
        }
        let version = match attr(&root, "version") {
            Some("1.0") => Version::V1,
            Some("2.0") => Version::V2,
            Some("3.0") => Version::V3,
            Some("4.0") => Version::V4,
            None => return Err(ErrorKind::InvalidPcml.into()),
            _ => return Err(ErrorKind::Unsupported.into()),
        };
        // Count/validate before reserve: a late unsupported node cannot allocate a partial schema.
        for node in document.nodes() {
            describe(&node, version)?;
        }
        let bytes = document
            .node_count()
            .checked_mul(std::mem::size_of::<Descriptor>())
            .ok_or(ErrorKind::Overflow)?;
        budget.charge(Resource::TotalBytes, bytes)?;
        let mut descriptors = Vec::new();
        descriptors
            .try_reserve_exact(document.node_count())
            .map_err(|_| ErrorKind::AllocationFailed)?;
        for node in document.nodes() {
            descriptors.push(describe(&node, version)?);
        }
        Ok(Self {
            document,
            descriptors,
            version,
        })
    }
    /// Borrow the complete original XML and semantic arena explicitly.
    pub fn document(&self) -> &Document {
        &self.document
    }
    /// Inspect the validated version without formatting identifiers.
    pub const fn version(&self) -> Version {
        self.version
    }
    /// Borrow the root with stable node identity.
    pub fn root(&self) -> PcmlNode<'_> {
        self.node(0).expect("validated root")
    }
    /// Borrow a node by its original XML arena index, including whitespace entries.
    pub fn node(&self, index: usize) -> Option<PcmlNode<'_>> {
        self.descriptors.get(index)?;
        Some(PcmlNode {
            schema: self,
            index,
        })
    }
    /// Iterate all nodes in document order with no content allocation.
    pub fn nodes(&self) -> impl DoubleEndedIterator<Item = PcmlNode<'_>> {
        self.document.nodes().map(|n| PcmlNode {
            schema: self,
            index: n.index(),
        })
    }
    /// Iterate direct program declarations only; top-level structs remain separately addressable.
    pub fn programs(&self) -> impl DoubleEndedIterator<Item = PcmlNode<'_>> {
        self.root()
            .children()
            .filter(|n| n.kind() == ElementKind::Program)
    }
}
/// Borrowed typed metadata; no owned names, automatic defaults or self-referential storage.
pub struct PcmlNode<'a> {
    schema: &'a PcmlSchema,
    index: usize,
}
impl<'a> PcmlNode<'a> {
    /// Inspect stable XML identity, including anonymous data nodes.
    pub const fn index(&self) -> usize {
        self.index
    }
    /// Borrow the source XML node for exact raw spellings and explicit attribute access.
    pub fn xml(&self) -> xml::Node<'a> {
        self.schema.document.node(self.index).expect("schema index")
    }
    /// Inspect the grammar role.
    pub fn kind(&self) -> ElementKind {
        self.descriptor().kind
    }
    /// Inspect a data type without assuming its widths or reference target are valid yet.
    pub fn data_type(&self) -> Option<DataType> {
        self.descriptor().data_type
    }
    /// Inspect explicitly supplied usage only.
    pub fn usage(&self) -> Option<Usage> {
        self.descriptor().usage
    }
    /// Inspect explicitly supplied trim only.
    pub fn trim(&self) -> Option<Trim> {
        self.descriptor().trim
    }
    /// Inspect explicitly supplied passing mode only.
    pub fn pass_by(&self) -> Option<PassBy> {
        self.descriptor().pass_by
    }
    /// Inspect explicitly supplied return convention only.
    pub fn return_value(&self) -> Option<ReturnValue> {
        self.descriptor().return_value
    }
    /// Inspect the raw numeric precision; type-specific precision admission is a compile concern.
    pub fn precision(&self) -> Option<u32> {
        self.descriptor().precision
    }
    /// Inspect the explicitly requested procedure CCSID without choosing a converter.
    pub fn epccsid(&self) -> Option<u32> {
        self.descriptor().epccsid
    }
    /// Preserve absence versus explicitly false; true is unsupported in this native scope.
    pub fn threadsafe(&self) -> Option<bool> {
        self.descriptor().threadsafe
    }
    /// Borrow an explicitly present attribute, including optional secret path/init/VRM/parseorder.
    pub fn expose_attribute(&self, name: &str) -> Option<&'a str> {
        attr(&self.xml(), name)
    }
    /// Borrow the name as given; missing or empty data names are anonymous, not synthesized IDs.
    pub fn expose_name(&self) -> Option<&'a str> {
        self.expose_attribute("name")
    }
    /// Inspect count as literal or unresolved integer reference.
    pub fn count(&self) -> Option<Dimension<'a>> {
        self.dimension(0)
    }
    /// Inspect length as literal or unresolved integer reference.
    pub fn length(&self) -> Option<Dimension<'a>> {
        self.dimension(1)
    }
    /// Inspect CCSID as literal or unresolved integer reference.
    pub fn ccsid(&self) -> Option<Dimension<'a>> {
        self.dimension(2)
    }
    /// Inspect output offset independently from sequential input layout.
    pub fn offset(&self) -> Option<Dimension<'a>> {
        self.dimension(3)
    }
    /// Inspect explicit output capacity metadata.
    pub fn output_size(&self) -> Option<Dimension<'a>> {
        self.dimension(4)
    }
    /// Inspect a signed literal origin or an unresolved ancestor-origin name.
    pub fn offset_from(&self) -> Option<OffsetFrom<'a>> {
        self.descriptor().origin.map(|o| match o {
            Origin::Literal(v) => OffsetFrom::Literal(v),
            Origin::Ancestor => OffsetFrom::Ancestor(
                self.expose_attribute("offsetfrom")
                    .expect("validated origin"),
            ),
        })
    }
    /// Borrow the immediate parent without resolving any name references.
    pub fn parent(&self) -> Option<PcmlNode<'a>> {
        self.schema.node(self.xml().parent()?.index())
    }
    /// Iterate direct element children in declared order; schema lifetime permits temporary node views.
    pub fn children(&self) -> impl DoubleEndedIterator<Item = PcmlNode<'a>> + use<'a> {
        let schema = self.schema;
        self.xml()
            .children()
            .filter(|n| n.kind() == xml::NodeKind::Element)
            .map(move |n| PcmlNode {
                schema,
                index: n.index(),
            })
    }
    /// Read numeric descriptor storage without creating secret copies.
    fn descriptor(&self) -> &Descriptor {
        &self.schema.descriptors[self.index]
    }
    /// Build a borrowed view from the prevalidated numeric/reference classification.
    fn dimension(&self, index: usize) -> Option<Dimension<'a>> {
        self.descriptor().dimensions[index].map(|n| match n {
            Number::Literal(v) => Dimension::Literal(v),
            Number::Reference => Dimension::Reference(
                self.expose_attribute(DIMENSIONS[index])
                    .expect("validated reference"),
            ),
        })
    }
}
/// Borrow one normalized value from the XML owner's lifetime, not the temporary node view.
fn attr<'a>(node: &xml::Node<'a>, name: &str) -> Option<&'a str> {
    node.attribute(name).map(|a| a.expose_value())
}
/// Match only the closed initial grammar; namespace/unknown functionality is unsupported.
fn kind(node: &xml::Node<'_>) -> Result<ElementKind> {
    if node.kind() == xml::NodeKind::Text {
        return if node
            .expose_text()
            .expect("text")
            .bytes()
            .all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        {
            Ok(ElementKind::Whitespace)
        } else {
            Err(ErrorKind::InvalidPcml.into())
        };
    }
    match node.expose_name().expect("element") {
        "pcml" => Ok(ElementKind::Pcml),
        "program" => Ok(ElementKind::Program),
        "struct" => Ok(ElementKind::Struct),
        "data" => Ok(ElementKind::Data),
        _ => Err(ErrorKind::Unsupported.into()),
    }
}
/// Validate syntax/edition locally; reference semantics and type-specific dimensional ranges are deferred.
fn describe(node: &xml::Node<'_>, version: Version) -> Result<Descriptor> {
    let k = kind(node)?;
    let mut d = Descriptor {
        kind: k,
        data_type: None,
        usage: None,
        trim: None,
        pass_by: None,
        return_value: None,
        dimensions: [None; 5],
        origin: None,
        precision: None,
        epccsid: None,
        threadsafe: None,
    };
    if k == ElementKind::Whitespace {
        return Ok(d);
    }
    let parent = node.parent().map(|p| kind(&p)).transpose()?;
    let legal = matches!(
        (k, parent),
        (ElementKind::Pcml, None)
            | (ElementKind::Program, Some(ElementKind::Pcml))
            | (
                ElementKind::Struct,
                Some(ElementKind::Pcml | ElementKind::Program | ElementKind::Struct)
            )
            | (
                ElementKind::Data,
                Some(ElementKind::Program | ElementKind::Struct)
            )
    );
    if !legal {
        return Err(ErrorKind::InvalidPcml.into());
    }
    let child_count = node
        .children()
        .filter(|n| n.kind() == xml::NodeKind::Element)
        .count();
    if matches!(k, ElementKind::Pcml | ElementKind::Struct) && child_count == 0
        || k == ElementKind::Data && node.has_lexical_content() == Some(true)
    {
        return Err(ErrorKind::InvalidPcml.into());
    }
    for a in node.attributes() {
        let name = a.expose_name();
        let value = a.expose_value();
        let allowed = match k {
            ElementKind::Pcml => name == "version",
            ElementKind::Program => matches!(
                name,
                "name"
                    | "path"
                    | "parseorder"
                    | "entrypoint"
                    | "returnvalue"
                    | "threadsafe"
                    | "epccsid"
            ),
            ElementKind::Struct => matches!(
                name,
                "name"
                    | "usage"
                    | "count"
                    | "offset"
                    | "offsetfrom"
                    | "outputsize"
                    | "minvrm"
                    | "maxvrm"
            ),
            ElementKind::Data => matches!(
                name,
                "name"
                    | "type"
                    | "usage"
                    | "count"
                    | "length"
                    | "precision"
                    | "ccsid"
                    | "offset"
                    | "offsetfrom"
                    | "outputsize"
                    | "struct"
                    | "init"
                    | "minvrm"
                    | "maxvrm"
                    | "passby"
                    | "trim"
                    | "chartype"
            ),
            ElementKind::Whitespace => false,
        };
        if !allowed {
            return Err(ErrorKind::Unsupported.into());
        }
        match name {
            "name" => validate_name(value)?,
            "type" => {
                d.data_type = Some(match value {
                    "char" => DataType::Char,
                    "int" => DataType::Int,
                    "packed" => DataType::Packed,
                    "zoned" => DataType::Zoned,
                    "float" => DataType::Float,
                    "byte" => DataType::Byte,
                    "struct" => DataType::Struct,
                    _ => return Err(ErrorKind::Unsupported.into()),
                })
            }
            "usage" => {
                d.usage = Some(match value {
                    "input" => Usage::Input,
                    "output" => Usage::Output,
                    "inputoutput" => Usage::InputOutput,
                    "inherit" => Usage::Inherit,
                    _ => return Err(ErrorKind::InvalidPcml.into()),
                })
            }
            "precision" => d.precision = Some(unsigned(value)?),
            "epccsid" => {
                if !value.is_empty() {
                    edition(version, Version::V4)?;
                    d.epccsid = Some(unsigned(value)?);
                }
            }
            "threadsafe" => {
                edition(version, Version::V3)?;
                d.threadsafe = Some(match value {
                    "false" => false,
                    "true" => return Err(ErrorKind::Unsupported.into()),
                    _ => return Err(ErrorKind::InvalidPcml.into()),
                });
            }
            "entrypoint" => {
                if !value.is_empty() {
                    edition(version, Version::V2)?;
                }
            }
            "returnvalue" => {
                edition(version, Version::V2)?;
                d.return_value = Some(match value {
                    "void" => ReturnValue::Void,
                    "integer" => ReturnValue::Integer,
                    _ => return Err(ErrorKind::InvalidPcml.into()),
                });
            }
            "passby" => {
                edition(version, Version::V2)?;
                if parent != Some(ElementKind::Program) {
                    return Err(ErrorKind::InvalidPcml.into());
                }
                d.pass_by = Some(match value {
                    "reference" => PassBy::Reference,
                    "value" => PassBy::Value,
                    _ => return Err(ErrorKind::InvalidPcml.into()),
                });
            }
            "trim" => {
                edition(version, Version::V4)?;
                d.trim = Some(match value {
                    "none" => Trim::None,
                    "right" => Trim::Right,
                    "left" => Trim::Left,
                    "both" => Trim::Both,
                    _ => return Err(ErrorKind::InvalidPcml.into()),
                });
            }
            "chartype" => {
                edition(version, Version::V4)?;
                match value {
                    "onebyte" => (),
                    "twobyte" => return Err(ErrorKind::Unsupported.into()),
                    _ => return Err(ErrorKind::InvalidPcml.into()),
                }
            }
            "offsetfrom" => d.origin = Some(origin(value)?),
            _ => {
                if let Some(i) = DIMENSIONS.iter().position(|v| *v == name) {
                    d.dimensions[i] = Some(number(value)?);
                }
            }
        }
    }
    if matches!(k, ElementKind::Program | ElementKind::Struct) && attr(node, "name").is_none()
        || k == ElementKind::Data && d.data_type.is_none()
    {
        return Err(ErrorKind::InvalidPcml.into());
    }
    Ok(d)
}
/// PCML symbols intentionally are not restricted to host object-name casing, width or ASCII.
fn validate_name(value: &str) -> Result<()> {
    if value.starts_with(['%', '/', '\\', ':', '[']) || value.contains(['.', ' ']) {
        return Err(ErrorKind::InvalidPcml.into());
    }
    Ok(())
}
/// Numeric-only metadata uses the checked signed-int lexical domain; blank retains the source zero sentinel.
fn unsigned(value: &str) -> Result<u32> {
    if value.is_empty() {
        return Ok(0);
    }
    let value = integer_token(value).ok_or(ErrorKind::InvalidPcml)?;
    u32::try_from(value).map_err(|_| ErrorKind::InvalidPcml.into())
}
/// Whole-token integer recognition precedes references, including names starting with digits or overflowing int.
fn number(value: &str) -> Result<Number> {
    if value.is_empty() {
        return Ok(Number::Literal(0));
    }
    match integer_token(value) {
        Some(v) => Ok(Number::Literal(
            u32::try_from(v).map_err(|_| ErrorKind::InvalidPcml)?,
        )),
        None => Ok(Number::Reference),
    }
}
/// Origins preserve the no-explicit-origin sentinel; non-integers remain ancestor names for compilation.
fn origin(value: &str) -> Result<Origin> {
    if value.is_empty() {
        return Ok(Origin::Literal(-1));
    }
    Ok(match integer_token(value) {
        Some(v) if v >= -1 => Origin::Literal(v),
        // Source checkAttributes reserves only -1 as the parent-origin sentinel (child04 D31).
        Some(_) => return Err(ErrorKind::InvalidPcml.into()),
        None => Origin::Ancestor,
    })
}
/// Report edition incompatibility without interpreting a newer attribute under older semantics.
fn edition(actual: Version, minimum: Version) -> Result<()> {
    if actual < minimum {
        Err(ErrorKind::Unsupported.into())
    } else {
        Ok(())
    }
}
macro_rules! redacted {
    ($($ty:ty),+ $(,)?) => { $(impl fmt::Debug for $ty { fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result { f.write_str("PCML { redacted }") } }
        impl fmt::Display for $ty { fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result { f.write_str("PCML { redacted }") } })+ };
}
redacted!(PcmlSchema, PcmlNode<'_>, Dimension<'_>, OffsetFrom<'_>);

/// Recognize Java's signed-int token domain without allocation; supplementary digits are not BMP chars.
/// Numeric facts: 20261116-native-hostserver-program/04-pcml T2, root Java21 digit enumeration.
pub(super) fn integer_token(value: &str) -> Option<i32> {
    let (negative, digits) = match value.as_bytes().first()? {
        b'-' => (true, &value[1..]),
        b'+' => (false, &value[1..]),
        _ => (false, value),
    };
    if digits.is_empty() {
        return None;
    }
    let mut result = 0i32;
    // Accumulate negative so MIN is representable, then negate only for positive tokens.
    for c in digits.chars() {
        let digit = bmp_digit(c)? as i32;
        result = result.checked_mul(10)?.checked_sub(digit)?;
    }
    if negative {
        Some(result)
    } else {
        result.checked_neg()
    }
}
/// Share the measured BMP decimal alphabet across dimensions, precision, origins and VRM components.
fn bmp_digit(c: char) -> Option<u8> {
    const STARTS: [u32; 37] = [
        0x0030, 0x0660, 0x06f0, 0x07c0, 0x0966, 0x09e6, 0x0a66, 0x0ae6, 0x0b66, 0x0be6, 0x0c66,
        0x0ce6, 0x0d66, 0x0de6, 0x0e50, 0x0ed0, 0x0f20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946,
        0x19d0, 0x1a80, 0x1a90, 0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0,
        0xa9f0, 0xaa50, 0xabf0, 0xff10,
    ];
    let value = c as u32;
    STARTS.iter().find_map(|start| {
        value
            .checked_sub(*start)
            .filter(|d| *d < 10)
            .map(|d| d as u8)
    })
}
