use ts5250_hostserver::{
    program::{
        error::{ErrorKind, ProgramError},
        limits::{Budget, ProgramLimits, Resource},
        pcml::{
            Binding, CompiledSchema, Dependency, DimensionKind, OriginBinding, PcmlSchema,
            TargetKind, TargetLibrary, Usage, Vrm,
        },
        xml::Document,
    },
    secret::SecretBytes,
};
/// Synthetic native documents only; no vendor XML, host responses or runtime source dependency.
fn compile(xml: &str) -> Result<CompiledSchema, ProgramError> {
    let mut budget = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(xml.as_bytes().to_vec()), &mut budget)?;
    let schema = PcmlSchema::parse(doc, &mut budget)?;
    CompiledSchema::compile(schema, &mut budget)
}
/// Wrap a minimal declared program with explicit native input usage, not a guessed document default.
fn program(children: &str) -> String {
    format!(
        "<pcml version='4.0'><program name='p' path='/QSYS.LIB/TESTLIB.LIB/P.PGM'>{children}</program></pcml>"
    )
}
/// Find a direct synthetic child by explicit name; this helper never invents a public lookup API.
fn child<'a>(
    node: &ts5250_hostserver::program::pcml::CompiledNode<'a>,
    name: &str,
) -> ts5250_hostserver::program::pcml::CompiledNode<'a> {
    node.children()
        .find(|n| n.source().expose_name() == Some(name))
        .expect("synthetic child")
}
/// Reject safely without diagnostic formatting of the synthetic XML or identifiers.
fn rejects(xml: &str, kind: ErrorKind) {
    match compile(xml) {
        Ok(_) => panic!("unexpected compile success"),
        Err(e) => assert_eq!(e.kind(), kind),
    }
}

#[test]
fn repeated_templates_bind_children_to_distinct_instances_without_inheriting_definition_headers() {
    let xml = "<pcml version='4.0'><struct name='S' usage='output' count='3'><data name='n' type='int' length='4'/><data name='v' type='char' length='n'/></struct><program name='p'><data name='a' type='struct' struct='S'/><data name='b' type='struct' struct='S' usage='input'/></program></pcml>";
    let graph = compile(xml).unwrap();
    let p = graph.programs().next().unwrap();
    let a = child(&p.node(), "a");
    let b = child(&p.node(), "b");
    let an = child(&a, "n");
    let av = child(&a, "v");
    let bn = child(&b, "n");
    let bv = child(&b, "v");
    assert_eq!(an.source_index(), bn.source_index());
    assert_ne!(an.index(), bn.index());
    assert_eq!(
        av.dimension(DimensionKind::Length),
        Some(Binding::Node(an.index()))
    );
    assert_eq!(
        bv.dimension(DimensionKind::Length),
        Some(Binding::Node(bn.index()))
    );
    assert_eq!(an.effective_usage(), None);
    assert_eq!(bn.effective_usage(), Some(Usage::Input));
    assert_eq!(a.dimension(DimensionKind::Count), None);
    assert_eq!(a.array_dimensions().count(), 0);
    let s = child(&graph.node(0).unwrap(), "S");
    assert_eq!(s.dimension(DimensionKind::Count), Some(Binding::Literal(3)));
    assert_eq!(child(&s, "n").effective_usage(), Some(Usage::Output));
    assert!(
        a.dependencies()
            .iter()
            .any(|e| matches!(e, Dependency::StructDefinition { .. }))
    );
}

