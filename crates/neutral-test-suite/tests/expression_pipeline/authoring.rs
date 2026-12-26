// SPDX-License-Identifier: Apache-2.0

//! Exercises production authoring from capture through independently decoded output.

use super::*;
use neutral_compiler::authoring::{
    self as editor, AuthoringError, CommentAnchor, CommentPlacement, ConnectionKind,
    DeclarationKind, DescriptorId, EditAction, ExpressionKind, MappingRole, PortKind, PortType,
    PresentationHint, PresentationLimits, SourceType,
};
use neutral_ir::{
    composition::{CompositionBody, ValueOriginKind},
    project_interface::ProjectPublicEdgeKind,
};

/// Reordering edit units preserves bytes and mappings. Only connections can retarget a binding.
#[test]
fn integration_authoring_multi_source_connections_and_mappings() {
    let captured = capture_sources(
        vec![
            CapturedSourceInput::new(
                "source:shared",
                "shared",
                b"neu \"1.0\"\nmodule shared\npublic num initial = 21\npublic num other = 42\npublic record Item { num count }\npublic Item item = { count: 21 }\n".to_vec(),
            ),
            CapturedSourceInput::new(
                "source:pipeline",
                "pipeline",
                b"neu \"1.0\"\nmodule pipeline\nimport shared as data\npublic num reused = data::initial\npublic Ref<data::Item> linked = ref(data::item)\n".to_vec(),
            ),
        ],
        vec![],
    );
    let cancel = CancellationToken::new();
    let snapshot = editor::open(&captured, &cancel).unwrap();
    let revision = snapshot.revision();
    assert_eq!(snapshot.overlay().imports().next().unwrap().alias, "data");
    let mut edit = snapshot.units().to_vec();
    let connections = &edit[0].model.connections;
    assert_eq!(connections.len(), 2);
    assert_eq!(connections[0].kind, ConnectionKind::Reference);
    assert_eq!(connections[1].kind, ConnectionKind::Reuse);
    assert_ne!(connections[0].target, connections[1].target);
    let projected = snapshot.project_units(revision, &edit, &cancel).unwrap();
    let reopened = editor::open(&projected.captured, &cancel).unwrap();
    assert_eq!(reopened.units(), snapshot.units());
    edit.reverse();
    let reversed = snapshot.project_units(revision, &edit, &cancel).unwrap();
    assert_eq!(projected.ir.source_maps, reversed.ir.source_maps);
    assert_eq!(projected.units[0].mappings, reversed.units[0].mappings);
    for (first, second) in projected
        .captured
        .sources()
        .iter()
        .zip(reversed.captured.sources())
    {
        assert_eq!(first.bytes(), second.bytes());
    }
    assert_eq!(projected.units[0].source_id, "source:pipeline");
    let mappings = &projected.units[0].mappings;
    assert_eq!(
        mappings
            .iter()
            .filter(|m| m.role == MappingRole::Connection)
            .count(),
        2
    );
    let (_, decoded) = pipeline_from_capture(&projected.captured);
    assert!(decoded.ir().provenance.iter().any(|edge| {
        edge.from == symbol("linked") && edge.kind == ProjectPublicEdgeKind::Reference
    }));

    let connection = edit[1].model.connections.remove(1);
    assert!(matches!(
        snapshot.project_units(revision, &edit, &cancel),
        Err(AuthoringError::InvalidConnection)
    ));
    let target = edit[0].model.declarations[1].id;
    edit[1].model.connections.push(editor::Connection {
        target,
        ..connection
    });
    let changed = snapshot.project_units(revision, &edit, &cancel).unwrap();
    let (_, decoded) = pipeline_from_capture(&changed.captured);
    assert_eq!(
        value(&decoded, "reused"),
        &V::Number(ExactNumber::from_source("42", 128, 128).unwrap())
    );
    assert!(matches!(
        reopened.project_units(revision, &edit, &cancel),
        Err(AuthoringError::StaleRevision)
    ));
}

