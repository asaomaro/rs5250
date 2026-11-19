//! Exercise the public printer owner against one loopback peer, with no host environment or printer.
use std::{
    num::{NonZeroU16, NonZeroUsize},
    process::ExitCode,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time,
};
use ts5250_tn5250::{
    WireLimits,
    printer::{
        client::{
            PrinterDecision, PrinterDecisionOutcome, PrinterEnd, PrinterJobReply,
            PrinterOutputPolicy, PrinterReplyDelivery, PrinterSession, PrinterState,
        },
        connection::PrinterOptions,
        core::{PrinterJobEnd, PrinterReply},
        job::PrinterContent,
    },
    protocol::gds::{RecordOptions, build_record},
    session::{
        client::SessionTiming,
        transport::{ConnectTimeouts, TransportConfig, TransportSecurity},
    },
    telnet::{engine::TelnetEngine, options::TelnetOptions},
};

const CHECK_LIMIT: Duration = Duration::from_secs(10);

/// Verify that the synthetic record crosses the same public boundary used by printer consumers.
async fn check() -> Option<()> {
    let host = TcpListener::bind("127.0.0.1:0").await.ok()?;
    let port = NonZeroU16::new(host.local_addr().ok()?.port())?;
    let network = TransportConfig::prepare(
        "127.0.0.1",
        port,
        TransportSecurity::Plaintext,
        ConnectTimeouts::default(),
    )
    .ok()?;
    let policy = PrinterOutputPolicy::Confirm {
        timeout: CHECK_LIMIT,
        max_held_events: NonZeroUsize::new(16)?,
        max_held_bytes: NonZeroUsize::new(4096)?,
    };
    let mut owner = PrinterSession::connect(
        &network,
        PrinterOptions::new(37),
        SessionTiming::default(),
        policy,
    )
    .await
    .ok()?;
    let (mut peer, _) = host.accept().await.ok()?;
    let frame = TelnetEngine::new(
        TelnetOptions::new("IBM-3812-1".encode_utf16().collect()),
        WireLimits::default(),
    )
    .ok()?;
    let mut confirmation = build_record(0, &[0x40; 62], RecordOptions::default()).ok()?;
    confirmation[4] = 0x80;
    let body = build_record(1, &[0xc1], RecordOptions::default()).ok()?;
    let mut end = build_record(1, &[], RecordOptions::default()).ok()?;
    end[7] = 8;
    let mut request = vec![255, 253, 0, 255, 251, 0];
    for record in [&confirmation, &body, &end] {
        request.extend_from_slice(&frame.send_record(record).ok()?);
    }
    peer.write_all(&request).await.ok()?;
    let job = owner.next_job().await?;
    let PrinterJobReply::Awaiting(token) = job.reply else {
        return None;
    };
    let PrinterContent::Scs {
        bytes,
        pages,
        truncated_tail,
    } = job.decoded.content
    else {
        return None;
    };
    if job.decoded.end != PrinterJobEnd::EndOfJob
        || truncated_tail
        || bytes != [0xc1]
        || pages.first()?.lines.first()? != "A"
    {
        return None;
    }
    let reply = owner
        .submit_decision(token, PrinterDecision::Written)
        .ok()?
        .wait()
        .await;
    if reply
        != (PrinterDecisionOutcome::Accepted {
            decision: PrinterDecision::Written,
            delivery: PrinterReplyDelivery::Flushed,
        })
    {
        return None;
    }
    let ack = frame.send_record(PrinterReply::NoError.record()).ok()?;
    let mut expected = vec![255, 251, 0, 255, 253, 0];
    expected.extend_from_slice(&ack.repeat(2));
    let mut actual = vec![0; expected.len()];
    peer.read_exact(&mut actual).await.ok()?;
    owner.close().await;
    (actual == expected
        && matches!(owner.state(), PrinterState::Closed(PrinterEnd::Requested))
        && peer.read(&mut [0; 1]).await.ok()? == 0)
        .then_some(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let flags: Vec<_> = std::env::args_os().skip(1).take(2).collect();
    if flags != ["--self-check"] {
        eprintln!("printer_session_probe: expected --self-check");
        return ExitCode::from(2);
    }
    if matches!(time::timeout(CHECK_LIMIT, check()).await, Ok(Some(()))) {
        println!(
            "{{\"version\":1,\"ok\":true,\"loopback\":true,\"report\":true,\"reply_flushed\":true,\"closed\":true}}"
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("printer_session_probe: loopback check failed");
        ExitCode::FAILURE
    }
}
