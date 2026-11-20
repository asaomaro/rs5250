use super::*;

#[derive(Debug, Eq, PartialEq)]
enum Seen {
    Data(u8),
    Wire(Vec<u8>),
    Warning(Warning),
}

fn read(telnet: &mut Telnet, bytes: &[u8]) -> Vec<Seen> {
    bytes
        .iter()
        .filter_map(|&byte| telnet.push(byte))
        .map(|event| match event {
            Event::Byte(byte) => Seen::Data(byte),
            Event::Send(bytes) => Seen::Wire(bytes.expose().to_vec()),
            Event::Warning(reason) => Seen::Warning(reason),
        })
        .collect()
}

fn host_sub(code: u8, bytes: &[u8]) -> Vec<u8> {
    let mut result = vec![255, 250, code];
    result.extend(bytes);
    result.extend([255, 240]);
    result
}

fn units(telnet: &Telnet, input: &[u8]) -> Vec<Vec<u8>> {
    telnet
        .application_units(input)
        .map(|unit| unit.expose().to_vec())
        .collect()
}

#[test]
fn options_and_application_bytes_keep_their_order_across_every_split() {
    let data = [
        b'A',
        255,
        WILL,
        ECHO,
        b'B',
        255,
        255,
        255,
        DO,
        TERMINAL_TYPE,
        255,
        250,
        TERMINAL_TYPE,
        SEND,
        255,
        240,
        b'C',
        255,
        241,
    ];
    let expected = [
        Seen::Data(b'A'),
        Seen::Wire(vec![255, DO, ECHO]),
        Seen::Data(b'B'),
        Seen::Data(255),
        Seen::Wire(vec![255, WILL, TERMINAL_TYPE]),
        Seen::Wire(host_sub(TERMINAL_TYPE, b"\x00xterm-256color")),
        Seen::Data(b'C'),
    ];
    for split in 0..=data.len() {
        let mut telnet = Telnet::new(Options::generic(), Size::STANDARD);
        let mut output = read(&mut telnet, &data[..split]);
        output.extend(read(&mut telnet, &data[split..]));
        assert_eq!(output, expected, "split {split}");
        assert!(telnet.host_echoes());
        assert_eq!(telnet.terminal_type(), Some("xterm-256color"));
        assert_eq!(telnet.finish(), Ok(()));
    }
}

#[test]
fn agreement_is_directional_and_only_transitions_produce_responses() {
    let mut telnet = Telnet::new(Options::generic(), Size::STANDARD);
    assert_eq!(
        read(
            &mut telnet,
            &[255, WILL, ECHO, 255, WILL, ECHO, 255, WILL, SGA]
        ),
        [
            Seen::Wire(vec![255, DO, ECHO]),
            Seen::Wire(vec![255, DO, SGA])
        ]
    );
    assert!(telnet.host_echoes());
    assert!(telnet.host_suppresses_go_ahead());

    assert_eq!(
        read(
            &mut telnet,
            &[255, DO, ECHO, 255, WONT, ECHO, 255, WONT, ECHO]
        ),
        [
            Seen::Wire(vec![255, WONT, ECHO]),
            Seen::Wire(vec![255, DONT, ECHO])
        ]
    );
    assert!(!telnet.host_echoes());
    assert_eq!(
        read(
            &mut telnet,
            &[255, WILL, NAWS, 255, WILL, NAWS, 255, WONT, NAWS]
        ),
        [Seen::Wire(vec![255, DONT, NAWS])]
    );

    read(&mut telnet, &[255, DO, BINARY]);
    assert!(telnet.outbound_binary());
    assert!(!telnet.inbound_binary());
    read(&mut telnet, &[255, WILL, BINARY]);
    assert!(telnet.inbound_binary());
    read(&mut telnet, &[255, DONT, BINARY]);
    assert!(telnet.inbound_binary());
    assert!(!telnet.outbound_binary());

    let mut denied = Telnet::new(Options::generic().with_binary(false), Size::STANDARD);
    assert_eq!(
        read(&mut denied, &[255, DO, BINARY, 255, WILL, BINARY]),
        [
            Seen::Wire(vec![255, WONT, BINARY]),
            Seen::Wire(vec![255, DONT, BINARY])
        ]
    );
}

