// SPDX-License-Identifier: Apache-2.0

//! Shared source-value token helpers for `/3` nominal defaults.
//!
//! Converts raw record/variant member syntax into private roots before nominal
//! lookup. Member types/default tokens retain their source occurrence; neither
//! default materialization nor public signature closure happens during parsing.
//! `variant` is contextual rather than a globally reserved identifier.
//!
//! Top-level splitting treats nested values and generic type arguments as opaque
//! groups so their commas cannot become surrounding member separators. A final
//! comma is optional, empty interior members are rejected, and variant alternatives
//! cannot declare field defaults. Shared type parsing distinguishes malformed
//! grammar from fallible-retention failure without importing host state.

use super::{
    ByteSpan, E, LogicalModuleIdentity, ModuleSymbolIdentity, Root, SourceLocation, TypeExpr,
    V1_SOURCE_PROFILE, codes, fail, is_protected_name, is_snake_name, is_upper_name,
    parse_complete_type_fallible, profile,
};
// Bring the `crate::frontend` definitions into this module’s scope.
use crate::frontend::{Token, TokenKind};
// Bring the `neutral_core::allocation::RetainCapacity` definitions into this module’s scope.
use neutral_core::allocation::RetainCapacity;

/// Recognizes a local or qualified name without copying token storage.
pub(super) fn parse_name(tokens: &[Token], index: usize) -> Option<usize> {
    // Use the result of `get` for `first` and propagate any error.
    let first = tokens.get(index)?;
    // Unpack the input into `TokenKind::Identifier(_)` before processing its components.
    let TokenKind::Identifier(_) = &first.kind else {
        // Finish this check with the result determined by the current branch.
        return None;
    };
    // Check `matches!(` before entering this path.
    if matches!(
        tokens.get(index + 1).map(|t| &t.kind),
        Some(TokenKind::DoubleColon)
    ) {
        // Use the result of `get` for `second` and propagate any error.
        let second = tokens.get(index + 2)?;
        // Unpack the input into `TokenKind::Identifier(_)` before processing its components.
        let TokenKind::Identifier(_) = &second.kind else {
            // Finish this check with the result determined by the current branch.
            return None;
        };
        Some(index + 3)
    } else {
        Some(index + 1)
    }
}
/// Recognizes a reference's borrowed target without retaining an intermediate name.
pub(super) fn parse_reference(tokens: &[Token], index: usize) -> Option<usize> {
    // Check `!matches!(tokens.get(index + 1)?.kind, TokenKind::OpenParen)` before entering this
    // path.
    if !matches!(tokens.get(index + 1)?.kind, TokenKind::OpenParen) {
        // Finish this check with the result determined by the current branch.
        return None;
    }
    // Use the result of `parse_name` for `end` and propagate any error.
    let end = parse_name(tokens, index + 2)?;
    matches!(tokens.get(end)?.kind, TokenKind::CloseParen).then_some(end + 1)
}

