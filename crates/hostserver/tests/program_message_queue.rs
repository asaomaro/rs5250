use ts5250_hostserver::{
    program::{
        HostCapabilities,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        message_queue::{
            self, Action, Field, KeySelection, MessageKey, Part, ReceiveOptions, ReturnedKey,
            Selector, Wait,
        },
        names::{Library, ObjectName, QualifiedObject, QueueName},
        wire::{self, MessageOption},
    },
    secret::SecretBytes,
};
/// Test values are independent synthetic names and byte layouts, not captured queue data.
fn name() -> QueueName {
    QueueName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("TESTLIB").unwrap()),
        ObjectName::new("QUEUE").unwrap(),
    ))
}
fn caps() -> HostCapabilities {
    HostCapabilities {
        version: 0x70500,
        data_stream_level: 11,
        job_ccsid: 37,
    }
}
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
fn options(action: Action) -> ReceiveOptions {
    ReceiveOptions::new(
        256,
        Selector::Any,
        KeySelection::Absent,
        Wait::NoWait,
        action,
    )
    .unwrap()
}
/// Produce only the explicit numeric terminal envelope and ordinary output record format.
fn frame(id: u16, rc: u16, records: &[(u32, u16, Vec<u8>)]) -> Vec<u8> {
    let mut raw = vec![0; 24];
    raw[6..8].copy_from_slice(&0xE008u16.to_be_bytes());
    raw[12..16].copy_from_slice(&7u32.to_be_bytes());
    raw[16..18].copy_from_slice(&4u16.to_be_bytes());
    raw[18..20].copy_from_slice(&id.to_be_bytes());
    raw[20..22].copy_from_slice(&rc.to_be_bytes());
    raw[22..24].copy_from_slice(&(records.len() as u16).to_be_bytes());
    for (declared, usage, body) in records {
        raw.extend_from_slice(&((12 + body.len()) as u32).to_be_bytes());
        raw.extend_from_slice(&0x1103u16.to_be_bytes());
        raw.extend_from_slice(&declared.to_be_bytes());
        raw.extend_from_slice(&usage.to_be_bytes());
        raw.extend_from_slice(body);
    }
    let n = raw.len() as u32;
    raw[..4].copy_from_slice(&n.to_be_bytes());
    raw
}
/// Numeric header fields intentionally use nonaligned conversion offsets and opaque CCSIDs.
fn message(data: &[u8], text: &[u8], help: &[u8], tail: &[u8]) -> Vec<u8> {
    let returned = 176 + data.len() + text.len() + help.len() + tail.len();
    let mut raw = vec![0; 176];
    raw[..4].copy_from_slice(&(returned as u32).to_be_bytes());
    raw[4..8].copy_from_slice(&(returned as u32).to_be_bytes());
    raw[8..12].copy_from_slice(&0x12345678u32.to_be_bytes());
    raw[12..19].copy_from_slice(b"ABC1234");
    raw[19..21].copy_from_slice(&[0xF0, 0xF4]);
    raw[21..25].copy_from_slice(&[1, 2, 0, 0]);
    raw[25..35].copy_from_slice(b"CANARYFILE");
    raw[55..65].copy_from_slice(b"CANARY_JOB");
    raw[97..104].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7]);
    raw[127..131].copy_from_slice(&(-7i32).to_be_bytes());
    raw[131..135].copy_from_slice(&0x10203040i32.to_be_bytes());
    raw[144..148].copy_from_slice(&65535u32.to_be_bytes());
    raw[148..152].copy_from_slice(&0x80000001u32.to_be_bytes());
    for (offset, bytes) in [(152, data), (160, text), (168, help)] {
        raw[offset..offset + 4].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
        raw[offset + 4..offset + 8].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
    }
    raw.extend_from_slice(data);
    raw.extend_from_slice(text);
    raw.extend_from_slice(help);
    raw.extend_from_slice(tail);
    raw
}
/// Decode through the actual producer's output mapping; no raw test-only plan constructor is used.
fn reply(raw: Vec<u8>, action: Action, budget: &mut Budget) -> message_queue::QueueReply {
    let (plan, _) = message_queue::prepare_receive(name(), options(action), caps(), budget)
        .unwrap()
        .into_parts();
    let wire =
        wire::decode_call(SecretBytes::new(raw), 7, plan.program_reply_plan(), budget).unwrap();
    plan.decode(wire, budget)
}