/// Presentation text is revision-bound while the source and artifact stay identical.
#[test]
fn integration_authoring_presentation_is_bounded_and_revision_only() {
    let captured = capture_with_vocabularies(
        b"neu \"1.0\"\nmodule pipeline\nuse PipelineDomain as domain\nrecord Root { num amount }\npublic domain::Operation operation = {}\n",
        bounds::vocabularies(),
    );
    let cancel = CancellationToken::new();
    let limits = PresentationLimits::hard();
    let core = PresentationHint {
        target: DescriptorId::Core("num"),
        label: Some("Exact decimal"),
        description: None,
        group: None,
    };
    let vocabulary = PresentationHint {
        target: DescriptorId::Vocabulary {
            identity: "PipelineDomain",
            revision: "1.0.0",
            name: "Operation",
        },
        label: Some("Opération"),
        ..core
    };
    let source = PresentationHint {
        target: DescriptorId::Source {
            module: "pipeline",
            name: "Root",
        },
        label: Some("Entrée"),
        ..core
    };
    let hints = [vocabulary, source, core];
    let reordered = [core, source, vocabulary];
    let duplicate = [core, core];
    let unknown = [PresentationHint {
        target: DescriptorId::Core("float"),
        ..core
    }];
    let mut snapshot = editor::open(&captured, &cancel).unwrap();
    let revision = snapshot.revision();
    let baseline = snapshot
        .project(revision, snapshot.model(), &cancel)
        .unwrap();

    let mut catalogue = editor::discover(&captured, editor::PROFILE, &cancel).unwrap();
    catalogue
        .set_presentation(&reordered[2..], limits, &cancel)
        .unwrap();
    assert_eq!(catalogue.presentation(), [&vocabulary]);
    assert_eq!(
        catalogue.set_presentation(&reordered[1..], limits, &cancel),
        Err(AuthoringError::InvalidModel)
    );
    assert_eq!(catalogue.presentation(), [&vocabulary]);

    snapshot.set_presentation(&hints, limits, &cancel).unwrap();
    let updated = snapshot.revision();
    assert_ne!(updated, revision);
    assert_eq!(
        snapshot.overlay().presentation(),
        [&core, &source, &vocabulary]
    );
    assert!(matches!(
        snapshot.project(revision, snapshot.model(), &cancel),
        Err(AuthoringError::StaleRevision)
    ));
    snapshot
        .set_presentation(&reordered, limits, &cancel)
        .unwrap();
    assert_eq!(snapshot.revision(), updated);
    assert_eq!(
        snapshot.set_presentation(&duplicate, limits, &cancel),
        Err(AuthoringError::InvalidModel)
    );
    assert_eq!(
        snapshot.set_presentation(&unknown, limits, &cancel),
        Err(AuthoringError::InvalidModel)
    );
    assert_presentation_bounds(&mut snapshot, &hints, &cancel);
    assert_eq!(snapshot.revision(), updated);
    let projected = snapshot
        .project(updated, snapshot.model(), &cancel)
        .unwrap();
    assert_eq!(
        baseline.captured.sources()[0].bytes(),
        projected.captured.sources()[0].bytes()
    );
    assert_eq!(*baseline.ir, *projected.ir);
    let without_hints = editor::open(&projected.captured, &cancel).unwrap();
    let original = editor::open(&baseline.captured, &cancel).unwrap();
    assert_eq!(without_hints.revision(), original.revision());
    assert_eq!(without_hints.overlay().presentation().len(), 0);
    assert_eq!(baseline.mappings, projected.mappings);
    snapshot.set_presentation(&[], limits, &cancel).unwrap();
    assert_eq!(snapshot.revision(), revision);
}

/// Each metadata bound independently rejects a request without changing the revision.
fn assert_presentation_bounds<'a>(
    snapshot: &mut editor::Snapshot<'a>,
    hints: &'a [PresentationHint<'a>],
    cancel: &CancellationToken,
) {
    let hard = PresentationLimits::hard();
    for limits in [
        PresentationLimits { entries: 2, ..hard },
        PresentationLimits {
            text_bytes: 3,
            ..hard
        },
        PresentationLimits {
            total_bytes: 1,
            ..hard
        },
    ] {
        assert_eq!(
            snapshot.set_presentation(hints, limits, cancel),
            Err(AuthoringError::Limit)
        );
    }
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert_eq!(
        snapshot.set_presentation(hints, hard, &cancelled),
        Err(AuthoringError::Cancelled)
    );
}

