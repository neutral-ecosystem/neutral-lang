// SPDX-License-Identifier: Apache-2.0

//! Public materialized value contracts and definition fingerprint invariants.

use neutral_core::VocabularyContentDigest;
use neutral_ir::{
    Declaration, DeclarationFingerprint, ElementId, ExactNumber, IdentityReference,
    LogicalModuleIdentity, LogicalValue as Value, ModuleSymbolIdentity, NominalTypeIdentity,
    RecordFieldSchema, RecordTypeDefinition, RecordValue, RecordValueField, ResolvedType as Type,
    VocabularyContract, VocabularyFieldContract, VocabularyIdentity, VocabularyRecordValue,
    VocabularyTypeContract, VocabularyTypeIdentity,
};

fn symbol(module: &str, name: &str) -> ModuleSymbolIdentity {
    ModuleSymbolIdentity::new(LogicalModuleIdentity::new("1.0", module), name)
}

#[test]
fn nominal_compatibility_requires_exact_owner_and_reference_target_type() {
    let owner = symbol("m", "Item");
    let nominal = NominalTypeIdentity::new(owner.module().clone(), "Item");
    let ty = Type::Record(nominal.clone());
    let other = Type::Record(NominalTypeIdentity::new(
        LogicalModuleIdentity::new("1.0", "other"),
        "Item",
    ));
    let value = Value::Record(RecordValue::new(nominal, vec![]));
    assert!(ty.accepts_value(&value));
    assert!(!other.accepts_value(&value));

    let vocab_ty = VocabularyTypeIdentity::new("ui", "Item");
    let vocab_record =
        Value::VocabularyRecord(VocabularyRecordValue::new(vocab_ty.clone(), vec![]));
    assert!(Type::VocabularyRecord(vocab_ty).accepts_value(&vocab_record));
    assert!(
        !Type::VocabularyRecord(VocabularyTypeIdentity::new("other", "Item"))
            .accepts_value(&vocab_record)
    );
    assert!(!ty.accepts_value(&vocab_record));

    let target = ElementId::new(9);
    let reference = IdentityReference::new(target, owner.clone(), ty.clone());
    assert_eq!(reference.target_element_id(), target);
    assert_eq!(reference.target_symbol_identity(), &owner);
    assert_eq!(reference.target_type(), &ty);
    let value = Value::Reference(reference);
    assert!(Type::reference(ty.clone()).accepts_value(&value));
    assert!(!Type::reference(other).accepts_value(&value));
    assert!(!Type::reference(Type::nullable(ty)).accepts_value(&value));
}