#[test]
fn terminal_type_candidates_mark_end_and_track_the_last_sent_value() {
    let opts = Options::generic()
        .with_terminal_types(&["XTERM", "VT220"])
        .unwrap();
    let mut telnet = Telnet::new(opts, Size::STANDARD);
    let query = host_sub(TERMINAL_TYPE, &[SEND]);
    assert_eq!(telnet.terminal_type(), None);
    assert!(read(&mut telnet, &query).is_empty());
    read(&mut telnet, &[255, DO, TERMINAL_TYPE]);
    for expected in ["XTERM", "VT220", "VT220", "XTERM"] {
        let mut body = vec![0];
        body.extend(expected.as_bytes());
        assert_eq!(
            read(&mut telnet, &query),
            [Seen::Wire(host_sub(TERMINAL_TYPE, &body))]
        );
        assert_eq!(telnet.terminal_type(), Some(expected));
    }
    read(&mut telnet, &[255, DONT, TERMINAL_TYPE]);
    assert_eq!(telnet.terminal_type(), None);
    assert!(read(&mut telnet, &query).is_empty());
    read(&mut telnet, &[255, DO, TERMINAL_TYPE]);
    assert_eq!(
        read(&mut telnet, &query),
        [Seen::Wire(host_sub(TERMINAL_TYPE, b"\x00XTERM"))]
    );
}

#[test]
fn naws_announces_the_latest_dimensions_on_agreement_and_reagreement() {
    let mut telnet = Telnet::new(Options::generic(), Size::STANDARD);
    assert!(telnet.resize(Size::new(255, 255).unwrap()).is_none());
    assert_eq!(
        read(&mut telnet, &[255, DO, NAWS]),
        [Seen::Wire(vec![
            255, WILL, NAWS, 255, 250, NAWS, 0, 255, 255, 0, 255, 255, 255, 240
        ])]
    );
    assert!(read(&mut telnet, &[255, DO, NAWS]).is_empty());
    let resized = telnet.resize(Size::new(25, 300).unwrap()).unwrap();
    assert_eq!(resized.expose(), [255, 250, NAWS, 1, 44, 0, 25, 255, 240]);
    assert!(telnet.resize(Size::new(25, 300).unwrap()).is_none());
    assert_eq!(
        read(&mut telnet, &[255, DONT, NAWS]),
        [Seen::Wire(vec![255, WONT, NAWS])]
    );
    assert!(telnet.resize(Size::new(30, 120).unwrap()).is_none());
    assert_eq!(
        read(&mut telnet, &[255, DO, NAWS]),
        [Seen::Wire(vec![
            255, WILL, NAWS, 255, 250, NAWS, 0, 120, 0, 30, 255, 240
        ])]
    );
    assert_eq!(telnet.size(), Size::new(30, 120).unwrap());
}

