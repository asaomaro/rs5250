use super::*;

#[test]
fn each_supported_decoder_preserves_the_character_at_every_split() {
    let samples: &[(Encoding, &[u8], &str)] = &[
        (Encoding::Utf8, "あい日".as_bytes(), "あい日"),
        (Encoding::ShiftJis, b"\x82\xa0\x82\xa2\x93\xfa", "あい日"),
        (Encoding::EucJp, b"\xa4\xa2\xa4\xa4\xc6\xfc", "あい日"),
        (Encoding::EucJp, b"\x8f\xa2\xc2", "¡"),
        (Encoding::Iso2022Jp, b"\x1b$BF|\x1b(B", "日"),
    ];
    for &(encoding, bytes, expected) in samples {
        for split in 0..=bytes.len() {
            let mut decoder = Decoder::new(encoding);
            let first = decoder.feed(&bytes[..split]).unwrap();
            let second = decoder.feed(&bytes[split..]).unwrap();
            let end = decoder.finish_run().unwrap();
            assert!(!first.had_replacement && !second.had_replacement && !end.had_replacement);
            let actual = [first.expose(), second.expose(), end.expose()].concat();
            assert_eq!(actual, expected, "{encoding:?}, split {split}");
        }
    }
}

#[test]
fn invalid_and_truncated_text_uses_replacement_without_discarding_later_input() {
    let mut decoder = Decoder::new(Encoding::Utf8);
    let invalid = decoder.feed(b"A\xffB").unwrap();
    assert!(invalid.had_replacement);
    assert_eq!(invalid.expose(), "A\u{fffd}B");
    assert_eq!(decoder.feed(b"\xe3\x81").unwrap().expose(), "");
    let truncated = decoder.finish_run().unwrap();
    assert!(truncated.had_replacement);
    assert_eq!(truncated.expose(), "\u{fffd}");
    assert_eq!(decoder.feed("C".as_bytes()).unwrap().expose(), "C");

    for (encoding, partial) in [
        (Encoding::ShiftJis, b"\x82".as_slice()),
        (Encoding::EucJp, b"\x8f\xa2".as_slice()),
        (Encoding::Iso2022Jp, b"\x1b$B!".as_slice()),
    ] {
        let mut decoder = Decoder::new(encoding);
        assert!(decoder.feed(partial).unwrap().expose().is_empty());
        let tail = decoder.finish_run().unwrap();
        assert!(tail.had_replacement);
        assert_eq!(tail.expose(), "\u{fffd}");
    }
}

#[test]
fn utf8_bom_is_removed_only_at_stream_start() {
    let mut decoder = Decoder::new(Encoding::Utf8);
    assert!(decoder.feed(b"\xef").unwrap().expose().is_empty());
    assert_eq!(decoder.feed(b"\xbb\xbfA").unwrap().expose(), "A");
    assert_eq!(
        decoder.feed(b"\xef\xbb\xbfB").unwrap().expose(),
        "\u{feff}B"
    );
    decoder.finish_run().unwrap();
    assert_eq!(
        decoder.feed(b"\xef\xbb\xbfC").unwrap().expose(),
        "\u{feff}C"
    );
}

#[test]
fn native_encoders_round_trip_synthetic_japanese_and_ascii() {
    for (encoding, text, expected) in [
        (Encoding::Utf8, "あA", "あA".as_bytes()),
        (
            Encoding::ShiftJis,
            "あい日ｱ|AZ",
            b"\x82\xa0\x82\xa2\x93\xfa\xb1|AZ",
        ),
        (
            Encoding::EucJp,
            "あい日ｱ|AZ",
            b"\xa4\xa2\xa4\xa4\xc6\xfc\x8e\xb1|AZ",
        ),
        (Encoding::EucJp, "¡", b"\x8f\xa2\xc2"),
    ] {
        let encoded = encode(text, encoding).unwrap();
        assert_eq!(encoded.expose(), expected);
        assert_eq!(encoded.replacements, 0);
        let mut decoded = Decoder::new(encoding);
        assert_eq!(decoded.feed(encoded.expose()).unwrap().expose(), text);
    }
}

