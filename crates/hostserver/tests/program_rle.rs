use serde_json::Value;
use ts5250_hostserver::program::{
    error::ErrorKind,
    limits::{Budget, ProgramLimits, Resource},
    rle::{
        compress_into, compress_owned, compressed_len, decompress_into, decompress_owned,
        decompressed_len,
    },
};

/// Parse only public synthetic notation, keeping raw buffers out of assertion diagnostics.
fn hex(value: &str) -> Vec<u8> {
    (0..value.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16).unwrap())
        .collect()
}
/// Start an independent call's normal cumulative budget.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}

#[test]
fn measured_pair_threshold_and_u16_splits_match_six_independent_targets() {
    let facts: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-wire-facts.json"
    ))
    .unwrap();
    for (i, row) in facts["observations"]["rle"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let plain = [1, 2].repeat(row["pairs"].as_u64().unwrap() as usize);
        let expected = row["compressed"].as_str().unwrap();
        let encoded = compress_owned(&plain, plain.len(), &mut budget()).unwrap();
        if expected == "/" {
            assert!(encoded.is_none(), "threshold row {i}");
        } else {
            let expected = hex(expected);
            let actual = encoded.unwrap();
            assert!(actual.expose() == expected, "compressed row {i}");
            let decoded = decompress_owned(&expected, &mut budget()).unwrap();
            assert!(decoded.expose() == plain, "decoded row {i}");
        }
    }
}

#[test]
fn measured_escape_alignment_zero_count_and_declared_hints_are_distinct() {
    let facts:Value=serde_json::from_str(include_str!("../../../.aidev/works/20261116-native-hostserver-program/01-pure-program/verification/t3-rle-edge-source.json")).unwrap();
    for (i, row) in facts["observations"]["decode"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let input = hex(row["synthetic_input"].as_str().unwrap());
        let result = decompressed_len(&input, &ProgramLimits::default());
        let mut out = [0xAA; 32];
        if row["accepted"] == true {
            let expected = hex(row["decoded"].as_str().unwrap());
            assert_eq!(result.unwrap(), expected.len(), "decode length row {i}");
            let n = decompress_into(&input, &mut out, &ProgramLimits::default()).unwrap();
            assert!(out[..n] == expected, "decode row {i}");
            assert!(out[n..].iter().all(|&v| v == 0xAA));
        } else {
            assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidCompression);
            assert!(decompress_into(&input, &mut out, &ProgramLimits::default()).is_err());
            assert!(out == [0xAA; 32]);
        }
    }
    for (i, row) in facts["observations"]["encode"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let input = hex(row["synthetic_input"].as_str().unwrap());
        let result = compress_owned(&input, input.len(), &mut budget()).unwrap();
        let expected = row["compressed"].as_str().unwrap();
        if expected == "/" {
            assert!(result.is_none(), "encode row {i}");
        } else {
            assert!(result.unwrap().expose() == hex(expected), "encode row {i}");
        }
    }
}

#[test]
fn compressed_record_length_is_not_its_declared_or_requested_output_size() {
    let facts: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-reply-facts.json"
    ))
    .unwrap();
    let input = [27, 1, 2, 0, 5];
    let mut count = 0;
    for row in facts["observations"].as_array().unwrap() {
        if row["usage"] != 22 && row["usage"] != 23 {
            continue;
        }
        count += 1;
        let output = decompress_owned(&input, &mut budget()).unwrap();
        assert_eq!(output.len(), 10);
        assert!(output.expose() == hex(row["synthetic_output"].as_str().unwrap()));
        assert_eq!(row["output_length"], 10);
    }
    assert_eq!(count, 12);
}

#[test]
fn virtual_zero_suffix_uses_logical_pair_boundaries_without_a_plain_allocation() {
    for (input, total, expected) in [
        (&[1, 2][..], 12, &[1, 2, 27, 0, 0, 0, 5][..]),
        (&[1][..], 12, &[1, 0, 27, 0, 0, 0, 5][..]),
        (&[][..], 11, &[27, 0, 0, 0, 5, 0][..]),
    ] {
        let mut out = [0xCC; 16];
        let n = compress_into(input, total, &mut out, &ProgramLimits::default())
            .unwrap()
            .unwrap();
        assert!(out[..n] == *expected);
        assert!(out[n..].iter().all(|&v| v == 0xCC));
        let plain = decompress_owned(expected, &mut budget()).unwrap();
        assert!(plain.expose()[..input.len()] == *input);
        assert!(plain.expose()[input.len()..].iter().all(|&v| v == 0));
        assert_eq!(plain.len(), total);
    }
    let facts: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-wire-facts.json"
    ))
    .unwrap();
    let mut rows = 0;
    for row in facts["observations"]["requests"].as_array().unwrap() {
        if row["case"] != 5 {
            continue;
        }
        rows += 1;
        let actual = compress_owned(&[], 1025, &mut budget()).unwrap().unwrap();
        assert!(actual.expose() == hex(row["data"].as_str().unwrap()));
    }
    assert_eq!(rows, 24);
    // No materialized 8 MiB zero buffer is needed to select a short representation.
    let size = 8 << 20;
    let n = compressed_len(&[], size, &ProgramLimits::default())
        .unwrap()
        .unwrap();
    assert!(n < 1024);
    assert_eq!(
        compressed_len(&[1, 2], 1, &ProgramLimits::default())
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidWidth
    );
}

