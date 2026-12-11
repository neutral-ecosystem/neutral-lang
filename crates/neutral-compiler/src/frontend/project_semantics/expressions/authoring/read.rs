// SPDX-License-Identifier: Apache-2.0

//! Extracts the editable subset from the same parsed source used by compilation.

use super::super::{Budget, State, TypeExpr, graph, parser::Lex, resolution};
use super::{
    Alternative, Application, Argument, AuthoringError, Axis, Connection, ConnectionKind,
    Declaration, DeclarationKind, ExclusionMember, Expression, ExpressionKind, FieldValue,
    ImportDirective, InterpolationPart, MatchArm, Model, NodeId, Parameter, RecordField,
    ScalarType, SourceType, Unit, VocabularyDirective, comments, compiler_error, parser,
};
use neutral_core::ByteSpan;
use neutral_core::allocation::{RetainCapacity, boxed, text};
use neutral_ir::{
    ExactNumber, ModuleSymbolIdentity,
    expression::{BinaryOperator, UnaryOperator},
};

/// Atomic source model extraction result.
type Result<T> = std::result::Result<T, AuthoringError>;
/// Visible original spellings and their lexical identifiers.
type Scope<'a> = [(&'a str, NodeId)];

/// Builds complete editable units after every authored declaration is known.
pub(super) fn units(state: &mut State<'_, '_>) -> Result<Vec<Unit>> {
    let mut read = Read {
        budget: &mut state.budget,
        next: 1,
        source: &[],
        module: "",
        symbols: Vec::new(),
        imports: state.resolver.graph.edges(),
        connections: Vec::new(),
        value_spans: Vec::new(),
    };
    for root in state.resolver.roots.values() {
        let kind = match state.bindings.get(&root.owner) {
            Some(binding) if binding.input => SymbolKind::External,
            Some(_) => SymbolKind::Binding,
            None => SymbolKind::Definition,
        };
        read.symbol(&root.owner, kind)?;
    }
    for template in state.templates.values() {
        read.symbol(&template.root.owner, SymbolKind::Template)?;
    }

    let mut units = Vec::new();
    for source in state.captured.sources() {
        read.module = source.module_id();
        read.source = source.bytes();
        let mut declarations = Vec::new();
        for template in state
            .templates
            .values()
            .filter(|template| in_module(&template.root.owner, source.module_id()))
        {
            let kind = read.template(template)?;
            let id = read.local_id(&template.root.owner)?;
            read.declaration(&mut declarations, &template.root, id, kind)?;
        }
        for root in state
            .resolver
            .roots
            .values()
            .filter(|root| in_module(&root.owner, source.module_id()))
        {
            let kind = if let Some(binding) = state.bindings.get(&root.owner) {
                let ty = read.ty(root.ty.as_ref().ok_or(AuthoringError::NotEditable)?, 1)?;
                if binding.input {
                    DeclarationKind::ExternalInput { ty }
                } else {
                    let value = read.expression(&binding.tokens, &[], 1)?;
                    DeclarationKind::Binding { ty, value }
                }
            } else {
                read.definition(root)?
            };
            let id = read.local_id(&root.owner)?;
            read.declaration(&mut declarations, root, id, kind)?;
        }
        for matrix in state
            .matrices
            .iter()
            .filter(|matrix| in_module(&matrix.root.owner, source.module_id()))
        {
            let kind = read.matrix(matrix)?;
            let id = read.id()?;
            read.declaration(&mut declarations, &matrix.root, id, kind)?;
        }
        read.budget
            .charge(
                (state.resolver.roots.len() + state.templates.len() + state.matrices.len()) as u64,
            )
            .map_err(compiler_error)?;
        let unit = read.finish_unit(source, &state.captured.composition, declarations)?;
        read.push(&mut units, unit)?;
    }
    Ok(units)
}

/// Returns whether an exact logical owner belongs to this source.
fn in_module(owner: &ModuleSymbolIdentity, module: &str) -> bool {
    owner.module().module_name() == module
}

