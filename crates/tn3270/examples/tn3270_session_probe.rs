//! Verify the public client. Receipts contain fixed predicates and dimensions.

use std::{
    io::{self, Read},
    num::NonZeroU16,
    process::ExitCode,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use ts5250_tn3270::{
    client::{Connection, ConnectionConfig, Security},
    geometry::Model,
    screen::{CellKind, Display},
    session::{SessionEvent, View},
    terminal::{HostProfile, TerminalOptions},
};
use zeroize::Zeroizing;

mod tn3270_probe_peer;

const INPUT_BYTES: usize = 4096;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InitialInput {
    host: String,
    port: NonZeroU16,
    timeout_ms: u32,
}

#[derive(Serialize)]
struct InitialReceipt {
    ok: bool,
    scenario: &'static str,
    rows: u16,
    columns: u16,
    physical_attributes: usize,
    fixed_labels: bool,
    masked_input: bool,
    visible_input: bool,
    local_close: bool,
}

#[derive(Serialize)]
struct SelfReceipt {
    ok: bool,
    scenario: &'static str,
    basic_tcp: bool,
    extended_tls: bool,
    query_reply: bool,
    edit_and_aid: bool,
    local_close: bool,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let command = match (arguments.next(), arguments.next()) {
        (Some(arg), None) if arg == "--self-check" => Ok(false),
        (Some(arg), None) if arg == "--initial-screen" => Ok(true),
        _ => Err("arguments"),
    };
    let result = match command {
        Ok(true) => initial_screen()
            .await
            .and_then(|receipt| serde_json::to_string(&receipt).map_err(|_| "receipt")),
        Ok(false) => self_check()
            .await
            .and_then(|receipt| serde_json::to_string(&receipt).map_err(|_| "receipt")),
        Err(stage) => Err(stage),
    };
    match result {
        Ok(receipt) => {
            println!("{receipt}");
            ExitCode::SUCCESS
        }
        Err(stage) => {
            println!("{{\"ok\":false,\"stage\":\"{stage}\"}}");
            ExitCode::FAILURE
        }
    }
}

async fn initial_screen() -> Result<InitialReceipt, &'static str> {
    let mut input = Zeroizing::new(Vec::with_capacity(INPUT_BYTES + 1));
    io::stdin()
        .lock()
        .take((INPUT_BYTES + 1) as u64)
        .read_to_end(&mut input)
        .map_err(|_| "input")?;
    if input.len() > INPUT_BYTES
        || input.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{')
    {
        return Err("input");
    }
    let request: InitialInput = serde_json::from_slice(&input).map_err(|_| "input")?;
    if !(100..=60_000).contains(&request.timeout_ms) {
        return Err("input");
    }
    let deadline = Instant::now() + Duration::from_millis(u64::from(request.timeout_ms));
    let config = ConnectionConfig::prepare(&request.host, request.port, Security::Plaintext)
        .map_err(|_| "prepare")?;
    let options = TerminalOptions::new(Model::Two, 37, HostProfile::IbmI).map_err(|_| "prepare")?;
    let mut connection = Connection::connect(&config, options, deadline)
        .await
        .map_err(|_| "connect")?;
    let view = unlocked(&mut connection, deadline).await?;
    let dimensions = view.screen.dimensions;
    let physical_attributes = view.screen.fields.len();
    let visible_input = label_has_input(&view, b"USER", false);
    let masked_input = label_has_input(&view, b"PASSWORD", true)
        && view
            .screen
            .cells
            .iter()
            .filter(|cell| cell.kind == CellKind::Hidden)
            .all(|cell| cell.character.is_none());
    let fixed_labels = visible_input && masked_input;
    if dimensions.rows() != 24
        || dimensions.columns() != 80
        || physical_attributes < 2
        || !fixed_labels
        || !masked_input
        || !visible_input
    {
        return Err("initial_screen");
    }
    connection.close(deadline).await.map_err(|_| "close")?;
    Ok(InitialReceipt {
        ok: true,
        scenario: "initial_screen",
        rows: dimensions.rows(),
        columns: dimensions.columns(),
        physical_attributes,
        fixed_labels,
        masked_input,
        visible_input,
        local_close: true,
    })
}

fn label_has_input(view: &View, label: &[u8], hidden: bool) -> bool {
    let columns = usize::from(view.screen.dimensions.columns());
    let cells = &view.screen.cells;
    for (row, row_cells) in cells.chunks_exact(columns).enumerate() {
        for (column, candidate) in row_cells.windows(label.len()).enumerate() {
            let end = column + label.len();
            if (column > 0 && label_character(row_cells[column - 1].character))
                || row_cells
                    .get(end)
                    .is_some_and(|cell| label_character(cell.character))
                || !candidate.iter().zip(label).all(|(cell, &ascii)| {
                    cell.character
                        .is_some_and(|character| character.eq_ignore_ascii_case(&char::from(ascii)))
                })
            {
                continue;
            }
            let line = row * columns;
            let position = line + end;
            let next = view.screen.fields.iter().find(|field| {
                usize::from(field.position) >= position && !field.attributes.is_protected()
            });
            let Some(field) = next.filter(|field| usize::from(field.position) + 1 < line + columns)
            else {
                continue;
            };
            let separator = &cells[position..usize::from(field.position)];
            // IBM i can qualify the label before a colon. Cells after the
            // delimiter must remain blank up to the corresponding input.
            let gutter = separator
                .iter()
                .position(|cell| cell.character == Some(':'))
                .map_or(separator, |colon| &separator[colon + 1..]);
            let aligned = gutter
                .iter()
                .all(|cell| matches!(cell.character, None | Some(' ' | '.')));
            if aligned
                && field.length > 0
                && (field.attributes.display() == Display::Hidden) == hidden
            {
                return true;
            }
        }
    }
    false
}

fn label_character(character: Option<char>) -> bool {
    character.is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
}

async fn unlocked(connection: &mut Connection, deadline: Instant) -> Result<View, &'static str> {
    loop {
        let events = connection.poll(deadline).await.map_err(|_| "receive")?;
        if let Some(view) = events.into_iter().find_map(|event| match event {
            SessionEvent::Screen(view) if !view.keyboard_locked => Some(view),
            _ => None,
        }) {
            return Ok(view);
        }
    }
}

