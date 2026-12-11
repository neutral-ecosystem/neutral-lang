// SPDX-License-Identifier: Apache-2.0

//! Authoring discovery from exact capture contracts and the compiler's complete project facts.

use super::super::{compile_expression_project, graph};
use super::{
    AuthoringError, DescriptorId, EditAction, PROFILE, Ports, PresentationHint, PresentationLimits,
    Revision, compiler_error, presentation::Presentation, revision,
};
use crate::{CapturedExpressionProject, CapturedProjectSource};
use neutral_core::{
    CancellationToken, SourceLocation, allocation::Shared, profile::V1_SOURCE_PROFILE,
};
use neutral_ir::{
    ModuleSymbolIdentity, VocabularyIdentity,
    composition::{
        CompositionBody, CompositionDefinition, CompositionDependency,
        project::{CompositionOrigin, CompositionSignature},
    },
    expression::{
        ExpressionBody,
        attribution::{ExpansionAttribution, ExpressionAttribution},
        profile::{CAPTURE_REQUEST_VERSION, PROJECT_IR_SCHEMA, SemanticProfiles},
        project::{ExpressionDeclaration, ExpressionProjectIr},
        templates::PublicTemplate,
    },
    project::{ProjectModule, ProjectSourceMap},
    project_interface::ProjectPublicType,
};

/// Whether a descriptor can be edited by the current production bridge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Availability {
    /// The bridge has a closed source-backed representation for this construct.
    Editable,
    /// The compiler supplies inspection facts for this construct.
    Inspectable,
}

/// Stable core type or source construct with explicit authoring availability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Descriptor {
    /// Canonical core type name or source construct identifier.
    pub name: &'static str,
    /// Operation supported by the current bridge.
    pub availability: Availability,
}

/// Exact /3 selectors governing this Authoring /2 catalogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Profiles<'a> {
    /// Source header selector.
    pub source: &'static str,
    /// Capture request selector.
    pub capture: &'static str,
    /// Complete artifact IR selector.
    pub ir: &'static str,
    /// In-process authoring selector.
    pub authoring: &'static str,
    /// Required expression, evaluator, expansion and arithmetic profiles and features.
    pub semantics: &'a SemanticProfiles,
}

/// Canonically identified source-authorable vocabulary descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VocabularyDescriptor<'a> {
    /// Exact canonical owner and semantic revision.
    pub owner: &'a VocabularyIdentity,
    /// Name within the canonical vocabulary.
    pub name: &'a str,
    /// Validated field/alternative types, defaults and restrictions.
    pub body: &'a CompositionBody,
    /// Direct exact cross-vocabulary dependencies of the owner.
    pub dependencies: &'a [CompositionDependency],
}

/// Static descriptors for exactly one complete capture catalogue.
pub struct Catalogue<'a> {
    /// Validated immutable input, including complete transitive vocabulary locks.
    captured: &'a CapturedExpressionProject,
    /// Optional host text for known static descriptors.
    presentation: Presentation<'a>,
}

