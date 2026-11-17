//! CDML metadata borrows the validated XML owner rather than copying identifiers or defaults.
//! Structure facts: 20261116-native-hostserver-program/03-command-consumers D3/D8.
//! This is a parse model, not a promise that every host constraint can be built locally.
use super::{
    error::{ErrorKind, Result},
    limits::{Budget, Resource},
    xml::{self, Document},
};
use std::fmt;

/// Recognized element names; unknown names remain reachable through the XML view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    Root,
    Command,
    Parameter,
    Qualifier,
    Element,
    SpecialValues,
    SingleValues,
    Values,
    Value,
    ChoiceProgramText,
    ChoiceProgramValues,
    Unknown,
    Text,
}
/// Known type spellings do not imply that the later CL builder supports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Character,
    Name,
    Qualified,
    Elements,
    Integer2,
    Integer4,
    Decimal,
    Date,
    PathName,
    Unknown,
}
/// Syntactic length notation only; type-specific width/precision admission belongs to the builder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length {
    pub units: u32,
    pub scale: Option<u32>,
}
/// Attribute classification deliberately leaves unimplemented constraints visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributeRole {
    Known,
    Informational,
    Uninterpreted,
}
/// Explicit case metadata never supplies an omitted host default or transforms caller text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetterCase {
    Mono,
    Mixed,
    Unknown,
}
/// Observed CDML selector spellings remain distinct from literal object names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandLibraryKind {
    Literal,
    LibraryList,
    Current,
}
struct Descriptor {
    kind: ElementKind,
    value_type: Option<ValueType>,
    length: Option<Length>,
    minimum: Option<u32>,
    maximum: Option<u32>,
    restricted: Option<bool>,
    ccsid: Option<u32>,
    uninterpreted_length: bool,
}
/// One consumed XML document and numeric descriptors; no duplicate secret text owner.
pub struct CommandDefinition {
    document: Document,
    descriptors: Vec<Descriptor>,
    command: usize,
}
impl CommandDefinition {
    /// Validate definition structure before charging and reserving only the additional typed arena.
    /// The caller's budget already owns the Document allocation; it is not charged again here.
    pub fn parse(document: Document, budget: &mut Budget) -> Result<Self> {
        validate(&document)?;
        check_keywords(&document, budget)?;
        let bytes = document
            .node_count()
            .checked_mul(std::mem::size_of::<Descriptor>())
            .ok_or(ErrorKind::Overflow)?;
        budget.charge(Resource::TotalBytes, bytes)?;
        let mut descriptors = Vec::new();
        descriptors
            .try_reserve_exact(document.node_count())
            .map_err(|_| ErrorKind::AllocationFailed)?;
        let mut command = 0;
        for node in document.nodes() {
            let descriptor = describe(&node)?;
            if descriptor.kind == ElementKind::Command {
                command = node.index();
            }
            descriptors.push(descriptor);
        }
        Ok(Self {
            document,
            descriptors,
            command,
        })
    }
    /// Borrow the unchanged raw/semantic XML owner for metadata not interpreted by this model.
    pub fn document(&self) -> &Document {
        &self.document
    }
    /// Borrow the CDML root in its original tree position.
    pub fn root(&self) -> DefinitionNode<'_> {
        self.node(0).expect("validated root")
    }
    /// Borrow the unique direct command element.
    pub fn command(&self) -> DefinitionNode<'_> {
        self.node(self.command).expect("validated command")
    }
    /// Borrow any stable XML arena index, including unknown elements and text.
    pub fn node(&self, index: usize) -> Option<DefinitionNode<'_>> {
        self.descriptors.get(index)?;
        Some(DefinitionNode {
            definition: self,
            index,
        })
    }
    /// Iterate direct parameters in host declaration order without sorting or allocating.
    pub fn parameters(&self) -> impl DoubleEndedIterator<Item = DefinitionNode<'_>> {
        self.command()
            .children()
            .filter(|n| n.kind() == ElementKind::Parameter)
    }
    /// Borrow the validated exact command component explicitly.
    pub fn expose_command_name(&self) -> &str {
        self.command()
            .xml()
            .attribute("CmdName")
            .expect("validated name")
            .expose_value()
    }
    /// Inspect the library's meaning separately from its preserved CDML spelling (child03 D11).
    pub fn library_kind(&self) -> CommandLibraryKind {
        match self.expose_command_library() {
            "__LIBL" => CommandLibraryKind::LibraryList,
            "*CURLIB" => CommandLibraryKind::Current,
            _ => CommandLibraryKind::Literal,
        }
    }
    /// Borrow the exact CDML library spelling; selectors must be rendered through library_kind.
    pub fn expose_command_library(&self) -> &str {
        self.command()
            .xml()
            .attribute("CmdLib")
            .expect("validated library")
            .expose_value()
    }
}
/// A typed view retains indices only; all names, defaults and values remain with the definition.
pub struct DefinitionNode<'a> {
    definition: &'a CommandDefinition,
    index: usize,
}
impl<'a> DefinitionNode<'a> {
    /// Inspect the stable source node index.
    pub const fn index(&self) -> usize {
        self.index
    }
    /// Inspect a closed tag classification without exposing text.
    pub fn kind(&self) -> ElementKind {
        self.descriptor().kind
    }
    /// Borrow the complete original XML node, including unknown attributes and descendants.
    pub fn xml(&self) -> xml::Node<'a> {
        self.definition
            .document
            .node(self.index)
            .expect("validated index")
    }
    /// Traverse direct children in source order, including text and unknown metadata.
    pub fn children(&self) -> DefinitionNodes<'a> {
        DefinitionNodes {
            definition: self.definition,
            nodes: self.xml().children(),
        }
    }
    /// Inspect an explicitly present type; unknown spelling remains available in XML.
    pub fn value_type(&self) -> Option<ValueType> {
        self.descriptor().value_type
    }
    /// Inspect exact optional length notation without supplying host defaults.
    pub fn length(&self) -> Option<Length> {
        self.descriptor().length
    }
    /// Inspect a present minimum without guessing an omitted value.
    pub fn minimum(&self) -> Option<u32> {
        self.descriptor().minimum
    }
    /// Inspect a present maximum without guessing an omitted value.
    pub fn maximum(&self) -> Option<u32> {
        self.descriptor().maximum
    }
    /// Inspect the closed YES/NO Rstd metadata when present.
    pub fn restricted(&self) -> Option<bool> {
        self.descriptor().restricted
    }
    /// Inspect an exact Case attribute; unknown values stay raw and unsupported.
    pub fn letter_case(&self) -> Option<LetterCase> {
        if !matches!(
            self.kind(),
            ElementKind::Parameter | ElementKind::Qualifier | ElementKind::Element
        ) {
            return None;
        }
        self.xml()
            .attribute("Case")
            .map(|a| match a.expose_value() {
                "MONO" => LetterCase::Mono,
                "MIXED" => LetterCase::Mixed,
                _ => LetterCase::Unknown,
            })
    }
    /// Inspect known YES/NO AlwUnprt metadata; absent/unknown spelling remains inspectable in raw XML.
    pub fn allow_unprintable(&self) -> Option<bool> {
        if !matches!(
            self.kind(),
            ElementKind::Parameter | ElementKind::Qualifier | ElementKind::Element
        ) {
            return None;
        }
        self.xml()
            .attribute("AlwUnprt")
            .and_then(|a| match a.expose_value() {
                "YES" => Some(true),
                "NO" => Some(false),
                _ => None,
            })
    }
    /// Inspect a present command CCSID as raw numeric metadata, not codec support.
    pub fn ccsid(&self) -> Option<u32> {
        self.descriptor().ccsid
    }
    /// Borrow the exact parameter keyword only for a parameter node.
    pub fn expose_keyword(&self) -> Option<&'a str> {
        if self.kind() != ElementKind::Parameter {
            return None;
        }
        self.xml().attribute("Kwd").map(|a| a.expose_value())
    }
    /// Borrow the required value spelling only for a Value node.
    pub fn expose_value(&self) -> Option<&'a str> {
        if self.kind() != ElementKind::Value {
            return None;
        }
        self.xml().attribute("Val").map(|a| a.expose_value())
    }
    /// Borrow an optional mapping without interpreting special-value substitution yet.
    pub fn expose_mapping(&self) -> Option<&'a str> {
        if self.kind() != ElementKind::Value {
            return None;
        }
        self.xml().attribute("MapTo").map(|a| a.expose_value())
    }
    /// Classify exact attribute names; unknown validation cannot silently become informational.
    pub fn attribute_role(&self, name: &str) -> AttributeRole {
        if name == "Len" && self.descriptor().uninterpreted_length {
            return AttributeRole::Uninterpreted;
        }
        if name == "Case"
            && matches!(
                self.letter_case(),
                Some(LetterCase::Mono | LetterCase::Mixed)
            )
        {
            return AttributeRole::Known;
        }
        if name == "AlwUnprt" && self.allow_unprintable().is_some() {
            return AttributeRole::Known;
        }
        attribute_role(self.kind(), name)
    }
    /// Report local metadata that a future builder must inspect or explicitly reject.
    pub fn has_uninterpreted_metadata(&self) -> bool {
        self.kind() == ElementKind::Unknown
            || self.value_type() == Some(ValueType::Unknown)
            || self
                .xml()
                .attributes()
                .any(|a| self.attribute_role(a.expose_name()) == AttributeRole::Uninterpreted)
    }
    /// Resolve numeric metadata through the already checked arena index.
    fn descriptor(&self) -> &Descriptor {
        &self.definition.descriptors[self.index]
    }
}
/// Borrowed child traversal retains source order without collecting secret metadata.
pub struct DefinitionNodes<'a> {
    definition: &'a CommandDefinition,
    nodes: xml::Nodes<'a>,
}
impl<'a> Iterator for DefinitionNodes<'a> {
    type Item = DefinitionNode<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.nodes.next().map(|node| DefinitionNode {
            definition: self.definition,
            index: node.index(),
        })
    }
}
/// Reverse children delegate the same source arena boundary; no index or secret-text allocation is added.
impl DoubleEndedIterator for DefinitionNodes<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.nodes.next_back().map(|node| DefinitionNode {
            definition: self.definition,
            index: node.index(),
        })
    }
}
macro_rules! redacted {($($t:ty),*)=>{$(impl fmt::Debug for $t {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($t)," { redacted }"))}} impl fmt::Display for $t {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($t)," { redacted }"))}})*};}
redacted!(CommandDefinition, DefinitionNode<'_>, DefinitionNodes<'_>);
/// Unknown subtrees are opaque: a familiar spelling inside one cannot acquire command/parameter authority.
fn kind(node: &xml::Node<'_>) -> ElementKind {
    let local = local_kind(node);
    if local == ElementKind::Text {
        return local;
    }
    let mut ancestor = node.parent();
    while let Some(parent) = ancestor {
        if local_kind(&parent) == ElementKind::Unknown {
            return ElementKind::Unknown;
        }
        ancestor = parent.parent();
    }
    local
}
/// Exact tag recognition has no namespace aliases or content-dependent normalization.
fn local_kind(node: &xml::Node<'_>) -> ElementKind {
    match node.expose_name() {
        None => ElementKind::Text,
        Some("QcdCLCmd") => ElementKind::Root,
        Some("Cmd") => ElementKind::Command,
        Some("Parm") => ElementKind::Parameter,
        Some("Qual") => ElementKind::Qualifier,
        Some("Elem") => ElementKind::Element,
        Some("SpcVal") => ElementKind::SpecialValues,
        Some("SngVal") => ElementKind::SingleValues,
        Some("Values") => ElementKind::Values,
        Some("Value") => ElementKind::Value,
        Some("ChoicePgmText") => ElementKind::ChoiceProgramText,
        Some("ChoicePgmValues") => ElementKind::ChoiceProgramValues,
        _ => ElementKind::Unknown,
    }
}
/// Known edges are structural checks, not a complete inferred DTD for unknown metadata.
fn allowed(parent: ElementKind, child: ElementKind) -> bool {
    use ElementKind::*;
    if parent == Unknown && !matches!(child, Root | Command) {
        return true;
    }
    match child {
        Root => false,
        Command => parent == Root,
        Parameter => parent == Command,
        Qualifier | Element => matches!(parent, Parameter | Qualifier | Element),
        SpecialValues | SingleValues | Values | ChoiceProgramText | ChoiceProgramValues => {
            matches!(parent, Parameter | Qualifier | Element)
        }
        Value => matches!(
            parent,
            SpecialValues | SingleValues | Values | ChoiceProgramValues
        ),
        Unknown | Text => true,
    }
}
/// Reject malformed known structure and numeric metadata before allocating typed descriptors.
fn validate(document: &Document) -> Result<()> {
    if kind(&document.root()) != ElementKind::Root {
        return Err(ErrorKind::InvalidDefinition.into());
    }
    let mut commands = 0;
    for node in document.nodes() {
        let k = kind(&node);
        if let Some(parent) = node.parent()
            && !allowed(kind(&parent), k)
        {
            return Err(ErrorKind::InvalidDefinition.into());
        }
        if k == ElementKind::Command {
            commands += 1;
        }
        if k == ElementKind::Text {
            let parent = node.parent().map(|p| kind(&p));
            if !matches!(
                parent,
                Some(ElementKind::Unknown | ElementKind::ChoiceProgramText)
            ) && !node
                .expose_text()
                .expect("text node")
                .bytes()
                .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
            {
                return Err(ErrorKind::InvalidDefinition.into());
            }
        }
        describe(&node)?;
    }
    if commands != 1 {
        return Err(ErrorKind::InvalidDefinition.into());
    }
    Ok(())
}
/// Check only direct command keywords; opaque subtrees cannot create parameters in that scope.
/// Temporary indices contain no text, but their allocation is still cumulatively charged (no refund).
fn check_keywords(document: &Document, budget: &mut Budget) -> Result<()> {
    let command = document
        .root()
        .children()
        .find(|n| kind(n) == ElementKind::Command)
        .expect("validated command");
    let count = command
        .children()
        .filter(|n| kind(n) == ElementKind::Parameter)
        .count();
    let bytes = count
        .checked_mul(std::mem::size_of::<usize>())
        .ok_or(ErrorKind::Overflow)?;
    budget.charge(Resource::TotalBytes, bytes)?;
    let mut indices = Vec::new();
    indices
        .try_reserve_exact(count)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    indices.extend(
        command
            .children()
            .filter(|n| kind(n) == ElementKind::Parameter)
            .map(|n| n.index()),
    );
    let keyword = |index| {
        document
            .node(index)
            .expect("validated index")
            .attribute("Kwd")
            .expect("validated keyword")
            .expose_value()
    };
    indices.sort_unstable_by(|a, b| keyword(*a).cmp(keyword(*b)));
    if indices.windows(2).any(|w| keyword(w[0]) == keyword(w[1])) {
        return Err(ErrorKind::InvalidDefinition.into());
    }
    Ok(())
}
/// Parse present known metadata exactly; absence remains absence for later semantic admission.
fn describe(node: &xml::Node<'_>) -> Result<Descriptor> {
    let k = kind(node);
    let mut d = Descriptor {
        kind: k,
        value_type: None,
        length: None,
        minimum: None,
        maximum: None,
        restricted: None,
        ccsid: None,
        uninterpreted_length: false,
    };
    if k == ElementKind::Command {
        super::names::validate_object_name(required(node, "CmdName")?)?;
        let library = required(node, "CmdLib")?;
        // Observed selector spellings: 20261116-native-hostserver-program/03-command-consumers D11/D23.
        if !matches!(library, "__LIBL" | "*CURLIB") {
            super::names::validate_object_name(library)?;
        }
        d.ccsid = number_attribute(node, "CCSID")?;
    }
    if matches!(
        k,
        ElementKind::Parameter | ElementKind::Qualifier | ElementKind::Element
    ) {
        if k == ElementKind::Parameter {
            super::names::validate_object_name(required(node, "Kwd")?)?;
        }
        let t = required(node, "Type")?;
        if t.is_empty() {
            return Err(ErrorKind::InvalidDefinition.into());
        }
        d.value_type = Some(match t {
            "CHAR" => ValueType::Character,
            "NAME" => ValueType::Name,
            "QUAL" => ValueType::Qualified,
            "ELEM" => ValueType::Elements,
            "INT2" => ValueType::Integer2,
            "INT4" => ValueType::Integer4,
            "DEC" => ValueType::Decimal,
            "DATE" => ValueType::Date,
            "PNAME" => ValueType::PathName,
            _ => ValueType::Unknown,
        });
        d.minimum = number_attribute(node, "Min")?;
        d.maximum = number_attribute(node, "Max")?;
        if matches!((d.minimum,d.maximum),(Some(a),Some(b)) if a>b) {
            return Err(ErrorKind::InvalidDefinition.into());
        }
        if let Some(attribute) = node.attribute("Len") {
            match parse_length(attribute.expose_value()) {
                Ok(length) => d.length = Some(length),
                Err(_) if d.value_type == Some(ValueType::Unknown) => d.uninterpreted_length = true,
                Err(error) => return Err(error),
            }
        }
        d.restricted = node
            .attribute("Rstd")
            .map(|a| -> Result<bool> {
                match a.expose_value() {
                    "YES" => Ok(true),
                    "NO" => Ok(false),
                    _ => Err(ErrorKind::InvalidDefinition.into()),
                }
            })
            .transpose()?;
    }
    if k == ElementKind::Value {
        required(node, "Val")?;
    }
    Ok(d)
}
/// Borrow a required exact attribute without allocating or normalizing caller data.
fn required<'a>(node: &xml::Node<'a>, name: &str) -> Result<&'a str> {
    node.attribute(name)
        .map(|a| a.expose_value())
        .ok_or(ErrorKind::InvalidDefinition.into())
}
/// Parse ASCII decimal metadata with checked u32 arithmetic and no float/sign/whitespace admission.
fn number(value: &str) -> Result<u32> {
    if value.is_empty() {
        return Err(ErrorKind::InvalidDefinition.into());
    }
    value.bytes().try_fold(0u32, |n, b| {
        if !b.is_ascii_digit() {
            return Err(ErrorKind::InvalidDefinition.into());
        }
        n.checked_mul(10)
            .and_then(|n| n.checked_add(u32::from(b - b'0')))
            .ok_or(ErrorKind::InvalidDefinition.into())
    })
}
/// Preserve absent numeric attributes instead of synthesizing Source defaults.
fn number_attribute(node: &xml::Node<'_>, name: &str) -> Result<Option<u32>> {
    node.attribute(name)
        .map(|a| number(a.expose_value()))
        .transpose()
}
/// Retain digits.scale syntax independently from any type-specific builder interpretation.
fn parse_length(value: &str) -> Result<Length> {
    let (units, scale) = match value.split_once('.') {
        Some((a, b)) => (number(a)?, Some(number(b)?)),
        None => (number(value)?, None),
    };
    Ok(Length { units, scale })
}
/// Only explicitly modeled values and pure prompt text are classified as interpreted metadata.
fn attribute_role(kind: ElementKind, name: &str) -> AttributeRole {
    use ElementKind::*;
    if name == "Prompt" && matches!(kind, Command | Parameter | Qualifier | Element) {
        return AttributeRole::Informational;
    }
    let known = match kind {
        Command => matches!(name, "CmdName" | "CmdLib" | "CCSID"),
        Parameter => matches!(name, "Kwd" | "Type" | "Min" | "Max" | "Len" | "Rstd"),
        Qualifier | Element => matches!(name, "Type" | "Min" | "Max" | "Len" | "Rstd"),
        Value => matches!(name, "Val" | "MapTo"),
        _ => false,
    };
    if known {
        AttributeRole::Known
    } else {
        AttributeRole::Uninterpreted
    }
}
