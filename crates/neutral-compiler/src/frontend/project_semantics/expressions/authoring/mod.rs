// SPDX-License-Identifier: Apache-2.0

//! Source-backed discovery and editing over complete captures on the /3 pipeline.
//!
//! The editable model preserves original declarations and expression forms before
//! normalization and expansion. The regular compiler validates all projected units together.

mod comments;
mod discovery;
mod ports;
mod presentation;
mod read;
mod write;

use super::{compile_expression_project, compile_with_parser, initial_state, parser};
use crate::{CapturedExpressionProject, ExpressionCaptureFailure, capture_expression_project};
pub use discovery::{
    Availability, Catalogue, Descriptor, ImportAlias, Overlay, Profiles, VocabularyAlias,
    VocabularyDescriptor, discover, inspect,
};
use neutral_core::{ByteSpan, CancellationToken, SemanticDigest, allocation::Shared};
use neutral_ir::{
    expression::{
        BinaryOperator, SelectorSegment, UnaryOperator, project::ExpressionProjectIr,
        templates::ParameterPhase,
    },
    project_identity::{
        ExpressionCapturedClosureIdentity, ExpressionLogicalIdentity, IdentityError,
        IdentityLimits, expression::canonical_expression_project,
    },
};
pub use ports::{EditAction, Port, PortKind, PortType, Ports};
pub use presentation::{DescriptorId, PresentationHint, PresentationLimits};

/// Current profile for the source-backed model.
pub const PROFILE: &str = "neutral.authoring/2";

/// Model-local identifier. IDs are independent of project meaning and source positions.
pub type NodeId = u64;

/// Closed editable part of a captured module.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Model {
    /// Direct logical imports into this source within the captured module set.
    pub imports: Vec<ImportDirective>,
    /// Direct aliases for exact vocabulary revisions in the captured catalogue.
    pub uses: Vec<VocabularyDirective>,
    /// Source declarations in presentation order.
    pub declarations: Vec<Declaration>,
    /// Connections owned by input nodes in this unit, in input ID order.
    pub connections: Vec<Connection>,
    /// Source comments in canonical anchor order when opened. Same-anchor order is preserved.
    pub comments: Vec<Comment>,
}

/// One complete source comment, including its original delimiters.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Comment {
    /// Occurrence to which the comment is attached.
    pub anchor: CommentAnchor,
    /// Which side of the occurrence receives the comment.
    pub placement: CommentPlacement,
    /// Exact spelling of one line or block comment.
    pub text: String,
}

/// Unit, declaration, or value occurrence owning a source comment.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CommentAnchor {
    /// Boundary of the current source unit.
    Unit,
    /// Declaration ID in the current source unit.
    Declaration(NodeId),
    /// Expression ID in the current source unit.
    Value(NodeId),
}

/// Placement relative to a comment's source occurrence.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CommentPlacement {
    /// Before the occurrence.
    Before,
    /// After the occurrence.
    After,
}

/// One editable module import.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportDirective {
    /// Target logical module already supplied by the host.
    pub module: String,
    /// Local qualifier for declarations in that module.
    pub alias: String,
}

/// One editable vocabulary use.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VocabularyDirective {
    /// Canonical vocabulary identity.
    pub identity: String,
    /// Exact captured vocabulary revision.
    pub revision: String,
    /// Local qualifier for this vocabulary.
    pub alias: String,
}

/// One editable unit in a complete captured project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unit {
    /// Opaque source ID from the capture.
    pub source_id: String,
    /// Logical module name from the capture.
    pub module: String,
    /// Editable declarations and connections in this source.
    pub model: Model,
}

/// One reuse or reference relationship. Its input node carries no target data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Connection {
    /// Input occurrence in the editable model.
    pub input: NodeId,
    /// Declaration that supplies the value or identity.
    pub target: NodeId,
    /// Whether this edge reads a value or preserves identity.
    pub kind: ConnectionKind,
}

/// Editable binding edge kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectionKind {
    /// Ordinary immutable binding value reuse.
    Reuse,
    /// Typed identity reference to a binding.
    Reference,
}

/// One authored declaration. Generated bindings are not editable declarations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Declaration {
    /// Model-local ID.
    pub id: NodeId,
    /// Authored name or matrix prefix.
    pub name: String,
    /// Explicit source visibility.
    pub public: bool,
    /// Authored declaration form.
    pub kind: DeclarationKind,
}

impl Declaration {
    /// Actions available on an authored declaration. The compiler validates any edit.
    #[must_use]
    pub const fn edit_actions(&self) -> &'static [EditAction] {
        &[
            EditAction::EditDeclaration,
            EditAction::EditComments,
            EditAction::RemoveDeclaration,
        ]
    }
}

