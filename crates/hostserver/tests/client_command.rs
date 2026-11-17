#![cfg(feature = "client")]
//! Synthetic loopback authentication establishes the public Connection before CommandClient reuses its socket.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    num::NonZeroU16,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use ts5250_hostserver::{
    auth::{Credentials, Password, UserId},
    client::{
        Client, ClientConfig, ClientErrorKind as K, CommandClient, CommandOptions, Connection,
        Delivery, Host, OperationError, Phase, PortSelection, ReplyDisposition,
    },
    handshake::Service,
    limits::WireLimits,
    program::{
        Parameter, PassMode,
        error::ErrorKind as P,
        limits::{ProgramLimits, Resource},
        names::{
            Library, ObjectName, ProcedureName, ProgramName, QualifiedObject, ServiceProgramName,
        },
        service::{ServiceOptions, ServiceReturn},
        wire::{Interpretation, MessageOption},
    },
    secret::SecretBytes,
};
// This observer inspects initialized test-owned bytes immediately before their real deallocation, never after free.
thread_local! {static ERASE:Cell<(usize,usize,bool)>=const{Cell::new((0,0,false))};}
struct ErasureObserver;
// SAFETY: all allocations delegate unchanged to System; only the recorded live allocation's initialized prefix is read before deallocating it.
unsafe impl GlobalAlloc for ErasureObserver {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let _ = ERASE.try_with(|watch| {
            let (target, length, _) = watch.get();
            if target == p as usize && length > 0 && length <= l.size() {
                let bytes = unsafe { std::slice::from_raw_parts(p, length) };
                watch.set((0, 0, bytes.iter().all(|&b| b == 0)));
            }
        });
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOCATOR: ErasureObserver = ErasureObserver;
/// Numeric peer frames are independent of program request emitters.
fn frame(server: u16, id: u16, corr: u32, template: &[u8], params: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut raw = vec![0; 20];
    raw[6..8].copy_from_slice(&server.to_be_bytes());
    raw[12..16].copy_from_slice(&corr.to_be_bytes());
    raw[16..18].copy_from_slice(&(template.len() as u16).to_be_bytes());
    raw[18..20].copy_from_slice(&id.to_be_bytes());
    raw.extend_from_slice(template);
    for (cp, data) in params {
        raw.extend_from_slice(&((data.len() + 6) as u32).to_be_bytes());
        raw.extend_from_slice(&cp.to_be_bytes());
        raw.extend_from_slice(data);
    }
    let n = raw.len() as u32;
    raw[..4].copy_from_slice(&n.to_be_bytes());
    raw
}
/// Bound every peer wait so a regression cannot hang the test runner.
async fn request(peer: &mut TcpStream, id: u16, corr: u32) -> Vec<u8> {
    tokio::time::timeout(Duration::from_secs(3), async {
        let mut header = [0; 20];
        peer.read_exact(&mut header).await.unwrap();
        assert_eq!(u16::from_be_bytes(header[18..20].try_into().unwrap()), id);
        assert_eq!(u32::from_be_bytes(header[12..16].try_into().unwrap()), corr);
        let n = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        assert!((20..=1 << 20).contains(&n));
        let mut raw = header.to_vec();
        raw.resize(n, 0);
        peer.read_exact(&mut raw[20..]).await.unwrap();
        raw
    })
    .await
    .unwrap()
}
/// EOF/reset proves local ownership ended; no remote job acknowledgement is claimed.
async fn closed(peer: &mut TcpStream) {
    let mut b = [0; 1];
    let result = tokio::time::timeout(Duration::from_secs(3), peer.read(&mut b))
        .await
        .unwrap();
    assert!(matches!(result, Ok(0)) || result.is_err());
}
/// Exercise real public bootstrap once, then hand its very same selected Command stream to the test.
async fn authenticated(limits: WireLimits) -> (Connection, TcpStream) {
    let signon = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let commands = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let signon_port = signon.local_addr().unwrap().port();
    let command_port = commands.local_addr().unwrap().port();
    let auth = tokio::spawn(async move {
        let (mut peer, _) = signon.accept().await.unwrap();
        request(&mut peer, 0x7003, 0).await;
        peer.write_all(&frame(
            0xE009,
            0xF003,
            0,
            &[0; 4],
            &[
                (0x1101, 0x70501u32.to_be_bytes().to_vec()),
                (0x1102, 18u16.to_be_bytes().to_vec()),
                (0x1103, vec![8, 7, 6, 5, 4, 3, 2, 1]),
                (0x1119, vec![2]),
            ],
        ))
        .await
        .unwrap();
        request(&mut peer, 0x7006, 0).await;
        closed(&mut peer).await;
    });
    let service = tokio::spawn(async move {
        let (mut peer, _) = commands.accept().await.unwrap();
        request(&mut peer, 0x7001, 0).await;
        let mut seed = vec![0; 4];
        seed.extend_from_slice(&[8, 7, 6, 5, 4, 3, 2, 1]);
        peer.write_all(&frame(0xE008, 0xF001, 0, &seed, &[]))
            .await
            .unwrap();
        request(&mut peer, 0x7002, 0).await;
        peer.write_all(&frame(0xE008, 0xF002, 0, &[0; 4], &[]))
            .await
            .unwrap();
        peer
    });
    let config = ClientConfig::plaintext(Host::new("127.0.0.1").unwrap())
        .with_signon_port(PortSelection::Explicit(
            NonZeroU16::new(signon_port).unwrap(),
        ))
        .with_service_port(
            Service::Command,
            PortSelection::Explicit(NonZeroU16::new(command_port).unwrap()),
        )
        .with_wire_limits(limits)
        .unwrap();
    let credentials = Credentials::new(
        UserId::new("USER").unwrap(),
        Password::new("PWD".into()).unwrap(),
    );
    let connection = Client::prepare(config)
        .unwrap()
        .connect(Service::Command, credentials, None)
        .await
        .unwrap();
    let peer = service.await.unwrap();
    auth.await.unwrap();
    (connection, peer)
}
/// Attribute metadata is a separate command-server exchange, not the bootstrap's signon attributes.
fn attributes(rc: u16, ccsid: u32, ds: u16) -> Vec<u8> {
    let mut template = vec![0; 16];
    template[..2].copy_from_slice(&rc.to_be_bytes());
    template[2..6].copy_from_slice(&ccsid.to_be_bytes());
    template[14..16].copy_from_slice(&ds.to_be_bytes());
    frame(0xE008, 0x8001, 1, &template, &[])
}
/// Open through the public consumer while the loopback peer checks normal correlation one.
async fn opened(
    ds: u16,
    ccsid: u32,
    rc: u16,
    limits: WireLimits,
    options: CommandOptions,
) -> (CommandClient, TcpStream) {
    let (connection, mut peer) = authenticated(limits).await;
    let task = tokio::spawn(async move {
        let req = request(&mut peer, 0x1001, 1).await;
        assert_eq!(req.len(), 34);
        assert!(req[20..24] == 13488u32.to_be_bytes());
        peer.write_all(&attributes(rc, ccsid, ds)).await.unwrap();
        peer
    });
    let client = CommandClient::open(connection, options).await.unwrap();
    (client, task.await.unwrap())
}
/// Terminal counts differ by family; this helper emits only the independently specified numeric envelope.
fn terminal(id: u16, rc: u16, count: u16, records: &[u8], corr: u32) -> Vec<u8> {
    let mut template = rc.to_be_bytes().to_vec();
    template.extend_from_slice(&count.to_be_bytes());
    let mut raw = frame(0xE008, id, corr, &template, &[]);
    raw.extend_from_slice(records);
    let n = raw.len() as u32;
    raw[..4].copy_from_slice(&n.to_be_bytes());
    raw
}
/// Plain output records test producer mapping without sharing the production decoder.
fn output(declared: u32, body: &[u8]) -> Vec<u8> {
    let mut r = ((12 + body.len()) as u32).to_be_bytes().to_vec();
    r.extend_from_slice(&0x1103u16.to_be_bytes());
    r.extend_from_slice(&declared.to_be_bytes());
    r.extend_from_slice(&12u16.to_be_bytes());
    r.extend_from_slice(body);
    r
}
/// A validated object belongs to the caller until a successful request preparation consumes it.
fn program_name() -> ProgramName {
    ProgramName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("PGM").unwrap(),
    ))
}

