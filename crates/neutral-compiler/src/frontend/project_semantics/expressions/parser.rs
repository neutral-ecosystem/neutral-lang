// SPDX-License-Identifier: Apache-2.0

//! Contextual expression lexing and source declaration retention.
//!
//! Tokens borrow the captured source and keep original-byte ranges. String decoding
//! and owned syntax retention use the request's fallible allocation/work budget.
//! This module recognizes syntax only: symbol visibility, all-branch typing and
//! template hygiene belong to resolution, not to lexical acceptance.
//!
//! Lexemes borrow exact spelling, including quoted escapes, and keep spans relative
//! to the original captured unit. Leading signs are expression operators; exponent
//! signs stay inside numeric tokens. Interpolated strings are scanned as nested
//! lexical groups before their inserted expressions are resolved and typed.
//!
//! Physical newlines delimit declarations only outside grouped syntax, with matrix
//! continuation clauses attached to their application. Headers are recognized for
//! placement but their meaning is checked at capture/graph boundaries. Record and
//! variant declarations reuse the shared nominal parser, rebasing slice-relative
//! token spans to original source coordinates. Other initializers/templates/matrices
//! remain unevaluated syntax until the complete project namespace is registered.
//!
//! Group/member helpers preserve source order and borrowed slices rather than
//! sorting or creating semantic values. Callers charge aggregate scans/copies;
//! syntax acceptance cannot establish visibility, typing or finite expansion
//! cardinality. Cache retention snapshots this same original syntax.

use super::{
    Budget, ByteSpan, E, ExactNumber, Expression, ParameterPhase, Root, SourceLocation, State,
    Token, TokenKind, TryClone, TypeExpr, alloc, composition_error, copy_slice, error,
    expression_profile, grow, is_protected_name, is_snake_name, is_upper_name, lexer,
    parse_complete_type_fallible, symbol, text,
};
// Bring the `crate::frontend::expression_codes as ec` definitions into this module’s scope.
use crate::frontend::expression_codes as ec;
// Bring the `crate::language` definitions into this module’s scope.
use crate::language::{graph_names, names};

/// Original source spelling and span; decoding happens only at the typed literal boundary.
#[derive(Clone, Copy)]
pub(super) struct Lex<'a> {
    /// Borrowed exact source spelling, including string escapes.
    pub spelling: &'a str,
    /// Original captured half-open byte range.
    pub span: ByteSpan,
}
impl neutral_core::allocation::TryClone for Lex<'_> {
    /// Copies a borrowed nonallocating token.
    fn try_clone(&self) -> Result<Self, neutral_core::allocation::AllocationError> {
        Ok(*self)
    }
}

/// One initializer and optional immutable axis substitution frame.
pub(super) struct BindingSyntax<'a> {
    /// Original initializer tokens; empty only for explicit inputs or expanded cached bodies.
    pub tokens: Vec<Lex<'a>>,
    /// Explicit external-input declaration, without initializer.
    pub input: bool,
    /// Original axis names with already resolved tuple values.
    pub axes: Vec<(&'a str, Expression)>,
}
/// Parameter syntax retains definition scope and explicit source defaults.
pub(super) struct ParameterSyntax<'a> {
    /// Semantic named argument spelling.
    pub name: &'a str,
    /// Explicit static/deferred contract.
    pub phase: ParameterPhase,
    /// Definition-scoped original type syntax.
    pub ty: TypeExpr,
    /// Original default tokens, empty when no default exists.
    pub default: Vec<Lex<'a>>,
    /// Original complete parameter occurrence.
    pub location: SourceLocation,
}
/// Source definitions are separate from exported normalized template contracts.
pub(super) struct TemplateSyntax<'a> {
    /// Stable definition owner, visibility, type and original occurrence.
    pub root: Root,
    /// Parameters in declared order, before substitution.
    pub parameters: Vec<ParameterSyntax<'a>>,
    /// Original expression body, never executable vocabulary text.
    pub body: Vec<Lex<'a>>,
}
/// A finite matrix retains original source axes and optional shape decisions.
pub(super) struct MatrixSyntax<'a> {
    /// Original application owner and occurrence; no synthetic matrix binding is published.
    pub root: Root,
    /// Original qualified template name.
    pub template: Vec<Lex<'a>>,
    /// Caller-scoped named application expressions.
    pub arguments: Vec<Lex<'a>>,
    /// Axes in source order; positions determine generated names.
    pub axes: Vec<(&'a str, Vec<Lex<'a>>)>,
    /// Optional original static Boolean filter.
    pub filter: Vec<Lex<'a>>,
    /// Optional original complete exclusion tuples.
    pub exclusions: Vec<Lex<'a>>,
}

