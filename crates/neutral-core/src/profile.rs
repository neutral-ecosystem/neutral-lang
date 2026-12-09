// SPDX-License-Identifier: Apache-2.0

//! Stable language-profile, capability, and default-limit contracts.
//!
//! A source header selects an exact [`LanguageProfile`], independent of the
//! workspace's package/release version. Recognition does not parse a version
//! range, accept alternate spellings or fall back to a nearby profile. Historical
//! spellings may remain as constants for rejection tests and archived vectors
//! without becoming accepted entries in the current discovery catalogue.
//!
//! [`language_profiles`] exposes a deterministic catalogue of availability and
//! foundational data capabilities. These coarse capabilities do not promise every
//! expression, expansion or artifact feature: those require their separately
//! versioned contracts and exact compatibility checks at the relevant boundary.
//! Adding an enum variant alone must not silently advertise implementation support.
//!
//! The `DEFAULT_*` constants are shared starting ceilings, not mutable settings
//! or automatically enforced counters. Request constructors decide which defaults
//! to apply and must preserve independent caller limits through later phases.

/// Historical source spelling retained for literal rejection and archived vectors.
pub const V0_SOURCE_PROFILE: &str = "0.1";
/// Exact current source header spelling, independent of package version.
pub const V1_SOURCE_PROFILE: &str = "1.0";
/// Stable diagnostic emitted when a recognized profile is not yet available.
pub const PROFILE_UNAVAILABLE_DIAGNOSTIC: &str = "NEU-PRO-001";
/// Stable diagnostic family prefix for profile-selection failures.
pub const PROFILE_DIAGNOSTIC_FAMILY: &str = "NEU-PRO";

/// Shared default captured-source byte ceiling.
pub const DEFAULT_SOURCE_BYTES: u64 = 16_777_216;
/// Shared default retained-diagnostic ceiling.
pub const DEFAULT_DIAGNOSTICS: u32 = 64;
/// Shared default decoded-string byte ceiling.
pub const DEFAULT_STRING_BYTES: u64 = 1_048_576;
/// Shared default exact-number digit ceiling.
pub const DEFAULT_NUMERIC_DIGITS: u64 = 1_000_000;
/// Shared default exact-number absolute-scale ceiling.
pub const DEFAULT_NUMERIC_SCALE: u64 = 1_000_000;
/// Shared default root-declaration ceiling.
pub const DEFAULT_DECLARATIONS: u64 = 100_000;
/// Shared default record-field ceiling.
pub const DEFAULT_RECORD_FIELDS: u64 = 100_000;
/// Shared default recursive-value depth ceiling.
pub const DEFAULT_NESTING_DEPTH: u64 = 128;
/// Shared default list-item ceiling.
pub const DEFAULT_LIST_ITEMS: u64 = 1_000_000;
/// Shared default recursive traversal-node ceiling.
pub const DEFAULT_TRAVERSAL_NODES: u64 = 1_000_000;

/// One exact source-language profile recognized by this release train.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum LanguageProfile {
    /// Current complete source behavior.
    V1_0,
}

impl LanguageProfile {
    /// Selects a recognized profile from an exact unescaped header value.
    /// Returns `None` for historical, malformed or unsupported spellings; the
    /// caller owns header decoding and the resulting source diagnostic.
    #[must_use]
    pub const fn from_source_version(value: &str) -> Option<Self> {
        // Select the current profile only when the supplied header has the exact frozen spelling.
        if const_str_eq(value, V1_SOURCE_PROFILE) {
            // Return the sole recognized source-language variant for this spelling.
            Some(Self::V1_0)
        } else {
            // Leave unsupported spellings unresolved so the caller can report a header diagnostic.
            None
        }
    }

    /// Returns the exact source-header version spelling.
    #[must_use]
    pub const fn source_version(self) -> &'static str {
        match self {
            Self::V1_0 => V1_SOURCE_PROFILE,
        }
    }
}

/// Availability of a recognized language profile in the current implementation.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ProfileAvailability {
    /// The profile can produce authoritative logical IR.
    Available,
    /// The profile is recognized but must fail closed before interpretation.
    Unavailable,
}

impl ProfileAvailability {
    /// Returns the stable lowercase reporting spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Unavailable => "unavailable",
        }
    }
}

