// SPDX-License-Identifier: Apache-2.0

//! Bounded projection of authored forms and newly emitted UTF-8 byte ranges.

use super::super::Budget;
use super::{
    Application, AuthoringError, Axis, Comment, CommentAnchor, CommentPlacement, Connection,
    ConnectionKind, Declaration, DeclarationKind, ExclusionMember, Expression, ExpressionKind,
    ImportDirective, InterpolationPart, Mapping, MappingRole, Model, NodeId, Parameter,
    ParameterPhase, ScalarType, SourceType, comments, compiler_error,
};
use neutral_core::{ByteSpan, allocation::RetainCapacity, ordered::OrderedSet};
use neutral_ir::{
    ExactNumber,
    composition::CompositionBundle,
    expression::{BinaryOperator, SelectorSegment},
    language::{is_snake_name, is_upper_name},
};

use std::{io::Write as _, ops::Range};

/// Atomic source projection result.
type Result<T> = std::result::Result<T, AuthoringError>;
/// Visible model binders and their checked source spellings.
type Scope<'a> = [(NodeId, &'a str)];

/// One emitted module and its original model IDs in canonical byte order.
type RenderedUnit = (Vec<u8>, Vec<Mapping>);

/// Emits all modules under a shared work, storage, output and identifier budget.
pub(super) fn project(
    models: &[(&str, &Model)],
    bundles: &[CompositionBundle],
    limit: u64,
    budget: Budget<'_>,
) -> Result<Vec<RenderedUnit>> {
    let mut writer = Writer {
        models,
        bundles,
        module: "",
        imports: &[],
        connections: &[],
        consumed_connections: 0,
        comments: Vec::new(),
        consumed_comments: 0,
        comment_groups: true,
        bytes: Vec::new(),
        mappings: Vec::new(),
        ids: OrderedSet::new(),
        budget,
        limit,
        output: 0,
        indent: 0,
    };
    writer
        .budget
        .retain::<RenderedUnit>(models.len())
        .map_err(compiler_error)?;
    let mut units = Vec::new();
    units
        .try_retain_exact(models.len())
        .map_err(|_| AuthoringError::Limit)?;
    for &(module, model) in models {
        units.push(writer.unit(module, model)?);
    }
    Ok(units)
}

/// Request-local projection, discarded on any failure.
struct Writer<'a, 'c> {
    /// Complete edited declarations used for project-local target resolution.
    models: &'a [(&'a str, &'a Model)],
    /// Validated vocabulary contracts already supplied by the host.
    bundles: &'a [CompositionBundle],
    /// Current output module.
    module: &'a str,
    /// Editable import aliases in the current source.
    imports: &'a [ImportDirective],
    /// Edges whose input belongs to the current source.
    connections: &'a [Connection],
    /// Number of successfully emitted input connections in this source.
    consumed_connections: usize,
    /// Comments indexed by anchor, placement, and original same-anchor order.
    comments: Vec<(usize, &'a Comment)>,
    /// Number of comments emitted in the current source.
    consumed_comments: usize,
    /// Whether expression grouping is accepted in the current source grammar.
    comment_groups: bool,
    /// Complete source assembled so far.
    bytes: Vec<u8>,
    /// Original model IDs mapped to the new source.
    mappings: Vec<Mapping>,
    /// Globally unique declaration, binder and expression IDs.
    ids: OrderedSet<NodeId>,
    /// Independent compiler work and retention ceilings.
    budget: Budget<'c>,
    /// Maximum total projected bytes under the capture policy.
    limit: u64,
    /// Total emitted bytes across all sources.
    output: u64,
    /// Number of four-space levels in this source form.
    indent: u64,
}

impl<'a> Writer<'a, '_> {
    /// Emits one complete module and discards no authored dependency directive.
    fn unit(&mut self, module: &'a str, model: &'a Model) -> Result<RenderedUnit> {
        use CommentAnchor::{Declaration, Unit};
        use CommentPlacement::{After, Before};
        self.module = module;
        self.imports = &model.imports;
        self.connections = &model.connections;
        self.consumed_connections = 0;
        self.index_comments(&model.comments)?;
        self.emit("neu \"1.0\"\nmodule ")?;
        self.emit(module)?;
        self.emit("\n")?;
        self.anchored_comments(Unit, Before)?;
        self.directives(model)?;
        if !model.declarations.is_empty() {
            self.emit("\n")?;
        }
        for declaration in &model.declarations {
            let anchor = Declaration(declaration.id);
            self.anchored_comments(anchor, Before)?;
            self.declaration(declaration)?;
            let trailing = self.anchored_comments(anchor, After)?;
            self.emit("\n")?;
            if trailing != 0
                && model
                    .declarations
                    .last()
                    .is_some_and(|last| last.id != declaration.id)
            {
                self.emit("\n")?;
            }
        }
        self.anchored_comments(Unit, After)?;
        if self.consumed_comments != model.comments.len() {
            return Err(AuthoringError::InvalidModel);
        }
        if self.consumed_connections != self.connections.len() {
            return Err(AuthoringError::InvalidConnection);
        }
        self.budget
            .charge(self.mappings.len() as u64)
            .map_err(compiler_error)?;
        self.mappings
            .sort_unstable_by_key(|m| (m.span.start(), m.span.end(), m.role, m.id));
        Ok((
            std::mem::take(&mut self.bytes),
            std::mem::take(&mut self.mappings),
        ))
    }