/// Dependency edits stay within the host's captured module set and exact vocabulary locks.
#[test]
fn integration_authoring_edits_import_and_vocabulary_aliases() {
    let captured = capture_sources(
        vec![
            CapturedSourceInput::new(
                "source:shared",
                "shared",
                b"neu \"1.0\"\nmodule shared\npublic num initial = 21\n".to_vec(),
            ),
            CapturedSourceInput::new(
                "source:pipeline",
                "pipeline",
                b"neu \"1.0\"\nmodule pipeline\nuse PipelineDomain as domain\nimport shared as data\npublic num reused = data::initial\npublic domain::Operation operation = {}\n".to_vec(),
            ),
        ],
        bounds::vocabularies(),
    );
    let cancel = CancellationToken::new();
    let snapshot = editor::open(&captured, &cancel).unwrap();
    let revision = snapshot.revision();
    let mut edit = snapshot.units().to_vec();
    let model = &mut edit[0].model;
    model.imports[0].alias = "shared_data".into();
    model.uses[0].alias = "contracts".into();
    let DeclarationKind::Binding {
        ty: SourceType::Nominal { qualifier, .. },
        ..
    } = &mut model.declarations[1].kind
    else {
        panic!("expected vocabulary binding")
    };
    *qualifier = Some("contracts".into());
    let result = snapshot.project_units(revision, &edit, &cancel).unwrap();
    let reopened = editor::open(&result.captured, &cancel).unwrap();
    assert_eq!(reopened.units(), edit);
    let text = std::str::from_utf8(result.captured.sources()[0].bytes()).unwrap();
    assert!(text.contains("import shared as shared_data"));
    assert!(text.contains("shared_data::initial"));
    assert!(text.contains("public contracts::Operation operation"));
    let (_, decoded) = pipeline_from_capture(&result.captured);
    assert_eq!(
        value(&decoded, "reused"),
        &V::Number(ExactNumber::from_source("21", 128, 128).unwrap())
    );

    edit[0].model.imports[0].module = "missing".into();
    assert!(matches!(
        snapshot.project_units(revision, &edit, &cancel),
        Err(AuthoringError::InvalidModel)
    ));
    edit[0].model.imports[0].module = "shared".into();
    edit[0].model.uses[0].revision = "2.0.0".into();
    assert!(matches!(
        snapshot.project_units(revision, &edit, &cancel),
        Err(AuthoringError::InvalidModel)
    ));
    edit[0].model.uses[0].revision = "1.0.0".into();
    edit[0].model.imports.clear();
    assert!(matches!(
        snapshot.project_units(revision, &edit, &cancel),
        Err(AuthoringError::InvalidConnection)
    ));
}

