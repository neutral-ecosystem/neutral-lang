// SPDX-License-Identifier: Apache-2.0

//! Raw lexer for source text, exact trivia, and physical line boundaries.
//!
//! This shared lexer serves header/nominal syntax and literal decoding; the
//! expression parser owns its wider contextual operator grammar. Input encoding
//! is checked before slicing Unicode scalars. A leading BOM may be skipped as a
//! token but remains part of original offsets and captured content identity.
//!
//! Tokens preserve CR/LF/CRLF boundaries even inside block comments; comments
//! and horizontal whitespace remain separate trivia. Later declaration parsing
//! decides which boundaries terminate statements. Numeric candidates retain
//! spelling for exact validation instead of choosing floating-point values here.
//!
//! Retention bounds decoded UTF-8 string bytes, uses fallible token/trivia growth
//! and polls explicit cancellation inside the scan. Failure discards local buffers.
//! Lexing does not resolve names, enforce nominal types or acquire additional source.

use super::{
    DecodedString, FrontendError, LexedSource, PhysicalLineEnd, Token, TokenKind, Trivia,
    TriviaKind, span,
};
// Bring the `crate::language::names` definitions into this module’s scope.
use crate::language::names;
// Bring the `neutral_core::allocation::RetainCapacity` definitions into this module’s scope.
use neutral_core::allocation::RetainCapacity;

/// UTF-8 byte-order mark accepted only once at byte offset zero.
const UTF8_BOM: &[u8; 3] = b"\xef\xbb\xbf";

/// Lexes exact captured bytes while retaining physical newline tokens and spans.
///
/// Tokens carry original-byte coordinates; decoded strings are values, not new
/// source coordinates. Preserve comments and whitespace separately for formatting.
/// Physical line boundaries remain tokens because the later layout pass, not the
/// raw lexer, decides where statement boundaries are legal.
#[cfg(test)]
pub(super) fn lex(source: &[u8]) -> Result<LexedSource, FrontendError> {
    lex_bounded(source, usize::MAX, None)
}

