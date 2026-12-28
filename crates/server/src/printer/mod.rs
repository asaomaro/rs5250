//! The application owns printer leases and report retention independently of display terminals.
mod association;
pub(crate) use association::AssociatedUse;
mod decision;
mod os_print;
pub(crate) mod pdf;
mod report;

use crate::{
    authority::{Authority, Error as AccessError, GrantId, OperationPermit, Principal},
    settings::{Actor, AssociatedDeviceName, Identifier, Label, Scope},
    terminal::random_handle,
};
use axum::body::Bytes;
pub(crate) use decision::{Choice, Receipt};
pub(crate) use report::Format;
use report::{Report, ReportContext, ReportSummary};
use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch},
    time::{self, Instant},
};
use ts5250_tn5250::{
    printer::{
        client::{
            PrinterEnd, PrinterJob, PrinterOutputPolicy, PrinterSession, PrinterSessionError,
            PrinterState,
        },
        connection::{PrinterConnectionError, PrinterOptions},
        core::PrinterStartup,
    },
    session::{client::SessionTiming, transport::TransportConfig},
};

const TOTAL_CONNECTIONS: usize = 8;
const OWNER_CONNECTIONS: usize = 2;
const ACQUISITION_WAIT: Duration = Duration::from_secs(10);
const SUMMARY_AGE: Duration = Duration::from_secs(60);
const REPORT_COUNT: usize = 4;
const REPORT_BYTES: usize = 8 * 1024 * 1024;
const BODY_SLOTS: usize = 8;

pub(crate) type Plan = (TransportConfig, PrinterOptions, PrinterOutputPolicy);

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) scope: Scope,
    pub(crate) revision: u64,
    pub(crate) session: Identifier,
}

pub(crate) struct Prepared {
    pub(crate) label: Label,
    pub(crate) plan: Plan,
    pub(crate) target: Target,
    pub(crate) auto_pdf_directory: Option<PathBuf>,
    pub(crate) auto_print_printer: Option<String>,
    pub(crate) pdf_options: pdf::PdfOptions,
}

#[derive(Clone)]
enum DeviceState {
    Starting,
    Ready {
        name: AssociatedDeviceName,
        native: ts5250_tn5250::printer::client::PrinterUpdates,
    },
    Unavailable,
}

pub(crate) struct Registry {
    book: Mutex<Book>,
    rendering: Arc<Semaphore>,
    bodies: Arc<Semaphore>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            book: Mutex::default(),
            rendering: Arc::new(Semaphore::new(2)),
            bodies: Arc::new(Semaphore::new(BODY_SLOTS)),
        }
    }
}

#[derive(Default)]
struct Book {
    closed: bool,
    entries: BTreeMap<String, Arc<Entry>>,
}

pub(crate) struct Entry {
    handle: String,
    label: Label,
    owner: Actor,
    creator: Principal,
    target: Target,
    ccsid: u32,
    auto_pdf_directory: Option<PathBuf>,
    auto_print_printer: Option<String>,
    pdf_options: pdf::PdfOptions,
    managed: bool,
    device: watch::Sender<DeviceState>,
    state: Mutex<State>,
    stop: watch::Sender<bool>,
    finished: watch::Sender<bool>,
    claimed: watch::Sender<bool>,
    claim_deadline: Instant,
    decisions: mpsc::Sender<decision::Request>,
}

struct State {
    phase: Phase,
    error: Option<&'static str>,
    hidden: bool,
    closing: bool,
    busy: Option<GrantId>,
    display_uses: usize,
    published_association: bool,
    finished_at: Option<Instant>,
    reports: VecDeque<Report>,
    bytes: usize,
    evicted: u64,
    last_evicted: Option<u64>,
    held_job: Option<u64>,
    last_decision: Option<Receipt>,
    abandoned_decision: Option<Receipt>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Connecting,
    Ready,
    WaitingForOutput,
    ResolvingOutput,
    Closing,
    Closed,
    Failed,
}

