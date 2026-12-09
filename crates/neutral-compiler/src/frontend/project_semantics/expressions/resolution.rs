// SPDX-License-Identifier: Apache-2.0

//! All-branch typing and stable-name lowering; ordinary reuse is materialized.
//!
//! Binding resolution memoizes request-local meaning and detects cycles before
//! evaluation. Every branch resolves under explicit lexical frames, including
//! branches that static folding will skip. Stable symbols identify dependencies;
//! source aliases never become semantic identities or host lookup instructions.
//!
//! Expression parsing and typing are contextual: explicit expected types resolve
//! empty lists, typed nulls, nominal record/variant construction and inert location
//! literals. Operators require exact operand/result contracts without implicit
//! numeric/string coercions. Both sides and every conditional/match arm are typed
//! here; short-circuit evaluation belongs to the later shared semantic kernel.
//!
//! Ordinary reuse copies a resolved immutable body, while an explicit reference
//! retains an identity target. External input and future output nodes remain data;
//! output selector legality does not prove a value is currently available. Lexical
//! parameter/payload slots are distinct from global symbols, and substitutions lift
//! free frame depths so nested matches cannot capture a caller's binding.
//!
//! All recursive construction and copies debit the persistent request budget.
//! Successful body memoization is request-local; a failed cycle/name/type check
//! discards compilation state instead of publishing a partial body registry.

use super::{
    B, Budget, ClosedValue, E, ExactNumber, Expression, ExpressionBody, FieldPresence, Frame, Lex,
    Local, MatchArm, ModuleSymbolIdentity, N, Op, ParameterPhase, RetainCapacity, Root,
    SelectorSegment, State, T, TryClone, UnaryOperator, V, alloc, boxed, composition_error,
    copy_slice, error, expression_profile, grow, is_protected_name, is_snake_name, parser, text,
};
// Bring the `crate::frontend::expression_codes as ec` definitions into this module’s scope.
use crate::frontend::expression_codes as ec;