/// Lexes captured bytes with independent decoded-string bounds and cancellation.
///
/// Physical newlines and trivia retain original byte spans; layout decides which
/// newlines end statements. String limits count decoded UTF-8 bytes, so escaped
/// and literal spellings of the same scalar consume the same budget.
///
/// # Errors
/// Rejects invalid source encoding, malformed literals, unsupported symbols,
/// exhausted retention bounds, allocation failure, or cancellation atomically.
pub(super) fn lex_bounded(
    source: &[u8],
    string_bytes: usize,
    cancellation: Option<&neutral_core::CancellationToken>,
) -> Result<LexedSource, FrontendError> {
    // Assemble the policy from the following inputs.
    let policy = Retention {
        string_bytes,
        cancellation,
    };
    // Validate once so later UTF-8 slicing can advance by complete scalar widths.
    validate_source_text(source)?;
    // Initialize `tokens` as an empty collection.
    let mut tokens = Vec::new();
    // Initialize `trivia` as an empty collection.
    let mut trivia = Vec::new();
    // Convert the current position in the input or table to the representation this operation
    // requires.
    let mut index = usize::from(source.starts_with(UTF8_BOM)) * UTF8_BOM.len();

    // Continue the traversal while `index` is below `source.len()`.
    while index < source.len() {
        policy.check(index)?;
        // Reserve capacity before mutating the retained collection.
        policy.reserve(&mut tokens, 1, index)?;
        policy.reserve(&mut trivia, 1, index)?;
        // Select the rule for the current form of `source[index]`.
        match source[index] {
            b' ' | b'\t' => {
                // Compute the end for the current operation.
                let end = consume_while(source, index, |value| matches!(value, b' ' | b'\t'));
                // Append the constructed entry to `trivia`.
                trivia.push(Trivia {
                    kind: TriviaKind::HorizontalWhitespace,
                    span: span(index, end),
                });
                // Set `index` from `end`.
                index = end;
            }
            b'\n' => {
                // Append the constructed entry to `tokens`.
                tokens.push(token(
                    TokenKind::PhysicalLineEnd(PhysicalLineEnd::LineFeed),
                    index,
                    index + 1,
                ));
                // Advance `index` past the consumed input.
                index += 1;
            }
            b'\r' => {
                // Choose the value for `end` when `source.get(index + 1)` equals `Some(&b'\n')`.
                let end = if source.get(index + 1) == Some(&b'\n') {
                    index + 2
                } else {
                    index + 1
                };
                // Choose the value for `kind` when `end` equals `index + 2`.
                let kind = if end == index + 2 {
                    PhysicalLineEnd::CarriageReturnLineFeed
                } else {
                    PhysicalLineEnd::CarriageReturn
                };
                // Append the constructed entry to `tokens`.
                tokens.push(token(TokenKind::PhysicalLineEnd(kind), index, end));
                // Set `index` from `end`.
                index = end;
            }
            b':' if source.get(index + 1) == Some(&b':') => {
                // Append the constructed entry to `tokens`.
                tokens.push(token(TokenKind::DoubleColon, index, index + 2));
                // Advance `index` past the consumed input.
                index += 2;
            }
            byte if punctuation_token(byte).is_some() => {
                // Require and consume the grammar token at the current position.
                let kind = punctuation_token(byte).expect("matched punctuation must classify");
                // Append the constructed entry to `tokens`.
                tokens.push(token(kind, index, index + 1));
                // Advance `index` past the consumed input.
                index += 1;
            }
            b'/' if source.get(index + 1) == Some(&b'/') => {
                // Compute the end for the current operation.
                let end = consume_while(source, index + 2, |value| !matches!(value, b'\n' | b'\r'));
                // Append the constructed entry to `trivia`.
                trivia.push(Trivia {
                    kind: TriviaKind::LineComment,
                    span: span(index, end),
                });
                // Set `index` from `end`.
                index = end;
            }
            b'/' if source.get(index + 1) == Some(&b'*') => {
                // Comment contents are trivia; their newlines still separate surrounding source tokens.
                let (end, line_ends) = block_comment(source, index, policy)?;
                // Append the constructed entry to `trivia`.
                trivia.push(Trivia {
                    kind: TriviaKind::BlockComment,
                    span: span(index, end),
                });
                tokens
                    .try_retain(line_ends.len())
                    .map_err(|_| FrontendError::record_limit_exceeded(span(index, end)))?;
                // Append the selected entries to `tokens` in their existing order.
                tokens.extend(line_ends);
                // Set `index` from `end`.
                index = end;
            }
            b'"' => {
                // Unpack the input into `(next, value)` before processing its components.
                let (next, value) = string_literal(source, index, policy)?;
                // Append the constructed entry to `tokens`.
                tokens.push(token(TokenKind::StringLiteral(value), index, next));
                // Set `index` from `next`.
                index = next;
            }
            byte if byte.is_ascii_alphabetic() || byte == b'_' => {
                // Assemble the end from the following inputs.
                let end = consume_while(source, index, |value| {
                    value.is_ascii_alphanumeric() || *value == b'_'
                });
                // Use the result of `ascii_text` for `text` and propagate any error.
                let text = ascii_text(&source[index..end], index)?;
                // Append the constructed entry to `tokens`.
                tokens.push(token(word_token(text), index, end));
                // Set `index` from `end`.
                index = end;
            }
            byte if starts_number(source, index, byte) => {
                // Compute the end from `consume_number_candidate(source, index)`.
                let end = consume_number_candidate(source, index);
                // Use the result of `ascii_text` for `value` and propagate any error.
                let value = ascii_text(&source[index..end], index)?;
                // Append the constructed entry to `tokens`.
                tokens.push(token(TokenKind::Number(value), index, end));
                // Set `index` from `end`.
                index = end;
            }
            _ => return Err(FrontendError::unsupported_symbol(span(index, index + 1))),
        }
    }

    // EOF retention is fallible too; observe cancellation again before publishing tokens.
    policy.reserve(&mut tokens, 1, source.len())?;
    // Append the constructed entry to `tokens`.
    tokens.push(token(TokenKind::EndOfFile, source.len(), source.len()));
    policy.check(source.len())?;
    Ok(LexedSource { tokens, trivia })
}