#[tokio::test]
async fn one_authenticated_socket_attributes_command_program_and_raw_zero_close() {
    let (mut client, mut peer) = opened(
        11,
        37,
        260,
        WireLimits::default(),
        CommandOptions::default(),
    )
    .await;
    assert_eq!(client.metadata().unwrap().authenticated_version(), 0x70501);
    assert_eq!(client.metadata().unwrap().attributes().return_code(), 260);
    let task = tokio::spawn(async move {
        let req = request(&mut peer, 0x1002, 2).await;
        assert_eq!(req[20], 5);
        peer.write_all(&terminal(0x8002, 0, 0, &[], 2))
            .await
            .unwrap();
        let req = request(&mut peer, 0x1003, 3).await;
        assert!(req[41..43] == [0, 3]);
        let mut records = output(3, &[1, 2, 3]);
        records.extend_from_slice(&output(4, &[4]));
        peer.write_all(&terminal(0x8003, 0, 2, &records, 3))
            .await
            .unwrap();
        request(&mut peer, 0x1004, 0).await;
        closed(&mut peer).await;
    });
    let result = client
        .run_command("SYNTHETIC_CANARY".into(), MessageOption::All)
        .await
        .unwrap();
    assert_eq!(result.disposition(), ReplyDisposition::Ready);
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    assert_eq!(format!("{result:?}"), "OperationReply { redacted }");
    let p = vec![
        Parameter::input(SecretBytes::new(vec![9])),
        Parameter::output(3).unwrap(),
        Parameter::input_output(SecretBytes::new(vec![8]), 4).unwrap(),
    ];
    let result = client
        .call_program(program_name(), p, MessageOption::None)
        .await
        .unwrap();
    assert_eq!(result.reply().output_count(), 2);
    assert_eq!(result.reply().output(0).unwrap().argument_index(), 1);
    assert_eq!(result.reply().output(1).unwrap().argument_index(), 2);
    let mut value = [0; 4];
    result
        .reply()
        .output(1)
        .unwrap()
        .copy_into(&mut value)
        .unwrap();
    assert!(value == [4, 0, 0, 0]);
    assert!(!client.is_closed());
    client.close().await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn every_reusable_rc_is_a_raw_host_result_and_the_same_conversation_continues() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let codes = [0, 256, 260, 261, 262, 263, 264, 771, 1024, 1025, 1280, 1281];
    let task = tokio::spawn(async move {
        for (i, rc) in codes.into_iter().enumerate() {
            let c = i as u32 + 2;
            request(&mut peer, 0x1002, c).await;
            peer.write_all(&terminal(0x8002, rc, 0, &[], c))
                .await
                .unwrap();
        }
        request(&mut peer, 0x1004, 0).await;
        closed(&mut peer).await;
    });
    for rc in codes {
        let reply = client
            .run_command(String::new(), MessageOption::None)
            .await
            .unwrap();
        assert_eq!(reply.reply().return_code(), rc);
        assert_eq!(reply.disposition(), ReplyDisposition::Ready);
        assert!(!client.is_closed());
    }
    client.close().await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn fatal_unknown_and_supported_header_with_unknown_tail_return_raw_and_close() {
    for (rc, tail) in [
        (257, vec![]),
        (512, vec![]),
        (773, vec![]),
        (60000, vec![]),
        (0, vec![1, 2, 3]),
    ] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let raw = terminal(0x8002, rc, 0, &tail, 2);
        let expected = raw.clone();
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1002, 2).await;
            peer.write_all(&raw).await.unwrap();
            closed(&mut peer).await;
        });
        let result = client
            .run_command(String::new(), MessageOption::None)
            .await
            .unwrap();
        assert_eq!(result.disposition(), ReplyDisposition::Closed);
        assert!(result.reply().expose_raw() == expected);
        assert!(client.is_closed());
        assert!(client.metadata().is_none());
        if !tail.is_empty() {
            assert_eq!(result.reply().interpretation(), Interpretation::Unsupported);
        }
        let e = client
            .run_command(String::new(), MessageOption::None)
            .await
            .unwrap_err();
        assert!(matches!(e,OperationError::Conversation(e)if e.kind()==K::Closed));
        task.await.unwrap();
    }
}

