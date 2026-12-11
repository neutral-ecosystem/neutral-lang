// SPDX-License-Identifier: Apache-2.0

//! Private current-source integrity and closed nominal catalogue capture.
//!
//! Sources are captured and their headers checked, not semantically compiled.
//! Publication requires the entire locked vocabulary closure to pass schema,
//! dependency, public-type, default and restriction validation. No resolver,
//! path, URL, environment or failed old-schema retry participates in capture.
//!
//! The expression capture boundary selects the accepted envelope/features before
//! entering these shared phases. Integrity/header checks precede catalogue closure:
//! source `use` identities are roots, but all required transitive locks must be
//! present exactly. Extra/missing/conflicting inputs fail instead of triggering
//! registry resolution. Module-local aliases are retained separately from owners.
//!
//! Publication shares verified original bytes, the validated catalogue, policies
//! and aliases only after the whole request succeeds. Replay explicitly copies
//! those exact inputs into a new request with a new cancellation token; it neither
//! substitutes current disk contents nor reuses semantic success as new authority.
//! Debug projections expose counts rather than raw source/private contract text.

use super::{
    CapturedInputs, CapturedProjectRequest, CapturedProjectSource, CapturedProjectVocabulary,
    ProjectCaptureCheckpoint, ProjectCaptureError, ProjectCaptureLimits,
    ProjectCaptureResourceFacts, capture_cancelled, freeze_project,
    scan_vocabulary_requirements_policy, validate_envelope_version, validate_headers_policy,
    validate_sources_cancellable, validate_vocabularies_cancellable,
};
// Bring the `neutral_core::allocation::Shared as Arc` definitions into this module’s scope.
use neutral_core::allocation::Shared as Arc;
// Bring the `neutral_core::allocation` definitions into this module’s scope.
use neutral_core::allocation::{RetainCapacity, TryClone, text};
// Bring the `neutral_core::ordered::OrderedMap` definitions into this module’s scope.
use neutral_core::ordered::OrderedMap;
// Bring the `neutral_core` definitions into this module’s scope.
use neutral_core::{CancellationToken, profile::LanguageProfile};
// Bring the `neutral_ir::VocabularyIdentity` definitions into this module’s scope.
use neutral_ir::VocabularyIdentity;
// Bring the `neutral_vocabulary::composition` definitions into this module’s scope.
use neutral_vocabulary::composition::{
    CapturedCompositionBundle, CompositionError, CompositionLimits, MAX_CAPTURED_BYTES, MAX_WORK,
    ValidatedComposition, validate_composition_closure,
};

/// Closed successor request with explicit feature selection and independent policy.
///
/// This is a private current capture phase. A validated catalogue is not a
/// compiled project or independently checked artifact.
#[derive(Clone)]
pub(crate) struct CapturedCompositionProjectRequest {
    /// Exact bytes, locks and existing capture policy, never acquisition instructions.
    envelope: CapturedProjectRequest,
    /// Caller-supplied feature set; validated exactly, never sorted or inferred.
    required_features: Vec<String>,
    /// Independent catalogue, default and dependency resource policy.
    composition_limits: CompositionLimits,
}

impl CapturedCompositionProjectRequest {
    /// Creates an explicit data-only request; validation happens at capture, not construction.
    #[must_use]
    pub fn new(
        envelope: CapturedProjectRequest,
        required_features: Vec<String>,
        composition_limits: CompositionLimits,
    ) -> Self {
        Self {
            envelope,
            required_features,
            composition_limits,
        }
    }
}

impl std::fmt::Debug for CapturedCompositionProjectRequest {
    /// Logs counts only; captured bytes and host correlation text must not enter diagnostics.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CapturedCompositionProjectRequest")
            .field("sources", &self.envelope.sources.len())
            .field("vocabularies", &self.envelope.vocabularies.len())
            .field("features", &self.required_features.len())
            .finish_non_exhaustive()
    }
}

/// Private captured bytes and checked nominal catalogue shared by current compilation.
#[derive(Clone)]
pub(crate) struct CapturedCompositionProject {
    /// Reuses exact byte ownership only; never exposes a downcast to the /1 compiler.
    pub(super) captured: CapturedInputs,
    /// Fully checked transitive vocabulary contracts shared with independent consumers.
    catalogue: Arc<ValidatedComposition>,
    /// Independent policy preserved for replay and later compilation.
    composition_limits: CompositionLimits,
    /// Module-local alias -> canonical vocabulary identity; no alias enters a type owner.
    aliases: Arc<OrderedMap<String, OrderedMap<String, String>>>,
    /// Exact selected feature set, immutable and retained independently of source syntax.
    required_features: Arc<Vec<String>>,
}