/// Maps one active punctuation byte to its compiler-private token category.
fn punctuation_token(byte: u8) -> Option<TokenKind> {
    // Select the rule for the current form of `byte`.
    match byte {
        b'=' => Some(TokenKind::Equals),
        b'?' => Some(TokenKind::Question),
        b'{' => Some(TokenKind::OpenBrace),
        b'}' => Some(TokenKind::CloseBrace),
        b':' => Some(TokenKind::Colon),
        b',' => Some(TokenKind::Comma),
        b'<' => Some(TokenKind::Less),
        b'>' => Some(TokenKind::Greater),
        b'[' => Some(TokenKind::OpenBracket),
        b']' => Some(TokenKind::CloseBracket),
        b'(' => Some(TokenKind::OpenParen),
        b')' => Some(TokenKind::CloseParen),
        _ => None,
    }
}

/// Returns whether `byte` begins a candidate frozen numeric literal.
fn starts_number(source: &[u8], index: usize, byte: u8) -> bool {
    byte.is_ascii_digit()
        || matches!(byte, b'+' | b'-') && source.get(index + 1).is_some_and(u8::is_ascii_digit)
}

/// Consumes a numeric candidate for later exact semantic validation.
fn consume_number_candidate(source: &[u8], start: usize) -> usize {
    // Keep a suspicious spelling whole so validation rejects it instead of splitting valid prefixes.
    consume_while(source, start, |byte| {
        byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b'.' | b'+' | b'-')
    })
}

/// Classifies exact ASCII spellings without normalizing case or resolving names.
///
/// Keyword tokens retain their spelling through the parser; contextual name and
/// protected-name rules remain the responsibility of semantic validation.
fn word_token(text: String) -> TokenKind {
    // Handle the case where `text` equals `names::NEU`.
    if text == names::NEU {
        TokenKind::Neu
    // Handle the case where `text` equals `names::MODULE`.
    } else if text == names::MODULE {
        TokenKind::Module
    // Handle the case where `text` equals `names::USE`.
    } else if text == names::USE {
        TokenKind::Use
    // Handle the case where `text` equals `names::RECORD`.
    } else if text == names::RECORD {
        TokenKind::Record
    // Handle the case where `text` equals `names::LIST`.
    } else if text == names::LIST {
        TokenKind::List
    // Handle the case where `text` equals `names::REF_TYPE`.
    } else if text == names::REF_TYPE {
        TokenKind::RefType
    // Handle the case where `text` equals `names::REF`.
    } else if text == names::REF {
        TokenKind::RefValue
    // Handle the case where `text` equals `names::NUM`.
    } else if text == names::NUM {
        TokenKind::Num
    // Handle the case where `text` equals `names::STRING`.
    } else if text == names::STRING {
        TokenKind::StringType
    // Handle the case where `text` equals `names::BOOL`.
    } else if text == names::BOOL {
        TokenKind::BoolType
    // Handle the case where `text` equals `names::TRUE`.
    } else if text == names::TRUE {
        TokenKind::True
    // Handle the case where `text` equals `names::FALSE`.
    } else if text == names::FALSE {
        TokenKind::False
    // Handle the case where `text` equals `names::NULL`.
    } else if text == names::NULL {
        TokenKind::Null
    } else if names::is_protected_name(&text) {
        TokenKind::ProtectedName(text)
    } else {
        TokenKind::Identifier(text)
    }
}

