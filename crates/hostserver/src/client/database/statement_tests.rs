//! Native prepare owns its socket and resources through acknowledged create and complete metadata.
use super::open_tests::{closed, connected, deadline, options, reply, request, server_attributes};
use super::*;
use crate::database::{
    attributes::{CompressionMode, ExtendedFormats},
    diagnostic::DiagnosticRef,
    error::DatabaseErrorKind as Kind,
    format::{DescriptorRole, FormatShape, MetadataRecordRef},
    limits::{DatabaseLimits, LEDGER_BYTES, Resource, RetainedLedger, WorkBudget},
    request::{SqlText, StatementKind, TextMode},
};
use tokio::{io::AsyncWriteExt, net::TcpStream};

fn sql(text: &str, mode: TextMode) -> (SqlText, RetainedLedger) {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    (
        SqlText::new(text, 1208, mode, &ledger, &mut work).unwrap(),
        ledger,
    )
}
pub(super) async fn opened_database(
    options: DatabaseOptions,
    version: u32,
) -> (Database, TcpStream) {
    opened_database_versions(
        options,
        version,
        if version >= 0x0007_0500 {
            "V7R5M00005"
        } else {
            "V5R3M00005"
        },
    )
    .await
}
async fn opened_database_versions(
    options: DatabaseOptions,
    authenticated_version: u32,
    final_version: &'static str,
) -> (Database, TcpStream) {
    let (connection, mut peer) = connected(authenticated_version, 8192, false).await;
    let task = tokio::spawn(async move {
        let attrs = server_attributes(true, final_version);
        for (correlation, function) in [(1, 0x1f80), (2, 0x1f81)] {
            request(&mut peer, correlation, function).await;
            peer.write_all(&reply(correlation, 0, 0, Some(&attrs), None))
                .await
                .unwrap();
        }
        peer
    });
    let database = Database::open(connection, options, deadline())
        .await
        .unwrap();
    (database, task.await.unwrap())
}
pub(super) fn response(
    correlation: u32,
    class: u16,
    code: i32,
    parameters: &[(u16, &[u8])],
) -> Vec<u8> {
    let mut bytes = reply(correlation, class, code, None, None);
    for (cp, payload) in parameters {
        bytes.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        bytes.extend_from_slice(&cp.to_be_bytes());
        bytes.extend_from_slice(payload);
    }
    let length = bytes.len() as u32;
    bytes[..4].copy_from_slice(&length.to_be_bytes());
    bytes
}
pub(super) fn full_sqlca(code: i32) -> [u8; 136] {
    let mut bytes = [0; 136];
    bytes[12..16].copy_from_slice(&code.to_be_bytes());
    bytes[131..136].fill(0xf0);
    bytes
}
fn extended_fields(count: usize) -> Vec<u8> {
    let mut bytes = vec![0; 16 + 64 * count];
    bytes[4..8].copy_from_slice(&(count as i32).to_be_bytes());
    bytes[12..16].copy_from_slice(&((count * 4) as i32).to_be_bytes());
    for index in 0..count {
        let field = 16 + 64 * index;
        bytes[field + 2..field + 4].copy_from_slice(&496u16.to_be_bytes());
        bytes[field + 4..field + 8].copy_from_slice(&4i32.to_be_bytes());
        bytes[field + 14] = 0xf0;
    }
    bytes
}
fn cp_values(bytes: &[u8]) -> Vec<(u16, &[u8])> {
    let mut values = Vec::new();
    let mut at = 40;
    while at < bytes.len() {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        values.push((
            u16::from_be_bytes(bytes[at + 4..at + 6].try_into().unwrap()),
            &bytes[at + 6..at + length],
        ));
        at += length;
    }
    values
}

