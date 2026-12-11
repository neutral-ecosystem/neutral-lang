// SPDX-License-Identifier: Apache-2.0

//! Explicit expression capture; shared integrity phases never retry a historical envelope.
//!
//! The public request combines a data-only source/lock envelope with the exact
//! expression/evaluator/expansion/decimal tuple and independent policies. Capture
//! rejects unsupported selectors/features before interpreting the request under a
//! different grammar; recognized tuples never imply fallback or runtime bindings.
//!
//! The private composition phase validates bytes, header agreement and the complete
//! nominal catalogue. Successful expression capture then retains that immutable
//! closure and caller policies for compilation/reader intersection. It establishes
//! input ownership, not complete expression typing or executable behavior.
//! Identity projection and replay use retained exact bytes without host I/O.

use super::{
    CapturedCompositionProject, CapturedCompositionProjectRequest, CapturedProjectRequest,
    CapturedProjectSource, CapturedProjectVocabulary, CompositionCaptureFailure,
    ProjectCaptureError, ProjectCaptureLimits, ProjectCaptureResourceFacts,
};
// Bring the `crate::frontend::expression_codes as ec` definitions into this module’s scope.
use crate::frontend::expression_codes as ec;
// Bring the `neutral_core` definitions into this module’s scope.
use neutral_core::{
    CancellationToken,
    allocation::{RetainCapacity, Shared},
};
// Bring the `neutral_ir::expression` definitions into this module’s scope.
use neutral_ir::expression::{
    profile::{self, ExpressionLimits, SemanticProfiles},
    templates::ExpansionLimits,
};
// Bring the `neutral_vocabulary::composition` definitions into this module’s scope.
use neutral_vocabulary::composition::{CompositionLimits, ValidatedComposition};

/// Reads the explicit current module header under capture bounds, without acquiring imports.
///
/// # Errors
/// Rejects obsolete/malformed headers, source bounds, allocation or cancellation.
pub fn source_module_name(
    bytes: &[u8],
    limits: ProjectCaptureLimits,
    cancel: &CancellationToken,
) -> Result<String, ExpressionCaptureFailure> {
    // Observe cancellation before scanning or copying any source bytes.
    if cancel.is_cancelled() {
        // Return the corresponding diagnostic because cancellation interrupted the request.
        return Err(super::ProjectCaptureError::Cancelled.into());
    }
    // Apply the per-unit source bound before examining the header.
    if bytes.len() as u64 > limits.values().source_bytes_per_unit {
        // Return the corresponding diagnostic because an applicable validation or allocation limit
        // has been exceeded.
        return Err(ExpressionCaptureFailure::Limit);
    }
    // This reads capture's narrow header facts, not complete declarations or import resolution.
    let header = super::scan_headers(bytes, Some(cancel))?;
    // Accept the currently supported source profile for this public header query.
    if header.profile != neutral_core::profile::V1_SOURCE_PROFILE {
        // Return the corresponding diagnostic because the exact requested profile tuple is
        // unavailable.
        return Err(ExpressionCaptureFailure::Unsupported);
    }
    // Return an owned module ID without exposing a reference into the caller’s bytes.
    neutral_core::allocation::text(header.module_id).map_err(|_| ExpressionCaptureFailure::Limit)
}

/// Exact successor selection and independent source/semantic/finite-expansion policies.
pub struct CapturedExpressionProjectRequest {
    /// Captured bytes, logical names and original acquisition-independent controls.
    envelope: CapturedProjectRequest,
    /// Exact frozen expression/evaluator/expansion/decimal selectors and features.
    profiles: SemanticProfiles,
    /// Independent nominal catalogue, default and restriction bounds.
    composition_limits: CompositionLimits,
    /// Independent pure expression retention and evaluation bounds.
    expression_limits: ExpressionLimits,
    /// Independent finite compile-time expansion bounds.
    expansion_limits: ExpansionLimits,
}
impl CapturedExpressionProjectRequest {
    /// Creates a data-only request. Capture checks the exact tuple before source parsing.
    #[must_use]
    pub fn new(
        envelope: CapturedProjectRequest,
        profiles: SemanticProfiles,
        composition_limits: CompositionLimits,
        expression_limits: ExpressionLimits,
        expansion_limits: ExpansionLimits,
    ) -> Self {
        Self {
            envelope,
            profiles,
            composition_limits,
            expression_limits,
            expansion_limits,
        }
    }

    /// Replaces the bytes of an existing source, preserving the captured closure.
    pub(crate) fn replace_source(
        &mut self,
        module: &str,
        bytes: Vec<u8>,
    ) -> Result<(), ExpressionCaptureFailure> {
        let source = self
            .envelope
            .sources
            .iter_mut()
            .find(|source| source.module_id == module)
            .ok_or(ExpressionCaptureFailure::Unsupported)?;
        source.bytes = bytes;
        source.expected_digest = None;
        Ok(())
    }
}

