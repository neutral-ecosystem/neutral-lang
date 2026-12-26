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
public template Emit(static string item, deferred string suffix = "")->string{item}
public string direct=instantiate Emit(item:"café")
public expand choices=Emit(item:label) for(label in ["omit","keep","skip"])
    where label!="skip"
    exclude [{label:"omit"}]
"#;
    let cancel = CancellationToken::new();
    let captured = capture(source.as_bytes());
    let (_, original) = pipeline_from_capture(&captured);
    let expanded = project_matrix(&captured, &cancel);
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
    assert_eq!(identity(&original), identity(&expanded));
    check_matrix_view(&expanded, &original, &cancel);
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
        let [argument_location, default_location] = entry.arguments.as_slice() else {
            panic!("expected one argument for {name}");
        };
        assert_eq!(occurrence(*argument_location), argument);
        assert_eq!(
            occurrence(*default_location),
            r#"deferred string suffix = """#
        );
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

#[test]
fn conformance_draft_matrix_projections_match_compiled_expansion_and_lineage() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/authoring-matrix-draft.json")).unwrap();
    for case in fixture["valid"].as_array().unwrap() {
        let expected = &case["expected"];
        let source = expected["source_utf8"].as_str().unwrap();
        let (_, project) = pipeline(source.as_bytes());
        assert_matrix_fixture(&project, expected, &case["id"]);
    }
}