/// Adds contextual variant syntax without reserving `variant` as a binding identifier.
pub(in super::super) fn parse_declaration(
    source: &crate::CapturedProjectSource,
    tokens: &[Token],
    limits: neutral_vocabulary::composition::CompositionLimits,
) -> Result<Root, E> {
    // Read whether the declaration carries the public visibility modifier.
    let public = matches!(&tokens[0].kind,TokenKind::Identifier(s) if s==crate::language::graph_names::PUBLIC);
    // Skip the visibility modifier when locating the declaration’s first grammar token.
    let start = usize::from(public);
    // Distinguish a variant declaration from a record before parsing its members.
    let variant = matches!(tokens.get(start).map(|t|&t.kind),Some(TokenKind::Identifier(s)) if s==profile::VARIANT);
    // Create a checked byte range in the original source coordinate system.
    let span = ByteSpan::new(tokens[0].span.start(), tokens[tokens.len() - 1].span.end())
        .map_err(|_| fail(codes::INVALID_SOURCE, None))?;
    // Associate the original source identity with the checked byte range.
    let location = SourceLocation::new(source.digest(), span);
    // Check `variant || matches!(tokens.get(start).map(|t| &t.kind), Some(TokenKind::Record))`
    // before entering this path.
    if variant || matches!(tokens.get(start).map(|t| &t.kind), Some(TokenKind::Record)) {
        let Some(Token {
            kind: TokenKind::Identifier(name),
            ..
        }) = tokens.get(start + 1)
        else {
            // Return the corresponding diagnostic because the source does not match the required
            // nominal or graph syntax.
            return Err(fail(codes::INVALID_SOURCE, Some(location)));
        };
        // Check `!is_upper_name(name) || is_protected_name(name) || !matches!(` before entering
        // this path.
        if !is_upper_name(name)
            || is_protected_name(name)
            || !matches!(
                tokens.get(start + 2).map(|t| &t.kind),
                Some(TokenKind::OpenBrace)
            )
            || !matches!(tokens.last().map(|t| &t.kind), Some(TokenKind::CloseBrace))
        {
            // Return the corresponding diagnostic because the source does not match the required
            // nominal or graph syntax.
            return Err(fail(codes::INVALID_SOURCE, Some(location)));
        }
        // Borrow `tokens[start + 3..tokens.len() - 1]` for use as the body.
        let body = &tokens[start + 3..tokens.len() - 1];
        // Reject this case because the source does not match the required nominal or graph syntax.
        if variant && body.iter().any(|t| matches!(t.kind, TokenKind::Equals)) {
            // Return the corresponding diagnostic because the source does not match the required
            // nominal or graph syntax.
            return Err(fail(codes::INVALID_SOURCE, Some(location)));
        }
        // Assemble the fields from the following inputs.
        let fields = parsed_fields(
            body,
            // Check `variant` before entering this path.
            if variant {
                limits.alternatives_per_type
            } else {
                limits.json.fields()
            },
        )?;
        // Reject this case because the source repeats a member or violates the required member
        // shape.
        if variant && fields.is_empty() {
            // Return the corresponding diagnostic because the source repeats a member or violates
            // the required member shape.
            return Err(fail(codes::DUPLICATE_MEMBER, Some(location)));
        }
        return Ok(Root {
            owner: ModuleSymbolIdentity::new(
                LogicalModuleIdentity::new(
                    neutral_core::allocation::text(V1_SOURCE_PROFILE)
                        .map_err(|_| fail(codes::LIMIT, None))?,
                    neutral_core::allocation::text(source.module_id())
                        .map_err(|_| fail(codes::LIMIT, None))?,
                ),
                neutral_core::allocation::text(name).map_err(|_| fail(codes::LIMIT, None))?,
            ),
            public,
            location,
            ty: None,
            fields,
            tokens: neutral_core::allocation::copy_slice(body)
                .map_err(|_| fail(codes::LIMIT, None))?,
            variant,
        });
    }
    // Find the equals token to separate the declaration signature from its initializer.
    let eq = tokens
        .iter()
        .position(|t| matches!(t.kind, TokenKind::Equals))
        .ok_or_else(|| fail(codes::INVALID_SOURCE, Some(location)))?;
    // Reject this case because the source does not match the required nominal or graph syntax.
    if eq <= start + 1 || eq + 1 >= tokens.len() {
        // Return the corresponding diagnostic because the source does not match the required
        // nominal or graph syntax.
        return Err(fail(codes::INVALID_SOURCE, Some(location)));
    }
    // Unpack the input into `TokenKind::Identifier(name)` before processing its components.
    let TokenKind::Identifier(name) = &tokens[eq - 1].kind else {
        // Return the corresponding diagnostic because the source does not match the required
        // nominal or graph syntax.
        return Err(fail(codes::INVALID_SOURCE, Some(location)));
    };
    // Reject this case because the source does not match the required nominal or graph syntax.
    if !is_snake_name(name) || is_protected_name(name) {
        // Return the corresponding diagnostic because the source does not match the required
        // nominal or graph syntax.
        return Err(fail(codes::INVALID_SOURCE, Some(location)));
    }
    // Parse the entire type range under the fallible frontend contract.
    let ty = parse_complete_type_fallible(&tokens[start..eq - 1])
        .map_err(|_| fail(codes::LIMIT, None))?
        .ok_or_else(|| fail(codes::INVALID_SOURCE, Some(location)))?;
    Ok(Root {
        owner: ModuleSymbolIdentity::new(
            LogicalModuleIdentity::new(
                neutral_core::allocation::text(V1_SOURCE_PROFILE)
                    .map_err(|_| fail(codes::LIMIT, None))?,
                neutral_core::allocation::text(source.module_id())
                    .map_err(|_| fail(codes::LIMIT, None))?,
            ),
            neutral_core::allocation::text(name).map_err(|_| fail(codes::LIMIT, None))?,
        ),
        public,
        location,
        ty: Some(ty),
        fields: Vec::new(),
        tokens: neutral_core::allocation::copy_slice(&tokens[eq + 1..])
            .map_err(|_| fail(codes::LIMIT, None))?,
        variant: false,
    })
}

