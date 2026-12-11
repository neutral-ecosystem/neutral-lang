// SPDX-License-Identifier: Apache-2.0

//! Headless Editor probe exercising the public authoring and reader boundaries.

use super::*;
use neutral_compiler::authoring::{
    self, AuthoringError, DeclarationKind, DescriptorId, EditAction, ExpressionKind, MappingRole,
    PortKind, PortType, Snapshot,
};
use neutral_ir::{
    composition::{ValueOriginKind, ValuePathSegment},
    expression::SelectorSegment,
    project_interface::ProjectPublicType,
};

/// Applies a selector edit discovered from the authored binding shape.
fn edit_alternative(editor: &Snapshot<'_>, owner: &str, tag: &str) -> authoring::Model {
    let mut model = editor.model().clone();
    let declaration = model
        .declarations
        .iter_mut()
        .find(|declaration| declaration.name == owner)
        .unwrap();
    assert!(
        declaration
            .edit_actions()
            .contains(&EditAction::EditDeclaration)
    );
    let DeclarationKind::Binding { value, .. } = &mut declaration.kind else {
        panic!("expected an authored binding");
    };
    let ExpressionKind::Output { selector, .. } = &mut value.kind else {
        panic!("expected a typed output");
    };
    let segment = selector
        .iter_mut()
        .find(|segment| matches!(segment, SelectorSegment::Alternative(_)))
        .unwrap();
    *segment = SelectorSegment::Alternative(tag.into());
    model
}

/// Checks distinct defaults even when authored values normalize to the same value.
fn assert_origins(project: &ValidatedExpressionProject) {
    for (name, kind) in [
        ("direct", ValueOriginKind::Defaulted),
        ("conditional", ValueOriginKind::Defaulted),
        ("selected_explicit", ValueOriginKind::ExplicitNull),
        ("applied", ValueOriginKind::Defaulted),
        ("matrix__0", ValueOriginKind::Defaulted),
        ("reused", ValueOriginKind::Defaulted),
        ("nested", ValueOriginKind::Defaulted),
        ("nested_explicit", ValueOriginKind::ExplicitNull),
        ("matched", ValueOriginKind::Defaulted),
        ("explicit", ValueOriginKind::ExplicitNull),
    ] {
        assert!(
            project.ir().origins.iter().any(|origin| {
                origin.binding == symbol(name)
                    && origin.path == [ValuePathSegment::Field("count".into())]
                    && origin.kind == kind
            }),
            "missing {kind:?} for {name}"
        );
    }
    for (index, kind) in [
        (0, ValueOriginKind::ExplicitNull),
        (1, ValueOriginKind::Defaulted),
    ] {
        assert!(project.ir().origins.iter().any(|origin| {
            origin.binding == symbol("joined")
                && origin.path
                    == [
                        ValuePathSegment::Element(index),
                        ValuePathSegment::Field("count".into()),
                    ]
                && origin.kind == kind
        }));
    }
}

