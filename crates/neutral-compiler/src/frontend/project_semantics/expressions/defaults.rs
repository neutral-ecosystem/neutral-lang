// SPDX-License-Identifier: Apache-2.0

//! Compiler-only default evidence across hygienic expression copies.

use super::{Budget, E, Expression, N, V, alloc, ec, error, grow};
use neutral_core::allocation::RetainCapacity;
use neutral_ir::{
    composition::ValuePathSegment as P,
    expression::{ExpressionBody, project::ExpressionProjectIr},
};
use neutral_semantics::{DefaultEvidence, DefaultPaths};

/// A byte that cannot occur in a validated field identifier, removed before semantic validation.
const DEFAULT_MARKER: char = '\0';

/// Marks a constructor field whose value was supplied by its declared default.
pub(super) fn mark(name: &mut String, budget: &mut Budget<'_>) -> Result<(), E> {
    budget.bytes(1)?;
    alloc(name.try_retain(1))?;
    name.push(DEFAULT_MARKER);
    Ok(())
}

/// Default introductions in a single model, keyed by owned expression or value allocations.
#[derive(Default)]
pub(super) struct MarkedDefaults {
    /// Record field expressions introduced whole by defaults.
    whole: Vec<usize>,
    /// Nested defaults in composite values materialized before normalization.
    values: Vec<(usize, DefaultPaths)>,
}

impl MarkedDefaults {
    /// Whether this model contains any default evidence.
    pub(super) fn is_empty(&self) -> bool {
        self.whole.is_empty() && self.values.is_empty()
    }

    /// Looks up evidence only in the model from which these keys were collected.
    pub(super) fn evidence(&self, expression: &Expression) -> DefaultEvidence<'_> {
        if self
            .whole
            .binary_search(&std::ptr::from_ref(expression).addr())
            .is_ok()
        {
            return DefaultEvidence::Whole;
        }
        if let N::Value(value) = &expression.node
            && let Some(key) = value_key(value)
            && let Ok(index) = self.values.binary_search_by_key(&key, |(key, _)| *key)
        {
            return DefaultEvidence::Paths(&self.values[index].1);
        }
        DefaultEvidence::None
    }
}

/// Stable allocation key for a composite through moves into the validated model.
fn value_key(value: &V) -> Option<usize> {
    match value {
        V::Record(fields) => Some(fields.as_ptr().addr()),
        V::List(items) => Some(items.as_ptr().addr()),
        V::Variant { payload, .. } => Some(std::ptr::from_ref(payload.as_ref()).addr()),
        _ => None,
    }
}

/// Marks the defaulted field at an already traced materialized-value path.
pub(super) fn mark_value(value: &mut V, path: &[P], budget: &mut Budget<'_>) -> Result<(), E> {
    budget.charge(1)?;
    let invalid = || error(ec::EXP_TYPE, None);
    match (value, path) {
        (V::Record(fields), [P::Field(field), rest @ ..]) => {
            budget.charge(
                (u64::from(fields.len().bit_width()) + 1).saturating_mul(field.len() as u64 + 1),
            )?;
            let index = fields
                .binary_search_by(|(name, _)| name.trim_end_matches(DEFAULT_MARKER).cmp(field))
                .map_err(|_| invalid())?;
            let (name, value) = &mut fields[index];
            if rest.is_empty() {
                mark(name, budget)
            } else {
                mark_value(value.as_mut().ok_or_else(invalid)?, rest, budget)
            }
        }
        (V::List(items), [P::Element(index), rest @ ..]) => {
            let item = usize::try_from(*index)
                .ok()
                .and_then(|index| items.get_mut(index))
                .ok_or_else(invalid)?;
            mark_value(item, rest, budget)
        }
        (V::Variant { payload, .. }, [P::Payload, rest @ ..]) => mark_value(payload, rest, budget),
        _ => Err(invalid()),
    }
}

/// A borrowed path component, copied only when a marker is found.
enum Part<'a> {
    /// Record field spelling.
    Field(&'a str),
    /// List element position.
    Element(u64),
    /// Variant payload.
    Payload,
}

