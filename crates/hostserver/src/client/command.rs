//! One authenticated Command socket is leased through synchronous preparation, I/O and final interpretation.
//! OperationGuard returns it only after the final absolute-deadline check; cancellation never reconnects.
//! Ownership and RC facts: 20261116-native-hostserver-program architecture C9/C10,
//! ACS RemoteCommandImplRemote.processReturnCode (accepted warning/refusal differs from envelope support).
mod definition;
mod lists;
mod pcml;
mod queue;
use super::{
    config::Deadline,
    connection::{Connection, FramedConnection},
    error::{ClientError, ClientErrorKind as K, Delivery, Phase, program},
};
use crate::{
    handshake::{CloseService, StartServiceReply},
    program::{
        HostCapabilities, Parameter, PassMode,
        error::{ErrorKind as P, ProgramError, Result as ProgramResult},
        limits::{Budget, ProgramLimits, Resource},
        names::{ProcedureName, ProgramName, ServiceProgramName},
        service::{self, ServiceOptions, ServiceReply},
        wire::{
            self, AttributeStatus, AttributesReply, BindableRequest, CallReply, Interpretation,
            MessageOption, Nlv, PreparedRequest, ReplyPlan,
        },
    },
};
use definition::DefinitionCache;
pub use definition::{
    DefinedOperationReply, DefinitionFailure, DefinitionOperationReply, DefinitionPolicy,
};
pub use lists::{ListCleanup, ListCompletion, ListFailure, ListFailureKind, ListResult};
pub use pcml::PcmlOperationReply;
pub use queue::QueueOperationReply;
use std::{error::Error as StdError, fmt, net::IpAddr, time::Duration};
use zeroize::Zeroizing;

