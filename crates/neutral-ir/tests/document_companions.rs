// SPDX-License-Identifier: Apache-2.0

//! Contracts for the public document companion records.

use neutral_core::{ByteSpan, SourceContentDigest, StructuralLimits, VocabularyContentDigest};
use neutral_ir::{
    AcceptancePartition, DerivationManifest, ElementId, FieldProvenanceRecord,
    LOGICAL_IR_SCHEMA_VERSION, Normalization, PROVENANCE_VERSION, ProvenanceRecord,
    ReferenceProvenanceRecord, ResourceFacts, ReuseProvenanceRecord, SOURCE_MAP_VERSION, SourceMap,
    SourceMapEntry, ValueOrigin, VocabularyIdentity,
};

#[test]
fn derivation_keeps_captured_policy_separate_from_observed_facts() {
    let limits = StructuralLimits::new(2048, 7)
        .unwrap()
        .with_string_bytes(100)
        .unwrap()
        .with_numeric_digits(11)
        .unwrap()
        .with_numeric_scale(12)
        .unwrap()
        .with_declarations(13)
        .unwrap()
        .with_record_fields(14)
        .unwrap()
        .with_nesting_depth(15)
        .unwrap()
        .with_list_items(16)
        .unwrap()
        .with_traversal_nodes(17)
        .unwrap();
    let digest = SourceContentDigest::from_bytes(b"module m");
    let manifest = DerivationManifest::new(
        "0.1.0",
        digest,
        AcceptancePartition::from_limits(limits),
        ResourceFacts::new(8, 2, 1, 3),
    );
    assert_eq!(manifest.meaning().source_digest(), digest);
    assert_eq!(manifest.language_behavior_version(), "0.1.0");
    assert_eq!(
        manifest.logical_ir_schema_version(),
        LOGICAL_IR_SCHEMA_VERSION
    );
    assert_eq!(manifest.source_map_version(), SOURCE_MAP_VERSION);
    assert_eq!(manifest.provenance_version(), PROVENANCE_VERSION);
    assert!(manifest.diagnostics().safe_bounded_output());
    assert_eq!(manifest.vocabulary(), None);

    let policy = manifest.acceptance();
    assert_eq!(policy.source_byte_limit(), 2048);
    assert_eq!(policy.diagnostic_limit(), 7);
    assert_eq!(policy.string_byte_limit(), 100);
    assert_eq!(policy.numeric_digit_limit(), 11);
    assert_eq!(policy.numeric_scale_limit(), 12);
    assert_eq!(policy.declaration_limit(), 13);
    assert_eq!(policy.record_field_limit(), 14);
    assert_eq!(policy.nesting_depth_limit(), 15);
    assert_eq!(policy.list_item_limit(), 16);
    assert_eq!(policy.traversal_node_limit(), 17);

    let vocabulary = VocabularyIdentity::new(
        "ui",
        "1.2.0",
        "schema",
        "encoding",
        VocabularyContentDigest::from_bytes(b"captured vocabulary"),
        vec!["feature".into()],
    );
    let manifest = manifest.with_vocabulary(vocabulary.clone());
    assert_eq!(manifest.vocabulary(), Some(&vocabulary));
    assert_eq!(manifest.acceptance(), policy);
    assert_eq!(manifest.meaning().source_digest(), digest);
    let facts = manifest.resource_facts();
    assert_eq!(facts.source_bytes(), 8);
    assert_eq!(facts.declarations(), 2);
    assert_eq!(facts.diagnostics(), 1);
    assert_eq!(facts.decoded_string_bytes(), 3);
}

#[test]
fn source_map_uses_original_byte_coordinates_and_element_lookup() {
    let source = "module m\nstring value = \"é\"";
    let span = |start, end| ByteSpan::new(start, end).unwrap();
    let element = ElementId::new(4);
    let first = SourceMapEntry::new(
        element,
        span(9, 28),
        span(9, 15),
        span(16, 21),
        span(24, 28),
    );
    let duplicate = SourceMapEntry::new(
        element,
        span(30, 40),
        span(30, 31),
        span(32, 33),
        span(34, 40),
    );
    let digest = SourceContentDigest::from_bytes(source.as_bytes());
    let map = SourceMap::new(
        digest,
        source.len() as u64,
        span(0, 8),
        vec![first, duplicate],
    );

    assert_eq!(map.source_digest(), digest);
    assert_eq!(map.source_byte_length(), 28);
    assert_eq!(map.module_span(), span(0, 8));
    // Raw maps preserve supplied order; duplicate validation is owned by consumers.
    assert_eq!(map.entries(), &[first, duplicate]);
    assert_eq!(map.entry(element), Some(&first));
    assert_eq!(map.entry(ElementId::new(5)), None);
    assert_eq!(first.element_id(), element);
    assert_eq!(first.declaration_span(), span(9, 28));
    assert_eq!(first.type_span(), span(9, 15));
    assert_eq!(first.name_span(), span(16, 21));
    assert_eq!(first.value_span(), span(24, 28));
    assert_eq!(&source[24..28], "\"é\"");
}

#[test]
fn provenance_keeps_occurrence_paths_and_edge_endpoints_distinct() {
    let owner = ElementId::new(3);
    let copied_from = ElementId::new(5);
    let ref_target = ElementId::new(8);
    let record = ProvenanceRecord::new(
        owner,
        ValueOrigin::IdentityReference,
        Normalization::IdentityReferenceResolution,
    );
    assert_eq!(record.element_id(), owner);
    assert_eq!(record.origin(), ValueOrigin::IdentityReference);
    assert_eq!(
        record.normalization(),
        Normalization::IdentityReferenceResolution
    );

    let field = FieldProvenanceRecord::new(
        owner,
        vec!["settings".into()],
        ValueOrigin::UserRecordDefault,
    );
    let reuse = ReuseProvenanceRecord::new(owner, vec!["settings".into(), "0".into()], copied_from);
    let reference = ReferenceProvenanceRecord::new(owner, vec!["target".into()], ref_target);
    assert_eq!(field.element_id(), owner);
    assert_eq!(field.field_path(), ["settings"]);
    assert_eq!(field.origin(), ValueOrigin::UserRecordDefault);
    assert_eq!(reuse.element_id(), owner);
    assert_eq!(reuse.value_path(), ["settings", "0"]);
    assert_eq!(reuse.source_element_id(), copied_from);
    assert_eq!(reference.element_id(), owner);
    assert_eq!(reference.value_path(), ["target"]);
    assert_eq!(reference.target_element_id(), ref_target);
}

#[test]
fn provenance_category_spellings_are_stable() {
    use Normalization as N;
    use ValueOrigin as O;

    assert_eq!(
        [
            O::ExplicitSource,
            O::OrdinaryReuse,
            O::IdentityReference,
            O::ExplicitRecordField,
            O::UserRecordDefault,
            O::VocabularyDefault
        ]
        .map(O::as_str),
        [
            "explicit-source",
            "ordinary-reuse",
            "identity-reference",
            "explicit-record-field",
            "user-record-default",
            "vocabulary-default"
        ]
    );
    assert_eq!(
        [
            N::ExactNumberCanonicalization,
            N::StringEscapeDecoding,
            N::BooleanIdentity,
            N::NullIdentity,
            N::RecordContextualization,
            N::ListContextualization,
            N::ImmutableValueReuse,
            N::IdentityReferenceResolution
        ]
        .map(N::as_str),
        [
            "exact-number",
            "string-escape",
            "boolean-identity",
            "null-identity",
            "record-context",
            "list-context",
            "immutable-reuse",
            "identity-reference"
        ]
    );
}
