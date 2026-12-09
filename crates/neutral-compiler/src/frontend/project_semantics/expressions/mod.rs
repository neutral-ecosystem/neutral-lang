// SPDX-License-Identifier: Apache-2.0

//! Explicit successor source semantics, sharing resolved nominal contracts and pure evaluation.
//!
//! Parsing retains captured byte spans; resolution checks names and types in every
//! branch. Lowering folds only static paths through the shared pure evaluator and
//! preserves deferred trees rather than executing operations. Expansion shares the
//! same request budget, so nested templates cannot reset work or retention limits.
//! Successful raw assembly still requires independent reader validation; none of
//! these private phases activates a profile or acquires external inputs.
//!
//! # Phase order
//!
//! Parse all original units before resolving nominal signatures, defaults and the
//! shared contract scope. Type every template definition, expand finite matrices,
//! then resolve every ordinary/generated binding into a typed body. Prepare the
//! shared semantic model before normalization so skipped branches still undergo
//! name/type checks even though selected evaluation may avoid their arithmetic.
//! Reassemble normalized bodies, derive complete facts and compute the public
//! interface digest before publishing one shared producer root.
//!
//! # Request-local authority
//!
//! `State` owns namespace indexes, cycle stacks, pending static checks and evidence;
//! none survives failed compilation. Lexical frames distinguish true retained
//! binder slots from resolved substitutions, preventing caller names from being
//! captured by template definitions. Inputs/outputs remain typed data and cannot
//! supply bindings or trigger consumer operations through this pipeline.
//!
//! One `Budget` accumulates source, resolution, copy and nested expansion costs.
//! Nested kernels receive remaining allowances and return debited consumption,
//! rather than creating fresh full limits. Expansion also keeps independent work,
//! product, generation and retention counters. Mode flags affect which policy is
//! charged; restoring a flag never refunds work already consumed.

use super::nominal::{Resolver, Root, codes, graph};
use super::{TypeExpr, parse_complete_type_fallible};
use crate::CapturedExpressionProject;
use crate::frontend::expression_codes as ec;
use crate::frontend::{Token, TokenKind, lexer};
use neutral_core::allocation::{RetainCapacity, Shared as Arc, TryClone, boxed, copy_slice, text};
use neutral_core::ordered::{OrderedMap as BTreeMap, OrderedSet as BTreeSet};
use neutral_core::{
    ByteSpan, CancellationToken, SemanticDigest, SourceLocation, profile::V1_SOURCE_PROFILE,
};
use neutral_ir::expression::{
    BinaryOperator as Op, Expression, ExpressionBody, ExpressionNode as N, MatchArm,
    SelectorSegment, UnaryOperator,
    attribution::{ExpansionAttribution, ExpressionAttribution},
    profile::{self as expression_profile, ExpressionLimits},
    project::{ExpressionDeclaration, ExpressionProjectIr, ExpressionResourceFacts},
    templates::{ExpansionLimits, ParameterPhase, PublicTemplate, TemplateParameter},
};
use neutral_ir::{
    ExactNumber, LogicalModuleIdentity, ModuleSymbolIdentity,
    composition::{
        BindingValue as V, ClosedValue, CompositionBody as B, FieldPresence,
        project::{CompositionOrigin, CompositionResourceFacts, CompositionSignature as S},
    },
    language::{is_protected_name, is_snake_name, is_upper_name},
    project::{ProjectLimits, ProjectProvenance, ProjectResourceFacts, ProjectSourceMap},
    project_identity::IdentityLimits,
    project_interface::{ProjectPublicEdgeKind as Edge, ProjectPublicType as T},
};
use neutral_semantics::{
    NormalizedBinding, SemanticLimits, derive_expression_resources_with_budget,
    normalize_binding_with_budget, prepare_expression_model,
};
/// Same caller-owned cache generations, with successor-only retained syntax.
pub(super) mod cache;
/// Definition-scoped templates and finite matrices.
mod expansion;
mod formatter;
/// Complete producer assembly and shared static evaluation.
mod lowering;
/// Contextual successor lexical/source syntax.
mod parser;
/// Lexical boundaries shared by expression parsing and formatting.
mod quoted;
/// Exact all-branch expression typing and stable names.
mod resolution;
/// Shared preflight/debit for typed subtree copies and stable keys.
mod retention;
/// Bounded original immutable-copy evidence after static normalization.
mod source_reuse;
use parser::{BindingSyntax, Lex, MatrixSyntax, TemplateSyntax};