/// Tokenizes expression syntax into borrowed spellings with original byte spans.
///
/// `offset` locates this slice inside the captured source. Newlines remain tokens
/// until declaration parsing has balanced groups; comments never become tokens.
/// Names and operator spelling are recognized here, before typed resolution.
///
/// # Errors
/// Rejects malformed UTF-8, numbers, strings, interpolation, unknown punctuation,
/// allocation failure, exhausted caller budgets, or cancellation.
#[allow(clippy::too_many_lines)] // One contextual byte dispatch keeps cursor and depth accounting explicit.
pub(super) fn lex<'a>(
    bytes: &'a [u8],
    offset: usize,
    state: &mut Budget<'_>,
) -> Result<Vec<Lex<'a>>, E> {
    // Use the result of `map_err` for `source` and propagate any error.
    let source = std::str::from_utf8(bytes).map_err(|_| error(ec::EXP_SYNTAX, None))?;
    // Use `state.expression.syntax_depth` as the syntax depth.
    let syntax_depth = state.expression.syntax_depth;
    // Charge the complete slice once, including skipped whitespace and comments.
    state.charge(bytes.len() as u64)?;
    // Accumulate the result locally before handing it to the caller.
    let mut result = Vec::new();
    // Start scanning at the first byte or token in the supplied range.
    let mut i = 0;
    // Continue the traversal while `i` is below `bytes.len()`.
    while i < bytes.len() {
        // Debit traversal work and observe cancellation before continuing.
        state.charge(1)?;
        // Save the first byte or token so the resulting occurrence can retain its original range.
        let start = i;
        // Select the rule for the current form of `bytes[i]`.
        match bytes[i] {
            b' ' | b'\t' => {
                // Advance `i` past the consumed input.
                i += 1;
                continue;
            }
            b'\r' | b'\n' => {
                i += 1;
                // Check `bytes[start] == b'\r' && bytes.get(i) == Some(&b'\n')` before entering
                // this path.
                if bytes[start] == b'\r' && bytes.get(i) == Some(&b'\n') {
                    // Advance `i` past the consumed input.
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                // Set `i` from `super::quoted::line_comment_end(bytes, i, &mut || Ok(()))?`.
                i = super::quoted::line_comment_end(bytes, i, &mut || Ok(()))?;
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                // Debit traversal work and observe cancellation before continuing.
                i = super::quoted::block_comment_end(bytes, i, &mut || state.charge(1))?;
                continue;
            }
            b'"' => {
                i = super::quoted::string_end(bytes, i, false, syntax_depth, &mut || {
                    // Debit traversal work and observe cancellation before continuing.
                    state.charge(1)
                })?;
            }
            b'$' if bytes.get(i + 1) == Some(&b'"') => {
                i = super::quoted::string_end(bytes, i + 1, true, syntax_depth, &mut || {
                    // Debit traversal work and observe cancellation before continuing.
                    state.charge(1)
                })?;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                // Advance `i` past the consumed input.
                i += 1;
                while bytes
                    .get(i)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    // Advance `i` past the consumed input.
                    i += 1;
                }
            }
            // Leading signs remain operators; only an exponent sign belongs to this token.
            b'0'..=b'9' => {
                // Advance `i` past the consumed input.
                i += 1;
                while bytes
                    .get(i)
                    .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'_' | b'.'))
                {
                    // Advance `i` past the consumed input.
                    i += 1;
                }
                // Check `bytes.get(i).is_some_and(|b| matches!(b, b'e' | b'E'))` before entering
                // this path.
                if bytes.get(i).is_some_and(|b| matches!(b, b'e' | b'E')) {
                    i += 1;
                    // Check `bytes.get(i).is_some_and(|b| matches!(b, b'+' | b'-'))` before
                    // entering this path.
                    if bytes.get(i).is_some_and(|b| matches!(b, b'+' | b'-')) {
                        // Advance `i` past the consumed input.
                        i += 1;
                    }
                    while bytes
                        .get(i)
                        .is_some_and(|b| b.is_ascii_digit() || *b == b'_')
                    {
                        // Advance `i` past the consumed input.
                        i += 1;
                    }
                }
                ExactNumber::from_source(
                    &source[start..i],
                    state.expression.coefficient_digits,
                    state.expression.absolute_scale,
                )
                .map_err(|e| {
                    error(
                        // Handle the case where `e` equals
                        // `neutral_ir::IrError::ExactNumberLimitExceeded`.
                        if e == neutral_ir::IrError::ExactNumberLimitExceeded {
                            ec::EXP_LIMIT
                        } else {
                            ec::EXP_SYNTAX
                        },
                        None,
                    )
                })?;
            }
            _ => {
                // Prefer a complete two-byte operator over its one-byte prefix.
                if i + 1 < bytes.len()
                    && matches!(
                        &bytes[i..i + 2],
                        b"::"
                            | b"->"
                            | b"=>"
                            | b"++"
                            | b"<="
                            | b">="
                            | b"=="
                            | b"!="
                            | b"&&"
                            | b"||"
                    )
                {
                    // Advance `i` past the consumed input.
                    i += 2;
                } else if b"{}[]():,?=<>!+-*/".contains(&bytes[i]) {
                    i += 1;
                } else {
                    // Return the corresponding diagnostic because the source does not match the
                    // expression grammar.
                    return Err(error(ec::EXP_SYNTAX, None));
                }
            }
        }
        // Create a checked byte range in the original source coordinate system.
        let span = ByteSpan::new((start + offset) as u64, (i + offset) as u64)
            .or(Err(error(ec::EXP_LIMIT, None)))?;
        state.retain::<Lex<'_>>(1)?;
        // Reserve space for the next entries before extending the collection.
        grow(&mut result, 1)?;
        // Append the constructed entry to `result`.
        result.push(Lex {
            spelling: &source[start..i],
            span,
        });
    }
    // Return the completed `result` to the caller.
    Ok(result)
}