/// Validated immutable per-operation policy, independent of bootstrap configuration.
#[derive(Clone, Copy, Debug)]
pub struct CommandOptions {
    limits: ProgramLimits,
    nlv: Nlv,
    timeout: Duration,
}
impl Default for CommandOptions {
    fn default() -> Self {
        Self {
            limits: ProgramLimits::default(),
            nlv: Nlv::default(),
            timeout: Duration::from_secs(30),
        }
    }
}
impl CommandOptions {
    /// Select already validated lower-only program limits.
    pub fn with_limits(mut self, limits: ProgramLimits) -> Self {
        self.limits = limits;
        self
    }
    /// Set explicit locale metadata without accepting unchecked text.
    pub fn with_nlv(mut self, nlv: Nlv) -> Self {
        self.nlv = nlv;
        self
    }
    /// Apply the existing client's nonzero, at-most-one-day deadline policy before Instant arithmetic.
    pub fn with_timeout(mut self, timeout: Duration) -> ProgramResult<Self> {
        if timeout.is_zero() || timeout > Duration::from_secs(86400) {
            return Err(P::InvalidValue.into());
        }
        self.timeout = timeout;
        Ok(self)
    }
    /// Inspect numeric policy; open can further lower its frame cap to match the authenticated transport.
    pub const fn limits(&self) -> ProgramLimits {
        self.limits
    }
    /// Inspect one complete public operation's deadline duration.
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }
}
/// Consuming open failures always close the supplied connection; parsed attributes remain available explicitly.
pub struct OpenError {
    error: ClientError,
    attributes: Option<AttributesReply>,
}
impl OpenError {
    /// Inspect fixed closed-conversation metadata.
    pub const fn error(&self) -> ClientError {
        self.error
    }
    /// Borrow a complete decoded attribute reply even when negotiation cannot continue.
    pub fn attributes(&self) -> Option<&AttributesReply> {
        self.attributes.as_ref()
    }
    /// Transfer the fixed failure and its optional raw keeper without copying.
    pub fn into_parts(self) -> (ClientError, Option<AttributesReply>) {
        (self.error, self.attributes)
    }
}
impl From<ClientError> for OpenError {
    fn from(error: ClientError) -> Self {
        Self {
            error,
            attributes: None,
        }
    }
}
impl fmt::Debug for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenError")
            .field("error", &self.error)
            .field("attributes_present", &self.attributes.is_some())
            .finish()
    }
}
impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl StdError for OpenError {}
/// Input leaves the current owner untouched; conversation failures have dropped it permanently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationError {
    Input(ProgramError),
    Conversation(ClientError),
}
impl fmt::Display for OperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl StdError for OperationError {}
impl From<ClientError> for OperationError {
    fn from(error: ClientError) -> Self {
        Self::Conversation(error)
    }
}
/// A valid terminal reply can close the socket without discarding its host refusal or unknown content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyDisposition {
    Ready,
    Closed,
}
/// A decoded host terminal reply is not a promise of procedure or command business success.
pub struct OperationReply {
    reply: CallReply,
    disposition: ReplyDisposition,
}
impl OperationReply {
    /// Borrow raw output, RC and all diagnostics explicitly.
    pub fn reply(&self) -> &CallReply {
        &self.reply
    }
    /// Inspect whether this exact conversation was returned for another operation.
    pub const fn disposition(&self) -> ReplyDisposition {
        self.disposition
    }
    /// A returned terminal reply establishes receipt, not an inferred remote side effect.
    pub const fn delivery(&self) -> Delivery {
        Delivery::ReplyReceived
    }
    /// Transfer raw and connection disposition without allocation.
    pub fn into_parts(self) -> (CallReply, ReplyDisposition) {
        (self.reply, self.disposition)
    }
}
/// A service's raw/typed result and conversation disposition are independent of business success.
pub struct ServiceOperationReply {
    reply: ServiceReply,
    disposition: ReplyDisposition,
}
impl ServiceOperationReply {
    /// Borrow raw keeper and exact typed interpretation, including any local typed failure.
    pub fn reply(&self) -> &ServiceReply {
        &self.reply
    }
    /// Inspect reuse policy separately from API refusal, errno or an integer return value.
    pub const fn disposition(&self) -> ReplyDisposition {
        self.disposition
    }
    /// Typed failure cannot erase the fact that a valid terminal host frame was interpreted.
    pub const fn delivery(&self) -> Delivery {
        Delivery::ReplyReceived
    }
    /// Move raw/typed results and disposition out without cloning secret contents.
    pub fn into_parts(self) -> (ServiceReply, ReplyDisposition) {
        (self.reply, self.disposition)
    }
}
/// Metadata keeps authentication and Command negotiation separate without exposing either implicitly.
pub struct CommandMetadata {
    attributes: AttributesReply,
    start: StartServiceReply,
    version: u32,
    peer: IpAddr,
}
impl CommandMetadata {
    /// Borrow complete attribute metadata and its raw keeper.
    pub fn attributes(&self) -> &AttributesReply {
        &self.attributes
    }
    /// Borrow the original start-service metadata, not credentials or seeds.
    pub fn start_service(&self) -> &StartServiceReply {
        &self.start
    }
    /// Explicitly inspect the version obtained during authentication.
    pub const fn authenticated_version(&self) -> u32 {
        self.version
    }
    /// Explicitly inspect the already selected peer; no resolver or second socket is involved.
    pub const fn peer_ip(&self) -> IpAddr {
        self.peer
    }
}
struct ReadyCommand {
    framed: FramedConnection,
    metadata: CommandMetadata,
    capabilities: Option<HostCapabilities>,
    options: CommandOptions,
    close_timeout: Duration,
    cache: DefinitionCache,
}
/// An optional ready owner is the single truth for whether another public operation is possible.
pub struct CommandClient {
    ready: Option<ReadyCommand>,
}
impl CommandClient {
    /// Consume a Command service and negotiate attributes using its existing normal counter and selected socket.
    pub async fn open(
        connection: Connection,
        mut options: CommandOptions,
    ) -> Result<Self, OpenError> {
        let phase = Phase::CommandAttributes;
        let deadline = Deadline::after(options.timeout);
        deadline.check(phase, Delivery::NotSent)?;
        let mut parts =
            connection.into_command_parts(options.limits.get(Resource::FrameBytes), phase)?;
        options.limits = options
            .limits
            .with_limit(Resource::FrameBytes, parts.effective_frame_cap)
            .map_err(|e| OpenError::from(program(e, phase, Delivery::NotSent)))?;
        deadline.check(phase, Delivery::NotSent)?;
        let mut budget = Budget::new(options.limits);
        let prepared = wire::prepare_attributes(options.nlv, &mut budget);
        deadline.check(phase, Delivery::NotSent)?;
        let (_, frame) = prepared
            .map_err(|e| OpenError::from(program(e, phase, Delivery::NotSent)))?
            .into_parts();
        let mut exchange = parts
            .framed
            .begin_exchange(
                move |correlation| Ok(frame.bind(correlation)),
                deadline,
                phase,
            )
            .await?;
        let correlation = exchange.correlation();
        let raw = exchange.next_frame().await?;
        deadline.check(phase, Delivery::PossiblySent)?;
        let decoded = wire::decode_attributes(raw, correlation, &mut budget);
        // Receipt is complete only after the terminal structure was interpreted, as in H1 checked_decode.
        let delivery = if decoded.is_ok() {
            Delivery::ReplyReceived
        } else {
            Delivery::PossiblySent
        };
        if let Err(error) = deadline.check(phase, delivery) {
            return Err(OpenError {
                error,
                attributes: decoded.ok(),
            });
        }
        let attributes =
            decoded.map_err(|e| OpenError::from(program(e, phase, Delivery::PossiblySent)))?;
        if matches!(
            attributes.status(),
            AttributeStatus::Fatal | AttributeStatus::Unsupported
        ) {
            return Err(OpenError {
                error: ClientError::host(phase, u32::from(attributes.return_code())),
                attributes: Some(attributes),
            });
        }
        if let Err(error) = deadline.check(phase, Delivery::ReplyReceived) {
            return Err(OpenError {
                error,
                attributes: Some(attributes),
            });
        }
        let capabilities = attributes.capabilities(parts.authenticated_version);
        exchange.finish()?;
        if let Err(error) = deadline.check(phase, Delivery::ReplyReceived) {
            return Err(OpenError {
                error,
                attributes: Some(attributes),
            });
        }
        Ok(Self {
            ready: Some(ReadyCommand {
                framed: parts.framed,
                metadata: CommandMetadata {
                    attributes,
                    start: parts.metadata,
                    version: parts.authenticated_version,
                    peer: parts.peer,
                },
                capabilities,
                options,
                close_timeout: parts.close_timeout,
                cache: DefinitionCache::new(),
            }),
        })
    }
    /// Metadata remains borrowable only while this client still owns a ready conversation.
    pub fn metadata(&self) -> Option<&CommandMetadata> {
        self.ready.as_ref().map(|r| &r.metadata)
    }
    /// Inspect effective producer/receiver limits after the authenticated transport cap was applied.
    pub fn limits(&self) -> Option<ProgramLimits> {
        self.ready.as_ref().map(|r| r.options.limits)
    }
    /// Closed means no stream remains to reconnect, retry or silently reuse.
    pub fn is_closed(&self) -> bool {
        self.ready.is_none()
    }
    /// Prepare strict command text before leasing; ordinary input rejection leaves the existing socket untouched.
    pub fn run_command(
        &mut self,
        command: String,
        messages: MessageOption,
    ) -> impl std::future::Future<Output = Result<OperationReply, OperationError>> + '_ {
        // Own erasure before constructing the future: even an unpolled drop must erase command text.
        let mut command = Zeroizing::new(command);
        async move {
            let phase = Phase::Command;
            let (deadline, options, capabilities) = self.start(phase)?;
            let mut budget = Budget::new(options.limits);
            let prepared = capabilities
                .ok_or_else(|| ProgramError::new(P::UnsupportedCcsid))
                .and_then(|caps| {
                    wire::prepare_command(
                        std::mem::take(&mut *command),
                        caps,
                        messages,
                        &mut budget,
                    )
                });
            self.after_preflight(deadline, phase)?;
            let prepared = prepared.map_err(OperationError::Input)?;
            self.execute(prepared, deadline, phase, &mut budget).await
        }
    }
    /// Prepare every name, parameter and budget before moving the ready owner into its operation guard.
    pub async fn call_program(
        &mut self,
        name: ProgramName,
        parameters: Vec<Parameter>,
        messages: MessageOption,
    ) -> Result<OperationReply, OperationError> {
        let phase = Phase::Program;
        let (deadline, options, capabilities) = self.start(phase)?;
        let mut budget = Budget::new(options.limits);
        let prepared = capabilities
            .ok_or_else(|| ProgramError::new(P::UnsupportedCcsid))
            .and_then(|caps| wire::prepare_program(name, parameters, caps, messages, &mut budget));
        self.after_preflight(deadline, phase)?;
        self.execute(
            prepared.map_err(OperationError::Input)?,
            deadline,
            phase,
            &mut budget,
        )
        .await
    }
    /// Prepare the QZRUCLSP wrapper before leasing, then keep typed interpretation inside the same operation guard.
    pub async fn call_service(
        &mut self,
        name: ServiceProgramName,
        procedure: ProcedureName,
        parameters: Vec<Parameter>,
        modes: &[PassMode],
        service_options: ServiceOptions,
    ) -> Result<ServiceOperationReply, OperationError> {
        let phase = Phase::Program;
        let (deadline, options, capabilities) = self.start(phase)?;
        let mut budget = Budget::new(options.limits);
        let prepared = capabilities
            .ok_or_else(|| ProgramError::new(P::UnsupportedCcsid))
            .and_then(|caps| {
                service::prepare_service(
                    name,
                    procedure,
                    parameters,
                    modes,
                    caps,
                    service_options,
                    &mut budget,
                )
            });
        self.after_preflight(deadline, phase)?;
        let (plan, frame) = prepared.map_err(OperationError::Input)?.into_parts();
        let mut guard = OperationGuard::take(&mut self.ready, phase)?;
        let operation = guard
            .execute(
                frame,
                plan.program_reply_plan(),
                deadline,
                phase,
                &mut budget,
            )
            .await?;
        finish_service(guard, operation, deadline, phase, move |raw| {
            plan.decode(raw)
        })
    }
    /// Consume the owner for the original bounded EndJob0/no-ack close contract.
    pub async fn close(mut self) -> Result<(), ClientError> {
        let mut ready = self
            .ready
            .take()
            .ok_or_else(|| ClientError::new(K::Closed, Phase::Close, Delivery::NotSent))?;
        ready
            .framed
            .close(
                Some(CloseService::Command),
                Deadline::after(ready.close_timeout),
            )
            .await
    }
    /// Start the one absolute deadline before synchronous preparation, copying only public numeric policy.
    fn start(
        &mut self,
        phase: Phase,
    ) -> Result<(Deadline, CommandOptions, Option<HostCapabilities>), OperationError> {
        let ready = self
            .ready
            .as_ref()
            .ok_or_else(|| ClientError::new(K::Closed, phase, Delivery::NotSent))?;
        let options = ready.options;
        let capabilities = ready.capabilities;
        let deadline = Deadline::after(options.timeout);
        self.after_preflight(deadline, phase)?;
        Ok((deadline, options, capabilities))
    }
    /// A synchronous overrun is a closed conversation even if no socket lease has started yet.
    fn after_preflight(&mut self, deadline: Deadline, phase: Phase) -> Result<(), OperationError> {
        if let Err(error) = deadline.check(phase, Delivery::NotSent) {
            self.ready.take();
            return Err(error.into());
        }
        Ok(())
    }
    /// Keep the outer guard through decode and final deadline, not only through the exchange future.
    async fn execute(
        &mut self,
        prepared: PreparedRequest,
        deadline: Deadline,
        phase: Phase,
        budget: &mut Budget,
    ) -> Result<OperationReply, OperationError> {
        let (plan, frame) = prepared.into_parts();
        let mut guard = OperationGuard::take(&mut self.ready, phase)?;
        let reply = guard.execute(frame, &plan, deadline, phase, budget).await?;
        if reply.disposition == ReplyDisposition::Ready {
            guard.finish(deadline, phase)?;
        }
        Ok(reply)
    }
}
struct OperationGuard<'a> {
    owner: &'a mut Option<ReadyCommand>,
    ready: Option<ReadyCommand>,
}
impl<'a> OperationGuard<'a> {
    /// Temporarily make the public owner empty; dropping any subsequent await drops the one socket.
    fn take(owner: &'a mut Option<ReadyCommand>, phase: Phase) -> Result<Self, ClientError> {
        let ready = owner
            .take()
            .ok_or_else(|| ClientError::new(K::Closed, phase, Delivery::NotSent))?;
        Ok(Self {
            owner,
            ready: Some(ready),
        })
    }
    /// Bind the preallocated frame without allocation, then parse one terminal frame under the same deadline.
    async fn execute(
        &mut self,
        frame: BindableRequest,
        plan: &ReplyPlan,
        deadline: Deadline,
        phase: Phase,
        budget: &mut Budget,
    ) -> Result<OperationReply, ClientError> {
        let ready = self.ready.as_mut().expect("owned operation guard");
        let cache = &mut ready.cache;
        let mut exchange = ready
            .framed
            .begin_exchange(
                move |correlation| {
                    // Counter/deadline admission precedes this factory; every actual business send invalidates snapshots.
                    cache.clear();
                    Ok(frame.bind(correlation))
                },
                deadline,
                phase,
            )
            .await?;
        let correlation = exchange.correlation();
        let raw = exchange.next_frame().await?;
        deadline.check(phase, Delivery::PossiblySent)?;
        let decoded = wire::decode_call(raw, correlation, plan, budget);
        let delivery = if decoded.is_ok() {
            Delivery::ReplyReceived
        } else {
            Delivery::PossiblySent
        };
        deadline.check(phase, delivery)?;
        let reply = decoded.map_err(|e| program(e, phase, Delivery::PossiblySent))?;
        let disposition = if reusable(reply.return_code())
            && reply.interpretation() == Interpretation::Supported
        {
            ReplyDisposition::Ready
        } else {
            ReplyDisposition::Closed
        };
        if disposition == ReplyDisposition::Ready {
            exchange.finish()?;
        }
        deadline.check(phase, Delivery::ReplyReceived)?;
        Ok(OperationReply { reply, disposition })
    }
    /// Restore a healthy owner only after final synchronous and I/O work met the operation deadline.
    fn finish(self, deadline: Deadline, phase: Phase) -> Result<(), ClientError> {
        self.finish_with_delivery(deadline, phase, Delivery::ReplyReceived)
    }
    /// Cached-only work has no reply receipt to invent at its final deadline boundary.
    fn finish_with_delivery(
        mut self,
        deadline: Deadline,
        phase: Phase,
        delivery: Delivery,
    ) -> Result<(), ClientError> {
        deadline.check(phase, delivery)?;
        *self.owner = self.ready.take();
        Ok(())
    }
}
/// Keep synchronous typed work inside the socket guard and the same absolute deadline.
/// The closure is the real decoder; private tests can model a late CPU result without a public hook.
fn finish_service(
    guard: OperationGuard<'_>,
    operation: OperationReply,
    deadline: Deadline,
    phase: Phase,
    interpret: impl FnOnce(CallReply) -> ServiceReply,
) -> Result<ServiceOperationReply, OperationError> {
    let (reply, disposition) = finish_typed(guard, operation, deadline, phase, interpret)?;
    Ok(ServiceOperationReply { reply, disposition })
}
/// Share the one terminal-to-typed deadline/guard boundary across service and queue consumers.
fn finish_typed<T>(
    guard: OperationGuard<'_>,
    operation: OperationReply,
    deadline: Deadline,
    phase: Phase,
    interpret: impl FnOnce(CallReply) -> T,
) -> Result<(T, ReplyDisposition), OperationError> {
    deadline.check(phase, Delivery::ReplyReceived)?;
    let (raw, disposition) = operation.into_parts();
    let reply = interpret(raw);
    deadline.check(phase, Delivery::ReplyReceived)?;
    if disposition == ReplyDisposition::Ready {
        guard.finish(deadline, phase)?;
    }
    Ok((reply, disposition))
}
/// RC support is separate from envelope validation; unknown codes are never guessed reusable.
fn reusable(rc: u16) -> bool {
    matches!(rc, 0 | 256 | 260..=264 | 771 | 1024 | 1025 | 1280 | 1281)
}
macro_rules! redacted {($($name:ty),*)=>{$(impl fmt::Debug for $name{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($name)," { redacted }"))}}impl fmt::Display for $name{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($name)," { redacted }"))}})*};}
redacted!(
    CommandClient,
    CommandMetadata,
    OperationReply,
    ServiceOperationReply
);

