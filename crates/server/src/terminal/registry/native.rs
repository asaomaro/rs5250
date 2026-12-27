//! The registry task is the sole owner of the native TN3270 or VT socket.
//! User input can interrupt a pending read, and each received block settles
//! its automatic replies before the task can admit a user operation.

use std::{ops::ControlFlow, sync::Arc, time::Duration};

use tokio::time::Instant;
use ts5250_tn3270::{
    client as tn3270,
    datastream::{Aid, FunctionKey},
    edit::{EditKey, EditReason},
    session::{SessionError as Tn3270SessionError, SessionEvent as Tn3270SessionEvent},
    telnet::Mode,
    terminal::{HostProfile, TerminalOptions},
};
use ts5250_vt::{
    client as vt,
    geometry::Size,
    screen::{MouseEncoding, MouseMode},
    session::{Config, Notice},
};

use super::{
    NativeVersion, Phase,
    runner::{Job, Runner, stopping, unclaimed},
};
use crate::{
    authority::OperationPermit,
    terminal::{
        Mutation, SavedAction,
        input::{Tn3270Input, VtInput},
        saved_display::{FailedConnection, Frame},
    },
};

const START_WAIT: Duration = Duration::from_secs(10);
const REPLY_WAIT: Duration = Duration::from_secs(2);
const IBM_I_FUNCTION_WAIT: Duration = Duration::from_secs(5);
const CLOSE_WAIT: Duration = Duration::from_millis(100);

pub(super) enum Connection {
    Tn3270 {
        client: Box<tn3270::Connection>,
        is_ibm_i: bool,
        assigned_device: Option<String>,
        alarm_count: u64,
    },
    Vt {
        client: Box<vt::Connection>,
        alarm_count: u64,
        title_rev: u64,
    },
}

pub(super) async fn connect_3270(
    config: tn3270::ConnectionConfig,
    options: TerminalOptions,
) -> Result<Connection, FailedConnection> {
    let is_ibm_i = options.profile() == HostProfile::IbmI;
    tn3270::Connection::connect(&config, options, Instant::now() + START_WAIT)
        .await
        .map(|client| {
            let assigned_device = client.assigned_device().map(str::to_owned);
            Connection::Tn3270 {
                client: Box::new(client),
                is_ibm_i,
                assigned_device,
                alarm_count: 0,
            }
        })
        .map_err(|failure| match failure.error.phase {
            tn3270::Phase::Tls => FailedConnection::Tls,
            tn3270::Phase::Negotiate | tn3270::Phase::Write => FailedConnection::Negotiation,
            _ => FailedConnection::Connect,
        })
}

pub(super) async fn connect_vt(
    config: vt::ConnectionConfig,
    options: Config,
) -> Result<Connection, FailedConnection> {
    vt::Connection::connect(&config, options, Instant::now() + START_WAIT)
        .await
        .map(|client| Connection::Vt {
            client: Box::new(client),
            alarm_count: 0,
            title_rev: 0,
        })
        .map_err(|error| match error.phase {
            vt::Phase::Tls => FailedConnection::Tls,
            _ => FailedConnection::Connect,
        })
}

enum Wake {
    Input(Job),
    Unclaimed,
    Stop,
    Host,
    Failed(FailedConnection),
}

impl Runner {
    pub(super) async fn run_native(
        &mut self,
        connect: impl Future<Output = Result<Connection, FailedConnection>>,
        startup: OperationPermit,
    ) -> Phase {
        let opening = tokio::select! {
            biased;
            _ = stopping(&mut self.stopping) => None,
            _ = unclaimed(self.entry.claim_deadline, &mut self.acquiring) => {
                self.entry.signal_stop();
                None
            }
            result = connect => Some(result),
        };
        let mut connection = match opening {
            Some(Ok(connection)) => connection,
            Some(Err(reason)) => return Phase::Failed(Some(reason)),
            None => return Phase::Closed,
        };
        let mut versions = Versions::default();
        versions.publish(self, &connection);
        drop(startup);

        let mut end = Phase::Closed;
        while connection.is_open() {
            let interrupt = async {
                tokio::select! {
                    biased;
                    _ = stopping(&mut self.stopping) => Wake::Stop,
                    _ = unclaimed(self.entry.claim_deadline, &mut self.acquiring) => Wake::Unclaimed,
                    job = self.incoming.recv() => job.map_or(Wake::Stop, Wake::Input),
                }
            };
            match connection.wait(interrupt).await {
                Wake::Host if connection.is_open() => versions.publish(self, &connection),
                Wake::Host => break,
                Wake::Stop => break,
                Wake::Failed(reason) => {
                    end = Phase::Failed(Some(reason));
                    break;
                }
                Wake::Unclaimed => {
                    self.entry.signal_stop();
                    break;
                }
                Wake::Input(job) => {
                    self.native_job(&mut connection, &mut versions, job).await;
                    if let Some(reason) = connection.failure() {
                        end = Phase::Failed(Some(reason));
                    }
                }
            }
        }

        connection.close().await;
        end
    }

