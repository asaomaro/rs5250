//! Public pure-wire contracts using synthetic numeric frames only.
use serde_json::Value;
use std::error::Error as _;
use ts5250_hostserver::{
    error::{Error, ErrorKind},
    limits::WireLimits,
    secret::SecretBytes,
    wire::{FrameView, Header, HeaderFields, encode_frame},
};

fn fields() -> HeaderFields {
    HeaderFields {
        attributes: 0x1234,
        server_id: 0xe009,
        instance: 0x12345678,
        correlation: 0x90abcdef,
        request_id: 0x7003,
    }
}
fn err<T>(value: Result<T, Error>, kind: ErrorKind) {
    match value {
        Err(error) => assert_eq!(error.kind(), kind),
        Ok(_) => panic!("invalid wire accepted"),
    }
}
fn body_frame(template_length: u16, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![
        0, 0, 0, 0, 0, 0, 224, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 112, 3,
    ];
    bytes.extend_from_slice(body);
    let length = u32::try_from(bytes.len()).unwrap();
    bytes[..4].copy_from_slice(&length.to_be_bytes());
    bytes[16..18].copy_from_slice(&template_length.to_be_bytes());
    bytes
}

#[test]
fn explicit_numeric_header_template_and_parameters_borrow_the_original_frame() {
    let bytes = [
        0, 0, 0, 37, 18, 52, 224, 9, 18, 52, 86, 120, 144, 171, 205, 239, 0, 3, 112, 3, 91, 92, 93,
        0, 0, 0, 8, 17, 3, 201, 202, 0, 0, 0, 6, 255, 255,
    ];
    let view = FrameView::parse_exact(&bytes, WireLimits::default()).unwrap();
    let header = view.header();
    assert_eq!(header.total_length(), 37);
    assert_eq!(header.attributes(), 0x1234);
    assert_eq!(header.server_id(), 0xe009);
    assert_eq!(header.instance(), 0x12345678);
    assert_eq!(header.correlation(), 0x90abcdef);
    assert_eq!(header.template_length(), 3);
    assert_eq!(header.request_id(), 0x7003);
    assert!(view.expose_template() == [91, 92, 93]);
    let mut parameters = view.parameters().unwrap();
    assert_eq!(parameters.len(), 2);
    let first = parameters.next().unwrap();
    assert_eq!((first.code_point(), first.data_offset()), (0x1103, 29));
    assert!(first.expose_data() == [201, 202]);
    assert!(std::ptr::eq(
        first.expose_data().as_ptr(),
        bytes[29..].as_ptr()
    ));
    let last = parameters.next().unwrap();
    assert_eq!((last.code_point(), last.data_offset()), (0xffff, 37));
    assert!(last.expose_data().is_empty());
    assert_eq!(parameters.len(), 0);
    assert!(parameters.next().is_none() && parameters.next().is_none());
    let encoded = encode_frame(
        fields(),
        &[91, 92, 93],
        &[(0x1103, &[201, 202]), (0xffff, &[])],
        WireLimits::default(),
    )
    .unwrap();
    assert!(encoded.expose() == bytes);
}

