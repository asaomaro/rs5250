//! Independent synthetic cases for the Source facts recorded in child04 D8–D10.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
thread_local! {static ALLOCATION_WINDOW:Cell<(bool,usize)>=const{Cell::new((false,0))};}
struct ObservedAllocator;
/// Observe this thread without allocating or changing System's allocation contract.
fn allocation_seen() {
    let _ = ALLOCATION_WINDOW.try_with(|state| {
        let (active, count) = state.get();
        if active {
            state.set((true, count + 1));
        }
    });
}
// SAFETY: unchanged arguments go to System; observation uses only thread-local integers.
unsafe impl GlobalAlloc for ObservedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        allocation_seen();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        allocation_seen();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        allocation_seen();
        unsafe { System.realloc(pointer, layout, size) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: ObservedAllocator = ObservedAllocator;
use ts5250_hostserver::{
    program::{
        error::ProgramError,
        limits::{Budget, ProgramLimits},
        pcml::{
            Binding, CompiledSchema, DimensionKind, PcmlSchema, TargetKind, TargetLibrary, Usage,
            Vrm,
        },
        xml::Document,
    },
    secret::SecretBytes,
};

fn compile(xml: &str) -> Result<CompiledSchema, ProgramError> {
    let mut budget = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(xml.as_bytes().to_vec()), &mut budget)?;
    CompiledSchema::compile(PcmlSchema::parse(doc, &mut budget)?, &mut budget)
}

/// Alias headers and integer bindings belong to each expanded instance, never to a shared typedef.
#[test]
fn source_struct_children_rebind_without_copying_definition_headers() {
    let graph=compile("<pcml version='4.0'><struct name='S' usage='output' count='3' maxvrm='V7R4M0'><data name='n' type='int' length='4' init='2'/><data name='v' type='byte' length='n'/></struct><program name='p'><data name='a' type='struct' struct='S'/><data name='b' type='struct' struct='S' usage='input' count='2'/></program></pcml>").unwrap();
    let program = graph.programs().next().unwrap();
    let aliases: Vec<_> = program.node().children().collect();
    assert_eq!(aliases.len(), 2);
    assert_eq!(aliases[0].effective_usage(), None);
    assert_eq!(aliases[1].effective_usage(), Some(Usage::Input));
    assert_eq!(aliases[0].dimension(DimensionKind::Count), None);
    assert_eq!(
        aliases[1].dimension(DimensionKind::Count),
        Some(Binding::Literal(2))
    );
    for alias in &aliases {
        let fields: Vec<_> = alias.children().collect();
        assert_eq!(fields.len(), 2);
        assert_eq!(
            fields[1].dimension(DimensionKind::Length),
            Some(Binding::Node(fields[0].index()))
        );
        assert_eq!(fields[1].effective_usage(), alias.effective_usage());
        assert!(fields[1].vrm_range().contains(Vrm {
            version: 7,
            release: 5,
            modification: 0
        }));
    }
    let left = aliases[0].children().next().unwrap();
    let right = aliases[1].children().next().unwrap();
    assert_eq!(left.source_index(), right.source_index());
    assert_ne!(left.index(), right.index());
    assert_eq!(left.parent().unwrap().index(), aliases[0].index());
    assert_eq!(right.parent().unwrap().index(), aliases[1].index());
    let other = compile("<pcml version='4.0'><program name='p'/></pcml>").unwrap();
    assert!(!program.same_program(&other.programs().next().unwrap()));
}

/// Struct references use exact global names, while numeric bindings walk outward through scopes.
#[test]
fn source_struct_global_name_and_numeric_scope_have_separate_resolvers() {
    for (reference, accepted) in [("Local", false), ("p.Local", true)] {
        let xml = format!(
            "<pcml version='4.0'><program name='p'><struct name='Local' usage='input'><data type='byte' length='1'/></struct><data name='a' type='struct' struct='{reference}' usage='output'/></program></pcml>"
        );
        assert_eq!(compile(&xml).is_ok(), accepted);
    }
    let graph=compile("<pcml version='4.0'><program name='p'><data name='n' type='int' length='4' usage='input'/><struct name='s' usage='inputoutput'><data name='n' type='int' length='4'/><data name='v' type='byte' length='n'/><data name='w' type='byte' length='p.n'/></struct></program></pcml>").unwrap();
    let children: Vec<_> = graph.programs().next().unwrap().node().children().collect();
    let fields: Vec<_> = children[1].children().collect();
    assert_eq!(
        fields[1].dimension(DimensionKind::Length),
        Some(Binding::Node(fields[0].index()))
    );
    assert_eq!(
        fields[2].dimension(DimensionKind::Length),
        Some(Binding::Node(children[0].index()))
    );
}

