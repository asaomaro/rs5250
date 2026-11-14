mod support;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use support::{
    assert_outcome, byte, bytes, cases, integer, observe, restore, size, tag, undefined, word,
};
use ts5250_base::errors::ErrorCode;
use ts5250_tn5250::aid_keys::{AidKey, aid_code_of, aid_key_for_code};
use ts5250_tn5250::protocol::{
    bytes::{ByteReader, ByteWriter},
    constants::{self, NumericExport},
    gds::{self, ParsedRecord, RecordHeaderFlags, RecordOptions},
};
use ts5250_tn5250::{Resource, WireError};

fn legacy(record: ParsedRecord<'_>) -> Value {
    json!({"opcode":record.opcode,"flags":{"err":record.flags.err,"atn":record.flags.atn,"srq":record.flags.srq,"trq":record.flags.trq,"hlp":record.flags.hlp},"data":record.data})
}
fn named_exports(values: &[(&str, NumericExport)]) -> Value {
    Value::Object(
        values
            .iter()
            .map(|(name, value)| {
                (
                    (*name).to_owned(),
                    match value {
                        NumericExport::Value(value) => json!(value),
                        NumericExport::Map(values) => Value::Object(
                            values
                                .iter()
                                .map(|(name, value)| ((*name).to_owned(), json!(value)))
                                .collect(),
                        ),
                    },
                )
            })
            .collect(),
    )
}
fn execute(case: &Value) -> Result<Value, WireError> {
    let args = restore(&case["args"]);
    match case["operation"].as_str().unwrap() {
        "reader" => {
            let input = bytes(&args);
            let mut r = ByteReader::new(&input);
            Ok(
                json!({"peek":r.peek()?,"ahead":r.peek_at(0)?,"first":r.u8()?,"offset":r.offset(),"remaining":r.remaining()}),
            )
        }
        "reader_operation" => {
            let input = bytes(&args["data"]);
            let mut r = ByteReader::new(&input);
            let n = size(&args["n"]);
            let value = match args["operation"].as_str().unwrap() {
                "peek" => r.peek().map(|v| json!(v)),
                "peekAt" => r.peek_at(n).map(|v| json!(v)),
                "peekUpTo" => Ok(json!(r.peek_up_to(n))),
                "u8" => r.u8().map(|v| json!(v)),
                "u16" => r.u16().map(|v| json!(v)),
                "bytes" => r.bytes(n).map(|v| json!(v)),
                "skip" => r.skip(n).map(|()| undefined()),
                _ => panic!("unknown reader operation"),
            };
            Ok(json!({"outcome":observe(value),"offset":r.offset(),"remaining":r.remaining()}))
        }
        "writer_u8" => {
            let mut w = ByteWriter::new();
            w.u8(byte(&args[0]))?;
            Ok(json!(w.into_bytes()))
        }
        "writer_u16" => {
            let mut w = ByteWriter::new();
            w.u16(word(&args[0]))?;
            Ok(json!(w.into_bytes()))
        }
        "writer_number" => {
            let n = byte(&args[0]);
            let mut w = ByteWriter::new();
            w.u8(n)?.u16(u16::from(n))?.bytes(&[n])?;
            Ok(json!({"bytes":w.as_slice(),"length":w.len()}))
        }
        "control_attribute" => {
            let b = byte(&args[0]);
            Ok(
                json!({"control":constants::is_control_data(b),"text":constants::control_data_text(b).to_string(),"attribute":constants::is_attribute(b)}),
            )
        }
        "parse" => {
            let input = bytes(&args);
            gds::parse_record(&input).map(legacy)
        }
        "build" if args.get("length").is_some() => {
            let input = vec![byte(&args["fill"]); size(&args["length"])];
            let output = gds::build_record(3, &input, RecordOptions::default())?;
            let parsed = observe(gds::parse_record(&output).map(legacy));
            Ok(json!({"bytes":output,"parse":parsed}))
        }
        "build" => {
            let f = &args["flags"];
            let options = RecordOptions {
                flags: RecordHeaderFlags {
                    err: f["err"].as_bool().unwrap(),
                    atn: f["atn"].as_bool().unwrap(),
                    srq: f["srq"].as_bool().unwrap(),
                    trq: f["trq"].as_bool().unwrap(),
                    hlp: f["hlp"].as_bool().unwrap(),
                },
                flag2: byte(&args["flag2"]),
            };
            gds::build_record(byte(&args["opcode"]), &bytes(&args["data"]), options)
                .map(|v| json!(v))
        }
        "negative" => gds::build_negative_response(u32::try_from(integer(&args[0])).unwrap())
            .map(|v| json!(v)),
        "CLIENT_FLAG2" => Ok(json!(gds::CLIENT_FLAG2)),
        "exports" => Ok(named_exports(if case["id"] == "constants" {
            constants::EXPORTS
        } else {
            constants::telnet::EXPORTS
        })),
        _ => panic!("unimplemented typed protocol operation"),
    }
}