#[test]
fn exact_request_parameter_order_fixed_tokens_and_default_error_input_are_independent_literals() {
    let options = ReceiveOptions::new(
        176,
        Selector::Any,
        KeySelection::Absent,
        Wait::NoWait,
        Action::Same,
    )
    .unwrap();
    let mut b = budget();
    let prepared = message_queue::prepare_receive(name(), options, caps(), &mut b).unwrap();
    assert_eq!(prepared.frame_len(), 207);
    let (plan, frame) = prepared.into_parts();
    assert_eq!(plan.program_reply_plan().parameter_count(), 9);
    let mappings = plan.program_reply_plan().outputs();
    assert_eq!(
        (mappings[0].index, mappings[0].requested_capacity),
        (0, 176)
    );
    assert_eq!((mappings[1].index, mappings[1].requested_capacity), (8, 8));
    let frame = frame.bind(7);
    let raw = frame.expose();
    assert!(raw[20..30] == [0xD8, 0xD4, 0xC8, 0xD9, 0xC3, 0xE5, 0xD4, 0x40, 0x40, 0x40]);
    assert!(raw[30..40] == [0xD8, 0xE2, 0xE8, 0xE2, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40]);
    assert!(raw[40..43] == [5, 0, 9]);
    let expected: [(u32, u16, &[u8]); 9] = [
        (176, 22, &[]),
        (4, 11, &[0, 0, 0, 176]),
        (8, 11, &[0xD9, 0xC3, 0xE5, 0xD4, 0xF0, 0xF2, 0xF0, 0xF0]),
        (
            20,
            11,
            &[
                0xD8, 0xE4, 0xC5, 0xE4, 0xC5, 0x40, 0x40, 0x40, 0x40, 0x40, 0xE3, 0xC5, 0xE2, 0xE3,
                0xD3, 0xC9, 0xC2, 0x40, 0x40, 0x40,
            ],
        ),
        (
            10,
            11,
            &[0x5C, 0xC1, 0xD5, 0xE8, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40],
        ),
        (4, 11, &[0x40; 4]),
        (4, 11, &[]),
        (
            10,
            11,
            &[0x5C, 0xE2, 0xC1, 0xD4, 0xC5, 0x40, 0x40, 0x40, 0x40, 0x40],
        ),
        (8, 33, &[]),
    ];
    let mut at = 43;
    for (declared, usage, body) in expected {
        let n = 12 + body.len();
        assert!(raw[at..at + 4] == (n as u32).to_be_bytes());
        assert!(raw[at + 4..at + 6] == [0x11, 3]);
        assert!(raw[at + 6..at + 10] == declared.to_be_bytes());
        assert!(raw[at + 10..at + 12] == usage.to_be_bytes());
        assert!(raw[at + 12..at + n] == *body);
        at += n;
    }
    assert_eq!(at, raw.len());
}