#[tokio::test]
async fn input_errors_and_effective_transport_cap_leave_stream_and_counter_unchanged() {
    let (mut client, mut peer) = opened(
        9,
        37,
        0,
        WireLimits::new(96, 4096, 64).unwrap(),
        CommandOptions::default(),
    )
    .await;
    assert_eq!(client.limits().unwrap().get(Resource::FrameBytes), 96);
    let error = client
        .run_command("😀".into(), MessageOption::All)
        .await
        .unwrap_err();
    assert!(matches!(error,OperationError::Input(e)if e.kind()==P::InvalidText));
    let error = client
        .run_command("A".repeat(100), MessageOption::All)
        .await
        .unwrap_err();
    assert!(matches!(error,OperationError::Input(e)if e.kind()==P::Limit));
    assert!(!client.is_closed());
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1002, 2).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 2))
            .await
            .unwrap();
        request(&mut peer, 0x1004, 0).await;
        closed(&mut peer).await;
    });
    client
        .run_command("A".into(), MessageOption::None)
        .await
        .unwrap();
    client.close().await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn opaque_unknown_job_ccsid_can_be_inspected_but_business_preflight_is_unsupported() {
    let (mut client, mut peer) = opened(
        11,
        65535,
        0,
        WireLimits::default(),
        CommandOptions::default(),
    )
    .await;
    assert_eq!(
        client.metadata().unwrap().attributes().job_ccsid(),
        Some(65535)
    );
    assert!(
        !client
            .metadata()
            .unwrap()
            .attributes()
            .conversion_supported()
    );
    let error = client
        .run_command("CANARY".into(), MessageOption::None)
        .await
        .unwrap_err();
    assert!(matches!(error,OperationError::Input(e)if e.kind()==P::UnsupportedCcsid));
    assert!(!client.is_closed());
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1004, 0).await;
        closed(&mut peer).await;
    });
    client.close().await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn open_consumes_failure_and_preserves_decoded_fatal_attributes() {
    for malformed in 0..4 {
        let (connection, mut peer) = authenticated(WireLimits::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1001, 1).await;
            let mut raw = attributes(259, 273, 11);
            if malformed == 1 {
                raw[12..16].copy_from_slice(&2u32.to_be_bytes());
            } else if malformed == 2 {
                raw[16..18].copy_from_slice(&15u16.to_be_bytes());
            }
            peer.write_all(&raw).await.unwrap();
            closed(&mut peer).await;
        });
        let options = if malformed == 3 {
            CommandOptions::default().with_limits(
                ProgramLimits::default()
                    .with_limit(Resource::TotalBytes, 35)
                    .unwrap(),
            )
        } else {
            CommandOptions::default()
        };
        let error = CommandClient::open(connection, options).await.unwrap_err();
        if malformed != 0 {
            let kind = match malformed {
                1 => K::CorrelationMismatch,
                2 => K::InvalidFrame,
                _ => K::Limit,
            };
            assert_eq!(error.error().kind(), kind);
            assert_eq!(error.error().delivery(), Delivery::PossiblySent);
            assert!(error.attributes().is_none());
        } else {
            assert_eq!(error.error().host_return_code(), Some(259));
            assert_eq!(error.attributes().unwrap().return_code(), 259);
            assert_eq!(error.error().delivery(), Delivery::ReplyReceived);
        }
        assert!(!format!("{error:?}").contains("273"));
        task.await.unwrap();
    }
}

