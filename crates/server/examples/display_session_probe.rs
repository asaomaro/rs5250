//! Explicit, bounded native verification. Stdout contains only a fixed JSON receipt before exit.
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read},
    num::NonZeroU16,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::time;
use ts5250_hostserver::auth::{self, Password, PasswordLevel, Seed, UserId};
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::{
        DisplayConfig,
        input::{InputAction, InputKey, InputOutcome},
    },
    screen::{field::FieldSpec, limits::ScreenLimits, model::PublicContent},
    session::{
        auth::{AuthError, AuthFuture, AuthProvider, AuthResponse, Authentication, SubstituteKind},
        client::{
            CommandOutcome, DisplaySession, SessionEnd, SessionState, SessionTiming, SessionUpdates,
        },
        config::DisplayOptions,
        conversation::{ConversationError, DisplayUpdate, Presentation},
        interaction::{AidDelivery, AidReceipt, DisplayVersion, Interaction},
        transport::{ConnectTimeouts, TransportConfig, TransportSecurity},
    },
    terminal_type::ScreenSize,
};
use zeroize::Zeroizing;

const INPUT_LIMIT: usize = 4096;
const PROBE_TIMEOUT: Duration = Duration::from_secs(75);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Anonymous,
    ManualSignon,
    SeededSignon,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u8,
    host: String,
    port: u16,
    plaintext: bool,
    scenario: Scenario,
    user: Option<String>,
    password: Option<String>,
    password_level: Option<u8>,
}
struct Credentials {
    user: Zeroizing<String>,
    password: Zeroizing<String>,
}
struct Admitted {
    transport: TransportConfig,
    scenario: Scenario,
    credentials: Option<Credentials>,
    authentication: Option<Authentication>,
    proof_prepared: Arc<AtomicBool>,
}

struct SeededProvider {
    credentials: auth::Credentials,
    level: PasswordLevel,
    kind: SubstituteKind,
    proof_prepared: Arc<AtomicBool>,
}

impl AuthProvider for SeededProvider {
    fn respond(&mut self, server_seed: [u8; 8]) -> AuthFuture<'_> {
        Box::pin(async move {
            let mut randomness = Zeroizing::new([0u8; 8]);
            SystemRandom::new()
                .fill(&mut *randomness)
                .map_err(|_| AuthError::ProviderFailed)?;
            let client = Seed::new(*randomness);
            let substitute = auth::password_substitute(
                &self.credentials,
                self.level,
                &client,
                &Seed::new(server_seed),
            )
            .map_err(|_| AuthError::ProviderFailed)?;
            let reply =
                AuthResponse::new(self.kind, *client.expose(), substitute.expose().to_vec())?;
            self.proof_prepared.store(true, Ordering::Relaxed);
            Ok(reply)
        })
    }
}

/// Parse only one closed, bounded document before preparing a host endpoint.
fn admit(mut request: Request) -> Option<Admitted> {
    let user = request.user.take().map(Zeroizing::new);
    let password = request.password.take().map(Zeroizing::new);
    let mut credentials = match (request.scenario, user, password) {
        (Scenario::Anonymous, None, None) => None,
        (Scenario::ManualSignon | Scenario::SeededSignon, Some(user), Some(password))
            if (1..=10).contains(&user.len())
                && user.bytes().all(|value| {
                    value.is_ascii_alphanumeric() || matches!(value, b'_' | b'@' | b'$' | b'#')
                })
                && (1..=128).contains(&password.len())
                && password
                    .bytes()
                    .all(|value| value.is_ascii_graphic() || value == b' ') =>
        {
            Some(Credentials { user, password })
        }
        _ => return None,
    };
    let proof_prepared = Arc::new(AtomicBool::new(false));
    let authentication = match (request.scenario, request.password_level) {
        (Scenario::SeededSignon, Some(level)) => {
            let level = PasswordLevel::try_from(level).ok()?;
            let kind = match level {
                PasswordLevel::Level0 | PasswordLevel::Level1 => SubstituteKind::Des,
                PasswordLevel::Level2 | PasswordLevel::Level3 => SubstituteKind::Sha1,
                PasswordLevel::Level4 => SubstituteKind::Sha512,
            };
            let supplied = credentials.take()?;
            let user = UserId::new(&supplied.user).ok()?;
            let wire_user = user.expose_normalized().encode_utf16().collect();
            let password =
                Password::new(supplied.password.trim_end_matches(' ').to_owned()).ok()?;
            let credentials = auth::Credentials::new(user, password);
            Some(Authentication::new(
                wire_user,
                kind,
                SeededProvider {
                    credentials,
                    level,
                    kind,
                    proof_prepared: proof_prepared.clone(),
                },
            ))
        }
        (Scenario::Anonymous | Scenario::ManualSignon, None) => None,
        _ => return None,
    };
    if request.version != 1 || !request.plaintext {
        return None;
    }
    let port = NonZeroU16::new(request.port)?;
    let transport = TransportConfig::prepare(
        &request.host,
        port,
        TransportSecurity::Plaintext,
        ConnectTimeouts::default(),
    )
    .ok()?;
    Some(Admitted {
        transport,
        scenario: request.scenario,
        credentials,
        authentication,
        proof_prepared,
    })
}

