use ts5250_ebcdic::{
    strict::{StrictCodec, StrictError},
    strict_stream::StrictStreamDecoder,
};

fn decoder(ccsid: u32) -> StrictStreamDecoder {
    StrictStreamDecoder::new(StrictCodec::new(ccsid).unwrap())
}

fn collect(ccsid: u32, chunks: impl IntoIterator<Item = impl AsRef<[u8]>>) -> Vec<u8> {
    let mut stream = decoder(ccsid);
    let mut result = Vec::new();
    for chunk in chunks {
        let bytes = chunk.as_ref();
        let count = stream.decoded_len(bytes).unwrap();
        assert_eq!(stream.decoded_len(bytes), Ok(count));
        let mut output = vec![0xa5; count + 2];
        let written = stream.decode_into(bytes, &mut output).unwrap();
        assert_eq!(written, count);
        assert_eq!(&output[count..], &[0xa5; 2]);
        result.extend_from_slice(&output[..count]);
    }
    stream.finish().unwrap();
    result
}

#[test]
fn independent_bytes_match_at_every_split_and_when_delivered_one_byte_at_a_time() {
    let utf_text = "\u{feff}A\u{85}あ😀\0";
    let big_endian = [
        0xfe, 0xff, 0, 65, 0, 0x85, 0x30, 0x42, 0xd8, 0x3d, 0xde, 0, 0, 0,
    ];
    let little_endian = [
        0xff, 0xfe, 65, 0, 0x85, 0, 0x42, 0x30, 0x3d, 0xd8, 0, 0xde, 0, 0,
    ];
    let mixed = [0xe1, 15, 14, 15, 14, 0x45, 0x41, 0x45, 0x41, 15, 0xc1];
    let cases: &[(u32, &[u8], &str)] = &[
        (1208, utf_text.as_bytes(), utf_text),
        (1200, &big_endian, utf_text),
        (13488, &big_endian, utf_text),
        (17584, &big_endian, utf_text),
        (1202, &little_endian, utf_text),
        (13490, &little_endian, utf_text),
        (37, &[0xc1, 14, 15, 0x15, 0], "A\u{e}\u{f}\u{85}\0"),
        (939, &mixed, "€\u{f}一一A"),
        (16684, &[0x45, 0x41, 0x45, 0x41], "一一"),
        (300, &[0x45, 0x41], "一"),
    ];
    for &(ccsid, bytes, expected) in cases {
        let one_shot = StrictCodec::new(ccsid).unwrap();
        let mut output = vec![0; expected.len()];
        assert_eq!(
            one_shot.decode_into(bytes, &mut output),
            Ok(expected.len()),
            "complete value for CCSID {ccsid}"
        );
        assert_eq!(output, expected.as_bytes());
        for split in 0..=bytes.len() {
            let (first, last) = bytes.split_at(split);
            assert_eq!(
                collect(ccsid, [first, &[], last]),
                output,
                "CCSID {ccsid}, byte split {split}"
            );
        }
        assert_eq!(collect(ccsid, bytes.chunks(1)), output);
        assert!(collect(ccsid, [&[]]).is_empty());
    }
}

#[test]
fn finalization_rejects_every_kind_of_unfinished_stream() {
    let cases: &[(u32, &[u8])] = &[
        (1208, &[0xf0, 0x9f, 0x98]),
        (1208, &[0xc2]),
        (1200, &[0]),
        (1200, &[0xd8, 0x3d]),
        (1200, &[0xd8, 0x3d, 0xde]),
        (1202, &[0x3d, 0xd8, 0]),
        (939, &[14]),
        (939, &[14, 0x45]),
        (16684, &[0x45]),
    ];
    for &(ccsid, bytes) in cases {
        let mut stream = decoder(ccsid);
        assert_eq!(stream.decode_into(bytes, &mut []), Ok(0));
        assert_eq!(stream.decode_into(&[], &mut []), Ok(0));
        assert_eq!(
            stream.finish(),
            Err(StrictError::InvalidText),
            "CCSID {ccsid}"
        );
    }
}

