// SPDX-License-Identifier: Apache-2.0

//! Registered graph source qualification through the current /3 pipeline.

use super::*;
use neutral_core::{SourceContentDigest, VocabularyContentDigest};
use neutral_vocabulary::{VocabularyLock, composition};
use serde_json::Value as J;

/// Closed top-level envelope of the registered example adapter, separate from core capture.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ExampleRequest {
    schema: String,
    entry: [String; 3],
    target: J,
    bindings: J,
    controls: J,
    alternative: Option<J>,
}

/// Bound the fixture before decoding and preserve duplicate keys until the struct visitor runs.
fn decode_request(bytes: &[u8]) -> Result<J, &'static str> {
    if bytes.len() > 65_536 {
        return Err("EXC-006");
    }
    let request: ExampleRequest = serde_json::from_slice(bytes).map_err(|_| "EXC-006")?;
    if request.schema != "neutral.example-consumer-request/1" {
        return Err("EXC-006");
    }
    Ok(serde_json::json!({
        "schema": request.schema, "entry": request.entry, "target": request.target,
        "bindings": request.bindings, "controls": request.controls, "alternative": request.alternative,
    }))
}

/// Reads immutable test fixtures independently of the temporary portable plan.
fn input(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/expression_pipeline/fixtures/consumer-graphs")
            .join(name),
    )
    .unwrap()
}

/// Captures original source and the exact reviewed vocabulary lock, using only current profiles.
fn graph_capture(source: Vec<u8>, bundle: Vec<u8>) -> CapturedExpressionProject {
    let lock = VocabularyLock::new(
        "ExampleConsumer",
        "1.0.0",
        composition::ENCODING_VERSION,
        composition::SCHEMA_VERSION,
        VocabularyContentDigest::from_bytes(&bundle),
        vec![composition::REQUIRED_FEATURE.to_owned()],
    )
    .unwrap();
    capture_sources(
        vec![CapturedSourceInput::new(
            "source:example-graph",
            "example::graph",
            source,
        )],
        vec![neutral_compiler::CapturedVocabularyInput::new(bundle, lock)],
    )
}

/// Current diagnostic classes differ from the frozen /2 composition classes.
fn current_core_code(id: &str) -> &'static str {
    match id {
        "core-private-reference" => "NEU-EXP-003",
        "core-type" | "core-unknown-tag" | "core-missing-field" => "NEU-EXP-004",
        _ => panic!("unregistered core rejection: {id}"),
    }
}