/// Supported declaration shapes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeclarationKind {
    /// Ordered record fields and original default expressions.
    Record(Vec<RecordField>),
    /// Ordered named alternatives of a nominal variant.
    Variant(Vec<Alternative>),
    /// Template with its source parameter order and body.
    Template {
        /// Lexical parameters in declaration order.
        parameters: Vec<Parameter>,
        /// Declared result type.
        result: SourceType,
        /// Original typed source form, before substitution or folding.
        body: Expression,
    },
    /// A named binding with its initializer.
    Binding {
        /// Explicit source type.
        ty: SourceType,
        /// Authored initializer.
        value: Expression,
    },
    /// Explicit runtime input declaration, with no initializer.
    ExternalInput {
        /// Explicit source type.
        ty: SourceType,
    },
    /// Matrix with its original application and shape clauses.
    Matrix {
        /// Template and explicitly supplied arguments.
        application: Application,
        /// Original axes in source order.
        axes: Vec<Axis>,
        /// Static Boolean filter, if authored.
        filter: Option<Expression>,
        /// Authored exclusion tuples. An empty list differs from no clause.
        exclusions: Option<Vec<Vec<ExclusionMember>>>,
    },
}

/// Supported scalar type names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScalarType {
    /// Exact decimal.
    Num,
    /// Unicode string.
    String,
    /// Boolean.
    Bool,
}

/// Closed authored type syntax for the editable subset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SourceType {
    /// Core scalar.
    Scalar(ScalarType),
    /// Invariant list element type.
    List(Box<SourceType>),
    /// Exact declaration reference target type.
    Reference(Box<SourceType>),
    /// Nullable type.
    Nullable(Box<SourceType>),
    /// Inert URL text.
    Url,
    /// Inert path text.
    Path,
    /// Source-local or exactly qualified nominal type spelling.
    Nominal {
        /// Explicit source alias when the type is imported or vocabulary-owned.
        qualifier: Option<String>,
        /// Name of the record or variant.
        name: String,
    },
}

/// One source-declared record field. Absence of a default is explicit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordField {
    /// Exact authored member name.
    pub name: String,
    /// Member type syntax.
    pub ty: SourceType,
    /// Authored closed default before materialization.
    pub default: Option<Expression>,
}

/// One source-declared variant alternative.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Alternative {
    /// Authored alternative tag.
    pub tag: String,
    /// Payload type syntax.
    pub ty: SourceType,
}

/// Source binder and its authored parameter policy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Parameter {
    /// Model-local lexical binder.
    pub id: NodeId,
    /// Authored parameter name.
    pub name: String,
    /// Static or deferred contract.
    pub phase: ParameterPhase,
    /// Explicit parameter type.
    pub ty: SourceType,
    /// Authored default, if present.
    pub default: Option<Expression>,
}

/// Matrix axis before expansion.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Axis {
    /// Model-local lexical binder.
    pub id: NodeId,
    /// Authored axis name.
    pub name: String,
    /// Static expression supplying this axis.
    pub values: Expression,
}

/// One authored member of an exclusion tuple.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExclusionMember {
    /// Axis binder selected by this member.
    pub axis: NodeId,
    /// Static exclusion value.
    pub value: Expression,
}

/// Template application before static expansion.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Application {
    /// Visible template declaration ID.
    pub target: NodeId,
    /// Explicitly supplied named arguments.
    pub arguments: Vec<Argument>,
}

/// Explicit template argument.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Argument {
    /// Template parameter name.
    pub name: String,
    /// Authored argument expression.
    pub value: Expression,
}

/// Source expression and its model-local occurrence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Expression {
    /// Model-local ID.
    pub id: NodeId,
    /// Authored expression shape.
    pub kind: ExpressionKind,
}

/// Authored record member, including tag/payload fields of variant constructors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldValue {
    /// Exact member name.
    pub name: String,
    /// Value as written before contextual checking or default insertion.
    pub value: Expression,
}

/// One match arm and its own lexical payload binder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchArm {
    /// Authored alternative tag.
    pub tag: String,
    /// Unique scope-local payload occurrence.
    pub binder: NodeId,
    /// Source name for this payload binder.
    pub name: String,
    /// Authored arm body.
    pub body: Expression,
}