#[cfg(test)]
mod tests {
    use super::super::transport::Stream;
    use super::*;
    use crate::{
        handshake::Service,
        limits::WireLimits,
        secret::SecretBytes,
        wire::{HeaderFields, encode_frame},
    };
    use tokio::{
        io::AsyncReadExt,
        net::{TcpListener, TcpStream},
    };
    /// A private validated ready fixture isolates ownership boundaries without exposing a raw constructor.
    pub(super) async fn ready_fixture() -> (CommandClient, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (peer, _) = listener.accept().await.unwrap();
        let start = crate::handshake::decode_start_service(
            encode_frame(
                HeaderFields {
                    attributes: 0,
                    server_id: 0xE008,
                    instance: 0,
                    correlation: 0,
                    request_id: 0xF002,
                },
                &[0; 4],
                &[],
                WireLimits::default(),
            )
            .unwrap(),
            Service::Command,
            0,
            WireLimits::default(),
        )
        .unwrap();
        let mut raw = vec![0; 36];
        raw[..4].copy_from_slice(&36u32.to_be_bytes());
        raw[6..8].copy_from_slice(&0xE008u16.to_be_bytes());
        raw[16..18].copy_from_slice(&16u16.to_be_bytes());
        raw[18..20].copy_from_slice(&0x8001u16.to_be_bytes());
        raw[22..26].copy_from_slice(&37u32.to_be_bytes());
        raw[34..36].copy_from_slice(&11u16.to_be_bytes());
        let attributes = wire::decode_attributes(
            SecretBytes::new(raw),
            0,
            &mut Budget::new(ProgramLimits::default()),
        )
        .unwrap();
        let capabilities = attributes.capabilities(0x70501);
        let ready = ReadyCommand {
            cache: DefinitionCache::new(),
            framed: FramedConnection::new(Stream::Plain(stream), 0xE008, WireLimits::default()),
            metadata: CommandMetadata {
                attributes,
                start,
                version: 0x70501,
                peer: std::net::Ipv4Addr::LOCALHOST.into(),
            },
            capabilities,
            options: CommandOptions::default(),
            close_timeout: Duration::from_secs(2),
        };
        (CommandClient { ready: Some(ready) }, peer)
    }
    /// EOF/reset proves that a fixed Closed error did not leave a live hidden owner.
    pub(super) async fn peer_closed(peer: &mut TcpStream) {
        let mut byte = [0; 1];
        let result = tokio::time::timeout(Duration::from_secs(2), peer.read(&mut byte))
            .await
            .unwrap();
        assert!(matches!(result, Ok(0)) || result.is_err());
    }
    #[test]
    fn complete_rc_reuse_table_and_timeout_admission_are_closed_native_sets() {
        for rc in [0, 256, 260, 261, 262, 263, 264, 771, 1024, 1025, 1280, 1281] {
            assert!(reusable(rc));
        }
        for rc in [
            257,
            258,
            259,
            512,
            513,
            514,
            515,
            516,
            517,
            768,
            769,
            770,
            772,
            773,
            1,
            60000,
            u16::MAX,
        ] {
            assert!(!reusable(rc));
        }
        for timeout in [Duration::ZERO, Duration::MAX, Duration::from_secs(86401)] {
            assert!(CommandOptions::default().with_timeout(timeout).is_err());
        }
        assert!(
            CommandOptions::default()
                .with_timeout(Duration::from_secs(86400))
                .is_ok()
        );
    }
    #[tokio::test]
    async fn synchronous_preflight_overrun_closes_before_a_transport_lease_exists() {
        let (mut client, mut peer) = ready_fixture().await;
        let deadline = Deadline::after(Duration::ZERO);
        let error = client
            .after_preflight(deadline, Phase::Program)
            .unwrap_err();
        assert!(
            matches!(error,OperationError::Conversation(e)if e.kind()==K::Timeout&&e.delivery()==Delivery::NotSent)
        );
        assert!(client.is_closed());
        peer_closed(&mut peer).await;
    }
    #[tokio::test]
    async fn final_guard_deadline_failure_never_restores_its_socket() {
        let (mut client, mut peer) = ready_fixture().await;
        let guard = OperationGuard::take(&mut client.ready, Phase::Program).unwrap();
        let error = guard
            .finish(Deadline::after(Duration::ZERO), Phase::Program)
            .unwrap_err();
        assert_eq!(error.kind(), K::Timeout);
        assert_eq!(error.delivery(), Delivery::ReplyReceived);
        assert!(client.is_closed());
        peer_closed(&mut peer).await;
    }
    #[tokio::test]
    async fn explicit_endjob_failure_keeps_its_own_not_sent_delivery() {
        let (mut client, mut peer) = ready_fixture().await;
        // Poison the real framing owner through its actual factory-error path; this is not a public bypass.
        let error = client
            .ready
            .as_mut()
            .unwrap()
            .framed
            .begin_exchange(
                |_| {
                    Err(crate::error::Error::new(
                        crate::error::ErrorKind::InvalidHeader,
                    ))
                },
                Deadline::after(Duration::from_secs(1)),
                Phase::Exchange,
            )
            .await
            .err()
            .unwrap();
        assert_eq!(error.delivery(), Delivery::NotSent);
        peer_closed(&mut peer).await;
        let error = client.close().await.unwrap_err();
        assert_eq!(error.kind(), K::Closed);
        assert_eq!(error.phase(), Phase::Close);
        assert_eq!(error.delivery(), Delivery::NotSent);
    }

