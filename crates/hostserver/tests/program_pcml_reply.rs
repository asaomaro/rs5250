use ts5250_hostserver::{
    program::{
        HostCapabilities,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        pcml::{self, CompiledNode, CompiledSchema, InputValues, PcmlReplyPlan, PcmlSchema},
        values::Value,
        wire::{self, MessageOption},
        xml::Document,
    },
    secret::SecretBytes,
};
/// Synthetic schema only; no vendor XML, host reply, Java or external runtime is used.
fn graph(body: &str) -> CompiledSchema {
    let mut b = budget();
    let doc = Document::parse(SecretBytes::new(body.as_bytes().to_vec()), &mut b).unwrap();
    let parsed = PcmlSchema::parse(doc, &mut b).unwrap();
    CompiledSchema::compile(parsed, &mut b).unwrap()
}
/// Build a single ordinary output program with caller-controlled synthetic children.
fn program(children: &str) -> CompiledSchema {
    graph(&format!(
        "<pcml version='4.0'><program name='P'>{children}</program></pcml>"
    ))
}
/// Keep test owners bounded with explicit default policy.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Use non-secret synthetic fixed host metadata.
fn caps() -> HostCapabilities {
    HostCapabilities {
        version: 0x00070500,
        data_stream_level: 11,
        job_ccsid: 37,
    }
}
/// Borrow one direct schema identity without returning a copied name.
fn node<'s>(g: &'s CompiledSchema, name: &str) -> CompiledNode<'s> {
    g.programs()
        .next()
        .unwrap()
        .node()
        .children()
        .find(|n| n.source().expose_name() == Some(name))
        .expect("synthetic node")
}
/// Obtain only a normal request's real output mapping; request generation is not the reply layout oracle.
fn plan(g: &CompiledSchema) -> PcmlReplyPlan<'_> {
    let mut b = budget();
    let values = InputValues::new(g.programs().next().unwrap(), vec![], &mut b).unwrap();
    pcml::prepare(
        g.programs().next().unwrap(),
        values,
        caps(),
        MessageOption::All,
        &mut b,
    )
    .unwrap()
    .into_parts()
    .0
}
/// Independently spell a program terminal envelope, fixed correlation seven and LL/CP records.
fn terminal(id: u16, rc: u16, records: &[Vec<u8>]) -> SecretBytes {
    let mut bytes = vec![0u8; 24];
    bytes[6..8].copy_from_slice(&0xe008u16.to_be_bytes());
    bytes[12..16].copy_from_slice(&7u32.to_be_bytes());
    bytes[16..18].copy_from_slice(&4u16.to_be_bytes());
    bytes[18..20].copy_from_slice(&id.to_be_bytes());
    bytes[20..22].copy_from_slice(&rc.to_be_bytes());
    bytes[22..24].copy_from_slice(&(records.len() as u16).to_be_bytes());
    for record in records {
        bytes.extend_from_slice(record);
    }
    let len = bytes.len() as u32;
    bytes[..4].copy_from_slice(&len.to_be_bytes());
    SecretBytes::new(bytes)
}
/// Numeric record layout is independent of the native request emitter and PCML decoder.
fn record(declared: u32, usage: u16, body: &[u8]) -> Vec<u8> {
    let mut r = Vec::new();
    r.extend_from_slice(&((12 + body.len()) as u32).to_be_bytes());
    r.extend_from_slice(&0x1103u16.to_be_bytes());
    r.extend_from_slice(&declared.to_be_bytes());
    r.extend_from_slice(&usage.to_be_bytes());
    r.extend_from_slice(body);
    r
}
/// Decode raw under the same cumulative test budget before moving the owner into typed interpretation.
fn reply<'s>(plan: PcmlReplyPlan<'s>, records: &[Vec<u8>], b: &mut Budget) -> pcml::PcmlReply<'s> {
    let raw = wire::decode_call(
        terminal(0x8003, 0, records),
        7,
        plan.program_reply_plan(),
        b,
    )
    .unwrap();
    plan.decode(raw, b)
}

