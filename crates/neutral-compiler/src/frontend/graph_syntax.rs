// SPDX-License-Identifier: Apache-2.0

//! Bounded v1 module/import scanner over the existing exact-byte lexer.
//!
//! Extracts imports and vocabulary aliases without resolving targets. Monotonic
//! phases require language/module headers, then vocabulary uses, then imports
//! before declarations. Imports name logical modules through mandatory local
//! aliases; paths, relative forms and re-exports are rejected.
//!
//! The caller supplies the expected captured module ID and per-unit controls.
//! Results retain source order/spans for deterministic graph diagnostics; the
//! graph layer separately checks missing/self/duplicate targets, import namespace
//! collisions and bounded SCC topology. Syntax acceptance alone does not establish
//! that an imported module exists or is visible to the consuming declaration.

use super::{Token, TokenKind, lexer};
// Bring the `crate::language` definitions into this module’s scope.
use crate::language::{graph_names, names};
// Bring the `neutral_core::allocation::RetainCapacity` definitions into this module’s scope.
use neutral_core::allocation::RetainCapacity;
// Bring the `neutral_core` definitions into this module’s scope.
use neutral_core::{ByteSpan, CancellationToken, allocation::text, profile::V1_SOURCE_PROFILE};

#[cfg(test)]
#[path = "../../tests/frontend/graph_syntax.rs"]
// Connect the tests module to this compiler stage.
mod tests;

/// Source sections advance monotonically; later sections cannot reopen earlier ones.
#[derive(Clone, Copy, Eq, PartialEq)]
enum SourcePhase {
    /// The language header has not been read.
    LanguageHeader,
    /// The module header must follow the language header.
    ModuleHeader,
    /// Vocabulary uses may precede imports or declarations.
    VocabularyUses,
    /// Only further imports or declarations may follow.
    Imports,
    /// All header and import sections are closed.
    Declarations,
}

/// One parsed, source-accounted logical import.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GraphImport {
    /// Exact target module ID.
    pub(crate) target: String,
    /// Required local alias.
    pub(crate) alias: String,
    /// Original-byte span of the complete import statement.
    pub(crate) span: ByteSpan,
}

/// One syntax scan result before graph validation.
pub(crate) struct GraphSourceSyntax {
    /// Exact module header span.
    pub(crate) header_span: ByteSpan,
    /// Imported modules in original source order.
    pub(crate) imports: Vec<GraphImport>,
    /// Names already occupied by captured vocabulary requirements.
    pub(crate) vocabulary_aliases: Vec<String>,
}

/// Classification of a source syntax failure at the graph boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GraphSyntaxErrorKind {
    /// The required source grammar or placement is malformed.
    InvalidSyntax,
    /// An import attempts a forbidden form, including re-export or acquisition.
    ForbiddenImport,
    /// One vocabulary alias collides with another alias or the local module.
    AliasCollision,
    /// The per-module import count exceeded its explicit ceiling.
    LimitExceeded,
}

/// One bounded source syntax error with an original-byte location.
pub(crate) struct GraphSyntaxError {
    /// Stable failure classification.
    pub(crate) kind: GraphSyntaxErrorKind,
    /// Exact original-byte location.
    pub(crate) span: ByteSpan,
}

/// Scans one captured unit without consulting host locations or resolvers.
#[cfg(test)]
pub(crate) fn scan_graph_source(
    bytes: &[u8],
    expected_module: &str,
    import_limit: u64,
) -> Result<GraphSourceSyntax, GraphSyntaxError> {
    scan_graph_source_bounded(bytes, expected_module, import_limit, usize::MAX, None)
}

