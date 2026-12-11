// SPDX-License-Identifier: Apache-2.0

//! Typed authoring ports borrowing exact compiled contracts.

use super::DescriptorId;
use neutral_ir::{
    composition::{CompositionAlternative, CompositionBody, CompositionField},
    expression::templates::TemplateParameter,
    project_interface::ProjectPublicType,
};
use std::slice::Iter;

/// Type of an authoring port with a borrowed canonical contract or nominal ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PortType<'a> {
    /// Fully resolved type, including invariant wrappers and exact ownership.
    Resolved(&'a ProjectPublicType),
    /// Canonical self type of a nominal constructor.
    Nominal(DescriptorId<'a>),
}

/// Source contract governing a port.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PortKind<'a> {
    /// Type of a literal constructor argument.
    Literal,
    /// Record field with validated presence, default and restrictions.
    Field(&'a CompositionField),
    /// Payload of one alternative in a closed variant.
    Alternative,
    /// Named template parameter with phase and any typed default.
    Parameter(&'a TemplateParameter),
    /// Value produced by a constructor, binding or template.
    Result,
    /// Binding value explicitly supplied by a consumer.
    ExternalBinding,
    /// Authored initializer for an immutable binding.
    Initializer,
}

/// Exact typed input or output offered by an authoring descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Port<'a> {
    /// Field, tag, parameter, or conventional value name.
    pub name: &'a str,
    /// Type looked up from the governing core or nominal contract.
    pub ty: PortType<'a>,
    /// Whether this port supplies a value or accepts one, and its contract facts.
    pub kind: PortKind<'a>,
}

impl Port<'_> {
    /// Whether this port supplies a value to the rest of the authored model.
    #[must_use]
    pub const fn is_output(&self) -> bool {
        matches!(self.kind, PortKind::Result)
    }
}

/// Allocation-free, deterministic sequence of typed inputs followed by the value output.
pub struct Ports<'a> {
    /// Shape of inputs defined by this descriptor.
    inputs: Inputs<'a>,
    /// Final typed value port.
    output: Option<Port<'a>>,
}

/// Borrowed port sources. Each uses the contract's existing canonical or parameter order.
enum Inputs<'a> {
    /// Zero or one fixed input.
    Fixed(Option<Port<'a>>),
    /// One input per record field.
    Record(Iter<'a, CompositionField>),
    /// One alternative input per variant payload.
    Variant(Iter<'a, CompositionAlternative>),
    /// Inputs in template parameter order.
    Template(Iter<'a, TemplateParameter>),
}

impl<'a> Ports<'a> {
    /// Built-in scalar literal input and its output.
    pub(super) fn scalar(ty: &'a ProjectPublicType) -> Self {
        let ty = PortType::Resolved(ty);
        Self {
            inputs: Inputs::Fixed(Some(Port {
                name: "literal",
                ty,
                kind: PortKind::Literal,
            })),
            output: Some(Self::output(ty)),
        }
    }

    /// Compiled immutable binding with its exact type and optional declared external port.
    pub(super) fn binding(ty: &'a ProjectPublicType, external: bool) -> Self {
        let ty = PortType::Resolved(ty);
        Self {
            inputs: Inputs::Fixed(Some(Port {
                name: if external { "input" } else { "initializer" },
                ty,
                kind: if external {
                    PortKind::ExternalBinding
                } else {
                    PortKind::Initializer
                },
            })),
            output: Some(Self::output(ty)),
        }
    }

    /// Named fields or variant payloads, plus the same canonical nominal output.
    pub(super) fn nominal(body: &'a CompositionBody, target: DescriptorId<'a>) -> Self {
        Self {
            inputs: match body {
                CompositionBody::Record(fields) => Inputs::Record(fields.iter()),
                CompositionBody::Variant(alternatives) => Inputs::Variant(alternatives.iter()),
            },
            output: Some(Self::output(PortType::Nominal(target))),
        }
    }

    /// Exact template argument and result contracts.
    pub(super) fn template(
        parameters: &'a [TemplateParameter],
        result: &'a ProjectPublicType,
    ) -> Self {
        Self {
            inputs: Inputs::Template(parameters.iter()),
            output: Some(Self::output(PortType::Resolved(result))),
        }
    }

    /// Conventional name and direction of a value output.
    const fn output(ty: PortType<'a>) -> Port<'a> {
        Port {
            name: "value",
            ty,
            kind: PortKind::Result,
        }
    }
}

impl<'a> Iterator for Ports<'a> {
    type Item = Port<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let input = match &mut self.inputs {
            Inputs::Fixed(port) => port.take(),
            Inputs::Record(fields) => fields.next().map(|field| Port {
                name: &field.name,
                ty: PortType::Resolved(&field.ty),
                kind: PortKind::Field(field),
            }),
            Inputs::Variant(alternatives) => alternatives.next().map(|alternative| Port {
                name: &alternative.tag,
                ty: PortType::Resolved(&alternative.ty),
                kind: PortKind::Alternative,
            }),
            Inputs::Template(parameters) => parameters.next().map(|parameter| Port {
                name: &parameter.name,
                ty: PortType::Resolved(&parameter.ty),
                kind: PortKind::Parameter(parameter),
            }),
        };
        input.or_else(|| self.output.take())
    }
}

/// Closed edit actions exposed to generic editors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditAction {
    /// Change inert presentation hints.
    EditPresentation,
    /// Add an authored declaration to the current unit.
    AddDeclaration,
    /// Change dependency directives within the supplied closure.
    EditDependencies,
    /// Change an anchored source comment.
    EditComments,
    /// Change ordinary reuse/reference connection edges.
    EditConnections,
    /// Change this source declaration's authored shape.
    EditDeclaration,
    /// Remove this source declaration from its unit.
    RemoveDeclaration,
}