impl<'a> State<'a, '_> {
    /// Resolves ordinary reuse once per request and rejects value cycles before evaluation.
    /// Returns an owned budgeted copy; use `ensure_binding` when only completion is needed.
    pub(super) fn binding(&mut self, owner: &ModuleSymbolIdentity) -> Result<ExpressionBody, E> {
        // Resolve the target binding before any caller consumes its body.
        self.ensure_binding(owner)?;
        // Debit traversal work and observe cancellation before continuing.
        self.budget.charge(1)?;
        // Select the rule for the current form of `self.bodies.get(owner)`.
        match self.bodies.get(owner) {
            Some(body) => Ok(match body {
                ExpressionBody::Input => ExpressionBody::Input,
                // Copy the retained value after accounting for its descendants.
                ExpressionBody::Value(v) => ExpressionBody::Value(self.budget.copy_value(v)?),
                ExpressionBody::Expression(e) => {
                    ExpressionBody::Expression(self.budget.copy_expression(e)?)
                }
            }),
            // Report that the requested name cannot be resolved in the current scope for the `None`
            // case.
            None => Err(error(ec::EXP_NAME, None)),
        }
    }

    /// Retains each resolved body once; callers that only require resolution do not copy it.
    pub(super) fn ensure_binding(&mut self, owner: &ModuleSymbolIdentity) -> Result<(), E> {
        // Debit traversal work and observe cancellation before continuing.
        self.budget.charge(1)?;
        // Check `self.bodies.contains_key(owner)` before entering this path.
        if self.bodies.contains_key(owner) {
            return Ok(());
        }
        self.budget.retain::<ModuleSymbolIdentity>(1)?;
        if self.active.len() as u64 >= self.budget.expression.syntax_depth
            || !alloc(self.active.insert(self.budget.copy_symbol(owner)?))?
        {
            return Err(error(ec::EXP_CYCLE, None));
        }
        // Copy the source declaration together with its original location and owned syntax.
        let root = self.budget.copy_root(
            self.resolver
                .roots
                .get(owner)
                .ok_or_else(|| error(ec::EXP_NAME, None))?,
        )?;
        // Use `self` as the source syntax before semantic validation.
        let syntax = self
            .bindings
            .get(owner)
            .ok_or_else(|| error(ec::EXP_NAME, Some(root.location)))?;
        // Use `syntax.input` as the input.
        let input = syntax.input;
        self.budget.retain::<Lex<'_>>(syntax.tokens.len())?;
        // Make a fallible copy of the selected slice before its borrow ends.
        let tokens = alloc(copy_slice(&syntax.tokens))?;
        // Initialize `axes` as an empty collection.
        let mut axes = Vec::new();
        self.budget.retain::<Local<'_>>(syntax.axes.len())?;
        // Reserve space for the next entries before extending the collection.
        grow(&mut axes, syntax.axes.len())?;
        // Visit each `(name, value)` from `&syntax.axes` in its existing order.
        for (name, value) in &syntax.axes {
            // Append the constructed entry to `axes`.
            axes.push(Local::Value(
                name,
                // Copy the typed expression and charge for every retained subtree.
                self.budget.copy_expression(value).map_err(|mut e| {
                    // Set `e.location` from `Some(root.location)`.
                    e.location = Some(root.location);
                    e
                })?,
            ));
        }
        // Copy the complete type and account for its nested structure.
        let ty = self.budget.copy_type(
            self.resolver
                .types
                .get(owner)
                .ok_or_else(|| error(ec::EXP_NAME, Some(root.location)))?,
        )?;
        // Initialize `frames` as an empty collection.
        let mut frames = Vec::new();
        // Handle the case where `axes` is not empty.
        if !axes.is_empty() {
            self.budget.retain::<Frame<'_>>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut frames, 1)?;
            // Append `axes` to `frames` in the current order.
            frames.push(axes);
        }
        // Choose the value for `body` when `input` is true.
        let body = if input {
            ExpressionBody::Input
        } else {
            ExpressionBody::Expression(self.expression(
                &root,
                &tokens,
                Some(&ty),
                &mut frames,
                1,
            )?)
        };
        // Remove entries from `self.active` at the selected boundary.
        self.active.remove(owner);
        // Only completed bodies enter the memo table; active markers are never accepted as results.
        self.budget.retain::<ExpressionBody>(1)?;
        // Copy the stable module and declaration identity under the retention budget.
        alloc(self.bodies.insert(self.budget.copy_symbol(owner)?, body))?;
        Ok(())
    }

    /// Types all branches and lowers contextual syntax into closed ordered expression nodes.
    #[allow(clippy::too_many_lines)] // One closed precedence dispatch preserves branch/type-check order.
    pub(super) fn expression(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &mut Vec<Frame<'a>>,
        depth: u64,
    ) -> Result<Expression, E> {
        // Account for a retained expression node and check its structural depth.
        self.budget.node(depth)?;
        // Reject the input when `tokens` is empty.
        if tokens.is_empty() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // The last weakest operator gives left associativity while groups remain opaque.
        let mut nesting = 0_i64;
        // Initialize the selected to `None` before inspection begins.
        let mut selected = None;
        // Initialize the previous to `None` before inspection begins.
        let mut previous = None;
        // Track ungrouped comparisons so chained comparison and equality are rejected.
        let mut comparison_count = 0;
        // Track angle brackets inside typed output access separately from ordered comparisons.
        let mut generic = 0_u64;
        // Track whether tokens belong to the guard or scrutinee of a primary expression.
        let mut primary_head = false;
        // Visit each `(i, t)` from `tokens.iter().enumerate()` in its existing order.
        for (i, t) in tokens.iter().enumerate() {
            // Handle the case where `generic` exceeds `0`.
            if generic > 0 {
                // Select the rule for the current form of `t.spelling`.
                match t.spelling {
                    "<" => generic += 1,
                    ">" => generic -= 1,
                    _ => {}
                }
                continue;
            }
            // Check `t.spelling == "<" && i > 0 && tokens[i - 1].spelling == "output"` before
            // entering this path.
            if t.spelling == "<" && i > 0 && tokens[i - 1].spelling == "output" {
                // Set `generic` from `1`.
                generic = 1;
                continue;
            }
            // Check `nesting == 0 && matches!(t.spelling, "if" | "match")` before entering this
            // path.
            if nesting == 0 && matches!(t.spelling, "if" | "match") {
                // Set `primary_head` from `true`.
                primary_head = true;
            }
            // Select the rule for the current form of `t.spelling`.
            match t.spelling {
                "{" if nesting == 0 => {
                    // Set `primary_head` from `false`.
                    primary_head = false;
                    // Enter one additional level of nesting.
                    nesting += 1;
                }
                "(" | "[" | "{" => nesting += 1,
                ")" | "]" | "}" => nesting -= 1,
                _ => {}
            }
            // Reject the input when `nesting` is below `0`.
            if nesting < 0 {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, Some(root.location)));
            }
            // Guard/scrutinee operators belong to their primary, not its surrounding expression.
            if nesting != 0 || primary_head {
                continue;
            }
            // Unpack the input into `Some((precedence, operator))` before processing its
            // components.
            let Some((precedence, operator)) = binary(t.spelling) else {
                // Set `previous` from `Some(t.spelling)`.
                previous = Some(t.spelling);
                continue;
            };
            // Check `i == 0 || previous.is_none_or(expects_operand_after)` before entering this
            // path.
            if i == 0 || previous.is_none_or(expects_operand_after) {
                previous = Some(t.spelling);
                continue;
            }
            // Check `precedence.is_comparison()` before entering this path.
            if precedence.is_comparison() {
                // Accumulate the current change in the comparison count.
                comparison_count += 1;
            }
            // Handle the case where `selected.is_none_or(|(_, p, _)| precedence` is at most `p)`.
            if selected.is_none_or(|(_, p, _)| precedence <= p) {
                // Set `selected` from `Some((i, precedence, operator))`.
                selected = Some((i, precedence, operator));
            }
            // Set `previous` from `Some(t.spelling)`.
            previous = Some(t.spelling);
        }
        // Reject this case because the source does not match the expression grammar.
        if nesting != 0 || generic != 0 {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Check for the `Some((i, precedence, operator))` form before entering this branch.
        if let Some((i, precedence, operator)) = selected {
            // Reject this case because the source does not match the expression grammar.
            if precedence.is_comparison() && comparison_count > 1 {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, Some(root.location)));
            }
            // Derive `operand_context` based on the variant of `operator`.
            let operand_context = match operator {
                Op::Add | Op::Subtract | Op::Multiply | Op::Divide => Some(&T::Num),
                Op::And | Op::Or => Some(&T::Bool),
                Op::Concat => expected,
                _ => None,
            };
            // Resolve this expression under the current lexical frame and expected type.
            let left = self.expression(root, &tokens[..i], operand_context, frames, depth + 1)?;
            // Unpack the input into `right` before processing its components.
            let right =
                // Resolve this expression under the current lexical frame and expected type.
                self.expression(root, &tokens[i + 1..], Some(&left.ty), frames, depth + 1)?;
            // Derive `ty` based on the variant of `operator`.
            let ty = match operator {
                Op::Add | Op::Subtract | Op::Multiply | Op::Divide
                    // Check `left.ty == T::Num && right.ty == T::Num =>` before entering this
                    // path.
                    if left.ty == T::Num && right.ty == T::Num =>
                {
                    T::Num
                }
                Op::And | Op::Or if left.ty == T::Bool && right.ty == T::Bool => T::Bool,
                Op::Concat if left.ty == right.ty && matches!(left.ty, T::String | T::List(_)) => {
                    // Copy the complete type and account for its nested structure.
                    self.budget.copy_type(&left.ty)?
                }
                Op::Less | Op::LessEqual | Op::Greater | Op::GreaterEqual
                    // Check `left.ty == right.ty && matches!(left.ty, T::Num | T::String) =>`
                    // before entering this path.
                    if left.ty == right.ty && matches!(left.ty, T::Num | T::String) =>
                {
                    T::Bool
                }
                Op::Equal | Op::NotEqual if left.ty == right.ty => T::Bool,
                // Report that the expression does not have the required resolved type for the `_`
                // case.
                _ => return Err(error(ec::EXP_TYPE, Some(root.location))),
            };
            return Self::checked(
                Expression {
                    ty,
                    node: N::Binary {
                        operator,
                        left: alloc(boxed(left))?,
                        right: alloc(boxed(right))?,
                    },
                },
                expected,
                root,
            );
        }
        // Select the rule for the current form of `tokens[0].spelling`.
        match tokens[0].spelling {
            "!" | "-" => {
                // Choose the value for `operator` when `tokens[0].spelling` equals `"!"`.
                let operator = if tokens[0].spelling == "!" {
                    UnaryOperator::Not
                } else {
                    UnaryOperator::Negate
                };
                // Choose the value for `ty` when `operator` equals `UnaryOperator::Not`.
                let ty = if operator == UnaryOperator::Not {
                    T::Bool
                } else {
                    T::Num
                };
                // Resolve this expression under the current lexical frame and expected type.
                let operand = self.expression(root, &tokens[1..], Some(&ty), frames, depth + 1)?;
                Self::checked(
                    Expression {
                        ty,
                        node: N::Unary {
                            operator,
                            operand: alloc(boxed(operand))?,
                        },
                    },
                    expected,
                    root,
                )
            }
            "(" => {
                // Start the parser cursor at the first unconsumed token.
                let mut cursor = 0;
                // Derive `inner` by calling `parser::group` before passing the result onward.
                let inner = parser::group(tokens, &mut cursor, "(", ")")?;
                // Reject the input when `cursor` differs from `tokens.len()`.
                if cursor != tokens.len() {
                    // Return the corresponding diagnostic because the source does not match the
                    // expression grammar.
                    return Err(error(ec::EXP_SYNTAX, Some(root.location)));
                }
                // Resolve this expression under the current lexical frame and expected type.
                self.expression(root, inner, expected, frames, depth + 1)
            }
            "if" => self.conditional(root, tokens, expected, frames, depth),
            "match" => self.matching(root, tokens, expected, frames, depth),
            "[" => self.list(root, tokens, expected, frames, depth),
            "{" => self.record(root, tokens, expected, frames, depth),
            "text" => {
                // Set the starting position of the next unconsumed token before traversing the
                // input.
                let mut cursor = 1;
                // Derive `inner` by calling `parser::group` before passing the result onward.
                let inner = parser::group(tokens, &mut cursor, "(", ")")?;
                // Reject the input when `cursor` differs from `tokens.len()`.
                if cursor != tokens.len() {
                    // Return the corresponding diagnostic because the source does not match the
                    // expression grammar.
                    return Err(error(ec::EXP_SYNTAX, Some(root.location)));
                }
                // Resolve this expression under the current lexical frame and expected type.
                let operand = self.expression(root, inner, None, frames, depth + 1)?;
                // Reject this case because the expression does not have the required resolved type.
                if !matches!(operand.ty, T::Num | T::Bool | T::String) {
                    // Return the corresponding diagnostic because the expression does not have the
                    // required resolved type.
                    return Err(error(ec::EXP_TYPE, Some(root.location)));
                }
                Self::checked(
                    Expression {
                        ty: T::String,
                        node: N::Text(alloc(boxed(operand))?),
                    },
                    expected,
                    root,
                )
            }
            "output" => self.output(root, tokens, expected),
            "ref" => self.reference(root, tokens, expected),
            "instantiate" => self.instantiate(root, &tokens[1..], expected, frames, depth),
            s if s.starts_with("$\"") => self.interpolate(root, tokens, expected, frames, depth),
            _ => self.leaf(root, tokens, expected, frames),
        }
    }

    /// Requires exact invariant result typing without coercion.
    fn checked(value: Expression, expected: Option<&T>, root: &Root) -> Result<Expression, E> {
        // Reject the input when `expected.is_some_and(|t| *t` differs from `value.ty)`.
        if expected.is_some_and(|t| *t != value.ty) {
            // Return the corresponding diagnostic because the expression does not have the required
            // resolved type.
            return Err(error(ec::EXP_TYPE, Some(root.location)));
        }
        // Return the completed `value` to the caller.
        Ok(value)
    }
    /// Gives literals their exact contextual nullable type when explicitly expected.
    fn literal(
        &mut self,
        ty: T,
        value: V,
        expected: Option<&T>,
        root: &Root,
    ) -> Result<Expression, E> {
        // Derive `ty` based on the variant of `expected`.
        let ty = match expected {
            Some(context @ T::Nullable(inner)) if **inner == ty => {
                // Copy the complete type and account for its nested structure.
                self.budget.copy_type(context)?
            }
            _ => ty,
        };
        Self::checked(
            Expression {
                ty,
                node: N::Value(value),
            },
            expected,
            root,
        )
    }
    /// Resolves scalar literals, lexical slots and ordinary immutable binding reuse.
    #[allow(clippy::too_many_lines)] // Name resolution and its exact source diagnostic stay together.
    fn leaf(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &[Frame<'a>],
    ) -> Result<Expression, E> {
        // Compute the first from `tokens[0].spelling`.
        let first = tokens[0].spelling;
        // Handle the case where `tokens.len()` equals `1`.
        if tokens.len() == 1 {
            // Check `first.starts_with('"')` before entering this path.
            if first.starts_with('"') {
                // Derive `value` by calling `parser::string` before passing the result onward.
                let value = parser::string(first, &mut self.budget)?;
                // Derive `ty` based on the variant of `expected`.
                let ty = match expected {
                    Some(T::Url) => T::Url,
                    Some(T::Path) => T::Path,
                    _ => T::String,
                };
                // Derive `v` based on the variant of `ty`.
                let v = match ty {
                    T::Url => V::Url(value),
                    T::Path => V::Path(value),
                    _ => V::String(value),
                };
                return self.literal(ty, v, expected, root);
            }
            // Check `matches!(first, "true" | "false")` before entering this path.
            if matches!(first, "true" | "false") {
                return self.literal(T::Bool, V::Bool(first == "true"), expected, root);
            }
            // Handle the case where `first` equals `"null"`.
            if first == "null" {
                // Use `expected` as the resolved or expected type.
                let ty = expected
                    .filter(|t| matches!(t, T::Nullable(_)))
                    .ok_or_else(|| error(ec::EXP_TYPE, Some(root.location)))?;
                return Ok(Expression {
                    ty: self.budget.copy_type(ty)?,
                    node: N::Value(V::Null),
                });
            }
            // Check `first.as_bytes().first().is_some_and(u8::is_ascii_digit)` before entering
            // this path.
            if first.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                // Assemble the value under construction or inspection from the following inputs.
                let value = ExactNumber::from_source(
                    first,
                    self.budget.expression.coefficient_digits,
                    self.budget.expression.absolute_scale,
                )
                .map_err(|e| {
                    error(
                        // Handle the case where `e` equals
                        // `neutral_ir::IrError::ExactNumberLimitExceeded`.
                        if e == neutral_ir::IrError::ExactNumberLimitExceeded {
                            ec::EXP_LIMIT
                        } else {
                            ec::EXP_SYNTAX
                        },
                        Some(root.location),
                    )
                })?;
                return self.literal(T::Num, V::Number(value), expected, root);
            }
            // Initialize the lexical depth to `0_u64` before inspection begins.
            let mut lexical_depth = 0_u64;
            // Visit each `frame` from `frames.iter().rev()` in its existing order.
            for frame in frames.iter().rev() {
                // Visit each `(slot, local)` from `frame.iter().enumerate()` in its existing order.
                for (slot, local) in frame.iter().enumerate() {
                    // Select the rule for the current form of `local`.
                    match local {
                        Local::Bound(name, ty, _) if *name == first => {
                            return Self::checked(
                                Expression {
                                    ty: self.budget.copy_type(ty)?,
                                    node: N::Bound {
                                        depth: lexical_depth,
                                        slot: slot as u64,
                                    },
                                },
                                expected,
                                root,
                            );
                        }
                        Local::Value(name, value) if *name == first => {
                            // Unpack the input into `mut value` before processing its components.
                            let mut value =
                                // Copy the typed expression and charge for every retained subtree.
                                self.budget.copy_expression(value).map_err(|mut e| {
                                    // Set `e.location` from `Some(root.location)`.
                                    e.location = Some(root.location);
                                    e
                                })?;
                            lift(&mut value, lexical_depth, 0)?;
                            return Self::checked(value, expected, root);
                        }
                        _ => {}
                    }
                }
                // Check `frame.iter().any(|l| matches!(l, Local::Bound(..)))` before entering this
                // path.
                if frame.iter().any(|l| matches!(l, Local::Bound(..))) {
                    // Accumulate the current change in the lexical depth.
                    lexical_depth += 1;
                }
            }
        }
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        // Unpack the input into `(alias, name, span)` before processing its components.
        let (alias, name, span) = parser::name(tokens, &mut cursor)?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Use `self` as the resolved declaration identity.
        let owner = self
            .resolver
            .name(root, alias, name, span, false)
            .map_err(|e| error(ec::EXP_NAME, e.location))?;
        if self.typing_template
            && self.templates.contains_key(&root.owner)
            && !self.resolver.roots[&owner].public
        {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, Some(root.location)));
        }
        // Copy the complete type and account for its nested structure.
        let ty = self.budget.copy_type(&self.resolver.types[&owner])?;
        // Derive `node` based on the variant of `self.binding(&owner)?`.
        let node = match self.binding(&owner)? {
            // Copy the stable module and declaration identity under the retention budget.
            ExpressionBody::Input => N::Input(self.budget.copy_symbol(&owner)?),
            ExpressionBody::Value(v) => N::Value(v),
            ExpressionBody::Expression(e) => return Self::checked(e, expected, root),
        };
        Self::checked(Expression { ty, node }, expected, root)
    }
    /// Types a Boolean guard and both exact common-result branches.
    /// Does not evaluate the guard: even a statically skipped branch must resolve
    /// its names and match the invariant result type before normalization.
    fn conditional(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &mut Vec<Frame<'a>>,
        depth: u64,
    ) -> Result<Expression, E> {
        // Find the body opener outside the guard or scrutinee’s nested groups.
        let open = first_group(tokens, 1)?;
        // Resolve this expression under the current lexical frame and expected type.
        let guard = self.expression(root, &tokens[1..open], Some(&T::Bool), frames, depth + 1)?;
        // Use `open` as the position of the next unconsumed token.
        let mut cursor = open;
        // Derive `then_tokens` by calling `parser::group` before passing the result onward.
        let then_tokens = parser::group(tokens, &mut cursor, "{", "}")?;
        parser::expect(tokens, &mut cursor, "else")?;
        // Derive `else_tokens` by calling `parser::group` before passing the result onward.
        let else_tokens = parser::group(tokens, &mut cursor, "{", "}")?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Resolve this expression under the current lexical frame and expected type.
        let then_branch = self.expression(root, then_tokens, expected, frames, depth + 1)?;
        // Unpack the input into `else_branch` before processing its components.
        let else_branch =
            // Resolve this expression under the current lexical frame and expected type.
            self.expression(root, else_tokens, Some(&then_branch.ty), frames, depth + 1)?;
        Self::checked(
            Expression {
                ty: self.budget.copy_type(&then_branch.ty)?,
                node: N::If {
                    guard: alloc(boxed(guard))?,
                    then_branch: alloc(boxed(then_branch))?,
                    else_branch: alloc(boxed(else_branch))?,
                },
            },
            expected,
            root,
        )
    }
    /// Types every closed-variant arm with an isolated payload frame and canonical tags.
    fn matching(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &mut Vec<Frame<'a>>,
        depth: u64,
    ) -> Result<Expression, E> {
        // Find the body opener outside the guard or scrutinee’s nested groups.
        let open = first_group(tokens, 1)?;
        // Resolve this expression under the current lexical frame and expected type.
        let scrutinee = self.expression(root, &tokens[1..open], None, frames, depth + 1)?;
        // Unpack the input into `B::Variant(alternatives)` before processing its components.
        let B::Variant(alternatives) = self
            .resolver
            .body(&scrutinee.ty)
            .map_err(composition_error)?
        else {
            // Return the corresponding diagnostic because the expression does not have the required
            // resolved type.
            return Err(error(ec::EXP_TYPE, Some(root.location)));
        };
        // Use `open` as the position of the next unconsumed token.
        let mut cursor = open;
        // Derive `members` by calling `parser::group` before passing the result onward.
        let members = parser::group(tokens, &mut cursor, "{", "}")?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Initialize `arms` as an empty collection.
        let mut arms = Vec::new();
        // Copy the complete type and account for its nested structure.
        let mut result = expected.map(|t| self.budget.copy_type(t)).transpose()?;
        // Visit each `member` from `parser::split(members)?` in its existing order.
        for member in parser::split(members)? {
            // Unpack the input into `Some(first)` before processing its components.
            let Some(first) = member.first() else {
                // Return the corresponding diagnostic because the variant match does not meet the
                // arm contract.
                return Err(error(ec::EXP_MATCH, Some(root.location)));
            };
            // Use `first.spelling` as the tag.
            let tag = first.spelling;
            // Use `alternatives` as the alternative.
            let alternative = alternatives
                .iter()
                .find(|a| a.tag == tag)
                .ok_or_else(|| error(ec::EXP_MATCH, Some(root.location)))?;
            // Reject the input when `arms.iter().any(|a: &MatchArm| a.tag` equals `tag)`.
            if arms.iter().any(|a: &MatchArm| a.tag == tag) {
                // Return the corresponding diagnostic because the variant match does not meet the
                // arm contract.
                return Err(error(ec::EXP_MATCH, Some(root.location)));
            }
            // Set the starting index before traversing the input.
            let mut i = 1;
            // Derive `binder` by calling `parser::group` before passing the result onward.
            let binder = parser::group(member, &mut i, "(", ")")?;
            // Check `binder.len() != 1 || !is_snake_name(binder[0].spelling) ||
            // is_protected_name(binder[0].spelling)` before entering this path.
            if binder.len() != 1
                || !is_snake_name(binder[0].spelling)
                || is_protected_name(binder[0].spelling)
            {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, Some(root.location)));
            }
            parser::expect(member, &mut i, "=>")?;
            // Initialize `frame` as an empty collection.
            let mut frame = Vec::new();
            // Reserve space for the next entries before extending the collection.
            grow(&mut frame, 1)?;
            // Append the constructed entry to `frame`.
            frame.push(Local::Bound(
                binder[0].spelling,
                self.budget.copy_type(&alternative.ty)?,
                ParameterPhase::Deferred,
            ));
            // Reserve space for the next entries before extending the collection.
            grow(frames, 1)?;
            // Append `frame` to `frames` in the current order.
            frames.push(frame);
            // Each arm sees its own payload frame; sibling binder names cannot leak across arms.
            let body = self.expression(root, &member[i..], result.as_ref(), frames, depth + 1)?;
            // Remove the last entry from `frames`.
            frames.pop();
            // Handle the case where `result` is absent.
            if result.is_none() {
                // Copy the complete type and account for its nested structure.
                result = Some(self.budget.copy_type(&body.ty)?);
            }
            // Reserve space for the next entries before extending the collection.
            grow(&mut arms, 1)?;
            // Append the constructed entry to `arms`.
            arms.push(MatchArm {
                tag: alloc(text(tag))?,
                payload_type: self.budget.copy_type(&alternative.ty)?,
                body,
            });
        }
        // Reject the input when `arms.len()` differs from `alternatives.len()`.
        if arms.len() != alternatives.len() {
            // Return the corresponding diagnostic because the variant match does not meet the arm
            // contract.
            return Err(error(ec::EXP_MATCH, Some(root.location)));
        }
        // Apply the explicit canonical ordering before publishing this collection.
        arms.sort_unstable_by(|a, b| a.tag.cmp(&b.tag));
        // Unpack the input into `Some(ty)` before processing its components.
        let Some(ty) = result else {
            // Return the corresponding diagnostic because the variant match does not meet the arm
            // contract.
            return Err(error(ec::EXP_MATCH, Some(root.location)));
        };
        Ok(Expression {
            ty,
            node: N::Match {
                scrutinee: alloc(boxed(scrutinee))?,
                arms,
            },
        })
    }
    /// Constructs an ordered homogeneous list; empty lists require a contextual element type.
    fn list(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &mut Vec<Frame<'a>>,
        depth: u64,
    ) -> Result<Expression, E> {
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        // Derive `items` by calling `parser::group` before passing the result onward.
        let items = parser::group(tokens, &mut cursor, "[", "]")?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Derive `inner` based on the variant of `expected`.
        let inner = match expected {
            Some(T::List(t)) => Some(t.as_ref()),
            Some(T::Nullable(t)) => match t.as_ref() {
                T::List(i) => Some(i.as_ref()),
                _ => None,
            },
            _ => None,
        };
        // Copy the complete type and account for its nested structure.
        let mut element = inner.map(|t| self.budget.copy_type(t)).transpose()?;
        // Initialize `values` as an empty collection.
        let mut values = Vec::new();
        // Visit each `item` from `parser::split(items)?` in its existing order.
        for item in parser::split(items)? {
            // Resolve this expression under the current lexical frame and expected type.
            let expression = self.expression(root, item, element.as_ref(), frames, depth + 1)?;
            // Handle the case where `element` is absent.
            if element.is_none() {
                // Copy the complete type and account for its nested structure.
                element = Some(self.budget.copy_type(&expression.ty)?);
            }
            // Reserve space for the next entries before extending the collection.
            grow(&mut values, 1)?;
            // Append `expression` to `values` in the current order.
            values.push(expression);
        }
        // Assemble the resolved or expected type from the following inputs.
        let ty = T::List(alloc(boxed(
            element.ok_or_else(|| error(ec::EXP_TYPE, Some(root.location)))?,
        ))?);
        // Derive `ty` based on the variant of `expected`.
        let ty = match expected {
            Some(context @ T::Nullable(inner)) if **inner == ty => {
                // Copy the complete type and account for its nested structure.
                self.budget.copy_type(context)?
            }
            _ => ty,
        };
        Self::checked(
            Expression {
                ty,
                node: N::List(values),
            },
            expected,
            root,
        )
    }
    /// Constructs exact nominal fields/alternatives and materializes closed defaults.
    fn record(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &mut Vec<Frame<'a>>,
        depth: u64,
    ) -> Result<Expression, E> {
        // Use the result of `ok_or_else` for `ty` and propagate any error.
        let ty = expected.ok_or_else(|| error(ec::EXP_TYPE, Some(root.location)))?;
        // Derive `nominal` based on the variant of `ty`.
        let nominal = match ty {
            T::Nullable(t) => t.as_ref(),
            t => t,
        };
        // Use the result of `body` for `body` and propagate any error.
        let body = self.resolver.body(nominal).map_err(composition_error)?;
        // Start the parser cursor at the first unconsumed token.
        let mut cursor = 0;
        // Derive `contents` by calling `parser::group` before passing the result onward.
        let contents = parser::group(tokens, &mut cursor, "{", "}")?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Derive `members` by calling `parser::split` before passing the result onward.
        let members = parser::split(contents)?;
        // Initialize `supplied` as an empty collection.
        let mut supplied = Vec::new();
        // Visit each `member` from `members` in its existing order.
        for member in members {
            // Check `member.len() < 3 || member[1].spelling != ":" ||
            // !parser::identifier(member[0].spelling) || supplied` before entering this path.
            if member.len() < 3
                || member[1].spelling != ":"
                || !parser::identifier(member[0].spelling)
                || supplied
                    .iter()
                    .any(|(name, _): &(&str, &[Lex<'_>])| *name == member[0].spelling)
            {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, Some(root.location)));
            }
            // Reserve space for the next entries before extending the collection.
            grow(&mut supplied, 1)?;
            // Append the constructed entry to `supplied`.
            supplied.push((member[0].spelling, &member[2..]));
        }
        // Derive `node` based on the variant of `body`.
        let node = match body {
            B::Variant(alternatives) => {
                // Reject the input when `supplied.len()` differs from `2`.
                if supplied.len() != 2 {
                    // Return the corresponding diagnostic because the expression does not have the
                    // required resolved type.
                    return Err(error(ec::EXP_TYPE, Some(root.location)));
                }
                // Use `supplied` as the tag tokens.
                let tag_tokens = supplied
                    .iter()
                    .find(|(n, _)| *n == "tag")
                    .map(|(_, v)| *v)
                    .ok_or_else(|| error(ec::EXP_TYPE, Some(root.location)))?;
                // Reject the input when `tag_tokens.len()` differs from `1`.
                if tag_tokens.len() != 1 {
                    // Return the corresponding diagnostic because the expression does not have the
                    // required resolved type.
                    return Err(error(ec::EXP_TYPE, Some(root.location)));
                }
                // Derive `tag` by calling `parser::string` before passing the result onward.
                let tag = parser::string(tag_tokens[0].spelling, &mut self.budget)?;
                // Use `supplied` as the payload tokens.
                let payload_tokens = supplied
                    .iter()
                    .find(|(n, _)| *n == "payload")
                    .map(|(_, v)| *v)
                    .ok_or_else(|| error(ec::EXP_TYPE, Some(root.location)))?;
                // Borrow `alternatives` for use as the payload type.
                let payload_type = &alternatives
                    .iter()
                    .find(|a| a.tag == tag)
                    .ok_or_else(|| error(ec::EXP_TYPE, Some(root.location)))?
                    .ty;
                // Unpack the input into `payload` before processing its components.
                let payload =
                    // Resolve this expression under the current lexical frame and expected type.
                    self.expression(root, payload_tokens, Some(payload_type), frames, depth + 1)?;
                N::Variant {
                    tag,
                    payload: alloc(boxed(payload))?,
                }
            }
            B::Record(fields) => {
                // Check `supplied .iter() .any(|(n, _)| !fields.iter().any(|f| f.name == *n))`
                // before entering this path.
                if supplied
                    .iter()
                    .any(|(n, _)| !fields.iter().any(|f| f.name == *n))
                {
                    // Return the corresponding diagnostic because the expression does not have the
                    // required resolved type.
                    return Err(error(ec::EXP_TYPE, Some(root.location)));
                }
                // Initialize `values` as an empty collection.
                let mut values = Vec::new();
                // Reserve space for the next entries before extending the collection.
                grow(&mut values, fields.len())?;
                // Visit each `field` from `fields` in its existing order.
                for field in fields {
                    let value = if let Some((_, tokens)) =
                        supplied.iter().find(|(n, _)| *n == field.name)
                    {
                        // Resolve this expression under the current lexical frame and expected
                        // type.
                        Some(self.expression(root, tokens, Some(&field.ty), frames, depth + 1)?)
                    } else {
                        // Select the rule for the current form of `field.presence`.
                        match field.presence {
                            FieldPresence::Required => {
                                // Return the corresponding diagnostic because the expression does
                                // not have the required resolved type.
                                return Err(error(ec::EXP_TYPE, Some(root.location)));
                            }
                            FieldPresence::Optional => None,
                            FieldPresence::Defaulted => {
                                // Unpack the input into `Some(default)` before processing its
                                // components.
                                let Some(default) = field.default.as_ref() else {
                                    // Return the corresponding diagnostic because the expression
                                    // does not have the required resolved type.
                                    return Err(error(ec::EXP_TYPE, Some(root.location)));
                                };
                                Some(Expression {
                                    ty: self.budget.copy_type(&field.ty)?,
                                    node: N::Value(closed_binding(default, &mut self.budget)?),
                                })
                            }
                        }
                    };
                    // Append the constructed entry to `values`.
                    values.push((field.name, value));
                }
                N::Record(values)
            }
        };
        Ok(Expression {
            ty: self.budget.copy_type(ty)?,
            node,
        })
    }
    /// Retains an identity-only reference without evaluating its target.
    fn reference(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
    ) -> Result<Expression, E> {
        // Set the starting position of the next unconsumed token before traversing the input.
        let mut cursor = 1;
        // Read the template application arguments inside their required parentheses.
        let args = parser::group(tokens, &mut cursor, "(", ")")?;
        // Reject the input when `cursor` differs from `tokens.len()`.
        if cursor != tokens.len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Start scanning at the first byte or token in the supplied range.
        let mut i = 0;
        // Unpack the input into `(alias, name, span)` before processing its components.
        let (alias, name, span) = parser::name(args, &mut i)?;
        // Reject the input when `i` differs from `args.len()`.
        if i != args.len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Use `self` as the resolved declaration identity.
        let owner = self
            .resolver
            .name(root, alias, name, span, false)
            .map_err(|e| error(ec::EXP_NAME, e.location))?;
        if self.typing_template
            && self.templates.contains_key(&root.owner)
            && !self.resolver.roots[&owner].public
        {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, Some(root.location)));
        }
        // Assemble the resolved or expected type from the following inputs.
        let ty = T::Ref(alloc(boxed(
            self.budget.copy_type(&self.resolver.types[&owner])?,
        ))?);
        self.literal(ty, V::Reference(owner), expected, root)
    }
    /// Parses explicit future output/result/selector contracts without acquisition.
    #[allow(clippy::too_many_lines)] // Exact typed selector grammar is validated as one source operation.
    fn output(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
    ) -> Result<Expression, E> {
        // Set the starting position of the next unconsumed token before traversing the input.
        let mut cursor = 1;
        // Derive `type_tokens` by calling `parser::group` before passing the result onward.
        let type_tokens = parser::group(tokens, &mut cursor, "<", ">")?;
        // Unpack the input into `Some(source)` before processing its components.
        let Some(source) = self
            .captured
            .sources()
            .iter()
            .find(|s| s.digest() == root.location.source())
        else {
            // Return the corresponding diagnostic because the requested name cannot be resolved in
            // the current scope.
            return Err(error(ec::EXP_NAME, Some(root.location)));
        };
        // Use the result of `bytes` for `syntax` and propagate any error.
        let syntax = parser::ty(type_tokens, source.bytes())?;
        // Use the result of `ty` for `ty` and propagate any error.
        let ty = self.resolver.ty(root, &syntax).map_err(composition_error)?;
        // Derive `args` by calling `parser::split` before passing the result onward.
        let args = parser::split(parser::group(tokens, &mut cursor, "(", ")")?)?;
        // Reject this case because the source does not match the expression grammar.
        if cursor != tokens.len() || args.len() != 3 {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Use the result of `reference` for `target_expr` and propagate any error.
        let target_expr = self.reference(root, args[0], None)?;
        // Unpack the input into `N::Value(V::Reference(target))` before processing its components.
        let N::Value(V::Reference(target)) = target_expr.node else {
            // Return the corresponding diagnostic because the expression does not have the required
            // resolved type.
            return Err(error(ec::EXP_TYPE, Some(root.location)));
        };
        // Check `!self.resolver.roots[&target].public || !matches!(` before entering this path.
        if !self.resolver.roots[&target].public
            || !matches!(
                self.resolver.types[&target],
                T::Nominal(_) | T::VocabularyNominal { .. }
            )
        {
            // Return the corresponding diagnostic because the requested name cannot be resolved in
            // the current scope.
            return Err(error(ec::EXP_NAME, Some(root.location)));
        }
        // Use the result of `bytes` for `result_syntax` and propagate any error.
        let result_syntax = parser::ty(args[1], source.bytes())?;
        // Use `self` as the result type.
        let result_type = self
            .resolver
            .ty(root, &result_syntax)
            .map_err(composition_error)?;
        // Reject this case because the expression does not have the required resolved type.
        if !matches!(result_type, T::Nominal(_) | T::VocabularyNominal { .. }) {
            // Return the corresponding diagnostic because the expression does not have the required
            // resolved type.
            return Err(error(ec::EXP_TYPE, Some(root.location)));
        }
        // Initialize `selector` as an empty collection.
        let mut selector = Vec::new();
        // Start scanning at the first byte or token in the supplied range.
        let mut i = 0;
        // Derive `segments` by calling `parser::group` before passing the result onward.
        let segments = parser::group(args[2], &mut i, "[", "]")?;
        // Reject the input when `i` differs from `args[2].len()`.
        if i != args[2].len() {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Visit each `segment` from `parser::split(segments)?` in its existing order.
        for segment in parser::split(segments)? {
            // Start scanning at the first byte or token in the supplied range.
            let mut i = 0;
            // Derive `fields` by calling `parser::group` before passing the result onward.
            let fields = parser::group(segment, &mut i, "{", "}")?;
            // Reject the input when `i` differs from `segment.len()`.
            if i != segment.len() {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, Some(root.location)));
            }
            // Derive `fields` by calling `parser::split` before passing the result onward.
            let fields = parser::split(fields)?;
            // Reject the input when `fields.len()` differs from `2`.
            if fields.len() != 2 {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, Some(root.location)));
            }
            // Initialize the kind to `None` before inspection begins.
            let mut kind = None;
            // Initialize the name to `None` before inspection begins.
            let mut name = None;
            // Initialize the current position in the input or table to `None` before inspection
            // begins.
            let mut index = None;
            // Visit each `field` from `fields` in its existing order.
            for field in fields {
                // Reject this case because the source does not match the expression grammar.
                if field.len() != 3 || field[1].spelling != ":" {
                    // Return the corresponding diagnostic because the source does not match the
                    // expression grammar.
                    return Err(error(ec::EXP_SYNTAX, Some(root.location)));
                }
                // Select the rule for the current form of `field[0].spelling`.
                match field[0].spelling {
                    "kind" if kind.is_none() => {
                        // Set `kind` from `Some(parser::string(field[2].spelling, &mut
                        // self.budget)?)`.
                        kind = Some(parser::string(field[2].spelling, &mut self.budget)?);
                    }
                    "name" if name.is_none() => {
                        // Set `name` from `Some(parser::string(field[2].spelling, &mut
                        // self.budget)?)`.
                        name = Some(parser::string(field[2].spelling, &mut self.budget)?);
                    }
                    "index" if index.is_none() => {
                        // Set `index` from `Some(`.
                        index = Some(
                            field[2]
                                .spelling
                                .parse::<u32>()
                                .map_err(|_| error(ec::EXP_RESTRICTION, Some(root.location)))?,
                        );
                    }
                    _ => {
                        // Return the corresponding diagnostic because the source does not match the
                        // expression grammar.
                        return Err(error(ec::EXP_SYNTAX, Some(root.location)));
                    }
                }
            }
            // Derive `segment` based on the variant of `(kind.as_deref(), name, index)`.
            let segment = match (kind.as_deref(), name, index) {
                (Some("field"), Some(name), None) => SelectorSegment::Field(name),
                (Some("alternative"), Some(name), None) => SelectorSegment::Alternative(name),
                (Some("index"), None, Some(index)) => SelectorSegment::Index(index),
                _ => {
                    return Err(error(ec::EXP_RESTRICTION, Some(root.location)));
                }
            };
            // Reject the input when `selector.len()` is at least
            // `expression_profile::MAX_SELECTOR_SEGMENTS`.
            if selector.len() >= expression_profile::MAX_SELECTOR_SEGMENTS {
                // Return the corresponding diagnostic because an expression resource allowance has
                // been exhausted.
                return Err(error(ec::EXP_LIMIT, Some(root.location)));
            }
            // Reserve space for the next entries before extending the collection.
            grow(&mut selector, 1)?;
            // Append `segment` to `selector` in the current order.
            selector.push(segment);
        }
        Self::checked(
            Expression {
                ty,
                node: N::Output {
                    target,
                    result_type,
                    selector,
                },
            },
            expected,
            root,
        )
    }
    /// Parses inserted string expressions with the same contextual expression parser.
    fn interpolate(
        &mut self,
        root: &Root,
        tokens: &[Lex<'a>],
        expected: Option<&T>,
        frames: &mut Vec<Frame<'a>>,
        depth: u64,
    ) -> Result<Expression, E> {
        // Reject the input when `tokens.len()` differs from `1`.
        if tokens.len() != 1 {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, Some(root.location)));
        }
        // Compute the raw from `tokens[0].spelling`.
        let raw = tokens[0].spelling;
        // Compute the byte buffer for this step from `raw.as_bytes()`.
        let bytes = raw.as_bytes();
        // Initialize `items` as an empty collection.
        let mut items = Vec::new();
        // Use `2` as the index.
        let mut i = 2;
        // Use `i` as the start.
        let mut start = i;
        // Continue the traversal while `i + 1` is below `bytes.len()`.
        while i + 1 < bytes.len() {
            // Debit traversal work and observe cancellation before continuing.
            self.budget.charge(1)?;
            // Handle the case where `bytes[i]` equals `b'\\'`.
            if bytes[i] == b'\\' {
                // Advance `i` past the consumed input.
                i += 2;
                continue;
            }
            // Check `bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{')` before entering this
            // path.
            if bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{') {
                // Handle the case where `i` exceeds `start`.
                if i > start {
                    // Reserve space for the next entries before extending the collection.
                    grow(&mut items, 1)?;
                    // Append the constructed entry to `items`.
                    items.push(Expression {
                        ty: T::String,
                        node: N::Value(V::String(interpolation_text(
                            &raw[start..i],
                            &mut self.budget,
                        )?)),
                    });
                }
                // Derive `end` by calling `parser::interpolation_end` before passing the result
                // onward.
                let end = parser::interpolation_end(raw, i + 2, &mut self.budget)?;
                // Unpack the input into `Ok(offset)` before processing its components.
                let Ok(offset) = usize::try_from(tokens[0].span.start()) else {
                    // Return the corresponding diagnostic because an expression resource allowance
                    // has been exhausted.
                    return Err(error(ec::EXP_LIMIT, Some(root.location)));
                };
                // Unpack the input into `Some(offset)` before processing its components.
                let Some(offset) = offset.checked_add(i + 2) else {
                    // Return the corresponding diagnostic because an expression resource allowance
                    // has been exhausted.
                    return Err(error(ec::EXP_LIMIT, Some(root.location)));
                };
                // Derive `inner` by calling `parser::lex` before passing the result onward.
                let mut inner = parser::lex(&bytes[i + 2..end], offset, &mut self.budget)?;
                // An interpolation contains one expression, so its physical line endings are layout.
                inner.retain(|token| !token.spelling.starts_with(['\n', '\r']));
                // Unpack the input into `expression` before processing its components.
                let expression =
                    // Resolve this expression under the current lexical frame and expected type.
                    self.expression(root, &inner, Some(&T::String), frames, depth + 1)?;
                // Reserve space for the next entries before extending the collection.
                grow(&mut items, 1)?;
                // Append `expression` to `items` in the current order.
                items.push(expression);
                // Set `i` from `end + 1`.
                i = end + 1;
                // Set `start` from `i`.
                start = i;
            } else {
                // Advance `i` past the consumed input.
                i += 1;
            }
        }
        // Check `start < bytes.len() - 1 || items.is_empty()` before entering this path.
        if start < bytes.len() - 1 || items.is_empty() {
            // Reserve space for the next entries before extending the collection.
            grow(&mut items, 1)?;
            // Append the constructed entry to `items`.
            items.push(Expression {
                ty: T::String,
                node: N::Value(V::String(interpolation_text(
                    &raw[start..bytes.len() - 1],
                    &mut self.budget,
                )?)),
            });
        }
        Self::checked(
            Expression {
                ty: T::String,
                node: N::Interpolate(items),
            },
            expected,
            root,
        )
    }
}

