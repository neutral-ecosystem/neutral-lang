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

// Bring the `super::nominal` definitions into this module’s scope.
use super::nominal::{Resolver, Root, codes, graph};
use super::{TypeExpr, parse_complete_type_fallible};
// Bring the `crate::CapturedExpressionProject` definitions into this module’s scope.
use crate::CapturedExpressionProject;
// Bring the `crate::frontend::expression_codes as ec` definitions into this module’s scope.
use crate::frontend::expression_codes as ec;
// Bring the `crate::frontend` definitions into this module’s scope.
use crate::frontend::{Token, TokenKind, lexer};
// Bring the `neutral_core::allocation` definitions into this module’s scope.
use neutral_core::allocation::{RetainCapacity, Shared as Arc, TryClone, boxed, copy_slice, text};
// Bring the `neutral_core::ordered` definitions into this module’s scope.
use neutral_core::ordered::{OrderedMap as BTreeMap, OrderedSet as BTreeSet};
// Bring the `neutral_core` definitions into this module’s scope.
use neutral_core::{
    ByteSpan, CancellationToken, SemanticDigest, SourceLocation, profile::V1_SOURCE_PROFILE,
};
// Bring the `neutral_ir::expression` definitions into this module’s scope.
use neutral_ir::expression::{
    BinaryOperator as Op, Expression, ExpressionBody, ExpressionNode as N, MatchArm,
    SelectorSegment, UnaryOperator,
    attribution::{ExpansionAttribution, ExpressionAttribution},
    profile::{self as expression_profile, ExpressionLimits},
    project::{ExpressionDeclaration, ExpressionProjectIr, ExpressionResourceFacts},
    templates::{ExpansionLimits, ParameterPhase, PublicTemplate, TemplateParameter},
};
// Bring the `neutral_ir` definitions into this module’s scope.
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
// Bring the `neutral_semantics` definitions into this module’s scope.
use neutral_semantics::{
    NormalizedBinding, SemanticLimits, derive_expression_resources_with_budget,
    normalize_binding_with_budget, prepare_expression_model,
};
/// Bounded source-backed discovery and editing of current captured projects.
pub mod authoring;
/// Same caller-owned cache generations, with successor-only retained syntax.
pub(super) mod cache;
/// Compiler-only constructor default markers.
mod defaults;
/// Definition-scoped templates and finite matrices.
mod expansion;
// Connect the formatter module to this compiler stage.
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
// Bring the `parser` definitions into this module’s scope.
use parser::{BindingSyntax, Lex, MatrixSyntax, TemplateSyntax};

