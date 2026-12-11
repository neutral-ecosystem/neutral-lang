// SPDX-License-Identifier: Apache-2.0

//! Traces producer default evidence through the selected value-producing structure.

use super::{EvaluationError as E, Expression, Flow, State, V};
use neutral_ir::{
    composition::ValuePathSegment as P,
    expression::{BinaryOperator, ExpressionNode as N},
};

/// Paths to fields that introduced a declared default.
pub type DefaultPaths = Vec<Vec<P>>;

/// Producer evidence attached to a validated typed node.
pub enum DefaultEvidence<'a> {
    /// This node introduces no default.
    None,
    /// This node is the complete value introduced by a default.
    Whole,
    /// Default introductions inside an already materialized value.
    Paths(&'a [Vec<P>]),
}

/// Looks up compiler-supplied evidence for a typed node in the original model.
pub type DefaultLookup<'a> = dyn Fn(&Expression) -> DefaultEvidence<'a> + 'a;

impl<'m> State<'m, '_> {
    /// Follows the same guards and match payloads as evaluation. Scalar operations
    /// produce scalars and carry no structural origin evidence.
    pub(super) fn trace_defaults(
        &mut self,
        expression: &'m Expression,
        marked: &DefaultLookup<'_>,
        depth: u64,
    ) -> Result<DefaultPaths, Flow<'m>> {
        self.trace(expression, marked, &mut Vec::new(), depth)
    }

    /// Retains only default introductions in the resulting value.
    fn trace(
        &mut self,
        expression: &'m Expression,
        marked: &DefaultLookup<'_>,
        frames: &mut Vec<DefaultPaths>,
        depth: u64,
    ) -> Result<DefaultPaths, Flow<'m>> {
        self.budget.step(1)?;
        if depth > self.budget.limits.evaluation_depth {
            return Err(E::Limit.into());
        }
        let mut paths = Vec::new();
        match marked(expression) {
            DefaultEvidence::Whole => {
                self.budget.reserve(&mut paths, 1)?;
                paths.push(Vec::new());
                return Ok(paths);
            }
            DefaultEvidence::Paths(paths) => return self.copy_paths(paths),
            DefaultEvidence::None => {}
        }
        match &expression.node {
            N::Record(fields) => {
                for (field, child) in fields {
                    self.budget.step(1)?;
                    if let Some(child) = child {
                        let found = self.trace(child, marked, frames, depth + 1)?;
                        self.prefix(&mut paths, found, |state| {
                            Ok(P::Field(state.budget.copy_text(field)?))
                        })?;
                    }
                }
            }
            N::List(items) => {
                for (index, item) in items.iter().enumerate() {
                    let found = self.trace(item, marked, frames, depth + 1)?;
                    self.prefix(&mut paths, found, |_| Ok(P::Element(index as u64)))?;
                }
            }
            N::Variant { payload, .. } => {
                let found = self.trace(payload, marked, frames, depth + 1)?;
                self.prefix(&mut paths, found, |_| Ok(P::Payload))?;
            }
            N::If {
                guard,
                then_branch,
                else_branch,
            } => {
                let Some(V::Bool(guard)) = self.walk(guard, depth + 1)? else {
                    return Err(E::ExpressionType.into());
                };
                return self.trace(
                    if guard { then_branch } else { else_branch },
                    marked,
                    frames,
                    depth + 1,
                );
            }
            N::Match { scrutinee, arms } => {
                return self.trace_match(scrutinee, arms, marked, frames, depth + 1);
            }
            N::Bound { depth, slot } => {
                return self.trace_bound(*depth, *slot, frames);
            }
            N::Binary {
                operator: BinaryOperator::Concat,
                left,
                right,
            } if matches!(
                expression.ty,
                neutral_ir::project_interface::ProjectPublicType::List(_)
            ) =>
            {
                paths = self.trace(left, marked, frames, depth + 1)?;
                let found = self.trace(right, marked, frames, depth + 1)?;
                if !found.is_empty() {
                    let Some(V::List(items)) = self.walk(left, depth + 1)? else {
                        return Err(E::ExpressionType.into());
                    };
                    self.budget.reserve(&mut paths, found.len())?;
                    for mut path in found {
                        self.budget.step(1)?;
                        let Some(P::Element(index)) = path.first_mut() else {
                            return Err(E::ExpressionType.into());
                        };
                        *index = index.checked_add(items.len() as u64).ok_or(E::Limit)?;
                        paths.push(path);
                    }
                }
            }
            _ => {}
        }
        Ok(paths)
    }

    /// Carries selected variant payload evidence into its lexical match frame.
    fn trace_match(
        &mut self,
        scrutinee: &'m Expression,
        arms: &'m [neutral_ir::expression::MatchArm],
        marked: &DefaultLookup<'_>,
        frames: &mut Vec<DefaultPaths>,
        depth: u64,
    ) -> Result<DefaultPaths, Flow<'m>> {
        let found = self.trace(scrutinee, marked, frames, depth)?;
        let Some(V::Variant { tag, payload }) = self.walk(scrutinee, depth)? else {
            return Err(E::ExpressionType.into());
        };
        self.budget
            .step((arms.len() as u64 + 1).saturating_mul(tag.len() as u64 + 1))?;
        let arm = arms
            .iter()
            .find(|arm| arm.tag == tag)
            .ok_or(E::ExpressionType)?;
        let mut payload_paths = Vec::new();
        for mut path in found {
            self.budget.step(path.len() as u64 + 1)?;
            if path.first() == Some(&P::Payload) {
                path.remove(0);
                self.budget.reserve(&mut payload_paths, 1)?;
                payload_paths.push(path);
            }
        }
        self.budget.reserve(&mut self.frames, 1)?;
        self.budget.reserve(frames, 1)?;
        self.frames.push(*payload);
        frames.push(payload_paths);
        let result = self.trace(&arm.body, marked, frames, depth);
        frames.pop();
        self.frames.pop();
        result
    }

    /// Copies the default paths from the selected lexical payload.
    fn trace_bound(
        &mut self,
        depth: u64,
        slot: u64,
        frames: &[DefaultPaths],
    ) -> Result<DefaultPaths, Flow<'m>> {
        if slot != 0 {
            return Err(E::ExpressionType.into());
        }
        let index = frames
            .len()
            .checked_sub(
                usize::try_from(depth)
                    .map_err(|_| E::Limit)?
                    .checked_add(1)
                    .ok_or(E::Limit)?,
            )
            .ok_or(E::ExpressionType)?;
        self.copy_paths(&frames[index])
    }

    /// Retains independent paths with bounded segment storage.
    fn copy_paths(&mut self, source: &[Vec<P>]) -> Result<DefaultPaths, Flow<'m>> {
        let mut paths = Vec::new();
        self.budget.reserve(&mut paths, source.len())?;
        for path in source {
            self.budget.step(path.len() as u64 + 1)?;
            let mut copy = Vec::new();
            self.budget.reserve(&mut copy, path.len())?;
            for part in path {
                copy.push(match part {
                    P::Field(name) => P::Field(self.budget.copy_text(name)?),
                    P::Element(index) => P::Element(*index),
                    P::Payload => P::Payload,
                });
            }
            paths.push(copy);
        }
        Ok(paths)
    }

    /// Prepends the canonical container position to each child introduction.
    fn prefix(
        &mut self,
        result: &mut DefaultPaths,
        child: DefaultPaths,
        part: impl Fn(&mut Self) -> Result<P, Flow<'m>>,
    ) -> Result<(), Flow<'m>> {
        self.budget.reserve(result, child.len())?;
        for mut path in child {
            self.budget.step(path.len() as u64 + 1)?;
            self.budget.reserve(&mut path, 1)?;
            path.insert(0, part(self)?);
            result.push(path);
        }
        Ok(())
    }
}