pub use formatter::format_expression_source;

/// Safe atomic successor compilation failure with checked original-byte occurrence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpressionCompileFailure {
    /// Frozen safe source-phase classification.
    pub code: &'static str,
    /// Original captured byte occurrence when known.
    pub location: Option<SourceLocation>,
}
impl ExpressionCompileFailure {
    /// Distinguishes cooperative cancellation without duplicating diagnostic spellings in hosts.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.code == ec::EXP_CANCELLED
    }
    /// Returns the explicitly selected successor whole-request schema.
    #[must_use]
    pub const fn schema(&self) -> &'static str {
        expression_profile::PROJECT_RESULT_SCHEMA
    }
}
/// Request-local safe error shorthand.
type E = ExpressionCompileFailure;
/// Constructs an atomic error without retaining raw supplied text.
fn error(code: &'static str, location: Option<SourceLocation>) -> E {
    E { code, location }
}
/// Compiler folding reports source failures; explicit consumer evaluation keeps its own registry.
fn evaluation_error(
    failure: neutral_semantics::EvaluationError,
    location: Option<SourceLocation>,
) -> E {
    use neutral_semantics::EvaluationError;
    error(
        match failure {
            EvaluationError::Limit => ec::EXP_LIMIT,
            EvaluationError::Cancelled => ec::EXP_CANCELLED,
            EvaluationError::Restriction => ec::EXP_RESTRICTION,
            other => other.code(),
        },
        location,
    )
}
/// Preserves graph/nominal boundary failure classes under the successor source registry.
fn composition_error(e: super::nominal::SemanticFailure) -> E {
    error(
        match e.code {
            codes::CANCELLED => ec::EXP_CANCELLED,
            codes::LIMIT => ec::EXP_LIMIT,
            codes::PRIVATE_EXPOSURE => ec::EXP_NAME,
            _ => ec::EXP_SYNTAX,
        },
        e.location,
    )
}
/// Maps every fallible allocation checkpoint to safe request failure.
fn alloc<T>(value: Result<T, neutral_core::allocation::AllocationError>) -> Result<T, E> {
    value.map_err(|_| error(ec::EXP_LIMIT, None))
}
/// Reserves vector storage before insertion.
fn grow<T>(values: &mut Vec<T>, count: usize) -> Result<(), E> {
    alloc(values.try_retain(count))
}
/// Builds a stable owner from already checked logical names.
fn symbol(module: &str, name: &str) -> Result<ModuleSymbolIdentity, E> {
    Ok(ModuleSymbolIdentity::new(
        LogicalModuleIdentity::new(alloc(text(V1_SOURCE_PROFILE))?, alloc(text(module))?),
        alloc(text(name))?,
    ))
}