#[test]
fn exact_struct_names_relative_scopes_global_fallback_and_ancestor_origins_are_separate() {
    let xml = "<pcml version='4.0'><program name='p'><struct name='Local' usage='input'><data name='n' type='int' length='2'/><struct name='inner'><data name='v' type='char' length='n' offsetfrom='p.Local'/></struct></struct></program></pcml>";
    let graph = compile(xml).unwrap();
    let p = graph.programs().next().unwrap();
    let local = child(&p.node(), "Local");
    let n = child(&local, "n");
    let inner = child(&local, "inner");
    let v = child(&inner, "v");
    assert_eq!(
        v.dimension(DimensionKind::Length),
        Some(Binding::Node(n.index()))
    );
    assert_eq!(
        v.offset_from(),
        Some(OriginBinding::Ancestor(local.index()))
    );
    // The alias's explicit absolute origin still refers to the original node, which is not its ancestor.
    // Reject that case separately; a template without an origin is valid and has local bindings.
    let with_alias = xml.replace(
        "</program>",
        "<data name='alias' type='struct' struct='p.Local'/></program>",
    );
    rejects(&with_alias, ErrorKind::InvalidPcml);
    let relative_only = with_alias.replace(" offsetfrom='p.Local'", "");
    assert!(compile(&relative_only).is_ok());
    let wrong = relative_only.replace("struct='p.Local'", "struct='Local'");
    rejects(&wrong, ErrorKind::InvalidPcml);
    let wrong_origin = program(
        "<struct name='s'><data name='a' type='char' length='1' offsetfrom='p.other'/></struct><struct name='other'><data type='byte' length='1'/></struct>",
    );
    rejects(&wrong_origin, ErrorKind::InvalidPcml);
}

#[test]
fn anonymous_scopes_keep_numeric_identity_but_do_not_register_synthetic_qualified_names() {
    let xml = "<pcml version='4.0'><struct name='S'><data name='n' type='int' length='4'/></struct><program name='p'><data type='struct' struct='S'/><data name='' type='struct' struct='S'/><data name='global' type='byte' count='S.n' length='1'/></program></pcml>";
    let graph = compile(xml).unwrap();
    let p = graph.programs().next().unwrap();
    let mut children = p.node().children();
    let a = children.next().unwrap();
    let b = children.next().unwrap();
    assert_ne!(a.index(), b.index());
    assert_ne!(child(&a, "n").index(), child(&b, "n").index());
    // A reference inside an anonymous scope searches the literal token globally.
    let xml = "<pcml version='4.0'><struct name='global'><data name='n' type='int' length='4'/></struct><program name='p'><struct name=''><data type='char' length='global.n'/></struct></program></pcml>";
    assert!(compile(xml).is_ok());
}

#[test]
fn duplicate_qualified_names_struct_cycles_and_integer_dependency_cycles_are_rejected() {
    for xml in [
        program("<data name='a' type='char' length='1'/><data name='a' type='byte' length='1'/>"),
        "<pcml version='4.0'><struct name='S'><data type='struct' struct='S'/></struct><program name='p'/></pcml>".to_owned(),
        "<pcml version='4.0'><struct name='S'><data type='struct' struct='T'/></struct><struct name='T'><data type='struct' struct='S'/></struct><program name='p'/></pcml>".to_owned(),
        program("<data name='a' type='int' length='4' count='b'/><data name='b' type='int' length='4' count='a'/>"),
        program("<data name='a' type='int' length='4' outputsize='a'/>"),
    ]{rejects(&xml,ErrorKind::InvalidPcml);}
    let graph=compile(&program("<data name='a' type='int' length='4'/><data name='b' type='int' length='4' count='a'/><data name='c' type='char' length='b'/>" )).unwrap();
    let p = graph.programs().next().unwrap();
    let a = child(&p.node(), "a").index();
    let b = child(&p.node(), "b").index();
    let c = child(&p.node(), "c").index();
    let order = graph.dependency_order();
    let at = |i| order.iter().position(|n| *n == i).unwrap();
    assert!(at(a) < at(b) && at(b) < at(c));
}

#[test]
fn array_context_dependencies_reject_counts_that_need_their_own_descendant_indices() {
    for xml in [
        program("<struct name='s' count='s.n'><data name='n' type='int' length='4'/></struct>"),
        program(
            "<struct name='s' count='s.inner.n'><struct name='inner'><data name='n' type='int' length='4'/></struct></struct>",
        ),
    ] {
        rejects(&xml, ErrorKind::InvalidPcml);
    }
    let graph=compile(&program("<data name='n' type='int' length='4'/><struct name='s' count='n'><data name='v' type='byte' length='1'/></struct>" )).unwrap();
    let p = graph.programs().next().unwrap();
    let n = child(&p.node(), "n");
    let array = child(&p.node(), "s");
    let value = child(&array, "v");
    assert!(value.dependencies().contains(&Dependency::ArrayContext {
        ancestor: array.index()
    }));
    let at = |i| {
        graph
            .dependency_order()
            .iter()
            .position(|n| *n == i)
            .unwrap()
    };
    assert!(at(n.index()) < at(array.index()) && at(array.index()) < at(value.index()));
}

