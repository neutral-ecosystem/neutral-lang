// SPDX-License-Identifier: Apache-2.0

//! Frozen candidate authoring vectors through the production typed projector.

use super::*;
use neutral_compiler::authoring::{
    self as editor, Application, Argument, AuthoringError, Declaration, DeclarationKind,
    Expression, ExpressionKind, MappingRole, NodeId, Parameter, ScalarType, SourceType,
};
use neutral_ir::expression::{BinaryOperator, templates::ParameterPhase};
use std::collections::BTreeMap;

/// Stable numeric test IDs preserve equality of the literal fixture's opaque labels.
#[derive(Default)]
struct Ids<'a>(BTreeMap<&'a str, NodeId>);

impl<'a> Ids<'a> {
    /// Interns equal fixture labels to equal model IDs, including unresolved labels.
    fn get(&mut self, value: &'a J) -> NodeId {
        let next = self.0.len() as NodeId + 1;
        *self.0.entry(value.as_str().unwrap()).or_insert(next)
    }
}

/// Reads a core type from this bounded, test-owned fixture family.
fn source_type(value: &J) -> SourceType {
    assert_eq!(value[0], "core");
    SourceType::Scalar(match value[1].as_str().unwrap() {
        "bool" => ScalarType::Bool,
        "num" => ScalarType::Num,
        "string" => ScalarType::String,
        name => panic!("unexpected fixture core type {name}"),
    })
}

/// Converts each literal candidate expression to the closed Rust representation.
fn expression<'a>(value: &'a J, ids: &mut Ids<'a>) -> Expression {
    let kind = match value["kind"].as_str().unwrap() {
        "num" => ExpressionKind::Number(value["value"].as_str().unwrap().into()),
        "string" => ExpressionKind::String(value["value"].as_str().unwrap().into()),
        "external" => ExpressionKind::External(ids.get(&value["target"])),
        "bound" => ExpressionKind::Bound(ids.get(&value["binder"])),
        "binary" => {
            assert_eq!(value["operator"], "+");
            ExpressionKind::Binary {
                operator: BinaryOperator::Add,
                operands: Box::new([
                    expression(&value["left"], ids),
                    expression(&value["right"], ids),
                ]),
            }
        }
        "if" => ExpressionKind::If(Box::new(
            ["guard", "then", "else"].map(|key| expression(&value[key], ids)),
        )),
        "instantiate" => ExpressionKind::Instantiate(Application {
            target: ids.get(&value["target"]),
            arguments: value["arguments"]
                .as_array()
                .unwrap()
                .iter()
                .map(|arg| Argument {
                    name: arg["name"].as_str().unwrap().into(),
                    value: expression(&arg["value"], ids),
                })
                .collect(),
        }),
        kind => panic!("unexpected fixture expression {kind}"),
    };
    Expression {
        id: ids.get(&value["id"]),
        kind,
    }
}

/// Converts literal declarations without using the expected source as production input.
fn declaration<'a>(value: &'a J, ids: &mut Ids<'a>) -> Declaration {
    let kind = match value["kind"].as_str().unwrap() {
        "external-input" => DeclarationKind::ExternalInput {
            ty: source_type(&value["type"]),
        },
        "binding" => DeclarationKind::Binding {
            ty: source_type(&value["type"]),
            value: expression(&value["value"], ids),
        },
        "template" => DeclarationKind::Template {
            parameters: value["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|parameter| {
                    assert_eq!(parameter["phase"], "static");
                    assert!(parameter["default"].is_null());
                    Parameter {
                        id: ids.get(&parameter["id"]),
                        name: parameter["name"].as_str().unwrap().into(),
                        phase: ParameterPhase::Static,
                        ty: source_type(&parameter["type"]),
                        default: None,
                    }
                })
                .collect(),
            result: source_type(&value["result_type"]),
            body: expression(&value["body"], ids),
        },
        kind => panic!("unexpected fixture declaration {kind}"),
    };
    Declaration {
        id: ids.get(&value["id"]),
        name: value["name"].as_str().unwrap().into(),
        public: value["public"].as_bool().unwrap(),
        kind,
    }
}

/// Builds an unrelated base capture for projection in the fixture unit's empty dependency closure.
fn base(model: &J) -> CapturedExpressionProject {
    assert_eq!(model["schema"], "neutral.authoring-model/2");
    assert_eq!(model["connections"], json!([]));
    let unit = &model["units"][0];
    assert_eq!(unit["imports"], json!([]));
    assert_eq!(unit["uses"], json!([]));
    assert_eq!(unit["comments"], json!([]));
    let module = unit["module"].as_str().unwrap();
    capture_sources(
        vec![CapturedSourceInput::new(
            unit["source_id"].as_str().unwrap(),
            module,
            format!("neu \"1.0\"\nmodule {module}\nnum seed = 0\n").into_bytes(),
        )],
        vec![],
    )
}

