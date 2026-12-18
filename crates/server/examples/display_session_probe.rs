//! Explicit, bounded native verification. Stdout contains only a fixed JSON receipt before exit.
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read},
    num::{NonZeroU16, NonZeroUsize},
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
        query_reply::DisplayProfile,
    },
    printer::{
        client::{
            PrinterDecision, PrinterDecisionOutcome, PrinterEnd, PrinterJobReply,
            PrinterOutputPolicy, PrinterReplyDelivery, PrinterSession, PrinterSessionError,
            PrinterState,
        },
        connection::{PrinterConnectionError, PrinterOptions},
        core::{PrinterRecordError, PrinterStartup},
        job::PrinterContent,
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
const STEP_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Anonymous,
    ManualSignon,
    SeededSignon,
    EnhancedLive,
    PrinterLive,
    DsmLive,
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
#[derive(Clone)]
struct Credentials {
    user: Zeroizing<String>,
    password: Zeroizing<String>,
}
struct Admitted {
    transport: TransportConfig,
    scenario: Scenario,
    credentials: Option<Credentials>,
    authentication: Option<Authentication>,
    printer_authentication: Option<Authentication>,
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
        (
            Scenario::ManualSignon
            | Scenario::SeededSignon
            | Scenario::EnhancedLive
            | Scenario::PrinterLive
            | Scenario::DsmLive,
            Some(user),
            Some(password),
        ) if (1..=10).contains(&user.len())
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
    let build_auth = |supplied: &Credentials, level: u8, flag: Arc<AtomicBool>| -> Option<Authentication> {
        let level = PasswordLevel::try_from(level).ok()?;
        let kind = match level {
            PasswordLevel::Level0 | PasswordLevel::Level1 => SubstituteKind::Des,
            PasswordLevel::Level2 | PasswordLevel::Level3 => SubstituteKind::Sha1,
            PasswordLevel::Level4 => SubstituteKind::Sha512,
        };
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
                proof_prepared: flag,
            },
        ))
    };
    let (authentication, printer_authentication) = match (request.scenario, request.password_level) {
        (Scenario::SeededSignon | Scenario::EnhancedLive | Scenario::DsmLive, Some(level)) => {
            let supplied = credentials.take()?;
            (Some(build_auth(&supplied, level, proof_prepared.clone())?), None)
        }
        (Scenario::PrinterLive, Some(level)) => {
            let supplied = credentials.take()?;
            let display_auth = build_auth(&supplied, level, proof_prepared.clone())?;
            let printer_flag = Arc::new(AtomicBool::new(false));
            let printer_auth = build_auth(&supplied, level, printer_flag)?;
            (Some(display_auth), Some(printer_auth))
        }
        (Scenario::Anonymous | Scenario::ManualSignon, None) => (None, None),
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
        printer_authentication,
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

#[derive(Default, Serialize)]
struct EnhancedEvidence {
    enhanced_profile: bool,
    prompt_opened: bool,
    help_opened: bool,
    window_observed: bool,
    selection_observed: bool,
    scrollbar_observed: bool,
    returned_to_menu: bool,
}

#[derive(Default, Serialize)]
struct PrinterEvidence {
    printer_ready: bool,
    device_assigned: bool,
    associated_display_connected: bool,
    print_command_submitted: bool,
    job_received: bool,
    scs_pages_nonzero: bool,
    reply_flushed: bool,
    printer_closed: bool,
}

fn classify_printer_error(error: &PrinterSessionError) -> &'static str {
    match error {
        PrinterSessionError::Connection(PrinterConnectionError::Transport(_)) => {
            "printer_transport"
        }
        PrinterSessionError::Connection(PrinterConnectionError::Timeout) => "printer_timeout",
        PrinterSessionError::Connection(PrinterConnectionError::Record(
            PrinterRecordError::DeviceInUse,
        )) => "printer_device_in_use",
        PrinterSessionError::Connection(PrinterConnectionError::Record(_)) => {
            "printer_startup_rejected"
        }
        PrinterSessionError::ConfirmationTimeout => "printer_timeout",
        _ => "printer_closed",
    }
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

async fn send_aid(
    session: &DisplaySession,
    token: &mut DisplayVersion,
    aid: AidKey,
) -> Result<(), &'static str> {
    let delivery = match apply(session, token, InputAction::Aid(aid)).await? {
        AidReceipt::Flushed => AidDelivery::Flushed,
        AidReceipt::Waiting(result) => result.wait().await,
        AidReceipt::None => AidDelivery::NotSent,
    };
    (delivery == AidDelivery::Flushed)
        .then_some(())
        .ok_or("aid_not_confirmed_locally")
}