#[test]
fn references_preserve_array_prefix_roles_without_flattening_or_choosing_zero_indices() {
    let graph=compile(&program("<struct name='a' count='2' usage='input'><data name='n' type='int' length='4'/></struct><struct name='b' count='3' usage='output'><data name='v' type='char' length='a.n'/></struct><struct name='zero' count='0'><data name='z' type='int' length='4'/></struct><data name='count' type='int' length='4'/><struct name='dynamic' count='count'><data name='x' type='byte' length='1'/></struct>" )).unwrap();
    let p = graph.programs().next().unwrap();
    let a = child(&p.node(), "a");
    let b = child(&p.node(), "b");
    let n = child(&a, "n");
    let v = child(&b, "v");
    assert_eq!(
        v.dimension(DimensionKind::Length),
        Some(Binding::Node(n.index()))
    );
    assert_eq!(
        n.array_dimensions().map(|n| n.index()).collect::<Vec<_>>(),
        vec![a.index()]
    );
    assert_eq!(
        v.array_dimensions().map(|n| n.index()).collect::<Vec<_>>(),
        vec![b.index()]
    );
    assert_eq!(
        child(&child(&p.node(), "zero"), "z")
            .array_dimensions()
            .count(),
        0
    );
    assert_eq!(
        child(&child(&p.node(), "dynamic"), "x")
            .array_dimensions()
            .count(),
        1
    );
    rejects(
        &program(
            "<data name='a' type='char' length='2'/><data name='b' type='byte' count='a' length='1'/>",
        ),
        ErrorKind::InvalidPcml,
    );
}

#[test]
fn parseorder_preserves_subsets_repeats_blank_and_direct_child_constraints() {
    let base = "<pcml version='4.0'><program name='p' parseorder='b a a'><data name='a' type='char' length='1'/><data name='b' type='byte' length='1'/></program></pcml>";
    let graph = compile(base).unwrap();
    let p = graph.programs().next().unwrap();
    let a = child(&p.node(), "a").index();
    let b = child(&p.node(), "b").index();
    assert_eq!(
        p.parse_order().map(|n| n.index()).collect::<Vec<_>>(),
        vec![b, a, a]
    );
    for (value, expected) in [("a", vec![a]), ("", vec![a, b]), ("   ", vec![])] {
        let xml = base.replace("b a a", value);
        let g = compile(&xml).unwrap();
        assert_eq!(
            g.programs()
                .next()
                .unwrap()
                .parse_order()
                .map(|n| n.index())
                .collect::<Vec<_>>(),
            expected
        );
    }
    rejects(&base.replace("b a a", "missing"), ErrorKind::InvalidPcml);
    rejects(
        "<pcml version='4.0'><program name='p' parseorder='s.v'><struct name='s'><data name='v' type='char' length='1'/></struct></program></pcml>",
        ErrorKind::InvalidPcml,
    );
}

#[test]
fn vrm_uses_bmp_numeric_tokens_and_retains_inclusive_empty_ancestor_intersections() {
    let graph=compile(&program("<struct name='s' minvrm='V+7R05M0' maxvrm='V7R5M9'><data name='a' type='char' length='１' minvrm='V7R4M1'/><data name='empty' type='byte' length='١' minvrm='V8R0M0'/></struct>" )).unwrap();
    let p = graph.programs().next().unwrap();
    let s = child(&p.node(), "s");
    let a = child(&s, "a");
    let empty = child(&s, "empty");
    assert_eq!(
        a.dimension(DimensionKind::Length),
        Some(Binding::Literal(1))
    );
    let v = Vrm {
        version: 7,
        release: 5,
        modification: 0,
    };
    assert!(a.vrm_range().contains(v));
    assert!(!empty.vrm_range().contains(v));
    assert!(!empty.vrm_range().contains(Vrm {
        version: 8,
        release: 0,
        modification: 0
    }));
    assert!(s.vrm_range().contains(Vrm {
        version: 7,
        release: 5,
        modification: 9
    }));
    assert!(!s.vrm_range().contains(Vrm {
        version: 7,
        release: 5,
        modification: 10
    }));
    for vrm in [
        "v7r5m0",
        "V0R0M0",
        "V256R0M0",
        "V7R-1M0",
        "V7R0M0junk",
        "V𝟟R0M0",
    ] {
        rejects(
            &program(&format!("<data type='char' length='1' minvrm='{vrm}'/>")),
            ErrorKind::InvalidPcml,
        );
    }
    assert!(
        compile(&program(
            "<data type='char' length='1' minvrm='' maxvrm=''/>"
        ))
        .is_ok()
    );
}

