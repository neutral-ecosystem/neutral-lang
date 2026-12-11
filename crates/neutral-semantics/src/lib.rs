// SPDX-License-Identifier: Apache-2.0

//! Compiler-independent pure semantic boundaries; no parser, host effects or scheduler.
//!
//! Model authority checks retained semantics only. Complete source companions,
//! transport, identities and public projections still require independent reader validation.

mod budget;
mod decimal;
mod evaluation;
mod model;
mod validation;
mod values;
pub use evaluation::{
    Binding, BindingKey, BindingState, DefaultEvidence, DefaultLookup, DefaultPaths,
    EvaluationError, EvaluationRequest, EvaluationResult, NormalizedBinding, OutputAssociation,
    evaluate, evaluate_checked, normalize_binding, normalize_binding_with_budget,
    normalize_binding_with_defaults, validate_evaluation_bindings,
};
pub use model::*;
pub use validation::{
    derive_expression_resources, derive_expression_resources_with_budget, prepare_expression_model,
    validate_expression_model,
};

#[cfg(test)]
#[path = "../tests/unit/decimal.rs"]
mod decimal_tests;
#[cfg(test)]
#[path = "../tests/support/depth_expressions.rs"]
mod depth_fixtures;
#[cfg(test)]
#[path = "../tests/support/model.rs"]
mod model_fixture;
#[cfg(test)]
#[path = "../tests/unit/values.rs"]
mod value_tests;