    /// Indexes comments for bounded lookup at each emitted boundary.
    fn index_comments(&mut self, comments: &'a [Comment]) -> Result<()> {
        self.budget
            .retain::<(usize, &Comment)>(comments.len())
            .map_err(compiler_error)?;
        self.budget
            .charge(comments.len() as u64)
            .map_err(compiler_error)?;
        self.comments.clear();
        self.comments
            .try_retain_exact(comments.len())
            .map_err(|_| AuthoringError::Limit)?;
        self.comments.extend(comments.iter().enumerate());
        self.comments
            .sort_unstable_by_key(|&(index, comment)| (comment.anchor, comment.placement, index));
        self.consumed_comments = 0;
        Ok(())
    }

    /// Returns the ordered comments for a single boundary.
    fn comment_range(&self, anchor: CommentAnchor, placement: CommentPlacement) -> Range<usize> {
        let key = (anchor, placement);
        self.comments
            .partition_point(|(_, comment)| (comment.anchor, comment.placement) < key)
            ..self
                .comments
                .partition_point(|(_, comment)| (comment.anchor, comment.placement) <= key)
    }

    /// Emits unit and declaration comments with stable line separation.
    fn anchored_comments(
        &mut self,
        anchor: CommentAnchor,
        placement: CommentPlacement,
    ) -> Result<usize> {
        use CommentAnchor::Unit;
        use CommentPlacement::After;
        let range = self.comment_range(anchor, placement);
        let count = range.len();
        for (index, position) in range.enumerate() {
            let comment = self.comments[position].1;
            comments::validate(&comment.text, &mut self.budget)?;
            if placement == After {
                self.emit(match (anchor, index) {
                    (Unit, 0) => "\n",
                    (Unit, _) => "",
                    (_, 0) => " ",
                    _ => "\n",
                })?;
            }
            self.emit(&comment.text)?;
            if placement != After || anchor == Unit {
                self.emit("\n")?;
            }
        }
        self.consumed_comments += count;
        Ok(count)
    }

    /// Emits dependency directives using only exact targets within the original capture.
    fn directives(&mut self, model: &Model) -> Result<()> {
        let uses = self.directive_order(&model.uses, |edge| (&edge.identity, &edge.alias))?;
        for use_ in uses {
            self.budget
                .charge((use_.identity.len() + use_.revision.len()) as u64)
                .map_err(compiler_error)?;
            let index = self
                .bundles
                .binary_search_by_key(&use_.identity.as_str(), |bundle| bundle.identity.identity())
                .map_err(|_| AuthoringError::InvalidModel)?;
            let owner = &self.bundles[index].identity;
            if owner.version() != use_.revision {
                return Err(AuthoringError::InvalidModel);
            }
            self.directive("use ", owner.identity(), &use_.alias)?;
        }
        let imports = self.directive_order(&model.imports, |edge| (&edge.module, &edge.alias))?;
        for import in imports {
            self.budget
                .charge(import.module.len() as u64)
                .map_err(compiler_error)?;
            let index = self
                .models
                .binary_search_by_key(&import.module.as_str(), |(module, _)| *module)
                .map_err(|_| AuthoringError::InvalidModel)?;
            self.directive("import ", self.models[index].0, &import.alias)?;
        }
        Ok(())
    }