impl std::fmt::Debug for CapturedCompositionProject {
    /// Excludes source bytes, private contracts, aliases and host paths from debug output.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CapturedCompositionProject")
            .field("resources", &self.captured.resource_facts())
            .finish_non_exhaustive()
    }
}

impl CapturedCompositionProject {
    /// Returns complete exact sources in canonical module/source order, including private units.
    #[must_use]
    pub fn sources(&self) -> &[CapturedProjectSource] {
        self.captured.sources()
    }

    /// Returns the exact transitive lock cover in canonical identity order.
    #[must_use]
    pub fn vocabularies(&self) -> &[CapturedProjectVocabulary] {
        self.captured.vocabularies()
    }

    /// Returns existing independent capture policy without mutable cancellation state.
    #[must_use]
    pub const fn limits(&self) -> ProjectCaptureLimits {
        self.captured.limits()
    }

    /// Returns explicit capture controls in the immutable derivation transcript order.
    #[must_use]
    pub fn identity_capture_limits(
        &self,
    ) -> [u64; neutral_ir::project_identity::CAPTURE_LIMIT_TAGS.len()] {
        self.captured.identity_capture_limits()
    }

    /// Returns every independent composition budget, preserved exactly for replay.
    #[must_use]
    pub const fn composition_limits(&self) -> CompositionLimits {
        self.composition_limits
    }

    /// Shares the already retained exact feature set without copying host strings.
    pub(crate) fn shared_features(&self) -> Arc<Vec<String>> {
        self.required_features.clone()
    }

    /// Returns exact accepted source and complete-closure byte/count facts.
    #[must_use]
    pub const fn resource_facts(&self) -> ProjectCaptureResourceFacts {
        self.captured.resource_facts()
    }

    /// Shares validated contracts without reparsing input, copying defaults or linking a reader.
    #[must_use]
    pub fn catalogue(&self) -> Arc<ValidatedComposition> {
        Arc::clone(&self.catalogue)
    }

    /// Borrows the same validated contracts in canonical owner order.
    pub(crate) fn bundles(&self) -> &[neutral_ir::composition::CompositionBundle] {
        self.catalogue.bundles()
    }

    /// Borrows direct source aliases without exposing mutable lock or catalogue state.
    pub(crate) fn vocabulary_aliases<'a>(
        &'a self,
        module: &str,
    ) -> impl Iterator<Item = (&'a str, &'a VocabularyIdentity)> + use<'a> {
        let bundles = self.bundles();
        self.aliases
            .get(module)
            .into_iter()
            .flat_map(OrderedMap::iter)
            .filter_map(move |(alias, identity)| {
                let index = bundles
                    .binary_search_by(|bundle| bundle.identity.identity().cmp(identity))
                    .ok()?;
                Some((alias.as_str(), &bundles[index].identity))
            })
    }

    /// Resolves a module-local source alias to its canonical exact vocabulary owner.
    ///
    /// Returns no contract when the module or alias is absent. Transitive dependencies
    /// are not implicit source aliases; source must explicitly declare a `use`.
    #[must_use]
    pub fn vocabulary_for_alias(&self, module: &str, alias: &str) -> Option<&VocabularyIdentity> {
        // Use the result of `get` for `identity` and propagate any error.
        let identity = self.aliases.get(module)?.get(alias)?;
        // Derive `bundles` from `self.catalogue.bundles()`.
        let bundles = self.catalogue.bundles();
        // Use `bundles` as the current position in the input or table.
        let index = bundles
            .binary_search_by(|bundle| bundle.identity.identity().cmp(identity))
            .ok()?;
        Some(&bundles[index].identity)
    }

    /// Shares the same fallible exact-input reconstruction with current expression replay.
    /// Retains source digest assertions and exact bundle locks; the resulting
    /// request still has to pass ordinary capture validation.
    pub(super) fn replay_envelope(
        &self,
        request_version: &str,
        cancellation: CancellationToken,
    ) -> Result<CapturedProjectRequest, ProjectCaptureError> {
        // Stop capture before retaining or exposing more data if cancellation has been requested.
        capture_cancelled(Some(&cancellation))?;
        // Initialize `sources` as an empty collection.
        let mut sources = Vec::new();
        sources
            .try_retain_exact(self.sources().len())
            .map_err(|_| ProjectCaptureError::LimitExceeded)?;
        // Visit each `source` from `self.sources()` in its existing order.
        for source in self.sources() {
            // Stop capture before retaining or exposing more data if cancellation has been
            // requested.
            capture_cancelled(Some(&cancellation))?;
            // Append the constructed entry to `sources`.
            sources.push(
                super::CapturedSourceInput::new(
                    text(source.source_id()).map_err(|_| ProjectCaptureError::LimitExceeded)?,
                    text(source.module_id()).map_err(|_| ProjectCaptureError::LimitExceeded)?,
                    replay_bytes(source.bytes(), &cancellation)?,
                )
                .requiring_digest(source.digest()),
            );
        }
        // Initialize `vocabularies` as an empty collection.
        let mut vocabularies = Vec::new();
        vocabularies
            .try_retain_exact(self.vocabularies().len())
            .map_err(|_| ProjectCaptureError::LimitExceeded)?;
        // Visit each `vocabulary` from `self.vocabularies()` in its existing order.
        for vocabulary in self.vocabularies() {
            // Stop capture before retaining or exposing more data if cancellation has been
            // requested.
            capture_cancelled(Some(&cancellation))?;
            // Append the constructed entry to `vocabularies`.
            vocabularies.push(super::CapturedVocabularyInput::new(
                replay_bytes(vocabulary.bytes(), &cancellation)?,
                vocabulary
                    .lock()
                    .try_clone()
                    .map_err(|_| ProjectCaptureError::LimitExceeded)?,
            ));
        }
        // Use the result of `text` for `version` and propagate any error.
        let version = text(request_version).map_err(|_| ProjectCaptureError::LimitExceeded)?;
        // Stop capture before retaining or exposing more data if cancellation has been requested.
        capture_cancelled(Some(&cancellation))?;
        Ok(CapturedProjectRequest::new(
            version,
            self.captured.profile,
            sources,
            vocabularies,
            super::ProjectCaptureControls::new(self.limits(), cancellation),
        ))
    }
}

