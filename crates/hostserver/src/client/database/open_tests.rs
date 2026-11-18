//! Owned loopback SQL negotiation; no vendor classes, Node or real host is involved.
use super::*;
use crate::{
    client::{Connection, Delivery, connection::FramedConnection, transport::Stream},
    database::{
        attributes::{CommitmentControl, ExtendedFormats, RelationalDatabaseName},
        limits::{DatabaseLimits, Resource},
    },
    handshake::Service,
    limits::WireLimits,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

pub(super) async fn connected(
    version: u32,
    frame_cap: usize,
    stall: bool,
) -> (Connection, TcpStream) {
    connected_as(
        version,
        frame_cap,
        stall.then_some(8),
        Service::Database,
        std::net::Ipv4Addr::LOCALHOST.into(),
        std::sync::Arc::new(super::super::PreparedContext),
    )
    .await
}

pub(super) async fn connected_as(
    version: u32,
    frame_cap: usize,
    stall_after: Option<usize>,
    service: Service,
    peer_addr: std::net::IpAddr,
    context: std::sync::Arc<super::super::PreparedContext>,
) -> (Connection, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (peer, _) = listener.accept().await.unwrap();
    let limits = WireLimits::default();
    let raw = crate::wire::encode_frame(
        crate::wire::HeaderFields {
            server_id: service.server_id(),
            request_id: 0xf002,
            attributes: 0,
            instance: 0,
            correlation: 0,
        },
        &[0; 4],
        &[],
        limits,
    )
    .unwrap();
    let metadata = crate::handshake::decode_start_service(raw, service, 0, limits).unwrap();
    let mut framed = FramedConnection::new(
        Stream::Plain(socket),
        service.server_id(),
        WireLimits::new(frame_cap, 64, 64).unwrap(),
    );
    if let Some(bytes) = stall_after {
        framed.test_stall_write_after(bytes);
    }
    (
        Connection::new(
            framed,
            service,
            peer_addr,
            metadata,
            version,
            Duration::from_secs(2),
            context,
        ),
        peer,
    )
}
pub(super) fn options() -> DatabaseOptions {
    DatabaseOptions::new(
        1208,
        DatabaseLimits::default(),
        CommitmentControl::ReadCommitted,
    )
    .unwrap()
}
pub(super) fn deadline() -> Deadline {
    Deadline::after(Duration::from_secs(3)).unwrap()
}
pub(super) async fn request(peer: &mut TcpStream, correlation: u32, function: u16) -> Vec<u8> {
    let mut header = [0; 20];
    peer.read_exact(&mut header).await.unwrap();
    assert_eq!(&header[6..8], &[0xe0, 4]);
    assert_eq!(
        u32::from_be_bytes(header[12..16].try_into().unwrap()),
        correlation
    );
    assert_eq!(
        u16::from_be_bytes(header[18..20].try_into().unwrap()),
        function
    );
    let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    let mut bytes = vec![0; length];
    bytes[..20].copy_from_slice(&header);
    peer.read_exact(&mut bytes[20..]).await.unwrap();
    bytes
}
pub(super) async fn closed(peer: &mut TcpStream) {
    let mut byte = [0];
    let result = tokio::time::timeout(Duration::from_secs(2), peer.read(&mut byte))
        .await
        .unwrap();
    assert!(matches!(result, Ok(0)) || result.is_err());
}
pub(super) fn server_attributes(valid: bool, version: &str) -> Vec<u8> {
    let mut payload = vec![0; 118];
    payload[2..4].copy_from_slice(&(if valid { 5i16 } else { 1 }).to_be_bytes());
    payload[6..8].copy_from_slice(&2i16.to_be_bytes());
    payload[16..18].copy_from_slice(&1i16.to_be_bytes());
    payload[21..23].copy_from_slice(&37u16.to_be_bytes());
    ts5250_ebcdic::strict::StrictCodec::new(37)
        .unwrap()
        .encode_into(version, &mut payload[52..62])
        .unwrap();
    payload
}
pub(super) fn reply(
    correlation: u32,
    class: u16,
    code: i32,
    attrs: Option<&[u8]>,
    extra: Option<(u16, &[u8])>,
) -> Vec<u8> {
    let mut bytes = vec![0; 40];
    bytes[6..8].copy_from_slice(&[0xe0, 4]);
    bytes[12..16].copy_from_slice(&correlation.to_be_bytes());
    bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    // Source retains unrecognized flag bits; this is not an invented continuation indicator.
    bytes[20..22].copy_from_slice(&0x4000u16.to_be_bytes());
    bytes[34..36].copy_from_slice(&class.to_be_bytes());
    bytes[36..40].copy_from_slice(&code.to_be_bytes());
    for (cp, payload) in attrs.map(|p| (0x3804, p)).into_iter().chain(extra) {
        bytes.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        bytes.extend_from_slice(&cp.to_be_bytes());
        bytes.extend_from_slice(payload);
    }
    let length = bytes.len() as u32;
    bytes[..4].copy_from_slice(&length.to_be_bytes());
    bytes
}

pub(super) fn attribute_parameters(frame: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut parameters = Vec::new();
    let mut at = 40;
    while at < frame.len() {
        let length = u32::from_be_bytes(frame[at..at + 4].try_into().unwrap()) as usize;
        parameters.push((
            u16::from_be_bytes(frame[at + 4..at + 6].try_into().unwrap()),
            frame[at + 6..at + length].to_vec(),
        ));
        at += length;
    }
    parameters
}

#[tokio::test]
async fn open_declares_native_policy_and_retains_independent_server_codec_and_warnings() {
    let (connection, mut peer) = connected(0x0007_0500, 256, false).await;
    let task = tokio::spawn(async move {
        let set = request(&mut peer, 1, 0x1f80).await;
        let cp = attribute_parameters(&set);
        assert!(cp.contains(&(0x3801, vec![4, 0xb8])));
        assert!(cp.contains(&(0x3825, vec![0x76, 0, 0, 0])));
        assert!(cp.contains(&(0x3824, vec![0xe8])));
        assert!(cp.contains(&(0x3827, vec![0, 63, 0, 63, 0, 0])));
        assert!(cp.contains(&(0x3822, vec![0, 0, 0, 1])));
        assert!(cp.contains(&(0x3826, [vec![0, 37, 0xc4, 0xc2], vec![0x40; 16]].concat())));
        let attrs = server_attributes(true, "V7R5M00005");
        peer.write_all(&reply(1, 7, 301, Some(&attrs), None))
            .await
            .unwrap();
        assert_eq!(request(&mut peer, 2, 0x1f81).await.len(), 40);
        peer.write_all(&reply(2, 0, 0, Some(&attrs), None))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let database = Database::open(
        connection,
        options()
            .with_rdb(RelationalDatabaseName::new("DB").unwrap())
            .with_lob_threshold(1)
            .unwrap(),
        deadline(),
    )
    .await
    .unwrap();
    assert_eq!(database.options().limits().get(Resource::FrameBytes), 256);
    assert_eq!(database.attributes().record(0).unwrap().server_ccsid(), 37);
    assert_eq!(
        database.open_diagnostics().next().unwrap().return_code(),
        301
    );
    assert_eq!(database.authenticated_version(), 0x0007_0500);
    assert_eq!(format!("{database:?}"), "Database { redacted }");
    assert!(database.ledger.used().unwrap().0 > 0);
    assert!(database.session.used() > 0);
    assert_eq!(database.close_timeout, Duration::from_secs(2));
    assert!(!database.supports_cancellation());
    let _ = &database.registry;
    let _ = &database.framed;
    drop(database);
    task.await.unwrap();
}

#[tokio::test]
async fn transaction_settings_are_independent_and_exposed_only_after_valid_open() {
    use CommitmentControl as Isolation;
    for (isolation, requested, returned) in [
        (Isolation::None, 0i16, 0i16),
        (Isolation::ReadCommitted, 1, 1),
        (Isolation::ReadUncommitted, 2, 2),
        (Isolation::RepeatableRead, 3, 3),
        (Isolation::Serializable, 4, 4),
        (Isolation::Serializable, 4, 3),
    ] {
        for (auto_commit, flag) in [(true, 0xe8), (false, 0xd5)] {
            let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
            let host = tokio::spawn(async move {
                let set = request(&mut peer, 1, 0x1f80).await;
                let parameters = attribute_parameters(&set);
                assert!(parameters.contains(&(0x380e, requested.to_be_bytes().to_vec())));
                assert!(parameters.contains(&(0x3824, vec![flag])));
                assert!(parameters.contains(&(0x3825, vec![0x76, 0, 0, 0])));
                let mut attributes = server_attributes(true, "V7R5M00005");
                attributes[16..18].copy_from_slice(&requested.to_be_bytes());
                peer.write_all(&reply(1, 0, 0, Some(&attributes), None))
                    .await
                    .unwrap();
                request(&mut peer, 2, 0x1f81).await;
                attributes[16..18].copy_from_slice(&returned.to_be_bytes());
                peer.write_all(&reply(2, 0, 0, Some(&attributes), None))
                    .await
                    .unwrap();
                closed(&mut peer).await;
            });
            let expected = TransactionOptions::new(auto_commit, isolation);
            let options = options().with_transaction_options(expected);
            let opened = Database::open(connection, options, deadline()).await;
            if returned == requested {
                let db = opened.unwrap();
                assert_eq!(db.transaction_options(), expected);
                assert_eq!(
                    db.attributes().record(0).unwrap().parser_options()[7],
                    returned
                );
                drop(db);
            } else {
                let failure = opened.unwrap_err();
                assert_eq!(failure.stage(), DatabaseStage::RetrieveAttributes);
                assert_eq!(failure.completed_exchanges(), 1);
                assert_eq!(
                    failure.cause(),
                    DatabaseFailureCause::UnsupportedNegotiation
                );
                assert_eq!(failure.connection_state(), ConversationState::Closed);
                assert!(failure.diagnostics().is_some());
            }
            host.await.unwrap();
        }
    }
}

#[tokio::test]
async fn refusals_unknown_cps_and_missing_codec_close_without_finishing() {
    for case in 0..6 {
        let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 1, 0x1f80).await;
            let attrs = server_attributes(true, "V7R5M00005");
            let bytes = match case {
                0 => reply(1, 7, -704, Some(&attrs), None),
                1 => reply(1, 0, 0, Some(&attrs), Some((0x3812, &[]))),
                2 => reply(1, 7, -704, None, None),
                3 => reply(1, 0, 0, None, None),
                4 => reply(1, 0, 0, Some(&attrs), Some((0x3804, &attrs))),
                _ => reply(1, 0, 0, Some(&attrs), Some((0x3807, &[0]))),
            };
            peer.write_all(&bytes).await.unwrap();
            closed(&mut peer).await;
        });
        let failure = Database::open(connection, options(), deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.stage(), DatabaseStage::SetAttributes);
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert!(failure.cleanup().local_closed());
        assert_eq!(failure.cleanup().remote(), RemoteCleanup::Unknown);
        if case == 0 || case == 2 {
            assert_eq!(failure.cause(), DatabaseFailureCause::SqlRejected);
            assert_eq!(failure.completion(), BusinessCompletion::Rejected);
        }
        if (2..=4).contains(&case) {
            assert!(failure.uninterpreted_reply().is_some());
            assert!(failure.diagnostics().is_none());
        }
        assert!(!format!("{failure:?}").contains("V7R5"));
        task.await.unwrap();
    }
}