#[derive(Default, Serialize)]
struct Evidence {
    connected: bool,
    signon_form: bool,
    credentials_submitted: bool,
    proof_prepared: bool,
    authenticated_menu: bool,
    signoff_submitted: bool,
    signoff_confirmed: bool,
    local_stopped: bool,
}

/// Derive only fixed categories from the native owner's typed results.
fn classify(error: ConversationError) -> &'static str {
    match error {
        ConversationError::Transport(_) => "transport",
        ConversationError::Display(error) => {
            use ts5250_tn5250::datastream::error::DisplayError;
            match error {
                DisplayError::UnsupportedFeature(_) => "unsupported_display",
                DisplayError::InvalidOrder { .. } => "invalid_order",
                DisplayError::InvalidAddress { .. } => "invalid_address",
                DisplayError::Limit { .. } => "display_limit",
                _ => "display",
            }
        }
        ConversationError::Timeout => "timeout",
        ConversationError::Authentication(_) => "authentication_provider",
        ConversationError::InvalidStartup => "invalid_startup",
        ConversationError::DeviceInUse => "device_in_use",
        ConversationError::StartupRejected => "startup_rejected",
        ConversationError::PeerTerminated => "peer_terminated",
        ConversationError::Wire | ConversationError::IncompleteWire => "wire",
        _ => "closed",
    }
}

fn screen(state: SessionState) -> Result<Option<Arc<DisplayUpdate>>, &'static str> {
    match state {
        SessionState::Live {
            presentation: Presentation::Display,
            display,
            ..
        } => Ok(display),
        SessionState::Live { .. } => Ok(None),
        SessionState::Closed(SessionEnd::Failure(error)) => Err(classify(error)),
        SessionState::Closed(_) => Err("closed"),
    }
}

fn screen_labels(view: &DisplayUpdate) -> Result<Zeroizing<String>, &'static str> {
    let text = Zeroizing::new(
        view.screen
            .text(&ScreenLimits::default())
            .map_err(|_| "screen_limit")?,
    );
    let mut labels = Zeroizing::new(text.split_whitespace().collect::<Vec<_>>().join(" "));
    labels.make_ascii_uppercase();
    Ok(labels)
}

fn has_prompt(
    view: &DisplayUpdate,
    field: &FieldSpec,
    matches: impl FnOnce(&str) -> bool,
) -> Result<bool, &'static str> {
    let (row, column) = view
        .screen
        .geometry()
        .row_col(field.start)
        .map_err(|_| "field_position")?;
    let line = Zeroizing::new(
        view.screen
            .row_text(row, &ScreenLimits::default())
            .map_err(|_| "screen_limit")?,
    );
    let Some(prefix) = line.is_ascii().then(|| line.get(..column)).flatten() else {
        return Ok(false);
    };
    Ok(matches(prefix))
}

fn word_prompt(line: &str, prompt: &str) -> bool {
    line.split(|ch: char| !ch.is_ascii_alphabetic())
        .any(|word| word.eq_ignore_ascii_case(prompt))
}

