// SPDX-License-Identifier: Apache-2.0

//! Retained output ports and selected-path resource accounting across every container.

use super::*;
use neutral_ir::composition::{BindingValue as V, CompositionAlternative};
use neutral_semantics::{
    Binding, BindingKey, BindingState, EvaluationRequest, EvaluationResult as R, OutputAssociation,
    evaluate,
};

fn output() -> Expression {
    Expression {
        ty: T::Bool,
        node: ExpressionNode::Output {
            target: symbol("operation"),
            result_type: T::Nominal(symbol("Result")),
            selector: vec![SelectorSegment::Field("flag".into())],
        },
    }
}

fn definition(name: &str, body: CompositionBody) -> D {
    D {
        identity: symbol(name),
        public: true,
        signature: S::Definition(body),
        body: None,
    }
}

fn program(expression: Expression) -> neutral_semantics::ValidatedExpressionModel {
    let record = CompositionBody::Record(vec![CompositionField {
        name: "flag".into(),
        ty: T::Bool,
        presence: FieldPresence::Required,
        restrictions: FieldRestrictions::default(),
        default: None,
    }]);
    let ir = project(vec![
        definition(
            "Choice",
            CompositionBody::Variant(vec![CompositionAlternative {
                tag: "ready".into(),
                ty: T::Bool,
            }]),
        ),
        definition("Operation", CompositionBody::Record(vec![])),
        definition("Record", record.clone()),
        definition("Result", record),
        binding(
            "operation",
            T::Nominal(symbol("Operation")),
            ExpressionBody::Input,
        ),
        binding(
            "result",
            expression.ty.clone(),
            ExpressionBody::Expression(expression),
        ),
    ]);
    validate_expression_model(
        qualification::ready(ir),
        controls(),
        &CancellationToken::new(),
    )
    .unwrap()
}

/// Literal outcomes remain independent from the evaluator's traversal and cost implementation.
#[allow(clippy::too_many_lines)] // Keep each complete input and literal result together.
fn cases() -> Vec<(Expression, V, u64)> {
    use ExpressionNode as N;
    vec![
        (
            Expression {
                ty: T::Bool,
                node: N::Unary {
                    operator: UnaryOperator::Not,
                    operand: Box::new(output()),
                },
            },
            V::Bool(false),
            2,
        ),
        (
            Expression {
                ty: T::String,
                node: N::Text(Box::new(output())),
            },
            V::String("true".into()),
            2,
        ),
        (
            Expression {
                ty: T::Bool,
                node: N::Binary {
                    operator: BinaryOperator::And,
                    left: Box::new(output()),
                    right: Box::new(leaf(true)),
                },
            },
            V::Bool(true),
            2,
        ),
        (
            Expression {
                ty: T::Bool,
                node: N::If {
                    guard: Box::new(output()),
                    then_branch: Box::new(leaf(false)),
                    else_branch: Box::new(leaf(true)),
                },
            },
            V::Bool(false),
            2,
        ),
        (
            Expression {
                ty: T::Nominal(symbol("Choice")),
                node: N::Variant {
                    tag: "ready".into(),
                    payload: Box::new(output()),
                },
            },
            V::Variant {
                tag: "ready".into(),
                payload: Box::new(V::Bool(true)),
            },
            2,
        ),
        (
            Expression {
                ty: T::Nominal(symbol("Record")),
                node: N::Record(vec![("flag".into(), Some(output()))]),
            },
            V::Record(vec![("flag".into(), Some(V::Bool(true)))]),
            2,
        ),
        (
            Expression {
                ty: T::List(Box::new(T::Bool)),
                node: N::List(vec![output(), leaf(false)]),
            },
            V::List(vec![V::Bool(true), V::Bool(false)]),
            2,
        ),
        (
            Expression {
                ty: T::String,
                node: N::Interpolate(vec![Expression {
                    ty: T::String,
                    node: N::Text(Box::new(output())),
                }]),
            },
            V::String("true".into()),
            3,
        ),
        (
            Expression {
                ty: T::Bool,
                node: N::Match {
                    scrutinee: Box::new(Expression {
                        ty: T::Nominal(symbol("Choice")),
                        node: N::Variant {
                            tag: "ready".into(),
                            payload: Box::new(output()),
                        },
                    }),
                    arms: vec![MatchArm {
                        tag: "ready".into(),
                        payload_type: T::Bool,
                        body: Expression {
                            ty: T::Bool,
                            node: N::Bound { depth: 0, slot: 0 },
                        },
                    }],
                },
            },
            V::Bool(true),
            3,
        ),
    ]
}