#[tokio::test]
async fn final_policy_mismatch_and_old_server_close_after_prior_success() {
    for (valid, version) in [(false, "V7R5M00005"), (true, "V5R2M00005")] {
        let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 1, 0x1f80).await;
            let attrs = server_attributes(true, "V7R5M00005");
            peer.write_all(&reply(1, 0, 0, Some(&attrs), None))
                .await
                .unwrap();
            request(&mut peer, 2, 0x1f81).await;
            let final_attrs = server_attributes(valid, version);
            peer.write_all(&reply(2, 7, 303, Some(&final_attrs), None))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let failure = Database::open(connection, options(), deadline())
            .await
            .unwrap_err();
        assert_eq!(
            failure.cause(),
            DatabaseFailureCause::UnsupportedNegotiation
        );
        assert_eq!(failure.stage(), DatabaseStage::RetrieveAttributes);
        assert_eq!(failure.completed_exchanges(), 1);
        assert_eq!(failure.completion(), BusinessCompletion::Unknown);
        assert_eq!(failure.diagnostics().unwrap().return_code(), 303);
        task.await.unwrap();
    }
}

#[tokio::test]
async fn all_four_physical_frames_share_one_operation_and_header_admission_precedes_body() {
    let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 1, 0x1f80).await;
        let attrs = server_attributes(true, "V7R5M00005");
        peer.write_all(&reply(1, 0, 0, Some(&attrs), None))
            .await
            .unwrap();
        request(&mut peer, 2, 0x1f81).await;
        let bytes = reply(2, 0, 0, Some(&attrs), None);
        peer.write_all(&bytes[..20]).await.unwrap();
        closed(&mut peer).await;
    });
    let mut limits = DatabaseLimits::default().settings();
    limits.set(Resource::OperationFrames, 3);
    let options = DatabaseOptions::new(
        37,
        DatabaseLimits::new(limits).unwrap(),
        CommitmentControl::ReadCommitted,
    )
    .unwrap();
    let failure = Database::open(connection, options, deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Local(DatabaseErrorKind::Limit)
    );
    assert_eq!(failure.delivery(), Delivery::PossiblySent);
    assert_eq!(failure.completed_exchanges(), 1);
    task.await.unwrap();
}

