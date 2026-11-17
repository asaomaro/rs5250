//! Resolve PCML once, keeping secret spellings in the consumed schema and canonical target arena.
//! Facts: 20261116-native-hostserver-program/04-pcml D8/D9; ACS PcmlDocNode/augmentTree/PcmlProgram.
//! Expanded identity is independent of source identity. Definition headers never leak into alias instances.
use super::{
    DataType, Dimension, ElementKind, OffsetFrom, PcmlNode, PcmlSchema, ReturnValue, Usage,
    parse::integer_token,
};
use crate::{
    program::{
        error::{ErrorKind, Result},
        limits::{Budget, Resource},
        names::validate_object_name,
    },
    secret::SecretBytes,
};
use std::{fmt, ops::Range};
use zeroize::Zeroizing;
const DEPTH: usize = 32;
/// A resolved integer-valued dimension; references are expanded instance indices, never strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Literal(u32),
    Node(usize),
}
/// Origins use an ancestor instance rather than an integer-value edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginBinding {
    Literal(i32),
    Ancestor(usize),
}
/// Dependency roles stay distinct for graph analysis and later layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dependency {
    Value {
        dimension: DimensionKind,
        target: usize,
    },
    Origin {
        ancestor: usize,
    },
    ArrayContext {
        ancestor: usize,
    },
    StructDefinition {
        source_index: usize,
        instance: usize,
    },
}
/// The five integer metadata roles do not share layout semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimensionKind {
    Count,
    Length,
    Ccsid,
    Offset,
    OutputSize,
}
const DIMENSIONS: [DimensionKind; 5] = [
    DimensionKind::Count,
    DimensionKind::Length,
    DimensionKind::Ccsid,
    DimensionKind::Offset,
    DimensionKind::OutputSize,
];
/// Validated VRM tuple; comparisons are component-wise, not guesses about future host levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Vrm {
    pub version: u8,
    pub release: u8,
    pub modification: u8,
}
/// An inverted interval is deliberately empty, not malformed or silently widened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VrmRange {
    pub minimum: Option<Vrm>,
    pub maximum: Option<Vrm>,
}
impl VrmRange {
    /// Apply inclusive conditions, including the empty intersection of incompatible ancestors.
    pub fn contains(self, value: Vrm) -> bool {
        self.minimum.is_none_or(|v| value >= v) && self.maximum.is_none_or(|v| value <= v)
    }
    /// Intersect each ancestor's independent condition without inventing defaults.
    fn intersect(self, other: Self) -> Self {
        Self {
            minimum: match (self.minimum, other.minimum) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            maximum: match (self.maximum, other.maximum) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
        }
    }
}
/// Purpose and library selection are validated without changing the existing public ObjectName grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Program,
    ServiceProgram,
}
/// Selectors are explicit; no IASP, filesystem search or unknown selector fallback exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetLibrary {
    Literal,
    LibraryList,
    Current,
}
struct TargetDescriptor {
    kind: TargetKind,
    library: TargetLibrary,
    name: Range<usize>,
    library_name: Range<usize>,
    epccsid: u32,
}
struct Descriptor {
    source: usize,
    parent: Option<usize>,
    first_child: Option<usize>,
    next_sibling: Option<usize>,
    depth: usize,
    state: VisitState,
    qualified: bool,
    usage: Option<Usage>,
    dimensions: [Option<Binding>; 5],
    origin: Option<OriginBinding>,
    definition: Option<DefinitionLink>,
    dependencies: Range<usize>,
    order: Option<Range<usize>>,
    vrm: VrmRange,
    target: Option<TargetDescriptor>,
}
/// Immutable resolved graph with the sole raw/semantic schema and one erasing canonical target buffer.
pub struct CompiledSchema {
    schema: PcmlSchema,
    nodes: Vec<Descriptor>,
    dependencies: Vec<Dependency>,
    order: Vec<usize>,
    dependency_order: Vec<usize>,
    targets: SecretBytes,
}
impl CompiledSchema {
    /// Resolve all declarations and instances under one cumulative budget before publishing a graph.
    pub fn compile(schema: PcmlSchema, budget: &mut Budget) -> Result<Self> {
        let mut plan = Plan::new(&schema, budget)?;
        plan.augment(&schema, 0, &mut [usize::MAX; DEPTH], 0, budget)?;
        let Plan { mut nodes, .. } = plan;
        let stats = count_plan(&schema, &nodes, budget)?;
        let mut names = indices(stats.nodes, budget)?;
        for (i, n) in nodes.iter().enumerate() {
            if n.qualified {
                names.push(i);
            }
        }
        names.sort_unstable_by(|a, b| {
            instance_key(&schema, &nodes, *a).cmp(instance_key(&schema, &nodes, *b))
        });
        reject_duplicate_keys(&names, |i| instance_key(&schema, &nodes, i))?;
        let mut dependencies = storage::<Dependency>(stats.edges, budget)?;
        let mut order = storage::<usize>(stats.order, budget)?;
        let mut target_owner = budget.bytes(stats.targets)?;
        let mut cursor = 0;
        for i in 0..nodes.len() {
            let source = schema.node(nodes[i].source).expect("source index");
            let mut bindings = [None; 5];
            let mut origin = None;
            let start = dependencies.len();
            // Reading a value also requires its enclosing array's count/index context (child04 D12).
            let mut context = nodes[i].parent;
            while let Some(ancestor) = context {
                if is_array(&schema.node(nodes[ancestor].source).expect("source")) {
                    dependencies.push(Dependency::ArrayContext { ancestor });
                    break;
                }
                context = nodes[ancestor].parent;
            }

            if let Some(index) = nodes[i].definition {
                dependencies.push(Dependency::StructDefinition {
                    source_index: index.source_index,
                    instance: index.instance,
                });
            }
            for (d, dimension) in dimensions(&source).into_iter().enumerate() {
                bindings[d] = match dimension {
                    None => None,
                    Some(Dimension::Literal(n)) => Some(Binding::Literal(n)),
                    Some(Dimension::Reference(name)) => {
                        let target = relative(&schema, &nodes, &names, i, name)
                            .ok_or(ErrorKind::InvalidPcml)?;
                        if schema
                            .node(nodes[target].source)
                            .expect("source")
                            .data_type()
                            != Some(DataType::Int)
                        {
                            return Err(ErrorKind::InvalidPcml.into());
                        }
                        dependencies.push(Dependency::Value {
                            dimension: DIMENSIONS[d],
                            target,
                        });
                        Some(Binding::Node(target))
                    }
                };
            }
            if let Some(from) = source.offset_from() {
                origin = Some(match from {
                    OffsetFrom::Literal(n) => OriginBinding::Literal(n),
                    OffsetFrom::Ancestor(name) => {
                        let ancestor = relative(&schema, &nodes, &names, i, name)
                            .ok_or(ErrorKind::InvalidPcml)?;
                        let mut parent = nodes[i].parent;
                        let mut found = false;
                        while let Some(p) = parent {
                            if p == ancestor {
                                found = true;
                                break;
                            }
                            parent = nodes[p].parent;
                        }
                        if !found {
                            return Err(ErrorKind::InvalidPcml.into());
                        }
                        dependencies.push(Dependency::Origin { ancestor });
                        OriginBinding::Ancestor(ancestor)
                    }
                });
            }
            validate_type(&source, &bindings)?;
            nodes[i].dimensions = bindings;
            nodes[i].origin = origin;
            nodes[i].dependencies = start..dependencies.len();
            if source.kind() == ElementKind::Program {
                if let Some(tokens) = source
                    .expose_attribute("parseorder")
                    .filter(|s| !s.is_empty())
                {
                    let start = order.len();
                    for name in tokens.split(java_separator).filter(|v| !v.is_empty()) {
                        let target = lookup(
                            &names,
                            |n| instance_key(&schema, &nodes, n),
                            instance_key(&schema, &nodes, i).append(name),
                        )
                        .ok_or(ErrorKind::InvalidPcml)?;
                        if nodes[target].parent != Some(i) {
                            return Err(ErrorKind::InvalidPcml.into());
                        }
                        order.push(target);
                    }
                    nodes[i].order = Some(start..order.len());
                }
                let target = parse_target(&source)?;
                let name_start = cursor;
                for b in target.name.bytes() {
                    target_owner[cursor] = b.to_ascii_uppercase();
                    cursor += 1;
                }
                let name = name_start..cursor;
                let library_start = cursor;
                for b in target.library_name.bytes() {
                    target_owner[cursor] = b.to_ascii_uppercase();
                    cursor += 1;
                }
                let library_name = library_start..cursor;
                nodes[i].target = Some(TargetDescriptor {
                    kind: target.kind,
                    library: target.library,
                    name,
                    library_name,
                    epccsid: source.epccsid().unwrap_or(0),
                });
            }
        }
        debug_assert_eq!(dependencies.len(), stats.edges);
        debug_assert_eq!(cursor, stats.targets);
        let dependency_order = topological(&nodes, &dependencies, budget)?;
        Ok(Self {
            schema,
            nodes,
            dependencies,
            order,
            dependency_order,
            targets: SecretBytes::new(std::mem::take(&mut *target_owner)),
        })
    }
    /// Borrow the original parse owner without cloning secret content.
    pub fn schema(&self) -> &PcmlSchema {
        &self.schema
    }
    /// Inspect expanded node count, including typedefs and independently bound instances.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    /// Borrow an expanded identity. Source XML indices are available separately on the view.
    pub fn node(&self, index: usize) -> Option<CompiledNode<'_>> {
        self.nodes.get(index)?;
        Some(CompiledNode { owner: self, index })
    }
    /// Iterate only actual program roots, not struct definitions.
    pub fn programs(&self) -> impl Iterator<Item = CompiledProgram<'_>> {
        self.nodes.iter().enumerate().filter_map(|(i, n)| {
            n.target.as_ref().map(|_| CompiledProgram {
                owner: self,
                index: i,
            })
        })
    }
    /// Inspect a dependency-first order without recursive runtime graph traversal.
    pub fn dependency_order(&self) -> &[usize] {
        &self.dependency_order
    }
}
/// Borrowed instance identity, never an owned name or an automatically formatted secret.
pub struct CompiledNode<'a> {
    owner: &'a CompiledSchema,
    index: usize,
}
impl<'a> CompiledNode<'a> {
    /// Inspect expanded identity, distinct from source identity across repeated typedef uses.
    pub const fn index(&self) -> usize {
        self.index
    }
    /// Borrow original parsed metadata explicitly.
    pub fn source(&self) -> PcmlNode<'a> {
        self.owner
            .schema
            .node(self.descriptor().source)
            .expect("source index")
    }
    /// Keep value-tree affinity private; identical numeric indices in another graph are unrelated.
    pub(super) fn same_owner(&self, other: &CompiledNode<'_>) -> bool {
        std::ptr::eq(self.owner, other.owner)
    }
    /// Offset bases exist only for qualified identities, never unnamed physical ancestors.
    pub(super) fn is_qualified(&self) -> bool {
        self.owner.nodes[self.index].qualified
    }
    /// Borrow a numeric identity from this exact compiled owner without constructing public raw handles.
    pub(super) fn owner_node(&self, index: usize) -> Option<CompiledNode<'a>> {
        self.owner.node(index)
    }
    /// Inspect the original XML node index for diagnostics without content.
    pub fn source_index(&self) -> usize {
        self.descriptor().source
    }
    /// Borrow the instance parent; aliases have their own parent chains.
    pub fn parent(&self) -> Option<Self> {
        self.owner.node(self.descriptor().parent?)
    }
    /// Iterate direct expanded children without descendant leakage or allocation.
    pub fn children(&self) -> Children<'a> {
        Children {
            owner: self.owner,
            next: self.descriptor().first_child,
        }
    }
    /// Preserve unresolved top-level inheritance as None, not inputoutput.
    pub fn effective_usage(&self) -> Option<Usage> {
        self.descriptor().usage
    }
    /// Inspect the resolved value binding for a particular dimensional role.
    pub fn dimension(&self, kind: DimensionKind) -> Option<Binding> {
        self.descriptor().dimensions[DIMENSIONS
            .iter()
            .position(|d| *d == kind)
            .expect("closed dimension")]
    }
    /// Inspect the validated scalar precision, including signed integer and decimal-scale defaults only.
    pub fn effective_precision(&self) -> Option<u32> {
        let source = self.source();
        let specified = source
            .expose_attribute("precision")
            .filter(|s| !s.is_empty())
            .and_then(|_| source.precision());
        match source.data_type() {
            Some(DataType::Int) => {
                specified.or_else(|| match self.dimension(DimensionKind::Length) {
                    Some(Binding::Literal(n)) => Some(n * 8 - 1),
                    _ => None,
                })
            }
            Some(DataType::Packed | DataType::Zoned) => Some(specified.unwrap_or(0)),
            _ => None,
        }
    }
    /// Signedness is established from validated width/precision without parsing init or coercing a value.
    pub fn unsigned_integer(&self) -> Option<bool> {
        if self.source().data_type() != Some(DataType::Int) {
            return None;
        }
        match self.dimension(DimensionKind::Length) {
            Some(Binding::Literal(width)) => Some(self.effective_precision() == Some(width * 8)),
            _ => None,
        }
    }
    /// Inspect the independent ancestor-origin binding.
    pub fn offset_from(&self) -> Option<OriginBinding> {
        self.descriptor().origin
    }
    /// Borrow all outgoing typed dependencies.
    pub fn dependencies(&self) -> &'a [Dependency] {
        &self.owner.dependencies[self.descriptor().dependencies.clone()]
    }
    /// Inspect the inclusive intersection of this node and its instance ancestors.
    pub fn vrm_range(&self) -> VrmRange {
        self.descriptor().vrm
    }
    /// Iterate count-bearing ancestors outermost first, preserving literal zero versus references.
    pub fn array_dimensions(&self) -> ArrayDimensions<'a> {
        let mut indices = [0; DEPTH];
        let mut remaining = 0;
        let mut n = Some(self.index);
        while let Some(i) = n {
            if matches!(
                self.owner.nodes[i].dimensions[0],
                Some(Binding::Node(_) | Binding::Literal(1..=u32::MAX))
            ) {
                indices[remaining] = i;
                remaining += 1;
            }
            n = self.owner.nodes[i].parent;
        }
        ArrayDimensions {
            owner: self.owner,
            indices,
            remaining,
        }
    }
    /// Inspect metadata without returning a self-referential reference.
    fn descriptor(&self) -> &'a Descriptor {
        &self.owner.nodes[self.index]
    }
}
/// A depth-bounded borrowed dimension iterator, independent of total graph node count.
pub struct ArrayDimensions<'a> {
    owner: &'a CompiledSchema,
    indices: [usize; DEPTH],
    remaining: usize,
}
impl<'a> Iterator for ArrayDimensions<'a> {
    type Item = CompiledNode<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        Some(CompiledNode {
            owner: self.owner,
            index: self.indices[self.remaining],
        })
    }
}
/// A program handle carries its compiled owner; future input trees can check affinity without global IDs.
pub struct CompiledProgram<'a> {
    owner: &'a CompiledSchema,
    index: usize,
}
impl<'a> CompiledProgram<'a> {
    /// Borrow the root instance for parameters and identity.
    pub fn node(&self) -> CompiledNode<'a> {
        CompiledNode {
            owner: self.owner,
            index: self.index,
        }
    }
    /// Borrow canonical target metadata; no socket or procedure byte encoding is performed here.
    pub fn target(&self) -> CompiledTarget<'a> {
        CompiledTarget {
            program: CompiledProgram {
                owner: self.owner,
                index: self.index,
            },
        }
    }
    /// Iterate the exact supplied parseorder, including repeats/subsets; absence uses declaration order.
    pub fn parse_order(&self) -> impl Iterator<Item = CompiledNode<'a>> + use<'a> {
        let owner = self.owner;
        let mut explicit = owner.nodes[self.index].order.clone();
        let mut child = owner.nodes[self.index].first_child;
        std::iter::from_fn(move || {
            let index = if let Some(range) = explicit.as_mut() {
                owner.order[range.next()?]
            } else {
                let index = child?;
                child = owner.nodes[index].next_sibling;
                index
            };
            Some(CompiledNode { owner, index })
        })
    }
    /// Check exact owner/program affinity; equal names in another schema do not establish identity.
    pub fn same_program(&self, other: &CompiledProgram<'_>) -> bool {
        std::ptr::eq(self.owner, other.owner) && self.index == other.index
    }
}
/// Explicit borrowed target text is separate from its safe purpose/library enums.
pub struct CompiledTarget<'a> {
    program: CompiledProgram<'a>,
}
impl<'a> CompiledTarget<'a> {
    /// Inspect program versus service purpose.
    pub fn kind(&self) -> TargetKind {
        self.descriptor().kind
    }
    /// Inspect explicit library selection.
    pub fn library(&self) -> TargetLibrary {
        self.descriptor().library
    }
    /// Borrow the canonical ASCII object component.
    pub fn expose_name(&self) -> &'a str {
        std::str::from_utf8(&self.program.owner.targets.expose()[self.descriptor().name.clone()])
            .expect("ASCII")
    }
    /// Borrow a literal canonical library; selector variants return no invented literal name.
    pub fn expose_library(&self) -> Option<&'a str> {
        (self.library() == TargetLibrary::Literal).then(|| {
            std::str::from_utf8(
                &self.program.owner.targets.expose()[self.descriptor().library_name.clone()],
            )
            .expect("ASCII")
        })
    }
    /// Borrow only a nonempty procedure attribute, leaving actual encoding to prepare.
    pub fn expose_entrypoint(&self) -> Option<&'a str> {
        self.program
            .node()
            .source()
            .expose_attribute("entrypoint")
            .filter(|s| !s.is_empty())
    }
    /// Preserve the explicit return convention; no business return value is interpreted here.
    pub fn return_value(&self) -> Option<ReturnValue> {
        self.program.node().source().return_value()
    }
    /// Inspect job-policy zero or an explicit procedure CCSID.
    pub fn epccsid(&self) -> u32 {
        self.descriptor().epccsid
    }
    /// Borrow fixed numeric/range metadata under the graph owner's lifetime.
    fn descriptor(&self) -> &'a TargetDescriptor {
        self.program.owner.nodes[self.program.index]
            .target
            .as_ref()
            .expect("program target")
    }
}
const EMPTY_VRM: VrmRange = VrmRange {
    minimum: None,
    maximum: None,
};
#[derive(Default)]
struct Stats {
    nodes: usize,
    edges: usize,
    order: usize,
    targets: usize,
}
/// Admit typed numeric storage before allocation; even temporary indices remain cumulatively charged.
fn storage<T>(n: usize, budget: &mut Budget) -> Result<Vec<T>> {
    let bytes = n
        .checked_mul(std::mem::size_of::<T>())
        .ok_or(ErrorKind::Overflow)?;
    budget.charge(Resource::TotalBytes, bytes)?;
    let mut out = Vec::new();
    out.try_reserve_exact(n)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    Ok(out)
}
/// Numeric name indices avoid secret string copies and unbudgeted hash-table storage.
fn indices(n: usize, budget: &mut Budget) -> Result<Vec<usize>> {
    storage(n, budget)
}
/// Checked count addition bounds each final metadata arena before its allocation.
fn add(n: &mut usize, value: usize) -> Result<()> {
    *n = n.checked_add(value).ok_or(ErrorKind::Overflow)?;
    Ok(())
}
/// Inspect all dimensional roles without repeating parser interpretation rules.
fn dimensions<'a>(n: &PcmlNode<'a>) -> [Option<Dimension<'a>>; 5] {
    [
        n.count(),
        n.length(),
        n.ccsid(),
        n.offset(),
        n.output_size(),
    ]
}
/// A fixed stack walks borrowed name components; no qualified-name String is ever constructed.
#[derive(Clone)]
struct NameKey<'a> {
    parts: [&'a str; DEPTH + 1],
    start: usize,
    end: usize,
    byte: usize,
}
impl<'a> NameKey<'a> {
    /// Begin with the root's empty qualified name.
    fn empty() -> Self {
        Self {
            parts: [""; DEPTH + 1],
            start: DEPTH,
            end: DEPTH,
            byte: 0,
        }
    }
    /// Prefix a component while following parents from child to root.
    fn prepend(&mut self, part: &'a str) {
        self.start -= 1;
        self.parts[self.start] = part;
    }
    /// Search a literal token under this exact scope, including tokens containing dots.
    fn append(mut self, token: &'a str) -> Self {
        self.parts[self.end] = token;
        self.end += 1;
        self
    }
}
impl Iterator for NameKey<'_> {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        if self.start == self.end {
            return None;
        }
        let bytes = self.parts[self.start].as_bytes();
        if self.byte < bytes.len() {
            let b = bytes[self.byte];
            self.byte += 1;
            return Some(b);
        }
        self.start += 1;
        self.byte = 0;
        if self.start < self.end {
            Some(b'.')
        } else {
            None
        }
    }
}
/// Instance name scopes follow the new parent chain rather than the typedef's original chain.
fn instance_key<'a>(schema: &'a PcmlSchema, nodes: &[Descriptor], index: usize) -> NameKey<'a> {
    if !nodes[index].qualified {
        return NameKey::empty();
    }
    let mut key = NameKey::empty();
    let mut at = Some(index);
    while let Some(i) = at {
        let source = schema.node(nodes[i].source).expect("source");
        if source.kind() == ElementKind::Pcml {
            break;
        }
        key.prepend(source.expose_name().expect("qualified name"));
        at = nodes[i].parent;
    }
    key
}
/// Reject global name ambiguity in sorted numeric indices without storing another copy of a symbol.
fn reject_duplicate_keys<'a>(names: &[usize], key: impl Fn(usize) -> NameKey<'a>) -> Result<()> {
    for pair in names.windows(2) {
        if key(pair[0]).eq(key(pair[1])) {
            return Err(ErrorKind::InvalidPcml.into());
        }
    }
    Ok(())
}
/// Binary search compares borrowed qualified spellings, with no temporary secret text allocation.
fn lookup<'a>(
    names: &[usize],
    key: impl Fn(usize) -> NameKey<'a>,
    wanted: NameKey<'a>,
) -> Option<usize> {
    names
        .binary_search_by(|i| key(*i).cmp(wanted.clone()))
        .ok()
        .map(|i| names[i])
}
/// Integer references search each enclosing scope, including anonymous-scope global-token lookup.
fn relative<'a>(
    schema: &'a PcmlSchema,
    nodes: &[Descriptor],
    names: &[usize],
    index: usize,
    token: &'a str,
) -> Option<usize> {
    let mut parent = nodes[index].parent;
    while let Some(p) = parent {
        let wanted = instance_key(schema, nodes, p).append(token);
        if let Some(found) = lookup(names, |i| instance_key(schema, nodes, i), wanted) {
            return Some(found);
        }
        parent = nodes[p].parent;
    }
    None
}
/// An augmentation state is separate from registration: every cloned sibling is visible before visitation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Pending,
    Visiting,
    Complete,
}
#[derive(Clone, Copy)]
struct DefinitionLink {
    source_index: usize,
    instance: usize,
}
/// Numeric plan storage becomes the final arena; growth is admitted before any allocator call.
struct Plan {
    nodes: Vec<Descriptor>,
    registry: Registry,
}
impl Plan {
    /// Install all original declarations before augmentation, preserving exact forward-reference visibility.
    fn new(schema: &PcmlSchema, budget: &mut Budget) -> Result<Self> {
        let count = schema
            .nodes()
            .filter(|n| n.kind() != ElementKind::Whitespace)
            .count();
        budget.limits().check(Resource::XmlNodes, count)?;
        let mut plan = Self {
            nodes: storage(count, budget)?,
            registry: Registry {
                slots: Vec::new(),
                count: 0,
            },
        };
        plan.original(schema, 0, None, budget)?;
        for i in 0..plan.nodes.len() {
            plan.registry.insert(schema, &plan.nodes, i, budget)?;
        }
        Ok(plan)
    }
    /// Copy only numeric descriptors of the original XML tree, retaining the single schema owner.
    fn original(
        &mut self,
        schema: &PcmlSchema,
        source: usize,
        parent: Option<usize>,
        budget: &mut Budget,
    ) -> Result<usize> {
        let index = self.append(schema, source, parent, None, budget)?;
        let node = schema.node(source).expect("source");
        let mut previous = None;
        for child in node.children() {
            let next = self.original(schema, child.index(), Some(index), budget)?;
            self.link(index, &mut previous, next);
        }
        Ok(index)
    }
    /// Reserve geometrically without hiding the old/new allocation overlap from cumulative TotalBytes.
    fn append(
        &mut self,
        schema: &PcmlSchema,
        source: usize,
        parent: Option<usize>,
        definition: Option<DefinitionLink>,
        budget: &mut Budget,
    ) -> Result<usize> {
        let depth = parent.map_or(1, |p| self.nodes[p].depth + 1);
        budget.limits().check(Resource::XmlDepth, depth)?;
        if depth > DEPTH {
            return Err(ErrorKind::Limit.into());
        }
        let count = self.nodes.len().checked_add(1).ok_or(ErrorKind::Overflow)?;
        budget.limits().check(Resource::XmlNodes, count)?;
        if self.nodes.len() == self.nodes.capacity() {
            let capacity = self
                .nodes
                .capacity()
                .max(1)
                .checked_mul(2)
                .ok_or(ErrorKind::Overflow)?
                .min(budget.limits().get(Resource::XmlNodes));
            let bytes = capacity
                .checked_mul(std::mem::size_of::<Descriptor>())
                .ok_or(ErrorKind::Overflow)?;
            budget.charge(Resource::TotalBytes, bytes)?;
            self.nodes
                .try_reserve_exact(capacity - self.nodes.len())
                .map_err(|_| ErrorKind::AllocationFailed)?;
        }
        let parsed = schema.node(source).expect("source");
        let inherited = parent.and_then(|p| self.nodes[p].usage);
        let usage = match parsed.usage() {
            None | Some(Usage::Inherit) => inherited,
            value => value,
        };
        let vrm = parent
            .map_or(EMPTY_VRM, |p| self.nodes[p].vrm)
            .intersect(VrmRange {
                minimum: vrm_attribute(&parsed, "minvrm")?,
                maximum: vrm_attribute(&parsed, "maxvrm")?,
            });
        let qualified = parsed.kind() != ElementKind::Pcml
            && parsed.expose_name().is_some_and(|n| !n.is_empty())
            && parent.is_none_or(|p| {
                self.nodes[p].qualified
                    || schema.node(self.nodes[p].source).expect("source").kind()
                        == ElementKind::Pcml
            });
        let index = self.nodes.len();
        self.nodes.push(Descriptor {
            source,
            parent,
            first_child: None,
            next_sibling: None,
            depth,
            state: VisitState::Pending,
            qualified,
            usage,
            dimensions: [None; 5],
            origin: None,
            definition,
            dependencies: 0..0,
            order: None,
            vrm,
            target: None,
        });
        Ok(index)
    }
    /// Link stable indices, allowing appended clone subtrees without renumbering prior identities.
    fn link(&mut self, parent: usize, previous: &mut Option<usize>, child: usize) {
        if let Some(p) = *previous {
            self.nodes[p].next_sibling = Some(child);
        } else {
            self.nodes[parent].first_child = Some(child);
        }
        *previous = Some(child);
    }
    /// Clone the current numeric subtree snapshot, including already expanded DataStruct children.
    fn clone_tree(
        &mut self,
        schema: &PcmlSchema,
        template: usize,
        parent: usize,
        budget: &mut Budget,
    ) -> Result<usize> {
        let source = self.nodes[template].source;
        let definition = self.nodes[template].definition;
        let index = self.append(schema, source, Some(parent), definition, budget)?;
        self.registry.insert(schema, &self.nodes, index, budget)?;
        let mut child = self.nodes[template].first_child;
        let mut previous = None;
        while let Some(c) = child {
            let next = self.nodes[c].next_sibling;
            let cloned = self.clone_tree(schema, c, index, budget)?;
            self.link(index, &mut previous, cloned);
            child = next;
        }
        Ok(index)
    }
    /// Resolve an alias once; all cloned descendants are registered before any child is augmented (D13).
    fn augment(
        &mut self,
        schema: &PcmlSchema,
        index: usize,
        active: &mut [usize; DEPTH],
        used: usize,
        budget: &mut Budget,
    ) -> Result<()> {
        if self.nodes[index].state == VisitState::Complete {
            return Ok(());
        }
        if self.nodes[index].state == VisitState::Visiting {
            return Err(ErrorKind::InvalidPcml.into());
        }
        self.nodes[index].state = VisitState::Visiting;
        let parsed = schema.node(self.nodes[index].source).expect("source");
        let mut active_len = used;
        if parsed.data_type() == Some(DataType::Struct) && self.nodes[index].first_child.is_none() {
            let token = parsed
                .expose_attribute("struct")
                .filter(|s| !s.is_empty())
                .ok_or(ErrorKind::InvalidPcml)?;
            let target = self
                .registry
                .find(schema, &self.nodes, token)
                .ok_or(ErrorKind::InvalidPcml)?;
            if schema
                .node(self.nodes[target].source)
                .expect("source")
                .kind()
                != ElementKind::Struct
            {
                return Err(ErrorKind::InvalidPcml.into());
            }
            if used >= DEPTH {
                return Err(ErrorKind::Limit.into());
            }
            if active[..used].contains(&target) {
                return Err(ErrorKind::InvalidPcml.into());
            }
            let mut parent = Some(index);
            while let Some(p) = parent {
                if p == target {
                    return Err(ErrorKind::InvalidPcml.into());
                }
                parent = self.nodes[p].parent;
            }
            active[used] = target;
            active_len += 1;
            self.nodes[index].definition = Some(DefinitionLink {
                source_index: self.nodes[target].source,
                instance: target,
            });
            let mut child = self.nodes[target].first_child;
            let mut previous = None;
            while let Some(c) = child {
                let next = self.nodes[c].next_sibling;
                let cloned = self.clone_tree(schema, c, index, budget)?;
                self.link(index, &mut previous, cloned);
                child = next;
            }
        }
        let mut child = self.nodes[index].first_child;
        while let Some(c) = child {
            let next = self.nodes[c].next_sibling;
            self.augment(schema, c, active, active_len, budget)?;
            child = next;
        }
        self.nodes[index].state = VisitState::Complete;
        Ok(())
    }
}
/// A bounded open-addressed table stores numeric identities only, with no copies of qualified secrets.
struct Registry {
    slots: Vec<Option<usize>>,
    count: usize,
}
impl Registry {
    /// Hash borrowed bytes only for internal lookup; no digest or key escapes this owner.
    fn hash(key: NameKey<'_>) -> usize {
        let mut h = 0xcbf29ce484222325u64;
        for b in key {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
        h as usize
    }
    /// Lookup exact registered names, independent of whether their nodes have been augmented yet.
    fn find(&self, schema: &PcmlSchema, nodes: &[Descriptor], token: &str) -> Option<usize> {
        if self.slots.is_empty() {
            return None;
        }
        let key = NameKey::empty().append(token);
        let mut at = Self::hash(key.clone()) & (self.slots.len() - 1);
        loop {
            let i = self.slots[at]?;
            if instance_key(schema, nodes, i).eq(key.clone()) {
                return Some(i);
            }
            at = (at + 1) & (self.slots.len() - 1);
        }
    }
    /// Register original or cloned names after bounded table growth; anonymous qnames never enter the table.
    fn insert(
        &mut self,
        schema: &PcmlSchema,
        nodes: &[Descriptor],
        index: usize,
        budget: &mut Budget,
    ) -> Result<()> {
        if !nodes[index].qualified {
            return Ok(());
        }
        if self.count.checked_add(1).ok_or(ErrorKind::Overflow)? > self.slots.len() / 2 {
            let size = self
                .slots
                .len()
                .max(2)
                .checked_mul(2)
                .ok_or(ErrorKind::Overflow)?;
            let mut slots = storage::<Option<usize>>(size, budget)?;
            slots.resize(size, None);
            for old in self.slots.iter().flatten() {
                Self::place(&mut slots, schema, nodes, *old)?;
            }
            self.slots = slots;
        }
        Self::place(&mut self.slots, schema, nodes, index)?;
        self.count += 1;
        Ok(())
    }
    /// Insert into a half-empty table and reject ambiguity without overwriting an existing declaration.
    fn place(
        slots: &mut [Option<usize>],
        schema: &PcmlSchema,
        nodes: &[Descriptor],
        index: usize,
    ) -> Result<()> {
        let key = instance_key(schema, nodes, index);
        let mut at = Self::hash(key.clone()) & (slots.len() - 1);
        loop {
            match slots[at] {
                None => {
                    slots[at] = Some(index);
                    return Ok(());
                }
                Some(i) => {
                    if instance_key(schema, nodes, i).eq(key.clone()) {
                        return Err(ErrorKind::InvalidPcml.into());
                    }
                }
            }
            at = (at + 1) & (slots.len() - 1);
        }
    }
}
/// Count final edge/order/target arenas from the single resolved numeric plan, never by rerunning augmentation.
fn count_plan(schema: &PcmlSchema, nodes: &[Descriptor], budget: &Budget) -> Result<Stats> {
    let mut stats = Stats {
        nodes: nodes.len(),
        ..Stats::default()
    };
    for (i, node) in nodes.iter().enumerate() {
        let source = schema.node(node.source).expect("source");
        let mut edges = usize::from(node.definition.is_some());
        for dimension in dimensions(&source) {
            edges += usize::from(matches!(dimension, Some(Dimension::Reference(_))));
        }
        edges += usize::from(matches!(
            source.offset_from(),
            Some(OffsetFrom::Ancestor(_))
        ));
        let mut parent = nodes[i].parent;
        while let Some(p) = parent {
            if is_array(&schema.node(nodes[p].source).expect("source")) {
                edges += 1;
                break;
            }
            parent = nodes[p].parent;
        }
        add(&mut stats.edges, edges)?;
        if source.kind() == ElementKind::Program {
            let target = parse_target(&source)?;
            add(
                &mut stats.targets,
                target
                    .name
                    .len()
                    .checked_add(target.library_name.len())
                    .ok_or(ErrorKind::Overflow)?,
            )?;
            if let Some(tokens) = source
                .expose_attribute("parseorder")
                .filter(|s| !s.is_empty())
            {
                add(
                    &mut stats.order,
                    tokens
                        .split(java_separator)
                        .filter(|s| !s.is_empty())
                        .count(),
                )?;
            }
        }
        budget.limits().check(
            Resource::ReferenceEdges,
            stats
                .edges
                .checked_add(stats.order)
                .ok_or(ErrorKind::Overflow)?,
        )?;
    }
    Ok(stats)
}
/// Linked child traversal avoids scans over unrelated original or appended clone nodes.
pub struct Children<'a> {
    owner: &'a CompiledSchema,
    next: Option<usize>,
}
impl<'a> Iterator for Children<'a> {
    type Item = CompiledNode<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        let index = self.next?;
        self.next = self.owner.nodes[index].next_sibling;
        Some(CompiledNode {
            owner: self.owner,
            index,
        })
    }
}