/// Native purpose names are canonical components, without an implicit library-list search.
#[test]
fn source_qsys_targets_select_library_and_purpose_explicitly() {
    for (attribute, kind, library, literal) in [
        (
            "",
            TargetKind::Program,
            TargetLibrary::Literal,
            Some("QSYS"),
        ),
        (
            "path='/QSYS.LIB/testlib.LIB/a.PGM'",
            TargetKind::Program,
            TargetLibrary::Literal,
            Some("TESTLIB"),
        ),
        (
            "path='/QSYS.LIB/%LIBL%.LIB/a.PGM'",
            TargetKind::Program,
            TargetLibrary::LibraryList,
            None,
        ),
        (
            "path='/qsys.lib/%libl%.lib/a.pgm'",
            TargetKind::Program,
            TargetLibrary::LibraryList,
            None,
        ),
        (
            "path='/QSYS.LIB/%CURLIB%.LIB/a.SRVPGM' entrypoint='f'",
            TargetKind::ServiceProgram,
            TargetLibrary::Current,
            None,
        ),
        (
            "path='/qsys.lib/%curlib%.lib/a.srvpgm' entrypoint='f'",
            TargetKind::ServiceProgram,
            TargetLibrary::Current,
            None,
        ),
    ] {
        let graph = compile(&format!(
            "<pcml version='4.0'><program name='a' {attribute}/></pcml>"
        ))
        .unwrap();
        let program = graph.programs().next().unwrap();
        let target = program.target();
        assert_eq!(target.kind(), kind);
        assert_eq!(target.library(), library);
        assert_eq!(target.expose_library(), literal);
        assert_eq!(target.expose_name(), "A");
    }
    for attribute in [
        "path=''",
        "path='/QSYS.LIB/QSYS.LIB/a.PGM'",
        "entrypoint='f'",
        "returnvalue='integer'",
        "path='/QSYS.LIB/a.SRVPGM'",
    ] {
        assert!(
            compile(&format!(
                "<pcml version='4.0'><program name='a' {attribute}/></pcml>"
            ))
            .is_err()
        );
    }
}

/// Empty means default order, a nonempty whitespace order means no selected outputs, and repeats survive.
#[test]
fn source_parseorder_subset_repetition_and_empty_sentinel_remain_distinct() {
    for (attribute, expected) in [
        ("", vec![0, 1]),
        ("parseorder=''", vec![0, 1]),
        ("parseorder=' '", vec![]),
        ("parseorder='b a'", vec![1, 0]),
        ("parseorder='a'", vec![0]),
        ("parseorder='a a'", vec![0, 0]),
    ] {
        let graph=compile(&format!("<pcml version='4.0'><program name='p' {attribute}><data name='a' type='byte' length='1' usage='output'/><data name='b' type='byte' length='1' usage='output'/></program></pcml>")).unwrap();
        let program = graph.programs().next().unwrap();
        let declared: Vec<_> = program.node().children().map(|n| n.index()).collect();
        assert_eq!(
            program.parse_order().map(|n| n.index()).collect::<Vec<_>>(),
            expected.iter().map(|i| declared[*i]).collect::<Vec<_>>()
        );
    }
}

