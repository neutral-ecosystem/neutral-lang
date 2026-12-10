// SPDX-License-Identifier: Apache-2.0

//! Extracts the editable subset from the same parsed source used by compilation.

use super::super::{Budget, State, TypeExpr, parser::Lex};
use super::{
    Application, Argument, AuthoringError, Axis, Declaration, DeclarationKind, ExclusionMember,
    Expression, ExpressionKind, Model, NodeId, Parameter, ScalarType, compiler_error, parser,
};
use neutral_core::allocation::{RetainCapacity, boxed, text};
use neutral_ir::ExactNumber;

/// Atomic source model extraction result.
type Result<T> = std::result::Result<T, AuthoringError>;
/// Visible original spellings and their lexical identifiers.
type Scope<'a> = [(&'a str, NodeId)];

/// Builds a closed source-order model before semantic expansion can erase source constructs.
pub(super) fn model(
    source: &crate::CapturedProjectSource,
    state: &mut State<'_, '_>,
) -> Result<Model> {
    let mut read = Read {
        budget: &mut state.budget,
        next: 1,
    };
    read.check_source(source.bytes())?;
    let mut templates = Vec::new();
    for template in state.templates.values() {
        let id = read.id()?;
        read.push(&mut templates, (template.root.owner.declaration_name(), id))?;
    }
    let mut declarations = Vec::new();
    for (template, &(_, id)) in state.templates.values().zip(&templates) {
        let kind = read.template(template, &templates)?;
        read.declaration(&mut declarations, &template.root, id, kind)?;
    }
    for root in state.resolver.roots.values() {
        let binding = state
            .bindings
            .get(&root.owner)
            .ok_or(AuthoringError::NotEditable)?;
        let ty = scalar(root.ty.as_ref().ok_or(AuthoringError::NotEditable)?)?;
        let value = read.expression(&binding.tokens, &[], &templates, 1)?;
        let id = read.id()?;
        read.declaration(
            &mut declarations,
            root,
            id,
            DeclarationKind::Binding { ty, value },
        )?;
    }
    for matrix in &state.matrices {
        let kind = read.matrix(matrix, &templates)?;
        let id = read.id()?;
        read.declaration(&mut declarations, &matrix.root, id, kind)?;
    }
    // Source starts are unique, so an in-place unstable sort preserves the authored order.
    read.budget
        .charge(declarations.len() as u64)
        .map_err(compiler_error)?;
    declarations.sort_unstable_by_key(|(start, _)| *start);
    let mut ordered = Vec::new();
    for (_, declaration) in declarations {
        read.push(&mut ordered, declaration)?;
    }
    Ok(Model {
        declarations: ordered,
    })
}

/// Copies only supported original source forms under the current parser budget.
struct Read<'b, 'c> {
    /// Shared compiler work/storage policy.
    budget: &'b mut Budget<'c>,
    /// Next model-local identifier.
    next: NodeId,
}