#[test]
fn replay_every_normal_typed_protocol_case_and_exact_inventory() {
    let mut counts = BTreeMap::new();
    for case in cases("protocol") {
        if case["scope"] != "original_replay" {
            continue;
        }
        let operation = case["operation"].as_str().unwrap();
        *counts.entry(operation).or_insert(0usize) += 1;
        assert_outcome(
            execute(case),
            &case["outcome"],
            case["id"].as_str().unwrap(),
        );
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            ("reader", 256),
            ("reader_operation", 112),
            ("writer_u8", 256),
            ("writer_u16", 6),
            ("writer_number", 3),
            ("control_attribute", 256),
            ("parse", 529),
            ("build", 34),
            ("negative", 7),
            ("CLIENT_FLAG2", 1),
            ("exports", 2)
        ])
    );
}

#[test]
fn aid_names_and_all_bytes_match_without_open_string_casts() {
    let mut counts = BTreeMap::new();
    for case in cases("vocabulary") {
        let operation = case["operation"].as_str().unwrap();
        if !matches!(operation, "aidCodeOf" | "aidKeyForCode") || case["scope"] != "original_replay"
        {
            continue;
        }
        *counts.entry(operation).or_insert(0usize) += 1;
        let args = restore(&case["args"]);
        let value = if operation == "aidCodeOf" {
            let name = args[0].as_str().unwrap();
            let key = AidKey::parse(name).unwrap();
            assert_eq!(key.as_str(), name);
            aid_code_of(key).map(|v| json!(v)).unwrap_or_else(undefined)
        } else {
            aid_key_for_code(byte(&args[0]))
                .map(|key| json!(key.as_str()))
                .unwrap_or_else(undefined)
        };
        assert_outcome(Ok(value), &case["outcome"], case["id"].as_str().unwrap());
    }
    assert_eq!(
        counts,
        BTreeMap::from([("aidCodeOf", 37), ("aidKeyForCode", 256)])
    );
    assert_eq!(AidKey::ALL.len(), 37);
    assert_eq!(
        AidKey::ALL
            .into_iter()
            .filter(|key| key.code().is_some())
            .count(),
        34
    );
    for key in AidKey::ALL {
        assert_eq!(AidKey::parse(key.as_str()), Some(key));
        if let Some(code) = key.code() {
            assert_eq!(aid_key_for_code(code), Some(key));
        }
    }
    for invalid in [
        "",
        "F0",
        "F25",
        "enter",
        " Enter",
        "constructor",
        "TestRequest ",
    ] {
        assert_eq!(AidKey::parse(invalid), None);
    }
}

#[test]
fn reader_failure_offset_borrow_and_checked_usize_boundaries() {
    let input = [17];
    let mut reader = ByteReader::new(&input);
    assert_eq!(
        reader.u16().unwrap_err().to_string(),
        "unexpected end of record (u8)"
    );
    assert_eq!((reader.offset(), reader.remaining()), (1, 0));
    let mut reader = ByteReader::new(&input);
    assert!(reader.bytes(2).is_err());
    assert_eq!(reader.offset(), 0);
    reader.skip(1).unwrap();
    assert_eq!(
        reader.peek_at(usize::MAX).unwrap_err().to_string(),
        "unexpected end of record (peekAt)"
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
    assert_eq!(error.to_string(), "record length mismatch: LL=9, actual=10");
    let wrong = [0, 10, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        gds::parse_record(&wrong).unwrap_err().to_string(),
        "unexpected GDS type 0x0"
    );
}

#[test]
fn saved_tagged_values_roundtrip_all_normal_args_outcomes_and_scalar_boundaries() {
    let mut count = 0;
    fn check(value: &Value) {
        assert!(
            support::same_value(&tag(&restore(value)), value),
            "tag roundtrip mismatch"
        );
    }
    for family in [
        "protocol",
        "device",
        "vocabulary",
        "nvt_startup",
        "environment",
        "telnet",
    ] {
        for case in cases(family) {
            if case["scope"] != "original_replay" {
                continue;
            }
            check(&case["args"]);
            if let Some(ok) = case["outcome"].get("ok") {
                check(ok);
            } else {
                check(&case["outcome"]["error"]["code"]);
            }
            count += 1;
        }
    }
    assert_eq!(count, 5659);
    for value in [
        json!(18446744073709551616.0),
        json!(-0.0),
        json!(-1),
        json!(0.5),
    ] {
        assert!(std::panic::catch_unwind(|| integer(&value)).is_err());
    }
    assert_eq!(integer(&json!(0)), 0);
    assert_eq!(integer(&json!(255)), 255);
    let raw = json!({"kind":"string","units":[55296,65,56320]});
    check(&raw);
    let rle = json!({"kind":"array","encoding":"rle","length":100,"runs":[{"count":100,"item":{"kind":"undefined"}}]});
    check(&rle);
    for bits in [
        "7ff8000000000001",
        "fff8000000000002",
        "0000000000000001",
        "8000000000000001",
    ] {
        let value = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
        let special = if value.is_nan() { "nan" } else { "unused" };
        let node = if value.is_finite() {
            json!({"kind":"number","bits":bits,"value":value})
        } else {
            json!({"kind":"number","bits":bits,"special":special})
        };
        check(&node);
    }
}
