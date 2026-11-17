//! Bounded UTF8 XML syntax and semantic values, independent of CDML/PCML grammar.
//! Ownership: 20261116-native-hostserver-program architecture XML/values/graph, child03 D1/D3/D5.
//! Raw bytes are preserved; semantic values apply XML 1.0 EOL/CDATA-attribute normalization.
//! Native raw/arena/value allocations are budgeted and values erased. quick-xml's internal tag copies,
//! its allocator, caller copies and OS/register copies are outside the erasure/allocation guarantee.
use super::{
    error::{ErrorKind, Result},
    limits::{Budget, ProgramLimits, Resource},
};
use crate::secret::SecretBytes;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::{fmt, ops::Range};
use zeroize::Zeroizing;
const MAX_DEPTH: usize = 32;
const MAX_ATTRIBUTES: usize = 64;
/// Arena nodes preserve text/ref event boundaries; whitespace inside the root is not trimmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Element,
    Text,
}
struct NodeDescriptor {
    kind: NodeKind,
    has_lexical_content: bool,
    parent: Option<usize>,
    subtree_end: usize,
    name: Range<usize>,
    attributes: Range<usize>,
    value: Range<usize>,
    raw: Range<usize>,
}
struct AttributeDescriptor {
    name: Range<usize>,
    raw_value: Range<usize>,
    value: Range<usize>,
}
struct Storage {
    nodes: Vec<NodeDescriptor>,
    attributes: Vec<AttributeDescriptor>,
    values: Zeroizing<Vec<u8>>,
}
/// One raw owner and one expanded-value owner; arena entries contain indices/ranges, not self references.
pub struct Document {
    raw: SecretBytes,
    nodes: Vec<NodeDescriptor>,
    attributes: Vec<AttributeDescriptor>,
    values: SecretBytes,
}
impl Document {
    /// Consume an erasing owner, validate/count all syntax and dimensions, then reserve and emit exactly once.
    /// XML-specific bounds are per document/element; TotalBytes is cumulative retained storage in this budget.
    pub fn parse(raw: SecretBytes, budget: &mut Budget) -> Result<Self> {
        let stats = Self::admit(raw.expose(), raw.capacity(), budget)?;
        Self::emit(raw, stats, budget.limits())
    }
    /// Copy a borrowed reply region only after syntax/count and the entire retained cost were admitted.
    #[cfg(any(feature = "client", test))]
    pub(crate) fn parse_copy(raw: &[u8], budget: &mut Budget) -> Result<Self> {
        let stats = Self::admit(raw, raw.len(), budget)?;
        let mut owner = Zeroizing::new(Vec::new());
        owner
            .try_reserve_exact(raw.len())
            .map_err(|_| ErrorKind::AllocationFailed)?;
        owner.extend_from_slice(raw);
        Self::emit(
            SecretBytes::new(std::mem::take(&mut *owner)),
            stats,
            budget.limits(),
        )
    }
    /// Share syntax, dimension and full-cost admission; owned input and borrowed-copy input pay once.
    /// Logical XML bytes use len; owned spare capacity remains retained, while a borrowed copy reserves len (child04 D3).
    fn admit(raw: &[u8], retained_capacity: usize, budget: &mut Budget) -> Result<Stats> {
        budget.limits().check(Resource::XmlBytes, raw.len())?;
        let source = std::str::from_utf8(raw).map_err(|_| ErrorKind::InvalidXml)?;
        if !source.chars().all(xml_char) {
            return Err(ErrorKind::InvalidXml.into());
        }
        let stats = scan(source, budget.limits(), None)?;
        let metadata = stats
            .nodes
            .checked_mul(std::mem::size_of::<NodeDescriptor>())
            .and_then(|v| {
                stats
                    .attributes
                    .checked_mul(std::mem::size_of::<AttributeDescriptor>())
                    .and_then(|a| v.checked_add(a))
            })
            .ok_or(ErrorKind::Overflow)?;
        let cost = retained_capacity
            .checked_add(metadata)
            .and_then(|v| v.checked_add(stats.expanded))
            .ok_or(ErrorKind::Overflow)?;
        budget.charge(Resource::TotalBytes, cost)?;
        Ok(stats)
    }
    /// Reserve/emit the same arenas for either already owned or admitted-copy raw input.
    fn emit(raw: SecretBytes, stats: Stats, limits: &ProgramLimits) -> Result<Self> {
        let source = std::str::from_utf8(raw.expose()).expect("admitted UTF8");
        let mut storage = Storage {
            nodes: Vec::new(),
            attributes: Vec::new(),
            values: Zeroizing::new(Vec::new()),
        };
        storage
            .nodes
            .try_reserve_exact(stats.nodes)
            .map_err(|_| ErrorKind::AllocationFailed)?;
        storage
            .attributes
            .try_reserve_exact(stats.attributes)
            .map_err(|_| ErrorKind::AllocationFailed)?;
        storage
            .values
            .try_reserve_exact(stats.expanded)
            .map_err(|_| ErrorKind::AllocationFailed)?;
        storage.values.resize(stats.expanded, 0);
        scan(source, limits, Some(&mut storage))?;
        Ok(Self {
            raw,
            nodes: storage.nodes,
            attributes: storage.attributes,
            values: SecretBytes::new(std::mem::take(&mut *storage.values)),
        })
    }
    /// Borrow the complete original XML explicitly, including ignored comments and declaration.
    pub fn expose_raw(&self) -> &[u8] {
        self.raw.expose()
    }
    /// Inspect arena count without exposing tag or value contents.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    /// Inspect total stored attributes; per-element admission remains separate.
    pub fn attribute_count(&self) -> usize {
        self.attributes.len()
    }
    /// Inspect total UTF8 semantic-value bytes without formatting them.
    pub fn expanded_value_bytes(&self) -> usize {
        self.values.len()
    }
    /// Borrow the single validated root element.
    pub fn root(&self) -> Node<'_> {
        Node {
            document: self,
            index: 0,
        }
    }
    /// Borrow an arena node through a checked index.
    pub fn node(&self, index: usize) -> Option<Node<'_>> {
        self.nodes.get(index)?;
        Some(Node {
            document: self,
            index,
        })
    }
    /// Iterate nodes in input order without allocating content copies.
    pub fn nodes(&self) -> Nodes<'_> {
        Nodes {
            document: self,
            next: 0,
            end: self.nodes.len(),
            parent: None,
        }
    }
}
/// A borrowed arena node never owns or automatically formats identifiers or values.
pub struct Node<'a> {
    document: &'a Document,
    index: usize,
}
impl<'a> Node<'a> {
    /// Inspect a stable arena index for later fixed-grammar compilation.
    pub const fn index(&self) -> usize {
        self.index
    }
    /// Distinguish element from semantic text/ref nodes.
    pub fn kind(&self) -> NodeKind {
        self.document.nodes[self.index].kind
    }
    /// Borrow the original QName, leaving namespace meaning to the grammar consumer.
    pub fn expose_name(&self) -> Option<&'a str> {
        let n = &self.document.nodes[self.index];
        if n.kind != NodeKind::Element {
            return None;
        }
        Some(raw_str(self.document, &n.name))
    }
    /// Borrow normalized/unescaped UTF8 text only for a text/ref node.
    pub fn expose_text(&self) -> Option<&'a str> {
        let n = &self.document.nodes[self.index];
        if n.kind != NodeKind::Text {
            return None;
        }
        Some(value_str(self.document, &n.value))
    }
    /// Borrow this complete raw element or text/reference spelling explicitly.
    pub fn expose_raw(&self) -> &'a [u8] {
        &self.document.raw.expose()[self.document.nodes[self.index].raw.clone()]
    }
    /// Inspect raw offsets without returning an owned string.
    pub fn raw_range(&self) -> Range<usize> {
        self.document.nodes[self.index].raw.clone()
    }
    /// EMPTY consumers must see ignored comments as content, without reparsing or copying the raw tag.
    pub fn has_lexical_content(&self) -> Option<bool> {
        let node = &self.document.nodes[self.index];
        (node.kind == NodeKind::Element).then_some(node.has_lexical_content)
    }
    /// Borrow the already resolved parent index.
    pub fn parent(&self) -> Option<Node<'a>> {
        self.document.node(self.document.nodes[self.index].parent?)
    }
    /// Iterate immediate children while skipping descendant subtrees as independent arena entries.
    pub fn children(&self) -> Nodes<'a> {
        Nodes {
            document: self.document,
            next: self.index + 1,
            end: self.document.nodes[self.index].subtree_end,
            parent: Some(self.index),
        }
    }
    /// Borrow this element's attributes in input order.
    pub fn attributes(&self) -> Attributes<'a> {
        let range = self.document.nodes[self.index].attributes.clone();
        Attributes {
            document: self.document,
            next: range.start,
            end: range.end,
        }
    }
    /// Look up an exact raw QName without case folding or namespace guessing.
    pub fn attribute(&self, name: &str) -> Option<Attribute<'a>> {
        self.attributes().find(|a| a.expose_name() == name)
    }
}
/// Explicit borrowed attribute content keeps raw spelling and XML-semantic value separate.
pub struct Attribute<'a> {
    document: &'a Document,
    index: usize,
}
impl<'a> Attribute<'a> {
    /// Borrow a validated raw QName.
    pub fn expose_name(&self) -> &'a str {
        raw_str(self.document, &self.document.attributes[self.index].name)
    }
    /// Borrow the XML1.0 CDATA-normalized, unescaped value without trimming or collapsing spaces.
    pub fn expose_value(&self) -> &'a str {
        value_str(self.document, &self.document.attributes[self.index].value)
    }
    /// Borrow the undecoded value spelling without its surrounding quotes.
    pub fn expose_raw_value(&self) -> &'a [u8] {
        &self.document.raw.expose()[self.document.attributes[self.index].raw_value.clone()]
    }
}
/// Flat or parent-filtered traversal borrows only the document owner.
pub struct Nodes<'a> {
    document: &'a Document,
    next: usize,
    end: usize,
    parent: Option<usize>,
}
impl Nodes<'_> {
    /// Share direct-parent selection for both ends of the remaining arena range.
    fn matches_parent(&self, index: usize) -> bool {
        self.parent.is_none() || self.document.nodes[index].parent == self.parent
    }
}
impl<'a> Iterator for Nodes<'a> {
    type Item = Node<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        while self.next < self.end {
            let index = self.next;
            self.next += 1;
            if self.matches_parent(index) {
                return Some(Node {
                    document: self.document,
                    index,
                });
            }
        }
        None
    }
}
/// Reverse traversal uses the same remaining range and direct-parent filter as forward traversal.
impl DoubleEndedIterator for Nodes<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        while self.next < self.end {
            self.end -= 1;
            let index = self.end;
            if self.matches_parent(index) {
                return Some(Node {
                    document: self.document,
                    index,
                });
            }
        }
        None
    }
}
/// Attribute traversal exposes no implicit formatting of its underlying document.
pub struct Attributes<'a> {
    document: &'a Document,
    next: usize,
    end: usize,
}
impl<'a> Iterator for Attributes<'a> {
    type Item = Attribute<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end {
            return None;
        }
        let index = self.next;
        self.next += 1;
        Some(Attribute {
            document: self.document,
            index,
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end - self.next;
        (n, Some(n))
    }
}
impl ExactSizeIterator for Attributes<'_> {}
macro_rules! redacted{($($name:ty),*)=>{$(impl fmt::Debug for $name{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($name)," { redacted }"))}}impl fmt::Display for $name{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($name)," { redacted }"))}})*};}
redacted!(Document, Node<'_>, Attribute<'_>, Nodes<'_>, Attributes<'_>);
/// All stored raw ranges were admitted against the UTF8 owner before publication.
fn raw_str<'a>(document: &'a Document, range: &Range<usize>) -> &'a str {
    std::str::from_utf8(&document.raw.expose()[range.clone()]).expect("validated XML UTF8 range")
}
/// The native value walker emits UTF8 from complete scalars only.
fn value_str<'a>(document: &'a Document, range: &Range<usize>) -> &'a str {
    std::str::from_utf8(&document.values.expose()[range.clone()])
        .expect("validated semantic UTF8 range")
}
#[derive(Default)]
struct Stats {
    nodes: usize,
    attributes: usize,
    expanded: usize,
}
struct Open {
    index: usize,
    name: Range<usize>,
}
/// Share all syntax, normalization and count decisions between validation and exact arena emission.
fn scan(source: &str, limits: &ProgramLimits, mut storage: Option<&mut Storage>) -> Result<Stats> {
    // quick-xml removes an initial UTF8 BOM without adding it to buffer_position; raw ranges include it.
    let bom_bytes = if source.starts_with('\u{FEFF}') {
        3usize
    } else {
        0
    };
    let mut reader = Reader::from_str(source);
    reader.config_mut().check_comments = true;
    reader.config_mut().check_end_names = true;
    reader.config_mut().allow_unmatched_ends = false;
    let mut stack: [Option<Open>; MAX_DEPTH] = std::array::from_fn(|_| None);
    let mut depth = 0usize;
    let mut seen_root = false;
    let mut declaration = false;
    let mut stats = Stats::default();
    loop {
        let event = reader.read_event().map_err(|_| ErrorKind::InvalidXml)?;
        let end = usize::try_from(reader.buffer_position())
            .map_err(|_| ErrorKind::Overflow)?
            .checked_add(bom_bytes)
            .ok_or(ErrorKind::Overflow)?;
        match event {
            Event::Start(e) | Event::Empty(e) => {
                // The event's borrowed spelling distinguishes an empty element without expanding it in quick-xml.
                let name = e.name().into_inner();
                validate_name(name)?;
                let name_range = raw_range(source, name)?;
                let start = name_range
                    .start
                    .checked_sub(1)
                    .ok_or(ErrorKind::InvalidXml)?;
                let empty = source
                    .get(start..end)
                    .ok_or(ErrorKind::InvalidXml)?
                    .ends_with("/>");
                if depth == 0 {
                    if seen_root {
                        return Err(ErrorKind::InvalidXml.into());
                    }
                    seen_root = true;
                }
                let next_depth = depth.checked_add(1).ok_or(ErrorKind::Overflow)?;
                limits.check(Resource::XmlDepth, next_depth)?;
                if next_depth > MAX_DEPTH {
                    return Err(ErrorKind::Limit.into());
                }
                let index = new_node(&mut stats, limits)?;
                let parent = if depth == 0 {
                    None
                } else {
                    Some(stack[depth - 1].as_ref().expect("open parent").index)
                };
                let attr_start = stats.attributes;
                let mut keys: [Range<usize>; MAX_ATTRIBUTES] = std::array::from_fn(|_| 0..0);
                let mut attribute_count = 0usize;
                for attribute in e.attributes().with_checks(false) {
                    let attribute = attribute.map_err(|_| ErrorKind::InvalidXml)?;
                    let key = attribute.key.into_inner();
                    validate_name(key)?;
                    let key_range = raw_range(source, key)?;
                    attribute_separator(source, key_range.start)?;
                    attribute_count = attribute_count.checked_add(1).ok_or(ErrorKind::Overflow)?;
                    limits.check(Resource::XmlAttributes, attribute_count)?;
                    if attribute_count > MAX_ATTRIBUTES {
                        return Err(ErrorKind::Limit.into());
                    }
                    if keys[..attribute_count - 1]
                        .iter()
                        .any(|r| &source[r.clone()] == key)
                    {
                        return Err(ErrorKind::InvalidXml.into());
                    }
                    keys[attribute_count - 1] = key_range.clone();
                    let raw_value = attribute.value.as_ref();
                    let raw_value_range = raw_range(source, raw_value)?;
                    let value_range = store_value(
                        raw_value,
                        Context::Attribute,
                        &mut stats,
                        limits,
                        &mut storage,
                    )?;
                    if let Some(out) = storage.as_deref_mut() {
                        out.attributes.push(AttributeDescriptor {
                            name: key_range,
                            raw_value: raw_value_range,
                            value: value_range,
                        });
                    }
                    stats.attributes =
                        stats.attributes.checked_add(1).ok_or(ErrorKind::Overflow)?;
                }
                if let Some(out) = storage.as_deref_mut() {
                    out.nodes.push(NodeDescriptor {
                        kind: NodeKind::Element,
                        has_lexical_content: false,
                        parent,
                        subtree_end: index + 1,
                        name: name_range.clone(),
                        attributes: attr_start..stats.attributes,
                        value: 0..0,
                        raw: start..end,
                    });
                }
                if !empty {
                    stack[depth] = Some(Open {
                        index,
                        name: name_range,
                    });
                    depth = next_depth;
                }
            }
            Event::End(e) => {
                if depth == 0 {
                    return Err(ErrorKind::InvalidXml.into());
                }
                let name = e.name().into_inner();
                validate_name(name)?;
                let open = stack[depth - 1].take().expect("open element");
                if &source[open.name] != name {
                    return Err(ErrorKind::InvalidXml.into());
                }
                depth -= 1;
                if let Some(out) = storage.as_deref_mut() {
                    let close_start = raw_range(source, name)?
                        .start
                        .checked_sub(2)
                        .ok_or(ErrorKind::InvalidXml)?;
                    let node = &mut out.nodes[open.index];
                    node.has_lexical_content = close_start > node.raw.end;
                    node.raw.end = end;
                    node.subtree_end = stats.nodes;
                }
            }
            Event::Text(e) => {
                let text = e.as_ref();
                if depth == 0 {
                    if !text.chars().all(xml_space) {
                        return Err(ErrorKind::InvalidXml.into());
                    }
                    continue;
                }
                if text.is_empty() {
                    continue;
                }
                if text.contains("]]>") {
                    return Err(ErrorKind::InvalidXml.into());
                }
                let index = new_node(&mut stats, limits)?;
                let value = store_value(text, Context::Text, &mut stats, limits, &mut storage)?;
                if let Some(out) = storage.as_deref_mut() {
                    out.nodes.push(NodeDescriptor {
                        kind: NodeKind::Text,
                        has_lexical_content: false,
                        parent: Some(stack[depth - 1].as_ref().expect("text parent").index),
                        subtree_end: index + 1,
                        name: 0..0,
                        attributes: 0..0,
                        value,
                        raw: raw_range(source, text)?,
                    });
                }
            }
            Event::GeneralRef(e) => {
                if depth == 0 {
                    return Err(ErrorKind::InvalidXml.into());
                }
                let name = e.as_ref();
                let index = new_node(&mut stats, limits)?;
                let value =
                    store_value(name, Context::Reference, &mut stats, limits, &mut storage)?;
                let content = raw_range(source, name)?;
                let start = content.start.checked_sub(1).ok_or(ErrorKind::InvalidXml)?;
                let stop = content.end.checked_add(1).ok_or(ErrorKind::Overflow)?;
                if source.get(start..stop).is_none() {
                    return Err(ErrorKind::InvalidXml.into());
                }
                if let Some(out) = storage.as_deref_mut() {
                    out.nodes.push(NodeDescriptor {
                        kind: NodeKind::Text,
                        has_lexical_content: false,
                        parent: Some(stack[depth - 1].as_ref().expect("reference parent").index),
                        subtree_end: index + 1,
                        name: 0..0,
                        attributes: 0..0,
                        value,
                        raw: start..stop,
                    });
                }
            }
            Event::Decl(e) => {
                let expected = if source.starts_with('\u{FEFF}') { 5 } else { 2 };
                if declaration || raw_range(source, e.as_ref())?.start != expected {
                    return Err(ErrorKind::InvalidXml.into());
                }
                declaration = true;
                check_declaration(e.as_ref())?;
            }
            Event::Comment(_) => {}
            Event::CData(_) | Event::PI(_) | Event::DocType(_) => {
                return Err(ErrorKind::UnsupportedXml.into());
            }
            Event::Eof => break,
        }
    }
    if !seen_root || depth != 0 {
        return Err(ErrorKind::InvalidXml.into());
    }
    Ok(stats)
}
/// Reject borrowed-parser owned/foreign slices rather than retaining a pointer into a temporary allocation.
fn raw_range(source: &str, value: &str) -> Result<Range<usize>> {
    let start = (value.as_ptr() as usize)
        .checked_sub(source.as_ptr() as usize)
        .ok_or(ErrorKind::InvalidXml)?;
    let end = start.checked_add(value.len()).ok_or(ErrorKind::Overflow)?;
    source.get(start..end).ok_or(ErrorKind::InvalidXml)?;
    Ok(start..end)
}
/// Count held element/text entries before either pass can grow an arena.
fn new_node(stats: &mut Stats, limits: &ProgramLimits) -> Result<usize> {
    let index = stats.nodes;
    stats.nodes = stats.nodes.checked_add(1).ok_or(ErrorKind::Overflow)?;
    limits.check(Resource::XmlNodes, stats.nodes)?;
    Ok(index)
}
#[derive(Clone, Copy)]
enum Context {
    Attribute,
    Text,
    Reference,
}
/// Count one semantic value completely, then emit to its preallocated arena range with the same walker.
fn store_value(
    raw: &str,
    context: Context,
    stats: &mut Stats,
    limits: &ProgramLimits,
    storage: &mut Option<&mut Storage>,
) -> Result<Range<usize>> {
    let start = stats.expanded;
    let length = walk_value(raw, context, |_| {})?;
    let end = start.checked_add(length).ok_or(ErrorKind::Overflow)?;
    limits.check(Resource::ExpandedValueBytes, end)?;
    if let Some(out) = storage.as_deref_mut() {
        let mut at = start;
        walk_value(raw, context, |bytes| {
            out.values[at..at + bytes.len()].copy_from_slice(bytes);
            at += bytes.len();
        })?;
    }
    stats.expanded = end;
    Ok(start..end)
}
/// Normalize literal EOLs/attribute whitespace while keeping reference-derived control whitespace literal.
fn walk_value(raw: &str, context: Context, mut emit: impl FnMut(&[u8])) -> Result<usize> {
    if matches!(context, Context::Reference) {
        let c = reference(raw)?;
        let mut bytes = Zeroizing::new([0; 4]);
        let value = c.encode_utf8(&mut *bytes);
        emit(value.as_bytes());
        return Ok(value.len());
    }
    let mut at = 0usize;
    let mut length = 0usize;
    while at < raw.len() {
        let tail = &raw[at..];
        let mut consumed = tail.chars().next().expect("nonempty UTF8").len_utf8();
        let mut c = tail.chars().next().expect("nonempty UTF8");
        if c == '&' {
            let stop = tail.find(';').ok_or(ErrorKind::InvalidXml)?;
            c = reference(&tail[1..stop])?;
            consumed = stop + 1;
        } else {
            if matches!(context, Context::Attribute) && c == '<' {
                return Err(ErrorKind::InvalidXml.into());
            }
            if c == '\r' {
                if tail.as_bytes().get(1) == Some(&b'\n') {
                    consumed = 2
                }
                c = if matches!(context, Context::Attribute) {
                    ' '
                } else {
                    '\n'
                };
            } else if matches!(context, Context::Attribute) && (c == '\n' || c == '\t') {
                c = ' ';
            }
        }
        if !xml_char(c) {
            return Err(ErrorKind::InvalidXml.into());
        }
        let mut bytes = Zeroizing::new([0; 4]);
        let value = c.encode_utf8(&mut *bytes);
        length = length.checked_add(value.len()).ok_or(ErrorKind::Overflow)?;
        emit(value.as_bytes());
        at += consumed;
    }
    Ok(length)
}
/// Decode only XML predefined and scalar numeric references; no custom entity table or recursive expansion exists.
fn reference(name: &str) -> Result<char> {
    let c = match name {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "apos" => '\'',
        "quot" => '"',
        _ => {
            let (digits, radix) = if let Some(value) = name.strip_prefix("#x") {
                (value, 16u32)
            } else if let Some(value) = name.strip_prefix('#') {
                (value, 10)
            } else {
                return Err(ErrorKind::InvalidXml.into());
            };
            if digits.is_empty() {
                return Err(ErrorKind::InvalidXml.into());
            }
            let mut number = 0u32;
            for c in digits.chars() {
                let digit = c
                    .to_digit(radix)
                    .filter(|_| c.is_ascii())
                    .ok_or(ErrorKind::InvalidXml)?;
                number = number
                    .checked_mul(radix)
                    .and_then(|n| n.checked_add(digit))
                    .ok_or(ErrorKind::InvalidXml)?;
            }
            char::from_u32(number).ok_or(ErrorKind::InvalidXml)?
        }
    };
    if !xml_char(c) {
        return Err(ErrorKind::InvalidXml.into());
    }
    Ok(c)
}
/// Admit XML1.0 character values, including NEL; forbidden C0/surrogate/FFFE/FFFF never reach decoded storage.
fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r')
        || matches!(c as u32,0x20..=0xD7FF|0xE000..=0xFFFD|0x10000..=0x10FFFF)
}
/// Only XML's four literal whitespace characters are legal outside the document element.
fn xml_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}
/// Check XML1.0 Name syntax without treating QName namespace semantics as known consumer grammar.
fn validate_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    if !chars.next().is_some_and(name_start) || !chars.all(|c| {
        name_start(c)
            || matches!(c,'-'|'.'|'0'..='9'|'\u{B7}'|'\u{300}'..='\u{36F}'|'\u{203F}'..='\u{2040}')
    }) {
        return Err(ErrorKind::InvalidXml.into());
    }
    Ok(())
}
/// Unicode XML names are retained without case folding, normalization or ASCII-only grammar assumptions.
fn name_start(c: char) -> bool {
    matches!(c,':'|'_'|'A'..='Z'|'a'..='z')
        || matches!(c as u32,0xC0..=0xD6|0xD8..=0xF6|0xF8..=0x2FF|0x370..=0x37D|0x37F..=0x1FFF|0x200C..=0x200D|0x2070..=0x218F|0x2C00..=0x2FEF|0x3001..=0xD7FF|0xF900..=0xFDCF|0xFDF0..=0xFFFD|0x10000..=0xEFFFF)
}
/// Accept only a first XML1.0 UTF8 declaration with known ordered pseudo-attributes.
fn check_declaration(raw: &str) -> Result<()> {
    let declaration = BytesStart::from_content(raw, 3);
    let mut seen = 0usize;
    let mut encoding = false;
    let mut standalone = false;
    for attribute in declaration.attributes().with_checks(false) {
        let attribute = attribute.map_err(|_| ErrorKind::InvalidXml)?;
        let key = attribute.key.into_inner();
        attribute_separator(raw, raw_range(raw, key)?.start)?;
        let value = attribute.value.as_ref();
        match key {
            "version" if seen == 0 => {
                if value != "1.0" {
                    return Err(ErrorKind::UnsupportedXml.into());
                }
            }
            "encoding" if seen > 0 && !encoding && !standalone => {
                if !value.eq_ignore_ascii_case("UTF-8") {
                    return Err(ErrorKind::UnsupportedXml.into());
                }
                encoding = true;
            }
            "standalone" if seen > 0 && !standalone => {
                if value != "yes" && value != "no" {
                    return Err(ErrorKind::InvalidXml.into());
                }
                standalone = true;
            }
            _ => return Err(ErrorKind::InvalidXml.into()),
        }
        seen += 1;
    }
    if seen == 0 {
        return Err(ErrorKind::InvalidXml.into());
    }
    Ok(())
}

