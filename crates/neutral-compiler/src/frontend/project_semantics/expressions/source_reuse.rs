// SPDX-License-Identifier: Apache-2.0

//! Original immutable-copy occurrences survive normalization; computations and ports remain separate.
//!
//! Normalization can replace an ordinary binding reuse with its materialized
//! value, erasing the source name from the typed tree. This pass pairs original
//! syntax with retained construction positions to recover genuine copy occurrences
//! as private provenance, without changing the materialized meaning.
//!
//! It follows complete names, parentheses and matching list/record/variant payload
//! construction. It deliberately does not infer copy evidence from arbitrary
//! arithmetic or a deferred dependency. Generated expressions use separate real
//! application/definition lineage rather than rebinding source names in caller scope.
//! Work/depth/path retention share the request budget, and recorded locations
//! refer to supplied original bytes instead of fabricated generated source spans.

use super::{
    E, Edge, ExpressionBody, ModuleSymbolIdentity, ProjectProvenance, Root, SourceLocation, State,
    V, alloc, composition_error, copy_slice, error, lowering::edge,
};
// Bring the `crate::frontend::expression_codes as ec` definitions into this module’s scope.
use crate::frontend::expression_codes as ec;

impl State<'_, '_> {
    /// Retains original immutable-copy occurrences, not arithmetic or deferred value dependencies.
    pub(super) fn source_reuse_edges(
        &mut self,
        owner: &ModuleSymbolIdentity,
        value: &V,
        edges: &mut Vec<ProjectProvenance>,
    ) -> Result<(), E> {
        // Unpack the input into `Some(syntax)` before processing its components.
        let Some(syntax) = self.bindings.get(owner) else {
            return Ok(());
        };
        // Generated expressions have definition/application lineage, not caller-scope source names.
        if !syntax.axes.is_empty() {
            return Ok(());
        }
        self.budget.retain::<super::Lex<'_>>(syntax.tokens.len())?;
        // Make a fallible copy of the selected slice before its borrow ends.
        let tokens = alloc(copy_slice(&syntax.tokens))?;
        // Copy the source declaration together with its original location and owned syntax.
        let root = self.budget.copy_root(&self.resolver.roots[owner])?;
        self.reuse_occurrences(&root, &tokens, value, edges, 1)
    }

    /// Follows only retained construction positions; erased computations never invent reuse edges.
    fn reuse_occurrences(
        &mut self,
        root: &Root,
        tokens: &[super::Lex<'_>],
        value: &V,
        edges: &mut Vec<ProjectProvenance>,
        depth: u64,
    ) -> Result<(), E> {
        // Debit traversal work and observe cancellation before continuing.
        self.budget.charge(tokens.len() as u64 + 1)?;
        // Reject the input when `depth` exceeds `self.budget.expression.syntax_depth`.
        if depth > self.budget.expression.syntax_depth {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, Some(root.location)));
        }
        // Handle the case where `tokens.first().is_some_and(|t| t.spelling` equals `"(")`.
        if tokens.first().is_some_and(|t| t.spelling == "(") {
            // Start the parser cursor at the first unconsumed token.
            let mut cursor = 0;
            // Derive `inner` by calling `super::parser::group` before passing the result onward.
            let inner = super::parser::group(tokens, &mut cursor, "(", ")")?;
            // Handle the case where `cursor` equals `tokens.len()`.
            if cursor == tokens.len() {
                return self.reuse_occurrences(root, inner, value, edges, depth + 1);
            }
        }
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        // Check for the `Ok((alias, name, span))` form before entering this branch.
        if let Ok((alias, name, span)) = super::parser::name(tokens, &mut cursor)
            && cursor == tokens.len()
            && !matches!(name, "true" | "false" | "null")
        {
            // Use `self` as the target.
            let target = self
                .resolver
                .name(root, alias, name, span, false)
                .map_err(composition_error)?;
            // Check `matches!(self.bodies.get(&target), Some(ExpressionBody::Value(_)))` before
            // entering this path.
            if matches!(self.bodies.get(&target), Some(ExpressionBody::Value(_))) {
                self.budget.retain::<ProjectProvenance>(1)?;
                // Visit each `owner` from `[&root.owner, &target]` in its existing order.
                for owner in [&root.owner, &target] {
                    self.budget.bytes(
                        (owner.module().language_behavior_version().len()
                            + owner.module().module_name().len()
                            + owner.declaration_name().len()) as u64,
                    )?;
                }
                edge(
                    &mut self.budget,
                    &root.owner,
                    &target,
                    Edge::Value,
                    SourceLocation::new(root.location.source(), span),
                    edges,
                )?;
            }
            return Ok(());
        }
        // Unpack the input into `(open, close)` before processing its components.
        let (open, close) = match value {
            // Only surviving construction positions justify descending after static normalization.
            V::List(_) => ("[", "]"),
            V::Record(_) | V::Variant { .. } => ("{", "}"),
            _ => return Ok(()),
        };
        // Handle the case where `tokens.first().is_none_or(|t| t.spelling` differs from `open)`.
        if tokens.first().is_none_or(|t| t.spelling != open) {
            return Ok(());
        }
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        // Derive `inner` by calling `super::parser::group` before passing the result onward.
        let inner = super::parser::group(tokens, &mut cursor, open, close)?;
        // Handle the case where `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            return Ok(());
        }
        self.budget.retain::<&[super::Lex<'_>]>(inner.len())?;
        // Derive `parts` by calling `super::parser::split` before passing the result onward.
        let parts = super::parser::split(inner)?;
        // Select the rule for the current form of `value`.
        match value {
            V::List(values) => {
                // Visit each `(tokens, value)` from `parts.iter().zip(values)` in its existing
                // order.
                for (tokens, value) in parts.iter().zip(values) {
                    self.reuse_occurrences(root, tokens, value, edges, depth + 1)?;
                }
            }
            V::Record(fields) => {
                // Visit each `(name, value)` from `fields` in its existing order.
                for (name, value) in fields {
                    self.budget
                        .charge(parts.len() as u64 + name.len() as u64 + 1)?;
                    // Use the value under construction or inspection when `value` supplies it.
                    if let Some(value) = value
                        && let Some(part) = parts
                            .iter()
                            .find(|p| p.first().is_some_and(|t| t.spelling == name))
                    {
                        self.reuse_occurrences(root, &part[2..], value, edges, depth + 1)?;
                    }
                }
            }
            V::Variant { payload, .. } => {
                // Use the part when `parts` supplies it.
                if let Some(part) = parts
                    .iter()
                    .find(|p| p.first().is_some_and(|t| t.spelling == "payload"))
                {
                    self.reuse_occurrences(root, &part[2..], payload, edges, depth + 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
