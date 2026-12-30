//! A loopback terminal owns its native session and translates only versioned, masked browser traffic.
//! The slot lock protects identity and admission. Native connection, receipt and close waits run outside it.

mod input;
mod registry;
mod saved_display;
mod screen;

pub(crate) use input::Command as InputCommand;
pub(crate) use input::{
    DraftField, SavedAction, Tn3270Action, VtAction, commit_draft_steps, secret_draft_field,
};
pub(crate) use registry::{AssociationView, RegisteredTerminal, Registry, RegistryError};
pub(crate) use saved_display::{ConnectPlan, DisplayProtocol};

/// Carries a prepared connection plan together with display presentation metadata
/// that belongs to the server registry rather than the wire protocol options.
pub(crate) struct TerminalPlan {
    pub(crate) connect: ConnectPlan,
    pub(crate) katakana_variant: Option<String>,
}

use std::{
    num::NonZeroU16,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    task::JoinHandle,
    time::{Instant, timeout_at},
};
use ts5250_tn5250::{
    datastream::{DisplayConfig, input::InputOutcome, query_reply::DisplayProfile},
    session::{
        client::{
            CommandOutcome, DisplaySession, PendingCommand, SessionState, SessionTiming,
            SubmitError,
        },
        config::DisplayOptions,
        conversation::{DisplayUpdate, Indicators, Presentation},
        interaction::{AidReceipt, DisplayVersion, Interaction, InteractionRefusal},
        transport::{ConnectTimeouts, TransportConfig, TransportSecurity},
    },
    terminal_type::ScreenSize,
};

use crate::settings::{Endpoint, Security};
use input::Command;
use saved_display::{FailedConnection, VersionedFrame};
use screen::View;

const HANDLE: &str = "x-ts5250-connection";
const MAX_REQUEST: usize = 4096;
const INPUT_WAIT: Duration = Duration::from_secs(5);

pub(super) struct Terminal {
    state: Mutex<Slot>,
}

#[derive(Default)]
struct Slot {
    stopped: bool,
    connection: Option<Connection>,
}

struct Connection {
    handle: String,
    phase: Phase,
}

enum Phase {
    Connecting(JoinHandle<()>),
    Ready(Box<Ready>),
    Failed,
}

struct Ready {
    session: DisplaySession,
    version: Option<(DisplayVersion, u64)>,
}

impl Ready {
    /// Assign an HTTP version only to a native publication actually obtained for this connection.
    fn mark(&mut self, native: &DisplayVersion) -> Result<u64, Error> {
        mark_version(&mut self.version, native)
    }
}

fn mark_version<T: Clone + PartialEq>(
    version: &mut Option<(T, u64)>,
    native: &T,
) -> Result<u64, Error> {
    let number = match version.as_ref() {
        Some((seen, number)) if seen == native => return Ok(*number),
        Some((_, number)) => number.checked_add(1).ok_or(Error::Unavailable)?,
        None => 1,
    };
    *version = Some((native.clone(), number));
    Ok(number)
}

impl Connection {
    fn replaceable(&self) -> bool {
        match &self.phase {
            Phase::Connecting(_) => false,
            Phase::Failed => true,
            Phase::Ready(ready) => matches!(ready.session.state(), SessionState::Closed(_)),
        }
    }

    async fn close(self) {
        match self.phase {
            Phase::Connecting(task) => {
                task.abort();
                let _ = task.await;
            }
            Phase::Ready(mut ready) => ready.session.close().await,
            Phase::Failed => {}
        }
    }

    fn ready(&mut self) -> Result<&mut Ready, Error> {
        match &mut self.phase {
            Phase::Ready(ready) => Ok(ready),
            Phase::Connecting(_) | Phase::Failed => Err(Error::Unavailable),
        }
    }
}