#[tokio::test]
async fn all_kinds_and_text_modes_use_acknowledged_named_rpb_and_one_prepare_without_descriptor_change()
 {
    for kind in [
        StatementKind::Query,
        StatementKind::Change,
        StatementKind::Call,
    ] {
        for mode in [TextMode::Short, TextMode::Extended] {
            let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
            let task = tokio::spawn(async move {
                let create = request(&mut peer, 3, 0x1d00).await;
                assert_eq!(create.len(), 76);
                assert_eq!(&create[20..24], &[0x80, 0, 0, 0]);
                let values = cp_values(&create);
                assert_eq!(
                    values,
                    vec![
                        (
                            0x3806,
                            &[0, 37, 0, 8, 0xe2, 0xe3, 0xd4, 0xe3, 0xf0, 0xf0, 0xf0, 0xf1][..]
                        ),
                        (
                            0x380b,
                            &[0, 37, 0, 8, 0xc3, 0xd9, 0xe2, 0xd9, 0xf0, 0xf0, 0xf0, 0xf1][..]
                        )
                    ]
                );
                let warning = full_sqlca(1);
                peer.write_all(&response(3, 0, 0, &[(0x3807, &warning)]))
                    .await
                    .unwrap();
                let prepare = request(&mut peer, 4, 0x1803).await;
                assert_eq!(&prepare[20..24], &[0x8a, 0x80, 0, 0]);
                assert_eq!(prepare.len(), if mode == TextMode::Short { 73 } else { 75 });
                let values = cp_values(&prepare);
                assert_eq!(
                    values.iter().map(|value| value.0).collect::<Vec<_>>(),
                    vec![
                        if mode == TextMode::Short {
                            0x3807
                        } else {
                            0x3831
                        },
                        0x3812,
                        0x3808
                    ]
                );
                assert_eq!(values[1].1, &(kind as u16).to_be_bytes());
                assert_eq!(values[2].1, &[0]);
                let markers = extended_fields(1);
                let columns = extended_fields(1);
                peer.write_all(&response(
                    4,
                    0,
                    0,
                    &[
                        (0x380c, &columns),
                        (0x380d, &markers),
                        (0x3811, &[]),
                        (0x3807, &warning),
                    ],
                ))
                .await
                .unwrap();
                // No descriptor change or speculative describe follows prepare.
                closed(&mut peer).await;
            });
            let (input, source) = sql("VALUES 1", mode);
            let token = database.prepare(input, kind, deadline()).await.unwrap();
            assert_eq!(source.used().unwrap(), (LEDGER_BYTES, 0));
            let metadata = database.statement_metadata(&token).unwrap().unwrap();
            assert_eq!(metadata.record_count(), 3);
            assert!(
                matches!(metadata.record(0), Some(MetadataRecordRef::Descriptors(set)) if set.role() == DescriptorRole::Columns)
            );
            assert!(
                matches!(metadata.record(1), Some(MetadataRecordRef::Descriptors(set)) if set.role() == DescriptorRole::Markers && set.len() == 1)
            );
            assert!(
                matches!(metadata.record(2), Some(MetadataRecordRef::Supplemental(set)) if !set.has_data())
            );
            let diagnostics = database.statement_diagnostics(&token).unwrap().unwrap();
            assert_eq!(
                metadata.envelope().raw().expose().as_ptr(),
                diagnostics.envelope().raw().expose().as_ptr()
            );
            assert!(
                matches!(diagnostics.record(0), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(1))
            );
            assert_eq!(
                database
                    .statement_creation_diagnostics(&token)
                    .unwrap()
                    .unwrap()
                    .record_count(),
                1
            );
            drop(database);
            task.await.unwrap();
        }
    }
}

#[tokio::test]
async fn no_data_zero_count_and_absent_columns_stay_distinct_in_each_supported_family() {
    for super_format in [false, true] {
        for no_data in [false, true] {
            let options = if super_format {
                options().with_extended_formats(ExtendedFormats::SuperExtended)
            } else {
                options()
            };
            let (mut database, mut peer) = opened_database(options, 0x0007_0500).await;
            let task = tokio::spawn(async move {
                request(&mut peer, 3, 0x1d00).await;
                peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
                request(&mut peer, 4, 0x1803).await;
                let zero = [0; 16];
                let payload = if no_data { &[][..] } else { &zero[..] };
                peer.write_all(&response(
                    4,
                    0,
                    0,
                    &[(if super_format { 0x3813 } else { 0x380d }, payload)],
                ))
                .await
                .unwrap();
                closed(&mut peer).await;
            });
            let (input, _) = sql("VALUES 1", TextMode::Short);
            let token = database
                .prepare(input, StatementKind::Query, deadline())
                .await
                .unwrap();
            let metadata = database.statement_metadata(&token).unwrap().unwrap();
            assert_eq!(metadata.record_count(), 1);
            let expected = if super_format {
                FormatShape::Super
            } else {
                FormatShape::Extended
            };
            if no_data {
                assert!(
                    matches!(metadata.record(0), Some(MetadataRecordRef::NoData { shape, role: DescriptorRole::Markers, .. }) if shape == expected)
                );
            } else {
                assert!(
                    matches!(metadata.record(0), Some(MetadataRecordRef::Descriptors(set)) if set.is_empty() && set.shape() == expected)
                );
            }
            drop(database);
            task.await.unwrap();
        }
    }
}