#[tokio::test]
async fn preflight_and_encoding_failure_close_before_any_wire_bytes() {
    for (version, cap, super_format) in [
        (0x0005_0200, 512, false),
        (0x0005_0201, 512, false),
        (0x0005_0300, 512, true),
        (0x0007_0500, 100, false),
    ] {
        let (connection, mut peer) = connected(version, cap, false).await;
        let task = tokio::spawn(async move {
            closed(&mut peer).await;
        });
        let options = if super_format {
            options().with_extended_formats(ExtendedFormats::SuperExtended)
        } else {
            options()
        };
        let failure = Database::open(connection, options, deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.delivery(), Delivery::NotSent);
        assert_eq!(failure.completed_exchanges(), 0);
        task.await.unwrap();
    }
}

#[tokio::test]
async fn final_reply_uses_original_deadline_and_preserves_last_request_delivery() {
    let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 1, 0x1f80).await;
        tokio::time::sleep(Duration::from_millis(70)).await;
        let attrs = server_attributes(true, "V7R5M00005");
        peer.write_all(&reply(1, 0, 0, Some(&attrs), None))
            .await
            .unwrap();
        request(&mut peer, 2, 0x1f81).await;
        closed(&mut peer).await;
    });
    let started = tokio::time::Instant::now();
    let failure = Database::open(
        connection,
        options(),
        Deadline::after(Duration::from_millis(130)).unwrap(),
    )
    .await
    .unwrap_err();
    assert!(started.elapsed() < Duration::from_millis(190));
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Transport(super::super::ClientErrorKind::Timeout)
    );
    assert_eq!(failure.delivery(), Delivery::PossiblySent);
    assert_eq!(failure.stage(), DatabaseStage::RetrieveAttributes);
    assert_eq!(failure.completed_exchanges(), 1);
    task.await.unwrap();
}

