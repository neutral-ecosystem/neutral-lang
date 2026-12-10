// SPDX-License-Identifier: Apache-2.0

//! Shared bounded codec limits and safe error contracts.

use super::*;
use crate::{
    cbor::CborWriter,
    contracts::{read_origin, read_value, write_origin, write_value},
    decoder::parse_section,
};
use neutral_core::{ByteSpan, CancellationToken, StructuralLimits};
use neutral_ir::expression::{profile::ExpressionLimits, templates::ExpansionLimits};
use neutral_ir::{
    LogicalModuleIdentity, ModuleSymbolIdentity,
    composition::{
        ClosedValue, CompositionValue, ValueOriginKind, ValuePathSegment,
        project::{CompositionAttribution, CompositionOrigin},
    },
};
use neutral_reader::SemanticLimits;
use neutral_vocabulary::{VocabularyLimits, composition::CompositionLimits};

fn semantic_limits() -> SemanticLimits {
    SemanticLimits {
        project: hard_project_limits(),
        composition: CompositionLimits::from_vocabulary(VocabularyLimits::from_structural(
            StructuralLimits::new(1_048_576, 64).unwrap(),
        )),
        expression: ExpressionLimits::hard(),
        expansion: ExpansionLimits::hard(),
    }
}

#[test]
fn decoder_limit_contract_applies_every_host_ceiling() {
    let limits = DecodeLimits::hard()
        .with_artifact_bytes(70)
        .with_section_bytes(60)
        .with_nesting_depth(50)
        .with_container_items(40)
        .with_text_bytes(30)
        .with_byte_string_bytes(20)
        .with_traversal_nodes(10);
    assert_eq!(limits.maximum_artifact_bytes(), 70);
    assert_eq!(limits.maximum_section_bytes(), 60);
    assert_eq!(limits.maximum_nesting_depth(), 50);
    assert_eq!(limits.maximum_container_items(), 40);
    assert_eq!(limits.maximum_text_bytes(), 30);
    assert_eq!(limits.maximum_byte_string_bytes(), 20);
    assert_eq!(limits.maximum_traversal_nodes(), 10);
    assert_eq!(
        DecodeLimits::hard()
            .with_artifact_bytes(usize::MAX)
            .maximum_artifact_bytes(),
        constants::MAXIMUM_ARTIFACT_BYTES
    );
}

#[test]
fn decoder_error_contract_exposes_safe_diagnostics() {
    let error = expression::decode_expression_project(
        b"",
        DecodeLimits::hard(),
        semantic_limits(),
        &CancellationToken::new(),
    )
    .expect_err("empty artifact must fail");
    assert_eq!(error.class(), DecodeErrorClass::MalformedFrame);
    assert_eq!(error.code(), DecodeErrorClass::MalformedFrame.code());
    assert_eq!(error.offset(), None);
}

#[test]
fn decoder_rejects_historical_project_magic_without_fallback() {
    for bytes in [b"NEUPR\r\n\x1a".as_slice(), b"NEUP2\r\n\x1a".as_slice()] {
        let error = expression::decode_expression_project(
            bytes,
            DecodeLimits::hard(),
            semantic_limits(),
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert_eq!(error.class(), DecodeErrorClass::MalformedFrame);
    }
}

#[test]
fn origin_codec_preserves_omission_and_vocabulary_default_evidence() {
    let binding = ModuleSymbolIdentity::new(LogicalModuleIdentity::new("1.0", "m"), "settings");
    let vocabulary_default = |span| CompositionOrigin {
        binding: binding.clone(),
        path: vec![
            ValuePathSegment::Field("points".into()),
            ValuePathSegment::Element(1),
            ValuePathSegment::Payload,
        ],
        kind: ValueOriginKind::Defaulted,
        attribution: Some(CompositionAttribution::Vocabulary {
            identity: "geometry".into(),
            version: "2.0.0".into(),
            type_name: "Point".into(),
            field_name: "units".into(),
            span,
        }),
    };
    for origin in [
        vocabulary_default(None),
        vocabulary_default(Some(ByteSpan::new(8, 13).unwrap())),
        CompositionOrigin {
            binding: binding.clone(),
            path: vec![ValuePathSegment::Field("comment".into())],
            kind: ValueOriginKind::OmittedOptional,
            attribution: None,
        },
    ] {
        let mut writer = CborWriter::new();
        write_origin(&mut writer, &origin).unwrap();
        let bytes = writer.finish().unwrap();
        let decoded =
            parse_section(&bytes, 0, DecodeLimits::hard(), &CancellationToken::new()).unwrap();
        assert_eq!(read_origin(&decoded).unwrap(), origin);
    }
}

#[test]
fn closed_value_codec_distinguishes_omission_null_and_references() {
    let record = ClosedValue::Record(vec![
        ("absent".into(), None),
        ("explicit".into(), Some(ClosedValue::Null)),
    ]);
    let mut writer = CborWriter::new();
    write_value(&mut writer, &record, 0).unwrap();
    let bytes = writer.finish().unwrap();
    // Literal CBOR guards against encoder and decoder changing the same tag together.
    assert_eq!(
        bytes,
        b"\x82\x66record\x82\x82\x66absent\x81\x67omitted\x82\x68explicit\x81\x64null"
    );
    let cancel = CancellationToken::new();
    let decoded = parse_section(&bytes, 0, DecodeLimits::hard(), &cancel).unwrap();
    assert_eq!(read_value(&decoded, 0).unwrap(), record);

    let target = ModuleSymbolIdentity::new(LogicalModuleIdentity::new("1.0", "m"), "value");
    let mut writer = CborWriter::new();
    write_value(&mut writer, &CompositionValue::Reference(target.clone()), 0).unwrap();
    let bytes = writer.finish().unwrap();
    let decoded = parse_section(&bytes, 0, DecodeLimits::hard(), &cancel).unwrap();
    assert_eq!(
        read_value(&decoded, 0).unwrap(),
        CompositionValue::Reference(target)
    );
    assert_eq!(
        read_value::<neutral_ir::composition::ClosedReference>(&decoded, 0)
            .unwrap_err()
            .class(),
        DecodeErrorClass::InvalidEncodedSchema
    );
}
