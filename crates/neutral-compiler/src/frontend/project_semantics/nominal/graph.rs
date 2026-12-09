// SPDX-License-Identifier: Apache-2.0

//! Current `/3` graph retention over explicitly captured source headers.
//!
//! Scans all supplied header prefixes before validating edges, preserving syntax-
//! first failure precedence in canonical capture order. Every import must name an
//! existing distinct module with a unique target and noncolliding local alias.
//! The retained graph includes disconnected units; imports never fetch new input.
//!
//! Logical import cycles are allowed within the independent SCC size bound.
//! Iterative Kosaraju passes use forward/reverse numeric adjacency only for that
//! check; semantic value/default cycles are different errors handled later. The
//! graph publishes one canonical import list rather than an additional persistent
//! condensation model. Traversal/retention are bounded and cancellation-aware.
//!
//! Only header prefixes enter the shared raw lexer, so its narrower punctuation
//! grammar cannot accidentally reject expression operators inside declarations.

use super::{CapturedCompositionProject, E, codes, fail, reserve, retain};
// Bring the `crate::frontend` definitions into this module’s scope.
use crate::frontend::{GraphSyntaxErrorKind, scan_graph_source_bounded};
// Bring the `neutral_core` definitions into this module’s scope.
use neutral_core::{CancellationToken, SourceLocation, allocation::text};

/// Private complete topology; SCC traversal validates bounds without retaining a second graph projection.
pub(in super::super) struct Graph {
    /// Canonical validated imports, with exact source-local aliases.
    edges: Vec<Import>,
}
impl Graph {
    /// Borrows canonical complete imports without allocation.
    pub(in super::super) fn edges(&self) -> &[Import] {
        &self.edges
    }
}
/// One retained import; all strings are built through checked fallible reservations.
pub(in super::super) struct Import {
    /// Logical importing module, not a host path.
    from: String,
    /// Exact captured target module.
    target: String,
    /// Source-local import qualifier.
    alias: String,
}
impl Import {
    /// Returns the logical importing module.
    pub(in super::super) fn from(&self) -> &str {
        &self.from
    }
    /// Returns the logical target module.
    pub(in super::super) fn target(&self) -> &str {
        &self.target
    }
    /// Returns the local qualifier without making it semantic identity.
    pub(in super::super) fn alias(&self) -> &str {
        &self.alias
    }
}

/// Scans only explicit current header syntax before retaining import topology.
pub(in super::super) fn build_expression(
    captured: &CapturedCompositionProject,
    cancel: &CancellationToken,
) -> Result<Graph, E> {
    // Compute the applicable request limits from `captured.limits().values()`.
    let limits = captured.limits().values();
    // Compute the accumulated or remaining work allowance from
    // `captured.composition_limits().work`.
    let mut work = captured.composition_limits().work;
    // Separate passes keep later missing-target failures from masking malformed headers in another unit.
    let syntax = scan(captured, &mut work, cancel)?;
    // Unpack the input into `(mut edges, positions)` before processing its components.
    let (mut edges, positions) = imports(captured, &syntax, &mut work, cancel)?;
    scc(
        captured.sources().len(),
        &positions,
        limits.scc_units,
        &mut work,
        cancel,
    )?;
    // Debit traversal work and observe cancellation before continuing.
    charge(&mut work, edges.len() as u64, cancel)?;
    // Order import edges by importer, target and alias before exposing the graph to resolution.
    edges.sort_unstable_by(|a, b| {
        (&a.from, &a.target, &a.alias).cmp(&(&b.from, &b.target, &b.alias))
    });
    // Debit traversal work and observe cancellation before continuing.
    charge(&mut work, 1, cancel)?;
    Ok(Graph { edges })
}