/// Comment anchors keep text and order through projection and reject dangling or noncomment text.
#[test]
fn integration_authoring_retains_and_edits_top_level_comment_anchors() {
    let source = r#"neu "1.0"
module pipeline
// project: café

/* binding description */
public string lemma = "// literal"
public num result = 5 /* first */ // second
// third

// end of project
"#;
    let captured = capture(source.as_bytes());
    let cancel = CancellationToken::new();
    let snapshot = editor::open(&captured, &cancel).unwrap();
    let model = snapshot.model();
    let first = CommentAnchor::Declaration(model.declarations[0].id);
    let second = CommentAnchor::Declaration(model.declarations[1].id);
    let anchors: Vec<_> = model
        .comments
        .iter()
        .map(|comment| (comment.anchor, comment.placement, comment.text.as_str()))
        .collect();
    assert_eq!(
        anchors,
        [
            (
                CommentAnchor::Unit,
                CommentPlacement::Before,
                "// project: café"
            ),
            (
                CommentAnchor::Unit,
                CommentPlacement::After,
                "// end of project"
            ),
            (first, CommentPlacement::Before, "/* binding description */"),
            (second, CommentPlacement::After, "/* first */"),
            (second, CommentPlacement::After, "// second"),
            (second, CommentPlacement::After, "// third"),
        ]
    );
    let mut edit = model.clone();
    edit.comments[2].text = "/* edited description */".into();
    let projected = snapshot
        .project(snapshot.revision(), &edit, &cancel)
        .unwrap();
    let reopened = editor::open(&projected.captured, &cancel).unwrap();
    assert_eq!(reopened.model(), &edit);
    let again = reopened
        .project(reopened.revision(), reopened.model(), &cancel)
        .unwrap();
    assert_eq!(
        again.captured.sources()[0].bytes(),
        projected.captured.sources()[0].bytes()
    );
    let mapped = projected
        .mappings
        .iter()
        .find(|map| map.role == MappingRole::Declaration && map.id == model.declarations[1].id)
        .unwrap();
    let bytes = projected.captured.sources()[0].bytes();
    let mapped_text = &bytes[usize::try_from(mapped.span.start()).unwrap()
        ..usize::try_from(mapped.span.end()).unwrap()];
    assert_eq!(mapped_text, b"public num result = 5");
    let (_, decoded) = pipeline_from_capture(&projected.captured);
    assert_eq!(value(&decoded, "lemma"), &V::String("// literal".into()));

    edit.comments[2].text = "/* valid prefix */ public num injected = 1".into();
    assert!(matches!(
        snapshot.project(snapshot.revision(), &edit, &cancel),
        Err(AuthoringError::InvalidModel)
    ));
    edit.comments[2].text = "// valid comment".into();
    edit.comments[2].anchor = CommentAnchor::Declaration(0);
    assert!(matches!(
        snapshot.project(snapshot.revision(), &edit, &cancel),
        Err(AuthoringError::InvalidModel)
    ));
}

/// Value comments stay on the same expressions through grouping and interpolation.
#[test]
fn integration_authoring_round_trips_comments_on_values() {
    let captured = capture(
        br#"neu "1.0"
module pipeline
public record Option {
    num amount = /* default */ 7,
}
public Option options = {}
public num result = /* left */ (2 /* factor */) * (/* right */ 3)
public string message = $"sum=${/* computed */ text(result)}"
"#,
    );
    let cancel = CancellationToken::new();
    let snapshot = editor::open(&captured, &cancel).unwrap();
    let model = snapshot.model();
    assert_eq!(model.comments.len(), 5);
    assert!(
        model
            .comments
            .iter()
            .all(|comment| matches!(comment.anchor, CommentAnchor::Value(_)))
    );
    let projected = snapshot
        .project(snapshot.revision(), model, &cancel)
        .unwrap();
    let reopened = editor::open(&projected.captured, &cancel).unwrap();
    assert_eq!(reopened.model(), model);
    let mut edit = model.clone();
    let right = edit
        .comments
        .iter_mut()
        .find(|comment| comment.text == "/* right */")
        .unwrap();
    right.text = "// right operand".into();
    let edited = snapshot
        .project(snapshot.revision(), &edit, &cancel)
        .unwrap();
    let reopened_edit = editor::open(&edited.captured, &cancel).unwrap();
    assert_eq!(reopened_edit.model(), &edit);
    let (_, decoded) = pipeline_from_capture(&edited.captured);
    assert_eq!(value(&decoded, "message"), &V::String("sum=6".into()));
}