/// Strips materialized-value markers while collecting only introducing field paths.
fn strip_value<'v>(
    value: &'v mut V,
    path: &mut Vec<Part<'v>>,
    found: &mut DefaultPaths,
    budget: &mut Budget<'_>,
) -> Result<(), E> {
    budget.charge(1)?;
    match value {
        V::Record(fields) => {
            for (name, value) in fields {
                let marked = name.ends_with(DEFAULT_MARKER);
                if marked {
                    name.pop();
                }
                if let Some(value) = value {
                    push_segment(path, Part::Field(name), budget)?;
                    if marked {
                        budget.retain::<Vec<P>>(1)?;
                        grow(found, 1)?;
                        budget.retain::<P>(path.len())?;
                        budget.charge(path.len() as u64)?;
                        let mut owned = Vec::new();
                        grow(&mut owned, path.len())?;
                        for part in path.iter() {
                            owned.push(match part {
                                Part::Field(name) => P::Field(budget.copy_text(name)?),
                                Part::Element(index) => P::Element(*index),
                                Part::Payload => P::Payload,
                            });
                        }
                        found.push(owned);
                    } else {
                        strip_value(value, path, found, budget)?;
                    }
                    path.pop();
                }
            }
        }
        V::List(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                push_segment(path, Part::Element(index as u64), budget)?;
                strip_value(item, path, found, budget)?;
                path.pop();
            }
        }
        V::Variant { payload, .. } => {
            push_segment(path, Part::Payload, budget)?;
            strip_value(payload, path, found, budget)?;
            path.pop();
        }
        _ => {}
    }
    Ok(())
}

/// Adds one bounded path component for the current composite child.
fn push_segment<'v>(
    path: &mut Vec<Part<'v>>,
    segment: Part<'v>,
    budget: &mut Budget<'_>,
) -> Result<(), E> {
    budget.retain::<Part<'_>>(1)?;
    grow(path, 1)?;
    path.push(segment);
    Ok(())
}

/// Removes compiler-only markers and collects addresses of the corresponding typed expressions.
///
/// Record children live in their field vector's allocation. Moving the completed IR
/// into the semantic model preserves these addresses. They only serve as lookup
/// keys during normalization of that same model and never enter an artifact.
pub(super) fn strip(
    ir: &mut ExpressionProjectIr,
    budget: &mut Budget<'_>,
) -> Result<MarkedDefaults, E> {
    let mut marked = MarkedDefaults::default();
    for declaration in &mut ir.declarations {
        if let Some(ExpressionBody::Expression(expression)) = &mut declaration.body {
            strip_tree(expression, budget, &mut marked)?;
        }
    }
    for template in &mut ir.public_templates {
        strip_tree(&mut template.body, budget, &mut marked)?;
        for parameter in &mut template.parameters {
            if let Some(default) = &mut parameter.default {
                strip_tree(default, budget, &mut marked)?;
            }
        }
    }
    for count in [marked.whole.len() as u64, marked.values.len() as u64] {
        budget.charge(count.saturating_mul(u64::from(count.bit_width()) + 1))?;
    }
    marked.whole.sort_unstable();
    marked.values.sort_unstable_by_key(|(key, _)| *key);
    Ok(marked)
}

/// Visits owned typed children in place without moving their allocations.
fn strip_tree(
    expression: &mut Expression,
    budget: &mut Budget<'_>,
    marked: &mut MarkedDefaults,
) -> Result<(), E> {
    budget.charge(1)?;
    match &mut expression.node {
        N::Value(value) => {
            if let Some(key) = value_key(value) {
                let mut found = Vec::new();
                strip_value(value, &mut Vec::new(), &mut found, budget)?;
                if !found.is_empty() {
                    budget.retain::<(usize, DefaultPaths)>(1)?;
                    grow(&mut marked.values, 1)?;
                    marked.values.push((key, found));
                }
            }
        }
        N::Record(fields) => {
            for (name, value) in fields {
                if let Some(value) = value {
                    if name.ends_with(DEFAULT_MARKER) {
                        name.pop();
                        budget.retain::<usize>(1)?;
                        grow(&mut marked.whole, 1)?;
                        marked.whole.push(std::ptr::from_ref(value).addr());
                    }
                    strip_tree(value, budget, marked)?;
                }
            }
        }
        N::List(items) | N::Interpolate(items) => {
            for item in items {
                strip_tree(item, budget, marked)?;
            }
        }
        N::Unary { operand, .. }
        | N::Text(operand)
        | N::Variant {
            payload: operand, ..
        } => {
            strip_tree(operand, budget, marked)?;
        }
        N::Binary { left, right, .. } => {
            strip_tree(left, budget, marked)?;
            strip_tree(right, budget, marked)?;
        }
        N::If {
            guard,
            then_branch,
            else_branch,
        } => {
            strip_tree(guard, budget, marked)?;
            strip_tree(then_branch, budget, marked)?;
            strip_tree(else_branch, budget, marked)?;
        }
        N::Match { scrutinee, arms } => {
            strip_tree(scrutinee, budget, marked)?;
            for arm in arms {
                strip_tree(&mut arm.body, budget, marked)?;
            }
        }
        _ => {}
    }
    Ok(())
}