/// Reads one non-nesting block comment and retains any physical line endings.
fn block_comment(
    source: &[u8],
    start: usize,
    policy: Retention<'_>,
) -> Result<(usize, Vec<Token>), FrontendError> {
    // Begin checking comment contents after the two-byte opening delimiter.
    let mut index = start + 2;
    // Initialize `line_ends` as an empty collection.
    let mut line_ends = Vec::new();
    // Continue the traversal while `index` is below `source.len()`.
    while index < source.len() {
        policy.check(index)?;
        line_ends
            .try_retain(1)
            .map_err(|_| FrontendError::record_limit_exceeded(span(index, index)))?;
        // Check `source.get(index) == Some(&b'*') && source.get(index + 1) == Some(&b'/')` before
        // entering this path.
        if source.get(index) == Some(&b'*') && source.get(index + 1) == Some(&b'/') {
            // Return the byte after the closing comment marker and the physical line endings
            // discovered inside it.
            return Ok((index + 2, line_ends));
        }
        // Select the rule for the current form of `source[index]`.
        match source[index] {
            b'\n' => {
                // Append the constructed entry to `line_ends`.
                line_ends.push(token(
                    TokenKind::PhysicalLineEnd(PhysicalLineEnd::LineFeed),
                    index,
                    index + 1,
                ));
                // Advance `index` past the consumed input.
                index += 1;
            }
            b'\r' => {
                // Choose the value for `end` when `source.get(index + 1)` equals `Some(&b'\n')`.
                let end = if source.get(index + 1) == Some(&b'\n') {
                    index + 2
                } else {
                    index + 1
                };
                // Choose the value for `kind` when `end` equals `index + 2`.
                let kind = if end == index + 2 {
                    PhysicalLineEnd::CarriageReturnLineFeed
                } else {
                    PhysicalLineEnd::CarriageReturn
                };
                // Append the constructed entry to `line_ends`.
                line_ends.push(token(TokenKind::PhysicalLineEnd(kind), index, end));
                // Set `index` from `end`.
                index = end;
            }
            _ => index += 1,
        }
    }
    Err(FrontendError::unterminated_block_comment(span(
        start,
        source.len(),
    )))
}

/// Rejects malformed UTF-8, unescaped NUL, and a BOM outside byte offset zero.
fn validate_source_text(source: &[u8]) -> Result<(), FrontendError> {
    // Use the current position in the input or table when `source.iter().position(|byte| *byte ==
    // 0)` supplies it.
    if let Some(index) = source.iter().position(|byte| *byte == 0) {
        // Stop the frontend scan and report this source occurrence.
        return Err(FrontendError::other(span(index, index + 1)));
    }
    // Check for the `Err(error)` form before entering this branch.
    if let Err(error) = std::str::from_utf8(source) {
        // Compute the start from `error.valid_up_to()`.
        let start = error.valid_up_to();
        // Add the full name length to obtain the exact byte range to retain.
        let end = start
            .saturating_add(error.error_len().unwrap_or(1))
            .min(source.len());
        // Stop the frontend scan and report this source occurrence.
        return Err(FrontendError::other(span(start, end)));
    }
    // Convert the search start to the representation this operation requires.
    let search_start = usize::from(source.starts_with(UTF8_BOM)) * UTF8_BOM.len();
    // Use the relative when `source[search_start..]` supplies it.
    if let Some(relative) = source[search_start..]
        .windows(UTF8_BOM.len())
        .position(|window| window == UTF8_BOM)
    {
        // Compute the start from `search_start + relative`.
        let start = search_start + relative;
        // Stop the frontend scan and report this source occurrence.
        return Err(FrontendError::other(span(start, start + UTF8_BOM.len())));
    }
    Ok(())
}