/// Complete immutable bytes/catalogue and exact /3 policies, without evaluator bindings.
pub struct CapturedExpressionProject {
    /// Shared immutable original sources and independently checked nominal catalogue.
    pub(crate) composition: CapturedCompositionProject,
    /// Exact accepted profile tuple, not global activation authority.
    profiles: Shared<SemanticProfiles>,
    /// Caller expression policy retained for compiler/reader intersection.
    expression_limits: ExpressionLimits,
    /// Caller static expansion policy retained for compiler/reader intersection.
    expansion_limits: ExpansionLimits,
}
impl CapturedExpressionProject {
    /// Borrows the captured original source bytes, never host paths.
    #[must_use]
    pub fn sources(&self) -> &[CapturedProjectSource] {
        self.composition.sources()
    }
    /// Borrows the complete exact vocabulary locks and captured bytes.
    #[must_use]
    pub fn vocabularies(&self) -> &[CapturedProjectVocabulary] {
        self.composition.vocabularies()
    }
    /// Returns independent capture policy.
    #[must_use]
    pub fn limits(&self) -> ProjectCaptureLimits {
        self.composition.limits()
    }
    /// Returns independent nominal/default/restriction policy.
    #[must_use]
    pub fn composition_limits(&self) -> CompositionLimits {
        self.composition.composition_limits()
    }
    /// Returns independent expression controls, without changing profile semantics.
    #[must_use]
    pub const fn expression_limits(&self) -> ExpressionLimits {
        self.expression_limits
    }
    /// Returns independent finite expansion controls.
    #[must_use]
    pub const fn expansion_limits(&self) -> ExpansionLimits {
        self.expansion_limits
    }
    /// Borrows the exact accepted semantic tuple.
    #[must_use]
    pub fn semantic_profiles(&self) -> &SemanticProfiles {
        &self.profiles
    }
    /// Shares immutable grammar context with private in-process syntax generations.
    pub(crate) fn shared_profiles(&self) -> Shared<SemanticProfiles> {
        self.profiles.clone()
    }
    /// Borrows the exact sorted required capability set.
    #[must_use]
    pub fn required_features(&self) -> &[String] {
        &self.profiles.required_features
    }
    /// Shares already validated nominal vocabulary contracts.
    #[must_use]
    pub fn catalogue(&self) -> Shared<ValidatedComposition> {
        self.composition.catalogue()
    }
    /// Returns independently checked input accounting.
    #[must_use]
    pub fn resource_facts(&self) -> ProjectCaptureResourceFacts {
        self.composition.resource_facts()
    }
    /// Reconstructs the exact current capture under fresh caller cancellation.
    ///
    /// # Errors
    /// Rejects fallible retention or cancellation without publishing a partial request.
    pub fn replay_request(
        &self,
        cancellation: CancellationToken,
    ) -> Result<CapturedExpressionProjectRequest, ExpressionCaptureFailure> {
        // Use `self` as the envelope.
        let envelope = self
            .composition
            .replay_envelope(profile::CAPTURE_REQUEST_VERSION, cancellation)?;
        // Unpack the input into `profiles` before processing its components.
        let profiles =
            SemanticProfiles::try_frozen().map_err(|_| ExpressionCaptureFailure::Limit)?;
        Ok(CapturedExpressionProjectRequest::new(
            envelope,
            profiles,
            self.composition_limits(),
            self.expression_limits,
            self.expansion_limits,
        ))
    }
    /// Replays all explicit inputs while replacing one module for formatter revalidation.
    pub(crate) fn replay_with_source(
        &self,
        module: &str,
        bytes: &[u8],
        cancellation: CancellationToken,
    ) -> Result<CapturedExpressionProjectRequest, ExpressionCaptureFailure> {
        // Use the result of `replay_request` for `request` and propagate any error.
        let mut request = self.replay_request(cancellation)?;
        // Use `request` as the original captured source unit.
        let source = request
            .envelope
            .sources
            .iter_mut()
            .find(|source| source.module_id == module)
            .ok_or(ExpressionCaptureFailure::Unsupported)?;
        // Clear `source.bytes` before reusing its storage.
        source.bytes.clear();
        source
            .bytes
            .try_retain_exact(bytes.len())
            .map_err(|_| ExpressionCaptureFailure::Limit)?;
        // Append the selected entries to `source.bytes` in their existing order.
        source.bytes.extend_from_slice(bytes);
        // Set `source.expected_digest` from `None`.
        source.expected_digest = None;
        // Return the completed `request` to the caller.
        Ok(request)
    }
    /// Returns captured derivation policy in frozen order.
    #[must_use]
    pub fn identity_capture_limits(
        &self,
    ) -> [u64; neutral_ir::project_identity::CAPTURE_LIMIT_TAGS.len()] {
        self.composition.identity_capture_limits()
    }
}