/// Finds the closing brace of an interpolation while debiting parser work.
pub(super) fn interpolation_end(
    source: &str,
    start: usize,
    state: &mut Budget<'_>,
) -> Result<usize, E> {
    super::quoted::interpolation_end(
        source.as_bytes(),
        start,
        state.expression.syntax_depth,
        &mut || state.charge(1),
    )
}

/// Returns the next insertion's opening dollar and closing brace, skipping escapes.
pub(super) fn interpolation_next(
    source: &str,
    mut position: usize,
    state: &mut Budget<'_>,
) -> Result<Option<(usize, usize)>, E> {
    let bytes = source.as_bytes();
    while position + 1 < bytes.len() {
        state.charge(1)?;
        match (bytes[position], bytes[position + 1]) {
            (b'\\', _) => position += 2,
            (b'$', b'{') => {
                let end = interpolation_end(source, position + 2, state)?;
                return Ok(Some((position, end)));
            }
            _ => position += 1,
        }
    }
    Ok(None)
}

/// Decodes an ordinary literal using the shared source-string rules.
///
/// Interpolation removes its own extra escape before calling this helper. The
/// decoded bytes are charged separately from the borrowed original token text.
pub(super) fn string(raw: &str, state: &mut Budget<'_>) -> Result<String, E> {
    // Assemble the original source lexemes and their byte spans from the following inputs.
    let tokens = lexer::lex_bounded(
        raw.as_bytes(),
        usize::try_from(state.expression.retained_bytes).unwrap_or(usize::MAX),
        Some(state.cancel),
    )
    .map_err(|_| {
        error(
            // Handle the case where `state.cancel` is cancelled.
            if state.cancel.is_cancelled() {
                ec::EXP_CANCELLED
            } else {
                ec::EXP_SYNTAX
            },
            None,
        )
    })?
    .tokens;
    let Some(Token {
        kind: TokenKind::StringLiteral(value),
        ..
    }) = tokens.first()
    else {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, None));
    };
    state.bytes(value.value.len() as u64)?;
    alloc(text(&value.value))
}

/// Converts a source type using the shared historical type parser, with original spans.
pub(super) fn ty(tokens: &[Lex<'_>], source: &[u8]) -> Result<TypeExpr, E> {
    // Unpack the input into `Some(first)` before processing its components.
    let Some(first) = tokens.first() else {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, None));
    };
    // Compute the end for the current operation.
    let end = tokens.last().ok_or(error(ec::EXP_SYNTAX, None))?.span.end();
    // Compute the start from `first.span.start()`.
    let start = first.span.start();
    // Use the result of `or` for `range` and propagate any error.
    let range = usize::try_from(start).or(Err(error(ec::EXP_LIMIT, None)))?
        ..usize::try_from(end).or(Err(error(ec::EXP_LIMIT, None)))?;
    // Compute the original source lexemes and their byte spans from
    // `lexer::lex_bounded(&source[range], usize::MAX, None)`.
    let mut tokens = lexer::lex_bounded(&source[range], usize::MAX, None)
        .map_err(|_| error(ec::EXP_SYNTAX, None))?
        .tokens;
    // Keep only the entries of `tokens` that pass the predicate.
    tokens.retain(|t| !matches!(t.kind, TokenKind::EndOfFile | TokenKind::PhysicalLineEnd(_)));
    // Visit each `token` from `&mut tokens` in its existing order.
    for token in &mut tokens {
        // Create a checked byte range in the original source coordinate system.
        token.span = ByteSpan::new(token.span.start() + start, token.span.end() + start)
            .or(Err(error(ec::EXP_LIMIT, None)))?;
    }
    // Parse the entire type range under the fallible frontend contract.
    alloc(parse_complete_type_fallible(&tokens))?.ok_or_else(|| error(ec::EXP_SYNTAX, None))
}