/// Whether a preceding token leaves the parser expecting an operand rather than an infix operator.
///
/// Binary operators share the precedence classifier; only delimiters and the
/// prefix-only Boolean operator need separate recognition here.
fn expects_operand_after(spelling: &str) -> bool {
    binary(spelling).is_some() || matches!(spelling, "(" | "[" | "{" | "," | ":" | "=>" | "!")
}

/// Grammar binding order from weakest to strongest; enum order is not a wire representation.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Precedence {
    /// Boolean disjunction.
    Disjunction,
    /// Boolean conjunction.
    Conjunction,
    /// Typed equality and inequality.
    Equality,
    /// Ordered numeric/string comparisons.
    Relational,
    /// String/list construction.
    Concatenation,
    /// Addition and subtraction.
    Additive,
    /// Multiplication and division.
    Multiplicative,
}

impl Precedence {
    /// Comparisons cannot chain in one ungrouped expression, even across equality/ordering classes.
    const fn is_comparison(self) -> bool {
        matches!(self, Self::Equality | Self::Relational)
    }
}

/// Frozen precedence and closed operator tags; no host operation dispatch is possible.
fn binary(spelling: &str) -> Option<(Precedence, Op)> {
    Some(match spelling {
        "||" => (Precedence::Disjunction, Op::Or),
        "&&" => (Precedence::Conjunction, Op::And),
        "==" => (Precedence::Equality, Op::Equal),
        "!=" => (Precedence::Equality, Op::NotEqual),
        "<" => (Precedence::Relational, Op::Less),
        "<=" => (Precedence::Relational, Op::LessEqual),
        ">" => (Precedence::Relational, Op::Greater),
        ">=" => (Precedence::Relational, Op::GreaterEqual),
        "++" => (Precedence::Concatenation, Op::Concat),
        "+" => (Precedence::Additive, Op::Add),
        "-" => (Precedence::Additive, Op::Subtract),
        "*" => (Precedence::Multiplicative, Op::Multiply),
        "/" => (Precedence::Multiplicative, Op::Divide),
        _ => return None,
    })
}
/// Lifts only free lexical references; local payload frames keep their original slots.
/// `cutoff` counts frames introduced inside the substituted tree. References below
/// it are locally bound; references at/above it must move outward by `amount`.
fn lift(expression: &mut Expression, amount: u64, cutoff: u64) -> Result<(), E> {
    // Select the rule for the current form of `&mut expression.node`.
    match &mut expression.node {
        N::Bound { depth, .. } if *depth >= cutoff => {
            *depth = depth
                .checked_add(amount)
                .ok_or_else(|| error(ec::EXP_LIMIT, None))?;
        }
        N::Unary { operand, .. } | N::Text(operand) => lift(operand, amount, cutoff)?,
        N::Binary { left, right, .. } => {
            lift(left, amount, cutoff)?;
            lift(right, amount, cutoff)?;
        }
        N::If {
            guard,
            then_branch,
            else_branch,
        } => {
            lift(guard, amount, cutoff)?;
            lift(then_branch, amount, cutoff)?;
            lift(else_branch, amount, cutoff)?;
        }
        N::Match { scrutinee, arms } => {
            lift(scrutinee, amount, cutoff)?;
            // Visit each `arm` from `arms` in its existing order.
            for arm in arms {
                // An arm adds one payload frame; do not shift references owned by that frame.
                lift(&mut arm.body, amount, cutoff + 1)?;
            }
        }
        N::List(items) | N::Interpolate(items) => {
            // Visit each `item` from `items` in its existing order.
            for item in items {
                lift(item, amount, cutoff)?;
            }
        }
        N::Record(fields) => {
            // Visit each `(_, item)` from `fields` in its existing order.
            for (_, item) in fields {
                // Use the item when `item` supplies it.
                if let Some(item) = item {
                    lift(item, amount, cutoff)?;
                }
            }
        }
        N::Variant { payload, .. } => lift(payload, amount, cutoff)?,
        _ => {}
    }
    Ok(())
}
/// Finds the first guard/scrutinee body brace outside primary groups.
fn first_group(tokens: &[Lex<'_>], start: usize) -> Result<usize, E> {
    // Initialize the nesting to `0` before inspection begins.
    let mut nesting = 0;
    // Visit each `(i, t)` from `tokens.iter().enumerate().skip(start)` in its existing order.
    for (i, t) in tokens.iter().enumerate().skip(start) {
        // Select the rule for the current form of `t.spelling`.
        match t.spelling {
            "(" | "[" => nesting += 1,
            ")" | "]" => nesting -= 1,
            "{" if nesting == 0 => return Ok(i),
            _ => {}
        }
    }
    // Return the corresponding diagnostic because the source does not match the expression grammar.
    Err(error(ec::EXP_SYNTAX, None))
}
/// Preserves ordinary string escapes plus the frozen escaped interpolation opener.
fn interpolation_text(raw: &str, budget: &mut Budget<'_>) -> Result<String, E> {
    budget.bytes(raw.len() as u64 + 2)?;
    // Initialize `literal` as an empty collection.
    let mut literal = String::new();
    // Reserve the required storage fallibly before writing into the collection.
    alloc(literal.try_retain(raw.len() + 2))?;
    // Append the constructed entry to `literal`.
    literal.push('"');
    // Start scanning at the first byte or token in the supplied range.
    let mut i = 0;
    // Continue the traversal while `i` is below `raw.len()`.
    while i < raw.len() {
        if raw.as_bytes()[i] == b'\\'
            && raw.as_bytes().get(i + 1) == Some(&b'$')
            && raw.as_bytes().get(i + 2) == Some(&b'{')
        {
            literal.push_str("${");
            // Advance `i` past the consumed input.
            i += 3;
        } else {
            // Unpack the input into `Some(c)` before processing its components.
            let Some(c) = raw[i..].chars().next() else {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, None));
            };
            // Append `c` to `literal` in the current order.
            literal.push(c);
            // Advance `i` past the consumed input.
            i += c.len_utf8();
        }
    }
    // Append the constructed entry to `literal`.
    literal.push('"');
    parser::string(&literal, budget)
}
/// Closed defaults retain all optional/null distinctions when entering binding values.
pub(super) fn closed_binding(value: &ClosedValue, budget: &mut Budget<'_>) -> Result<V, E> {
    budget.retain::<V>(1)?;
    Ok(match value {
        ClosedValue::Number(v) => {
            budget.bytes(v.coefficient().len() as u64)?;
            V::Number(alloc(v.try_clone())?)
        }
        // Copy the text under the current request’s storage budget.
        ClosedValue::String(v) => V::String(budget.copy_text(v)?),
        ClosedValue::Bool(v) => V::Bool(*v),
        ClosedValue::Url(v) => V::Url(budget.copy_text(v)?),
        ClosedValue::Path(v) => V::Path(budget.copy_text(v)?),
        ClosedValue::Null => V::Null,
        ClosedValue::List(items) => {
            // Initialize `values` as an empty collection.
            let mut values = Vec::new();
            budget.retain::<V>(items.len())?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut values, items.len())?;
            // Visit each `item` from `items` in its existing order.
            for item in items {
                // Append the constructed entry to `values`.
                values.push(closed_binding(item, budget)?);
            }
            V::List(values)
        }
        ClosedValue::Record(fields) => {
            // Initialize `values` as an empty collection.
            let mut values = Vec::new();
            budget.retain::<(String, Option<V>)>(fields.len())?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut values, fields.len())?;
            // Visit each `(name, value)` from `fields` in its existing order.
            for (name, value) in fields {
                // Append the constructed entry to `values`.
                values.push((
                    budget.copy_text(name)?,
                    value
                        .as_ref()
                        .map(|value| closed_binding(value, budget))
                        .transpose()?,
                ));
            }
            V::Record(values)
        }
        ClosedValue::Variant { tag, payload } => V::Variant {
            tag: budget.copy_text(tag)?,
            payload: alloc(boxed(closed_binding(payload, budget)?))?,
        },
        ClosedValue::Reference(never) => match *never {},
    })
}

#[cfg(test)]
#[path = "../../../../tests/expression_source/resolution.rs"]
// Connect the tests module to this compiler stage.
mod tests;