#[derive(Serialize)]
pub(crate) struct Summary {
    pub(crate) handle: String,
    pub(crate) label: Label,
    pub(crate) owner: String,
    state: Phase,
    failure: Option<&'static str>,
    jobs: Vec<ReportSummary>,
    evicted_jobs: u64,
    last_evicted_job: Option<u64>,
    last_decision: Option<Receipt>,
    abandoned_decision: Option<Receipt>,
}

#[derive(Debug)]
pub(crate) enum Error {
    Access(AccessError),
    Missing,
    Busy,
    Stale,
    Unavailable,
}

impl From<AccessError> for Error {
    fn from(error: AccessError) -> Self {
        Self::Access(error)
    }
}

impl Registry {
    pub(crate) fn reserve_body(&self) -> Result<OwnedSemaphorePermit, Error> {
        self.bodies
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)
    }

    pub(crate) fn start(
        self: &Arc<Self>,
        authority: Authority,
        creator: Principal,
        prepared: Prepared,
    ) -> Result<Arc<Entry>, Error> {
        let mut book = self.book.lock().map_err(|_| Error::Unavailable)?;
        book.prune();
        self.allocate(&mut book, authority, creator, prepared, false)
    }

    fn allocate(
        &self,
        book: &mut Book,
        authority: Authority,
        creator: Principal,
        Prepared {
            label,
            plan,
            target,
            auto_pdf_directory,
            auto_print_printer,
            pdf_options,
        }: Prepared,
        managed: bool,
    ) -> Result<Arc<Entry>, Error> {
        let owner = authority.actor(&creator)?;
        let handle = random_handle().map_err(|_| Error::Unavailable)?;
        if book.closed || book.entries.contains_key(&handle) {
            return Err(Error::Unavailable);
        }
        let mut total = 0;
        let mut owned = 0;
        for entry in book.entries.values() {
            if !*entry.finished.borrow() {
                total += 1;
                owned += usize::from(entry.owner == owner);
            }
        }
        if total >= TOTAL_CONNECTIONS || owned >= OWNER_CONNECTIONS {
            return Err(Error::Busy);
        }
        let startup = authority.admit(&creator, None)?;
        let ccsid = plan.1.ccsid;
        let (decisions, incoming) = mpsc::channel(1);
        let entry = Arc::new(Entry {
            handle: handle.clone(),
            label,
            owner,
            creator,
            target,
            ccsid,
            auto_pdf_directory,
            auto_print_printer,
            pdf_options,
            managed,
            device: watch::channel(DeviceState::Starting).0,
            state: Mutex::new(State {
                phase: Phase::Connecting,
                error: None,
                hidden: false,
                closing: false,
                busy: None,
                display_uses: usize::from(managed),
                published_association: false,
                finished_at: None,
                reports: VecDeque::new(),
                bytes: 0,
                evicted: 0,
                last_evicted: None,
                held_job: None,
                last_decision: None,
                abandoned_decision: None,
            }),
            stop: watch::channel(false).0,
            finished: watch::channel(false).0,
            claimed: watch::channel(managed).0,
            claim_deadline: Instant::now() + ACQUISITION_WAIT,
            decisions,
        });
        book.entries.insert(handle, entry.clone());
        let worker = entry.clone();
        let rendering = self.rendering.clone();
        tokio::spawn(async move {
            worker
                .run(authority, plan, startup, rendering, incoming)
                .await;
        });
        Ok(entry)
    }

    pub(crate) fn find(
        &self,
        authority: &Authority,
        principal: &Principal,
        handle: &str,
    ) -> Result<Arc<Entry>, Error> {
        let actor = authority.actor(principal)?;
        let entry = {
            let mut book = self.book.lock().map_err(|_| Error::Unavailable)?;
            book.prune();
            book.entries.get(handle).cloned().ok_or(Error::Missing)?
        };
        if !entry.visible_to(&actor, principal.grant()) {
            return Err(AccessError::Forbidden.into());
        }
        authority.actor(&entry.creator)?;
        if entry.managed
            && !entry
                .state
                .lock()
                .map_err(|_| Error::Unavailable)?
                .published_association
        {
            return Err(Error::Missing);
        }
        Ok(entry)
    }

    pub(crate) fn list<T>(
        &self,
        authority: &Authority,
        principal: &Principal,
        handoff: impl FnOnce(Vec<Summary>, &[GrantId]) -> T,
    ) -> Result<T, Error> {
        let actor = authority.actor(principal)?;
        let mut book = self.book.lock().map_err(|_| Error::Unavailable)?;
        book.prune();
        let mut held = Vec::new();
        let mut rows = Vec::new();
        let mut grants = Vec::new();
        for entry in book.entries.values() {
            if !entry.visible_to(&actor, principal.grant())
                || authority.actor(&entry.creator).is_err()
            {
                continue;
            }
            let current = entry.state.lock().map_err(|_| Error::Unavailable)?;
            if current.hidden
                || !*entry.claimed.borrow()
                || entry.managed && !current.published_association
            {
                continue;
            }
            rows.push(entry.summary(&current));
            grants.push(entry.creator());
            held.push(current);
        }
        Ok(handoff(rows, &grants))
    }

    pub(crate) fn list_all<T>(
        &self,
        authority: &Authority,
        principal: &Principal,
        handoff: impl FnOnce(Vec<Summary>, &[GrantId]) -> T,
    ) -> Result<T, Error> {
        let actor = authority.actor(principal)?;
        if !matches!(actor, Actor::Administrator(_) | Actor::Local) {
            return Err(AccessError::Forbidden.into());
        }
        let mut book = self.book.lock().map_err(|_| Error::Unavailable)?;
        book.prune();
        let mut held = Vec::new();
        let mut rows = Vec::new();
        let mut grants = Vec::new();
        for entry in book.entries.values() {
            if authority.actor(&entry.creator).is_err() {
                continue;
            }
            let current = entry.state.lock().map_err(|_| Error::Unavailable)?;
            if current.hidden || current.closing || current.finished_at.is_some() {
                continue;
            }
            rows.push(entry.summary(&current));
            grants.push(entry.creator());
            held.push(current);
        }
        Ok(handoff(rows, &grants))
    }

    pub(crate) fn disconnect_admin(
        &self,
        authority: &Authority,
        actor: &Principal,
        handle: &str,
    ) -> Result<(Arc<Entry>, OperationPermit), Error> {
        let caller = authority.actor(actor)?;
        if !matches!(caller, Actor::Administrator(_) | Actor::Local) {
            return Err(AccessError::Forbidden.into());
        }
        let entry = {
            let mut book = self.book.lock().map_err(|_| Error::Unavailable)?;
            book.prune();
            book.entries.get(handle).cloned().ok_or(Error::Missing)?
        };
        let mut current = entry.state.lock().map_err(|_| Error::Unavailable)?;
        if current.hidden || current.closing || current.finished_at.is_some() {
            return Err(Error::Missing);
        }
        let proof = authority.admit(actor, Some(entry.creator()))?;
        let hide = !*entry.claimed.borrow();
        entry.begin_close(&mut current, hide);
        drop(current);
        Ok((entry, proof))
    }

    pub(crate) fn retire(&self, grants: &[GrantId]) {
        let Ok(mut book) = self.book.lock() else {
            return;
        };
        for entry in book.entries.values() {
            if grants.contains(&entry.creator()) {
                entry.signal_stop(true);
            }
        }
        book.prune();
    }

    pub(crate) fn force_effects(&self, grants: &[GrantId]) {
        let Ok(book) = self.book.lock() else { return };
        for entry in book.entries.values() {
            if let Ok(mut current) = entry.state.lock()
                && current.busy.is_some_and(|actor| grants.contains(&actor))
            {
                entry.begin_close(&mut current, false);
            }
        }
    }

    pub(crate) async fn shutdown(&self) {
        let entries = {
            let Ok(mut book) = self.book.lock() else {
                return;
            };
            book.closed = true;
            book.entries.values().cloned().collect::<Vec<_>>()
        };
        for entry in &entries {
            entry.signal_stop(true);
        }
        for entry in entries {
            entry.wait_closed().await;
        }
    }
}