#[test]
fn nested_output_ports_are_registered_and_depth_limits_preserve_recovery() {
    use neutral_semantics::EvaluationError;
    let mut minimum_work = Vec::new();
    for (expression, expected, depth) in cases() {
        let model = program(expression);
        assert_eq!(model.ir().expression_resources.residual_depth, depth);
        let target = symbol("operation");
        let result_type = T::Nominal(symbol("Result"));
        let selector = [SelectorSegment::Field("flag".into())];
        let root = V::Record(vec![("flag".into(), Some(V::Bool(true)))]);
        let bindings = [Binding {
            key: BindingKey::Output {
                target: &target,
                result_type: &result_type,
                selector: &selector,
            },
            ty: &T::Bool,
            state: BindingState::OutputResult(&root),
        }];
        let associations = [OutputAssociation {
            target: &target,
            result_type: &result_type,
        }];
        let selected = symbol("result");
        let S::Binding(ty) = &model.ir().declarations.last().unwrap().signature else {
            panic!("result binding");
        };
        for bound in [depth - 1, depth, depth + 1] {
            let request = EvaluationRequest {
                selected: &selected,
                profiles: &model.ir().semantic_profiles,
                bindings: &bindings,
                associations: &associations,
                limits: ExpressionLimits {
                    evaluation_depth: bound,
                    ..ExpressionLimits::hard()
                },
            };
            let actual = evaluate(&model, &request, &CancellationToken::new());
            if bound < depth {
                assert_eq!(actual, R::Failure(EvaluationError::Limit));
            } else {
                assert_eq!(
                    actual,
                    R::Value {
                        ty,
                        value: expected.clone()
                    }
                );
            }
        }
        let mut low = 1;
        let mut high = ExpressionLimits::hard().work;
        while low < high {
            let middle = low + (high - low) / 2;
            let actual = evaluate(
                &model,
                &EvaluationRequest {
                    selected: &selected,
                    profiles: &model.ir().semantic_profiles,
                    bindings: &bindings,
                    associations: &associations,
                    limits: ExpressionLimits {
                        work: middle,
                        ..ExpressionLimits::hard()
                    },
                },
                &CancellationToken::new(),
            );
            match actual {
                R::Failure(EvaluationError::Limit) => low = middle + 1,
                R::Value { value, .. } => {
                    assert_eq!(value, expected);
                    high = middle;
                }
                other => panic!("unexpected budget outcome: {other:?}"),
            }
        }
        minimum_work.push(low);
    }
    // Fixed comparison costs detect undercharging even when the computed values stay correct.
    assert_eq!(
        minimum_work,
        [4077, 4104, 4168, 4168, 4363, 4373, 4325, 4188, 4467]
    );
}

#[test]
fn conditional_and_text_result_annotations_cannot_hide_invalid_children() {
    for case in 0..5 {
        let expression = match case {
            0 => Expression {
                ty: T::Bool,
                node: ExpressionNode::If {
                    guard: Box::new(Expression {
                        ty: T::Num,
                        node: ExpressionNode::Value(V::Number(
                            neutral_ir::ExactNumber::from_unsigned_integer("1").unwrap(),
                        )),
                    }),
                    then_branch: Box::new(leaf(true)),
                    else_branch: Box::new(leaf(false)),
                },
            },
            1 | 2 => Expression {
                ty: T::Bool,
                node: ExpressionNode::If {
                    guard: Box::new(leaf(true)),
                    then_branch: Box::new(if case == 1 {
                        Expression {
                            ty: T::String,
                            node: ExpressionNode::Value(V::String("wrong".into())),
                        }
                    } else {
                        leaf(true)
                    }),
                    else_branch: Box::new(if case == 2 {
                        Expression {
                            ty: T::String,
                            node: ExpressionNode::Value(V::String("wrong".into())),
                        }
                    } else {
                        leaf(false)
                    }),
                },
            },
            3 => Expression {
                ty: T::Bool,
                node: ExpressionNode::Text(Box::new(leaf(true))),
            },
            _ => Expression {
                ty: T::String,
                node: ExpressionNode::Text(Box::new(Expression {
                    ty: T::List(Box::new(T::Bool)),
                    node: ExpressionNode::List(vec![leaf(true)]),
                })),
            },
        };
        let ir = project(vec![binding(
            "result",
            expression.ty.clone(),
            ExpressionBody::Expression(expression),
        )]);
        assert_eq!(
            neutral_semantics::derive_expression_resources(
                &ir,
                controls(),
                &CancellationToken::new()
            ),
            Err(E::TypeMismatch),
            "case {case}"
        );
    }
}