/// Scans all units before edge validation, preserving syntax-first diagnostic precedence and count bounds.
fn scan(
    captured: &CapturedCompositionProject,
    work: &mut u64,
    cancel: &CancellationToken,
) -> Result<Vec<crate::frontend::GraphSourceSyntax>, E> {
    // Compute the applicable request limits from `captured.limits().values()`.
    let limits = captured.limits().values();
    // Accumulate the result locally before handing it to the caller.
    let mut result = Vec::new();
    // Initialize the first to `None` before inspection begins.
    let mut first = None;
    // Initialize the errors to `0_u64` before inspection begins.
    let mut errors = 0_u64;
    // Initialize the edge count to `0_u64` before inspection begins.
    let mut edge_count = 0_u64;
    // Visit each `source` from `captured.sources()` in its existing order.
    for source in captured.sources() {
        // Debit traversal work and observe cancellation before continuing.
        charge(work, source.bytes().len() as u64 + 1, cancel)?;
        // Compute the byte buffer for this step from `source.bytes()`.
        let bytes = source.bytes();
        // Borrow `bytes[..header_end(bytes)]` for use as the byte buffer for this step.
        let bytes = &bytes[..header_end(bytes)];
        // Assemble the source syntax before semantic validation from the following inputs.
        let syntax = scan_graph_source_bounded(
            bytes,
            source.module_id(),
            limits.imports_per_module,
            usize::try_from(captured.composition_limits().json.string_bytes())
                .unwrap_or(usize::MAX),
            Some(cancel),
        )
        .map_err(|error| {
            fail(
                // Handle the case where `cancel` is cancelled.
                if cancel.is_cancelled() {
                    codes::CANCELLED
                // Handle the case where `error.kind` equals `GraphSyntaxErrorKind::LimitExceeded`.
                } else if error.kind == GraphSyntaxErrorKind::LimitExceeded {
                    codes::LIMIT
                } else {
                    codes::INVALID_SOURCE
                },
                Some(SourceLocation::new(source.digest(), error.span)),
            )
        });
        // Select the rule for the current form of `syntax`.
        match syntax {
            // Return the completed `syntax` to the caller.
            Ok(syntax) => {
                // Set `edge_count` from `edge_count`.
                edge_count = edge_count
                    .checked_add(syntax.imports.len() as u64)
                    .ok_or(fail(codes::LIMIT, None))?;
                // Handle the case where `edge_count` exceeds `limits.import_edges`.
                if edge_count > limits.import_edges {
                    record_error(
                        &mut first,
                        &mut errors,
                        limits.diagnostics,
                        fail(
                            codes::LIMIT,
                            Some(SourceLocation::new(source.digest(), syntax.header_span)),
                        ),
                    )?;
                }
                // Reserve capacity before mutating the retained collection.
                reserve(&mut result, 1)?;
                // Append `syntax` to `result` in the current order.
                result.push(syntax);
            }
            Err(error) => {
                // Handle the case where `error.code` equals `codes::CANCELLED`.
                if error.code == codes::CANCELLED {
                    return Err(error);
                }
                record_error(&mut first, &mut errors, limits.diagnostics, error)?;
            }
        }
    }
    // Use the error when `first` supplies it.
    if let Some(error) = first {
        return Err(error);
    }
    // Return the completed `result` to the caller.
    Ok(result)
}

