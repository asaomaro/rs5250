use super::*;

#[test]
fn physical_dss_metadata_matches_the_acs_chained_request_and_bootstrap() {
    let write = [0, 22, 0xd0, 0x51, 0, 2];
    assert_eq!(
        DssHeader::encode(DssKind::Request, 2, 16, true).unwrap(),
        write
    );
    let header = DssHeader::parse(write).unwrap();
    assert_eq!(header.kind(), DssKind::Request);
    assert_eq!(header.correlation(), 2);
    assert!(header.is_chained());
    assert!(header.has_same_correlation());
    assert_eq!(header.segment().wire_bytes(), 22);
    assert_eq!(header.segment().body_bytes(), 16);
    assert!(!header.segment().continued());

    let attrs = DssHeader::parse([0, 138, 0xd0, 3, 0, 0]).unwrap();
    assert_eq!(attrs.kind(), DssKind::Object);
    assert_eq!(attrs.correlation(), 0);
    assert_eq!(attrs.segment().body_bytes(), 132);
    let ready = DssHeader::parse([0, 21, 0xd0, 2, 0, 0]).unwrap();
    assert_eq!(ready.kind(), DssKind::Reply);
    assert!(!ready.is_chained());
    assert!(!ready.has_same_correlation());

    assert_eq!(
        DssHeader::encode(DssKind::Object, 0x7fff, 32_761, false).unwrap(),
        [0x7f, 0xff, 0xd0, 3, 0x7f, 0xff]
    );
    for invalid in [32762, usize::MAX] {
        assert_eq!(
            DssHeader::encode(DssKind::Object, 1, invalid, false)
                .unwrap_err()
                .kind(),
            E::FrameLimit
        );
    }
    assert_eq!(
        DssHeader::encode(DssKind::Object, 0x8000, 4, false)
            .unwrap_err()
            .kind(),
        E::InvalidField
    );
}

#[test]
fn continuation_lengths_are_distinct_from_the_next_correlated_header() {
    let first = DssHeader::parse([0xff, 0xff, 0xd0, 0x43, 0, 9]).unwrap();
    assert!(!first.has_same_correlation());
    let mut budget = DssReplyBudget::new(9, 70_000).unwrap();
    assert_eq!(budget.next(), DssBoundary::Header);
    let first = budget.admit_header(first).unwrap();
    assert_eq!(first.wire_bytes(), 32767);
    assert_eq!(first.body_bytes(), 32761);
    assert_eq!(budget.next(), DssBoundary::Continuation);

    // ACS 70,000-byte synthetic DSS has a full middle segment then a length-only tail (F2).
    let middle = budget.admit_continuation([0xff, 0xff]).unwrap();
    assert_eq!(middle.body_bytes(), 32765);
    assert!(middle.continued());
    let end = budget.admit_continuation([0x11, 0x76]).unwrap();
    assert_eq!(end.body_bytes(), 4468);
    assert!(!end.continued());
    assert_eq!(budget.next(), DssBoundary::Header);

    let foreign = DssHeader::parse([0, 10, 0xd0, 2, 0, 10]).unwrap();
    assert_eq!(
        budget.admit_header(foreign).unwrap_err().kind(),
        E::UnexpectedReply
    );
    let next = DssHeader::parse([0, 10, 0xd0, 0x12, 0, 9]).unwrap();
    assert_eq!(budget.admit_header(next).unwrap().body_bytes(), 4);
    assert_eq!(budget.next(), DssBoundary::Complete);
    assert_eq!(
        budget.admit_header(next).unwrap_err().kind(),
        E::UnexpectedReply
    );
}

#[test]
fn invalid_segment_and_chain_prefixes_never_authorize_body_reads() {
    for bytes in [
        [0, 5, 0xd0, 2, 0, 9],
        [0x80, 1, 0xd0, 2, 0, 9],
        [0, 6, 0xe0, 2, 0, 9],
        [0, 6, 0xd0, 0x82, 0, 9],
        [0, 6, 0xd0, 0x04, 0, 9],
        [0, 6, 0xd0, 0x0a, 0, 9],
    ] {
        assert!(DssHeader::parse(bytes).is_err());
    }
    for prefix in [[0, 0], [0, 1], [0x80, 0], [0xff, 0xfe]] {
        assert_eq!(
            DssSegment::continuation(prefix).unwrap_err().kind(),
            E::InvalidLength
        );
    }
    let mut budget = DssReplyBudget::new(9, 12).unwrap();
    assert_eq!(
        budget.admit_continuation([0, 2]).unwrap_err().kind(),
        E::UnexpectedReply
    );
    for bytes in [[0, 6, 0xd0, 1, 0, 9], [0, 6, 0xd0, 2, 0, 10]] {
        let header = DssHeader::parse(bytes).unwrap();
        assert_eq!(
            budget.admit_header(header).unwrap_err().kind(),
            E::UnexpectedReply
        );
        assert_eq!(budget.next(), DssBoundary::Header);
    }
    let big = DssHeader::parse([0, 13, 0xd0, 2, 0, 9]).unwrap();
    assert_eq!(budget.admit_header(big).unwrap_err().kind(), E::FrameLimit);

    let first = DssHeader::parse([0x80, 11, 0xd0, 3, 0, 9]).unwrap();
    budget.admit_header(first).unwrap();
    assert_eq!(
        budget.admit_header(first).unwrap_err().kind(),
        E::UnexpectedReply
    );
    assert_eq!(
        budget.admit_continuation([0, 4]).unwrap_err().kind(),
        E::FrameLimit
    );
    assert_eq!(budget.next(), DssBoundary::Continuation);
    assert_eq!(budget.admit_continuation([0, 3]).unwrap().body_bytes(), 1);
    assert_eq!(budget.next(), DssBoundary::Complete);
}