/// quick-xml's low-level attribute iterator is permissive here; XML requires a separator before every key.
fn attribute_separator(source: &str, start: usize) -> Result<()> {
    let previous = start
        .checked_sub(1)
        .and_then(|i| source.as_bytes().get(i))
        .copied();
    if !matches!(previous, Some(b' ' | b'\t' | b'\r' | b'\n')) {
        return Err(ErrorKind::InvalidXml.into());
    }
    Ok(())
}

#[cfg(test)]
mod copy_tests {
    use super::*;
    #[test]
    fn borrowed_copy_uses_the_owned_parser_cost_once_and_keeps_independent_raw_storage() {
        let raw = b"<R a='private&amp;value'>text</R>";
        let mut owned_budget = Budget::new(ProgramLimits::default());
        let owned = Document::parse(SecretBytes::new(raw.to_vec()), &mut owned_budget).unwrap();
        let cost = owned_budget.used(Resource::TotalBytes);
        let mut copied_budget = Budget::new(ProgramLimits::default());
        let copied = Document::parse_copy(raw, &mut copied_budget).unwrap();
        assert_eq!(copied_budget.used(Resource::TotalBytes), cost);
        assert!(copied.expose_raw() == owned.expose_raw());
        assert_ne!(copied.expose_raw().as_ptr(), raw.as_ptr());
        assert!(copied.root().attribute("a").unwrap().expose_value() == "private&value");
        let mut limited = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::TotalBytes, cost - 1)
                .unwrap(),
        );
        assert_eq!(
            Document::parse_copy(raw, &mut limited).unwrap_err().kind(),
            ErrorKind::Limit
        );
        assert_eq!(limited.used(Resource::TotalBytes), 0);
    }
}