#[tokio::test]
async fn dropping_open_read_and_partial_request_write_close_the_owned_socket() {
    let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 1, 0x1f80).await;
        closed(&mut peer).await;
    });
    assert!(
        tokio::time::timeout(
            Duration::from_millis(40),
            Database::open(connection, options(), deadline())
        )
        .await
        .is_err()
    );
    task.await.unwrap();
    let (connection, mut peer) = connected(0x0007_0500, 512, true).await;
    let task = tokio::spawn(async move {
        let mut prefix = [0; 8];
        peer.read_exact(&mut prefix).await.unwrap();
        closed(&mut peer).await;
    });
    let failure = Database::open(
        connection,
        options(),
        Deadline::after(Duration::from_millis(40)).unwrap(),
    )
    .await
    .unwrap_err();
    assert_eq!(failure.delivery(), Delivery::PossiblySent);
    assert_eq!(failure.completed_exchanges(), 0);
    task.await.unwrap();
}

#[tokio::test]
async fn explicit_rle_reply_policy_is_preencoded_for_both_attribute_requests() {
    let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
    let task = tokio::spawn(async move {
        let attrs = server_attributes(true, "V7R5M00005");
        for (correlation, function) in [(1, 0x1f80), (2, 0x1f81)] {
            let bytes = request(&mut peer, correlation, function).await;
            assert_eq!(
                u32::from_be_bytes(bytes[20..24].try_into().unwrap()) & 0x000c_0000,
                0x0004_0000
            );
            peer.write_all(&reply(correlation, 0, 0, Some(&attrs), None))
                .await
                .unwrap();
        }
        closed(&mut peer).await;
    });
    let database = Database::open(
        connection,
        options().with_compression(crate::database::attributes::CompressionMode::Rle),
        deadline(),
    )
    .await
    .unwrap();
    drop(database);
    task.await.unwrap();
}

