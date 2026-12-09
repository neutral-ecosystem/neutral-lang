// SPDX-License-Identifier: Apache-2.0

//! Owned syntax spans share the existing atomic cache; semantics and companions are never cached.
//!
//! Entries retain immutable original bytes and owned syntax spans, not borrowed
//! lexemes with extended lifetimes. A hit requires exact bytes as well as digest,
//! features, semantic tuple and parser-relevant policies. Hash equality alone is
//! only a filter. Restored spans borrow the current capture and still pass ordinary
//! namespace/limit checks in original declaration order.
//!
//! Every request reruns graph, nominal scope, all-branch semantics, normalization,
//! companions and identities. Warm syntax replays original parse work/storage
//! charges so caching cannot make a request acceptable under otherwise exhausted
//! controls. Statistics count actual parser reuse, not semantic-result memoization.
//!
//! A separate pending map stages the next bounded generation. Only complete success
//! and a final cancellation check replace existing entries; failure leaves the prior
//! generation usable. Cache byte counters cover original input bytes, not all heap
//! overhead or syntax retention. Inputs beyond cache capacity still compile normally.

use super::{
    Budget, ByteSpan, E, Lex, MatrixSyntax, ModuleSymbolIdentity, ParameterPhase, Root,
    SourceLocation, State, TemplateSyntax, TypeExpr, alloc, compile_with_parser, ec, error,
    expression_profile::SemanticProfiles, grow, parser,
};
use crate::{CapturedExpressionProject, CapturedProjectSource};
// Bring the `neutral_core::ordered::OrderedMap` definitions into this module’s scope.
use neutral_core::ordered::OrderedMap;
// Bring the `neutral_core` definitions into this module’s scope.
use neutral_core::{CancellationToken, SourceContentDigest, allocation::Shared};

/// Independent retained-unit and exact-byte budgets for one caller-owned cache.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProjectCacheLimits {
    /// Maximum retained parsed source units.
    pub source_units: u64,
    /// Maximum aggregate retained original source bytes.
    pub source_bytes: u64,
}

/// Observed unit parser execution, not captured replay or inferred equivalence.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProjectCacheStats {
    /// Units actually sent through the lexer and declaration parser this run.
    pub parsed_units: u64,
    /// Units reused from the previous successful cache generation.
    pub reused_units: u64,
    /// Existing module entries rejected for changed bytes or identity context.
    pub rejected_entries: u64,
}

/// Private exact-input syntax entry, never accepted from callers or deserialized.
pub(super) struct Entry {
    /// Immutable feature context used by the parser.
    features: Shared<Vec<String>>,
    /// Exact-byte hash is only a fast filter; bytes must also match.
    digest: SourceContentDigest,
    /// Original bytes reject stale entries and digest collisions.
    bytes: Shared<Vec<u8>>,
    /// Current `/3` expression syntax; semantic authority is never cached.
    syntax: Shared<Syntax>,
}

/// Caller-owned, bounded syntax cache with atomic successful generations.
pub struct ExpressionCompilationCache {
    /// Independent retained original-byte/unit controls.
    limits: ProjectCacheLimits,
    /// Previous successful generation in canonical logical-module order.
    entries: OrderedMap<String, Entry>,
    /// Exact total original source bytes retained.
    source_bytes: u64,
}
impl ExpressionCompilationCache {
    /// Creates an empty cache with positive independent retention budgets.
    #[must_use]
    pub fn new(limits: ProjectCacheLimits) -> Option<Self> {
        (limits.source_units != 0 && limits.source_bytes != 0).then(|| Self {
            limits,
            entries: OrderedMap::new(),
            source_bytes: 0,
        })
    }
    /// Returns retained units, not request or semantic-result counts.
    #[must_use]
    pub fn retained_units(&self) -> usize {
        self.entries.len()
    }
    /// Returns exact retained original bytes, not a promise about total heap usage.
    #[must_use]
    pub const fn retained_source_bytes(&self) -> u64 {
        self.source_bytes
    }
}

