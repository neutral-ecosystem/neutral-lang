// SPDX-License-Identifier: Apache-2.0

//! Source-produced lineage is independently checked before public redaction.

use super::*;
use neutral_compiler::format_expression_source;
use neutral_core::SourceContentDigest;
use neutral_ir::project_identity::{IdentityLimits, expression::canonical_expression_project};
use neutral_ir::project_interface::ProjectPublicEdgeKind as K;

/// Materializing an immutable alias must not erase its checked source dependency.
#[test]
fn integration_source_reuse_survives_wire_without_exposing_private_origins() {
    let source = include_str!("fixtures/reuse.neu");
    let (_, project) = pipeline(source.as_bytes());
    let exposed = symbol("exposed");
    let seed = symbol("private_seed");
    let edges = project
        .ir()
        .provenance
        .iter()
        .filter(|e| e.from == exposed && e.kind == K::Value)
        .collect::<Vec<_>>();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].to, symbol("private_alias"));
    for (name, count) in [("copies", 2), ("container", 1), ("choice", 1)] {
        let owner = symbol(name);
        let edges: Vec<_> = project
            .ir()
            .provenance
            .iter()
            .filter(|e| e.from == owner && e.kind == K::Value)
            .collect();
        assert_eq!(edges.len(), count, "{name}");
        for edge in edges {
            assert_eq!(edge.to, seed);
            assert_eq!(
                &source[usize::try_from(edge.location.span().start()).unwrap()
                    ..usize::try_from(edge.location.span().end()).unwrap()],
                "private_seed"
            );
        }
    }
    for name in ["computed", "selected"] {
        assert!(
            project
                .ir()
                .provenance
                .iter()
                .all(|e| e.from != symbol(name) || e.kind != K::Value)
        );
    }
    let roots = [exposed.clone()];
    let view = project
        .derive_view(
            &ExpressionViewRequest {
                schema: profile::PROJECT_VIEW_SCHEMA,
                semantic_profiles: &project.ir().semantic_profiles,
                roots: &roots,
            },
            &CancellationToken::new(),
        )
        .unwrap();
    for private in [seed, symbol("private_alias")] {
        assert!(view.declarations().all(|d| d.identity != private));
        assert!(view.structural_edges().all(|e| e.to != &private));
        assert!(view.expression_attributions().all(|a| a.owner != &private));
    }
}

#[test]
fn integration_formatted_templates_and_matrices_retain_expansion_lineage() {
    let source = r#"neu "1.0"
module pipeline
// original comment: café
public template Emit(static string item)->string{item}
public string direct=instantiate Emit(item:"café")
public expand choices=Emit(item:label) for(label in ["omit","keep","skip"])
    where label!="skip"
    exclude [{label:"omit"}]
"#;
    let cancel = CancellationToken::new();
    let captured = capture(source.as_bytes());
    let (_, original) = pipeline_from_capture(&captured);
    let formatted = format_expression_source(&captured, "pipeline", &cancel).unwrap();
    let recaptured = capture(&formatted);
    assert_eq!(
        format_expression_source(&recaptured, "pipeline", &cancel).unwrap(),
        formatted
    );
    let (_, projected) = pipeline_from_capture(&recaptured);
    let limits = IdentityLimits {
        bytes: 1_048_576,
        nodes: 1_048_576,
    };
    let identity = |project: &ValidatedExpressionProject| {
        canonical_expression_project(project.ir(), limits, &cancel)
            .unwrap()
            .identity()
    };
    assert_eq!(identity(&original), identity(&projected));
    assert_ne!(formatted, source.as_bytes());
    assert_eq!(value(&projected, "direct"), &V::String("café".into()));
    assert_eq!(value(&projected, "choices__1"), &V::String("keep".into()));

    let digest = SourceContentDigest::from_bytes(&formatted);
    let text = std::str::from_utf8(&formatted).unwrap();
    let occurrence = |location: neutral_core::SourceLocation| {
        assert_eq!(location.source(), digest);
        let span = location.span();
        &text[usize::try_from(span.start()).unwrap()..usize::try_from(span.end()).unwrap()]
    };
    let lineage = &projected.ir().expansion_attributions;
    assert_eq!(lineage.len(), 2);
    for (name, axis_indices, argument) in [
        ("choices__1", &[1][..], "label"),
        ("direct", &[][..], "\"café\""),
    ] {
        let entry = lineage
            .iter()
            .find(|entry| entry.owner == symbol(name))
            .unwrap();
        assert_eq!(entry.original_axis_indices, axis_indices);
        assert!(occurrence(entry.definition).contains("template Emit("));
        let [argument_location] = entry.arguments.as_slice() else {
            panic!("expected one argument for {name}");
        };
        assert_eq!(occurrence(*argument_location), argument);
    }
    let matrix = occurrence(
        lineage
            .iter()
            .find(|entry| entry.owner == symbol("choices__1"))
            .unwrap()
            .application,
    );
    assert!(matrix.contains("expand choices"));
    assert!(matrix.contains("for(") || matrix.contains("for ("));
    assert!(matrix.contains("where"));
    assert!(matrix.contains("exclude"));
    let direct = occurrence(
        lineage
            .iter()
            .find(|entry| entry.owner == symbol("direct"))
            .unwrap()
            .application,
    );
    assert!(direct.contains("instantiate"));
}
