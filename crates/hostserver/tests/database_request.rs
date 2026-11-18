//! Independent literal operation bytes; no host, Java, ACS or Node is required.
use ts5250_hostserver::database::{
    error::DatabaseErrorKind as Error,
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    request::*,
};
fn context<T>(
    limits: DatabaseLimits,
    run: impl FnOnce(&RetainedLedger, &mut OperationWork<'_>) -> T,
) -> T {
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    run(&ledger, &mut work)
}
fn target() -> StatementTarget {
    StatementTarget {
        instance: 0x01020304,
        handle: WireHandle::new(0x1122),
    }
}
fn encoded(request: &StatementRequest<'_>, work: &mut OperationWork<'_>) -> Vec<u8> {
    let length = request.encoded_len(work).unwrap();
    let mut out = vec![0xcc; length + 1];
    assert_eq!(request.encode_into(&mut out, work).unwrap(), length);
    assert_eq!(out.pop(), Some(0xcc));
    out
}
fn hex(text: &str) -> Vec<u8> {
    text.split_ascii_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}
#[test]
fn prepare_literal_short_and_extended_unicode_byte_lengths() {
    context(DatabaseLimits::default(), |ledger, work| {
        let text = SqlText::new("日😀", 1208, TextMode::Short, ledger, work).unwrap();
        assert_eq!(text.expose(), &hex("04 B8 00 07 E6 97 A5 F0 9F 98 80"));
        let request = StatementRequest::prepare(target(), &text, StatementKind::Query, true, None);
        assert_eq!(
            encoded(&request, work),
            hex("00 00 00 48 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 03
            8A 80 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 03
            00 00 00 11 38 07 04 B8 00 07 E6 97 A5 F0 9F 98 80
            00 00 00 08 38 12 00 02 00 00 00 07 38 08 00")
        );
        let extended = SqlText::new("日😀", 1208, TextMode::Extended, ledger, work).unwrap();
        assert_eq!(
            extended.expose(),
            &hex("04 B8 00 00 00 07 E6 97 A5 F0 9F 98 80")
        );
        let bytes = encoded(
            &StatementRequest::prepare(target(), &extended, StatementKind::Call, false, None),
            work,
        );
        assert_eq!(&bytes[40..48], &hex("00 00 00 13 38 31 04 B8"));
        assert_eq!(&bytes[48..52], &[0, 0, 0, 7]);
    });
}
#[test]
fn exact_short_boundary_is_host_bytes_and_never_implicitly_promoted() {
    context(DatabaseLimits::default(), |ledger, work| {
        for text in ["a".repeat(65535), "日".repeat(21845)] {
            let owner = SqlText::new(&text, 1208, TextMode::Short, ledger, work).unwrap();
            assert_eq!(&owner.expose()[2..4], &[255, 255]);
        }
        let too_long = "a".repeat(65536);
        assert_eq!(
            SqlText::new(&too_long, 1208, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::InvalidLength
        );
        let owner = SqlText::new(&too_long, 1208, TextMode::Extended, ledger, work).unwrap();
        assert_eq!(&owner.expose()[2..6], &[0, 1, 0, 0]);
        let utf16 = SqlText::new("日😀", 1200, TextMode::Short, ledger, work).unwrap();
        assert_eq!(utf16.expose(), &hex("04 B0 00 06 65 E5 D8 3D DE 00"));
    });
}
#[test]
fn kind_codec_and_all_wire_handle_bits_are_explicit() {
    for value in [0, 6, 4, 65535] {
        assert_eq!(
            StatementKind::from_wire(value).unwrap_err().kind(),
            Error::UnsupportedCapability
        );
    }
    assert_eq!(StatementKind::from_wire(1).unwrap(), StatementKind::Change);
    assert_eq!(WireHandle::new(0).get(), 0);
    assert_eq!(WireHandle::new(65535).get(), 65535);
    context(DatabaseLimits::default(), |ledger, work| {
        assert_eq!(
            SqlText::new("😀", 37, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::InvalidValue
        );
        assert_eq!(
            SqlText::new("a", 65535, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::UnsupportedCcsid
        );
        // Caller classification is authoritative, including text that resembles a connection command.
        let text = SqlText::new("SET CONNECTION x", 1208, TextMode::Short, ledger, work).unwrap();
        let data = encoded(
            &StatementRequest::prepare(target(), &text, StatementKind::Change, false, None),
            work,
        );
        assert_eq!(&data[data.len() - 9..data.len() - 7], &[0, 1]);
    });
}
#[test]
fn rpb_based_on_is_cp_and_not_template_ors_and_all_operations_are_closed() {
    context(DatabaseLimits::default(), |_ledger, work| {
        for (op, id) in [
            (RpbOperation::Create, 0x00),
            (RpbOperation::CreateBasedOn(WireHandle::new(0x3344)), 0x01),
            (RpbOperation::Delete, 0x02),
            (RpbOperation::Change, 0x03),
            (RpbOperation::Reset, 0x04),
        ] {
            let data = encoded(&StatementRequest::rpb(target(), op), work);
            assert_eq!(&data[18..20], &[0x1d, id]);
            assert_eq!(&data[32..34], &[0, 0]);
            assert_eq!(&data[20..24], &[0x80, 0, 0, 0]);
            if id == 1 {
                assert_eq!(&data[40..], &hex("00 00 00 08 38 00 33 44"));
            } else {
                assert_eq!(data.len(), 40);
            }
        }
        let b = Blocking::new(7, work).unwrap();
        let open = encoded(
            &StatementRequest::open(
                target(),
                StatementKind::Query,
                OpenAttributes::ReadOnly,
                true,
                true,
                None,
            ),
            work,
        );
        assert_eq!(&open[18..24], &hex("18 04 8A 00 80 00"));
        assert_eq!(
            &open[40..],
            &hex(
                "00 00 00 07 38 09 80 00 00 00 08 38 0D 00 00 00 00 00 07 38 30 D5 00 00 00 08 38 12 00 02"
            )
        );
        let fetch = encoded(&StatementRequest::fetch(target(), b), work);
        assert_eq!(&fetch[18..24], &hex("18 0B 86 00 00 00"));
        assert_eq!(
            &fetch[40..],
            &hex("00 00 00 08 38 0E 00 00 00 00 00 0A 38 0C 00 00 00 07")
        );
        let close = encoded(&StatementRequest::close(target(), Reuse::No), work);
        assert_eq!(&close[40..], &hex("00 00 00 07 38 10 F0"));
        let delete = encoded(
            &StatementRequest::descriptor_delete(target(), WireHandle::new(0x3344)),
            work,
        );
        assert_eq!(&delete[18..20], &[0x1e, 1]);
        assert_eq!(&delete[36..38], &[0x33, 0x44]);
        assert_eq!(&delete[28..32], &[0x11, 0x22, 0x11, 0x22]);
        for (markers, id, bitmap) in [(false, 1, 0x8a000000u32), (true, 2, 0x82800000)] {
            let data = encoded(&StatementRequest::describe(target(), markers), work);
            assert_eq!(&data[18..20], &[0x18, id]);
            assert_eq!(&data[20..24], &bitmap.to_be_bytes());
            assert_eq!(data.len(), 40);
        }
        assert_eq!(
            Blocking::new(0, work).unwrap_err().kind(),
            Error::InvalidInput
        );
        assert_eq!(
            Blocking::new(u32::MAX, work).unwrap_err().kind(),
            Error::InvalidInput
        );
    });
}
#[test]
fn execute_and_call_first_result_have_distinct_literal_packets() {
    context(DatabaseLimits::default(), |_ledger, work| {
        let query = StatementRequest::open(
            target(),
            StatementKind::Query,
            OpenAttributes::ReadOnly,
            false,
            true,
            None,
        );
        assert_eq!(
            encoded(&query, work),
            hex("00 00 00 46 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 04
                 82 00 80 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 04
                 00 00 00 07 38 09 80 00 00 00 08 38 0D 00 00
                 00 00 00 07 38 30 D5 00 00 00 08 38 12 00 02")
        );

        let change = StatementRequest::execute(target(), StatementKind::Change, true);
        assert_eq!(
            encoded(&change, work),
            hex("00 00 00 3F 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 05
                 82 00 80 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 03
                 00 00 00 08 38 0D 00 00 00 00 00 07 38 30 D5
                 00 00 00 08 38 12 00 01")
        );

        let call = StatementRequest::execute(target(), StatementKind::Call, true);
        assert_eq!(
            encoded(&call, work),
            hex("00 00 00 3F 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 05
                 82 00 80 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 03
                 00 00 00 08 38 0D 00 00 00 00 00 07 38 30 D5
                 00 00 00 08 38 12 00 03")
        );
        let pre_61 = StatementRequest::execute(target(), StatementKind::Call, false);
        let mut expected = encoded(&call, work);
        expected[22] = 0;
        assert_eq!(encoded(&pre_61, work), expected);

        assert_eq!(
            encoded(&StatementRequest::open_describe(target()), work),
            hex("00 00 00 37 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 04
                 8A 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 02
                 00 00 00 07 38 09 80 00 00 00 08 38 0D 00 00")
        );
    });
}
#[test]
fn fetch_next_and_subsequent_open_match_literal_requests() {
    context(DatabaseLimits::default(), |_ledger, work| {
        let blocking = Blocking::new(7, work).unwrap();
        assert_eq!(
            encoded(&StatementRequest::fetch(target(), blocking), work),
            hex("00 00 00 3A 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 0B
                 86 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 02
                 00 00 00 08 38 0E 00 00 00 00 00 0A 38 0C 00 00 00 07")
        );

        let mut next = hex("00 00 00 37 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 04
                            8A 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 02
                            00 00 00 07 38 09 80 00 00 00 08 38 0D 00 00");
        assert_eq!(
            encoded(&StatementRequest::next_result(target(), false), work),
            next
        );
        next[22] = 0x80;
        assert_eq!(
            encoded(&StatementRequest::next_result(target(), true), work),
            next
        );
    });
}
#[test]
fn close_and_delete_requests_have_exact_ack_and_handle_fields() {
    context(DatabaseLimits::default(), |_ledger, work| {
        let mut cursor = hex("00 00 00 2F 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 18 0A
                              80 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 01
                              00 00 00 07 38 10 F0");
        assert_eq!(
            encoded(&StatementRequest::close(target(), Reuse::No), work),
            cursor
        );
        cursor[46] = 0xf2;
        assert_eq!(
            encoded(&StatementRequest::close(target(), Reuse::ResultSet), work),
            cursor
        );

        let descriptor = StatementRequest::descriptor_delete(target(), WireHandle::new(0x3344));
        assert_eq!(
            encoded(&descriptor, work),
            hex("00 00 00 28 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 1E 01
                 80 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 33 44 00 00")
        );
        assert_eq!(
            encoded(&StatementRequest::rpb(target(), RpbOperation::Delete), work),
            hex("00 00 00 28 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 1D 02
                 80 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 00")
        );
        assert_eq!(
            encoded(&StatementRequest::result_set_delete(target()), work),
            hex("00 00 00 28 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 1F 01
                 80 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 00")
        );
    });
}
#[test]
fn sqlca_transactions_cancel_have_sql_service_and_control_context() {
    context(DatabaseLimits::default(), |_ledger, work| {
        for (detail, bits) in [
            (AdditionalSqlca::State, 0x82000000u32),
            (AdditionalSqlca::FirstText, 0xe2000000),
            (AdditionalSqlca::SecondText, 0xf2000000),
        ] {
            let data = encoded(&StatementRequest::additional_sqlca(target(), detail), work);
            assert_eq!(data.len(), 40);
            assert_eq!(&data[6..8], &[0xe0, 4]);
            assert_eq!(&data[18..20], &[0x1f, 0]);
            assert_eq!(&data[20..24], &bits.to_be_bytes());
        }
        for (op, id, bitmap) in [
            (Transaction::Commit, 7, 0x82000000u32),
            (Transaction::Rollback, 8, 0x80000000),
        ] {
            let data = encoded(&StatementRequest::transaction(0, op), work);
            assert_eq!(&data[20..24], &bitmap.to_be_bytes());
            assert_eq!(&data[18..20], &[0x18, id]);
            assert_eq!(&data[28..38], &[0; 10]);
            assert_eq!(&data[40..], &hex("00 00 00 07 38 0F 00"));
        }
        let raw_job = [0xc1; 26];
        let job = CancelJob::new(37, &raw_job, work).unwrap();
        assert_eq!(job.expose(), &raw_job);
        assert_eq!(
            format!("{job:?} {job}"),
            "SQL request { redacted } SQL request { redacted }"
        );
        let data = encoded(&StatementRequest::cancel(0, &job), work);
        assert_eq!(&data[20..24], &[0x80, 0, 0, 0]);
        assert_eq!(&data[18..20], &[0x18, 0x18]);
        assert_eq!(&data[28..38], &[0; 10]);
        assert_eq!(&data[40..50], &hex("00 00 00 24 38 26 00 25 00 1A"));
        assert_eq!(&data[50..], &[0xc1; 26]);
        assert_eq!(
            CancelJob::new(37, &[0xc1; 25], work).unwrap_err().kind(),
            Error::InvalidLength
        );
        assert_eq!(
            CancelJob::new(1208, &[0xff; 26], work).unwrap_err().kind(),
            Error::InvalidValue
        );
    });
}
#[test]
fn opaque_names_keep_case_padding_and_distinct_operation_cps() {
    context(DatabaseLimits::default(), |ledger, work| {
        let name = SqlName::new(" a ", 1208, ledger, work).unwrap();
        assert_eq!(name.expose(), &hex("04 B8 00 03 20 61 20"));
        let text = SqlText::new("x", 1208, TextMode::Short, ledger, work).unwrap();
        let data = encoded(
            &StatementRequest::prepare(target(), &text, StatementKind::Query, false, Some(&name)),
            work,
        );
        assert_eq!(
            &data[data.len() - 13..],
            &hex("00 00 00 0D 38 06 04 B8 00 03 20 61 20")
        );
        let data = encoded(
            &StatementRequest::open(
                target(),
                StatementKind::Query,
                OpenAttributes::All,
                false,
                false,
                Some(&name),
            ),
            work,
        );
        assert_eq!(
            &data[data.len() - 13..],
            &hex("00 00 00 0D 38 0B 04 B8 00 03 20 61 20")
        );
    });
}
#[test]
fn owned_retention_actual_capacity_redaction_and_atomic_output() {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let text = {
        let mut session = WorkBudget::new(limits.clone());
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        SqlText::new("secret SQL", 1208, TextMode::Short, &ledger, &mut work).unwrap()
    };
    let owner_charge =
        std::mem::size_of::<SqlText>() as u64 + text.storage_capacity() as u64 + ENTRY_BYTES;
    assert_eq!(text.charge(), owner_charge);
    let expected = LEDGER_BYTES + owner_charge;
    assert_eq!(ledger.used().unwrap(), (expected, 1));
    assert!(!format!("{text:?} {text}").contains("secret"));
    context(limits, |other, work| {
        let request =
            StatementRequest::prepare(target(), &text, StatementKind::Change, false, None);
        let length = request.encoded_len(work).unwrap();
        let mut out = vec![0xa5; length - 1];
        let original = out.clone();
        assert_eq!(
            request.encode_into(&mut out, work).unwrap_err().kind(),
            Error::OutputTooSmall
        );
        assert_eq!(out, original);
        let owned = request.encode_owned(other, work).unwrap();
        assert_eq!(owned.expose(), encoded(&request, work));
        assert!(!format!("{request:?} {owned:?}").contains("secret"));
    });
    drop(text);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
}
#[test]
fn limits_work_and_failed_retention_never_leave_an_owner() {
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::SqlUtf8Bytes, 3);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        assert_eq!(
            SqlText::new("日a", 1208, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::SqlHostBytes, 3);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        assert_eq!(
            SqlText::new("😀", 1208, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 1);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        assert_eq!(
            SqlText::new("a", 1208, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        let mut out = [0xa5; 80];
        assert_eq!(
            StatementRequest::execute(target(), StatementKind::Change, false)
                .encode_into(&mut out, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(out, [0xa5; 80]);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}
#[test]
fn policy_is_rechecked_and_retention_failure_releases_partial_reservation() {
    context(DatabaseLimits::default(), |ledger, work| {
        let cap = work.limits().get(Resource::RetainedBytes);
        let occupied = ledger
            .lease((cap - LEDGER_BYTES - ENTRY_BYTES - 100) as usize, 1)
            .unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            SqlText::new(&"x".repeat(200), 1208, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        drop(occupied);
        for (reuse, value) in [
            (Reuse::No, 0xf0),
            (Reuse::Yes, 0xf1),
            (Reuse::ResultSet, 0xf2),
        ] {
            let bytes = encoded(&StatementRequest::close(target(), reuse), work);
            assert_eq!(bytes.last(), Some(&value));
        }
    });
    let blocking = context(DatabaseLimits::default(), |_ledger, work| {
        Blocking::new(100, work).unwrap()
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::ExecutionRows, 1);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        let mut out = [0xa5; 100];
        assert_eq!(
            StatementRequest::fetch(target(), blocking)
                .encode_into(&mut out, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(out, [0xa5; 100]);
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::FrameBytes, 50);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        assert_eq!(
            SqlText::new("a", 1208, TextMode::Short, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}
#[test]
fn named_rpb_create_based_and_change_keep_both_opaque_names() {
    context(DatabaseLimits::default(), |ledger, work| {
        let statement = SqlName::new(" s ", 1208, ledger, work).unwrap();
        let cursor = SqlName::new(" C ", 1208, ledger, work).unwrap();
        for (operation, id) in [
            (RpbOperation::Create, 0),
            (RpbOperation::CreateBasedOn(WireHandle::new(0x3344)), 1),
            (RpbOperation::Change, 3),
        ] {
            let request =
                StatementRequest::named_rpb(target(), operation, &statement, &cursor).unwrap();
            let data = encoded(&request, work);
            assert_eq!(&data[18..20], &[0x1d, id]);
            assert_eq!(
                &data[data.len() - 26..],
                &hex(
                    "00 00 00 0D 38 06 04 B8 00 03 20 73 20 00 00 00 0D 38 0B 04 B8 00 03 20 43 20"
                )
            );
            assert_eq!(&data[32..34], &[0, 0]);
        }
        assert!(
            StatementRequest::named_rpb(target(), RpbOperation::Delete, &statement, &cursor)
                .is_err()
        );
    });
}
#[test]
fn text_and_name_byte_dimensions_are_rechecked_under_new_policy() {
    let (text, name) = context(DatabaseLimits::default(), |ledger, work| {
        (
            SqlText::new("😀", 1200, TextMode::Short, ledger, work).unwrap(),
            SqlName::new("😀", 1200, ledger, work).unwrap(),
        )
    });
    for resource in [Resource::SqlUtf8Bytes, Resource::SqlHostBytes] {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(resource, 3);
        context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
            let mut out = [0xa5; 200];
            let prepare =
                StatementRequest::prepare(target(), &text, StatementKind::Query, false, None);
            assert_eq!(
                prepare.encode_into(&mut out, work).unwrap_err().kind(),
                Error::Limit
            );
            assert_eq!(out, [0xa5; 200]);
            let named =
                StatementRequest::named_rpb(target(), RpbOperation::Create, &name, &name).unwrap();
            assert_eq!(named.encoded_len(work).unwrap_err().kind(), Error::Limit);
        });
    }
}