#[tokio::test]
async fn malformed_terminal_is_conversation_failure_and_polled_cancellation_drops_outer_guard() {
    for failure in 0..3 {
        let options = if failure == 2 {
            CommandOptions::default().with_limits(
                ProgramLimits::default()
                    .with_limit(Resource::TotalBytes, 96)
                    .unwrap(),
            )
        } else {
            CommandOptions::default()
        };
        let (mut client, mut peer) = opened(11, 37, 0, WireLimits::default(), options).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1002, 2).await;
            if failure == 0 {
                peer.write_all(&terminal(0x8002, 0, 1, &[], 2))
                    .await
                    .unwrap();
            } else if failure == 2 {
                peer.write_all(&terminal(0x8002, 0, 0, &[0; 76], 2))
                    .await
                    .unwrap();
            }
            closed(&mut peer).await;
        });
        if failure == 1 {
            let result = tokio::time::timeout(
                Duration::from_millis(30),
                Box::pin(client.run_command(String::new(), MessageOption::None)),
            )
            .await;
            assert!(result.is_err());
        } else {
            let error = client
                .run_command(String::new(), MessageOption::None)
                .await
                .unwrap_err();
            let expected = if failure == 2 {
                K::Limit
            } else {
                K::InvalidFrame
            };
            assert!(
                matches!(error, OperationError::Conversation(e) if e.kind() == expected && e.delivery() == Delivery::PossiblySent && e.phase() == Phase::Command)
            );
        }
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn unpolled_command_future_erases_text_without_leasing_or_consuming_a_counter() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let text = String::from_utf8(vec![b'X'; 23]).unwrap();
    ERASE.with(|watch| watch.set((text.as_ptr() as usize, text.len(), false)));
    let future = client.run_command(text, MessageOption::None);
    drop(future);
    let erased = ERASE.with(|watch| {
        let result = watch.get().2;
        watch.set((0, 0, false));
        result
    });
    assert!(erased);
    assert!(!client.is_closed());
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1002, 2).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 2))
            .await
            .unwrap();
        request(&mut peer, 0x1004, 0).await;
        closed(&mut peer).await;
    });
    client
        .run_command("A".into(), MessageOption::None)
        .await
        .unwrap();
    client.close().await.unwrap();
    task.await.unwrap();
}