/// Locates the original header prefix, skipping exact trivia without rewriting captured bytes.
fn header_end(bytes: &[u8]) -> usize {
    // Stop before the first declaration without rewriting bytes, preserving offsets for header diagnostics.
    let mut i = 0;
    // Repeat until a branch reaches the completion or failure condition.
    loop {
        // Continue the traversal while `i` is below `bytes.len()`.
        while i < bytes.len() {
            // Check `bytes[i].is_ascii_whitespace()` before entering this path.
            if bytes[i].is_ascii_whitespace() {
                // Advance `i` past the consumed input.
                i += 1;
            } else if bytes[i..].starts_with(b"//") {
                // Advance to the next physical line ending while keeping comment contents opaque.
                i = line_comment_end(bytes, i);
            } else if bytes[i..].starts_with(b"/*") {
                // Advance through the complete block comment before examining surrounding tokens.
                i = block_comment_end(bytes, i);
            } else {
                break;
            }
        }
        // Save the first byte or token so the resulting occurrence can retain its original range.
        let start = i;
        // Read the first word of the physical line before deciding whether it belongs to the graph
        // header.
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            // Advance `i` past the consumed input.
            i += 1;
        }
        // Check `!matches!(&bytes[start..i], b"neu" | b"module" | b"use" | b"import")` before
        // entering this path.
        if !matches!(&bytes[start..i], b"neu" | b"module" | b"use" | b"import") {
            return start;
        }
        // Scan the header line until its physical terminator while respecting comment and literal
        // boundaries.
        while i < bytes.len() && !matches!(bytes[i], b'\n' | b'\r') {
            // Check `bytes[i..].starts_with(b"//")` before entering this path.
            if bytes[i..].starts_with(b"//") {
                // Advance to the next physical line ending while keeping comment contents opaque.
                i = line_comment_end(bytes, i);
            // Handle the case where `bytes[i]` equals `b'"'`.
            } else if bytes[i] == b'"' {
                // Advance `i` past the consumed input.
                i += 1;
                // Keep the opening literal and escaped bytes inside the header slice until its
                // closing quote.
                while i < bytes.len() && bytes[i] != b'"' {
                    // Handle the case where `bytes[i]` equals `b'\\'`.
                    if bytes[i] == b'\\' {
                        // Advance `i` past the consumed input.
                        i += 1;
                    }
                    i += 1;
                }
                // Set `i` from `(i + 1).min(bytes.len())`.
                i = (i + 1).min(bytes.len());
            } else if bytes[i..].starts_with(b"/*") {
                // Advance through the complete block comment before examining surrounding tokens.
                i = block_comment_end(bytes, i);
            } else {
                // Advance `i` past the consumed input.
                i += 1;
            }
        }
    }
}

/// Stops at either physical line-ending byte, leaving it for the caller.
fn line_comment_end(bytes: &[u8], mut index: usize) -> usize {
    // Advance the scan while `index < bytes.len() && !matches!(bytes[index], b'\n' | b'\r')`
    // holds.
    while index < bytes.len() && !matches!(bytes[index], b'\n' | b'\r') {
        // Advance `index` past the consumed input.
        index += 1;
    }
    index
}

/// Retains the complete comment prefix so the graph lexer can diagnose a missing close.
fn block_comment_end(bytes: &[u8], start: usize) -> usize {
    // Begin checking comment contents after the two-byte opening delimiter.
    let mut index = start + 2;
    // Advance to the closing comment marker or keep the entire remainder for the lexer’s
    // diagnostic.
    while index < bytes.len() && !bytes[index..].starts_with(b"*/") {
        // Advance `index` past the consumed input.
        index += 1;
    }
    (index + 2).min(bytes.len())
}

/// Unpublished logical imports plus numeric edges for the bounded SCC traversal.
type Assembly = (Vec<Import>, Vec<(usize, usize)>);