#[test]
fn selector_key_wait_and_optional_signed_ccsid_admission_are_closed_before_allocation() {
    for selector in [Selector::First, Selector::Last] {
        assert!(
            ReceiveOptions::new(
                176,
                selector,
                KeySelection::Beginning,
                Wait::NoWait,
                Action::Same
            )
            .is_err()
        );
        // Isolate the First/Last rule from Beginning's independent selector restriction.
        assert!(
            ReceiveOptions::new(
                176,
                selector,
                KeySelection::Bytes(MessageKey::new([1, 2, 3, 4])),
                Wait::NoWait,
                Action::Same,
            )
            .is_err()
        );
    }
    for selector in [Selector::Next, Selector::Previous] {
        assert!(
            ReceiveOptions::new(
                176,
                selector,
                KeySelection::Absent,
                Wait::NoWait,
                Action::Same
            )
            .is_err()
        );
    }
    for wait in [Wait::Seconds(1), Wait::Forever] {
        assert!(
            ReceiveOptions::new(
                176,
                Selector::Any,
                KeySelection::Bytes(MessageKey::new([0; 4])),
                wait,
                Action::Old
            )
            .is_err()
        );
    }
    for wait in [Wait::Seconds(0), Wait::Seconds(86401)] {
        assert_eq!(
            ReceiveOptions::new(176, Selector::Any, KeySelection::Absent, wait, Action::Same)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidValue
        );
    }
    for size in [0, 175, (8 << 20) + 1] {
        assert!(
            ReceiveOptions::new(
                size,
                Selector::Any,
                KeySelection::Absent,
                Wait::NoWait,
                Action::Same
            )
            .is_err()
        );
    }
    assert_eq!(Wait::Seconds(86400).wire_value().unwrap(), 86400);
    assert_eq!(Wait::Forever.wire_value().unwrap(), -1);
    for ccsid in [0, 65535, i32::MAX as u32] {
        let opts = options(Action::Same).with_conversion_ccsid(ccsid).unwrap();
        let (plan, frame) = message_queue::prepare_receive(name(), opts, caps(), &mut budget())
            .unwrap()
            .into_parts();
        assert_eq!(plan.program_reply_plan().parameter_count(), 10);
        let raw = frame.bind(0);
        let mut at = 43;
        for index in 0..10 {
            let n = u32::from_be_bytes(raw.expose()[at..at + 4].try_into().unwrap()) as usize;
            if index == 9 {
                assert_eq!(
                    u32::from_be_bytes(raw.expose()[at + 6..at + 10].try_into().unwrap()),
                    4
                );
                let body = &raw.expose()[at + 12..at + n];
                assert!(body == &ccsid.to_be_bytes()[..body.len()]);
            }
            at += n;
        }
    }
    assert_eq!(
        options(Action::Same)
            .with_conversion_ccsid(u32::MAX)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidValue
    );
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::Arguments, 8)
            .unwrap(),
    );
    assert_eq!(
        message_queue::prepare_receive(name(), options(Action::Same), caps(), &mut low)
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
    assert_eq!(low.used(Resource::TotalBytes), 0);
}

#[test]
fn typed_fixed_fields_parts_partial_and_unknown_tail_are_raw_and_never_fallback_text() {
    let mut data = message(&[1, 0, 2], b"hi", b"!", &[0x99, 0x88]);
    data[4..8].copy_from_slice(&200u32.to_be_bytes());
    data[156..160].copy_from_slice(&5u32.to_be_bytes());
    data[172..176].copy_from_slice(&10u32.to_be_bytes());
    let mut b = budget();
    let result = reply(
        frame(0x8003, 0, &[(256, 12, data), (8, 12, vec![])]),
        Action::Same,
        &mut b,
    );
    let value = result.value_result().unwrap().unwrap();
    let message = value.message().unwrap();
    assert!(message.partial());
    assert_eq!(message.returned_bytes(), 184);
    assert_eq!(message.available_bytes(), 200);
    assert_eq!(message.severity(), 0x12345678);
    assert_eq!(message.text_conversion_status(), -7);
    assert_eq!(message.data_conversion_status(), 0x10203040);
    assert_eq!(message.text_ccsid(), 65535);
    assert_eq!(message.data_ccsid(), 0x80000001);
    assert!(message.expose_field(Field::Id) == b"ABC1234");
    assert!(message.expose_field(Field::Date) == [1, 2, 3, 4, 5, 6, 7]);
    assert!(message.expose_part(Part::Data) == [1, 0, 2]);
    assert!(message.expose_part(Part::Text) == b"hi");
    assert!(message.expose_part(Part::Help) == b"!");
    assert!(message.expose_tail() == [0x99, 0x88]);
    assert_eq!(message.lengths(Part::Data).available, 5);
    let empty_text = reply(
        frame(
            0x8003,
            0,
            &[(256, 12, message_queue_data_only()), (8, 12, vec![])],
        ),
        Action::Old,
        &mut budget(),
    );
    assert!(
        empty_text
            .value_result()
            .unwrap()
            .unwrap()
            .message()
            .unwrap()
            .expose_part(Part::Text)
            .is_empty()
    );
}
/// Data-only receivers are legal even though no message text was returned.
fn message_queue_data_only() -> Vec<u8> {
    message(b"data", b"", b"", b"")
}