#[tokio::test]
async fn invalid_reply_shapes_and_sql_meaning_close_and_preserve_prior_progress() {
    for case in 0..10 {
        let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 3, 0x1d00).await;
            if case == 0 {
                peer.write_all(&response(3, 7, -704, &[])).await.unwrap();
                closed(&mut peer).await;
                return;
            }
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            let good = full_sqlca(0);
            let bad = full_sqlca(-302);
            let bytes = match case {
                1 => response(4, 7, -204, &[(0x380d, &[])]),
                2 => response(4, 7, 301, &[(0x380d, &[])]),
                3 => response(4, 0, 0, &[(0x380d, &[]), (0x3807, &good), (0x3807, &bad)]),
                4 => response(4, 0, 0, &[(0x380d, &[]), (0x3807, &[0])]),
                5 => response(4, 0, 0, &[(0x380d, &[]), (0x380b, &[])]),
                6 => response(4, 0, 0, &[(0x380c, &[])]),
                7 => response(4, 0, 0, &[(0x380d, &[]), (0x380d, &[])]),
                8 => response(4, 0, 0, &[(0x380d, &[]), (0x3807, &good), (0x7ffe, &[])]),
                _ => response(4, 0, 0, &[(0x380d, &[]), (0x3807, &good), (0x380e, &[])]),
            };
            peer.write_all(&bytes).await.unwrap();
            closed(&mut peer).await;
        });
        let (input, _) = sql("VALUES 1", TextMode::Short);
        let failure = database
            .prepare(input, StatementKind::Query, deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.connection_state(), ConversationState::Closed);
        assert_eq!(failure.completed_exchanges(), u32::from(case != 0));
        assert_eq!(failure.delivery(), crate::client::Delivery::ReplyReceived);
        assert!(failure.diagnostics().is_some());
        if case >= 8 {
            assert_eq!(
                failure.cause(),
                DatabaseFailureCause::Local(Kind::UnsupportedCapability)
            );
            let diagnostics = failure.diagnostics().unwrap();
            assert!(
                matches!(diagnostics.record(0), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(0))
            );
            let unexpected = if case == 8 { 0x7ffe } else { 0x380e };
            assert!(
                diagnostics
                    .envelope()
                    .parameters()
                    .any(|parameter| parameter.code_point() == unexpected)
            );
        }
        if case <= 1 {
            assert_eq!(failure.cause(), DatabaseFailureCause::SqlRejected);
            assert_eq!(failure.completion(), BusinessCompletion::Rejected);
        } else {
            assert_eq!(failure.completion(), BusinessCompletion::Unknown);
        }
        let (input, _) = sql("VALUES 1", TextMode::Short);
        assert_eq!(
            database
                .prepare(input, StatementKind::Query, deadline())
                .await
                .unwrap_err()
                .cause(),
            DatabaseFailureCause::Local(Kind::Closed)
        );
        task.await.unwrap();
    }
}