/// Atomic safe capture rejection, never a successful prefix or raw host input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExpressionCaptureFailure {
    /// Exact version/profile/feature selection is unsupported.
    Unsupported,
    /// Existing original-byte integrity/header/catalogue failure.
    Capture(CompositionCaptureFailure),
    /// Invalid independent semantic controls or allocation failure.
    Limit,
}
impl ExpressionCaptureFailure {
    /// Preserves cancellation classification across header and catalogue capture boundaries.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        matches!(
            self,
            Self::Capture(
                CompositionCaptureFailure::Capture(super::ProjectCaptureError::Cancelled)
                    | CompositionCaptureFailure::Catalogue(
                        neutral_vocabulary::composition::CompositionError::Cancelled
                    )
            )
        )
    }
    /// Returns the frozen source-phase diagnostic classification.
    #[must_use]
    pub fn code(&self) -> &'static str {
        // Select the rule for the current form of `self`.
        match self {
            // Report that the requested expression profile is unsupported for the
            // `Self::Unsupported` case.
            Self::Unsupported => ec::EXP_UNSUPPORTED,
            Self::Capture(e) => e.code(),
            // Report that an expression resource allowance has been exhausted for the `Self::Limit`
            // case.
            Self::Limit => ec::EXP_LIMIT,
        }
    }
}

/// Captures exactly /3 source bytes and validates the complete closed vocabulary cover.
///
/// # Errors
/// Rejects unsupported selection before parsing, then invalid controls, cancellation,
/// integrity, original headers and nominal catalogue failures atomically.
pub fn capture_expression_project(
    request: CapturedExpressionProjectRequest,
) -> Result<CapturedExpressionProject, ExpressionCaptureFailure> {
    capture_expression_observed(request, |_| {})
}

/// Shares the current capture phases with deterministic cancellation tests.
pub(crate) fn capture_expression_observed(
    request: CapturedExpressionProjectRequest,
    checkpoint: impl FnMut(super::ProjectCaptureCheckpoint),
) -> Result<CapturedExpressionProject, ExpressionCaptureFailure> {
    if request.envelope.request_version != profile::CAPTURE_REQUEST_VERSION
        || !request.profiles.matches_frozen()
    {
        // Return the corresponding diagnostic because the exact requested profile tuple is
        // unavailable.
        return Err(ExpressionCaptureFailure::Unsupported);
    }
    // Check `request.expression_limits.values().contains(&0) ||
    // request.expansion_limits.values().contains(&0)` before entering this path.
    if request.expression_limits.values().contains(&0)
        || request.expansion_limits.values().contains(&0)
    {
        // Return the corresponding diagnostic because an applicable validation or allocation limit
        // has been exceeded.
        return Err(ExpressionCaptureFailure::Limit);
    }
    // Use `request.profiles` as the exact expression, evaluator, expansion and decimal profile
    // tuple.
    let profiles = request.profiles;
    // Compute the cancellation from `request.envelope.controls.cancellation.clone()`.
    let cancellation = request.envelope.controls.cancellation.clone();
    // Compute the features for the current operation.
    let features = neutral_core::allocation::TryClone::try_clone(&profiles.required_features)
        .map_err(|_| ExpressionCaptureFailure::Limit)?;
    // Assemble the composition from the following inputs.
    let composition = super::composition::capture_selected(
        CapturedCompositionProjectRequest::new(
            request.envelope,
            features,
            request.composition_limits,
        ),
        profile::CAPTURE_REQUEST_VERSION,
        profile::REQUIRED_FEATURES,
        checkpoint,
    )
    .map_err(ExpressionCaptureFailure::Capture)?;
    // Use the result of `map_err` for `profiles` and propagate any error.
    let profiles = Shared::try_new(profiles).map_err(|_| ExpressionCaptureFailure::Limit)?;
    // Reject the input when `cancellation` is cancelled.
    if cancellation.is_cancelled() {
        // Return the corresponding diagnostic because cancellation interrupted the request.
        return Err(ProjectCaptureError::Cancelled.into());
    }
    Ok(CapturedExpressionProject {
        composition,
        profiles,
        expression_limits: request.expression_limits,
        expansion_limits: request.expansion_limits,
    })
}

impl From<ProjectCaptureError> for ExpressionCaptureFailure {
    /// Preserves the original capture classification within the expression request envelope.
    fn from(error: ProjectCaptureError) -> Self {
        Self::Capture(CompositionCaptureFailure::Capture(error))
    }
}

impl CapturedExpressionProject {
    /// Computes the distinct /3 captured identity from exact retained byte evidence.
    ///
    /// # Errors
    /// Rejects independent transcript bounds, allocation failures or cancellation.
    pub fn identity_transcript(
        &self,
        limits: neutral_ir::project_identity::IdentityLimits,
        cancellation: &CancellationToken,
    ) -> Result<
        neutral_ir::project_identity::IdentityTranscript<
            neutral_ir::project_identity::ExpressionCapturedClosureIdentity,
        >,
        neutral_ir::project_identity::IdentityError,
    > {
        // Unpack the input into `(sources, vocabularies)` before processing its components.
        let (sources, vocabularies) = crate::project_identity::capture_facts(
            self.sources(),
            self.vocabularies(),
            limits,
            cancellation,
        )?;
        neutral_ir::project_identity::captured_expression_closure(
            &neutral_ir::project_identity::CapturedIdentityInput {
                profile: neutral_core::profile::V1_SOURCE_PROFILE,
                sources: &sources,
                vocabularies: &vocabularies,
            },
            self.semantic_profiles(),
            limits,
            cancellation,
        )
    }
}