/// Parse blank VRM as no condition, then use the same Java-compatible integer alphabet as dimensions.
fn vrm_attribute(node: &PcmlNode<'_>, name: &str) -> Result<Option<Vrm>> {
    let Some(value) = node.expose_attribute(name).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let value = value.strip_prefix('V').ok_or(ErrorKind::InvalidPcml)?;
    let (version, tail) = value.split_once('R').ok_or(ErrorKind::InvalidPcml)?;
    let (release, modification) = tail.split_once('M').ok_or(ErrorKind::InvalidPcml)?;
    let component = |s: &str| {
        integer_token(s)
            .and_then(|v| u8::try_from(v).ok())
            .ok_or(ErrorKind::InvalidPcml)
    };
    let version = component(version)?;
    if version == 0 {
        return Err(ErrorKind::InvalidPcml.into());
    }
    Ok(Some(Vrm {
        version,
        release: component(release)?,
        modification: component(modification)?,
    }))
}
/// Java StringTokenizer's default separators are narrower than Unicode whitespace.
fn java_separator(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{000c}')
}
struct BorrowedTarget<'a> {
    kind: TargetKind,
    library: TargetLibrary,
    library_name: &'a str,
    name: &'a str,
}
/// Admit the supported QSYS path forms; canonicalization is emitted directly into the budgeted erasing arena.
fn parse_target<'a>(source: &PcmlNode<'a>) -> Result<BorrowedTarget<'a>> {
    let (name, library_name, kind, library) = if let Some(path) = source.expose_attribute("path") {
        if path.is_empty() {
            return Err(ErrorKind::InvalidPcml.into());
        }
        let prefix = path.get(..10).ok_or(ErrorKind::Unsupported)?;
        if !prefix.eq_ignore_ascii_case("/QSYS.LIB/") {
            return Err(ErrorKind::Unsupported.into());
        }
        let tail = &path[10..];
        let (library, object) = match tail.split_once('/') {
            Some((library, object)) => {
                let library = strip_suffix_ascii(library, ".LIB").ok_or(ErrorKind::Unsupported)?;
                if library.eq_ignore_ascii_case("QSYS") {
                    return Err(ErrorKind::Unsupported.into());
                }
                (library, object)
            }
            None => ("QSYS", tail),
        };
        if object.contains('/') {
            return Err(ErrorKind::Unsupported.into());
        }
        let (object, kind) = if let Some(name) = strip_suffix_ascii(object, ".PGM") {
            (name, TargetKind::Program)
        } else if let Some(name) = strip_suffix_ascii(object, ".SRVPGM") {
            (name, TargetKind::ServiceProgram)
        } else {
            return Err(ErrorKind::Unsupported.into());
        };
        let selection = if library.eq_ignore_ascii_case("%LIBL%") {
            TargetLibrary::LibraryList
        } else if library.eq_ignore_ascii_case("%CURLIB%") {
            TargetLibrary::Current
        } else {
            if library.contains('%') {
                return Err(ErrorKind::Unsupported.into());
            }
            TargetLibrary::Literal
        };
        if selection == TargetLibrary::Literal {
            canonical_component(library)?;
        }
        (
            object,
            if selection == TargetLibrary::Literal {
                library
            } else {
                ""
            },
            kind,
            selection,
        )
    } else {
        (
            source.expose_name().expect("required name"),
            "QSYS",
            TargetKind::Program,
            TargetLibrary::Literal,
        )
    };
    canonical_component(name)?;
    let entry = source
        .expose_attribute("entrypoint")
        .filter(|s| !s.is_empty());
    match kind {
        TargetKind::Program => {
            if entry.is_some() || source.return_value().is_some() {
                return Err(ErrorKind::InvalidPcml.into());
            }
        }
        TargetKind::ServiceProgram => {
            if entry.is_none() {
                return Err(ErrorKind::InvalidPcml.into());
            }
            if source.children().count() > 7 {
                return Err(ErrorKind::UnsupportedCapability.into());
            }
        }
    }
    Ok(BorrowedTarget {
        kind,
        library,
        library_name,
        name,
    })
}
/// Case-insensitive suffix matching changes only the PCML path's own lexical domain.
fn strip_suffix_ascii<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let end = text.len().checked_sub(suffix.len())?;
    text.get(end..)?
        .eq_ignore_ascii_case(suffix)
        .then(|| &text[..end])
}
/// At most ten canonical ASCII bytes are held in a stack erasing owner; no ordinary temporary String exists.
fn canonical_component(value: &str) -> Result<()> {
    if value.len() > 10 || !value.is_ascii() {
        return Err(ErrorKind::InvalidName.into());
    }
    let mut upper = Zeroizing::new([0u8; 10]);
    for (a, b) in upper.iter_mut().zip(value.bytes()) {
        *a = b.to_ascii_uppercase();
    }
    validate_object_name(std::str::from_utf8(&upper[..value.len()]).expect("ASCII"))
}
/// Check type-specific static width/precision without supplying a missing dynamic value or coercing init.
fn validate_type(source: &PcmlNode<'_>, dimensions: &[Option<Binding>; 5]) -> Result<()> {
    let Some(kind) = source.data_type() else {
        return Ok(());
    };
    // A scalar init cannot describe struct fields, even empty (20261116-native-hostserver-program/04-pcml D20).
    if kind == DataType::Struct && source.expose_attribute("init").is_some() {
        return Err(ErrorKind::InvalidPcml.into());
    }
    if kind != DataType::Struct
        && source
            .expose_attribute("struct")
            .is_some_and(|s| !s.is_empty())
    {
        return Err(ErrorKind::InvalidPcml.into());
    }
    if kind == DataType::Struct
        && source
            .expose_attribute("length")
            .is_some_and(|s| !s.is_empty())
    {
        return Err(ErrorKind::InvalidPcml.into());
    }
    if matches!(dimensions[2],Some(Binding::Literal(n)) if n>65535) {
        return Err(ErrorKind::InvalidPcml.into());
    }
    if matches!(kind, DataType::Char | DataType::Byte)
        && matches!(dimensions[1],Some(Binding::Literal(n)) if n>0x00ff_eff0)
    {
        return Err(ErrorKind::InvalidPcml.into());
    }

    let precision = source
        .expose_attribute("precision")
        .filter(|s| !s.is_empty())
        .map(|_| source.precision().expect("numeric precision"));
    let literal = match dimensions[1] {
        Some(Binding::Literal(n)) => Some(n),
        Some(Binding::Node(_)) => {
            if !matches!(kind, DataType::Char | DataType::Byte) {
                return Err(ErrorKind::InvalidPcml.into());
            }
            None
        }
        None => None,
    };
    match kind {
        DataType::Int => {
            let width = literal.ok_or(ErrorKind::InvalidPcml)?;
            let allowed = match width {
                2 => [15, 16],
                4 => [31, 32],
                8 => [63, 64],
                _ => return Err(ErrorKind::InvalidPcml.into()),
            };
            if precision.is_some_and(|p| !allowed.contains(&p)) {
                return Err(ErrorKind::InvalidPcml.into());
            }
        }
        DataType::Float => {
            if !matches!(literal, Some(4 | 8)) || precision.is_some() {
                return Err(ErrorKind::InvalidPcml.into());
            }
        }
        DataType::Packed | DataType::Zoned => {
            let digits = literal.ok_or(ErrorKind::InvalidPcml)?;
            if !(1..=31).contains(&digits) || precision.is_some_and(|s| s > digits) {
                return Err(ErrorKind::InvalidPcml.into());
            }
        }
        DataType::Char | DataType::Byte => {
            if dimensions[1].is_none() || precision.is_some() {
                return Err(ErrorKind::InvalidPcml.into());
            }
        }
        DataType::Struct => {
            if precision.is_some() {
                return Err(ErrorKind::InvalidPcml.into());
            }
        }
    }
    Ok(())
}
/// Kahn ordering uses budgeted reverse links and an explicit queue, so long dependency chains never recurse.
fn topological(
    nodes: &[Descriptor],
    edges: &[Dependency],
    budget: &mut Budget,
) -> Result<Vec<usize>> {
    let mut degrees = storage::<usize>(nodes.len(), budget)?;
    degrees.resize(nodes.len(), 0);
    let mut heads = storage::<Option<usize>>(nodes.len(), budget)?;
    heads.resize(nodes.len(), None);
    let mut next = storage::<Option<usize>>(edges.len(), budget)?;
    next.resize(edges.len(), None);
    for (i, node) in nodes.iter().enumerate() {
        for e in node.dependencies.clone() {
            if let Some(target) = dependency_target(edges[e]) {
                degrees[i] += 1;
                next[e] = heads[target];
                heads[target] = Some(e);
            }
        }
    }
    let mut order = storage::<usize>(nodes.len(), budget)?;
    for (i, n) in degrees.iter().enumerate() {
        if *n == 0 {
            order.push(i);
        }
    }
    let mut cursor = 0;
    while cursor < order.len() {
        let node = order[cursor];
        cursor += 1;
        let mut edge = heads[node];
        while let Some(e) = edge {
            // Each edge belongs to exactly one descriptor range. Binary partition avoids a scan per edge.
            let dependent = nodes.partition_point(|n| n.dependencies.end <= e);
            degrees[dependent] -= 1;
            if degrees[dependent] == 0 {
                order.push(dependent);
            }
            edge = next[e];
        }
    }
    if order.len() != nodes.len() {
        return Err(ErrorKind::InvalidPcml.into());
    }
    Ok(order)
}
macro_rules! redacted{($($ty:ty),+)=>{$(impl fmt::Debug for $ty{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("CompiledPCML { redacted }")}}impl fmt::Display for $ty{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("CompiledPCML { redacted }")}})+};}
redacted!(
    CompiledSchema,
    CompiledNode<'_>,
    CompiledProgram<'_>,
    CompiledTarget<'_>,
    ArrayDimensions<'_>,
    Children<'_>
);

/// Array context is evaluated before adding the node's own index; only enclosing arrays create this edge.
fn is_array(node: &PcmlNode<'_>) -> bool {
    matches!(
        node.count(),
        Some(Dimension::Reference(_) | Dimension::Literal(1..=u32::MAX))
    )
}
/// Only value and implicit array-context dependencies participate in value readiness ordering.
fn dependency_target(edge: Dependency) -> Option<usize> {
    match edge {
        Dependency::Value { target, .. } => Some(target),
        Dependency::ArrayContext { ancestor } => Some(ancestor),
        _ => None,
    }
}