#[tokio::test]
async fn initialization_and_both_roundtrips_consume_one_cumulative_operation_work_budget() {
    async fn run(
        limits: DatabaseLimits,
    ) -> (
        std::result::Result<Database, DatabaseFailure>,
        tokio::task::JoinHandle<()>,
    ) {
        let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
        let task = tokio::spawn(async move {
            let attrs = server_attributes(true, "V7R5M00005");
            for (correlation, function) in [(1, 0x1f80), (2, 0x1f81)] {
                request(&mut peer, correlation, function).await;
                let sqlca = full_attribute_sqlca(correlation as i32);
                peer.write_all(&reply(
                    correlation,
                    0,
                    0,
                    Some(&attrs),
                    Some((0x3807, &sqlca)),
                ))
                .await
                .unwrap();
            }
            closed(&mut peer).await;
        });
        let options = DatabaseOptions::new(1208, limits, CommitmentControl::ReadCommitted).unwrap();
        (Database::open(connection, options, deadline()).await, task)
    }
    let (success, peer) = run(DatabaseLimits::default()).await;
    let database = success.unwrap();
    let total = database.session.used();
    drop(database);
    peer.await.unwrap();
    // One attribute CP plus one SQLCA CP and two passes over the single diagnostic.
    for omitted_work in [4, 2, 1] {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::OperationWork, total - omitted_work);
        let (failure, peer) = run(DatabaseLimits::new(settings).unwrap()).await;
        let failure = failure.unwrap_err();
        assert_eq!(
            failure.cause(),
            DatabaseFailureCause::Local(DatabaseErrorKind::Limit)
        );
        assert_eq!(failure.stage(), DatabaseStage::RetrieveAttributes);
        assert_eq!(failure.completed_exchanges(), 1);
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert_eq!(failure.connection_state(), ConversationState::Closed);
        assert!(failure.cleanup().local_closed());
        assert_attribute_diagnostic(&failure, 2);
        peer.await.unwrap();
    }
}

fn full_attribute_sqlca(code: i32) -> [u8; 136] {
    let mut sqlca = [0; 136];
    sqlca[12..16].copy_from_slice(&code.to_be_bytes());
    sqlca[131..136].fill(0xf0);
    sqlca
}

fn assert_attribute_diagnostic(failure: &DatabaseFailure, expected: i32) {
    use crate::database::diagnostic::DiagnosticRef;

    let diagnostics = failure.diagnostics().expect("parsed attribute diagnostic");
    assert!(matches!(
        diagnostics.record(0),
        Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(expected)
    ));
}

#[tokio::test]
async fn final_attribute_deadline_retains_parsed_diagnostics_and_drops_exchange() {
    use crate::{
        client::{ClientErrorKind, Phase},
        database::{
            diagnostic::DiagnosticReply,
            limits::{RetainedLedger, WorkBudget},
            rle::ReplyCompression,
            wire::ReplyEnvelope,
        },
    };

    let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
    let peer = tokio::spawn(async move {
        request(&mut peer, 1, 0x1f80).await;
        let attrs = server_attributes(true, "V7R5M00005");
        let sqlca = full_attribute_sqlca(9);
        peer.write_all(&reply(1, 0, 0, Some(&attrs), Some((0x3807, &sqlca))))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let mut parts = connection
        .into_database_parts(512, Phase::DatabaseOpen)
        .unwrap();
    let options = options();
    let ledger = RetainedLedger::new(options.limits());
    let mut session = WorkBudget::new(options.limits().clone());
    let mut control = session.execution();
    let mut work = control.operation(&mut session).unwrap();
    let [set, _] =
        exchange::open_requests(&options, parts.authenticated_version, &ledger, &mut work).unwrap();
    let time = Duration::from_secs(1);
    let absolute = Deadline::after(time).unwrap().absolute();
    let mut in_flight = parts
        .framed
        .begin_database(set, &mut work, absolute, Phase::DatabaseAttributes)
        .await
        .unwrap_or_else(|_| panic!("ordinary attribute send must succeed"));
    let raw = in_flight
        .next_database_frame(&ledger, &mut work)
        .await
        .unwrap_or_else(|_| panic!("ordinary attribute reply must arrive before expiry"));
    let envelope =
        ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::None, &mut work).unwrap();
    let diagnostics = DiagnosticReply::parse(envelope, 37, &mut work).unwrap();
    tokio::time::sleep(time).await;
    let failure = exchange::finish_attribute_exchange(
        in_flight,
        absolute,
        (DatabaseStage::SetAttributes, 0),
        diagnostics,
    )
    .unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
    );
    assert_eq!(failure.phase(), Phase::DatabaseAttributes);
    assert_eq!(failure.stage(), DatabaseStage::SetAttributes);
    assert_eq!(failure.delivery(), Delivery::ReplyReceived);
    assert_eq!(failure.connection_state(), ConversationState::Closed);
    assert!(!parts.framed.is_open());
    peer.await.unwrap();
    drop(parts);
    assert_attribute_diagnostic(&failure, 9);
}

