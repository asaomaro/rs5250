use ts5250_hostserver::{
    program::{
        HostCapabilities,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        pcml::{self, CompiledNode, CompiledSchema, InputValue, InputValues, PcmlSchema},
        values::Value,
        wire::MessageOption,
        xml::Document,
    },
    secret::SecretBytes,
};
/// Independent synthetic declarations; no host, Java, runtime or vendor document participates.
fn graph(text: &str) -> CompiledSchema {
    let mut b = budget();
    let doc = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut b).unwrap();
    let schema = PcmlSchema::parse(doc, &mut b).unwrap();
    CompiledSchema::compile(schema, &mut b).unwrap()
}
/// Compile a synthetic ordinary program around test-specific declarations.
fn program(children: &str) -> CompiledSchema {
    graph(&format!(
        "<pcml version='4.0'><program name='P'>{children}</program></pcml>"
    ))
}
/// Start one operation budget independently from the long-lived schema owner.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Use non-secret synthetic metadata with explicit source version, job CCSID and stream level.
fn caps() -> HostCapabilities {
    HostCapabilities {
        version: 0x00070500,
        data_stream_level: 11,
        job_ccsid: 37,
    }
}
/// Borrow a declared parameter by its synthetic name without logging it in diagnostics.
fn node<'a>(g: &'a CompiledSchema, name: &str) -> CompiledNode<'a> {
    g.programs()
        .next()
        .unwrap()
        .node()
        .children()
        .find(|n| n.source().expose_name() == Some(name))
        .expect("synthetic node")
}
/// Build only the synthetic caller-specified values, never implicit init/default substitutions.
fn inputs<'a>(
    g: &'a CompiledSchema,
    roots: Vec<InputValue<'a>>,
    b: &mut Budget,
) -> InputValues<'a> {
    InputValues::new(g.programs().next().unwrap(), roots, b).unwrap()
}