#[test]
fn remove_key_is_typed_invalidated_but_same_and_old_preserve_every_returned_bit() {
    for action in [Action::Same, Action::Old, Action::Remove] {
        let result = reply(
            frame(
                0x8003,
                0,
                &[(256, 12, message(b"x", b"", b"", b"")), (8, 12, vec![])],
            ),
            action,
            &mut budget(),
        );
        let value = result.value_result().unwrap().unwrap();
        let message = value.message().unwrap();
        assert!(message.expose_raw_key() == &[1, 2, 0, 0]);
        match message.key() {
            ReturnedKey::Invalidated => assert_eq!(action, Action::Remove),
            ReturnedKey::Usable(key) => {
                assert!(action != Action::Remove);
                assert!(key.expose() == &[1, 2, 0, 0]);
                assert!(key.to_owned().expose() == &[1, 2, 0, 0]);
            }
        }
    }
}

#[test]
fn empty_and_api_refusal_do_not_read_unavailable_fixed_message_fields() {
    let result = reply(
        frame(0x8003, 0, &[(8, 12, vec![0, 0, 0, 8]), (8, 12, vec![])]),
        Action::Same,
        &mut budget(),
    );
    let value = result.value_result().unwrap().unwrap();
    assert!(value.is_empty());
    assert!(value.message().is_none());
    assert_eq!(result.api_error().unwrap().provided, 0);
    let mut api = 0u32.to_be_bytes().to_vec();
    api.extend_from_slice(&24u32.to_be_bytes());
    let result = reply(
        frame(0x8003, 0, &[(1, 12, vec![0xFF]), (8, 12, api)]),
        Action::Remove,
        &mut budget(),
    );
    let value = result.value_result().unwrap().unwrap();
    assert!(value.is_api_failure());
    assert!(!value.is_empty());
    assert!(value.message().is_none());
    assert_eq!(result.api_error().unwrap().available, 24);
    let result = reply(frame(0x9003, 1024, &[]), Action::Same, &mut budget());
    assert!(result.value_result().unwrap().is_none());
    assert_eq!(result.reply().return_code(), 1024);
}

#[test]
fn legitimate_zero_data_materializes_only_returned_bytes_and_never_full_receiver_capacity() {
    for data in [vec![1, 0], vec![1, 0, 0], vec![0, 0, 0]] {
        let mut raw = message(&data, b"", b"", b"");
        let returned = raw.len();
        while raw.last() == Some(&0) {
            raw.pop();
        }
        let mut b = budget();
        let (plan, _) =
            message_queue::prepare_receive(name(), options(Action::Same), caps(), &mut b)
                .unwrap()
                .into_parts();
        let decoded = wire::decode_call(
            SecretBytes::new(frame(0x8003, 0, &[(256, 12, raw), (8, 12, vec![])])),
            7,
            plan.program_reply_plan(),
            &mut b,
        )
        .unwrap();
        let before = b.used(Resource::TotalBytes);
        let result = plan.decode(decoded, &mut b);
        assert_eq!(b.used(Resource::TotalBytes) - before, returned);
        let value = result.value_result().unwrap().unwrap();
        let message = value.message().unwrap();
        assert!(message.expose_part(Part::Data) == data);
        assert!(message.expose_part(Part::Text).is_empty());
        assert_eq!(message.returned_bytes(), returned);
    }
}