/// A token keeps only its original byte range; no cached borrow can outlive a capture.
type Tokens = Vec<ByteSpan>;
/// Ordered parameter syntax, with original source-backed name/defaults.
type Parameter = (ByteSpan, ParameterPhase, TypeExpr, Tokens, SourceLocation);
/// Ordinary source bindings never retain resolved values or generated axes.
type Binding = (ModuleSymbolIdentity, bool, Tokens);
/// An owned template definition, not a callable or normalized public contract.
struct Template {
    /// Original declaration and result-type syntax.
    root: Root,
    /// Definition-order parameters.
    parameters: Vec<Parameter>,
    /// Original body tokens.
    body: Tokens,
}
/// An unexpanded matrix, never generated values or topology.
struct Matrix {
    /// Original declaration owner and occurrence.
    root: Root,
    /// Qualified template name tokens.
    template: Tokens,
    /// Application arguments.
    arguments: Tokens,
    /// Ordered source axes.
    axes: Vec<(ByteSpan, Tokens)>,
    /// Static filter syntax.
    filter: Tokens,
    /// Exclusion syntax.
    exclusions: Tokens,
}
/// Borrowed restoration order preserves the clean parser's first failing occurrence.
enum Declaration<'a> {
    /// Ordinary nominal or value declaration.
    Root(&'a Root),
    /// Definition-scoped template.
    Template(&'a Template),
    /// Original unexpanded matrix.
    Matrix(&'a Matrix),
}
impl Declaration<'_> {
    /// Exact source order, independent of canonical symbol-map order.
    fn start(&self) -> u64 {
        // Select the rule for the current form of `self`.
        match self {
            Self::Root(root) => root.location.span().start(),
            Self::Template(template) => template.root.location.span().start(),
            Self::Matrix(matrix) => matrix.root.location.span().start(),
        }
    }
}
/// Only private source syntax from a fully successful generation may reach this type.
pub(super) struct Syntax {
    /// Exact semantic tuple, independent of package versions.
    profiles: Shared<SemanticProfiles>,
    /// Parser acceptance is policy-dependent even for unused private syntax.
    capture_limits: crate::ProjectCaptureLimits,
    /// Nominal parser and contract controls.
    composition_limits: neutral_vocabulary::composition::CompositionLimits,
    /// Expression syntax/retention controls.
    expression_limits: super::expression_profile::ExpressionLimits,
    /// Private template and matrix grammar controls.
    expansion_limits: neutral_ir::expression::templates::ExpansionLimits,
    /// Ordinary nominal/binding declarations.
    roots: Vec<Root>,
    /// Unresolved initializer/input declarations.
    bindings: Vec<Binding>,
    /// Definition-scoped templates.
    templates: Vec<Template>,
    /// Unexpanded finite matrices.
    matrices: Vec<Matrix>,
    /// Original parse charges are replayed so warm syntax cannot bypass caller controls.
    parse_work: u64,
    /// Original parse storage, separate from fallible cache-copy storage.
    parse_bytes: u64,
}

/// Retains original token spans with a proportional work/storage preflight.
fn freeze(tokens: &[Lex<'_>], budget: &mut Budget<'_>) -> Result<Tokens, E> {
    budget.retain::<ByteSpan>(tokens.len())?;
    // Accumulate the result locally before handing it to the caller.
    let mut result = Vec::new();
    // Reserve space for the next entries before extending the collection.
    grow(&mut result, tokens.len())?;
    // Append the selected entries to `result` in their existing order.
    result.extend(tokens.iter().map(|token| token.span));
    // Return the completed `result` to the caller.
    Ok(result)
}

/// Captures a source-backed name without a self-reference or unsafe lifetime extension.
fn name_span(source: &CapturedProjectSource, name: &str) -> Result<ByteSpan, E> {
    // Derive the name’s starting offset relative to the original source allocation.
    let start = name
        .as_ptr()
        .addr()
        .checked_sub(source.bytes().as_ptr().addr())
        .ok_or_else(|| error(ec::EXP_LIMIT, None))?;
    // Add the full name length to obtain the exact byte range to retain.
    let end = start
        .checked_add(name.len())
        .ok_or_else(|| error(ec::EXP_LIMIT, None))?;
    // Reject the input when `source.bytes().get(start..end)` differs from `Some(name.as_bytes())`.
    if source.bytes().get(start..end) != Some(name.as_bytes()) {
        // Return the corresponding diagnostic because an expression resource allowance has been
        // exhausted.
        return Err(error(ec::EXP_LIMIT, None));
    }
    ByteSpan::new(start as u64, end as u64).map_err(|_| error(ec::EXP_LIMIT, None))
}

/// Resolves a checked private byte range against this request's exact source bytes.
fn spelling(source: &CapturedProjectSource, span: ByteSpan) -> Result<&str, E> {
    // Use the result of `start` for `start` and propagate any error.
    let start = usize::try_from(span.start()).map_err(|_| error(ec::EXP_LIMIT, None))?;
    // Use the result of `end` for `end` and propagate any error.
    let end = usize::try_from(span.end()).map_err(|_| error(ec::EXP_LIMIT, None))?;
    std::str::from_utf8(
        source
            .bytes()
            .get(start..end)
            .ok_or_else(|| error(ec::EXP_LIMIT, None))?,
    )
    .map_err(|_| error(ec::EXP_SYNTAX, None))
}

/// Rebinds spans to current immutable capture storage; never reparses or evaluates.
fn thaw<'a>(
    source: &'a CapturedProjectSource,
    tokens: &[ByteSpan],
    budget: &mut Budget<'_>,
) -> Result<Vec<Lex<'a>>, E> {
    budget.retain::<Lex<'_>>(tokens.len())?;
    // Accumulate the result locally before handing it to the caller.
    let mut result = Vec::new();
    // Reserve space for the next entries before extending the collection.
    grow(&mut result, tokens.len())?;
    // Visit each `span` from `tokens` in its existing order.
    for span in tokens {
        // Append the constructed entry to `result`.
        result.push(Lex {
            spelling: spelling(source, *span)?,
            span: *span,
        });
    }
    // Return the completed `result` to the caller.
    Ok(result)
}