/// One request shares every aggregate counter; nested applications cannot reset controls.
struct Budget<'a> {
    /// Effective independent expression ceilings.
    expression: ExpressionLimits,
    /// Effective independent expansion ceilings.
    expansion: ExpansionLimits,
    /// Cooperative request signal, never global state.
    cancel: &'a CancellationToken,
    /// Aggregate charged source/resolution/copy work.
    work: u64,
    /// Aggregate retained private syntax/tree storage.
    bytes: u64,
    /// Complete visited source expression occurrences.
    nodes: u64,
    /// Applications including nested definition typing.
    applications: u64,
    /// Full unfiltered Cartesian tuple sum.
    tuples: u64,
    /// Retained generated bindings.
    expanded: u64,
    /// Aggregate generated expression occurrences.
    expanded_nodes: u64,
    /// Expansion-only work, including filtered tuples.
    expansion_work: u64,
    /// Expansion-only model retention.
    expansion_bytes: u64,
    /// Expansion-only cumulative scratch/model retention, independent of generated output.
    expansion_retained: u64,
    /// Nested template/matrix operations debit expression and expansion controls together.
    expanding: bool,
}
impl Budget<'_> {
    /// Nested work must fit the unspent request budget, not a fresh full policy.
    /// Non-work/storage dimensions retain their independent ceilings. Exhausted
    /// allowance remains zero so nested validation rejects rather than defaults it.
    fn remaining(&self) -> ExpressionLimits {
        ExpressionLimits {
            work: self
                .expression
                .work
                .saturating_sub(self.work)
                .min(if self.expanding {
                    self.expansion.work.saturating_sub(self.expansion_work)
                } else {
                    u64::MAX
                }),
            retained_bytes: self
                .expression
                .retained_bytes
                .saturating_sub(self.bytes)
                .min(if self.expanding {
                    self.expansion
                        .retained_bytes
                        .saturating_sub(self.expansion_retained)
                } else {
                    u64::MAX
                }),
            ..self.expression
        }
    }
    /// Successful nested kernels report actual checked work and cumulative storage.
    fn debit(&mut self, before: ExpressionLimits, after: ExpressionLimits) -> Result<(), E> {
        // Nested kernels only consume allowances; charge their consumption back to this request once.
        self.charge(before.work - after.work)?;
        self.storage(before.retained_bytes - after.retained_bytes)
    }
    /// Charges before traversal and checks cancellation.
    fn charge(&mut self, count: u64) -> Result<(), E> {
        if self.cancel.is_cancelled() {
            return Err(error(ec::EXP_CANCELLED, None));
        }
        let Some(work) = self.work.checked_add(count) else {
            return Err(error(ec::EXP_LIMIT, None));
        };
        self.work = work;
        if self.work > self.expression.work {
            return Err(error(ec::EXP_LIMIT, None));
        }
        if self.expanding {
            self.expansion_work = self
                .expansion_work
                .checked_add(count)
                .filter(|n| *n <= self.expansion.work)
                .ok_or_else(|| error(ec::TPL_LIMIT, None))?;
        }
        Ok(())
    }
    /// Charges retained storage independently from decoded result output bytes.
    fn bytes(&mut self, count: u64) -> Result<(), E> {
        let Some(work) = count.checked_add(1) else {
            return Err(error(ec::EXP_LIMIT, None));
        };
        self.charge(work)?;
        self.storage(count)
    }
    /// Storage ceilings count bytes; fixed-size node construction counts visits, not Rust layout.
    fn storage(&mut self, count: u64) -> Result<(), E> {
        let Some(bytes) = self.bytes.checked_add(count) else {
            return Err(error(ec::EXP_LIMIT, None));
        };
        self.bytes = bytes;
        if self.bytes > self.expression.retained_bytes {
            return Err(error(ec::EXP_LIMIT, None));
        }
        if self.expanding {
            // Expansion scratch/copy retention accumulates even when it produces no final binding.
            self.expansion_retained = self
                .expansion_retained
                .checked_add(count)
                .filter(|n| *n <= self.expansion.retained_bytes)
                .ok_or_else(|| error(ec::TPL_LIMIT, None))?;
        }
        Ok(())
    }
    /// Checks model byte multiplication before reserving typed storage.
    fn retain<T>(&mut self, count: usize) -> Result<(), E> {
        let Some(bytes) = (std::mem::size_of::<T>() as u64).checked_mul(count as u64) else {
            return Err(error(ec::EXP_LIMIT, None));
        };
        self.charge(
            (count as u64)
                .checked_add(1)
                .ok_or_else(|| error(ec::EXP_LIMIT, None))?,
        )?;
        self.storage(bytes)
    }
    /// Checks complete source tree occurrences before recursive descent.
    fn node(&mut self, depth: u64) -> Result<(), E> {
        self.charge(1)?;
        let Some(nodes) = self.nodes.checked_add(1) else {
            return Err(error(ec::EXP_LIMIT, None));
        };
        self.nodes = nodes;
        if self.nodes > self.expression.nodes || depth > self.expression.syntax_depth {
            return Err(error(ec::EXP_LIMIT, None));
        }
        self.retain::<Expression>(1)
    }
    /// Charges finite expansion work and retention without borrowing expression counters.
    fn expansion(&mut self, work: u64, bytes: u64) -> Result<(), E> {
        self.charge(work)?;
        if !self.expanding {
            self.expansion_work = self
                .expansion_work
                .checked_add(work)
                .ok_or_else(|| error(ec::TPL_LIMIT, None))?;
        }
        let Some(expansion_bytes) = self.expansion_bytes.checked_add(bytes) else {
            return Err(error(ec::TPL_LIMIT, None));
        };
        self.expansion_bytes = expansion_bytes;
        if self.expansion_work > self.expansion.work
            || self.expansion_bytes > self.expansion.retained_bytes
            || self.expansion_bytes > self.expansion.output_bytes
        {
            return Err(error(ec::TPL_LIMIT, None));
        }
        Ok(())
    }
}
/// Lexical frames preserve binder identity; values carry already resolved caller identities.
enum Local<'a> {
    /// A real retained template/match lexical frame slot.
    Bound(&'a str, T, ParameterPhase),
    /// Already resolved substitution without a new retained lexical frame.
    Value(&'a str, Expression),
}
/// Ordered lexical frame; parameter slots retain declared order.
type Frame<'a> = Vec<Local<'a>>;
/// Complete request-local compilation state; none of it survives failed publication.
struct State<'a, 'c> {
    /// Exact captured closure and independent policy.
    captured: &'a CapturedExpressionProject,
    /// Existing graph/name/type/default resolver.
    resolver: Resolver<'a>,
    /// Ordinary input/initializer source syntax.
    bindings: BTreeMap<ModuleSymbolIdentity, BindingSyntax<'a>>,
    /// Definition-scoped original template syntax.
    templates: BTreeMap<ModuleSymbolIdentity, TemplateSyntax<'a>>,
    /// Complete typed non-callable template contracts.
    typed_templates: BTreeMap<ModuleSymbolIdentity, PublicTemplate>,
    /// Pending source matrices before static shape evaluation.
    matrices: Vec<MatrixSyntax<'a>>,
    /// Request-only complete raw binding bodies.
    bodies: BTreeMap<ModuleSymbolIdentity, ExpressionBody>,
    /// Ordinary reuse cycle detection stack.
    active: BTreeSet<ModuleSymbolIdentity>,
    /// All-branch template application cycle detection stack.
    active_templates: BTreeSet<ModuleSymbolIdentity>,
    /// Checked real application/definition/argument/axis lineage.
    expansions: Vec<ExpansionAttribution>,
    /// Static arguments checked after complete all-branch typing, including unused ones.
    pending_static: Vec<(Root, Expression)>,
    /// Outermost real binding owner for nested application lineage.
    application_root: Option<Root>,
    /// Shared aggregate independent work/storage controls.
    budget: Budget<'c>,
    /// Definition typing does not execute arithmetic in unused definitions.
    typing_template: bool,
}

/// Compiles exactly captured /3 bytes into complete raw producer data without acquiring inputs.
///
/// # Errors
/// Rejects graph, complete all-branch typing, cycles, expansion/shape, selected arithmetic,
/// independent bounds, allocation and cancellation without publishing a partial project.
#[allow(clippy::too_many_lines)] // Atomic phase orchestration keeps one request budget through publication.
pub fn compile_expression_project(
    captured: &CapturedExpressionProject,
    cancel: &CancellationToken,
) -> Result<Arc<ExpressionProjectIr>, E> {
    // Clean and cached entry points share orchestration; only original syntax extraction may differ.
    compile_with_parser(captured, cancel, &mut parser::parse_source)
}

/// Cache hits replace syntax extraction only; every semantic/publication phase still runs.
#[allow(clippy::too_many_lines)]
fn compile_with_parser<'a>(
    captured: &'a CapturedExpressionProject,
    cancel: &'a CancellationToken,
    parse: &mut impl FnMut(&'a crate::CapturedProjectSource, &mut State<'a, 'a>) -> Result<(), E>,
) -> Result<Arc<ExpressionProjectIr>, E> {
    let mut state = initial_state(captured, cancel)?;
    for source in captured.sources() {
        parse(source, &mut state)?;
    }
    // Establish the complete nominal namespace before any default or initializer needs it.
    state.budget.retain::<Root>(state.resolver.roots.len())?;
    let mut roots = Vec::new();
    grow(&mut roots, state.resolver.roots.len())?;
    for root in state.resolver.roots.values() {
        roots.push(state.budget.copy_root(root)?);
    }
    state
        .resolver
        .signatures(&roots)
        .map_err(composition_error)?;
    state.source_scope()?;
    state
        .resolver
        .source_defaults(&roots)
        .map_err(composition_error)?;
    let scope = state.source_scope()?;
    state.resolver.definitions = scope.into_sources();
    state
        .budget
        .retain::<ModuleSymbolIdentity>(state.templates.len())?;
    let mut owners = Vec::new();
    grow(&mut owners, state.templates.len())?;
    for owner in state.templates.keys() {
        owners.push(state.budget.copy_symbol(owner)?);
    }
    for owner in owners {
        state.template(&owner)?;
    }
    state.expand_matrices()?;
    state
        .budget
        .retain::<ModuleSymbolIdentity>(state.bindings.len())?;
    let mut owners = Vec::new();
    grow(&mut owners, state.bindings.len())?;
    for owner in state.bindings.keys() {
        owners.push(state.budget.copy_symbol(owner)?);
    }
    for owner in &owners {
        state.ensure_binding(owner)?;
    }
    let ir = state.assemble(false, None)?;
    // Shared all-branch validation precedes selected static normalization, including unused arguments.
    let model = state.prepare_model(ir)?;
    for (root, argument) in std::mem::take(&mut state.pending_static) {
        if state
            .in_expansion(|state| state.static_value(&root, &argument))?
            .is_none()
        {
            return Err(error(ec::TPL_TYPE, Some(root.location)));
        }
    }
    let mut normalized = BTreeMap::new();
    for owner in owners {
        state.budget.charge(1)?;
        let location = state.resolver.roots.get(&owner).map(|r| r.location);
        let body = match state.normalize(&model, &owner, location)? {
            NormalizedBinding::Value(v) => ExpressionBody::Value(v),
            NormalizedBinding::Residual(body) => body,
        };
        alloc(normalized.insert(owner, body))?;
    }
    state.bodies = normalized;
    let mut ir = state.assemble(false, None)?;
    let mut remaining = state.budget.remaining();
    let before = remaining;
    ir.expression_resources = derive_expression_resources_with_budget(
        &ir,
        state.semantic_limits(),
        &mut remaining,
        cancel,
    )
    .map_err(|e| error(e.code(), None))?;
    state.budget.debit(before, remaining)?;
    ir.interface_digest = SemanticDigest::from_raw_bytes(
        neutral_ir::project_identity::expression_interface(
            &ir,
            IdentityLimits {
                bytes: neutral_ir::project_identity::MAX_TRANSCRIPT_BYTES,
                nodes: state.budget.expression.work,
            },
            cancel,
        )
        .map_err(|_| {
            error(
                if cancel.is_cancelled() {
                    ec::EXP_CANCELLED
                } else {
                    ec::EXP_LIMIT
                },
                None,
            )
        })?
        .identity()
        .as_bytes(),
    );
    state.budget.retain::<ExpressionProjectIr>(1)?;
    let authority = alloc(Arc::try_new(ir))?;
    // Shared allocation can inject cancellation too; charge/poll before making the completed root observable.
    state.budget.charge(1)?;
    Ok(authority)
}

/// Creates isolated compilation state after checking the explicit retained module graph.
fn initial_state<'a>(
    captured: &'a CapturedExpressionProject,
    cancel: &'a CancellationToken,
) -> Result<State<'a, 'a>, E> {
    let graph =
        graph::build_expression(&captured.composition, cancel).map_err(composition_error)?;
    Ok(State {
        captured,
        resolver: Resolver {
            captured: &captured.composition,
            graph,
            roots: BTreeMap::new(),
            types: BTreeMap::new(),
            definitions: Vec::new(),
            work: 0,
            cancel,
        },
        bindings: BTreeMap::new(),
        templates: BTreeMap::new(),
        typed_templates: BTreeMap::new(),
        matrices: Vec::new(),
        bodies: BTreeMap::new(),
        active: BTreeSet::new(),
        active_templates: BTreeSet::new(),
        expansions: Vec::new(),
        pending_static: Vec::new(),
        application_root: None,
        budget: Budget {
            expression: captured
                .expression_limits()
                .intersect(ExpressionLimits::hard()),
            expansion: captured
                .expansion_limits()
                .intersect(ExpansionLimits::hard()),
            cancel,
            work: 0,
            bytes: 0,
            nodes: 0,
            applications: 0,
            tuples: 0,
            expanded: 0,
            expanded_nodes: 0,
            expansion_work: 0,
            expansion_bytes: 0,
            expansion_retained: 0,
            expanding: false,
        },
        typing_template: false,
    })
}