impl Read<'_, '_> {
    /// Explicitly rejects comments and dependency directives excluded by this subset.
    fn check_source(&mut self, bytes: &[u8]) -> Result<()> {
        let mut end = 0;
        for token in parser::lex(bytes, 0, self.budget).map_err(compiler_error)? {
            let start = usize::try_from(token.span.start()).map_err(|_| AuthoringError::Limit)?;
            if !bytes[end..start].iter().all(u8::is_ascii_whitespace)
                || matches!(token.spelling, "import" | "use")
            {
                return Err(AuthoringError::NotEditable);
            }
            end = usize::try_from(token.span.end()).map_err(|_| AuthoringError::Limit)?;
        }
        if !bytes[end..].iter().all(u8::is_ascii_whitespace) {
            return Err(AuthoringError::NotEditable);
        }
        Ok(())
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
        declarations: &mut Vec<(u64, Declaration)>,
        root: &super::super::Root,
        id: NodeId,
        kind: DeclarationKind,
    ) -> Result<()> {
        let name = self.text(root.owner.declaration_name())?;
        self.push(
            declarations,
            (
                root.location.span().start(),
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
    fn template(
        &mut self,
        template: &parser::TemplateSyntax<'_>,
        templates: &Scope<'_>,
    ) -> Result<DeclarationKind> {
        let mut scope = Vec::new();
        let mut parameters = Vec::new();
        for parameter in &template.parameters {
            let default = if parameter.default.is_empty() {
                None
            } else {
                Some(self.expression(&parameter.default, &scope, templates, 1)?)
            };
            let id = self.id()?;
            self.push(&mut scope, (parameter.name, id))?;
            let name = self.text(parameter.name)?;
            self.push(
                &mut parameters,
                Parameter {
                    id,
                    name,
                    phase: parameter.phase,
                    ty: scalar(&parameter.ty)?,
                    default,
                },
            )?;
        }
        Ok(DeclarationKind::Template {
            parameters,
            result: scalar(
                template
                    .root
                    .ty
                    .as_ref()
                    .ok_or(AuthoringError::NotEditable)?,
            )?,
            body: self.expression(&template.body, &scope, templates, 1)?,
        })
    }

    /// Retains axis scopes, the application and optional matrix clauses in source form.
    fn matrix(
        &mut self,
        matrix: &parser::MatrixSyntax<'_>,
        templates: &Scope<'_>,
    ) -> Result<DeclarationKind> {
        let mut axes = Vec::new();
        let mut scope = Vec::new();
        for (name, tokens) in &matrix.axes {
            let values = self.expression(tokens, &[], templates, 1)?;
            let id = self.id()?;
            self.push(&mut scope, (*name, id))?;
            let name = self.text(name)?;
            self.push(&mut axes, Axis { id, name, values })?;
        }
        let [target] = matrix.template.as_slice() else {
            return Err(AuthoringError::NotEditable);
        };
        let application =
            self.application(target.spelling, &matrix.arguments, &scope, templates, 1)?;
        let filter = if matrix.filter.is_empty() {
            None
        } else {
            Some(self.expression(&matrix.filter, &scope, templates, 1)?)
        };
        let exclusions = if matrix.exclusions.is_empty() {
            None
        } else {
            Some(self.exclusions(&matrix.exclusions, &scope, templates)?)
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
        templates: &Scope<'_>,
    ) -> Result<Vec<Vec<ExclusionMember>>> {
        let mut tuples = Vec::new();
        for tuple in self.split(ungroup(tokens, "[", "]")?)? {
            let mut members = Vec::new();
            for member in self.split(ungroup(tuple, "{", "}")?)? {
                let (name, expression) = named(member)?;
                let binder = lookup(axes, name).ok_or(AuthoringError::NotEditable)?;
                let value = self.expression(expression, &[], templates, 1)?;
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
        target: &str,
        tokens: &[Lex<'_>],
        scope: &Scope<'_>,
        templates: &Scope<'_>,
        depth: u64,
    ) -> Result<Application> {
        self.budget
            .charge(templates.len() as u64)
            .map_err(compiler_error)?;
        let target = lookup(templates, target).ok_or(AuthoringError::NotEditable)?;
        let mut arguments = Vec::new();
        for argument in self.split(tokens)? {
            let (name, tokens) = named(argument)?;
            let name = self.text(name)?;
            let value = self.expression(tokens, scope, templates, depth)?;
            self.push(&mut arguments, Argument { name, value })?;
        }
        Ok(Application { target, arguments })
    }

    /// Splits groups using the compiler's comma and nesting rules.
    fn split<'t, 'a>(&mut self, tokens: &'t [Lex<'a>]) -> Result<Vec<&'t [Lex<'a>]>> {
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
        templates: &Scope<'_>,
        depth: u64,
    ) -> Result<Expression> {
        if depth > self.budget.expression.syntax_depth {
            return Err(AuthoringError::Limit);
        }
        self.budget
            .charge((tokens.len() + scope.len()) as u64)
            .map_err(compiler_error)?;
        let id = self.id()?;
        let kind = if let Some((index, different)) = comparison(tokens) {
            let left = self.expression(&tokens[..index], scope, templates, depth + 1)?;
            let right = self.expression(&tokens[index + 1..], scope, templates, depth + 1)?;
            self.budget
                .retain::<[Expression; 2]>(1)
                .map_err(compiler_error)?;
            ExpressionKind::Compare {
                different,
                operands: boxed([left, right]).map_err(|_| AuthoringError::Limit)?,
            }
        } else {
            match tokens {
                [token] => self.atom(token.spelling, scope)?,
                [
                    Lex {
                        spelling: "instantiate",
                        ..
                    },
                    target,
                    rest @ ..,
                ] => {
                    let args = ungroup(rest, "(", ")")?;
                    ExpressionKind::Instantiate(self.application(
                        target.spelling,
                        args,
                        scope,
                        templates,
                        depth + 1,
                    )?)
                }
                [Lex { spelling: "[", .. }, ..] => {
                    let mut items = Vec::new();
                    for item in self.split(ungroup(tokens, "[", "]")?)? {
                        let value = self.expression(item, scope, templates, depth + 1)?;
                        self.push(&mut items, value)?;
                    }
                    ExpressionKind::List(items)
                }
                _ => return Err(AuthoringError::NotEditable),
            }
        };
        Ok(Expression { id, kind })
    }

    /// Distinguishes typed literal payloads from lexical names.
    fn atom(&mut self, spelling: &str, scope: &Scope<'_>) -> Result<ExpressionKind> {
        if spelling.starts_with('"') {
            return Ok(ExpressionKind::String(
                parser::string(spelling, self.budget).map_err(compiler_error)?,
            ));
        }
        match spelling {
            "true" => Ok(ExpressionKind::Bool(true)),
            "false" => Ok(ExpressionKind::Bool(false)),
            _ if spelling.as_bytes().first().is_some_and(u8::is_ascii_digit) => {
                ExactNumber::from_source(
                    spelling,
                    self.budget.expression.coefficient_digits,
                    self.budget.expression.absolute_scale,
                )
                .map_err(|_| AuthoringError::NotEditable)?;
                Ok(ExpressionKind::Number(self.text(spelling)?))
            }
            _ => lookup(scope, spelling)
                .map(ExpressionKind::Bound)
                .ok_or(AuthoringError::NotEditable),
        }
    }
}

/// Finds an original lexical binder or template declaration ID.
fn lookup(scope: &Scope<'_>, name: &str) -> Option<NodeId> {
    scope
        .iter()
        .find_map(|&(key, id)| (key == name).then_some(id))
}

/// Supports the scalar type names in this editable slice.
fn scalar(ty: &TypeExpr) -> Result<ScalarType> {
    match ty {
        TypeExpr::Num => Ok(ScalarType::Num),
        TypeExpr::String => Ok(ScalarType::String),
        TypeExpr::Bool => Ok(ScalarType::Bool),
        _ => Err(AuthoringError::NotEditable),
    }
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

/// Finds a top-level equality operator without entering nested groups.
fn comparison(tokens: &[Lex<'_>]) -> Option<(usize, bool)> {
    let mut depth = 0_u64;
    for (index, token) in tokens.iter().enumerate() {
        match token.spelling {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "==" | "!=" if depth == 0 => return Some((index, token.spelling == "!=")),
            _ => {}
        }
    }
    None
}
