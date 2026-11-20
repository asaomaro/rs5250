use super::*;

#[derive(Debug, Eq, PartialEq)]
enum Seen {
    Print(String),
    Execute(u8),
    Escape(Vec<u8>, u8),
    Csi(Option<u8>, Vec<Parameter>, Vec<u8>, u8),
    Osc(u16, String),
    Dcs(Vec<Parameter>, Vec<u8>, u8, Vec<u8>),
}

fn collect(events: &mut Vec<Seen>, event: Event) {
    let event = match event {
        Event::Print(text) => {
            if let Some(Seen::Print(previous)) = events.last_mut() {
                previous.push_str(text.expose());
                return;
            }
            Seen::Print(text.expose().into())
        }
        Event::Execute(code) => Seen::Execute(code),
        Event::Escape(sequence) => Seen::Escape(sequence.intermediates, sequence.final_byte),
        Event::Csi(sequence) => Seen::Csi(
            sequence.prefix,
            sequence.parameters,
            sequence.intermediates,
            sequence.final_byte,
        ),
        Event::Osc { command, content } => Seen::Osc(command, content.expose().into()),
        Event::Dcs { command, payload } => Seen::Dcs(
            command.parameters,
            command.intermediates,
            command.final_byte,
            payload.expose().to_vec(),
        ),
    };
    events.push(event);
}

fn through(encoding: Encoding, eight_bit: bool, parts: &[&[u8]]) -> Vec<Seen> {
    let mut parser = Parser::new(encoding)
        .unwrap()
        .with_eight_bit_controls(eight_bit);
    let mut seen = Vec::new();
    let mut emit = |event| collect(&mut seen, event);
    for part in parts {
        for &byte in *part {
            parser.push(byte, &mut emit).unwrap();
        }
        parser.flush_text(&mut emit).unwrap();
    }
    parser.finish(&mut emit).unwrap();
    seen
}

fn values(arguments: &[Option<u16>]) -> Vec<Parameter> {
    arguments.iter().copied().map(Parameter::Value).collect()
}

#[test]
fn sequences_and_multibyte_text_survive_every_chunk_boundary() {
    let bytes =
        b"A\xe3\x81\x82\r\x1b(0\x1b[?25h\x1b[3;4H\x1b]2;\xe6\x97\xa5\x1b\\\x1bP1;2$qDATA\x1b\\Z";
    let expected = [
        Seen::Print("Aあ".to_owned()),
        Seen::Execute(b'\r'),
        Seen::Escape(vec![b'('], b'0'),
        Seen::Csi(Some(b'?'), values(&[Some(25)]), vec![], b'h'),
        Seen::Csi(None, values(&[Some(3), Some(4)]), vec![], b'H'),
        Seen::Osc(2, "日".into()),
        Seen::Dcs(
            values(&[Some(1), Some(2)]),
            vec![b'$'],
            b'q',
            b"DATA".to_vec(),
        ),
        Seen::Print("Z".into()),
    ];
    for split in 0..=bytes.len() {
        assert_eq!(
            through(Encoding::Utf8, false, &[&bytes[..split], &bytes[split..]]),
            expected,
            "split {split}"
        );
    }
}

#[test]
fn only_explicit_eight_bit_mode_interprets_raw_c1() {
    let data = b"\x84\x9b31m\x9d2;title\x9cA";
    assert_eq!(
        through(Encoding::Utf8, true, &[data]),
        [
            Seen::Escape(vec![], b'D'),
            Seen::Csi(None, values(&[Some(31)]), vec![], b'm'),
            Seen::Osc(2, "title".into()),
            Seen::Print("A".into())
        ]
    );
    for (encoding, bytes, expected) in [
        (Encoding::Utf8, &b"\xc3\x9b"[..], "Û"),
        (Encoding::ShiftJis, &b"\x82\xa0"[..], "あ"),
        (Encoding::EucJp, &b"\x8e\xb1"[..], "ｱ"),
    ] {
        assert_eq!(
            through(encoding, false, &[&bytes[..1], &bytes[1..], b"\x1b[0m"]),
            [
                Seen::Print(expected.into()),
                Seen::Csi(None, values(&[Some(0)]), vec![], b'm')
            ]
        );
    }
}