/// Scans graph grammar with cancellation-aware fallible lexical and syntax retention.
pub(crate) fn scan_graph_source_bounded(
    bytes: &[u8],
    expected_module: &str,
    import_limit: u64,
    string_bytes: usize,
    cancel: Option<&CancellationToken>,
) -> Result<GraphSourceSyntax, GraphSyntaxError> {
    // Unpack the input into `lexed` before processing its components.
    let lexed =
        lexer::lex_bounded(bytes, string_bytes, cancel).map_err(|error| GraphSyntaxError {
            kind: if matches!(error.kind, super::FrontendErrorKind::RecordLimitExceeded) {
                GraphSyntaxErrorKind::LimitExceeded
            } else if forbidden_line_at(bytes, error.span.start()) {
                GraphSyntaxErrorKind::ForbiddenImport
            } else {
                GraphSyntaxErrorKind::InvalidSyntax
            },
            span: error.span,
        })?;
    // Assemble the output of this step from the following inputs.
    let mut result = GraphSourceSyntax {
        header_span: span(0, 0),
        imports: Vec::new(),
        vocabulary_aliases: Vec::new(),
    };
    // Compute the phase from `SourcePhase::LanguageHeader`.
    let mut phase = SourcePhase::LanguageHeader;
    // Once declarations begin, later lines cannot reopen the import section.
    let mut start = 0_usize;
    // Visit each `(index, token)` from `lexed.tokens.iter().enumerate()` in its existing order.
    for (index, token) in lexed.tokens.iter().enumerate() {
        // Check `cancel.is_some_and(CancellationToken::is_cancelled)` before entering this path.
        if cancel.is_some_and(CancellationToken::is_cancelled) {
            return Err(retention(token.span));
        }
        // Check `!matches!(` before entering this path.
        if !matches!(
            token.kind,
            TokenKind::PhysicalLineEnd(_) | TokenKind::EndOfFile
        ) {
            continue;
        }
        // Borrow `lexed.tokens[start..index]` for use as the line.
        let line = &lexed.tokens[start..index];
        // Handle the case where `line` is not empty.
        if !line.is_empty() {
            scan_line(line, expected_module, import_limit, &mut phase, &mut result)?;
        }
        // Set `start` from `index + 1`.
        start = index + 1;
    }
    // Check `matches!(` before entering this path.
    if matches!(
        phase,
        SourcePhase::LanguageHeader | SourcePhase::ModuleHeader
    ) {
        return Err(GraphSyntaxError {
            kind: GraphSyntaxErrorKind::InvalidSyntax,
            span: span(bytes.len(), bytes.len()),
        });
    }
    // Return the completed `result` to the caller.
    Ok(result)
}