// Re-export the `formatter::format_expression_source` entry points through this module.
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
        // Set `self.code` from `= ec::EXP_CANCELLED`.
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
    // Bring the `neutral_semantics::EvaluationError` definitions into this module’s scope.
    use neutral_semantics::EvaluationError;
    error(
        // Select the rule for the current form of `failure`.
        match failure {
            // Report that an expression resource allowance has been exhausted for the
            // `EvaluationError::Limit` case.
            EvaluationError::Limit => ec::EXP_LIMIT,
            // Report that cancellation interrupted the request for the `EvaluationError::Cancelled`
            // case.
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
        // Select the rule for the current form of `e.code`.
        match e.code {
            // Report that cancellation interrupted the request for the `codes::CANCELLED` case.
            codes::CANCELLED => ec::EXP_CANCELLED,
            // Report that an expression resource allowance has been exhausted for the
            // `codes::LIMIT` case.
            codes::LIMIT => ec::EXP_LIMIT,
            // Report that the requested name cannot be resolved in the current scope for the
            // `codes::PRIVATE_EXPOSURE` case.
            codes::PRIVATE_EXPOSURE => ec::EXP_NAME,
            // Report that the source does not match the expression grammar for the `_` case.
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
    // Reserve the required storage fallibly before writing into the collection.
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
                    // Keep the remaining allowance at zero once its limit has been reached.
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
        // Reject the input when `self.cancel` is cancelled.
        if self.cancel.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted the request.
            return Err(error(ec::EXP_CANCELLED, None));
        }
        // Unpack the input into `Some(work)` before processing its components.
        let Some(work) = self.work.checked_add(count) else {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        };
        // Set `self.work` from `work`.
        self.work = work;
        // Reject the input when `self.work` exceeds `self.expression.work`.
        if self.work > self.expression.work {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        }
        // Check `self.expanding` before entering this path.
        if self.expanding {
            // Set `self.expansion_work` from `self`.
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
        // Unpack the input into `Some(work)` before processing its components.
        let Some(work) = count.checked_add(1) else {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        };
        // Debit traversal work and observe cancellation before continuing.
        self.charge(work)?;
        self.storage(count)
    }
    /// Storage ceilings count bytes; fixed-size node construction counts visits, not Rust layout.
    fn storage(&mut self, count: u64) -> Result<(), E> {
        // Unpack the input into `Some(bytes)` before processing its components.
        let Some(bytes) = self.bytes.checked_add(count) else {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        };
        // Set `self.bytes` from `bytes`.
        self.bytes = bytes;
        // Reject the input when `self.bytes` exceeds `self.expression.retained_bytes`.
        if self.bytes > self.expression.retained_bytes {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        }
        // Check `self.expanding` before entering this path.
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
        // Unpack the input into `Some(bytes)` before processing its components.
        let Some(bytes) = (std::mem::size_of::<T>() as u64).checked_mul(count as u64) else {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        };
        // Debit traversal work and observe cancellation before continuing.
        self.charge(
            (count as u64)
                .checked_add(1)
                .ok_or_else(|| error(ec::EXP_LIMIT, None))?,
        )?;
        self.storage(bytes)
    }
    /// Checks complete source tree occurrences before recursive descent.
    fn node(&mut self, depth: u64) -> Result<(), E> {
        // Debit traversal work and observe cancellation before continuing.
        self.charge(1)?;
        // Unpack the input into `Some(nodes)` before processing its components.
        let Some(nodes) = self.nodes.checked_add(1) else {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        };
        // Set `self.nodes` from `nodes`.
        self.nodes = nodes;
        // Reject this case because an expression resource allowance has been exhausted.
        if self.nodes > self.expression.nodes || depth > self.expression.syntax_depth {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        }
        self.retain::<Expression>(1)
    }
    /// Charges finite expansion work and retention without borrowing expression counters.
    fn expansion(&mut self, work: u64, bytes: u64) -> Result<(), E> {
        // Debit traversal work and observe cancellation before continuing.
        self.charge(work)?;
        // Check `!self.expanding` before entering this path.
        if !self.expanding {
            // Set `self.expansion_work` from `self`.
            self.expansion_work = self
                .expansion_work
                .checked_add(work)
                .ok_or_else(|| error(ec::TPL_LIMIT, None))?;
        }
        // Unpack the input into `Some(expansion_bytes)` before processing its components.
        let Some(expansion_bytes) = self.expansion_bytes.checked_add(bytes) else {
            // Return the corresponding diagnostic because a finite-expansion allowance has been
            // exhausted.
            return Err(error(ec::TPL_LIMIT, None));
        };
        // Set `self.expansion_bytes` from `expansion_bytes`.
        self.expansion_bytes = expansion_bytes;
        // Check `self.expansion_work > self.expansion.work || self.expansion_bytes >
        // self.expansion.retained_bytes` before entering this path.
        if self.expansion_work > self.expansion.work
            || self.expansion_bytes > self.expansion.retained_bytes
            || self.expansion_bytes > self.expansion.output_bytes
        {
            // Return the corresponding diagnostic because a finite-expansion allowance has been
            // exhausted.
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
    /// Audited default introductions in each normalized result.
    default_paths: BTreeMap<ModuleSymbolIdentity, neutral_semantics::DefaultPaths>,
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
    // Create one request-local budget and validated graph for the complete compilation.
    let mut state = initial_state(captured, cancel)?;
    // Collect every module’s syntax before resolving declarations that can reference one another.
    for source in captured.sources() {
        // Use the injected parser to restore cached syntax or parse the original bytes.
        parse(source, &mut state)?;
    }
    // Establish the complete nominal namespace before any default or initializer needs it.
    state.budget.retain::<Root>(state.resolver.roots.len())?;
    // Initialize `roots` as an empty collection.
    let mut roots = Vec::new();
    // Reserve space for the next entries before extending the collection.
    grow(&mut roots, state.resolver.roots.len())?;
    // Visit each `root` from `state.resolver.roots.values()` in its existing order.
    for root in state.resolver.roots.values() {
        // Copy the source declaration together with its original location and owned syntax.
        roots.push(state.budget.copy_root(root)?);
    }
    // Resolve source signatures after the complete declaration namespace is available.
    state
        .resolver
        .signatures(&roots)
        .map_err(composition_error)?;
    // Check nominal scope before evaluating any closed record defaults.
    state.source_scope()?;
    // Resolve defaults against complete signatures before mutating their contract bodies.
    state
        .resolver
        .source_defaults(&roots)
        .map_err(composition_error)?;
    // Revalidate nominal contracts after defaults are attached.
    let scope = state.source_scope()?;
    // Use the validated canonical definitions for every later nominal lookup.
    state.resolver.definitions = scope.into_sources();
    state
        .budget
        .retain::<ModuleSymbolIdentity>(state.templates.len())?;
    // Initialize `owners` as an empty collection.
    let mut owners = Vec::new();
    // Reserve space for the next entries before extending the collection.
    grow(&mut owners, state.templates.len())?;
    // Visit each `owner` from `state.templates.keys()` in its existing order.
    for owner in state.templates.keys() {
        // Copy the stable module and declaration identity under the retention budget.
        owners.push(state.budget.copy_symbol(owner)?);
    }
    // Visit each `owner` from `owners` in its existing order.
    for owner in owners {
        // Type each template in its definition scope, including unused private templates.
        state.template(&owner)?;
    }
    // Materialize finite matrix bindings before resolving the complete binding set.
    state.expand_matrices()?;
    state
        .budget
        .retain::<ModuleSymbolIdentity>(state.bindings.len())?;
    // Initialize `owners` as an empty collection.
    let mut owners = Vec::new();
    // Reserve space for the next entries before extending the collection.
    grow(&mut owners, state.bindings.len())?;
    // Visit each `owner` from `state.bindings.keys()` in its existing order.
    for owner in state.bindings.keys() {
        // Copy the stable module and declaration identity under the retention budget.
        owners.push(state.budget.copy_symbol(owner)?);
    }
    // Visit each `owner` from `&owners` in its existing order.
    for owner in &owners {
        // Resolve the target binding before any caller consumes its body.
        state.ensure_binding(owner)?;
    }
    // Assemble full producer sections for independent shared semantic preparation.
    let mut ir = state.assemble(false, None)?;
    let default_nodes = defaults::strip(&mut ir, &mut state.budget)?;
    // Shared all-branch validation precedes selected static normalization, including unused arguments.
    let model = state.prepare_model(ir)?;
    // Validate deferred static arguments after all their referenced bindings have been typed.
    for (root, argument) in std::mem::take(&mut state.pending_static) {
        // Check `state .in_expansion(|state| state.static_value(&root, &argument))? .is_none()`
        // before entering this path.
        if state
            .in_expansion(|state| state.static_value(&root, &argument))?
            .is_none()
        {
            // Return the corresponding diagnostic because the template argument violates its type
            // or phase contract.
            return Err(error(ec::TPL_TYPE, Some(root.location)));
        }
    }
    // Stage normalized bodies so every evaluation sees the same complete typed model.
    let mut normalized = BTreeMap::new();
    // Visit each `owner` from `owners` in its existing order.
    for owner in owners {
        // Debit traversal work and observe cancellation before continuing.
        state.budget.charge(1)?;
        // Compute the original source identity and byte span from
        // `state.resolver.roots.get(&owner).map(|r| r.location)`.
        let location = state.resolver.roots.get(&owner).map(|r| r.location);
        // Derive `body` based on the variant of `state.normalize(&model, &owner, location)?`.
        let (result, mut paths) = state.normalize(&model, &owner, location, &default_nodes)?;
        if !paths.is_empty() {
            paths.retain(|path| !path.is_empty());
            alloc(
                state
                    .default_paths
                    .insert(state.budget.copy_symbol(&owner)?, paths),
            )?;
        }
        let body = match result {
            // Retain a closed value when evaluation can complete at compile time.
            NormalizedBinding::Value(v) => ExpressionBody::Value(v),
            // Keep the typed deferred body when runtime inputs or outputs are still required.
            NormalizedBinding::Residual(body) => body,
        };
        alloc(normalized.insert(owner, body))?;
    }
    // Replace all typed bodies together after ready and deferred results have been classified.
    state.bodies = normalized;
    // Reassemble from normalized bodies before deriving authoritative producer facts and
    // identities.
    let mut ir = state.assemble(false, None)?;
    defaults::strip(&mut ir, &mut state.budget)?;
    // Snapshot the work and storage allowances still available to the next operation.
    let mut remaining = state.budget.remaining();
    // Keep the starting allowance so this operation can debit the amount it consumes.
    let before = remaining;
    // Derive expression counts and depths from the actual final retained sections.
    ir.expression_resources = derive_expression_resources_with_budget(
        &ir,
        state.semantic_limits(),
        &mut remaining,
        cancel,
    )
    .map_err(|e| error(e.code(), None))?;
    // Charge the parent request for the allowance consumed by the nested operation.
    state.budget.debit(before, remaining)?;
    // Hash the canonical public interface using the frozen identity profile.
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
                // Handle the case where `cancel` is cancelled.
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
    // Use the result of `alloc` for `authority` and propagate any error.
    let authority = alloc(Arc::try_new(ir))?;
    // Shared allocation can inject cancellation too; charge/poll before making the completed root observable.
    state.budget.charge(1)?;
    // Return the completed `authority` to the caller.
    Ok(authority)
}

/// Creates isolated compilation state after checking the explicit retained module graph.
fn initial_state<'a>(
    captured: &'a CapturedExpressionProject,
    cancel: &'a CancellationToken,
) -> Result<State<'a, 'a>, E> {
    // Unpack the input into `graph` before processing its components.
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
        default_paths: BTreeMap::new(),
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
        // Use `self.budget.expanding` as the previous.
        let previous = self.budget.expanding;
        // Set `self.budget.expanding` from `true`.
        self.budget.expanding = true;
        // Compute the output of this step from `operation(self)`.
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
        // Check `self.resolver.roots.len() as u64` before entering this path.
        if self.resolver.roots.len() as u64
            >= self
                .captured
                .limits()
                .values()
                .declarations
                .min(self.budget.expression.bindings)
        {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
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
        // Derive `cap` from `self.captured.limits().values()`.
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
        // Copy the typed expression and charge for every retained subtree.
        self.budget.copy_expression(e)
    }
}

#[cfg(test)]
#[path = "../../../../tests/expression_source/mod.rs"]
/// Literal source and finite expansion regressions.
mod tests;