/// Decodes one quoted string while retaining original source coordinates.
///
/// Escapes may produce control scalars, but literal control characters and raw
/// newlines are forbidden. The policy checks decoded size before every push.
///
/// # Errors
/// Returns the offending escape/scalar span or the unterminated literal span;
/// cancellation and retention failures use the same bounded failure channel.
fn string_literal(
    source: &[u8],
    start: usize,
    policy: Retention<'_>,
) -> Result<(usize, DecodedString), FrontendError> {
    // Compute the current position in the input or table from `start + 1`.
    let mut index = start + 1;
    // Initialize `value` as an empty collection.
    let mut value = String::new();
    // Initialize the had escape to `false` before inspection begins.
    let mut had_escape = false;
    // Use the byte when `source.get(index).copied()` supplies it.
    while let Some(byte) = source.get(index).copied() {
        policy.check(index)?;
        // Select the rule for the current form of `byte`.
        match byte {
            b'"' => {
                // Return the closing boundary, decoded value and escape evidence together.
                return Ok((index + 1, DecodedString { value, had_escape }));
            }
            b'\\' => {
                // Set `had_escape` from `true`.
                had_escape = true;
                // Set `index` from `decode_escape(source, index, &mut value, policy)?`.
                index = decode_escape(source, index, &mut value, policy)?;
            }
            // A physical newline cannot be absorbed into a quoted literal.
            b'\n' | b'\r' => {
                // Report an unclosed literal using its original source bytes.
                return Err(FrontendError::unterminated_string_literal(span(
                    start, index,
                )));
            }
            byte if byte.is_ascii_control() => {
                // Report the invalid literal segment at its original source occurrence.
                return Err(FrontendError::invalid_string_literal(span(
                    index,
                    index + 1,
                )));
            }
            byte if byte.is_ascii() => {
                // Append the constructed entry to `policy`.
                policy.push(&mut value, char::from(byte), index)?;
                // Advance `index` past the consumed input.
                index += 1;
            }
            _ => {
                // Compute the remaining from `std::str::from_utf8(&source[index..])`.
                let remaining = std::str::from_utf8(&source[index..])
                    .expect("source UTF-8 was validated before string decoding");
                // Use `remaining` as the character.
                let character = remaining
                    .chars()
                    .next()
                    .expect("non-ASCII byte must start one character");
                // Compute the end from `index + character.len_utf8()`.
                let end = index + character.len_utf8();
                // Reject a raw control character in the literal before adding it to the decoded
                // value.
                if character.is_control() {
                    // Point to the precise byte range of the invalid literal character.
                    return Err(FrontendError::invalid_string_literal(span(index, end)));
                }
                // Append the constructed entry to `policy`.
                policy.push(&mut value, character, index)?;
                // Set `index` from `end`.
                index = end;
            }
        }
    }
    Err(FrontendError::unterminated_string_literal(span(
        start,
        source.len(),
    )))
}

/// Decodes one frozen string escape and returns the next unread byte offset.
fn decode_escape(
    source: &[u8],
    start: usize,
    value: &mut String,
    policy: Retention<'_>,
) -> Result<usize, FrontendError> {
    // Unpack the input into `Some(escaped)` before processing its components.
    let Some(escaped) = source.get(start + 1).copied() else {
        // Report an unclosed literal using its original source bytes.
        return Err(FrontendError::unterminated_string_literal(span(
            start,
            source.len(),
        )));
    };
    // Derive `character` based on the variant of `escaped`.
    let character = match escaped {
        b'"' => '"',
        b'\\' => '\\',
        b'n' => '\n',
        b'r' => '\r',
        b't' => '\t',
        b'0' => '\0',
        b'u' => return decode_unicode_escape(source, start, value, policy),
        _ => {
            // Report the invalid literal segment at its original source occurrence.
            return Err(FrontendError::invalid_string_literal(span(
                start,
                (start + 2).min(source.len()),
            )));
        }
    };
    // Append the constructed entry to `policy`.
    policy.push(value, character, start)?;
    Ok(start + 2)
}

/// Decodes one `\u{HEX}` escape containing one to six hexadecimal digits.
///
/// The digit cap bounds parsing work; `char::from_u32` independently rejects
/// surrogates and values beyond the Unicode scalar range.
fn decode_unicode_escape(
    source: &[u8],
    start: usize,
    value: &mut String,
    policy: Retention<'_>,
) -> Result<usize, FrontendError> {
    // Handle the case where `source.get(start + 2)` differs from `Some(&b'{')`.
    if source.get(start + 2) != Some(&b'{') {
        // Report the invalid literal segment at its original source occurrence.
        return Err(FrontendError::invalid_string_literal(span(
            start,
            (start + 3).min(source.len()),
        )));
    }
    // Compute the digits start from `start + 3`.
    let digits_start = start + 3;
    // Use `digits_start` as the end.
    let mut end = digits_start;
    // Read at most six hexadecimal digits for one Unicode scalar escape.
    while source.get(end).is_some_and(u8::is_ascii_hexdigit) && end - digits_start < 6 {
        // Advance `end` past the consumed input.
        end += 1;
    }
    // Require at least one hexadecimal digit and the closing brace of the escape.
    if end == digits_start || source.get(end) != Some(&b'}') {
        // Report the invalid literal segment at its original source occurrence.
        return Err(FrontendError::invalid_string_literal(span(
            start,
            (end + 1).min(source.len()),
        )));
    }
    // Compute the digits from `std::str::from_utf8(&source[digits_start..end])`.
    let digits = std::str::from_utf8(&source[digits_start..end])
        .expect("Unicode escape digits were restricted to ASCII hexadecimal bytes");
    // A numeric code point is insufficient: surrogate values are not Unicode scalars.
    let scalar = u32::from_str_radix(digits, 16)
        .ok()
        .and_then(char::from_u32)
        .ok_or_else(|| FrontendError::invalid_string_literal(span(start, end + 1)))?;
    // Append the constructed entry to `policy`.
    policy.push(value, scalar, start)?;
    Ok(end + 1)
}

