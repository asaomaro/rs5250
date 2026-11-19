//! A loopback terminal owns its native session and translates only versioned, masked browser traffic.
//! The slot lock protects identity and admission. Native connection, receipt and close waits run outside it.

mod input;
mod screen;

use std::{
    net::SocketAddr,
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
use screen::View;

const HANDLE: &str = "x-ts5250-connection";
const MAX_REQUEST: usize = 4096;
const INPUT_WAIT: Duration = Duration::from_secs(5);

pub(super) struct Terminal {
    authority: String,
    origin: String,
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
        let number = match self.version.as_ref() {
            Some((seen, number)) if seen == native => return Ok(*number),
            Some((_, number)) => number.checked_add(1).ok_or(Error::Unavailable)?,
            None => 1,
        };
        self.version = Some((native.clone(), number));
        Ok(number)
    }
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
struct Connected {
    handle: String,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Snapshot {
    Connecting,
    Open {
        presentation: &'static str,
        view: Option<Box<View>>,
    },
    Closed,
    Failed,
}

/// Native data is cloned under the slot lock; serialization happens after releasing it.
enum Publication {
    Connecting,
    Open(Presentation, Option<(Arc<DisplayUpdate>, u64)>, Indicators),
    Closed,
    Failed,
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
    fn tag(&self) -> String {
        match self {
            Self::Connecting => "\"connecting\"".to_owned(),
            Self::Closed => "\"closed\"".to_owned(),
            Self::Failed => "\"failed\"".to_owned(),
            Self::Open(presentation, view, indicators) => format!(
                "\"{}-{}-{}-{}-{}\"",
                presentation_name(*presentation),
                view.as_ref().map_or(0, |(_, version)| *version),
                indicators.alarm_count,
                u8::from(indicators.error_message),
                u8::from(indicators.message_waiting),
            ),
        }
    }

    fn into_snapshot(self) -> Result<Snapshot, Error> {
        Ok(match self {
            Self::Connecting => Snapshot::Connecting,
            Self::Failed => Snapshot::Failed,
            Self::Closed => Snapshot::Closed,
            Self::Open(presentation, current, indicators) => Snapshot::Open {
                presentation: presentation_name(presentation),
                view: current
                    .map(|(display, number)| {
                        View::project(&display, number.to_string(), indicators).map(Box::new)
                    })
                    .transpose()
                    .map_err(|_| Error::Unavailable)?,
            },
        })
    }
}

#[derive(Serialize)]
struct Mutation {
    applied: usize,
    outcome: &'static str,
    aid: &'static str,
    next: Option<Snapshot>,
}

#[derive(Clone, Copy)]
enum Error {
    Forbidden,
    Invalid,
    Missing,
    Busy,
    Stale,
    Unavailable,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            Self::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            Self::Invalid => (StatusCode::BAD_REQUEST, "INVALID_INPUT"),
            Self::Missing => (StatusCode::NOT_FOUND, "CONNECTION_NOT_FOUND"),
            Self::Busy => (StatusCode::CONFLICT, "BUSY"),
            Self::Stale => (StatusCode::CONFLICT, "STALE_DISPLAY"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE"),
        };
        response(status, json!({ "error": code }))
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

fn one_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let all = headers.get_all(name);
    let mut values = all.iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

impl Terminal {
    pub(super) fn new(address: SocketAddr) -> Arc<Self> {
        Arc::new(Self {
            authority: address.to_string(),
            origin: format!("http://{address}"),
            state: Mutex::new(Slot::default()),
        })
    }

    pub(super) fn routes(self: Arc<Self>) -> Router {
        Router::new()
            .route(
                "/api/terminal",
                get(snapshot).post(connect).delete(disconnect),
            )
            .route("/api/terminal/input", post(input))
            .layer(DefaultBodyLimit::max(MAX_REQUEST))
            .with_state(self)
    }

    fn same_origin(&self, headers: &HeaderMap, write: bool) -> Result<(), Error> {
        if one_header(headers, "host") != Some(self.authority.as_str())
            || (write || headers.contains_key("origin"))
                && one_header(headers, "origin") != Some(self.origin.as_str())
        {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    /// Reserve the slot before spawning a task that might finish immediately.
    fn start(self: &Arc<Self>, request: Connect) -> Result<Connected, Error> {
        let (transport, options) = request.prepare()?;
        let mut random = [0_u8; 16];
        SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| Error::Unavailable)?;
        let handle = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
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
                    Publication::Open(presentation, current, indicators)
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
    headers: HeaderMap,
    body: Result<Json<Connect>, JsonRejection>,
) -> Result<Response, Error> {
    terminal.same_origin(&headers, true)?;
    let Json(request) = body.map_err(|_| Error::Invalid)?;
    Ok(response(StatusCode::ACCEPTED, terminal.start(request)?))
}

async fn snapshot(
    State(terminal): State<Arc<Terminal>>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    terminal.same_origin(&headers, false)?;
    let handle = one_header(&headers, HANDLE).ok_or(Error::Missing)?;
    let publication = terminal.publication(handle, None)?.ok_or(Error::Missing)?;
    let tag = publication.tag();
    let mut reply = if one_header(&headers, "if-none-match") == Some(tag.as_str()) {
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

async fn disconnect(
    State(terminal): State<Arc<Terminal>>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    terminal.same_origin(&headers, true)?;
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
    terminal.same_origin(&headers, true)?;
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
                let terminal = Terminal::new("127.0.0.1:49000".parse().unwrap());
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
}