#[test]
fn full_prefix_and_rle_returned_images_are_borrowed_without_an_extra_allocation_charge() {
    let data = message(b"abc", b"text", b"help", b"");
    let mut b = budget();
    let (plan, _) = message_queue::prepare_receive(name(), options(Action::Same), caps(), &mut b)
        .unwrap()
        .into_parts();
    let raw = wire::decode_call(
        SecretBytes::new(frame(0x8003, 0, &[(256, 12, data), (8, 12, vec![])])),
        7,
        plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let prefix = raw
        .output(0)
        .unwrap()
        .expose_stored_prefix()
        .unwrap()
        .as_ptr();
    let before = b.used(Resource::TotalBytes);
    let result = plan.decode(raw, &mut b);
    assert_eq!(b.used(Resource::TotalBytes), before);
    let view = result.value_result().unwrap().unwrap();
    assert_eq!(
        view.message().unwrap().expose_part(Part::Data).as_ptr(),
        prefix.wrapping_add(176)
    );
    let mut compressed = message(b"AAAAAAAAAA", b"", b"", b"");
    compressed.truncate(176);
    compressed.extend_from_slice(&[27, b'A', b'A', 0, 5]);
    let mut b = budget();
    let (plan, _) = message_queue::prepare_receive(name(), options(Action::Old), caps(), &mut b)
        .unwrap()
        .into_parts();
    let raw = wire::decode_call(
        SecretBytes::new(frame(0x8003, 0, &[(256, 22, compressed), (8, 12, vec![])])),
        7,
        plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let prefix = raw
        .output(0)
        .unwrap()
        .expose_stored_prefix()
        .unwrap()
        .as_ptr();
    let before = b.used(Resource::TotalBytes);
    let result = plan.decode(raw, &mut b);
    assert_eq!(b.used(Resource::TotalBytes), before);
    let view = result.value_result().unwrap().unwrap();
    let message = view.message().unwrap();
    assert!(message.expose_part(Part::Data) == b"AAAAAAAAAA");
    assert_eq!(
        message.expose_part(Part::Data).as_ptr(),
        prefix.wrapping_add(176)
    );
}

#[test]
fn short_actual_receivers_bad_regions_and_contradictory_counts_are_typed_errors_with_raw_kept() {
    let fixed = message(b"", b"", b"", b"");
    // Each invalid count has otherwise consistent bounds, so a neighboring guard cannot hide its loss.
    let mut count_over_available = message(b"x", b"", b"", b"");
    count_over_available[156..160].copy_from_slice(&0u32.to_be_bytes());
    let mut part_outside_returned = fixed.clone();
    part_outside_returned[4..8].copy_from_slice(&177u32.to_be_bytes());
    part_outside_returned[152..156].copy_from_slice(&1u32.to_be_bytes());
    part_outside_returned[156..160].copy_from_slice(&1u32.to_be_bytes());
    let mut false_empty = 8u32.to_be_bytes().to_vec();
    false_empty.extend_from_slice(&176u32.to_be_bytes());
    for invalid in [count_over_available, part_outside_returned, false_empty] {
        let result = reply(
            frame(0x8003, 0, &[(256, 12, invalid), (8, 12, vec![])]),
            Action::Same,
            &mut budget(),
        );
        assert!(result.value_result().is_err());
        assert!(!result.reply().expose_raw().is_empty());
    }
    for actual in 0..176 {
        let result = reply(
            frame(
                0x8003,
                0,
                &[
                    (actual as u32, 12, fixed[..actual].to_vec()),
                    (8, 12, vec![]),
                ],
            ),
            Action::Same,
            &mut budget(),
        );
        assert!(result.value_result().is_err());
        assert!(!result.reply().expose_raw().is_empty());
    }
    for (offset, value) in [(0, 257u32), (4, 175), (152, 1), (152, u32::MAX)] {
        let mut raw = fixed.clone();
        raw[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        let result = reply(
            frame(0x8003, 0, &[(256, 12, raw), (8, 12, vec![])]),
            Action::Same,
            &mut budget(),
        );
        assert!(result.value_result().is_err());
    }
    let result = reply(
        frame(0x8003, 0, &[(256, 12, fixed), (7, 12, vec![])]),
        Action::Same,
        &mut budget(),
    );
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::InvalidRecord
    );
    let result = reply(
        frame(0x8003, 0, &[(256, 99, vec![]), (8, 12, vec![])]),
        Action::Same,
        &mut budget(),
    );
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::Unsupported
    );
}

#[test]
fn range_copy_is_atomic_and_returned_image_cost_obeys_the_same_cumulative_budget() {
    let mut image = message(&[1, 0, 0], b"", b"", b"");
    while image.last() == Some(&0) {
        image.pop();
    }
    let raw = frame(0x8003, 0, &[(256, 12, image), (8, 12, vec![])]);
    let (plan, _) =
        message_queue::prepare_receive(name(), options(Action::Same), caps(), &mut budget())
            .unwrap()
            .into_parts();
    let mut b = budget();
    let decoded = wire::decode_call(
        SecretBytes::new(raw.clone()),
        7,
        plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let output = decoded.output(0).unwrap();
    let mut buffer = [0xCC; 8];
    assert_eq!(output.copy_range_into(176..179, &mut buffer).unwrap(), 3);
    assert!(buffer[..3] == [1, 0, 0]);
    assert!(buffer[3..] == [0xCC; 5]);
    let before = buffer;
    assert!(output.copy_range_into(0..257, &mut buffer).is_err());
    assert!(buffer == before);
    assert!(output.copy_range_into(176..179, &mut buffer[..2]).is_err());
    assert!(buffer == before);
    let raw_cost = b.used(Resource::TotalBytes);
    let mut limited = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, raw_cost + 178)
            .unwrap(),
    );
    let decoded = wire::decode_call(
        // Compare identical retained raw allocations; this test isolates the later image allocation.
        SecretBytes::new(raw.clone()),
        7,
        plan.program_reply_plan(),
        &mut limited,
    )
    .unwrap();
    let result = plan.decode(decoded, &mut limited);
    assert_eq!(result.value_result().unwrap_err().kind(), ErrorKind::Limit);
    assert_eq!(limited.used(Resource::TotalBytes), raw_cost);
    assert!(result.api_error().is_some());
    assert!(!result.reply().expose_raw().is_empty());
}