impl<'a> Catalogue<'a> {
    /// Identifies the current bridge without conflating editor and artifact versions.
    #[must_use]
    pub fn profiles(&self) -> Profiles<'a> {
        Profiles {
            source: V1_SOURCE_PROFILE,
            capture: CAPTURE_REQUEST_VERSION,
            ir: PROJECT_IR_SCHEMA,
            authoring: PROFILE,
            semantics: self.captured.semantic_profiles(),
        }
    }

    /// Lists core type descriptors in canonical name order.
    #[must_use]
    pub const fn core_types(&self) -> &'static [Descriptor] {
        &CORE
    }

    /// Lists source construct descriptors in canonical name order.
    #[must_use]
    pub const fn constructs(&self) -> &'static [Descriptor] {
        &CONSTRUCTS
    }

    /// Returns static presentation hints in canonical descriptor order.
    #[must_use]
    pub fn presentation(&self) -> &[&'a PresentationHint<'a>] {
        self.presentation.entries()
    }

    /// Replaces hints for known core and public vocabulary types.
    ///
    /// # Errors
    /// Rejects invalid targets, repeated targets, empty hints, limits and cancellation.
    pub fn set_presentation(
        &mut self,
        entries: &'a [PresentationHint<'a>],
        limits: PresentationLimits,
        cancel: &CancellationToken,
    ) -> Result<(), AuthoringError> {
        let (presentation, _) =
            Presentation::verify(entries, limits, cancel, |target| self.has_target(target))?;
        self.presentation = presentation;
        Ok(())
    }

    /// Actions offered for the static catalogue.
    #[must_use]
    pub const fn edit_actions(&self) -> &'static [EditAction] {
        &[EditAction::EditPresentation]
    }

    /// Typed ports for a built-in type or an exact public vocabulary contract.
    #[must_use]
    pub fn type_ports(&self, target: DescriptorId<'_>) -> Option<Ports<'a>> {
        use ProjectPublicType as Type;
        Some(match target {
            DescriptorId::Core("bool") => Ports::scalar(&Type::Bool),
            DescriptorId::Core("num") => Ports::scalar(&Type::Num),
            DescriptorId::Core("path") => Ports::scalar(&Type::Path),
            DescriptorId::Core("string") => Ports::scalar(&Type::String),
            DescriptorId::Core("url") => Ports::scalar(&Type::Url),
            DescriptorId::Vocabulary {
                identity,
                revision,
                name,
            } => {
                let (owner, definition) = self.vocabulary_type(identity, revision, name)?;
                Ports::nominal(
                    &definition.body,
                    DescriptorId::Vocabulary {
                        identity: owner.identity(),
                        revision: owner.version(),
                        name: &definition.name,
                    },
                )
            }
            _ => return None,
        })
    }

    /// Looks up a public type in exactly one locked vocabulary.
    fn vocabulary_type(
        &self,
        identity: &str,
        revision: &str,
        name: &str,
    ) -> Option<(&'a VocabularyIdentity, &'a CompositionDefinition)> {
        let bundles = self.captured.composition.bundles();
        let index = bundles
            .binary_search_by_key(&identity, |bundle| bundle.identity.identity())
            .ok()?;
        let bundle = &bundles[index];
        if bundle.identity.version() != revision {
            return None;
        }
        let index = bundle
            .definitions
            .binary_search_by_key(&name, |definition| definition.name.as_str())
            .ok()?;
        let definition = &bundle.definitions[index];
        definition.public.then_some((&bundle.identity, definition))
    }

    /// Checks canonical identities against the validated static catalogue.
    fn has_target(&self, target: DescriptorId<'_>) -> bool {
        self.type_ports(target).is_some()
    }

    /// Lists all public vocabulary definitions in canonical owner/name order.
    /// Multiple source aliases of the same bundle share this descriptor.
    pub fn vocabulary_types(&self) -> impl Iterator<Item = VocabularyDescriptor<'a>> {
        self.captured
            .composition
            .bundles()
            .iter()
            .flat_map(|bundle| {
                bundle
                    .definitions
                    .iter()
                    .filter(|definition| definition.public)
                    .map(|definition| VocabularyDescriptor {
                        owner: &bundle.identity,
                        name: &definition.name,
                        body: &definition.body,
                        dependencies: &bundle.dependencies,
                    })
            })
    }
}

/// Discovers the exact Authoring /2 catalogue from already validated capture facts.
///
/// # Errors
/// Rejects an unsupported authoring profile or cooperative cancellation.
pub fn discover<'a>(
    captured: &'a CapturedExpressionProject,
    profile: &str,
    cancel: &CancellationToken,
) -> Result<Catalogue<'a>, AuthoringError> {
    if profile != PROFILE || !captured.semantic_profiles().matches_frozen() {
        return Err(AuthoringError::Unsupported);
    }
    if cancel.is_cancelled() {
        return Err(AuthoringError::Cancelled);
    }
    Ok(Catalogue {
        captured,
        presentation: Presentation::default(),
    })
}

/// One exact source-local import qualifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImportAlias<'a> {
    /// Module holding the import.
    pub from: &'a str,
    /// Imported logical module.
    pub target: &'a str,
    /// Exact local qualifier.
    pub alias: &'a str,
}

/// One source-local vocabulary qualifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VocabularyAlias<'a> {
    /// Exact local qualifier.
    pub alias: &'a str,
    /// Canonical exact locked owner.
    pub owner: &'a VocabularyIdentity,
}

/// Revision-bound source and contract facts for a complete captured project.
///
/// This overlay includes the complete supplied closure, including private declarations.
/// The host grants access by supplying the complete capture.
pub struct Overlay<'a> {
    /// Original source and validated lock facts used by the compiler.
    catalogue: Catalogue<'a>,
    /// Complete immutable compiler output.
    ir: Shared<ExpressionProjectIr>,
    /// Exact canonical source qualification.
    graph: graph::Graph,
    /// Identity of this source and meaning.
    revision: Revision,
    /// Optional host text for static and project-local descriptors.
    presentation: Presentation<'a>,
}