/// Copies already bounded exact captured bytes, checking cancellation before retention and copying.
fn replay_bytes(bytes: &[u8], cancel: &CancellationToken) -> Result<Vec<u8>, ProjectCaptureError> {
    // Stop capture before retaining or exposing more data if cancellation has been requested.
    capture_cancelled(Some(cancel))?;
    // Initialize `copied` as an empty collection.
    let mut copied = Vec::new();
    copied
        .try_retain_exact(bytes.len())
        .map_err(|_| ProjectCaptureError::LimitExceeded)?;
    // Stop capture before retaining or exposing more data if cancellation has been requested.
    capture_cancelled(Some(cancel))?;
    // Append the selected entries to `copied` in their existing order.
    copied.extend_from_slice(bytes);
    // Return the completed `copied` to the caller.
    Ok(copied)
}

/// Whole-request rejection with phase-specific codes and no raw input or host information.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CompositionCaptureFailure {
    /// Existing capture envelope/header/integrity/resource classification.
    Capture(ProjectCaptureError),
    /// Strict vocabulary schema, closure, defaults, restrictions or public-type failure.
    Catalogue(CompositionError),
}

impl CompositionCaptureFailure {
    /// Returns the stable diagnostic identifier of the phase that rejected the complete request.
    #[must_use]
    pub fn code(&self) -> &'static str {
        // Select the rule for the current form of `self`.
        match self {
            Self::Capture(error) => error.code(),
            Self::Catalogue(error) => error.diagnostic_code(),
        }
    }
}

impl From<ProjectCaptureError> for CompositionCaptureFailure {
    /// Preserves capture failure precedence and its safe diagnostic classification.
    fn from(error: ProjectCaptureError) -> Self {
        Self::Capture(error)
    }
}

impl From<CompositionError> for CompositionCaptureFailure {
    /// Preserves catalogue failure classification without introducing invented source attribution.
    fn from(error: CompositionError) -> Self {
        Self::Catalogue(error)
    }
}

