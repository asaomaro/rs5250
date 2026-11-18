//! Public API safety targets from native-tn5250-wire design/D3/D5/D6/D26.
//! These checks count actual events without the saved-goal driver's adjacent-Send projection.
use ts5250_tn5250::telnet::engine::{AuthToken, TelnetEngine, WireEvent};
use ts5250_tn5250::telnet::options::{AuthMode, TelnetOptions};
use ts5250_tn5250::{AuthOutcome, Resource, WireError, WireLimits};

const EOR: &[u8] = &[255, 239];
const EMPTY_ENV: &[u8] = &[255, 250, 39, 1, 255, 240];
const EMPTY_IS: &[u8] = &[255, 250, 39, 0, 255, 240];
const TT_REQUEST: &[u8] = &[255, 250, 24, 1, 255, 240];
const TT_REPLY: &[u8] = &[255, 250, 24, 0, 84, 255, 240];
fn options(auth: bool) -> TelnetOptions {
    let mut options = TelnetOptions::new(vec![84]);
    options.send_conf_rec = false;
    if auth {
        options.auth = AuthMode::Substitute {
            user: vec![85],
            password: vec![80],
        };
    }
    options
}
fn engine(auth: bool, limits: WireLimits) -> TelnetEngine {
    TelnetEngine::new(options(auth), limits).unwrap()
}
fn ready() -> AuthOutcome {
    AuthOutcome::Ready {
        client_seed: [7; 8],
        substitute: vec![65, 255],
    }
}
fn failed() -> AuthOutcome {
    AuthOutcome::Failed {
        client_seed: [9; 8],
    }
}
fn assert_bytes(event: &WireEvent, kind: &str, expected: &[u8]) {
    match (event, kind) {
        (WireEvent::Send(bytes), "send")
        | (WireEvent::Record(bytes), "record")
        | (WireEvent::NvtText(bytes), "nvt") => assert_eq!(bytes.as_slice(), expected),
        _ => panic!("unexpected event kind; expected {kind}"),
    }
}
fn token(events: &[WireEvent], expected_seed: Option<[u8; 8]>) -> AuthToken {
    assert_eq!(events.len(), 1);
    match &events[0] {
        WireEvent::AuthRequest { token, server_seed } => {
            assert_eq!(*server_seed, expected_seed);
            token.clone()
        }
        _ => panic!("expected one authentication request"),
    }
}
fn binary(engine: &mut TelnetEngine) {
    let local = engine.feed(&[255, 253, 0]).unwrap();
    assert_eq!(local.len(), 1);
    assert_bytes(&local[0], "send", &[255, 251, 0]);
    let remote = engine.feed(&[255, 251, 0]).unwrap();
    assert_eq!(remote.len(), 1);
    assert_bytes(&remote[0], "send", &[255, 253, 0]);
    assert!(engine.record_mode());
}
fn limit<T>(result: Result<T, WireError>, resource: Resource, expected_limit: usize) {
    match result {
        Err(WireError::LimitExceeded {
            resource: actual,
            limit,
        }) => {
            assert_eq!(actual, resource);
            assert_eq!(limit, expected_limit);
        }
        _ => panic!("expected the configured {resource:?} limit error"),
    }
}
fn closed<T>(result: Result<T, WireError>) {
    assert!(matches!(result, Err(WireError::Closed)));
}
fn stale<T>(result: Result<T, WireError>) {
    assert!(matches!(result, Err(WireError::StaleAuth)));
}

#[test]
fn caller_owned_nvt_record_and_send_bytes_outlive_input_changes_and_close() {
    let mut engine = engine(false, WireLimits::default());
    let mut input = vec![65, 66];
    let nvt = engine.feed(&input).unwrap();
    assert_eq!(nvt.len(), 1);
    input.fill(0);
    assert_bytes(&nvt[0], "nvt", &[65, 66]);
    binary(&mut engine);
    let send = engine.feed(TT_REQUEST).unwrap();
    assert_eq!(send.len(), 1);
    let mut record_input = vec![67, 255, 255];
    assert!(engine.feed(&record_input).unwrap().is_empty());
    record_input.fill(0);
    let record = engine.feed(EOR).unwrap();
    assert_eq!(record.len(), 1);
    engine.close();
    assert_bytes(&nvt[0], "nvt", &[65, 66]);
    assert_bytes(&record[0], "record", &[67, 255]);
    assert_bytes(&send[0], "send", TT_REPLY);
}