#[test]
fn reply_counts_bound_empty_or_multi_segment_chains() {
    let first = DssHeader::parse([0, 6, 0xd0, 0x52, 0, 1]).unwrap();
    let mut budget = DssReplyBudget::new(1, DSS_MAX_LOGICAL_BYTES).unwrap();
    for _ in 0..16 {
        budget.admit_header(first).unwrap();
    }
    assert_eq!(
        budget.admit_header(first).unwrap_err().kind(),
        E::FrameLimit
    );

    let first = DssHeader::parse([0x80, 6, 0xd0, 0x53, 0, 1]).unwrap();
    let mut budget = DssReplyBudget::new(1, DSS_MAX_LOGICAL_BYTES).unwrap();
    for _ in 0..3 {
        budget.admit_header(first).unwrap();
        for _ in 0..19 {
            budget.admit_continuation([0xff, 0xff]).unwrap();
        }
        budget.admit_continuation([0, 2]).unwrap();
    }
    budget.admit_header(first).unwrap();
    assert_eq!(
        budget.admit_continuation([0, 2]).unwrap_err().kind(),
        E::FrameLimit
    );
}

#[test]
fn object_iteration_admits_the_complete_region_before_borrowing_any_body() {
    let source = [
        &[0, 7, 0x11, 0xa0, b'k', b'e', b'y'][..],
        &[0, 4, 0x11, 0xa1],
    ]
    .concat();
    let mut objects = DdmObjects::parse(&source, 2).unwrap();
    assert_eq!(objects.len(), 2);
    let first = objects.next().unwrap();
    assert_eq!(first.code_point(), 0x11a0);
    assert_eq!(first.expose_data(), b"key");
    assert!(!format!("{first:?}").contains("key"));
    let second = objects.next().unwrap();
    assert_eq!(second.code_point(), 0x11a1);
    assert!(second.expose_data().is_empty());
    assert!(objects.next().is_none());

    assert_eq!(
        DdmObjects::parse(&source, 1).err().unwrap().kind(),
        E::ParameterLimit
    );
    assert_eq!(
        DdmObjects::parse(&source[..source.len() - 1], 2)
            .err()
            .unwrap()
            .kind(),
        E::Truncated
    );
    assert_eq!(
        DdmObjects::parse(&[0, 3, 0x11, 0xa1], 2)
            .err()
            .unwrap()
            .kind(),
        E::InvalidLength
    );
    assert_eq!(
        DdmObjects::parse(&[0, 9, 0x11, 0xa1], 2)
            .err()
            .unwrap()
            .kind(),
        E::Truncated
    );
}

#[test]
fn extended_s38buf_has_a_checked_u32_body_length() {
    let mut bytes = vec![0x80, 8, 0xd4, 5, 0, 0, 0x7f, 0xfc];
    bytes.resize(8 + 32_764, 0x6b);
    bytes.extend_from_slice(&[0, 4, 0xd4, 2]);
    let mut objects = DdmObjects::parse(&bytes, 2).unwrap();
    let body = objects.next().unwrap();
    assert_eq!(body.code_point(), 0xd405);
    assert_eq!(body.expose_data(), &[0x6b; 32_764]);
    assert_eq!(objects.next().unwrap().code_point(), 0xd402);

    for prefix in [
        [0x80, 8, 0xd4, 2, 0, 0, 0x7f, 0xfc],
        [0x80, 8, 0xd4, 5, 0, 0, 0x7f, 0xfb],
        [0x80, 8, 0xd4, 5, 0xff, 0xff, 0xff, 0xff],
        [0x80, 7, 0xd4, 5, 0, 0, 0x7f, 0xfc],
    ] {
        assert_eq!(
            DdmObjects::parse(&prefix, 2).err().unwrap().kind(),
            E::InvalidLength
        );
    }
    assert_eq!(
        DdmObjects::parse(&bytes[..bytes.len() - 5], 2)
            .err()
            .unwrap()
            .kind(),
        E::Truncated
    );
}