/// Advances the header/import/declaration phases for one physical source line.
fn scan_line(
    line: &[Token],
    expected_module: &str,
    import_limit: u64,
    phase: &mut SourcePhase,
    result: &mut GraphSourceSyntax,
) -> Result<(), GraphSyntaxError> {
    // Compute the line span from `token_span(line)`.
    let line_span = token_span(line);
    // Handle the case where `*phase` equals `SourcePhase::LanguageHeader`.
    if *phase == SourcePhase::LanguageHeader {
        if !matches!(line, [Token { kind: TokenKind::Neu, .. }, Token { kind: TokenKind::StringLiteral(value), .. }] if !value.had_escape && value.value == V1_SOURCE_PROFILE)
        {
            return Err(invalid(line_span));
        }
        *phase = SourcePhase::ModuleHeader;
        return Ok(());
    }
    // Handle the case where `*phase` equals `SourcePhase::ModuleHeader`.
    if *phase == SourcePhase::ModuleHeader {
        if !matches!(line[0].kind, TokenKind::Module)
            || parse_module_name(&line[1..])?.as_deref() != Some(expected_module)
        {
            return Err(invalid(line_span));
        }
        // Set `result.header_span` from `line_span`.
        result.header_span = line_span;
        *phase = SourcePhase::VocabularyUses;
        return Ok(());
    }
    // Check `matches!(line[0].kind, TokenKind::Use)` before entering this path.
    if matches!(line[0].kind, TokenKind::Use) {
        // Handle the case where `*phase` differs from `SourcePhase::VocabularyUses`.
        if *phase != SourcePhase::VocabularyUses {
            return Err(invalid(line_span));
        }
        // Match the complete token sequence before reading its required components.
        let [
            _,
            Token {
                kind: TokenKind::Identifier(identity),
                ..
            },
            Token {
                kind: TokenKind::Identifier(as_word),
                ..
            },
            Token {
                kind: TokenKind::Identifier(alias),
                ..
            },
            // Set `]` from `line`.
        ] = line
        else {
            return Err(invalid(line_span));
        };
        if !identity.starts_with(|character: char| character.is_ascii_uppercase())
            || as_word != graph_names::AS
            || !valid_graph_name(alias)
        {
            return Err(invalid(line_span));
        }
        if alias == expected_module.rsplit("::").next().unwrap_or("")
            || result.vocabulary_aliases.contains(alias)
        {
            return Err(GraphSyntaxError {
                kind: GraphSyntaxErrorKind::AliasCollision,
                span: line_span,
            });
        }
        result
            .vocabulary_aliases
            .try_retain(1)
            .map_err(|_| retention(line_span))?;
        result
            .vocabulary_aliases
            .push(text(alias).map_err(|_| retention(line_span))?);
        return Ok(());
    }
    // Check `matches!(&line[0].kind, TokenKind::Identifier(word) if word == graph_names::PUBLIC)
    // && line .get(1)` before entering this path.
    if matches!(&line[0].kind, TokenKind::Identifier(word) if word == graph_names::PUBLIC)
        && line
            .get(1)
            .is_some_and(|token| matches!(&token.kind, TokenKind::Identifier(word) if word == graph_names::IMPORT))
    {
        return Err(GraphSyntaxError {
            kind: GraphSyntaxErrorKind::ForbiddenImport,
            span: line_span,
        });
    }
    // Handle the case where `matches!(&line[0].kind, TokenKind::Identifier(word) if word` equals
    // `graph_names::IMPORT)`.
    if matches!(&line[0].kind, TokenKind::Identifier(word) if word == graph_names::IMPORT) {
        // Handle the case where `*phase` equals `SourcePhase::Declarations`.
        if *phase == SourcePhase::Declarations {
            return Err(invalid(line_span));
        }
        *phase = SourcePhase::Imports;
        // Read the complete import target and mandatory local alias.
        let parsed = parse_import(line)?;
        // Handle the case where `u64::try_from(result.imports.len()).unwrap_or(u64::MAX)` is at
        // least `import_limit`.
        if u64::try_from(result.imports.len()).unwrap_or(u64::MAX) >= import_limit {
            return Err(GraphSyntaxError {
                kind: GraphSyntaxErrorKind::LimitExceeded,
                span: line_span,
            });
        }
        result
            .imports
            .try_retain(1)
            .map_err(|_| retention(line_span))?;
        // Append `parsed` to `result.imports` in the current order.
        result.imports.push(parsed);
        return Ok(());
    }
    // Check `matches!(line[0].kind, TokenKind::Module | TokenKind::Neu)` before entering this
    // path.
    if matches!(line[0].kind, TokenKind::Module | TokenKind::Neu) {
        return Err(invalid(line_span));
    }
    *phase = SourcePhase::Declarations;
    Ok(())
}

/// Parses one exact aliased import statement from already lexed tokens.
fn parse_import(line: &[Token]) -> Result<GraphImport, GraphSyntaxError> {
    // Compute the line span from `token_span(line)`.
    let line_span = token_span(line);
    // Handle the case where `line.len()` is below `4`.
    if line.len() < 4 {
        return Err(invalid(line_span));
    }
    // Check `line.get(1).is_some_and(|token|` before entering this path.
    if line.get(1).is_some_and(|token| {
        matches!(
            token.kind,
            TokenKind::DoubleColon | TokenKind::StringLiteral(_)
        )
    }) {
        return Err(GraphSyntaxError {
            kind: GraphSyntaxErrorKind::ForbiddenImport,
            span: line_span,
        });
    }
    // Use `2_usize` as the end.
    let mut end = 2_usize;
    // Continue consuming qualified module segments separated by `::`.
    while end + 1 < line.len() && matches!(line[end].kind, TokenKind::DoubleColon) {
        // Advance `end` past the consumed input.
        end += 2;
    }
    // Use the result of `parse_module_name` for `target` and propagate any error.
    let target = parse_module_name(&line[1..end])?.ok_or_else(|| invalid(line_span))?;
    // Match the complete token sequence before reading its required components.
    let [
        Token {
            kind: TokenKind::Identifier(as_word),
            ..
        },
        Token {
            kind: TokenKind::Identifier(alias),
            ..
        },
        // Set `]` from `&line[end..]`.
    ] = &line[end..]
    else {
        return Err(invalid(line_span));
    };
    // Check `as_word != graph_names::AS || !valid_graph_name(alias)` before entering this path.
    if as_word != graph_names::AS || !valid_graph_name(alias) {
        return Err(invalid(line_span));
    }
    Ok(GraphImport {
        target,
        alias: text(alias).map_err(|_| retention(line_span))?,
        span: line_span,
    })
}