#[tokio::test]
async fn later_full_sqlca_negative_closes_even_when_template_and_first_sqlca_allow_success() {
    use crate::database::diagnostic::DiagnosticRef;
    for (class, code) in [(0, 0), (7, 301)] {
        let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 1, 0x1f80).await;
            let attrs = server_attributes(true, "V7R5M00005");
            let mut first = [0u8; 136];
            first[131..136].fill(0xf0);
            let mut later = first;
            later[12..16].copy_from_slice(&(-302i32).to_be_bytes());
            let mut bytes = reply(1, class, code, Some(&attrs), Some((0x3807, &first)));
            bytes.extend_from_slice(&142u32.to_be_bytes());
            bytes.extend_from_slice(&0x3807u16.to_be_bytes());
            bytes.extend_from_slice(&later);
            let length = bytes.len() as u32;
            bytes[..4].copy_from_slice(&length.to_be_bytes());
            peer.write_all(&bytes).await.unwrap();
            // EOF also proves that RETRIEVE was never sent after the later negative SQLCA.
            closed(&mut peer).await;
        });
        let failure = Database::open(connection, options(), deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.cause(), DatabaseFailureCause::UnclassifiedSql);
        assert_eq!(failure.completion(), BusinessCompletion::Unknown);
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert_eq!(failure.stage(), DatabaseStage::SetAttributes);
        assert_eq!(failure.completed_exchanges(), 0);
        assert_eq!(failure.connection_state(), ConversationState::Closed);
        let diagnostics = failure.diagnostics().unwrap();
        assert_eq!(diagnostics.record_count(), 2);
        for (index, expected) in [(0, 0), (1, -302)] {
            match diagnostics.record(index).unwrap() {
                DiagnosticRef::Sqlca(sqlca) => assert_eq!(sqlca.sql_code(), Some(expected)),
                DiagnosticRef::Message(_) => panic!("expected ordered full SQLCA"),
            }
        }
        task.await.unwrap();
    }
}

#[tokio::test]
async fn invalid_sql_physical_headers_close_before_waiting_for_any_body() {
    for case in 0..3 {
        let (connection, mut peer) = connected(0x0007_0500, 512, false).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 1, 0x1f80).await;
            let attrs = server_attributes(true, "V7R5M00005");
            let mut header = reply(1, 0, 0, Some(&attrs), None)[..20].to_vec();
            match case {
                0 => header[18..20].copy_from_slice(&0x2801u16.to_be_bytes()),
                1 => header[16..18].copy_from_slice(&19u16.to_be_bytes()),
                _ => {
                    // A valid generic prefix can still be too short for SQL's fixed 40 bytes.
                    header[..4].copy_from_slice(&39u32.to_be_bytes());
                    header[16..18].copy_from_slice(&19u16.to_be_bytes());
                }
            }
            peer.write_all(&header).await.unwrap();
            closed(&mut peer).await;
        });
        let failure = Database::open(connection, options(), deadline())
            .await
            .unwrap_err();
        assert_eq!(
            failure.cause(),
            DatabaseFailureCause::Local(DatabaseErrorKind::UnexpectedReply)
        );
        assert_eq!(failure.delivery(), Delivery::PossiblySent);
        assert_eq!(failure.completed_exchanges(), 0);
        assert!(failure.cleanup().local_closed());
        assert!(failure.diagnostics().is_none());
        task.await.unwrap();
    }
}
