// SPDX-License-Identifier: Apache-2.0

//! Borrowed identity projections from successfully frozen capture, without recapture or I/O.
//!
//! Capture already owns immutable, canonically ordered bytes and verified lock
//! facts. This module projects borrowed labels, digests, lengths and revisions into
//! the IR identity API rather than rehashing content or rebuilding a request.
//! Small fallibly allocated vectors hold the projections; source/bundle contents
//! and feature strings remain borrowed from capture for the duration of framing.
//!
//! Capture-control tuple order is a frozen derivation contract. These controls
//! affect processing context, not normalized logical meaning. Projection validates
//! its independent count policy and cancellation; the identity writer separately
//! enforces transcript byte/frame budgets. A hash records supplied facts rather
//! than authenticating a producer or granting access to an external source.

use crate::{CapturedInputs, CapturedProjectSource, CapturedProjectVocabulary};
// Bring the `neutral_core::CancellationToken` definitions into this module’s scope.
use neutral_core::CancellationToken;
// Bring the `neutral_core::allocation::RetainCapacity` definitions into this module’s scope.
use neutral_core::allocation::RetainCapacity;
// Bring the `neutral_ir::project_identity` definitions into this module’s scope.
use neutral_ir::project_identity::{
    CapturedIdentitySource, CapturedIdentityVocabulary, IdentityError, IdentityLimits,
    MAX_TRANSCRIPT_NODES,
};

impl CapturedInputs {
    /// Projects all explicit acceptance controls into the frozen derivation transcript order.
    #[must_use]
    pub fn identity_capture_limits(
        &self,
    ) -> [u64; neutral_ir::project_identity::CAPTURE_LIMIT_TAGS.len()] {
        // Derive `value` from `self.limits().values()`.
        let value = self.limits().values();
        [
            value.total_source_bytes,
            value.source_bytes_per_unit,
            value.source_units,
            value.source_id_bytes,
            value.module_id_bytes,
            value.vocabulary_units,
            value.vocabulary_bytes_per_unit,
            value.total_vocabulary_bytes,
            value.imports_per_module,
            value.import_edges,
            value.scc_units,
            value.declarations,
            value.diagnostics,
            value.output_bytes,
        ]
    }
}

/// Bounded borrowed projection buffers for current captured source/vocabulary identity.
type CaptureFacts<'a> = (
    Vec<CapturedIdentitySource<'a>>,
    Vec<CapturedIdentityVocabulary<'a>>,
);

/// Projects only verified immutable capture facts, enforcing independent bounds before reservation.
pub(crate) fn capture_facts<'a>(
    captured_sources: &'a [CapturedProjectSource],
    captured_vocabularies: &'a [CapturedProjectVocabulary],
    limits: IdentityLimits,
    cancellation: &CancellationToken,
) -> Result<CaptureFacts<'a>, IdentityError> {
    // Reject the input when `cancellation` is cancelled.
    if cancellation.is_cancelled() {
        // Return the corresponding diagnostic because cancellation interrupted the request.
        return Err(IdentityError::Cancelled);
    }
    if limits.bytes == 0
        || limits.nodes == 0
        || captured_sources.len() as u64 > limits.nodes.min(MAX_TRANSCRIPT_NODES)
        || captured_vocabularies.len() as u64 > limits.nodes.min(MAX_TRANSCRIPT_NODES)
    {
        // Return the corresponding diagnostic because an applicable validation or allocation limit
        // has been exceeded.
        return Err(IdentityError::Limit);
    }
    // Initialize `sources` as an empty collection.
    let mut sources = Vec::new();
    // Reserve projection slots only; immutable source storage is never copied into this buffer.
    sources
        .try_retain(captured_sources.len())
        .map_err(|_| IdentityError::Limit)?;
    // Visit each `source` from `captured_sources` in its existing order.
    for source in captured_sources {
        // Reject the input when `cancellation` is cancelled.
        if cancellation.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted the request.
            return Err(IdentityError::Cancelled);
        }
        // Append the constructed entry to `sources`.
        sources.push(CapturedIdentitySource {
            module: source.module_id(),
            source_id: source.source_id(),
            digest: source.digest(),
            byte_len: source.bytes().len() as u64,
        });
    }
    // Initialize `vocabularies` as an empty collection.
    let mut vocabularies = Vec::new();
    vocabularies
        .try_retain(captured_vocabularies.len())
        .map_err(|_| IdentityError::Limit)?;
    // Visit each `vocabulary` from `captured_vocabularies` in its existing order.
    for vocabulary in captured_vocabularies {
        // Reject the input when `cancellation` is cancelled.
        if cancellation.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted the request.
            return Err(IdentityError::Cancelled);
        }
        // Compute the exact vocabulary revision and byte digest from `vocabulary.lock()`.
        let lock = vocabulary.lock();
        // Append the constructed entry to `vocabularies`.
        vocabularies.push(CapturedIdentityVocabulary {
            identity: lock.identity(),
            version: lock.version(),
            encoding_version: lock.encoding_version(),
            schema_version: lock.schema_version(),
            digest: lock.content_digest(),
            byte_len: vocabulary.bytes().len() as u64,
            required_features: lock.required_features(),
        });
    }
    Ok((sources, vocabularies))
}