/// Checks every edge in source order before returning complete topology; failed aliases still participate in diagnostics.
fn imports(
    captured: &CapturedCompositionProject,
    syntaxes: &[crate::frontend::GraphSourceSyntax],
    work: &mut u64,
    cancel: &CancellationToken,
) -> Result<Assembly, E> {
    // Compute the applicable request limits from `captured.limits().values()`.
    let limits = captured.limits().values();
    // Collect validated logical imports independently of the numeric adjacency used for cycle
    // checks.
    let mut edges = Vec::new();
    // Initialize `positions` as an empty collection.
    let mut positions = Vec::new();
    // Initialize the first to `None` before inspection begins.
    let mut first = None;
    // Initialize the errors to `0_u64` before inspection begins.
    let mut errors = 0_u64;
    // Visit each `(from, (source, syntax))` from
    // `captured.sources().iter().zip(syntaxes).enumerate()` in its existing order.
    for (from, (source, syntax)) in captured.sources().iter().zip(syntaxes).enumerate() {
        // Compute the own name from `source.module_id().rsplit("::").next().unwrap_or("")`.
        let own_name = source.module_id().rsplit("::").next().unwrap_or("");
        // Initialize `aliases` as an empty collection.
        let mut aliases = Vec::new();
        // Reserve capacity before mutating the retained collection.
        reserve(&mut aliases, syntax.vocabulary_aliases.len())?;
        // Append the selected entries to `aliases` in their existing order.
        aliases.extend(syntax.vocabulary_aliases.iter().map(String::as_str));
        // Initialize `targets` as an empty collection.
        let mut targets: Vec<&str> = Vec::new();
        // Reserve capacity before mutating the retained collection.
        reserve(&mut targets, syntax.imports.len())?;
        // Visit each `import` from `&syntax.imports` in its existing order.
        for import in &syntax.imports {
            // Debit traversal work and observe cancellation before continuing.
            charge(
                work,
                aliases.len() as u64 + targets.len() as u64 + 1,
                cancel,
            )?;
            // Associate the original source identity with the checked byte range.
            let location = Some(SourceLocation::new(source.digest(), import.span));
            // Compute the duplicate from `targets.contains(&import.target.as_str())`.
            let duplicate = targets.contains(&import.target.as_str());
            // Check `!duplicate` before entering this path.
            if !duplicate {
                // Append the constructed entry to `targets`.
                targets.push(&import.target);
            }
            // Compute the collision for the current operation.
            let collision = import.alias == own_name || aliases.contains(&import.alias.as_str());
            // Check `!duplicate && import.target != source.module_id() && !collision` before
            // entering this path.
            if !duplicate && import.target != source.module_id() && !collision {
                // Reserve capacity before mutating the retained collection.
                reserve(&mut aliases, 1)?;
                // Append the constructed entry to `aliases`.
                aliases.push(import.alias.as_str());
            }
            // Use `captured` as the target.
            let to = captured
                .sources()
                .binary_search_by(|s| s.module_id().cmp(&import.target));
            // Check `duplicate || import.target == source.module_id() || collision || to.is_err()`
            // before entering this path.
            if duplicate || import.target == source.module_id() || collision || to.is_err() {
                record_error(
                    &mut first,
                    &mut errors,
                    limits.diagnostics,
                    fail(codes::INVALID_SOURCE, location),
                )?;
                continue;
            }
            // Reserve capacity before mutating the retained collection.
            reserve(&mut edges, 1)?;
            reserve(&mut positions, 1)?;
            // Append the constructed entry to `edges`.
            edges.push(Import {
                from: retain(text(source.module_id()))?,
                target: retain(text(&import.target))?,
                alias: retain(text(&import.alias))?,
            });
            // Append the constructed entry to `positions`.
            positions.push((from, to.or(Err(fail(codes::INVALID_SOURCE, location)))?));
        }
    }
    // Use the error when `first` supplies it.
    if let Some(error) = first {
        return Err(error);
    }
    Ok((edges, positions))
}

/// Retains only the first canonical diagnostic while bounding the complete failing set without allocation.
fn record_error(first: &mut Option<E>, count: &mut u64, limit: u64, error: E) -> Result<(), E> {
    *count = count
        .checked_add(1)
        .ok_or_else(|| fail(codes::LIMIT, None))?;
    // Reject the input when `*count` exceeds `limit`.
    if *count > limit {
        // Return the corresponding diagnostic because the current pass exceeded its resource
        // allowance.
        return Err(fail(codes::LIMIT, None));
    }
    // Handle the case where `first` is absent.
    if first.is_none() {
        *first = Some(error);
    }
    Ok(())
}

/// Charges traversal before retention and checks cancellation at every graph boundary.
fn charge(work: &mut u64, count: u64, cancel: &CancellationToken) -> Result<(), E> {
    // Reject the input when `cancel` is cancelled.
    if cancel.is_cancelled() {
        // Return the corresponding diagnostic because cancellation interrupted this compiler pass.
        return Err(fail(codes::CANCELLED, None));
    }
    *work = work
        .checked_sub(count)
        .ok_or_else(|| fail(codes::LIMIT, None))?;
    Ok(())
}