#[test]
fn prefix_preflight_and_exact_frame_reject_all_cuts_trailing_and_bad_template() {
    let bytes = body_frame(2, &[1, 2, 0, 0, 0, 6, 17, 3]);
    assert_eq!(
        Header::decode_prefix(&bytes[..20], WireLimits::default())
            .unwrap()
            .total_length(),
        28
    );
    for cut in 0..20 {
        err(
            Header::decode_prefix(&bytes[..cut], WireLimits::default()),
            ErrorKind::Truncated,
        );
    }
    for cut in 20..bytes.len() {
        err(
            FrameView::parse_exact(&bytes[..cut], WireLimits::default()),
            ErrorKind::Truncated,
        );
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    err(
        FrameView::parse_exact(&trailing, WireLimits::default()),
        ErrorKind::TrailingData,
    );
    let mut short = bytes.clone();
    short[..4].copy_from_slice(&19u32.to_be_bytes());
    err(
        Header::decode_prefix(&short, WireLimits::default()),
        ErrorKind::InvalidLength,
    );
    let mut template = bytes.clone();
    template[16..18].copy_from_slice(&9u16.to_be_bytes());
    err(
        Header::decode_prefix(&template, WireLimits::default()),
        ErrorKind::InvalidLength,
    );
    let mut huge = bytes;
    huge[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    err(
        Header::decode_prefix(&huge[..20], WireLimits::default()),
        ErrorKind::FrameLimit,
    );
}

#[test]
fn parameter_region_is_fully_checked_before_a_valid_first_entry_can_escape() {
    for length in 0u32..6 {
        let mut body = length.to_be_bytes().to_vec();
        body.extend_from_slice(&[17, 3]);
        let bytes = body_frame(0, &body);
        err(
            FrameView::parse_exact(&bytes, WireLimits::default())
                .unwrap()
                .parameters(),
            ErrorKind::InvalidLength,
        );
    }
    for cut in 1..9 {
        let mut body = vec![0, 0, 0, 6, 17, 1];
        body.extend_from_slice(&[0, 0, 0, 9, 17, 2, 9, 8, 7][..cut]);
        let bytes = body_frame(0, &body);
        err(
            FrameView::parse_exact(&bytes, WireLimits::default())
                .unwrap()
                .parameters(),
            ErrorKind::Truncated,
        );
    }
    let bytes = body_frame(0, &[255, 255, 255, 255, 17, 1]);
    err(
        FrameView::parse_exact(&bytes, WireLimits::default())
            .unwrap()
            .parameters(),
        ErrorKind::Truncated,
    );
}

#[test]
fn frame_and_parameter_limits_keep_zero_exact_and_plus_one_distinct() {
    let bytes = body_frame(0, &[0, 0, 0, 6, 17, 1, 0, 0, 0, 6, 17, 1]);
    let exact = WireLimits::new(32, 2, 0).unwrap();
    assert_eq!(
        FrameView::parse_exact(&bytes, exact)
            .unwrap()
            .parameters()
            .unwrap()
            .len(),
        2
    );
    err(
        FrameView::parse_exact(&bytes, WireLimits::new(31, 2, 0).unwrap()),
        ErrorKind::FrameLimit,
    );
    err(
        FrameView::parse_exact(&bytes, WireLimits::new(32, 1, 0).unwrap())
            .unwrap()
            .parameters(),
        ErrorKind::ParameterLimit,
    );
    let empty = body_frame(0, &[]);
    assert_eq!(
        FrameView::parse_exact(&empty, WireLimits::new(20, 0, 0).unwrap())
            .unwrap()
            .parameters()
            .unwrap()
            .len(),
        0
    );
    err(
        FrameView::parse_exact(&bytes, WireLimits::new(32, 0, 0).unwrap())
            .unwrap()
            .parameters(),
        ErrorKind::ParameterLimit,
    );
    assert!(encode_frame(fields(), &[], &[], WireLimits::new(20, 0, 0).unwrap()).is_ok());
    assert!(encode_frame(fields(), &[], &[(17, &[]), (17, &[])], exact).is_ok());
    err(
        encode_frame(
            fields(),
            &[],
            &[(17, &[]), (17, &[])],
            WireLimits::new(32, 1, 0).unwrap(),
        ),
        ErrorKind::ParameterLimit,
    );
    err(
        encode_frame(
            fields(),
            &[],
            &[(17, &[]), (17, &[])],
            WireLimits::new(31, 2, 0).unwrap(),
        ),
        ErrorKind::FrameLimit,
    );
}

#[test]
fn limits_validate_representable_domain_and_encoder_checks_template_width() {
    for size in [0, 19] {
        err(WireLimits::new(size, 0, 0), ErrorKind::InvalidLimit);
    }
    let limits = WireLimits::default();
    assert_eq!(
        (
            limits.max_frame_bytes(),
            limits.max_parameters(),
            limits.max_diagnostics()
        ),
        (32 * 1024 * 1024, 4096, 64)
    );
    assert_eq!(WireLimits::new(20, 0, 0).unwrap().max_diagnostics(), 0);
    assert!(WireLimits::new(u32::MAX as usize, u16::MAX, u16::MAX).is_ok());
    if let Some(size) = (u32::MAX as usize).checked_add(1) {
        err(WireLimits::new(size, 1, 1), ErrorKind::InvalidLimit);
    }
    let template = vec![0; 65535];
    let exact = WireLimits::new(65555, 0, 0).unwrap();
    let encoded = encode_frame(fields(), &template, &[], exact).unwrap();
    assert_eq!(
        FrameView::parse_exact(encoded.expose(), exact)
            .unwrap()
            .header()
            .template_length(),
        65535
    );
    let too_wide = vec![0; 65536];
    err(
        encode_frame(fields(), &too_wide, &[], limits),
        ErrorKind::InvalidLength,
    );
    err(
        encode_frame(fields(), &[0], &[], WireLimits::new(20, 0, 0).unwrap()),
        ErrorKind::FrameLimit,
    );
}

#[test]
fn secret_clear_and_all_implicit_formatting_keep_payload_out_of_diagnostics() {
    let sentinel = b"SYNTHETIC_PRIVATE_CANARY";
    let mut secret = SecretBytes::new(sentinel.to_vec());
    assert_eq!(secret.len(), sentinel.len());
    assert!(secret.expose() == sentinel);
    assert_eq!(format!("{secret:?}"), "SecretBytes { redacted }");
    assert_eq!(format!("{secret}"), "SecretBytes { redacted }");
    secret.clear();
    secret.clear();
    assert!(secret.is_empty() && secret.expose().is_empty());
    let encoded = encode_frame(
        fields(),
        sentinel,
        &[(0x7777, sentinel)],
        WireLimits::default(),
    )
    .unwrap();
    let view = FrameView::parse_exact(encoded.expose(), WireLimits::default()).unwrap();
    let parameter = view.parameters().unwrap().next().unwrap();
    for printed in [
        format!("{view:?}"),
        format!("{parameter:?}"),
        format!("{:?}", view.parameters().unwrap()),
    ] {
        assert!(!printed.contains(std::str::from_utf8(sentinel).unwrap()));
        assert!(!printed.contains("83, 89, 78"));
    }
}

#[test]
fn malformed_secret_input_returns_fixed_classification_without_payload_or_cause() {
    let sentinel = b"SYNTHETIC_ERROR_CANARY";
    let mut body = vec![0, 0, 0, 5, 17, 3];
    body.extend_from_slice(sentinel);
    let bytes = body_frame(0, &body);
    let view = FrameView::parse_exact(&bytes, WireLimits::default()).unwrap();
    let malformed = view.parameters().expect_err("invalid LL must be rejected");
    let limited = FrameView::parse_exact(&bytes, WireLimits::new(20, 0, 0).unwrap())
        .expect_err("frame limit must be enforced before body inspection");
    for (error, kind, code) in [
        (malformed, ErrorKind::InvalidLength, "invalid_length"),
        (limited, ErrorKind::FrameLimit, "frame_limit"),
    ] {
        assert_eq!(error.kind(), kind);
        assert_eq!(error.kind().code(), code);
        assert_eq!(format!("{error}"), code);
        assert_eq!(format!("{error:?}"), code);
        assert!(error.source().is_none());
    }
}

fn numeric_bytes(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
        .collect()
}
/// Numeric indexing supplies expected metadata independently of the production decoder/encoder.
fn inspect_numeric(bytes: &[u8]) {
    for cut in 0..bytes.len() {
        err(
            FrameView::parse_exact(&bytes[..cut], WireLimits::default()),
            ErrorKind::Truncated,
        );
    }
    let view = FrameView::parse_exact(bytes, WireLimits::default()).unwrap();
    let header = view.header();
    assert_eq!(
        header.total_length(),
        u32::from_be_bytes(bytes[..4].try_into().unwrap())
    );
    assert_eq!(
        header.attributes(),
        u16::from_be_bytes(bytes[4..6].try_into().unwrap())
    );
    assert_eq!(
        header.server_id(),
        u16::from_be_bytes(bytes[6..8].try_into().unwrap())
    );
    assert_eq!(
        header.instance(),
        u32::from_be_bytes(bytes[8..12].try_into().unwrap())
    );
    assert_eq!(
        header.correlation(),
        u32::from_be_bytes(bytes[12..16].try_into().unwrap())
    );
    assert_eq!(
        header.request_id(),
        u16::from_be_bytes(bytes[18..20].try_into().unwrap())
    );
    let template_length = usize::from(u16::from_be_bytes(bytes[16..18].try_into().unwrap()));
    assert_eq!(usize::from(header.template_length()), template_length);
    assert!(view.expose_template() == &bytes[20..20 + template_length]);
    let mut offset = 20 + template_length;
    let mut inputs = Vec::new();
    for parameter in view.parameters().unwrap() {
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let cp = u16::from_be_bytes(bytes[offset + 4..offset + 6].try_into().unwrap());
        assert_eq!(parameter.code_point(), cp);
        assert_eq!(parameter.data_offset(), offset + 6);
        assert!(parameter.expose_data() == &bytes[offset + 6..offset + length]);
        inputs.push((cp, &bytes[offset + 6..offset + length]));
        offset += length;
    }
    assert_eq!(offset, bytes.len());
    let fields = HeaderFields {
        attributes: header.attributes(),
        server_id: header.server_id(),
        instance: header.instance(),
        correlation: header.correlation(),
        request_id: header.request_id(),
    };
    let encoded = encode_frame(
        fields,
        &bytes[20..20 + template_length],
        &inputs,
        WireLimits::default(),
    )
    .unwrap();
    assert!(encoded.expose() == bytes);
}

#[test]
fn all_source_numeric_frames_preserve_template_unknown_and_duplicate_entries() {
    for (json, key, count) in [
        (include_str!("data/acs-common-messages.json"), "bytes", 42),
        (include_str!("data/acs-more-messages.json"), "frame", 11),
        (include_str!("data/acs-attribute-replies.json"), "frame", 6),
    ] {
        let rows: Value = serde_json::from_str(json).unwrap();
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), count);
        for row in rows {
            inspect_numeric(&numeric_bytes(&row[key]));
        }
    }
}