#[tokio::test]
async fn local_preencode_failure_reclaims_reserved_slot_before_ready_and_id_reuse() {
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::FrameBytes, 256);
    settings.set(Resource::Statements, 1);
    let options = DatabaseOptions::new(
        1208,
        DatabaseLimits::new(settings).unwrap(),
        crate::database::attributes::CommitmentControl::ReadCommitted,
    )
    .unwrap();
    let (mut database, mut peer) = opened_database(options, 0x0007_0500).await;
    let task = tokio::spawn(async move {
        let create = request(&mut peer, 3, 0x1d00).await;
        assert_eq!(&create[28..32], &[0, 1, 0, 1]);
        peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
        request(&mut peer, 4, 0x1803).await;
        peer.write_all(&response(4, 0, 0, &[(0x380d, &[])]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let long = format!("VALUES 1{}", " ".repeat(188));
    let (input, source) = sql(&long, TextMode::Short);
    let failure = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap_err();
    assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Limit));
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    assert_eq!(failure.cleanup().remote(), RemoteCleanup::NotAttempted);
    assert!(!failure.cleanup().local_closed());
    assert_eq!(source.used().unwrap(), (LEDGER_BYTES, 0));
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let token = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap();
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let limit = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap_err();
    assert_eq!(limit.connection_state(), ConversationState::Ready);
    assert_eq!(limit.cause(), DatabaseFailureCause::Local(Kind::Limit));
    assert!(database.statement_metadata(&token).unwrap().is_some());
    drop(database);
    task.await.unwrap();
}

#[tokio::test]
async fn metadata_borrow_rejects_foreign_and_stale_tokens_without_wire_activity() {
    let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
    let (other, mut other_peer) = opened_database(options(), 0x0007_0500).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 3, 0x1d00).await;
        peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
        request(&mut peer, 4, 0x1803).await;
        peer.write_all(&response(4, 0, 0, &[(0x380d, &[])]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let other_task = tokio::spawn(async move {
        closed(&mut other_peer).await;
    });
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let token = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap();
    assert_eq!(
        other.statement_metadata(&token).unwrap_err().kind(),
        Kind::WrongOwner
    );
    assert_eq!(
        other.statement_diagnostics(&token).unwrap_err().kind(),
        Kind::WrongOwner
    );
    {
        let mut lease = database.registry.counters.control.lease().unwrap();
        let mut operation = lease.operation(&mut database.session).unwrap();
        database
            .registry
            .resources
            .invalidate_statement(&token, &mut operation)
            .unwrap();
    }
    assert_eq!(
        database.statement_metadata(&token).unwrap_err().kind(),
        Kind::StaleResource
    );
    drop(database);
    drop(other);
    task.await.unwrap();
    other_task.await.unwrap();
}

#[tokio::test]
async fn extended_text_version_gate_is_a_local_ready_refusal_before_named_rpb() {
    let (mut database, mut peer) = opened_database(options(), 0x0005_0300).await;
    let task = tokio::spawn(async move {
        closed(&mut peer).await;
    });
    let (input, source) = sql("VALUES 1", TextMode::Extended);
    let failure = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Local(Kind::UnsupportedCapability)
    );
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    assert_eq!(source.used().unwrap(), (LEDGER_BYTES, 0));
    for code in [0, 6] {
        assert_eq!(
            StatementKind::from_wire(code).unwrap_err().kind(),
            Kind::UnsupportedCapability
        );
    }
    drop(database);
    task.await.unwrap();
}

#[tokio::test]
async fn rle_policy_applies_to_both_prepare_requests_and_reply_metadata_shares_one_backing() {
    let (mut database, mut peer) = opened_database(
        options().with_compression(CompressionMode::Rle),
        0x0007_0500,
    )
    .await;
    let task = tokio::spawn(async move {
        for (correlation, function) in [(3, 0x1d00), (4, 0x1803)] {
            let bytes = request(&mut peer, correlation, function).await;
            assert_eq!(
                u32::from_be_bytes(bytes[20..24].try_into().unwrap()) & 0x000c_0000,
                0x0004_0000
            );
            let bytes = if correlation == 4 {
                let warning = full_sqlca(1);
                let plain = response(correlation, 0, 0, &[(0x380d, &[]), (0x3807, &warning)]);
                let literal = &plain[40..];
                assert!(!literal.contains(&0x1b));
                let mut encoded = plain[..40].to_vec();
                encoded[24..28].copy_from_slice(&0x8000_0000u32.to_be_bytes());
                encoded.extend_from_slice(&((literal.len() + 10) as u32).to_be_bytes());
                encoded.extend_from_slice(&0x3832u16.to_be_bytes());
                encoded.extend_from_slice(&(literal.len() as u32).to_be_bytes());
                encoded.extend_from_slice(literal);
                let length = encoded.len() as u32;
                encoded[..4].copy_from_slice(&length.to_be_bytes());
                encoded
            } else {
                response(correlation, 0, 0, &[])
            };
            peer.write_all(&bytes).await.unwrap();
        }
        closed(&mut peer).await;
    });
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let token = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap();
    let metadata = database.statement_metadata(&token).unwrap().unwrap();
    let diagnostics = database.statement_diagnostics(&token).unwrap().unwrap();
    assert_ne!(
        metadata.envelope().raw().len(),
        metadata.envelope().logical_raw().len()
    );
    assert_eq!(
        metadata.envelope().logical_raw().expose().as_ptr(),
        diagnostics.envelope().logical_raw().expose().as_ptr()
    );
    drop(database);
    task.await.unwrap();
}

#[tokio::test]
async fn actual_known_reply_family_is_preserved_independently_of_requested_family() {
    for (marker_cp, column_cp, shape) in [
        (0x3808, 0x3805, FormatShape::Original),
        (0x380d, 0x380c, FormatShape::Extended),
        (0x3813, 0x3812, FormatShape::Super),
    ] {
        for requested_super in [false, true] {
            let options = if requested_super {
                options().with_extended_formats(ExtendedFormats::SuperExtended)
            } else {
                options()
            };
            let (mut database, mut peer) = opened_database(options, 0x0007_0500).await;
            let task = tokio::spawn(async move {
                request(&mut peer, 3, 0x1d00).await;
                peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
                request(&mut peer, 4, 0x1803).await;
                peer.write_all(&response(4, 0, 0, &[(column_cp, &[]), (marker_cp, &[])]))
                    .await
                    .unwrap();
                closed(&mut peer).await;
            });
            let (input, _) = sql("VALUES 1", TextMode::Short);
            let token = database
                .prepare(input, StatementKind::Query, deadline())
                .await
                .unwrap();
            let metadata = database.statement_metadata(&token).unwrap().unwrap();
            assert!(
                matches!(metadata.record(0), Some(MetadataRecordRef::NoData { shape: actual, role: DescriptorRole::Columns, .. }) if actual == shape)
            );
            assert!(
                matches!(metadata.record(1), Some(MetadataRecordRef::NoData { shape: actual, role: DescriptorRole::Markers, .. }) if actual == shape)
            );
            drop(database);
            task.await.unwrap();
        }
    }
}

#[tokio::test]
async fn prepare_uses_one_absolute_deadline_and_last_request_delivery_after_create_success() {
    let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 3, 0x1d00).await;
        tokio::time::sleep(Duration::from_millis(70)).await;
        peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
        request(&mut peer, 4, 0x1803).await;
        closed(&mut peer).await;
    });
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let started = tokio::time::Instant::now();
    let failure = database
        .prepare(
            input,
            StatementKind::Query,
            Deadline::after(Duration::from_millis(130)).unwrap(),
        )
        .await
        .unwrap_err();
    assert!(started.elapsed() < Duration::from_millis(190));
    assert_eq!(failure.stage(), DatabaseStage::Prepare);
    assert_eq!(failure.delivery(), crate::client::Delivery::PossiblySent);
    assert_eq!(failure.completed_exchanges(), 1);
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Transport(crate::client::ClientErrorKind::Timeout)
    );
    task.await.unwrap();
}