    /// Orders directive references without mutating the editable model.
    fn directive_order<'m, T, K: Ord>(
        &mut self,
        entries: &'m [T],
        key: impl Fn(&'m T) -> K,
    ) -> Result<Vec<&'m T>> {
        self.budget
            .retain::<&T>(entries.len())
            .map_err(compiler_error)?;
        self.budget
            .charge(entries.len() as u64)
            .map_err(compiler_error)?;
        let mut ordered = Vec::new();
        ordered
            .try_retain_exact(entries.len())
            .map_err(|_| AuthoringError::Limit)?;
        ordered.extend(entries);
        ordered.sort_unstable_by_key(|&entry| key(entry));
        Ok(ordered)
    }

    /// Emits a directive with a captured target and a validated local name.
    fn directive(&mut self, keyword: &str, target: &str, alias: &str) -> Result<()> {
        self.emit(keyword)?;
        self.emit(target)?;
        self.emit(" as ")?;
        self.name(alias, false)?;
        self.emit("\n")
    }

    /// Checks output bounds and storage before publishing an additional chunk.
    fn emit(&mut self, value: &str) -> Result<()> {
        self.output = self
            .output
            .checked_add(value.len() as u64)
            .filter(|&size| size <= self.limit)
            .ok_or(AuthoringError::Limit)?;
        self.budget
            .bytes(value.len() as u64)
            .map_err(compiler_error)?;
        self.bytes
            .try_retain(value.len())
            .map_err(|_| AuthoringError::Limit)?;
        self.bytes.extend_from_slice(value.as_bytes());
        Ok(())
    }

    /// Rejects duplicate or zero model IDs before emitting their text.
    fn begin(&mut self, id: NodeId) -> Result<u64> {
        self.budget.retain::<NodeId>(1).map_err(compiler_error)?;
        if self.ids.len() as u64 >= self.budget.expression.nodes {
            return Err(AuthoringError::Limit);
        }
        if id == 0 || !self.ids.insert(id).map_err(|_| AuthoringError::Limit)? {
            return Err(AuthoringError::InvalidModel);
        }
        Ok(self.bytes.len() as u64)
    }

    /// Retains a checked, nonempty span in the new UTF-8 source.
    fn end(&mut self, id: NodeId, start: u64, role: MappingRole) -> Result<()> {
        let span =
            ByteSpan::new(start, self.bytes.len() as u64).map_err(|_| AuthoringError::Limit)?;
        self.budget.retain::<Mapping>(1).map_err(compiler_error)?;
        self.mappings
            .try_retain(1)
            .map_err(|_| AuthoringError::Limit)?;
        self.mappings.push(Mapping { id, span, role });
        Ok(())
    }

    /// Writes a declaration, preserving its authored kind and scope.
    fn declaration(&mut self, declaration: &Declaration) -> Result<()> {
        let start = self.begin(declaration.id)?;
        if declaration.public {
            self.emit("public ")?;
        }
        match &declaration.kind {
            DeclarationKind::Record(fields) => {
                self.emit("record ")?;
                self.name(&declaration.name, true)?;
                self.comment_groups = false;
                self.members(fields, |writer, field| {
                    writer.source_type(&field.ty, 1)?;
                    writer.emit(" ")?;
                    writer.name(&field.name, false)?;
                    if let Some(default) = &field.default {
                        writer.emit(" = ")?;
                        writer.expression(default, &[], 1)?;
                    }
                    Ok(())
                })?;
                self.comment_groups = true;
            }
            DeclarationKind::Variant(alternatives) => {
                self.emit("variant ")?;
                self.name(&declaration.name, true)?;
                self.members(alternatives, |writer, alternative| {
                    writer.source_type(&alternative.ty, 1)?;
                    writer.emit(" ")?;
                    writer.name(&alternative.tag, false)
                })?;
            }
            DeclarationKind::Template {
                parameters,
                result,
                body,
            } => {
                self.template(&declaration.name, parameters, result, body)?;
            }
            DeclarationKind::Binding { ty, value } => {
                self.source_type(ty, 1)?;
                self.emit(" ")?;
                self.name(&declaration.name, false)?;
                self.emit(" = ")?;
                self.expression(value, &[], 1)?;
            }
            DeclarationKind::ExternalInput { ty } => {
                self.emit("input ")?;
                self.source_type(ty, 1)?;
                self.emit(" ")?;
                self.name(&declaration.name, false)?;
            }
            DeclarationKind::Matrix {
                application,
                axes,
                filter,
                exclusions,
            } => {
                self.matrix(
                    &declaration.name,
                    application,
                    axes,
                    filter.as_ref(),
                    exclusions.as_deref(),
                )?;
            }
        }
        self.end(declaration.id, start, MappingRole::Declaration)
    }

    /// Writes a definition's explicit parameters, defaults and body in lexical order.
    fn template(
        &mut self,
        name: &str,
        parameters: &[Parameter],
        result: &SourceType,
        body: &Expression,
    ) -> Result<()> {
        self.emit("template ")?;
        self.name(name, true)?;
        self.emit("(")?;
        let mut scope = Vec::new();
        for (index, parameter) in parameters.iter().enumerate() {
            self.begin(parameter.id)?;
            self.separator(index)?;
            self.emit(match parameter.phase {
                ParameterPhase::Static => "static ",
                ParameterPhase::Deferred => "deferred ",
            })?;
            self.source_type(&parameter.ty, 1)?;
            self.emit(" ")?;
            self.name(&parameter.name, false)?;
            if let Some(default) = &parameter.default {
                self.emit(" = ")?;
                self.expression(default, &scope, 1)?;
            }
            self.scope_push(&mut scope, parameter.id, &parameter.name)?;
        }
        self.emit(") -> ")?;
        self.source_type(result, 1)?;
        self.emit(" {")?;
        self.indent += 1;
        self.line()?;
        self.expression(body, &scope, 1)?;
        self.indent -= 1;
        self.line()?;
        self.emit("}")
    }

    /// Writes all original shape clauses. Axis binders are scoped only to arguments and filters.
    fn matrix(
        &mut self,
        name: &str,
        application: &Application,
        axes: &[Axis],
        filter: Option<&Expression>,
        exclusions: Option<&[Vec<ExclusionMember>]>,
    ) -> Result<()> {
        if axes.is_empty() || axes.len() as u64 > self.budget.expansion.axes {
            return Err(AuthoringError::InvalidModel);
        }
        let mut scope = Vec::new();
        for axis in axes {
            self.begin(axis.id)?;
            self.scope_push(&mut scope, axis.id, &axis.name)?;
        }
        self.emit("expand ")?;
        self.name(name, false)?;
        self.emit(" = ")?;
        self.application(application, &scope, 1)?;
        self.emit("\n    for (")?;
        for (index, axis) in axes.iter().enumerate() {
            self.separator(index)?;
            self.name(&axis.name, false)?;
            self.emit(" in ")?;
            self.expression(&axis.values, &[], 1)?;
        }
        self.emit(")")?;
        if let Some(filter) = filter {
            self.emit("\n    where ")?;
            self.expression(filter, &scope, 1)?;
        }
        if let Some(exclusions) = exclusions {
            self.exclusions(exclusions, &scope)?;
        }
        Ok(())
    }

    /// Writes exclusion tuples with complete, unique axis coverage.
    fn exclusions(&mut self, tuples: &[Vec<ExclusionMember>], axes: &Scope<'_>) -> Result<()> {
        self.emit("\n    exclude [")?;
        for (index, tuple) in tuples.iter().enumerate() {
            self.budget
                .charge((axes.len() as u64).saturating_mul(tuple.len() as u64))
                .map_err(compiler_error)?;
            if tuple.len() != axes.len()
                || axes.iter().any(|(axis, _)| {
                    tuple.iter().filter(|member| member.axis == *axis).count() != 1
                })
            {
                return Err(AuthoringError::InvalidModel);
            }
            self.separator(index)?;
            self.emit("{ ")?;
            for (index, member) in tuple.iter().enumerate() {
                self.separator(index)?;
                self.binder(axes, member.axis)?;
                self.emit(": ")?;
                self.expression(&member.value, &[], 1)?;
            }
            self.emit(" }")?;
        }
        self.emit("]")
    }

    /// Resolves a model target to a source template and preserves explicit argument nodes.
    fn application(
        &mut self,
        application: &Application,
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<()> {
        let (module, target) = self
            .target(application.target)?
            .ok_or(AuthoringError::InvalidModel)?;
        if !matches!(target.kind, DeclarationKind::Template { .. }) {
            return Err(AuthoringError::InvalidModel);
        }
        self.qualified_name(module, target, true)?;
        self.emit("(")?;
        for (index, argument) in application.arguments.iter().enumerate() {
            self.separator(index)?;
            self.name(&argument.name, false)?;
            self.emit(": ")?;
            self.expression(&argument.value, scope, depth)?;
        }
        self.emit(")")
    }

    /// Emits one authored expression with byte mapping and bounded recursion.
    fn expression(&mut self, expression: &Expression, scope: &Scope<'_>, depth: u64) -> Result<()> {
        self.expression_at(expression, scope, depth, self.comment_groups)
    }

    /// Groups authored value comments so physical line endings cannot terminate a declaration.
    fn expression_at(
        &mut self,
        expression: &Expression,
        scope: &Scope<'_>,
        depth: u64,
        can_group: bool,
    ) -> Result<()> {
        if depth > self.budget.expression.syntax_depth {
            return Err(AuthoringError::Limit);
        }
        let anchor = CommentAnchor::Value(expression.id);
        let before = self.comment_range(anchor, CommentPlacement::Before);
        let after = self.comment_range(anchor, CommentPlacement::After);
        let group = can_group && !(before.is_empty() && after.is_empty());
        if group {
            self.emit("(")?;
        }
        self.value_comments(before, CommentPlacement::Before)?;
        let start = self.begin(expression.id)?;
        self.expression_kind(expression, scope, depth, start)?;
        self.end(expression.id, start, MappingRole::Value)?;
        self.value_comments(after, CommentPlacement::After)?;
        if group {
            self.emit(")")?;
        }
        Ok(())
    }

    /// Emits the authored expression itself between its mapped start and end.
    fn expression_kind(
        &mut self,
        expression: &Expression,
        scope: &Scope<'_>,
        depth: u64,
        start: u64,
    ) -> Result<()> {
        match &expression.kind {
            ExpressionKind::String(value) => self.string(value)?,
            ExpressionKind::Number(value) => self.number(value)?,
            ExpressionKind::Bool(value) => self.emit(if *value { "true" } else { "false" })?,
            ExpressionKind::Null => self.emit("null")?,
            ExpressionKind::Input => {
                self.connection(expression.id, scope)?;
                self.end(expression.id, start, MappingRole::Connection)?;
            }
            ExpressionKind::External(id) => {
                let (module, target) = self.target(*id)?.ok_or(AuthoringError::InvalidModel)?;
                if !matches!(target.kind, DeclarationKind::ExternalInput { .. }) {
                    return Err(AuthoringError::InvalidModel);
                }
                self.unshadowed(module, &target.name, scope)?;
                self.qualified_name(module, target, false)?;
            }
            ExpressionKind::Bound(id) => self.binder(scope, *id)?,
            ExpressionKind::List(values) => {
                self.emit("[")?;
                for (index, value) in values.iter().enumerate() {
                    self.separator(index)?;
                    self.expression(value, scope, depth + 1)?;
                }
                self.emit("]")?;
            }
            ExpressionKind::Record(fields) => {
                self.aggregate(fields, |writer, field| {
                    writer.name(&field.name, false)?;
                    writer.emit(": ")?;
                    writer.expression(&field.value, scope, depth + 1)
                })?;
            }
            ExpressionKind::Unary { operator, value } => {
                self.emit(operator.spelling())?;
                self.operand(value, scope, depth + 1)?;
            }
            ExpressionKind::Compare {
                different,
                operands,
            } => {
                self.binary(
                    operands,
                    if *different { " != " } else { " == " },
                    scope,
                    depth + 1,
                )?;
            }
            ExpressionKind::Binary { operator, operands } => {
                if matches!(operator, BinaryOperator::Equal | BinaryOperator::NotEqual) {
                    return Err(AuthoringError::InvalidModel);
                }
                self.operand(&operands[0], scope, depth + 1)?;
                self.emit(" ")?;
                self.emit(operator.spelling())?;
                self.emit(" ")?;
                self.operand(&operands[1], scope, depth + 1)?;
            }
            ExpressionKind::If(branches) => {
                let [guard, then_value, else_value] = branches.as_ref();
                self.emit("if ")?;
                self.operand(guard, scope, depth + 1)?;
                self.emit(" { ")?;
                self.expression(then_value, scope, depth + 1)?;
                self.emit(" } else { ")?;
                self.expression(else_value, scope, depth + 1)?;
                self.emit(" }")?;
            }
            ExpressionKind::Match { value, arms } => {
                self.matching(value, arms, scope, depth + 1)?;
            }
            ExpressionKind::Text(value) => {
                self.emit("text(")?;
                self.expression(value, scope, depth + 1)?;
                self.emit(")")?;
            }
            ExpressionKind::Interpolate(parts) => {
                self.interpolation(parts, scope, depth + 1)?;
            }
            ExpressionKind::Output {
                ty,
                producer,
                result,
                selector,
            } => {
                self.output(ty, producer, result, selector, depth + 1)?;
            }
            ExpressionKind::Instantiate(application) => {
                self.emit("instantiate ")?;
                self.application(application, scope, depth + 1)?;
            }
        }
        Ok(())
    }

    /// Emits inline value comments, using a real line ending for line comments.
    fn value_comments(&mut self, range: Range<usize>, placement: CommentPlacement) -> Result<()> {
        self.consumed_comments += range.len();
        for index in range {
            let comment = self.comments[index].1;
            comments::validate(&comment.text, &mut self.budget)?;
            if placement == CommentPlacement::After {
                self.emit(" ")?;
            }
            self.emit(&comment.text)?;
            if comment.text.starts_with("//") {
                self.line()?;
            } else if placement == CommentPlacement::Before {
                self.emit(" ")?;
            }
        }
        Ok(())
    }

    /// Emits one interpolation, keeping inserted expressions independently mapped.
    fn interpolation(
        &mut self,
        parts: &[InterpolationPart],
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<()> {
        if parts.is_empty() {
            return Err(AuthoringError::InvalidModel);
        }
        self.emit("$\"")?;
        let mut previous_literal = false;
        for part in parts {
            self.budget.charge(1).map_err(compiler_error)?;
            previous_literal = match part {
                InterpolationPart::Literal(literal) => {
                    if previous_literal || (literal.is_empty() && parts.len() != 1) {
                        return Err(AuthoringError::InvalidModel);
                    }
                    self.string_content(literal, true)?;
                    true
                }
                InterpolationPart::Expression(value) => {
                    self.emit("${")?;
                    self.expression(value, scope, depth)?;
                    self.emit("}")?;
                    false
                }
            };
        }
        self.emit("\"")
    }

    /// Emits variant arms under their own lexical binders.
    fn matching(
        &mut self,
        value: &Expression,
        arms: &[super::MatchArm],
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<()> {
        self.emit("match ")?;
        self.operand(value, scope, depth)?;
        self.members(arms, |writer, arm| {
            writer.begin(arm.binder)?;
            writer.name(&arm.tag, false)?;
            writer.emit("(")?;
            writer.name(&arm.name, false)?;
            writer.emit(") => ")?;
            let mut scoped = Vec::new();
            for &(id, name) in scope {
                writer.scope_push(&mut scoped, id, name)?;
            }
            writer.scope_push(&mut scoped, arm.binder, &arm.name)?;
            writer.expression(&arm.body, &scoped, depth)
        })
    }

    /// Emits a binary pair, grouping nested operations to preserve the edited tree.
    fn binary(
        &mut self,
        operands: &[Expression; 2],
        spelling: &str,
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<()> {
        self.operand(&operands[0], scope, depth)?;
        self.emit(spelling)?;
        self.operand(&operands[1], scope, depth)
    }

    /// Parenthesizes nested operators and control expressions independent of source precedence.
    fn operand(&mut self, expression: &Expression, scope: &Scope<'_>, depth: u64) -> Result<()> {
        let grouped = matches!(
            expression.kind,
            ExpressionKind::Binary { .. }
                | ExpressionKind::Compare { .. }
                | ExpressionKind::If(_)
                | ExpressionKind::Match { .. }
                | ExpressionKind::Record(_)
        );
        if grouped {
            self.emit("(")?;
        }
        self.expression(expression, scope, depth)?;
        if grouped {
            self.emit(")")?;
        }
        Ok(())
    }

    /// Emits the explicit future output operation; the compiler checks the complete selector.
    fn output(
        &mut self,
        ty: &SourceType,
        producer: &Expression,
        result: &SourceType,
        selector: &[SelectorSegment],
        depth: u64,
    ) -> Result<()> {
        if !matches!(producer.kind, ExpressionKind::Input)
            || selector.len() > neutral_ir::expression::profile::MAX_SELECTOR_SEGMENTS
        {
            return Err(AuthoringError::InvalidModel);
        }
        self.emit("output<")?;
        self.source_type(ty, 1)?;
        self.emit(">(")?;
        self.expression_at(producer, &[], depth, false)?;
        self.emit(", ")?;
        self.source_type(result, 1)?;
        self.emit(", [")?;
        for (index, segment) in selector.iter().enumerate() {
            self.separator(index)?;
            match segment {
                SelectorSegment::Field(name) | SelectorSegment::Alternative(name) => {
                    self.emit(if matches!(segment, SelectorSegment::Field(_)) {
                        "{ kind: \"field\", name: "
                    } else {
                        "{ kind: \"alternative\", name: "
                    })?;
                    self.string(name)?;
                }
                SelectorSegment::Index(index) => {
                    self.emit("{ kind: \"index\", index: ")?;
                    let mut bytes = [0; 10];
                    let mut stream = &mut bytes[..];
                    write!(stream, "{index}").map_err(|_| AuthoringError::Limit)?;
                    let len = 10 - stream.len();
                    self.emit(
                        std::str::from_utf8(&bytes[..len])
                            .map_err(|_| AuthoringError::InvalidModel)?,
                    )?;
                }
            }
            self.emit(" }")?;
        }
        self.emit("])")
    }

    /// Emits declaration members after the declaration head.
    fn members<T>(
        &mut self,
        items: &[T],
        render: impl FnMut(&mut Self, &T) -> Result<()>,
    ) -> Result<()> {
        self.emit(" ")?;
        self.aggregate(items, render)
    }

    /// Emits ordered aggregate members with multiline indentation and trailing commas.
    fn aggregate<T>(
        &mut self,
        items: &[T],
        mut render: impl FnMut(&mut Self, &T) -> Result<()>,
    ) -> Result<()> {
        self.emit("{")?;
        if !items.is_empty() {
            self.indent += 1;
            for item in items {
                self.line()?;
                render(self, item)?;
                self.emit(",")?;
            }
            self.indent -= 1;
            self.line()?;
        }
        self.emit("}")
    }

    /// Starts a line at the current aggregate indentation.
    fn line(&mut self) -> Result<()> {
        self.emit("\n")?;
        for _ in 0..self.indent {
            self.emit("    ")?;
        }
        Ok(())
    }

    /// Finds a declaration in the complete edited project under the shared work budget.
    fn target(&mut self, id: NodeId) -> Result<Option<(&'a str, &'a Declaration)>> {
        for &(module, model) in self.models {
            self.budget
                .charge(model.declarations.len() as u64 + 1)
                .map_err(compiler_error)?;
            if let Some(target) = model.declarations.iter().find(|target| target.id == id) {
                return Ok(Some((module, target)));
            }
        }
        Ok(None)
    }

    /// Avoids converting a project reference into a lexical binder through shadowing.
    fn unshadowed(&mut self, module: &str, name: &str, scope: &Scope<'_>) -> Result<()> {
        self.budget
            .charge(scope.len() as u64)
            .map_err(compiler_error)?;
        if module == self.module && scope.iter().any(|&(_, binder)| binder == name) {
            return Err(AuthoringError::InvalidConnection);
        }
        Ok(())
    }

    /// Emits a local reference or the exact alias from the edited imports.
    fn qualified_name(&mut self, module: &str, target: &Declaration, upper: bool) -> Result<()> {
        if module != self.module {
            if !target.public {
                return Err(AuthoringError::InvalidConnection);
            }
            self.budget
                .charge(self.imports.len() as u64)
                .map_err(compiler_error)?;
            let import = self
                .imports
                .iter()
                .find(|edge| edge.module == module)
                .ok_or(AuthoringError::InvalidConnection)?;
            self.name(&import.alias, false)?;
            self.emit("::")?;
        }
        self.name(&target.name, upper)
    }

    /// Emits the unique edge belonging to this payload-free model input.
    fn connection(&mut self, input: NodeId, scope: &Scope<'_>) -> Result<()> {
        self.budget
            .charge(self.connections.len() as u64)
            .map_err(compiler_error)?;
        let mut edges = self.connections.iter().filter(|edge| edge.input == input);
        let edge = *edges.next().ok_or(AuthoringError::InvalidConnection)?;
        if edges.next().is_some() {
            return Err(AuthoringError::InvalidConnection);
        }
        let (module, target) = self
            .target(edge.target)?
            .ok_or(AuthoringError::InvalidConnection)?;
        match (&target.kind, edge.kind) {
            (DeclarationKind::Binding { .. }, ConnectionKind::Reuse) => {
                self.unshadowed(module, &target.name, scope)?;
                self.qualified_name(module, target, false)?;
            }
            (
                DeclarationKind::Binding { .. } | DeclarationKind::ExternalInput { .. },
                ConnectionKind::Reference,
            ) => {
                self.emit("ref(")?;
                self.qualified_name(module, target, false)?;
                self.emit(")")?;
            }
            _ => return Err(AuthoringError::InvalidConnection),
        }
        self.consumed_connections += 1;
        Ok(())
    }

    /// Emits a bounded authored type, preserving wrappers around the exact scalar type.
    fn source_type(&mut self, ty: &SourceType, depth: u64) -> Result<()> {
        if depth > self.budget.expression.syntax_depth {
            return Err(AuthoringError::Limit);
        }
        match ty {
            SourceType::Scalar(ty) => self.ty(*ty),
            SourceType::Url => self.emit("url"),
            SourceType::Path => self.emit("path"),
            SourceType::Nominal { qualifier, name } => {
                if let Some(alias) = qualifier {
                    self.name(alias, false)?;
                    self.emit("::")?;
                }
                self.name(name, true)
            }
            SourceType::Nullable(inner) => {
                self.source_type(inner, depth + 1)?;
                self.emit("?")
            }
            SourceType::List(inner) | SourceType::Reference(inner) => {
                self.emit(if matches!(ty, SourceType::List(_)) {
                    "List<"
                } else {
                    "Ref<"
                })?;
                self.source_type(inner, depth + 1)?;
                self.emit(">")
            }
        }
    }

    /// Emits a checked exact-number token.
    fn number(&mut self, value: &str) -> Result<()> {
        let limits = self.budget.expression;
        self.budget
            .bytes(value.len() as u64)
            .map_err(compiler_error)?;
        if !value.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            return Err(AuthoringError::InvalidModel);
        }
        ExactNumber::from_source(value, limits.coefficient_digits, limits.absolute_scale)
            .map_err(|_| AuthoringError::InvalidModel)?;
        self.emit(value)
    }

    /// Emits decoded strings with source escapes and keeps non-ASCII UTF-8 intact.
    fn string(&mut self, value: &str) -> Result<()> {
        self.emit("\"")?;
        self.string_content(value, false)?;
        self.emit("\"")
    }

    /// Escapes string content, including a literal interpolation opener when needed.
    fn string_content(&mut self, value: &str, interpolate: bool) -> Result<()> {
        let mut chars = value.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '$' if interpolate && chars.peek() == Some(&'{') => self.emit("\\u{24}")?,
                '"' => self.emit("\\\"")?,
                '\\' => self.emit("\\\\")?,
                '\n' => self.emit("\\n")?,
                '\r' => self.emit("\\r")?,
                '\t' => self.emit("\\t")?,
                '\0' => self.emit("\\0")?,
                ch if ch.is_control() => {
                    let mut escape = [0; 10];
                    let mut stream = &mut escape[..];
                    write!(stream, "\\u{{{:x}}}", u32::from(ch))
                        .map_err(|_| AuthoringError::Limit)?;
                    let len = 10 - stream.len();
                    self.emit(
                        std::str::from_utf8(&escape[..len])
                            .map_err(|_| AuthoringError::InvalidModel)?,
                    )?;
                }
                ch => self.emit(ch.encode_utf8(&mut [0; 4]))?,
            }
        }
        Ok(())
    }

    /// Retains a lexical binder for this template or matrix.
    fn scope_push<'s>(
        &mut self,
        scope: &mut Vec<(NodeId, &'s str)>,
        id: NodeId,
        name: &'s str,
    ) -> Result<()> {
        self.budget
            .retain::<(NodeId, &str)>(1)
            .map_err(compiler_error)?;
        scope.try_retain(1).map_err(|_| AuthoringError::Limit)?;
        scope.push((id, name));
        Ok(())
    }

    /// Emits only a name resolved in the current lexical frame.
    fn binder(&mut self, scope: &Scope<'_>, binder: NodeId) -> Result<()> {
        self.budget
            .charge((scope.len() as u64).saturating_mul(2))
            .map_err(compiler_error)?;
        let name = scope
            .iter()
            .find_map(|&(id, name)| (id == binder).then_some(name))
            .ok_or(AuthoringError::InvalidModel)?;
        if scope.iter().rev().find(|entry| entry.1 == name) != Some(&(binder, name)) {
            return Err(AuthoringError::InvalidModel);
        }
        self.name(name, false)
    }

    /// Rejects text that cannot be emitted as one name token.
    fn name(&mut self, name: &str, upper: bool) -> Result<()> {
        self.budget
            .charge(name.len() as u64)
            .map_err(compiler_error)?;
        if !(if upper {
            is_upper_name(name)
        } else {
            is_snake_name(name)
        }) {
            return Err(AuthoringError::InvalidModel);
        }
        self.emit(name)
    }

    /// Emits an explicit scalar source type.
    fn ty(&mut self, ty: ScalarType) -> Result<()> {
        self.emit(match ty {
            ScalarType::Num => "num",
            ScalarType::String => "string",
            ScalarType::Bool => "bool",
        })
    }

    /// Separates authored ordered elements.
    fn separator(&mut self, index: usize) -> Result<()> {
        if index != 0 {
            self.emit(", ")?;
        }
        Ok(())
    }
}