/// Closed expression shapes available through this bridge.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExpressionKind {
    /// Decoded Unicode string.
    String(String),
    /// Authored exact decimal spelling, checked before projection.
    Number(String),
    /// Boolean literal.
    Bool(bool),
    /// Explicit null, distinct from an absent value.
    Null,
    /// Input to an ordinary reuse or typed reference connection.
    Input,
    /// Explicit typed runtime input used by an expression.
    External(NodeId),
    /// Reference to a lexical parameter or matrix axis.
    Bound(NodeId),
    /// Ordered list.
    List(Vec<Expression>),
    /// Explicit fields of a record or variant constructor, in source order.
    Record(Vec<FieldValue>),
    /// Prefix operation over an authored expression.
    Unary {
        /// Closed source operator.
        operator: UnaryOperator,
        /// Authored operand.
        value: Box<Expression>,
    },
    /// Arithmetic, ordered comparison, Boolean or concatenation operation.
    Binary {
        /// Closed source operator.
        operator: BinaryOperator,
        /// Left and right operands.
        operands: Box<[Expression; 2]>,
    },
    /// Guarded selection with all three original expressions.
    If(Box<[Expression; 3]>),
    /// Closed variant selection and lexical arms.
    Match {
        /// Expression supplying the variant.
        value: Box<Expression>,
        /// Authored arm order.
        arms: Vec<MatchArm>,
    },
    /// Explicit conversion to text under the language's scalar rules.
    Text(Box<Expression>),
    /// Ordered text fragments and expressions in the original interpolation.
    Interpolate(Vec<InterpolationPart>),
    /// Future output with a reference input and an explicit typed selector.
    Output {
        /// Expected projected value type.
        ty: SourceType,
        /// Reference input whose connection identifies the producer.
        producer: Box<Expression>,
        /// Explicit producer result type.
        result: SourceType,
        /// Ordered field, index and alternative operations.
        selector: Vec<SelectorSegment>,
    },
    /// Equality comparison. The flag selects inequality when true.
    Compare {
        /// Whether the source comparison is inequality.
        different: bool,
        /// Left and right operands.
        operands: Box<[Expression; 2]>,
    },
    /// Direct template instantiation.
    Instantiate(Application),
}

/// One component of an authored string interpolation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InterpolationPart {
    /// Decoded source text between insertions.
    Literal(String),
    /// A typed string expression with its own model ID.
    Expression(Expression),
}

/// Identity of an immutable authoring base.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Revision {
    /// Exact captured bytes, source ID and semantic profile.
    captured: ExpressionCapturedClosureIdentity,
    /// Complete logical project identity.
    logical: ExpressionLogicalIdentity,
    /// Separate canonical presentation metadata in the in-process API.
    presentation: SemanticDigest,
}

/// One mapped occurrence in the projected UTF-8 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mapping {
    /// Owning model-local ID.
    pub id: NodeId,
    /// Byte range in the returned single source buffer.
    pub span: ByteSpan,
    /// Whether this range covers a declaration or value.
    pub role: MappingRole,
}

/// Source-map role.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MappingRole {
    /// Complete declaration.
    Declaration,
    /// Authored value expression.
    Value,
    /// Original occurrence of a reuse/reference connection, keyed by its input ID.
    Connection,
}

/// Projection accepted by the regular compiler, with fresh source and mappings.
pub struct Projection {
    /// Captured projected source with the original host-supplied source ID.
    pub captured: CapturedExpressionProject,
    /// Complete raw IR with original-axis expansion attribution for the new bytes.
    pub ir: Shared<ExpressionProjectIr>,
    /// Authoring mappings in ascending byte-span order.
    pub mappings: Vec<Mapping>,
}

/// Fresh mappings for one projected source.
pub struct UnitMappings {
    /// ID of the projected source.
    pub source_id: String,
    /// Logical module of the projected source.
    pub module: String,
    /// Occurrences in canonical byte order.
    pub mappings: Vec<Mapping>,
}

/// Atomic projection of every source in one captured closure.
pub struct ProjectProjection {
    /// Complete replacement capture with original source IDs and locks.
    pub captured: CapturedExpressionProject,
    /// Complete compiled replacement.
    pub ir: Shared<ExpressionProjectIr>,
    /// Mappings for each source in canonical module order.
    pub units: Vec<UnitMappings>,
}

/// Closed authoring failures.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthoringError {
    /// The caller selected an unsupported authoring profile.
    Unsupported,
    /// The source or a source form has no editable representation in this bridge.
    NotEditable,
    /// Malformed model, including dangling or duplicate IDs.
    InvalidModel,
    /// A binding connection has invalid endpoints, scope, or direction.
    InvalidConnection,
    /// The edit belongs to a different snapshot.
    StaleRevision,
    /// Authoring exceeded available work, storage, output or allocation limits.
    Limit,
    /// The caller cancelled the request.
    Cancelled,
    /// The complete source failed regular compilation.
    Compiler(super::ExpressionCompileFailure),
    /// A no-op projection changed logical meaning.
    Mismatch,
}