impl Syntax {
    /// Snapshots source-only syntax before any resolution, normalization or matrix expansion.
    #[allow(clippy::too_many_lines)]
    fn retain(
        source: &CapturedProjectSource,
        state: &mut State<'_, '_>,
        work: u64,
        bytes: u64,
    ) -> Result<Self, E> {
        // Compute the module from `source.module_id()`.
        let module = source.module_id();
        // Debit traversal work and observe cancellation before continuing.
        state.budget.charge(
            (state.resolver.roots.len() + state.templates.len() + state.matrices.len()) as u64 + 1,
        )?;
        // Initialize `roots` as an empty collection.
        let mut roots = Vec::new();
        // Initialize `bindings` as an empty collection.
        let mut bindings = Vec::new();
        // Visit each `(owner, root)` from `&state.resolver.roots` in its existing order.
        for (owner, root) in &state.resolver.roots {
            // Handle the case where `owner.module().module_name()` differs from `module`.
            if owner.module().module_name() != module {
                continue;
            }
            state.budget.retain::<Root>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut roots, 1)?;
            // Copy the source declaration together with its original location and owned syntax.
            roots.push(state.budget.copy_root(root)?);
            // Use the binding when `state.bindings.get(owner)` supplies it.
            if let Some(binding) = state.bindings.get(owner) {
                state.budget.retain::<Binding>(1)?;
                // Reserve space for the next entries before extending the collection.
                grow(&mut bindings, 1)?;
                // Append the constructed entry to `bindings`.
                bindings.push((
                    state.budget.copy_symbol(owner)?,
                    binding.input,
                    freeze(&binding.tokens, &mut state.budget)?,
                ));
            }
        }
        // Initialize `templates` as an empty collection.
        let mut templates = Vec::new();
        // Visit each `template` from `state` in its existing order.
        for template in state
            .templates
            .values()
            .filter(|t| t.root.owner.module().module_name() == module)
        {
            state.budget.retain::<Template>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut templates, 1)?;
            state
                .budget
                .retain::<Parameter>(template.parameters.len())?;
            // Initialize `parameters` as an empty collection.
            let mut parameters = Vec::new();
            // Reserve space for the next entries before extending the collection.
            grow(&mut parameters, template.parameters.len())?;
            // Visit each `p` from `&template.parameters` in its existing order.
            for p in &template.parameters {
                // Append the constructed entry to `parameters`.
                parameters.push((
                    name_span(source, p.name)?,
                    p.phase,
                    state.budget.copy_syntax_type(&p.ty)?,
                    freeze(&p.default, &mut state.budget)?,
                    p.location,
                ));
            }
            // Append the constructed entry to `templates`.
            templates.push(Template {
                root: state.budget.copy_root(&template.root)?,
                parameters,
                body: freeze(&template.body, &mut state.budget)?,
            });
        }
        // Initialize `matrices` as an empty collection.
        let mut matrices = Vec::new();
        // Visit each `matrix` from `state` in its existing order.
        for matrix in state
            .matrices
            .iter()
            .filter(|m| m.root.owner.module().module_name() == module)
        {
            state.budget.retain::<Matrix>(1)?;
            // Reserve space for the next entries before extending the collection.
            grow(&mut matrices, 1)?;
            state
                .budget
                .retain::<(ByteSpan, Tokens)>(matrix.axes.len())?;
            // Initialize `axes` as an empty collection.
            let mut axes = Vec::new();
            // Reserve space for the next entries before extending the collection.
            grow(&mut axes, matrix.axes.len())?;
            // Visit each `(name, tokens)` from `&matrix.axes` in its existing order.
            for (name, tokens) in &matrix.axes {
                // Append the constructed entry to `axes`.
                axes.push((name_span(source, name)?, freeze(tokens, &mut state.budget)?));
            }
            // Append the constructed entry to `matrices`.
            matrices.push(Matrix {
                root: state.budget.copy_root(&matrix.root)?,
                template: freeze(&matrix.template, &mut state.budget)?,
                arguments: freeze(&matrix.arguments, &mut state.budget)?,
                axes,
                filter: freeze(&matrix.filter, &mut state.budget)?,
                exclusions: freeze(&matrix.exclusions, &mut state.budget)?,
            });
        }
        state.budget.retain::<Self>(1)?;
        Ok(Self {
            profiles: state.captured.shared_profiles(),
            capture_limits: state.captured.limits(),
            composition_limits: state.captured.composition_limits(),
            expression_limits: state.captured.expression_limits(),
            expansion_limits: state.captured.expansion_limits(),
            roots,
            bindings,
            templates,
            matrices,
            parse_work: work,
            parse_bytes: bytes,
        })
    }

    /// Restores only syntax and reruns namespace/limit checks under current controls.
    #[allow(clippy::too_many_lines)]
    fn restore<'a>(
        &self,
        source: &'a CapturedProjectSource,
        state: &mut State<'a, '_>,
    ) -> Result<(), E> {
        // Debit traversal work and observe cancellation before continuing.
        state.budget.charge(self.parse_work)?;
        state.budget.storage(self.parse_bytes)?;
        // Derive `count` from `self.roots.len() + self.templates.len() + self.matrices.len()`.
        let count = self.roots.len() + self.templates.len() + self.matrices.len();
        state.budget.retain::<Declaration<'_>>(count)?;
        state
            .budget
            .charge((count as u64).saturating_mul(u64::from(count.bit_width()) + 1))?;
        // Initialize `declarations` as an empty collection.
        let mut declarations = Vec::new();
        // Reserve space for the next entries before extending the collection.
        grow(&mut declarations, count)?;
        // Append the selected entries to `declarations` in their existing order.
        declarations.extend(self.roots.iter().map(Declaration::Root));
        declarations.extend(self.templates.iter().map(Declaration::Template));
        declarations.extend(self.matrices.iter().map(Declaration::Matrix));
        // Order the collection by its canonical key before publication.
        declarations.sort_unstable_by_key(Declaration::start);
        // Visit each `declaration` from `declarations` in its existing order.
        for declaration in declarations {
            // Select the rule for the current form of `declaration`.
            match declaration {
                Declaration::Root(root) => {
                    // Copy the source declaration together with its original location and owned
                    // syntax.
                    let root = state.budget.copy_root(root)?;
                    // Register the declaration before later name and type lookups.
                    state.insert_root(root)?;
                }
                Declaration::Template(template) => Self::restore_template(template, source, state)?,
                Declaration::Matrix(matrix) => Self::restore_matrix(matrix, source, state)?,
            }
        }
        // Visit each `(owner, input, tokens)` from `&self.bindings` in its existing order.
        for (owner, input, tokens) in &self.bindings {
            state.budget.retain::<parser::BindingSyntax<'_>>(1)?;
            // Copy the stable module and declaration identity under the retention budget.
            let owner = state.budget.copy_symbol(owner)?;
            // Use the result of `thaw` for `tokens` and propagate any error.
            let tokens = thaw(source, tokens, &mut state.budget)?;
            alloc(state.bindings.insert(
                owner,
                parser::BindingSyntax {
                    tokens,
                    input: *input,
                    axes: Vec::new(),
                },
            ))?;
        }
        Ok(())
    }

    /// Rebinds one definition's source parameters without resolving or evaluating them.
    fn restore_template<'a>(
        template: &Template,
        source: &'a CapturedProjectSource,
        state: &mut State<'a, '_>,
    ) -> Result<(), E> {
        state.check_name(&template.root.owner)?;
        // Reject the input when `state.templates.len() as u64` is at least
        // `state.budget.expansion.definitions`.
        if state.templates.len() as u64 >= state.budget.expansion.definitions {
            // Return the corresponding diagnostic because a finite-expansion allowance has been
            // exhausted.
            return Err(error(ec::TPL_LIMIT, Some(template.root.location)));
        }
        state
            .budget
            .retain::<parser::ParameterSyntax<'_>>(template.parameters.len())?;
        // Initialize `parameters` as an empty collection.
        let mut parameters = Vec::new();
        // Reserve space for the next entries before extending the collection.
        grow(&mut parameters, template.parameters.len())?;
        // Visit each `(name, phase, ty, default, location)` from `&template.parameters` in its
        // existing order.
        for (name, phase, ty, default, location) in &template.parameters {
            // Append the constructed entry to `parameters`.
            parameters.push(parser::ParameterSyntax {
                name: spelling(source, *name)?,
                phase: *phase,
                ty: state.budget.copy_syntax_type(ty)?,
                default: thaw(source, default, &mut state.budget)?,
                location: *location,
            });
        }
        // Copy the source declaration together with its original location and owned syntax.
        let root = state.budget.copy_root(&template.root)?;
        // Use the result of `thaw` for `body` and propagate any error.
        let body = thaw(source, &template.body, &mut state.budget)?;
        // Copy the stable module and declaration identity under the retention budget.
        let owner = state.budget.copy_symbol(&root.owner)?;
        alloc(state.templates.insert(
            owner,
            TemplateSyntax {
                root,
                parameters,
                body,
            },
        ))?;
        Ok(())
    }

    /// Rebinds a matrix before its normal static-cardinality and filtering phase.
    fn restore_matrix<'a>(
        matrix: &Matrix,
        source: &'a CapturedProjectSource,
        state: &mut State<'a, '_>,
    ) -> Result<(), E> {
        state.check_name(&matrix.root.owner)?;
        state
            .budget
            .retain::<(&str, Vec<Lex<'_>>)>(matrix.axes.len())?;
        // Initialize `axes` as an empty collection.
        let mut axes = Vec::new();
        // Reserve space for the next entries before extending the collection.
        grow(&mut axes, matrix.axes.len())?;
        // Visit each `(name, tokens)` from `&matrix.axes` in its existing order.
        for (name, tokens) in &matrix.axes {
            // Append the constructed entry to `axes`.
            axes.push((
                spelling(source, *name)?,
                thaw(source, tokens, &mut state.budget)?,
            ));
        }
        state.budget.retain::<MatrixSyntax<'_>>(1)?;
        // Reserve space for the next entries before extending the collection.
        grow(&mut state.matrices, 1)?;
        // Append the constructed entry to `state.matrices`.
        state.matrices.push(MatrixSyntax {
            root: state.budget.copy_root(&matrix.root)?,
            template: thaw(source, &matrix.template, &mut state.budget)?,
            arguments: thaw(source, &matrix.arguments, &mut state.budget)?,
            axes,
            filter: thaw(source, &matrix.filter, &mut state.budget)?,
            exclusions: thaw(source, &matrix.exclusions, &mut state.budget)?,
        });
        Ok(())
    }
}