#[test]
fn wrong_program_affinity_and_supplied_supported_output_values_reject_before_a_frame() {
    let g = program("<data name='A' type='int' length='4' usage='input'/>");
    let other = program("<data name='A' type='int' length='4' usage='input'/>");
    let mut b = budget();
    let v = InputValue::scalar(node(&g, "A"), Value::I32(1), &mut b).unwrap();
    let values = inputs(&g, vec![v], &mut b);
    assert_eq!(
        pcml::prepare(
            other.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::InvalidValue
    );
    let g = program("<data name='O' type='int' length='4' usage='output'/>");
    let mut b = budget();
    let v = InputValue::scalar(node(&g, "O"), Value::I32(1), &mut b).unwrap();
    let values = inputs(&g, vec![v], &mut b);
    assert_eq!(
        pcml::prepare(
            g.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::InvalidValue
    );
}

#[test]
fn dynamic_shape_mismatch_missing_input_and_zero_output_capacity_are_explicit() {
    let g = program(
        "<data name='N' type='int' length='4' init='2' usage='input'/><data name='A' type='byte' length='1' count='N' usage='input' init='7'/>",
    );
    let mut b = budget();
    let one =
        InputValue::scalar(node(&g, "A"), Value::Raw(SecretBytes::new(vec![1])), &mut b).unwrap();
    let array = InputValue::array(node(&g, "A"), vec![one], &mut b).unwrap();
    let values = inputs(&g, vec![array], &mut b);
    assert!(
        pcml::prepare(
            g.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
    let g =
        program("<struct name='S' usage='input'><data name='A' type='byte' length='1'/></struct>");
    let mut b = budget();
    let values = inputs(&g, vec![], &mut b);
    assert!(
        pcml::prepare(
            g.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
    let g = program(
        "<data name='N' type='int' length='4' init='0' usage='input'/><data name='A' type='byte' length='1' count='N' usage='output'/>",
    );
    let mut b = budget();
    let values = inputs(&g, vec![], &mut b);
    assert_eq!(
        pcml::prepare(
            g.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Unsupported
    );
}

#[test]
fn ordinary_integer_payloads_keep_full_range_but_dimension_references_do_not_truncate() {
    let g = program(
        "<data name='N' type='int' length='8' usage='input'/><data name='U' type='int' length='8' precision='64' usage='input'/>",
    );
    let mut b = budget();
    let n = InputValue::scalar(node(&g, "N"), Value::I64(-9), &mut b).unwrap();
    let u = InputValue::scalar(node(&g, "U"), Value::U64(u64::MAX), &mut b).unwrap();
    let values = inputs(&g, vec![n, u], &mut b);
    let prepared = pcml::prepare(
        g.programs().next().unwrap(),
        values,
        caps(),
        MessageOption::All,
        &mut b,
    )
    .unwrap();
    assert_eq!(prepared.reply_plan().arguments().len(), 2);
    assert_eq!(prepared.reply_plan().input_integers().count(), 0);
    for value in [-1, 4294967297] {
        let g = program(
            "<data name='N' type='int' length='8' usage='input'/><data name='B' type='byte' length='N' usage='output'/>",
        );
        let mut b = budget();
        let n = InputValue::scalar(node(&g, "N"), Value::I64(value), &mut b).unwrap();
        let values = inputs(&g, vec![n], &mut b);
        assert_eq!(
            pcml::prepare(
                g.programs().next().unwrap(),
                values,
                caps(),
                MessageOption::All,
                &mut b
            )
            .unwrap_err()
            .kind(),
            ErrorKind::InvalidValue
        );
    }
}

#[test]
fn offset_only_snapshots_are_lossless_erasing_metadata_and_input_offset_is_ignored() {
    let g = program(
        "<data name='N' type='int' length='8' usage='input'/><data name='B' type='byte' length='1' usage='output' offset='N'/>",
    );
    let mut b = budget();
    let n = InputValue::scalar(node(&g, "N"), Value::I64(-9), &mut b).unwrap();
    let values = inputs(&g, vec![n], &mut b);
    let prepared = pcml::prepare(
        g.programs().next().unwrap(),
        values,
        caps(),
        MessageOption::All,
        &mut b,
    )
    .unwrap();
    let snapshot = prepared.reply_plan().input_integers().next().unwrap();
    assert_eq!(snapshot.value(), -9);
    assert!(snapshot.indices().is_empty());
    let formatted = format!("{prepared:?} {prepared} {snapshot:?} {snapshot}");
    assert!(!formatted.contains("-9"));
    let g =
        program("<data name='B' type='byte' length='1' usage='input' init='7' offset='999999'/>");
    let mut b = budget();
    let values = inputs(&g, vec![], &mut b);
    let prepared = pcml::prepare(
        g.programs().next().unwrap(),
        values,
        caps(),
        MessageOption::All,
        &mut b,
    )
    .unwrap();
    assert_eq!(prepared.reply_plan().arguments()[0].input_length(), 1);
}

#[test]
fn service_value32_requires_input_four_bytes_and_plain_program_never_ignores_passby() {
    let g = graph(
        "<pcml version='4.0'><program name='S' path='/QSYS.LIB/S.SRVPGM' entrypoint='proc' returnvalue='integer'><data name='I' type='int' length='4' init='3' usage='input' passby='value'/><data name='O' type='byte' length='2' usage='output'/></program></pcml>",
    );
    let mut b = budget();
    let values = inputs(&g, vec![], &mut b);
    let prepared = pcml::prepare(
        g.programs().next().unwrap(),
        values,
        caps(),
        MessageOption::All,
        &mut b,
    )
    .unwrap();
    assert_eq!(
        prepared.reply_plan().arguments()[0].wire_argument_index(),
        7
    );
    assert_eq!(
        prepared.reply_plan().arguments()[1].wire_argument_index(),
        8
    );
    assert_eq!(
        prepared
            .reply_plan()
            .service_reply_plan()
            .unwrap()
            .returns()
            .wire_value(),
        3
    );
    for declaration in [
        "<data type='int' length='2' init='1' usage='input' passby='value'/>",
        "<data type='int' length='4' usage='output' passby='value'/>",
    ] {
        let g = graph(&format!(
            "<pcml version='4.0'><program name='S' path='/QSYS.LIB/S.SRVPGM' entrypoint='proc'>{declaration}</program></pcml>"
        ));
        let mut b = budget();
        let values = inputs(&g, vec![], &mut b);
        assert_eq!(
            pcml::prepare(
                g.programs().next().unwrap(),
                values,
                caps(),
                MessageOption::All,
                &mut b
            )
            .unwrap_err()
            .kind(),
            ErrorKind::InvalidPassMode
        );
    }
    let g = program("<data type='int' length='4' init='1' usage='input' passby='value'/>");
    let mut b = budget();
    let values = inputs(&g, vec![], &mut b);
    assert_eq!(
        pcml::prepare(
            g.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Unsupported
    );
}

#[test]
fn raw_signed_vrm_filtering_does_not_truncate_the_host_version_tuple() {
    let g = program(
        "<data type='byte' length='1' init='7' usage='input' minvrm='V7R1M0'/><data type='byte' length='1' init='8' usage='input'/>",
    );
    let mut b = budget();
    let values = inputs(&g, vec![], &mut b);
    let prepared = pcml::prepare(
        g.programs().next().unwrap(),
        values,
        HostCapabilities {
            version: 0x80070500,
            ..caps()
        },
        MessageOption::All,
        &mut b,
    )
    .unwrap();
    assert_eq!(prepared.reply_plan().arguments().len(), 1);
    assert_eq!(prepared.reply_plan().capabilities().version, 0x80070500);
}

#[test]
fn whole_prepare_work_and_metadata_budgets_are_cumulative_and_exact() {
    let g = program(
        "<data type='byte' length='1' init='1' usage='input'/><data type='byte' length='1' init='2' usage='input'/>",
    );
    let mut baseline = budget();
    let values = inputs(&g, vec![], &mut baseline);
    pcml::prepare(
        g.programs().next().unwrap(),
        values,
        caps(),
        MessageOption::All,
        &mut baseline,
    )
    .unwrap();
    let cost = baseline.used(Resource::TotalBytes);
    for (cap, ok) in [(cost, true), (cost - 1, false)] {
        let mut b = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::TotalBytes, cap)
                .unwrap(),
        );
        let values = inputs(&g, vec![], &mut b);
        assert_eq!(
            pcml::prepare(
                g.programs().next().unwrap(),
                values,
                caps(),
                MessageOption::All,
                &mut b
            )
            .is_ok(),
            ok
        );
    }
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::ArrayElements, 5)
            .unwrap(),
    );
    let values = inputs(&g, vec![], &mut b);
    assert_eq!(
        pcml::prepare(
            g.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Limit
    );
    let g = program(
        "<struct usage='input' name='O' count='65536'><struct name='I' count='65536'><data type='byte' length='1' minvrm='V255R0M0' init='1'/></struct></struct>",
    );
    let mut b = budget();
    let values = inputs(&g, vec![], &mut b);
    assert_eq!(
        pcml::prepare(
            g.programs().next().unwrap(),
            values,
            caps(),
            MessageOption::All,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Limit
    );
}