#[test]
fn ibm_i_only_exposes_configured_device_variables_requested_by_the_peer() {
    let mut telnet = Telnet::new(
        Options::ibm_i(37, Some("FIXTURE01")).unwrap(),
        Size::STANDARD,
    );
    let request = host_sub(NEW_ENVIRON, &[SEND]);
    assert!(read(&mut telnet, &request).is_empty());
    read(
        &mut telnet,
        &[
            255,
            DO,
            NEW_ENVIRON,
            255,
            DO,
            TERMINAL_TYPE,
            255,
            DO,
            TERMINAL_SPEED,
        ],
    );
    assert_eq!(
        read(&mut telnet, &request),
        [Seen::Wire(host_sub(
            NEW_ENVIRON,
            b"\x00\x03DEVNAME\x01FIXTURE01\x03KBDTYPE\x01USB\x03CODEPAGE\x0137\x03CHARSET\x01697"
        ))]
    );
    let selective = host_sub(
        NEW_ENVIRON,
        b"\x01\x03CHARSET\x00DEVNAME\x03CODEPAGE\x03CHARSET\x03UNSUPPORTED",
    );
    assert_eq!(
        read(&mut telnet, &selective),
        [Seen::Wire(host_sub(
            NEW_ENVIRON,
            b"\x00\x03CHARSET\x01697\x00DEVNAME\x03CODEPAGE\x0137\x03CHARSET\x01697\x03UNSUPPORTED"
        ))]
    );
    assert_eq!(
        read(
            &mut telnet,
            &host_sub(NEW_ENVIRON, b"\x01\x03DEVNAME_TOO_LONG\x03USER")
        ),
        [Seen::Wire(host_sub(
            NEW_ENVIRON,
            b"\x00\x03DEVNAME_TOO_LONG\x03USER"
        ))]
    );
    assert_eq!(
        read(
            &mut telnet,
            &host_sub(NEW_ENVIRON, b"\x01\x03NAME\x02\x01\xff\xff")
        ),
        [Seen::Wire(host_sub(
            NEW_ENVIRON,
            b"\x00\x03NAME\x02\x01\xff\xff"
        ))]
    );
    for malformed in [&b"\x01\x03DEVNAME\x02"[..], &b"\x01\x03CODE\x02PAGE"[..]] {
        assert_eq!(
            read(&mut telnet, &host_sub(NEW_ENVIRON, malformed)),
            [Seen::Warning(Warning::MalformedSubnegotiation)]
        );
    }
    assert_eq!(
        read(&mut telnet, &host_sub(TERMINAL_SPEED, &[SEND])),
        [Seen::Wire(host_sub(TERMINAL_SPEED, b"\x0038400,38400"))]
    );
    assert_eq!(
        read(&mut telnet, &host_sub(TERMINAL_TYPE, &[SEND])),
        [Seen::Wire(host_sub(TERMINAL_TYPE, b"\x00VT220"))]
    );
    let generic = Options::generic();
    assert!(!generic.is_ibm_i());
    let mut generic = Telnet::new(generic, Size::STANDARD);
    read(&mut generic, &[255, DO, NEW_ENVIRON]);
    assert_eq!(
        read(&mut generic, &request),
        [Seen::Wire(host_sub(NEW_ENVIRON, &[0]))]
    );
    assert_eq!(units(&generic, b"\r"), [vec![b'\r', 0]]);
}

#[test]
fn environment_reply_expansion_is_bounded_even_for_valid_requests() {
    let mut telnet = Telnet::new(Options::ibm_i(37, None).unwrap(), Size::STANDARD);
    read(&mut telnet, &[255, DO, NEW_ENVIRON]);
    let mut all_many_times = vec![SEND];
    all_many_times.extend(std::iter::repeat_n(3, 4095));
    let mut bytes = host_sub(NEW_ENVIRON, &all_many_times);
    bytes.push(b'N');
    assert_eq!(
        read(&mut telnet, &bytes),
        [
            Seen::Warning(Warning::SubnegotiationLimit),
            Seen::Data(b'N')
        ]
    );
}

#[test]
fn nvt_cr_and_iac_are_grouped_without_mixing_binary_directions() {
    for (options, plain_cr) in [
        (Options::generic(), vec![b'\r', 0]),
        (Options::ibm_i(37, None).unwrap(), vec![b'\r']),
    ] {
        let mut telnet = Telnet::new(options, Size::STANDARD);
        let content = b"\r\n\rA\xff";
        assert_eq!(
            units(&telnet, content),
            [b"\r\n".to_vec(), plain_cr, b"A".to_vec(), vec![255, 255]]
        );
        assert_eq!(
            read(&mut telnet, &[b'\r', 255, WILL, ECHO, 0, b'\r', b'\n']),
            [
                Seen::Data(b'\r'),
                Seen::Wire(vec![255, DO, ECHO]),
                Seen::Data(b'\r'),
                Seen::Data(b'\n')
            ]
        );
        read(&mut telnet, &[255, WILL, BINARY]);
        assert_eq!(
            read(&mut telnet, b"\r\x00"),
            [Seen::Data(b'\r'), Seen::Data(0)]
        );
        assert!(!telnet.outbound_binary());
        read(&mut telnet, &[255, DO, BINARY]);
        assert_eq!(
            units(&telnet, content),
            [
                b"\r\n".to_vec(),
                b"\r".to_vec(),
                b"A".to_vec(),
                vec![255, 255]
            ]
        );
        read(&mut telnet, &[255, WONT, BINARY]);
        assert_eq!(read(&mut telnet, b"\r\x00"), [Seen::Data(b'\r')]);
    }
}