impl AuthoringError {
    /// Returns the stable authoring diagnostic classification.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Unsupported => "NEU-AUTH-001",
            Self::InvalidModel => "NEU-AUTH-002",
            Self::StaleRevision => "NEU-AUTH-003",
            Self::InvalidConnection => "NEU-AUTH-004",
            Self::NotEditable => "NEU-AUTH-005",
            Self::Limit => "NEU-AUTH-006",
            Self::Cancelled => "NEU-AUTH-007",
            Self::Compiler(_) => "NEU-AUTH-008",
            Self::Mismatch => "NEU-AUTH-009",
        }
    }
}

/// Read-only original authority for a sequence of edit attempts.
pub struct Snapshot<'a> {
    /// Exact original source and independent capture controls.
    captured: &'a CapturedExpressionProject,
    /// Full project contracts and their current authoritative revision.
    overlay: Overlay<'a>,
    /// Unedited source-backed models in canonical module order.
    units: Vec<Unit>,
}

impl<'a> Snapshot<'a> {
    /// Returns the base revision to associate with edits.
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.overlay.revision()
    }

    /// Returns the matching source facts and catalogue for this editable model.
    #[must_use]
    pub const fn overlay(&self) -> &Overlay<'_> {
        &self.overlay
    }

    /// Replaces the editor's presentation hints and invalidates prior edit revisions.
    ///
    /// # Errors
    /// Rejects invalid targets, repeated targets, empty hints, limits and cancellation.
    pub fn set_presentation(
        &mut self,
        entries: &'a [PresentationHint<'a>],
        limits: PresentationLimits,
        cancel: &CancellationToken,
    ) -> Result<(), AuthoringError> {
        self.overlay.set_presentation(entries, limits, cancel)
    }

    /// Returns the first unit's model. Use `units` to edit the complete project.
    #[must_use]
    pub fn model(&self) -> &Model {
        &self.units[0].model
    }

    /// Returns every source-backed unit in canonical module order.
    #[must_use]
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// Renders and compiles a complete replacement for this snapshot's module.
    ///
    /// # Errors
    /// Rejects stale revisions, malformed edits, unsafe compiler results, or exhausted controls.
    pub fn project(
        &self,
        revision: Revision,
        model: &Model,
        cancel: &CancellationToken,
    ) -> Result<Projection, AuthoringError> {
        if revision != self.revision() {
            return Err(AuthoringError::StaleRevision);
        }
        let [unit] = self.units.as_slice() else {
            return Err(AuthoringError::InvalidModel);
        };
        let mut projection = self.project_models(&[(&unit.module, model)], cancel)?;
        let mappings = projection
            .units
            .pop()
            .ok_or(AuthoringError::InvalidModel)?
            .mappings;
        Ok(Projection {
            captured: projection.captured,
            ir: projection.ir,
            mappings,
        })
    }

    /// Projects the complete captured unit set in canonical module order.
    ///
    /// # Errors
    /// Rejects stale snapshots, missing or duplicate units, invalid edits or exhausted controls.
    pub fn project_units(
        &self,
        revision: Revision,
        units: &[Unit],
        cancel: &CancellationToken,
    ) -> Result<ProjectProjection, AuthoringError> {
        use neutral_core::allocation::RetainCapacity;
        if revision != self.revision() {
            return Err(AuthoringError::StaleRevision);
        }
        if units.len() != self.units.len() {
            return Err(AuthoringError::InvalidModel);
        }
        let mut changes = Vec::new();
        changes
            .try_retain_exact(units.len())
            .map_err(|_| AuthoringError::Limit)?;
        for unit in units {
            if cancel.is_cancelled() {
                return Err(AuthoringError::Cancelled);
            }
            let index = self
                .units
                .binary_search_by(|base| base.module.cmp(&unit.module))
                .map_err(|_| AuthoringError::InvalidModel)?;
            if self.units[index].source_id != unit.source_id {
                return Err(AuthoringError::InvalidModel);
            }
            changes.push((self.units[index].module.as_str(), &unit.model));
        }
        changes.sort_unstable_by_key(|(module, _)| *module);
        if changes
            .iter()
            .zip(&self.units)
            .any(|((module, _), base)| *module != base.module)
        {
            return Err(AuthoringError::InvalidModel);
        }
        self.project_models(&changes, cancel)
    }

    /// Publishes an entire replacement only after compilation succeeds.
    fn project_models(
        &self,
        models: &[(&str, &Model)],
        cancel: &CancellationToken,
    ) -> Result<ProjectProjection, AuthoringError> {
        use neutral_core::allocation::{RetainCapacity, text};
        let state = initial_state(self.captured, cancel).map_err(compiler_error)?;
        let limits = self.captured.limits().values();
        let rendered = write::project(
            models,
            self.captured.composition.bundles(),
            limits.output_bytes,
            state.budget,
        )?;
        let mut request = self
            .captured
            .replay_request(cancel.clone())
            .map_err(capture_error)?;
        let mut units = Vec::new();
        units
            .try_retain_exact(models.len())
            .map_err(|_| AuthoringError::Limit)?;
        for (base, (bytes, mappings)) in self.units.iter().zip(rendered) {
            if cancel.is_cancelled() {
                return Err(AuthoringError::Cancelled);
            }
            request
                .replace_source(&base.module, bytes)
                .map_err(capture_error)?;
            units.push(UnitMappings {
                source_id: text(&base.source_id).map_err(|_| AuthoringError::Limit)?,
                module: text(&base.module).map_err(|_| AuthoringError::Limit)?,
                mappings,
            });
        }
        let captured = capture_expression_project(request).map_err(capture_error)?;
        let ir = compile_expression_project(&captured, cancel).map_err(compiler_error)?;
        if models
            .iter()
            .zip(&self.units)
            .all(|((_, model), unit)| *model == &unit.model)
            && canonical_expression_project(&ir, identity_limits(&captured), cancel)
                .map_err(identity_error)?
                .identity()
                != self.revision().logical
        {
            return Err(AuthoringError::Mismatch);
        }
        Ok(ProjectProjection {
            captured,
            ir,
            units,
        })
    }
}