/// Typed service names and procedure encoding are owned before the asynchronous consumer starts.
fn service_name() -> ServiceProgramName {
    ServiceProgramName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("LIB").unwrap()),
        ObjectName::new("SRV").unwrap(),
    ))
}
/// This synthetic CCSID choice is explicit and never taken from an environment variable.
fn procedure() -> ProcedureName {
    ProcedureName::new(
        "proc",
        37,
        &mut ts5250_hostserver::program::limits::Budget::new(ProgramLimits::default()),
    )
    .unwrap()
}
/// Inspect request ABI dimensions through independent numeric offsets; no production request parser is reused.
fn service_records(raw: &[u8]) -> Vec<(usize, u16, Vec<u8>)> {
    let mut records = Vec::new();
    let mut at = 43;
    while at < raw.len() {
        let ll = u32::from_be_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        let max = u32::from_be_bytes(raw[at + 6..at + 10].try_into().unwrap()) as usize;
        let usage = u16::from_be_bytes(raw[at + 10..at + 12].try_into().unwrap());
        records.push((max, usage, raw[at + 12..at + ll].to_vec()));
        at += ll;
    }
    assert_eq!(at, raw.len());
    records
}

#[tokio::test]
async fn service_values_api_refusal_short_unused_return_and_typed_failure_share_the_same_guard() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let bad_records = [output(8, &[0; 8]), output(4, &[1, 2, 3, 4])].concat();
    let bad_raw = terminal(0x8003, 0, 2, &bad_records, 4);
    let expected_bad = bad_raw.clone();
    let task = tokio::spawn(async move {
        let req = request(&mut peer, 0x1003, 2).await;
        assert!(req[41..43] == [0, 9]);
        let r = service_records(&req);
        assert_eq!(r.len(), 9);
        assert_eq!((r[5].0, r[5].1), (15, 22));
        assert!(r[5].2.is_empty());
        assert_eq!((r[6].0, r[6].1), (8, 22));
        assert!(r[6].2.is_empty());
        assert!(r[3].2 == [0, 0, 0, 1, 0, 0, 0, 2]);
        let mut returned = (-7i32).to_be_bytes().to_vec();
        returned.extend_from_slice(&11i32.to_be_bytes());
        let records = [
            output(15, &[0; 15]),
            output(8, &returned),
            output(3, &[8, 9, 10]),
        ]
        .concat();
        peer.write_all(&terminal(0x8003, 0, 3, &records, 2))
            .await
            .unwrap();
        request(&mut peer, 0x1003, 3).await;
        let records = [output(8, &[0, 0, 0, 0, 0, 0, 0, 8]), output(0, &[])].concat();
        peer.write_all(&terminal(0x8003, 0, 2, &records, 3))
            .await
            .unwrap();
        request(&mut peer, 0x1003, 4).await;
        peer.write_all(&bad_raw).await.unwrap();
        request(&mut peer, 0x1002, 5).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 5))
            .await
            .unwrap();
        request(&mut peer, 0x1004, 0).await;
        closed(&mut peer).await;
    });
    let parameters = vec![
        Parameter::input(SecretBytes::new(vec![0, 0, 0, 3])),
        Parameter::output(3).unwrap(),
    ];
    let result = client
        .call_service(
            service_name(),
            procedure(),
            parameters,
            &[PassMode::Value32, PassMode::Reference],
            ServiceOptions {
                returns: ServiceReturn::IntegerWithErrno,
                align: true,
                messages: MessageOption::All,
            },
        )
        .await
        .unwrap();
    assert_eq!(result.disposition(), ReplyDisposition::Ready);
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    let values = result.reply().value_result().unwrap().unwrap();
    assert_eq!(values.returned().unwrap().integer(), Some(-7));
    assert_eq!(values.returned().unwrap().errno(), Some(11));
    assert!(!values.api_rejected());
    let user = result.reply().user_output(0).unwrap();
    assert_eq!(user.argument_index(), 8);
    assert_eq!(user.requested_capacity(), 3);
    let mut bytes = [0; 3];
    user.copy_into(&mut bytes).unwrap();
    assert!(bytes == [8, 9, 10]);
    assert_eq!(
        format!("{result:?} {result}"),
        "ServiceOperationReply { redacted } ServiceOperationReply { redacted }"
    );
    let options = ServiceOptions {
        returns: ServiceReturn::IntegerWithErrno,
        ..ServiceOptions::default()
    };
    let result = client
        .call_service(service_name(), procedure(), vec![], &[], options)
        .await
        .unwrap();
    let values = result.reply().value_result().unwrap().unwrap();
    assert!(values.api_rejected());
    assert_eq!(values.api_bytes_available(), 8);
    assert!(values.returned().is_none());
    assert_eq!(result.disposition(), ReplyDisposition::Ready);
    let result = client
        .call_service(service_name(), procedure(), vec![], &[], options)
        .await
        .unwrap();
    assert_eq!(
        result.reply().value_result().unwrap_err().kind(),
        P::InvalidWidth
    );
    assert!(result.reply().reply().expose_raw() == expected_bad);
    assert_eq!(result.disposition(), ReplyDisposition::Ready);
    assert!(!client.is_closed());
    let (kept, disposition) = result.into_parts();
    assert_eq!(disposition, ReplyDisposition::Ready);
    assert_eq!(kept.reply().return_code(), 0);
    client
        .run_command(String::new(), MessageOption::None)
        .await
        .unwrap();
    client.close().await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn service_value32_and_old_ds_null_preflight_preserve_socket_and_normal_counter() {
    for ds in [5, 11] {
        let (mut client, mut peer) =
            opened(ds, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let (parameter, mode, kind) = if ds == 5 {
            (
                Parameter::Null,
                PassMode::Reference,
                P::UnsupportedCapability,
            )
        } else {
            (
                Parameter::input(SecretBytes::new(vec![1, 2, 3])),
                PassMode::Value32,
                P::InvalidPassMode,
            )
        };
        let error = client
            .call_service(
                service_name(),
                procedure(),
                vec![parameter],
                &[mode],
                ServiceOptions::default(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error,OperationError::Input(e)if e.kind()==kind));
        assert!(!client.is_closed());
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            let records = [output(8, &[0; 8]), output(4, &[0; 4])].concat();
            peer.write_all(&terminal(0x8003, 0, 2, &records, 2))
                .await
                .unwrap();
            request(&mut peer, 0x1004, 0).await;
            closed(&mut peer).await;
        });
        let result = client
            .call_service(
                service_name(),
                procedure(),
                vec![],
                &[],
                ServiceOptions::default(),
            )
            .await
            .unwrap();
        assert_eq!(result.disposition(), ReplyDisposition::Ready);
        assert!(
            result
                .reply()
                .value_result()
                .unwrap()
                .unwrap()
                .returned()
                .is_some()
        );
        client.close().await.unwrap();
        task.await.unwrap();
    }
}