/// Literal zero adds no dimension; named count remains an array even when its eventual value is zero.
#[test]
fn source_literal_zero_and_reference_count_have_different_static_dimension_shapes() {
    let graph=compile("<pcml version='4.0'><program name='p'><data name='n' type='int' length='4' usage='input' init='0'/><struct name='scalar' count='0' usage='input'><data name='v' type='byte' length='1'/></struct><struct name='dynamic' count='n' usage='input'><data name='v' type='byte' length='1'/></struct></program></pcml>").unwrap();
    let children: Vec<_> = graph.programs().next().unwrap().node().children().collect();
    assert_eq!(children[1].array_dimensions().count(), 0);
    assert_eq!(
        children[1]
            .children()
            .next()
            .unwrap()
            .array_dimensions()
            .count(),
        0
    );
    assert_eq!(children[2].array_dimensions().count(), 1);
    assert_eq!(
        children[2]
            .children()
            .next()
            .unwrap()
            .array_dimensions()
            .count(),
        1
    );
    assert_eq!(
        children[2].dimension(DimensionKind::Count),
        Some(Binding::Node(children[0].index()))
    );
}

/// Inclusive ancestor intersection can be empty; it must not widen either side into a default.
#[test]
fn source_vrm_bounds_support_empty_intersection_and_bmp_numeric_components() {
    let graph=compile("<pcml version='4.0'><program name='p'><struct name='s' usage='output' minvrm='V+7R05M0'><data name='v' type='byte' length='1' maxvrm='V٧R٤M٠'/></struct><data name='w' type='byte' length='1' usage='output' minvrm='' maxvrm='V7R5M0'/></program></pcml>").unwrap();
    let children: Vec<_> = graph.programs().next().unwrap().node().children().collect();
    let parent = children[0].vrm_range();
    let child = children[0].children().next().unwrap().vrm_range();
    assert!(parent.contains(Vrm {
        version: 7,
        release: 5,
        modification: 0
    }));
    assert!(!parent.contains(Vrm {
        version: 7,
        release: 4,
        modification: 255
    }));
    for release in [4, 5, 6] {
        assert!(!child.contains(Vrm {
            version: 7,
            release,
            modification: 0
        }));
    }
    assert!(children[1].vrm_range().contains(Vrm {
        version: 7,
        release: 5,
        modification: 0
    }));
    assert!(!children[1].vrm_range().contains(Vrm {
        version: 7,
        release: 5,
        modification: 1
    }));
}

/// The PCML service limit counts declared parameters before host-version filtering.
#[test]
fn source_service_child_limit_cannot_be_bypassed_by_vrm_exclusion() {
    for (count, accepted) in [(7, true), (8, false)] {
        let fields = (0..count)
            .map(|i| {
                format!(
                    "<data name='v{i}' type='int' length='4' usage='output' minvrm='V255R0M0'/>"
                )
            })
            .collect::<String>();
        let xml = format!(
            "<pcml version='4.0'><program name='p' path='/QSYS.LIB/a.SRVPGM' entrypoint='f'>{fields}</program></pcml>"
        );
        assert_eq!(compile(&xml).is_ok(), accepted);
    }
}

/// Resolved sibling references retain their actual targets; matching array identities are not required.
#[test]
fn source_sibling_and_outer_array_references_keep_explicit_targets_and_dimensions() {
    let graph=compile("<pcml version='4.0'><program name='p'><struct name='a' count='2' usage='input'><data name='n' type='int' length='4'/></struct><struct name='b' count='3' usage='input'><data name='v' type='byte' length='a.n'/></struct></program></pcml>").unwrap();
    let children: Vec<_> = graph.programs().next().unwrap().node().children().collect();
    let n = children[0].children().next().unwrap();
    let v = children[1].children().next().unwrap();
    assert_eq!(
        v.dimension(DimensionKind::Length),
        Some(Binding::Node(n.index()))
    );
    assert_eq!(
        n.array_dimensions().map(|a| a.index()).collect::<Vec<_>>(),
        vec![children[0].index()]
    );
    assert_eq!(
        v.array_dimensions().map(|a| a.index()).collect::<Vec<_>>(),
        vec![children[1].index()]
    );
}