impl Book {
    fn prune(&mut self) {
        let now = Instant::now();
        let entries: Vec<_> = self.entries.values().cloned().collect();
        let mut finished_groups = [Vec::new(), Vec::new()];
        for entry in &entries {
            let Ok(mut current) = entry.state.lock() else {
                self.entries.remove(entry.handle());
                continue;
            };
            let Some(finished) = current.finished_at else {
                continue;
            };
            let claimed = *entry.claimed.borrow();
            let expired = if claimed {
                now.duration_since(finished) >= SUMMARY_AGE
            } else {
                now >= entry.claim_deadline
            };
            if current.hidden || expired {
                current.hidden = true;
                self.entries.remove(entry.handle());
                continue;
            }
            // A GET can already hold this entry outside the book. Keep its claim
            // locked until pruning has committed against the selected group.
            finished_groups[usize::from(claimed)].push((finished, entry.handle(), current));
        }
        for mut group in finished_groups {
            group.sort_unstable_by_key(|(finished, handle, _)| (*finished, *handle));
            let excess = group.len().saturating_sub(TOTAL_CONNECTIONS);
            for (_, handle, mut current) in group.into_iter().take(excess) {
                current.hidden = true;
                self.entries.remove(handle);
            }
        }
    }
}

impl Entry {
    pub(crate) fn handle(&self) -> &str {
        &self.handle
    }

