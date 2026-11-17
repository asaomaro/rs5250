//! Independently authored PCML input-layout cases; numeric source facts: child04 D23.
use ts5250_hostserver::{
    program::{
        HostCapabilities,
        limits::{Budget, ProgramLimits, Resource},
        pcml::{self, CompiledNode, CompiledSchema, InputValue, InputValues, PcmlSchema},
        values::Value,
        wire::MessageOption,
        xml::Document,
    },
    secret::SecretBytes,
};
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
fn graph(fields: &str) -> CompiledSchema {
    let xml = format!("<pcml version='4.0'><program name='p'>{fields}</program></pcml>");
    let mut b = budget();
    let d = Document::parse(SecretBytes::new(xml.into_bytes()), &mut b).unwrap();
    CompiledSchema::compile(PcmlSchema::parse(d, &mut b).unwrap(), &mut b).unwrap()
}
fn field(g: &CompiledSchema, i: usize) -> CompiledNode<'_> {
    g.programs()
        .next()
        .unwrap()
        .node()
        .children()
        .nth(i)
        .unwrap()
}
fn caps() -> HostCapabilities {
    HostCapabilities {
        version: 0x70500,
        data_stream_level: 11,
        job_ccsid: 37,
    }
}
fn request<'s>(g: &'s CompiledSchema, values: Vec<InputValue<'s>>, b: &mut Budget) -> SecretBytes {
    let input = InputValues::new(g.programs().next().unwrap(), values, b).unwrap();
    pcml::prepare(
        g.programs().next().unwrap(),
        input,
        caps(),
        MessageOption::All,
        b,
    )
    .unwrap()
    .into_parts()
    .1
    .bind(17)
}
/// Inspect the wire directly, independently of the PCML plan's own size accessors.
fn records(bytes: &[u8]) -> Vec<(usize, u16, Vec<u8>)> {
    assert_eq!(
        u16::from_be_bytes(bytes[18..20].try_into().unwrap()),
        0x1003
    );
    let count = u16::from_be_bytes(bytes[41..43].try_into().unwrap()) as usize;
    let mut at = 43;
    let mut out = vec![];
    for _ in 0..count {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(&bytes[at + 4..at + 6], &[0x11, 0x03]);
        let max = u32::from_be_bytes(bytes[at + 6..at + 10].try_into().unwrap()) as usize;
        let usage = u16::from_be_bytes(bytes[at + 10..at + 12].try_into().unwrap());
        out.push((max, usage, bytes[at + 12..at + len].to_vec()));
        at += len;
    }
    assert_eq!(at, bytes.len());
    out
}
#[test]
fn source_whole_array_outputsize_and_zero_fallback_are_not_per_element() {
    for (extra, expected) in [("outputsize='5'", 5), ("outputsize='0'", 6), ("", 6)] {
        let g = graph(&format!(
            "<data type='byte' length='3' count='2' usage='output' {extra}/>"
        ));
        let wire = request(&g, vec![], &mut budget());
        assert_eq!(records(wire.expose()), vec![(expected, 22, vec![])]);
    }
}
#[test]
fn source_vrm_reserve_and_input_exclusion_are_separate() {
    let g = graph(
        "<struct name='s' usage='inputoutput'><data type='byte' length='1' init='1'/><data type='byte' length='2' init='2' minvrm='V7R6M0'/></struct>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![(3, 33, vec![1])]
    );
}
#[test]
fn source_input_offset_and_outputsize_do_not_insert_padding() {
    let g = graph(
        "<struct name='s' usage='inputoutput' outputsize='8'><data type='byte' length='1' init='1'/><data type='byte' length='1' init='2' offset='9'/></struct>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![(8, 33, vec![1, 2])]
    );
}
#[test]
fn source_parent_usage_controls_input_and_missing_descendant_is_rejected() {
    let g = graph(
        "<struct name='s' usage='input'><data type='byte' length='1' init='1' usage='output'/></struct>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![(1, 11, vec![1])]
    );
    let g = graph(
        "<struct name='s' usage='input'><data type='byte' length='1' usage='output'/></struct>",
    );
    let mut b = budget();
    let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    assert!(
        pcml::prepare(
            g.programs().next().unwrap(),
            input,
            caps(),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
}
#[test]
fn selected_initializer_is_checked_even_when_caller_supplies_a_valid_override() {
    let g = graph("<data type='byte' length='1' usage='input' init='128'/>");
    let mut b = budget();
    let value =
        InputValue::scalar(field(&g, 0), Value::Raw(SecretBytes::new(vec![7])), &mut b).unwrap();
    let input = InputValues::new(g.programs().next().unwrap(), vec![value], &mut b).unwrap();
    assert!(
        pcml::prepare(
            g.programs().next().unwrap(),
            input,
            caps(),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
    // A dynamic width bypasses static init validation; the actual scalar path must still check the init.
    let g = graph(
        "<data name='width' type='int' length='4' usage='input' init='1'/><data type='byte' length='width' usage='input' init='128'/>",
    );
    let mut b = budget();
    let value =
        InputValue::scalar(field(&g, 1), Value::Raw(SecretBytes::new(vec![7])), &mut b).unwrap();
    let input = InputValues::new(g.programs().next().unwrap(), vec![value], &mut b).unwrap();
    assert!(
        pcml::prepare(
            g.programs().next().unwrap(),
            input,
            caps(),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
}
#[test]
fn array_local_reference_uses_each_elements_integer_value() {
    let g = graph(
        "<struct name='s' count='2' usage='input'><data name='n' type='int' length='4'/><data name='a' type='byte' length='n' init='7'/></struct>",
    );
    let mut b = budget();
    let mut elements = vec![];
    for n in [1, 3] {
        let scalar = InputValue::scalar(
            field(&g, 0).children().next().unwrap(),
            Value::I32(n),
            &mut b,
        )
        .unwrap();
        elements.push(InputValue::structure(field(&g, 0), vec![scalar], &mut b).unwrap());
    }
    let array = InputValue::array(field(&g, 0), elements, &mut b).unwrap();
    assert_eq!(
        records(request(&g, vec![array], &mut b).expose()),
        vec![(12, 11, vec![0, 0, 0, 1, 7, 0, 0, 0, 3, 7, 7, 7])]
    );
}
#[test]
fn scalar_reference_tolerates_extra_array_context_but_not_integer_truncation() {
    let g = graph(
        "<data name='n' type='int' length='4' usage='input' init='2'/><struct name='s' count='2' usage='input'><data type='byte' length='n' init='7'/></struct>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![(4, 11, vec![0, 0, 0, 2]), (4, 11, vec![7; 4])]
    );
    for n in ["4294967297", "-1"] {
        let g = graph(&format!(
            "<data name='n' type='int' length='8' usage='input' init='{n}'/><data type='byte' length='n' usage='input' init='7'/>"
        ));
        let mut b = budget();
        let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
        assert!(
            pcml::prepare(
                g.programs().next().unwrap(),
                input,
                caps(),
                MessageOption::All,
                &mut b
            )
            .is_err()
        );
    }
}
#[test]
fn unresolved_output_only_dependency_is_not_guessed_from_default_or_zero() {
    let g = graph(
        "<data name='n' type='int' length='4' usage='output'/><data type='byte' length='n' usage='input' init='7'/>",
    );
    let mut b = budget();
    let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    assert!(
        pcml::prepare(
            g.programs().next().unwrap(),
            input,
            caps(),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
}
#[test]
fn literal_zero_is_scalar_and_referenced_zero_is_an_empty_input() {
    let g = graph(
        "<data type='byte' length='3' count='0' usage='input' init='7'/><data name='n' type='int' length='4' usage='input' init='0'/><data type='byte' length='3' count='n' usage='input'/>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![(3, 11, vec![7; 3]), (4, 11, vec![]), (0, 11, vec![])]
    );
    for usage in ["output", "inputoutput"] {
        let g = graph(&format!(
            "<data name='n' type='int' length='4' usage='input' init='0'/><data type='byte' length='3' count='n' usage='{usage}'/>"
        ));
        let mut b = budget();
        let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
        assert!(
            pcml::prepare(
                g.programs().next().unwrap(),
                input,
                caps(),
                MessageOption::All,
                &mut b
            )
            .is_err()
        );
    }
}
#[test]
fn prepare_requires_its_own_metadata_budget_even_for_a_schema_with_no_arguments() {
    let g = graph("");
    let mut b = budget();
    let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    let mut denied = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 0)
            .unwrap(),
    );
    assert!(
        pcml::prepare(
            g.programs().next().unwrap(),
            input,
            caps(),
            MessageOption::All,
            &mut denied
        )
        .is_err()
    );
}
#[test]
fn empty_arrays_validate_static_init_without_inventing_a_dynamic_element() {
    let bad = graph(
        "<data name='n' type='int' length='4' usage='input' init='0'/><data type='byte' length='1' count='n' usage='input' init='BADTOKEN'/>",
    );
    let mut b = budget();
    let inputs = InputValues::new(bad.programs().next().unwrap(), vec![], &mut b).unwrap();
    assert!(
        pcml::prepare(
            bad.programs().next().unwrap(),
            inputs,
            caps(),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
    let empty = graph(
        "<data name='n' type='int' length='4' usage='input' init='0'/><data type='byte' length='n' count='n' usage='input' init='BADTOKEN'/>",
    );
    assert_eq!(
        records(request(&empty, vec![], &mut budget()).expose()),
        vec![(4, 11, vec![]), (0, 11, vec![])]
    );
}
#[test]
fn sibling_array_reference_uses_numeric_prefix_without_ancestor_identity_aliasing() {
    let g = graph(
        "<struct name='a' count='2' usage='input'><data name='n' type='int' length='4'/></struct><data name='b' type='byte' count='2' length='a.n' usage='input' init='7'/>",
    );
    let mut b = budget();
    let mut elements = vec![];
    for n in [1, 3] {
        let scalar = InputValue::scalar(
            field(&g, 0).children().next().unwrap(),
            Value::I32(n),
            &mut b,
        )
        .unwrap();
        elements.push(InputValue::structure(field(&g, 0), vec![scalar], &mut b).unwrap());
    }
    let array = InputValue::array(field(&g, 0), elements, &mut b).unwrap();
    assert_eq!(
        records(request(&g, vec![array], &mut b).expose()),
        vec![(8, 11, vec![0, 0, 0, 1, 0, 0, 0, 3]), (4, 11, vec![7; 4])]
    );
}
#[test]
fn service_defaults_use_cp37_errno_return_and_no_alignment_padding() {
    let mut b = budget();
    let xml=b"<pcml version='4.0'><program name='p' path='/QSYS.LIB/TESTLIB.LIB/PROC.SRVPGM' entrypoint='GO' returnvalue='integer'><data type='int' length='4' usage='input' passby='value' init='7'/></program></pcml>";
    let doc = Document::parse(SecretBytes::new(xml.to_vec()), &mut b).unwrap();
    let g = CompiledSchema::compile(PcmlSchema::parse(doc, &mut b).unwrap(), &mut b).unwrap();
    let r = records(request(&g, vec![], &mut b).expose());
    assert_eq!(r.len(), 8);
    assert_eq!(r[1], (3, 11, vec![0xc7, 0xd6]));
    assert_eq!(r[2], (4, 11, vec![0, 0, 0, 3]));
    assert_eq!(r[3], (4, 11, vec![0, 0, 0, 1]));
    assert_eq!(r[5], (8, 22, vec![]));
    assert_eq!(r[6], (8, 22, vec![]));
    assert_eq!(r[7], (4, 11, vec![0, 0, 0, 7]));
}
#[test]
fn vrm_excluded_integer_init_can_resolve_a_supported_siblings_dimension() {
    let g = graph(
        "<struct name='s' usage='input'><data name='n' type='int' length='4' init='2' minvrm='V7R6M0'/><data name='a' type='byte' length='n' init='7'/></struct>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![(2, 11, vec![7, 7])]
    );
}
#[test]
fn integer_payloads_are_not_narrowed_to_dimension_ranges_unless_referenced() {
    let g = graph(
        "<data type='int' length='8' usage='input' init='-7'/><data type='int' length='8' precision='64' usage='input' init='18446744073709551615'/>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![
            (8, 11, vec![255, 255, 255, 255, 255, 255, 255, 249]),
            (8, 11, vec![255; 8])
        ]
    );
}
#[test]
fn offset_only_reference_is_deferred_instead_of_becoming_an_input_dimension() {
    let g = graph(
        "<data name='n' type='int' length='8' usage='input' init='-7'/><data type='byte' length='1' usage='input' init='7' offset='n'/>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![
            (8, 11, vec![255, 255, 255, 255, 255, 255, 255, 249]),
            (1, 11, vec![7])
        ]
    );
}
#[test]
fn unreferenced_signed_and_unsigned_64bit_payloads_are_not_dimension_values() {
    let g = graph(
        "<data type='int' length='8' usage='input' init='-7'/><data type='int' length='8' precision='64' usage='input' init='18446744073709551615'/>",
    );
    assert_eq!(
        records(request(&g, vec![], &mut budget()).expose()),
        vec![
            (8, 11, vec![255, 255, 255, 255, 255, 255, 255, 249]),
            (8, 11, vec![255; 8])
        ]
    );
}
#[test]
fn expanded_work_budget_is_cumulative_across_arguments_and_zero_byte_structs() {
    for fields in [
        "<data type='byte' length='1' count='2' usage='output'/><data type='byte' length='1' count='2' usage='output'/>",
        "<data name='zero' type='int' length='4' usage='input' init='0'/><struct name='outer' count='4' usage='input'><struct name='inner' count='4'><data type='byte' length='1' count='zero'/></struct></struct>",
    ] {
        let g = graph(fields);
        let _ = request(&g, vec![], &mut budget());
        let cap = if fields.contains("name='outer'") {
            8
        } else {
            3
        };
        let mut bounded = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::ArrayElements, cap)
                .unwrap(),
        );
        let input = InputValues::new(g.programs().next().unwrap(), vec![], &mut bounded).unwrap();
        assert!(
            pcml::prepare(
                g.programs().next().unwrap(),
                input,
                caps(),
                MessageOption::All,
                &mut bounded
            )
            .is_err()
        );
    }
}
#[test]
fn repeated_borrowed_initializer_scans_have_an_independent_cumulative_byte_budget() {
    let text = format!("{}1", "0".repeat(63));
    let g = graph(&format!(
        "<data type='int' length='4' usage='input' init='{text}'/>"
    ));
    let codec = pcml::ScalarCodec::new(field(&g, 0), 4, 37).unwrap();
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::PcmlInitBytes, 128)
            .unwrap(),
    );
    assert!(InputValue::from_init(&codec, &mut b).unwrap().is_some());
    assert!(InputValue::from_init(&codec, &mut b).unwrap().is_some());
    assert_eq!(
        InputValue::from_init(&codec, &mut b).unwrap_err().kind(),
        ts5250_hostserver::program::error::ErrorKind::Limit
    );
    let array = graph(&format!(
        "<data type='int' length='4' count='8' usage='input' init='{text}'/>"
    ));
    let _ = request(&array, vec![], &mut budget());
    let mut bounded = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::PcmlInitBytes, 128)
            .unwrap(),
    );
    let inputs = InputValues::new(array.programs().next().unwrap(), vec![], &mut bounded).unwrap();
    assert_eq!(
        pcml::prepare(
            array.programs().next().unwrap(),
            inputs,
            caps(),
            MessageOption::All,
            &mut bounded
        )
        .unwrap_err()
        .kind(),
        ts5250_hostserver::program::error::ErrorKind::Limit
    );
}
#[test]
fn a_fresh_operation_budget_readmits_input_storage_admitted_by_another_budget() {
    for kind in [0, 1, 2] {
        let declaration = match kind {
            0 => "<data type='byte' length='1' usage='input'/>",
            1 => "<data type='char' length='1' usage='input'/>",
            _ => "<data type='packed' length='1' usage='input'/>",
        };
        for spare in [false, true] {
            let g = graph(declaration);
            let mut construction = budget();
            let value = match kind {
                0 => {
                    let mut v = Vec::with_capacity(if spare { 4096 } else { 1 });
                    v.push(7);
                    Value::Raw(SecretBytes::new(v))
                }
                1 => {
                    let mut v = String::with_capacity(if spare { 4096 } else { 1 });
                    v.push('A');
                    Value::text(v)
                }
                _ => {
                    let mut v = Vec::with_capacity(if spare { 4096 } else { 1 });
                    v.push(7);
                    Value::Decimal(
                        ts5250_hostserver::program::values::Decimal::new(false, v, 0).unwrap(),
                    )
                }
            };
            let scalar = InputValue::scalar(field(&g, 0), value, &mut construction).unwrap();
            let input = InputValues::new(
                g.programs().next().unwrap(),
                vec![scalar],
                &mut construction,
            )
            .unwrap();
            let mut operation = Budget::new(
                ProgramLimits::default()
                    .with_limit(Resource::TotalBytes, 1023)
                    .unwrap(),
            );
            let result = pcml::prepare(
                g.programs().next().unwrap(),
                input,
                caps(),
                MessageOption::All,
                &mut operation,
            );
            if spare {
                assert_eq!(
                    result.unwrap_err().kind(),
                    ts5250_hostserver::program::error::ErrorKind::Limit
                );
            } else {
                assert!(result.is_ok());
            }
        }
    }
}