impl Slot {
    fn find(&mut self, handle: &str) -> Result<&mut Connection, Error> {
        self.connection
            .as_mut()
            .filter(|connection| connection.handle == handle)
            .ok_or(Error::Missing)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Connect {
    host: String,
    port: NonZeroU16,
    ccsid: NonZeroU16,
    size: Size,
    profile: Profile,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Size {
    Normal,
    Wide,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Profile {
    Standard,
    Enhanced,
}

impl Connect {
    fn prepare(self) -> Result<(TransportConfig, DisplayOptions), Error> {
        let endpoint = Endpoint::new(&self.host, self.port.get(), Security::Plaintext)
            .map_err(|_| Error::Invalid)?;
        let transport = TransportConfig::prepare(
            endpoint.host(),
            endpoint.port,
            TransportSecurity::Plaintext,
            ConnectTimeouts::default(),
        )
        .map_err(|_| Error::Invalid)?;
        let mut options = DisplayOptions::new(DisplayConfig {
            ccsid: u32::from(self.ccsid.get()),
            alternate: match self.size {
                Size::Normal => ScreenSize::Size24x80,
                Size::Wide => ScreenSize::Size27x132,
            },
        });
        options.profile = match self.profile {
            Profile::Standard => DisplayProfile::Standard,
            Profile::Enhanced => DisplayProfile::Enhanced,
        };
        Ok((transport, options))
    }
}

#[derive(Serialize)]
pub(crate) struct Connected {
    pub(crate) handle: String,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Snapshot {
    Connecting,
    Open {
        presentation: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        protocol: Option<DisplayProtocol>,
        view: Option<SnapshotView>,
    },
    Closed,
    Failed {
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<FailedConnection>,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
enum SnapshotView {
    Tn5250(Box<View>),
    Saved(VersionedFrame),
}

/// Metadata bundled into `Publication::Open` without changing its tuple arity.
pub(crate) struct OpenMeta {
    pub(super) indicators: Indicators,
    pub(super) reserved_by: Option<String>,
    pub(super) reserved_rev: u64,
    pub(super) katakana_variant: Option<String>,
}

/// Native data is cloned under the slot lock; serialization happens after releasing it.
pub(crate) enum Publication {
    Connecting,
    Open(Presentation, Option<(Arc<DisplayUpdate>, u64)>, OpenMeta),
    Saved(DisplayProtocol, Option<VersionedFrame>),
    Closed,
    Failed,
    FailedWith(FailedConnection),
}

fn reserved_tag(reserved_by: Option<&str>) -> u64 {
    let Some(by) = reserved_by else {
        return 0;
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in by.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if hash == 0 { 1 } else { hash }
}

fn presentation_name(presentation: Presentation) -> &'static str {
    match presentation {
        Presentation::Negotiating => "negotiating",
        Presentation::Banner => "banner",
        Presentation::Display => "display",
    }
}

impl Publication {
    /// Even when the screen is identical, a changed indicator must reach a polling frontend.
    pub(crate) fn tag(&self) -> String {
        match self {
            Self::Connecting => "\"connecting\"".to_owned(),
            Self::Closed => "\"closed\"".to_owned(),
            Self::Failed => "\"failed\"".to_owned(),
            Self::FailedWith(reason) => format!("\"failed-{}\"", reason.name()),
            Self::Saved(protocol, frame) => {
                let (display, input, alarm, rev, reserved) =
                    frame.as_ref().map_or((0, 0, 0, 0, None), |f| {
                        (
                            f.display,
                            f.input.unwrap_or(0),
                            f.frame.alarm_count.unwrap_or(0),
                            f.reserved_rev,
                            f.reserved_by.as_deref().or(f.frame.reserved_by.as_deref()),
                        )
                    });
                format!(
                    "\"{}-{}-{}-{}-{}-{:x}\"",
                    protocol.name(),
                    display,
                    input,
                    alarm,
                    rev,
                    reserved_tag(reserved),
                )
            }
            Self::Open(presentation, view, meta) => format!(
                "\"{}-{}-{}-{}-{}-{}-{:x}\"",
                presentation_name(*presentation),
                view.as_ref().map_or(0, |(_, version)| *version),
                meta.indicators.alarm_count,
                u8::from(meta.indicators.error_message),
                u8::from(meta.indicators.message_waiting),
                meta.reserved_rev,
                reserved_tag(meta.reserved_by.as_deref()),
            ),
        }
    }

    pub(crate) fn is_terminal(&self) -> bool {
        matches!(self, Self::Closed | Self::Failed | Self::FailedWith(_))
    }

    pub(crate) fn into_snapshot_json(self) -> Result<(String, String), Error> {
        let tag = self.tag();
        let snapshot = self.into_snapshot()?;
        let body = serde_json::to_string(&snapshot).map_err(|_| Error::Unavailable)?;
        Ok((tag, body))
    }

    fn into_snapshot(self) -> Result<Snapshot, Error> {
        Ok(match self {
            Self::Connecting => Snapshot::Connecting,
            Self::Failed => Snapshot::Failed { reason: None },
            Self::FailedWith(reason) => Snapshot::Failed {
                reason: Some(reason),
            },
            Self::Closed => Snapshot::Closed,
            Self::Open(presentation, current, meta) => Snapshot::Open {
                presentation: presentation_name(presentation),
                protocol: None,
                view: current
                    .map(|(display, number)| {
                        View::project(&display, number.to_string(), meta.indicators).map(
                            |mut view| {
                                view.reserved_by = meta.reserved_by.clone();
                                view.katakana_variant = meta.katakana_variant.clone();
                                SnapshotView::Tn5250(Box::new(view))
                            },
                        )
                    })
                    .transpose()
                    .map_err(|_| Error::Unavailable)?,
            },
            Self::Saved(protocol, frame) => Snapshot::Open {
                presentation: if frame.is_some() {
                    "display"
                } else {
                    "negotiating"
                },
                protocol: Some(protocol),
                view: frame.map(SnapshotView::Saved),
            },
        })
    }
}

#[derive(Serialize)]
pub(crate) struct Mutation {
    applied: usize,
    outcome: &'static str,
    aid: &'static str,
    next: Option<Snapshot>,
}

impl Mutation {
    pub(crate) fn is_accepted(&self) -> bool {
        self.outcome == "accepted"
    }

    fn new(outcome: &'static str) -> Self {
        Self {
            applied: 0,
            outcome,
            aid: "none",
            next: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Error {
    Invalid,
    Missing,
    Busy,
    Stale,
    Unavailable,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Invalid => (
                StatusCode::BAD_REQUEST,
                "INVALID_INPUT",
                "入力の形式が不正です",
            ),
            Self::Missing => (
                StatusCode::NOT_FOUND,
                "CONNECTION_NOT_FOUND",
                "指定された端末接続が見つかりません",
            ),
            Self::Busy => (StatusCode::CONFLICT, "BUSY", "端末は現在処理中です"),
            Self::Stale => (
                StatusCode::CONFLICT,
                "STALE_DISPLAY",
                "画面が更新されたため操作を再試行してください",
            ),
            Self::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "UNAVAILABLE",
                "現在この端末操作を完了できません",
            ),
        };
        response(status, json!({ "error": message, "code": code }))
    }
}

fn response(status: StatusCode, value: impl Serialize) -> Response {
    let mut response = (status, Json(value)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

pub(crate) fn one_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let all = headers.get_all(name);
    let mut values = all.iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

pub(crate) fn snapshot_response(
    publication: Publication,
    headers: &HeaderMap,
) -> Result<Response, Error> {
    let tag = publication.tag();
    let mut reply = if one_header(headers, "if-none-match") == Some(tag.as_str()) {
        let mut reply = StatusCode::NOT_MODIFIED.into_response();
        reply
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        reply
    } else {
        response(StatusCode::OK, publication.into_snapshot()?)
    };
    reply.headers_mut().insert(
        header::ETAG,
        HeaderValue::from_str(&tag).map_err(|_| Error::Unavailable)?,
    );
    Ok(reply)
}

pub(crate) fn closed_response() -> Response {
    response(StatusCode::OK, Snapshot::Closed)
}

pub(crate) fn random_handle() -> Result<String, Error> {
    let mut random = [0_u8; 16];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| Error::Unavailable)?;
    Ok(random.iter().map(|byte| format!("{byte:02x}")).collect())
}

impl Terminal {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(Slot::default()),
        })
    }

    pub(super) fn routes(self: Arc<Self>) -> Router {
        Router::new()
            .route("/terminal", get(snapshot).post(connect).delete(disconnect))
            .route("/terminal/input", post(input))
            .layer(DefaultBodyLimit::max(MAX_REQUEST))
            .with_state(self)
    }

    /// Reserve the slot before spawning a task that might finish immediately.
    fn start(self: &Arc<Self>, request: Connect) -> Result<Connected, Error> {
        let (transport, options) = request.prepare()?;
        let handle = random_handle()?;
        let mut state = self.state.lock().unwrap();
        if state.stopped {
            return Err(Error::Unavailable);
        }
        if state
            .connection
            .as_ref()
            .is_some_and(|connection| !connection.replaceable())
        {
            return Err(Error::Busy);
        }
        let terminal = Arc::downgrade(self);
        let generation = handle.clone();
        let task = tokio::spawn(async move {
            let outcome =
                DisplaySession::connect(&transport, options, SessionTiming::default()).await;
            let Some(terminal) = terminal.upgrade() else {
                return;
            };
            let mut state = terminal.state.lock().unwrap();
            if let Ok(connection) = state.find(&generation) {
                connection.phase = match outcome {
                    Ok(session) => Phase::Ready(Box::new(Ready {
                        session,
                        version: None,
                    })),
                    Err(_) => Phase::Failed,
                };
            }
        });
        state.connection = Some(Connection {
            handle: handle.clone(),
            phase: Phase::Connecting(task),
        });
        Ok(Connected { handle })
    }

    fn publication(
        &self,
        handle: &str,
        wanted: Option<&DisplayVersion>,
    ) -> Result<Option<Publication>, Error> {
        let mut state = self.state.lock().unwrap();
        let connection = state.find(handle)?;
        let result = match &mut connection.phase {
            Phase::Connecting(_) => Publication::Connecting,
            Phase::Failed => Publication::Failed,
            Phase::Ready(ready) => match ready.session.state() {
                SessionState::Closed(_) => Publication::Closed,
                SessionState::Live {
                    presentation,
                    display,
                    indicators,
                } => {
                    let current = if let Some(display) = display
                        && let Some(version) = &display.version
                    {
                        if wanted.is_some_and(|wanted| wanted != version) {
                            return Ok(None);
                        }
                        let number = ready.mark(version)?;
                        Some((display, number))
                    } else {
                        if wanted.is_some() {
                            return Ok(None);
                        }
                        None
                    };
                    Publication::Open(
                        presentation,
                        current,
                        OpenMeta {
                            indicators,
                            reserved_by: None,
                            reserved_rev: 0,
                            katakana_variant: None,
                        },
                    )
                }
            },
        };
        if wanted.is_some() && !matches!(result, Publication::Open(..)) {
            return Ok(None);
        }
        Ok(Some(result))
    }

    /// Resolve the browser's published string to an immutable native token.
    fn version(&self, handle: &str, number: &str) -> Result<DisplayVersion, Error> {
        let mut state = self.state.lock().unwrap();
        let ready = state.find(handle)?.ready()?;
        let (native, assigned) = ready.version.as_ref().ok_or(Error::Stale)?;
        if number != assigned.to_string() {
            return Err(Error::Stale);
        }
        Ok(native.clone())
    }

    fn submit(
        &self,
        handle: &str,
        version: DisplayVersion,
        action: Interaction,
    ) -> Result<PendingCommand, Error> {
        self.state
            .lock()
            .unwrap()
            .find(handle)?
            .ready()?
            .session
            .submit(version, action)
            .map_err(|error| match error {
                SubmitError::Busy => Error::Busy,
                SubmitError::Closed => Error::Missing,
            })
    }

    pub(super) async fn shutdown(&self) {
        let connection = {
            let mut state = self.state.lock().unwrap();
            state.stopped = true;
            state.connection.take()
        };
        if let Some(connection) = connection {
            connection.close().await;
        }
    }

    fn remove(&self, handle: &str) -> Result<Connection, Error> {
        let mut state = self.state.lock().unwrap();
        state.find(handle)?;
        Ok(state.connection.take().unwrap())
    }
}

async fn connect(
    State(terminal): State<Arc<Terminal>>,
    body: Result<Json<Connect>, JsonRejection>,
) -> Result<Response, Error> {
    let Json(request) = body.map_err(|_| Error::Invalid)?;
    Ok(response(StatusCode::ACCEPTED, terminal.start(request)?))
}

async fn snapshot(
    State(terminal): State<Arc<Terminal>>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let handle = one_header(&headers, HANDLE).ok_or(Error::Missing)?;
    let publication = terminal.publication(handle, None)?.ok_or(Error::Missing)?;
    snapshot_response(publication, &headers)
}

async fn disconnect(
    State(terminal): State<Arc<Terminal>>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let handle = one_header(&headers, HANDLE).ok_or(Error::Missing)?;
    let connection = terminal.remove(handle)?;
    connection.close().await;
    Ok(response(StatusCode::OK, Snapshot::Closed))
}

async fn input(
    State(terminal): State<Arc<Terminal>>,
    headers: HeaderMap,
    body: Result<Json<Command>, JsonRejection>,
) -> Result<Response, Error> {
    let handle = one_header(&headers, HANDLE).ok_or(Error::Missing)?;
    let Json(command) = body.map_err(|_| Error::Invalid)?;
    let actions = command.action.into_steps().ok_or(Error::Invalid)?;
    let mut native = terminal.version(handle, &command.version)?;
    let mut mutation = Mutation {
        applied: 0,
        outcome: "accepted",
        aid: "none",
        next: None,
    };

    let deadline = Instant::now() + INPUT_WAIT;
    // A newer host frame can invalidate any suffix. Only the immediately preceding receipt can continue it.
    for action in actions {
        if Instant::now() >= deadline {
            mutation.outcome = "interrupted";
            break;
        }
        let pending = match terminal.submit(handle, native.clone(), action) {
            Ok(pending) => pending,
            Err(error) if mutation.applied == 0 => return Err(error),
            Err(_) => {
                mutation.outcome = "interrupted";
                break;
            }
        };
        let Ok(outcome) = timeout_at(deadline, pending.wait()).await else {
            // A command admitted before the timeout may have acted. The caller must not retry it.
            mutation.outcome = "interrupted";
            mutation.aid = "unknown";
            break;
        };
        match outcome {
            CommandOutcome::Applied(receipt) => {
                native = receipt.next_version;
                mutation.aid = match receipt.aid {
                    AidReceipt::None => "none",
                    AidReceipt::Flushed => "flushed",
                    AidReceipt::Waiting(_) => "waiting",
                };
                match receipt.outcome {
                    None | Some(InputOutcome::Accepted) => mutation.applied += 1,
                    Some(InputOutcome::Ignored(_)) => mutation.outcome = "ignored",
                    Some(InputOutcome::Rejected(_)) => mutation.outcome = "rejected",
                }
                if mutation.outcome != "accepted" || mutation.aid != "none" {
                    break;
                }
            }
            CommandOutcome::Refused(InteractionRefusal::StaleDisplay) => {
                mutation.outcome = "stale";
                break;
            }
            CommandOutcome::Refused(InteractionRefusal::Display(_)) => {
                mutation.outcome = "rejected";
                break;
            }
            CommandOutcome::NotStarted => {
                mutation.outcome = "interrupted";
                break;
            }
            CommandOutcome::Interrupted | CommandOutcome::Failed(_) => {
                mutation.outcome = "interrupted";
                mutation.aid = "unknown";
                break;
            }
        }
    }
    // A projection failure after admission must not discard the outcome or suggest retrying text.
    mutation.next = terminal
        .publication(handle, Some(&native))
        .ok()
        .flatten()
        .and_then(|publication| publication.into_snapshot().ok());
    Ok(response(StatusCode::OK, mutation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::pending;
    use tokio::sync::oneshot;

    #[test]
    fn a_cancelled_reservation_cannot_replace_its_successor() {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                let terminal = Terminal::new();
                let (started, ready) = oneshot::channel();
                let (cancellation, stopped) = oneshot::channel::<()>();
                let connect = tokio::spawn(async move {
                    let _until_cancelled = cancellation;
                    let _ = started.send(());
                    pending::<()>().await;
                });
                terminal.state.lock().unwrap().connection = Some(Connection {
                    handle: "first".to_owned(),
                    phase: Phase::Connecting(connect),
                });
                ready.await.unwrap();
                let removed = terminal.remove("first").ok().unwrap();
                // The old operation is still waiting. The new generation can already own the slot.
                let next = tokio::spawn(pending::<()>());
                terminal.state.lock().unwrap().connection = Some(Connection {
                    handle: "second".to_owned(),
                    phase: Phase::Connecting(next),
                });
                removed.close().await;
                assert!(stopped.await.is_err());
                assert!(matches!(terminal.remove("first"), Err(Error::Missing)));
                assert!(terminal.state.lock().unwrap().find("second").is_ok());
                terminal.shutdown().await;
                assert!(terminal.state.lock().unwrap().connection.is_none());
            });
    }

    #[test]
    fn open_publication_populates_katakana_variant_in_snapshot() {
        use ts5250_tn5250::{
            datastream::{DisplayState, limits::DisplayLimits},
            protocol::gds::{RecordOptions, build_record},
        };

        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 930,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let wire = build_record(
            2,
            &[0x04, 0x40, 0x04, 0x11, 0x00, 0x00, 0xc1],
            RecordOptions::default(),
        )
        .unwrap();
        let applied = state.apply_record(&wire).unwrap();
        let update = Arc::new(DisplayUpdate {
            version: None,
            screen: applied.screen,
            status: applied.status,
            input_fields: state.input_fields().collect(),
            ccsid: 930,
            progress: applied.progress,
            aid: applied.aid,
        });
        let publication = Publication::Open(
            Presentation::Display,
            Some((update, 1)),
            OpenMeta {
                indicators: Indicators {
                    alarm_count: 0,
                    message_waiting: false,
                    error_message: false,
                },
                reserved_by: None,
                reserved_rev: 0,
                katakana_variant: Some("halfwidth".to_owned()),
            },
        );
        let snapshot = publication.into_snapshot().unwrap();
        let value = serde_json::to_value(snapshot).unwrap();
        assert_eq!(value["view"]["katakana_variant"], "halfwidth");
        assert_eq!(value["view"]["cleared"], true);
    }
}