/// Name resolution category for a complete project declaration.
#[derive(Clone, Copy, Eq, PartialEq)]
enum SymbolKind {
    /// Ordinary immutable binding.
    Binding,
    /// Explicit runtime input.
    External,
    /// Template with lexical parameters.
    Template,
    /// Nominal record or variant.
    Definition,
}

/// One original declaration and its model identifier.
#[derive(Clone, Copy)]
struct Symbol<'a> {
    /// Exact logical declaration, independent of alias spelling.
    owner: &'a ModuleSymbolIdentity,
    /// Model-local target identifier.
    id: NodeId,
    /// Allowed source occurrences.
    kind: SymbolKind,
}

/// Copies only supported original source forms under the current parser budget.
struct Read<'b, 'c, 'a> {
    /// Shared compiler work/storage policy.
    budget: &'b mut Budget<'c>,
    /// Next model-local identifier.
    next: NodeId,
    /// Module holding the current source occurrence.
    module: &'a str,
    /// Exact captured buffer holding authored spans.
    source: &'a [u8],
    /// Exact declarations and model IDs across the capture.
    symbols: Vec<Symbol<'a>>,
    /// Canonical source-local module qualifiers.
    imports: &'a [graph::Import],
    /// Collected connections owned by the current unit.
    connections: Vec<Connection>,
    /// Original value occurrences for lexical comment attachment in this unit.
    value_spans: Vec<comments::ValueSpan>,
}

impl<'a> Read<'_, '_, 'a> {
    /// Attaches lexical trivia and publishes one complete source-backed unit.
    fn finish_unit(
        &mut self,
        source: &crate::CapturedProjectSource,
        catalogue: &crate::CapturedCompositionProject,
        mut declarations: Vec<(ByteSpan, Declaration)>,
    ) -> Result<Unit> {
        declarations.sort_unstable_by_key(|(span, _)| span.start());
        let comments = comments::read(
            source.bytes(),
            &declarations,
            &self.value_spans,
            self.budget,
        )?;
        self.value_spans.clear();
        let mut ordered = Vec::new();
        for (_, declaration) in declarations {
            self.push(&mut ordered, declaration)?;
        }
        let connections = std::mem::take(&mut self.connections);
        let (imports, uses) = self.directives(catalogue)?;
        Ok(Unit {
            module: self.text(source.module_id())?,
            source_id: self.text(source.source_id())?,
            model: Model {
                imports,
                uses,
                declarations: ordered,
                connections,
                comments,
            },
        })
    }

    /// Copies validated directives in canonical target and alias order.
    fn directives(
        &mut self,
        catalogue: &crate::CapturedCompositionProject,
    ) -> Result<(Vec<ImportDirective>, Vec<VocabularyDirective>)> {
        self.budget
            .charge(self.imports.len() as u64)
            .map_err(compiler_error)?;
        let mut imports = Vec::new();
        let source_module = self.module;
        for directive in self
            .imports
            .iter()
            .filter(|edge| edge.from() == source_module)
        {
            let module = self.text(directive.target())?;
            let alias = self.text(directive.alias())?;
            self.push(&mut imports, ImportDirective { module, alias })?;
        }
        let mut uses = Vec::new();
        for (alias, owner) in catalogue.vocabulary_aliases(self.module) {
            let identity = self.text(owner.identity())?;
            let revision = self.text(owner.version())?;
            let alias = self.text(alias)?;
            self.push(
                &mut uses,
                VocabularyDirective {
                    identity,
                    revision,
                    alias,
                },
            )?;
        }
        uses.sort_unstable_by(|a, b| (&a.identity, &a.alias).cmp(&(&b.identity, &b.alias)));
        Ok((imports, uses))
    }

    /// Retains a new bounded model identifier.
    fn id(&mut self) -> Result<NodeId> {
        self.budget.charge(1).map_err(compiler_error)?;
        let id = self.next;
        if id > self.budget.expression.nodes {
            return Err(AuthoringError::Limit);
        }
        self.next = id.checked_add(1).ok_or(AuthoringError::Limit)?;
        Ok(id)
    }