#[test]
fn unused_binding_envelopes_are_bounded_before_port_lookup_or_duplicate_checks() {
    use neutral_ir::expression::profile::MAX_SELECTOR_SEGMENTS;
    use neutral_semantics::{EvaluationError as F, validate_evaluation_bindings};
    let model = program(cases().remove(0).0);
    let target = symbol("operation");
    let selected = symbol("result");
    let contract = T::Nominal(symbol("Result"));
    let association = OutputAssociation {
        target: &target,
        result_type: &contract,
    };
    for count in [MAX_SELECTOR_SEGMENTS, MAX_SELECTOR_SEGMENTS + 1] {
        let selector = (0..count)
            .map(|_| SelectorSegment::Index(0))
            .collect::<Vec<_>>();
        let bindings = [Binding {
            key: BindingKey::Output {
                target: &target,
                result_type: &contract,
                selector: &selector,
            },
            ty: &T::Bool,
            state: BindingState::Unavailable,
        }];
        let request = EvaluationRequest {
            selected: &selected,
            profiles: &model.ir().semantic_profiles,
            bindings: &bindings,
            associations: &[association],
            limits: ExpressionLimits::hard(),
        };
        assert_eq!(
            validate_evaluation_bindings(&model, &request, &CancellationToken::new()),
            Err(if count == MAX_SELECTOR_SEGMENTS {
                F::InvalidBinding
            } else {
                F::Limit
            })
        );
    }
    let selector = [SelectorSegment::Field("flag".into())];
    let key = BindingKey::Output {
        target: &target,
        result_type: &contract,
        selector: &selector,
    };
    let bindings = [Binding {
        key,
        ty: &T::Bool,
        state: BindingState::Unavailable,
    }];
    let mut request = EvaluationRequest {
        selected: &selected,
        profiles: &model.ir().semantic_profiles,
        bindings: &bindings,
        associations: &[],
        limits: ExpressionLimits::hard(),
    };
    assert_eq!(
        validate_evaluation_bindings(&model, &request, &CancellationToken::new()),
        Err(F::BindingType)
    );
    let associations = [association];
    request.associations = &associations;
    assert_eq!(
        validate_evaluation_bindings(&model, &request, &CancellationToken::new()),
        Ok(())
    );
    let mut forged_type = T::Bool;
    for _ in 0..8 {
        forged_type = T::List(Box::new(forged_type));
    }
    let forged = [Binding {
        ty: &forged_type,
        ..bindings[0]
    }];
    request.bindings = &forged;
    request.limits.syntax_depth = 4;
    assert_eq!(
        validate_evaluation_bindings(&model, &request, &CancellationToken::new()),
        Err(F::Limit)
    );
}

#[test]
fn association_envelope_count_is_bounded_before_duplicate_detection() {
    use neutral_semantics::{EvaluationError as F, validate_evaluation_bindings};
    let model = program(output());
    let target = symbol("operation");
    let selected = symbol("result");
    let contract = T::Nominal(symbol("Result"));
    let association = OutputAssociation {
        target: &target,
        result_type: &contract,
    };
    for count in [2, 3, 4] {
        let associations = vec![association; count];
        let request = EvaluationRequest {
            selected: &selected,
            profiles: &model.ir().semantic_profiles,
            bindings: &[],
            associations: &associations,
            limits: ExpressionLimits {
                bindings: 2,
                ..ExpressionLimits::hard()
            },
        };
        assert_eq!(
            validate_evaluation_bindings(&model, &request, &CancellationToken::new()),
            Err(if count == 2 {
                F::InvalidBinding
            } else {
                F::Limit
            })
        );
    }
}

#[test]
fn retained_record_omission_requires_an_optional_field() {
    use neutral_core::VocabularyContentDigest;
    use neutral_ir::{
        VocabularyIdentity,
        composition::{CompositionBundle, CompositionDefinition},
    };
    use neutral_vocabulary::composition::{ENCODING_VERSION, REQUIRED_FEATURE, SCHEMA_VERSION};
    for presence in [FieldPresence::Required, FieldPresence::Optional] {
        let ty = T::VocabularyNominal {
            identity: "Domain".into(),
            version: "1.0.0".into(),
            name: "Record".into(),
        };
        let mut ir = project(vec![binding(
            "result",
            ty.clone(),
            ExpressionBody::Expression(Expression {
                ty,
                node: ExpressionNode::Record(vec![("flag".into(), None)]),
            }),
        )]);
        ir.vocabularies.push(CompositionBundle {
            identity: VocabularyIdentity::new(
                "Domain",
                "1.0.0",
                SCHEMA_VERSION,
                ENCODING_VERSION,
                VocabularyContentDigest::from_bytes(b"omission contract"),
                vec![REQUIRED_FEATURE.into()],
            ),
            dependencies: vec![],
            definitions: vec![CompositionDefinition {
                name: "Record".into(),
                public: true,
                body: CompositionBody::Record(vec![CompositionField {
                    name: "flag".into(),
                    ty: T::Bool,
                    presence,
                    restrictions: FieldRestrictions::default(),
                    default: None,
                }]),
            }],
        });
        let actual = neutral_semantics::derive_expression_resources(
            &ir,
            controls(),
            &CancellationToken::new(),
        );
        if presence == FieldPresence::Optional {
            assert!(actual.is_ok());
        } else {
            assert_eq!(actual, Err(E::TypeMismatch));
        }
    }
}