#[test]
fn late_scalar_failure_keeps_raw_and_publishes_no_partial_tree() {
    let g = program(
        "<data name='A' type='byte' length='2' usage='output'/><data name='B' type='char' length='1' ccsid='1208' usage='output'/>",
    );
    let result = reply(
        plan(&g),
        &[record(2, 12, &[1, 2]), record(1, 12, &[255])],
        &mut budget(),
    );
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::InvalidText
    );
    assert_eq!(result.reply().output_count(), 2);
    assert!(result.reply().output(0).unwrap().expose_body() == [1, 2]);
    let (raw, values) = result.into_parts();
    assert!(values.is_err());
    assert_eq!(raw.reply().return_code(), 0);
}

#[test]
fn obsolete_parseorder_attempts_are_validated_instead_of_hiding_an_invalid_first_value() {
    let g = graph(
        "<pcml version='4.0'><program name='P' parseorder='A N A'><data name='A' type='char' length='N' outputsize='2' ccsid='1208' usage='output'/><data name='N' type='int' length='4' usage='inputoutput' init='2'/></program></pcml>",
    );
    let result = reply(
        plan(&g),
        &[record(2, 12, &[65, 255]), record(4, 12, &[0, 0, 0, 1])],
        &mut budget(),
    );
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::InvalidText
    );
    assert_eq!(result.reply().output_count(), 2);
}

#[test]
fn logical_zero_suffix_and_existing_rle_prefix_are_interpreted_without_truncating_raw_tail() {
    let g = program("<data name='A' type='byte' length='4' usage='output'/>");
    let result = reply(plan(&g), &[record(4, 12, &[1, 2])], &mut budget());
    let values = result.value_result().unwrap().unwrap();
    assert!(
        matches!(values.get(&node(&g,"A"),&[]).unwrap().unwrap().value(),Some(Value::Raw(bytes)) if bytes.expose()==[1,2,0,0])
    );
    assert!(result.reply().output(0).unwrap().expose_body() == [1, 2]);
    let g = program("<data name='A' type='byte' length='2' usage='output'/>");
    let result = reply(plan(&g), &[record(0, 22, &[27, 7, 8, 0, 2])], &mut budget());
    let values = result.value_result().unwrap().unwrap();
    assert!(
        matches!(values.get(&node(&g,"A"),&[]).unwrap().unwrap().value(),Some(Value::Raw(bytes)) if bytes.expose()==[7,8])
    );
    assert_eq!(result.reply().output(0).unwrap().actual_len(), Some(4));
    assert_eq!(result.reply().output(0).unwrap().requested_capacity(), 2);
    assert!(result.reply().output(0).unwrap().expose_body() == [27, 7, 8, 0, 2]);
}