/// Compares unchanged candidate bytes and ranges to projection of the literal typed models.
#[test]
fn integration_authoring_registered_vectors_match_production_bytes_and_mappings() {
    let vectors: J = serde_json::from_str(&input("authoring-vectors.json")).unwrap();
    let cancel = CancellationToken::new();
    for case in vectors["valid"].as_array().unwrap() {
        let model = &case["model"];
        let captured = base(model);
        let snapshot = editor::open(&captured, &cancel).unwrap();
        let mut ids = Ids::default();
        let edited = editor::Model {
            imports: vec![],
            uses: vec![],
            comments: vec![],
            declarations: model["units"][0]["declarations"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| declaration(value, &mut ids))
                .collect(),
            connections: vec![],
        };
        let projected = snapshot
            .project(snapshot.revision(), &edited, &cancel)
            .unwrap_or_else(|error| panic!("{}: {error:?}", case["id"]));
        let expected = &case["expected"];
        assert_eq!(
            projected.captured.sources()[0].bytes(),
            expected["source_utf8"].as_str().unwrap().as_bytes()
        );
        let mapped: Vec<_> = expected["mappings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| {
                assert_eq!(record["source_id"], model["units"][0]["source_id"]);
                editor::Mapping {
                    id: ids.0[record["model_id"].as_str().unwrap()],
                    span: neutral_core::ByteSpan::new(
                        record["start"].as_u64().unwrap(),
                        record["end"].as_u64().unwrap(),
                    )
                    .unwrap(),
                    role: match record["role"].as_str().unwrap() {
                        "declaration" => MappingRole::Declaration,
                        "value" => MappingRole::Value,
                        role => panic!("unexpected fixture role {role}"),
                    },
                }
            })
            .collect();
        assert_eq!(projected.mappings, mapped);
        pipeline_from_capture(&projected.captured);
    }
}

/// Applies literal fixture edits and requires production to reject all invalid typed models.
#[test]
fn integration_authoring_registered_vectors_reject_invalid_typed_edits() {
    let vectors: J = serde_json::from_str(&input("authoring-vectors.json")).unwrap();
    let dispositions: J = serde_json::from_str(&input("dispositions.json")).unwrap();
    let blockers = dispositions["blocked_authoring_vectors"]
        .as_array()
        .unwrap();
    let expected_blockers = ["unknown-model-field", "old-model-profile"];
    assert_eq!(blockers.len(), expected_blockers.len());
    for (record, expected) in blockers.iter().zip(expected_blockers) {
        assert_eq!(record["id"], expected);
        assert_eq!(record["family"], "invalid");
        assert_ne!(record["reason"], "");
    }
    let cancel = CancellationToken::new();
    for case in vectors["invalid"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        if expected_blockers.contains(&id) {
            continue;
        }
        let base_case = vectors["valid"]
            .as_array()
            .unwrap()
            .iter()
            .find(|record| record["id"] == case["base"])
            .unwrap();
        let mut model = base_case["model"].clone();
        let captured = base(&model);
        let snapshot = editor::open(&captured, &cancel).unwrap();
        let mut target = &mut model;
        for key in case["edit"][0].as_array().unwrap() {
            target = if let Some(key) = key.as_str() {
                target.get_mut(key).unwrap()
            } else {
                target
                    .get_mut(usize::try_from(key.as_u64().unwrap()).unwrap())
                    .unwrap()
            };
        }
        *target = case["edit"][1].clone();
        let mut ids = Ids::default();
        let edited = editor::Model {
            imports: vec![],
            uses: vec![],
            comments: vec![],
            declarations: model["units"][0]["declarations"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| declaration(value, &mut ids))
                .collect(),
            connections: vec![],
        };
        let error = snapshot
            .project(snapshot.revision(), &edited, &cancel)
            .err()
            .unwrap();
        match id {
            "missing-argument" => {
                assert!(matches!(error, AuthoringError::Compiler(_)), "{error:?}");
            }
            "orphan-input" | "orphan-binder" | "duplicate-node-id" => {
                assert_eq!(error, AuthoringError::InvalidModel);
            }
            _ => panic!("new invalid fixture lacks a typed comparison"),
        }
    }
}