    #[tokio::test]
    async fn service_typed_interpretation_cannot_restore_ready_after_its_deadline() {
        use crate::program::{
            names::{Library, ObjectName, ProcedureName, QualifiedObject, ServiceProgramName},
            service::ServiceReturn,
        };
        let (mut client, mut peer) = ready_fixture().await;
        let name = ServiceProgramName::new(QualifiedObject::new(
            Library::Current,
            ObjectName::new("SRV").unwrap(),
        ));
        let procedure =
            ProcedureName::new("proc", 37, &mut Budget::new(ProgramLimits::default())).unwrap();
        let options = ServiceOptions {
            returns: ServiceReturn::IntegerWithErrno,
            ..ServiceOptions::default()
        };
        let (plan, _) = service::prepare_service(
            name,
            procedure,
            vec![],
            &[],
            HostCapabilities {
                version: 0x70501,
                data_stream_level: 11,
                job_ccsid: 37,
            },
            options,
            &mut Budget::new(ProgramLimits::default()),
        )
        .unwrap()
        .into_parts();
        let mut data = 8u32.to_be_bytes().to_vec();
        data.extend_from_slice(&12u16.to_be_bytes());
        data.extend_from_slice(&[0; 8]);
        let raw = encode_frame(
            HeaderFields {
                attributes: 0,
                server_id: 0xE008,
                instance: 0,
                correlation: 1,
                request_id: 0x8003,
            },
            &[0, 0, 0, 2],
            &[(0x1103, data.as_slice()), (0x1103, data.as_slice())],
            WireLimits::default(),
        )
        .unwrap();
        let call = wire::decode_call(
            raw,
            1,
            plan.program_reply_plan(),
            &mut Budget::new(ProgramLimits::default()),
        )
        .unwrap();
        let operation = OperationReply {
            reply: call,
            disposition: ReplyDisposition::Ready,
        };
        let guard = OperationGuard::take(&mut client.ready, Phase::Program).unwrap();
        let interpreted = std::cell::Cell::new(false);
        let deadline = Deadline::after(Duration::from_millis(100));
        let result = finish_service(guard, operation, deadline, Phase::Program, |raw| {
            interpreted.set(true);
            // Model a synchronous decoder finishing late; this is not a claim of immediate CPU preemption.
            std::thread::sleep(Duration::from_millis(130));
            plan.decode(raw)
        });
        assert!(interpreted.get());
        assert!(
            matches!(result.unwrap_err(),OperationError::Conversation(e)if e.kind()==K::Timeout&&e.delivery()==Delivery::ReplyReceived)
        );
        assert!(client.is_closed());
        peer_closed(&mut peer).await;
    }