#[test]
fn malformed_or_short_output_chunk_keeps_the_committed_prefix() {
    type Case = (
        u32,
        &'static [u8],
        &'static [u8],
        &'static [u8],
        &'static str,
    );
    let cases: &[Case] = &[
        (
            1208,
            &[0xf0, 0x9f],
            &[0x98, 0x80, 65, 0xff],
            &[0x98, 0x80],
            "😀",
        ),
        (
            1200,
            &[0xd8, 0x3d, 0xde],
            &[0, 0xd8, 0, 0, 65],
            &[0, 0, 65],
            "😀A",
        ),
        (
            1202,
            &[0x3d, 0xd8, 0],
            &[0xde, 0, 0xd8, 65, 0],
            &[0xde],
            "😀",
        ),
        (939, &[14, 0x45], &[0x41, 15, 14, 0, 0], &[0x41, 15], "一"),
        (16684, &[0x45], &[0x41, 0, 0], &[0x41], "一"),
    ];
    for &(ccsid, prefix, malformed, suffix, expected) in cases {
        let mut stream = decoder(ccsid);
        assert_eq!(stream.decode_into(prefix, &mut []), Ok(0));
        let mut output = [0xa5; 16];
        assert_eq!(stream.decoded_len(malformed), Err(StrictError::InvalidText));
        assert_eq!(
            stream.decode_into(malformed, &mut output),
            Err(StrictError::InvalidText)
        );
        assert_eq!(output, [0xa5; 16]);
        assert_eq!(
            stream.decode_into(suffix, &mut output[..expected.len() - 1]),
            Err(StrictError::OutputTooSmall)
        );
        assert_eq!(output, [0xa5; 16]);
        assert_eq!(stream.decode_into(suffix, &mut output), Ok(expected.len()));
        assert_eq!(&output[..expected.len()], expected.as_bytes());
        stream.finish().unwrap();
    }
}

#[test]
fn an_invalid_utf8_continuation_is_rejected_before_the_scalar_is_complete() {
    let mut stream = decoder(1208);
    assert_eq!(stream.decode_into(&[0xe0], &mut []), Ok(0));
    assert_eq!(
        stream.decode_into(&[0x80], &mut []),
        Err(StrictError::InvalidText)
    );
    assert_eq!(stream.decode_into(&[0xa0], &mut []), Ok(0));
    assert_eq!(format!("{stream:?}"), "StrictStreamDecoder");
    let mut output = [0; 3];
    assert_eq!(stream.decode_into(&[0x80], &mut output), Ok(3));
    assert_eq!(&output, "\u{800}".as_bytes());
    assert_eq!(stream.finish(), Ok(()));
}

#[test]
fn final_measurement_rejects_a_partial_suffix_without_consuming_carried_bytes() {
    let mut utf8 = decoder(1208);
    assert_eq!(utf8.decode_into(&[0xe3], &mut []), Ok(0));
    assert_eq!(
        utf8.decoded_len_final(&[0x81]),
        Err(StrictError::InvalidText)
    );
    assert_eq!(utf8.decoded_len_final(&[0x81, 0x82]), Ok(3));
    let mut output = [0; 3];
    assert_eq!(utf8.decode_into(&[0x81, 0x82], &mut output), Ok(3));
    assert_eq!(&output, "あ".as_bytes());
    utf8.finish().unwrap();

    let mut mixed = decoder(930);
    assert_eq!(mixed.decode_into(&[0x0e], &mut []), Ok(0));
    assert_eq!(
        mixed.decoded_len_final(&[0x45, 0x41]),
        Err(StrictError::InvalidText)
    );
    assert_eq!(mixed.decoded_len_final(&[0x45, 0x41, 0x0f]), Ok(3));
    assert_eq!(mixed.decode_into(&[0x45, 0x41, 0x0f], &mut output), Ok(3));
    assert_eq!(&output, "一".as_bytes());
    mixed.finish().unwrap();
}

#[test]
fn strict_file_text_uses_native_iso_oem_and_ibm_tables() {
    let cases: &[(u32, &[u8], &str)] = &[
        (819, &[0x63, 0xe9], "cé"),
        (850, &[0x63, 0x82], "cé"),
        (1252, &[0x80], "€"),
        (943, &[0x41, 0x82, 0xa0], "Aあ"),
    ];
    for &(ccsid, bytes, text) in cases {
        assert!(matches!(
            StrictCodec::new(ccsid),
            Err(StrictError::Unsupported)
        ));
        let codec = StrictCodec::for_text(ccsid).unwrap();
        let mut encoded = vec![0; bytes.len()];
        assert_eq!(codec.encode_into(text, &mut encoded), Ok(bytes.len()));
        assert_eq!(encoded, bytes);
        let mut decoded = vec![0; text.len()];
        assert_eq!(codec.decode_into(bytes, &mut decoded), Ok(text.len()));
        assert_eq!(decoded, text.as_bytes());

        for split in 0..=bytes.len() {
            let mut output = vec![0; text.len()];
            let mut stream = StrictStreamDecoder::new(codec);
            let at = stream.decode_into(&bytes[..split], &mut output).unwrap();
            assert_eq!(
                stream.decode_into(&bytes[split..], &mut output[at..]),
                Ok(text.len() - at)
            );
            stream.finish().unwrap();
            assert_eq!(output, text.as_bytes());
        }
    }
    assert_eq!(
        StrictCodec::for_text(943).unwrap().decoded_len(&[0x82]),
        Err(StrictError::InvalidText)
    );
    let mut control = [0; 2];
    assert_eq!(
        StrictCodec::for_text(1252)
            .unwrap()
            .decode_into(&[0x81], &mut control),
        Ok(2)
    );
    assert_eq!(control, [0xc2, 0x81]);
    assert_eq!(
        StrictCodec::for_text(819).unwrap().encoded_len("€"),
        Err(StrictError::Unmappable)
    );
}