#[test]
fn both_close_paths_are_terminal_even_for_pending_auth_and_late_tokens() {
    for close in [
        TelnetEngine::close as fn(&mut TelnetEngine),
        TelnetEngine::send_failed,
    ] {
        let mut engine = engine(true, WireLimits::default());
        binary(&mut engine);
        let request = engine.feed(&[EMPTY_ENV, &[65, 255, 239]].concat()).unwrap();
        let token = token(&request, None);
        close(&mut engine);
        engine.close();
        engine.send_failed();
        assert!(engine.is_closed());
        assert_eq!(engine.option_state(0), (false, false));
        assert!(!engine.record_mode());
        closed(engine.feed(&[]));
        closed(engine.feed(&[65, 255, 239]));
        closed(engine.send_record(&[]));
        closed(engine.complete_auth(token, ready()));
    }
}

#[test]
fn foreign_and_replayed_tokens_leave_the_valid_pending_request_and_stash_intact() {
    let mut first = engine(true, WireLimits::default());
    let mut second = engine(true, WireLimits::default());
    let first_token = token(&first.feed(EMPTY_ENV).unwrap(), None);
    let second_token = token(&second.feed(EMPTY_ENV).unwrap(), None);
    assert_ne!(first_token, second_token);
    stale(first.complete_auth(second_token.clone(), ready()));
    assert!(!first.is_closed());
    assert!(first.feed(&[65, 66]).unwrap().is_empty());
    let result = first.complete_auth(first_token.clone(), ready()).unwrap();
    assert_eq!(result.len(), 2);
    assert_bytes(&result[0], "send", EMPTY_IS);
    assert_bytes(&result[1], "nvt", &[65, 66]);
    stale(first.complete_auth(first_token, failed()));
    assert!(!first.is_closed());
    assert_bytes(&first.feed(&[67]).unwrap()[0], "nvt", &[67]);
    let result = second.complete_auth(second_token, failed()).unwrap();
    assert_eq!(result.len(), 1);
    assert_bytes(&result[0], "send", EMPTY_IS);
    let orphaned = {
        let mut dropped = engine(true, WireLimits::default());
        token(&dropped.feed(EMPTY_ENV).unwrap(), None)
    };
    let mut replacement = engine(true, WireLimits::default());
    let live = token(&replacement.feed(EMPTY_ENV).unwrap(), None);
    assert_ne!(orphaned, live);
    stale(replacement.complete_auth(orphaned, ready()));
    let accepted = replacement.complete_auth(live, ready()).unwrap();
    assert_eq!(accepted.len(), 1);
    assert_bytes(&accepted[0], "send", EMPTY_IS);
}

#[test]
fn two_auth_requests_emit_is_before_replay_and_keep_distinct_live_tokens() {
    let mut engine = engine(true, WireLimits::default());
    binary(&mut engine);
    let first = token(
        &engine
            .feed(&[EMPTY_ENV, EMPTY_ENV, &[65, 255, 239]].concat())
            .unwrap(),
        None,
    );
    let first_batch = engine.complete_auth(first.clone(), ready()).unwrap();
    assert_eq!(first_batch.len(), 2);
    assert_bytes(&first_batch[0], "send", EMPTY_IS);
    let second = match &first_batch[1] {
        WireEvent::AuthRequest { token, server_seed } => {
            assert_eq!(*server_seed, None);
            token.clone()
        }
        _ => panic!("stash replay must pause for the second request"),
    };
    assert_ne!(first, second);
    stale(engine.complete_auth(first, ready()));
    let final_batch = engine.complete_auth(second.clone(), failed()).unwrap();
    assert_eq!(final_batch.len(), 2);
    assert_bytes(&final_batch[0], "send", EMPTY_IS);
    assert_bytes(&final_batch[1], "record", &[65]);
    stale(engine.complete_auth(second, ready()));
    let empty = engine.feed(EOR).unwrap();
    assert_eq!(empty.len(), 1);
    assert_bytes(&empty[0], "record", &[]);
}