#[tokio::test]
async fn service_host_refusal_and_fatal_return_raw_without_inventing_an_api_result() {
    for rc in [1024, 257] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let raw = terminal(0x9003, rc, 0, &[], 2);
        let expected = raw.clone();
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            peer.write_all(&raw).await.unwrap();
            if rc == 1024 {
                request(&mut peer, 0x1002, 3).await;
                peer.write_all(&terminal(0x8002, 0, 0, &[], 3))
                    .await
                    .unwrap();
                request(&mut peer, 0x1004, 0).await;
            }
            closed(&mut peer).await;
        });
        let result = client
            .call_service(
                service_name(),
                procedure(),
                vec![],
                &[],
                ServiceOptions::default(),
            )
            .await
            .unwrap();
        assert!(result.reply().reply().expose_raw() == expected);
        assert!(result.reply().value_result().unwrap().is_none());
        assert_eq!(result.delivery(), Delivery::ReplyReceived);
        if rc == 1024 {
            assert_eq!(result.disposition(), ReplyDisposition::Ready);
            assert!(!client.is_closed());
            client
                .run_command(String::new(), MessageOption::None)
                .await
                .unwrap();
            client.close().await.unwrap();
        } else {
            assert_eq!(result.disposition(), ReplyDisposition::Closed);
            assert!(client.is_closed());
        }
        task.await.unwrap();
    }
}