/// Opens an exact /3 capture for authoring. Source is parsed before any expansion.
///
/// # Errors
/// Rejects unsupported source forms, failed compilation, bounds and cancellation.
pub fn open<'a>(
    captured: &'a CapturedExpressionProject,
    cancel: &CancellationToken,
) -> Result<Snapshot<'a>, AuthoringError> {
    let last = captured
        .sources()
        .last()
        .ok_or(AuthoringError::NotEditable)?;
    let mut units = None;
    let ir = compile_with_parser(captured, cancel, &mut |source, state| {
        parser::parse_source(source, state)?;
        if source.module_id() == last.module_id() {
            units = Some(read::units(state));
        }
        Ok(())
    })
    .map_err(compiler_error)?;
    let catalogue = discover(captured, PROFILE, cancel)?;
    Ok(Snapshot {
        captured,
        overlay: discovery::overlay(catalogue, ir, cancel)?,
        units: units.ok_or(AuthoringError::NotEditable)??,
    })
}

/// Binds the exact source capture to its complete logical meaning.
fn revision(
    captured: &CapturedExpressionProject,
    ir: &ExpressionProjectIr,
    cancel: &CancellationToken,
) -> Result<Revision, AuthoringError> {
    let limits = identity_limits(captured);
    Ok(Revision {
        captured: captured
            .identity_transcript(limits, cancel)
            .map_err(identity_error)?
            .identity(),
        logical: canonical_expression_project(ir, limits, cancel)
            .map_err(identity_error)?
            .identity(),
        presentation: SemanticDigest::from_transcript(&[]),
    })
}

/// Uses the current capture's work and retention policies for revision transcripts.
fn identity_limits(captured: &CapturedExpressionProject) -> IdentityLimits {
    let limits = captured.expression_limits();
    IdentityLimits {
        bytes: limits.retained_bytes,
        nodes: limits.work,
    }
}

/// Maps producer diagnostics while preserving safe source annotations.
fn compiler_error(error: super::E) -> AuthoringError {
    match error.code {
        super::ec::EXP_CANCELLED => AuthoringError::Cancelled,
        super::ec::EXP_LIMIT => AuthoringError::Limit,
        _ => AuthoringError::Compiler(error),
    }
}

/// Maps projected capture failures to the same diagnostic boundary as compilation.
fn capture_error(error: ExpressionCaptureFailure) -> AuthoringError {
    match error {
        error if error.is_cancelled() => AuthoringError::Cancelled,
        ExpressionCaptureFailure::Limit => AuthoringError::Limit,
        error => AuthoringError::Compiler(super::error(error.code(), None)),
    }
}

/// Maps revision framing failures to authoring diagnostics.
fn identity_error(error: IdentityError) -> AuthoringError {
    if error == IdentityError::Cancelled {
        AuthoringError::Cancelled
    } else {
        AuthoringError::Limit
    }
}
