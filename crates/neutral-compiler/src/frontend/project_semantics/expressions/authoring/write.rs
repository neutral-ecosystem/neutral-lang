// SPDX-License-Identifier: Apache-2.0

//! Bounded projection of authored forms and newly emitted UTF-8 byte ranges.

use super::super::Budget;
use super::{
    Application, AuthoringError, Axis, Declaration, DeclarationKind, ExclusionMember, Expression,
    ExpressionKind, Mapping, MappingRole, Model, NodeId, Parameter, ParameterPhase, ScalarType,
    compiler_error,
};
use neutral_core::{ByteSpan, allocation::RetainCapacity, ordered::OrderedSet};
use neutral_ir::{
    ExactNumber,
    language::{is_snake_name, is_upper_name},
};

use std::io::Write as _;

/// Atomic source projection result.
type Result<T> = std::result::Result<T, AuthoringError>;
/// Visible model binders and their checked source spellings.
type Scope<'a> = [(NodeId, &'a str)];

/// Emits a complete module; every span refers to these bytes.
pub(super) fn project(
    model: &Model,
    module: &str,
    limit: u64,
    budget: Budget<'_>,
) -> Result<(Vec<u8>, Vec<Mapping>)> {
    let mut writer = Writer {
        model,
        bytes: Vec::new(),
        mappings: Vec::new(),
        ids: OrderedSet::new(),
        budget,
        limit,
    };
    writer.emit("neu \"1.0\"\nmodule ")?;
    writer.emit(module)?;
    writer.emit("\n")?;
    if !model.declarations.is_empty() {
        writer.emit("\n")?;
    }
    for declaration in &model.declarations {
        writer.declaration(declaration)?;
    }
    writer
        .budget
        .charge(writer.mappings.len() as u64)
        .map_err(compiler_error)?;
    writer
        .mappings
        .sort_unstable_by_key(|m| (m.span.start(), m.span.end(), m.role, m.id));
    Ok((writer.bytes, writer.mappings))
}

/// Request-local projection, discarded on any failure.
struct Writer<'a, 'c> {
    /// Complete edited declarations used for template resolution.
    model: &'a Model,
    /// Complete source assembled so far.
    bytes: Vec<u8>,
    /// Original model IDs mapped to the new source.
    mappings: Vec<Mapping>,
    /// Globally unique declaration, binder and expression IDs.
    ids: OrderedSet<NodeId>,
    /// Independent compiler work and retention ceilings.
    budget: Budget<'c>,
    /// Maximum projected bytes under the capture policy.
    limit: u64,
}

impl Writer<'_, '_> {
    /// Checks output bounds and storage before publishing an additional chunk.
    fn emit(&mut self, value: &str) -> Result<()> {
        let size = self
            .bytes
            .len()
            .checked_add(value.len())
            .ok_or(AuthoringError::Limit)?;
        if size as u64 > self.limit {
            return Err(AuthoringError::Limit);
        }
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
            DeclarationKind::Template {
                parameters,
                result,
                body,
            } => {
                self.template(&declaration.name, parameters, *result, body)?;
            }
            DeclarationKind::Binding { ty, value } => {
                self.ty(*ty)?;
                self.emit(" ")?;
                self.name(&declaration.name, false)?;
                self.emit(" = ")?;
                self.expression(value, &[], 1)?;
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
        self.end(declaration.id, start, MappingRole::Declaration)?;
        self.emit("\n")
    }

    /// Writes a definition's explicit parameters, defaults and body in lexical order.
    fn template(
        &mut self,
        name: &str,
        parameters: &[Parameter],
        result: ScalarType,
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
            self.ty(parameter.ty)?;
            self.emit(" ")?;
            self.name(&parameter.name, false)?;
            if let Some(default) = &parameter.default {
                self.emit(" = ")?;
                self.expression(default, &scope, 1)?;
            }
            self.scope_push(&mut scope, parameter.id, &parameter.name)?;
        }
        self.emit(") -> ")?;
        self.ty(result)?;
        self.emit(" {\n    ")?;
        self.expression(body, &scope, 1)?;
        self.emit("\n}")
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
        self.budget
            .charge(self.model.declarations.len() as u64)
            .map_err(compiler_error)?;
        let target = self
            .model
            .declarations
            .iter()
            .find(|d| d.id == application.target)
            .filter(|d| matches!(d.kind, DeclarationKind::Template { .. }))
            .ok_or(AuthoringError::InvalidModel)?;
        self.name(&target.name, true)?;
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
        if depth > self.budget.expression.syntax_depth {
            return Err(AuthoringError::Limit);
        }
        let start = self.begin(expression.id)?;
        match &expression.kind {
            ExpressionKind::String(value) => self.string(value)?,
            ExpressionKind::Number(value) => self.number(value)?,
            ExpressionKind::Bool(value) => self.emit(if *value { "true" } else { "false" })?,
            ExpressionKind::Bound(id) => self.binder(scope, *id)?,
            ExpressionKind::List(values) => {
                self.emit("[")?;
                for (index, value) in values.iter().enumerate() {
                    self.separator(index)?;
                    self.expression(value, scope, depth + 1)?;
                }
                self.emit("]")?;
            }
            ExpressionKind::Compare {
                different,
                operands,
            } => {
                let [left, right] = operands.as_ref();
                if operands
                    .iter()
                    .any(|operand| matches!(operand.kind, ExpressionKind::Compare { .. }))
                {
                    return Err(AuthoringError::InvalidModel);
                }
                self.expression(left, scope, depth + 1)?;
                self.emit(if *different { " != " } else { " == " })?;
                self.expression(right, scope, depth + 1)?;
            }
            ExpressionKind::Instantiate(application) => {
                self.emit("instantiate ")?;
                self.application(application, scope, depth + 1)?;
            }
        }
        self.end(expression.id, start, MappingRole::Value)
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
        for ch in value.chars() {
            match ch {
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
        self.emit("\"")
    }

    /// Retains a lexical binder for this template or matrix.
    fn scope_push<'a>(
        &mut self,
        scope: &mut Vec<(NodeId, &'a str)>,
        id: NodeId,
        name: &'a str,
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
            .charge(scope.len() as u64)
            .map_err(compiler_error)?;
        let name = scope
            .iter()
            .find_map(|&(id, name)| (id == binder).then_some(name))
            .ok_or(AuthoringError::InvalidModel)?;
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