    /// Copies source spelling under bounded, fallible storage.
    fn text(&mut self, value: &str) -> Result<String> {
        self.budget
            .bytes(value.len() as u64)
            .map_err(compiler_error)?;
        text(value).map_err(|_| AuthoringError::Limit)
    }

    /// Retains one model element with bounded, fallible capacity.
    fn push<T>(&mut self, values: &mut Vec<T>, item: T) -> Result<()> {
        self.budget.retain::<T>(1).map_err(compiler_error)?;
        values.try_retain(1).map_err(|_| AuthoringError::Limit)?;
        values.push(item);
        Ok(())
    }

    /// Retains a declaration with its original ordering key.
    fn declaration(
        &mut self,
        declarations: &mut Vec<(ByteSpan, Declaration)>,
        root: &super::super::Root,
        id: NodeId,
        kind: DeclarationKind,
    ) -> Result<()> {
        let name = self.text(root.owner.declaration_name())?;
        self.push(
            declarations,
            (
                root.location.span(),
                Declaration {
                    id,
                    name,
                    public: root.public,
                    kind,
                },
            ),
        )
    }

    /// Reads parameters and defaults in lexical scope before reading the body.
    fn template(&mut self, template: &parser::TemplateSyntax<'_>) -> Result<DeclarationKind> {
        let mut scope = Vec::new();
        let mut parameters = Vec::new();
        for parameter in &template.parameters {
            let default = if parameter.default.is_empty() {
                None
            } else {
                Some(self.expression(&parameter.default, &scope, 1)?)
            };
            let id = self.id()?;
            self.push(&mut scope, (parameter.name, id))?;
            let name = self.text(parameter.name)?;
            let ty = self.ty(&parameter.ty, 1)?;
            self.push(
                &mut parameters,
                Parameter {
                    id,
                    name,
                    phase: parameter.phase,
                    ty,
                    default,
                },
            )?;
        }
        Ok(DeclarationKind::Template {
            parameters,
            result: self.ty(
                template
                    .root
                    .ty
                    .as_ref()
                    .ok_or(AuthoringError::NotEditable)?,
                1,
            )?,
            body: self.expression(&template.body, &scope, 1)?,
        })
    }

    /// Retains axis scopes, the application and optional matrix clauses in source form.
    fn matrix(&mut self, matrix: &parser::MatrixSyntax<'_>) -> Result<DeclarationKind> {
        let mut axes = Vec::new();
        let mut scope = Vec::new();
        for (name, tokens) in &matrix.axes {
            let values = self.expression(tokens, &[], 1)?;
            let id = self.id()?;
            self.push(&mut scope, (*name, id))?;
            let name = self.text(name)?;
            self.push(&mut axes, Axis { id, name, values })?;
        }
        let application = self.application(&matrix.template, &matrix.arguments, &scope, 1)?;
        let filter = if matrix.filter.is_empty() {
            None
        } else {
            Some(self.expression(&matrix.filter, &scope, 1)?)
        };
        let exclusions = if matrix.exclusions.is_empty() {
            None
        } else {
            Some(self.exclusions(&matrix.exclusions, &scope)?)
        };
        Ok(DeclarationKind::Matrix {
            application,
            axes,
            filter,
            exclusions,
        })
    }

