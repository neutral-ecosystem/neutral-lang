// SPDX-License-Identifier: Apache-2.0

//! Current captured-project composition and expression compilation entry points.
//!
//! This private layer connects source spelling to shared nominal and expression
//! semantics. [`TypeExpr`] still carries local/import aliases and original spans;
//! it is syntax rather than a validated public type. Nominal resolution converts
//! it into exact module/vocabulary owners before expressions are normalized.
//!
//! The expression module owns whole-request orchestration, expansion and publication.
//! Shared type grammar and nominal/default resolution remain separate so records,
//! variants, templates and ordinary bindings agree on ownership and wrappers.
//! Reexporting public entry points does not expose intermediate parsed authority.

// Connect the expressions module to this compiler stage.
mod expressions;
// Connect the nominal module to this compiler stage.
mod nominal;
// Connect the type syntax module to this compiler stage.
mod type_syntax;

// Re-export the `expressions::cache` entry points through this module.
pub use expressions::authoring;
pub use expressions::cache::{ExpressionCompilationCache, ProjectCacheLimits, ProjectCacheStats};
// Re-export the `expressions` entry points through this module.
pub use expressions::{
    ExpressionCompileFailure, compile_expression_project, format_expression_source,
};
pub(super) use type_syntax::parse_complete_type_fallible;

// Bring the `neutral_core` definitions into this module’s scope.
use neutral_core::{ByteSpan, allocation::TryClone};

/// One parsed nominal type expression and its source occurrence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum TypeExpr {
    /// Exact core numeric type.
    Num,
    /// Exact core string type.
    String,
    /// Exact core Boolean type.
    Bool,
    /// Inert URL text type.
    Url,
    /// Inert path text type.
    Path,
    /// Local or alias-qualified nominal type and its source occurrence.
    Nominal(Option<String>, String, ByteSpan),
    /// Invariant ordered-list type.
    List(Box<Self>),
    /// Invariant typed reference target.
    Ref(Box<Self>),
    /// One outer nullability layer.
    Nullable(Box<Self>),
}

impl TryClone for TypeExpr {
    /// Copies bounded syntax types and every recursive wrapper fallibly for cache retention.
    fn try_clone(&self) -> Result<Self, neutral_core::allocation::AllocationError> {
        Ok(match self {
            // Map `Self::Num` to the classification used by this boundary.
            Self::Num => Self::Num,
            // Map `Self::String` to the classification used by this boundary.
            Self::String => Self::String,
            // Map `Self::Bool` to the classification used by this boundary.
            Self::Bool => Self::Bool,
            // Map `Self::Url` to the classification used by this boundary.
            Self::Url => Self::Url,
            // Map `Self::Path` to the classification used by this boundary.
            Self::Path => Self::Path,
            Self::Nominal(alias, name, span) => {
                Self::Nominal(alias.try_clone()?, name.try_clone()?, *span)
            }
            // Copy the owned data through the fallible allocation interface.
            Self::List(inner) => Self::List(inner.try_clone()?),
            Self::Ref(inner) => Self::Ref(inner.try_clone()?),
            Self::Nullable(inner) => Self::Nullable(inner.try_clone()?),
        })
    }
}