#[test]
fn exact_selector_tokens_and_beginning_are_distinct_from_opaque_zero_keys() {
    assert!(
        ReceiveOptions::new(
            176,
            Selector::Any,
            KeySelection::Beginning,
            Wait::NoWait,
            Action::Same
        )
        .is_err()
    );
    let selectors = [
        (
            Selector::Any,
            &[0x5C, 0xC1, 0xD5, 0xE8, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40][..],
        ),
        (
            Selector::First,
            &[0x5C, 0xC6, 0xC9, 0xD9, 0xE2, 0xE3, 0x40, 0x40, 0x40, 0x40],
        ),
        (
            Selector::Last,
            &[0x5C, 0xD3, 0xC1, 0xE2, 0xE3, 0x40, 0x40, 0x40, 0x40, 0x40],
        ),
        (
            Selector::Next,
            &[0x5C, 0xD5, 0xC5, 0xE7, 0xE3, 0x40, 0x40, 0x40, 0x40, 0x40],
        ),
        (
            Selector::Previous,
            &[0x5C, 0xD7, 0xD9, 0xE5, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40],
        ),
    ];
    for (selector, expected) in selectors {
        let key = if matches!(selector, Selector::Next | Selector::Previous) {
            KeySelection::Beginning
        } else {
            KeySelection::Absent
        };
        let opts = ReceiveOptions::new(176, selector, key, Wait::NoWait, Action::Same).unwrap();
        let (_, frame) = message_queue::prepare_receive(name(), opts, caps(), &mut budget())
            .unwrap()
            .into_parts();
        let frame = frame.bind(0);
        let raw = frame.expose();
        let mut at = 43;
        for index in 0..9 {
            let n = u32::from_be_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
            if index == 4 {
                assert!(raw[at + 12..at + n] == *expected);
            }
            if index == 5 && matches!(selector, Selector::Next | Selector::Previous) {
                assert_eq!(n, 12);
                assert_eq!(
                    u32::from_be_bytes(raw[at + 6..at + 10].try_into().unwrap()),
                    4
                );
            }
            at += n;
        }
    }
    assert!(
        ReceiveOptions::new(
            176,
            Selector::Any,
            KeySelection::Bytes(MessageKey::new([0; 4])),
            Wait::NoWait,
            Action::Same
        )
        .is_ok()
    );
    for (action, wait, expected) in [
        (
            Action::Old,
            Wait::Forever,
            &[0x5C, 0xD6, 0xD3, 0xC4, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40][..],
        ),
        (
            Action::Remove,
            Wait::Seconds(86400),
            &[0x5C, 0xD9, 0xC5, 0xD4, 0xD6, 0xE5, 0xC5, 0x40, 0x40, 0x40],
        ),
    ] {
        let opts =
            ReceiveOptions::new(176, Selector::Any, KeySelection::Absent, wait, action).unwrap();
        let (_, frame) = message_queue::prepare_receive(name(), opts, caps(), &mut budget())
            .unwrap()
            .into_parts();
        let frame = frame.bind(0);
        let raw = frame.expose();
        let mut at = 43;
        for index in 0..9 {
            let n = u32::from_be_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
            if index == 6 {
                assert!(raw[at + 12..at + n] == wait.wire_value().unwrap().to_be_bytes());
            }
            if index == 7 {
                assert!(raw[at + 12..at + n] == *expected);
            }
            at += n;
        }
    }
}