/// Discovers ports, edits a selector, verifies compiler diagnostics and reopens emitted source.
#[test]
fn integration_editor_discovers_edits_and_reopens_public_contracts() {
    let source = br#"neu "1.0"
module pipeline
use PipelineDomain as domain

public variant Choice {
    domain::Options primary,
    domain::Options secondary,
}
public record Stats {
    num? count = null,
}
public Stats direct = {}
public Stats explicit = { count: null }
public Stats conditional = if 2 + 3 == 5 { {} } else { { count: null } }
public Stats selected_explicit = if 2 + 3 == 6 { {} } else { { count: null } }
public Stats reused = conditional
public template Create(static num axis) -> Stats { {} }
public template Choose(static bool omit) -> Stats {
    if omit { {} } else { { count: null } }
}
public template Nested(static bool omit) -> Stats { instantiate Choose(omit: omit) }
public Stats applied = instantiate Create(axis: 0)
public Stats nested = instantiate Nested(omit: 2 * 3 == 6)
public Stats nested_explicit = instantiate Nested(omit: 2 * 3 == 7)
public variant Result { Stats stats }
public Result wrapped = { tag: "stats", payload: reused }
public Stats matched = match wrapped { stats(item) => item }
public List<Stats> joined = [explicit] ++ [matched]
public expand matrix = Create(axis: n) for(n in [0])
public domain::Operation producer = {}
public string selected = output<string>(ref(producer), Choice, [
    { kind: "alternative", name: "primary" },
    { kind: "field", name: "mode" },
])
"#;
    let captured = capture_with_vocabularies(source, bounds::vocabularies());
    let cancel = CancellationToken::new();
    let snapshot = authoring::open(&captured, &cancel).unwrap();
    let ports: Vec<_> = snapshot
        .overlay()
        .type_ports(DescriptorId::Source {
            module: "pipeline",
            name: "Choice",
        })
        .unwrap()
        .filter(|port| port.kind == PortKind::Alternative)
        .collect();
    let PortType::Resolved(ProjectPublicType::VocabularyNominal {
        identity,
        version,
        name,
    }) = ports[0].ty
    else {
        panic!("expected exact vocabulary ownership");
    };
    let fields = snapshot
        .overlay()
        .catalogue()
        .type_ports(DescriptorId::Vocabulary {
            identity,
            revision: version,
            name,
        })
        .unwrap();
    assert!(fields.into_iter().any(|port| matches!(port.ty, PortType::Resolved(ProjectPublicType::VocabularyNominal { identity, .. }) if identity == "Base")));

    let invalid = edit_alternative(&snapshot, "selected", "missing");
    let Err(AuthoringError::Compiler(diagnostic)) =
        snapshot.project(snapshot.revision(), &invalid, &cancel)
    else {
        panic!("invalid selector must reach the compiler");
    };
    assert_eq!(diagnostic.code, "NEU-EXP-008");

    let edited = edit_alternative(&snapshot, "selected", ports[1].name);
    let projection = snapshot
        .project(snapshot.revision(), &edited, &cancel)
        .unwrap();
    assert!(
        projection
            .mappings
            .iter()
            .any(|mapping| mapping.role == MappingRole::Connection)
    );
    let (_, decoded) = pipeline_from_capture(&projection.captured);
    assert_origins(&decoded);
    let saved = projection.captured.sources()[0].bytes();
    let imported = capture_with_vocabularies(saved, bounds::vocabularies());
    let reopened = authoring::open(&imported, &cancel).unwrap();
    assert_eq!(reopened.model(), &edited);
    let unchanged = reopened
        .project(reopened.revision(), reopened.model(), &cancel)
        .unwrap();
    assert_eq!(
        projection.captured.sources()[0].bytes(),
        unchanged.captured.sources()[0].bytes()
    );
}

/// Matrix substitution retains each composite element's origins even when values compare equal.
#[test]
fn integration_editor_keeps_default_origins_from_matrix_axis_elements() {
    let captured = capture(
        br#"neu "1.0"
module pipeline

public record Item { num? count = null }
public record Row { List<Item> items }
public Row omitted = { items: [{}] }
public Row supplied = { items: [{ count: null }] }
public List<Row> rows = [omitted] ++ [supplied]
public template Keep(static Row row) -> Row { row }
public expand copied = Keep(row: option) for(option in rows) where option == omitted
"#,
    );
    let cancel = CancellationToken::new();
    let snapshot = authoring::open(&captured, &cancel).unwrap();
    let projection = snapshot
        .project(snapshot.revision(), snapshot.model(), &cancel)
        .unwrap();
    let (_, decoded) = pipeline_from_capture(&projection.captured);
    assert_eq!(value(&decoded, "copied__0"), value(&decoded, "copied__1"));
    let path = [
        ValuePathSegment::Field("items".into()),
        ValuePathSegment::Element(0),
        ValuePathSegment::Field("count".into()),
    ];
    for (name, kind) in [
        ("copied__0", ValueOriginKind::Defaulted),
        ("copied__1", ValueOriginKind::ExplicitNull),
    ] {
        let origin = decoded
            .ir()
            .origins
            .iter()
            .find(|origin| origin.binding == symbol(name) && origin.path == path)
            .unwrap();
        assert_eq!(origin.kind, kind, "{name}");
    }
}