/// Advances over bytes while the supplied ASCII predicate remains true.
fn consume_while(source: &[u8], start: usize, predicate: fn(&u8) -> bool) -> usize {
    // Add the full name length to obtain the exact byte range to retain.
    let mut end = start;
    // Continue the run only while bytes satisfy the caller’s lexical predicate.
    while source.get(end).is_some_and(predicate) {
        // Advance `end` past the consumed input.
        end += 1;
    }
    end
}

/// Converts validated ASCII token bytes into owned text.
fn ascii_text(bytes: &[u8], start: usize) -> Result<String, FrontendError> {
    // Check `!bytes.is_ascii()` before entering this path.
    if !bytes.is_ascii() {
        // Stop the frontend scan and report this source occurrence.
        return Err(FrontendError::other(span(start, start + bytes.len())));
    }
    // Require and consume the grammar token at the current position.
    let text = std::str::from_utf8(bytes).expect("token bytes were checked to contain only ASCII");
    neutral_core::allocation::text(text)
        .map_err(|_| FrontendError::record_limit_exceeded(span(start, start + bytes.len())))
}

/// Request-local decoded-string retention and optional cancellation policy.
#[derive(Clone, Copy)]
struct Retention<'a> {
    /// Maximum decoded UTF-8 scalar bytes before reserving string growth.
    string_bytes: usize,
    /// Optional successor cancellation signal checked inside comments and strings.
    cancellation: Option<&'a neutral_core::CancellationToken>,
}
impl Retention<'_> {
    /// Checks cancellation before fallibly reserving bounded token/trivia storage.
    fn reserve<T>(
        self,
        values: &mut Vec<T>,
        count: usize,
        index: usize,
    ) -> Result<(), FrontendError> {
        self.check(index)?;
        values
            .try_retain(count)
            .map_err(|_| FrontendError::record_limit_exceeded(span(index, index)))
    }
    /// Observes cancellation before any proportional retention or scan step.
    fn check(self, index: usize) -> Result<(), FrontendError> {
        // Check `self .cancellation .is_some_and(neutral_core::CancellationToken::is_cancelled)`
        // before entering this path.
        if self
            .cancellation
            .is_some_and(neutral_core::CancellationToken::is_cancelled)
        {
            Err(FrontendError::record_limit_exceeded(span(index, index)))
        } else {
            Ok(())
        }
    }
    /// Checks prospective scalar length before a fallible reservation and nonallocating push.
    fn push(self, value: &mut String, character: char, index: usize) -> Result<(), FrontendError> {
        self.check(index)?;
        // Check `value .len() .checked_add(character.len_utf8()) .is_none_or(|bytes| bytes >
        // self.string_bytes)` before entering this path.
        if value
            .len()
            .checked_add(character.len_utf8())
            .is_none_or(|bytes| bytes > self.string_bytes)
        {
            // Stop the frontend scan and report this source occurrence.
            return Err(FrontendError::record_limit_exceeded(span(index, index)));
        }
        value
            .try_retain(character.len_utf8())
            .map_err(|_| FrontendError::record_limit_exceeded(span(index, index)))?;
        // Append `character` to `value` in the current order.
        value.push(character);
        Ok(())
    }
}

/// Creates one raw token over an exact original-byte span.
fn token(kind: TokenKind, start: usize, end: usize) -> Token {
    Token {
        kind,
        span: span(start, end),
    }
}

#[cfg(test)]
#[path = "../../tests/frontend/lexer.rs"]
// Connect the tests module to this compiler stage.
mod tests;
