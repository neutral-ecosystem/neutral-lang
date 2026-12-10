// SPDX-License-Identifier: Apache-2.0

//! Source-backed authoring for scalar templates, applications and matrices in capture /3.
//!
//! The in-process model covers one complete module with scalar expressions and finite
//! matrices. A source containing other constructs is rejected before an editable
//! snapshot is returned. The regular compiler remains the authority for projected source.

mod read;
mod write;

use super::{compile_expression_project, compile_with_parser, initial_state, parser};
use crate::{CapturedExpressionProject, ExpressionCaptureFailure, capture_expression_project};
use neutral_core::{ByteSpan, CancellationToken, allocation::Shared};
use neutral_ir::{
    expression::{project::ExpressionProjectIr, templates::ParameterPhase},
    project_identity::{
        ExpressionCapturedClosureIdentity, ExpressionLogicalIdentity, IdentityError,
        IdentityLimits, expression::canonical_expression_project,
    },
};

/// Profile for the source-backed model. Only the documented subset is available.
pub const PROFILE: &str = "neutral.authoring/2";

/// Model-local identifier. IDs are independent of project meaning and source positions.
pub type NodeId = u64;

/// Closed editable part of a captured module.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Model {
    /// Source declarations in presentation order.
    pub declarations: Vec<Declaration>,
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

/// Supported declaration shapes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeclarationKind {
    /// Template with its source parameter order and body.
    Template {
        /// Lexical parameters in declaration order.
        parameters: Vec<Parameter>,
        /// Declared result type.
        result: ScalarType,
        /// Original typed source form, before substitution or folding.
        body: Expression,
    },
    /// A named scalar binding with its initializer.
    Binding {
        /// Explicit source type.
        ty: ScalarType,
        /// Authored initializer.
        value: Expression,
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

/// Source binder and its authored parameter policy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Parameter {
    /// Model-local lexical binder.
    pub id: NodeId,
    /// Authored parameter name.
    pub name: String,
    /// Static or deferred contract.
    pub phase: ParameterPhase,
    /// Explicit scalar type.
    pub ty: ScalarType,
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

/// Closed expression shapes available through this bridge.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExpressionKind {
    /// Decoded Unicode string.
    String(String),
    /// Authored exact decimal spelling, checked before projection.
    Number(String),
    /// Boolean literal.
    Bool(bool),
    /// Reference to a lexical parameter or matrix axis.
    Bound(NodeId),
    /// Ordered list.
    List(Vec<Expression>),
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

/// Identity of an immutable authoring base.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Revision {
    /// Exact captured bytes, source ID and semantic profile.
    captured: ExpressionCapturedClosureIdentity,
    /// Complete logical project identity.
    logical: ExpressionLogicalIdentity,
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

/// Closed authoring failures.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthoringError {
    /// The source or a source form has no editable representation in this bridge.
    NotEditable,
    /// Malformed model, including dangling or duplicate IDs.
    InvalidModel,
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
            Self::InvalidModel => "NEU-AUTH-002",
            Self::StaleRevision => "NEU-AUTH-003",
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
    /// Current authoritative revision.
    revision: Revision,
    /// Unedited source-backed model.
    model: Model,
}

impl Snapshot<'_> {
    /// Returns the base revision to associate with edits.
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    /// Returns the editable model; the caller owns any edited copy.
    #[must_use]
    pub const fn model(&self) -> &Model {
        &self.model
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
        if revision != self.revision {
            return Err(AuthoringError::StaleRevision);
        }
        let source = self
            .captured
            .sources()
            .first()
            .ok_or(AuthoringError::NotEditable)?;
        let state = initial_state(self.captured, cancel).map_err(compiler_error)?;
        let (bytes, mappings) = write::project(
            model,
            source.module_id(),
            self.captured.limits().values().output_bytes,
            state.budget,
        )?;
        let request = self
            .captured
            .replay_with_source(source.module_id(), &bytes, cancel.clone())
            .map_err(capture_error)?;
        let captured = capture_expression_project(request).map_err(capture_error)?;
        let ir = compile_expression_project(&captured, cancel).map_err(compiler_error)?;
        if model == &self.model
            && canonical_expression_project(&ir, identity_limits(&captured), cancel)
                .map_err(identity_error)?
                .identity()
                != self.revision.logical
        {
            return Err(AuthoringError::Mismatch);
        }
        Ok(Projection {
            captured,
            ir,
            mappings,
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
    if captured.sources().len() != 1 || !captured.vocabularies().is_empty() {
        return Err(AuthoringError::NotEditable);
    }
    let mut model = None;
    let ir = compile_with_parser(captured, cancel, &mut |source, state| {
        parser::parse_source(source, state)?;
        model = Some(read::model(source, state));
        Ok(())
    })
    .map_err(compiler_error)?;
    let limits = identity_limits(captured);
    let revision = Revision {
        captured: captured
            .identity_transcript(limits, cancel)
            .map_err(identity_error)?
            .identity(),
        logical: canonical_expression_project(&ir, limits, cancel)
            .map_err(identity_error)?
            .identity(),
    };
    Ok(Snapshot {
        captured,
        revision,
        model: model.ok_or(AuthoringError::NotEditable)??,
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