/// Validates SCC sizes using iterative Kosaraju passes; loops never recurse on the Rust stack.
fn scc(
    count: usize,
    edges: &[(usize, usize)],
    limit: u64,
    work: &mut u64,
    cancel: &CancellationToken,
) -> Result<(), E> {
    // Debit traversal work and observe cancellation before continuing.
    charge(work, count as u64, cancel)?;
    // Initialize `forward` as an empty collection.
    let mut forward: Vec<Vec<usize>> = Vec::new();
    // Initialize `reverse` as an empty collection.
    let mut reverse: Vec<Vec<usize>> = Vec::new();
    // Reserve capacity before mutating the retained collection.
    reserve(&mut forward, count)?;
    reserve(&mut reverse, count)?;
    forward.resize_with(count, Vec::new);
    reverse.resize_with(count, Vec::new);
    // Visit each `&(from, to)` from `edges` in its existing order.
    for &(from, to) in edges {
        // Debit traversal work and observe cancellation before continuing.
        charge(work, 1, cancel)?;
        // Reserve capacity before mutating the retained collection.
        reserve(&mut forward[from], 1)?;
        reserve(&mut reverse[to], 1)?;
        forward[from].push(to);
        reverse[to].push(from);
    }
    // Initialize `seen` as an empty collection.
    let mut seen = Vec::new();
    // Reserve capacity before mutating the retained collection.
    reserve(&mut seen, count)?;
    seen.resize(count, false);
    // Initialize `finishing` as an empty collection.
    let mut finishing = Vec::new();
    // Initialize `frames` as an empty collection.
    let mut frames = Vec::new();
    // Reserve capacity before mutating the retained collection.
    reserve(&mut finishing, count)?;
    reserve(&mut frames, count)?;
    // Visit each `root` from `0..count` in its existing order.
    for root in 0..count {
        // Debit traversal work and observe cancellation before continuing.
        charge(work, 1, cancel)?;
        // Check `seen[root]` before entering this path.
        if seen[root] {
            continue;
        }
        // Set `seen[root]` from `true`.
        seen[root] = true;
        // Append the constructed entry to `frames`.
        frames.push((root, 0));
        // Check for the `Some((node, child))` form before entering this branch.
        while let Some((node, child)) = frames.last_mut() {
            // Debit traversal work and observe cancellation before continuing.
            charge(work, 1, cancel)?;
            // Check for the `Some(&next)` form before entering this branch.
            if let Some(&next) = forward[*node].get(*child) {
                *child += 1;
                // Check `!seen[next]` before entering this path.
                if !seen[next] {
                    // Set `seen[next]` from `true`.
                    seen[next] = true;
                    // Append the constructed entry to `frames`.
                    frames.push((next, 0));
                }
            } else {
                // Append the constructed entry to `finishing`.
                finishing.push(*node);
                // Remove the last entry from `frames`.
                frames.pop();
            }
        }
    }
    seen.fill(false);
    // Reverse finishing order on the reversed graph visits exactly one SCC at a time.
    let mut stack = Vec::new();
    // Reserve capacity before mutating the retained collection.
    reserve(&mut stack, count)?;
    // Visit each `&root` from `finishing.iter().rev()` in its existing order.
    for &root in finishing.iter().rev() {
        // Debit traversal work and observe cancellation before continuing.
        charge(work, 1, cancel)?;
        // Check `seen[root]` before entering this path.
        if seen[root] {
            continue;
        }
        // Set `seen[root]` from `true`.
        seen[root] = true;
        // Append `root` to `stack` in the current order.
        stack.push(root);
        // Initialize the size to `0_u64` before inspection begins.
        let mut size = 0_u64;
        // Use the node when `stack.pop()` supplies it.
        while let Some(node) = stack.pop() {
            // Debit traversal work and observe cancellation before continuing.
            charge(work, 1, cancel)?;
            // Accumulate the current change in the size.
            size += 1;
            // Reject the input when `size` exceeds `limit`.
            if size > limit {
                // Return the corresponding diagnostic because the current pass exceeded its
                // resource allowance.
                return Err(fail(codes::LIMIT, None));
            }
            // Visit each `&next` from `&reverse[node]` in its existing order.
            for &next in &reverse[node] {
                // Debit traversal work and observe cancellation before continuing.
                charge(work, 1, cancel)?;
                // Check `!seen[next]` before entering this path.
                if !seen[next] {
                    // Set `seen[next]` from `true`.
                    seen[next] = true;
                    // Append `next` to `stack` in the current order.
                    stack.push(next);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/graph/mod.rs"]
// Connect the tests module to this compiler stage.
mod tests;