fn blank_field(view: &DisplayUpdate, field: &FieldSpec) -> Result<bool, &'static str> {
    let snapshot = view
        .screen
        .snapshot(&ScreenLimits::default())
        .map_err(|_| "screen_limit")?;
    let cells = snapshot
        .cells()
        .get(field.start..field.start + field.len)
        .ok_or("field_position")?;
    Ok(cells.iter().all(|cell| {
        matches!(
            cell.content,
            PublicContent::Blank | PublicContent::Null | PublicContent::Glyph { ch: ' ', .. }
        )
    }))
}

/// Require one writable user field and one following hidden field on a recognized sign-on view.
fn signon_fields(view: &DisplayUpdate) -> Result<Option<(FieldSpec, FieldSpec)>, &'static str> {
    if view.status.locked {
        return Ok(None);
    }
    let mut available = view
        .screen
        .fields()
        .iter()
        .filter(|field| !field.ffw.bypass());
    let (Some(user), Some(password)) = (available.next(), available.next()) else {
        return Ok(None);
    };
    // A full auto-enter field can send an AID before the next credential is typed.
    if available.next().is_some()
        || user.attribute.non_display()
        || !password.attribute.non_display()
        || user.start >= password.start
        || user.len != 10
        || password.len != 128
        || user.ffw.auto_enter()
        || password.ffw.auto_enter()
        || !has_prompt(view, user, |line| word_prompt(line, "USER"))?
        || !has_prompt(view, password, |line| word_prompt(line, "PASSWORD"))?
    {
        return Ok(None);
    }
    Ok(Some((*user, *password)))
}

async fn wait_for_signon(
    updates: &mut SessionUpdates,
) -> Result<(Arc<DisplayUpdate>, FieldSpec, FieldSpec), &'static str> {
    let mut next = updates.latest();
    loop {
        if let Some(view) = screen(next)?
            && let Some((user, password)) = signon_fields(&view)?
        {
            return Ok((view, user, password));
        }
        next = updates.changed().await.ok_or("closed")?;
    }
}

/// Only the last locally committed version can advance a sequence that types credentials.
async fn apply(
    session: &DisplaySession,
    token: &mut DisplayVersion,
    action: InputAction,
) -> Result<AidReceipt, &'static str> {
    let result = session
        .submit(token.clone(), Interaction::Input(action))
        .map_err(|_| "admission")?
        .wait()
        .await;
    match result {
        CommandOutcome::Applied(receipt) if receipt.outcome == Some(InputOutcome::Accepted) => {
            *token = receipt.next_version;
            Ok(receipt.aid)
        }
        CommandOutcome::Failed(error) => Err(classify(error)),
        _ => Err("input_refused"),
    }
}

async fn fill(
    session: &DisplaySession,
    token: &mut DisplayVersion,
    view: &DisplayUpdate,
    target: &FieldSpec,
    value: &str,
) -> Result<(), &'static str> {
    if target.ffw.auto_enter()
        || value.len() > target.len
        || (!target.attribute.non_display() && !blank_field(view, target)?)
    {
        return Err("field_shape");
    }
    let (row, column) = view
        .screen
        .geometry()
        .row_col(target.start)
        .map_err(|_| "field_position")?;
    for action in [
        InputAction::MoveTo { row, column },
        InputAction::Key(InputKey::EraseField),
    ] {
        if !matches!(apply(session, token, action).await?, AidReceipt::None) {
            return Err("unexpected_auto_enter");
        }
    }
    for ch in value.chars() {
        if !matches!(
            apply(session, token, InputAction::Character(ch)).await?,
            AidReceipt::None
        ) {
            return Err("unexpected_auto_enter");
        }
    }
    Ok(())
}

async fn enter(session: &DisplaySession, token: &mut DisplayVersion) -> Result<(), &'static str> {
    let delivery = match apply(session, token, InputAction::Aid(AidKey::Enter)).await? {
        AidReceipt::Flushed => AidDelivery::Flushed,
        AidReceipt::Waiting(result) => result.wait().await,
        AidReceipt::None => AidDelivery::NotSent,
    };
    (delivery == AidDelivery::Flushed)
        .then_some(())
        .ok_or("aid_not_confirmed_locally")
}

fn rejected_signon(view: &DisplayUpdate, host_error: bool) -> Result<bool, &'static str> {
    // A READ can unlock the old form while its queued AID is still being processed by the host.
    Ok((host_error || view.status.awaiting_help) && signon_fields(view)?.is_some())
}