    pub(crate) fn creator(&self) -> GrantId {
        self.creator.grant()
    }

    fn visible_to(&self, actor: &Actor, grant: GrantId) -> bool {
        if self.managed {
            return self.creator() == grant;
        }
        actor == &self.owner || matches!(actor, Actor::Administrator(_))
    }

    pub(crate) fn publish_start<T>(&self, handoff: impl FnOnce() -> T) -> Result<T, Error> {
        let current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.closing || current.hidden {
            return Err(Error::Missing);
        }
        Ok(handoff())
    }

    pub(crate) fn snapshot<T>(
        &self,
        publish: impl FnOnce(Summary) -> (T, bool),
    ) -> Result<T, Error> {
        let mut current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.hidden {
            return Err(Error::Missing);
        }
        let acquired = *self.claimed.borrow();
        if !acquired && Instant::now() >= self.claim_deadline {
            self.begin_close(&mut current, true);
            return Err(Error::Missing);
        }
        let (result, published) = publish(self.summary(&current));
        if published && !acquired {
            self.claimed.send_replace(true);
        }
        Ok(result)
    }

    pub(crate) fn disconnect(
        &self,
        authority: &Authority,
        actor: &Principal,
    ) -> Result<OperationPermit, Error> {
        let mut current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.hidden {
            return Err(Error::Missing);
        }
        let proof = authority.admit(actor, Some(self.creator()))?;
        if self.managed && current.display_uses != 0 {
            return Err(Error::Busy);
        }
        let hide = !*self.claimed.borrow();
        self.begin_close(&mut current, hide);
        Ok(proof)
    }

    pub(crate) fn publish_report<T>(
        &self,
        job: u64,
        publish: impl FnOnce(Format, Bytes) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.closing || current.hidden || !*self.claimed.borrow() {
            return Err(Error::Missing);
        }
        let report = current
            .reports
            .iter()
            .find(|report| report.summary.id == job)
            .ok_or(Error::Missing)?;
        let bytes = report.artifact.clone().ok_or(Error::Missing)?;
        publish(report.summary.format, bytes)
    }

