// SPDX-License-Identifier: Apache-2.0

//! Independently vary operand and result annotations at the raw model boundary.

use super::*;

/// Uses declared inputs so validation cannot fold away the operator being checked.
fn check(operator: ExpressionNode, result: T, inputs: &[T]) -> Result<(), E> {
    let mut declarations = inputs
        .iter()
        .zip(["left", "right"])
        .map(|(ty, name)| binding(name, ty.clone(), ExpressionBody::Input))
        .collect::<Vec<_>>();
    declarations.push(binding(
        "result",
        result.clone(),
        ExpressionBody::Expression(Expression {
            ty: result,
            node: operator,
        }),
    ));
    declarations.sort_by(|left, right| left.identity.cmp(&right.identity));
    let mut ir = project(declarations);
    ir.expression_resources =
        neutral_semantics::derive_expression_resources(&ir, controls(), &CancellationToken::new())?;
    validate(ir).map(|_| ())
}

fn input(name: &str, ty: &T) -> Box<Expression> {
    Box::new(Expression {
        ty: ty.clone(),
        node: ExpressionNode::Input(symbol(name)),
    })
}

#[test]
fn unary_operand_and_result_types_are_checked_independently() {
    for operator in [UnaryOperator::Not, UnaryOperator::Negate] {
        for operand in [T::Bool, T::Num, T::String] {
            for result in [T::Bool, T::Num, T::String] {
                let expected = match operator {
                    UnaryOperator::Not => T::Bool,
                    UnaryOperator::Negate => T::Num,
                };
                let valid = operand == expected && result == expected;
                let outcome = check(
                    ExpressionNode::Unary {
                        operator,
                        operand: input("left", &operand),
                    },
                    result.clone(),
                    std::slice::from_ref(&operand),
                );
                assert_eq!(
                    outcome,
                    if valid { Ok(()) } else { Err(E::TypeMismatch) },
                    "{operator:?}, operand={operand:?}, result={result:?}"
                );
            }
        }
    }
}

#[test]
fn binary_operand_and_result_type_matrix_rejects_forged_annotations() {
    use BinaryOperator as O;
    let types = [T::Bool, T::Num, T::String, T::List(Box::new(T::Bool))];
    for operator in [
        O::Add,
        O::Subtract,
        O::Multiply,
        O::Divide,
        O::And,
        O::Or,
        O::Less,
        O::LessEqual,
        O::Greater,
        O::GreaterEqual,
        O::Equal,
        O::NotEqual,
        O::Concat,
    ] {
        for left in &types {
            for right in &types {
                for result in &types {
                    let valid = left == right
                        && match operator {
                            O::Add | O::Subtract | O::Multiply | O::Divide => {
                                left == &T::Num && result == &T::Num
                            }
                            O::And | O::Or => left == &T::Bool && result == &T::Bool,
                            O::Less | O::LessEqual | O::Greater | O::GreaterEqual => {
                                matches!(left, T::Num | T::String) && result == &T::Bool
                            }
                            O::Equal | O::NotEqual => result == &T::Bool,
                            O::Concat => matches!(left, T::String | T::List(_)) && result == left,
                        };
                    let outcome = check(
                        ExpressionNode::Binary {
                            operator,
                            left: input("left", left),
                            right: input("right", right),
                        },
                        result.clone(),
                        &[left.clone(), right.clone()],
                    );
                    assert_eq!(
                        outcome,
                        if valid { Ok(()) } else { Err(E::TypeMismatch) },
                        "{operator:?}, left={left:?}, right={right:?}, result={result:?}"
                    );
                }
            }
        }
    }
}
