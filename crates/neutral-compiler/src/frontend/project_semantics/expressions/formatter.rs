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
// Bring the `neutral_core::allocation::RetainCapacity` definitions into this module’s scope.
use neutral_core::allocation::RetainCapacity;

use super::{ExpressionCompileFailure, compile_expression_project, quoted};

/// One canonical indentation level.
const INDENT: &str = "    ";
// Bring the `crate::frontend::expression_codes as codes` definitions into this module’s scope.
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
    // Compile the entire captured project before using the result.
    compile_expression_project(captured, cancel)?;
    // Use `captured` as the original captured source unit.
    let source = captured
        .sources()
        .iter()
        .find(|source| source.module_id() == module)
        .ok_or(ExpressionCompileFailure {
            code: codes::EXP_SYNTAX,
            location: None,
        })?;
    // Normalize the typed input under the remaining request controls.
    let formatted = normalize(
        source.bytes(),
        captured.limits().values().output_bytes,
        captured.expression_limits().syntax_depth,
        cancel,
    )?;
    // Use `captured` as the replay.
    let replay = captured
        .replay_with_source(module, &formatted, cancel.clone())
        .map_err(|error| failure(error.code()))?;
    // Formatting changes exact source identity; validate those bytes through normal capture/compilation.
    let checked =
        crate::capture_expression_project(replay).map_err(|error| failure(error.code()))?;
    // Compile the entire captured project before using the result.
    compile_expression_project(&checked, cancel)?;
    // Return the completed `formatted` to the caller.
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
    // Keep formatted output local until the whole result can be replayed and compiled.
    let mut output = Vec::new();
    // Use `source` as the byte buffer for this step.
    let bytes = source;
    // Initialize the current position in the input or table to `0` before inspection begins.
    let mut index = 0;
    // Delay horizontal whitespace until the next token determines whether it is needed.
    let mut pending_space = false;
    // Remember a physical line ending until output resumes at the next token.
    let mut pending_newline = false;
    // Track braces and lists independently of quoted or commented delimiters.
    let mut layout_depth = 0usize;
    // Use the shared lexical scanner’s checkpoints to observe formatter cancellation.
    let mut step = || check_cancel(cancel);
    // Continue the traversal while `index` is below `bytes.len()`.
    while index < bytes.len() {
        // Select the rule for the current form of `bytes[index]`.
        match bytes[index] {
            b' ' | b'\t' => {
                // Set `pending_space` from `true`.
                pending_space = true;
                // Advance `index` past the consumed input.
                index += 1;
            }
            b'\r' | b'\n' => {
                // Set `pending_newline` from `true`.
                pending_newline = true;
                // Check `bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n')` before
                // entering this path.
                if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
                    // Advance `index` past the consumed input.
                    index += 1;
                }
                index += 1;
            }
            _ => {
                // Save the start of this token or trivia before advancing over its bytes.
                let start = index;
                // Recognize a line comment before interpreting any of its contents as syntax.
                let line_comment = bytes[index..].starts_with(b"//");
                // Check `line_comment` before entering this path.
                if line_comment {
                    // Set `index` from `quoted::line_comment_end(bytes, index, &mut step)?`.
                    index = quoted::line_comment_end(bytes, index, &mut step)?;
                } else if bytes[index..].starts_with(b"/*") {
                    // Set `index` from `quoted::block_comment_end(bytes, index, &mut step)?`.
                    index = quoted::block_comment_end(bytes, index, &mut step)?;
                } else if bytes[index..].starts_with(b"$\"") {
                    index = quoted::string_end(bytes, index + 1, true, syntax_depth, &mut step)?;
                // Handle the case where `bytes[index]` equals `b'"'`.
                } else if bytes[index] == b'"' {
                    index = quoted::string_end(bytes, index, false, syntax_depth, &mut step)?;
                } else if matches!(bytes[index], b'{' | b'[' | b'}' | b']' | b',') {
                    // Advance `index` past the consumed input.
                    index += 1;
                } else {
                    // Preserve the exact run of bytes up to the next whitespace, comment, quote or
                    // layout delimiter.
                    while !token_boundary(bytes, index) {
                        // Check for cancellation at this point in the traversal.
                        check_cancel(cancel)?;
                        // Advance `index` past the consumed input.
                        index += 1;
                    }
                }
                // Quoted/comment chunks are opaque: embedded braces must not drive outer indentation.
                let token = &bytes[start..index];
                // Check `token == b"{" || token == b"["` before entering this path.
                if token == b"{" || token == b"[" {
                    emit_pending(
                        &mut output,
                        pending_space,
                        pending_newline,
                        layout_depth,
                        limit,
                        cancel,
                    )?;
                    // Check `!output.is_empty() && !output.ends_with(b"\n") && output.last() !=
                    // Some(&b' ')` before entering this path.
                    if !output.is_empty()
                        && !output.ends_with(b"\n")
                        && output.last() != Some(&b' ')
                    {
                        // Write the bytes through the checked output boundary.
                        append(&mut output, b" ", limit, cancel)?;
                    }
                    append(&mut output, token, limit, cancel)?;
                    // Enter one additional level of nesting.
                    layout_depth += 1;
                    // Write the bytes through the checked output boundary.
                    append(&mut output, b"\n", limit, cancel)?;
                } else if token == b"}" || token == b"]" {
                    // Keep the remaining allowance at zero once its limit has been reached.
                    layout_depth = layout_depth.saturating_sub(1);
                    // Check `!output.is_empty() && !output.ends_with(b"\n")` before entering this
                    // path.
                    if !output.is_empty() && !output.ends_with(b"\n") {
                        // Write the bytes through the checked output boundary.
                        append(&mut output, b"\n", limit, cancel)?;
                    }
                    // Emit indentation for the current number of open layout groups.
                    append_indent(&mut output, layout_depth, limit, cancel)?;
                    // Write the bytes through the checked output boundary.
                    append(&mut output, token, limit, cancel)?;
                } else if token == b"," && layout_depth > 0 {
                    // Check `output.ends_with(b"\n")` before entering this path.
                    if output.ends_with(b"\n") {
                        // Emit indentation for the current number of open layout groups.
                        append_indent(&mut output, layout_depth, limit, cancel)?;
                    }
                    // Write the bytes through the checked output boundary.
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
                    // Separate `else` from a preceding branch close even when the source omitted
                    // the space.
                    if output.last() == Some(&b'}') && token == b"else" {
                        // Write the bytes through the checked output boundary.
                        append(&mut output, b" ", limit, cancel)?;
                    }
                    append(&mut output, token, limit, cancel)?;
                    // A following delimiter must stay outside the line comment.
                    if line_comment {
                        // Write the bytes through the checked output boundary.
                        append(&mut output, b"\n", limit, cancel)?;
                    }
                }
                // Set `pending_space` from `false`.
                pending_space = false;
                // Set `pending_newline` from `false`.
                pending_newline = false;
            }
        }
    }
    // Continue the traversal while `output.last()` equals `Some(&b'\n')`.
    while output.last() == Some(&b'\n') {
        // Remove the last entry from `output`.
        output.pop();
    }
    // Write the bytes through the checked output boundary.
    append(&mut output, b"\n", limit, cancel)?;
    // Return the completed `output` to the caller.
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
    // Check `output.ends_with(b"\n")` before entering this path.
    if output.ends_with(b"\n") {
        // Emit indentation for the current number of open layout groups.
        append_indent(output, depth, limit, cancel)?;
        return Ok(());
    }
    // Check `!output.is_empty() && !output.ends_with(b"\n")` before entering this path.
    if !output.is_empty() && !output.ends_with(b"\n") {
        // Check `newline` before entering this path.
        if newline {
            // Write the bytes through the checked output boundary.
            append(output, b"\n", limit, cancel)?;
            // Emit indentation for the current number of open layout groups.
            append_indent(output, depth, limit, cancel)?;
        } else if space && output.last() != Some(&b' ') {
            // Write the bytes through the checked output boundary.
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
    // Visit each `_` from `0..depth` in its existing order.
    for _ in 0..depth {
        // Write the bytes through the checked output boundary.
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
    // Reject the input when `cancel` is cancelled.
    if cancel.is_cancelled() {
        // Return the corresponding diagnostic because cancellation interrupted the request.
        return Err(failure(codes::EXP_CANCELLED));
    }
    // Check the final byte length before reserving or appending any output.
    let new_len = output
        .len()
        .checked_add(bytes.len())
        .filter(|n| *n as u64 <= limit)
        .ok_or_else(|| failure(codes::EXP_LIMIT))?;
    output
        .try_retain(new_len - output.len())
        .map_err(|_| failure(codes::EXP_LIMIT))?;
    // Append the selected entries to `output` in their existing order.
    output.extend_from_slice(bytes);
    Ok(())
}

/// Returns the request cancellation failure when the cooperative signal is set.
fn check_cancel(cancel: &CancellationToken) -> Result<(), ExpressionCompileFailure> {
    // Handle the case where `cancel` is cancelled.
    if cancel.is_cancelled() {
        // Return the corresponding diagnostic because cancellation interrupted the request.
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