async fn self_check() -> Result<SelfReceipt, &'static str> {
    for enhanced in [false, true] {
        verify_local(enhanced).await?;
    }
    Ok(SelfReceipt {
        ok: true,
        scenario: "self_check",
        basic_tcp: true,
        extended_tls: true,
        query_reply: true,
        edit_and_aid: true,
        local_close: true,
    })
}

async fn verify_local(enhanced: bool) -> Result<(), &'static str> {
    use tokio::net::TcpListener;
    use ts5250_tn3270::{client::TlsTrust, datastream::Aid, telnet::Mode};

    let deadline = Instant::now() + Duration::from_secs(5);
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| "peer")?;
    let port = listener
        .local_addr()
        .map(|address| address.port())
        .ok()
        .and_then(NonZeroU16::new)
        .ok_or("peer")?;
    let peer = tokio::spawn(tn3270_probe_peer::run(listener, enhanced));
    let security = if enhanced {
        Security::Tls(TlsTrust::from_der(&[tn3270_probe_peer::CA]).map_err(|_| "prepare")?)
    } else {
        Security::Plaintext
    };
    let config = ConnectionConfig::prepare("127.0.0.1", port, security).map_err(|_| "prepare")?;
    let options =
        TerminalOptions::new(Model::Two, 37, HostProfile::Generic).map_err(|_| "prepare")?;
    let mut connection = Connection::connect(&config, options, deadline)
        .await
        .map_err(|_| "connect")?;
    let screen = unlocked(&mut connection, deadline).await?;
    let expected_mode = if enhanced {
        Mode::Extended3270
    } else {
        Mode::Basic3270
    };
    if screen.mode != expected_mode || screen.screen.cells[1].character != Some('A') {
        return Err("screen");
    }
    if connection.type_text("OK") != Ok(2) {
        return Err("edit");
    }
    connection
        .send_aid(Aid::Enter, deadline)
        .await
        .map_err(|_| "aid")?;
    unlocked(&mut connection, deadline).await?;
    connection.close(deadline).await.map_err(|_| "close")?;
    if !tokio::time::timeout_at(deadline, peer)
        .await
        .map_err(|_| "peer")?
        .map_err(|_| "peer")?
    {
        return Err("peer");
    }
    Ok(())
}