#[tokio::test]
async fn attribute_self_deadline_after_partial_header_or_body_returns_timeout_not_outer_cancel() {
    for cut in [10, 22] {
        let (connection, mut peer) = authenticated(WireLimits::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1001, 1).await;
            let raw = attributes(0, 37, 11);
            peer.write_all(&raw[..cut]).await.unwrap();
            closed(&mut peer).await;
        });
        let options = CommandOptions::default()
            .with_timeout(Duration::from_millis(100))
            .unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(3),
            CommandClient::open(connection, options),
        )
        .await
        .expect("the client's own deadline must finish first");
        let error = result.unwrap_err();
        assert_eq!(error.error().kind(), K::Timeout);
        assert_eq!(error.error().phase(), Phase::CommandAttributes);
        assert_eq!(error.error().delivery(), Delivery::PossiblySent);
        assert!(error.attributes().is_none());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn public_program_and_service_partial_reply_eof_close_without_retry_or_parsed_reply_claim() {
    for service in [false, true] {
        for cut in [10, 22] {
            let (mut client, mut peer) =
                opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
            let task = tokio::spawn(async move {
                request(&mut peer, 0x1003, 2).await;
                let records = if service {
                    [output(8, &[0; 8]), output(4, &[0; 4])].concat()
                } else {
                    output(2, &[1, 2])
                };
                let raw = terminal(0x8003, 0, if service { 2 } else { 1 }, &records, 2);
                peer.write_all(&raw[..cut]).await.unwrap();
                peer.shutdown().await.unwrap();
                closed(&mut peer).await;
            });
            let error = if service {
                client
                    .call_service(
                        service_name(),
                        procedure(),
                        vec![],
                        &[],
                        ServiceOptions::default(),
                    )
                    .await
                    .err()
                    .unwrap()
            } else {
                client
                    .call_program(
                        program_name(),
                        vec![Parameter::output(2).unwrap()],
                        MessageOption::None,
                    )
                    .await
                    .err()
                    .unwrap()
            };
            assert!(
                matches!(error,OperationError::Conversation(e)if e.kind()==K::UnexpectedEof&&e.phase()==Phase::Program&&e.delivery()==Delivery::PossiblySent)
            );
            assert!(client.is_closed());
            assert!(client.metadata().is_none());
            task.await.unwrap();
        }
    }
}