#[test]
fn targets_canonicalize_pcml_paths_only_and_service_limits_precede_vrm_filtering() {
    for (path, kind, library, lib) in [
        (
            "/QSYS.LIB/a.PGM",
            TargetKind::Program,
            TargetLibrary::Literal,
            Some("QSYS"),
        ),
        (
            "/QSYS.LIB/testlib.LIB/a.PGM",
            TargetKind::Program,
            TargetLibrary::Literal,
            Some("TESTLIB"),
        ),
        (
            "/QSYS.LIB/%LIBL%.LIB/a.PGM",
            TargetKind::Program,
            TargetLibrary::LibraryList,
            None,
        ),
        (
            "/QSYS.LIB/%CURLIB%.LIB/a.PGM",
            TargetKind::Program,
            TargetLibrary::Current,
            None,
        ),
    ] {
        let xml = format!("<pcml version='4.0'><program name='lowerSymbol' path='{path}'/></pcml>");
        let g = compile(&xml).unwrap();
        let p = g.programs().next().unwrap();
        let t = p.target();
        assert_eq!(t.kind(), kind);
        assert_eq!(t.library(), library);
        assert!(t.expose_name() == "A");
        assert!(t.expose_library() == lib);
    }
    let g = compile("<pcml version='4.0'><program name='lower'/></pcml>").unwrap();
    assert!(g.programs().next().unwrap().target().expose_name() == "LOWER");
    let g=compile("<pcml version='4.0'><program name='s' path='/QSYS.LIB/TESTLIB.LIB/S.SRVPGM' entrypoint='proc' returnvalue='integer' epccsid='1208'/></pcml>").unwrap();
    let p = g.programs().next().unwrap();
    assert_eq!(p.target().kind(), TargetKind::ServiceProgram);
    assert!(p.target().expose_entrypoint() == Some("proc"));
    assert_eq!(p.target().epccsid(), 1208);
    for attrs in [
        "path=''",
        "path='/QSYS.LIB/QSYS.LIB/A.PGM'",
        "path='/OTHER/A.PGM'",
        "path='/QSYS.LIB/A.FILE'",
        "path='/IASP/QSYS.LIB/A.PGM'",
        "path='/QSYS.LIB/%UNKNOWN%.LIB/A.PGM'",
    ] {
        assert!(
            compile(&format!(
                "<pcml version='4.0'><program name='p' {attrs}/></pcml>"
            ))
            .is_err()
        );
    }
    rejects(
        "<pcml version='4.0'><program name='p' entrypoint='proc'/></pcml>",
        ErrorKind::InvalidPcml,
    );
    rejects(
        "<pcml version='4.0'><program name='p' returnvalue='void'/></pcml>",
        ErrorKind::InvalidPcml,
    );
    rejects(
        "<pcml version='4.0'><program name='s' path='/QSYS.LIB/S.SRVPGM'/></pcml>",
        ErrorKind::InvalidPcml,
    );
    let children = "<data type='byte' length='1' minvrm='V255R0M0'/>".repeat(8);
    rejects(
        &format!(
            "<pcml version='4.0'><program name='s' path='/QSYS.LIB/S.SRVPGM' entrypoint='p'>{children}</program></pcml>"
        ),
        ErrorKind::UnsupportedCapability,
    );
}