/// Reads exactly one local or import-qualified source name.
pub(super) fn name<'a>(
    tokens: &[Lex<'a>],
    cursor: &mut usize,
) -> Result<(Option<&'a str>, &'a str, ByteSpan), E> {
    // Use `tokens` as the first.
    let first = tokens
        .get(*cursor)
        .ok_or_else(|| error(ec::EXP_SYNTAX, None))?;
    // Reject this case because the source does not match the expression grammar.
    if !identifier(first.spelling) {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, None));
    }
    *cursor += 1;
    // Check `tokens.get(*cursor).is_some_and(|t| t.spelling == "::")` before entering this path.
    if tokens.get(*cursor).is_some_and(|t| t.spelling == "::") {
        *cursor += 1;
        // Derive `second` by calling `tokens` before passing the result onward.
        let second = tokens
            .get(*cursor)
            .ok_or_else(|| error(ec::EXP_SYNTAX, None))?;
        // Reject this case because the source does not match the expression grammar.
        if !identifier(second.spelling) {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, None));
        }
        *cursor += 1;
        Ok((Some(first.spelling), second.spelling, second.span))
    } else {
        Ok((None, first.spelling, first.span))
    }
}
/// Recognizes inert ASCII name tokens before context-specific spelling validation.
pub(super) fn identifier(s: &str) -> bool {
    s.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
/// Consumes one required contextual punctuation or keyword.
pub(super) fn expect(tokens: &[Lex<'_>], cursor: &mut usize, spelling: &str) -> Result<(), E> {
    // Reject the input when `tokens.get(*cursor).is_none_or(|t| t.spelling` differs from
    // `spelling)`.
    if tokens.get(*cursor).is_none_or(|t| t.spelling != spelling) {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, None));
    }
    *cursor += 1;
    Ok(())
}
/// Borrows one balanced group and advances the caller past its closing delimiter.
///
/// Repeated matching delimiters increase depth; neither this helper nor `split`
/// resolves names or evaluates the expressions inside a group.
pub(super) fn group<'t, 'a>(
    tokens: &'t [Lex<'a>],
    cursor: &mut usize,
    open: &str,
    close: &str,
) -> Result<&'t [Lex<'a>], E> {
    // Return the interior slice while advancing past its closer; callers can reject trailing tokens.
    expect(tokens, cursor, open)?;
    // Compute the start from `*cursor`.
    let start = *cursor;
    // Account for the opening delimiter already consumed by the caller.
    let mut depth = 1;
    // Continue the traversal while `*cursor` is below `tokens.len()`.
    while *cursor < tokens.len() {
        // Compute the spelling from `tokens[*cursor].spelling`.
        let spelling = tokens[*cursor].spelling;
        // Handle the case where `spelling` equals `open`.
        if spelling == open {
            // Enter one additional level of nesting.
            depth += 1;
        }
        // Handle the case where `spelling` equals `close`.
        if spelling == close {
            // Leave the innermost open group.
            depth -= 1;
        }
        // Handle the case where `depth` equals `0`.
        if depth == 0 {
            // Compute the end from `*cursor`.
            let end = *cursor;
            *cursor += 1;
            return Ok(&tokens[start..end]);
        }
        *cursor += 1;
    }
    // Return the corresponding diagnostic because the source does not match the expression grammar.
    Err(error(ec::EXP_SYNTAX, None))
}
/// Splits top-level comma members without changing source evaluation order.
/// Returned slices borrow source lexemes. Surrounding callers own work/storage
/// accounting; this helper checks grouping/separators but does not type members.
pub(super) fn split<'t, 'a>(tokens: &'t [Lex<'a>]) -> Result<Vec<&'t [Lex<'a>]>, E> {
    // Accumulate the result locally before handing it to the caller.
    let mut result = Vec::new();
    // Initialize the start to `0` before inspection begins.
    let mut start = 0;
    // Initialize the active nesting depth to `0` before inspection begins.
    let mut depth = 0;
    // Visit each `(i, t)` from `tokens.iter().enumerate()` in its existing order.
    for (i, t) in tokens.iter().enumerate() {
        // Select the rule for the current form of `t.spelling`.
        match t.spelling {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                // Reject the input when `depth` equals `0`.
                if depth == 0 {
                    // Return the corresponding diagnostic because the source does not match the
                    // expression grammar.
                    return Err(error(ec::EXP_SYNTAX, None));
                }
                // Leave the innermost open group.
                depth -= 1;
            }
            _ => {}
        }
        // Check `depth == 0 && t.spelling == ","` before entering this path.
        if depth == 0 && t.spelling == "," {
            // Reject the input when `start` equals `i`.
            if start == i {
                // Return the corresponding diagnostic because the source does not match the
                // expression grammar.
                return Err(error(ec::EXP_SYNTAX, None));
            }
            // Reserve space for the next entries before extending the collection.
            grow(&mut result, 1)?;
            // Append the constructed entry to `result`.
            result.push(&tokens[start..i]);
            // Set `start` from `i + 1`.
            start = i + 1;
        }
    }
    // Reject the input when `depth` differs from `0`.
    if depth != 0 {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, None));
    }
    // Handle the case where `start` is below `tokens.len()`.
    if start < tokens.len() {
        // Reserve space for the next entries before extending the collection.
        grow(&mut result, 1)?;
        // Append the constructed entry to `result`.
        result.push(&tokens[start..]);
    }
    // Return the completed `result` to the caller.
    Ok(result)
}

