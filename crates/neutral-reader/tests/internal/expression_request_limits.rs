// SPDX-License-Identifier: Apache-2.0

//! Every independently forwarded consumer/evaluator control survives projection.

use super::*;
use neutral_ir::expression::profile::ExpressionLimits;

#[test]
fn request_projection_preserves_each_intersection_and_already_spent_budget() {
    let consumer = ConsumerLimits {
        candidates: 2,
        closure_edges: 3,
        output_bytes: 4,
        diagnostics: 5,
        bytes: 100,
        work: 200,
        ..Default::default()
    };
    let cancel = CancellationToken::new();
    let mut budget = Budget::new(consumer, &cancel);
    budget.bytes(10).unwrap();
    budget.work(19).unwrap();
    let mut expected = ExpressionLimits {
        bindings: 2,
        dependency_edges: 3,
        output_bytes: 4,
        diagnostics: 5,
        retained_bytes: 90,
        work: 180,
        ..ExpressionLimits::hard()
    };
    assert_eq!(
        request_limits(ExpressionLimits::hard(), consumer, &budget),
        expected
    );
    expected.bindings = 1;
    expected.dependency_edges = 1;
    expected.output_bytes = 1;
    expected.diagnostics = 1;
    expected.retained_bytes = 1;
    expected.work = 1;
    assert_eq!(request_limits(expected, consumer, &budget), expected);
}