#[test]
fn character_runs_do_not_join_across_a_control_and_incomplete_commands_do_not_execute() {
    let phases: &[&[u8]] = &[b"\xe3", b"\x1b[31m\x81", b"\x82\x1b]2;never"];
    assert_eq!(
        through(Encoding::Utf8, false, phases),
        [
            Seen::Print("\u{fffd}".into()),
            Seen::Csi(None, values(&[Some(31)]), vec![], b'm'),
            Seen::Print("\u{fffd}\u{fffd}".into()),
        ]
    );
    assert_eq!(
        through(Encoding::Utf8, false, &[b"\xe3\x81"]),
        [Seen::Print("\u{fffd}".into())]
    );
    assert!(matches!(
        Parser::new(Encoding::Iso2022Jp),
        Err(CodecError::ReceiveOnly)
    ));
}

#[test]
fn print_batching_keeps_a_character_split_at_the_buffer_limit() {
    let mut bytes = vec![b'A'; PRINT_BATCH_BYTES - 1];
    bytes.extend("あB".as_bytes());
    let expected = "A".repeat(PRINT_BATCH_BYTES - 1) + "あB";
    assert_eq!(
        through(
            Encoding::Utf8,
            false,
            &[&bytes[..PRINT_BATCH_BYTES], &bytes[PRINT_BATCH_BYTES..]]
        ),
        [Seen::Print(expected)]
    );
}

#[test]
fn empty_values_subparameters_and_control_bytes_remain_distinct() {
    let bytes = b"\x1b[;0;38:2::255:1:2\x07m\x1b[!p";
    assert_eq!(
        through(Encoding::Utf8, false, &[bytes]),
        [
            Seen::Execute(BEL),
            Seen::Csi(
                None,
                vec![
                    Parameter::Value(None),
                    Parameter::Value(Some(0)),
                    Parameter::Group(vec![Some(38), Some(2), None, Some(255), Some(1), Some(2)]),
                ],
                vec![],
                b'm'
            ),
            Seen::Csi(None, vec![], vec![b'!'], b'p')
        ]
    );
}

#[test]
fn control_header_parameter_and_number_bounds_recover_at_a_final_byte() {
    for valid in [
        "0".repeat(MAX_HEADER_BYTES),
        ";".repeat(parameters::MAX_PARAMETERS - 1),
        ":".repeat(parameters::MAX_SUBPARAMETERS - 1),
        "65535".into(),
    ] {
        let stream = format!("\x1b[{valid}mZ");
        let events = through(Encoding::Utf8, false, &[stream.as_bytes()]);
        assert!(matches!(&events[..], [Seen::Csi(..), Seen::Print(text)] if text == "Z"));
    }
    for invalid in [
        "0".repeat(MAX_HEADER_BYTES + 1),
        ";".repeat(parameters::MAX_PARAMETERS),
        ":".repeat(parameters::MAX_SUBPARAMETERS),
        "65536".into(),
        "?25>3".into(),
        "1!3".into(),
    ] {
        let stream = format!("\x1b[{invalid}\x07m\x1b[2JZ");
        let bytes = stream.as_bytes();
        for split in 0..=bytes.len() {
            assert_eq!(
                through(Encoding::Utf8, false, &[&bytes[..split], &bytes[split..]]),
                [
                    Seen::Csi(None, values(&[Some(2)]), vec![], b'J'),
                    Seen::Print("Z".into())
                ],
                "{invalid:?}, split {split}"
            );
        }
    }
}

