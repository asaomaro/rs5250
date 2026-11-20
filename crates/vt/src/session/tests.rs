use super::*;

fn session(size: Size) -> Session {
    Session::new(Config {
        size,
        ..Config::default()
    })
    .unwrap()
}

fn process(session: &mut Session, bytes: &[u8]) -> (Vec<Notice>, Vec<Vec<u8>>) {
    let mut block = session.receive(bytes).unwrap();
    let mut notices = Vec::new();
    let mut replies = Vec::new();
    let mut consumed = 0;
    loop {
        let progress = block.advance();
        notices.extend(progress.notices);
        consumed += progress.consumed;
        match progress.state {
            State::Complete => break,
            State::Reply(reply) => replies.push(reply.expose().to_vec()),
            State::Failed(fault) => panic!("unexpected block failure: {fault}"),
        }
    }
    assert_eq!(consumed, bytes.len());
    (notices, replies)
}

fn row(session: &Session, index: u16) -> String {
    session
        .terminal()
        .buffer()
        .row(index)
        .unwrap()
        .filter_map(|cell| cell.scalar)
        .collect()
}

#[test]
fn read_pauses_after_exactly_the_byte_generating_each_reply() {
    let mut session = session(Size::new(2, 6).unwrap());
    let notices = {
        let mut block = session.receive(b"A\xff\xfb\x01B\x07\x1b[6nC").unwrap();
        let first = block.advance();
        assert_eq!(first.consumed, 4);
        assert_eq!(first.notices, [Notice::Display { generation: 1 }]);
        let State::Reply(reply) = first.state else {
            panic!("Telnet reply missing")
        };
        assert_eq!(reply.expose(), b"\xff\xfd\x01");

        let second = block.advance();
        assert_eq!(second.consumed, 6);
        assert_eq!(
            second.notices,
            [Notice::Display { generation: 2 }, Notice::Bell]
        );
        let State::Reply(reply) = second.state else {
            panic!("CPR missing")
        };
        assert_eq!(reply.expose(), b"\x1b[1;3R");

        let done = block.advance();
        assert_eq!(done.consumed, 1);
        assert!(matches!(done.state, State::Complete));
        done.notices
    };
    assert_eq!(notices, [Notice::Display { generation: 3 }]);
    assert_eq!(session.generation(), 3);
    assert_eq!(row(&session, 0), "ABC   ");
    assert!(session.telnet().host_echoes());
}

#[test]
fn abandoning_a_suspended_block_never_applies_following_bytes() {
    let mut session = session(Size::new(2, 6).unwrap());
    {
        let mut block = session.receive(b"pre\x1b[5npost\x07").unwrap();
        assert!(matches!(block.advance().state, State::Reply(_)));
    }
    assert!(session.is_closed());
    assert_eq!(row(&session, 0), "pre   ");
    assert_eq!(session.generation(), 1);
    assert!(matches!(session.receive(b"extra"), Err(Fault::Closed)));
    assert!(matches!(
        session.finish().state,
        State::Failed(Fault::Closed)
    ));
}

#[test]
fn every_split_preserves_characters_negotiation_and_query_state() {
    let wire = b"\xe6\xff\xfb\x01\x97\xa5\x1b]2;synthetic\x07\x1b[6nX";
    for split in 0..=wire.len() {
        let mut session = session(Size::new(2, 6).unwrap());
        let (mut notices, mut replies) = process(&mut session, &wire[..split]);
        let (last_notices, last_replies) = process(&mut session, &wire[split..]);
        notices.extend(last_notices);
        replies.extend(last_replies);
        assert_eq!(replies, [b"\xff\xfd\x01".as_slice(), b"\x1b[1;3R"]);
        assert_eq!(
            notices
                .iter()
                .filter(|item| **item == Notice::TitleChanged)
                .count(),
            1
        );
        assert_eq!(session.terminal().title(), "synthetic");
        assert_eq!(row(&session, 0), "日X   ");
    }
}

