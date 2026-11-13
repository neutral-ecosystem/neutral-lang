// SPDX-License-Identifier: Apache-2.0

//! Exercise the walker's own depth boundary independently of request preflight.

use super::*;
use crate::evaluation::{EvaluationRequest, Mode, prepare};
use crate::{derive_expression_resources, validate_expression_model};
use neutral_core::{CancellationToken, allocation::Shared};
use neutral_ir::{
    composition::{
        CompositionAlternative, CompositionBody, CompositionField, FieldPresence,
        FieldRestrictions, project::CompositionSignature as S,
    },
    expression::{ExpressionBody, project::ExpressionDeclaration as D},
    project_interface::ProjectPublicType as T,
};

use crate::{depth_fixtures::expressions, model_fixture::*};

#[test]
fn each_recursive_walker_edge_enforces_its_own_inclusive_depth_budget() {
    let definition = |name, body| D {
        identity: symbol(name),
        public: true,
        signature: S::Definition(body),
        body: None,
    };
    for expression in expressions() {
        let mut ir = project(vec![
            definition(
                "Choice",
                CompositionBody::Variant(vec![CompositionAlternative {
                    tag: "ready".into(),
                    ty: T::Bool,
                }]),
            ),
            definition(
                "Record",
                CompositionBody::Record(vec![CompositionField {
                    name: "flag".into(),
                    ty: T::Bool,
                    presence: FieldPresence::Required,
                    restrictions: FieldRestrictions::default(),
                    default: None,
                }]),
            ),
            binding(
                "result",
                expression.ty.clone(),
                ExpressionBody::Expression(expression),
            ),
        ]);
        let cancel = CancellationToken::new();
        ir.expression_resources = derive_expression_resources(&ir, controls(), &cancel).unwrap();
        let model =
            validate_expression_model(Shared::try_new(ir).unwrap(), controls(), &cancel).unwrap();
        let selected = symbol("result");
        let request = EvaluationRequest {
            selected: &selected,
            profiles: &model.ir().semantic_profiles,
            bindings: &[],
            associations: &[],
            limits: neutral_ir::expression::profile::ExpressionLimits::hard(),
        };
        for depth in [2, 3] {
            let (mut state, declaration, _) = prepare(&model, &request, &cancel, Mode::Consumer)
                .unwrap_or_else(|_| panic!("valid request"));
            state.budget.limits.evaluation_depth = depth;
            let Some(ExpressionBody::Expression(expression)) = &declaration.body else {
                panic!("expression")
            };
            match (depth, state.walk(expression, 1)) {
                (2, Err(Flow::Failure(E::Limit))) | (3, Ok(Some(_))) => {}
                _ => panic!(
                    "walker failed depth boundary for {} at {depth}",
                    expression.node.kind()
                ),
            }
        }
    }
}