    async fn native_job(&self, connection: &mut Connection, versions: &mut Versions, job: Job) {
        let Job {
            actor,
            expected,
            action,
            result,
            deadline,
        } = job;
        let mut mutation = if !expected.matches(versions.visible.as_ref()) {
            Mutation::new("stale")
        } else if Instant::now() >= deadline {
            Mutation::new("interrupted")
        } else {
            connection
                .apply(action, deadline, || {
                    self.entry.admit_step(&self.authority, &actor)
                })
                .await
        };
        if connection.is_open() {
            versions.publish(self, connection);
            if mutation.outcome != "stale"
                && let Some(version) = &versions.visible
            {
                mutation.next = self
                    .entry
                    .current(Some(version))
                    .ok()
                    .flatten()
                    .and_then(|publication| publication.into_snapshot().ok());
            }
        }
        self.finish_job(result, mutation);
    }
}

#[derive(Default)]
struct Versions {
    live: bool,
    visible: Option<NativeVersion>,
    vt: Option<(VtInputState, u64)>,
    alarm_count: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct VtInputState {
    size: Size,
    binary: bool,
    naws: bool,
    host_echoes: bool,
    vt_alarm: u64,
    title_rev: u64,
    application_cursor: bool,
    application_keypad: bool,
    new_line: bool,
    bracketed_paste: bool,
    mouse: MouseMode,
    mouse_encoding: MouseEncoding,
}

impl VtInputState {
    fn current(client: &vt::Connection, vt_alarm: u64, title_rev: u64) -> Self {
        let terminal = client.terminal();
        let modes = terminal.modes();
        Self {
            size: terminal.buffer().size(),
            binary: client.binary_mode().1,
            naws: client.window_size_negotiated(),
            host_echoes: client.host_echoes(),
            vt_alarm,
            title_rev,
            application_cursor: modes.application_cursor,
            application_keypad: modes.application_keypad,
            new_line: modes.new_line,
            bracketed_paste: modes.bracketed_paste,
            mouse: modes.mouse,
            mouse_encoding: modes.mouse_encoding,
        }
    }
}

impl Versions {
    fn publish(&mut self, runner: &Runner, connection: &Connection) {
        let mut alarm_changed = false;
        let current = match connection {
            Connection::Tn3270 {
                client,
                alarm_count,
                ..
            } => {
                if self.alarm_count != *alarm_count {
                    self.alarm_count = *alarm_count;
                    alarm_changed = true;
                }
                let mode = client.mode();
                matches!(mode, Mode::Basic3270 | Mode::Extended3270).then(|| {
                    NativeVersion::Tn3270 {
                        generation: client.generation(),
                        mode,
                    }
                })
            }
            Connection::Vt {
                client,
                alarm_count,
                title_rev,
            } => {
                if self.alarm_count != *alarm_count {
                    self.alarm_count = *alarm_count;
                    alarm_changed = true;
                }
                let state = VtInputState::current(client, *alarm_count, *title_rev);
                let input = match self.vt {
                    Some((before, revision)) if before == state => revision,
                    Some((_, revision)) => revision.saturating_add(1),
                    None => 1,
                };
                self.vt = Some((state, input));
                Some(NativeVersion::Vt {
                    generation: client.generation(),
                    input,
                })
            }
        };
        if !self.live || self.visible != current || alarm_changed {
            let frame = current.as_ref().and_then(|_| connection.frame());
            runner
                .entry
                .install_saved(current.clone().zip(frame.map(Arc::new)));
            self.visible = current;
            self.live = true;
        }
    }
}

impl Connection {
    fn is_open(&self) -> bool {
        match self {
            Self::Tn3270 { client, .. } => client.mode() != Mode::Closed,
            Self::Vt { client, .. } => client.is_open(),
        }
    }

    fn frame(&self) -> Option<Frame> {
        match self {
            Self::Tn3270 {
                client,
                is_ibm_i,
                assigned_device,
                alarm_count,
            } => client.view().map(|view| {
                let device = assigned_device
                    .clone()
                    .or_else(|| client.assigned_device().map(str::to_owned));
                Frame::from_3270(view, *is_ibm_i, device, *alarm_count)
            }),
            Self::Vt {
                client,
                alarm_count,
                ..
            } => Some(Frame::from_vt(
                client.terminal(),
                client.host_echoes(),
                *alarm_count,
            )),
        }
    }

    fn failure(&self) -> Option<FailedConnection> {
        match self {
            Self::Tn3270 { client, .. } => client.end_reason().and_then(reason_3270),
            Self::Vt { client, .. } => client.end_reason().and_then(reason_vt),
        }
    }