async fn enter(session: &DisplaySession, token: &mut DisplayVersion) -> Result<(), &'static str> {
    send_aid(session, token, AidKey::Enter).await
}

fn find_command_field(view: &DisplayUpdate) -> Result<FieldSpec, &'static str> {
    let mut candidates = view
        .screen
        .fields()
        .iter()
        .filter(|field| !field.ffw.bypass() && !field.attribute.non_display() && field.len >= 20);
    let command = candidates.next().ok_or("command_field")?;
    if candidates.next().is_some()
        || !has_prompt(view, command, |line| line.trim_end().ends_with("===>"))?
    {
        return Err("command_field");
    }
    Ok(*command)
}

fn observe_enhanced(view: &DisplayUpdate, enhanced: &mut EnhancedEvidence) {
    if !view.screen.windows().is_empty() {
        enhanced.window_observed = true;
    }
    if !view.screen.selections().is_empty() {
        enhanced.selection_observed = true;
    }
    if !view.screen.scrollbars().is_empty() {
        enhanced.scrollbar_observed = true;
    }
}

async fn wait_for_screen_matching<F>(
    updates: &mut SessionUpdates,
    previous_version: Option<&DisplayVersion>,
    mut enhanced: Option<&mut EnhancedEvidence>,
    mut predicate: F,
) -> Result<Arc<DisplayUpdate>, &'static str>
where
    F: FnMut(&DisplayUpdate, &str) -> bool,
{
    let step = async {
        let mut next = updates.latest();
        loop {
            if let Some(view) = screen(next)? {
                let is_new = previous_version.is_none_or(|prev| view.version.as_ref() != Some(prev));
                if let Some(ref mut obs) = enhanced {
                    observe_enhanced(&view, obs);
                }
                if is_new && !view.status.locked {
                    let labels = screen_labels(&view)?;
                    if predicate(&view, &labels) {
                        return Ok(view);
                    }
                }
            }
            next = updates.changed().await.ok_or("closed")?;
        }
    };
    time::timeout(STEP_TIMEOUT, step)
        .await
        .map_err(|_| "enhanced_step_timeout")?
}