#[test]
fn send_record_exact_limits_reject_one_more_without_touching_receiver_state() {
    let limits = WireLimits {
        max_record_bytes: 2,
        max_outgoing_bytes: 5,
        ..WireLimits::default()
    };
    let mut engine = engine(false, limits);
    binary(&mut engine);
    assert!(engine.feed(&[82]).unwrap().is_empty());
    assert_eq!(
        engine.send_record(&[65, 255]).unwrap(),
        [65, 255, 255, 255, 239]
    );
    limit(engine.send_record(&[65, 66, 67]), Resource::RecordBytes, 2);
    limit(engine.send_record(&[255, 255]), Resource::OutgoingBytes, 5);
    assert!(!engine.is_closed());
    assert_eq!(engine.option_state(0), (true, true));
    assert_eq!(engine.send_record(&[]).unwrap(), EOR);
    assert_eq!(
        engine.send_record(&[65, 255]).unwrap(),
        [65, 255, 255, 255, 239]
    );
    let pending = engine.feed(EOR).unwrap();
    assert_eq!(pending.len(), 1);
    assert_bytes(&pending[0], "record", &[82]);
}

#[test]
fn feed_counts_actual_sends_and_resets_only_the_per_call_counters() {
    let limits = WireLimits {
        max_outgoing_bytes: 6,
        max_events: 2,
        ..WireLimits::default()
    };
    let mut engine = engine(false, limits);
    for _ in 0..2 {
        let batch = engine.feed(&[255, 253, 66, 255, 251, 66]).unwrap();
        assert_eq!(batch.len(), 2);
        assert_bytes(&batch[0], "send", &[255, 252, 66]);
        assert_bytes(&batch[1], "send", &[255, 254, 66]);
    }
    let mut byte_limited = self::engine(
        false,
        WireLimits {
            max_events: 3,
            ..limits
        },
    );
    limit(
        byte_limited.feed(&[255, 253, 66, 255, 251, 66, 255, 253, 67]),
        Resource::OutgoingBytes,
        6,
    );
    assert!(byte_limited.is_closed());
    let mut event_limited = self::engine(
        false,
        WireLimits {
            max_events: 1,
            ..limits
        },
    );
    limit(
        event_limited.feed(&[255, 253, 66, 255, 251, 66]),
        Resource::Events,
        1,
    );
    assert!(event_limited.is_closed());
}

#[test]
fn complete_auth_shares_reply_bytes_and_event_budget_with_stash_replay() {
    let limits = WireLimits {
        max_outgoing_bytes: 13,
        max_events: 2,
        ..WireLimits::default()
    };
    let mut exact = engine(true, limits);
    let token = token(
        &exact.feed(&[EMPTY_ENV, TT_REQUEST].concat()).unwrap(),
        None,
    );
    let result = exact.complete_auth(token, ready()).unwrap();
    assert_eq!(result.len(), 2);
    assert_bytes(&result[0], "send", EMPTY_IS);
    assert_bytes(&result[1], "send", TT_REPLY);
    assert!(!exact.is_closed());
    for (limits, resource, cap) in [
        (
            WireLimits {
                max_outgoing_bytes: 12,
                ..limits
            },
            Resource::OutgoingBytes,
            12,
        ),
        (
            WireLimits {
                max_events: 1,
                ..limits
            },
            Resource::Events,
            1,
        ),
    ] {
        let mut rejected = engine(true, limits);
        let token = self::token(
            &rejected.feed(&[EMPTY_ENV, TT_REQUEST].concat()).unwrap(),
            None,
        );
        limit(rejected.complete_auth(token, ready()), resource, cap);
        assert!(rejected.is_closed());
        closed(rejected.feed(&[]));
    }
}

#[test]
fn a_second_auth_event_is_charged_in_the_same_completion_call() {
    let limits = WireLimits {
        max_events: 1,
        ..WireLimits::default()
    };
    let mut engine = engine(true, limits);
    let token = token(
        &engine.feed(&[EMPTY_ENV, EMPTY_ENV].concat()).unwrap(),
        None,
    );
    limit(engine.complete_auth(token, failed()), Resource::Events, 1);
    assert!(engine.is_closed());
}