/// A generic editor can discover exact port contracts and applicable closed actions.
#[test]
fn integration_authoring_discovers_typed_ports_and_edit_actions() {
    use neutral_ir::{
        composition::FieldPresence, expression::templates::ParameterPhase,
        project_interface::ProjectPublicType as Type,
    };
    let captured = capture_with_vocabularies(
        br#"neu "1.0"
module pipeline
use PipelineDomain as domain

public variant Choice {
    num count,
    domain::Plan plan,
}
public input bool enabled
public num amount = 7
public template Scale(deferred num value, static num factor = 2) -> num {
    value * factor
}
"#,
        bounds::vocabularies(),
    );
    let cancel = CancellationToken::new();
    let snapshot = editor::open(&captured, &cancel).unwrap();
    let overlay = snapshot.overlay();
    let catalogue = overlay.catalogue();
    let numeric: Vec<_> = catalogue
        .type_ports(DescriptorId::Core("num"))
        .unwrap()
        .collect();
    assert_eq!(numeric[0].kind, PortKind::Literal);
    assert_eq!(numeric[0].ty, PortType::Resolved(&Type::Num));
    assert!(numeric[1].is_output());

    let options = DescriptorId::Vocabulary {
        identity: "PipelineDomain",
        revision: "1.0.0",
        name: "Options",
    };
    let ports: Vec<_> = catalogue.type_ports(options).unwrap().collect();
    let cross_vocabulary = Type::VocabularyNominal {
        identity: "Base".into(),
        version: "1.0.0".into(),
        name: "Marker".into(),
    };
    assert_eq!(ports[0].name, "base");
    assert_eq!(ports[0].ty, PortType::Resolved(&cross_vocabulary));
    let PortKind::Field(mode) = ports[2].kind else {
        panic!("expected mode field")
    };
    assert_eq!(mode.presence, FieldPresence::Defaulted);
    assert_eq!(mode.restrictions.choices.as_ref().unwrap().len(), 2);
    assert_eq!(ports[3].ty, PortType::Nominal(options));

    let choice = DescriptorId::Source {
        module: "pipeline",
        name: "Choice",
    };
    assert!(catalogue.type_ports(choice).is_none());
    let ports: Vec<_> = overlay.type_ports(choice).unwrap().collect();
    assert_eq!(ports[0].kind, PortKind::Alternative);
    assert_eq!(ports[1].name, "plan");
    assert_eq!(ports[2].ty, PortType::Nominal(choice));
    let enabled: Vec<_> = overlay.symbol_ports(&symbol("enabled")).unwrap().collect();
    assert_eq!(enabled[0].kind, PortKind::ExternalBinding);
    assert_eq!(enabled[0].ty, PortType::Resolved(&Type::Bool));
    let amount = overlay
        .symbol_ports(&symbol("amount"))
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(amount.kind, PortKind::Initializer);
    assert_eq!(amount.ty, PortType::Resolved(&Type::Num));
    let scale: Vec<_> = overlay.symbol_ports(&symbol("Scale")).unwrap().collect();
    let PortKind::Parameter(factor) = scale[1].kind else {
        panic!("expected named template parameter")
    };
    assert_eq!(factor.phase, ParameterPhase::Static);
    assert!(factor.default.is_some());
    assert!(scale[2].is_output());

    assert_eq!(catalogue.edit_actions(), &[EditAction::EditPresentation]);
    assert!(
        overlay
            .unit_edit_actions("pipeline")
            .contains(&EditAction::EditDependencies)
    );
    assert_eq!(overlay.unit_edit_actions("missing"), []);
    assert!(
        snapshot.model().declarations[0]
            .edit_actions()
            .contains(&EditAction::EditDeclaration)
    );
}