    /// Resolves each exclusion member to the authored axis without entering its binder scope.
    fn exclusions(
        &mut self,
        tokens: &[Lex<'_>],
        axes: &Scope<'_>,
    ) -> Result<Vec<Vec<ExclusionMember>>> {
        let mut tuples = Vec::new();
        for tuple in self.split(ungroup(tokens, "[", "]")?)? {
            let mut members = Vec::new();
            for member in self.split(ungroup(tuple, "{", "}")?)? {
                let (name, expression) = named(member)?;
                let binder = lookup(axes, name).ok_or(AuthoringError::NotEditable)?;
                let value = self.expression(expression, &[], 1)?;
                self.push(
                    &mut members,
                    ExclusionMember {
                        axis: binder,
                        value,
                    },
                )?;
            }
            self.push(&mut tuples, members)?;
        }
        Ok(tuples)
    }

    /// Resolves the template against original declaration IDs and reads explicit arguments.
    fn application(
        &mut self,
        target: &[Lex<'_>],
        tokens: &[Lex<'_>],
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<Application> {
        let target = self.resolve(target)?;
        if target.kind != SymbolKind::Template {
            return Err(AuthoringError::NotEditable);
        }
        let mut arguments = Vec::new();
        for argument in self.split(tokens)? {
            let (name, tokens) = named(argument)?;
            let name = self.text(name)?;
            let value = self.expression(tokens, scope, depth)?;
            self.push(&mut arguments, Argument { name, value })?;
        }
        Ok(Application {
            target: target.id,
            arguments,
        })
    }

    /// Splits groups using the compiler's comma and nesting rules.
    fn split<'t, 's>(&mut self, tokens: &'t [Lex<'s>]) -> Result<Vec<&'t [Lex<'s>]>> {
        self.budget
            .charge(tokens.len() as u64)
            .map_err(compiler_error)?;
        self.budget
            .retain::<&[Lex<'_>]>(tokens.len())
            .map_err(compiler_error)?;
        parser::split(tokens).map_err(compiler_error)
    }

    /// Projects the supported source expressions without folding or substituting.
    fn expression(
        &mut self,
        tokens: &[Lex<'_>],
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<Expression> {
        if depth > self.budget.expression.syntax_depth {
            return Err(AuthoringError::Limit);
        }
        self.budget
            .charge((tokens.len() + scope.len()) as u64)
            .map_err(compiler_error)?;
        let binary = resolution::source_binary(tokens, None).map_err(compiler_error)?;
        if binary.is_none() && tokens.first().is_some_and(|token| token.spelling == "(") {
            let value = self.expression(ungroup(tokens, "(", ")")?, scope, depth + 1)?;
            self.remember_value(tokens, value.id)?;
            return Ok(value);
        }
        let id = self.id()?;
        let kind = if let Some((index, operator)) = binary {
            let left = self.expression(&tokens[..index], scope, depth + 1)?;
            let right = self.expression(&tokens[index + 1..], scope, depth + 1)?;
            let operands = self.boxed([left, right])?;
            match operator {
                BinaryOperator::Equal | BinaryOperator::NotEqual => ExpressionKind::Compare {
                    different: operator == BinaryOperator::NotEqual,
                    operands,
                },
                _ => ExpressionKind::Binary { operator, operands },
            }
        } else {
            self.non_binary(tokens, scope, id, depth)?
        };
        self.remember_value(tokens, id)?;
        Ok(Expression { id, kind })
    }

    /// Retains a value boundary, including outer grouping when present.
    fn remember_value(&mut self, tokens: &[Lex<'_>], id: NodeId) -> Result<()> {
        let first = tokens.first().ok_or(AuthoringError::NotEditable)?;
        let end = tokens.last().ok_or(AuthoringError::NotEditable)?.span.end();
        let span = ByteSpan::new(first.span.start(), end).map_err(|_| AuthoringError::Limit)?;
        self.budget
            .retain::<comments::ValueSpan>(1)
            .map_err(compiler_error)?;
        self.value_spans
            .try_retain(1)
            .map_err(|_| AuthoringError::Limit)?;
        self.value_spans.push(comments::ValueSpan { id, span });
        Ok(())
    }

    /// Reads a primary, prefix, or control expression.
    fn non_binary(
        &mut self,
        tokens: &[Lex<'_>],
        scope: &Scope<'_>,
        id: NodeId,
        depth: u64,
    ) -> Result<ExpressionKind> {
        Ok(match tokens {
            [token] if token.spelling.starts_with("$\"") => {
                self.interpolation(*token, scope, depth)?
            }
            [token] => self.atom(*token, scope, id)?,
            [
                Lex {
                    spelling: "instantiate",
                    ..
                },
                rest @ ..,
            ] => {
                let mut cursor = 0;
                parser::name(rest, &mut cursor).map_err(compiler_error)?;
                let args = ungroup(&rest[cursor..], "(", ")")?;
                ExpressionKind::Instantiate(self.application(
                    &rest[..cursor],
                    args,
                    scope,
                    depth + 1,
                )?)
            }
            [
                Lex {
                    spelling: "ref", ..
                },
                rest @ ..,
            ] => {
                let target = self.resolve(ungroup(rest, "(", ")")?)?;
                self.connection(id, target, ConnectionKind::Reference)?
            }
            [_, Lex { spelling: "::", .. }, _] => {
                let target = self.resolve(tokens)?;
                self.binding_value(id, target)?
            }
            [Lex { spelling: "if", .. }, ..] => self.conditional(tokens, scope, depth)?,
            [
                Lex {
                    spelling: "match", ..
                },
                ..,
            ] => self.matching(tokens, scope, depth)?,
            [
                Lex {
                    spelling: "output", ..
                },
                ..,
            ] => self.output(tokens, depth)?,
            [
                Lex {
                    spelling: "text", ..
                },
                rest @ ..,
            ] => {
                let value = self.expression(ungroup(rest, "(", ")")?, scope, depth + 1)?;
                ExpressionKind::Text(self.boxed(value)?)
            }
            [
                Lex {
                    spelling: "!" | "-",
                    ..
                },
                rest @ ..,
            ] => {
                let operator = if tokens[0].spelling == "!" {
                    UnaryOperator::Not
                } else {
                    UnaryOperator::Negate
                };
                let value = self.expression(rest, scope, depth + 1)?;
                ExpressionKind::Unary {
                    operator,
                    value: self.boxed(value)?,
                }
            }
            [Lex { spelling: "{", .. }, ..] => {
                let mut fields = Vec::new();
                for member in self.split(ungroup(tokens, "{", "}")?)? {
                    let (name, tokens) = named(member)?;
                    let name = self.text(name)?;
                    let value = self.expression(tokens, scope, depth + 1)?;
                    self.push(&mut fields, FieldValue { name, value })?;
                }
                ExpressionKind::Record(fields)
            }
            [Lex { spelling: "[", .. }, ..] => {
                let mut items = Vec::new();
                for item in self.split(ungroup(tokens, "[", "]")?)? {
                    let value = self.expression(item, scope, depth + 1)?;
                    self.push(&mut items, value)?;
                }
                ExpressionKind::List(items)
            }
            _ => return Err(AuthoringError::NotEditable),
        })
    }

    /// Reads interpolation fragments and each inserted expression under the same scope.
    fn interpolation(
        &mut self,
        token: Lex<'_>,
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<ExpressionKind> {
        let raw = token.spelling;
        let offset = usize::try_from(token.span.start()).map_err(|_| AuthoringError::Limit)?;
        let mut parts = Vec::new();
        let mut start = 2;
        while let Some((open, close)) =
            parser::interpolation_next(raw, start, self.budget).map_err(compiler_error)?
        {
            if open > start {
                let literal = resolution::interpolation_text(&raw[start..open], self.budget)
                    .map_err(compiler_error)?;
                self.push(&mut parts, InterpolationPart::Literal(literal))?;
            }
            let bytes = &raw.as_bytes()[open + 2..close];
            let mut inner =
                parser::lex(bytes, offset + open + 2, self.budget).map_err(compiler_error)?;
            inner.retain(|token| !token.spelling.starts_with(['\n', '\r']));
            let value = self.expression(&inner, scope, depth + 1)?;
            self.push(&mut parts, InterpolationPart::Expression(value))?;
            start = close + 1;
        }
        if start < raw.len() - 1 || parts.is_empty() {
            let literal = resolution::interpolation_text(&raw[start..raw.len() - 1], self.budget)
                .map_err(compiler_error)?;
            self.push(&mut parts, InterpolationPart::Literal(literal))?;
        }
        Ok(ExpressionKind::Interpolate(parts))
    }

    /// Extracts ordered member types and the original closed defaults from a nominal definition.
    fn definition(&mut self, root: &super::super::Root) -> Result<DeclarationKind> {
        if root.variant {
            let mut alternatives = Vec::new();
            for (tag, ty) in &root.fields {
                let tag = self.text(tag)?;
                let ty = self.ty(ty, 1)?;
                self.push(&mut alternatives, Alternative { tag, ty })?;
            }
            return Ok(DeclarationKind::Variant(alternatives));
        }
        let span = root.location.span();
        let start = usize::try_from(span.start()).map_err(|_| AuthoringError::Limit)?;
        let end = usize::try_from(span.end()).map_err(|_| AuthoringError::Limit)?;
        let tokens =
            parser::lex(&self.source[start..end], start, self.budget).map_err(compiler_error)?;
        let mut compact = Vec::new();
        for token in tokens {
            if !token.spelling.starts_with(['\n', '\r']) {
                self.push(&mut compact, token)?;
            }
        }
        let body = ungroup(&compact[usize::from(root.public) + 2..], "{", "}")?;
        let members = self.split(body)?;
        let mut fields = Vec::new();
        if members.len() != root.fields.len() {
            return Err(AuthoringError::NotEditable);
        }
        for ((name, ty), tokens) in root.fields.iter().zip(members) {
            let default = tokens
                .iter()
                .position(|token| token.spelling == "=")
                .map(|index| self.expression(&tokens[index + 1..], &[], 1))
                .transpose()?;
            let ty = self.ty(ty, 1)?;
            let name = self.text(name)?;
            self.push(&mut fields, RecordField { name, ty, default })?;
        }
        Ok(DeclarationKind::Record(fields))
    }

    /// Retains all branches under the original lexical frame.
    fn conditional(
        &mut self,
        tokens: &[Lex<'_>],
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<ExpressionKind> {
        let open = resolution::first_group(tokens, 1).map_err(compiler_error)?;
        let guard = self.expression(&tokens[1..open], scope, depth + 1)?;
        let mut cursor = open;
        let then_tokens = parser::group(tokens, &mut cursor, "{", "}").map_err(compiler_error)?;
        parser::expect(tokens, &mut cursor, "else").map_err(compiler_error)?;
        let then_value = self.expression(then_tokens, scope, depth + 1)?;
        let else_value =
            self.expression(ungroup(&tokens[cursor..], "{", "}")?, scope, depth + 1)?;
        Ok(ExpressionKind::If(
            self.boxed([guard, then_value, else_value])?,
        ))
    }

    /// Retains source arm order and a distinct lexical binder per alternative.
    fn matching(
        &mut self,
        tokens: &[Lex<'_>],
        scope: &Scope<'_>,
        depth: u64,
    ) -> Result<ExpressionKind> {
        let open = resolution::first_group(tokens, 1).map_err(compiler_error)?;
        let value = self.expression(&tokens[1..open], scope, depth + 1)?;
        let value = self.boxed(value)?;
        let mut arms = Vec::new();
        for arm in self.split(ungroup(&tokens[open..], "{", "}")?)? {
            let tag = self.text(arm[0].spelling)?;
            let mut cursor = 1;
            let [binder_token] =
                parser::group(arm, &mut cursor, "(", ")").map_err(compiler_error)?
            else {
                return Err(AuthoringError::NotEditable);
            };
            parser::expect(arm, &mut cursor, "=>").map_err(compiler_error)?;
            let binder = self.id()?;
            let mut scoped = Vec::new();
            for &entry in scope {
                self.push(&mut scoped, entry)?;
            }
            self.push(&mut scoped, (binder_token.spelling, binder))?;
            let name = self.text(binder_token.spelling)?;
            let body = self.expression(&arm[cursor..], &scoped, depth + 1)?;
            self.push(
                &mut arms,
                MatchArm {
                    tag,
                    binder,
                    name,
                    body,
                },
            )?;
        }
        Ok(ExpressionKind::Match { value, arms })
    }

    /// Retains an output contract, a producer reference edge and typed selector operations.
    fn output(&mut self, tokens: &[Lex<'_>], depth: u64) -> Result<ExpressionKind> {
        let mut cursor = 1;
        let type_tokens = parser::group(tokens, &mut cursor, "<", ">").map_err(compiler_error)?;
        let authored_type = parser::ty(type_tokens, self.source).map_err(compiler_error)?;
        let ty = self.ty(&authored_type, 1)?;
        let arguments = self.split(ungroup(&tokens[cursor..], "(", ")")?)?;
        let [producer, result, selector] = arguments.as_slice() else {
            return Err(AuthoringError::NotEditable);
        };
        let producer = self.expression(producer, &[], depth + 1)?;
        let producer = self.boxed(producer)?;
        let result_syntax = parser::ty(result, self.source).map_err(compiler_error)?;
        let result = self.ty(&result_syntax, 1)?;
        let selector =
            resolution::source_selector(selector, self.budget, None).map_err(compiler_error)?;
        Ok(ExpressionKind::Output {
            ty,
            producer,
            result,
            selector,
        })
    }

    /// Charges recursive model storage before allocation.
    fn boxed<T>(&mut self, value: T) -> Result<Box<T>> {
        self.budget.retain::<T>(1).map_err(compiler_error)?;
        boxed(value).map_err(|_| AuthoringError::Limit)
    }

    /// Distinguishes typed literal payloads from lexical names.
    fn atom(&mut self, token: Lex<'_>, scope: &Scope<'_>, id: NodeId) -> Result<ExpressionKind> {
        let spelling = token.spelling;
        if spelling.starts_with('"') {
            return Ok(ExpressionKind::String(
                parser::string(spelling, self.budget).map_err(compiler_error)?,
            ));
        }
        match spelling {
            "true" => Ok(ExpressionKind::Bool(true)),
            "false" => Ok(ExpressionKind::Bool(false)),
            "null" => Ok(ExpressionKind::Null),
            _ if spelling.as_bytes().first().is_some_and(u8::is_ascii_digit) => {
                ExactNumber::from_source(
                    spelling,
                    self.budget.expression.coefficient_digits,
                    self.budget.expression.absolute_scale,
                )
                .map_err(|_| AuthoringError::NotEditable)?;
                Ok(ExpressionKind::Number(self.text(spelling)?))
            }
            _ => {
                if let Some(binder) = lookup(scope, spelling) {
                    return Ok(ExpressionKind::Bound(binder));
                }
                let target = self.resolve(&[token])?;
                self.binding_value(id, target)
            }
        }
    }

    /// Retains one original declaration identity before reading any edges.
    fn symbol(&mut self, owner: &'a ModuleSymbolIdentity, kind: SymbolKind) -> Result<()> {
        self.budget
            .retain::<Symbol<'_>>(1)
            .map_err(compiler_error)?;
        self.symbols
            .try_retain(1)
            .map_err(|_| AuthoringError::Limit)?;
        let id = self.id()?;
        self.symbols.push(Symbol { owner, id, kind });
        Ok(())
    }

    /// Finds the preassigned declaration ID.
    fn local_id(&mut self, owner: &ModuleSymbolIdentity) -> Result<NodeId> {
        self.budget
            .charge(self.symbols.len() as u64)
            .map_err(compiler_error)?;
        self.symbols
            .iter()
            .find(|symbol| symbol.owner == owner)
            .map(|symbol| symbol.id)
            .ok_or(AuthoringError::NotEditable)
    }

    /// Resolves an original local or imported name through the checked capture graph.
    fn resolve(&mut self, tokens: &[Lex<'_>]) -> Result<Symbol<'a>> {
        self.budget
            .charge((tokens.len() + self.imports.len() + self.symbols.len()) as u64)
            .map_err(compiler_error)?;
        let mut cursor = 0;
        let (alias, name, _) = parser::name(tokens, &mut cursor).map_err(compiler_error)?;
        if cursor != tokens.len() {
            return Err(AuthoringError::NotEditable);
        }
        let module = if let Some(alias) = alias {
            self.imports
                .iter()
                .find(|edge| edge.from() == self.module && edge.alias() == alias)
                .ok_or(AuthoringError::NotEditable)?
                .target()
        } else {
            self.module
        };
        self.symbols
            .iter()
            .copied()
            .find(|symbol| {
                in_module(symbol.owner, module) && symbol.owner.declaration_name() == name
            })
            .ok_or(AuthoringError::NotEditable)
    }

    /// Distinguishes runtime input operands from ordinary immutable value edges.
    fn binding_value(&mut self, id: NodeId, target: Symbol<'_>) -> Result<ExpressionKind> {
        match target.kind {
            SymbolKind::External => Ok(ExpressionKind::External(target.id)),
            SymbolKind::Binding => self.connection(id, target, ConnectionKind::Reuse),
            SymbolKind::Template | SymbolKind::Definition => Err(AuthoringError::NotEditable),
        }
    }

    /// Records a binding relationship outside its payload-free model input node.
    fn connection(
        &mut self,
        input: NodeId,
        target: Symbol<'_>,
        kind: ConnectionKind,
    ) -> Result<ExpressionKind> {
        if matches!(target.kind, SymbolKind::Template | SymbolKind::Definition) {
            return Err(AuthoringError::NotEditable);
        }
        self.budget
            .retain::<Connection>(1)
            .map_err(compiler_error)?;
        self.connections
            .try_retain(1)
            .map_err(|_| AuthoringError::Limit)?;
        self.connections.push(Connection {
            input,
            target: target.id,
            kind,
        });
        Ok(ExpressionKind::Input)
    }

    /// Copies bounded authored wrappers without carrying a private syntax node.
    fn ty(&mut self, ty: &TypeExpr, depth: u64) -> Result<SourceType> {
        if depth > self.budget.expression.syntax_depth {
            return Err(AuthoringError::Limit);
        }
        self.budget.charge(1).map_err(compiler_error)?;
        let wrap = |read: &mut Self, inner| {
            read.budget
                .retain::<SourceType>(1)
                .map_err(compiler_error)?;
            boxed(read.ty(inner, depth + 1)?).map_err(|_| AuthoringError::Limit)
        };
        match ty {
            TypeExpr::Url => Ok(SourceType::Url),
            TypeExpr::Path => Ok(SourceType::Path),
            TypeExpr::List(inner) => Ok(SourceType::List(wrap(self, inner)?)),
            TypeExpr::Ref(inner) => Ok(SourceType::Reference(wrap(self, inner)?)),
            TypeExpr::Nullable(inner) => Ok(SourceType::Nullable(wrap(self, inner)?)),
            TypeExpr::Nominal(qualifier, name, _) => Ok(SourceType::Nominal {
                qualifier: qualifier
                    .as_deref()
                    .map(|alias| self.text(alias))
                    .transpose()?,
                name: self.text(name)?,
            }),
            TypeExpr::Bool => Ok(SourceType::Scalar(ScalarType::Bool)),
            TypeExpr::Num => Ok(SourceType::Scalar(ScalarType::Num)),
            TypeExpr::String => Ok(SourceType::Scalar(ScalarType::String)),
        }
    }
}

/// Finds an original lexical binder or template declaration ID.
fn lookup(scope: &Scope<'_>, name: &str) -> Option<NodeId> {
    scope
        .iter()
        .rev()
        .find_map(|&(key, id)| (key == name).then_some(id))
}

/// Borrows the interior of a single complete compiler group.
fn ungroup<'t, 'a>(tokens: &'t [Lex<'a>], open: &str, close: &str) -> Result<&'t [Lex<'a>]> {
    let mut cursor = 0;
    let group = parser::group(tokens, &mut cursor, open, close).map_err(compiler_error)?;
    if cursor == tokens.len() {
        Ok(group)
    } else {
        Err(AuthoringError::NotEditable)
    }
}

/// Reads a name and explicit value before typing or folding.
fn named<'t, 'a>(tokens: &'t [Lex<'a>]) -> Result<(&'a str, &'t [Lex<'a>])> {
    let [name, Lex { spelling: ":", .. }, expression @ ..] = tokens else {
        return Err(AuthoringError::NotEditable);
    };
    Ok((name.spelling, expression))
}