#[test]
fn malformed_late_tokens_and_capacity_failures_never_change_output() {
    for input in [
        &[1, 2, 27][..],
        &[1, 2, 27, 1][..],
        &[1, 2, 27, 1, 2][..],
        &[1, 2, 27, 1, 2, 0][..],
    ] {
        let mut out = [0x55; 16];
        assert!(decompress_into(input, &mut out, &ProgramLimits::default()).is_err());
        assert!(out == [0x55; 16]);
    }
    let input = [27, 1, 2, 0, 5];
    let mut short = [0x55; 9];
    assert_eq!(
        decompress_into(&input, &mut short, &ProgramLimits::default())
            .unwrap_err()
            .kind(),
        ErrorKind::OutputTooSmall
    );
    assert!(short == [0x55; 9]);
    let mut exact = [0x55; 11];
    assert_eq!(
        decompress_into(&input, &mut exact, &ProgramLimits::default()).unwrap(),
        10
    );
    assert!(exact[..10] == [1, 2].repeat(5));
    assert_eq!(exact[10], 0x55);
    let mut short = [0x55; 4];
    assert_eq!(
        compress_into(&[], 10, &mut short, &ProgramLimits::default())
            .unwrap_err()
            .kind(),
        ErrorKind::OutputTooSmall
    );
    assert!(short == [0x55; 4]);
    let mut exact = [0x55; 6];
    assert_eq!(
        compress_into(&[], 10, &mut exact, &ProgramLimits::default()).unwrap(),
        Some(5)
    );
    assert!(exact[..5] == [27, 0, 0, 0, 5]);
    assert_eq!(exact[5], 0x55);
    let mut untouched = [0x55; 8];
    assert_eq!(
        compress_into(&[], 0, &mut untouched, &ProgramLimits::default()).unwrap(),
        None
    );
    assert_eq!(
        compress_into(&[1, 2, 3], 3, &mut untouched, &ProgramLimits::default()).unwrap(),
        None
    );
    assert!(untouched == [0x55; 8]);
    // Count zero is an empty expansion, not an empty (invalid) compressed stream.
    assert_eq!(
        decompress_into(&[27, 1, 2, 0, 0], &mut [], &ProgramLimits::default()).unwrap(),
        0
    );
}

#[test]
fn actual_expansion_and_cumulative_budget_are_admitted_before_allocation_or_emit() {
    let l = ProgramLimits::default()
        .with_limit(Resource::ArgumentBytes, 10)
        .unwrap();
    let input = [27, 1, 2, 0, 5];
    assert_eq!(decompressed_len(&input, &l).unwrap(), 10);
    let low = l.with_limit(Resource::ArgumentBytes, 9).unwrap();
    let mut out = [0xCC; 12];
    assert_eq!(
        decompress_into(&input, &mut out, &low).unwrap_err().kind(),
        ErrorKind::Limit
    );
    assert!(out == [0xCC; 12]);
    let l = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, 4)
        .unwrap();
    let mut b = Budget::new(l);
    let two = [27, 1, 2, 0, 1];
    assert_eq!(decompress_owned(&two, &mut b).unwrap().len(), 2);
    assert_eq!(decompress_owned(&two, &mut b).unwrap().len(), 2);
    assert_eq!(
        decompress_owned(&two, &mut b).unwrap_err().kind(),
        ErrorKind::Limit
    );
    assert_eq!(b.used(Resource::TotalBytes), 4);
    let low = ProgramLimits::default()
        .with_limit(Resource::FrameBytes, 4)
        .unwrap();
    assert!(decompressed_len(&input, &low).is_err());
    let mut at_cap = [27, 0, 0, 255, 255].repeat(64);
    at_cap.extend_from_slice(&[27, 0, 0, 0, 64]);
    assert_eq!(
        decompressed_len(&at_cap, &ProgramLimits::default()).unwrap(),
        8 << 20
    );
    at_cap.push(0);
    assert_eq!(
        decompressed_len(&at_cap, &ProgramLimits::default())
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
    assert_eq!(
        compressed_len(&[], (8 << 20) + 1, &ProgramLimits::default())
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 10)
            .unwrap(),
    );
    let first = compress_owned(&[], 10, &mut b).unwrap().unwrap();
    assert_eq!(first.len(), 5);
    assert!(compress_owned(&[], 10, &mut b).unwrap().is_some());
    assert!(compress_owned(&[], 10, &mut b).is_err());
    assert_eq!(b.used(Resource::TotalBytes), 10);
}

#[test]
fn escape_positions_and_run_splits_roundtrip_without_implicit_display() {
    for prefix in 0..8 {
        for suffix in 0..8 {
            let mut plain = vec![9; prefix];
            plain.push(27);
            plain.extend_from_slice(&[1, 2].repeat(20));
            plain.extend_from_slice(&vec![27; suffix]);
            let encoded = compress_owned(&plain, plain.len(), &mut budget())
                .unwrap()
                .expect("long run remains shorter despite escapes");
            let result = decompress_owned(encoded.expose(), &mut budget()).unwrap();
            assert!(result.expose() == plain);
        }
    }
    let input = [27, 1, 27, 0, 5];
    let output = decompress_owned(&input, &mut budget()).unwrap();
    assert!(output.expose() == [1, 27].repeat(5));
    let formatted = format!("{output:?} {output}");
    assert_eq!(
        formatted,
        "SecretBytes { redacted } SecretBytes { redacted }"
    );
    let e = decompressed_len(&[27], &ProgramLimits::default()).unwrap_err();
    assert_eq!(e.to_string(), "invalid_compression");
    assert!(std::error::Error::source(&e).is_none());
}