    async fn wait(&mut self, interrupt: impl Future<Output = Wake>) -> Wake {
        match self {
            Self::Tn3270 {
                client,
                alarm_count,
                ..
            } => match client.service_or(interrupt, REPLY_WAIT).await {
                Ok(ControlFlow::Continue(events)) => {
                    let alarms = events
                        .iter()
                        .filter(|event| matches!(event, Tn3270SessionEvent::Alarm))
                        .count() as u64;
                    *alarm_count = alarm_count.saturating_add(alarms);
                    Wake::Host
                }
                Ok(ControlFlow::Break(wake)) => wake,
                Err(failure) => reason_3270(failure.error).map_or(Wake::Stop, Wake::Failed),
            },
            Self::Vt {
                client,
                alarm_count,
                title_rev,
            } => match client.service_or(interrupt, REPLY_WAIT).await {
                Ok(ControlFlow::Continue(notices)) => {
                    let bells = notices
                        .iter()
                        .filter(|notice| matches!(notice, Notice::Bell))
                        .count() as u64;
                    let titles = notices
                        .iter()
                        .filter(|notice| matches!(notice, Notice::TitleChanged))
                        .count() as u64;
                    *alarm_count = alarm_count.saturating_add(bells);
                    *title_rev = title_rev.saturating_add(titles);
                    Wake::Host
                }
                Ok(ControlFlow::Break(wake)) => wake,
                Err(failure) => reason_vt(failure.error).map_or(Wake::Stop, Wake::Failed),
            },
        }
    }

    async fn close(&mut self) {
        let end = Instant::now() + CLOSE_WAIT;
        match self {
            Self::Tn3270 { client, .. } => {
                let _ = client.close(end).await;
            }
            Self::Vt { client, .. } => {
                let _ = client.close(end).await;
            }
        }
    }

