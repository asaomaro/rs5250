use super::*;
use crate::{
    geometry::Model,
    terminal::{Family, HostProfile, TerminalError},
};

fn options() -> TerminalOptions {
    TerminalOptions::new(Model::Two, 37, HostProfile::Generic).unwrap()
}

fn feed(engine: &mut Engine, data: &[u8]) -> Result<Vec<Event>, TelnetError> {
    let mut events = Vec::new();
    for &byte in data {
        events.extend(engine.push(byte)?);
    }
    Ok(events)
}

fn sends(events: &[Event]) -> Vec<&[u8]> {
    events
        .iter()
        .map(|event| match event {
            Event::Send(bytes) => bytes.expose(),
            _ => panic!("expected negotiation response"),
        })
        .collect()
}

fn sub(code: u8, body: &[u8]) -> Vec<u8> {
    let mut result = vec![255, 250, code];
    for &byte in body {
        result.push(byte);
        if byte == 255 {
            result.push(255);
        }
    }
    result.extend_from_slice(&[255, 240]);
    result
}

fn basic(engine: &mut Engine) {
    let first = feed(engine, &[255, 253, 25, 255, 251, 25, 255, 253, 0]).unwrap();
    assert_eq!(
        sends(&first),
        [[255, 251, 25], [255, 253, 25], [255, 251, 0]]
    );
    assert_eq!(engine.mode(), Mode::Negotiating);
    let final_option = feed(engine, &[255, 251, 0]).unwrap();
    assert_eq!(sends(&final_option), [[255, 253, 0]]);
    assert_eq!(engine.mode(), Mode::Basic3270);
}

fn drive_e_to_functions(engine: &mut Engine, requested: &[u8]) {
    let events = feed(engine, &[255, 253, 40]).unwrap();
    assert_eq!(sends(&events), [[255, 251, 40]]);
    let events = feed(engine, &sub(40, &[8, 2])).unwrap();
    assert_eq!(sends(&events), [sub(40, requested)]);
    assert_eq!(engine.mode(), Mode::Negotiating);
    let events = feed(engine, &sub(40, b"\x02\x04IBM-3278-2-E\x01POOLLU")).unwrap();
    assert_eq!(sends(&events), [sub(40, &[3, 7])]);
    assert_eq!(engine.expose_assigned_device(), None);
}

#[test]
fn bilateral_binary_and_eor_allow_basic_display_without_terminal_type() {
    let mut engine = Engine::new(options());
    assert_eq!(feed(&mut engine, b"X").unwrap(), [Event::Greeting(b'X')]);
    basic(&mut engine);
    assert!(
        feed(&mut engine, &[255, 251, 25, 255, 253, 0])
            .unwrap()
            .is_empty()
    );
    let events = feed(&mut engine, &[0xf5, 0xc3, 255, 255, 255, 239]).unwrap();
    let [
        Event::Display {
            bytes,
            reset: false,
        },
    ] = events.as_slice()
    else {
        panic!("expected display");
    };
    assert_eq!(bytes.expose(), [0xf5, 0xc3, 255]);
    assert_eq!(
        engine.encode_display(&[0x7d, 255]).unwrap().expose(),
        [0x7d, 255, 255, 255, 239]
    );
    assert!(feed(&mut engine, &[255, 239]).unwrap().is_empty());
    assert_eq!(engine.finish(), Ok(()));
}

#[test]
fn terminal_type_is_answered_when_requested_and_generic_resource_is_basic_suffix() {
    let mut engine = Engine::new(
        TerminalOptions::new(Model::Four, 37, HostProfile::Generic)
            .unwrap()
            .with_family(Family::Ibm3279)
            .with_extended_stream(false)
            .with_name("RESOURCE")
            .unwrap(),
    );
    let events = feed(&mut engine, &[255, 253, 24]).unwrap();
    assert_eq!(sends(&events), [[255, 251, 24]]);
    let events = feed(&mut engine, &sub(24, &[1])).unwrap();
    assert_eq!(sends(&events), [sub(24, b"\0IBM-3279-4@RESOURCE")]);
    assert_eq!(engine.mode(), Mode::Negotiating);
}