/// Retains every original declaration before name resolution or evaluation.
///
/// A physical newline completes a statement only outside balanced groups.
/// Matrix continuation clauses belong to their preceding expansion. A final
/// statement without a line ending follows the same declaration checks.
///
/// # Errors
/// Rejects misplaced headers, mismatched groups, malformed declarations and
/// exhausted request-local work, storage or cancellation controls.
pub(super) fn parse_source<'a>(
    source: &'a crate::CapturedProjectSource,
    state: &mut State<'a, '_>,
) -> Result<(), E> {
    // Use the result of `lex` for `tokens` and propagate any error.
    let tokens = lex(source.bytes(), 0, &mut state.budget)?;
    // Look at the first non-newline token to decide whether a statement continues.
    let mut remaining = tokens.iter().peekable();
    // Collect one statement without physical newline tokens while preserving each token’s byte
    // span.
    let mut statement: Vec<Lex<'_>> = Vec::new();
    // Initialize the active nesting depth to `0_u64` before inspection begins.
    let mut depth = 0_u64;
    // Allow header directives only until the first body declaration is processed.
    let mut headers_done = false;
    // Use the token when `remaining.next()` supplies it.
    while let Some(token) = remaining.next() {
        // Check `token.spelling.starts_with(['\n', '\r'])` before entering this path.
        if token.spelling.starts_with(['\n', '\r']) {
            // Look ahead once per run of line endings, including empty lines before matrix clauses.
            while remaining
                .next_if(|t| t.spelling.starts_with(['\n', '\r']))
                .is_some()
            {
                // Debit traversal work and observe cancellation before continuing.
                state.budget.charge(0)?;
            }
            // Recognize both private and public matrix declarations before allowing clause
            // continuation.
            let is_matrix = matches!(
                statement.as_slice(),
                [
                    Lex {
                        spelling: "expand",
                        ..
                    },
                    ..
                ] | [
                    Lex {
                        spelling: "public",
                        ..
                    },
                    Lex {
                        spelling: "expand",
                        ..
                    },
                    ..
                ]
            );
            // Attach a following matrix clause to its preceding expansion across physical lines.
            let continuation = is_matrix
                && remaining
                    .peek()
                    .is_some_and(|t| matches!(t.spelling, "for" | "where" | "exclude"));
            // Check `depth == 0 && !statement.is_empty() && !continuation` before entering this
            // path.
            if depth == 0 && !statement.is_empty() && !continuation {
                // Classify the statement before committing it to the declaration stream.
                let header = is_header_keyword(statement[0].spelling);
                // Reject this case because the source does not match the expression grammar.
                if header && headers_done {
                    // Return the corresponding diagnostic because the source does not match the
                    // expression grammar.
                    return Err(error(ec::EXP_SYNTAX, None));
                }
                // Close the header section permanently when the first body declaration appears.
                headers_done |= !header;
                declaration(source, &statement, state)?;
                // Release the completed statement’s lexemes while keeping capacity for the next
                // statement.
                statement.clear();
            }
            continue;
        }
        // Select the rule for the current form of `token.spelling`.
        match token.spelling {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                // Set `depth` from `depth`.
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| error(ec::EXP_SYNTAX, None))?;
            }
            _ => {}
        }
        // Reject the input when `depth` exceeds `state.budget.expression.syntax_depth`.
        if depth > state.budget.expression.syntax_depth {
            // Return the corresponding diagnostic because an expression resource allowance has been
            // exhausted.
            return Err(error(ec::EXP_LIMIT, None));
        }
        // Reserve space for the next entries before extending the collection.
        grow(&mut statement, 1)?;
        // Append the constructed entry to `statement`.
        statement.push(*token);
    }
    // Reject the input when `depth` differs from `0`.
    if depth != 0 {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, None));
    }
    // EOF is also a statement boundary; a final newline is not required.
    if !statement.is_empty() {
        // Reject this case because the source does not match the expression grammar.
        if headers_done && is_header_keyword(statement[0].spelling) {
            // Return the corresponding diagnostic because the source does not match the expression
            // grammar.
            return Err(error(ec::EXP_SYNTAX, None));
        }
        declaration(source, &statement, state)?;
    }
    Ok(())
}

/// Headers belong to the capture/import prefix and cannot reopen after ordinary declarations.
fn is_header_keyword(spelling: &str) -> bool {
    matches!(
        spelling,
        names::NEU | names::MODULE | names::USE | graph_names::IMPORT
    )
}