#[test]
fn epochs_and_eof_publish_final_scalar_and_distinguish_reset() {
    let mut session = session(Size::new(2, 6).unwrap());
    let (notices, _) = process(&mut session, b"a\x1b]2;title\x07\x1bc\x07");
    assert_eq!(
        notices,
        [
            Notice::Display { generation: 1 },
            Notice::TitleChanged,
            Notice::Reset { generation: 2 },
            Notice::Bell
        ]
    );
    assert_eq!(session.terminal().title(), "");
    assert_eq!(session.generation(), 2);
    assert!(process(&mut session, b"\xe6\xff").0.is_empty());
    let eof = session.finish();
    assert!(matches!(eof.state, State::Complete));
    assert_eq!(
        eof.notices,
        [
            Notice::TextReplacement,
            Notice::Display { generation: 3 },
            Notice::TelnetWarning(Warning::IncompleteCommand),
            Notice::PeerClosed
        ]
    );
    assert_eq!(
        session.terminal().buffer().cell(0, 0).unwrap().scalar,
        Some('�')
    );
    assert!(session.is_closed());
}

#[test]
fn explicit_and_negotiated_resize_share_size_and_generation() {
    let mut session = session(Size::new(2, 6).unwrap());
    let first = Size::new(26, 255).unwrap();
    let change = session.resize(first).unwrap().unwrap();
    assert_eq!(change.notice, Notice::Display { generation: 1 });
    assert!(change.reply.is_none());
    assert_eq!(session.terminal().buffer().size(), first);
    let (_, replies) = process(&mut session, b"\xff\xfd\x1f");
    assert_eq!(
        replies,
        [b"\xff\xfb\x1f\xff\xfa\x1f\x00\xff\xff\x00\x1a\xff\xf0"]
    );
    let next = Size::new(27, 81).unwrap();
    let change = session.resize(next).unwrap().unwrap();
    assert_eq!(change.notice, Notice::Display { generation: 2 });
    assert_eq!(
        change.reply.unwrap().expose(),
        b"\xff\xfa\x1f\x00\x51\x00\x1b\xff\xf0"
    );
    assert_eq!(session.telnet().size(), next);
    assert!(session.resize(next).unwrap().is_none());
    process(&mut session, b"\xff\xfe\x1f");
    let last = Size::new(2, 5).unwrap();
    assert!(session.resize(last).unwrap().unwrap().reply.is_none());
    assert_eq!(
        process(&mut session, b"\xff\xfd\x1f").1,
        [b"\xff\xfb\x1f\xff\xfa\x1f\x00\x05\x00\x02\xff\xf0"]
    );
}

#[test]
fn prepared_input_changes_display_only_after_host_echo_and_respects_modes() {
    let mut session = session(Size::new(2, 6).unwrap());
    process(&mut session, b"\x1b[?1;2004h\x1b[20h");
    let generation = session.generation();
    let up = session.prepare_key(Key::Up, Modifiers::default()).unwrap();
    assert_eq!(up.expose(), b"\x1bOA");
    let enter = session
        .prepare_key(Key::Enter, Modifiers::default())
        .unwrap();
    assert_eq!(session.application_units(&enter).unwrap().count(), 1);
    let pasted = session.prepare_paste("abc").unwrap();
    assert_eq!(pasted.expose(), b"\x1b[200~abc\x1b[201~");
    assert!(matches!(
        session.prepare_paste("X\x1b[201~"),
        Err(PrepareError::Input(InputError::ControlInText))
    ));
    assert_eq!(row(&session, 0), "      ");
    assert_eq!(session.generation(), generation);
    process(&mut session, b"abc");
    assert_eq!(row(&session, 0), "abc   ");
}

#[test]
fn receive_limit_is_checked_before_any_byte_is_consumed() {
    let mut session = session(Size::new(2, 6).unwrap());
    let exact = vec![0; MAX_RECEIVE_BYTES];
    assert!(process(&mut session, &exact).0.is_empty());
    let mut oversized = vec![0; MAX_RECEIVE_BYTES + 1];
    oversized[0] = b'X';
    assert!(matches!(
        session.receive(&oversized),
        Err(Fault::ReceiveLimit)
    ));
    assert!(session.is_closed());
    assert_eq!(row(&session, 0), "      ");
}

#[test]
fn effect_budget_counts_replies_and_notices_across_resumes() {
    let mut session = session(Size::new(2, 6).unwrap());
    let mut wire = vec![7; MAX_RECEIVE_EFFECTS - 2];
    wire.extend(b"\x1b[5n\xff\xfb\x01\x1b]0;blocked\x07");
    {
        let mut block = session.receive(&wire).unwrap();
        let first = block.advance();
        assert_eq!(first.notices.len(), MAX_RECEIVE_EFFECTS - 2);
        assert!(first.notices.iter().all(|&notice| notice == Notice::Bell));
        assert!(matches!(first.state, State::Reply(_)));
        let second = block.advance();
        assert!(second.notices.is_empty());
        assert!(matches!(second.state, State::Reply(_)));
        let failure = block.advance();
        assert!(failure.notices.is_empty());
        assert!(matches!(failure.state, State::Failed(Fault::EffectLimit)));
    }
    assert!(session.is_closed());
    assert_eq!(session.terminal().title(), "");
}