#[tokio::test]
async fn queued_extra_old_reply_is_detected_after_the_next_explicit_request_may_have_been_sent() {
    for queued in [true, false] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1002, 2).await;
            let mut frames = terminal(0x8002, 0, 0, &[], 2);
            if queued {
                frames.extend_from_slice(&terminal(0x8002, 0, 0, &[], 2));
            }
            peer.write_all(&frames).await.unwrap();
            if queued {
                // Closing with the old frame's unread tail can reset TCP and discard an in-flight next request.
                // Bound any observed prefix without claiming that write success established peer receipt.
                let mut received = Vec::new();
                let mut bytes = [0u8; 64];
                tokio::time::timeout(Duration::from_secs(3), async {
                    loop {
                        match peer.read(&mut bytes).await {
                            Ok(0) => break,
                            Ok(n) => {
                                received.extend_from_slice(&bytes[..n]);
                                assert!(received.len() <= 55);
                            }
                            Err(error)
                                if matches!(
                                    error.kind(),
                                    std::io::ErrorKind::ConnectionReset
                                        | std::io::ErrorKind::ConnectionAborted
                                        | std::io::ErrorKind::NotConnected
                                ) =>
                            {
                                break;
                            }
                            Err(_) => panic!("unexpected peer read failure"),
                        }
                    }
                })
                .await
                .unwrap();
                if received.len() >= 20 {
                    assert_eq!(u32::from_be_bytes(received[..4].try_into().unwrap()), 55);
                    assert_eq!(u32::from_be_bytes(received[12..16].try_into().unwrap()), 3);
                    assert_eq!(
                        u16::from_be_bytes(received[18..20].try_into().unwrap()),
                        0x1003
                    );
                }
            } else {
                // This independent route confirms the next request before releasing the stale correlation.
                request(&mut peer, 0x1003, 3).await;
                peer.write_all(&terminal(0x8002, 0, 0, &[], 2))
                    .await
                    .unwrap();
                closed(&mut peer).await;
            }
        });
        let first = client
            .run_command(String::new(), MessageOption::None)
            .await
            .unwrap();
        assert_eq!(first.disposition(), ReplyDisposition::Ready);
        assert!(!client.is_closed());
        let error = client
            .call_program(
                program_name(),
                vec![Parameter::output(2).unwrap()],
                MessageOption::None,
            )
            .await
            .unwrap_err();
        assert!(
            matches!(error,OperationError::Conversation(e)if e.kind()==K::CorrelationMismatch&&e.phase()==Phase::Program&&e.delivery()==Delivery::PossiblySent)
        );
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn owned_command_text_is_erased_on_closed_missing_capability_and_strict_preflight_refusal() {
    for case in 0..3 {
        let (mut client, mut peer) = opened(
            if case == 2 { 9 } else { 11 },
            if case == 1 { 65535 } else { 37 },
            0,
            WireLimits::default(),
            CommandOptions::default(),
        )
        .await;
        let task = tokio::spawn(async move {
            if case == 0 {
                request(&mut peer, 0x1002, 2).await;
                peer.write_all(&terminal(0x8002, 257, 0, &[], 2))
                    .await
                    .unwrap();
            } else {
                request(&mut peer, 0x1004, 0).await;
            }
            closed(&mut peer).await;
        });
        if case == 0 {
            assert_eq!(
                client
                    .run_command(String::new(), MessageOption::None)
                    .await
                    .unwrap()
                    .disposition(),
                ReplyDisposition::Closed
            );
        }
        let text = if case == 2 {
            format!("{}😀", "X".repeat(19))
        } else {
            String::from_utf8(vec![b'X'; 23]).unwrap()
        };
        ERASE.with(|watch| watch.set((text.as_ptr() as usize, text.len(), false)));
        let error = client
            .run_command(text, MessageOption::None)
            .await
            .unwrap_err();
        let erased = ERASE.with(|watch| {
            let erased = watch.get().2;
            watch.set((0, 0, false));
            erased
        });
        assert!(erased, "early refusal case {case}");
        if case == 0 {
            assert!(matches!(error,OperationError::Conversation(e)if e.kind()==K::Closed));
            assert!(client.is_closed());
        } else {
            let kind = if case == 1 {
                P::UnsupportedCcsid
            } else {
                P::InvalidText
            };
            assert!(matches!(error,OperationError::Input(e)if e.kind()==kind));
            assert!(!client.is_closed());
            client.close().await.unwrap();
        }
        task.await.unwrap();
    }
}

#[path = "client_command/definition.rs"]
mod definition_tests;

#[path = "client_command/queue.rs"]
mod queue_tests;

#[path = "client_command/pcml.rs"]
mod pcml;
#[path = "client_command/pcml_oracles.rs"]
mod pcml_oracles;