/// Checks literal production values and original expansion coordinates after independent reading.
fn assert_matrix_fixture(
    project: &ValidatedExpressionProject,
    expected: &serde_json::Value,
    id: &serde_json::Value,
) {
    let source = expected["source_utf8"].as_str().unwrap();
    let lineage = &project.ir().expansion_attributions;
    let generated = expected["generated"].as_array().unwrap();
    assert_eq!(lineage.len(), generated.len(), "{id}");

    let source_digest = SourceContentDigest::from_bytes(source.as_bytes());
    let assert_location = |location: neutral_core::SourceLocation, model_id| {
        let mapping = expected["mappings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|mapping| &mapping["model_id"] == model_id)
            .unwrap();
        assert_eq!(location.source(), source_digest);
        assert_eq!(
            [location.span().start(), location.span().end()],
            [
                mapping["start"].as_u64().unwrap(),
                mapping["end"].as_u64().unwrap()
            ],
            "{id} for model node {model_id}"
        );
    };
    for expected in generated {
        let name = expected["owner"].as_str().unwrap();
        let entry = lineage
            .iter()
            .find(|entry| entry.owner == symbol(name))
            .unwrap();
        assert_eq!(
            value(project, name),
            &V::String(expected["value"].as_str().unwrap().into())
        );
        assert_eq!(
            entry.original_axis_indices,
            serde_json::from_value::<Vec<u64>>(expected["axis_indices"].clone()).unwrap()
        );
        assert_location(entry.application, &expected["application"]);
        assert_location(entry.definition, &expected["definition"]);
        let expected_arguments = expected["arguments"].as_array().unwrap();
        assert_eq!(entry.arguments.len(), expected_arguments.len());
        for (argument, model_id) in entry.arguments.iter().zip(expected_arguments) {
            assert_location(*argument, model_id);
        }
    }
}

#[test]
fn integration_authoring_matrix_round_trip_preserves_forms_and_refreshes_mappings() {
    use neutral_compiler::authoring::{
        self, AuthoringError, DeclarationKind, ExpressionKind, MappingRole,
    };

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/authoring-matrix-draft.json")).unwrap();
    let [original, edited] = fixture["valid"].as_array().unwrap().as_slice() else {
        panic!("expected the original and filter edit cases");
    };
    let source = original["expected"]["source_utf8"].as_str().unwrap();
    let noncanonical = source.replace("    for (", " for (");
    let captured = capture(noncanonical.as_bytes());
    let cancel = CancellationToken::new();
    let opened = authoring::open(&captured, &cancel).unwrap();
    let [template, application, matrix] = opened.model().declarations.as_slice() else {
        panic!("source declarations must stay distinct from generated bindings");
    };
    assert!(matches!(template.kind, DeclarationKind::Template { .. }));
    let DeclarationKind::Binding { value, .. } = &application.kind else {
        panic!("missing direct binding");
    };
    assert!(matches!(value.kind, ExpressionKind::Instantiate(_)));
    let DeclarationKind::Matrix {
        axes, exclusions, ..
    } = &matrix.kind
    else {
        panic!("matrix must remain editable");
    };
    assert_eq!(axes.len(), 1);
    assert_eq!(exclusions.as_ref().unwrap()[0][0].axis, axes[0].id);

    let mut model = opened.model().clone();
    for (index, case) in [original, edited].into_iter().enumerate() {
        if index == 1 {
            let DeclarationKind::Matrix {
                filter: Some(filter),
                ..
            } = &mut model.declarations[2].kind
            else {
                panic!("missing matrix filter");
            };
            let ExpressionKind::Compare { operands, .. } = &mut filter.kind else {
                panic!("missing editable comparison");
            };
            operands[1].kind = ExpressionKind::String("keep".into());
        }
        let projection = opened.project(opened.revision(), &model, &cancel).unwrap();
        let expected = &case["expected"];
        assert_eq!(
            projection.captured.sources()[0].bytes(),
            expected["source_utf8"].as_str().unwrap().as_bytes()
        );
        assert_eq!(
            projection.captured.sources()[0].source_id(),
            "source:pipeline"
        );
        let spans = expected["mappings"].as_array().unwrap();
        assert_eq!(projection.mappings.len(), spans.len());
        for (mapping, expected) in projection.mappings.iter().zip(spans) {
            assert_eq!(mapping.span.start(), expected["start"].as_u64().unwrap());
            assert_eq!(mapping.span.end(), expected["end"].as_u64().unwrap());
            assert_eq!(
                mapping.role,
                if expected["role"] == "declaration" {
                    MappingRole::Declaration
                } else {
                    MappingRole::Value
                }
            );
        }
        let semantic = SemanticLimits {
            project: projection.ir.limits,
            composition: composition_limits(),
            expression: ExpressionLimits::hard(),
            expansion: ExpansionLimits::hard(),
        };
        let checked =
            ValidatedExpressionProject::from_ir(projection.ir, semantic, &cancel).unwrap();
        let artifact = encode_expression_project(&checked, &cancel).unwrap();
        let decoded =
            decode_expression_project(&artifact, DecodeLimits::hard(), semantic, &cancel).unwrap();
        assert_matrix_fixture(&decoded, expected, &case["id"]);
        let reopened = authoring::open(&projection.captured, &cancel).unwrap();
        assert_eq!(reopened.model(), &model);
        let again = reopened
            .project(reopened.revision(), reopened.model(), &cancel)
            .unwrap();
        assert_eq!(again.ir.as_ref(), checked.ir());
        assert_eq!(again.mappings, projection.mappings);
        if index == 1 {
            assert!(matches!(
                reopened.project(opened.revision(), reopened.model(), &cancel),
                Err(AuthoringError::StaleRevision)
            ));
        }
    }
}

#[test]
fn integration_authoring_matrix_rejects_bad_edits_and_preserves_base() {
    use neutral_compiler::authoring::{self, AuthoringError, DeclarationKind, ExpressionKind};

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/authoring-matrix-draft.json")).unwrap();
    let source = fixture["valid"][0]["expected"]["source_utf8"]
        .as_str()
        .unwrap();
    let captured = capture(source.as_bytes());
    let cancel = CancellationToken::new();
    let opened = authoring::open(&captured, &cancel).unwrap();
    let mut model = opened.model().clone();
    let DeclarationKind::Template { parameters, .. } = &model.declarations[0].kind else {
        panic!("missing template");
    };
    let wrong_scope = parameters[0].id;
    let DeclarationKind::Matrix { application, .. } = &mut model.declarations[2].kind else {
        panic!("missing matrix");
    };
    application.arguments[0].value.kind = ExpressionKind::Bound(wrong_scope);
    assert!(matches!(
        opened.project(opened.revision(), &model, &cancel),
        Err(AuthoringError::InvalidModel)
    ));

    let mut model = opened.model().clone();
    let DeclarationKind::Matrix {
        exclusions: Some(exclusions),
        ..
    } = &mut model.declarations[2].kind
    else {
        panic!("missing exclusions");
    };
    exclusions[0].clear();
    assert!(matches!(
        opened.project(opened.revision(), &model, &cancel),
        Err(AuthoringError::InvalidModel)
    ));

    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(matches!(
        opened.project(opened.revision(), opened.model(), &cancelled),
        Err(AuthoringError::Cancelled)
    ));
    let recovered = opened
        .project(opened.revision(), opened.model(), &cancel)
        .unwrap();
    assert_eq!(recovered.captured.sources()[0].bytes(), source.as_bytes());

    let commented = capture(
        source
            .replace("public template", "public /* outside a value */ template")
            .as_bytes(),
    );
    let opened = authoring::open(&commented, &cancel).unwrap();
    assert_eq!(
        opened.model().comments[0].anchor,
        authoring::CommentAnchor::Declaration(opened.model().declarations[0].id)
    );
    let projected = opened
        .project(opened.revision(), opened.model(), &cancel)
        .unwrap();
    let reopened = authoring::open(&projected.captured, &cancel).unwrap();
    assert_eq!(opened.model(), reopened.model());
}

#[test]
fn conformance_draft_matrix_has_an_independent_projection_oracle() {
    let python =
        std::env::var("NEUTRAL_IDENTITY_REFERENCE_PYTHON").unwrap_or_else(|_| "python3".into());
    let output = std::process::Command::new(python)
        .arg("-B")
        .arg(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/expression_pipeline/fixtures/verify_authoring_matrix_draft.py"),
        )
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Reopen the editable source before crossing the independent semantic wire.
fn project_matrix(
    captured: &CapturedExpressionProject,
    cancel: &CancellationToken,
) -> ValidatedExpressionProject {
    use neutral_ir::expression::templates::ParameterPhase;
    let editor = neutral_compiler::authoring::open(captured, cancel).unwrap();

    let overlay = editor.overlay();
    let parameters = &overlay.templates()[0].parameters;
    assert_eq!(parameters[0].phase, ParameterPhase::Static);
    assert_eq!(parameters[1].phase, ParameterPhase::Deferred);
    assert_eq!(overlay.expansion_attributions().len(), 2);
    let projection = editor
        .project(editor.revision(), editor.model(), cancel)
        .unwrap();
    let reopened = neutral_compiler::authoring::open(&projection.captured, cancel).unwrap();
    assert_eq!(editor.model(), reopened.model());
    let authored = std::str::from_utf8(projection.captured.sources()[0].bytes()).unwrap();
    for clause in [
        "template Emit",
        "instantiate Emit",
        "expand choices",
        "where",
        "exclude",
    ] {
        assert!(authored.contains(clause), "{clause}");
    }
    pipeline_from_capture(&projection.captured).1
}

/// Compare parameter contracts and original axis positions through the selected public view.
fn check_matrix_view(
    expanded: &ValidatedExpressionProject,
    original: &ValidatedExpressionProject,
    cancel: &CancellationToken,
) {
    let view = expanded
        .derive_view(
            &ExpressionViewRequest {
                schema: profile::PROJECT_VIEW_SCHEMA,
                semantic_profiles: &expanded.ir().semantic_profiles,
                roots: &[symbol("direct"), symbol("choices__1"), symbol("Emit")],
            },
            cancel,
        )
        .unwrap();
    let template = view
        .templates()
        .find(|item| item.identity == symbol("Emit"))
        .unwrap();
    assert_eq!(
        template.parameters,
        original.ir().public_templates[0].parameters
    );
    let expansion = view
        .expansion_attributions()
        .find(|origin| origin.owner == &symbol("choices__1"))
        .unwrap();
    assert_eq!(expansion.original_axis_indices, [1]);
    assert_eq!(expansion.arguments().count(), 2);
}