/// Shared integrity/header/catalogue phases, after an exact boundary-specific selection.
pub(super) fn capture_selected(
    request: CapturedCompositionProjectRequest,
    version: &str,
    features: &[&str],
    mut checkpoint: impl FnMut(ProjectCaptureCheckpoint),
) -> Result<CapturedCompositionProject, CompositionCaptureFailure> {
    // Use `request.envelope` as the envelope.
    let envelope = request.envelope;
    // Unsupported selection wins over zero controls or an already-cancelled
    // request. Never normalize features, infer them from source or retry /1.
    if envelope.request_version != version
        || !request
            .required_features
            .iter()
            .map(String::as_str)
            .eq(features.iter().copied())
    {
        // Return the corresponding diagnostic because the request envelope does not meet the
        // accepted contract.
        return Err(ProjectCaptureError::InvalidRequest.into());
    }
    // Reject the input when `envelope.profile` differs from `LanguageProfile::V1_0`.
    if envelope.profile != LanguageProfile::V1_0 {
        // Return the corresponding diagnostic because the source profile disagrees with the
        // captured profile.
        return Err(ProjectCaptureError::ProfileMismatch.into());
    }
    // Reject this case because the input exceeds the applicable capture limit.
    if !envelope.controls.limits.all_nonzero() || request.composition_limits.validate().is_err() {
        // Return the corresponding diagnostic because the input exceeds the applicable capture
        // limit.
        return Err(ProjectCaptureError::LimitExceeded.into());
    }
    // Borrow `envelope.controls.cancellation` for use as the cancellation.
    let cancellation = &envelope.controls.cancellation;
    checkpoint(ProjectCaptureCheckpoint::Start);
    // Stop capture before retaining or exposing more data if cancellation has been requested.
    capture_cancelled(Some(cancellation))?;
    // Require this capture envelope version before applying the current catalogue rules.
    validate_envelope_version(&envelope, version)?;
    // Intersect successor aggregate ceilings before reserving per-bundle storage
    // or hashing/parsing oversized inputs; generous capture policy is not a bypass.
    validate_catalogue_capture_bounds(&envelope, request.composition_limits)?;
    // Compute the values from `envelope.controls.limits.values()`.
    let values = envelope.controls.limits.values();
    // Check source ownership, byte limits and integrity with cancellation enabled.
    let mut sources = validate_sources_cancellable(envelope.sources, values, Some(cancellation))?;
    // Check unique vocabulary locks and verify the corresponding original bytes.
    validate_vocabularies_cancellable(&envelope.vocabularies, values, Some(cancellation))?;
    // Expose this checkpoint only after source and vocabulary integrity both pass.
    checkpoint(ProjectCaptureCheckpoint::Integrity);
    // Stop capture before retaining or exposing more data if cancellation has been requested.
    capture_cancelled(Some(cancellation))?;
    // Validate every supplied source header and derive the exact vocabulary requirements.
    let requirements = validate_headers_policy(&sources, envelope.profile, Some(cancellation))?;
    // Expose this checkpoint after direct requirements are known for all modules.
    checkpoint(ProjectCaptureCheckpoint::Headers);
    // Stop capture before retaining or exposing more data if cancellation has been requested.
    capture_cancelled(Some(cancellation))?;

    // Initialize `roots` as an empty collection.
    let mut roots = Vec::new();
    // Direct source requirements seed closure; transitive locks are not implicit source aliases.
    roots
        .try_retain(requirements.len())
        .map_err(|_| CompositionError::Allocation)?;
    // Visit each `identity` from `&requirements` in its existing order.
    for identity in &requirements {
        // Stop capture before retaining or exposing more data if cancellation has been requested.
        capture_cancelled(Some(cancellation))?;
        // Find the supplied exact lock for this direct source requirement.
        let lock = envelope
            .vocabularies
            .iter()
            .map(|input| &input.lock)
            .find(|lock| lock.identity() == identity)
            .ok_or(ProjectCaptureError::MissingVocabulary)?;
        // Seed the transitive closure with the exact identity and revision used by source.
        roots.push((lock.identity(), lock.version()));
    }
    // Initialize `inputs` as an empty collection.
    let mut inputs = Vec::new();
    inputs
        .try_retain(envelope.vocabularies.len())
        .map_err(|_| CompositionError::Allocation)?;
    // Append the selected entries to `inputs` in their existing order.
    inputs.extend(
        envelope
            .vocabularies
            .iter()
            .map(|input| CapturedCompositionBundle {
                bytes: &input.bytes,
                lock: &input.lock,
            }),
    );
    // Validate the full locked closure before using a bundle or exposing the capture.
    let catalogue =
        validate_composition_closure(&inputs, &roots, request.composition_limits, cancellation)?;
    // Retain the module-local spellings separately from the canonical locked catalogue.
    let aliases = capture_aliases(
        sources.iter().map(|(source, _)| source),
        request.composition_limits.work,
        cancellation,
    )?;
    // Check cancellation at the final handoff before creating the published capture.
    checkpoint(ProjectCaptureCheckpoint::Publish);
    // Catalogue, exact bytes, aliases and policies must succeed together before returning capture.
    capture_cancelled(Some(cancellation))?;
    // Publish immutable captured inputs in canonical order after validation.
    let captured = freeze_project(
        cancellation,
        envelope.profile,
        envelope.controls.limits,
        &mut sources,
        envelope.vocabularies,
    )?;
    // Assemble the output of this step from the following inputs.
    let result = CapturedCompositionProject {
        captured,
        catalogue: Arc::try_new(catalogue).map_err(|_| ProjectCaptureError::LimitExceeded)?,
        composition_limits: request.composition_limits,
        aliases: Arc::try_new(aliases).map_err(|_| ProjectCaptureError::LimitExceeded)?,
        required_features: Arc::try_new(request.required_features)
            .map_err(|_| ProjectCaptureError::LimitExceeded)?,
    };
    // Stop capture before retaining or exposing more data if cancellation has been requested.
    capture_cancelled(Some(cancellation))?;
    // Return the completed `result` to the caller.
    Ok(result)
}