impl State<'_, '_> {
    /// Nested calls cannot reset independent expansion work or retention.
    fn in_expansion<R>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E> {
        let previous = self.budget.expanding;
        self.budget.expanding = true;
        let result = operation(self);
        // Restore nesting mode on returned errors too; accumulated charges remain consumed.
        self.budget.expanding = previous;
        result
    }
    /// Checks all source/generated declarations share one collision namespace.
    fn check_name(&mut self, owner: &ModuleSymbolIdentity) -> Result<(), E> {
        self.budget
            .charge((self.resolver.roots.len() + self.templates.len()) as u64 + 1)?;
        if self.resolver.roots.contains_key(owner)
            || self.templates.contains_key(owner)
            || self.matrices.iter().any(|m| m.root.owner == *owner)
        {
            return Err(error(ec::TPL_COLLISION, None));
        }
        Ok(())
    }
    /// Retains one checked source root under complete declaration controls.
    fn insert_root(&mut self, root: Root) -> Result<(), E> {
        self.check_name(&root.owner)?;
        if self.resolver.roots.len() as u64
            >= self
                .captured
                .limits()
                .values()
                .declarations
                .min(self.budget.expression.bindings)
        {
            return Err(error(ec::EXP_LIMIT, Some(root.location)));
        }
        alloc(
            self.resolver
                .roots
                .insert(alloc(root.owner.try_clone())?, root),
        )?;
        Ok(())
    }
    /// Projects independent source/nominal/expression/expansion ceilings for shared validation.
    fn semantic_limits(&self) -> SemanticLimits {
        let cap = self.captured.limits().values();
        SemanticLimits {
            project: ProjectLimits {
                modules: cap.source_units,
                declarations: cap.declarations,
                import_edges: cap.import_edges,
                nodes: self.captured.composition_limits().value_nodes,
                text_bytes: cap
                    .total_source_bytes
                    .saturating_add(cap.total_vocabulary_bytes),
                artifact_bytes: cap.output_bytes,
            },
            composition: self.captured.composition_limits(),
            expression: self.budget.expression,
            expansion: self.budget.expansion,
        }
    }
    /// Preflights and charges every retained subtree copy.
    fn clone_expression(&mut self, e: &Expression) -> Result<Expression, E> {
        self.budget.copy_expression(e)
    }
}

#[cfg(test)]
#[path = "../../../../tests/expression_source/mod.rs"]
/// Literal source and finite expansion regressions.
mod tests;
