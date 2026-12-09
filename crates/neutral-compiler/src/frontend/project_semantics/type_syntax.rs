// SPDX-License-Identifier: Apache-2.0

//! Shared bounded type and header syntax for current captured-project compilers.
//!
//! Consumes an entire already-lexed type: scalars, contextual inert locations,
//! local/qualified nominal names and invariant list/reference/nullable wrappers.
//! A parsed name retains the original occurrence for later resolution diagnostics;
//! parsing does not determine whether its owner exists, is public or is the right kind.
//!
//! `Ok(None)` means malformed/incomplete grammar or excessive syntactic depth;
//! allocation failure remains an explicit `Err`. This distinction prevents a
//! failed retention from masquerading as an ordinary unrecognized spelling.
//! Recursion is bounded before allocating wrappers; semantic wrapper constraints
//! are enforced after complete syntax has been accepted.

// Bring the `super::TypeExpr` definitions into this module’s scope.
use super::TypeExpr;
// Bring the `crate::frontend` definitions into this module’s scope.
use crate::frontend::{Token, TokenKind};
// Bring the `crate::language::graph_names` definitions into this module’s scope.
use crate::language::graph_names;
// Bring the `neutral_ir::project_interface::MAX_PROJECT_INTERFACE_TYPE_DEPTH` definitions into this
// module’s scope.
use neutral_ir::project_interface::MAX_PROJECT_INTERFACE_TYPE_DEPTH;

/// Separates malformed grammar from allocation failure while retaining a complete type.
pub(crate) fn parse_complete_type_fallible(
    tokens: &[Token],
) -> Result<Option<TypeExpr>, neutral_core::allocation::AllocationError> {
    // Initialize the current position in the input or table to `0` before inspection begins.
    let mut index = 0;
    // Use the result of `parse_type_fallible` for `ty` and propagate any error.
    let ty = parse_type_fallible(tokens, &mut index, 0)?;
    // A valid prefix is insufficient: trailing tokens must not turn into a second implicit type.
    Ok(ty.filter(|_| index == tokens.len()))
}

/// Bounds recursive grammar before fallibly retaining spelling or wrapper storage.
fn parse_type_fallible(
    tokens: &[Token],
    index: &mut usize,
    depth: usize,
) -> Result<Option<TypeExpr>, neutral_core::allocation::AllocationError> {
    // Bring the `neutral_core::allocation` definitions into this module’s scope.
    use neutral_core::allocation::{boxed, text};
    // Handle the case where `depth` exceeds `MAX_PROJECT_INTERFACE_TYPE_DEPTH`.
    if depth > MAX_PROJECT_INTERFACE_TYPE_DEPTH {
        // Return the completed `None` to the caller.
        return Ok(None);
    }
    // Unpack the input into `Some(first)` before processing its components.
    let Some(first) = tokens.get(*index) else {
        // Return the completed `None` to the caller.
        return Ok(None);
    };
    *index += 1;
    // Choose the base type grammar before processing nullable or generic wrappers.
    let mut ty = match &first.kind {
        TokenKind::Num => TypeExpr::Num,
        TokenKind::StringType => TypeExpr::String,
        TokenKind::BoolType => TypeExpr::Bool,
        TokenKind::Identifier(name) if name == graph_names::URL => TypeExpr::Url,
        TokenKind::Identifier(name) if name == graph_names::PATH => TypeExpr::Path,
        TokenKind::Identifier(name) | TokenKind::ProtectedName(name) => {
            // Check `matches!(` before entering this path.
            if matches!(
                tokens.get(*index).map(|token| &token.kind),
                Some(TokenKind::DoubleColon)
            ) {
                *index += 1;
                // Require the next token before accepting the qualified type spelling.
                let Some(second) = tokens.get(*index) else {
                    // Return the completed `None` to the caller.
                    return Ok(None);
                };
                // Unpack the input into `TokenKind::Identifier(target)` before processing its
                // components.
                let TokenKind::Identifier(target) = &second.kind else {
                    // Return the completed `None` to the caller.
                    return Ok(None);
                };
                *index += 1;
                TypeExpr::Nominal(Some(text(name)?), text(target)?, second.span)
            } else {
                TypeExpr::Nominal(None, text(name)?, first.span)
            }
        }
        TokenKind::List | TokenKind::RefType => {
            // Check `!matches!(` before entering this path.
            if !matches!(
                tokens.get(*index).map(|token| &token.kind),
                Some(TokenKind::Less)
            ) {
                // Return the completed `None` to the caller.
                return Ok(None);
            }
            *index += 1;
            // Resolve the wrapped type while charging one more level of source nesting.
            let Some(inner) = parse_type_fallible(tokens, index, depth + 1)? else {
                return Ok(None);
            };
            // Check `!matches!(` before entering this path.
            if !matches!(
                tokens.get(*index).map(|token| &token.kind),
                Some(TokenKind::Greater)
            ) {
                // Return the completed `None` to the caller.
                return Ok(None);
            }
            *index += 1;
            // Place the wrapped type in fallible owned storage.
            let inner = boxed(inner)?;
            // Check `matches!(first.kind, TokenKind::List)` before entering this path.
            if matches!(first.kind, TokenKind::List) {
                TypeExpr::List(inner)
            } else {
                TypeExpr::Ref(inner)
            }
        }
        _ => return Ok(None),
    };
    // Check `matches!(` before entering this path.
    if matches!(
        tokens.get(*index).map(|token| &token.kind),
        Some(TokenKind::Question)
    ) {
        *index += 1;
        ty = TypeExpr::Nullable(boxed(ty)?);
    }
    Ok(Some(ty))
}