#[test]
fn expensive_display_budget_survives_automatic_reply_resumes() {
    let mut session = session(Size::new(256, 256).unwrap());
    let mut wire = b"\x1b[2J".repeat(8);
    wire.extend(b"\x1b[5n");
    wire.extend(b"\x1b[2J".repeat(7));
    wire.extend(b"Y\x1b[2JZ");
    {
        let mut block = session.receive(&wire).unwrap();
        let first = block.advance();
        assert_eq!(first.notices.len(), 8);
        assert!(matches!(first.state, State::Reply(_)));
        let next = block.advance();
        assert_eq!(next.notices.len(), 8);
        assert_eq!(next.consumed, 33);
        assert!(matches!(next.state, State::Failed(Fault::WorkLimit)));
    }
    assert!(session.is_closed());
    assert_eq!(
        session.terminal().buffer().cell(0, 0).unwrap().scalar,
        Some('Y')
    );
    assert_eq!(
        session.terminal().buffer().cell(0, 1).unwrap().scalar,
        Some(' ')
    );
}

#[test]
fn no_effect_tokens_survive_the_exact_effect_limit() {
    let mut session = session(Size::new(2, 6).unwrap());
    let mut wire = vec![7; MAX_RECEIVE_EFFECTS];
    wire.extend(b"\x00\x1b]52;c;YQ==\x07\x1b[?9999h\x1b[?7h\x1b[9999l\x1b[999n");
    let (notices, replies) = process(&mut session, &wire);
    assert_eq!(notices, vec![Notice::Bell; MAX_RECEIVE_EFFECTS]);
    assert!(replies.is_empty());
    assert_eq!(session.generation(), 0);
    assert!(!session.is_closed());
    assert_eq!(
        process(&mut session, b"X").0,
        [Notice::Display { generation: 1 }]
    );
}

#[test]
fn unpublishable_telnet_agreements_leave_the_prior_state_visible() {
    let mut session = session(Size::new(2, 6).unwrap());
    let mut wire = vec![7; MAX_RECEIVE_EFFECTS];
    wire.extend(b"\xff\xfb\x01");
    {
        let mut block = session.receive(&wire).unwrap();
        let progress = block.advance();
        assert_eq!(progress.notices.len(), MAX_RECEIVE_EFFECTS);
        assert_eq!(progress.consumed, wire.len());
        assert!(matches!(progress.state, State::Failed(Fault::EffectLimit)));
    }
    assert!(!session.telnet().host_echoes());
}

#[test]
fn overflow_after_flush_cannot_commit_a_terminal_type_response() {
    let mut session = session(Size::new(2, 6).unwrap());
    process(&mut session, b"\xff\xfd\x18");
    let mut wire = vec![7; MAX_RECEIVE_EFFECTS - 1];
    wire.extend(b"X\xff\xfa\x18\x01\xff\xf0");
    {
        let mut block = session.receive(&wire).unwrap();
        let progress = block.advance();
        assert_eq!(progress.notices.len(), MAX_RECEIVE_EFFECTS);
        assert_eq!(
            progress.notices.last(),
            Some(&Notice::Display { generation: 1 })
        );
        assert!(matches!(progress.state, State::Failed(Fault::EffectLimit)));
    }
    assert_eq!(session.telnet().terminal_type(), None);
    assert_eq!(row(&session, 0), "X     ");
}

#[test]
fn a_concealed_mark_never_joins_a_public_base_or_its_history() {
    let mut session = session(Size::new(2, 6).unwrap());
    process(&mut session, "A\u{0300}\x1b[8m".as_bytes());
    process(&mut session, "\u{0301}\x1b[28m\u{0302}".as_bytes());
    let screen = session.terminal().buffer();
    let cell = screen.cell(0, 0).unwrap();
    assert_eq!(cell.scalar, Some('A'));
    assert_eq!(cell.combining, ['\u{0300}', '\u{0302}']);
    assert_eq!(screen.cursor().column, 1);

    process(&mut session, b"\r\nB\r\n");
    let cell = session
        .terminal()
        .buffer()
        .history_row(0)
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(cell.scalar, Some('A'));
    assert_eq!(cell.combining, ['\u{0300}', '\u{0302}']);
}
