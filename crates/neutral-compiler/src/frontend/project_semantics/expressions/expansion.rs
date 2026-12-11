// SPDX-License-Identifier: Apache-2.0

//! Definition-scoped applications and checked finite Cartesian enumeration.
//!
//! Templates are typed in definition scope, including unused/private definitions
//! and all branches. Parameters retain declared order, exact types, explicit
//! static/deferred phases and definition-scoped defaults. Applications resolve
//! caller arguments separately, substitute lexical values hygienically and leave
//! no runtime call node. Recursion is rejected through an active-definition stack.
//!
//! Matrices require static finite axes and preflight the full unfiltered Cartesian
//! product before tuple enumeration. Filters/exclusions can remove output but cannot
//! erase visitation costs or renumber original axis positions. Deferred data may
//! populate generated bodies, never choose their count, names or topology. Generated
//! names share the ordinary declaration namespace and preserve original-index suffixes.
//!
//! Nested typing, applications, static checks and copying share persistent expression
//! and expansion allowances. Real application/definition/argument/axis lineage is
//! retained separately from generated semantic identity. Any failure discards the
//! request's unpublished generation instead of returning a partially expanded project.

use super::{
    BindingSyntax, ByteSpan, E, ExpansionAttribution, Expression, ExpressionBody, Frame, Lex,
    Local, MatrixSyntax, ModuleSymbolIdentity, N, ParameterPhase, PublicTemplate, RetainCapacity,
    Root, SourceLocation, State, T, TemplateParameter, V, alloc, composition_error, copy_slice,
    error, grow, parser, symbol,
};
// Bring the `crate::frontend::expression_codes as ec` definitions into this module’s scope.
use crate::frontend::expression_codes as ec;

/// Static axis items and their default introductions in original element order.
struct Axis<'a> {
    /// Source binder name.
    name: &'a str,
    /// Exact element type.
    ty: T,
    /// Clean materialized values used for tuple comparisons.
    values: Vec<V>,
    /// Canonical paths relative to the complete axis list.
    defaults: neutral_semantics::DefaultPaths,
}

impl Axis<'_> {
    /// Reattaches only the original element's defaults to its substitution copy.
    fn mark_defaults(
        &self,
        index: u64,
        value: &mut V,
        budget: &mut super::Budget<'_>,
    ) -> Result<(), E> {
        use neutral_ir::composition::ValuePathSegment::Element;
        if self.defaults.is_empty() {
            return Ok(());
        }
        let element = Element(index);
        budget.charge(2 * (u64::from(self.defaults.len().bit_width()) + 1))?;
        let start = self
            .defaults
            .partition_point(|path| path.first() < Some(&element));
        let end = self
            .defaults
            .partition_point(|path| path.first() <= Some(&element));
        for path in &self.defaults[start..end] {
            super::defaults::mark_value(value, &path[1..], budget)?;
        }
        Ok(())
    }
}