impl ExpressionCompilationCache {
    /// Reuses exact `/3` source syntax, rebuilding every semantic/evidence/identity phase.
    ///
    /// # Errors
    /// Any compilation, allocation or cancellation failure preserves the prior generation.
    /// Cache admission is optional when unit/byte capacity is exhausted; it does
    /// not relax compilation limits or evict the previous generation during a failed attempt.
    pub fn compile_expression(
        &mut self,
        captured: &CapturedExpressionProject,
        cancel: &CancellationToken,
    ) -> Result<
        (
            Shared<neutral_ir::expression::project::ExpressionProjectIr>,
            ProjectCacheStats,
        ),
        E,
    > {
        // Build the next syntax generation separately so failed requests preserve the previous
        // entries.
        let mut pending = OrderedMap::new();
        // Start a fresh count of parsed, reused and rejected source entries for this run.
        let mut stats = ProjectCacheStats::default();
        // Start a fresh count of the original bytes retained by the next cache generation.
        let mut bytes = 0_u64;
        // Run the same graph, typing and lowering stages for this source parser.
        let result = compile_with_parser(captured, cancel, &mut |source, state| {
            // Look up only an earlier syntax entry owned by this exact logical module.
            let previous = self.entries.get(source.module_id());
            // Admit a hit only when both the exact original bytes and the parser’s policy match.
            let reusable = previous
                .filter(|entry| {
                    // Exact equality defends stale entries and collisions; the hash is never sole authority.
                    entry.digest == source.digest()
                        && entry.bytes.as_ref() == source.bytes()
                        && entry.features.as_slice() == captured.required_features()
                })
                .map(|entry| &entry.syntax)
                .filter(|syntax| {
                    syntax.profiles.as_ref() == captured.semantic_profiles()
                        && syntax.capture_limits == captured.limits()
                        && syntax.composition_limits == captured.composition_limits()
                        && syntax.expression_limits == captured.expression_limits()
                        && syntax.expansion_limits == captured.expansion_limits()
                        && syntax
                            .roots
                            .iter()
                            .all(|r| r.owner.module().module_name() == source.module_id())
                });
            // Check both cache retention limits independently of compiler acceptance.
            let retain = (pending.len() as u64) < self.limits.source_units
                && bytes
                    .checked_add(source.bytes().len() as u64)
                    .is_some_and(|n| n <= self.limits.source_bytes);
            // Restore matching syntax when available and parse original bytes on a miss.
            let syntax = if let Some(syntax) = reusable {
                // Accumulate the current change in the reused units.
                stats.reused_units += 1;
                // Rebind cached spans to this capture and replay the recorded parse charges.
                syntax.restore(source, state)?;
                Some(syntax.clone())
            } else {
                // Accumulate the current change in the parsed units.
                stats.parsed_units += 1;
                // Accumulate the current change in the rejected entries.
                stats.rejected_entries += u64::from(previous.is_some());
                // Compute the before from `(state.budget.work, state.budget.bytes)`.
                let before = (state.budget.work, state.budget.bytes);
                // Run the ordinary parser for a miss under the same request controls.
                parser::parse_source(source, state)?;
                // Check `retain` before entering this path.
                if retain {
                    // Compute the accumulated or remaining work allowance from `state.budget.work -
                    // before.0`.
                    let work = state.budget.work - before.0;
                    // Record the storage debit so a later hit cannot evade the original parse
                    // budget.
                    let retained = state.budget.bytes - before.1;
                    Some(alloc(Shared::try_new(Syntax::retain(
                        source, state, work, retained,
                    )?))?)
                } else {
                    None
                }
            };
            // Check `retain` before entering this path.
            if retain {
                // Copy the text under the current request’s storage budget.
                let key = state.budget.copy_text(source.module_id())?;
                state.budget.retain::<Entry>(1)?;
                alloc(pending.insert(
                    key,
                    Entry {
                        features: captured.composition.shared_features(),
                        digest: source.digest(),
                        bytes: source.shared_bytes(),
                        syntax: syntax.ok_or_else(|| error(ec::EXP_LIMIT, None))?,
                    },
                ))?;
                // Accumulate the current change in the byte buffer for this step.
                bytes += source.bytes().len() as u64;
            }
            Ok(())
        })?;
        // Reject the input when `cancel` is cancelled.
        if cancel.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted the request.
            return Err(error(ec::EXP_CANCELLED, None));
        }
        // Publish the new generation after compilation succeeds and the final cancellation check
        // passes.
        self.entries = pending;
        // This is the sole generation swap; all fallible work and cancellation checks precede it.
        self.source_bytes = bytes;
        Ok((result, stats))
    }
}
