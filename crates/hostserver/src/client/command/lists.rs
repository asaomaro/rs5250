//! All QGY phases lease the same Command socket, including polling and close (lists design D2–D3).
use super::{
    Budget, CommandClient, Deadline, Delivery, HostCapabilities, MessageOption, OperationError,
    OperationGuard, P, Phase, PreparedRequest, ProgramError, ProgramLimits, ReplyDisposition,
    Resource, wire,
};
use crate::lists::{ListOptions, ObjectEntry, ObjectQuery, UserEntry, UserQuery, wire as qgy};
use std::{fmt, time::Duration};
use ts5250_ebcdic::strict::StrictCodec;

const PHASE: Phase = Phase::Program;
const MAX_STATUS_CALLS: usize = 32;
const STATUS_DELAY: Duration = Duration::from_secs(1);

/// Outcome of the one possible close on the original Command conversation.
#[derive(Debug)]
pub enum ListCleanup {
    NoList,
    Acknowledged,
    Failed(ListFailure),
    Unknown(Option<ListFailure>),
}

/// The reason entry collection ended, independently of cleanup.
#[derive(Debug)]
pub enum ListCompletion {
    Complete,
    MaxEntries { host_total: usize },
    Failed(ListFailure),
}

/// Stable failure category. The received Program envelope is available separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListFailureKind {
    Operation(OperationError),
    ProgramRefused { return_code: u16 },
    ApiRefused,
    InvalidResponse(ProgramError),
    WorkLimit,
}
/// QGY failures keep payload behind an explicit accessor.
pub struct ListFailure {
    kind: ListFailureKind,
    delivery: Delivery,
    reply: Option<Box<wire::CallReply>>,
}
impl ListFailure {
    pub const fn kind(&self) -> ListFailureKind {
        self.kind
    }

    pub const fn delivery(&self) -> Delivery {
        self.delivery
    }

    pub fn reply(&self) -> Option<&wire::CallReply> {
        self.reply.as_deref()
    }

    fn operation(error: OperationError) -> Self {
        let delivery = match error {
            OperationError::Input(_) => Delivery::NotSent,
            OperationError::Conversation(error) => error.delivery(),
        };
        Self {
            kind: ListFailureKind::Operation(error),
            delivery,
            reply: None,
        }
    }

    fn received(kind: ListFailureKind, reply: wire::CallReply) -> Self {
        Self {
            kind,
            delivery: Delivery::ReplyReceived,
            reply: Some(Box::new(reply)),
        }
    }
}
impl fmt::Debug for ListFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListFailure")
            .field("kind", &self.kind)
            .field("delivery", &self.delivery)
            .finish_non_exhaustive()
    }
}

/// Entry ownership stays with the caller after each fully validated page.
pub struct ListResult<T> {
    pub entries: Vec<T>,
    pub completion: ListCompletion,
    pub cleanup: ListCleanup,
}
impl<T> fmt::Debug for ListResult<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListResult")
            .field("entry_count", &self.entries.len())
            .field("completion", &self.completion)
            .field("cleanup", &self.cleanup)
            .finish()
    }
}

struct ListOperation<'a> {
    guard: OperationGuard<'a>,
    deadline: Deadline,
    caps: HostCapabilities,
    limits: ProgramLimits,
    remaining: usize,
    healthy: bool,
}

struct Received {
    reply: wire::CallReply,
    within_budget: bool,
}
impl Received {
    fn check_api(&self, error_arg: usize) -> Result<(), ListFailureKind> {
        if self.reply.return_code() != 0 {
            return Err(ListFailureKind::ProgramRefused {
                return_code: self.reply.return_code(),
            });
        }
        if self.reply.interpretation() != wire::Interpretation::Supported {
            return Err(ListFailureKind::InvalidResponse(P::Unsupported.into()));
        }
        match qgy::api_status(&self.reply, error_arg).map_err(ListFailureKind::InvalidResponse)? {
            true => Ok(()),
            false => Err(ListFailureKind::ApiRefused),
        }
    }

    fn info(&self, info_arg: usize) -> Result<qgy::Info, ListFailureKind> {
        qgy::info(&self.reply, info_arg).map_err(ListFailureKind::InvalidResponse)
    }

    fn check_budget(&self) -> Result<(), ListFailureKind> {
        if self.within_budget {
            Ok(())
        } else {
            Err(ListFailureKind::WorkLimit)
        }
    }

    fn failure(self, kind: ListFailureKind) -> ListFailure {
        ListFailure::received(kind, self.reply)
    }
}

impl CommandClient {
    /// Read basic QGYOLOBJ records and finish the list on this exact Command connection.
    pub async fn list_objects(
        &mut self,
        query: ObjectQuery,
        options: ListOptions,
    ) -> ListResult<ObjectEntry> {
        self.query_list(
            options,
            qgy::OBJECT_LEN,
            |codec| qgy::open_objects(codec, &query),
            qgy::object,
        )
        .await
    }

