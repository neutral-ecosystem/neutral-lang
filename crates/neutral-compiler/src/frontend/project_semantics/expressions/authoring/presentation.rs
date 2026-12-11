// SPDX-License-Identifier: Apache-2.0

//! Bounded presentation hints for the in-process authoring bridge.

use super::AuthoringError;
use neutral_core::{CancellationToken, SemanticDigest, allocation::RetainCapacity};

/// Canonical nominal descriptor identity. Source aliases are local syntax.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum DescriptorId<'a> {
    /// Built-in core type spelling.
    Core(&'a str),
    /// Source-defined nominal type in the complete project overlay.
    Source {
        /// Logical module identity.
        module: &'a str,
        /// Declared nominal type name.
        name: &'a str,
    },
    /// Public vocabulary type from an exact locked revision.
    Vocabulary {
        /// Canonical vocabulary identity.
        identity: &'a str,
        /// Exact captured vocabulary revision.
        revision: &'a str,
        /// Public nominal type name in that revision.
        name: &'a str,
    },
}

/// Plain Unicode presentation hints for one descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PresentationHint<'a> {
    /// Descriptor to which these hints apply.
    pub target: DescriptorId<'a>,
    /// Optional display label.
    pub label: Option<&'a str>,
    /// Optional explanatory text.
    pub description: Option<&'a str>,
    /// Optional grouping text.
    pub group: Option<&'a str>,
}

/// Independent storage limits for typed authoring metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PresentationLimits {
    /// Number of unique metadata targets.
    pub entries: u64,
    /// Maximum bytes in one target component or hint.
    pub text_bytes: u64,
    /// Maximum bytes in the canonical metadata transcript, including framing.
    pub total_bytes: u64,
}

impl PresentationLimits {
    /// Maximum accepted metadata controls.
    #[must_use]
    pub const fn hard() -> Self {
        Self {
            entries: 1_000_000,
            text_bytes: 1_048_576,
            total_bytes: 67_108_864,
        }
    }
}

/// Validated hints ordered by descriptor target.
#[derive(Default)]
pub(super) struct Presentation<'a> {
    /// Borrowed host text retained separately from semantic contracts.
    entries: Vec<&'a PresentationHint<'a>>,
}

impl<'a> Presentation<'a> {
    /// Returns hints by exact target, in canonical target order.
    pub(super) fn entries(&self) -> &[&'a PresentationHint<'a>] {
        &self.entries
    }

    /// Validates and fingerprints typed hints before any editor state is replaced.
    pub(super) fn verify(
        entries: &'a [PresentationHint<'a>],
        limits: PresentationLimits,
        cancel: &CancellationToken,
        exists: impl Fn(DescriptorId<'a>) -> bool,
    ) -> Result<(Self, SemanticDigest), AuthoringError> {
        cancelled(cancel)?;
        let hard = PresentationLimits::hard();
        let entry_limit = limits.entries.min(hard.entries);
        let text_limit = limits.text_bytes.min(hard.text_bytes);
        let byte_limit = limits.total_bytes.min(hard.total_bytes);
        if entry_limit == 0
            || text_limit == 0
            || byte_limit == 0
            || entries.len() as u64 > entry_limit
        {
            return Err(AuthoringError::Limit);
        }
        let mut size = 0;
        for entry in entries {
            cancelled(cancel)?;
            if entry.label.is_none() && entry.description.is_none() && entry.group.is_none() {
                return Err(AuthoringError::InvalidModel);
            }
            size += 1;
            for field in entry.fields() {
                let length = field.map_or(0, |value| value.len() as u64);
                if length > text_limit {
                    return Err(AuthoringError::Limit);
                }
                size += 1 + field.map_or(0, |_| 8 + length);
            }
            if size > byte_limit {
                return Err(AuthoringError::Limit);
            }
            if !exists(entry.target) {
                return Err(AuthoringError::InvalidModel);
            }
        }

        let mut sorted: Vec<&PresentationHint<'_>> = Vec::new();
        sorted
            .try_retain_exact(entries.len())
            .map_err(|_| AuthoringError::Limit)?;
        sorted.extend(entries);
        sorted.sort_unstable_by_key(|entry| entry.target);
        if sorted
            .windows(2)
            .any(|pair| pair[0].target == pair[1].target)
        {
            return Err(AuthoringError::InvalidModel);
        }

        let mut transcript = Vec::new();
        transcript
            .try_retain_exact(usize::try_from(size).map_err(|_| AuthoringError::Limit)?)
            .map_err(|_| AuthoringError::Limit)?;
        for entry in &sorted {
            cancelled(cancel)?;
            transcript.push(match entry.target {
                DescriptorId::Core(_) => 0,
                DescriptorId::Source { .. } => 1,
                DescriptorId::Vocabulary { .. } => 2,
            });
            for field in entry.fields() {
                transcript.push(u8::from(field.is_some()));
                if let Some(value) = field {
                    transcript.extend_from_slice(&(value.len() as u64).to_be_bytes());
                    transcript.extend_from_slice(value.as_bytes());
                }
            }
        }
        let digest = SemanticDigest::from_transcript(&transcript);
        cancelled(cancel)?;
        Ok((Self { entries: sorted }, digest))
    }
}

impl<'a> PresentationHint<'a> {
    /// Storage order for target components and optional text.
    fn fields(self) -> [Option<&'a str>; 6] {
        let target = match self.target {
            DescriptorId::Core(name) => [Some(name), None, None],
            DescriptorId::Source { module, name } => [Some(module), Some(name), None],
            DescriptorId::Vocabulary {
                identity,
                revision,
                name,
            } => [Some(identity), Some(revision), Some(name)],
        };
        [
            target[0],
            target[1],
            target[2],
            self.label,
            self.description,
            self.group,
        ]
    }
}

/// Observes host cancellation before allocating or inspecting another entry.
fn cancelled(cancel: &CancellationToken) -> Result<(), AuthoringError> {
    if cancel.is_cancelled() {
        return Err(AuthoringError::Cancelled);
    }
    Ok(())
}