#[test]
fn host_refusal_and_service_api_refusal_do_not_invent_pcml_values_or_a_business_result() {
    let g = program("<data type='byte' length='1' usage='output'/>");
    let p = plan(&g);
    let mut b = budget();
    let raw = wire::decode_call(
        terminal(0x9003, 1024, &[]),
        7,
        p.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let result = p.decode(raw, &mut b);
    assert!(result.value_result().unwrap().is_none());
    assert_eq!(result.reply().return_code(), 1024);
    let g = graph(
        "<pcml version='4.0'><program name='S' path='/QSYS.LIB/S.SRVPGM' entrypoint='proc' returnvalue='integer'><data type='byte' length='1' usage='output'/></program></pcml>",
    );
    let records = [
        record(8, 12, &[0, 0, 0, 0, 0, 0, 0, 8]),
        record(1, 12, &[1]),
        record(1, 12, &[7]),
    ];
    let result = reply(plan(&g), &records, &mut budget());
    assert!(result.value_result().unwrap().is_none());
    let api = result
        .service_reply()
        .unwrap()
        .value_result()
        .unwrap()
        .unwrap();
    assert_eq!(api.api_bytes_available(), 8);
    assert!(api.returned().is_none());
    assert_eq!(result.reply().output_count(), 3);
}

#[test]
fn wrong_family_wrong_mapping_and_unknown_usage_remain_raw_typed_rejections() {
    let g = program("<data name='A' type='byte' length='1' usage='output'/>");
    let p = plan(&g);
    let mut b = budget();
    let command =
        wire::prepare_command("X".to_owned(), caps(), MessageOption::All, &mut b).unwrap();
    let raw = wire::decode_call(terminal(0x8002, 0, &[]), 7, command.reply_plan(), &mut b).unwrap();
    let result = p.decode(raw, &mut b);
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::UnexpectedReply
    );
    assert_eq!(result.reply().header().request_id(), 0x8002);
    let other = program("<data name='A' type='byte' length='2' usage='output'/>");
    let p = plan(&g);
    let other_plan = plan(&other);
    let mut b = budget();
    let raw = wire::decode_call(
        terminal(0x8003, 0, &[record(2, 12, &[1, 2])]),
        7,
        other_plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let result = p.decode(raw, &mut b);
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::InvalidRecord
    );
    let result = reply(plan(&g), &[record(1, 999, &[7])], &mut budget());
    assert_eq!(
        result.value_result().unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    assert!(result.reply().output(0).unwrap().expose_body() == [7]);
}

#[test]
fn subset_absence_affinity_and_secret_formatting_are_explicit() {
    let g = graph(
        "<pcml version='4.0'><program name='P' parseorder='CANARY'><data name='CANARY' type='byte' length='6' usage='output'/><data name='OMITTED' type='byte' length='1' usage='output'/></program></pcml>",
    );
    let result = reply(
        plan(&g),
        &[record(6, 12, b"secret"), record(1, 12, &[9])],
        &mut budget(),
    );
    let values = result.value_result().unwrap().unwrap();
    assert_eq!(values.roots().count(), 1);
    assert!(values.get(&node(&g, "OMITTED"), &[]).unwrap().is_none());
    let n = values.get(&node(&g, "CANARY"), &[]).unwrap().unwrap();
    assert!(matches!(n.value(),Some(Value::Raw(bytes)) if bytes.expose()==b"secret"));
    assert!(n.indices().is_empty());
    assert_eq!(
        n.parent().unwrap().source().index(),
        values.program().node().index()
    );
    let other = program("<data name='CANARY' type='byte' length='6' usage='output'/>");
    assert!(values.get(&node(&other, "CANARY"), &[]).is_err());
    let children = n.children();
    let formatted =
        format!("{result:?} {result} {values:?} {values} {n:?} {n} {children:?} {children}");
    assert!(!formatted.contains("CANARY"));
    assert!(!formatted.contains("secret"));
}

#[test]
fn typed_metadata_and_work_limits_preserve_raw_owner_after_failure() {
    let g = program("<data name='A' type='byte' length='2' usage='output'/>");
    // Fresh typed budgets isolate new allocations/work; they do not account for the already owned raw reply.
    for resource in [
        Resource::TotalBytes,
        Resource::ArrayElements,
        Resource::XmlDepth,
    ] {
        let p = plan(&g);
        let mut raw_budget = budget();
        let raw = wire::decode_call(
            terminal(0x8003, 0, &[record(2, 12, &[1, 2])]),
            7,
            p.program_reply_plan(),
            &mut raw_budget,
        )
        .unwrap();
        let mut typed = Budget::new(ProgramLimits::default().with_limit(resource, 0).unwrap());
        let result = p.decode(raw, &mut typed);
        assert_eq!(result.value_result().unwrap_err().kind(), ErrorKind::Limit);
        assert!(result.reply().output(0).unwrap().expose_body() == [1, 2]);
    }
}