#[test]
fn reader_display_escapes_control_text_and_preserves_nested_values() {
    let text = Value::String("\"\\\n\r\t\0\u{1b}é".into());
    assert_eq!(text.to_string(), r#""\"\\\n\r\t\0\u{1b}é""#);
    let name = symbol("m", "Item");
    let record = Value::Record(RecordValue::new(
        NominalTypeIdentity::new(name.module().clone(), "Item"),
        vec![
            RecordValueField::new("active", Value::Boolean(false)),
            RecordValueField::new(
                "target",
                Value::Reference(IdentityReference::new(ElementId::new(9), name, Type::Bool)),
            ),
        ],
    ));
    let fields = vec![
        RecordValueField::new("record", record),
        RecordValueField::new(
            "values",
            Value::List(vec![
                Value::Null,
                Value::Number(ExactNumber::from_source("12.0", 16, 16).unwrap()),
            ]),
        ),
    ];
    let vocabulary = Value::VocabularyRecord(VocabularyRecordValue::new(
        VocabularyTypeIdentity::new("ui", "Item"),
        fields,
    ));
    assert_eq!(
        vocabulary.to_string(),
        "{record: {active: false, target: ref(#9)}, values: [null, 12/1]}"
    );
    assert_eq!(
        Type::nullable(Type::list(Type::reference(Type::VocabularyRecord(
            VocabularyTypeIdentity::new("ui", "Item")
        ))))
        .to_string(),
        "List<Ref<ui::Item>>?"
    );
}

#[test]
fn definition_fingerprints_preserve_list_order_and_ignore_reference_relabelling() {
    let ty = Type::list(Type::reference(Type::Bool));
    let reference = |id, name| {
        Value::Reference(IdentityReference::new(
            ElementId::new(id),
            symbol("m", name),
            Type::Bool,
        ))
    };
    let binding = |values| DeclarationFingerprint::for_binding(&ty, &Value::List(values)).unwrap();
    let original = binding(vec![reference(3, "a"), reference(5, "b")]);
    assert_eq!(
        original,
        binding(vec![reference(19, "a"), reference(21, "b")])
    );
    assert_ne!(
        original,
        binding(vec![reference(5, "b"), reference(3, "a")])
    );
    assert_ne!(
        original,
        binding(vec![reference(3, "a"), reference(5, "c")])
    );
    assert_eq!(
        DeclarationFingerprint::from_digest(original.digest()),
        original
    );
}

#[test]
fn declaration_contracts_distinguish_required_nullable_and_closed_defaults() {
    let ty = Type::nullable(Type::String);
    let required = RecordFieldSchema::new("label", ty.clone());
    let default = required.clone().with_default(Value::Null);
    let required_digest =
        DeclarationFingerprint::for_record(std::slice::from_ref(&required)).unwrap();
    let default_digest =
        DeclarationFingerprint::for_record(std::slice::from_ref(&default)).unwrap();
    assert_ne!(required_digest, default_digest);
    assert!(required.is_required());
    assert_eq!(required.default_value(), None);
    assert!(!default.is_required());
    assert_eq!(default.default_value(), Some(&Value::Null));
    assert_eq!(default.resolved_type(), &ty);

    let owner = symbol("m", "Item");
    let nominal = NominalTypeIdentity::new(owner.module().clone(), "Item");
    let record_id = ElementId::new(6);
    let schema = RecordTypeDefinition::new(
        record_id,
        owner.clone(),
        default_digest,
        nominal.clone(),
        vec![default.clone()],
    );
    assert_eq!(schema.name(), "Item");
    assert_eq!(schema.element_id(), record_id);
    assert_eq!(schema.symbol_identity(), &owner);
    assert_eq!(schema.nominal_identity(), &nominal);
    assert_eq!(schema.fingerprint(), default_digest);
    assert_eq!(schema.fields(), &[default]);

    let binding_id = ElementId::new(9);
    let binding_owner = symbol("m", "item");
    let binding_type = Type::Record(nominal.clone());
    let value = Value::Record(RecordValue::new(
        nominal,
        vec![RecordValueField::new("label", Value::Null)],
    ));
    let fingerprint = DeclarationFingerprint::for_binding(&binding_type, &value).unwrap();
    let declaration = Declaration::new(
        binding_id,
        binding_owner.clone(),
        fingerprint,
        "item",
        binding_type.clone(),
        value.clone(),
    );
    assert_eq!(declaration.element_id(), binding_id);
    assert_eq!(declaration.symbol_identity(), &binding_owner);
    assert_eq!(declaration.name(), "item");
    assert_eq!(declaration.resolved_type(), &binding_type);
    assert_eq!(declaration.value(), &value);
    assert_eq!(declaration.fingerprint(), fingerprint);
}

#[test]
fn vocabulary_contract_separates_capture_equality_from_logical_equivalence() {
    let widget = VocabularyTypeIdentity::new("ui", "Widget");
    let bundle = |version, schema, encoding: &str, features, default| {
        VocabularyContract::new(
            VocabularyIdentity::new(
                "ui",
                version,
                schema,
                encoding,
                VocabularyContentDigest::from_bytes(encoding.as_bytes()),
                features,
            ),
            vec![VocabularyTypeContract::new(
                widget.clone(),
                vec![VocabularyFieldContract::new(
                    "enabled",
                    Type::Bool,
                    Some(Value::Boolean(default)),
                )],
            )],
        )
    };
    let features = || vec!["feature".into()];
    let first = bundle("1.0.0", "schema", "encoding-a", features(), true);
    let recaptured = bundle("1.0.0", "schema", "encoding-b", features(), true);
    assert_ne!(first, recaptured);
    assert!(first.logically_equivalent(&recaptured));
    for changed in [
        bundle("2.0.0", "schema", "encoding-a", features(), true),
        bundle("1.0.0", "schema-b", "encoding-a", features(), true),
        bundle("1.0.0", "schema", "encoding-a", vec![], true),
        bundle("1.0.0", "schema", "encoding-a", features(), false),
    ] {
        assert!(!first.logically_equivalent(&changed));
    }

    assert_eq!(first.identity().identity(), "ui");
    let contract = first.type_by_name("Widget").unwrap();
    assert_eq!(first.types(), std::slice::from_ref(contract));
    assert_eq!(contract.identity(), &widget);
    assert_eq!(first.type_by_name("widget"), None);
    let field = &contract.fields()[0];
    assert_eq!(field.name(), "enabled");
    assert_eq!(field.resolved_type(), &Type::Bool);
    assert_eq!(field.default_value(), Some(&Value::Boolean(true)));

    let ty = Type::VocabularyRecord(widget.clone());
    let fingerprint = |default| {
        DeclarationFingerprint::for_binding(
            &ty,
            &Value::VocabularyRecord(VocabularyRecordValue::new(
                widget.clone(),
                vec![RecordValueField::new("enabled", Value::Boolean(default))],
            )),
        )
        .unwrap()
    };
    assert_ne!(fingerprint(true), fingerprint(false));
}