/// Validates every graph source family and compares applicable consumer facts over decoded data.
#[test]
fn integration_registered_consumer_graph_core_phase() {
    let registry_bytes = input("cases.json");
    let report_bytes = input("reports.json");
    // Original registration pins, not a digest generated from today's outputs.
    assert_eq!(
        SourceContentDigest::from_bytes(&registry_bytes).to_string(),
        "sha256:5a9b6df3186131d7d1a6e3a79534f3d8a7756c1816a974e1827a3f7767bc8840"
    );
    assert_eq!(
        SourceContentDigest::from_bytes(&report_bytes).to_string(),
        "sha256:c52673d935560464c603c640c3995ef7f7f9bab9dbe327041b21b15574b19df1"
    );
    let registry: J = serde_json::from_slice(&registry_bytes).unwrap();
    let reports: J = serde_json::from_slice(&report_bytes).unwrap();
    for file in registry["files"].as_array().unwrap() {
        let digest = SourceContentDigest::from_bytes(&input(file["file"].as_str().unwrap()));
        assert_eq!(
            digest.to_string(),
            format!("sha256:{}", file["sha256"].as_str().unwrap())
        );
    }
    let valid = serde_json::to_vec(&registry["defaults"]).unwrap();
    assert_eq!(decode_request(&valid).unwrap(), registry["defaults"]);
    assert_eq!(decode_request(&valid[..valid.len() - 1]), Err("EXC-006"));
    assert_eq!(decode_request(&vec![b' '; 65_537]), Err("EXC-006"));
    let cases = registry["cases"].as_array().unwrap();
    let oracles = reports["cases"].as_array().unwrap();
    let ids = |cases: &[J]| {
        cases
            .iter()
            .map(|case| case["id"].as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(ids(cases), ids(oracles));
    assert_eq!(ids(cases).len(), 31);
    assert_eq!(cases.len(), oracles.len());
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let expected = oracles.iter().find(|oracle| oracle["id"] == id).unwrap();
        let captured = graph_capture(
            input(case["source"].as_str().unwrap()),
            input("bundle.json"),
        );
        let result = compile_expression_project(&captured, &CancellationToken::new());
        if expected["core"]["status"] == "accepted" {
            assert!(result.is_ok(), "{id}: {:?}", result.err());
            let (_, decoded) = pipeline_from_capture(&captured);
            let cancel = CancellationToken::new();
            let editor = neutral_compiler::authoring::open(&captured, &cancel).unwrap();
            let projected = editor
                .project(editor.revision(), editor.model(), &cancel)
                .unwrap();
            let (_, authored) = pipeline_from_capture(&projected.captured);
            assert_eq!(&*projected.ir, authored.ir(), "{id}");
            assert_eq!(
                decoded.ir().semantic_profiles,
                SemanticProfiles::try_frozen().unwrap()
            );
            if case.get("request_file").is_none() {
                compare_graph(&decoded, case, &registry["defaults"], expected);
                // Reformatting changes byte offsets. The frozen span belongs to the original capture.
                if id != "public-reuse-origin-redacted" {
                    compare_graph(&authored, case, &registry["defaults"], expected);
                }
            } else {
                let bytes = input(case["request_file"].as_str().unwrap());
                let code = decode_request(&bytes).unwrap_err();
                assert_eq!(expected["report"]["diagnostics"][0]["code"], code, "{id}");
            }
        } else {
            let error = result.err().unwrap_or_else(|| panic!("{id} accepted"));
            assert_eq!(error.code, current_core_code(id), "{id}");
            assert!(expected["report"].is_null());
        }
    }
}

use neutral_reader::consumer::{ENTRY_REQUEST_SCHEMA, EntryRequest, EntrySelection};
use serde_json::json;
mod policy;
use policy::{GraphResult, inspect_graph, rejected};

/// Builds an exact symbol for the example graph module.
fn graph_symbol(name: &str) -> ModuleSymbolIdentity {
    ModuleSymbolIdentity::new(LogicalModuleIdentity::new("1.0", "example::graph"), name)
}

/// Checks retained source occurrence separately from redacted public reuse data.
fn compare_reuse(
    project: &ValidatedExpressionProject,
    view: &neutral_reader::expression::ExpressionView,
    expected: &J,
    outcome: &mut GraphResult,
) {
    let seed = graph_symbol("seed");
    let private = graph_symbol("internal");
    let reuse = project
        .ir()
        .provenance
        .iter()
        .find(|edge| {
            edge.from == seed
                && edge.to == private
                && edge.kind == neutral_ir::project_interface::ProjectPublicEdgeKind::Value
        })
        .unwrap();
    // Compare the actual retained public-use location; do not expose the private origin.
    let span = reuse.location.span();
    let observed = json!({"state":"available","source_digest":reuse.location.source().to_string(),"start":span.start(),"end":span.end()});
    assert_eq!(observed, expected["facts"]["occurrence"]);
    assert!(
        view.structural_edges()
            .all(|edge| edge.from != &private && edge.to != &private)
    );
    assert!(
        view.expression_attributions()
            .all(|origin| origin.owner != &private)
    );
    let facts = outcome
        .as_mut()
        .unwrap_or_else(|_| panic!("expected accepted reuse"));
    facts["value"] = facts["map_entries"][0][1].clone();
    facts["occurrence"] = observed;
    // /3 exposes safe public materialized data but not a public reuse-origin envelope.
    // The older origin envelope remains a separate public integration requirement.
    facts["private_names_in_report"] = json!(
        view.declarations()
            .filter(|d| !d.public)
            .map(|d| d.identity.declaration_name())
            .collect::<Vec<_>>()
    );
}

/// Compares current public data and example classifications without asserting retired wire receipts.
fn compare_graph(project: &ValidatedExpressionProject, case: &J, defaults: &J, expected: &J) {
    let id = case["id"].as_str().unwrap();
    let mut request = defaults.clone();
    for key in ["entry", "target", "alternative"] {
        if let Some(value) = case.get(key) {
            request[key] = value.clone();
        }
    }
    for key in ["bindings", "controls"] {
        if let Some(overrides) = case.get(key) {
            for (name, value) in overrides.as_object().unwrap() {
                request[key][name] = value.clone();
            }
        }
    }
    let cancel = CancellationToken::new();
    if case["cancelled"] == true {
        cancel.cancel();
    }
    let root = graph_symbol(request["entry"][2].as_str().unwrap());
    let contract = T::VocabularyNominal {
        identity: "ExampleConsumer".into(),
        version: "1.0.0".into(),
        name: "Graph".into(),
    };
    let selection = project.entries(
        &EntryRequest {
            schema: ENTRY_REQUEST_SCHEMA,
            contract: &contract,
            selection: EntrySelection::Explicit(std::slice::from_ref(&root)),
        },
        &project.ir().semantic_profiles,
        ExpressionViewLimits::default(),
        &cancel,
    );
    let observed = match selection {
        Ok(selection) => {
            let view = selection.derive_view(&cancel).unwrap();
            assert!(
                view.declarations()
                    .all(|d| d.public && d.identity.declaration_name() != "internal")
            );
            let mut outcome = inspect_graph(&view, &request);
            if id == "public-reuse-origin-redacted" {
                compare_reuse(project, &view, expected, &mut outcome);
            }
            outcome
        }
        Err(neutral_reader::expression::ExpressionEntryError::Cancelled) => {
            Err(rejected("EXC-011"))
        }
        Err(neutral_reader::expression::ExpressionEntryError::InvalidInput) => {
            Err(rejected("EXC-010"))
        }
        Err(error) => panic!("{id}: {error:?}"),
    };
    match observed {
        Ok(facts) => {
            assert_eq!(expected["report"]["status"], "accepted", "{id}");
            for (key, literal) in expected["facts"].as_object().into_iter().flatten() {
                // Historical occurrence-specific report and count projections have separate gates.
                if key == "origin" {
                    assert_eq!(id, "public-reuse-origin-redacted");
                    continue;
                }
                if key == "prerequisites" && literal.is_number() {
                    assert_eq!(
                        json!(facts[key].as_array().unwrap().len()),
                        *literal,
                        "{id}: {key}"
                    );
                } else {
                    assert_eq!(facts[key], *literal, "{id}: {key}");
                }
            }
        }
        Err(failure) => {
            assert_eq!(expected["report"]["status"], failure.status, "{id}");
            assert_eq!(
                expected["report"]["diagnostics"][0]["code"], failure.code,
                "{id}"
            );
            let diagnostic = &expected["report"]["diagnostics"][0];
            let (owner, path) = failure
                .site
                .unwrap_or_else(|| (root.declaration_name().to_owned(), json!([])));
            assert_eq!(
                diagnostic["subject"],
                json!(["1.0", "example::graph", owner]),
                "{id}"
            );
            assert_eq!(diagnostic["path"], path, "{id}");
            for (key, literal) in expected["facts"].as_object().into_iter().flatten() {
                assert_eq!(failure.facts[key], *literal, "{id}: {key}");
            }
        }
    }
}
