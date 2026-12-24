// SPDX-License-Identifier: Apache-2.0

//! Current /3 public entry and occurrence comparisons against frozen reader facts.

use super::*;
use neutral_core::SourceContentDigest;
use neutral_ir::composition::{ValueOriginKind, ValuePathSegment};
use neutral_probe::expression::{
    ExpressionEntryProbeRequest, ExpressionProbeError, inspect_expression_encoded,
};
use neutral_reader::{
    consumer::{EntryRequest, EntrySelection},
    expression::ExpressionEntryError as E,
};
use serde_json::{Value as J, json};

/// Retains the reviewed bytes, not freshly generated expectations.
const CASES: &[u8] = include_bytes!("../fixtures/consumer-boundary/cases.json");
/// Original registered boundary oracle.
const REPORTS: &[u8] = include_bytes!("../fixtures/consumer-boundary/reports.json");

/// Converts only exact source-symbol triples used by the registered fixture.
fn fixture_symbol(value: &J) -> ModuleSymbolIdentity {
    assert_eq!(value.as_array().unwrap().len(), 3);
    ModuleSymbolIdentity::new(
        LogicalModuleIdentity::new(value[0].as_str().unwrap(), value[1].as_str().unwrap()),
        value[2].as_str().unwrap(),
    )
}

/// Serializes actual stable symbols for a literal comparison.
fn symbol_fact(symbol: &ModuleSymbolIdentity) -> J {
    json!([
        symbol.module().language_behavior_version(),
        symbol.module().module_name(),
        symbol.declaration_name()
    ])
}

/// Selects a source nominal contract without a vocabulary or structural fallback.
fn contract(value: &J) -> T {
    assert_eq!(value[0], "source");
    T::Nominal(fixture_symbol(&json!(["1.0", value[1], value[2]])))
}

/// Compares source-produced /3 entry facts through the standalone reader-only probe.
fn compare_entry(
    bytes: &[u8],
    project: &ValidatedExpressionProject,
    request: &J,
    expected: &J,
    view_limits: ExpressionViewLimits,
) {
    let cancel = CancellationToken::new();
    let contract = contract(&request["contract"]);
    let roots: Vec<_> = request["selection"]["roots"]
        .as_array()
        .into_iter()
        .flatten()
        .map(fixture_symbol)
        .collect();
    let selection = match request["selection"]["kind"].as_str().unwrap() {
        "enumerate" => EntrySelection::Enumerate,
        "unique" => EntrySelection::Unique,
        "explicit" => EntrySelection::Explicit(&roots),
        other => panic!("unknown selection {other}"),
    };
    let limits = project.model().limits();
    let identity_limits = neutral_reader::IdentityLimits {
        bytes: limits.project.artifact_bytes,
        nodes: limits.project.nodes,
    };
    let identity = neutral_reader::expression::canonical_expression_project(
        project.ir(),
        identity_limits,
        &cancel,
    )
    .unwrap()
    .identity();
    let actual = inspect_expression_encoded(
        bytes,
        DecodeLimits::hard(),
        limits,
        &ExpressionEntryProbeRequest {
            semantic_profiles: &project.ir().semantic_profiles,
            entry: EntryRequest {
                schema: request["schema"].as_str().unwrap(),
                contract: &contract,
                selection,
            },
            limits: view_limits,
        },
        &cancel,
    );
    match actual {
        Ok(summary) => {
            assert_eq!(expected["status"], "accepted");
            let roots = json!(summary.view.roots().map(symbol_fact).collect::<Vec<_>>());
            let key = if matches!(selection, EntrySelection::Enumerate) {
                "candidates"
            } else {
                "roots"
            };
            assert_eq!(roots, expected[key], "{}", expected["id"]);
            if expected.get("view_values").is_some() {
                assert_eq!(
                    json!(
                        summary
                            .view
                            .declarations()
                            .filter(|d| matches!(d.body, Some(ExpressionBody::Value(_))))
                            .map(|d| symbol_fact(&d.identity))
                            .collect::<Vec<_>>()
                    ),
                    expected["view_values"]
                );
            }
            assert_eq!(summary.logical_identity, identity);
            assert_eq!(expected["project_identity_unchanged"], true);
        }
        Err(ExpressionProbeError::Entry(error)) => {
            assert_eq!(expected["status"], "rejected");
            // Assert the current typed errors and separately pin the historical diagnostic.
            // /3 intentionally merges private, absent and malformed explicit roots.
            let (current, historical) = match expected["id"].as_str().unwrap() {
                "entry-ambiguous" => (E::AmbiguousEntry, "NEU-CONS-007"),
                "entry-no-matching-binding" => (E::MissingEntry, "NEU-CONS-006"),
                "entry-explicit-private" => (E::InvalidInput, "NEU-CONS-005"),
                other => panic!("unexpected rejected entry {other}"),
            };
            assert_eq!(error, current);
            assert_eq!(expected["code"], historical);
        }
        Err(other) => panic!("{}: {other:?}", expected["id"]),
    }
    assert_eq!(
        neutral_reader::expression::canonical_expression_project(
            project.ir(),
            identity_limits,
            &cancel
        )
        .unwrap()
        .identity(),
        identity
    );
}