#[tokio::test]
async fn cancelled_prepare_cannot_reuse_the_socket_or_unknown_resource() {
    let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 3, 0x1d00).await;
        peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
        request(&mut peer, 4, 0x1803).await;
        peer.write_all(&[0, 0]).await.unwrap();
        closed(&mut peer).await;
    });
    let (input, _) = sql("VALUES 1", TextMode::Short);
    assert!(
        tokio::time::timeout(
            Duration::from_millis(40),
            database.prepare(input, StatementKind::Query, deadline())
        )
        .await
        .is_err()
    );
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let failure = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap_err();
    assert_eq!(failure.connection_state(), ConversationState::Closed);
    assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Closed));
    task.await.unwrap();
}

#[tokio::test]
async fn named_rpb_and_prepare_share_one_registry_operation_work_budget() {
    fn policy(work: Option<u64>) -> DatabaseOptions {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::Statements, 1);
        settings.set(Resource::Results, 1);
        settings.set(Resource::ExecutionResults, 1);
        if let Some(work) = work {
            settings.set(Resource::OperationWork, work);
        }
        DatabaseOptions::new(
            1208,
            DatabaseLimits::new(settings).unwrap(),
            crate::database::attributes::CommitmentControl::ReadCommitted,
        )
        .unwrap()
    }
    async fn run(
        policy: DatabaseOptions,
    ) -> (
        Database,
        std::result::Result<StatementToken, DatabaseFailure>,
        tokio::task::JoinHandle<()>,
        u64,
    ) {
        let (mut database, mut peer) = opened_database(policy, 0x0007_0500).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 3, 0x1d00).await;
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            // Keep prepare measurably larger than open while the bounded reply still fits 8192 bytes.
            let markers = extended_fields(64);
            let warning = full_sqlca(12);
            peer.write_all(&response(
                4,
                0,
                0,
                &[(0x380d, &markers), (0x3807, &warning)],
            ))
            .await
            .unwrap();
            closed(&mut peer).await;
        });
        let before = database.session.used();
        let (input, _) = sql("VALUES 1", TextMode::Short);
        let result = database
            .prepare(input, StatementKind::Query, deadline())
            .await;
        (database, result, task, before)
    }
    let (database, result, peer, before) = run(policy(None)).await;
    result.unwrap();
    let total = database.session.used() - before;
    assert!(total > before);
    drop(database);
    peer.await.unwrap();
    let (database, result, peer, _) = run(policy(Some(total - 1))).await;
    let failure = result.unwrap_err();
    assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Limit));
    assert_eq!(failure.connection_state(), ConversationState::Closed);
    assert_eq!(failure.completed_exchanges(), 1);
    assert_eq!(failure.stage(), DatabaseStage::Prepare);
    let diagnostics = failure
        .diagnostics()
        .expect("fully parsed reply survives the final admission limit");
    assert!(
        matches!(diagnostics.record(0), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(12))
    );
    drop(database);
    peer.await.unwrap();
}

