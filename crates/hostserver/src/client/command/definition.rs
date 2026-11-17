//! Definition acquisition, optional CL execution, and snapshots share the parent operation guard.
//! No cache survives this authenticated conversation; business sends invalidate it in the common executor.
//! Ownership/budgets: 20261116-native-hostserver-program architecture C6/C9, child03 D2/D22.
use super::*;
use crate::{
    program::{
        cl::{self, ClArgument},
        definition::{CommandDefinition, CommandLibraryKind},
        definition_retrieval::{self, DefinitionReply, RetrievalError},
        names::{CommandName, Library},
        xml::Document,
    },
    secret::SecretBytes,
};
use std::sync::Arc;

/// Reuse is explicit: a hit is local, while a miss performs the normal two-request refresh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DefinitionPolicy {
    #[default]
    Refresh,
    ReuseSnapshot,
}
/// Typed acquisition/build failures never turn an already received query into an unsent Input error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionFailure {
    Program(ProgramError),
    Retrieval(RetrievalError),
}
impl From<ProgramError> for DefinitionFailure {
    fn from(e: ProgramError) -> Self {
        Self::Program(e)
    }
}
impl From<RetrievalError> for DefinitionFailure {
    fn from(e: RetrievalError) -> Self {
        Self::Retrieval(e)
    }
}
impl fmt::Display for DefinitionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl StdError for DefinitionFailure {}
enum Acquisition {
    Local,
    Size(CallReply),
    Full(DefinitionReply),
}
/// Raw acquisition, typed snapshot, and actual conversation progress remain independent.
pub struct DefinitionOperationReply {
    raw: Acquisition,
    snapshot: Result<Option<Arc<CommandDefinition>>, DefinitionFailure>,
    cached: bool,
    delivery: Delivery,
    disposition: ReplyDisposition,
}
impl DefinitionOperationReply {
    /// Borrow the first query's raw result when a query was sent.
    pub fn size_reply(&self) -> Option<&CallReply> {
        match &self.raw {
            Acquisition::Local => None,
            Acquisition::Size(r) => Some(r),
            Acquisition::Full(r) => Some(r.size_reply()),
        }
    }
    /// Borrow the full query's raw result, including on typed XML/definition failure.
    pub fn full_reply(&self) -> Option<&CallReply> {
        match &self.raw {
            Acquisition::Full(r) => Some(r.full_reply()),
            _ => None,
        }
    }
    /// Explicitly borrow the shared immutable snapshot; cloning Arc copies no secret XML.
    pub fn snapshot(&self) -> Result<Option<&Arc<CommandDefinition>>, DefinitionFailure> {
        self.snapshot.as_ref().map(|s| s.as_ref()).map_err(|e| *e)
    }
    /// A hit was reused locally; a miss and every Refresh report false.
    pub const fn cached(&self) -> bool {
        self.cached
    }
    /// Local reuse reports NotSent rather than inventing a received frame.
    pub const fn delivery(&self) -> Delivery {
        self.delivery
    }
    /// Inspect the last actual conversation reuse decision independently from typed success.
    pub const fn disposition(&self) -> ReplyDisposition {
        self.disposition
    }
}
/// A build refusal retains the acquisition and does not imply that a CL request was attempted.
pub struct DefinedOperationReply {
    retrieval: DefinitionOperationReply,
    build: Option<ProgramResult<()>>,
    execution: Option<OperationReply>,
}
impl DefinedOperationReply {
    /// Borrow query raw keepers, snapshot/error, and cache provenance.
    pub fn retrieval(&self) -> &DefinitionOperationReply {
        &self.retrieval
    }
    /// None means acquisition did not yield a usable snapshot; Err means typed local build/preparation failed.
    pub const fn build_result(&self) -> Option<ProgramResult<()>> {
        self.build
    }
    /// A terminal CL reply is distinct from the definition's two program replies.
    pub fn execution(&self) -> Option<&OperationReply> {
        self.execution.as_ref()
    }
    /// Report the last actual request, or local NotSent when only a snapshot was used.
    pub fn delivery(&self) -> Delivery {
        self.execution
            .as_ref()
            .map_or(self.retrieval.delivery, OperationReply::delivery)
    }
    /// A decoded CL refusal can change disposition after an otherwise reusable definition query.
    pub fn disposition(&self) -> ReplyDisposition {
        self.execution
            .as_ref()
            .map_or(self.retrieval.disposition, OperationReply::disposition)
    }
}
macro_rules! redacted {($($t:ty),*)=>{$(impl fmt::Debug for $t{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($t)," { redacted }"))}}impl fmt::Display for $t{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($t)," { redacted }"))}})*};}
redacted!(DefinitionOperationReply, DefinedOperationReply);

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibraryKey {
    Literal,
    List,
    Current,
}
struct Key {
    bytes: SecretBytes,
    command_len: usize,
    library: LibraryKey,
    capabilities: HostCapabilities,
}
impl Key {
    /// Copy only the exact requested components into a charged erasing key, never resolved names.
    fn new(
        target: &CommandName,
        capabilities: HostCapabilities,
        budget: &mut Budget,
    ) -> ProgramResult<Self> {
        let command = target.object().name().expose();
        let (library, name) = match target.object().library() {
            Library::Name(n) => (LibraryKey::Literal, n.expose()),
            Library::LibraryList => (LibraryKey::List, ""),
            Library::Current => (LibraryKey::Current, ""),
        };
        let mut bytes = budget.bytes(command.len() + name.len())?;
        bytes[..command.len()].copy_from_slice(command.as_bytes());
        bytes[command.len()..].copy_from_slice(name.as_bytes());
        Ok(Self {
            bytes: SecretBytes::new(std::mem::take(&mut *bytes)),
            command_len: command.len(),
            library,
            capabilities,
        })
    }
    /// Compare borrowed caller components without allocating a lookup key or normalizing text.
    fn matches(&self, target: &CommandName, caps: HostCapabilities) -> bool {
        let (library, name) = match target.object().library() {
            Library::Name(n) => (LibraryKey::Literal, n.expose()),
            Library::LibraryList => (LibraryKey::List, ""),
            Library::Current => (LibraryKey::Current, ""),
        };
        self.library == library
            && self.capabilities.version == caps.version
            && self.capabilities.job_ccsid == caps.job_ccsid
            && self.capabilities.data_stream_level == caps.data_stream_level
            && &self.bytes.expose()[..self.command_len]
                == target.object().name().expose().as_bytes()
            && &self.bytes.expose()[self.command_len..] == name.as_bytes()
    }
    /// Require returned identity to agree with the exact requested selector or literal library.
    fn validate(&self, definition: &CommandDefinition) -> ProgramResult<()> {
        if definition.expose_command_name().as_bytes() != &self.bytes.expose()[..self.command_len] {
            return Err(P::InvalidDefinition.into());
        }
        match self.library {
            LibraryKey::Literal
                if definition.library_kind() == CommandLibraryKind::Literal
                    && definition.expose_command_library().as_bytes()
                        == &self.bytes.expose()[self.command_len..] =>
            {
                Ok(())
            }
            LibraryKey::List if definition.library_kind() == CommandLibraryKind::LibraryList => {
                Ok(())
            }
            LibraryKey::Current if definition.library_kind() == CommandLibraryKind::Current => {
                Ok(())
            }
            _ => Err(P::InvalidDefinition.into()),
        }
    }
}
struct Entry {
    key: Key,
    snapshot: Arc<CommandDefinition>,
}
pub(super) struct DefinitionCache {
    entries: Vec<Entry>,
    bytes: usize,
}
impl DefinitionCache {
    /// New conversations start without snapshots or preallocated cache storage.
    pub(super) fn new() -> Self {
        Self {
            entries: Vec::new(),
            bytes: 0,
        }
    }
    /// Drop current keys/snapshots before a business send; external explicit Arc snapshots remain independent.
    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
    /// A cache hit copies only Arc's counter, not document assets.
    fn find(&self, target: &CommandName, caps: HostCapabilities) -> Option<Arc<CommandDefinition>> {
        self.entries
            .iter()
            .find(|e| e.key.matches(target, caps))
            .map(|e| Arc::clone(&e.snapshot))
    }
    /// Bound both retained XML and entry metadata before growing the private arena.
    fn insert(
        &mut self,
        key: Key,
        snapshot: Arc<CommandDefinition>,
        budget: &mut Budget,
    ) -> ProgramResult<()> {
        if self.entries.len() >= 16 {
            return Err(P::Limit.into());
        }
        let bytes = self
            .bytes
            .checked_add(snapshot.document().expose_raw().len())
            .ok_or(P::Overflow)?;
        if bytes > 1 << 20 {
            return Err(P::Limit.into());
        }
        if self.entries.len() == self.entries.capacity() {
            budget.charge(Resource::TotalBytes, std::mem::size_of::<Entry>())?;
            self.entries
                .try_reserve_exact(1)
                .map_err(|_| P::AllocationFailed)?;
        }
        self.entries.push(Entry { key, snapshot });
        self.bytes = bytes;
        Ok(())
    }
}
impl CommandClient {
    /// Refresh the definition on this conversation; successful acquisition never sends a CL command.
    pub async fn retrieve_definition(
        &mut self,
        target: CommandName,
    ) -> Result<DefinitionOperationReply, OperationError> {
        self.retrieve_definition_with_policy(target, DefinitionPolicy::Refresh)
            .await
    }
    /// Explicit reuse hits are local; misses perform the normal guarded refresh.
    pub async fn retrieve_definition_with_policy(
        &mut self,
        target: CommandName,
        policy: DefinitionPolicy,
    ) -> Result<DefinitionOperationReply, OperationError> {
        let result = self
            .definition_operation(target, policy, None, MessageOption::All)
            .await?;
        Ok(result.retrieval)
    }
    /// Refresh, validate typed values, and execute CL under one guard and absolute deadline.
    pub async fn run_defined(
        &mut self,
        target: CommandName,
        arguments: Vec<ClArgument>,
        messages: MessageOption,
    ) -> Result<DefinedOperationReply, OperationError> {
        self.run_defined_with_policy(target, arguments, messages, DefinitionPolicy::Refresh)
            .await
    }
    /// Explicit snapshots avoid retrieval only on a matching hit, and never skip typed build validation.
    pub async fn run_defined_with_policy(
        &mut self,
        target: CommandName,
        arguments: Vec<ClArgument>,
        messages: MessageOption,
        policy: DefinitionPolicy,
    ) -> Result<DefinedOperationReply, OperationError> {
        self.definition_operation(target, policy, Some(arguments), messages)
            .await
    }
    /// Complete preparation before leasing, then keep every query/decode/build/send inside the same guard.
    async fn definition_operation(
        &mut self,
        target: CommandName,
        policy: DefinitionPolicy,
        arguments: Option<Vec<ClArgument>>,
        messages: MessageOption,
    ) -> Result<DefinedOperationReply, OperationError> {
        let phase = Phase::Definition;
        let (deadline, options, capabilities) = self.start(phase)?;
        let caps = match capabilities {
            Some(caps) => caps,
            None => {
                self.after_preflight(deadline, phase)?;
                return Err(OperationError::Input(P::UnsupportedCcsid.into()));
            }
        };
        let mut budget = Budget::new(options.limits);
        let cached = if policy == DefinitionPolicy::ReuseSnapshot {
            self.ready
                .as_ref()
                .and_then(|r| r.cache.find(&target, caps))
        } else {
            None
        };
        let prepared = if cached.is_none() {
            let key = Key::new(&target, caps, &mut budget);
            key.and_then(|key| {
                definition_retrieval::prepare_size(target, caps, MessageOption::All, &mut budget)
                    .map(|request| Some((key, request)))
            })
        } else {
            // The snapshot owns its identity; the original target need not survive a cached CL reply wait.
            drop(target);
            Ok(None)
        };
        // Cached work does not need a request or a copied key.
        self.after_preflight(deadline, phase)?;
        let prepared = prepared.map_err(OperationError::Input)?;
        let mut guard = OperationGuard::take(&mut self.ready, phase)?;
        let retrieval = if let Some(snapshot) = cached {
            DefinitionOperationReply {
                raw: Acquisition::Local,
                snapshot: Ok(Some(snapshot)),
                cached: true,
                delivery: Delivery::NotSent,
                disposition: ReplyDisposition::Ready,
            }
        } else {
            let (key, request) = prepared.expect("cache miss prepared a request");
            guard
                .acquire_definition(key, request, deadline, phase, &mut budget, decode_snapshot)
                .await?
        };
        finish_defined(
            guard,
            retrieval,
            arguments,
            messages,
            caps,
            deadline,
            &mut budget,
        )
        .await
    }
}