#[test]
fn rejected_escape_and_dcs_header_cannot_execute_a_bell() {
    let oversized = format!("\x1b{}\x07cZ", " ".repeat(MAX_HEADER_BYTES + 1));
    assert_eq!(
        through(Encoding::Utf8, false, &[oversized.as_bytes()]),
        [Seen::Print("Z".into())]
    );
    assert_eq!(
        through(Encoding::Utf8, false, &[b"\x1bP1\x07qDATA\x1b\\Z"]),
        [
            Seen::Dcs(values(&[Some(1)]), vec![], b'q', b"DATA".to_vec()),
            Seen::Print("Z".into()),
        ]
    );
}

#[test]
fn valid_strings_are_bounded_and_oversized_strings_can_recover() {
    let title = "A".repeat(MAX_STRING_BYTES - 2);
    let exact = format!("\x1b]2;{title}\x07Z");
    assert_eq!(
        through(Encoding::Utf8, false, &[exact.as_bytes()]),
        [Seen::Osc(2, title.clone()), Seen::Print("Z".into())]
    );
    let data = "B".repeat(MAX_STRING_BYTES);
    let exact = format!("\x1bPq{data}\x1b\\Z");
    assert_eq!(
        through(Encoding::Utf8, false, &[exact.as_bytes()]),
        [
            Seen::Dcs(vec![], vec![], b'q', data.as_bytes().to_vec()),
            Seen::Print("Z".into())
        ]
    );
    for (head, terminator) in [
        ("\x1b]2;", "\x07"),
        ("\x1b]2;", "\x1b\\"),
        ("\x1b]2;", "\x18"),
        ("\x1bPq", "\x1b\\"),
        ("\x1bPq", "\x1a"),
    ] {
        let oversized = format!("{head}{data}extra{terminator}Z");
        let bytes = oversized.as_bytes();
        let split = bytes.len() - 2;
        assert_eq!(
            through(Encoding::Utf8, false, &[&bytes[..split], &bytes[split..]]),
            [Seen::Print("Z".into())]
        );
    }
}

#[test]
fn cancellation_and_new_escape_abandon_incomplete_commands() {
    let cases: &[&[u8]] = &[
        b"\x1b[1234\x18Z",
        b"\x1b[?25\x1aZ",
        b"\x1b[?25>\x1b[2JZ",
        b"\x1b]2;incomplete\x1b[2JZ",
        b"\x1bPqDCS\x1b[2JZ",
        b"\x1bP?25>\x07DCS\x1b[2JZ",
        b"\x1b( \x1b[2JZ",
    ];
    let only_z = vec![Seen::Print("Z".into())];
    let with_erase = vec![
        Seen::Csi(None, values(&[Some(2)]), vec![], b'J'),
        Seen::Print("Z".into()),
    ];
    for (index, bytes) in cases.iter().enumerate() {
        for split in 0..=bytes.len() {
            let expected = if index < 2 { &only_z } else { &with_erase };
            assert_eq!(
                &through(Encoding::Utf8, false, &[&bytes[..split], &bytes[split..]]),
                expected
            );
        }
    }
}

#[test]
fn unsupported_strings_and_failed_titles_do_not_publish_host_content() {
    let bytes = b"\x1bXsos\x07sos\x1b\\\x1b^pm\x1b\\\x1b_apc\x1b\\\x1b]untrusted;name\x07\x1b]65536;ignored\x07Z";
    assert_eq!(
        through(Encoding::Utf8, false, &[bytes]),
        [Seen::Print("Z".into())]
    );
    let mut parser = Parser::new(Encoding::Utf8).unwrap();
    let mut diagnostics = String::new();
    for &byte in b"\x1b[12345m\x1b]2;PRIVATE\x07\x1bPqPRIVATE\x1b\\" {
        parser
            .push(byte, &mut |event| {
                use std::fmt::Write as _;
                write!(diagnostics, "{event:?}").unwrap();
            })
            .unwrap();
    }
    assert!(!diagnostics.contains("PRIVATE"));
    assert!(!diagnostics.contains("12345"));
}
