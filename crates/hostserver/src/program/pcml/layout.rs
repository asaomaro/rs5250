//! PCML input planning shares resolved numeric bindings, strict scalar owners and the existing wire/service plans.
//! Source sizing/selection facts: 20261116-native-hostserver-program/04-pcml D20/D23/D24.
//! Capacity includes nested out-of-VRM declarations; serialization does not. Positive outputsize is whole-node.
//! All work is pre-lease. Init allocations and capacity/count/emit traversal instances are cumulatively charged.
//! Each whole loop count is admitted before iteration, including zero-byte struct elements; no pass refunds work.
use super::{
    Binding, CompiledNode, CompiledProgram, DataType, Dependency, DimensionKind, ElementKind,
    InputKind, InputNode, InputValues, PassBy, ReturnValue, ScalarCodec, TargetKind, TargetLibrary,
    Usage,
};
use crate::{
    program::{
        HostCapabilities, Parameter, PassMode,
        error::{ErrorKind, Result},
        limits::{Budget, Resource},
        names::{
            Library, ObjectName, ProcedureName, ProgramName, QualifiedObject, ServiceProgramName,
        },
        service::{self, ServiceOptions, ServiceReplyPlan, ServiceReturn},
        values::Value,
        wire::{self, BindableRequest, MessageOption, ReplyPlan},
    },
    secret::SecretBytes,
};
use std::{fmt, ops::Range};
use zeroize::{Zeroize, Zeroizing};
const DEPTH: usize = 32;
const EMPTY: usize = usize::MAX;
/// The prepared terminal uses an existing owner; no alternate socket, framing or service ABI exists here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmlReplyKind {
    Program,
    ServiceProgram,
}
/// Numeric argument mapping survives VRM selection and the service wrapper's seven-prefix arguments.
pub struct ArgumentLayout {
    node: usize,
    argument: usize,
    wire_argument: usize,
    input_length: usize,
    output_capacity: usize,
}
impl ArgumentLayout {
    /// Inspect expanded schema identity, independent of filtered wire argument order.
    pub const fn node_index(&self) -> usize {
        self.node
    }
    /// Inspect logical user argument order after direct-child VRM selection.
    pub const fn argument_index(&self) -> usize {
        self.argument
    }
    /// Inspect the actual program record index, including service ABI prefixes.
    pub const fn wire_argument_index(&self) -> usize {
        self.wire_argument
    }
    /// Inspect actual sequential input bytes; outputsize never pads this region.
    pub const fn input_length(&self) -> usize {
        self.input_length
    }
    /// Inspect requested output capacity, which can exceed input and active result widths.
    pub const fn output_capacity(&self) -> usize {
        self.output_capacity
    }
}
enum TerminalPlan {
    Program(ReplyPlan),
    Service(ServiceReplyPlan),
}
/// No caller Value/tree/text is retained; only the schema and necessary checked integer/index facts survive.
pub struct PcmlReplyPlan<'s> {
    program: CompiledProgram<'s>,
    capabilities: HostCapabilities,
    terminal: TerminalPlan,
    arguments: Vec<ArgumentLayout>,
    integers: Snapshots,
}
impl<'s> PcmlReplyPlan<'s> {
    /// Borrow the unchanged program affinity handle for later result layout.
    pub fn program(&self) -> &CompiledProgram<'s> {
        &self.program
    }
    /// Inspect host metadata used by both input and eventual output evaluation.
    pub const fn capabilities(&self) -> HostCapabilities {
        self.capabilities
    }
    /// Inspect the existing terminal family without decoding or claiming completion.
    pub fn kind(&self) -> PcmlReplyKind {
        match self.terminal {
            TerminalPlan::Program(_) => PcmlReplyKind::Program,
            TerminalPlan::Service(_) => PcmlReplyKind::ServiceProgram,
        }
    }
    /// Borrow the ordinary plan for the existing raw terminal decoder.
    pub fn program_reply_plan(&self) -> &ReplyPlan {
        match &self.terminal {
            TerminalPlan::Program(p) => p,
            TerminalPlan::Service(p) => p.program_reply_plan(),
        }
    }
    /// Borrow the service wrapper expectations only when this is a service call.
    pub fn service_reply_plan(&self) -> Option<&ServiceReplyPlan> {
        match &self.terminal {
            TerminalPlan::Program(_) => None,
            TerminalPlan::Service(p) => Some(p),
        }
    }
    /// Borrow the exact filtered direct-argument mappings.
    pub fn arguments(&self) -> &[ArgumentLayout] {
        &self.arguments
    }
    /// Explicitly borrow only integer facts needed by references, never arbitrary scalar payloads.
    pub fn input_integers(&self) -> InputIntegers<'_> {
        InputIntegers {
            owner: &self.integers,
            next: 0,
        }
    }
}
/// A single existing frame and a complete future-reply plan, with no new bind-time allocation.
pub struct PreparedPcml<'s> {
    frame: BindableRequest,
    reply: PcmlReplyPlan<'s>,
}
impl<'s> PreparedPcml<'s> {
    /// Inspect final frame admission before taking a transport lease.
    pub fn frame_len(&self) -> usize {
        self.frame.frame_len()
    }
    /// Borrow immutable reply expectations before moving the bindable frame.
    pub fn reply_plan(&self) -> &PcmlReplyPlan<'s> {
        &self.reply
    }
    /// Move metadata outside the lease factory and transfer the one bindable frame without cloning.
    pub fn into_parts(self) -> (PcmlReplyPlan<'s>, BindableRequest) {
        (self.reply, self.frame)
    }
}
/// Resolve every input and capacity before publishing one program/service request; original input owners drop here.
pub fn prepare<'s>(
    program: CompiledProgram<'s>,
    inputs: InputValues<'s>,
    capabilities: HostCapabilities,
    messages: MessageOption,
    budget: &mut Budget,
) -> Result<PreparedPcml<'s>> {
    if !program.same_program(inputs.program()) {
        return Err(ErrorKind::InvalidValue.into());
    }
    inputs.readmit(budget)?;
    let target_kind = program.target().kind();
    let count = program
        .node()
        .children()
        .filter(|n| supported(n, capabilities.version))
        .count();
    budget.limits().check(Resource::Arguments, count)?;
    let mut parameters = arena::<Parameter>(count, budget)?;
    let mut modes = arena::<PassMode>(count, budget)?;
    let mut arguments = arena::<ArgumentLayout>(count, budget)?;
    let mut resolver = Resolver::new(program.node(), &inputs, capabilities, budget)?;
    resolver.validate_static_inits(&program.node())?;
    for node in program.node().children() {
        if !supported(&node, capabilities.version) {
            continue;
        }
        let usage = match node.effective_usage() {
            Some(Usage::Input) => Usage::Input,
            Some(Usage::Output) => Usage::Output,
            Some(Usage::InputOutput) => Usage::InputOutput,
            _ => return Err(ErrorKind::Unsupported.into()),
        };
        if usage == Usage::Output && inputs.get(&node)?.is_some() {
            return Err(ErrorKind::InvalidValue.into());
        }
        let mode = match node.source().pass_by() {
            Some(PassBy::Value) => {
                if target_kind != TargetKind::ServiceProgram {
                    return Err(ErrorKind::Unsupported.into());
                }
                PassMode::Value32
            }
            _ => PassMode::Reference,
        };
        let mut visits = 0;
        let reserve = resolver.capacity(&node, &mut [0; DEPTH], 0, &mut visits)?;
        let output = if usage == Usage::Input { 0 } else { reserve };
        if usage != Usage::Input && output == 0 {
            return Err(ErrorKind::Unsupported.into());
        }
        let input = if usage == Usage::Output {
            None
        } else {
            let mut visits = 0;
            let length = resolver.input(&node, &mut [0; DEPTH], 0, &mut visits, None)?;
            let mut bytes = resolver.budget.bytes(length)?;
            let mut visits = 0;
            let written =
                resolver.input(&node, &mut [0; DEPTH], 0, &mut visits, Some(&mut bytes))?;
            debug_assert_eq!(length, written);
            Some(SecretBytes::new(std::mem::take(&mut *bytes)))
        };
        let input_length = input.as_ref().map_or(0, SecretBytes::len);
        let parameter = match usage {
            Usage::Input => Parameter::input(input.expect("input usage")),
            Usage::Output => Parameter::output(output)?,
            Usage::InputOutput => Parameter::input_output(input.expect("inout usage"), output)?,
            Usage::Inherit => unreachable!("resolved usage"),
        };
        if mode == PassMode::Value32 && (usage != Usage::Input || input_length != 4) {
            return Err(ErrorKind::InvalidPassMode.into());
        }
        let argument = parameters.len();
        arguments.push(ArgumentLayout {
            node: node.index(),
            argument,
            wire_argument: argument
                + if target_kind == TargetKind::ServiceProgram {
                    7
                } else {
                    0
                },
            input_length,
            output_capacity: output,
        });
        modes.push(mode);
        parameters.push(parameter);
    }
    let integers = resolver.finish();
    // Neither the resolver nor the reply plan borrows caller input. Erase it before the final wire producer.
    drop(inputs);
    let target = program.target();
    let library = match target.library() {
        TargetLibrary::Literal => {
            let name = target.expose_library().expect("literal library");
            budget.charge(Resource::TotalBytes, name.len())?;
            Library::Name(ObjectName::new(name)?)
        }
        TargetLibrary::LibraryList => Library::LibraryList,
        TargetLibrary::Current => Library::Current,
    };
    budget.charge(Resource::TotalBytes, target.expose_name().len())?;
    let object = QualifiedObject::new(library, ObjectName::new(target.expose_name())?);
    let (terminal, frame) = match target_kind {
        TargetKind::Program => {
            let (reply, frame) = wire::prepare_program(
                ProgramName::new(object),
                parameters,
                capabilities,
                messages,
                budget,
            )?
            .into_parts();
            (TerminalPlan::Program(reply), frame)
        }
        TargetKind::ServiceProgram => {
            let ccsid = match target.epccsid() {
                0 => 37,
                ccsid => ccsid,
            };
            let procedure = ProcedureName::new(
                target.expose_entrypoint().expect("compiled procedure"),
                ccsid,
                budget,
            )?;
            let returns = match target.return_value() {
                None | Some(ReturnValue::Void) => ServiceReturn::Void,
                Some(ReturnValue::Integer) => ServiceReturn::IntegerWithErrno,
            };
            let (reply, frame) = service::prepare_service(
                ServiceProgramName::new(object),
                procedure,
                parameters,
                &modes,
                capabilities,
                ServiceOptions {
                    returns,
                    align: false,
                    messages,
                },
                budget,
            )?
            .into_parts();
            (TerminalPlan::Service(reply), frame)
        }
    };
    Ok(PreparedPcml {
        frame,
        reply: PcmlReplyPlan {
            program,
            capabilities,
            terminal,
            arguments,
            integers,
        },
    })
}
struct Provided<'v> {
    node: usize,
    indices: Range<usize>,
    value: &'v Value,
}
struct ArrayShape {
    node: usize,
    indices: Range<usize>,
    count: usize,
}
struct InputIndex<'v> {
    scalars: Vec<Provided<'v>>,
    arrays: Vec<ArrayShape>,
    indices: Zeroizing<Vec<usize>>,
}
impl<'v> InputIndex<'v> {
    /// Index caller values by numeric instance and positional array context, with no name lookup or value copies.
    fn new(inputs: &'v InputValues<'_>, budget: &mut Budget) -> Result<Self> {
        let mut index = Self {
            scalars: Vec::new(),
            arrays: Vec::new(),
            indices: Zeroizing::new(Vec::new()),
        };
        for root in inputs.roots() {
            index.walk(root, &mut [0; DEPTH], 0, budget)?;
        }
        let contexts = &index.indices;
        index.scalars.sort_unstable_by(|a, b| {
            a.node
                .cmp(&b.node)
                .then_with(|| contexts[a.indices.clone()].cmp(&contexts[b.indices.clone()]))
        });
        index.arrays.sort_unstable_by(|a, b| {
            a.node
                .cmp(&b.node)
                .then_with(|| contexts[a.indices.clone()].cmp(&contexts[b.indices.clone()]))
        });
        Ok(index)
    }
    /// A supplied array container adds one positional index before walking each element payload.
    fn walk(
        &mut self,
        input: InputNode<'v, '_>,
        context: &mut [usize; DEPTH],
        depth: usize,
        budget: &mut Budget,
    ) -> Result<()> {
        budget.charge(Resource::ArrayElements, 1)?;
        if input.kind() == InputKind::Array {
            let range = append_secret(&mut self.indices, &context[..depth], budget)?;
            let count = input.children().count();
            push(
                &mut self.arrays,
                ArrayShape {
                    node: input.source().index(),
                    indices: range,
                    count,
                },
                budget,
            )?;
            if depth == DEPTH {
                return Err(ErrorKind::Limit.into());
            }
            for (i, element) in input.children().enumerate() {
                context[depth] = i;
                self.walk(element, context, depth + 1, budget)?;
            }
        } else if let Some(value) = input.value() {
            let indices = append_secret(&mut self.indices, &context[..depth], budget)?;
            push(
                &mut self.scalars,
                Provided {
                    node: input.source().index(),
                    indices,
                    value,
                },
                budget,
            )?;
        } else {
            for child in input.children() {
                self.walk(child, context, depth, budget)?;
            }
        }
        Ok(())
    }
    /// Binary lookup uses the target's own index prefix, not caller ancestor identity.
    fn scalar(&self, node: usize, indices: &[usize]) -> Option<&'v Value> {
        self.scalars
            .binary_search_by(|a| {
                a.node
                    .cmp(&node)
                    .then_with(|| self.indices[a.indices.clone()].cmp(indices))
            })
            .ok()
            .map(|i| self.scalars[i].value)
    }
    /// Compare actual caller container shape with the resolved count without requiring omitted containers.
    fn array_count(&self, node: usize, indices: &[usize]) -> Option<usize> {
        self.arrays
            .binary_search_by(|a| {
                a.node
                    .cmp(&node)
                    .then_with(|| self.indices[a.indices.clone()].cmp(indices))
            })
            .ok()
            .map(|i| self.arrays[i].count)
    }
}
struct Snapshot {
    node: usize,
    indices: Range<usize>,
    value: usize,
}
struct Snapshots {
    entries: Vec<Snapshot>,
    indices: Zeroizing<Vec<usize>>,
    values: Zeroizing<Vec<i128>>,
    slots: Vec<usize>,
}
impl Snapshots {
    /// Empty caches allocate nothing; secret numeric values/actual index contexts have erasing owners.
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            indices: Zeroizing::new(Vec::new()),
            values: Zeroizing::new(Vec::new()),
            slots: Vec::new(),
        }
    }
    /// Hash numeric metadata only, with no exported digest or secret-derived formatting.
    fn hash(node: usize, indices: &[usize]) -> usize {
        let mut h = node.wrapping_add(0x9e3779b9);
        for i in indices {
            h = h.wrapping_mul(16777619) ^ i;
        }
        h
    }
    /// Find a previously retained lossless input integer, never a synthetic default value.
    fn get(&self, node: usize, indices: &[usize]) -> Option<i128> {
        if self.slots.is_empty() {
            return None;
        }
        let mut at = Self::hash(node, indices) & (self.slots.len() - 1);
        loop {
            let i = self.slots[at];
            if i == EMPTY {
                return None;
            }
            let entry = &self.entries[i];
            if entry.node == node && self.indices[entry.indices.clone()] == *indices {
                return Some(self.values[entry.value]);
            }
            at = (at + 1) & (self.slots.len() - 1);
        }
    }
    /// Preserve one necessary lossless integer/context pair; growth includes full overlapping allocations.
    fn insert(
        &mut self,
        node: usize,
        indices: &[usize],
        value: i128,
        budget: &mut Budget,
    ) -> Result<()> {
        if self.get(node, indices).is_some() {
            return Ok(());
        }
        if self
            .entries
            .len()
            .checked_add(1)
            .ok_or(ErrorKind::Overflow)?
            > self.slots.len() / 2
        {
            let size = self
                .slots
                .len()
                .max(2)
                .checked_mul(2)
                .ok_or(ErrorKind::Overflow)?;
            let mut slots = arena::<usize>(size, budget)?;
            slots.resize(size, EMPTY);
            for (i, e) in self.entries.iter().enumerate() {
                let mut at = Self::hash(e.node, &self.indices[e.indices.clone()]) & (size - 1);
                while slots[at] != EMPTY {
                    at = (at + 1) & (size - 1);
                }
                slots[at] = i;
            }
            self.slots = slots;
        }
        let range = append_secret(&mut self.indices, indices, budget)?;
        let value_index = self.values.len();
        append_secret(&mut self.values, &[value], budget)?;
        let index = self.entries.len();
        push(
            &mut self.entries,
            Snapshot {
                node,
                indices: range,
                value: value_index,
            },
            budget,
        )?;
        let mut at = Self::hash(node, indices) & (self.slots.len() - 1);
        while self.slots[at] != EMPTY {
            at = (at + 1) & (self.slots.len() - 1);
        }
        self.slots[at] = index;
        Ok(())
    }
}
/// Explicit view of a required lossless integer; implicit formatting never reveals its value or index context.
pub struct InputInteger<'a> {
    owner: &'a Snapshots,
    index: usize,
}
impl InputInteger<'_> {
    /// Inspect the expanded target identity without a name copy.
    pub fn node_index(&self) -> usize {
        self.owner.entries[self.index].node
    }
    /// Borrow the exact leading target-index prefix used during input evaluation.
    pub fn indices(&self) -> &[usize] {
        &self.owner.indices[self.owner.entries[self.index].indices.clone()]
    }
    /// Explicitly inspect the lossless native signed/unsigned integer value; dimensional checks occur when a binding is evaluated.
    pub fn value(&self) -> i128 {
        self.owner.values[self.owner.entries[self.index].value]
    }
}
/// Borrow snapshots without creating another numeric secret owner.
pub struct InputIntegers<'a> {
    owner: &'a Snapshots,
    next: usize,
}
impl<'a> Iterator for InputIntegers<'a> {
    type Item = InputInteger<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.next == self.owner.entries.len() {
            return None;
        }
        let index = self.next;
        self.next += 1;
        Some(InputInteger {
            owner: self.owner,
            index,
        })
    }
}
struct Resolver<'v, 's, 'b> {
    anchor: CompiledNode<'s>,
    index: InputIndex<'v>,
    caps: HostCapabilities,
    snapshots: Snapshots,
    needed: Vec<usize>,
    budget: &'b mut Budget,
}
impl<'v, 's, 'b> Resolver<'v, 's, 'b> {
    /// Index provided values once; snapshot only integer reference targets, preserving their entire native domain.
    fn new(
        anchor: CompiledNode<'s>,
        inputs: &'v InputValues<'s>,
        caps: HostCapabilities,
        budget: &'b mut Budget,
    ) -> Result<Self> {
        let index = InputIndex::new(inputs, budget)?;
        let mut needed = Vec::new();
        collect_needed(&anchor, caps.version, &mut needed, budget)?;
        needed.sort_unstable();
        needed.dedup();
        let mut snapshots = Snapshots::new();
        for scalar in &index.scalars {
            if needed.binary_search(&scalar.node).is_ok()
                && let Some(value) = integer(scalar.value)
            {
                snapshots.insert(
                    scalar.node,
                    &index.indices[scalar.indices.clone()],
                    value,
                    budget,
                )?;
            }
        }
        Ok(Self {
            anchor,
            index,
            caps,
            snapshots,
            needed,
            budget,
        })
    }
    /// Move only required input-number/context owners into the reply plan; discard all borrowed caller views.
    fn finish(self) -> Snapshots {
        self.snapshots
    }
    /// Checked dimensional interpretation is separate from the lossless snapshot needed for deferred output offsets.
    fn number(
        &mut self,
        node: &CompiledNode<'s>,
        role: DimensionKind,
        indices: &[usize],
        default: Option<usize>,
    ) -> Result<usize> {
        let value = match node.dimension(role) {
            Some(Binding::Literal(n)) => i128::from(n),
            Some(Binding::Node(target)) => self.read_integer(target, indices)?,
            None => return default.ok_or(ErrorKind::InvalidValue.into()),
        };
        if !(0..=i128::from(i32::MAX)).contains(&value) {
            return Err(ErrorKind::InvalidValue.into());
        }
        usize::try_from(value).map_err(|_| ErrorKind::Overflow.into())
    }
    /// Count references denote arrays even at zero; a literal zero is a scalar, never a synthetic one-element array.
    fn count(&mut self, node: &CompiledNode<'s>, indices: &[usize]) -> Result<(usize, bool)> {
        match node.dimension(DimensionKind::Count) {
            None | Some(Binding::Literal(0)) => Ok((1, false)),
            _ => Ok((
                self.number(node, DimensionKind::Count, indices, None)?,
                true,
            )),
        }
    }
    /// Resolve integer values using the target's own leading index prefix and validate each target count.
    /// Count evaluation removes the array's own index, so recursive context validation strictly reduces prefix depth.
    fn read_integer(&mut self, target: usize, caller: &[usize]) -> Result<i128> {
        self.budget.charge(Resource::ArrayElements, 1)?;
        let node = self
            .anchor
            .owner_node(target)
            .ok_or(ErrorKind::InvalidValue)?;
        let depth = node.array_dimensions().count();
        if caller.len() < depth {
            return Err(ErrorKind::InvalidValue.into());
        }
        let indices = &caller[..depth];
        for (d, array) in node.array_dimensions().enumerate() {
            self.budget.charge(Resource::ArrayElements, 1)?;
            let (count, _) = self.count(&array, &indices[..d])?;
            if indices[d] >= count {
                return Err(ErrorKind::InvalidValue.into());
            }
        }
        if let Some(value) = self.snapshots.get(target, indices) {
            return Ok(value);
        }
        let value = if let Some(value) = self.index.scalar(target, indices) {
            integer(value).ok_or(ErrorKind::InvalidValue)?
        } else {
            let length = self.number(&node, DimensionKind::Length, indices, None)?;
            let codec = ScalarCodec::new(node, length, self.caps.job_ccsid)?;
            let init = codec.init(self.budget)?.ok_or(ErrorKind::Unsupported)?;
            integer(&init).ok_or(ErrorKind::InvalidValue)?
        };
        self.snapshots.insert(target, indices, value, self.budget)?;
        Ok(value)
    }
    /// Prevalidate static selected init even for an empty dynamic array; no imaginary element/index is created.
    fn validate_static_inits(&mut self, node: &CompiledNode<'s>) -> Result<()> {
        if !supported(node, self.caps.version) {
            return Ok(());
        }
        if node
            .source()
            .data_type()
            .is_some_and(|t| t != DataType::Struct)
            && let Some(Binding::Literal(length)) = node.dimension(DimensionKind::Length)
        {
            if length == 0 {
                return Err(ErrorKind::Unsupported.into());
            }
            if node.source().expose_attribute("init").is_some() {
                let ccsid = if node.source().data_type() == Some(DataType::Char) {
                    match node.dimension(DimensionKind::Ccsid) {
                        Some(Binding::Node(_)) => return Ok(()),
                        Some(Binding::Literal(0)) | None => self.caps.job_ccsid,
                        Some(Binding::Literal(n)) => n,
                    }
                } else {
                    self.caps.job_ccsid
                };
                ScalarCodec::new(
                    self.anchor.owner_node(node.index()).expect("node"),
                    length as usize,
                    ccsid,
                )?
                .init(self.budget)?;
            }
        }
        for child in node.children() {
            self.validate_static_inits(&child)?;
        }
        Ok(())
    }
    /// Compute a whole-node reserve independently from serialized bytes, including nested excluded declarations.
    fn capacity(
        &mut self,
        node: &CompiledNode<'s>,
        context: &mut [usize; DEPTH],
        depth: usize,
        visits: &mut usize,
    ) -> Result<usize> {
        let reserve = self.number(node, DimensionKind::OutputSize, &context[..depth], Some(0))?;
        if reserve > 0 {
            visit(visits, 1, self.budget)?;
            self.budget
                .limits()
                .check(Resource::ArgumentBytes, reserve)?;
            return Ok(reserve);
        }
        let (count, array) = self.count(node, &context[..depth])?;
        visit(visits, count, self.budget)?;
        let mut total = 0;
        for index in 0..count {
            let d = if array {
                if depth == DEPTH {
                    return Err(ErrorKind::Limit.into());
                }
                context[depth] = index;
                depth + 1
            } else {
                depth
            };
            let width = if structure(node) {
                let mut sum = 0;
                for child in node.children() {
                    checked_add(
                        &mut sum,
                        self.capacity(&child, context, d, visits)?,
                        self.budget,
                    )?;
                }
                sum
            } else {
                let length = self.number(node, DimensionKind::Length, &context[..d], None)?;
                scalar_width(node, length)?
            };
            checked_add(&mut total, width, self.budget)?;
        }
        Ok(total)
    }
    /// Count or emit one immutable input traversal. Parent/direct argument direction governs nested children.
    fn input(
        &mut self,
        node: &CompiledNode<'s>,
        context: &mut [usize; DEPTH],
        depth: usize,
        visits: &mut usize,
        mut out: Option<&mut [u8]>,
    ) -> Result<usize> {
        if !supported(node, self.caps.version) {
            return Ok(0);
        }
        let (count, array) = self.count(node, &context[..depth])?;
        visit(visits, count, self.budget)?;
        if array
            && self
                .index
                .array_count(node.index(), &context[..depth])
                .is_some_and(|n| n != count)
        {
            return Err(ErrorKind::InvalidValue.into());
        }
        let mut total = 0;
        for index in 0..count {
            let d = if array {
                if depth == DEPTH {
                    return Err(ErrorKind::Limit.into());
                }
                context[depth] = index;
                depth + 1
            } else {
                depth
            };
            if structure(node) {
                for child in node.children() {
                    let width = self.input(
                        &child,
                        context,
                        d,
                        visits,
                        out.as_deref_mut().map(|o| &mut o[total..]),
                    )?;
                    checked_add(&mut total, width, self.budget)?;
                }
            } else {
                let width = self.scalar(
                    node,
                    &context[..d],
                    out.as_deref_mut().map(|o| &mut o[total..]),
                )?;
                checked_add(&mut total, width, self.budget)?;
            }
        }
        Ok(total)
    }
    /// Validate present init even when overridden; otherwise only an explicit init can fill an absent scalar.
    fn scalar(
        &mut self,
        node: &CompiledNode<'s>,
        context: &[usize],
        out: Option<&mut [u8]>,
    ) -> Result<usize> {
        let length = self.number(node, DimensionKind::Length, context, None)?;
        let ccsid = if node.source().data_type() == Some(DataType::Char) {
            match self.number(node, DimensionKind::Ccsid, context, Some(0))? {
                0 => self.caps.job_ccsid,
                n => u32::try_from(n).map_err(|_| ErrorKind::Overflow)?,
            }
        } else {
            self.caps.job_ccsid
        };
        let codec = ScalarCodec::new(
            self.anchor.owner_node(node.index()).expect("node"),
            length,
            ccsid,
        )?;
        let init = codec.init(self.budget)?;
        let value = self
            .index
            .scalar(node.index(), context)
            .or(init.as_ref())
            .ok_or(ErrorKind::InvalidValue)?;
        let width = codec
            .value_type()
            .encoded_len(value, self.budget.limits())?;
        if self.needed.binary_search(&node.index()).is_ok()
            && let Some(n) = integer(value)
        {
            self.snapshots
                .insert(node.index(), context, n, self.budget)?;
        }
        if let Some(out) = out {
            codec
                .value_type()
                .encode_into(value, out, self.budget.limits())?;
        }
        Ok(width)
    }
}
/// Reference target collection is static and numeric; unrelated negative or unsigned64 payloads are never narrowed.
fn collect_needed(
    node: &CompiledNode<'_>,
    version: u32,
    out: &mut Vec<usize>,
    budget: &mut Budget,
) -> Result<()> {
    if !supported(node, version) {
        return Ok(());
    }
    for edge in node.dependencies() {
        if let Dependency::Value { target, .. } = edge {
            push(out, *target, budget)?;
        }
    }
    for child in node.children() {
        collect_needed(&child, version, out, budget)?;
    }
    Ok(())
}
/// Compare the complete raw signed host VRM against packed inclusive bounds; never truncate to tuple bytes.
fn supported(node: &CompiledNode<'_>, version: u32) -> bool {
    let range = node.vrm_range();
    let pack = |v: super::Vrm| {
        ((u32::from(v.version) << 16) | (u32::from(v.release) << 8) | u32::from(v.modification))
            as i32
    };
    let value = version as i32;
    value >= range.minimum.map_or(i32::MIN, pack) && value <= range.maximum.map_or(i32::MAX, pack)
}
/// Existing native integer types all fit losslessly in i128; only evaluated dimensions use the narrower domain.
fn integer(value: &crate::program::values::Value) -> Option<i128> {
    use crate::program::values::Value;
    match value {
        Value::I16(n) => Some(i128::from(*n)),
        Value::I32(n) => Some(i128::from(*n)),
        Value::I64(n) => Some(i128::from(*n)),
        Value::U16(n) => Some(i128::from(*n)),
        Value::U32(n) => Some(i128::from(*n)),
        Value::U64(n) => Some(i128::from(*n)),
        _ => None,
    }
}
/// Scalar width interpretation is shared by reservation and the strict codec (decimal length is digits).
fn scalar_width(node: &CompiledNode<'_>, length: usize) -> Result<usize> {
    if length == 0 {
        return Err(ErrorKind::Unsupported.into());
    }
    Ok(match node.source().data_type() {
        Some(DataType::Packed) => length
            .checked_div(2)
            .and_then(|n| n.checked_add(1))
            .ok_or(ErrorKind::Overflow)?,
        Some(
            DataType::Char | DataType::Byte | DataType::Int | DataType::Float | DataType::Zoned,
        ) => length,
        _ => return Err(ErrorKind::InvalidValue.into()),
    })
}
/// Struct aliases and inline structs have the same expanded child layout.
fn structure(node: &CompiledNode<'_>) -> bool {
    node.source().kind() == ElementKind::Struct
        || node.source().data_type() == Some(DataType::Struct)
}
/// Bound traversal work even when empty structs or excluded leaves would otherwise produce no bytes.
fn visit(count: &mut usize, n: usize, budget: &mut Budget) -> Result<()> {
    *count = count.checked_add(n).ok_or(ErrorKind::Overflow)?;
    budget.charge(Resource::ArrayElements, n)
}
/// Every accumulated per-argument byte total is checked before allocation or slice construction.
fn checked_add(total: &mut usize, n: usize, budget: &Budget) -> Result<()> {
    *total = total.checked_add(n).ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::ArgumentBytes, *total)
}
/// Allocate numeric metadata only after full retained-capacity admission.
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
/// Geometric metadata growth charges the entire new allocation, including old/new overlap without refunds.
fn push<T>(out: &mut Vec<T>, value: T, budget: &mut Budget) -> Result<()> {
    if out.len() == out.capacity() {
        let capacity = out
            .capacity()
            .max(2)
            .checked_mul(2)
            .ok_or(ErrorKind::Overflow)?;
        budget.charge(
            Resource::TotalBytes,
            capacity
                .checked_mul(std::mem::size_of::<T>())
                .ok_or(ErrorKind::Overflow)?,
        )?;
        out.try_reserve_exact(capacity - out.len())
            .map_err(|_| ErrorKind::AllocationFailed)?;
    }
    out.push(value);
    Ok(())
}
/// Secret numeric growth uses a fresh admitted owner so obsolete allocations are erased before release.
fn append_secret<T: Copy + Zeroize>(
    out: &mut Zeroizing<Vec<T>>,
    values: &[T],
    budget: &mut Budget,
) -> Result<Range<usize>> {
    let start = out.len();
    let end = start.checked_add(values.len()).ok_or(ErrorKind::Overflow)?;
    if end > out.capacity() {
        let capacity = end.max(
            out.capacity()
                .max(2)
                .checked_mul(2)
                .ok_or(ErrorKind::Overflow)?,
        );
        let mut next = Zeroizing::new(arena::<T>(capacity, budget)?);
        next.extend_from_slice(out);
        *out = next;
    }
    out.extend_from_slice(values);
    Ok(start..end)
}
macro_rules! redacted{($($ty:ty),+)=>{$(impl fmt::Debug for $ty{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("PcmlPlan { redacted }")}}impl fmt::Display for $ty{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("PcmlPlan { redacted }")}})+};}
redacted!(
    PreparedPcml<'_>,
    PcmlReplyPlan<'_>,
    InputInteger<'_>,
    InputIntegers<'_>,
    ArgumentLayout
);