#[test]
fn scalar_width_precision_and_reference_type_rules_are_checked_without_coercion() {
    for (kind, width, precision) in [
        ("int", 2, 15),
        ("int", 2, 16),
        ("int", 4, 31),
        ("int", 4, 32),
        ("int", 8, 63),
        ("int", 8, 64),
        ("float", 4, 0),
        ("float", 8, 0),
        ("packed", 31, 31),
        ("zoned", 1, 0),
    ] {
        let precision = if kind == "float" {
            String::new()
        } else {
            format!(" precision='{precision}'")
        };
        assert!(
            compile(&program(&format!(
                "<data type='{kind}' length='{width}'{precision}/>"
            )))
            .is_ok()
        );
    }
    for data in [
        "<data type='int' length='4' precision='0'/>",
        "<data type='int' length='1'/>",
        "<data type='int' length='4' precision='16'/>",
        "<data type='float' length='2'/>",
        "<data type='float' length='4' precision='0'/>",
        "<data type='packed' length='32'/>",
        "<data type='zoned' length='2' precision='3'/>",
        "<data type='char' length='1' precision='0'/>",
        "<data type='byte' length='1' precision='1'/>",
        "<data type='char' length='1' struct='missing'/>",
        "<data type='char' length='1' ccsid='65536'/>",
        "<data type='byte' length='16773105'/>",
    ] {
        rejects(&program(data), ErrorKind::InvalidPcml);
    }
    assert!(compile(&program("<data type='int' length='4' precision=''/>")).is_ok());
    assert!(compile(&program("<data type='int' length='4' struct=''/>")).is_ok());
    rejects(
        &program("<data type='int' length='4' struct='S'/>"),
        ErrorKind::InvalidPcml,
    );
    rejects(
        &program("<data type='char' length='1' ccsid='65536'/>"),
        ErrorKind::InvalidPcml,
    );
    rejects(
        &program("<struct name='s' usage=''><data type='char' length='1'/></struct>"),
        ErrorKind::InvalidPcml,
    );
    rejects(
        &program("<data name='n' type='int' length='4'/><data type='float' length='n'/>"),
        ErrorKind::InvalidPcml,
    );
    rejects(&program("<data type='char'/>"), ErrorKind::InvalidPcml);
    rejects(&program("<data type='byte'/>"), ErrorKind::InvalidPcml);
    assert!(compile(&program("<data type='char' length=''/>")).is_ok());
    let graph=compile(&program("<data name='signed' type='int' length='2'/><data name='unsigned' type='int' length='8' precision='64'/><data name='decimal' type='packed' length='3'/>" )).unwrap();
    let p = graph.programs().next().unwrap();
    assert_eq!(child(&p.node(), "signed").effective_precision(), Some(15));
    assert_eq!(child(&p.node(), "signed").unsigned_integer(), Some(false));
    assert_eq!(child(&p.node(), "unsigned").unsigned_integer(), Some(true));
    assert_eq!(child(&p.node(), "decimal").effective_precision(), Some(0));
}

#[test]
fn compiled_identity_raw_ownership_and_all_implicit_formatting_remain_secret_safe() {
    let text = program("<data name='canaryName' type='char' length='1' init='canaryValue'/>");
    let mut budget = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut budget).unwrap();
    let pointer = doc.expose_raw().as_ptr();
    let schema = PcmlSchema::parse(doc, &mut budget).unwrap();
    let g = CompiledSchema::compile(schema, &mut budget).unwrap();
    assert_eq!(pointer, g.schema().document().expose_raw().as_ptr());
    let second = compile(&text).unwrap();
    let p = g.programs().next().unwrap();
    let q = second.programs().next().unwrap();
    assert!(p.same_program(&p));
    assert!(!p.same_program(&q));
    let node = p.node();
    let target = p.target();
    let formatted = format!("{g:?} {g} {p:?} {p} {node:?} {node} {target:?} {target}");
    for forbidden in ["TESTLIB", "canaryName", "canaryValue"] {
        assert!(!formatted.contains(forbidden));
    }
}

