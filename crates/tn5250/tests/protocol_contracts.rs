use std::collections::HashSet;
use ts5250_base::errors::ErrorCode;
use ts5250_tn5250::aid_keys::{AidKey, aid_key_for_code};
use ts5250_tn5250::protocol::{
    bytes::{ByteReader, ByteWriter},
    constants,
    gds::{self, RecordHeaderFlags, RecordOptions},
};
use ts5250_tn5250::{Resource, WireError};

#[test]
fn byte_and_gds_roundtrips_cover_wire_domain_and_aid_codes_are_unique() {
    let mut codes = HashSet::new();
    for key in AidKey::ALL {
        if let Some(code) = key.code() {
            assert!(codes.insert(code));
            assert_eq!(aid_key_for_code(code), Some(key));
        }
    }
    assert_eq!(codes.len(), 34);
    assert_eq!(AidKey::Enter.code(), Some(0xf1));
    assert_eq!(AidKey::F1.code(), Some(0x31));
    assert_eq!(AidKey::F12.code(), Some(0x3c));
    assert_eq!(AidKey::F13.code(), Some(0xb1));
    assert_eq!(AidKey::F24.code(), Some(0xbc));
    for key in [AidKey::SysReq, AidKey::Attn, AidKey::TestRequest] {
        assert_eq!(key.code(), None);
    }
    for byte in 0..=255u8 {
        let mut writer = ByteWriter::new();
        writer.u8(byte).unwrap().u16(u16::from(byte)).unwrap();
        let mut reader = ByteReader::new(writer.as_slice());
        assert_eq!(reader.u8().unwrap(), byte);
        assert_eq!(reader.u16().unwrap(), u16::from(byte));
        assert_eq!(reader.remaining(), 0);
        let flags = RecordHeaderFlags {
            err: byte & 0x80 != 0,
            atn: byte & 0x40 != 0,
            srq: byte & 0x04 != 0,
            trq: byte & 0x02 != 0,
            hlp: byte & 0x01 != 0,
        };
        let frame =
            gds::build_record(byte, &[0, byte, 255], RecordOptions { flags, flag2: byte }).unwrap();
        let parsed = gds::parse_record(&frame).unwrap();
        assert_eq!(parsed.opcode, byte);
        assert_eq!(parsed.flag2, byte);
        assert_eq!(parsed.data, [0, byte, 255]);
        assert_eq!(parsed.flags, flags);
        assert_eq!(parsed.raw_flag1, byte & 0xc7);
        assert_eq!(constants::is_attribute(byte), (0x20..=0x3f).contains(&byte));
        assert_eq!(
            constants::is_control_data(byte),
            (5..=13).contains(&byte) || (0x16..=0x1b).contains(&byte)
        );
        assert_eq!(
            constants::control_data_text(byte),
            if byte == 7 { '\u{7f}' } else { ' ' }
        );
    }
    let mut reader = ByteReader::new(&[0x12, 0x34, 0x56]);
    assert_eq!(reader.u16().unwrap(), 0x1234);
    assert!(reader.u16().is_err());
    assert_eq!(reader.offset(), 2);
}
#[test]
fn reader_failure_offset_borrow_and_checked_usize_boundaries() {
    let input = [17];
    let mut reader = ByteReader::new(&input);
    assert_eq!(reader.u16().unwrap_err().code(), ErrorCode::ProtocolError);
    assert_eq!((reader.offset(), reader.remaining()), (0, 1));
    assert_eq!(reader.u8().unwrap(), 17);
    assert!(reader.u16().is_err());
    assert_eq!(reader.offset(), 1);
    let mut reader = ByteReader::new(&input);
    assert!(reader.bytes(2).is_err());
    assert_eq!(reader.offset(), 0);
    reader.skip(1).unwrap();
    assert_eq!(
        reader.peek_at(usize::MAX).unwrap_err().code(),
        ErrorCode::ProtocolError
    );
    assert!(reader.peek_up_to(usize::MAX).is_empty());
    let input = [1, 2, 3];
    let mut reader = ByteReader::new(&input);
    reader.u8().unwrap();
    assert_eq!(reader.peek_up_to(usize::MAX), &input[1..]);
    assert_eq!(reader.peek_up_to(usize::MAX).as_ptr(), input[1..].as_ptr());
    assert_eq!(reader.offset(), 1);
    assert_eq!(reader.bytes(2).unwrap().as_ptr(), input[1..].as_ptr());
    assert_eq!(reader.remaining(), 0);
}
fn assert_limit(error: WireError, limit: usize) {
    assert!(
        matches!(error,WireError::LimitExceeded{resource:Resource::RecordBytes,limit:actual}if actual==limit)
    );
}
#[test]
fn writer_limit_checks_are_atomic_and_zero_is_an_explicit_budget() {
    let mut writer = ByteWriter::with_limit(0);
    writer.bytes(&[]).unwrap();
    assert!(writer.is_empty());
    assert_limit(writer.u8(1).unwrap_err(), 0);
    assert!(writer.is_empty());
    let mut writer = ByteWriter::with_limit(1);
    assert_limit(writer.u16(0x1234).unwrap_err(), 1);
    assert!(writer.as_slice().is_empty());
    writer.u8(7).unwrap();
    assert_limit(writer.bytes(&[8]).unwrap_err(), 1);
    assert_eq!(writer.as_slice(), &[7]);
    let mut writer = ByteWriter::with_limit(3);
    writer.u8(7).unwrap();
    assert_limit(writer.bytes(&[8, 9, 10]).unwrap_err(), 3);
    assert_eq!(writer.as_slice(), &[7]);
    writer.u16(0x0809).unwrap();
    assert_eq!(writer.into_bytes(), vec![7, 8, 9]);
    let mut writer = ByteWriter::new();
    writer.bytes(&vec![90; 65535]).unwrap();
    assert_limit(writer.u8(1).unwrap_err(), 65535);
    assert_eq!(writer.len(), 65535);
}

