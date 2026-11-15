use std::collections::HashSet;
use ts5250_base::{
    device_env::{KatakanaVariant, device_env_for},
    errors::{describe_socket_error, with_socket_hint},
    evidence_fonts::{EVIDENCE_FONTS, STD_MONO_STACK, evidence_font_index},
    tcp_keepalive::{
        KeepAliveError, TCP_KEEPALIVE_DEFAULTS, TcpKeepAliveOptions, tcp_keep_alive_args,
    },
};

#[test]
fn device_declarations_keep_protocol_values_and_supported_aliases() {
    for (ccsid, keyboard, page, charset) in [
        (37, "USB", 37, 697),
        (273, "AGB", 273, 697),
        (930, "JKB", 290, 1172),
        (5026, "JKB", 290, 1172),
        (939, "JPB", 1027, 1172),
        (931, "JEB", 1027, 1172),
        (5035, "JEB", 1027, 1172),
        (1399, "JPE", 1027, 32000),
    ] {
        let value = device_env_for(ccsid, None).unwrap();
        assert_eq!(
            (value.kbd_type, value.code_page, value.char_set),
            (keyboard, page, charset)
        );
    }
    assert_eq!(
        device_env_for(930, Some(KatakanaVariant::Katakana))
            .unwrap()
            .char_set,
        332
    );
    assert_eq!(
        device_env_for(930, Some(KatakanaVariant::KatakanaEx))
            .unwrap()
            .char_set,
        1172
    );
    assert_eq!(
        device_env_for(5026, Some(KatakanaVariant::Katakana))
            .unwrap()
            .char_set,
        1172
    );
    assert_eq!(device_env_for(0, None), None);
}

#[test]
fn font_candidates_have_unique_ids_and_a_complete_fallback() {
    assert_eq!(EVIDENCE_FONTS.len(), 7);
    let mut ids = HashSet::new();
    for (index, font) in EVIDENCE_FONTS.iter().enumerate() {
        assert!(ids.insert(font.id));
        assert!(!font.label.is_empty());
        assert!(font.stack.ends_with(STD_MONO_STACK));
        assert_eq!(evidence_font_index(Some(font.id)), index);
    }
    assert_eq!(evidence_font_index(None), 0);
    assert_eq!(evidence_font_index(Some("unknown")), 0);
}

#[test]
fn socket_diagnostics_accept_native_strings_without_inventing_unknown_hints() {
    let hint = describe_socket_error(Some("ECONNREFUSED")).unwrap();
    assert!(!hint.is_empty());
    assert_eq!(
        with_socket_hint("接続できません😀", Some("ECONNREFUSED")),
        format!("接続できません😀 — {hint}")
    );
    for code in [None, Some("unknown"), Some("econnrefused"), Some("")] {
        assert_eq!(describe_socket_error(code), None);
        assert_eq!(with_socket_hint("元のmessage", code), "元のmessage");
    }
}

#[test]
fn keepalive_validates_finite_integer_units_and_boundaries() {
    let defaults = tcp_keep_alive_args(TcpKeepAliveOptions::default()).unwrap();
    assert_eq!(defaults, TCP_KEEPALIVE_DEFAULTS);
    assert!(defaults.enabled());
    for (time, count) in [(1000.0, 1.0), (32767000.0, 127.0), (60000.0, 10.0)] {
        let args = tcp_keep_alive_args(TcpKeepAliveOptions {
            initial_delay_ms: Some(time),
            interval_ms: Some(time),
            count: Some(count),
        })
        .unwrap();
        assert_eq!(f64::from(args.initial_delay_ms()), time);
        assert_eq!(f64::from(args.interval_ms()), time);
        assert_eq!(f64::from(args.count()), count);
    }
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.0,
        -1.0,
        0.0,
        999.0,
        1000.5,
        1001.0,
        32768000.0,
    ] {
        for initial in [true, false] {
            let mut options = TcpKeepAliveOptions::default();
            if initial {
                options.initial_delay_ms = Some(bad);
            } else {
                options.interval_ms = Some(bad);
            }
            assert_eq!(tcp_keep_alive_args(options), Err(KeepAliveError::Time));
        }
    }
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.0,
        -1.0,
        0.0,
        1.5,
        128.0,
    ] {
        assert_eq!(
            tcp_keep_alive_args(TcpKeepAliveOptions {
                count: Some(bad),
                ..Default::default()
            }),
            Err(KeepAliveError::Count)
        );
    }
}