impl<'a> State<'a, '_> {
    /// Resolves exact definition owners using only the captured module import graph.
    fn template_owner(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
    ) -> Result<ModuleSymbolIdentity, E> {
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        // Unpack the input into `(alias, name, _)` before processing its components.
        let (alias, name, _) = parser::name(tokens, &mut cursor)?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, Some(root.location)));
        }
        // Compute the module from `root.owner.module().module_name()`.
        let module = root.owner.module().module_name();
        let target = if let Some(alias) = alias {
            self.resolver
                .graph
                .edges()
                .iter()
                .find(|e| e.from() == module && e.alias() == alias)
                .map(super::graph::Import::target)
                .ok_or_else(|| error(ec::TPL_NAME, Some(root.location)))?
        } else {
            module
        };
        // Use the result of `symbol` for `owner` and propagate any error.
        let owner = symbol(target, name)?;
        // Use `self` as the template.
        let template = self
            .templates
            .get(&owner)
            .ok_or_else(|| error(ec::TPL_NAME, Some(root.location)))?;
        // Reject this case because the template or generated declaration name is unavailable.
        if target != module && !template.root.public {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, Some(root.location)));
        }
        // Return the completed `owner` to the caller.
        Ok(owner)
    }

    /// Types every definition, including unused/private definitions and recursive skipped paths.
    /// Validates a non-callable contract; it does not execute arithmetic in unused bodies.
    pub(super) fn template(&mut self, owner: &ModuleSymbolIdentity) -> Result<(), E> {
        self.in_expansion(|state| state.template_inner(owner))
    }

    /// Definition typing runs inside the caller's persistent expansion counters.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn template_inner(&mut self, owner: &ModuleSymbolIdentity) -> Result<(), E> {
        // Check `self.typed_templates.contains_key(owner)` before entering this path.
        if self.typed_templates.contains_key(owner) {
            return Ok(());
        }
        self.budget.retain::<ModuleSymbolIdentity>(1)?;
        // Check `!alloc(` before entering this path.
        if !alloc(
            self.active_templates
                .insert(self.budget.copy_symbol(owner)?),
        )? {
            return Err(error(ec::TPL_RECURSION, None));
        }
        // Reject the input when `self.active_templates.len() as u64` exceeds
        // `self.budget.expansion.depth`.
        if self.active_templates.len() as u64 > self.budget.expansion.depth {
            // Return the corresponding diagnostic because a finite-expansion allowance has been
            // exhausted.
            return Err(error(ec::TPL_LIMIT, None));
        }
        // Unpack the input into `Some(syntax)` before processing its components.
        let Some(syntax) = self.templates.get(owner) else {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, None));
        };
        // Copy the source declaration together with its original location and owned syntax.
        let root = self.budget.copy_root(&syntax.root)?;
        // Use the result of `copy_tokens` for `body_tokens` and propagate any error.
        let body_tokens = self.budget.copy_tokens(&syntax.body)?;
        // Initialize `parameter_syntax` as an empty collection.
        let mut parameter_syntax = Vec::new();
        self.budget
            .retain::<(&str, ParameterPhase, super::super::TypeExpr, Vec<Lex<'_>>)>(
                syntax.parameters.len(),
            )?;
        // Reserve space for the next entries before extending the collection.
        grow(&mut parameter_syntax, syntax.parameters.len())?;
        // Visit each `p` from `&syntax.parameters` in its existing order.
        for p in &syntax.parameters {
            // Append the constructed entry to `parameter_syntax`.
            parameter_syntax.push((
                p.name,
                p.phase,
                self.budget.copy_syntax_type(&p.ty)?,
                self.budget.copy_tokens(&p.default)?,
            ));
        }
        // Use `self` as the result type.
        let result_type = self
            .resolver
            .ty(
                &root,
                // Select the rule for the current form of `root.ty.as_ref()`.
                match root.ty.as_ref() {
                    Some(ty) => ty,
                    // Report that the template argument violates its type or phase contract for the
                    // `None` case.
                    None => return Err(error(ec::TPL_TYPE, Some(root.location))),
                },
            )
            .map_err(composition_error)?;
        // Initialize `parameters` as an empty collection.
        let mut parameters = Vec::new();
        // Initialize `frames` as an empty collection.
        let mut frames = Vec::new();
        self.budget.retain::<Frame<'_>>(1)?;
        // Reserve space for the next entries before extending the collection.
        grow(&mut frames, 1)?;
        // Append the constructed entry to `frames`.
        frames.push(Vec::new());
        // Use `self.typing_template` as the previous.
        let previous = self.typing_template;
        // Set `self.typing_template` from `true`.
        self.typing_template = true;
        // Visit each `(name, phase, syntax, default_tokens)` from `parameter_syntax` in its
        // existing order.
        for (name, phase, syntax, default_tokens) in parameter_syntax {
            // Use `self` as the resolved or expected type.
            let ty = self
                .resolver
                .ty(&root, &syntax)
                .map_err(composition_error)?;
            // Choose the value for `default` when `default_tokens` is empty.
            let default = if default_tokens.is_empty() {
                None
            } else {
                // Resolve this expression under the current lexical frame and expected type.
                Some(self.expression(&root, &default_tokens, Some(&ty), &mut frames, 1)?)
            };
            self.budget.retain::<Local<'_>>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut frames[0], 1)?;
            // Insert after typing its default, so that default sees earlier parameters, not itself.
            frames[0].push(Local::Bound(name, self.budget.copy_type(&ty)?, phase));
            self.budget.retain::<TemplateParameter>(1)?;
            grow(&mut parameters, 1)?;
            // Append the constructed entry to `parameters`.
            parameters.push(TemplateParameter {
                name: self.budget.copy_text(name)?,
                phase,
                ty,
                default,
            });
        }
        // Resolve this expression under the current lexical frame and expected type.
        let body = self.expression(&root, &body_tokens, Some(&result_type), &mut frames, 1)?;
        // Set `self.typing_template` from `previous`.
        self.typing_template = previous;
        // Remove entries from `self.active_templates` at the selected boundary.
        self.active_templates.remove(owner);
        self.budget.retain::<PublicTemplate>(1)?;
        alloc(self.typed_templates.insert(
            self.budget.copy_symbol(owner)?,
            PublicTemplate {
                identity: self.budget.copy_symbol(owner)?,
                parameters,
                result_type,
                body,
            },
        ))?;
        Ok(())
    }

    /// Lowers one named application without retaining a runtime invocation node.
    pub(super) fn instantiate(
        &mut self,
        caller: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &mut Vec<Frame<'a>>,
        depth: u64,
    ) -> Result<Expression, E> {
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        parser::name(tokens, &mut cursor)?;
        // Use the result of `template_owner` for `owner` and propagate any error.
        let owner = self.template_owner(caller, &tokens[..cursor])?;
        // Read the template application arguments inside their required parentheses.
        let args = parser::group(tokens, &mut cursor, "(", ")")?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the template or matrix clause is
            // malformed.
            return Err(error(ec::TPL_SYNTAX, Some(caller.location)));
        }
        self.application(caller, &owner, args, expected, frames, depth, None)
    }

    /// Checks all arguments/defaults in declared order and substitutes at definition scope.
    /// Caller expressions and definition defaults use separate frames; this is
    /// compile-time substitution, not evaluation under ambient consumer bindings.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)] // Explicit lexical caller/definition frames are kept at this single application boundary.
    fn application(
        &mut self,
        caller: &Root,
        owner: &ModuleSymbolIdentity,
        args: &[Lex<'a>],
        expected: Option<&T>,
        caller_frames: &mut Vec<Frame<'a>>,
        depth: u64,
        axis_indices: Option<&[u64]>,
    ) -> Result<Expression, E> {
        self.in_expansion(|state| {
            state.application_inner(
                caller,
                owner,
                args,
                expected,
                caller_frames,
                depth,
                axis_indices,
            )
        })
    }

    /// Substitution and queued static checks retain the same expansion authority.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn application_inner(
        &mut self,
        caller: &Root,
        owner: &ModuleSymbolIdentity,
        args: &[Lex<'a>],
        expected: Option<&T>,
        caller_frames: &mut Vec<Frame<'a>>,
        depth: u64,
        axis_indices: Option<&[u64]>,
    ) -> Result<Expression, E> {
        // Report an exceeded limit instead of allowing the accumulated count to overflow.
        self.budget.applications = match self.budget.applications.checked_add(1) {
            Some(count) => count,
            // Report that a finite-expansion allowance has been exhausted for the `None` case.
            None => return Err(error(ec::TPL_LIMIT, Some(caller.location))),
        };
        // Check `self.budget.applications > self.budget.expansion.applications || depth >
        // self.budget.expansion.depth` before entering this path.
        if self.budget.applications > self.budget.expansion.applications
            || depth > self.budget.expansion.depth
        {
            // Return the corresponding diagnostic because a finite-expansion allowance has been
            // exhausted.
            return Err(error(ec::TPL_LIMIT, Some(caller.location)));
        }
        self.budget.expansion(1, 0)?;
        self.template(owner)?;
        // Unpack the input into `Some(syntax)` before processing its components.
        let Some(syntax) = self.templates.get(owner) else {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, Some(caller.location)));
        };
        // Retain the definition occurrence separately from the call site for lexical scope and
        // attribution.
        let definition = self.budget.copy_root(&syntax.root)?;
        // Use the result of `copy_tokens` for `body_tokens` and propagate any error.
        let body_tokens = self.budget.copy_tokens(&syntax.body)?;
        // Initialize `parameters` as an empty collection.
        let mut parameters = Vec::new();
        self.budget.retain::<(
            &str,
            ParameterPhase,
            super::super::TypeExpr,
            Vec<Lex<'_>>,
            SourceLocation,
        )>(syntax.parameters.len())?;
        // Reserve space for the next entries before extending the collection.
        grow(&mut parameters, syntax.parameters.len())?;
        // Visit each `p` from `&syntax.parameters` in its existing order.
        for p in &syntax.parameters {
            // Append the constructed entry to `parameters`.
            parameters.push((
                p.name,
                p.phase,
                self.budget.copy_syntax_type(&p.ty)?,
                self.budget.copy_tokens(&p.default)?,
                p.location,
            ));
        }
        // Use `self` as the result type.
        let result_type = self
            .budget
            .copy_type(&self.typed_templates[owner].result_type)?;
        // Reject the input when `expected.is_some_and(|t| *t` differs from `result_type)`.
        if expected.is_some_and(|t| *t != result_type) {
            // Return the corresponding diagnostic because the template argument violates its type
            // or phase contract.
            return Err(error(ec::TPL_TYPE, Some(caller.location)));
        }
        // Initialize `arguments` as an empty collection.
        let mut arguments = Vec::new();
        self.budget.retain::<&[Lex<'_>]>(args.len())?;
        // Visit each `arg` from `parser::split(args)?` in its existing order.
        for arg in parser::split(args)? {
            self.budget
                .charge((parameters.len() + arguments.len()) as u64 + 1)?;
            if arg.len() < 3
                || arg[1].spelling != ":"
                || !parameters.iter().any(|p| p.0 == arg[0].spelling)
                || arguments
                    .iter()
                    .any(|(name, _): &(&str, &[Lex<'_>])| *name == arg[0].spelling)
            {
                // Return the corresponding diagnostic because the template or generated declaration
                // name is unavailable.
                return Err(error(ec::TPL_NAME, Some(caller.location)));
            }
            self.budget.retain::<(&str, &[Lex<'_>])>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut arguments, 1)?;
            // Append the constructed entry to `arguments`.
            arguments.push((arg[0].spelling, &arg[2..]));
        }
        // Derive `previous_root` from `self.application_root.take()`.
        let previous_root = self.application_root.take();
        // Set `self.application_root` from `Some(if let Some(root) = &previous_root {`.
        self.application_root = Some(if let Some(root) = &previous_root {
            // Copy the source declaration together with its original location and owned syntax.
            self.budget.copy_root(root)?
        } else {
            self.budget.copy_root(caller)?
        });
        // Initialize `bound` as an empty collection.
        let mut bound = Vec::new();
        // Initialize `locations` as an empty collection.
        let mut locations = Vec::new();
        self.budget.retain::<Frame<'_>>(1)?;
        // Reserve space for the next entries before extending the collection.
        grow(&mut bound, 1)?;
        // Append the constructed entry to `bound`.
        bound.push(Vec::new());
        // Visit each `(name, phase, syntax, default_tokens, parameter_location)` from `parameters`
        // in its existing order.
        for (name, phase, syntax, default_tokens, parameter_location) in parameters {
            // Use `self` as the resolved or expected type.
            let ty = self
                .resolver
                .ty(&definition, &syntax)
                .map_err(composition_error)?;
            // Unpack the input into `(value, location)` before processing its components.
            let (value, location) =
                // Check for the `Some((_, tokens))` form before entering this branch.
                if let Some((_, tokens)) = arguments.iter().find(|(n, _)| *n == name) {
                    (
                        // Resolve this expression under the current lexical frame and expected
                        // type.
                        self.expression(caller, tokens, Some(&ty), caller_frames, depth + 1)
                            .map_err(|e| {
                                // Handle the case where `e.code` equals `ec::EXP_TYPE`.
                                if e.code == ec::EXP_TYPE {
                                    error(ec::TPL_TYPE, e.location)
                                } else {
                                    e
                                }
                            })?,
                        SourceLocation::new(
                            caller.location.source(),
                            // Select the rule for the current form of `ByteSpan::new(`.
                            match ByteSpan::new(
                                tokens[0].span.start(),
                                // Select the rule for the current form of `tokens.last()`.
                                match tokens.last() {
                                    Some(token) => token.span.end(),
                                    // Report that the template or generated declaration name is
                                    // unavailable for the `None` case.
                                    None => return Err(error(ec::TPL_NAME, Some(caller.location))),
                                },
                            ) {
                                // Return the completed `span` to the caller.
                                Ok(span) => span,
                                // Return the corresponding diagnostic because a finite-expansion
                                // allowance has been exhausted.
                                Err(_) => return Err(error(ec::TPL_LIMIT, Some(caller.location))),
                            },
                        ),
                    )
                // Handle the case where `default_tokens` is not empty.
                } else if !default_tokens.is_empty() {
                    (
                        // Resolve this expression under the current lexical frame and expected
                        // type.
                        self.expression(
                            &definition,
                            &default_tokens,
                            Some(&ty),
                            &mut bound,
                            depth + 1,
                        )?,
                        parameter_location,
                    )
                } else {
                    // Return the corresponding diagnostic because the template or generated
                    // declaration name is unavailable.
                    return Err(error(ec::TPL_NAME, Some(caller.location)));
                };
            // Choose the value for `value` when `phase` equals `ParameterPhase::Static`.
            let value = if phase == ParameterPhase::Static {
                // Check `self.typing_template` before entering this path.
                if self.typing_template {
                    // Reject this case because the template argument violates its type or phase
                    // contract.
                    if !phase_static(&value, caller_frames, &bound) {
                        // Return the corresponding diagnostic because the template argument
                        // violates its type or phase contract.
                        return Err(error(ec::TPL_TYPE, Some(location)));
                    }
                    value
                } else {
                    // Use `self` as the root.
                    let root = self
                        .budget
                        .copy_root(match self.application_root.as_ref() {
                            Some(root) => root,
                            // Report that the template or generated declaration name is unavailable
                            // for the `None` case.
                            None => return Err(error(ec::TPL_NAME, Some(location))),
                        })?;
                    // Use the result of `clone_expression` for `copy` and propagate any error.
                    let copy = self.clone_expression(&value)?;
                    self.budget.retain::<(Root, Expression)>(1)?;
                    // Reserve space for the next entries before extending the collection.
                    grow(&mut self.pending_static, 1)?;
                    // Defer this static check until the full project’s binding graph is available.
                    self.pending_static.push((root, copy));
                    value
                }
            } else {
                value
            };
            self.budget.retain::<SourceLocation>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut locations, 1)?;
            // Append `location` to `locations` in the current order.
            locations.push(location);
            self.budget.retain::<Local<'_>>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut bound[0], 1)?;
            bound[0].push(Local::Value(name, value));
        }
        // Reparse only private syntax at definition scope; substitution cannot capture caller names.
        let result = self.expression(
            &definition,
            &body_tokens,
            Some(&result_type),
            &mut bound,
            depth + 1,
        )?;
        // Check `!self.typing_template` before entering this path.
        if !self.typing_template {
            self.budget.retain::<ExpansionAttribution>(1)?;
            self.budget
                .retain::<u64>(axis_indices.map_or(0, <[u64]>::len))?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut self.expansions, 1)?;
            // Append the constructed entry to `self.expansions`.
            self.expansions.push(ExpansionAttribution {
                owner: self
                    .budget
                    .copy_symbol(match self.application_root.as_ref() {
                        Some(root) => &root.owner,
                        // Report that the template or generated declaration name is unavailable for
                        // the `None` case.
                        None => return Err(error(ec::TPL_NAME, Some(caller.location))),
                    })?,
                application: caller.location,
                definition: definition.location,
                arguments: locations,
                original_axis_indices: axis_indices
                    .map(|indices| alloc(copy_slice(indices)))
                    .transpose()?
                    .unwrap_or_default(),
            });
            // Assemble the inspected from the following inputs.
            let inspected = neutral_ir::expression::inspect_expression_retention(
                &result,
                self.budget.remaining(),
                self.budget.cancel,
            )
            .map_err(|_| error(ec::TPL_LIMIT, Some(caller.location)))?;
            // Debit traversal work and observe cancellation before continuing.
            self.budget.charge(inspected.work)?;
            // Use `inspected.shape.nodes` as the count.
            let count = inspected.shape.nodes;
            // Report an exceeded limit instead of allowing the accumulated count to overflow.
            self.budget.expanded_nodes = match self.budget.expanded_nodes.checked_add(count) {
                Some(count) => count,
                // Report that a finite-expansion allowance has been exhausted for the `None` case.
                None => return Err(error(ec::TPL_LIMIT, Some(caller.location))),
            };
            // Reject the input when `self.budget.expanded_nodes` exceeds
            // `self.budget.expansion.expanded_nodes`.
            if self.budget.expanded_nodes > self.budget.expansion.expanded_nodes {
                // Return the corresponding diagnostic because a finite-expansion allowance has been
                // exhausted.
                return Err(error(ec::TPL_LIMIT, Some(caller.location)));
            }
            self.budget.expansion(count, inspected.retained_bytes)?;
        }
        // Set `self.application_root` from `previous_root`.
        self.application_root = previous_root;
        // Return the completed `result` to the caller.
        Ok(result)
    }

    /// Preflights full static cardinality, then visits original tuples in source axis order.
    #[allow(clippy::too_many_lines)] // Cardinality, filters and original-index publication form one atomic expansion.
    pub(super) fn expand_matrices(&mut self) -> Result<(), E> {
        self.in_expansion(Self::expand_matrices_inner)
    }

    /// Filters and excluded tuples consume work even when they produce no binding.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn expand_matrices_inner(&mut self) -> Result<(), E> {
        // Compute the matrices from `std::mem::take(&mut self.matrices)`.
        let matrices = std::mem::take(&mut self.matrices);
        // Visit each `matrix` from `matrices` in its existing order.
        for matrix in matrices {
            // Use the result of `template_owner` for `owner` and propagate any error.
            let owner = self.template_owner(&matrix.root, &matrix.template)?;
            self.template(&owner)?;
            // Use `self` as the result type.
            let result_type = self
                .budget
                .copy_type(&self.typed_templates[&owner].result_type)?;
            // Initialize `axes` as an empty collection.
            let mut axes = Vec::new();
            // Full unfiltered cardinality is checked before allocating or visiting tuples.
            for (name, tokens) in &matrix.axes {
                // Resolve this expression under the current lexical frame and expected type.
                let value = self.expression(&matrix.root, tokens, None, &mut Vec::new(), 1)?;
                // Unpack the input into `T::List(inner)` before processing its components.
                let T::List(inner) = &value.ty else {
                    // Return the corresponding diagnostic because the matrix axes do not meet the
                    // required static shape.
                    return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
                };
                // Copy the complete type and account for its nested structure.
                let inner = self.budget.copy_type(inner)?;
                // Unpack the input into `Some(V::List(items))` before processing its components.
                let Some((V::List(items), defaults)) =
                    self.materialize(&matrix.root, &value, true)?
                else {
                    // Return the corresponding diagnostic because the template argument violates
                    // its type or phase contract.
                    return Err(error(ec::TPL_TYPE, Some(matrix.root.location)));
                };
                // Reject the input when `items.len() as u64` exceeds
                // `self.budget.expansion.axis_items`.
                if items.len() as u64 > self.budget.expansion.axis_items {
                    // Return the corresponding diagnostic because a finite-expansion allowance has
                    // been exhausted.
                    return Err(error(ec::TPL_LIMIT, Some(matrix.root.location)));
                }
                self.budget.retain::<Axis<'_>>(1)?;
                // Reserve space for the next entries before extending the collection.
                grow(&mut axes, 1)?;
                // Append the constructed entry to `axes`.
                axes.push(Axis {
                    name,
                    ty: inner,
                    values: items,
                    defaults,
                });
            }
            // Convert the product to the representation this operation requires.
            let mut product = u64::from(!axes.iter().any(|axis| axis.values.is_empty()));
            // An empty axis annihilates the product before multiplication, even after large preceding axes.
            for Axis { values, .. } in &axes {
                // Set `product` from `product`.
                product = product
                    .checked_mul(values.len() as u64)
                    .filter(|n| *n <= self.budget.expansion.product_tuples)
                    .ok_or_else(|| error(ec::TPL_LIMIT, Some(matrix.root.location)))?;
            }
            // Report an exceeded limit instead of allowing the accumulated count to overflow.
            self.budget.tuples = match self.budget.tuples.checked_add(product) {
                Some(count) => count,
                // Report that a finite-expansion allowance has been exhausted for the `None` case.
                None => return Err(error(ec::TPL_LIMIT, Some(matrix.root.location))),
            };
            // Reject the input when `self.budget.tuples` exceeds
            // `self.budget.expansion.aggregate_tuples`.
            if self.budget.tuples > self.budget.expansion.aggregate_tuples {
                // Return the corresponding diagnostic because a finite-expansion allowance has been
                // exhausted.
                return Err(error(ec::TPL_LIMIT, Some(matrix.root.location)));
            }
            // Use the result of `exclusions` for `exclusions` and propagate any error.
            let exclusions = self.exclusions(&matrix, &axes)?;
            // Shape validation is independent of retained tuple count, including empty axes.
            let mut axis_frames = Vec::new();
            self.budget.retain::<Frame<'_>>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut axis_frames, 1)?;
            // Append the constructed entry to `axis_frames`.
            axis_frames.push(Vec::new());
            // Visit each `(name, ty, _)` from `&axes` in its existing order.
            for Axis { name, ty, .. } in &axes {
                self.budget.retain::<Local<'_>>(1)?;
                // Reserve space for the next entries before extending the collection.
                grow(&mut axis_frames[0], 1)?;
                axis_frames[0].push(Local::Bound(
                    name,
                    self.budget.copy_type(ty)?,
                    ParameterPhase::Static,
                ));
            }
            // Save the caller’s typing mode and restore it after checking the template.
            let before = self.typing_template;
            // Set `self.typing_template` from `true`.
            self.typing_template = true;
            // Handle the case where `matrix.filter` is not empty.
            if !matrix.filter.is_empty() {
                // Resolve this expression under the current lexical frame and expected type.
                let filter = self.expression(
                    &matrix.root,
                    &matrix.filter,
                    Some(&T::Bool),
                    &mut axis_frames,
                    1,
                )?;
                // Reject this case because the matrix axes do not meet the required static shape.
                if !phase_static(&filter, &axis_frames, &[]) {
                    // Return the corresponding diagnostic because the matrix axes do not meet the
                    // required static shape.
                    return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
                }
            }
            self.application(
                &matrix.root,
                &owner,
                &matrix.arguments,
                Some(&result_type),
                &mut axis_frames,
                1,
                None,
            )?;
            // Set `self.typing_template` from `before`.
            self.typing_template = before;
            // Initialize `indices` as an empty collection.
            let mut indices = Vec::new();
            self.budget.retain::<u64>(axes.len())?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut indices, axes.len())?;
            indices.resize(axes.len(), 0_u64);
            // Visit each `_` from `0..product` in its existing order.
            for _ in 0..product {
                self.budget.expansion(1, 0)?;
                // Initialize `frames` as an empty collection.
                let mut frames = Vec::new();
                self.budget.retain::<Frame<'_>>(1)?;
                // Reserve space for the next entries before extending the collection.
                grow(&mut frames, 1)?;
                // Append the constructed entry to `frames`.
                frames.push(Vec::new());
                // Initialize `tuple` as an empty collection.
                let mut tuple = Vec::new();
                self.budget.retain::<V>(axes.len())?;
                // Reserve space for the next entries before extending the collection.
                grow(&mut tuple, axes.len())?;
                // Visit each `((name, ty, values), index)` from `axes.iter().zip(&indices)` in its
                // existing order.
                for (axis, index) in axes.iter().zip(&indices) {
                    let Axis {
                        name, ty, values, ..
                    } = axis;
                    // Copy the retained value after accounting for its descendants.
                    let mut value = self.budget.copy_value(
                        // Select the rule for the current form of `values.get(match
                        // usize::try_from(*index)`.
                        match values.get(match usize::try_from(*index) {
                            // Return the completed `index` to the caller.
                            Ok(index) => index,
                            // Return the corresponding diagnostic because a finite-expansion
                            // allowance has been exhausted.
                            Err(_) => return Err(error(ec::TPL_LIMIT, Some(matrix.root.location))),
                        }) {
                            Some(value) => value,
                            // Report that a finite-expansion allowance has been exhausted for the
                            // `None` case.
                            None => return Err(error(ec::TPL_LIMIT, Some(matrix.root.location))),
                        },
                    )?;
                    // Copy the retained value after accounting for its descendants.
                    tuple.push(self.budget.copy_value(&value)?);
                    axis.mark_defaults(*index, &mut value, &mut self.budget)?;
                    self.budget.retain::<Local<'_>>(1)?;
                    // Reserve space for the next entries before extending the collection.
                    grow(&mut frames[0], 1)?;
                    frames[0].push(Local::Value(
                        name,
                        Expression {
                            ty: self.budget.copy_type(ty)?,
                            node: N::Value(value),
                        },
                    ));
                }
                // Choose the value for `retain` when `matrix.filter` is empty.
                let retain = if matrix.filter.is_empty() {
                    true
                } else {
                    // Resolve this expression under the current lexical frame and expected type.
                    let filter = self.expression(
                        &matrix.root,
                        &matrix.filter,
                        Some(&T::Bool),
                        &mut frames,
                        1,
                    )?;
                    // Select the rule for the current form of `self.static_value(&matrix.root,
                    // &filter)?`.
                    match self.static_value(&matrix.root, &filter)? {
                        Some(V::Bool(value)) => value,
                        _ => {
                            // Return the corresponding diagnostic because the matrix axes do not
                            // meet the required static shape.
                            return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
                        }
                    }
                };
                // Check `retain && !exclusions.contains(&tuple)` before entering this path.
                if retain && !exclusions.contains(&tuple) {
                    // Report an exceeded limit instead of allowing the accumulated count to
                    // overflow.
                    self.budget.expanded = match self.budget.expanded.checked_add(1) {
                        Some(count) => count,
                        // Report that a finite-expansion allowance has been exhausted for the
                        // `None` case.
                        None => return Err(error(ec::TPL_LIMIT, Some(matrix.root.location))),
                    };
                    // Reject the input when `self.budget.expanded` exceeds
                    // `self.budget.expansion.expanded_bindings`.
                    if self.budget.expanded > self.budget.expansion.expanded_bindings {
                        // Return the corresponding diagnostic because a finite-expansion allowance
                        // has been exhausted.
                        return Err(error(ec::TPL_LIMIT, Some(matrix.root.location)));
                    }
                    // Use `self` as the name.
                    let mut name = self
                        .budget
                        .copy_text(matrix.root.owner.declaration_name())?;
                    // Compute the separator from
                    // `super::expression_profile::MATRIX_INDEX_SEPARATOR`.
                    let separator = super::expression_profile::MATRIX_INDEX_SEPARATOR;
                    // Reserve the same worst-case suffix for every u64 index, independent of tuple values.
                    let index_digits = u64::from(u64::MAX.ilog10()) + 1;
                    // Compute the suffix bytes from `separator.len() as u64 + index_digits`.
                    let suffix_bytes = separator.len() as u64 + index_digits;
                    // Unpack the input into `Some(extra)` before processing its components.
                    let Some(extra) = (indices.len() as u64).checked_mul(suffix_bytes) else {
                        // Return the corresponding diagnostic because a finite-expansion allowance
                        // has been exhausted.
                        return Err(error(ec::TPL_LIMIT, Some(matrix.root.location)));
                    };
                    // Derive `limit` from `self.captured.composition_limits().json.string_bytes()`.
                    let limit = self.captured.composition_limits().json.string_bytes();
                    // Check `(name.len() as u64) .checked_add(extra) .is_none_or(|n| n > limit)`
                    // before entering this path.
                    if (name.len() as u64)
                        .checked_add(extra)
                        .is_none_or(|n| n > limit)
                    {
                        // Return the corresponding diagnostic because a finite-expansion allowance
                        // has been exhausted.
                        return Err(error(ec::TPL_LIMIT, Some(matrix.root.location)));
                    }
                    self.budget.bytes(extra)?;
                    // Reserve the required storage fallibly before writing into the collection.
                    alloc(name.try_retain(match usize::try_from(extra) {
                        // Return the completed `extra` to the caller.
                        Ok(extra) => extra,
                        // Return the corresponding diagnostic because a finite-expansion allowance
                        // has been exhausted.
                        Err(_) => return Err(error(ec::TPL_LIMIT, Some(matrix.root.location))),
                    }))?;
                    // Visit each `index` from `&indices` in its existing order.
                    for index in &indices {
                        // Bring the `std::fmt::Write` definitions into this module’s scope.
                        use std::fmt::Write;
                        // Reject this case because a finite-expansion allowance has been exhausted.
                        if write!(name, "{separator}{index}").is_err() {
                            // Return the corresponding diagnostic because a finite-expansion
                            // allowance has been exhausted.
                            return Err(error(ec::TPL_LIMIT, Some(matrix.root.location)));
                        }
                    }
                    // Create the generated owner in the matrix declaration’s own logical module.
                    let generated = symbol(matrix.root.owner.module().module_name(), &name)?;
                    self.check_name(&generated)?;
                    // Copy the source declaration together with its original location and owned
                    // syntax.
                    let mut root = self.budget.copy_root(&matrix.root)?;
                    // Copy the stable module and declaration identity under the retention budget.
                    root.owner = self.budget.copy_symbol(&generated)?;
                    // Set `root.ty` from `self.templates[&owner]`.
                    root.ty = self.templates[&owner]
                        .root
                        .ty
                        .as_ref()
                        .map(|ty| self.budget.copy_syntax_type(ty))
                        .transpose()?;
                    // The resolved definition-scope result type is retained directly; no alias rebinding.
                    alloc(self.resolver.types.insert(
                        self.budget.copy_symbol(&generated)?,
                        self.budget.copy_type(&result_type)?,
                    ))?;
                    // Register the declaration before later name and type lookups.
                    self.insert_root(root)?;
                    // Copy the source declaration together with its original location and owned
                    // syntax.
                    let mut binding_root = self.budget.copy_root(&matrix.root)?;
                    // Copy the stable module and declaration identity under the retention budget.
                    binding_root.owner = self.budget.copy_symbol(&generated)?;
                    // Assemble the expression from the following inputs.
                    let expression = self.application(
                        &binding_root,
                        &owner,
                        &matrix.arguments,
                        Some(&result_type),
                        &mut frames,
                        1,
                        Some(&indices),
                    )?;
                    alloc(self.bodies.insert(
                        self.budget.copy_symbol(&generated)?,
                        ExpressionBody::Expression(expression),
                    ))?;
                    alloc(self.bindings.insert(
                        generated,
                        BindingSyntax {
                            tokens: Vec::new(),
                            input: false,
                            axes: Vec::new(),
                        },
                    ))?;
                }
                // Mixed-radix counting preserves original axis positions, including filtered tuples.
                for axis in (0..indices.len()).rev() {
                    // Accumulate the current change in the indices[axis].
                    indices[axis] += 1;
                    // Handle the case where `indices[axis]` is below `axes[axis].values.len() as u64`.
                    if indices[axis] < axes[axis].values.len() as u64 {
                        break;
                    }
                    // Set `indices[axis]` from `0`.
                    indices[axis] = 0;
                }
            }
        }
        Ok(())
    }

    /// Checks exact axis coverage, static values and duplicate exclusion tuples.
    fn exclusions(
        &mut self,
        matrix: &MatrixSyntax<'a>,
        axes: &[Axis<'a>],
    ) -> Result<Vec<Vec<V>>, E> {
        // Initialize `exclusions` as an empty collection.
        let mut exclusions = Vec::new();
        // Handle the case where `matrix.exclusions` is empty.
        if matrix.exclusions.is_empty() {
            // Return the completed `exclusions` to the caller.
            return Ok(exclusions);
        }
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        self.budget.retain::<&[Lex<'_>]>(matrix.exclusions.len())?;
        // Read the finite list of exact excluded axis tuples.
        let records = parser::group(&matrix.exclusions, &mut cursor, "[", "]")?;
        // Reject the input when `cursor` differs from `matrix.exclusions.len()`.
        if cursor != matrix.exclusions.len() {
            // Return the corresponding diagnostic because the matrix axes do not meet the required
            // static shape.
            return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
        }
        // Visit each `record` from `parser::split(records)?` in its existing order.
        for record in parser::split(records)? {
            self.budget.retain::<&[Lex<'_>]>(record.len())?;
            // Start the parser cursor at the first unconsumed token.
            let mut cursor = 0;
            // Read each exclusion record’s fields without splitting inside a nested value.
            let fields = parser::split(parser::group(record, &mut cursor, "{", "}")?)?;
            // Reject this case because the matrix axes do not meet the required static shape.
            if cursor != record.len() || fields.len() != axes.len() {
                // Return the corresponding diagnostic because the matrix axes do not meet the
                // required static shape.
                return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
            }
            // Initialize `tuple` as an empty collection.
            let mut tuple = Vec::new();
            self.budget.retain::<V>(axes.len())?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut tuple, axes.len())?;
            // Visit each `(name, ty, values)` from `axes` in its existing order.
            for Axis {
                name, ty, values, ..
            } in axes
            {
                // Debit traversal work and observe cancellation before continuing.
                self.budget.charge(fields.len() as u64 + 1)?;
                // Use `fields` as the members in source order.
                let mut members = fields
                    .iter()
                    .filter(|f| f.first().is_some_and(|t| t.spelling == *name));
                // Unpack the input into `Some(member)` before processing its components.
                let Some(member) = members.next() else {
                    // Return the corresponding diagnostic because the matrix axes do not meet the
                    // required static shape.
                    return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
                };
                // Reject this case because the matrix axes do not meet the required static shape.
                if members.next().is_some() || member.len() < 3 || member[1].spelling != ":" {
                    // Return the corresponding diagnostic because the matrix axes do not meet the
                    // required static shape.
                    return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
                }
                // Unpack the input into `expression` before processing its components.
                let expression =
                    // Resolve this expression under the current lexical frame and expected type.
                    self.expression(&matrix.root, &member[2..], Some(ty), &mut Vec::new(), 1)?;
                // Use `self` as the value under construction or inspection.
                let value = self
                    .static_value(&matrix.root, &expression)?
                    .ok_or_else(|| error(ec::TPL_AXIS, Some(matrix.root.location)))?;
                // Reject this case because the matrix axes do not meet the required static shape.
                if !values.contains(&value) {
                    // Return the corresponding diagnostic because the matrix axes do not meet the
                    // required static shape.
                    return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
                }
                // Append `value` to `tuple` in the current order.
                tuple.push(value);
            }
            // Reject this case because the matrix axes do not meet the required static shape.
            if exclusions.contains(&tuple) {
                // Return the corresponding diagnostic because the matrix axes do not meet the
                // required static shape.
                return Err(error(ec::TPL_AXIS, Some(matrix.root.location)));
            }
            self.budget.retain::<Vec<V>>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut exclusions, 1)?;
            // Append `tuple` to `exclusions` in the current order.
            exclusions.push(tuple);
        }
        // Return the completed `exclusions` to the caller.
        Ok(exclusions)
    }
}

/// Static lexical parameters remain symbolic while typing definitions, without executing them.
fn phase_static(expression: &Expression, caller: &[Frame<'_>], defaults: &[Frame<'_>]) -> bool {
    // Select the rule for the current form of `&expression.node`.
    match &expression.node {
        N::Value(_) => true,
        N::Input(_) | N::Output { .. } => false,
        N::Bound { depth, slot } => {
            // Unpack the input into `(Ok(depth), Ok(slot))` before processing its components.
            let (Ok(depth), Ok(slot)) = (usize::try_from(*depth), usize::try_from(*slot)) else {
                // Finish this check with the result determined by the current branch.
                return false;
            };
            // Derive `frame` based on the variant of `caller.iter().rev().nth(depth)`.
            let frame = match caller.iter().rev().nth(depth) {
                Some(frame) => Some(frame),
                None => defaults.iter().rev().nth(depth),
            };
            frame.and_then(|f| f.get(slot)).is_some_and(|l| {
                matches!(
                    l,
                    Local::Bound(_, _, ParameterPhase::Static)
                        | Local::Value(
                            _,
                            Expression {
                                node: N::Value(_),
                                ..
                            }
                        )
                )
            })
        }
        N::Unary { operand, .. } | N::Text(operand) => phase_static(operand, caller, defaults),
        N::Binary { left, right, .. } => {
            phase_static(left, caller, defaults) && phase_static(right, caller, defaults)
        }
        N::If {
            guard,
            then_branch,
            else_branch,
        } => {
            phase_static(guard, caller, defaults)
                && phase_static(then_branch, caller, defaults)
                && phase_static(else_branch, caller, defaults)
        }
        N::Match { scrutinee, arms } => {
            phase_static(scrutinee, caller, defaults)
                && arms.iter().all(|a| phase_static(&a.body, caller, defaults))
        }
        N::List(items) | N::Interpolate(items) => {
            items.iter().all(|e| phase_static(e, caller, defaults))
        }
        N::Record(fields) => fields
            .iter()
            .all(|(_, e)| e.as_ref().is_none_or(|e| phase_static(e, caller, defaults))),
        N::Variant { payload, .. } => phase_static(payload, caller, defaults),
    }
}