async fn wait_for_menu(
    session: &DisplaySession,
    updates: &mut SessionUpdates,
) -> Result<Arc<DisplayUpdate>, &'static str> {
    let mut subsequent = updates.latest();
    let mut acknowledgements = 0;
    loop {
        let host_error = matches!(
            &subsequent,
            SessionState::Live { indicators, .. } if indicators.error_message
        );
        if let Some(view) = screen(subsequent)?
            && !view.status.locked
        {
            let labels = screen_labels(&view)?;
            if labels.contains("MAIN MENU") {
                return Ok(view);
            }
            if rejected_signon(&view, host_error)? {
                return Err("signon_rejected");
            }
            if labels.contains("DISPLAY PROGRAM MESSAGES") && acknowledgements < 2 {
                let mut token = view.version.clone().ok_or("no_input_version")?;
                enter(session, &mut token).await?;
                acknowledgements += 1;
            }
        }
        subsequent = updates.changed().await.ok_or("closed")?;
    }
}

/// Touch only the terminal's own sign-on and sign-off flow. No credentials are retried.
async fn exercise(
    session: &DisplaySession,
    scenario: Scenario,
    credentials: Option<Credentials>,
    proof_prepared: &AtomicBool,
    evidence: &mut Evidence,
) -> Result<(), &'static str> {
    let mut updates = session.subscribe();
    if scenario != Scenario::SeededSignon {
        let (view, user, password) = wait_for_signon(&mut updates).await?;
        evidence.signon_form = true;
        let Some(credentials) = credentials else {
            return Ok(());
        };
        let mut token = view.version.clone().ok_or("no_input_version")?;
        fill(session, &mut token, &view, &user, &credentials.user).await?;
        fill(session, &mut token, &view, &password, &credentials.password).await?;
        drop(credentials);
        enter(session, &mut token).await?;
        evidence.credentials_submitted = true;
    }
    let menu = wait_for_menu(session, &mut updates).await?;
    if scenario == Scenario::SeededSignon && !proof_prepared.load(Ordering::Relaxed) {
        return Err("authentication_provider");
    }
    evidence.authenticated_menu = true;
    let mut candidates =
        menu.screen.fields().iter().filter(|field| {
            !field.ffw.bypass() && !field.attribute.non_display() && field.len >= 20
        });
    let command = candidates.next().ok_or("command_field")?;
    if candidates.next().is_some()
        || !has_prompt(&menu, command, |line| line.trim_end().ends_with("===>"))?
    {
        return Err("command_field");
    }
    let mut token = menu.version.clone().ok_or("no_input_version")?;
    fill(session, &mut token, &menu, command, "SIGNOFF").await?;
    enter(session, &mut token).await?;
    evidence.signoff_submitted = true;
    match wait_for_signon(&mut updates).await {
        Ok(_) => {
            evidence.signon_form = true;
            evidence.signoff_confirmed = true;
        }
        Err("peer_terminated") => evidence.signoff_confirmed = true,
        Err(error) => return Err(error),
    }
    Ok(())
}

