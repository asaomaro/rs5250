use super::*;
use crate::{
    printer::core::PrinterReply,
    protocol::gds::{RecordOptions, build_record},
    session::transport::{ConnectTimeouts, TransportSecurity},
};
use std::{
    num::NonZeroU16,
    pin::Pin,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Waker},
};
use tokio::{
    io::{self, AsyncRead, AsyncReadExt, AsyncWriteExt, DuplexStream, ReadBuf},
    net::TcpListener,
};

const TEST_DEADLINE: Duration = Duration::from_secs(4);

fn framed(mut record: Vec<u8>) -> Vec<u8> {
    assert!(!record.contains(&255));
    record.extend_from_slice(&[255, 239]);
    record
}

struct CheckClosedOnDrop {
    peer: Arc<Mutex<DuplexStream>>,
    dropped_after_eof: Arc<AtomicBool>,
}

impl Drop for CheckClosedOnDrop {
    fn drop(&mut self) {
        let mut peer = self.peer.lock().unwrap();
        let mut bytes = [0; 12];
        let mut data = ReadBuf::new(&mut bytes);
        let read =
            Pin::new(&mut *peer).poll_read(&mut Context::from_waker(Waker::noop()), &mut data);
        self.dropped_after_eof.store(
            matches!(read, Poll::Ready(Ok(()))) && data.filled().is_empty(),
            Ordering::Relaxed,
        );
    }
}

#[tokio::test]
async fn stop_or_deadline_during_admission_rejects_without_releasing_permit_before_eof() {
    for expire in [false, true] {
        time::timeout(TEST_DEADLINE, async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
            let target = TransportConfig::prepare(
                "127.0.0.1",
                port,
                TransportSecurity::Plaintext,
                ConnectTimeouts::default(),
            )
            .unwrap();
            let mut conversation = PrinterConversation::connect(
                &target,
                PrinterOptions::new(37),
                SessionTiming::default(),
            )
            .await
            .unwrap();
            let (stream, mut peer) = io::duplex(512);
            conversation.use_test_stream(stream);
            let confirmation = Duration::from_millis(300);
            let mut session = PrinterSession::start(
                conversation,
                PrinterOutputPolicy::Confirm {
                    timeout: confirmation,
                    max_held_events: NonZeroUsize::new(16).unwrap(),
                    max_held_bytes: NonZeroUsize::new(4096).unwrap(),
                },
            );
            let mut startup = build_record(0, &[0x40; 62], RecordOptions::default()).unwrap();
            startup[4] = 0x80;
            let mut eoj = build_record(1, &[], RecordOptions::default()).unwrap();
            eoj[7] = 8;
            let mut input = vec![255, 253, 0, 255, 251, 0];
            input.extend(framed(startup));
            input.extend(framed(
                build_record(1, &[0xc1], RecordOptions::default()).unwrap(),
            ));
            input.extend(framed(eoj));
            peer.write_all(&input).await.unwrap();
            let mut replies = [0; 18];
            peer.read_exact(&mut replies).await.unwrap();
            assert_eq!(&replies[..6], &[255, 251, 0, 255, 253, 0]);
            assert_eq!(
                &replies[6..],
                framed(PrinterReply::NoError.record().to_vec())
            );
            let PrinterJobReply::Awaiting(token) = session.next_job().await.unwrap().reply else {
                panic!("expected awaiting output");
            };
            let stop = if expire { None } else { session.stop.take() };
            let dropped_after_eof = Arc::new(AtomicBool::new(false));
            let permit = CheckClosedOnDrop {
                peer: Arc::new(Mutex::new(peer)),
                dropped_after_eof: dropped_after_eof.clone(),
            };
            let receipt = session
                .submit_guarded(token, PrinterDecision::Written, move || {
                    if let Some(stop) = stop {
                        stop.send(()).unwrap();
                    } else {
                        std::thread::sleep(confirmation);
                    }
                    Some(permit)
                })
                .unwrap();
            assert_eq!(receipt.wait().await, PrinterDecisionOutcome::NotAccepted);
            assert!(match session.state() {
                PrinterState::Closed(PrinterEnd::Requested) => !expire,
                PrinterState::Closed(PrinterEnd::Failure(error)) => {
                    expire && matches!(&*error, PrinterSessionError::ConfirmationTimeout)
                }
                _ => false,
            });
            session.close().await;
            assert!(dropped_after_eof.load(Ordering::Relaxed));
        })
        .await
        .unwrap();
    }
}