impl<'a> Overlay<'a> {
    /// Returns the matching static catalogue.
    #[must_use]
    pub const fn catalogue(&self) -> &Catalogue<'a> {
        &self.catalogue
    }

    /// Returns the base revision for this overlay.
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    /// Returns the project's presentation hints in canonical descriptor order.
    #[must_use]
    pub fn presentation(&self) -> &[&'a PresentationHint<'a>] {
        self.presentation.entries()
    }

    /// Actions scoped to an existing captured source. The model carries the editable data.
    #[must_use]
    pub fn unit_edit_actions(&self, module: &str) -> &'static [EditAction] {
        if self
            .sources()
            .binary_search_by_key(&module, |source| source.module_id())
            .is_err()
        {
            return &[];
        }
        &[
            EditAction::AddDeclaration,
            EditAction::EditComments,
            EditAction::EditConnections,
            EditAction::EditDependencies,
            EditAction::EditPresentation,
        ]
    }

    /// Typed ports for a catalogue type or a source nominal in this project.
    #[must_use]
    pub fn type_ports(&self, target: DescriptorId<'_>) -> Option<Ports<'_>> {
        let DescriptorId::Source { module, name } = target else {
            return self.catalogue.type_ports(target);
        };
        let declaration = self.source_declaration(module, name)?;
        let CompositionSignature::Definition(body) = &declaration.signature else {
            return None;
        };
        Some(Ports::nominal(
            body,
            Self::source_type_id(&declaration.identity),
        ))
    }

    /// Typed value ports for a binding, or named argument/result ports for an exported template.
    #[must_use]
    pub fn symbol_ports(&self, owner: &ModuleSymbolIdentity) -> Option<Ports<'_>> {
        if let Ok(index) = self
            .ir
            .declarations
            .binary_search_by(|symbol| symbol.identity.cmp(owner))
        {
            let declaration = &self.ir.declarations[index];
            return Some(match &declaration.signature {
                CompositionSignature::Binding(ty) => {
                    Ports::binding(ty, matches!(declaration.body, Some(ExpressionBody::Input)))
                }
                CompositionSignature::Definition(body) => {
                    Ports::nominal(body, Self::source_type_id(&declaration.identity))
                }
            });
        }
        let index = self
            .ir
            .public_templates
            .binary_search_by(|template| template.identity.cmp(owner))
            .ok()?;
        let template = &self.ir.public_templates[index];
        Some(Ports::template(&template.parameters, &template.result_type))
    }

    /// Looks up a source declaration by canonical module and declaration name.
    fn source_declaration(&self, module: &str, name: &str) -> Option<&ExpressionDeclaration> {
        let index = self
            .ir
            .declarations
            .binary_search_by_key(&(module, name), |declaration| {
                (
                    declaration.identity.module().module_name(),
                    declaration.identity.declaration_name(),
                )
            })
            .ok()?;
        self.ir.declarations.get(index)
    }

    /// Converts a resolved source identity into its borrowed descriptor ID.
    fn source_type_id(owner: &ModuleSymbolIdentity) -> DescriptorId<'_> {
        DescriptorId::Source {
            module: owner.module().module_name(),
            name: owner.declaration_name(),
        }
    }

    /// Replaces hints for this project's static and source nominal descriptors.
    ///
    /// # Errors
    /// Rejects invalid targets, repeated targets, empty hints, limits and cancellation.
    pub fn set_presentation(
        &mut self,
        entries: &'a [PresentationHint<'a>],
        limits: PresentationLimits,
        cancel: &CancellationToken,
    ) -> Result<(), AuthoringError> {
        let (presentation, digest) = Presentation::verify(entries, limits, cancel, |target| {
            self.type_ports(target).is_some()
        })?;
        self.revision.presentation = digest;
        self.presentation = presentation;
        Ok(())
    }

    /// Returns original captured source buffers in module order.
    #[must_use]
    pub fn sources(&self) -> &'a [CapturedProjectSource] {
        self.catalogue.captured.sources()
    }

    /// Returns complete logical modules, including disconnected units.
    #[must_use]
    pub fn modules(&self) -> &[ProjectModule] {
        &self.ir.modules
    }

    /// Returns canonical nominal definitions and binding signatures with source visibility.
    #[must_use]
    pub fn declarations(&self) -> &[ExpressionDeclaration] {
        &self.ir.declarations
    }

    /// Returns exported template contracts in stable symbol order.
    #[must_use]
    pub fn templates(&self) -> &[PublicTemplate] {
        &self.ir.public_templates
    }

    /// Returns exact import aliases in canonical importing-module/target order.
    pub fn imports(&self) -> impl Iterator<Item = ImportAlias<'_>> {
        self.graph.edges().iter().map(|edge| ImportAlias {
            from: edge.from(),
            target: edge.target(),
            alias: edge.alias(),
        })
    }

    /// Returns this module's exact vocabulary aliases in canonical alias order.
    pub fn vocabulary_aliases<'s>(
        &'s self,
        module: &str,
    ) -> impl Iterator<Item = VocabularyAlias<'s>> + use<'s, 'a> {
        self.catalogue
            .captured
            .composition
            .vocabulary_aliases(module)
            .map(|(alias, owner)| VocabularyAlias { alias, owner })
    }

    /// Returns complete declaration locations in the original captured source.
    #[must_use]
    pub fn source_maps(&self) -> &[ProjectSourceMap] {
        &self.ir.source_maps
    }

    /// Returns exact authored expression occurrences and related public locations.
    #[must_use]
    pub fn expression_attributions(&self) -> &[ExpressionAttribution] {
        &self.ir.expression_attributions
    }

    /// Returns source lineage from generated bindings to template applications and axes.
    #[must_use]
    pub fn expansion_attributions(&self) -> &[ExpansionAttribution] {
        &self.ir.expansion_attributions
    }

    /// Returns the original declaration occurrence for a known logical symbol.
    #[must_use]
    pub fn location(&self, symbol: &neutral_ir::ModuleSymbolIdentity) -> Option<SourceLocation> {
        self.ir
            .source_maps
            .binary_search_by(|map| map.declaration.cmp(symbol))
            .ok()
            .map(|index| self.ir.source_maps[index].location)
    }

    /// Returns compiler-validated supplied, reused, omitted and defaulted origin facts.
    #[must_use]
    pub fn origins(&self) -> &[CompositionOrigin] {
        &self.ir.origins
    }
}

