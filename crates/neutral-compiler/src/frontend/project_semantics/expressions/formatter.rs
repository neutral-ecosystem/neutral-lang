// SPDX-License-Identifier: Apache-2.0

//! Bounded source formatting for the current expression project grammar.
//!
//! Formats one module from a complete captured project after ordinary compilation
//! accepts that project. A bounded lexical scan changes whitespace/indentation
//! around braces, lists and separators while preserving comment and quoted/
//! interpolated chunks. It does not render normalized IR back into source or
//! replace user spelling with evaluated values.
//!
//! Returned bytes are replayed into a new exact capture and compiled again before
//! publication, catching formatting that breaks grammar or project validity. This
//! validates the rewritten capture; it is not an independent logical-equivalence
//! proof. No files are written here; the host owns replacement. Output growth is
//! fallible, bounded by the capture ceiling and cancellation-aware.

use crate::{CancellationToken, CapturedExpressionProject};
use neutral_core::allocation::RetainCapacity;

use super::{ExpressionCompileFailure, compile_expression_project, quoted};

/// One canonical indentation level.
const INDENT: &str = "    ";
use crate::frontend::expression_codes as codes;

/// Validates the complete captured project, then formats exactly one requested module.
///
/// # Errors
/// Returns the compiler's safe failure when validation, cancellation, module selection,
/// allocation, or the captured output ceiling prevents a complete formatted result.
///
/// Whitespace outside comments and quoted strings is normalized without rewriting tokens.
pub fn format_expression_source(
    captured: &CapturedExpressionProject,
    module: &str,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, ExpressionCompileFailure> {
    compile_expression_project(captured, cancel)?;
    let source = captured
        .sources()
        .iter()
        .find(|source| source.module_id() == module)
        .ok_or(ExpressionCompileFailure {
            code: codes::EXP_SYNTAX,
            location: None,
        })?;
    let formatted = normalize(
        source.bytes(),
        captured.limits().values().output_bytes,
        captured.expression_limits().syntax_depth,
        cancel,
    )?;
    let replay = captured
        .replay_with_source(module, &formatted, cancel.clone())
        .map_err(|error| failure(error.code()))?;
    // Formatting changes exact source identity; validate those bytes through normal capture/compilation.
    let checked =
        crate::capture_expression_project(replay).map_err(|error| failure(error.code()))?;
    compile_expression_project(&checked, cancel)?;
    Ok(formatted)
}

/// Renders braces and list delimiters while preserving comments and quoted spellings.
#[allow(clippy::too_many_lines)] // Lexical boundaries and output publication share one bounded scan.
fn normalize(
    source: &[u8],
    limit: u64,
    syntax_depth: u64,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, ExpressionCompileFailure> {
    let mut output = Vec::new();
    let bytes = source;
    let mut index = 0;
    let mut pending_space = false;
    let mut pending_newline = false;
    let mut layout_depth = 0usize;
    let mut step = || check_cancel(cancel);
    while index < bytes.len() {
        match bytes[index] {
            b' ' | b'\t' => {
                pending_space = true;
                index += 1;
            }
            b'\r' | b'\n' => {
                pending_newline = true;
                if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
                    index += 1;
                }
                index += 1;
            }
            _ => {
                let start = index;
                let line_comment = bytes[index..].starts_with(b"//");
                if line_comment {
                    index = quoted::line_comment_end(bytes, index, &mut step)?;
                } else if bytes[index..].starts_with(b"/*") {
                    index = quoted::block_comment_end(bytes, index, &mut step)?;
                } else if bytes[index..].starts_with(b"$\"") {
                    index = quoted::string_end(bytes, index + 1, true, syntax_depth, &mut step)?;
                } else if bytes[index] == b'"' {
                    index = quoted::string_end(bytes, index, false, syntax_depth, &mut step)?;
                } else if matches!(bytes[index], b'{' | b'[' | b'}' | b']' | b',') {
                    index += 1;
                } else {
                    while !token_boundary(bytes, index) {
                        check_cancel(cancel)?;
                        index += 1;
                    }
                }
                // Quoted/comment chunks are opaque: embedded braces must not drive outer indentation.
                let token = &bytes[start..index];
                if token == b"{" || token == b"[" {
                    emit_pending(
                        &mut output,
                        pending_space,
                        pending_newline,
                        layout_depth,
                        limit,
                        cancel,
                    )?;
                    if !output.is_empty()
                        && !output.ends_with(b"\n")
                        && output.last() != Some(&b' ')
                    {
                        append(&mut output, b" ", limit, cancel)?;
                    }
                    append(&mut output, token, limit, cancel)?;
                    layout_depth += 1;
                    append(&mut output, b"\n", limit, cancel)?;
                } else if token == b"}" || token == b"]" {
                    layout_depth = layout_depth.saturating_sub(1);
                    if !output.is_empty() && !output.ends_with(b"\n") {
                        append(&mut output, b"\n", limit, cancel)?;
                    }
                    append_indent(&mut output, layout_depth, limit, cancel)?;
                    append(&mut output, token, limit, cancel)?;
                } else if token == b"," && layout_depth > 0 {
                    if output.ends_with(b"\n") {
                        append_indent(&mut output, layout_depth, limit, cancel)?;
                    }
                    append(&mut output, b",\n", limit, cancel)?;
                } else {
                    emit_pending(
                        &mut output,
                        pending_space,
                        pending_newline,
                        layout_depth,
                        limit,
                        cancel,
                    )?;
                    if output.last() == Some(&b'}') && token == b"else" {
                        append(&mut output, b" ", limit, cancel)?;
                    }
                    append(&mut output, token, limit, cancel)?;
                    // A following delimiter must stay outside the line comment.
                    if line_comment {
                        append(&mut output, b"\n", limit, cancel)?;
                    }
                }
                pending_space = false;
                pending_newline = false;
            }
        }
    }
    while output.last() == Some(&b'\n') {
        output.pop();
    }
    append(&mut output, b"\n", limit, cancel)?;
    Ok(output)
}

/// Emits retained whitespace between lexical tokens, with the active indentation.
fn emit_pending(
    output: &mut Vec<u8>,
    space: bool,
    newline: bool,
    depth: usize,
    limit: u64,
    cancel: &CancellationToken,
) -> Result<(), ExpressionCompileFailure> {
    if output.ends_with(b"\n") {
        append_indent(output, depth, limit, cancel)?;
        return Ok(());
    }
    if !output.is_empty() && !output.ends_with(b"\n") {
        if newline {
            append(output, b"\n", limit, cancel)?;
            append_indent(output, depth, limit, cancel)?;
        } else if space && output.last() != Some(&b' ') {
            append(output, b" ", limit, cancel)?;
        }
    }
    Ok(())
}

/// Identifies lexical boundaries the formatter must keep as separate chunks.
fn token_boundary(bytes: &[u8], index: usize) -> bool {
    index >= bytes.len()
        || matches!(
            bytes[index],
            b' ' | b'\t' | b'\r' | b'\n' | b'{' | b'}' | b'[' | b']' | b',' | b'"'
        )
        || (bytes[index] == b'/'
            && bytes
                .get(index + 1)
                .is_some_and(|b| matches!(b, b'/' | b'*')))
        || (bytes[index] == b'$' && bytes.get(index + 1) == Some(&b'"'))
}

/// Appends one four-space indentation level per open brace or list.
fn append_indent(
    output: &mut Vec<u8>,
    depth: usize,
    limit: u64,
    cancel: &CancellationToken,
) -> Result<(), ExpressionCompileFailure> {
    for _ in 0..depth {
        append(output, INDENT.as_bytes(), limit, cancel)?;
    }
    Ok(())
}

/// Grows output fallibly after checking cancellation and the captured byte ceiling.
fn append(
    output: &mut Vec<u8>,
    bytes: &[u8],
    limit: u64,
    cancel: &CancellationToken,
) -> Result<(), ExpressionCompileFailure> {
    if cancel.is_cancelled() {
        return Err(failure(codes::EXP_CANCELLED));
    }
    let new_len = output
        .len()
        .checked_add(bytes.len())
        .filter(|n| *n as u64 <= limit)
        .ok_or_else(|| failure(codes::EXP_LIMIT))?;
    output
        .try_retain(new_len - output.len())
        .map_err(|_| failure(codes::EXP_LIMIT))?;
    output.extend_from_slice(bytes);
    Ok(())
}

/// Returns the request cancellation failure when the cooperative signal is set.
fn check_cancel(cancel: &CancellationToken) -> Result<(), ExpressionCompileFailure> {
    if cancel.is_cancelled() {
        Err(failure(codes::EXP_CANCELLED))
    } else {
        Ok(())
    }
}

/// Creates a location-free safe formatter failure.
fn failure(code: &'static str) -> ExpressionCompileFailure {
    ExpressionCompileFailure {
        code,
        location: None,
    }
}
