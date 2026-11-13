// SPDX-License-Identifier: Apache-2.0

//! Inclusive helper depth limits independently of the outer raw-project preflight.

use super::*;
use crate::expression::{Expression, ExpressionNode};
use crate::project_identity::{
    IdentityLimits,
    expression::{logical, trees},
};
use neutral_core::CancellationToken;

fn writer(cancel: &CancellationToken) -> Writer<'_> {
    Writer::new(
        IdentityLimits {
            bytes: 1_048_576,
            nodes: 100_000,
        },
        cancel,
    )
    .unwrap()
}

#[test]
fn type_emission_charges_each_wrapper_depth_after_preflight() {
    let cancel = CancellationToken::new();
    for ty in [
        ProjectPublicType::List(Box::new(ProjectPublicType::Bool)),
        ProjectPublicType::Ref(Box::new(ProjectPublicType::Nominal(
            ModuleSymbolIdentity::new(crate::LogicalModuleIdentity::new("1.0", "example"), "Node"),
        ))),
        ProjectPublicType::Nullable(Box::new(ProjectPublicType::Bool)),
    ] {
        assert!(frozen_type_transcript(&mut writer(&cancel), &ty, PROJECT_MAX_DEPTH - 1).is_ok());
        assert_eq!(
            frozen_type_transcript(&mut writer(&cancel), &ty, PROJECT_MAX_DEPTH),
            Err(E::Limit)
        );
    }
}

#[test]
fn value_emission_and_key_preflight_charge_every_container_depth() {
    let cancel = CancellationToken::new();
    let values: [crate::composition::BindingValue; 3] = [
        V::List(vec![V::Bool(true)]),
        V::Record(vec![("flag".into(), Some(V::Bool(true)))]),
        V::Variant {
            tag: "ready".into(),
            payload: Box::new(V::Bool(true)),
        },
    ];
    for v in values {
        assert!(value(&mut writer(&cancel), &v, PROJECT_MAX_DEPTH - 1).is_ok());
        assert_eq!(
            value(&mut writer(&cancel), &v, PROJECT_MAX_DEPTH),
            Err(E::Limit)
        );
        assert!(
            logical::value_keys(&mut writer(&cancel), &v, PROJECT_MAX_DEPTH - 1, &mut 0).is_ok()
        );
        assert_eq!(
            logical::value_keys(&mut writer(&cancel), &v, PROJECT_MAX_DEPTH, &mut 0),
            Err(E::Limit)
        );
    }
}

#[test]
fn record_tree_children_charge_depth_before_emitting_their_value() {
    let cancel = CancellationToken::new();
    let expression = Expression {
        ty: ProjectPublicType::Bool,
        node: ExpressionNode::Record(vec![(
            "flag".into(),
            Some(Expression {
                ty: ProjectPublicType::Bool,
                node: ExpressionNode::Value(V::Bool(true)),
            }),
        )]),
    };
    let maximum = crate::expression::profile::MAX_DEPTH;
    assert!(trees::tree(&mut writer(&cancel), &expression, maximum - 1).is_ok());
    assert_eq!(
        trees::tree(&mut writer(&cancel), &expression, maximum),
        Err(E::Limit)
    );
}

#[test]
fn numeric_finite_choices_are_supported_by_restriction_framing() {
    let cancel = CancellationToken::new();
    let restrictions = FieldRestrictions {
        choices: Some(vec![V::Number(
            crate::ExactNumber::from_unsigned_integer("42").unwrap(),
        )]),
        ..Default::default()
    };
    assert_eq!(
        super::restrictions(&mut writer(&cancel), &restrictions),
        Ok(())
    );
}
