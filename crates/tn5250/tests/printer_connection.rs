#![cfg(all(feature = "client", feature = "printer"))]
//! Controlled TCP/TLS peers exercise the same printer conversation used by the application.
use std::{num::NonZeroU16, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time,
};
use tokio_rustls::TlsAcceptor;
use ts5250_tn5250::{
    printer::{
        connection::{
            PrinterConnectionError as E, PrinterConversation, PrinterNotice, PrinterOptions,
        },
        core::{PrinterJobEnd, PrinterReady, PrinterRecordError, PrinterReply, PrinterStartup},
        job::{PrinterContent, PrinterDecodeError},
    },
    protocol::gds::{RecordOptions, build_record},
    session::{
        auth::{AuthFuture, AuthProvider, AuthResponse, Authentication, SubstituteKind},
        client::SessionTiming,
        transport::{
            ConnectTimeouts, TlsTrust, TransportConfig, TransportFailure, TransportSecurity,
        },
    },
};

const BINARY: [u8; 6] = [255, 253, 0, 255, 251, 0];
const BINARY_REPLY: [u8; 6] = [255, 251, 0, 255, 253, 0];
const DEVICE_BUSY: [u8; 4] = [0xf8, 0xf9, 0xf0, 0xf2];
const I902: [u8; 4] = [0xc9, 0xf9, 0xf0, 0xf2];
const I906: [u8; 4] = [0xc9, 0xf9, 0xf0, 0xf6];
const TEST_TIMEOUT: Duration = Duration::from_secs(4);

fn framed(record: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for &byte in record {
        bytes.push(byte);
        if byte == 255 {
            bytes.push(255);
        }
    }
    bytes.extend_from_slice(&[255, 239]);
    bytes
}

fn startup(code: [u8; 4]) -> Vec<u8> {
    let mut record = build_record(0, &[0x40; 62], RecordOptions::default()).unwrap();
    record[4] = 0x90;
    record[16..20].copy_from_slice(&code);
    framed(&record)
}

fn printer_record(opcode: u8, flags: u8, bytes: &[u8]) -> Vec<u8> {
    let mut record = build_record(opcode, bytes, RecordOptions::default()).unwrap();
    record[7] = flags;
    framed(&record)
}

async fn listener(security: TransportSecurity) -> (TcpListener, TransportConfig) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    let config =
        TransportConfig::prepare("127.0.0.1", port, security, ConnectTimeouts::default()).unwrap();
    (listener, config)
}

async fn open(options: PrinterOptions, timing: SessionTiming) -> (PrinterConversation, TcpStream) {
    let (listener, config) = listener(TransportSecurity::Plaintext).await;
    let printer = PrinterConversation::connect(&config, options, timing)
        .await
        .unwrap();
    (printer, listener.accept().await.unwrap().0)
}

async fn exact(peer: &mut (impl AsyncRead + Unpin), expected: &[u8]) {
    let mut actual = vec![0; expected.len()];
    time::timeout(TEST_TIMEOUT, peer.read_exact(&mut actual))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(actual, expected);
}

async fn env_response(peer: &mut (impl AsyncRead + Unpin)) -> Vec<u8> {
    time::timeout(TEST_TIMEOUT, async {
        let mut response = Vec::new();
        while response.len() < 1024 {
            response.push(peer.read_u8().await.unwrap());
            if response.ends_with(&[255, 240]) {
                return response;
            }
        }
        panic!("environment reply exceeds fixture limit");
    })
    .await
    .unwrap()
}

async fn receive_notice(printer: &mut PrinterConversation) -> Result<PrinterNotice, E> {
    time::timeout(TEST_TIMEOUT, printer.receive())
        .await
        .expect("expected a response from the synthetic printer peer")
}

async fn ready(
    printer: &mut PrinterConversation,
    peer: &mut (impl AsyncRead + AsyncWrite + Unpin),
) {
    peer.write_all(&[BINARY.as_slice(), &startup(I902)].concat())
        .await
        .unwrap();
    assert!(matches!(
        receive_notice(printer).await.unwrap(),
        PrinterNotice::Startup(PrinterStartup::Ready {
            status: PrinterReady::Confirmed,
            ..
        })
    ));
    exact(peer, &BINARY_REPLY).await;
}

fn contains(bytes: &[u8], word: &[u8]) -> bool {
    bytes.windows(word.len()).any(|part| part == word)
}