#[test]
fn nvt_uses_input_budget_and_does_not_consume_the_record_budget() {
    let limits = WireLimits {
        max_input_bytes: 2,
        max_record_bytes: 0,
        ..WireLimits::default()
    };
    let mut engine = engine(false, limits);
    for _ in 0..2 {
        let events = engine.feed(&[65, 66]).unwrap();
        assert_eq!(events.len(), 1);
        assert_bytes(&events[0], "nvt", &[65, 66]);
    }
    limit(engine.feed(&[65, 66, 67]), Resource::InputBytes, 2);
    assert!(engine.is_closed());
    let mut record = self::engine(
        false,
        WireLimits {
            max_record_bytes: 0,
            ..WireLimits::default()
        },
    );
    binary(&mut record);
    let empty = record.feed(EOR).unwrap();
    assert_eq!(empty.len(), 1);
    assert_bytes(&empty[0], "record", &[]);
    limit(record.feed(&[65]), Resource::RecordBytes, 0);
}

#[test]
fn record_budget_is_retained_across_feeds_and_released_at_each_eor() {
    let limits = WireLimits {
        max_record_bytes: 2,
        ..WireLimits::default()
    };
    let mut engine = engine(false, limits);
    binary(&mut engine);
    for text in [[65, 66], [67, 68]] {
        assert!(engine.feed(&text[..1]).unwrap().is_empty());
        assert!(engine.feed(&text[1..]).unwrap().is_empty());
        let record = engine.feed(EOR).unwrap();
        assert_eq!(record.len(), 1);
        assert_bytes(&record[0], "record", &text);
    }
    assert!(engine.feed(&[65, 66]).unwrap().is_empty());
    limit(engine.feed(&[67]), Resource::RecordBytes, 2);
    assert!(engine.is_closed());
}

#[test]
fn sb_budget_is_independent_cumulative_and_reset_after_a_complete_reply() {
    let limits = WireLimits {
        max_record_bytes: 0,
        max_subnegotiation_bytes: 2,
        ..WireLimits::default()
    };
    let mut engine = engine(false, limits);
    for _ in 0..2 {
        assert!(engine.feed(&[255, 250, 24]).unwrap().is_empty());
        assert!(engine.feed(&[1]).unwrap().is_empty());
        let response = engine.feed(&[255, 240]).unwrap();
        assert_eq!(response.len(), 1);
        assert_bytes(&response[0], "send", TT_REPLY);
    }
    assert!(engine.feed(&[255, 250, 24, 1]).unwrap().is_empty());
    limit(engine.feed(&[65]), Resource::SubnegotiationBytes, 2);
    let mut zero = self::engine(
        false,
        WireLimits {
            max_subnegotiation_bytes: 0,
            ..limits
        },
    );
    assert!(zero.feed(&[255, 250]).unwrap().is_empty());
    limit(zero.feed(&[24]), Resource::SubnegotiationBytes, 0);
}

#[test]
fn auth_stash_accumulates_across_calls_and_is_replayed_without_record_budget() {
    let limits = WireLimits {
        max_auth_stash_bytes: 3,
        max_record_bytes: 0,
        ..WireLimits::default()
    };
    let mut exact = engine(true, limits);
    let token = token(&exact.feed(&[EMPTY_ENV, &[65]].concat()).unwrap(), None);
    assert!(exact.feed(&[66, 67]).unwrap().is_empty());
    let result = exact.complete_auth(token, failed()).unwrap();
    assert_eq!(result.len(), 2);
    assert_bytes(&result[0], "send", EMPTY_IS);
    assert_bytes(&result[1], "nvt", &[65, 66, 67]);
    let mut rejected = engine(true, limits);
    let token = self::token(&rejected.feed(&[EMPTY_ENV, &[65]].concat()).unwrap(), None);
    assert!(rejected.feed(&[66, 67]).unwrap().is_empty());
    limit(rejected.feed(&[68]), Resource::AuthStashBytes, 3);
    assert!(rejected.is_closed());
    closed(rejected.complete_auth(token, ready()));
    let mut zero = engine(
        true,
        WireLimits {
            max_auth_stash_bytes: 0,
            ..limits
        },
    );
    // The AuthRequest created earlier in this call must not escape as a partial successful batch.
    limit(
        zero.feed(&[EMPTY_ENV, &[65]].concat()),
        Resource::AuthStashBytes,
        0,
    );
    assert!(zero.is_closed());
}