fn is_authenticated_menu(view: &DisplayUpdate, labels: &str) -> bool {
    labels.contains("MAIN MENU")
        || (find_command_field(view).is_ok()
            && (labels.contains("SELECTION OR COMMAND") || labels.contains("PUB400")))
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
            if labels.contains("MAIN MENU")
                || (find_command_field(&view).is_ok()
                    && (labels.contains("SELECTION OR COMMAND") || labels.contains("PUB400")))
            {
                return Ok(view);
            }
            if rejected_signon(&view, host_error)?
                || (labels.contains("PASSWORD") && labels.contains("EXPIRED"))
            {
                return Err("signon_rejected");
            }
            if (labels.contains("DISPLAY PROGRAM MESSAGES")
                || labels.contains("SIGN-ON INFORMATION")
                || labels.contains("PRESS ENTER TO CONTINUE"))
                && acknowledgements < 3
            {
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
    let command = find_command_field(&menu)?;
    let mut token = menu.version.clone().ok_or("no_input_version")?;
    fill(session, &mut token, &menu, &command, "SIGNOFF").await?;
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

async fn exercise_enhanced(
    session: &DisplaySession,
    proof_prepared: &AtomicBool,
    evidence: &mut Evidence,
    enhanced: &mut EnhancedEvidence,
) -> Result<(), &'static str> {
    let mut updates = session.subscribe();
    let menu = wait_for_menu(session, &mut updates).await?;
    if !proof_prepared.load(Ordering::Relaxed) {
        return Err("authentication_provider");
    }
    evidence.authenticated_menu = true;
    observe_enhanced(&menu, enhanced);

    let command = find_command_field(&menu)?;
    let mut token = menu.version.clone().ok_or("no_input_version")?;
    fill(session, &mut token, &menu, &command, "DSPJOB").await?;
    send_aid(session, &mut token, AidKey::F4).await?;

    let prompt = wait_for_screen_matching(
        &mut updates,
        Some(&token),
        Some(enhanced),
        |view, labels| {
            !is_authenticated_menu(view, labels)
                && (labels.contains("DISPLAY JOB") || labels.contains("DSPJOB"))
        },
    )
    .await?;
    enhanced.prompt_opened = true;

    let mut prompt_token = prompt.version.clone().ok_or("no_input_version")?;
    send_aid(session, &mut prompt_token, AidKey::F1).await?;

    let help = wait_for_screen_matching(
        &mut updates,
        Some(&prompt_token),
        Some(enhanced),
        |view, labels| !view.screen.windows().is_empty() || labels.contains("HELP"),
    )
    .await?;
    enhanced.help_opened = true;

    let mut help_token = help.version.clone().ok_or("no_input_version")?;
    send_aid(session, &mut help_token, AidKey::F12).await?;

    let after_help = wait_for_screen_matching(
        &mut updates,
        Some(&help_token),
        Some(enhanced),
        |view, labels| {
            is_authenticated_menu(view, labels)
                || labels.contains("DISPLAY JOB")
                || labels.contains("DSPJOB")
        },
    )
    .await?;
    let returned_menu = if is_authenticated_menu(&after_help, &screen_labels(&after_help)?) {
        after_help
    } else {
        let mut back_token = after_help.version.clone().ok_or("no_input_version")?;
        send_aid(session, &mut back_token, AidKey::F3).await?;
        wait_for_screen_matching(&mut updates, Some(&back_token), Some(enhanced), is_authenticated_menu)
            .await?
    };
    enhanced.returned_to_menu = true;

    let cmd = find_command_field(&returned_menu)?;
    let mut signoff_token = returned_menu.version.clone().ok_or("no_input_version")?;
    fill(session, &mut signoff_token, &returned_menu, &cmd, "SIGNOFF").await?;
    enter(session, &mut signoff_token).await?;
    evidence.signoff_submitted = true;
    match time::timeout(STEP_TIMEOUT, wait_for_signon(&mut updates))
        .await
        .map_err(|_| "enhanced_step_timeout")?
    {
        Ok(_) => {
            evidence.signon_form = true;
            evidence.signoff_confirmed = true;
        }
        Err("peer_terminated") => evidence.signoff_confirmed = true,
        Err(error) => return Err(error),
    }
    Ok(())
}

async fn wait_for_printer_ready(
    printer: &PrinterSession,
) -> Result<Vec<u16>, &'static str> {
    let mut updates = printer.subscribe();
    let step = async {
        let mut state = updates.latest();
        loop {
            match state {
                PrinterState::Ready(startup) => {
                    return match startup.as_ref() {
                        PrinterStartup::Ready { device, .. } => Ok(device.clone()),
                        PrinterStartup::AwaitingDeviceRequest => Err("printer_startup_rejected"),
                    };
                }
                PrinterState::Closed(PrinterEnd::Failure(err)) => {
                    return Err(classify_printer_error(&err));
                }
                PrinterState::Closed(_) => return Err("printer_closed"),
                _ => {}
            }
            state = updates.changed().await.ok_or("printer_closed")?;
        }
    };
    time::timeout(STEP_TIMEOUT, step)
        .await
        .map_err(|_| "printer_timeout")?
}