#[test]
fn gds_keeps_all_borrowed_header_fields_without_debugging_payload() {
    let mut record = vec![0, 24, 18, 160, 0xaa, 0xbb, 6, 0xff, 0xcc, 0x7d, 0xfe, 0xed];
    record.extend_from_slice(b"PRIVATE-DATA");
    let parsed = gds::parse_record(&record).unwrap();
    assert_eq!(parsed.raw_flag1, 255);
    assert_eq!(parsed.flag2, 0xcc);
    assert_eq!(parsed.reserved, &[0xaa, 0xbb]);
    assert_eq!(parsed.extension, &[0xfe, 0xed]);
    assert_eq!(parsed.data, b"PRIVATE-DATA");
    assert_eq!(parsed.reserved.as_ptr(), record[4..].as_ptr());
    assert_eq!(parsed.extension.as_ptr(), record[10..].as_ptr());
    assert_eq!(parsed.data.as_ptr(), record[12..].as_ptr());
    let redacted = format!("{parsed:?}");
    let mut changed = record.clone();
    changed[4..6].fill(0);
    changed[10..].fill(90);
    assert_eq!(
        redacted,
        format!("{:?}", gds::parse_record(&changed).unwrap())
    );
    assert!(!redacted.contains("PRIVATE-DATA"));
}
#[test]
fn gds_maximum_length_default_flag2_negative_and_error_priority() {
    let output = gds::build_record(3, &vec![90; 65525], RecordOptions::default()).unwrap();
    assert_eq!(output.len(), 65535);
    assert_eq!(&output[..10], &[255, 255, 18, 160, 0, 0, 4, 0, 0, 3]);
    assert_eq!(gds::parse_record(&output).unwrap().data.len(), 65525);
    assert_limit(
        gds::build_record(3, &vec![90; 65526], RecordOptions::default()).unwrap_err(),
        65535,
    );
    assert_eq!(
        gds::build_negative_response(0x010203ff).unwrap(),
        vec![0, 14, 18, 160, 0, 0, 4, 128, 0, 0, 1, 2, 3, 255]
    );
    let wrong = [0, 9, 0, 0, 0, 0, 0, 0, 0, 0];
    let error = gds::parse_record(&wrong).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ProtocolError);
    let wrong = [0, 10, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        gds::parse_record(&wrong).unwrap_err().code(),
        ErrorCode::ProtocolError
    );
}