    async fn apply(
        &mut self,
        action: SavedAction,
        deadline: Instant,
        admit: impl FnOnce() -> Option<OperationPermit>,
    ) -> Mutation {
        match (self, action) {
            (
                Self::Tn3270 {
                    client, is_ibm_i, ..
                },
                SavedAction::Tn3270(action),
            ) => {
                let Some(_permit) = admit() else {
                    return Mutation::new("interrupted");
                };
                apply_3270(client, *is_ibm_i, action, deadline).await
            }
            (Self::Vt { client, .. }, SavedAction::Vt(VtInput::Resize(size))) => {
                let Some(_permit) = admit() else {
                    return Mutation::new("interrupted");
                };
                let negotiated = client.window_size_negotiated();
                match client.resize(size, deadline).await {
                    Ok(changed) => accepted(
                        usize::from(changed.is_some()),
                        negotiated && changed.is_some(),
                    ),
                    Err(failure) => vt_failure(failure.error),
                }
            }
            (Self::Vt { client, .. }, SavedAction::Vt(action)) => {
                apply_vt(client, action, deadline, admit).await
            }
            _ => Mutation::new("rejected"),
        }
    }
}

async fn apply_3270(
    client: &mut tn3270::Connection,
    is_ibm_i: bool,
    action: Tn3270Input,
    deadline: Instant,
) -> Mutation {
    let result = match action {
        Tn3270Input::Text(text) => {
            return match client.type_text(&text) {
                Ok(count) => accepted(count, false),
                Err(error) => Mutation {
                    applied: error.applied,
                    ..Mutation::new("rejected")
                },
            };
        }
        Tn3270Input::Edit(key) => client.edit(key),
        Tn3270Input::Insert => {
            let insert = client.view().is_some_and(|current| current.insert_mode);
            client.edit(EditKey::Insert(!insert))
        }
        Tn3270Input::Reset => {
            return match client.edit(EditKey::Insert(false)) {
                Ok(()) => accepted(1, false),
                Err(error)
                    if matches!(
                        error.failure,
                        tn3270::Failure::Session(
                            Tn3270SessionError::Edit(EditReason::Locked)
                                | Tn3270SessionError::KeyboardLocked
                        )
                    ) =>
                {
                    accepted(1, false)
                }
                Err(error) => tn3270_failure(error),
            };
        }
        Tn3270Input::Cursor { row, column } => {
            if client.view().is_some_and(|current| current.keyboard_locked) {
                return Mutation::new("rejected");
            }
            client.set_cursor(row, column)
        }
        Tn3270Input::Aid(aid) => {
            return match client.send_aid(aid, deadline).await {
                Ok(()) => accepted(1, true),
                Err(error) => tn3270_failure(error),
            };
        }
        Tn3270Input::Function(key) => {
            let sent = if is_ibm_i {
                client.send_function(key, IBM_I_FUNCTION_WAIT, deadline).await
            } else {
                client.send_aid(Aid::Pf(key), deadline).await
            };
            return match sent {
                Ok(()) => accepted(1, true),
                Err(error) => tn3270_failure(error),
            };
        }
        Tn3270Input::IbmIKey(key) => {
            return match client.send_ibm_i_key(key, deadline).await {
                Ok(()) => accepted(1, true),
                Err(error) => tn3270_failure(error),
            };
        }
        Tn3270Input::PageUp | Tn3270Input::PageDown => {
            let pf = FunctionKey::new(if matches!(action, Tn3270Input::PageUp) {
                7
            } else {
                8
            })
            .expect("PF7/PF8 is valid");
            // On IBM i TN3270, plain PF7/PF8 AID maps to PageUp/PageDown (Roll Down/Up),
            // whereas send_function sends PA1+PF7/PF8 which means F7/F8.
            return match client.send_aid(Aid::Pf(pf), deadline).await {
                Ok(()) => accepted(1, true),
                Err(error) => tn3270_failure(error),
            };
        }
    };
    match result {
        Ok(()) => accepted(1, false),
        Err(error) => tn3270_failure(error),
    }
}

async fn apply_vt(
    client: &mut vt::Connection,
    action: VtInput,
    deadline: Instant,
    admit: impl FnOnce() -> Option<OperationPermit>,
) -> Mutation {
    if let VtInput::Mouse(event) = action {
        let Some(_permit) = admit() else {
            return Mutation::new("interrupted");
        };
        return match client.send_mouse(event, deadline).await {
            Ok(receipt) => accepted(
                usize::from(receipt.application_bytes != 0),
                receipt.application_bytes != 0,
            ),
            Err(error) => vt_failure(error),
        };
    }
    let input = match &action {
        VtInput::Text { text, alt } => vt::ApplicationInput::Text { text, alt: *alt },
        VtInput::Key(key, modifiers) => vt::ApplicationInput::Key {
            key: *key,
            modifiers: *modifiers,
        },
        VtInput::Paste(text) => vt::ApplicationInput::Paste(text),
        VtInput::Mouse(_) | VtInput::Resize(_) => return Mutation::new("rejected"),
    };
    // The permit lives through the write result, even if the HTTP waiter goes
    // away. The native gate runs only after the first pacing delay.
    let mut permit = None;
    let result = client
        .send_guarded(input, deadline, || {
            permit = admit();
            permit.is_some()
        })
        .await;
    match result {
        Ok(receipt) => accepted(
            usize::from(receipt.application_bytes != 0),
            receipt.application_bytes != 0,
        ),
        Err(error) => vt_failure(error),
    }
}

fn tn3270_failure(error: tn3270::ClientError) -> Mutation {
    if error.delivery == tn3270::Delivery::PossiblySent {
        uncertain()
    } else if matches!(error.failure, tn3270::Failure::Session(_)) {
        Mutation::new("rejected")
    } else {
        Mutation::new("interrupted")
    }
}

fn reason_3270(error: tn3270::ClientError) -> Option<FailedConnection> {
    match error.failure {
        tn3270::Failure::Eof | tn3270::Failure::Closed => None,
        tn3270::Failure::Session(_) | tn3270::Failure::Limit => Some(FailedConnection::Protocol),
        _ => Some(FailedConnection::Communication),
    }
}

fn reason_vt(error: vt::ClientError) -> Option<FailedConnection> {
    match error.failure {
        vt::Failure::Eof | vt::Failure::Closed => None,
        vt::Failure::Session(_) | vt::Failure::Limit => Some(FailedConnection::Protocol),
        _ => Some(FailedConnection::Communication),
    }
}

fn vt_failure(error: vt::ClientError) -> Mutation {
    if error.delivery == vt::Delivery::PossiblySent {
        uncertain()
    } else if matches!(error.failure, vt::Failure::Input(_)) {
        Mutation::new("rejected")
    } else {
        Mutation::new("interrupted")
    }
}

fn accepted(applied: usize, flushed: bool) -> Mutation {
    Mutation {
        applied,
        aid: if flushed { "flushed" } else { "none" },
        ..Mutation::new("accepted")
    }
}

fn uncertain() -> Mutation {
    Mutation {
        aid: "unknown",
        ..Mutation::new("interrupted")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vt_clean_eof_is_distinct_from_protocol_and_write_failures() {
        for (failure, expected) in [
            (vt::Failure::Eof, None),
            (
                vt::Failure::Session(ts5250_vt::session::Fault::WorkLimit),
                Some(FailedConnection::Protocol),
            ),
            (vt::Failure::Timeout, Some(FailedConnection::Communication)),
        ] {
            assert_eq!(
                reason_vt(vt::ClientError {
                    phase: vt::Phase::Read,
                    failure,
                    delivery: vt::Delivery::NotSent,
                }),
                expected
            );
        }
    }
}