    pub(crate) fn publish_pdf<T>(
        &self,
        job: u64,
        publish: impl FnOnce(Bytes) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.closing || current.hidden || !*self.claimed.borrow() {
            return Err(Error::Missing);
        }
        let report = current
            .reports
            .iter()
            .find(|report| report.summary.id == job)
            .ok_or(Error::Missing)?;
        if !report.summary.available {
            return Err(Error::Missing);
        }
        let bytes = report.pdf.clone().ok_or(Error::Missing)?;
        publish(bytes)
    }

    pub(crate) fn pdf_options(&self) -> &pdf::PdfOptions {
        &self.pdf_options
    }

    pub(crate) fn pdf_pages(
        &self,
        job: u64,
    ) -> Result<Arc<Vec<ts5250_scs::model::LogicalPage>>, Error> {
        let current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.closing || current.hidden || !*self.claimed.borrow() {
            return Err(Error::Missing);
        }
        let report = current
            .reports
            .iter()
            .find(|report| report.summary.id == job)
            .ok_or(Error::Missing)?;
        if !report.summary.available {
            return Err(Error::Missing);
        }
        report.pages.clone().ok_or(Error::Missing)
    }

    pub(crate) fn publish_receipt<T>(&self, publish: impl FnOnce() -> T) -> Result<T, Error> {
        let current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.hidden {
            return Err(Error::Missing);
        }
        Ok(publish())
    }

    pub(crate) fn publish_available_job<T>(
        &self,
        job: u64,
        publish: impl FnOnce() -> T,
    ) -> Result<T, Error> {
        let current = self.state.lock().map_err(|_| Error::Unavailable)?;
        if current.closing || current.hidden || !*self.claimed.borrow() {
            return Err(Error::Missing);
        }
        if !current
            .reports
            .iter()
            .any(|r| r.summary.id == job && r.summary.available)
        {
            return Err(Error::Missing);
        }
        Ok(publish())
    }

    pub(crate) async fn wait_closed(&self) {
        let _ = self
            .finished
            .subscribe()
            .wait_for(|finished| *finished)
            .await;
    }

    fn summary(&self, current: &State) -> Summary {
        Summary {
            handle: self.handle.clone(),
            label: self.label.clone(),
            owner: actor_owner(&self.owner),
            state: current.phase,
            failure: current.error,
            jobs: current
                .reports
                .iter()
                .map(|report| report.summary.clone())
                .collect(),
            evicted_jobs: current.evicted,
            last_evicted_job: current.last_evicted,
            last_decision: current.last_decision,
            abandoned_decision: current.abandoned_decision,
        }
    }

    fn signal_stop(&self, hide: bool) {
        if let Ok(mut current) = self.state.lock() {
            self.begin_close(&mut current, hide);
        }
    }

    fn begin_close(&self, current: &mut State, hide: bool) {
        current.hidden |= hide;
        current.closing = true;
        if current.finished_at.is_none() {
            current.phase = Phase::Closing;
        }
        current.reports.clear();
        current.bytes = 0;
        self.device.send_replace(DeviceState::Unavailable);
        self.stop.send_replace(true);
    }

    async fn expire_unclaimed(&self) {
        time::sleep_until(self.claim_deadline).await;
        if let Ok(mut current) = self.state.lock()
            && !*self.claimed.borrow()
        {
            self.begin_close(&mut current, true);
            return;
        }
        std::future::pending::<()>().await;
    }

