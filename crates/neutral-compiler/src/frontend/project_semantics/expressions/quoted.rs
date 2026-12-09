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
    let mut index = quote + 1;
    while index < bytes.len() {
        step()?;
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Ok(index + 1),
            b'\r' | b'\n' => return Err(error(ec::EXP_SYNTAX, None)),
            b'$' if interpolated && bytes.get(index + 1) == Some(&b'{') => {
                index = interpolation_end(bytes, index + 2, syntax_depth, step)? + 1;
            }
            _ => index += 1,
        }
    }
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
    let mut depth = 1;
    if depth > syntax_depth {
        return Err(error(ec::EXP_LIMIT, None));
    }
    while index < bytes.len() {
        step()?;
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                index = line_comment_end(bytes, index, step)?;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = block_comment_end(bytes, index, step)?;
            }
            b'"' => index = string_end(bytes, index, false, syntax_depth - depth, step)?,
            b'$' if bytes.get(index + 1) == Some(&b'"') => {
                index = string_end(bytes, index + 1, true, syntax_depth - depth, step)?;
            }
            b'{' => {
                depth += 1;
                if depth > syntax_depth {
                    return Err(error(ec::EXP_LIMIT, None));
                }
                index += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(index);
                }
                index += 1;
            }
            _ => index += 1,
        }
    }
    Err(error(ec::EXP_SYNTAX, None))
}

/// Returns the physical line ending or EOF after a line comment.
pub(super) fn line_comment_end(
    bytes: &[u8],
    start: usize,
    step: &mut impl FnMut() -> Result<(), E>,
) -> Result<usize, E> {
    let mut index = start;
    while index < bytes.len() && !matches!(bytes[index], b'\r' | b'\n') {
        step()?;
        index += 1;
    }
    Ok(index)
}

/// Returns the first byte after a complete block comment.
pub(super) fn block_comment_end(
    bytes: &[u8],
    start: usize,
    step: &mut impl FnMut() -> Result<(), E>,
) -> Result<usize, E> {
    let mut index = start + 2;
    while index + 1 < bytes.len() {
        if &bytes[index..index + 2] == b"*/" {
            return Ok(index + 2);
        }
        step()?;
        index += 1;
    }
    Err(error(ec::EXP_SYNTAX, None))
}