/// Augmentation registers cloned inline structs in traversal order; it does not search future clones.
#[test]
fn source_expanded_inline_struct_names_become_available_after_their_alias_expansion() {
    let definition = "<struct name='S'><struct name='X'><data name='n' type='int' length='4'/></struct></struct>";
    let a = "<data name='a' type='struct' struct='S' usage='input'/>";
    let b = "<data name='b' type='struct' struct='p.a.X' usage='output'/>";
    let graph = compile(&format!(
        "<pcml version='4.0'>{definition}<program name='p'>{a}{b}</program></pcml>"
    ))
    .unwrap();
    let children: Vec<_> = graph.programs().next().unwrap().node().children().collect();
    assert_eq!(children.len(), 2);
    assert_eq!(
        children[1].children().next().unwrap().source().data_type(),
        Some(ts5250_hostserver::program::pcml::DataType::Int)
    );
    assert_eq!(
        children[1].children().next().unwrap().effective_usage(),
        Some(Usage::Output)
    );
    assert!(
        compile(&format!(
            "<pcml version='4.0'>{definition}<program name='p'>{b}{a}</program></pcml>"
        ))
        .is_err()
    );
    let x = "<struct name='X'><data name='n' type='int' length='4'/></struct>";
    let y = "<data name='Y' type='struct' struct='p.a.X'/>";
    for fields in [format!("{y}{x}"), format!("{x}{y}")] {
        let graph=compile(&format!("<pcml version='4.0'><program name='p'>{a}</program><struct name='S'>{fields}</struct></pcml>")).unwrap();
        let alias = graph
            .programs()
            .next()
            .unwrap()
            .node()
            .children()
            .next()
            .unwrap();
        let y = alias
            .children()
            .find(|n| n.source().expose_name() == Some("Y"))
            .unwrap();
        assert_eq!(
            y.children().next().unwrap().source().data_type(),
            Some(ts5250_hostserver::program::pcml::DataType::Int)
        );
    }
}

/// An element cannot supply the count required to establish its own array position.
#[test]
fn implicit_array_context_dependencies_cannot_hide_a_count_cycle() {
    for body in [
        "<struct name='s' count='s.n' usage='input'><data name='n' type='int' length='4'/></struct>",
        "<struct name='s' count='s.inner.n' usage='input'><struct name='inner'><data name='n' type='int' length='4'/></struct></struct>",
    ] {
        assert!(
            compile(&format!(
                "<pcml version='4.0'><program name='p'>{body}</program></pcml>"
            ))
            .is_err()
        );
    }
    let graph=compile("<pcml version='4.0'><program name='p'><data name='n' type='int' length='4' usage='input'/><struct name='s' count='n' usage='input'><data name='v' type='int' length='4'/></struct></program></pcml>").unwrap();
    let children: Vec<_> = graph.programs().next().unwrap().node().children().collect();
    let value = children[1].children().next().unwrap();
    let order = graph.dependency_order();
    let at = |i| order.iter().position(|n| *n == i).unwrap();
    assert!(at(children[0].index()) < at(children[1].index()));
    assert!(at(children[1].index()) < at(value.index()));
}

/// A depleted budget rejects before even the first temporary graph or registry allocation.
#[test]
fn compile_metadata_admission_precedes_the_first_allocator_call() {
    use ts5250_hostserver::program::{error::ErrorKind, limits::Resource};
    for cap in [0, 257] {
        let xml = "<pcml version='4.0'><program name='p'><data type='int' length='4' usage='input'/></program></pcml>";
        let mut parse_budget = Budget::new(ProgramLimits::default());
        let doc =
            Document::parse(SecretBytes::new(xml.as_bytes().to_vec()), &mut parse_budget).unwrap();
        let schema = PcmlSchema::parse(doc, &mut parse_budget).unwrap();
        let mut compile_budget = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::TotalBytes, cap)
                .unwrap(),
        );
        compile_budget.charge(Resource::TotalBytes, cap).unwrap();
        ALLOCATION_WINDOW.with(|state| state.set((true, 0)));
        let result = CompiledSchema::compile(schema, &mut compile_budget);
        let allocations = ALLOCATION_WINDOW.with(|state| {
            let (_, count) = state.get();
            state.set((false, 0));
            count
        });
        assert_eq!(allocations, 0);
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Limit);
    }
}