    #[tokio::test]
    async fn exhausted_normal_counter_closes_each_public_path_before_any_request_bytes() {
        for kind in 0..3 {
            let (mut client, mut peer) = ready_fixture().await;
            let ready = client.ready.as_mut().unwrap();
            ready.options = ready
                .options
                .with_timeout(Duration::from_millis(100))
                .unwrap();
            ready.framed.test_set_next_correlation(u32::MAX);
            let error = match kind {
                0 => client
                    .run_command("A".into(), MessageOption::None)
                    .await
                    .err()
                    .unwrap(),
                1 => client
                    .call_program(
                        crate::program::names::ProgramName::new(
                            crate::program::names::QualifiedObject::new(
                                crate::program::names::Library::Current,
                                crate::program::names::ObjectName::new("PGM").unwrap(),
                            ),
                        ),
                        vec![],
                        MessageOption::None,
                    )
                    .await
                    .err()
                    .unwrap(),
                _ => client
                    .call_service(
                        crate::program::names::ServiceProgramName::new(
                            crate::program::names::QualifiedObject::new(
                                crate::program::names::Library::Current,
                                crate::program::names::ObjectName::new("SRV").unwrap(),
                            ),
                        ),
                        crate::program::names::ProcedureName::new(
                            "proc",
                            37,
                            &mut Budget::new(ProgramLimits::default()),
                        )
                        .unwrap(),
                        vec![],
                        &[],
                        ServiceOptions::default(),
                    )
                    .await
                    .err()
                    .unwrap(),
            };
            assert!(
                matches!(error,OperationError::Conversation(e)if e.kind()==K::Limit&&e.delivery()==Delivery::NotSent)
            );
            assert!(client.is_closed());
            // The existing framing counter test additionally observes that its request factory was not called.
            peer_closed(&mut peer).await;
        }
    }
    #[tokio::test]
    async fn command_guard_injected_eight_byte_write_stall_is_possibly_sent_and_closed() {
        let (mut client, mut peer) = ready_fixture().await;
        let ready = client.ready.as_mut().unwrap();
        ready.options = ready
            .options
            .with_timeout(Duration::from_millis(100))
            .unwrap();
        ready.framed.test_stall_write_after(8);
        let task = tokio::spawn(async move {
            let mut count = 0usize;
            let mut bytes = [0u8; 64];
            tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    let n = peer.read(&mut bytes).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    count += n;
                }
            })
            .await
            .unwrap();
            assert_eq!(count, 8);
        });
        // This is explicit Pending injection after eight real TCP bytes, not an OS-origin backpressure observation.
        let error = client
            .run_command("A".into(), MessageOption::None)
            .await
            .unwrap_err();
        assert!(
            matches!(error,OperationError::Conversation(e)if e.kind()==K::Timeout&&e.delivery()==Delivery::PossiblySent)
        );
        assert!(client.is_closed());
        task.await.unwrap();
    }
}