/// Composite descriptor discovery, source edits and diagnostics share exact captured restrictions.
#[test]
fn integration_authoring_vocabulary_defaults_and_output_selectors() {
    let mut source = include_str!("fixtures/vocabulary.neu").to_owned();
    source.push_str("\npublic domain::Options options = { base: {} }\n");
    source.push_str("public num? empty = null\n");
    let captured = capture_with_vocabularies(source.as_bytes(), bounds::vocabularies());
    let cancel = CancellationToken::new();
    let snapshot = editor::open(&captured, &cancel).unwrap();
    let overlay = snapshot.overlay();
    assert!(matches!(
        editor::discover(&captured, "neutral.authoring/1", &cancel),
        Err(AuthoringError::Unsupported)
    ));
    let catalogue = editor::discover(&captured, editor::PROFILE, &cancel).unwrap();
    let profiles = catalogue.profiles();
    assert_eq!(profiles.authoring, "neutral.authoring/2");
    assert_eq!(profiles.ir, profile::PROJECT_IR_SCHEMA);
    assert_eq!(profiles.semantics, &SemanticProfiles::try_frozen().unwrap());
    assert_eq!(catalogue.core_types(), overlay.catalogue().core_types());
    assert_eq!(catalogue.constructs(), overlay.catalogue().constructs());
    assert!(matches!(
        editor::discover(&captured, "neutral.authoring/3", &cancel),
        Err(AuthoringError::Unsupported)
    ));
    assert!(catalogue.constructs().is_sorted_by_key(|item| item.name));
    assert_eq!(
        overlay.catalogue().profiles().capture,
        profile::CAPTURE_REQUEST_VERSION
    );
    let options = overlay
        .catalogue()
        .vocabulary_types()
        .find(|ty| ty.name == "Options")
        .unwrap();
    assert_eq!(options.dependencies.len(), 2);
    assert!(matches!(options.body, CompositionBody::Record(fields) if fields.len() == 3));
    for kind in [
        ValueOriginKind::Defaulted,
        ValueOriginKind::OmittedOptional,
        ValueOriginKind::Supplied,
    ] {
        assert!(
            overlay
                .origins()
                .iter()
                .any(|origin| origin.binding == symbol("options") && origin.kind == kind),
            "missing {kind:?}: {:?}",
            overlay.origins()
        );
    }

    let revision = snapshot.revision();
    let mut model = snapshot.model().clone();
    let projected = snapshot.project(revision, &model, &cancel).unwrap();
    let (_, decoded) = pipeline_from_capture(&projected.captured);
    assert!(decoded.ir().origins.iter().any(|origin| {
        origin.binding == symbol("options") && origin.kind == ValueOriginKind::Defaulted
    }));
    assert!(decoded.ir().origins.iter().any(|origin| {
        origin.binding == symbol("empty") && origin.kind == ValueOriginKind::ExplicitNull
    }));
    assert!(decoded.ir().declarations.iter().any(|entry| {
        entry.identity == symbol("entry")
            && matches!(entry.body, Some(ExpressionBody::Expression(_)))
    }));
    let entry = model
        .declarations
        .iter_mut()
        .find(|item| item.name == "entry")
        .unwrap();
    let DeclarationKind::Binding { value, .. } = &mut entry.kind else {
        panic!("entry must be a binding")
    };
    let ExpressionKind::Record(fields) = &mut value.kind else {
        panic!("entry must retain authored fields")
    };
    let limit = fields
        .iter_mut()
        .find(|field| field.name == "value")
        .unwrap();
    let ExpressionKind::If(branches) = &mut limit.value.kind else {
        panic!("entry must retain the conditional")
    };
    assert!(
        matches!(&branches[1].kind, ExpressionKind::Output { selector, .. } if selector.len() == 2)
    );
    branches[2].kind = ExpressionKind::Number("4".into());
    branches[0].kind = ExpressionKind::Bool(false);
    assert!(matches!(
        snapshot.project(revision, &model, &cancel),
        Err(AuthoringError::Compiler(_))
    ));
    snapshot
        .project(revision, snapshot.model(), &cancel)
        .unwrap();
}

/// Variant match and scalar text preserve the editable expression and compiled value.
#[test]
fn integration_authoring_variant_match_and_text() {
    let captured = capture(
        r#"neu "1.0"
module pipeline
public variant Outcome { string ready, num failed }
public record Inner { num? item = null }
public record Outer { Inner child = {} }
public Outer implicit = {}
public Outer explicit = { child: { item: null } }
Outcome outcome = { tag: "failed", payload: 9 }
public string result = match outcome {
    ready(message) => message,
    failed(code) => $"café \${literal} code=${text(code)}",
}
"#
        .as_bytes(),
    );
    let cancel = CancellationToken::new();
    let snapshot = editor::open(&captured, &cancel).unwrap();
    let projected = snapshot
        .project(snapshot.revision(), snapshot.model(), &cancel)
        .unwrap();
    let reopened = editor::open(&projected.captured, &cancel).unwrap();
    assert_eq!(snapshot.model(), reopened.model());
    let (_, decoded) = pipeline_from_capture(&projected.captured);
    for (name, kind) in [
        ("implicit", ValueOriginKind::Defaulted),
        ("explicit", ValueOriginKind::ExplicitNull),
    ] {
        use neutral_ir::composition::ValuePathSegment::Field;
        assert!(decoded.ir().origins.iter().any(|origin| {
            origin.binding == symbol(name)
                && origin.path == [Field("child".into()), Field("item".into())]
                && origin.kind == kind
        }));
    }
    assert_eq!(
        value(&decoded, "result"),
        &V::String("café ${literal} code=9".into())
    );
}
