// SPDX-License-Identifier: Apache-2.0

//! Shared lexical boundaries for quoted source and interpolation expressions.

use super::{E, ec, error};

/// Returns the first byte after the closing quote without decoding the literal.
pub(super) fn string_end(
    bytes: &[u8],
    quote: usize,
    interpolated: bool,
    syntax_depth: u64,
    step: &mut impl FnMut() -> Result<(), E>,
) -> Result<usize, E> {
    // Start inside the literal because the caller already located the opening quote.
    let mut index = quote + 1;
    // Continue the traversal while `index` is below `bytes.len()`.
    while index < bytes.len() {
        // Account for this unit of work before examining more input.
        step()?;
        // Select the rule for the current form of `bytes[index]`.
        match bytes[index] {
            // Advance past the escape and its following byte together.
            b'\\' => index += 2,
            // Return the first byte after the closing quote.
            b'"' => return Ok(index + 1),
            // Report that the source does not match the expression grammar for the `b'\r' | b'\n'`
            // case.
            b'\r' | b'\n' => return Err(error(ec::EXP_SYNTAX, None)),
            b'$' if interpolated && bytes.get(index + 1) == Some(&b'{') => {
                // Find the matching closing brace without treating comments or quoted text as
                // delimiters.
                index = interpolation_end(bytes, index + 2, syntax_depth, step)? + 1;
            }
            _ => index += 1,
        }
    }
    // Return the corresponding diagnostic because the source does not match the expression grammar.
    Err(error(ec::EXP_SYNTAX, None))
}

/// Returns the closing brace of an interpolation, starting immediately after `${`.
/// Comments and quotes shield their contents. Nested interpolations share the
/// depth allowance of the enclosing groups.
pub(super) fn interpolation_end(
    bytes: &[u8],
    mut index: usize,
    syntax_depth: u64,
    step: &mut impl FnMut() -> Result<(), E>,
) -> Result<usize, E> {
    // Account for the opening delimiter already consumed by the caller.
    let mut depth = 1;
    // Reject the input when `depth` exceeds `syntax_depth`.
    if depth > syntax_depth {
        // Return the corresponding diagnostic because an expression resource allowance has been
        // exhausted.
        return Err(error(ec::EXP_LIMIT, None));
    }
    // Continue the traversal while `index` is below `bytes.len()`.
    while index < bytes.len() {
        // Account for this unit of work before examining more input.
        step()?;
        // Select the rule for the current form of `bytes[index]`.
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                // Advance to the next physical line ending while keeping comment contents opaque.
                index = line_comment_end(bytes, index, step)?;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                // Advance through the complete block comment before examining surrounding tokens.
                index = block_comment_end(bytes, index, step)?;
            }
            // Find the literal boundary while respecting escapes and interpolation.
            b'"' => index = string_end(bytes, index, false, syntax_depth - depth, step)?,
            b'$' if bytes.get(index + 1) == Some(&b'"') => {
                index = string_end(bytes, index + 1, true, syntax_depth - depth, step)?;
            }
            b'{' => {
                // Enter one additional level of nesting.
                depth += 1;
                // Reject the input when `depth` exceeds `syntax_depth`.
                if depth > syntax_depth {
                    // Return the corresponding diagnostic because an expression resource allowance
                    // has been exhausted.
                    return Err(error(ec::EXP_LIMIT, None));
                }
                // Advance `index` past the consumed input.
                index += 1;
            }
            b'}' => {
                // Leave the innermost open group.
                depth -= 1;
                // Handle the case where `depth` equals `0`.
                if depth == 0 {
                    // Return the completed `index` to the caller.
                    return Ok(index);
                }
                // Advance `index` past the consumed input.
                index += 1;
            }
            _ => index += 1,
        }
    }
    // Return the corresponding diagnostic because the source does not match the expression grammar.
    Err(error(ec::EXP_SYNTAX, None))
}

/// Returns the physical line ending or EOF after a line comment.
pub(super) fn line_comment_end(
    bytes: &[u8],
    start: usize,
    step: &mut impl FnMut() -> Result<(), E>,
) -> Result<usize, E> {
    // Use `start` as the current position in the input or table.
    let mut index = start;
    // Stop before a physical line ending so surrounding syntax can still observe it.
    while index < bytes.len() && !matches!(bytes[index], b'\r' | b'\n') {
        // Account for this unit of work before examining more input.
        step()?;
        // Advance `index` past the consumed input.
        index += 1;
    }
    // Return the completed `index` to the caller.
    Ok(index)
}

/// Returns the first byte after a complete block comment.
pub(super) fn block_comment_end(
    bytes: &[u8],
    start: usize,
    step: &mut impl FnMut() -> Result<(), E>,
) -> Result<usize, E> {
    // Begin checking comment contents after the two-byte opening delimiter.
    let mut index = start + 2;
    // Continue the traversal while `index + 1` is below `bytes.len()`.
    while index + 1 < bytes.len() {
        // Handle the case where `&bytes[index..index + 2]` equals `b"*/"`.
        if &bytes[index..index + 2] == b"*/" {
            return Ok(index + 2);
        }
        // Account for this unit of work before examining more input.
        step()?;
        // Advance `index` past the consumed input.
        index += 1;
    }
    // Return the corresponding diagnostic because the source does not match the expression grammar.
    Err(error(ec::EXP_SYNTAX, None))
}