#[test]
fn shift_jis_round_trips_the_full_decoder_private_use_area() {
    for lead in 0xf0..=0xf9 {
        for trail in (0x40..=0xfc).filter(|&byte| byte != 0x7f) {
            let raw = [lead, trail];
            let mut decoder = Decoder::new(Encoding::ShiftJis);
            let decoded = decoder.feed(&raw).unwrap();
            assert!(!decoded.had_replacement);
            let encoded = encode(decoded.expose(), Encoding::ShiftJis).unwrap();
            assert_eq!(encoded.expose(), raw);
            assert_eq!(encoded.replacements, 0);
        }
    }
    for unassigned in ['\u{d7ff}', '\u{e758}'] {
        let mut text = [0; 4];
        let encoded = encode(unassigned.encode_utf8(&mut text), Encoding::ShiftJis).unwrap();
        assert_eq!(encoded.expose(), b"?");
        assert_eq!(encoded.replacements, 1);
    }
}

#[test]
fn fallback_counts_each_unrepresentable_scalar_and_redacts_diagnostics() {
    let encoded = encode("VISIBLE-😀😀🦀", Encoding::ShiftJis).unwrap();
    assert_eq!(encoded.expose(), b"VISIBLE-???");
    assert_eq!(encoded.replacements, 3);
    assert!(!format!("{encoded:?}").contains("VISIBLE"));
    let decoded = Decoder::new(Encoding::Utf8).feed(b"VISIBLE").unwrap();
    assert!(!format!("{decoded:?}").contains("VISIBLE"));
    for encoding in [Encoding::ShiftJis, Encoding::EucJp] {
        let encoded = encode("¥‾−", encoding).unwrap();
        let mut decoder = Decoder::new(encoding);
        let text = decoder.feed(encoded.expose()).unwrap();
        assert!(
            text.expose()
                .chars()
                .all(|ch| matches!(ch, '¥' | '‾' | '−' | '?'))
        );
        assert_eq!(
            text.expose().chars().filter(|&ch| ch == '?').count(),
            encoded.replacements
        );
    }
}

#[test]
fn limits_reject_before_mutating_decode_state_and_iso2022jp_is_receive_only() {
    assert!(matches!(
        encode("V", Encoding::Iso2022Jp),
        Err(CodecError::ReceiveOnly)
    ));
    assert!(matches!(
        encode(&"X".repeat(MAX_TEXT_BYTES + 1), Encoding::Utf8),
        Err(CodecError::Limit)
    ));
    assert_eq!(
        encode(&"X".repeat(MAX_TEXT_BYTES), Encoding::Utf8)
            .unwrap()
            .expose()
            .len(),
        MAX_TEXT_BYTES
    );

    let mut decoder = Decoder::new(Encoding::Utf8);
    assert!(decoder.feed(b"\xe3").unwrap().expose().is_empty());
    assert!(matches!(
        decoder.feed(&vec![b'Y'; MAX_DECODE_CHUNK + 1]),
        Err(CodecError::Limit)
    ));
    assert_eq!(decoder.feed(b"\x81\x82").unwrap().expose(), "あ");
    let maximum = Decoder::new(Encoding::Utf8)
        .feed(&vec![0xff; MAX_DECODE_CHUNK])
        .unwrap();
    assert_eq!(maximum.expose().len(), MAX_DECODE_CHUNK * 3);
    assert!(maximum.had_replacement);
}

#[test]
fn configuration_uses_canonical_encoding_names() {
    for encoding in [
        Encoding::Utf8,
        Encoding::ShiftJis,
        Encoding::EucJp,
        Encoding::Iso2022Jp,
    ] {
        assert_eq!(Encoding::from_name(encoding.name()), Some(encoding));
    }
    assert_eq!(Encoding::from_name("cp932"), None);
    assert_eq!(Encoding::from_name("UTF-8"), None);
}
