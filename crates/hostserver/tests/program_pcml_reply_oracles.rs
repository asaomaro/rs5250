//! Independent synthetic reply-layout observations: 20261116-native-hostserver-program/04-pcml D31/D32.
use ts5250_hostserver::{
    program::{
        limits::{Budget, ProgramLimits},
        pcml::PcmlSchema,
        xml::Document,
    },
    secret::SecretBytes,
};
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
#[test]
fn source_offsetfrom_parent_sentinel_is_minus_one_and_smaller_literals_are_invalid() {
    for token in ["-2", "-2147483648", "-٢", "-２"] {
        let text = format!(
            "<pcml version='4.0'><program name='p'><data type='byte' length='1' offsetfrom='{token}'/></program></pcml>"
        );
        let mut b = budget();
        let doc = Document::parse(SecretBytes::new(text.into_bytes()), &mut b).unwrap();
        assert!(PcmlSchema::parse(doc, &mut b).is_err());
    }
    for token in ["", "-1", "-١", "0", "+0", "2", "2147483647"] {
        let text = format!(
            "<pcml version='4.0'><program name='p'><data type='byte' length='1' offsetfrom='{token}'/></program></pcml>"
        );
        let mut b = budget();
        let doc = Document::parse(SecretBytes::new(text.into_bytes()), &mut b).unwrap();
        assert!(PcmlSchema::parse(doc, &mut b).is_ok());
    }
}