async fn run_printer(
    options: Admitted,
    evidence: &mut Evidence,
    printer_ev: &mut PrinterEvidence,
) -> Result<(), &'static str> {
    let policy = PrinterOutputPolicy::Confirm {
        timeout: STEP_TIMEOUT,
        max_held_events: NonZeroUsize::new(16).expect("non-zero"),
        max_held_bytes: NonZeroUsize::new(65536).expect("non-zero"),
    };
    let mut printer_opts = PrinterOptions::new(37);
    printer_opts.authentication = options.printer_authentication;
    let mut printer = match PrinterSession::connect(
        &options.transport,
        printer_opts,
        SessionTiming::default(),
        policy,
    )
    .await
    {
        Ok(session) => session,
        Err(err) => return Err(classify_printer_error(&err)),
    };

    let ready_res = wait_for_printer_ready(&printer).await;
    let device = match ready_res {
        Ok(device) => {
            printer_ev.printer_ready = true;
            if device.is_empty() {
                printer.close().await;
                printer_ev.printer_closed = matches!(printer.state(), PrinterState::Closed(_));
                return Err("printer_device_missing");
            }
            printer_ev.device_assigned = true;
            device
        }
        Err(err) => {
            printer.close().await;
            printer_ev.printer_closed = matches!(printer.state(), PrinterState::Closed(_));
            return Err(err);
        }
    };

    let mut display_opts = DisplayOptions::new(DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    });
    display_opts.profile = DisplayProfile::Enhanced;
    display_opts.associated_printer = Some(device);
    display_opts.authentication = options.authentication;
    let mut display = match DisplaySession::connect(
        &options.transport,
        display_opts,
        SessionTiming::default(),
    )
    .await
    {
        Ok(session) => session,
        Err(err) => {
            printer.close().await;
            printer_ev.printer_closed = matches!(printer.state(), PrinterState::Closed(_));
            return Err(classify(err));
        }
    };
    evidence.connected = true;
    printer_ev.associated_display_connected = true;

    let outcome = time::timeout(PROBE_TIMEOUT, async {
        let mut updates = display.subscribe();
        let menu = wait_for_menu(&display, &mut updates).await?;
        if !options.proof_prepared.load(Ordering::Relaxed) {
            return Err("authentication_provider");
        }
        evidence.authenticated_menu = true;

        let cmd = find_command_field(&menu)?;
        let mut token = menu.version.clone().ok_or("no_input_version")?;
        fill(&display, &mut token, &menu, &cmd, "DSPJOB OUTPUT(*PRINT)").await?;
        enter(&display, &mut token).await?;
        printer_ev.print_command_submitted = true;

        let job_outcome: Result<(), &'static str> = match time::timeout(STEP_TIMEOUT, printer.next_job()).await {
            Ok(Some(job)) => {
                printer_ev.job_received = true;
                let has_content = match &job.decoded.content {
                    PrinterContent::Scs { pages, .. } => !pages.is_empty(),
                    PrinterContent::HostTransformed { bytes, .. } => !bytes.is_empty(),
                };
                printer_ev.scs_pages_nonzero = has_content;
                match job.reply {
                    PrinterJobReply::Awaiting(reply_token) => {
                        let decision = if has_content {
                            PrinterDecision::Written
                        } else {
                            PrinterDecision::Cancel
                        };
                        match printer.submit_decision(reply_token, decision) {
                            Ok(waiter) => match time::timeout(STEP_TIMEOUT, waiter.wait()).await {
                                Ok(PrinterDecisionOutcome::Accepted {
                                    delivery: PrinterReplyDelivery::Flushed,
                                    ..
                                }) => {
                                    printer_ev.reply_flushed = true;
                                    if has_content {
                                        Ok(())
                                    } else {
                                        Err("printer_reply_failed")
                                    }
                                }
                                _ => Err("printer_reply_failed"),
                            },
                            Err(_) => Err("printer_reply_failed"),
                        }
                    }
                    PrinterJobReply::Flushed => {
                        printer_ev.reply_flushed = true;
                        if has_content {
                            Ok(())
                        } else {
                            Err("printer_reply_failed")
                        }
                    }
                }
            }
            Ok(None) => Err("printer_closed"),
            Err(_) => Err("printer_job_timeout"),
        };

        // Best-effort SIGNOFF on display regardless of printer job timeout.
        if let Ok(after_cmd) =
            wait_for_screen_matching(&mut updates, Some(&token), None, is_authenticated_menu).await
            && let Ok(signoff_cmd) = find_command_field(&after_cmd)
            && let Some(mut stoken) = after_cmd.version.clone()
            && fill(&display, &mut stoken, &after_cmd, &signoff_cmd, "SIGNOFF")
                .await
                .is_ok()
            && enter(&display, &mut stoken).await.is_ok()
        {
            evidence.signoff_submitted = true;
            match time::timeout(STEP_TIMEOUT, wait_for_signon(&mut updates)).await {
                Ok(Ok(_)) => {
                    evidence.signon_form = true;
                    evidence.signoff_confirmed = true;
                }
                Ok(Err("peer_terminated")) => evidence.signoff_confirmed = true,
                _ => {}
            }
        }
        job_outcome?;
        if !evidence.signoff_confirmed {
            return Err("enhanced_step_timeout");
        }
        Ok(())
    })
    .await;

    display.close().await;
    evidence.proof_prepared = options.proof_prepared.load(Ordering::Relaxed);
    evidence.local_stopped = matches!(display.state(), SessionState::Closed(_));
    printer.close().await;
    printer_ev.printer_closed = matches!(printer.state(), PrinterState::Closed(_));
    outcome.map_err(|_| "probe_timeout")?
}