#[test]
fn enhanced_functions_establish_the_mode_without_basic_option_negotiation() {
    for server_accepts in [true, false] {
        let mut engine = Engine::new(
            options()
                .with_family(Family::Ibm3279)
                .with_name("POOL")
                .unwrap(),
        );
        drive_e_to_functions(&mut engine, b"\x02\x07IBM-3278-2-E\x01POOL");
        if server_accepts {
            assert!(feed(&mut engine, &sub(40, &[3, 4])).unwrap().is_empty());
        } else {
            let events = feed(&mut engine, &sub(40, &[3, 7, 0, 2, 4, 5])).unwrap();
            assert_eq!(sends(&events), [sub(40, &[3, 7])]);
            let events = feed(&mut engine, &sub(40, &[3, 7])).unwrap();
            assert_eq!(sends(&events), [sub(40, &[3, 4])]);
        }
        assert_eq!(engine.mode(), Mode::Extended3270);
        assert_eq!(engine.expose_assigned_device(), Some("POOLLU"));
        let display = [0, 0, 0, 255, 255, 3, 0xf5, 255, 239];
        let events = feed(&mut engine, &display).unwrap();
        let [
            Event::Display {
                bytes,
                reset: false,
            },
        ] = events.as_slice()
        else {
            panic!("expected extended display");
        };
        assert_eq!(bytes.expose(), [0xf5]);
        assert_eq!(
            engine.encode_display(&[0xff]).unwrap().expose(),
            [0, 0, 0, 0, 0, 255, 255, 255, 239]
        );
    }
}

#[test]
fn extended_nvt_stays_out_of_the_display_until_a_mode_reset() {
    let mut engine = Engine::new(options());
    drive_e_to_functions(&mut engine, b"\x02\x07IBM-3278-2-E");
    feed(&mut engine, &sub(40, &[3, 4])).unwrap();
    assert_eq!(engine.encode_nvt(b"A"), Err(TelnetError::WrongMode));
    for reset in [true, false] {
        let events = feed(&mut engine, &[5, 0, 0, 0, 0, b'A', 255, 239]).unwrap();
        let [
            Event::Nvt {
                bytes,
                reset: changed,
            },
        ] = events.as_slice()
        else {
            panic!("expected NVT");
        };
        assert_eq!(bytes.expose(), b"A");
        assert_eq!(*changed, reset);
        assert_eq!(engine.mode(), Mode::ExtendedNvt);
        assert_eq!(engine.encode_display(b"A"), Err(TelnetError::WrongMode));
        assert_eq!(
            engine.encode_nvt(&[0xff]).unwrap().expose(),
            [5, 0, 0, 0, 0, 255, 255, 255, 239]
        );
    }
    let events = feed(&mut engine, &[0, 0, 0, 0, 0, 0xf5, 255, 239]).unwrap();
    assert!(matches!(
        events.as_slice(),
        [Event::Display { reset: true, .. }]
    ));
    assert_eq!(engine.mode(), Mode::Extended3270);
}

#[test]
fn enhanced_rejection_and_invalid_function_agreement_retire_the_engine() {
    for (body, expected) in [
        (&[2, 6, 5, 1][..], TelnetError::DeviceRejected(1)),
        (
            b"\x02\x04IBM-3278-3-E\x01LU1".as_slice(),
            TelnetError::InvalidSubnegotiation,
        ),
        (
            b"\x02\x04IBM-3278-2-E\x01".as_slice(),
            TelnetError::InvalidSubnegotiation,
        ),
        (&[3, 4][..], TelnetError::UnexpectedNegotiation),
    ] {
        let mut engine = Engine::new(options());
        feed(&mut engine, &[255, 253, 40]).unwrap();
        feed(&mut engine, &sub(40, &[8, 2])).unwrap();
        assert_eq!(feed(&mut engine, &sub(40, body)), Err(expected));
        assert_eq!(engine.mode(), Mode::Closed);
        assert_eq!(engine.push(0), Err(TelnetError::Closed));
        assert_eq!(engine.expose_assigned_device(), None);
        assert_eq!(engine.finish(), Err(TelnetError::Closed));
    }
    let mut engine = Engine::new(options());
    drive_e_to_functions(&mut engine, b"\x02\x07IBM-3278-2-E");
    feed(&mut engine, &sub(40, &[3, 7, 2])).unwrap();
    assert_eq!(
        feed(&mut engine, &sub(40, &[3, 7, 2])),
        Err(TelnetError::UnexpectedNegotiation)
    );
}

#[test]
fn ibm_i_controls_environment_and_names_without_inferring_a_host_from_option_39() {
    let mut engine = Engine::new(
        TerminalOptions::new(Model::Two, 37, HostProfile::IbmI)
            .unwrap()
            .with_name("DEVICENAME")
            .unwrap(),
    );
    let events = feed(&mut engine, &[255, 253, 39, 255, 253, 24, 255, 253, 40]).unwrap();
    assert_eq!(
        sends(&events),
        [[255, 251, 39], [255, 251, 24], [255, 252, 40]]
    );
    let events = feed(&mut engine, &sub(24, &[1])).unwrap();
    assert_eq!(sends(&events), [sub(24, b"\0IBM-3278-2-E")]);
    let events = feed(
        &mut engine,
        &sub(
            39,
            b"\x01\x03CODEPAGE\x00USER\x03KBDTYPE\x03DEVNAME\x03CHARSET",
        ),
    )
    .unwrap();
    let expected = sub(39, b"\0\x03CODEPAGE\x0137\x00USER\x03KBDTYPE\x01USB\x03DEVNAME\x01DEVICENAME\x03CHARSET\x01697");
    assert_eq!(sends(&events), [expected]);
    let events = feed(&mut engine, &sub(39, &[1, 0, 3])).unwrap();
    assert_eq!(
        sends(&events),
        [sub(
            39,
            b"\0\x03KBDTYPE\x01USB\x03CODEPAGE\x0137\x03CHARSET\x01697\x03DEVNAME\x01DEVICENAME"
        )]
    );
    let mut generic = Engine::new(options());
    feed(&mut generic, &[255, 253, 39]).unwrap();
    let events = feed(
        &mut generic,
        &sub(39, b"\x01\x03CODEPAGE\x03A\x02\x01\xffZ\x00USER"),
    )
    .unwrap();
    assert_eq!(
        sends(&events),
        [sub(39, b"\0\x03CODEPAGE\x03A\x02\x01\xffZ\x00USER")]
    );
}