/// Checks currently exposed public occurrence classification; source and reuse envelopes are separate.
fn compare_origin(project: &ValidatedExpressionProject, request: &J, expected: &J) {
    let owner = fixture_symbol(&request["symbol"]);
    let path: Vec<_> = request["path"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| match part["kind"].as_str().unwrap() {
            "field" => ValuePathSegment::Field(part["name"].as_str().unwrap().into()),
            "index" => ValuePathSegment::Element(part["index"].as_u64().unwrap()),
            other => panic!("unknown origin path {other}"),
        })
        .collect();
    let view = project
        .derive_view(
            &ExpressionViewRequest {
                schema: profile::PROJECT_VIEW_SCHEMA,
                semantic_profiles: &project.ir().semantic_profiles,
                roots: std::slice::from_ref(&owner),
            },
            &CancellationToken::new(),
        )
        .unwrap();
    let origin = view
        .origins()
        .find(|origin| origin.owner == &owner && origin.path == path)
        .unwrap();
    assert_eq!(origin.kind, ValueOriginKind::Supplied);
    assert_eq!(expected["presence"], "supplied");
    assert_eq!(expected["status"], "accepted");
    if expected["id"] == "origin-private-reuse-redacted" {
        let private = fixture_symbol(&json!(["1.0", "example", "hidden"]));
        assert!(!view.declarations().any(|d| d.identity == private));
        assert!(!view.origins().any(|o| o.owner == &private));
        assert!(
            !view
                .structural_edges()
                .any(|e| e.from == &private || e.to == &private)
        );
        assert_eq!(expected["private_source_identifiers_exposed"], false);
        assert_eq!(expected["origin"]["kind"], "reuse");
        // Original use evidence is available on the complete artifact; the public
        // view must not surface the private target or its origin location.
        let reuse = project
            .ir()
            .provenance
            .iter()
            .find(|edge| {
                edge.from == owner
                    && edge.to == private
                    && edge.kind == neutral_ir::project_interface::ProjectPublicEdgeKind::Value
            })
            .unwrap();
        let span = reuse.location.span();
        assert_eq!(
            json!({
                "state": "available",
                "source_digest": reuse.location.source().to_string(),
                "start": span.start(),
                "end": span.end()
            }),
            expected["occurrence"]
        );
    } else {
        assert_eq!(expected["origin"]["kind"], "supplied");
    }
}

/// Every frozen boundary case has an explicit current comparison or named pending disposition.
#[test]
fn integration_registered_consumer_boundary_entry_and_origin_facts() {
    assert_eq!(
        SourceContentDigest::from_bytes(CASES).to_string(),
        "sha256:a56c4b86452123547f8b7e7e0bd186f78aec5a1420862c05b0616f06076c8ef1"
    );
    assert_eq!(
        SourceContentDigest::from_bytes(REPORTS).to_string(),
        "sha256:d4249cc5c5c7f10e053e601401ef54067e4a08816c80b82740aaba3f9dee6bb0"
    );
    let registry: J = serde_json::from_slice(CASES).unwrap();
    let oracles: J = serde_json::from_slice(REPORTS).unwrap();
    let source = registry["artifacts"]["main"]["source_utf8"]
        .as_str()
        .unwrap();
    let captured = capture_sources(
        vec![CapturedSourceInput::new(
            "source:boundary",
            "example",
            source.as_bytes().to_vec(),
        )],
        vec![],
    );
    let (bytes, project) = pipeline_from_capture(&captured);
    // Reuse only control dimensions with a current equivalent; request/report
    // JSON byte ceilings do not describe the typed /3 probe's retained indexes.
    let controls = &registry["controls"];
    let view_limits = ExpressionViewLimits {
        roots: controls["roots"].as_u64().unwrap(),
        closure_edges: controls["closure_edges"].as_u64().unwrap(),
        work: controls["work"].as_u64().unwrap(),
        ..ExpressionViewLimits::default()
    };
    let cases = registry["cases"].as_array().unwrap();
    let reports = oracles["cases"].as_array().unwrap();
    let ids = |items: &[J]| {
        items
            .iter()
            .map(|case| case["id"].as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(ids(cases), ids(reports));
    assert_eq!(cases.len(), 32);
    assert_eq!(cases.len(), ids(cases).len());
    assert_eq!(reports.len(), cases.len());
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let expected = reports.iter().find(|oracle| oracle["id"] == id).unwrap();
        match id {
            "entry-enumerate"
            | "entry-ambiguous"
            | "entry-unique"
            | "entry-no-matching-binding"
            | "entry-explicit-empty"
            | "entry-explicit-private"
            | "entry-explicit-order" => {
                compare_entry(&bytes, &project, &case["request"], expected, view_limits);
            }
            "origin-field" | "origin-list-element" | "origin-private-reuse-redacted" => {
                compare_origin(&project, &case["request"], expected);
            }
            // The registered general selector envelope has no standalone /3 reader API yet.
            "selector-field"
            | "selector-list-index"
            | "selector-index-out-of-range"
            | "selector-type-future-index"
            | "selector-wrong-type"
            | "selector-missing-field"
            | "selector-private-root"
            | "selector-no-implicit-deref"
            | "selector-negative-index"
            | "selector-variant-value"
            | "selector-variant-wrong-active-tag"
            | "selector-limit-exact"
            | "selector-limit-over"
            | "cancelled" => {
                assert_eq!(case["operation"], "select");
            }
            // Historical malformed /2 artifact records are not /3 encoded artifacts.
            "origin-invalid-span" | "incomplete-contract" => {
                assert_ne!(case["artifact"], "main");
            }
            // Historical compatibility requests must not activate earlier project profiles.
            "compat-legacy-document"
            | "compat-project-one"
            | "compat-project-two"
            | "compat-reader-without-consumer"
            | "compat-missing-required-feature"
            | "compat-unknown-wire" => {
                assert_eq!(case["operation"], "compatibility");
            }
            other => panic!("unregistered boundary disposition: {other}"),
        }
    }
}