    /// Read authorized profiles and their group arrays through the same QGY conversation.
    pub async fn list_users(
        &mut self,
        query: UserQuery,
        options: ListOptions,
    ) -> ListResult<UserEntry> {
        self.query_list(
            options,
            qgy::USER_LEN,
            |codec| qgy::open_users(codec, &query),
            qgy::user,
        )
        .await
    }

    async fn query_list<T>(
        &mut self,
        options: ListOptions,
        width: usize,
        build: impl FnOnce(StrictCodec) -> crate::program::error::Result<qgy::Request>,
        decode: impl Fn(StrictCodec, &[u8]) -> crate::program::error::Result<T>,
    ) -> ListResult<T> {
        match self.begin_list(build) {
            Ok((operation, codec, open)) => {
                operation
                    .collect(open, width, options, |row| decode(codec, row))
                    .await
            }
            Err(error) => ListResult {
                entries: Vec::new(),
                completion: ListCompletion::Failed(ListFailure::operation(error)),
                cleanup: ListCleanup::NoList,
            },
        }
    }

    fn begin_list(
        &mut self,
        build: impl FnOnce(StrictCodec) -> crate::program::error::Result<qgy::Request>,
    ) -> Result<(ListOperation<'_>, StrictCodec, qgy::Request), OperationError> {
        let (deadline, options, caps) = self.start(PHASE)?;
        let prepared = (|| {
            let caps = caps.ok_or_else(|| ProgramError::new(P::UnsupportedCcsid))?;
            let codec = qgy::codec(caps)?;
            Ok((caps, codec, build(codec)?))
        })();
        self.after_preflight(deadline, PHASE)?;
        let (caps, codec, request) = prepared.map_err(OperationError::Input)?;
        let guard = OperationGuard::take(&mut self.ready, PHASE)?;
        let limits = options.limits;
        Ok((
            ListOperation {
                guard,
                deadline,
                caps,
                limits,
                remaining: limits.get(Resource::TotalBytes),
                healthy: true,
            },
            codec,
            request,
        ))
    }
}