/// Reads a qualified module ID from alternating name and `::` tokens.
fn parse_module_name(tokens: &[Token]) -> Result<Option<String>, GraphSyntaxError> {
    // Check `tokens.is_empty() || tokens.len().is_multiple_of(2)` before entering this path.
    if tokens.is_empty() || tokens.len().is_multiple_of(2) {
        // Return the completed `None` to the caller.
        return Ok(None);
    }
    // Initialize `result` as an empty collection.
    let mut result = String::new();
    // Visit each `(index, token)` from `tokens.iter().enumerate()` in its existing order.
    for (index, token) in tokens.iter().enumerate() {
        // Handle the case where `index % 2` equals `0`.
        if index % 2 == 0 {
            // Unpack the input into `TokenKind::Identifier(name)` before processing its components.
            let TokenKind::Identifier(name) = &token.kind else {
                // Return the completed `None` to the caller.
                return Ok(None);
            };
            // Check `!valid_graph_name(name)` before entering this path.
            if !valid_graph_name(name) {
                return Ok(None);
            }
            result
                .try_retain(name.len())
                .map_err(|_| retention(token.span))?;
            result.push_str(name);
        } else if !matches!(token.kind, TokenKind::DoubleColon) {
            // Return the completed `None` to the caller.
            return Ok(None);
        } else {
            // Reserve the required storage fallibly before writing into the collection.
            result.try_retain(2).map_err(|_| retention(token.span))?;
            result.push_str("::");
        }
    }
    Ok(Some(result))
}

/// Applies MODULE-GRAPH's letter-leading underscore segments and excludes language keywords.
/// Capture's envelope predicate is broader; accepting an ID there does not validate graph syntax.
fn valid_graph_name(value: &str) -> bool {
    // Separate top-level members while preserving nested groups and source order.
    value.split('_').all(|part| {
        // Compute the byte buffer for this step from `part.bytes()`.
        let mut bytes = part.bytes();
        bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
            && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    }) && !names::is_protected_name(value)
        && !matches!(
            value,
            graph_names::IMPORT | graph_names::AS | graph_names::PUBLIC
        )
}

/// Classifies an unsupported symbol on an import line as a forbidden form.
fn forbidden_line_at(bytes: &[u8], offset: u64) -> bool {
    // Convert the end to the representation this operation requires.
    let end = usize::try_from(offset)
        .unwrap_or(bytes.len())
        .min(bytes.len());
    // Compute the start from `bytes[..end]`.
    let start = bytes[..end]
        .iter()
        .rposition(|byte| matches!(byte, b'\n' | b'\r'))
        .map_or(0, |index| index + 1);
    // Borrow `bytes[start..end]` for use as the prefix.
    let prefix = &bytes[start..end];
    // Use `prefix` as the first.
    let first = prefix
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t'))
        .unwrap_or(prefix.len());
    // Borrow `prefix[first..]` for use as the prefix.
    let prefix = &prefix[first..];
    prefix.starts_with(graph_names::IMPORT.as_bytes())
        || prefix
            .strip_prefix(graph_names::PUBLIC.as_bytes())
            .and_then(|tail| tail.strip_prefix(b" "))
            .is_some_and(|tail| tail.starts_with(graph_names::IMPORT.as_bytes()))
}
/// Classifies failed private graph retention without allocating diagnostic text.
fn retention(span: ByteSpan) -> GraphSyntaxError {
    GraphSyntaxError {
        kind: GraphSyntaxErrorKind::LimitExceeded,
        span,
    }
}

/// Creates one stable invalid-syntax error at the original-byte location.
fn invalid(span: ByteSpan) -> GraphSyntaxError {
    GraphSyntaxError {
        kind: GraphSyntaxErrorKind::InvalidSyntax,
        span,
    }
}

/// Returns the exact original-byte span of a nonempty token line.
fn token_span(line: &[Token]) -> ByteSpan {
    ByteSpan::new(line[0].span.start(), line[line.len() - 1].span.end())
        .expect("ordered token offsets must form a span")
}

/// Creates a checked original-byte half-open span from lexer offsets.
fn span(start: usize, end: usize) -> ByteSpan {
    ByteSpan::new(start as u64, end as u64).expect("ordered lexer offsets must form a span")
}
