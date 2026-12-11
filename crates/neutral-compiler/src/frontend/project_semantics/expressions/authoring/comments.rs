// SPDX-License-Identifier: Apache-2.0

//! Exact source comments attached to unit, declaration, and value boundaries.

use super::super::{Budget, parser, quoted};
use super::{
    AuthoringError, Comment, CommentAnchor, CommentPlacement, Declaration, NodeId, compiler_error,
};
use neutral_core::{
    ByteSpan,
    allocation::{RetainCapacity, text},
};

/// Atomic comment operation result.
type Result<T> = std::result::Result<T, AuthoringError>;

/// Exact source span of an authored value, before any normalization or expansion.
pub(super) struct ValueSpan {
    /// Stable model-local value identifier.
    pub id: NodeId,
    /// Original expression range.
    pub span: ByteSpan,
}

/// Scans only original lexical gaps, so literal text cannot become a comment.
pub(super) fn read(
    bytes: &[u8],
    declarations: &[(ByteSpan, Declaration)],
    values: &[ValueSpan],
    budget: &mut Budget<'_>,
) -> Result<Vec<Comment>> {
    let tokens = parser::lex(bytes, 0, budget).map_err(compiler_error)?;
    let prefix_end = tokens
        .iter()
        .filter(|token| token.spelling.starts_with(['\n', '\r']))
        .nth(1)
        .map_or(bytes.len() as u64, |token| token.span.start());
    let prefix_end = usize::try_from(prefix_end).map_err(|_| AuthoringError::Limit)?;
    let mut reader = CommentReader {
        bytes,
        declarations,
        values,
        prefix_end: Some(prefix_end),
        declaration: 0,
        trailing: None,
        comments: Vec::new(),
    };
    reader.scan(&tokens, 0, bytes.len(), 1, budget)?;
    budget
        .charge(reader.comments.len() as u64)
        .map_err(compiler_error)?;
    budget
        .retain::<Comment>(reader.comments.len())
        .map_err(compiler_error)?;
    reader
        .comments
        .sort_unstable_by_key(|(start, comment)| (comment.anchor, comment.placement, *start));
    let mut comments = Vec::new();
    comments
        .try_retain_exact(reader.comments.len())
        .map_err(|_| AuthoringError::Limit)?;
    comments.extend(reader.comments.into_iter().map(|(_, comment)| comment));
    Ok(comments)
}

/// Source-ordered scan with the current declaration and trailing comment run.
struct CommentReader<'a> {
    /// Complete original source buffer.
    bytes: &'a [u8],
    /// Original declarations in source order.
    declarations: &'a [(ByteSpan, Declaration)],
    /// Value boundaries, including expressions inside interpolation.
    values: &'a [ValueSpan],
    /// End byte of the module header or of its following uninterrupted comment run.
    prefix_end: Option<usize>,
    /// First declaration whose end has not been passed.
    declaration: usize,
    /// Previous trailing comment's declaration and end byte.
    trailing: Option<(NodeId, usize)>,
    /// Retained comments in original order.
    comments: Vec<(usize, Comment)>,
}