#[test]
fn disabled_and_duplicate_offers_do_not_start_negotiation() {
    let mut engine = Engine::new(options().with_tn3270e(false));
    assert_eq!(
        sends(&feed(&mut engine, &[255, 253, 40, 255, 253, 40]).unwrap()),
        [[255, 252, 40]]
    );
    basic(&mut engine);
    assert_eq!(
        feed(&mut engine, &[255, 254, 25]),
        Err(TelnetError::NegotiationLost)
    );
    assert_eq!(engine.mode(), Mode::Closed);
    assert_eq!(
        TerminalOptions::new(Model::Two, 290, HostProfile::IbmI).unwrap_err(),
        TerminalError::MissingIbmIEnvironment
    );
    assert_eq!(
        options().with_name("BAD\nNAME").unwrap_err(),
        TerminalError::InvalidResourceName
    );
}

#[test]
fn partial_or_oversized_records_never_become_display_events() {
    for ending in [None, Some(255)] {
        let mut engine = Engine::new(options());
        basic(&mut engine);
        for _ in 0..MAX_RECORD_BYTES {
            assert_eq!(engine.push(0x7d), Ok(None));
        }
        assert_eq!(
            engine.encode_display(&vec![0; MAX_RECORD_BYTES + 1]),
            Err(TelnetError::RecordLimit)
        );
        if let Some(ending) = ending {
            assert_eq!(engine.push(ending), Ok(None));
            assert_eq!(engine.push(255), Err(TelnetError::RecordLimit));
        } else {
            assert_eq!(engine.finish(), Err(TelnetError::TruncatedRecord));
        }
    }
    let mut engine = Engine::new(options());
    basic(&mut engine);
    feed(&mut engine, &[0xf5]).unwrap();
    assert_eq!(
        feed(&mut engine, &[255, 253, 40]),
        Err(TelnetError::UnexpectedNegotiation)
    );
}

#[test]
fn premature_and_disallowed_extended_records_have_distinct_errors() {
    let mut engine = Engine::new(options());
    assert_eq!(
        feed(&mut engine, &[255, 239]),
        Err(TelnetError::PrematureRecord)
    );
    for (record, error) in [
        (&[0, 0, 255, 239][..], TelnetError::TruncatedRecord),
        (
            &[3, 0, 0, 0, 0, 255, 239][..],
            TelnetError::UnsupportedDataType,
        ),
    ] {
        let mut engine = Engine::new(options());
        drive_e_to_functions(&mut engine, b"\x02\x07IBM-3278-2-E");
        feed(&mut engine, &sub(40, &[3, 4])).unwrap();
        assert_eq!(feed(&mut engine, record), Err(error));
        assert_eq!(engine.mode(), Mode::Closed);
    }
}

#[test]
fn enhanced_host_can_confirm_a_terminal_type_without_an_assigned_name() {
    let mut engine = Engine::new(options());
    feed(&mut engine, &[255, 253, 40]).unwrap();
    feed(&mut engine, &sub(40, &[8, 2])).unwrap();
    let response = feed(&mut engine, &sub(40, b"\x02\x04IBM-3278-2-E")).unwrap();
    assert_eq!(sends(&response), [sub(40, &[3, 7])]);
    feed(&mut engine, &sub(40, &[3, 4])).unwrap();
    assert_eq!(engine.mode(), Mode::Extended3270);
    assert_eq!(engine.expose_assigned_device(), None);
    assert_eq!(engine.finish(), Ok(()));
}

#[test]
fn eof_after_complete_options_is_not_a_completed_negotiation() {
    for input in [&[255, 253, 25][..], &[255, 253, 40][..]] {
        let mut engine = Engine::new(options());
        feed(&mut engine, input).unwrap();
        assert_eq!(engine.finish(), Err(TelnetError::IncompleteNegotiation));
    }
    let mut extended = Engine::new(options());
    drive_e_to_functions(&mut extended, b"\x02\x07IBM-3278-2-E");
    assert_eq!(extended.finish(), Err(TelnetError::IncompleteNegotiation));
}