#[test]
fn completion_rechecks_the_whole_stash_against_the_input_call_limit() {
    let limits = WireLimits {
        max_input_bytes: 2,
        max_auth_stash_bytes: 3,
        ..WireLimits::default()
    };
    let mut engine = engine(true, limits);
    let mut request = vec![];
    for fragment in EMPTY_ENV.chunks(2) {
        request.extend(engine.feed(fragment).unwrap());
    }
    let token = token(&request, None);
    assert!(engine.feed(&[65, 66]).unwrap().is_empty());
    assert!(engine.feed(&[67]).unwrap().is_empty());
    limit(
        engine.complete_auth(token, failed()),
        Resource::InputBytes,
        2,
    );
    assert!(engine.is_closed());
}

#[test]
fn secret_record_and_seed_values_are_absent_from_debug_surfaces() {
    let secret = b"SYNTHETIC_WIRE_SECRET";
    let seed = [83, 69, 69, 68, 88, 89, 90, 95];
    let mut request = vec![255, 250, 39, 1, 3];
    request.extend(b"IBMRSEED");
    request.extend(seed);
    request.extend([255, 240]);
    let mut engine = engine(true, WireLimits::default());
    let events = engine.feed(&request).unwrap();
    let token = token(&events, Some(seed));
    let debug = [
        format!("{engine:?}"),
        format!("{events:?}"),
        format!("{token:?}"),
    ];
    for value in debug {
        assert!(!value.contains(&format!("{seed:?}")));
        assert!(!value.contains("0x"));
    }
    engine.close();
    let mut text_engine = self::engine(false, WireLimits::default());
    let nvt = text_engine.feed(secret).unwrap();
    binary(&mut text_engine);
    let record = text_engine
        .feed(&[secret.as_slice(), EOR].concat())
        .unwrap();
    for value in [format!("{nvt:?}"), format!("{record:?}")] {
        assert!(!value.contains("SYNTHETIC_WIRE_SECRET"));
        assert!(!value.contains(&format!("{secret:?}")));
    }
}

/// A withdrawal in the same batch cannot retroactively invalidate the preceding GDS record.
#[test]
fn mode_events_follow_records_before_withdrawal_and_precede_new_nvt_text() {
    let mut engine = engine(false, WireLimits::default()).with_record_mode_events();
    let initial = engine.feed(&[255, 253, 0, 255, 251, 0]).unwrap();
    assert!(matches!(
        initial.as_slice(),
        [
            WireEvent::Send(_),
            WireEvent::Send(_),
            WireEvent::RecordMode(true)
        ]
    ));
    let body = ts5250_tn5250::protocol::gds::build_record(2, &[], Default::default()).unwrap();
    for has_eor in [true, false] {
        let mut wire = body.clone();
        if has_eor {
            wire.extend_from_slice(EOR);
        }
        wire.extend_from_slice(&[255, 252, 0, b'N']);
        let events = engine.feed(&wire).unwrap();
        let [
            WireEvent::Record(record),
            WireEvent::Send(reply),
            WireEvent::RecordMode(false),
            WireEvent::NvtText(text),
        ] = events.as_slice()
        else {
            panic!("record did not retain its original mode: {events:?}");
        };
        assert_eq!(record.as_slice(), body);
        assert_eq!(reply.as_slice(), &[255, 254, 0]);
        assert_eq!(text.as_slice(), b"N");
        assert!(!engine.record_mode());
        engine.feed(&[255, 251, 0]).unwrap();
    }
}

/// An enabled mode notification must fit in the same budget as the negotiation reply.
#[test]
fn mode_change_event_counts_toward_the_atomic_wire_budget() {
    let limits = WireLimits {
        max_events: 1,
        ..Default::default()
    };
    let mut connection = engine(false, limits).with_record_mode_events();
    assert_eq!(connection.feed(&[255, 253, 0]).unwrap().len(), 1);
    assert!(matches!(
        connection.feed(&[255, 251, 0]),
        Err(WireError::LimitExceeded {
            resource: Resource::Events,
            ..
        })
    ));
    assert!(connection.is_closed());
    let mut ordinary = engine(false, limits);
    ordinary.feed(&[255, 253, 0]).unwrap();
    assert_eq!(ordinary.feed(&[255, 251, 0]).unwrap().len(), 1);
    assert!(ordinary.record_mode());
}