/// Retains one complete source declaration without evaluating its initializer.
fn declaration<'a>(
    source: &'a crate::CapturedProjectSource,
    tokens: &[Lex<'a>],
    state: &mut State<'a, '_>,
) -> Result<(), E> {
    // Check `is_header_keyword(tokens[0].spelling)` before entering this path.
    if is_header_keyword(tokens[0].spelling) {
        return Ok(());
    }
    // Read visibility before interpreting the declaration’s kind and signature.
    let public = tokens[0].spelling == "public";
    // Skip the visibility modifier when locating the declaration’s first grammar token.
    let start = usize::from(public);
    // Associate the original source identity with the checked byte range.
    let location = SourceLocation::new(
        source.digest(),
        ByteSpan::new(
            tokens[0].span.start(),
            tokens.last().ok_or(error(ec::EXP_SYNTAX, None))?.span.end(),
        )
        .or(Err(error(ec::EXP_LIMIT, None)))?,
    );
    // Check `matches!(` before entering this path.
    if matches!(
        tokens.get(start).map(|t| t.spelling),
        Some("record" | "variant")
    ) {
        // Assemble the old from the following inputs.
        let mut old = lexer::lex_bounded(
            &source.bytes()[usize::try_from(location.span().start())
                .or(Err(error(ec::EXP_LIMIT, Some(location))))?
                ..usize::try_from(location.span().end())
                    .or(Err(error(ec::EXP_LIMIT, Some(location))))?],
            usize::try_from(state.budget.expression.retained_bytes).unwrap_or(usize::MAX),
            Some(state.budget.cancel),
        )
        .map_err(|_| error(ec::EXP_SYNTAX, Some(location)))?
        .tokens;
        // Keep only the entries of `old` that pass the predicate.
        old.retain(|t| !matches!(t.kind, TokenKind::EndOfFile | TokenKind::PhysicalLineEnd(_)));
        // Visit each `t` from `&mut old` in its existing order.
        for t in &mut old {
            // Shared lexing saw a declaration slice; locations must still address the complete captured unit.
            t.span = ByteSpan::new(
                t.span.start() + location.span().start(),
                t.span.end() + location.span().start(),
            )
            .or(Err(error(ec::EXP_LIMIT, Some(location))))?;
        }
        // Assemble the root from the following inputs.
        let root = super::super::nominal::syntax::parse_declaration(
            source,
            &old,
            state.captured.composition_limits(),
        )
        .map_err(composition_error)?;
        // Register the declaration before later name and type lookups.
        state.insert_root(root)?;
        return Ok(());
    }
    // Handle the case where `tokens.get(start).is_some_and(|t| t.spelling` equals `"template")`.
    if tokens.get(start).is_some_and(|t| t.spelling == "template") {
        return template(source, tokens, start, public, location, state);
    }
    // Handle the case where `tokens.get(start).is_some_and(|t| t.spelling` equals `"expand")`.
    if tokens.get(start).is_some_and(|t| t.spelling == "expand") {
        return matrix(source, tokens, start, public, location, state);
    }
    // Compute the input for the current operation.
    let input = tokens.get(start).is_some_and(|t| t.spelling == "input");
    // Compute the begin from `start + usize::from(input)`.
    let begin = start + usize::from(input);
    // Choose the value for `end` when `input` is true.
    let end = if input {
        tokens.len()
    } else {
        tokens
            .iter()
            .position(|t| t.spelling == "=")
            .ok_or_else(|| error(ec::EXP_SYNTAX, Some(location)))?
    };
    // Reject the input when `end` is at most `begin + 1`.
    if end <= begin + 1 {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, Some(location)));
    }
    // Compute the name from `tokens[end - 1].spelling`.
    let name = tokens[end - 1].spelling;
    // Reject this case because the source does not match the expression grammar.
    if !expression_profile::is_binding_name(name) || is_protected_name(name) {
        // Return the corresponding diagnostic because the source does not match the expression
        // grammar.
        return Err(error(ec::EXP_SYNTAX, Some(location)));
    }
    // Assemble the root from the following inputs.
    let root = Root {
        owner: symbol(source.module_id(), name)?,
        public,
        location,
        ty: Some(ty(&tokens[begin..end - 1], source.bytes())?),
        fields: Vec::new(),
        tokens: Vec::new(),
        variant: false,
    };
    // Copy the owned data through the fallible allocation interface.
    let owner = alloc(root.owner.try_clone())?;
    // Register the declaration before later name and type lookups.
    state.insert_root(root)?;
    // Assemble the source syntax before semantic validation from the following inputs.
    let syntax = BindingSyntax {
        tokens: if input {
            Vec::new()
        } else {
            // Make a fallible copy of the selected slice before its borrow ends.
            alloc(copy_slice(&tokens[end + 1..]))?
        },
        input,
        axes: Vec::new(),
    };
    alloc(state.bindings.insert(owner, syntax))?;
    Ok(())
}
/// Retains a template signature, ordered parameter defaults and unevaluated body.
///
/// Required parameters cannot follow defaults, and names must be unique before
/// any caller arguments or expansion tuples can be considered.
fn template<'a>(
    source: &'a crate::CapturedProjectSource,
    tokens: &[Lex<'a>],
    start: usize,
    public: bool,
    location: SourceLocation,
    state: &mut State<'a, '_>,
) -> Result<(), E> {
    // Use `tokens` as the name.
    let name = tokens
        .get(start + 1)
        .ok_or_else(|| error(ec::TPL_SYNTAX, Some(location)))?
        .spelling;
    // Reject this case because the template or generated declaration name is unavailable.
    if !is_upper_name(name) || is_protected_name(name) {
        // Return the corresponding diagnostic because the template or generated declaration name is
        // unavailable.
        return Err(error(ec::TPL_NAME, Some(location)));
    }
    // Compute the position of the next unconsumed token from `start + 2`.
    let mut cursor = start + 2;
    // Borrow the contents of the balanced delimiter group.
    let members = group(tokens, &mut cursor, "(", ")")?;
    // Initialize `parameters` as an empty collection.
    let mut parameters = Vec::new();
    // Preserve declaration order so a later required parameter cannot silently shift arguments.
    let mut default_seen = false;
    // Visit each `member` from `split(members)?` in its existing order.
    for member in split(members)? {
        // Derive `phase` based on the variant of `member.first().map(|t| t.spelling)`.
        let phase = match member.first().map(|t| t.spelling) {
            Some("static") => ParameterPhase::Static,
            Some("deferred") => ParameterPhase::Deferred,
            // Report that the template or matrix clause is malformed for the `_` case.
            _ => return Err(error(ec::TPL_SYNTAX, Some(location))),
        };
        // Use `member` as the end.
        let end = member
            .iter()
            .position(|t| t.spelling == "=")
            .unwrap_or(member.len());
        // Reject the input when `end` is below `3`.
        if end < 3 {
            // Return the corresponding diagnostic because the template or matrix clause is
            // malformed.
            return Err(error(ec::TPL_SYNTAX, Some(location)));
        }
        // Compute the name from `member[end - 1].spelling`.
        let name = member[end - 1].spelling;
        if !is_snake_name(name)
            || is_protected_name(name)
            || parameters
                .iter()
                .any(|p: &ParameterSyntax<'_>| p.name == name)
        {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, Some(location)));
        }
        // Reject this case because the template or generated declaration name is unavailable.
        if default_seen && end == member.len() {
            // Return the corresponding diagnostic because the template or generated declaration
            // name is unavailable.
            return Err(error(ec::TPL_NAME, Some(location)));
        }
        // Accumulate the current change in the default seen.
        default_seen |= end < member.len();
        // Reject the input when `parameters.len() as u64` is at least
        // `state.budget.expansion.parameters`.
        if parameters.len() as u64 >= state.budget.expansion.parameters {
            // Return the corresponding diagnostic because a finite-expansion allowance has been
            // exhausted.
            return Err(error(ec::TPL_LIMIT, Some(location)));
        }
        // Reserve space for the next entries before extending the collection.
        grow(&mut parameters, 1)?;
        // Append the constructed entry to `parameters`.
        parameters.push(ParameterSyntax {
            name,
            phase,
            ty: ty(&member[1..end - 1], source.bytes())?,
            default: if end < member.len() {
                // Make a fallible copy of the selected slice before its borrow ends.
                alloc(copy_slice(&member[end + 1..]))?
            } else {
                Vec::new()
            },
            location: SourceLocation::new(
                source.digest(),
                ByteSpan::new(
                    member[0].span.start(),
                    member
                        .last()
                        .ok_or(error(ec::TPL_SYNTAX, Some(location)))?
                        .span
                        .end(),
                )
                .or(Err(error(ec::TPL_LIMIT, Some(location))))?,
            ),
        });
    }
    // Require and consume the grammar token at the current position.
    expect(tokens, &mut cursor, "->")?;
    // Compute the open from `tokens[cursor..]`.
    let open = tokens[cursor..]
        .iter()
        .position(|t| t.spelling == "{")
        .ok_or_else(|| error(ec::TPL_SYNTAX, Some(location)))?
        + cursor;
    // Use the result of `ty` for `result` and propagate any error.
    let result = ty(&tokens[cursor..open], source.bytes())?;
    // Set `cursor` from `open`.
    cursor = open;
    // Make a fallible copy of the selected slice before its borrow ends.
    let body = alloc(copy_slice(group(tokens, &mut cursor, "{", "}")?))?;
    // Reject the input when `cursor` differs from `tokens.len()`.
    if cursor != tokens.len() {
        // Return the corresponding diagnostic because the template or matrix clause is malformed.
        return Err(error(ec::TPL_SYNTAX, Some(location)));
    }
    // Assemble the root from the following inputs.
    let root = Root {
        owner: symbol(source.module_id(), name)?,
        public,
        location,
        ty: Some(result),
        fields: Vec::new(),
        tokens: Vec::new(),
        variant: false,
    };
    // Copy the owned data through the fallible allocation interface.
    let owner = alloc(root.owner.try_clone())?;
    state.check_name(&owner)?;
    // Reject the input when `state.templates.len() as u64` is at least
    // `state.budget.expansion.definitions`.
    if state.templates.len() as u64 >= state.budget.expansion.definitions {
        // Return the corresponding diagnostic because a finite-expansion allowance has been
        // exhausted.
        return Err(error(ec::TPL_LIMIT, Some(location)));
    }
    alloc(state.templates.insert(
        owner,
        TemplateSyntax {
            root,
            parameters,
            body,
        },
    ))?;
    Ok(())
}
/// Parses a finite matrix's application, axes, optional filter and exclusions.
fn matrix<'a>(
    source: &'a crate::CapturedProjectSource,
    tokens: &[Lex<'a>],
    start: usize,
    public: bool,
    location: SourceLocation,
    state: &mut State<'a, '_>,
) -> Result<(), E> {
    // Use `tokens` as the name.
    let name = tokens
        .get(start + 1)
        .ok_or_else(|| error(ec::TPL_SYNTAX, Some(location)))?
        .spelling;
    // Reject this case because the template or generated declaration name is unavailable.
    if !is_snake_name(name) || is_protected_name(name) {
        // Return the corresponding diagnostic because the template or generated declaration name is
        // unavailable.
        return Err(error(ec::TPL_NAME, Some(location)));
    }
    // Compute the position of the next unconsumed token from `start + 2`.
    let mut cursor = start + 2;
    // Require and consume the grammar token at the current position.
    expect(tokens, &mut cursor, "=")?;
    // Use `cursor` as the template start.
    let template_start = cursor;
    name_fn(tokens, &mut cursor)?;
    // Make a fallible copy of the selected slice before its borrow ends.
    let template = alloc(copy_slice(&tokens[template_start..cursor]))?;
    // Derive `arguments` by calling `alloc` before passing the result onward.
    let arguments = alloc(copy_slice(group(tokens, &mut cursor, "(", ")")?))?;
    // Require and consume the grammar token at the current position.
    expect(tokens, &mut cursor, "for")?;
    // Borrow the contents of the balanced delimiter group.
    let axis_tokens = group(tokens, &mut cursor, "(", ")")?;
    // Initialize `axes` as an empty collection.
    let mut axes = Vec::new();
    // Visit each `axis` from `split(axis_tokens)?` in its existing order.
    for axis in split(axis_tokens)? {
        // Check `axis.len() < 3 || axis[1].spelling != "in" || !is_snake_name(axis[0].spelling) ||
        // axes .iter()` before entering this path.
        if axis.len() < 3
            || axis[1].spelling != "in"
            || !is_snake_name(axis[0].spelling)
            || axes
                .iter()
                .any(|a: &(&str, Vec<Lex<'_>>)| a.0 == axis[0].spelling)
        {
            // Return the corresponding diagnostic because the matrix axes do not meet the required
            // static shape.
            return Err(error(ec::TPL_AXIS, Some(location)));
        }
        // Reserve space for the next entries before extending the collection.
        grow(&mut axes, 1)?;
        // Make a fallible copy of the selected slice before its borrow ends.
        axes.push((axis[0].spelling, alloc(copy_slice(&axis[2..]))?));
    }
    // Reject this case because the matrix axes do not meet the required static shape.
    if axes.is_empty() || axes.len() as u64 > state.budget.expansion.axes {
        // Return the corresponding diagnostic because the matrix axes do not meet the required
        // static shape.
        return Err(error(ec::TPL_AXIS, Some(location)));
    }
    // Initialize `filter` as an empty collection.
    let mut filter = Vec::new();
    // Handle the case where `tokens.get(cursor).is_some_and(|t| t.spelling` equals `"where")`.
    if tokens.get(cursor).is_some_and(|t| t.spelling == "where") {
        // Advance `cursor` past the consumed input.
        cursor += 1;
        // Look for the exclusion clause opener so an axis named `exclude` remains a valid filter
        // operand.
        let end = tokens[cursor..]
            .windows(2)
            .position(|pair| pair[0].spelling == "exclude" && pair[1].spelling == "[")
            .map_or(tokens.len(), |i| i + cursor);
        // Reject the input when `cursor` equals `end`.
        if cursor == end {
            // Return the corresponding diagnostic because the template or matrix clause is
            // malformed.
            return Err(error(ec::TPL_SYNTAX, Some(location)));
        }
        // Make a fallible copy of the selected slice before its borrow ends.
        filter = alloc(copy_slice(&tokens[cursor..end]))?;
        // Set `cursor` from `end`.
        cursor = end;
    }
    // Initialize `exclusions` as an empty collection.
    let mut exclusions = Vec::new();
    // Handle the case where `tokens.get(cursor).is_some_and(|t| t.spelling` equals `"exclude")`.
    if tokens.get(cursor).is_some_and(|t| t.spelling == "exclude") {
        // Advance `cursor` past the consumed input.
        cursor += 1;
        // Reject the input when `cursor` equals `tokens.len()`.
        if cursor == tokens.len() {
            // Return the corresponding diagnostic because the template or matrix clause is
            // malformed.
            return Err(error(ec::TPL_SYNTAX, Some(location)));
        }
        // Make a fallible copy of the selected slice before its borrow ends.
        exclusions = alloc(copy_slice(&tokens[cursor..]))?;
        // Set `cursor` from `tokens.len()`.
        cursor = tokens.len();
    }
    // Reject the input when `cursor` differs from `tokens.len()`.
    if cursor != tokens.len() {
        // Return the corresponding diagnostic because the template or matrix clause is malformed.
        return Err(error(ec::TPL_SYNTAX, Some(location)));
    }
    // Assemble the root from the following inputs.
    let root = Root {
        owner: symbol(source.module_id(), name)?,
        public,
        location,
        ty: None,
        fields: Vec::new(),
        tokens: Vec::new(),
        variant: false,
    };
    state.check_name(&root.owner)?;
    // Reserve space for the next entries before extending the collection.
    grow(&mut state.matrices, 1)?;
    // Append the constructed entry to `state.matrices`.
    state.matrices.push(MatrixSyntax {
        root,
        template,
        arguments,
        axes,
        filter,
        exclusions,
    });
    Ok(())
}
/// Advances past one checked qualified name without retaining another spelling.
fn name_fn(tokens: &[Lex<'_>], cursor: &mut usize) -> Result<(), E> {
    name(tokens, cursor).map(|_| ())
}

#[cfg(test)]
#[path = "../../../../tests/expression_source/parser.rs"]
// Connect the tests module to this compiler stage.
mod tests;
