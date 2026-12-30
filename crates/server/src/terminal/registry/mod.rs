//! Each registered entry has one connection owner and at most one admitted input job.
//! Registry and entry locks are short. Workers settle native effects before releasing permits.
mod native;
mod runner;

use super::{
    ConnectPlan, DisplayProtocol, DisplayVersion, Error, INPUT_WAIT, OpenMeta, Publication,
    SavedAction, SessionState, TerminalPlan, mark_version, random_handle,
    saved_display::{FailedConnection, Frame, VersionedFrame, input_token},
};
use crate::{
    authority::{Authority, Error as AccessError, GrantId, OperationPermit, Principal},
    settings::{Actor, Label},
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, Weak},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    time::Instant,
};
use ts5250_tn3270::telnet::Mode as Mode3270;
use ts5250_tn5250::session::client::SessionUpdates;

const TOTAL_CONNECTIONS: usize = 32;
const OWNER_CONNECTIONS: usize = 4;
const HISTORY_LIMIT: usize = 32;
const HISTORY_AGE: Duration = Duration::from_secs(30);
const ACQUISITION_WAIT: Duration = Duration::from_secs(10);
const HTTP_SAVED_OPERATIONS: usize = 8;

pub(crate) struct Registry {
    book: Mutex<Book>,
    http: Arc<Semaphore>,
    printers: Arc<crate::printer::Registry>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::with_printers(Arc::new(crate::printer::Registry::default()))
    }
}

#[derive(Default)]
struct Book {
    closed: bool,
    entries: BTreeMap<String, Arc<RegisteredTerminal>>,
}

pub(crate) struct RegisteredTerminal {
    handle: String,
    label: Label,
    protocol: DisplayProtocol,
    katakana_variant: Option<String>,
    owner: Actor,
    creator: Principal,
    connected_at: u64,
    state: Mutex<EntryState>,
    input: mpsc::Sender<runner::Job>,
    stop: watch::Sender<bool>,
    finished: watch::Sender<bool>,
    claimed: watch::Sender<bool>,
    updates_seq: watch::Sender<u64>,
    claim_deadline: Instant,
}

struct EntryState {
    phase: Phase,
    association: PrinterAssociation,
    published: Option<(NativeVersion, u64)>,
    closing: bool,
    busy: Option<GrantId>,
    finished_at: Option<Instant>,
    reserved_by: Option<String>,
    reserved_rev: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssociationIssue {
    Failed,
    Timeout,
}

impl AssociationIssue {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::Timeout => "timeout",
        }
    }
}

enum PrinterAssociation {
    None,
    Device,
    Starting,
    Unavailable(AssociationIssue),
    Linked(Weak<crate::printer::Entry>),
}

pub(crate) enum AssociationView {
    None,
    Device,
    Connecting,
    Unavailable(Option<AssociationIssue>),
    Linked(Arc<crate::printer::Entry>),
}

enum Phase {
    Connecting,
    Live(SessionUpdates),
    Saved(Option<(NativeVersion, Arc<Frame>)>),
    Failed(Option<FailedConnection>),
    Closed,
}

#[derive(Clone, PartialEq, Eq)]
enum NativeVersion {
    Tn5250(DisplayVersion),
    Tn3270 {
        generation: u64,
        mode: Mode3270,
    },
    Vt {
        generation: u64,
        input: u64,
        title_rev: u64,
        alarm_count: u64,
    },
}

impl NativeVersion {
    fn input(&self) -> Option<u64> {
        match self {
            Self::Vt { input, .. } => Some(*input),
            _ => None,
        }
    }
}

enum ExpectedVersion {
    Screen(NativeVersion),
    VtInput(u64),
}