impl OperationGuard<'_> {
    /// Query size/full without releasing ownership between requests or typed work.
    async fn acquire_definition(
        &mut self,
        key: Key,
        request: definition_retrieval::PreparedSize,
        deadline: Deadline,
        phase: Phase,
        budget: &mut Budget,
        interpret: impl FnOnce(
            Key,
            &DefinitionReply,
            &mut DefinitionCache,
            ReplyDisposition,
            &mut Budget,
        ) -> Result<Option<Arc<CommandDefinition>>, DefinitionFailure>,
    ) -> Result<DefinitionOperationReply, ClientError> {
        let (stage, request) = request.into_parts();
        let (plan, frame) = request.into_parts();
        let operation = self.execute(frame, &plan, deadline, phase, budget).await?;
        let (first, disposition) = operation.into_parts();
        deadline.check(phase, Delivery::ReplyReceived)?;
        let stage = stage.decode(first, budget);
        let delivery = match stage.next_result() {
            Ok(Some(_)) | Err(RetrievalError::Program(_)) => Delivery::NotSent,
            _ => Delivery::ReplyReceived,
        };
        deadline.check(phase, delivery)?;
        let (first, next) = stage.into_parts();
        let next = match next {
            Err(error) => {
                return Ok(DefinitionOperationReply {
                    raw: Acquisition::Size(first),
                    snapshot: Err(error.into()),
                    cached: false,
                    delivery: Delivery::ReplyReceived,
                    disposition,
                });
            }
            Ok(None) => {
                return Ok(DefinitionOperationReply {
                    raw: Acquisition::Size(first),
                    snapshot: Ok(None),
                    cached: false,
                    delivery: Delivery::ReplyReceived,
                    disposition,
                });
            }
            Ok(Some(next)) => next,
        };
        if disposition != ReplyDisposition::Ready {
            return Ok(DefinitionOperationReply {
                raw: Acquisition::Size(first),
                snapshot: Err(RetrievalError::Unsupported.into()),
                cached: false,
                delivery: Delivery::ReplyReceived,
                disposition,
            });
        }
        let (stage, request) = next.into_parts();
        let (plan, frame) = request.into_parts();
        let operation = self.execute(frame, &plan, deadline, phase, budget).await?;
        let (full, disposition) = operation.into_parts();
        deadline.check(phase, Delivery::ReplyReceived)?;
        let raw = stage.decode(first, full);
        let snapshot = interpret(
            key,
            &raw,
            &mut self.ready.as_mut().expect("guard owner").cache,
            disposition,
            budget,
        );
        deadline.check(phase, Delivery::ReplyReceived)?;
        Ok(DefinitionOperationReply {
            raw: Acquisition::Full(raw),
            snapshot,
            cached: false,
            delivery: Delivery::ReplyReceived,
            disposition,
        })
    }
}
/// The real snapshot decoder is shared by guarded acquisition and private late-CPU tests.
fn decode_snapshot(
    key: Key,
    raw: &DefinitionReply,
    cache: &mut DefinitionCache,
    disposition: ReplyDisposition,
    budget: &mut Budget,
) -> Result<Option<Arc<CommandDefinition>>, DefinitionFailure> {
    let Some(xml) = raw.xml_result()? else {
        return Ok(None);
    };
    let document = Document::parse_copy(xml.as_bytes(), budget)?;
    let definition = CommandDefinition::parse(document, budget)?;
    key.validate(&definition)?;
    // Stable Arc has no fallible constructor; its bounded control allocation is precharged.
    // Allocator-wide OOM abort, like caller/OS copies, is outside the recoverable allocation guarantee.
    let metadata = std::mem::size_of::<CommandDefinition>()
        .checked_add(2 * std::mem::size_of::<usize>())
        .ok_or_else(|| ProgramError::new(P::Overflow))?;
    budget.charge(Resource::TotalBytes, metadata)?;
    let snapshot = Arc::new(definition);
    if disposition == ReplyDisposition::Ready {
        cache.insert(key, Arc::clone(&snapshot), budget)?;
    }
    Ok(Some(snapshot))
}
/// Build refusals retain acquisition; only a successful preflight is allowed to attempt the CL request.
async fn finish_defined(
    guard: OperationGuard<'_>,
    retrieval: DefinitionOperationReply,
    arguments: Option<Vec<ClArgument>>,
    messages: MessageOption,
    caps: HostCapabilities,
    deadline: Deadline,
    budget: &mut Budget,
) -> Result<DefinedOperationReply, OperationError> {
    let phase = Phase::Definition;
    let mut guard = guard;
    let mut build = None;
    let mut execution = None;
    if let Some(arguments) = arguments
        && retrieval.disposition == ReplyDisposition::Ready
        && let Ok(Some(snapshot)) = &retrieval.snapshot
    {
        deadline.check(phase, Delivery::NotSent)?;
        let prepared = cl::build(snapshot, &arguments, caps.job_ccsid, budget).and_then(|built| {
            let mut text = built.into_text();
            wire::prepare_command(std::mem::take(&mut *text), caps, messages, budget)
        });
        // Once the frame owns the encoded command, original values need not outlive the send.
        drop(arguments);
        deadline.check(phase, Delivery::NotSent)?;
        match prepared {
            Err(error) => build = Some(Err(error)),
            Ok(request) => {
                build = Some(Ok(()));
                let (plan, frame) = request.into_parts();
                execution = Some(guard.execute(frame, &plan, deadline, phase, budget).await?);
            }
        }
    }
    let result = DefinedOperationReply {
        retrieval,
        build,
        execution,
    };
    deadline.check(phase, result.delivery())?;
    if result.disposition() == ReplyDisposition::Ready {
        guard.finish_with_delivery(deadline, phase, result.delivery())?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::names::{ObjectName, QualifiedObject};
    /// Native synthetic targets keep library selectors distinct from literal libraries.
    fn target(name: &str, library: Library) -> CommandName {
        CommandName::new(QualifiedObject::new(
            library,
            ObjectName::new(name).unwrap(),
        ))
    }
    /// Construct a private valid snapshot with an optional exact raw size for cache storage boundaries.
    fn snapshot(name: &str, size: Option<usize>, budget: &mut Budget) -> Arc<CommandDefinition> {
        let prefix = format!("<QcdCLCmd><Cmd CmdName='{name}' CmdLib='TESTLIB' Prompt='");
        let suffix = "'/></QcdCLCmd>";
        let padding = size.map_or(0, |size| size - prefix.len() - suffix.len());
        let raw = format!("{prefix}{}{suffix}", "x".repeat(padding));
        let document = Document::parse_copy(raw.as_bytes(), budget).unwrap();
        Arc::new(CommandDefinition::parse(document, budget).unwrap())
    }
    /// Capabilities in the key are the authenticated version plus negotiated job encoding and DS level.
    fn caps() -> HostCapabilities {
        HostCapabilities {
            version: 0x70501,
            job_ccsid: 37,
            data_stream_level: 11,
        }
    }
    #[test]
    fn cache_keys_include_exact_target_selector_and_all_capability_dimensions() {
        let mut budget = Budget::new(ProgramLimits::default());
        let mut cache = DefinitionCache::new();
        let object = target("SAMPLE", Library::Name(ObjectName::new("TESTLIB").unwrap()));
        let snapshot = snapshot("SAMPLE", None, &mut budget);
        let key = Key::new(&object, caps(), &mut budget).unwrap();
        cache
            .insert(key, Arc::clone(&snapshot), &mut budget)
            .unwrap();
        assert!(Arc::ptr_eq(
            &snapshot,
            &cache.find(&object, caps()).unwrap()
        ));
        for changed in [
            HostCapabilities {
                version: 0x70502,
                ..caps()
            },
            HostCapabilities {
                job_ccsid: 273,
                ..caps()
            },
            HostCapabilities {
                data_stream_level: 10,
                ..caps()
            },
        ] {
            assert!(cache.find(&object, changed).is_none());
        }
        for object in [
            target("OTHER", Library::Name(ObjectName::new("TESTLIB").unwrap())),
            target("SAMPLE", Library::Name(ObjectName::new("OTHER").unwrap())),
            target("SAMPLE", Library::LibraryList),
            target("SAMPLE", Library::Current),
        ] {
            assert!(cache.find(&object, caps()).is_none());
        }
        cache.clear();
        let list = target("SAMPLE", Library::LibraryList);
        let key = Key::new(&list, caps(), &mut budget).unwrap();
        cache
            .insert(key, Arc::clone(&snapshot), &mut budget)
            .unwrap();
        assert!(cache.find(&list, caps()).is_some());
        assert!(
            cache
                .find(&target("SAMPLE", Library::Current), caps())
                .is_none()
        );
    }
    #[test]
    fn cache_entry_and_xml_byte_caps_are_independent_and_checked_before_insertion() {
        let mut budget = Budget::new(ProgramLimits::default());
        let mut cache = DefinitionCache::new();
        for index in 0..16 {
            let name = format!("CMD{index:02}");
            let object = target(&name, Library::Name(ObjectName::new("TESTLIB").unwrap()));
            let key = Key::new(&object, caps(), &mut budget).unwrap();
            let snapshot = snapshot(&name, None, &mut budget);
            cache.insert(key, snapshot, &mut budget).unwrap();
        }
        let bytes = cache.bytes;
        let object = target("EXTRA", Library::Name(ObjectName::new("TESTLIB").unwrap()));
        let key = Key::new(&object, caps(), &mut budget).unwrap();
        let extra = snapshot("EXTRA", None, &mut budget);
        assert_eq!(
            cache.insert(key, extra, &mut budget).unwrap_err().kind(),
            P::Limit
        );
        assert_eq!(cache.entries.len(), 16);
        assert_eq!(cache.bytes, bytes);
        cache.clear();
        assert_eq!(cache.bytes, 0);
        for name in ["CMD00", "CMD01"] {
            let object = target(name, Library::Name(ObjectName::new("TESTLIB").unwrap()));
            let key = Key::new(&object, caps(), &mut budget).unwrap();
            let snapshot = snapshot(name, Some(1 << 19), &mut budget);
            cache.insert(key, snapshot, &mut budget).unwrap();
        }
        assert_eq!(cache.bytes, 1 << 20);
        let object = target("EXTRA", Library::Name(ObjectName::new("TESTLIB").unwrap()));
        let key = Key::new(&object, caps(), &mut budget).unwrap();
        let extra = snapshot("EXTRA", None, &mut budget);
        assert_eq!(
            cache.insert(key, extra, &mut budget).unwrap_err().kind(),
            P::Limit
        );
        assert_eq!(cache.entries.len(), 2);
        assert_eq!(cache.bytes, 1 << 20);
    }
    #[tokio::test]
    async fn cached_only_reuse_preserves_exhausted_counter_but_refresh_closes_before_any_send() {
        let (mut client, mut peer) = super::super::tests::ready_fixture().await;
        let mut budget = Budget::new(ProgramLimits::default());
        let object = target("SAMPLE", Library::Name(ObjectName::new("TESTLIB").unwrap()));
        let key = Key::new(&object, caps(), &mut budget).unwrap();
        let snapshot = snapshot("SAMPLE", None, &mut budget);
        let ready = client.ready.as_mut().unwrap();
        ready.cache.insert(key, snapshot, &mut budget).unwrap();
        ready.framed.test_set_next_correlation(u32::MAX);
        let result = client
            .retrieve_definition_with_policy(object, DefinitionPolicy::ReuseSnapshot)
            .await
            .unwrap();
        assert!(result.cached());
        assert_eq!(result.delivery(), Delivery::NotSent);
        assert!(!client.is_closed());
        let error = client
            .retrieve_definition(target(
                "SAMPLE",
                Library::Name(ObjectName::new("TESTLIB").unwrap()),
            ))
            .await
            .unwrap_err();
        assert!(
            matches!(error,OperationError::Conversation(e) if e.kind()==K::Limit && e.delivery()==Delivery::NotSent)
        );
        assert!(client.is_closed());
        super::super::tests::peer_closed(&mut peer).await;
    }
    #[tokio::test]
    async fn post_snapshot_decode_and_cache_cpu_deadline_closes_the_guarded_real_socket() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut client, mut peer) = super::super::tests::ready_fixture().await;
        let xml = b"<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='TESTLIB'/></QcdCLCmd>";
        let peer_task = tokio::spawn(async move {
            for (corr, capacity, returned, body) in [
                (1u32, 8usize, 0usize, &b""[..]),
                (2, xml.len() + 16, xml.len(), &xml[..]),
            ] {
                let mut header = [0; 20];
                tokio::time::timeout(Duration::from_secs(2), peer.read_exact(&mut header))
                    .await
                    .unwrap()
                    .unwrap();
                let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
                assert_eq!(u32::from_be_bytes(header[12..16].try_into().unwrap()), corr);
                assert!(len <= 1024);
                let mut rest = vec![0; len - 20];
                peer.read_exact(&mut rest).await.unwrap();
                let mut raw = vec![0; 36];
                raw[6..8].copy_from_slice(&0xE008u16.to_be_bytes());
                raw[12..16].copy_from_slice(&corr.to_be_bytes());
                raw[16..18].copy_from_slice(&4u16.to_be_bytes());
                raw[18..20].copy_from_slice(&0x8003u16.to_be_bytes());
                raw[22..24].copy_from_slice(&1u16.to_be_bytes());
                raw[24..28].copy_from_slice(&((20 + body.len()) as u32).to_be_bytes());
                raw[28..30].copy_from_slice(&0x1103u16.to_be_bytes());
                raw[30..34].copy_from_slice(&(capacity as u32).to_be_bytes());
                raw[34..36].copy_from_slice(&12u16.to_be_bytes());
                raw.extend_from_slice(&(returned as u32).to_be_bytes());
                raw.extend_from_slice(&((xml.len() + 8) as u32).to_be_bytes());
                raw.extend_from_slice(body);
                let n = raw.len() as u32;
                raw[..4].copy_from_slice(&n.to_be_bytes());
                peer.write_all(&raw).await.unwrap();
            }
            super::super::tests::peer_closed(&mut peer).await;
        });
        let mut budget = Budget::new(ProgramLimits::default());
        let target = target("SAMPLE", Library::Name(ObjectName::new("TESTLIB").unwrap()));
        let key = Key::new(&target, caps(), &mut budget).unwrap();
        let request =
            definition_retrieval::prepare_size(target, caps(), MessageOption::All, &mut budget)
                .unwrap();
        let decoded = std::cell::Cell::new(false);
        let mut guard = OperationGuard::take(&mut client.ready, Phase::Definition).unwrap();
        let error = guard
            .acquire_definition(
                key,
                request,
                Deadline::after(Duration::from_millis(200)),
                Phase::Definition,
                &mut budget,
                |key, raw, cache, disposition, budget| {
                    let snapshot = decode_snapshot(key, raw, cache, disposition, budget);
                    assert!(snapshot.as_ref().unwrap().is_some());
                    assert_eq!(cache.entries.len(), 1);
                    decoded.set(true);
                    std::thread::sleep(Duration::from_millis(400));
                    snapshot
                },
            )
            .await
            .unwrap_err();
        assert!(decoded.get());
        assert_eq!(error.kind(), K::Timeout);
        assert_eq!(error.delivery(), Delivery::ReplyReceived);
        drop(guard);
        assert!(client.is_closed());
        peer_task.await.unwrap();
    }
}