#[tokio::test]
async fn job_reply_cannot_be_replaced_by_later_clear_in_a_single_tcp_batch() {
    let (mut printer, mut peer) = open(PrinterOptions::new(37), SessionTiming::default()).await;
    ready(&mut printer, &mut peer).await;
    let all = [
        printer_record(1, 0, &[0xc1]),
        printer_record(1, 8, &[]),
        printer_record(2, 0, &[]),
        printer_record(1, 0x18, &[0x0c]),
        printer_record(2, 0, &[]),
    ]
    .concat();
    peer.write_all(&all).await.unwrap();
    let PrinterNotice::Job(job) = receive_notice(&mut printer).await.unwrap() else {
        panic!("expected EOJ report");
    };
    assert_eq!(job.end, PrinterJobEnd::EndOfJob);
    let PrinterContent::Scs { pages, .. } = job.content else {
        panic!("expected SCS");
    };
    assert_eq!(pages[0].lines[0], "A");
    let no_error = framed(PrinterReply::NoError.record());
    let clear = framed(PrinterReply::ClearProcessed.record());
    exact(&mut peer, &no_error).await;
    assert!(
        time::timeout(Duration::from_millis(30), peer.read_u8())
            .await
            .is_err()
    );
    assert_eq!(
        receive_notice(&mut printer).await.unwrap_err(),
        E::JobReplyPending
    );
    printer.reply_to_job().await.unwrap();
    exact(&mut peer, &no_error).await;
    assert_eq!(printer.reply_to_job().await.unwrap_err(), E::NoJobReply);
    let PrinterNotice::Job(job) = receive_notice(&mut printer).await.unwrap() else {
        panic!("expected cleared report");
    };
    assert_eq!(job.end, PrinterJobEnd::Cleared);
    let PrinterContent::Scs { bytes, .. } = job.content else {
        panic!("expected SCS");
    };
    assert_eq!(bytes, [0x0c]);
    exact(&mut peer, &clear).await;
    exact(&mut peer, &no_error).await;
    printer.reply_to_job().await.unwrap();
    exact(&mut peer, &clear).await;
    printer.close().await.unwrap();
    assert!(printer.is_closed());
    assert_eq!(
        time::timeout(TEST_TIMEOUT, peer.read(&mut [0; 1]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn printer_declares_dbcs_and_changes_device_candidate_on_the_same_connection() {
    let mut options = PrinterOptions::new(939);
    options.device_name = Some("PRT=".encode_utf16().collect());
    let (mut printer, mut peer) = open(options, SessionTiming::default()).await;
    let request = [b"\xff\xfa\x27\x01\x03".as_slice(), b"DEVNAME", b"\xff\xf0"].concat();
    let incoming = [
        BINARY.as_slice(),
        b"\xff\xfa\x18\x01\xff\xf0",
        b"\xff\xfa\x27\x01\x03\xff\xf0",
        &request,
        &startup(DEVICE_BUSY),
    ]
    .concat();
    peer.write_all(&incoming).await.unwrap();
    assert!(matches!(
        receive_notice(&mut printer).await.unwrap(),
        PrinterNotice::Startup(PrinterStartup::AwaitingDeviceRequest)
    ));
    exact(&mut peer, &BINARY_REPLY).await;
    exact(&mut peer, b"\xff\xfa\x18\x00IBM-5553-B01\xff\xf0").await;
    let declaration = env_response(&mut peer).await;
    for included in [b"IBMIGCFEAT".as_slice(), b"2424J0", b"IBMTRANSFORM"] {
        assert!(contains(&declaration, included));
    }
    for omitted in [
        b"IBMSENDCONFREC".as_slice(),
        b"KBDTYPE",
        b"CODEPAGE",
        b"CHARSET",
        b"IBMFONT",
        b"IBMSUBSPW",
    ] {
        assert!(!contains(&declaration, omitted));
    }
    let first = env_response(&mut peer).await;
    peer.write_all(&[request.as_slice(), &startup(I902)].concat())
        .await
        .unwrap();
    assert!(matches!(
        receive_notice(&mut printer).await.unwrap(),
        PrinterNotice::Startup(PrinterStartup::Ready { .. })
    ));
    let next = env_response(&mut peer).await;
    assert!(contains(&first, b"DEVNAME") && contains(&next, b"DEVNAME"));
    assert_ne!(first, next);
}

struct FixtureProof;
impl AuthProvider for FixtureProof {
    fn respond(&mut self, seed: [u8; 8]) -> AuthFuture<'_> {
        Box::pin(async move {
            assert_eq!(seed, *b"TESTSEED");
            AuthResponse::new(SubstituteKind::Sha1, *b"CLIENT00", vec![b'X'; 20])
        })
    }
}

#[tokio::test]
async fn client_flushes_seeded_provider_before_coalesced_startup() {
    let mut options = PrinterOptions::new(37);
    options.authentication = Some(Authentication::new(
        "FIXTURE".encode_utf16().collect(),
        SubstituteKind::Sha1,
        FixtureProof,
    ));
    let (mut printer, mut peer) = open(options, SessionTiming::default()).await;
    let request = [
        b"\xff\xfa\x27\x01\x03".as_slice(),
        b"IBMRSEEDTESTSEED",
        b"\x00\x03\xff\xf0",
    ]
    .concat();
    peer.write_all(&[BINARY.as_slice(), &request, &startup(I902)].concat())
        .await
        .unwrap();
    assert!(matches!(
        receive_notice(&mut printer).await.unwrap(),
        PrinterNotice::Startup(PrinterStartup::Ready { .. })
    ));
    exact(&mut peer, &BINARY_REPLY).await;
    let proof = env_response(&mut peer).await;
    assert!(contains(&proof, b"CLIENT00"));
    assert!(contains(&proof, &[b'X'; 20]));
}

#[tokio::test]
async fn refused_startup_unfinished_wire_and_incomplete_scs_close_without_an_extra_reply() {
    for failure in 0..3 {
        let (mut printer, mut peer) = open(PrinterOptions::new(37), SessionTiming::default()).await;
        let expected = match failure {
            0 => {
                peer.write_all(&[BINARY.as_slice(), &startup(I906)].concat())
                    .await
                    .unwrap();
                E::Record(PrinterRecordError::StartupRejected)
            }
            1 => {
                ready(&mut printer, &mut peer).await;
                peer.write_all(&[255, 250, 44]).await.unwrap();
                peer.shutdown().await.unwrap();
                E::IncompleteWire
            }
            _ => {
                ready(&mut printer, &mut peer).await;
                peer.write_all(
                    &[
                        printer_record(1, 0, &[0xc1, 0x2b]),
                        printer_record(1, 8, &[]),
                    ]
                    .concat(),
                )
                .await
                .unwrap();
                E::Decode(PrinterDecodeError::IncompleteScs)
            }
        };
        assert_eq!(receive_notice(&mut printer).await.unwrap_err(), expected);
        assert!(printer.is_closed());
        match failure {
            0 => exact(&mut peer, &BINARY_REPLY).await,
            2 => exact(&mut peer, &framed(PrinterReply::NoError.record())).await,
            _ => {}
        }
        assert_eq!(
            time::timeout(TEST_TIMEOUT, peer.read(&mut [0; 1]))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    }
}

#[tokio::test]
async fn unresponsive_startup_and_partial_negotiation_each_have_a_deadline() {
    let timing = SessionTiming::new(
        Duration::from_millis(250),
        Duration::from_millis(150),
        Duration::from_secs(1),
    )
    .unwrap();
    for after_startup in [false, true] {
        let (mut printer, mut peer) = open(PrinterOptions::new(37), timing).await;
        if after_startup {
            ready(&mut printer, &mut peer).await;
            peer.write_all(&[255, 250, 44]).await.unwrap();
        }
        assert_eq!(
            time::timeout(TEST_TIMEOUT, printer.receive())
                .await
                .unwrap()
                .unwrap_err(),
            E::Timeout
        );
        assert!(printer.is_closed());
    }
}

#[tokio::test]
async fn printer_jobs_can_use_the_existing_verified_tls_socket() {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let ca = include_bytes!("../../hostserver/tests/data/client_tls/ca.der");
    let cert = include_bytes!("../../hostserver/tests/data/client_tls/server.der");
    let key = include_bytes!("../../hostserver/tests/data/client_tls/server-key.der");
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from(cert.to_vec())],
        PrivateKeyDer::try_from(key.to_vec()).unwrap(),
    )
    .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let (listener, target) =
        listener(TransportSecurity::Tls(TlsTrust::from_der(&[ca]).unwrap())).await;
    let mut options = PrinterOptions::new(939);
    options.transform_to = Some("*HP4".encode_utf16().collect());
    let (printer, peer) = tokio::join!(
        PrinterConversation::connect(&target, options, SessionTiming::default()),
        async {
            let (socket, _) = listener.accept().await.unwrap();
            time::timeout(TEST_TIMEOUT, acceptor.accept(socket))
                .await
                .unwrap()
                .unwrap()
        }
    );
    let mut printer = printer.unwrap();
    let mut peer = peer;
    ready(&mut printer, &mut peer).await;
    peer.write_all(
        &[
            printer_record(1, 0, &[0x2b, 0xfd]),
            printer_record(1, 8, &[0]),
        ]
        .concat(),
    )
    .await
    .unwrap();
    let PrinterNotice::Job(job) = receive_notice(&mut printer).await.unwrap() else {
        panic!("expected HPT job");
    };
    let PrinterContent::HostTransformed { bytes } = job.content else {
        panic!("expected opaque bytes");
    };
    assert_eq!(bytes, [0x2b, 0xfd]);
    let no_error = framed(PrinterReply::NoError.record());
    exact(&mut peer, &no_error).await;
    printer.reply_to_job().await.unwrap();
    exact(&mut peer, &no_error).await;
    peer.shutdown().await.unwrap();
    assert!(
        matches!(receive_notice(&mut printer).await.unwrap_err(), E::Transport(error) if error.failure == TransportFailure::Eof)
    );
}