#[tokio::test]
async fn partial_rpb_write_is_unknown_and_never_retried_on_the_same_database() {
    use tokio::io::AsyncReadExt;
    let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
    database.framed.test_stall_write_after(8);
    let task = tokio::spawn(async move {
        let mut prefix = [0; 8];
        peer.read_exact(&mut prefix).await.unwrap();
        closed(&mut peer).await;
    });
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let failure = database
        .prepare(
            input,
            StatementKind::Query,
            Deadline::after(Duration::from_millis(40)).unwrap(),
        )
        .await
        .unwrap_err();
    assert_eq!(failure.stage(), DatabaseStage::CreateRpb);
    assert_eq!(failure.delivery(), crate::client::Delivery::PossiblySent);
    assert_eq!(failure.completed_exchanges(), 0);
    assert_eq!(failure.completion(), BusinessCompletion::Unknown);
    let (input, _) = sql("VALUES 1", TextMode::Short);
    assert_eq!(
        database
            .prepare(input, StatementKind::Query, deadline())
            .await
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::Closed)
    );
    task.await.unwrap();
}

#[tokio::test]
async fn prepare_positive_warning_requires_full_nonnegative_sqlca_and_complete_metadata() {
    for case in 0..7 {
        let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 3, 0x1d00).await;
            let zero = full_sqlca(0);
            let positive = full_sqlca(12);
            let negative = full_sqlca(-302);
            if case == 6 {
                // RPB create retains its stricter class0/RC0 acceptance table.
                peer.write_all(&response(3, 7, 4242, &[(0x3807, &zero)]))
                    .await
                    .unwrap();
                closed(&mut peer).await;
                return;
            }
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            let bytes = match case {
                0 => response(
                    4,
                    7,
                    4242,
                    &[(0x380d, &[]), (0x3807, &zero), (0x3807, &positive)],
                ),
                1 => response(4, 7, 4242, &[(0x380d, &[])]),
                2 => response(4, 7, 4242, &[(0x380d, &[]), (0x3807, &[])]),
                3 => response(4, 7, 4242, &[(0x380d, &[]), (0x3807, &[0])]),
                4 => response(
                    4,
                    7,
                    4242,
                    &[(0x380d, &[]), (0x3807, &zero), (0x3807, &negative)],
                ),
                _ => response(4, 7, 4242, &[(0x380c, &[]), (0x3807, &zero)]),
            };
            peer.write_all(&bytes).await.unwrap();
            if case == 0 {
                request(&mut peer, 5, 0x1d00).await;
                peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
                request(&mut peer, 6, 0x1803).await;
                peer.write_all(&response(6, 0, 0, &[(0x380d, &[])]))
                    .await
                    .unwrap();
            }
            closed(&mut peer).await;
        });
        let (input, _) = sql("VALUES 1", TextMode::Short);
        let result = database
            .prepare(input, StatementKind::Query, deadline())
            .await;
        if case == 0 {
            let token = result.unwrap();
            let diagnostics = database.statement_diagnostics(&token).unwrap().unwrap();
            assert_eq!(diagnostics.error_class(), 7);
            assert_eq!(diagnostics.return_code(), 4242);
            assert_eq!(diagnostics.record_count(), 2);
            assert!(
                matches!(diagnostics.record(0), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(0))
            );
            assert!(
                matches!(diagnostics.record(1), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(12))
            );
            let (input, _) = sql("VALUES 1", TextMode::Short);
            database
                .prepare(input, StatementKind::Change, deadline())
                .await
                .unwrap();
            assert_eq!(
                database
                    .statement_diagnostics(&token)
                    .unwrap()
                    .unwrap()
                    .return_code(),
                4242
            );
        } else {
            let failure = result.unwrap_err();
            assert_eq!(failure.connection_state(), ConversationState::Closed);
            assert_eq!(failure.completion(), BusinessCompletion::Unknown);
            assert_eq!(failure.completed_exchanges(), u32::from(case != 6));
            let diagnostics = failure.diagnostics().unwrap();
            assert_eq!(diagnostics.error_class(), 7);
            assert_eq!(diagnostics.return_code(), 4242);
            if case == 4 {
                assert_eq!(diagnostics.record_count(), 2);
                assert!(
                    matches!(diagnostics.record(1), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(-302))
                );
            }
        }
        drop(database);
        task.await.unwrap();
    }
}