use ts5250_hostserver::program::{
    HostCapabilities,
    pcml::{self, CompiledNode, CompiledSchema, InputValues, PcmlReply},
    values::Value,
    wire::{self, MessageOption},
};
fn compile(text: &str) -> CompiledSchema {
    let mut b = budget();
    let doc = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut b).unwrap();
    CompiledSchema::compile(PcmlSchema::parse(doc, &mut b).unwrap(), &mut b).unwrap()
}
fn graph(attrs: &str, fields: &str) -> CompiledSchema {
    compile(&format!(
        "<pcml version='4.0'><program name='p' {attrs}>{fields}</program></pcml>"
    ))
}
fn node<'s>(g: &'s CompiledSchema, path: &[usize]) -> CompiledNode<'s> {
    let mut n = g.programs().next().unwrap().node();
    for i in path {
        n = n.children().nth(*i).unwrap();
    }
    n
}
/// Fixed numeric synthetic response records, independent of the request/RLE serializers.
fn packet(rc: u16, records: &[(usize, u16, &[u8])]) -> SecretBytes {
    let mut bytes = vec![0u8; 24];
    bytes[6..8].copy_from_slice(&0xe008u16.to_be_bytes());
    bytes[12..16].copy_from_slice(&7u32.to_be_bytes());
    bytes[16..18].copy_from_slice(&4u16.to_be_bytes());
    bytes[18..20].copy_from_slice(&(if rc == 0 { 0x8003u16 } else { 0x9003 }).to_be_bytes());
    bytes[20..22].copy_from_slice(&rc.to_be_bytes());
    bytes[22..24].copy_from_slice(&(records.len() as u16).to_be_bytes());
    for (declared, usage, body) in records {
        bytes.extend_from_slice(&((12 + body.len()) as u32).to_be_bytes());
        bytes.extend_from_slice(&0x1103u16.to_be_bytes());
        bytes.extend_from_slice(&(*declared as u32).to_be_bytes());
        bytes.extend_from_slice(&usage.to_be_bytes());
        bytes.extend_from_slice(body);
    }
    let len = bytes.len() as u32;
    bytes[..4].copy_from_slice(&len.to_be_bytes());
    SecretBytes::new(bytes)
}
fn decode<'s>(g: &'s CompiledSchema, rc: u16, records: &[(usize, u16, &[u8])]) -> PcmlReply<'s> {
    let mut b = budget();
    let inputs = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    let prepared = pcml::prepare(
        g.programs().next().unwrap(),
        inputs,
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut b,
    )
    .unwrap();
    let (plan, _frame) = prepared.into_parts();
    let raw = wire::decode_call(packet(rc, records), 7, plan.program_reply_plan(), &mut b).unwrap();
    plan.decode(raw, &mut b)
}
fn raw_value<'a, 's>(
    reply: &'a PcmlReply<'s>,
    n: &CompiledNode<'s>,
    indices: &[usize],
) -> &'a [u8] {
    let tree = reply.value_result().unwrap().unwrap();
    let item = tree.get(n, indices).unwrap().unwrap();
    let Value::Raw(value) = item.value().unwrap() else {
        panic!("expected synthetic raw value")
    };
    value.expose()
}
#[test]
fn source_nested_origins_are_absolute_or_immediate_parent_and_never_rewind() {
    let bytes: [u8; 16] = std::array::from_fn(|i| (i + 1) as u8);
    for (origin, expected) in [
        ("", 4),
        ("offsetfrom='-1'", 4),
        ("offsetfrom='0'", 3),
        ("offsetfrom='s'", 3),
        ("offsetfrom='2'", 4),
    ] {
        let g = graph(
            "",
            &format!(
                "<struct name='s' usage='output' outputsize='16'><data type='byte' length='2'/><struct name='inner'><data name='a' type='byte' length='1' offset='1' {origin}/></struct></struct>"
            ),
        );
        let reply = decode(&g, 0, &[(16, 12, &bytes)]);
        assert_eq!(raw_value(&reply, &node(&g, &[0, 1, 0]), &[]), [expected]);
    }
    let g = graph(
        "",
        "<struct name='s' usage='output' outputsize='16'><data type='byte' length='3'/><data name='a' type='byte' length='1' offset='1'/></struct>",
    );
    let reply = decode(&g, 0, &[(16, 12, &bytes)]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 1]), &[]), [4]);
}
#[test]
fn source_scalar_and_struct_arrays_apply_offsets_at_their_distinct_boundaries() {
    let bytes: [u8; 16] = std::array::from_fn(|i| (i + 1) as u8);
    let g = graph(
        "",
        "<struct name='s' usage='output' count='2' outputsize='16'><data name='a' type='byte' length='1' offset='1'/></struct>",
    );
    let reply = decode(&g, 0, &[(16, 12, &bytes)]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 0]), &[0]), [2]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 0]), &[1]), [4]);
    let g = graph(
        "",
        "<data name='a' type='byte' length='1' usage='output' count='2' outputsize='16' offset='1'/>",
    );
    let reply = decode(&g, 0, &[(16, 12, &bytes)]);
    assert_eq!(raw_value(&reply, &node(&g, &[0]), &[0]), [2]);
    assert_eq!(raw_value(&reply, &node(&g, &[0]), &[1]), [3]);
    let g = graph(
        "",
        "<struct name='s' usage='output' count='2' outputsize='16' offset='2'><data name='a' type='byte' length='1'/></struct>",
    );
    let reply = decode(&g, 0, &[(16, 12, &bytes)]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 0]), &[0]), [3]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 0]), &[1]), [4]);
}
#[test]
fn source_anonymous_alias_does_not_invent_an_origin_entry() {
    let bytes: [u8; 16] = std::array::from_fn(|i| (i + 1) as u8);
    for (name, expected) in [("", 3), ("name='alias'", 4)] {
        let g = compile(&format!(
            "<pcml version='4.0'><struct name='F'><data name='a' type='byte' length='1' offset='1'/></struct><program name='p'><struct name='s' usage='output' outputsize='16'><data type='byte' length='2'/><data type='struct' struct='F' {name}/></struct></program></pcml>"
        ));
        let reply = decode(&g, 0, &[(16, 12, &bytes)]);
        assert_eq!(raw_value(&reply, &node(&g, &[0, 1, 0]), &[]), [expected]);
    }
}
#[test]
fn zero_reference_arrays_keep_source_scalar_and_container_offset_difference() {
    let bytes: [u8; 16] = std::array::from_fn(|i| (i + 1) as u8);
    for (middle, expected) in [
        (
            "<data name='empty' type='byte' length='1' count='n' offset='7'/>",
            1,
        ),
        (
            "<struct name='empty' count='n' offset='7'><data type='byte' length='1'/></struct>",
            8,
        ),
    ] {
        let g = graph(
            "",
            &format!(
                "<data name='n' type='int' length='4' usage='input' init='0'/><struct name='s' usage='output' outputsize='16'>{middle}<data name='a' type='byte' length='1'/></struct>"
            ),
        );
        let reply = decode(&g, 0, &[(16, 12, &bytes)]);
        assert_eq!(raw_value(&reply, &node(&g, &[1, 1]), &[]), [expected]);
    }
}
#[test]
fn zero_offset_skips_origin_lookup_but_positive_offset_checks_actual_range() {
    let g = graph(
        "",
        "<data type='byte' length='1' usage='output' offset='0' offsetfrom='999'/>",
    );
    let reply = decode(&g, 0, &[(1, 12, &[7])]);
    assert_eq!(raw_value(&reply, &node(&g, &[0]), &[]), [7]);
    let g = graph(
        "",
        "<data type='byte' length='1' usage='output' offset='2' offsetfrom='16'/>",
    );
    let reply = decode(&g, 0, &[(1, 12, &[7])]);
    assert!(reply.value_result().is_err());
    assert_eq!(
        reply.reply().expose_raw(),
        packet(0, &[(1, 12, &[7])]).expose()
    );
}
#[test]
fn returned_integer_overlay_follows_parseorder_subsets_and_repeated_attempts() {
    let fields = "<data name='n' type='int' length='4' usage='inputoutput' init='1'/><data name='a' type='byte' length='n' usage='output' outputsize='8'/>";
    for (order, width, roots) in [("n a", 2, 2), ("a n", 1, 2), ("a n a", 2, 2), ("a", 1, 1)] {
        let g = graph(&format!("parseorder='{order}'"), fields);
        let reply = decode(&g, 0, &[(4, 12, &[0, 0, 0, 2]), (3, 12, &[7, 8, 9])]);
        assert_eq!(raw_value(&reply, &node(&g, &[1]), &[]), &[7, 8][..width]);
        let tree = reply.value_result().unwrap().unwrap();
        assert_eq!(tree.roots().count(), roots);
        assert_eq!(
            tree.get(&node(&g, &[0]), &[]).unwrap().is_some(),
            roots == 2
        );
    }
}
#[test]
fn future_returned_integer_is_not_pre_read_and_failure_retains_the_entire_raw() {
    let fields = "<data name='n' type='int' length='4' usage='output'/><data name='a' type='byte' length='n' usage='output' outputsize='8'/>";
    let g = graph("parseorder='a n'", fields);
    let reply = decode(&g, 0, &[(4, 12, &[0, 0, 0, 2]), (3, 12, &[7, 8, 9])]);
    assert!(reply.value_result().is_err());
    assert_eq!(
        reply.reply().expose_raw(),
        packet(0, &[(4, 12, &[0, 0, 0, 2]), (3, 12, &[7, 8, 9])]).expose()
    );
    let g = graph("parseorder='n a'", fields);
    let reply = decode(&g, 0, &[(4, 12, &[0, 0, 0, 2]), (3, 12, &[7, 8, 9])]);
    assert_eq!(raw_value(&reply, &node(&g, &[1]), &[]), [7, 8]);
}
#[test]
fn returned_array_local_integer_widths_are_resolved_per_element() {
    let g = graph(
        "",
        "<struct name='s' count='2' usage='output' outputsize='16'><data name='n' type='int' length='4'/><data name='a' type='byte' length='n'/></struct>",
    );
    let reply = decode(&g, 0, &[(11, 12, &[0, 0, 0, 1, 7, 0, 0, 0, 2, 8, 9])]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 1]), &[0]), [7]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 1]), &[1]), [8, 9]);
}
#[test]
fn scalar_negative_offset_rejects_while_container_negative_reference_is_sequential() {
    let prefix = "<data name='n' type='int' length='8' usage='input' init='-1'/>";
    let g = graph(
        "",
        &format!("{prefix}<data type='byte' length='1' usage='output' offset='n'/>"),
    );
    let reply = decode(&g, 0, &[(1, 12, &[7])]);
    assert!(reply.value_result().is_err());
    let g = graph(
        "",
        &format!(
            "{prefix}<struct name='s' usage='output' offset='n'><data name='a' type='byte' length='1'/></struct>"
        ),
    );
    let reply = decode(&g, 0, &[(1, 12, &[7])]);
    assert_eq!(raw_value(&reply, &node(&g, &[1, 0]), &[]), [7]);
}
#[test]
fn receiver_tail_and_request_capacity_do_not_change_declared_scalar_width() {
    let g = graph("", "<data type='byte' length='1' usage='output'/>");
    let reply = decode(&g, 0, &[(3, 12, &[7, 8, 9])]);
    assert_eq!(raw_value(&reply, &node(&g, &[0]), &[]), [7]);
    assert_eq!(reply.reply().output(0).unwrap().requested_capacity(), 1);
    assert_eq!(reply.reply().output(0).unwrap().actual_len(), Some(3));
    assert_eq!(
        reply.reply().expose_raw(),
        packet(0, &[(3, 12, &[7, 8, 9])]).expose()
    );
}
#[test]
fn logical_zero_suffix_and_rle_use_actual_subranges_without_full_receiver_clones() {
    let g = graph(
        "",
        "<struct name='s' usage='output' outputsize='8'><data type='byte' length='1'/><data name='a' type='byte' length='3' offset='1'/></struct>",
    );
    let reply = decode(&g, 0, &[(8, 12, &[1, 2])]);
    assert_eq!(raw_value(&reply, &node(&g, &[0, 1]), &[]), [2, 0, 0]);
    let g = graph(
        "",
        "<data type='byte' length='2' usage='output' offset='7' outputsize='3'/>",
    );
    // Source N5: this independent five-byte token expands to ten alternating bytes, regardless of declaration.
    for declared in [0, 20] {
        let reply = decode(&g, 0, &[(declared, 22, &[27, 1, 2, 0, 5])]);
        assert_eq!(raw_value(&reply, &node(&g, &[0]), &[]), [2, 1]);
        assert_eq!(reply.reply().output(0).unwrap().actual_len(), Some(10));
    }
}
#[test]
fn zero_actual_length_can_describe_an_empty_array_but_not_a_required_scalar() {
    let g = graph(
        "",
        "<data name='n' type='int' length='4' usage='input' init='0'/><data type='byte' length='1' usage='output' count='n' outputsize='1'/>",
    );
    let reply = decode(&g, 0, &[(0, 12, &[])]);
    let tree = reply.value_result().unwrap().unwrap();
    assert_eq!(tree.roots().count(), 1);
    assert_eq!(tree.roots().next().unwrap().children().count(), 0);
    let g = graph(
        "",
        "<data type='byte' length='1' count='0' usage='output'/>",
    );
    let reply = decode(&g, 0, &[(1, 12, &[7])]);
    assert_eq!(raw_value(&reply, &node(&g, &[0]), &[]), [7]);
    let reply = decode(&g, 0, &[(0, 12, &[])]);
    assert!(reply.value_result().is_err());
    assert_eq!(reply.reply().output(0).unwrap().actual_len(), Some(0));
}
#[test]
fn a_later_invalid_scalar_never_publishes_a_partial_tree_and_raw_is_intact() {
    let g = graph(
        "",
        "<data type='byte' length='1' usage='output'/><data type='packed' length='1' usage='output'/>",
    );
    let reply = decode(&g, 0, &[(1, 12, &[7]), (1, 12, &[0xfa])]);
    assert!(reply.value_result().is_err());
    assert_eq!(reply.reply().output_count(), 2);
    assert_eq!(
        reply.reply().expose_raw(),
        packet(0, &[(1, 12, &[7]), (1, 12, &[0xfa])]).expose()
    );
}
#[test]
fn host_refusal_is_distinct_from_a_typed_interpretation_failure() {
    let g = graph("", "<data type='byte' length='1' usage='output'/>");
    let reply = decode(&g, 1024, &[]);
    assert!(reply.value_result().unwrap().is_none());
    assert_eq!(reply.reply().return_code(), 1024);
    assert_eq!(reply.reply().expose_raw(), packet(1024, &[]).expose());
}
#[test]
fn service_api_refusal_and_business_integer_errno_remain_separate_from_pcml_values() {
    let attrs = "path='/QSYS.LIB/TESTLIB.LIB/PROC.SRVPGM' entrypoint='GO' returnvalue='integer'";
    let g = graph(attrs, "<data type='byte' length='1' usage='output'/>");
    let reply = decode(
        &g,
        0,
        &[
            (8, 12, &[0, 0, 0, 8, 0, 0, 0, 0]),
            (8, 12, &[0, 0, 0, 7, 0, 0, 0, 3]),
            (1, 12, &[9]),
        ],
    );
    assert_eq!(raw_value(&reply, &node(&g, &[0]), &[]), [9]);
    let service = reply.service_reply().unwrap();
    let returned = service.value_result().unwrap().unwrap().returned().unwrap();
    assert_eq!(returned.integer(), Some(7));
    assert_eq!(returned.errno(), Some(3));
    let g = graph(
        attrs,
        "<data type='char' length='1' ccsid='999' usage='output'/>",
    );
    let reply = decode(
        &g,
        0,
        &[
            (8, 12, &[0, 0, 0, 8, 0, 0, 0, 4]),
            (8, 12, &[0; 8]),
            (1, 12, &[0xc1]),
        ],
    );
    assert!(reply.value_result().unwrap().is_none());
    assert!(
        reply
            .service_reply()
            .unwrap()
            .value_result()
            .unwrap()
            .unwrap()
            .returned()
            .is_none()
    );
    assert_eq!(reply.reply().output_count(), 3);
}
#[test]
fn typed_budget_failure_keeps_the_raw_reply_and_allocates_no_partial_success() {
    let g = graph("", "<data type='byte' length='1' usage='output'/>");
    let mut b = budget();
    let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    let (plan, _) = pcml::prepare(
        g.programs().next().unwrap(),
        input,
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut b,
    )
    .unwrap()
    .into_parts();
    let raw = wire::decode_call(
        packet(0, &[(1, 12, &[7])]),
        7,
        plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let mut denied = Budget::new(
        ProgramLimits::default()
            .with_limit(ts5250_hostserver::program::limits::Resource::TotalBytes, 0)
            .unwrap(),
    );
    let reply = plan.decode(raw, &mut denied);
    assert_eq!(
        reply.value_result().unwrap_err().kind(),
        ts5250_hostserver::program::error::ErrorKind::Limit
    );
    assert_eq!(
        reply.reply().expose_raw(),
        packet(0, &[(1, 12, &[7])]).expose()
    );
}
#[test]
fn reply_text_uses_explicit_pcml_trim_and_preserves_unspecified_padding() {
    for (trim, expected) in [("", "A  "), ("trim='right'", "A")] {
        let g = graph(
            "",
            &format!("<data type='char' length='3' ccsid='37' usage='output' {trim}/>"),
        );
        let reply = decode(&g, 0, &[(3, 12, &[0xc1, 0x40, 0x40])]);
        let tree = reply.value_result().unwrap().unwrap();
        let value = tree.get(&node(&g, &[0]), &[]).unwrap().unwrap();
        let Value::Text(text) = value.value().unwrap() else {
            panic!("expected text")
        };
        assert_eq!(text.as_str(), expected);
    }
    let g = graph(
        "",
        "<data type='char' length='10' ccsid='1200' usage='output' trim='left'/>",
    );
    let reply = decode(&g, 0, &[(10, 12, &[0, 32, 0, 32, 0, 32, 0, 32, 0, 65])]);
    let tree = reply.value_result().unwrap().unwrap();
    let value = tree.get(&node(&g, &[0]), &[]).unwrap().unwrap();
    let Value::Text(text) = value.value().unwrap() else {
        panic!("expected text")
    };
    assert_eq!(text.as_str(), " A");
}
#[test]
fn reply_ieee_payload_and_decimal_negative_zero_are_not_normalized() {
    let g = graph(
        "",
        "<data type='float' length='4' usage='output'/><data type='packed' length='1' usage='output'/>",
    );
    let reply = decode(
        &g,
        0,
        &[(4, 12, &[0x7f, 0xc0, 0x12, 0x34]), (1, 12, &[0x0d])],
    );
    let tree = reply.value_result().unwrap().unwrap();
    let f = tree.get(&node(&g, &[0]), &[]).unwrap().unwrap();
    let Value::F32Bits(bits) = f.value().unwrap() else {
        panic!("expected float bits")
    };
    assert_eq!(*bits, 0x7fc01234);
    let d = tree.get(&node(&g, &[1]), &[]).unwrap().unwrap();
    let Value::Decimal(decimal) = d.value().unwrap() else {
        panic!("expected decimal")
    };
    assert!(decimal.is_negative());
    assert!(decimal.expose_digits().iter().all(|&v| v == 0));
}
#[test]
fn explicit_program_origin_is_missing_while_default_program_parent_means_absolute_zero() {
    let g = graph(
        "",
        "<data type='byte' length='1' usage='output' outputsize='4' offset='1' offsetfrom='p'/>",
    );
    let reply = decode(&g, 0, &[(4, 12, &[1, 2, 3, 4])]);
    assert!(reply.value_result().is_err());
    assert_eq!(
        reply.reply().expose_raw(),
        packet(0, &[(4, 12, &[1, 2, 3, 4])]).expose()
    );
    let g = graph(
        "",
        "<data type='byte' length='1' usage='output' outputsize='4' offset='1'/>",
    );
    let reply = decode(&g, 0, &[(4, 12, &[1, 2, 3, 4])]);
    assert_eq!(raw_value(&reply, &node(&g, &[0]), &[]), [2]);
}
#[test]
fn negative_container_offsets_must_not_truncate_outside_the_signed_32bit_domain() {
    let g = graph(
        "",
        "<data name='n' type='int' length='8' usage='input' init='-4294967297'/><struct name='s' usage='output' offset='n'><data type='byte' length='1'/></struct>",
    );
    let reply = decode(&g, 0, &[(1, 12, &[7])]);
    assert!(reply.value_result().is_err());
    assert_eq!(reply.reply().output_count(), 1);
}
#[test]
fn same_count_return_does_not_discard_known_input_integers_like_source_redimension() {
    for returned in [2u8, 1] {
        let g = graph(
            "",
            "<data name='n' type='int' length='4' usage='inputoutput' init='2'/><struct name='s' usage='input' count='n'><data name='w' type='int' length='4' init='7'/></struct><data name='b' type='byte' length='s.w' count='2' usage='output' outputsize='16'/>",
        );
        let mut b = budget();
        let mut elements = vec![];
        for value in [1, 3] {
            let scalar =
                pcml::InputValue::scalar(node(&g, &[1, 0]), Value::I32(value), &mut b).unwrap();
            elements
                .push(pcml::InputValue::structure(node(&g, &[1]), vec![scalar], &mut b).unwrap());
        }
        let array = pcml::InputValue::array(node(&g, &[1]), elements, &mut b).unwrap();
        let input = InputValues::new(g.programs().next().unwrap(), vec![array], &mut b).unwrap();
        let (plan, _) = pcml::prepare(
            g.programs().next().unwrap(),
            input,
            HostCapabilities {
                version: 0x70500,
                data_stream_level: 11,
                job_ccsid: 37,
            },
            MessageOption::All,
            &mut b,
        )
        .unwrap()
        .into_parts();
        let raw = wire::decode_call(
            packet(0, &[(4, 12, &[0, 0, 0, returned]), (16, 12, &[9; 16])]),
            7,
            plan.program_reply_plan(),
            &mut b,
        )
        .unwrap();
        let reply = plan.decode(raw, &mut b);
        if returned == 1 {
            assert!(reply.value_result().is_err());
            assert_eq!(reply.reply().output_count(), 2);
            continue;
        }
        assert_eq!(raw_value(&reply, &node(&g, &[2]), &[0]), [9]);
        assert_eq!(raw_value(&reply, &node(&g, &[2]), &[1]), [9; 3]);
        assert_eq!(reply.reply().output(1).unwrap().actual_len(), Some(16));
    }
}
#[test]
fn even_an_empty_success_tree_obeys_the_typed_operation_depth_floor() {
    let g = graph("", "");
    let mut b = budget();
    let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    let (plan, _) = pcml::prepare(
        g.programs().next().unwrap(),
        input,
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut b,
    )
    .unwrap()
    .into_parts();
    let raw = wire::decode_call(packet(0, &[]), 7, plan.program_reply_plan(), &mut b).unwrap();
    let mut typed = Budget::new(
        ProgramLimits::default()
            .with_limit(ts5250_hostserver::program::limits::Resource::XmlDepth, 0)
            .unwrap(),
    );
    let reply = plan.decode(raw, &mut typed);
    assert_eq!(
        reply.value_result().unwrap_err().kind(),
        ts5250_hostserver::program::error::ErrorKind::Limit
    );
    assert_eq!(reply.reply().expose_raw(), packet(0, &[]).expose());
}
#[test]
fn program_raw_admission_counts_retained_capacity_before_a_pcml_wrapper_can_keep_it() {
    let g = graph("", "<data type='byte' length='1' usage='output'/>");
    let mut b = budget();
    let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    let (plan, _) = pcml::prepare(
        g.programs().next().unwrap(),
        input,
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut b,
    )
    .unwrap()
    .into_parts();
    let bytes = packet(0, &[(1, 12, &[7])]);
    for spare in [false, true] {
        let mut owned = Vec::with_capacity(if spare { 4096 } else { bytes.len() });
        owned.extend_from_slice(bytes.expose());
        let mut limited = Budget::new(
            ProgramLimits::default()
                .with_limit(
                    ts5250_hostserver::program::limits::Resource::TotalBytes,
                    1023,
                )
                .unwrap(),
        );
        let reply = wire::decode_call(
            SecretBytes::new(owned),
            7,
            plan.program_reply_plan(),
            &mut limited,
        );
        if spare {
            assert_eq!(
                reply.unwrap_err().kind(),
                ts5250_hostserver::program::error::ErrorKind::Limit
            );
        } else {
            assert!(reply.is_ok());
        }
    }
}
#[test]
fn paired_attribute_raw_admission_counts_retained_capacity_too() {
    let mut bytes = vec![0u8; 36];
    bytes[..4].copy_from_slice(&36u32.to_be_bytes());
    bytes[6..8].copy_from_slice(&0xe008u16.to_be_bytes());
    bytes[12..16].copy_from_slice(&7u32.to_be_bytes());
    bytes[16..18].copy_from_slice(&16u16.to_be_bytes());
    bytes[18..20].copy_from_slice(&0x8001u16.to_be_bytes());
    bytes[22..26].copy_from_slice(&37u32.to_be_bytes());
    bytes[34..36].copy_from_slice(&11u16.to_be_bytes());
    for spare in [false, true] {
        let mut owned = Vec::with_capacity(if spare { 4096 } else { 36 });
        owned.extend_from_slice(&bytes);
        let mut limited = Budget::new(
            ProgramLimits::default()
                .with_limit(
                    ts5250_hostserver::program::limits::Resource::TotalBytes,
                    1023,
                )
                .unwrap(),
        );
        let reply = wire::decode_attributes(SecretBytes::new(owned), 7, &mut limited);
        if spare {
            assert_eq!(
                reply.unwrap_err().kind(),
                ts5250_hostserver::program::error::ErrorKind::Limit
            );
        } else {
            assert!(reply.is_ok());
        }
    }
}
#[test]
fn per_element_offset_references_are_valid_for_scalar_arrays_but_not_container_headers() {
    for container in [false, true] {
        let output = if container {
            "<struct name='s' usage='output' count='2' offset='o' outputsize='8'><data name='a' type='byte' length='1'/></struct>"
        } else {
            "<data name='a' type='byte' length='1' usage='output' count='2' offset='o' outputsize='8'/>"
        };
        let g = graph(
            "",
            &format!("<data name='o' type='int' length='4' usage='input' count='2'/>{output}"),
        );
        let mut b = budget();
        let mut elements = vec![];
        for offset in [1, 4] {
            elements.push(
                pcml::InputValue::scalar(node(&g, &[0]), Value::I32(offset), &mut b).unwrap(),
            );
        }
        let array = pcml::InputValue::array(node(&g, &[0]), elements, &mut b).unwrap();
        let input = InputValues::new(g.programs().next().unwrap(), vec![array], &mut b).unwrap();
        let (plan, _) = pcml::prepare(
            g.programs().next().unwrap(),
            input,
            HostCapabilities {
                version: 0x70500,
                data_stream_level: 11,
                job_ccsid: 37,
            },
            MessageOption::All,
            &mut b,
        )
        .unwrap()
        .into_parts();
        let raw = wire::decode_call(
            packet(0, &[(8, 12, &[1, 2, 3, 4, 5, 6, 7, 8])]),
            7,
            plan.program_reply_plan(),
            &mut b,
        )
        .unwrap();
        let reply = plan.decode(raw, &mut b);
        if container {
            assert!(reply.value_result().is_err());
        } else {
            assert_eq!(raw_value(&reply, &node(&g, &[1]), &[0]), [2]);
            assert_eq!(raw_value(&reply, &node(&g, &[1]), &[1]), [5]);
        }
    }
}
#[test]
fn array_work_limit_is_admitted_before_attempting_a_short_returned_region() {
    let g = graph(
        "",
        "<data type='byte' length='1' count='3' usage='output' outputsize='1'/>",
    );
    let mut b = budget();
    let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    let (plan, _) = pcml::prepare(
        g.programs().next().unwrap(),
        input,
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut b,
    )
    .unwrap()
    .into_parts();
    let raw = wire::decode_call(
        packet(0, &[(1, 12, &[7])]),
        7,
        plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let mut typed = Budget::new(
        ProgramLimits::default()
            .with_limit(
                ts5250_hostserver::program::limits::Resource::ArrayElements,
                2,
            )
            .unwrap(),
    );
    let reply = plan.decode(raw, &mut typed);
    assert_eq!(
        reply.value_result().unwrap_err().kind(),
        ts5250_hostserver::program::error::ErrorKind::Limit
    );
    assert_eq!(
        reply.reply().expose_raw(),
        packet(0, &[(1, 12, &[7])]).expose()
    );
}
