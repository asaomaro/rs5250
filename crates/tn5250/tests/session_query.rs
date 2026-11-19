use ts5250_tn5250::{
    WireLimits,
    datastream::{
        DisplayConfig, DisplayState,
        effects::{Effect, QueryKind},
        error::{DisplayError, DisplayResource},
        limits::DisplayLimits,
        query_reply::{DisplayCapabilities, DisplayProfile, query_reply},
    },
    protocol::gds::{self, RecordOptions},
    telnet::{engine::TelnetEngine, options::TelnetOptions},
    terminal_type::ScreenSize,
};

fn decode_hex(value: &str) -> Vec<u8> {
    let (pairs, remainder) = value.as_bytes().as_chunks::<2>();
    assert!(remainder.is_empty());
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// Synthetic ACS captures include the unescaped GDS envelope and the following IAC EOR.
#[test]
fn standard_device_and_independent_charset_match_acs_wire_vectors() {
    let vectors = include_str!("data/session-query-replies.txt");
    let telnet = TelnetEngine::new(
        TelnetOptions::new("IBM-3179-2".encode_utf16().collect()),
        WireLimits::default(),
    )
    .unwrap();
    assert_eq!(vectors.lines().count(), 24);
    for line in vectors.lines() {
        let parts: Vec<_> = line.split_whitespace().collect();
        let [model, ccsid, unicode, kind, expected] = parts.as_slice() else {
            panic!("incorrect capability fixture shape");
        };
        let alternate = match *model {
            "2" => ScreenSize::Size24x80,
            "5" => ScreenSize::Size27x132,
            _ => panic!("unknown ACS display model"),
        };
        let kind = match *kind {
            "0" => QueryKind::DeviceCapabilities,
            "3" => QueryKind::CharsetSummary,
            "4" => QueryKind::Unicode,
            _ => panic!("unknown capability fixture kind"),
        };
        let capabilities = DisplayCapabilities {
            ccsid: ccsid.parse().unwrap(),
            alternate,
            unicode: unicode.parse().unwrap(),
            profile: DisplayProfile::Standard,
        };
        let expected = decode_hex(expected);
        let standard = query_reply(kind, capabilities).unwrap();
        assert_eq!(telnet.send_record(&standard).unwrap(), expected);
        if kind != QueryKind::DeviceCapabilities {
            let enhanced = query_reply(
                kind,
                DisplayCapabilities {
                    profile: DisplayProfile::Enhanced,
                    ..capabilities
                },
            )
            .unwrap();
            assert_eq!(telnet.send_record(&enhanced).unwrap(), expected);
        }
    }
}

fn display(limits: DisplayLimits) -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        limits,
    )
    .unwrap()
}

fn combined_query(first: &[u8], second: &[u8]) -> Vec<u8> {
    let input = [first, second].concat();
    gds::build_record(2, &input, RecordOptions::default()).unwrap()
}

/// The first bad D9/72 ends only this record. Its final sense follows prior processed commands.
#[test]
fn negative_query_stops_only_remaining_commands_and_follows_prior_replies() {
    const INVALID: &[u8] = &[4, 0xf3, 0, 6, 0xd9, 0x72, 0x80, 0];
    const DEVICE: &[u8] = &[4, 0xf3, 0, 5, 0xd9, 0x70, 0];
    let mut display = display(DisplayLimits::default());
    for (first, second, expected_device) in [
        (INVALID, DEVICE, false),
        (DEVICE, INVALID, true),
        (INVALID, INVALID, false),
    ] {
        let applied = display
            .apply_record(&combined_query(first, second))
            .unwrap();
        let [initial @ .., Effect::SendRecord(sense)] = applied.effects.as_ref() else {
            panic!("the negative response must end the effect list");
        };
        assert_eq!(initial.len(), usize::from(expected_device));
        if expected_device {
            assert!(matches!(
                initial[0],
                Effect::QueryRequest(QueryKind::DeviceCapabilities)
            ));
        }
        let expected = decode_hex("000e12a000000480000010050112");
        assert_eq!(sense.as_slice(), expected);
    }
    let a = display.apply_record(&combined_query(DEVICE, &[])).unwrap();
    assert!(matches!(
        a.effects.as_ref(),
        [Effect::QueryRequest(QueryKind::DeviceCapabilities)]
    ));
}

/// Building a negative reply uses the same bounded reply and effect storage as ordinary replies.
#[test]
fn negative_query_reply_obeys_the_display_limits() {
    const INVALID: &[u8] = &[4, 0xf3, 0, 6, 0xd9, 0x72, 0x80, 0];
    let mut display = display(DisplayLimits {
        max_reply_bytes: 13,
        ..Default::default()
    });
    let before = display.input_status();
    let error = display
        .apply_record(&combined_query(INVALID, &[]))
        .unwrap_err();
    assert_eq!(
        error,
        DisplayError::Limit {
            resource: DisplayResource::ReplyBytes,
            limit: 13
        }
    );
    assert_eq!(display.input_status(), before);
}

/// ENPTUI opens several host features together. Compare the whole enhanced reply,
/// including the independent Unicode and HTML DDS fields (webview-capabilities F1/F2).
#[test]
fn enhanced_device_capabilities_match_acs_wire_vectors() {
    let fixtures = include_str!("data/session-query-enptui.txt");
    let telnet = TelnetEngine::new(
        TelnetOptions::new("IBM-3179-2".encode_utf16().collect()),
        WireLimits::default(),
    )
    .unwrap();
    assert_eq!(fixtures.lines().count(), 8);
    const FIRST: usize = 13 + 50;
    const DBCS: usize = 13 + 58;
    for line in fixtures.lines() {
        let mut parts = line.split_whitespace();
        let alternate = match parts.next() {
            Some("2") => ScreenSize::Size24x80,
            Some("5") => ScreenSize::Size27x132,
            _ => panic!("unknown ACS model"),
        };
        let ccsid = parts.next().unwrap().parse().unwrap();
        let unicode = parts.next().unwrap().parse().unwrap();
        let enhanced = decode_hex(parts.next().unwrap());
        assert!(parts.next().is_none());
        assert_eq!(&enhanced[FIRST..FIRST + 2], &[0x0f, 0xc8]);
        let ideographic = u8::from(ccsid == 939);
        assert_eq!(&enhanced[DBCS..DBCS + 2], &[ideographic; 2]);
        assert_eq!(enhanced[13 + 65], 0);
        let native = query_reply(
            QueryKind::DeviceCapabilities,
            DisplayCapabilities {
                ccsid,
                alternate,
                unicode,
                profile: DisplayProfile::Enhanced,
            },
        )
        .unwrap();
        assert_eq!(telnet.send_record(&native).unwrap(), enhanced);
    }
}