/// Retains module-local aliases fallibly, charging sorted-index shifts before insertion.
fn capture_aliases<'a>(
    sources: impl Iterator<Item = &'a super::CapturedSourceInput>,
    mut work: u64,
    cancellation: &CancellationToken,
) -> Result<OrderedMap<String, OrderedMap<String, String>>, ProjectCaptureError> {
    // Initialize `aliases` as an empty collection.
    let mut aliases = OrderedMap::new();
    // Visit each `source` from `sources` in its existing order.
    for source in sources {
        // Stop capture before retaining or exposing more data if cancellation has been requested.
        capture_cancelled(Some(cancellation))?;
        // Unpack the input into `text` before processing its components.
        let text =
            std::str::from_utf8(&source.bytes).map_err(|_| ProjectCaptureError::InvalidHeader)?;
        // Initialize `local` as an empty collection.
        let mut local = OrderedMap::new();
        // Visit each `(identity, alias)` from `scan_vocabulary_requirements_policy(text,
        // Some(cancellation))?` in its existing order.
        for (identity, alias) in scan_vocabulary_requirements_policy(text, Some(cancellation))? {
            // Stop capture before retaining or exposing more data if cancellation has been
            // requested.
            capture_cancelled(Some(cancellation))?;
            // Set `work` from `work`.
            work = work
                .checked_sub(local.len() as u64 + 1)
                .ok_or(ProjectCaptureError::LimitExceeded)?;
            local
                .insert(alias, identity)
                .map_err(|_| ProjectCaptureError::LimitExceeded)?;
        }
        // Set `work` from `work`.
        work = work
            .checked_sub(aliases.len() as u64 + 1)
            .ok_or(ProjectCaptureError::LimitExceeded)?;
        aliases
            .insert(
                neutral_core::allocation::text(&source.module_id)
                    .map_err(|_| ProjectCaptureError::LimitExceeded)?,
                local,
            )
            .map_err(|_| ProjectCaptureError::LimitExceeded)?;
    }
    // Return the completed `aliases` to the caller.
    Ok(aliases)
}

/// Enforces catalogue aggregate count/byte ceilings before proportional capture work.
fn validate_catalogue_capture_bounds(
    envelope: &CapturedProjectRequest,
    limits: CompositionLimits,
) -> Result<(), CompositionCaptureFailure> {
    // Reject this case because an applicable validation or allocation limit has been exceeded.
    if super::exceeds(envelope.vocabularies.len(), limits.bundles.min(MAX_WORK)) {
        // Return the corresponding diagnostic because an applicable validation or allocation limit
        // has been exceeded.
        return Err(CompositionError::Limit.into());
    }
    // Initialize the total to `0_u64` before inspection begins.
    let mut total = 0_u64;
    // Visit each `input` from `&envelope.vocabularies` in its existing order.
    for input in &envelope.vocabularies {
        // Stop capture before retaining or exposing more data if cancellation has been requested.
        capture_cancelled(Some(&envelope.controls.cancellation))?;
        // Set `total` from `total`.
        total = total
            .checked_add(super::length(input.bytes.len()))
            .ok_or(CompositionError::Limit)?;
        // Reject the input when `total` exceeds `limits.captured_bytes.min(MAX_CAPTURED_BYTES)`.
        if total > limits.captured_bytes.min(MAX_CAPTURED_BYTES) {
            // Return the corresponding diagnostic because an applicable validation or allocation
            // limit has been exceeded.
            return Err(CompositionError::Limit.into());
        }
    }
    Ok(())
}
