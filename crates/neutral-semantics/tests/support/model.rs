// SPDX-License-Identifier: Apache-2.0

//! Shared literal raw-model fixtures for semantic integration and private-boundary tests.

use super::SemanticLimits;
use neutral_core::{SemanticDigest, StructuralLimits};
use neutral_ir::{
    LogicalModuleIdentity, ModuleSymbolIdentity,
    composition::project::{CompositionResourceFacts, CompositionSignature as S},
    expression::{
        ExpressionBody,
        profile::{self, ExpressionLimits, SemanticProfiles},
        project::{ExpressionDeclaration as D, ExpressionProjectIr, ExpressionResourceFacts},
        templates::ExpansionLimits,
    },
    project::{ProjectLimits, ProjectModule, ProjectResourceFacts},
    project_interface::ProjectPublicType as T,
};
use neutral_vocabulary::{VocabularyLimits, composition::CompositionLimits};

pub(super) fn symbol(name: &str) -> ModuleSymbolIdentity {
    ModuleSymbolIdentity::new(LogicalModuleIdentity::new("1.0", "example"), name)
}

pub(super) fn controls() -> SemanticLimits {
    SemanticLimits {
        project: ProjectLimits {
            modules: 64,
            declarations: 1024,
            import_edges: 1024,
            nodes: 65_536,
            text_bytes: 65_536,
            artifact_bytes: 1_048_576,
        },
        composition: CompositionLimits::from_vocabulary(VocabularyLimits::from_structural(
            StructuralLimits::new(65_536, 64).unwrap(),
        )),
        expression: ExpressionLimits::hard(),
        expansion: ExpansionLimits::hard(),
    }
}

pub(super) fn project(declarations: Vec<D>) -> ExpressionProjectIr {
    let limits = controls();
    ExpressionProjectIr {
        schema: profile::PROJECT_IR_SCHEMA.into(),
        modules: vec![ProjectModule {
            identity: LogicalModuleIdentity::new("1.0", "example"),
            imports: vec![],
        }],
        declarations,
        vocabularies: vec![],
        interface_digest: SemanticDigest::from_raw_bytes([0; 32]),
        sources: vec![],
        source_maps: vec![],
        provenance: vec![],
        limits: limits.project,
        resources: ProjectResourceFacts {
            source_units: 0,
            source_bytes: 0,
            vocabulary_units: 0,
            vocabulary_bytes: 0,
            declarations: 0,
            import_edges: 0,
            value_nodes: 0,
        },
        vocabulary_sources: vec![],
        origins: vec![],
        composition_limits: limits.composition.policy(),
        composition_resources: CompositionResourceFacts::from_values([0; 7]),
        semantic_profiles: SemanticProfiles::try_frozen().unwrap(),
        public_templates: vec![],
        expression_limits: limits.expression,
        expansion_limits: limits.expansion,
        expression_resources: ExpressionResourceFacts::default(),
        expression_attributions: vec![],
        expansion_attributions: vec![],
    }
}

pub(super) fn binding(name: &str, ty: T, body: ExpressionBody) -> D {
    D {
        identity: symbol(name),
        public: true,
        signature: S::Binding(ty),
        body: Some(body),
    }
}