/// Inspects the full current project even when the editable model supports only a subset.
///
/// # Errors
/// Rejects an unsupported profile, compiler failure, exceeded controls or cancellation.
pub fn inspect<'a>(
    captured: &'a CapturedExpressionProject,
    profile: &str,
    cancel: &CancellationToken,
) -> Result<Overlay<'a>, AuthoringError> {
    let catalogue = discover(captured, profile, cancel)?;
    let ir = compile_expression_project(captured, cancel).map_err(compiler_error)?;
    overlay(catalogue, ir, cancel)
}

/// Builds the overlay over trusted compiler output without copying semantic bodies.
pub(super) fn overlay<'a>(
    catalogue: Catalogue<'a>,
    ir: Shared<ExpressionProjectIr>,
    cancel: &CancellationToken,
) -> Result<Overlay<'a>, AuthoringError> {
    let captured = catalogue.captured;
    let revision = revision(captured, &ir, cancel)?;
    let graph = graph::build_expression(&captured.composition, cancel)
        .map_err(super::super::composition_error)
        .map_err(compiler_error)?;
    Ok(Overlay {
        catalogue,
        ir,
        graph,
        revision,
        presentation: Presentation::default(),
    })
}

/// Fixed core descriptors, ordered by canonical spelling.
const CORE: [Descriptor; 5] = [
    editable("bool"),
    editable("num"),
    editable("path"),
    editable("string"),
    editable("url"),
];

/// Fixed source construct descriptors, ordered by canonical spelling.
const CONSTRUCTS: [Descriptor; 26] = [
    editable("application"),
    editable("binary"),
    editable("binding"),
    editable("comment"),
    editable("conditional"),
    editable("equality"),
    editable("external-input"),
    editable("import"),
    editable("input-output"),
    editable("interpolation"),
    editable("list"),
    editable("match"),
    editable("matrix"),
    inspectable("module"),
    editable("nullable"),
    editable("record"),
    editable("reference"),
    editable("reuse"),
    editable("scalar"),
    editable("selector"),
    editable("template"),
    editable("text"),
    editable("typed-null"),
    editable("unary"),
    editable("use"),
    editable("variant"),
];

/// Descriptor for an editable source construct or type.
const fn editable(name: &'static str) -> Descriptor {
    Descriptor {
        name,
        availability: Availability::Editable,
    }
}

/// Descriptor for a source construct or type that can be inspected.
const fn inspectable(name: &'static str) -> Descriptor {
    Descriptor {
        name,
        availability: Availability::Inspectable,
    }
}