impl ExpectedVersion {
    fn matches(&self, current: Option<&NativeVersion>) -> bool {
        match self {
            Self::Screen(wanted) => current == Some(wanted),
            Self::VtInput(wanted) => current.and_then(NativeVersion::input) == Some(*wanted),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct ListedTerminal {
    pub(crate) handle: String,
    pub(crate) label: Label,
    pub(crate) state: &'static str,
    pub(crate) protocol: DisplayProtocol,
    pub(crate) owner: String,
    pub(crate) connected_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reserved_by: Option<String>,
}

pub(crate) struct ListedTerminals {
    pub(crate) rows: Vec<ListedTerminal>,
    pub(crate) entries: Vec<Arc<RegisteredTerminal>>,
}

pub(crate) enum RegistryError {
    Access(AccessError),
    Terminal(Error),
}

impl From<AccessError> for RegistryError {
    fn from(error: AccessError) -> Self {
        Self::Access(error)
    }
}

impl From<Error> for RegistryError {
    fn from(error: Error) -> Self {
        Self::Terminal(error)
    }
}

impl Registry {
    pub(crate) fn with_printers(printers: Arc<crate::printer::Registry>) -> Self {
        Self {
            book: Mutex::default(),
            http: Arc::new(Semaphore::new(HTTP_SAVED_OPERATIONS)),
            printers,
        }
    }

    pub(crate) fn reserve_http(&self) -> Result<OwnedSemaphorePermit, Error> {
        self.http
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)
    }

    pub(crate) fn start(
        self: &Arc<Self>,
        authority: Authority,
        creator: Principal,
        label: Label,
        plan: TerminalPlan,
    ) -> Result<Arc<RegisteredTerminal>, RegistryError> {
        let TerminalPlan {
            connect: plan,
            katakana_variant,
        } = plan;
        let owner = authority.actor(&creator)?;
        let handle = random_handle()?;
        let mut book = self.book.lock().expect("terminal registry");
        book.prune();
        if book.closed || book.entries.contains_key(&handle) {
            return Err(Error::Unavailable.into());
        }
        let mut live = 0;
        let mut owned = 0;
        for entry in book.entries.values() {
            if entry
                .state
                .lock()
                .expect("registered terminal")
                .finished_at
                .is_none()
            {
                live += 1;
                owned += usize::from(entry.owner == owner);
            }
        }
        if live >= TOTAL_CONNECTIONS || owned >= OWNER_CONNECTIONS {
            return Err(Error::Busy.into());
        }
        let startup = authority.admit(&creator, None)?;
        let association = match &plan {
            ConnectPlan::Tn5250(plan) if plan.2.is_some() => PrinterAssociation::Starting,
            ConnectPlan::Tn5250(plan) if plan.1.associated_printer.is_some() => {
                PrinterAssociation::Device
            }
            _ => PrinterAssociation::None,
        };
        let (input, incoming) = mpsc::channel(1);
        let (stop, stopping) = watch::channel(false);
        let (claimed, acquiring) = watch::channel(false);
        let connected_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let entry = Arc::new(RegisteredTerminal {
            handle: handle.clone(),
            label,
            protocol: plan.protocol(),
            katakana_variant,
            owner,
            creator,
            connected_at,
            state: Mutex::new(EntryState {
                phase: Phase::Connecting,
                association,
                published: None,
                closing: false,
                busy: None,
                finished_at: None,
                reserved_by: None,
                reserved_rev: 0,
            }),
            input,
            stop,
            finished: watch::channel(false).0,
            claimed,
            updates_seq: watch::channel(0).0,
            claim_deadline: Instant::now() + ACQUISITION_WAIT,
        });
        book.entries.insert(handle, entry.clone());
        let runner = runner::Runner {
            registry: Arc::downgrade(self),
            printers: self.printers.clone(),
            entry: entry.clone(),
            authority,
            incoming,
            stopping,
            acquiring,
        };
        tokio::spawn(runner.run(plan, startup));
        Ok(entry)
    }

    pub(crate) fn find(
        &self,
        authority: &Authority,
        principal: &Principal,
        handle: &str,
    ) -> Result<Arc<RegisteredTerminal>, RegistryError> {
        let actor = authority.actor(principal)?;
        let entry = {
            let mut book = self.book.lock().expect("terminal registry");
            book.prune();
            book.entries.get(handle).cloned().ok_or(Error::Missing)?
        };
        if !can_see(&actor, &entry.owner) {
            return Err(AccessError::Forbidden.into());
        }
        authority.actor(&entry.creator)?;
        if entry.state.lock().expect("registered terminal").closing {
            return Err(Error::Missing.into());
        }
        Ok(entry)
    }

    pub(crate) fn list(
        &self,
        authority: &Authority,
        principal: &Principal,
    ) -> Result<ListedTerminals, RegistryError> {
        let actor = authority.actor(principal)?;
        self.collect_listed(authority, |entry| entry.owner == actor)
    }

    pub(crate) fn list_all(
        &self,
        authority: &Authority,
        principal: &Principal,
    ) -> Result<ListedTerminals, RegistryError> {
        let actor = authority.actor(principal)?;
        if !matches!(actor, Actor::Administrator(_) | Actor::Local) {
            return Err(AccessError::Forbidden.into());
        }
        self.collect_listed(authority, |_| true)
    }

    fn collect_listed(
        &self,
        authority: &Authority,
        include: impl Fn(&RegisteredTerminal) -> bool,
    ) -> Result<ListedTerminals, RegistryError> {
        let entries: Vec<_> = {
            let mut book = self.book.lock().expect("terminal registry");
            book.prune();
            book.entries.values().cloned().collect()
        };
        let mut listed = ListedTerminals {
            rows: Vec::new(),
            entries: Vec::new(),
        };
        for entry in entries {
            if !include(&entry) || authority.actor(&entry.creator).is_err() {
                continue;
            }
            let state = entry.state.lock().expect("registered terminal");
            if state.closing {
                continue;
            }
            let phase = match &state.phase {
                Phase::Connecting => "connecting",
                Phase::Failed(_) => "failed",
                Phase::Closed => "closed",
                Phase::Saved(_) => "open",
                Phase::Live(updates) => match updates.latest() {
                    SessionState::Live { .. } => "open",
                    SessionState::Closed(_) => "closed",
                },
            };
            listed.rows.push(ListedTerminal {
                handle: entry.handle.clone(),
                label: entry.label.clone(),
                state: phase,
                protocol: entry.protocol,
                owner: actor_owner(&entry.owner),
                connected_at: entry.connected_at,
                reserved_by: state.reserved_by.clone(),
            });
            drop(state);
            listed.entries.push(entry);
        }
        Ok(listed)
    }

    #[allow(dead_code)]
    pub(crate) fn set_reserved(&self, handle: &str, by: Option<String>) -> Result<(), Error> {
        let entry = {
            let mut book = self.book.lock().expect("terminal registry");
            book.prune();
            book.entries.get(handle).cloned().ok_or(Error::Missing)?
        };
        let mut state = entry.state.lock().expect("registered terminal");
        if state.closing {
            return Err(Error::Missing);
        }
        if state.reserved_by != by {
            state.reserved_by = by;
            state.reserved_rev = state.reserved_rev.wrapping_add(1);
            entry.notify_update();
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub(crate) fn reserved_by(&self, handle: &str) -> Result<Option<String>, Error> {
        let entry = {
            let mut book = self.book.lock().expect("terminal registry");
            book.prune();
            book.entries.get(handle).cloned().ok_or(Error::Missing)?
        };
        let state = entry.state.lock().expect("registered terminal");
        if state.closing {
            return Err(Error::Missing);
        }
        Ok(state.reserved_by.clone())
    }

    /// Hold each listed entry through handoff so explicit close and publication
    /// have one ordering. Serialize before entering this short lock scope.
    pub(crate) fn publish_list<T>(
        &self,
        entries: &[Arc<RegisteredTerminal>],
        handoff: impl FnOnce() -> T,
    ) -> Result<T, Error> {
        let book = self.book.lock().expect("terminal registry");
        let mut held = Vec::with_capacity(entries.len());
        for entry in entries {
            if !book
                .entries
                .get(entry.handle())
                .is_some_and(|installed| Arc::ptr_eq(installed, entry))
            {
                return Err(Error::Missing);
            }
            let state = entry.state.lock().expect("registered terminal");
            if state.closing {
                return Err(Error::Missing);
            }
            held.push(state);
        }
        Ok(handoff())
    }

    pub(crate) fn cancel_startups(&self, grants: &[GrantId]) {
        self.signal(|entry, state| {
            grants.contains(&entry.creator()) && matches!(state.phase, Phase::Connecting)
        });
    }

    pub(crate) fn force_effects(&self, grants: &[GrantId]) {
        self.signal(|entry, state| {
            matches!(state.phase, Phase::Connecting) && grants.contains(&entry.creator())
                || state.busy.is_some_and(|actor| {
                    grants.contains(&actor) || grants.contains(&entry.creator())
                })
        });
    }

    pub(crate) fn retire(&self, grants: &[GrantId]) {
        self.signal(|entry, _| grants.contains(&entry.creator()));
    }

    fn signal(&self, needed: impl Fn(&RegisteredTerminal, &EntryState) -> bool) {
        let mut book = self.book.lock().expect("terminal registry");
        book.entries.retain(|_, entry| {
            let mut state = entry.state.lock().expect("registered terminal");
            if needed(entry, &state) {
                entry.begin_close(&mut state);
            }
            !state.closing || state.finished_at.is_none()
        });
    }

    pub(crate) async fn shutdown(&self) {
        let entries: Vec<_> = {
            let mut book = self.book.lock().expect("terminal registry");
            book.closed = true;
            book.entries.values().cloned().collect()
        };
        for entry in &entries {
            entry.signal_stop();
        }
        for entry in entries {
            entry.wait_closed().await;
        }
    }

    pub(crate) fn forget_closed(&self, entry: &Arc<RegisteredTerminal>) {
        let mut book = self.book.lock().expect("terminal registry");
        if book
            .entries
            .get(entry.handle())
            .is_some_and(|installed| Arc::ptr_eq(installed, entry))
            && entry
                .state
                .lock()
                .expect("registered terminal")
                .finished_at
                .is_some()
        {
            book.entries.remove(entry.handle());
        }
    }

    fn settled(registry: &Weak<Self>, entry: &Arc<RegisteredTerminal>, final_phase: Phase) {
        if let Some(registry) = registry.upgrade() {
            let mut book = registry.book.lock().expect("terminal registry");
            let closing = {
                let mut current = entry.state.lock().expect("registered terminal");
                current.phase = final_phase;
                current.busy = None;
                current.finished_at = Some(Instant::now());
                current.closing
            };
            if closing {
                book.entries.remove(entry.handle());
            }
            book.prune();
        }
        entry.finished.send_replace(true);
        entry.notify_update();
    }
}

impl Book {
    fn prune(&mut self) {
        let now = Instant::now();
        let mut recent = Vec::new();
        self.entries.retain(|handle, entry| {
            let state = entry.state.lock().expect("registered terminal");
            if let Some(at) = state.finished_at {
                if now.duration_since(at) >= HISTORY_AGE {
                    return false;
                }
                recent.push((at, handle.clone()));
            }
            true
        });
        if recent.len() > HISTORY_LIMIT {
            let extra = recent.len() - HISTORY_LIMIT;
            recent.sort_unstable();
            for (_, handle) in recent.into_iter().take(extra) {
                self.entries.remove(&handle);
            }
        }
    }
}

fn can_see(actor: &Actor, owner: &Actor) -> bool {
    actor == owner || matches!(actor, Actor::Administrator(_))
}

fn actor_owner(actor: &Actor) -> String {
    match actor {
        Actor::Local => "local".to_owned(),
        Actor::User(id) | Actor::Administrator(id) => id.as_str().to_owned(),
    }
}

impl RegisteredTerminal {
    pub(crate) fn handle(&self) -> &str {
        &self.handle
    }

    pub(crate) fn creator(&self) -> GrantId {
        self.creator.grant()
    }

    pub(crate) fn protocol(&self) -> DisplayProtocol {
        self.protocol
    }

    fn admit_step(&self, authority: &Authority, actor: &Principal) -> Option<OperationPermit> {
        let state = self.state.lock().expect("registered terminal");
        if state.closing || state.busy != Some(actor.grant()) {
            return None;
        }
        authority.admit(actor, Some(self.creator())).ok()
    }

    pub(crate) fn publish_response<T>(&self, handoff: impl FnOnce() -> T) -> Result<T, Error> {
        let state = self.state.lock().expect("registered terminal");
        if state.closing {
            return Err(Error::Missing);
        }
        Ok(handoff())
    }

    /// Hold the display through handoff so an associated handle cannot escape a closing display.
    pub(crate) fn publish_association<T>(
        &self,
        handoff: impl FnOnce(AssociationView) -> T,
    ) -> Result<T, Error> {
        let state = self.state.lock().expect("registered terminal");
        if state.closing || !*self.claimed.borrow() {
            return Err(Error::Missing);
        }
        let view = match &state.association {
            PrinterAssociation::None => AssociationView::None,
            PrinterAssociation::Device => AssociationView::Device,
            PrinterAssociation::Starting if state.finished_at.is_none() => {
                AssociationView::Connecting
            }
            PrinterAssociation::Starting => AssociationView::Unavailable(None),
            PrinterAssociation::Unavailable(issue) => AssociationView::Unavailable(Some(*issue)),
            PrinterAssociation::Linked(printer) => match &state.phase {
                Phase::Live(updates)
                    if matches!(
                        updates.latest(),
                        ts5250_tn5250::session::client::SessionState::Live { .. }
                    ) =>
                {
                    printer
                        .upgrade()
                        .map_or(AssociationView::Unavailable(None), AssociationView::Linked)
                }
                _ => AssociationView::Unavailable(None),
            },
        };
        Ok(handoff(view))
    }

    /// A first authorized view proves the caller received the newly issued handle.
    pub(crate) fn claim(
        &self,
        authority: &Authority,
        actor: &Principal,
    ) -> Result<(), RegistryError> {
        let mut state = self.state.lock().expect("registered terminal");
        let _admitted = authority.admit(actor, Some(self.creator()))?;
        if state.closing {
            return Err(Error::Missing.into());
        }
        if !*self.claimed.borrow() {
            if Instant::now() >= self.claim_deadline && state.finished_at.is_none() {
                self.begin_close(&mut state);
                return Err(Error::Missing.into());
            }
            self.claimed.send_replace(true);
        }
        Ok(())
    }

    fn begin_close(&self, state: &mut EntryState) {
        if !state.closing {
            state.closing = true;
            self.stop.send_replace(true);
            self.notify_update();
        }
    }

    fn signal_stop(&self) {
        self.begin_close(&mut self.state.lock().expect("registered terminal"));
    }

    pub(crate) fn disconnect(
        &self,
        authority: &Authority,
        actor: &Principal,
    ) -> Result<OperationPermit, RegistryError> {
        let mut state = self.state.lock().expect("registered terminal");
        let permit = authority.admit(actor, Some(self.creator()))?;
        self.begin_close(&mut state);
        Ok(permit)
    }

    pub(crate) async fn wait_closed(&self) {
        let _ = self.finished.subscribe().wait_for(|closed| *closed).await;
    }

    pub(crate) fn enqueue(
        &self,
        authority: &Authority,
        actor: Principal,
        wanted: &str,
        action: SavedAction,
    ) -> Result<oneshot::Receiver<super::Mutation>, RegistryError> {
        let mut state = self.state.lock().expect("registered terminal");
        if state.closing {
            return Err(Error::Missing.into());
        }
        if state.busy.is_some() {
            return Err(Error::Busy.into());
        }
        if state.finished_at.is_some() {
            return Err(Error::Missing.into());
        }
        let (native, revision) = state.published.as_ref().ok_or(Error::Stale)?;
        let expected = if action.uses_vt_input_version() {
            let input = native.input().ok_or(Error::Stale)?;
            if wanted != input_token(input) {
                return Err(Error::Stale.into());
            }
            ExpectedVersion::VtInput(input)
        } else {
            if wanted != revision.to_string() {
                return Err(Error::Stale.into());
            }
            ExpectedVersion::Screen(native.clone())
        };
        // This preliminary check holds only through enqueue; the worker re-admits at execution.
        let _preflight = authority.admit(&actor, Some(self.creator()))?;
        let (result, response) = oneshot::channel();
        let actor_id = actor.grant();
        let job = runner::Job {
            actor,
            expected,
            action,
            result,
            deadline: Instant::now() + INPUT_WAIT,
        };
        self.input.try_send(job).map_err(|_| Error::Unavailable)?;
        state.busy = Some(actor_id);
        Ok(response)
    }

    pub(crate) fn publication(&self) -> Result<Option<Publication>, Error> {
        self.current(None)
    }

    fn current(&self, wanted: Option<&NativeVersion>) -> Result<Option<Publication>, Error> {
        let mut state = self.state.lock().expect("registered terminal");
        if state.closing {
            return Ok(wanted.is_none().then_some(Publication::Closed));
        }
        let latest = match &state.phase {
            Phase::Connecting => return Ok(wanted.is_none().then_some(Publication::Connecting)),
            Phase::Failed(reason) => {
                return Ok(wanted
                    .is_none()
                    .then_some(reason.map_or(Publication::Failed, Publication::FailedWith)));
            }
            Phase::Closed => return Ok(wanted.is_none().then_some(Publication::Closed)),
            Phase::Live(updates) => updates.latest(),
            Phase::Saved(current) => {
                let frame = match current {
                    Some((version, frame)) if wanted.is_none_or(|wanted| wanted == version) => {
                        let version = version.clone();
                        let frame = frame.clone();
                        let display = mark_version(&mut state.published, &version)?;
                        Some(VersionedFrame {
                            display,
                            input: version.input(),
                            frame,
                            reserved_by: state.reserved_by.clone(),
                            reserved_rev: state.reserved_rev,
                        })
                    }
                    _ if wanted.is_some() => return Ok(None),
                    _ => None,
                };
                return Ok(Some(Publication::Saved(self.protocol, frame)));
            }
        };
        let SessionState::Live {
            presentation,
            display,
            indicators,
        } = latest
        else {
            return Ok(wanted.is_none().then_some(Publication::Closed));
        };
        let current = match display {
            Some(display) if display.version.is_some() => {
                let version =
                    NativeVersion::Tn5250(display.version.clone().expect("checked version"));
                if wanted.is_some_and(|wanted| wanted != &version) {
                    return Ok(None);
                }
                let number = mark_version(&mut state.published, &version)?;
                Some((display, number))
            }
            _ if wanted.is_some() => return Ok(None),
            _ => None,
        };
        Ok(Some(Publication::Open(
            presentation,
            current,
            OpenMeta {
                indicators,
                reserved_by: state.reserved_by.clone(),
                reserved_rev: state.reserved_rev,
                katakana_variant: self.katakana_variant.clone(),
            },
        )))
    }

    pub(super) fn notify_update(&self) {
        self.updates_seq.send_modify(|n| *n = n.wrapping_add(1));
    }

    pub(crate) fn subscribe_updates(&self) -> watch::Receiver<u64> {
        self.updates_seq.subscribe()
    }

    /// Waits up to `max_wait` until the terminal's publication tag differs from `expected_tag`
    /// or the terminal reaches a terminal state (`Closed`/`Failed`), without holding locks or HTTP permits.
    pub(crate) async fn wait_for_change(&self, expected_tag: &str, max_wait: Duration) {
        let deadline = Instant::now() + max_wait;
        let mut rx = self.updates_seq.subscribe();
        let _ = rx.borrow_and_update();
        loop {
            match self.publication() {
                Ok(Some(publication)) => {
                    if matches!(
                        publication,
                        Publication::Closed | Publication::Failed | Publication::FailedWith(_)
                    ) || publication.tag() != expected_tag
                    {
                        return;
                    }
                }
                _ => return,
            }
            match tokio::time::timeout_at(deadline, rx.changed()).await {
                Ok(Ok(())) => continue,
                _ => return,
            }
        }
    }

    fn install_saved(&self, frame: Option<(NativeVersion, Arc<Frame>)>) {
        let mut state = self.state.lock().expect("registered terminal");
        if !state.closing {
            state.phase = Phase::Saved(frame);
            self.notify_update();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::{ConnectTimeouts, DisplayOptions, TransportConfig, TransportSecurity};
    use std::num::NonZeroU16;
    use ts5250_tn5250::{datastream::DisplayConfig, terminal_type::ScreenSize};

    #[tokio::test]
    async fn explicit_close_invalidates_an_already_prepared_snapshot_and_list() {
        let authority = Authority::local().unwrap();
        let actor = authority.local_principal().unwrap();
        let registry = Arc::new(Registry::default());
        let peer = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let transport = TransportConfig::prepare(
            "127.0.0.1",
            NonZeroU16::new(peer.local_addr().unwrap().port()).unwrap(),
            TransportSecurity::Plaintext,
            ConnectTimeouts::default(),
        )
        .unwrap();
        let entry = registry
            .start(
                authority.clone(),
                actor.clone(),
                Label::new("synthetic terminal").ok().unwrap(),
                TerminalPlan {
                    connect: ConnectPlan::Tn5250(Box::new((
                        transport,
                        DisplayOptions::new(DisplayConfig {
                            ccsid: 37,
                            alternate: ScreenSize::Size27x132,
                        }),
                        None,
                    ))),
                    katakana_variant: None,
                },
            )
            .ok()
            .unwrap();
        let prepared = entry.publication().ok().flatten().unwrap();
        let listed = registry.list(&authority, &actor).ok().unwrap();
        assert_eq!(listed.entries.len(), 1);
        assert!(entry.publish_response(|| true).unwrap());
        let closing = entry.disconnect(&authority, &actor).ok().unwrap();
        assert!(matches!(
            entry.publish_response(|| prepared),
            Err(Error::Missing)
        ));
        assert!(matches!(
            registry.publish_list(&listed.entries, || listed.rows),
            Err(Error::Missing)
        ));
        entry.wait_closed().await;
        drop(closing);
    }

    #[test]
    fn vt_title_and_alarm_changes_advance_screen_version_without_invalidating_input_version() {
        let initial = NativeVersion::Vt {
            generation: 1,
            input: 3,
            title_rev: 0,
            alarm_count: 0,
        };
        let after_title = NativeVersion::Vt {
            generation: 1,
            input: 3,
            title_rev: 1,
            alarm_count: 0,
        };
        let after_bell = NativeVersion::Vt {
            generation: 1,
            input: 3,
            title_rev: 1,
            alarm_count: 1,
        };
        assert!(initial != after_title);
        assert!(after_title != after_bell);
        assert_eq!(initial.input(), Some(3));
        assert_eq!(after_title.input(), Some(3));
        assert_eq!(after_bell.input(), Some(3));
        assert!(ExpectedVersion::VtInput(3).matches(Some(&after_title)));
        assert!(ExpectedVersion::VtInput(3).matches(Some(&after_bell)));
        assert!(!ExpectedVersion::Screen(initial).matches(Some(&after_title)));
    }
}
