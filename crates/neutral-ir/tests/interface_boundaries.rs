// SPDX-License-Identifier: Apache-2.0

//! Public-interface framing boundaries and inert exact location values.

use neutral_core::{CoreError, SemanticDigest, profile::V1_SOURCE_PROFILE};
use neutral_ir::{
    ExactNumber, LogicalModuleIdentity, LogicalValue, ModuleSymbolIdentity, ResolvedType,
    project_interface::{
        MAX_PROJECT_INTERFACE_TYPE_DEPTH, ProjectInterface, ProjectLocationValue,
        ProjectPublicEdge, ProjectPublicEdgeKind, ProjectPublicExport, ProjectPublicField,
        ProjectPublicSignature, ProjectPublicType, ProjectPublicVocabulary,
    },
};

#[test]
/// Exact decoded location text remains inert and URL/path values remain distinct.
fn location_text_preserves_non_normalized_payload_and_nominal_kind() {
    let text = "../folder/./file?query=é";
    let url = ProjectLocationValue::Url(text.into());
    let path = ProjectLocationValue::Path(text.into());
    assert_eq!(url.text(), text);
    assert_eq!(path.text(), text);
    assert_ne!(url, path);
}

#[test]
fn public_record_signature_locks_types_revision_and_edge_roles() {
    use ProjectPublicEdgeKind as Edge;
    use ProjectPublicType as Type;

    let target = ModuleSymbolIdentity::new(
        LogicalModuleIdentity::new(V1_SOURCE_PROFILE, "geometry"),
        "Item",
    );
    let owner = ModuleSymbolIdentity::new(
        LogicalModuleIdentity::new(V1_SOURCE_PROFILE, "model"),
        "Point",
    );
    let signature = ProjectPublicSignature::Record(vec![
        ProjectPublicField::new("active", Type::Bool),
        ProjectPublicField::new("label", Type::Nullable(Box::new(Type::String))),
        ProjectPublicField::new("location", Type::Path),
        ProjectPublicField::new("score", Type::Num),
        ProjectPublicField::new("target", Type::Ref(Box::new(Type::Nominal(target.clone())))),
        ProjectPublicField::new("urls", Type::List(Box::new(Type::Url))),
        ProjectPublicField::new(
            "widget",
            Type::VocabularyNominal {
                identity: "ui".into(),
                version: "2.1.0".into(),
                name: "Widget".into(),
            },
        ),
    ]);
    let edges: Vec<_> = [
        Edge::Type,
        Edge::ReferenceType,
        Edge::Value,
        Edge::Reference,
    ]
    .into_iter()
    .map(|kind| ProjectPublicEdge::new(owner.clone(), target.clone(), kind))
    .collect();
    let snapshot = ProjectInterface::with_vocabularies(
        vec![ProjectPublicVocabulary::new(
            "ui",
            "2.1.0",
            vec!["Widget".into()],
        )],
        vec![
            ProjectPublicExport::new(target.clone(), ProjectPublicSignature::Record(vec![])),
            ProjectPublicExport::new(owner.clone(), signature.clone()),
        ],
        edges.clone(),
    )
    .unwrap();

    // Independent SHA-256 vector over the frozen NHT-v1 signature transcript.
    assert_eq!(
        snapshot.fingerprint().to_string(),
        "5b1c931d66720ab411173bae47bbe2832dfeb56627347f7c85a5c2d447a8ac21"
    );
    let vocabulary = &snapshot.vocabularies()[0];
    assert_eq!(vocabulary.identity(), "ui");
    assert_eq!(vocabulary.version(), "2.1.0");
    assert_eq!(vocabulary.public_types(), ["Widget"]);
    assert_eq!(snapshot.exports()[1].identity(), &owner);
    assert_eq!(snapshot.exports()[1].signature(), &signature);
    let ProjectPublicSignature::Record(fields) = &signature else {
        unreachable!()
    };
    assert_eq!(fields[2].name(), "location");
    assert_eq!(fields[2].ty(), &Type::Path);
    assert_eq!(snapshot.edges()[1].from(), &owner);
    assert_eq!(snapshot.edges()[1].to(), &target);
    assert_eq!(snapshot.edges()[1].kind(), Edge::ReferenceType);

    let claimed = SemanticDigest::from_raw_bytes([7; 32]);
    let raw = ProjectInterface::from_parts_with_vocabularies(
        snapshot.vocabularies().to_vec(),
        snapshot.exports().to_vec(),
        edges.clone(),
        claimed,
    );
    assert_eq!(raw.fingerprint(), claimed);
    assert_eq!(raw.recompute_fingerprint(), Ok(snapshot.fingerprint()));

    let no_vocabulary = ProjectInterface::from_parts(snapshot.exports().to_vec(), edges, claimed);
    assert_eq!(no_vocabulary.vocabularies(), []);
    assert_ne!(
        no_vocabulary.recompute_fingerprint().unwrap(),
        snapshot.fingerprint()
    );
}

#[test]
/// Nullable list validation still enforces the exact type of every materialized item.
fn nullable_lists_preserve_element_contracts_instead_of_accepting_any_payload() {
    let list = ResolvedType::List(Box::new(ResolvedType::Num));
    let nullable = ResolvedType::Nullable(Box::new(list.clone()));
    assert!(nullable.is_nullable());
    assert_eq!(nullable.nullable_inner(), Some(&list));
    assert!(!list.is_nullable());
    assert_eq!(list.nullable_inner(), None);
    assert!(nullable.accepts_value(&LogicalValue::Null));
    assert!(!list.accepts_value(&LogicalValue::Null));
    let number = LogicalValue::Number(ExactNumber::from_source("1", 4096, 4096).unwrap());
    assert!(nullable.accepts_value(&LogicalValue::List(vec![number.clone()])));
    assert!(!nullable.accepts_value(&LogicalValue::List(vec![
        number,
        LogicalValue::Boolean(true)
    ])));
    assert!(!nullable.accepts_value(&LogicalValue::Boolean(false)));
}

#[test]
/// Type framing accepts the frozen depth exactly and rejects its immediate successor.
fn interface_type_depth_rejects_one_over_without_a_fingerprint() {
    let mut ty = ProjectPublicType::Num;
    let symbol = ModuleSymbolIdentity::new(
        LogicalModuleIdentity::new(V1_SOURCE_PROFILE, "example"),
        "value",
    );
    for depth in 0..=MAX_PROJECT_INTERFACE_TYPE_DEPTH + 1 {
        let result = ProjectInterface::with_computed_fingerprint(
            vec![ProjectPublicExport::new(
                symbol.clone(),
                ProjectPublicSignature::Binding(ty.clone()),
            )],
            vec![],
        );
        if depth <= MAX_PROJECT_INTERFACE_TYPE_DEPTH {
            assert!(result.is_ok(), "depth {depth}");
        } else {
            assert_eq!(result.unwrap_err(), CoreError::TranscriptLengthExceeded);
        }
        ty = ProjectPublicType::List(Box::new(ty));
    }
}