async fn run_cmd(
    session: &DisplaySession,
    updates: &mut SessionUpdates,
    view: &DisplayUpdate,
    cmd_text: &str,
    enhanced: &mut EnhancedEvidence,
) -> Result<Arc<DisplayUpdate>, &'static str> {
    let cmd = find_command_field(view)?;
    let mut token = view.version.clone().ok_or("no_input_version")?;
    fill(session, &mut token, view, &cmd, cmd_text).await?;
    enter(session, &mut token).await?;
    wait_for_screen_matching(updates, Some(&token), Some(enhanced), |v, _| {
        find_command_field(v)
            .ok()
            .is_some_and(|f| blank_field(v, &f).unwrap_or(false))
    })
    .await
}

async fn exercise_dsm(
    session: &DisplaySession,
    proof_prepared: &AtomicBool,
    evidence: &mut Evidence,
    enhanced: &mut EnhancedEvidence,
) -> Result<(), &'static str> {
    let mut updates = session.subscribe();
    let menu = wait_for_menu(session, &mut updates).await?;
    if !proof_prepared.load(Ordering::Relaxed) {
        return Err("authentication_provider");
    }
    evidence.authenticated_menu = true;
    observe_enhanced(&menu, enhanced);

    // Enter QCMD for a 300-char command line; all temporary objects live only in QTEMP and vanish on SIGNOFF.
    let mut cur = run_cmd(session, &mut updates, &menu, "CALL QCMD", enhanced).await?;
    for setup in [
        "CRTSRCPF FILE(QTEMP/SD) RCDLEN(92)",
        "ADDPFM FILE(QTEMP/SD) MBR(D) SRCTYPE(DSPF)",
        "CRTSRCPF FILE(QTEMP/SC) RCDLEN(92)",
        "ADDPFM FILE(QTEMP/SC) MBR(C) SRCTYPE(CLLE)",
    ] {
        cur = run_cmd(session, &mut updates, &cur, setup, enhanced).await?;
    }

    // 8-line DDS emitting real IBM i D9/51 (WINDOW + WDWTITLE), D9/50 (SNGCHCFLD), and RSTDSP(*YES) Save/Restore.
    let dds_lines = [
        "     A                                      DSPSIZ(24 80 *DS3)",
        "     A                                      CA03(03)",
        "     A          R WIN1",
        "     A                                      WINDOW(4 10 10 48)",
        "     A                                      WDWTITLE((*TEXT ''''DSM LIVE''''))",
        "     A            OPT            2Y 0B  3  4SNGCHCFLD",
        "     A                                      CHOICE(1 ''''Choice One'''')",
        "     A                                      CHOICE(2 ''''Choice Two'''')",
    ];
    for (idx, line) in dds_lines.iter().enumerate() {
        let seq = idx + 1;
        let sql = format!(
            "RUNSQL SQL('INSERT INTO QTEMP/SD (SRCSEQ, SRCDAT, SRCDTA) VALUES({seq}, 0, ''{line}'')') COMMIT(*NONE)"
        );
        cur = run_cmd(session, &mut updates, &cur, &sql, enhanced).await?;
    }

    let cl_lines = [
        "PGM",
        "DCLF FILE(QTEMP/D)",
        "SNDRCVF RCDFMT(WIN1)",
        "ENDPGM",
    ];
    for (idx, line) in cl_lines.iter().enumerate() {
        let seq = idx + 1;
        let sql = format!(
            "RUNSQL SQL('INSERT INTO QTEMP/SC (SRCSEQ, SRCDAT, SRCDTA) VALUES({seq}, 0, ''{line}'')') COMMIT(*NONE)"
        );
        cur = run_cmd(session, &mut updates, &cur, &sql, enhanced).await?;
    }

    cur = run_cmd(
        session,
        &mut updates,
        &cur,
        "CRTDSPF FILE(QTEMP/D) SRCFILE(QTEMP/SD) SRCMBR(D) ENHDSP(*YES) RSTDSP(*YES)",
        enhanced,
    )
    .await?;
    cur = run_cmd(
        session,
        &mut updates,
        &cur,
        "CRTBNDCL PGM(QTEMP/C) SRCFILE(QTEMP/SC) SRCMBR(C)",
        enhanced,
    )
    .await?;
    enhanced.prompt_opened = true;

    // Invoke QTEMP/C: host sends D9/51 Window + D9/50 Selection Field (and Save/Restore on F3).
    let cmd = find_command_field(&cur)?;
    let mut token = cur.version.clone().ok_or("no_input_version")?;
    fill(session, &mut token, &cur, &cmd, "CALL QTEMP/C").await?;
    enter(session, &mut token).await?;

    let win_screen = wait_for_screen_matching(
        &mut updates,
        Some(&token),
        Some(enhanced),
        |view, _| !view.screen.windows().is_empty() && !view.screen.selections().is_empty(),
    )
    .await?;
    enhanced.help_opened = true;

    let mut win_token = win_screen.version.clone().ok_or("no_input_version")?;
    send_aid(session, &mut win_token, AidKey::F3).await?;
    let back = wait_for_screen_matching(
        &mut updates,
        Some(&win_token),
        Some(enhanced),
        |v, _| find_command_field(v).is_ok(),
    )
    .await?;
    enhanced.returned_to_menu = true;

    let signoff_cmd = find_command_field(&back)?;
    let mut stoken = back.version.clone().ok_or("no_input_version")?;
    fill(session, &mut stoken, &back, &signoff_cmd, "SIGNOFF").await?;
    enter(session, &mut stoken).await?;
    evidence.signoff_submitted = true;
    match time::timeout(STEP_TIMEOUT, wait_for_signon(&mut updates))
        .await
        .map_err(|_| "enhanced_step_timeout")?
    {
        Ok(_) => {
            evidence.signon_form = true;
            evidence.signoff_confirmed = true;
        }
        Err("peer_terminated") => evidence.signoff_confirmed = true,
        Err(error) => return Err(error),
    }
    Ok(())
}

