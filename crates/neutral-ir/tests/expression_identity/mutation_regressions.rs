// SPDX-License-Identifier: Apache-2.0

//! Raw identity boundary regressions for independently varied malformed and private data.

use super::*;
use neutral_ir::composition::{CompositionAlternative, CompositionBundle, CompositionDefinition};

fn logical(ir: &ExpressionProjectIr) -> Result<Vec<u8>, IdentityError> {
    canonical_expression_project(ir, LIMITS, &CancellationToken::new())
        .map(|transcript| transcript.bytes().to_vec())
}

#[test]
fn identity_rejects_each_invalid_schema_module_and_symbol_component() {
    for case in 0..8 {
        let mut ir = project(false);
        match case {
            0 => ir.schema.clear(),
            1 => ir.modules.clear(),
            2 => ir.modules[0].identity = LogicalModuleIdentity::new("unsupported", "example"),
            3 => ir.modules[0].identity = LogicalModuleIdentity::new("1.0", ""),
            4 => {
                ir.declarations[0].identity = ModuleSymbolIdentity::new(
                    LogicalModuleIdentity::new("unsupported", "example"),
                    "count",
                );
            }
            5 => {
                ir.declarations[0].identity =
                    ModuleSymbolIdentity::new(LogicalModuleIdentity::new("1.0", ""), "count");
            }
            6 => ir.declarations[0].identity = symbol(""),
            _ => ir.semantic_profiles.decimal.clear(),
        }
        assert_eq!(
            logical(&ir),
            Err(IdentityError::InvalidInput),
            "case {case}"
        );
    }
}

#[test]
fn private_vocabulary_contracts_affect_complete_identity_and_are_redacted_from_interface() {
    use neutral_core::VocabularyContentDigest;
    use neutral_ir::VocabularyIdentity;
    let mut ir = project(false);
    ir.vocabularies.push(CompositionBundle {
        identity: VocabularyIdentity::new(
            "Domain",
            "1.0.0",
            "schema",
            "encoding",
            VocabularyContentDigest::from_bytes(b"fixture"),
            vec![],
        ),
        dependencies: vec![],
        definitions: vec![CompositionDefinition {
            name: "Private".into(),
            public: false,
            body: CompositionBody::Record(vec![]),
        }],
    });
    let before = logical(&ir).unwrap();
    let public = expression_interface(&ir, LIMITS, &CancellationToken::new()).unwrap();
    ir.vocabularies[0].definitions[0].body =
        CompositionBody::Variant(vec![CompositionAlternative {
            tag: "ready".into(),
            ty: T::Bool,
        }]);
    assert_ne!(logical(&ir).unwrap(), before);
    assert_eq!(
        expression_interface(&ir, LIMITS, &CancellationToken::new()).unwrap(),
        public
    );
    ir.vocabularies[0].definitions[0].public = true;
    assert_ne!(
        expression_interface(&ir, LIMITS, &CancellationToken::new()).unwrap(),
        public
    );
}

#[test]
fn identity_rejects_empty_variants_and_empty_tags_independently() {
    for alternatives in [
        vec![],
        vec![CompositionAlternative {
            tag: String::new(),
            ty: T::Bool,
        }],
    ] {
        let mut ir = project(false);
        ir.declarations[0].signature = S::Definition(CompositionBody::Variant(alternatives));
        ir.declarations[0].body = None;
        assert_eq!(logical(&ir), Err(IdentityError::InvalidInput));
    }
}

#[test]
fn identity_checks_reference_and_nullable_wrapper_shapes() {
    for ty in [
        T::Ref(Box::new(T::Num)),
        T::Nullable(Box::new(T::Nullable(Box::new(T::Num)))),
    ] {
        let mut ir = project(false);
        ir.declarations[0].signature = S::Binding(ty);
        assert_eq!(logical(&ir), Err(IdentityError::InvalidInput));
    }
}

#[test]
fn nested_wrapper_validation_rejects_invalid_inner_shapes_before_framing() {
    for inner in [
        T::Ref(Box::new(T::Num)),
        T::Nullable(Box::new(T::Nullable(Box::new(T::Num)))),
    ] {
        let mut ir = project(false);
        ir.declarations[0].signature = S::Binding(T::List(Box::new(inner)));
        assert_eq!(logical(&ir), Err(IdentityError::InvalidInput));
    }
    let mut ty = T::Ref(Box::new(T::Num));
    for _ in 0..=neutral_ir::project::PROJECT_MAX_DEPTH {
        ty = T::List(Box::new(ty));
    }
    let mut ir = project(false);
    ir.declarations[0].signature = S::Binding(ty);
    assert_eq!(logical(&ir), Err(IdentityError::Limit));
}