/// One stable capability identifier reported for an implemented profile.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum LanguageCapability {
    /// One captured source unit with no project acquisition.
    SingleSourceUnit,
    /// Immutable typed scalar, list, and record values.
    ImmutableData,
    /// Nominal record declarations and contextual record values.
    NominalRecords,
    /// Typed identity references between bindings.
    IdentityReferences,
    /// One exact captured data-only vocabulary bundle.
    CapturedVocabulary,
}

impl LanguageCapability {
    /// Returns the stable lowercase capability identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SingleSourceUnit => "single-source-unit",
            Self::ImmutableData => "immutable-data",
            Self::NominalRecords => "nominal-records",
            Self::IdentityReferences => "identity-references",
            Self::CapturedVocabulary => "captured-vocabulary",
        }
    }
}

/// Public immutable discovery record for one recognized language profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LanguageProfileDescriptor {
    /// Exact source-level profile.
    profile: LanguageProfile,
    /// Whether this exact recognized profile may produce authoritative output.
    availability: ProfileAvailability,
    /// Stable implemented capabilities, empty for unavailable profiles.
    capabilities: &'static [LanguageCapability],
}

impl LanguageProfileDescriptor {
    /// Returns the exact source-level profile.
    #[must_use]
    pub const fn profile(self) -> LanguageProfile {
        self.profile
    }

    /// Returns whether this profile can currently compile.
    #[must_use]
    pub const fn availability(self) -> ProfileAvailability {
        self.availability
    }

    /// Returns stable capabilities implemented for this profile.
    #[must_use]
    pub const fn capabilities(self) -> &'static [LanguageCapability] {
        self.capabilities
    }
}

/// Implemented foundational data capabilities; exact expression features are separately versioned.
const CURRENT_CAPABILITIES: &[LanguageCapability] = &[
    // Advertise the foundational single-unit source contract.
    LanguageCapability::SingleSourceUnit,
    // Advertise immutable typed data as a foundational capability.
    LanguageCapability::ImmutableData,
    // Advertise source-owned nominal record declarations and contextual values.
    LanguageCapability::NominalRecords,
    // Advertise typed references that identify a binding.
    LanguageCapability::IdentityReferences,
    // Advertise use of explicit captured vocabulary data.
    LanguageCapability::CapturedVocabulary,
];

/// Complete deterministic profile catalogue for public discovery.
const LANGUAGE_PROFILES: &[LanguageProfileDescriptor] = &[LanguageProfileDescriptor {
    // Key the discovery record by the recognized source version.
    profile: LanguageProfile::V1_0,
    // Publish availability separately from recognition and capability reporting.
    availability: ProfileAvailability::Available,
    // Borrow the stable foundational capability list.
    capabilities: CURRENT_CAPABILITIES,
}];

/// Returns the complete deterministic profile and capability catalogue.
/// The borrowed static slice needs no allocation or host/toolchain discovery.
#[must_use]
pub const fn language_profiles() -> &'static [LanguageProfileDescriptor] {
    LANGUAGE_PROFILES
}

/// Returns the discovery record for one recognized profile.
/// Accepting the closed enum makes unknown source spellings the responsibility
/// of [`LanguageProfile::from_source_version`], not this catalogue lookup.
#[must_use]
pub const fn language_profile(profile: LanguageProfile) -> &'static LanguageProfileDescriptor {
    match profile {
        LanguageProfile::V1_0 => &LANGUAGE_PROFILES[0],
    }
}

/// Compares ASCII profile spellings in a constant context.
/// Byte equality is intentional: no trimming, Unicode normalization or numeric
/// version parsing may turn a different source spelling into an accepted profile.
const fn const_str_eq(left: &str, right: &str) -> bool {
    // Compare the exact encoded bytes of the requested spelling.
    let left = left.as_bytes();
    // Use the same byte representation for the expected spelling.
    let right = right.as_bytes();
    // Index only after equal lengths are established, keeping const evaluation bounds-safe.
    if left.len() != right.len() {
        return false;
    }
    // Begin at the first byte after proving the two lengths are equal.
    let mut index = 0;
    // Visit matching positions using indexing supported by constant evaluation.
    while index < left.len() {
        // End the comparison at the first byte mismatch.
        if left[index] != right[index] {
            return false;
        }
        // Advance after confirming that the current pair matches.
        index += 1;
    }
    // Report equality once every byte and the total lengths match.
    true
}