#[test]
fn wrong_family_is_not_a_queue_refusal_and_implicit_formatting_never_exposes_receiver_content() {
    let command =
        wire::prepare_command(String::new(), caps(), MessageOption::All, &mut budget()).unwrap();
    let (command, _) = command.into_parts();
    let mut b = budget();
    let wrong = wire::decode_call(
        SecretBytes::new(frame(0x8002, 1024, &[])),
        7,
        &command,
        &mut b,
    )
    .unwrap();
    let (queue, _) = message_queue::prepare_receive(name(), options(Action::Same), caps(), &mut b)
        .unwrap()
        .into_parts();
    let result = queue.decode(wrong, &mut b);
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::UnexpectedReply
    );
    assert_eq!(result.reply().return_code(), 1024);
    let key = MessageKey::new(*b"PRIV");
    assert!(!format!("{key:?} {key}").contains("PRIV"));
    let result = reply(
        frame(
            0x8003,
            0,
            &[
                (
                    256,
                    12,
                    message(b"SECRET_DATA", b"SECRET_TEXT", b"SECRET_HELP", b""),
                ),
                (8, 12, vec![]),
            ],
        ),
        Action::Remove,
        &mut budget(),
    );
    let value = result.value_result().unwrap().unwrap();
    let message = value.message().unwrap();
    let formatted = format!(
        "{result:?} {result} {value:?} {message:?} {:?}",
        message.key()
    );
    for secret in [
        "SECRET_DATA",
        "SECRET_TEXT",
        "SECRET_HELP",
        "CANARYFILE",
        "CANARY_JOB",
    ] {
        assert!(!formatted.contains(secret));
    }
}
