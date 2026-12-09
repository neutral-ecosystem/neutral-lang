// SPDX-License-Identifier: Apache-2.0

//! Current `/3` source, module and vocabulary companions.
//!
//! Derives complete module/import topology, logical source labels, original-byte
//! digests/lengths and vocabulary capture evidence from already-frozen inputs.
//! Disconnected/private-only modules remain present: these are complete project
//! companions, not a root-selected public projection or a request to read source.
//!
//! Imports are sorted to remove source ordering trivia while aliases remain in
//! private resolver state. Vocabulary byte lengths come from the exact matching
//! captured bundle, not authoring metadata. The caller precharges aggregate copy/
//! lookup work; these helpers use fallible retention and cancellation during copying.
//! Output still requires independent companion consistency validation by consumers.

use super::{E, Resolver, codes, fail, reserve, retain};
// Bring the `neutral_core::allocation::text` definitions into this module’s scope.
use neutral_core::allocation::text;
// Bring the `neutral_core::profile::V1_SOURCE_PROFILE` definitions into this module’s scope.
use neutral_core::profile::V1_SOURCE_PROFILE;
// Bring the `neutral_ir` definitions into this module’s scope.
use neutral_ir::{
    LogicalModuleIdentity,
    project::{ProjectModule, ProjectSource, ProjectVocabularySource},
};

/// Exact captured accounting and complete logical module topology.
pub(in super::super) struct CapturedCompanions {
    /// All modules, including disconnected and private-only units.
    pub(in super::super) modules: Vec<ProjectModule>,
    /// Logical source identities and byte lengths.
    pub(in super::super) sources: Vec<ProjectSource>,
    /// Exact locked vocabulary capture evidence.
    pub(in super::super) vocabulary_sources: Vec<ProjectVocabularySource>,
}
/// Derives checked captured companions without acquiring any input.
pub(in super::super) fn captured_companions(
    resolver: &Resolver<'_>,
) -> Result<CapturedCompanions, E> {
    // Use `resolver.captured` as the validated immutable project inputs.
    let captured = resolver.captured;
    // Initialize `modules` as an empty collection.
    let mut modules = Vec::new();
    // Initialize `sources` as an empty collection.
    let mut sources = Vec::new();
    // Reserve capacity before mutating the retained collection.
    reserve(&mut modules, captured.sources().len())?;
    reserve(&mut sources, captured.sources().len())?;
    // Visit each `s` from `captured.sources()` in its existing order.
    for s in captured.sources() {
        // Reject the input when `resolver.cancel` is cancelled.
        if resolver.cancel.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted this compiler
            // pass.
            return Err(fail(codes::CANCELLED, None));
        }
        // Initialize `imports` as an empty collection.
        let mut imports = Vec::new();
        // Visit each `e` from `resolver` in its existing order.
        for e in resolver
            .graph
            .edges()
            .iter()
            .filter(|e| e.from() == s.module_id())
        {
            // Reject the input when `resolver.cancel` is cancelled.
            if resolver.cancel.is_cancelled() {
                // Return the corresponding diagnostic because cancellation interrupted this
                // compiler pass.
                return Err(fail(codes::CANCELLED, None));
            }
            // Reserve capacity before mutating the retained collection.
            reserve(&mut imports, 1)?;
            // Append the constructed entry to `imports`.
            imports.push(retain(text(e.target()))?);
        }
        // Canonicalize the retained imports for this module before publishing its topology.
        imports.sort_unstable();
        // Keep exact captured evidence separate from logical topology; no host path is reconstructed.
        modules.push(ProjectModule {
            identity: LogicalModuleIdentity::new(
                retain(text(V1_SOURCE_PROFILE))?,
                retain(text(s.module_id()))?,
            ),
            imports,
        });
        // Append the constructed entry to `sources`.
        sources.push(ProjectSource {
            module: retain(text(s.module_id()))?,
            source_id: retain(text(s.source_id()))?,
            digest: s.digest(),
            byte_len: s.bytes().len() as u64,
        });
    }
    // Initialize `vocabulary_sources` as an empty collection.
    let mut vocabulary_sources = Vec::new();
    // Reserve capacity before mutating the retained collection.
    reserve(
        &mut vocabulary_sources,
        captured.catalogue().bundles().len(),
    )?;
    // Visit each `b` from `captured.catalogue().bundles()` in its existing order.
    for b in captured.catalogue().bundles() {
        // Reject the input when `resolver.cancel` is cancelled.
        if resolver.cancel.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted this compiler
            // pass.
            return Err(fail(codes::CANCELLED, None));
        }
        // Unpack the input into `Some(source)` before processing its components.
        let Some(source) = captured
            .vocabularies()
            .iter()
            .find(|v| v.lock().identity() == b.identity.identity())
        else {
            // A catalogue without its captured byte owner cannot yield honest derivation evidence.
            return Err(fail(codes::INCOMPATIBLE_VALUE, None));
        };
        // Append the constructed entry to `vocabulary_sources`.
        vocabulary_sources.push(ProjectVocabularySource {
            identity: retain(text(b.identity.identity()))?,
            version: retain(text(b.identity.version()))?,
            digest: b.identity.content_digest(),
            byte_len: source.bytes().len() as u64,
        });
    }
    Ok(CapturedCompanions {
        modules,
        sources,
        vocabulary_sources,
    })
}

#[cfg(test)]
#[path = "../../../../tests/nominal/companions.rs"]
// Connect the tests module to this compiler stage.
mod tests;