#[test]
fn identity_tree_and_selector_depth_accept_exact_limits() {
    use neutral_ir::expression::profile::{MAX_DEPTH, MAX_SELECTOR_SEGMENTS};
    for wrappers in [MAX_DEPTH - 1, MAX_DEPTH] {
        let mut expression = numeric("1");
        for _ in 0..wrappers {
            expression = Expression {
                ty: T::Num,
                node: N::Unary {
                    operator: UnaryOperator::Negate,
                    operand: Box::new(expression),
                },
            };
        }
        let mut ir = project(false);
        ir.declarations[2].body = Some(ExpressionBody::Expression(expression));
        let actual = logical(&ir);
        if wrappers == MAX_DEPTH - 1 {
            assert!(actual.is_ok());
        } else {
            assert_eq!(actual, Err(IdentityError::Limit));
        }
    }
    for count in [MAX_SELECTOR_SEGMENTS, MAX_SELECTOR_SEGMENTS + 1] {
        let mut ir = project(false);
        ir.declarations[2].body = Some(ExpressionBody::Expression(Expression {
            ty: T::Num,
            node: N::Output {
                target: symbol("count"),
                result_type: T::Nominal(symbol("Result")),
                selector: (0..count).map(|_| SelectorSegment::Index(0)).collect(),
            },
        }));
        let actual = logical(&ir);
        if count == MAX_SELECTOR_SEGMENTS {
            assert!(actual.is_ok());
        } else {
            assert_eq!(actual, Err(IdentityError::Limit));
        }
    }
}

#[test]
fn oversized_comparison_keys_fail_before_noncanonical_order_is_compared() {
    for in_default in [false, true] {
        let mut ir = project(false);
        if in_default {
            ir.declarations[0].signature =
                S::Definition(CompositionBody::Record(vec![CompositionField {
                    name: "field".into(),
                    ty: T::String,
                    presence: FieldPresence::Defaulted,
                    restrictions: FieldRestrictions::default(),
                    default: Some(neutral_ir::composition::ClosedValue::String(
                        "x".repeat(2048),
                    )),
                }]));
            ir.declarations[0].body = None;
        } else {
            ir.declarations[0].body = Some(ExpressionBody::Value(V::String("x".repeat(2048))));
        }
        // Ordering fails only after preflight has bounded every inspected key.
        ir.declarations.swap(1, 2);
        let result = canonical_expression_project(
            &ir,
            IdentityLimits {
                bytes: 1024,
                nodes: LIMITS.nodes,
            },
            &CancellationToken::new(),
        );
        assert_eq!(result, Err(IdentityError::Limit));
    }
}

#[test]
fn identity_type_and_value_depth_accept_the_boundary_and_reject_one_more() {
    use neutral_ir::project::PROJECT_MAX_DEPTH;
    for wrappers in [PROJECT_MAX_DEPTH, PROJECT_MAX_DEPTH + 1] {
        let mut ty = T::Bool;
        let mut value = V::Bool(true);
        for _ in 0..wrappers {
            ty = T::List(Box::new(ty));
            value = V::List(vec![value]);
        }
        for signature_only in [false, true] {
            let mut ir = project(false);
            ir.declarations[0].signature =
                S::Binding(if signature_only { ty.clone() } else { T::Bool });
            ir.declarations[0].body = Some(if signature_only {
                ExpressionBody::Input
            } else {
                ExpressionBody::Value(value.clone())
            });
            let actual = logical(&ir);
            if wrappers == PROJECT_MAX_DEPTH {
                assert!(actual.is_ok(), "signature={signature_only}: {actual:?}");
            } else {
                assert_eq!(actual, Err(IdentityError::Limit));
            }
        }
    }
}

#[test]
fn materialized_reference_target_is_part_of_the_transcript() {
    let mut ir = project(false);
    ir.declarations[0].body = Some(ExpressionBody::Value(V::Reference(symbol("enabled"))));
    let first = logical(&ir).unwrap();
    ir.declarations[0].body = Some(ExpressionBody::Value(V::Reference(symbol("result"))));
    assert_ne!(logical(&ir).unwrap(), first);
}

#[test]
fn identity_templates_reject_empty_and_duplicate_parameter_names() {
    for names in [["", "valid"], ["same", "same"]] {
        let mut ir = project(true);
        ir.public_templates[0].parameters = names.into_iter().map(parameter).collect();
        assert_eq!(logical(&ir), Err(IdentityError::InvalidInput));
    }
}

#[test]
fn identity_template_parameter_count_accepts_exact_limit_and_rejects_one_more() {
    let maximum = usize::try_from(ExpansionLimits::hard().parameters).unwrap();
    for count in [maximum, maximum + 1] {
        let mut ir = project(true);
        ir.public_templates[0].parameters =
            (0..count).map(|i| parameter(&format!("p{i}"))).collect();
        let actual = logical(&ir);
        if count == maximum {
            assert!(actual.is_ok());
        } else {
            assert_eq!(actual, Err(IdentityError::Limit));
        }
    }
}

#[test]
fn only_edges_with_both_public_endpoints_affect_logical_identity() {
    use neutral_ir::{project::ProjectProvenance, project_interface::ProjectPublicEdgeKind};
    for private in ["count", "enabled"] {
        let mut ir = project(false);
        ir.declarations
            .iter_mut()
            .find(|d| d.identity == symbol(private))
            .unwrap()
            .public = false;
        let before = logical(&ir).unwrap();
        ir.provenance.push(ProjectProvenance {
            from: symbol("count"),
            to: symbol("enabled"),
            kind: ProjectPublicEdgeKind::Reference,
            location: ir.source_maps[0].location,
        });
        assert_eq!(logical(&ir).unwrap(), before);
        ir.declarations.iter_mut().for_each(|d| d.public = true);
        let edge = logical(&ir).unwrap();
        ir.provenance.clear();
        assert_ne!(logical(&ir).unwrap(), edge);
    }
}