#[tokio::test]
async fn extended_text_gate_uses_final_server_vrm_independently_of_authentication_vrm() {
    for (authenticated, final_version, accepted) in [
        (0x0007_0500, "V5R3M00005", false),
        (0x0005_0300, "V5R4M00005", true),
    ] {
        let (mut database, mut peer) =
            opened_database_versions(options(), authenticated, final_version).await;
        let task = tokio::spawn(async move {
            if accepted {
                request(&mut peer, 3, 0x1d00).await;
                peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
                let prepare = request(&mut peer, 4, 0x1803).await;
                assert_eq!(cp_values(&prepare)[0].0, 0x3831);
                peer.write_all(&response(4, 0, 0, &[(0x380d, &[])]))
                    .await
                    .unwrap();
            }
            closed(&mut peer).await;
        });
        assert_eq!(database.authenticated_version(), authenticated);
        let (input, source) = sql("VALUES 1", TextMode::Extended);
        let result = database
            .prepare(input, StatementKind::Query, deadline())
            .await;
        if accepted {
            let token = result.unwrap();
            assert!(database.statement_metadata(&token).unwrap().is_some());
        } else {
            let failure = result.unwrap_err();
            assert_eq!(
                failure.cause(),
                DatabaseFailureCause::Local(Kind::UnsupportedCapability)
            );
            assert_eq!(failure.connection_state(), ConversationState::Ready);
            assert_eq!(failure.delivery(), crate::client::Delivery::NotSent);
            assert!(!failure.cleanup().local_closed());
        }
        assert_eq!(source.used().unwrap(), (LEDGER_BYTES, 0));
        drop(database);
        task.await.unwrap();
    }
}

#[tokio::test]
async fn actual_begin_not_sent_closes_and_never_reclaims_or_retries_unknown_create() {
    let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
    database.framed.test_set_next_correlation(u32::MAX);
    let task = tokio::spawn(async move {
        closed(&mut peer).await;
    });
    let (input, _) = sql("VALUES 1", TextMode::Short);
    let failure = database
        .prepare(input, StatementKind::Query, deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Transport(crate::client::ClientErrorKind::Limit)
    );
    assert_eq!(failure.delivery(), crate::client::Delivery::NotSent);
    assert_eq!(failure.stage(), DatabaseStage::CreateRpb);
    assert_eq!(failure.connection_state(), ConversationState::Closed);
    assert_eq!(failure.completion(), BusinessCompletion::NotStarted);
    assert_eq!(failure.cleanup().remote(), RemoteCleanup::Unknown);
    let (input, _) = sql("VALUES 1", TextMode::Short);
    assert_eq!(
        database
            .prepare(input, StatementKind::Query, deadline())
            .await
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::Closed)
    );
    task.await.unwrap();
}
