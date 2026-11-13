// SPDX-License-Identifier: Apache-2.0

//! Typed three-level trees covering every recursive expression edge.

use crate::model_fixture::symbol;
use neutral_ir::{
    composition::BindingValue as V,
    expression::{BinaryOperator as O, Expression, ExpressionNode as N, MatchArm, UnaryOperator},
    project_interface::ProjectPublicType as T,
};

fn boolean(value: bool) -> Expression {
    Expression {
        ty: T::Bool,
        node: N::Value(V::Bool(value)),
    }
}
fn not(value: Expression) -> Expression {
    Expression {
        ty: T::Bool,
        node: N::Unary {
            operator: UnaryOperator::Not,
            operand: Box::new(value),
        },
    }
}
fn bound() -> Expression {
    Expression {
        ty: T::Bool,
        node: N::Bound { depth: 0, slot: 0 },
    }
}
fn choice(node: N) -> Expression {
    Expression {
        ty: T::Nominal(symbol("Choice")),
        node,
    }
}

pub(super) fn expressions() -> Vec<Expression> {
    let mut expressions = vec![not(not(boolean(true)))];
    for (guard, then_branch, else_branch) in [
        (not(boolean(true)), boolean(true), boolean(false)),
        (boolean(true), not(boolean(true)), boolean(false)),
        (boolean(false), boolean(true), not(boolean(true))),
    ] {
        expressions.push(Expression {
            ty: T::Bool,
            node: N::If {
                guard: Box::new(guard),
                then_branch: Box::new(then_branch),
                else_branch: Box::new(else_branch),
            },
        });
    }
    for (scrutinee, body) in [
        (
            choice(N::Variant {
                tag: "ready".into(),
                payload: Box::new(boolean(true)),
            }),
            bound(),
        ),
        (
            choice(N::Value(V::Variant {
                tag: "ready".into(),
                payload: Box::new(V::Bool(true)),
            })),
            not(bound()),
        ),
    ] {
        expressions.push(Expression {
            ty: T::Bool,
            node: N::Match {
                scrutinee: Box::new(scrutinee),
                arms: vec![MatchArm {
                    tag: "ready".into(),
                    payload_type: T::Bool,
                    body,
                }],
            },
        });
    }
    expressions.extend([
        Expression {
            ty: T::String,
            node: N::Text(Box::new(not(boolean(true)))),
        },
        choice(N::Variant {
            tag: "ready".into(),
            payload: Box::new(not(boolean(true))),
        }),
        Expression {
            ty: T::Nominal(symbol("Record")),
            node: N::Record(vec![("flag".into(), Some(not(boolean(true))))]),
        },
        Expression {
            ty: T::Bool,
            node: N::Binary {
                operator: O::And,
                left: Box::new(not(boolean(true))),
                right: Box::new(boolean(true)),
            },
        },
        Expression {
            ty: T::Bool,
            node: N::Binary {
                operator: O::And,
                left: Box::new(boolean(true)),
                right: Box::new(not(boolean(true))),
            },
        },
        Expression {
            ty: T::List(Box::new(T::Bool)),
            node: N::List(vec![not(boolean(true))]),
        },
    ]);
    expressions
}