async fn run(
    options: Admitted,
    evidence: &mut Evidence,
    enhanced: &mut EnhancedEvidence,
    printer_ev: &mut PrinterEvidence,
) -> Result<(), &'static str> {
    if options.scenario == Scenario::PrinterLive {
        return run_printer(options, evidence, printer_ev).await;
    }
    let mut display = DisplayOptions::new(DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    });
    if matches!(options.scenario, Scenario::EnhancedLive | Scenario::DsmLive) {
        display.profile = DisplayProfile::Enhanced;
        enhanced.enhanced_profile = true;
    }
    display.authentication = options.authentication;
    let mut session =
        DisplaySession::connect(&options.transport, display, SessionTiming::default())
            .await
            .map_err(classify)?;
    evidence.connected = true;
    let result = match options.scenario {
        Scenario::EnhancedLive => {
            time::timeout(
                PROBE_TIMEOUT,
                exercise_enhanced(&session, &options.proof_prepared, evidence, enhanced),
            )
            .await
        }
        Scenario::DsmLive => {
            time::timeout(
                PROBE_TIMEOUT,
                exercise_dsm(&session, &options.proof_prepared, evidence, enhanced),
            )
            .await
        }
        _ => {
            time::timeout(
                PROBE_TIMEOUT,
                exercise(
                    &session,
                    options.scenario,
                    options.credentials,
                    &options.proof_prepared,
                    evidence,
                ),
            )
            .await
        }
    };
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
    let mut enhanced = EnhancedEvidence::default();
    let mut printer_ev = PrinterEvidence::default();
    let result = run(options, &mut evidence, &mut enhanced, &mut printer_ev).await;
    let output = match scenario {
        Scenario::EnhancedLive | Scenario::DsmLive => serde_json::json!({
            "version": 1,
            "scenario": scenario,
            "ok": result.is_ok(),
            "error": result.err(),
            "evidence": evidence,
            "enhanced": enhanced
        }),
        Scenario::PrinterLive => serde_json::json!({
            "version": 1,
            "scenario": scenario,
            "ok": result.is_ok(),
            "error": result.err(),
            "evidence": evidence,
            "printer": printer_ev
        }),
        _ => serde_json::json!({
            "version": 1,
            "scenario": scenario,
            "ok": result.is_ok(),
            "error": result.err(),
            "evidence": evidence
        }),
    };
    println!("{output}");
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
