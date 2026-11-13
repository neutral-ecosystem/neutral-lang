// SPDX-License-Identifier: Apache-2.0

//! Independent traversal and obligation-retention boundaries after raw-shape preflight.

use super::*;
use crate::validation::{Budget, inspect_model};
use neutral_core::CancellationToken;
use neutral_ir::composition::BindingValue as V;
use neutral_ir::{
    composition::{CompositionAlternative, CompositionField, FieldPresence},
    expression::{
        ExpressionBody,
        project::{ExpressionDeclaration as D, ExpressionProjectIr},
    },
};

use crate::{depth_fixtures, model_fixture::*};

fn raw() -> ExpressionProjectIr {
    let definition = |name, body| D {
        identity: symbol(name),
        public: true,
        signature: S::Definition(body),
        body: None,
    };
    project(vec![
        definition(
            "Choice",
            B::Variant(vec![CompositionAlternative {
                tag: "ready".into(),
                ty: T::Bool,
            }]),
        ),
        definition(
            "Record",
            B::Record(vec![CompositionField {
                name: "flag".into(),
                ty: T::Bool,
                presence: FieldPresence::Required,
                restrictions: FieldRestrictions::default(),
                default: None,
            }]),
        ),
        binding("result", T::Bool, ExpressionBody::Input),
    ])
}

fn budget(cancel: &CancellationToken, bytes: u64) -> Budget<'_> {
    Budget {
        consumed: (0, 0),
        work: controls().expression.work,
        bytes,
        cancel,
    }
}

#[test]
fn retyping_each_recursive_child_keeps_the_inclusive_depth_bound() {
    let ir = raw();
    let cancel = CancellationToken::new();
    let checked = inspect_model(&ir, &controls(), &cancel).unwrap();
    for expression in depth_fixtures::expressions() {
        for depth in [2, 3] {
            let mut limits = controls();
            limits.expression.evaluation_depth = depth;
            let mut state = State::new(
                &ir,
                &checked.scope,
                &limits,
                budget(&cancel, limits.expression.retained_bytes),
            );
            let result = state.tree(&expression, true, &symbol("result"), 1);
            assert_eq!(
                result,
                if depth == 2 { Err(E::Limit) } else { Ok(()) },
                "{}",
                expression.node.kind()
            );
        }
    }
}

#[test]
fn node_and_depth_limits_reject_independently() {
    let ir = raw();
    let cancel = CancellationToken::new();
    let checked = inspect_model(&ir, &controls(), &cancel).unwrap();
    let leaf = Expression {
        ty: T::Bool,
        node: N::Value(V::Bool(true)),
    };
    for (depth, nodes, expected) in [(2, 0, Ok(())), (3, 0, Err(E::Limit)), (1, 1, Err(E::Limit))] {
        let mut limits = controls();
        limits.expression.evaluation_depth = 2;
        limits.expression.nodes = 1;
        let mut state = State::new(
            &ir,
            &checked.scope,
            &limits,
            budget(&cancel, limits.expression.retained_bytes),
        );
        state.facts.residual_nodes = nodes;
        assert_eq!(state.tree(&leaf, true, &symbol("result"), depth), expected);
    }
}

#[test]
fn site_retention_charges_every_owner_component_and_path_slot() {
    let ir = raw();
    let cancel = CancellationToken::new();
    let checked = inspect_model(&ir, &controls(), &cancel).unwrap();
    let owner = symbol("result");
    let bytes = ("1.0".len() + "example".len() + "result".len() + 2 * 8) as u64;
    for available in [bytes - 1, bytes] {
        let mut state = State::new(&ir, &checked.scope, &controls(), budget(&cancel, available));
        state.path = vec![0, 1];
        if available == bytes {
            let site = state.site(&owner).unwrap();
            assert_eq!(site.owner, owner);
            assert_eq!(site.node_path, [0, 1]);
            assert_eq!(state.budget.bytes, 0);
        } else {
            assert_eq!(state.site(&owner).unwrap_err(), E::Limit);
        }
    }
}

#[test]
fn computed_field_restriction_debt_charges_field_and_site_storage() {
    let mut ir = raw();
    let S::Definition(B::Record(fields)) = &mut ir.declarations[1].signature else {
        panic!("record")
    };
    fields[0].restrictions.choices = Some(vec![neutral_ir::composition::ClosedValue::Bool(true)]);
    let cancel = CancellationToken::new();
    let checked = inspect_model(&ir, &controls(), &cancel).unwrap();
    let expression = Expression {
        ty: T::Nominal(symbol("Record")),
        node: N::Record(vec![]),
    };
    let values = vec![(
        "flag".into(),
        Some(Expression {
            ty: T::Bool,
            node: N::Input(symbol("result")),
        }),
    )];
    let bytes = std::mem::size_of::<RestrictionObligation>() as u64 + 4 + 3 + 7 + 6 + 8;
    for available in [bytes - 1, bytes] {
        let mut state = State::new(&ir, &checked.scope, &controls(), budget(&cancel, available));
        let result = state.record(&expression, &values, true, &symbol("result"), 1);
        assert_eq!(
            result,
            if available == bytes {
                Ok(())
            } else {
                Err(E::Limit)
            }
        );
        if result.is_ok() {
            assert_eq!(state.restrictions.len(), 1);
            assert_eq!(state.budget.bytes, 0);
        }
    }
}

#[test]
fn input_nodes_require_both_an_external_body_and_the_exact_declared_type() {
    for case in 0..3 {
        let mut ir = raw();
        if case == 1 {
            ir.declarations[2].body = Some(ExpressionBody::Value(V::Bool(true)));
        }
        let cancel = CancellationToken::new();
        let checked = inspect_model(&ir, &controls(), &cancel).unwrap();
        let expression = Expression {
            ty: if case == 2 { T::Num } else { T::Bool },
            node: N::Input(symbol("result")),
        };
        let mut state = State::new(
            &ir,
            &checked.scope,
            &controls(),
            budget(&cancel, controls().expression.retained_bytes),
        );
        assert_eq!(
            state.tree(&expression, true, &symbol("result"), 1),
            if case == 0 {
                Ok(())
            } else {
                Err(E::TypeMismatch)
            }
        );
    }
}

#[test]
fn variant_alternative_lookup_charges_the_complete_scan_and_terminator() {
    let mut costs = Vec::new();
    for count in [1, 2] {
        let mut ir = raw();
        if count == 2 {
            let S::Definition(B::Variant(alternatives)) = &mut ir.declarations[0].signature else {
                panic!("variant")
            };
            alternatives.push(CompositionAlternative {
                tag: "waiting".into(),
                ty: T::Bool,
            });
        }
        let cancel = CancellationToken::new();
        let checked = inspect_model(&ir, &controls(), &cancel).unwrap();
        let expression = Expression {
            ty: T::Nominal(symbol("Choice")),
            node: N::Variant {
                tag: "ready".into(),
                payload: Box::new(Expression {
                    ty: T::Bool,
                    node: N::Value(V::Bool(true)),
                }),
            },
        };
        let mut state = State::new(
            &ir,
            &checked.scope,
            &controls(),
            budget(&cancel, controls().expression.retained_bytes),
        );
        assert_eq!(state.tree(&expression, true, &symbol("result"), 1), Ok(()));
        costs.push(state.budget.consumed.0);
    }
    assert_eq!(costs, [109, 110]);
}