impl CommentReader<'_> {
    /// Scans lexical gaps and recursively visits interpolation insertion ranges.
    fn scan(
        &mut self,
        tokens: &[parser::Lex<'_>],
        mut start: usize,
        end: usize,
        depth: u64,
        budget: &mut Budget<'_>,
    ) -> Result<()> {
        if depth > budget.expression.syntax_depth {
            return Err(AuthoringError::Limit);
        }
        budget.charge(tokens.len() as u64).map_err(compiler_error)?;
        for token in tokens
            .iter()
            .filter(|token| !token.spelling.starts_with(['\n', '\r']))
        {
            let token_start =
                usize::try_from(token.span.start()).map_err(|_| AuthoringError::Limit)?;
            self.gap(start, token_start, budget)?;
            if token.spelling.starts_with("$\"") {
                let mut position = 2;
                while let Some((open, close)) =
                    parser::interpolation_next(token.spelling, position, budget)
                        .map_err(compiler_error)?
                {
                    let start = token_start + open + 2;
                    let end = token_start + close;
                    let inner = parser::lex(&self.bytes[start..end], start, budget)
                        .map_err(compiler_error)?;
                    self.scan(&inner, start, end, depth + 1, budget)?;
                    position = close + 1;
                }
            }
            start = usize::try_from(token.span.end()).map_err(|_| AuthoringError::Limit)?;
        }
        self.gap(start, end, budget)
    }

    /// Scans one gap between lexical tokens for complete comments.
    fn gap(&mut self, mut start: usize, end: usize, budget: &mut Budget<'_>) -> Result<()> {
        let left = start as u64;
        while start < end {
            budget.charge(1).map_err(compiler_error)?;
            if self.bytes[start].is_ascii_whitespace() {
                start += 1;
                continue;
            }
            let length = comment_end(&self.bytes[start..end], budget)?;
            let finish = start + length;
            let (anchor, placement) = self.anchor(start, finish, (left, end as u64), budget)?;
            let spelling = std::str::from_utf8(&self.bytes[start..finish])
                .map_err(|_| AuthoringError::NotEditable)?;
            budget.bytes(length as u64).map_err(compiler_error)?;
            budget
                .retain::<(usize, Comment)>(1)
                .map_err(compiler_error)?;
            self.comments
                .try_retain(1)
                .map_err(|_| AuthoringError::Limit)?;
            self.comments.push((
                start,
                Comment {
                    anchor,
                    placement,
                    text: text(spelling).map_err(|_| AuthoringError::Limit)?,
                },
            ));
            start = finish;
        }
        Ok(())
    }

    /// Attaches whole-line comments to the next declaration and trailing runs to the previous one.
    fn anchor(
        &mut self,
        start: usize,
        end: usize,
        gap: (u64, u64),
        budget: &mut Budget<'_>,
    ) -> Result<(CommentAnchor, CommentPlacement)> {
        use CommentAnchor::{Declaration, Unit};
        use CommentPlacement::{After, Before};
        if let Some(prefix_end) = self.prefix_end.take()
            && let Some(gap) = self.bytes.get(prefix_end..start)
        {
            budget.charge(gap.len() as u64).map_err(compiler_error)?;
            if trailing_gap(gap, 1) {
                self.prefix_end = Some(end);
                return Ok((Unit, Before));
            }
        }
        while self
            .declarations
            .get(self.declaration)
            .is_some_and(|(span, _)| span.end() <= start as u64)
        {
            budget.charge(1).map_err(compiler_error)?;
            self.declaration += 1;
        }
        let next = self.declarations.get(self.declaration);
        if let Some((_, declaration)) = next.filter(|(span, _)| span.start() < end as u64) {
            return Ok(self
                .value_anchor(gap, budget)?
                .unwrap_or((Declaration(declaration.id), Before)));
        }
        if let Some((span, previous)) = self
            .declaration
            .checked_sub(1)
            .and_then(|index| self.declarations.get(index))
        {
            let previous_end = usize::try_from(span.end()).map_err(|_| AuthoringError::Limit)?;
            let (from, allowed_lines) = self
                .trailing
                .filter(|&(id, _)| id == previous.id)
                .map_or((previous_end, 0), |(_, end)| (end, 1));
            let gap = &self.bytes[from..start];
            budget.charge(gap.len() as u64).map_err(compiler_error)?;
            if trailing_gap(gap, allowed_lines) {
                self.trailing = Some((previous.id, end));
                return Ok((Declaration(previous.id), After));
            }
        }
        self.trailing = None;
        Ok(next.map_or((Unit, After), |(_, declaration)| {
            (Declaration(declaration.id), Before)
        }))
    }

    /// Selects the outermost value at a shared before or after token boundary.
    fn value_anchor(
        &self,
        (left, right): (u64, u64),
        budget: &mut Budget<'_>,
    ) -> Result<Option<(CommentAnchor, CommentPlacement)>> {
        use CommentPlacement::{After, Before};
        budget
            .charge(self.values.len() as u64 * 2)
            .map_err(compiler_error)?;
        if let Some(value) = self
            .values
            .iter()
            .filter(|value| value.span.start() == right)
            .max_by_key(|value| value.span.end())
        {
            return Ok(Some((CommentAnchor::Value(value.id), Before)));
        }
        Ok(self
            .values
            .iter()
            .filter(|value| value.span.end() == left)
            .min_by_key(|value| value.span.start())
            .map(|value| (CommentAnchor::Value(value.id), After)))
    }
}

/// Counts physical newlines in intervening whitespace, treating CRLF as one.
fn trailing_gap(bytes: &[u8], allowed: usize) -> bool {
    let mut lines = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        if !byte.is_ascii_whitespace() {
            return false;
        }
        if byte == b'\r'
            || (byte == b'\n' && index.checked_sub(1).is_none_or(|i| bytes[i] != b'\r'))
        {
            lines += 1;
        }
    }
    lines <= allowed
}

/// Validates that edited text has exactly one complete comment and no trailing input.
pub(super) fn validate(value: &str, budget: &mut Budget<'_>) -> Result<()> {
    if comment_end(value.as_bytes(), budget)? != value.len() {
        return Err(AuthoringError::InvalidModel);
    }
    Ok(())
}

/// Finds the end of one comment using the compiler's lexical boundaries.
fn comment_end(bytes: &[u8], budget: &mut Budget<'_>) -> Result<usize> {
    let step = &mut || budget.charge(1);
    if bytes.starts_with(b"//") {
        quoted::line_comment_end(bytes, 0, step).map_err(compiler_error)
    } else if bytes.starts_with(b"/*") {
        quoted::block_comment_end(bytes, 0, step).map_err(|error| {
            if error.code == super::super::ec::EXP_SYNTAX {
                AuthoringError::InvalidModel
            } else {
                compiler_error(error)
            }
        })
    } else {
        Err(AuthoringError::InvalidModel)
    }
}