#[test]
fn expanded_node_depth_edge_and_cumulative_storage_caps_apply_to_compile() {
    let text = "<pcml version='4.0'><struct name='S'><data name='n' type='int' length='4'/><data name='v' type='char' length='n'/></struct><program name='p'><data name='a' type='struct' struct='S'/><data name='b' type='struct' struct='S'/></program></pcml>";
    let mut baseline = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut baseline).unwrap();
    let schema = PcmlSchema::parse(doc, &mut baseline).unwrap();
    let before = baseline.used(Resource::TotalBytes);
    let graph = CompiledSchema::compile(schema, &mut baseline).unwrap();
    let cost = baseline.used(Resource::TotalBytes) - before;
    let count = graph.node_count();
    let edges: usize = (0..count)
        .map(|i| graph.node(i).unwrap().dependencies().len())
        .sum();
    assert!(count > graph.schema().document().node_count());
    for (r, cap) in [
        (Resource::XmlNodes, count - 1),
        (Resource::XmlDepth, 3),
        (Resource::ReferenceEdges, edges - 1),
        (Resource::TotalBytes, cost - 1),
    ] {
        let mut xml_budget = Budget::new(ProgramLimits::default());
        let doc =
            Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut xml_budget).unwrap();
        let schema = PcmlSchema::parse(doc, &mut xml_budget).unwrap();
        let mut compile_budget = Budget::new(ProgramLimits::default().with_limit(r, cap).unwrap());
        assert_eq!(
            CompiledSchema::compile(schema, &mut compile_budget)
                .unwrap_err()
                .kind(),
            ErrorKind::Limit
        );
    }
    let mut xml_budget = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut xml_budget).unwrap();
    let schema = PcmlSchema::parse(doc, &mut xml_budget).unwrap();
    let mut exact = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, cost)
            .unwrap(),
    );
    assert!(CompiledSchema::compile(schema, &mut exact).is_ok());
}

#[test]
fn cloned_inline_definitions_become_visible_in_augmentation_order_with_distinct_identity() {
    let source = "<pcml version='4.0'><struct name='S'><struct name='X'><data name='n' type='int' length='4'/></struct></struct><program name='p'><data name='a' type='struct' struct='S'/><data name='b' type='struct' struct='p.a.X'/></program></pcml>";
    let graph = compile(source).unwrap();
    let p = graph.programs().next().unwrap();
    let a = child(&p.node(), "a");
    let x = child(&a, "X");
    let b = child(&p.node(), "b");
    let n = child(&b, "n");
    assert_eq!(n.source_index(), child(&x, "n").source_index());
    assert_ne!(n.index(), child(&x, "n").index());
    assert!(b.dependencies().contains(&Dependency::StructDefinition {
        source_index: x.source_index(),
        instance: x.index()
    }));
    assert_eq!(n.parent().unwrap().index(), b.index());
    let before = source.replace(
        "<data name='a' type='struct' struct='S'/><data name='b' type='struct' struct='p.a.X'/>",
        "<data name='b' type='struct' struct='p.a.X'/><data name='a' type='struct' struct='S'/>",
    );
    rejects(&before, ErrorKind::InvalidPcml);
}

#[test]
fn all_cloned_siblings_are_registered_before_visiting_either_order_and_capacity_is_precharged() {
    let mut total = 0;
    for children in [
        "<data name='Y' type='struct' struct='p.a.X'/><struct name='X'><data name='n' type='int' length='4'/></struct>",
        "<struct name='X'><data name='n' type='int' length='4'/></struct><data name='Y' type='struct' struct='p.a.X'/>",
    ] {
        let source = format!(
            "<pcml version='4.0'><program name='p'><data name='a' type='struct' struct='S'/></program><struct name='S'>{children}</struct></pcml>"
        );
        let mut budget = Budget::new(ProgramLimits::default());
        let doc =
            Document::parse(SecretBytes::new(source.as_bytes().to_vec()), &mut budget).unwrap();
        let schema = PcmlSchema::parse(doc, &mut budget).unwrap();
        let before = budget.used(Resource::TotalBytes);
        let graph = CompiledSchema::compile(schema, &mut budget).unwrap();
        let cost = budget.used(Resource::TotalBytes) - before;
        total += cost;
        let p = graph.programs().next().unwrap();
        let a = child(&p.node(), "a");
        let x = child(&a, "X");
        let y = child(&a, "Y");
        assert_eq!(child(&y, "n").source_index(), child(&x, "n").source_index());
        for (cap, ok) in [(cost, true), (cost - 1, false)] {
            let mut parse_budget = Budget::new(ProgramLimits::default());
            let doc = Document::parse(
                SecretBytes::new(source.as_bytes().to_vec()),
                &mut parse_budget,
            )
            .unwrap();
            let schema = PcmlSchema::parse(doc, &mut parse_budget).unwrap();
            let mut compile_budget = Budget::new(
                ProgramLimits::default()
                    .with_limit(Resource::TotalBytes, cap)
                    .unwrap(),
            );
            assert_eq!(
                CompiledSchema::compile(schema, &mut compile_budget).is_ok(),
                ok
            );
        }
    }
    assert!(total > 0);
}