async fn run(options: Admitted, evidence: &mut Evidence) -> Result<(), &'static str> {
    let mut display = DisplayOptions::new(DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    });
    display.authentication = options.authentication;
    let mut session =
        DisplaySession::connect(&options.transport, display, SessionTiming::default())
            .await
            .map_err(classify)?;
    evidence.connected = true;
    let result = time::timeout(
        PROBE_TIMEOUT,
        exercise(
            &session,
            options.scenario,
            options.credentials,
            &options.proof_prepared,
            evidence,
        ),
    )
    .await;
    session.close().await;
    evidence.proof_prepared = options.proof_prepared.load(Ordering::Relaxed);
    evidence.local_stopped = matches!(session.state(), SessionState::Closed(_));
    result.map_err(|_| "probe_timeout")?
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let argv: Vec<_> = std::env::args_os().skip(1).take(2).collect();
    if argv == ["--self-check"] {
        println!("{{\"version\":1,\"ok\":true,\"network\":false}}");
        return ExitCode::SUCCESS;
    }
    if !argv.is_empty() {
        eprintln!("display_session_probe: rejected input");
        return ExitCode::from(2);
    }
    let mut bytes = Zeroizing::new(Vec::new());
    if io::stdin()
        .take((INPUT_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > INPUT_LIMIT
    {
        eprintln!("display_session_probe: rejected input");
        return ExitCode::from(2);
    }
    let Some(options) = serde_json::from_slice::<Request>(&bytes)
        .ok()
        .and_then(admit)
    else {
        eprintln!("display_session_probe: rejected input");
        return ExitCode::from(2);
    };
    drop(bytes);
    let scenario = options.scenario;
    let mut evidence = Evidence::default();
    let result = run(options, &mut evidence).await;
    println!(
        "{}",
        serde_json::json!({ "version": 1, "scenario": scenario, "ok": result.is_ok(), "error": result.err(), "evidence": evidence })
    );
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts5250_tn5250::{
        datastream::{apply::Progress, input::InputStatus},
        protocol::constants::ffw::AUTO_ENTER,
        screen::{
            attributes::DisplayAttribute,
            field::{ContinuedSegment, DbcsType, Ffw, Progression},
            geometry::Geometry,
            model::{CellContent, CellSpec, Columns, RawGlyph, Screen},
        },
    };

    fn form(user_flags: u16, password_flags: u16, password_label: &str) -> DisplayUpdate {
        let limits = ScreenLimits::default();
        let geometry = Geometry::new(24, 80, &limits).unwrap();
        let visible = DisplayAttribute::default();
        let hidden = DisplayAttribute::new(0x27).unwrap();
        let mut cells = vec![
            CellSpec {
                content: CellContent::Null,
                attribute: visible
            };
            geometry.len()
        ];
        for (start, label) in [(80, "User"), (160, password_label)] {
            for (cell, ch) in cells[start..].iter_mut().zip(label.chars()) {
                cell.content = CellContent::Glyph {
                    ch,
                    columns: Columns::One,
                    raw: RawGlyph::new(&[0xc1]).unwrap(),
                };
            }
        }
        let field = |start, len, flags, attribute| FieldSpec {
            start,
            len,
            input_len: len,
            ffw: Ffw::new(flags),
            attribute,
            dbcs: DbcsType::None,
            continued: ContinuedSegment::None,
            progress: Progression::None,
            unicode: None,
            max_return_bytes: None,
            self_check: None,
        };
        let fields = vec![
            field(100, 10, user_flags, visible),
            field(180, 128, password_flags, hidden),
        ];
        DisplayUpdate {
            version: None,
            ccsid: 37,
            input_fields: fields
                .iter()
                .map(|field| ts5250_tn5250::datastream::input::FieldInputInfo {
                    start: field.start,
                    length: field.len,
                    word_wrap: false,
                    either_active: false,
                    exit_ready: false,
                })
                .collect(),
            screen: Screen::new(geometry, cells, fields, Default::default(), &limits).unwrap(),
            status: InputStatus {
                cursor: 100,
                home: 0,
                cursor_input_only: false,
                command_attention: [false; 24],
                cursor_visible: true,
                locked: false,
                insert: false,
                awaiting_help: false,
                sysreq: false,
            },
            progress: Progress::Complete,
            aid: Default::default(),
        }
    }

    #[test]
    fn recognizes_a_padded_form_by_physical_prompt_and_rejects_wrong_label() {
        let view = form(0, 0, "Password");
        let (user, _) = signon_fields(&view).unwrap().unwrap();
        assert_eq!(user.input_len, 10);
        assert!(blank_field(&view, &user).unwrap());
        assert!(signon_fields(&form(0, 0, "Notes")).unwrap().is_none());
    }

    #[test]
    fn auto_enter_form_is_rejected_before_credentials_can_be_typed() {
        for (user, password) in [(AUTO_ENTER, 0), (0, AUTO_ENTER)] {
            assert!(
                signon_fields(&form(user, password, "Password"))
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn an_unlocked_signon_form_without_a_host_error_keeps_waiting() {
        let view = form(0, 0, "Password");
        assert!(!rejected_signon(&view, false).unwrap());
        assert!(rejected_signon(&view, true).unwrap());
    }
}