/// Registers crossed producer/result pairs so matching just one component cannot grant a port.
fn association_model() -> neutral_semantics::ValidatedExpressionModel {
    let result_body = || {
        CompositionBody::Record(vec![CompositionField {
            name: "flag".into(),
            ty: T::Bool,
            presence: FieldPresence::Required,
            restrictions: FieldRestrictions::default(),
            default: None,
        }])
    };
    let outputs = [
        ("operation", "ResultA"),
        ("operation", "ResultB"),
        ("other", "ResultA"),
    ]
    .into_iter()
    .map(|(target, result)| Expression {
        ty: T::Bool,
        node: ExpressionNode::Output {
            target: symbol(target),
            result_type: T::Nominal(symbol(result)),
            selector: vec![SelectorSegment::Field("flag".into())],
        },
    })
    .collect();
    let ir = project(vec![
        definition("Operation", CompositionBody::Record(vec![])),
        definition("ResultA", result_body()),
        definition("ResultB", result_body()),
        binding(
            "operation",
            T::Nominal(symbol("Operation")),
            ExpressionBody::Input,
        ),
        binding(
            "other",
            T::Nominal(symbol("Operation")),
            ExpressionBody::Input,
        ),
        binding(
            "result",
            T::List(Box::new(T::Bool)),
            ExpressionBody::Expression(Expression {
                ty: T::List(Box::new(T::Bool)),
                node: ExpressionNode::List(outputs),
            }),
        ),
    ]);
    validate_expression_model(
        qualification::ready(ir),
        controls(),
        &CancellationToken::new(),
    )
    .unwrap()
}

#[test]
fn output_associations_require_the_same_target_and_result_pair() {
    use neutral_semantics::{EvaluationError as F, validate_evaluation_bindings};
    let model = association_model();
    let operation = symbol("operation");
    let other = symbol("other");
    let a = T::Nominal(symbol("ResultA"));
    let b = T::Nominal(symbol("ResultB"));
    let selected = symbol("result");
    let selector = [SelectorSegment::Field("flag".into())];
    let associations = [
        OutputAssociation {
            target: &operation,
            result_type: &b,
        },
        OutputAssociation {
            target: &other,
            result_type: &a,
        },
    ];
    let bindings = [Binding {
        key: BindingKey::Output {
            target: &operation,
            result_type: &a,
            selector: &selector,
        },
        ty: &T::Bool,
        state: BindingState::Unavailable,
    }];
    let request = EvaluationRequest {
        selected: &selected,
        profiles: &model.ir().semantic_profiles,
        associations: &associations,
        bindings: &bindings,
        limits: ExpressionLimits::hard(),
    };
    assert_eq!(
        validate_evaluation_bindings(&model, &request, &CancellationToken::new()),
        Err(F::BindingType)
    );
    let request = EvaluationRequest {
        bindings: &[],
        ..request
    };
    assert_eq!(
        evaluate(&model, &request, &CancellationToken::new()),
        R::Failure(F::BindingType)
    );
}

#[test]
fn multi_binding_and_association_comparisons_have_an_exact_work_budget() {
    use neutral_semantics::{EvaluationError as F, validate_evaluation_bindings};
    let model = association_model();
    let operation = symbol("operation");
    let other = symbol("other");
    let a = T::Nominal(symbol("ResultA"));
    let b = T::Nominal(symbol("ResultB"));
    let selected = symbol("result");
    let selector = [SelectorSegment::Field("flag".into())];
    let associations = [
        OutputAssociation {
            target: &operation,
            result_type: &a,
        },
        OutputAssociation {
            target: &operation,
            result_type: &b,
        },
        OutputAssociation {
            target: &other,
            result_type: &a,
        },
    ];
    let bindings = associations
        .iter()
        .map(|association| Binding {
            key: BindingKey::Output {
                target: association.target,
                result_type: association.result_type,
                selector: &selector,
            },
            ty: &T::Bool,
            state: BindingState::Unavailable,
        })
        .collect::<Vec<_>>();
    let mut low = 1;
    let mut high = ExpressionLimits::hard().work;
    while low < high {
        let work = low + (high - low) / 2;
        let request = EvaluationRequest {
            selected: &selected,
            profiles: &model.ir().semantic_profiles,
            associations: &associations,
            bindings: &bindings,
            limits: ExpressionLimits {
                work,
                ..ExpressionLimits::hard()
            },
        };
        match validate_evaluation_bindings(&model, &request, &CancellationToken::new()) {
            Err(F::Limit) => low = work + 1,
            Ok(()) => high = work,
            other => panic!("unexpected binding budget result: {other:?}"),
        }
    }
    assert_eq!(low, 15_701);
}