#[test]
fn cancelling_after_partial_output_reply_keeps_accepted_decision_and_publishes_closed() {
    for requested in [false, true] {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (session, receipt, wire, lifetime) = runtime.block_on(async {
            time::timeout(TEST_DEADLINE, async {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
                let target = TransportConfig::prepare(
                    "127.0.0.1",
                    port,
                    TransportSecurity::Plaintext,
                    ConnectTimeouts::default(),
                )
                .unwrap();
                let mut conversation = PrinterConversation::connect(
                    &target,
                    PrinterOptions::new(37),
                    SessionTiming::default(),
                )
                .await
                .unwrap();
                let (stream, wire) = io::duplex(5);
                conversation.use_test_stream(stream);
                let (mut reader, mut writer) = io::split(wire);
                let mut session = PrinterSession::start(
                    conversation,
                    PrinterOutputPolicy::Confirm {
                        timeout: TEST_DEADLINE,
                        max_held_events: NonZeroUsize::new(16).unwrap(),
                        max_held_bytes: NonZeroUsize::new(4096).unwrap(),
                    },
                );
                let mut startup = build_record(0, &[0x40; 62], RecordOptions::default()).unwrap();
                startup[4] = 0x80;
                let packets =
                    [&[255, 253, 0, 255, 251, 0][..], framed(startup).as_slice()].concat();
                let (write, read) = tokio::join!(writer.write_all(&packets), async {
                    let mut answer = [0; 6];
                    reader.read_exact(&mut answer).await.unwrap();
                    answer
                });
                write.unwrap();
                assert_eq!(read, [255, 251, 0, 255, 253, 0]);
                let data = framed(build_record(1, &[0xc1], RecordOptions::default()).unwrap());
                let (write, read) = tokio::join!(writer.write_all(&data), async {
                    let mut answer = [0; 12];
                    reader.read_exact(&mut answer).await.unwrap();
                    answer
                });
                write.unwrap();
                assert_eq!(
                    read.as_slice(),
                    framed(PrinterReply::NoError.record().to_vec())
                );
                let mut eoj = build_record(1, &[], RecordOptions::default()).unwrap();
                eoj[7] = 8;
                writer.write_all(&framed(eoj)).await.unwrap();
                let job = session.next_job().await.unwrap();
                let PrinterJobReply::Awaiting(token) = job.reply else {
                    panic!("expected awaiting output");
                };
                let lifetime = Arc::new(());
                let permit = lifetime.clone();
                let receipt = session
                    .submit_guarded(token, PrinterDecision::Written, move || Some(permit))
                    .unwrap();
                let mut prefix = [0; 3];
                reader.read_exact(&mut prefix).await.unwrap();
                assert_eq!(prefix, [0, 10, 0x12]);
                assert_eq!(Arc::strong_count(&lifetime), 2);
                // Less than the 12-byte reply can be written to this duplex without a reader.
                if requested {
                    session.close().await;
                }
                (session, receipt, (reader, writer), lifetime)
            })
            .await
            .unwrap()
        });
        drop(runtime);
        drop(wire);
        let terminal = session.state();
        if requested {
            assert!(matches!(
                terminal,
                PrinterState::Closed(PrinterEnd::Requested)
            ));
        } else {
            assert!(matches!(
                terminal,
                PrinterState::Closed(PrinterEnd::WorkerStopped)
            ));
        }
        let check = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let outcome =
            check.block_on(async { time::timeout(TEST_DEADLINE, receipt.wait()).await.unwrap() });
        assert_eq!(Arc::strong_count(&lifetime), 1);
        assert_eq!(
            outcome,
            PrinterDecisionOutcome::Accepted {
                decision: PrinterDecision::Written,
                delivery: PrinterReplyDelivery::PossiblySent,
            }
        );
    }
}

#[tokio::test]
async fn unfinished_wire_in_the_eoj_read_counts_before_any_output_token_is_published() {
    time::timeout(TEST_DEADLINE, async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
        let target = TransportConfig::prepare("127.0.0.1", port, TransportSecurity::Plaintext, ConnectTimeouts::default()).unwrap();
        let mut conversation = PrinterConversation::connect(&target, PrinterOptions::new(37), SessionTiming::default()).await.unwrap();
        let (socket, mut wire) = io::duplex(512);
        conversation.use_test_stream(socket);
        let mut session = PrinterSession::start(conversation, PrinterOutputPolicy::Confirm {
            timeout: TEST_DEADLINE,
            max_held_events: NonZeroUsize::new(8).unwrap(),
            max_held_bytes: NonZeroUsize::new(16).unwrap(),
        });
        let mut startup = build_record(0, &[0x40;62],RecordOptions::default()).unwrap();
        startup[4]=0x80;
        let start = [&[255,253,0,255,251,0][..], framed(startup).as_slice()].concat();
        wire.write_all(&start).await.unwrap();
        let mut reply = [0;6];
        wire.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply, [255,251,0,255,253,0]);
        let data = framed(build_record(1,&[0xc1],RecordOptions::default()).unwrap());
        let mut end = build_record(1,&[],RecordOptions::default()).unwrap();
        end[7]=8;
        // One write fits in the duplex so the EOJ and the partial SB share the same read.
        let request=[data, framed(end), vec![255,250], vec![44;64]].concat();
        wire.write_all(&request).await.unwrap();
        assert!(session.next_job().await.is_none());
        assert!(matches!(session.state(), PrinterState::Closed(PrinterEnd::Failure(error))
            if matches!(&*error, PrinterSessionError::Connection(PrinterConnectionError::HoldLimit))));
        let mut received=Vec::new();
        wire.read_to_end(&mut received).await.unwrap();
        assert_eq!(received, framed(PrinterReply::NoError.record().to_vec()));
    }).await.unwrap();
}