/// Parses complete source member types without requiring old-profile value terminators.
fn parsed_fields(tokens: &[Token], limit: u64) -> Result<Vec<(String, TypeExpr)>, E> {
    // Accumulate the result locally before handing it to the caller.
    let mut result = Vec::new();
    // Compute the names from `neutral_core::ordered::OrderedSet::new()`.
    let mut names = neutral_core::ordered::OrderedSet::new();
    // Visit each `member` from `split(tokens)?` in its existing order.
    for member in split(tokens)? {
        // Parse the field contract before its default; initializer tokens are interpreted in the full scope later.
        let end = member
            .iter()
            .position(|t| matches!(t.kind, TokenKind::Equals))
            .unwrap_or(member.len());
        // Reject the input when `end` is below `2`.
        if end < 2 {
            // Return the corresponding diagnostic because the source does not match the required
            // nominal or graph syntax.
            return Err(fail(codes::INVALID_SOURCE, None));
        }
        // Unpack the input into `TokenKind::Identifier(name)` before processing its components.
        let TokenKind::Identifier(name) = &member[end - 1].kind else {
            // Return the corresponding diagnostic because the source does not match the required
            // nominal or graph syntax.
            return Err(fail(codes::INVALID_SOURCE, None));
        };
        // Reject the input when `result.len() as u64` is at least `limit`.
        if result.len() as u64 >= limit {
            // Return the corresponding diagnostic because the current pass exceeded its resource
            // allowance.
            return Err(fail(codes::LIMIT, None));
        }
        if !is_snake_name(name)
            || is_protected_name(name)
            || !names
                .insert(name.as_str())
                .map_err(|_| fail(codes::LIMIT, None))?
        {
            // Return the corresponding diagnostic because the source repeats a member or violates
            // the required member shape.
            return Err(fail(codes::DUPLICATE_MEMBER, None));
        }
        // Parse the entire type range under the fallible frontend contract.
        let ty = parse_complete_type_fallible(&member[..end - 1])
            .map_err(|_| fail(codes::LIMIT, None))?
            .ok_or_else(|| fail(codes::INVALID_SOURCE, None))?;
        // Reject this case because the source does not match the required nominal or graph syntax.
        if end < member.len() && end + 1 == member.len() {
            // Return the corresponding diagnostic because the source does not match the required
            // nominal or graph syntax.
            return Err(fail(codes::INVALID_SOURCE, None));
        }
        // Reserve the required storage fallibly before writing into the collection.
        result.try_retain(1).map_err(|_| fail(codes::LIMIT, None))?;
        // Append the constructed entry to `result`.
        result.push((
            neutral_core::allocation::text(name).map_err(|_| fail(codes::LIMIT, None))?,
            ty,
        ));
    }
    // Return the completed `result` to the caller.
    Ok(result)
}

/// Splits top-level members only, permitting one final comma and rejecting empty interior entries.
pub(super) fn split(tokens: &[Token]) -> Result<Vec<&[Token]>, E> {
    // This helper handles type syntax too: angle-bracket commas belong to nested generic arguments.
    let mut result = Vec::new();
    // Initialize the start to `0` before inspection begins.
    let mut start = 0;
    // Initialize the active nesting depth to `0` before inspection begins.
    let mut depth = 0;
    // Visit each `(i, t)` from `tokens.iter().enumerate()` in its existing order.
    for (i, t) in tokens.iter().enumerate() {
        // Select the rule for the current form of `t.kind`.
        match t.kind {
            TokenKind::OpenBrace
            | TokenKind::OpenBracket
            | TokenKind::OpenParen
            | TokenKind::Less => depth += 1,
            TokenKind::CloseBrace
            | TokenKind::CloseBracket
            | TokenKind::CloseParen
            | TokenKind::Greater => {
                // Reject the input when `depth` equals `0`.
                if depth == 0 {
                    // Return the corresponding diagnostic because the source does not match the
                    // required nominal or graph syntax.
                    return Err(fail(codes::INVALID_SOURCE, None));
                }
                // Leave the innermost open group.
                depth -= 1;
            }
            _ => {}
        }
        // Check `depth == 0 && matches!(t.kind, TokenKind::Comma)` before entering this path.
        if depth == 0 && matches!(t.kind, TokenKind::Comma) {
            // Reject the input when `start` equals `i`.
            if start == i {
                // Return the corresponding diagnostic because the source does not match the
                // required nominal or graph syntax.
                return Err(fail(codes::INVALID_SOURCE, None));
            }
            // Reserve the required storage fallibly before writing into the collection.
            result.try_retain(1).map_err(|_| fail(codes::LIMIT, None))?;
            // Append the constructed entry to `result`.
            result.push(&tokens[start..i]);
            // Set `start` from `i + 1`.
            start = i + 1;
        }
    }
    // Reject the input when `depth` differs from `0`.
    if depth != 0 {
        // Return the corresponding diagnostic because the source does not match the required
        // nominal or graph syntax.
        return Err(fail(codes::INVALID_SOURCE, None));
    }
    // Handle the case where `start` is below `tokens.len()`.
    if start < tokens.len() {
        // Reserve the required storage fallibly before writing into the collection.
        result.try_retain(1).map_err(|_| fail(codes::LIMIT, None))?;
        // Append the constructed entry to `result`.
        result.push(&tokens[start..]);
    }
    // Return the completed `result` to the caller.
    Ok(result)
}

#[cfg(test)]
#[path = "../../../../tests/nominal/syntax.rs"]
// Connect the tests module to this compiler stage.
mod tests;