impl ListOperation<'_> {
    async fn collect<T>(
        mut self,
        open: qgy::Request,
        width: usize,
        options: ListOptions,
        decode: impl Fn(&[u8]) -> crate::program::error::Result<T>,
    ) -> ListResult<T> {
        let mut entries = Vec::new();
        let mut handle = None;
        let completion = match self.open(open, width, &mut handle).await {
            Ok(info) => self.read(info, width, options, &decode, &mut entries).await,
            Err(error) => Err(error),
        };
        let mut completion = match completion {
            Ok(completion) => completion,
            Err(error) => ListCompletion::Failed(error),
        };
        let cleanup = match handle {
            Some(handle) => self.close(handle).await,
            None if matches!(&completion, ListCompletion::Failed(e) if e.delivery() == Delivery::NotSent) => {
                ListCleanup::NoList
            }
            None => ListCleanup::Unknown(None),
        };
        if self.healthy && matches!(cleanup, ListCleanup::NoList | ListCleanup::Acknowledged) {
            let delivery = if matches!(cleanup, ListCleanup::NoList) {
                Delivery::NotSent
            } else {
                Delivery::ReplyReceived
            };
            if let Err(error) = self
                .guard
                .finish_with_delivery(self.deadline, PHASE, delivery)
                && !matches!(completion, ListCompletion::Failed(_))
            {
                completion = ListCompletion::Failed(ListFailure::operation(error.into()));
            }
        }
        ListResult {
            entries,
            completion,
            cleanup,
        }
    }

    async fn open(
        &mut self,
        request: qgy::Request,
        width: usize,
        handle: &mut Option<qgy::Handle>,
    ) -> Result<qgy::Info, ListFailure> {
        let info_arg = request.info_arg.expect("open information");
        let error_arg = request.error_arg;
        let received = self.send(request, false).await?;
        match (|| {
            received.check_api(error_arg)?;
            let info = received.info(info_arg)?;
            info.meta_only(width)
                .map_err(ListFailureKind::InvalidResponse)?;
            // The handle is usable for cleanup even if the cumulative ceiling was just crossed.
            *handle = Some(info.handle);
            if !matches!(info.status, 0xf0..=0xf2) {
                return Err(ListFailureKind::InvalidResponse(P::InvalidRecord.into()));
            }
            received.check_budget()?;
            Ok(info)
        })() {
            Ok(info) => Ok(info),
            Err(kind) => Err(received.failure(kind)),
        }
    }

    async fn settled(
        &mut self,
        mut info: qgy::Info,
        width: usize,
    ) -> Result<qgy::Info, ListFailure> {
        for attempt in 1..=MAX_STATUS_CALLS {
            if !matches!(info.status, 0xf0 | 0xf1) {
                break;
            }
            let wake = tokio::time::Instant::now() + STATUS_DELAY;
            tokio::time::sleep_until(wake.min(self.deadline.instant())).await;
            let request = qgy::get(info.handle, width, 0, 0).map_err(input_failure)?;
            let info_arg = request.info_arg.expect("status information");
            let error_arg = request.error_arg;
            let received = self.send(request, false).await?;
            let next = (|| {
                received.check_api(error_arg)?;
                received.check_budget()?;
                let next = received.info(info_arg)?;
                next.meta_only(width)
                    .map_err(ListFailureKind::InvalidResponse)?;
                if next.handle != info.handle || !matches!(next.status, 0xf0..=0xf2) {
                    return Err(ListFailureKind::InvalidResponse(P::InvalidRecord.into()));
                }
                if attempt == MAX_STATUS_CALLS && next.status != 0xf2 {
                    return Err(ListFailureKind::WorkLimit);
                }
                Ok(next)
            })();
            info = next.map_err(|kind| received.failure(kind))?;
        }
        Ok(info)
    }

    async fn read<T>(
        &mut self,
        info: qgy::Info,
        width: usize,
        options: ListOptions,
        decode: &impl Fn(&[u8]) -> crate::program::error::Result<T>,
        entries: &mut Vec<T>,
    ) -> Result<ListCompletion, ListFailure> {
        let baseline = self.settled(info, width).await?;
        let target = baseline.total.min(options.max_entries());
        entries
            .try_reserve_exact(target)
            .map_err(|_| input_failure(P::AllocationFailed.into()))?;
        while entries.len() < target {
            let first = entries.len() + 1;
            let count = (target - entries.len()).min(options.page_entries());
            let request = qgy::get(baseline.handle, width, count, first).map_err(input_failure)?;
            let info_arg = request.info_arg.expect("page information");
            let error_arg = request.error_arg;
            let received = self.send(request, false).await?;
            let page = (|| {
                received.check_api(error_arg)?;
                received.check_budget()?;
                let info = received.info(info_arg)?;
                info.page(&baseline, first, count)
                    .map_err(ListFailureKind::InvalidResponse)?;
                let data = qgy::page_bytes(&received.reply, info.bytes)
                    .map_err(ListFailureKind::InvalidResponse)?;
                let mut page = Vec::new();
                page.try_reserve_exact(info.returned)
                    .map_err(|_| ListFailureKind::InvalidResponse(P::AllocationFailed.into()))?;
                for row in data.chunks_exact(width) {
                    page.push(decode(row).map_err(ListFailureKind::InvalidResponse)?);
                }
                Ok::<_, ListFailureKind>(page)
            })()
            .map_err(|kind| received.failure(kind))?;
            self.deadline
                .check(PHASE, Delivery::ReplyReceived)
                .map_err(|error| ListFailure::operation(error.into()))?;
            entries.extend(page);
        }
        Ok(if target == baseline.total {
            ListCompletion::Complete
        } else {
            ListCompletion::MaxEntries {
                host_total: baseline.total,
            }
        })
    }

    async fn close(&mut self, handle: qgy::Handle) -> ListCleanup {
        if !self.healthy {
            return ListCleanup::Unknown(None);
        }
        let request = match qgy::close(handle) {
            Ok(request) => request,
            Err(error) => return ListCleanup::Unknown(Some(input_failure(error))),
        };
        let error_arg = request.error_arg;
        let received = match self.send(request, true).await {
            Ok(received) => received,
            Err(error) => return ListCleanup::Unknown(Some(error)),
        };
        match received.check_api(error_arg) {
            Ok(()) => ListCleanup::Acknowledged,
            Err(kind @ (ListFailureKind::ProgramRefused { .. } | ListFailureKind::ApiRefused)) => {
                ListCleanup::Failed(received.failure(kind))
            }
            Err(kind) => ListCleanup::Unknown(Some(received.failure(kind))),
        }
    }

    async fn send(
        &mut self,
        request: qgy::Request,
        closing: bool,
    ) -> Result<Received, ListFailure> {
        let mut budget = Budget::new(self.limits);
        let prepared = wire::prepare_program(
            request.name,
            request.args,
            self.caps,
            MessageOption::All,
            &mut budget,
        );
        self.deadline
            .check(PHASE, Delivery::NotSent)
            .map_err(|error| ListFailure::operation(error.into()))?;
        let prepared: PreparedRequest = prepared.map_err(input_failure)?;
        if !closing {
            self.remaining =
                self.remaining
                    .checked_sub(prepared.frame_len())
                    .ok_or(ListFailure {
                        kind: ListFailureKind::WorkLimit,
                        delivery: Delivery::NotSent,
                        reply: None,
                    })?;
        }
        let (plan, frame) = prepared.into_parts();
        let result = self
            .guard
            .execute(frame, &plan, self.deadline, PHASE, &mut budget)
            .await;
        self.healthy =
            matches!(&result, Ok(reply) if reply.disposition() == ReplyDisposition::Ready);
        let (reply, _) = result
            .map_err(|error| ListFailure::operation(error.into()))?
            .into_parts();
        let within_budget = if closing {
            true
        } else if let Some(remaining) = self.remaining.checked_sub(reply.expose_raw().len()) {
            self.remaining = remaining;
            true
        } else {
            self.remaining = 0;
            false
        };
        Ok(Received {
            reply,
            within_budget,
        })
    }
}

fn input_failure(error: ProgramError) -> ListFailure {
    ListFailure::operation(OperationError::Input(error))
}

#[cfg(test)]
mod tests;