    async fn run(
        self: &Arc<Self>,
        authority: Authority,
        (transport, options, policy): Plan,
        startup: OperationPermit,
        rendering: Arc<Semaphore>,
        mut incoming: mpsc::Receiver<decision::Request>,
    ) {
        let mut stopping = self.stop.subscribe();
        let connected = tokio::select! {
            biased;
            _ = stopping.wait_for(|stop| *stop) => None,
            _ = self.expire_unclaimed() => None,
            result = async {
                if authority.actor(&self.creator).is_err() {
                    return None;
                }
                Some(PrinterSession::connect(&transport, options, SessionTiming::default(), policy).await)
            } => result,
        };
        drop(startup);
        let end = match connected {
            Some(Ok(mut session)) => {
                let end = self
                    .read_reports(&authority, &mut session, rendering, &mut incoming)
                    .await;
                self.signal_stop(false);
                session.close().await;
                end
            }
            Some(Err(error)) => Some(failure(&error)),
            None => None,
        };
        self.finish(end);
        incoming.close();
        while let Ok(pending) = incoming.try_recv() {
            pending.reject();
        }
    }

    async fn read_reports(
        self: &Arc<Self>,
        authority: &Authority,
        session: &mut PrinterSession,
        rendering: Arc<Semaphore>,
        incoming: &mut mpsc::Receiver<decision::Request>,
    ) -> Option<&'static str> {
        enum Activity {
            Decide(decision::Request),
            Report(PrinterJob),
        }
        let mut stopping = self.stop.subscribe();
        let mut updates = session.subscribe();
        loop {
            let native = updates.latest();
            let phase = match native {
                PrinterState::Starting | PrinterState::AwaitingDeviceRequest => Phase::Connecting,
                PrinterState::Ready(_) => Phase::Ready,
                PrinterState::WaitingForOutput(_) => Phase::WaitingForOutput,
                PrinterState::ResolvingOutput(_) => Phase::ResolvingOutput,
                PrinterState::Closed(PrinterEnd::Failure(error)) => return Some(failure(&error)),
                PrinterState::Closed(_) => return None,
            };
            {
                let Ok(mut current) = self.state.lock() else {
                    return Some("unavailable");
                };
                if current.closing {
                    return None;
                }
                let awaiting_device = matches!(*self.device.borrow(), DeviceState::Starting);
                if awaiting_device
                    && let Some(startup) = session.startup()
                    && let PrinterStartup::Ready { device, .. } = &*startup
                {
                    let name = String::from_utf16(device)
                        .ok()
                        .and_then(|text| AssociatedDeviceName::new(&text).ok());
                    self.device
                        .send_replace(name.map_or(DeviceState::Unavailable, |name| {
                            DeviceState::Ready {
                                name,
                                native: session.subscribe(),
                            }
                        }));
                }
                current.phase = phase;
                if let PrinterState::WaitingForOutput(job) = native {
                    current.held_job = Some(job.get());
                }
            }
            let activity = tokio::select! {
                biased;
                _ = stopping.wait_for(|stop| *stop) => return None,
                _ = self.expire_unclaimed(), if !*self.claimed.borrow() => return None,
                changed = updates.changed() => {
                    if changed.is_none() {
                        return Some("connection");
                    }
                    continue;
                },
                request = incoming.recv() => match request {
                    Some(request) => Activity::Decide(request),
                    None => return None,
                },
                job = session.next_job() => match job {
                    Some(job) => Activity::Report(job),
                    None => continue,
                },
            };
            let job = match activity {
                Activity::Report(job) => job,
                Activity::Decide(request) => {
                    self.decide(authority, session, request).await;
                    continue;
                }
            };
            let auto_pdf_target = self
                .auto_pdf_directory
                .as_ref()
                .map(|dir| (dir.clone(), self.target.session.as_str().to_string()));
            let auto_print_printer = self.auto_print_printer.clone();
            let auto_cancelled = Arc::new(AtomicBool::new(false));
            struct CancelOnDrop(Option<Arc<AtomicBool>>);
            impl Drop for CancelOnDrop {
                fn drop(&mut self) {
                    if let Some(flag) = self.0.take() {
                        flag.store(true, Ordering::SeqCst);
                    }
                }
            }
            let mut cancel_guard = CancelOnDrop(Some(auto_cancelled.clone()));
            let host_label = match &*self.device.borrow() {
                DeviceState::Ready { name, .. } => Some(name.as_str().to_owned()),
                _ => Some(self.label.as_str().to_owned()),
            };
            let report_context = ReportContext {
                label: self.label.as_str().to_owned(),
                host: host_label,
                session_id: self.target.session.as_str().to_owned(),
                ccsid: self.ccsid,
                pdf_options: self.pdf_options.clone(),
            };
            let report = tokio::select! {
                biased;
                _ = stopping.wait_for(|stop| *stop) => {
                    auto_cancelled.store(true, Ordering::SeqCst);
                    return None;
                }
                _ = self.expire_unclaimed(), if !*self.claimed.borrow() => {
                    auto_cancelled.store(true, Ordering::SeqCst);
                    return None;
                }
                report = Report::prepare(
                    job,
                    report_context,
                    rendering.clone(),
                    auto_pdf_target,
                    auto_print_printer,
                    auto_cancelled.clone(),
                ) => report,
            };
            cancel_guard.0.take();
            if matches!(session.state(), PrinterState::Closed(_)) {
                continue;
            }
            let auto_choice = match (&report.summary.auto_pdf, &report.summary.auto_print) {
                (None, None) => None,
                (pdf_out, print_out) => {
                    let pdf_ok = pdf_out.as_ref().is_none_or(|o| o.status == "written");
                    let print_ok = print_out.as_ref().is_none_or(|o| o.status == "printed");
                    Some(if pdf_ok && print_ok {
                        Choice::Written
                    } else {
                        Choice::Cancel
                    })
                }
            };
            let mut report = report;
            let auto_action = if let Some(choice) = auto_choice {
                report
                    .token
                    .take()
                    .map(|token| (report.summary.id, token, choice))
            } else {
                None
            };
            {
                let Ok(mut current) = self.state.lock() else {
                    return Some("unavailable");
                };
                if current.closing {
                    return None;
                }
                current.retain(report);
                if let Some((job_id, _, _)) = &auto_action {
                    current.held_job = Some(*job_id);
                    current.busy = Some(self.creator.grant());
                }
            }
            if let Some((job_id, token, choice)) = auto_action {
                self.auto_decide(authority, session, job_id, token, choice)
                    .await;
            }
        }
    }

    fn finish(&self, error: Option<&'static str>) {
        if let Ok(mut current) = self.state.lock() {
            current.phase = if error.is_some() {
                Phase::Failed
            } else {
                Phase::Closed
            };
            current.error = error;
            self.device.send_replace(DeviceState::Unavailable);
            current.busy = None;
            if let Some(held) = current.held_job.take() {
                current.abandoned_decision = Some(Receipt::unsent(held));
            }
            current.closing = true;
            current.reports.clear();
            current.bytes = 0;
            current.finished_at = Some(Instant::now());
            self.finished.send_replace(true);
        }
    }
}

impl State {
    fn retain(&mut self, report: Report) {
        let size = report.bytes();
        while self.reports.len() >= REPORT_COUNT || self.bytes + size > REPORT_BYTES {
            let Some(old) = self.reports.pop_front() else {
                return;
            };
            self.bytes -= old.bytes();
            self.evicted = self.evicted.saturating_add(1);
            self.last_evicted = Some(old.summary.id);
        }
        self.bytes += size;
        if report.token.is_some() {
            self.held_job = Some(report.summary.id);
        }
        self.reports.push_back(report);
    }
}

fn actor_owner(actor: &Actor) -> String {
    match actor {
        Actor::Local => "local".to_owned(),
        Actor::User(id) | Actor::Administrator(id) => id.as_str().to_owned(),
    }
}

fn failure(error: &PrinterSessionError) -> &'static str {
    match error {
        PrinterSessionError::ConfirmationTimeout => "confirmation_timeout",
        PrinterSessionError::Connection(PrinterConnectionError::HoldLimit) => "hold_limit",
        PrinterSessionError::ReportQueueFull => "report_queue_full",
        _ => "connection",
    }
}