#[test]
fn bounded_subnegotiation_discards_through_its_end_then_recovers() {
    let mut telnet = Telnet::new(Options::generic(), Size::STANDARD);
    let mut frame = vec![255, 250, 99];
    for _ in 0..4096 {
        frame.extend([255, 255]);
    }
    let mut exact = frame.clone();
    exact.extend([255, 240, b'K']);
    assert_eq!(read(&mut telnet, &exact), [Seen::Data(b'K')]);
    frame.extend([b'X', 255, 255, 240, 255, 240, b'C']);
    assert_eq!(
        read(&mut telnet, &frame),
        [
            Seen::Warning(Warning::SubnegotiationLimit),
            Seen::Data(b'C')
        ]
    );
    assert_eq!(
        read(
            &mut telnet,
            &[
                255, 250, 255, 240, b'D', 255, 250, 99, 255, DO, 7, 255, 240, b'E'
            ]
        ),
        [
            Seen::Warning(Warning::MalformedSubnegotiation),
            Seen::Data(b'D'),
            Seen::Warning(Warning::MalformedSubnegotiation),
            Seen::Data(b'E')
        ]
    );
    assert_eq!(telnet.finish(), Ok(()));
}

#[test]
fn eof_checks_every_truncated_framer_state_and_diagnostics_hide_data() {
    for bad in [
        &[255][..],
        &[255, DO],
        &[255, 250],
        &[255, 250, 39, 1],
        &[255, 250, 39, 255],
    ] {
        let mut telnet = Telnet::new(Options::generic(), Size::STANDARD);
        assert!(read(&mut telnet, bad).is_empty());
        assert_eq!(telnet.finish(), Err(Warning::IncompleteCommand));
    }
    let options = Options::ibm_i(37, Some("FIXTURE01"))
        .unwrap()
        .with_terminal_types(&["SYNTHETIC-PRIVATE"])
        .unwrap();
    let spelling = format!("{options:?}");
    assert!(!spelling.contains("FIXTURE01"));
    assert!(!spelling.contains("SYNTHETIC-PRIVATE"));
    assert_eq!(format!("{:?}", Event::Byte(123)), "Byte");
}

#[test]
fn configuration_checks_bounds_before_retaining_names() {
    for invalid in [
        &[][..],
        &[""],
        &["xterm", "XTERM"],
        &["VT 220"],
        &["クライアント"],
    ] {
        assert!(matches!(
            Options::generic().with_terminal_types(invalid),
            Err(InvalidOptions::TerminalTypes)
        ));
    }
    assert!(
        Options::generic()
            .with_terminal_types(&[&"x".repeat(41)])
            .is_err()
    );
    assert!(
        Options::generic()
            .with_terminal_types(&["X1", "X2", "X3", "X4", "X5", "X6", "X7", "X8", "X9"])
            .is_err()
    );
    assert!(matches!(
        Options::ibm_i(65535, None),
        Err(InvalidOptions::Ccsid)
    ));
    for invalid in [" x", "as400", "ABCDEFGHIJK", "K\n", "Ａ"] {
        assert!(matches!(
            Options::ibm_i(37, Some(invalid)),
            Err(InvalidOptions::DeviceName)
        ));
    }
}
