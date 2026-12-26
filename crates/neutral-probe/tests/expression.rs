// SPDX-License-Identifier: Apache-2.0

//! Reader-only successor inspection over real encoded nominal entries, without compiler linkage.

use neutral_core::{
    ByteSpan, CancellationToken, SemanticDigest, SourceContentDigest, SourceLocation,
    StructuralLimits, allocation::Shared, profile::V1_SOURCE_PROFILE,
};
use neutral_encoding::{DecodeLimits, expression::encode_expression_project, hard_project_limits};
use neutral_ir::{
    LogicalModuleIdentity, ModuleSymbolIdentity,
    composition::{
        CompositionBody,
        project::{CompositionResourceFacts, CompositionSignature},
    },
    expression::{
        ExpressionBody,
        profile::{self, ExpressionLimits, SemanticProfiles},
        project::{
            ExpressionDeclaration, ExpressionProjectIr, ExpressionResourceFacts,
            inspect_expression_project_resources,
        },
        templates::ExpansionLimits,
    },
    project::{
        ProjectModule, ProjectProvenance, ProjectResourceFacts, ProjectSource, ProjectSourceMap,
    },
    project_identity::{IdentityLimits, expression_interface},
    project_interface::{ProjectPublicEdgeKind, ProjectPublicType},
};
use neutral_probe::expression::{
    ExpressionEntryProbeRequest, ExpressionProbeError, inspect_expression_encoded,
    render_standalone_expression,
};
use neutral_reader::{
    SemanticLimits, ValidatedExpressionProject,
    composition::{CompositionScalarLimits, ProjectCompositionLimits},
    consumer::{ENTRY_REQUEST_SCHEMA, EntryRequest, EntrySelection},
    expression::{ExpressionEntryError, ExpressionViewLimits},
};
use std::{fs, process::Command};

/// Uses logical identities, never a filesystem path, for independently authored probe inputs.
fn symbol(name: &str) -> ModuleSymbolIdentity {
    ModuleSymbolIdentity::new(LogicalModuleIdentity::new(V1_SOURCE_PROFILE, "probe"), name)
}

/// Selects independent hard semantic controls with a bounded captured-catalogue policy.
fn semantic_limits() -> SemanticLimits {
    SemanticLimits {
        project: hard_project_limits(),
        composition: ProjectCompositionLimits::from_vocabulary(
            CompositionScalarLimits::from_structural(StructuralLimits::new(1_048_576, 64).unwrap()),
        ),
        expression: ExpressionLimits::hard(),
        expansion: ExpansionLimits::default(),
    }
}

/// Retains a raw empty-record contract and two explicitly external public entries.
fn raw_fixture() -> (ExpressionProjectIr, SemanticLimits) {
    let semantic = semantic_limits();
    let source = b"captured-probe-fixture";
    let digest = SourceContentDigest::from_bytes(source);
    let location = SourceLocation::new(digest, ByteSpan::new(0, 20).unwrap());
    let contract = ProjectPublicType::Nominal(symbol("Entry"));
    let ir = ExpressionProjectIr {
        schema: profile::PROJECT_IR_SCHEMA.into(),
        modules: vec![ProjectModule {
            identity: symbol("Entry").module().clone(),
            imports: vec![],
        }],
        declarations: vec![
            ExpressionDeclaration {
                identity: symbol("Entry"),
                public: true,
                signature: CompositionSignature::Definition(CompositionBody::Record(vec![])),
                body: None,
            },
            ExpressionDeclaration {
                identity: symbol("first"),
                public: true,
                signature: CompositionSignature::Binding(contract.clone()),
                body: Some(ExpressionBody::Input),
            },
            ExpressionDeclaration {
                identity: symbol("second"),
                public: true,
                signature: CompositionSignature::Binding(contract),
                body: Some(ExpressionBody::Input),
            },
        ],
        vocabularies: vec![],
        interface_digest: SemanticDigest::from_raw_bytes([0; 32]),
        sources: vec![ProjectSource {
            module: "probe".into(),
            source_id: "source:probe".into(),
            digest,
            byte_len: source.len() as u64,
        }],
        source_maps: ["Entry", "first", "second"]
            .into_iter()
            .map(|name| ProjectSourceMap {
                declaration: symbol(name),
                location,
            })
            .collect(),
        provenance: ["first", "second"]
            .into_iter()
            .map(|name| ProjectProvenance {
                from: symbol(name),
                to: symbol("Entry"),
                kind: ProjectPublicEdgeKind::Type,
                location,
            })
            .collect(),
        limits: semantic.project,
        resources: ProjectResourceFacts {
            source_units: 1,
            source_bytes: source.len() as u64,
            vocabulary_units: 0,
            vocabulary_bytes: 0,
            declarations: 3,
            import_edges: 0,
            value_nodes: 0,
        },
        vocabulary_sources: vec![],
        origins: vec![],
        composition_limits: semantic.composition.policy(),
        composition_resources: CompositionResourceFacts::from_values([0; 7]),
        semantic_profiles: SemanticProfiles::try_frozen().unwrap(),
        public_templates: vec![],
        expression_limits: semantic.expression,
        expansion_limits: semantic.expansion,
        expression_resources: ExpressionResourceFacts {
            input_declarations: 2,
            ..Default::default()
        },
        expression_attributions: vec![],
        expansion_attributions: vec![],
    };
    (ir, semantic)
}

/// Recomputes producer facts, validates reader authority and encodes the complete artifact.
fn fixture() -> (Vec<u8>, SemanticLimits) {
    let (ir, semantic) = raw_fixture();
    (encoded(ir, &semantic), semantic)
}

/// Publishes bytes only after complete authority accepts the independent fixture.
fn encoded(mut ir: ExpressionProjectIr, semantic: &SemanticLimits) -> Vec<u8> {
    let cancel = CancellationToken::new();
    ir.resources.declarations = ir.declarations.len() as u64;
    ir.composition_resources =
        inspect_expression_project_resources(&ir, ir.limits, ir.composition_limits, &cancel)
            .unwrap();
    ir.resources.value_nodes = ir.composition_resources.retained_value_nodes;
    ir.interface_digest = SemanticDigest::from_raw_bytes(
        expression_interface(
            &ir,
            IdentityLimits {
                bytes: ir.limits.artifact_bytes,
                nodes: ir.limits.nodes,
            },
            &cancel,
        )
        .unwrap()
        .identity()
        .as_bytes(),
    );
    let project =
        ValidatedExpressionProject::from_ir(Shared::try_new(ir).unwrap(), *semantic, &cancel)
            .unwrap();
    encode_expression_project(&project, &cancel).unwrap()
}

#[test]
fn system_standalone_probe_accepts_current_expression_artifact() {
    let (bytes, _) = fixture();
    let directory = neutral_test_support::TestDirectory::new().unwrap();
    let path = directory.path().join("current.nir");
    fs::write(&path, bytes).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_neutral-probe"))
        .arg("--json")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("neutral.project-identity/3"));
    assert!(stdout.contains("neutral.project-ir/3"));
    assert!(stdout.contains("probe::first"));
    assert!(!stdout.contains("source:probe"));
    let invalid = Command::new(env!("CARGO_BIN_EXE_neutral-probe"))
        .arg("--json")
        .arg("--root")
        .arg("probe::private")
        .arg(&path)
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert_eq!(invalid.stdout, []);
    let selected = Command::new(env!("CARGO_BIN_EXE_neutral-probe"))
        .arg("--json")
        .arg("--root")
        .arg("probe::first")
        .arg(&path)
        .output()
        .unwrap();
    assert!(selected.status.success());
    let selected = String::from_utf8(selected.stdout).unwrap();
    assert!(selected.contains("probe::first"));
    assert!(!selected.contains("probe::second"));
}

#[test]
#[cfg(unix)]
/// Opens a native artifact path whose filename cannot be represented as UTF-8.
fn system_standalone_probe_accepts_a_non_utf8_artifact_path() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};

    let (bytes, _) = fixture();
    let directory = neutral_test_support::TestDirectory::new().unwrap();
    let path = directory
        .path()
        .join(OsStr::from_bytes(b"current-\xff.nir"));
    fs::write(&path, bytes).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_neutral-probe"))
        .arg("--json")
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("probe::first")
    );
}

#[test]
/// Lets a caller select an artifact whose relative path begins with a dash.
fn system_standalone_probe_accepts_an_artifact_after_the_option_terminator() {
    let (bytes, _) = fixture();
    let directory = neutral_test_support::TestDirectory::new().unwrap();
    let artifact = "--current.nir";
    fs::write(directory.path().join(artifact), bytes).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_neutral-probe"))
        .current_dir(directory.path())
        .args(["--json", "--", artifact])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("probe::first")
    );
}

/// Unsupported complete frames reject at the process boundary without stdout publication.
fn reject_standalone_magic(bytes: &[u8]) {
    let directory = neutral_test_support::TestDirectory::new().unwrap();
    let path = directory.path().join("unsupported.nir");
    fs::write(&path, bytes).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_neutral-probe"))
        .arg("--json")
        .arg(path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(output.stdout, []);
    assert!(String::from_utf8_lossy(&output.stderr).contains("NIR-PROJECT-CBOR/3"));
}

/// Each historical or unknown frame is a separately discovered process regression.
macro_rules! unsupported_frames {
    ($($name:ident => $bytes:expr),* $(,)?) => {$(
        #[test]
        fn $name() { reject_standalone_magic($bytes); }
    )*};
}
unsupported_frames! {
    system_probe_rejects_document_magic => b"NEUIR\r\n\x1a",
    system_probe_rejects_project_one_magic => b"NEUPR\r\n\x1a",
    system_probe_rejects_project_two_magic => b"NEUP2\r\n\x1a",
    system_probe_rejects_future_project_magic => b"NEUP4\r\n\x1a",
    system_probe_rejects_unknown_magic => b"NOPE\r\n\x1a",
}

#[test]
fn standalone_renderer_is_bounded_fallible_and_recovers_after_failure() {
    use neutral_core::allocation::testing;
    let (bytes, _) = fixture();
    let cancel = CancellationToken::new();
    let render = |cancel: &CancellationToken| render_standalone_expression(&bytes, None, cancel);
    let (accepted, count) = testing::observe(None, || render(&cancel));
    let accepted = accepted.unwrap();
    assert!(accepted.starts_with(&format!(
        "{{\n  \"encoding\": \"{}\",\n  \"identity_profile\": \"{}\",\n",
        neutral_ir::expression::profile::ENCODING,
        neutral_ir::expression::profile::IDENTITY_PROFILE,
    )));
    assert!(accepted.contains("\"public_roots\": ["));
    assert!(accepted.contains("probe::first"));
    assert!(!accepted.contains("source:probe"));
    assert_ne!(count, 0);
    for index in 0..count {
        let (failed, _) = testing::observe(Some(index), || render(&cancel));
        assert!(failed.is_err(), "reservation {index}");
        let signal = CancellationToken::new();
        let (failed, _) = testing::observe_cancellation(index, &signal, || render(&signal));
        assert!(failed.is_err(), "cancellation {index}");
    }
    let recovered = render(&cancel).unwrap();
    assert_eq!(recovered, accepted);
    for roots in [
        vec!["probe::first".to_owned(), "probe::first".to_owned()],
        vec!["probe::private".to_owned()],
    ] {
        assert_eq!(
            render_standalone_expression(&bytes, Some(&roots), &cancel).unwrap_err(),
            ExpressionProbeError::Entry(ExpressionEntryError::InvalidInput)
        );
    }
}

/// Builds an exact request whose selection remains independent from complete artifact identity.
fn request<'a>(
    profiles: &'a SemanticProfiles,
    contract: &'a ProjectPublicType,
    selection: EntrySelection<'a>,
) -> ExpressionEntryProbeRequest<'a> {
    ExpressionEntryProbeRequest {
        semantic_profiles: profiles,
        entry: EntryRequest {
            schema: ENTRY_REQUEST_SCHEMA,
            contract,
            selection,
        },
        limits: ExpressionViewLimits::default(),
    }
}

#[test]
/// Public entry roots change projection, never complete logical/interface identity or counts.
fn property_independent_probe_selects_entries_without_rewriting_complete_identity() {
    let (bytes, semantic) = fixture();
    let profiles = SemanticProfiles::try_frozen().unwrap();
    let contract = ProjectPublicType::Nominal(symbol("Entry"));
    let cancel = CancellationToken::new();
    let all = inspect_expression_encoded(
        &bytes,
        DecodeLimits::hard(),
        semantic,
        &request(&profiles, &contract, EntrySelection::Enumerate),
        &cancel,
    )
    .unwrap();
    assert_eq!((all.modules, all.declarations), (1, 3));
    assert_eq!(all.resources.values(), [0, 0, 2, 0, 0, 0, 0]);
    assert_eq!(
        all.view
            .roots()
            .map(ModuleSymbolIdentity::declaration_name)
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
    let roots = [symbol("second")];
    let selected = inspect_expression_encoded(
        &bytes,
        DecodeLimits::hard(),
        semantic,
        &request(&profiles, &contract, EntrySelection::Explicit(&roots)),
        &cancel,
    )
    .unwrap();
    assert_eq!(all.logical_identity, selected.logical_identity);
    assert_eq!(all.interface_identity, selected.interface_identity);
    assert_eq!(
        selected
            .view
            .declarations()
            .map(|d| d.identity.declaration_name())
            .collect::<Vec<_>>(),
        ["Entry", "second"]
    );
    assert_eq!(selected.declarations, 3);
}

#[test]
/// Unsupported profiles and cancellation reject before attempting hostile decoding.
fn independent_probe_preflight_never_falls_back_to_another_profile() {
    let (_, semantic) = fixture();
    let mut profiles = SemanticProfiles::try_frozen().unwrap();
    profiles
        .required_features
        .push("unsupported-feature".into());
    let contract = ProjectPublicType::Nominal(symbol("Entry"));
    let request = request(&profiles, &contract, EntrySelection::Unique);
    assert_eq!(
        inspect_expression_encoded(
            &[],
            DecodeLimits::hard(),
            semantic,
            &request,
            &CancellationToken::new()
        )
        .unwrap_err(),
        ExpressionProbeError::Entry(ExpressionEntryError::Unsupported)
    );
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        inspect_expression_encoded(&[], DecodeLimits::hard(), semantic, &request, &cancel)
            .unwrap_err(),
        ExpressionProbeError::Entry(ExpressionEntryError::Cancelled)
    );
}

#[test]
/// Selection ambiguity and independently exhausted summary controls fail atomically.
fn independent_probe_rejects_ambiguous_entries_and_summary_limits() {
    let (bytes, semantic) = fixture();
    let profiles = SemanticProfiles::try_frozen().unwrap();
    let contract = ProjectPublicType::Nominal(symbol("Entry"));
    let cancel = CancellationToken::new();
    let mut request = request(&profiles, &contract, EntrySelection::Unique);
    assert_eq!(
        inspect_expression_encoded(&bytes, DecodeLimits::hard(), semantic, &request, &cancel)
            .unwrap_err(),
        ExpressionProbeError::Entry(ExpressionEntryError::AmbiguousEntry)
    );
    request.entry.selection = EntrySelection::Enumerate;
    for limits in [
        ExpressionViewLimits {
            output_bytes: 0,
            ..Default::default()
        },
        ExpressionViewLimits {
            work: 0,
            ..Default::default()
        },
    ] {
        request.limits = limits;
        assert_eq!(
            inspect_expression_encoded(&bytes, DecodeLimits::hard(), semantic, &request, &cancel)
                .unwrap_err(),
            ExpressionProbeError::Entry(ExpressionEntryError::Limit)
        );
    }
    request.limits = ExpressionViewLimits::default();
    assert!(
        inspect_expression_encoded(
            &bytes[..bytes.len() - 1],
            DecodeLimits::hard(),
            semantic,
            &request,
            &cancel
        )
        .is_err()
    );
    assert!(
        inspect_expression_encoded(&bytes, DecodeLimits::hard(), semantic, &request, &cancel)
            .is_ok()
    );
}

#[test]
/// A caller may admit the public interface yet exhaust complete logical identity framing.
fn independent_probe_reports_identity_limits_without_returning_partial_summary() {
    let (mut ir, mut semantic) = raw_fixture();
    let location = ir.source_maps[0].location;
    for index in 0..8 {
        let identity = symbol(&format!("Hidden{index}"));
        ir.declarations.push(ExpressionDeclaration {
            identity: identity.clone(),
            public: false,
            signature: CompositionSignature::Definition(CompositionBody::Record(vec![])),
            body: None,
        });
        ir.source_maps.push(ProjectSourceMap {
            declaration: identity,
            location,
        });
    }
    ir.declarations.sort_by(|a, b| a.identity.cmp(&b.identity));
    ir.source_maps
        .sort_by(|a, b| a.declaration.cmp(&b.declaration));
    let bytes = encoded(ir, &semantic);
    let profiles = SemanticProfiles::try_frozen().unwrap();
    let contract = ProjectPublicType::Nominal(symbol("Entry"));
    let request = request(&profiles, &contract, EntrySelection::Enumerate);
    let cancel = CancellationToken::new();
    let mut saw_identity_limit = false;
    for nodes in 1..=256 {
        semantic.project.nodes = nodes;
        match inspect_expression_encoded(&bytes, DecodeLimits::hard(), semantic, &request, &cancel)
        {
            Err(ExpressionProbeError::Identity(neutral_reader::IdentityError::Limit)) => {
                saw_identity_limit = true;
                break;
            }
            Err(ExpressionProbeError::Decode(_)) => {}
            result => panic!("unexpected boundary result at {nodes}: {result:?}"),
        }
    }
    assert!(saw_identity_limit);
    semantic.project = hard_project_limits();
    assert!(
        inspect_expression_encoded(&bytes, DecodeLimits::hard(), semantic, &request, &cancel)
            .is_ok()
    );
}

#[test]
/// Every probe reservation fails atomically while a previous accepted view remains usable.
fn independent_probe_allocation_and_cancellation_recover_without_partial_authority() {
    use neutral_core::allocation::testing;
    let (bytes, semantic) = fixture();
    let profiles = SemanticProfiles::try_frozen().unwrap();
    let contract = ProjectPublicType::Nominal(symbol("Entry"));
    let request = request(&profiles, &contract, EntrySelection::Enumerate);
    let cancel = CancellationToken::new();
    let inspect = |cancel: &CancellationToken| {
        inspect_expression_encoded(&bytes, DecodeLimits::hard(), semantic, &request, cancel)
    };
    let (accepted, count) = testing::observe(None, || inspect(&cancel));
    let accepted = accepted.unwrap();
    assert_ne!(count, 0);
    for index in 0..count {
        let (failed, _) = testing::observe(Some(index), || inspect(&cancel));
        assert!(failed.is_err(), "reservation {index}");
        let signal = CancellationToken::new();
        let (failed, _) = testing::observe_cancellation(index, &signal, || inspect(&signal));
        assert!(failed.is_err(), "cancellation {index}");
        assert_eq!(accepted.view.roots().count(), 2);
    }
    let recovered = inspect(&cancel).unwrap();
    assert_eq!(recovered.logical_identity, accepted.logical_identity);
    assert_eq!(recovered.interface_identity, accepted.interface_identity);
}

use neutral_encoding::expression::decode_expression_project;
use neutral_ir::{
    ExactNumber, composition::BindingValue as V, expression::SelectorSegment,
    project_interface::ProjectPublicType as T,
};
use neutral_reader::{
    consumer::{
        ConsumerContext, ConsumerError, ConsumerLimits, ConsumerLocation, ConsumerProtocol,
        LocationUnavailable,
        expression::{
            ExpressionConsumerBoundary, ExpressionConsumerError, ExpressionConsumerPolicy,
        },
    },
    expression::{ExpressionInspectionLimits, GuardCondition},
};
use neutral_semantics::{
    Binding, BindingKey, BindingState, EvaluationError, EvaluationRequest, EvaluationResult as R,
    OutputAssociation,
};

/// Frozen fixture symbols use the pipeline source profile.
fn pipeline_symbol(name: &str) -> ModuleSymbolIdentity {
    ModuleSymbolIdentity::new(LogicalModuleIdentity::new("1.0", "pipeline"), name)
}

/// Consumer revisions are deliberately independent of artifact identity.
fn revisions<'a>(
    adapter_revision: &'a str,
    target_revision: &'a str,
    input_revision: &'a str,
) -> ConsumerContext<'a> {
    ConsumerContext {
        adapter_revision,
        target_revision,
        input_revision,
    }
}

/// Consumer-owned prerequisite fields remain ordinary values, never implicit output demands.
#[test]
fn integration_prerequisites_do_not_become_guarded_value_edges() {
    let cancel = CancellationToken::new();
    let bytes = include_bytes!("consumer.bin");
    let project =
        decode_expression_project(bytes, DecodeLimits::hard(), semantic_limits(), &cancel).unwrap();

    let [entry, enabled, producer, prepare] =
        ["entry", "enabled", "producer", "prepare"].map(pipeline_symbol);
    let result = pipeline_contract("Result");
    let plan = pipeline_contract("Plan");
    let profiles = SemanticProfiles::try_frozen().unwrap();
    let summary = inspect_expression_encoded(
        bytes,
        DecodeLimits::hard(),
        semantic_limits(),
        &request(&profiles, &plan, EntrySelection::Unique),
        &cancel,
    )
    .unwrap();
    let operation = pipeline_contract("Operation");
    check_closure(&project, &summary.view, &operation, &result, &cancel);
    let report = pipeline_contract("Report");
    let associations = [OutputAssociation {
        target: &producer,
        result_type: &result,
    }];
    let register = |supported_features| {
        ExpressionConsumerBoundary::new(
            &project,
            ExpressionConsumerPolicy {
                protocol: ConsumerProtocol {
                    report_contract: &report,
                    supported_features,
                    diagnostic_codes: &[],
                },
                associations: &associations,
            },
            ConsumerLimits::default(),
            &cancel,
        )
    };
    assert!(matches!(
        register(&[]),
        Err(ExpressionConsumerError::Consumer(
            ConsumerError::Unsupported
        ))
    ));
    let boundary = register(profile::REQUIRED_FEATURES).unwrap();
    let context = revisions("mapping-1", "target-2", "input-3");
    let off = V::Bool(false);
    let bindings = [Binding {
        key: BindingKey::Input(&enabled),
        ty: &T::Bool,
        state: BindingState::Value(&off),
    }];
    let evaluation = EvaluationRequest {
        selected: &entry,
        profiles: &profiles,
        bindings: &bindings,
        associations: &[],
        limits: ExpressionLimits::hard(),
    };
    check_references(&boundary, &evaluation, operation, &cancel);
    check_profiles(&boundary, &evaluation, context, &cancel);
    let outcome = boundary.evaluate(&evaluation, context, &cancel).unwrap();
    assert_eq!(outcome.project_identity, summary.logical_identity);
    let revised = revisions("mapping-2", "target-3", "input-4");
    let next = boundary.evaluate(&evaluation, revised, &cancel).unwrap();
    assert_eq!(next.project_identity, outcome.project_identity);
    assert_eq!(next.context.adapter_revision, revised.adapter_revision);
    assert_eq!(next.context.target_revision, revised.target_revision);
    assert_eq!(next.context.input_revision, revised.input_revision);
    assert!(matches!(
        outcome.attribution,
        ConsumerLocation::Unavailable(LocationUnavailable::NotRetained)
    ));
    assert_eq!(outcome.context.adapter_revision, "mapping-1");
    assert_eq!(outcome.context.target_revision, "target-2");
    assert_eq!(outcome.context.input_revision, "input-3");
    assert_eq!(
        outcome.outcome,
        R::Value {
            ty: &plan,
            value: V::Record(vec![
                (
                    "prerequisites".into(),
                    Some(V::List(vec![V::Reference(prepare)]))
                ),
                (
                    "value".into(),
                    Some(V::Number(
                        ExactNumber::from_source("0.125", 128, 128).unwrap()
                    ))
                ),
            ])
        }
    );
}

/// Inspect the selected plan independently of supplied bindings.
fn check_closure(
    project: &ValidatedExpressionProject,
    view: &neutral_reader::expression::ExpressionView,
    operation: &T,
    result: &T,
    cancel: &CancellationToken,
) {
    let profiles = &project.ir().semantic_profiles;
    let [entry, enabled, producer, prepare] =
        ["entry", "enabled", "producer", "prepare"].map(pipeline_symbol);
    let selector = [
        SelectorSegment::Field("values".into()),
        SelectorSegment::Index(1),
    ];
    assert_eq!(view.roots().collect::<Vec<_>>(), [&entry]);

    let operations = project
        .entries(
            &request(profiles, operation, EntrySelection::Enumerate).entry,
            profiles,
            ExpressionViewLimits::default(),
            cancel,
        )
        .unwrap();
    assert_eq!(
        operations
            .bindings()
            .iter()
            .map(|d| &d.identity)
            .collect::<Vec<_>>(),
        [&prepare, &producer]
    );
    assert!(view.declarations().all(|d| d.public));
    let bundle = view
        .vocabularies()
        .find(|v| v.identity() == "PipelineDomain")
        .unwrap();
    let fields = bundle
        .definitions()
        .find(|definition| definition.name == "Result")
        .unwrap();
    let neutral_ir::composition::CompositionBody::Record(members) = &fields.body else {
        panic!("expected a record result");
    };
    let lookup = |name: &str| {
        members
            .iter()
            .find(|member| member.name == name)
            .map(|member| &member.ty)
    };
    assert_eq!(lookup("values"), Some(&T::List(Box::new(T::Num))));
    assert_eq!(lookup("missing"), None);
    let dependencies = view
        .dependencies(&entry, ExpressionInspectionLimits::default(), cancel)
        .unwrap();
    assert_eq!(dependencies.edges().len(), 2);
    assert_eq!(dependencies.edges()[0].key, BindingKey::Input(&enabled));
    assert_eq!(
        dependencies.edges()[1].key,
        BindingKey::Output {
            target: &producer,
            result_type: result,
            selector: &selector,
        }
    );
    assert_eq!(
        dependencies.edges()[1].guards[0].condition,
        GuardCondition::Boolean(true)
    );
}

/// Reference inputs must resolve to visible operations.
fn check_references(
    boundary: &ExpressionConsumerBoundary<'_, '_>,
    evaluation: &EvaluationRequest<'_>,
    operation: T,
    cancel: &CancellationToken,
) {
    let resource = pipeline_symbol("resource");
    let reference = T::Ref(Box::new(operation));
    for (target, valid) in [
        ("prepare", true),
        ("private_operation", false),
        ("enabled", false),
        ("missing", false),
    ] {
        let value = V::Reference(pipeline_symbol(target));
        let supplied = [Binding {
            key: BindingKey::Input(&resource),
            ty: &reference,
            state: BindingState::Value(&value),
        }];
        let check = EvaluationRequest {
            bindings: &supplied,
            ..*evaluation
        };
        assert_eq!(
            boundary.validate_bindings(&check, cancel).is_ok(),
            valid,
            "{target}"
        );
    }
}

/// Reject incompatible profiles before evaluating a selected branch.
fn check_profiles(
    boundary: &ExpressionConsumerBoundary<'_, '_>,
    evaluation: &EvaluationRequest<'_>,
    context: ConsumerContext<'_>,
    cancel: &CancellationToken,
) {
    for field in ["expression", "decimal", "evaluator"] {
        let mut unsupported = SemanticProfiles::try_frozen().unwrap();
        match field {
            "expression" => unsupported.expression.clear(),
            "decimal" => unsupported.decimal.clear(),
            _ => unsupported.evaluator.clear(),
        }
        assert!(
            boundary
                .evaluate(
                    &EvaluationRequest {
                        profiles: &unsupported,
                        ..*evaluation
                    },
                    context,
                    cancel
                )
                .is_err()
        );
    }
}

/// All frozen restriction families survive source, wire and explicit reader evaluation.
#[test]
fn integration_consumer_retains_every_deferred_field_restriction() {
    let cancel = CancellationToken::new();
    let project = decode_expression_project(
        include_bytes!("restrictions.bin"),
        DecodeLimits::hard(),
        semantic_limits(),
        &cancel,
    )
    .unwrap();
    let contract = T::VocabularyNominal {
        identity: "ExpressionDomain".into(),
        version: "1.0.0".into(),
        name: "Bounded".into(),
    };
    let selected = pipeline_symbol("entry");
    check_obligations(&project, &contract, &selected, &cancel);
    let boundary = ExpressionConsumerBoundary::new(
        &project,
        ExpressionConsumerPolicy {
            protocol: ConsumerProtocol {
                report_contract: &contract,
                supported_features: profile::REQUIRED_FEATURES,
                diagnostic_codes: &[],
            },
            associations: &[],
        },
        ConsumerLimits::default(),
        &cancel,
    )
    .unwrap();
    let context = revisions("mapping", "target", "restriction");
    let identity = boundary.project_identity();
    let names = ["enabled", "count", "label", "items", "mode"].map(pipeline_symbol);
    let types = [
        T::Bool,
        T::Num,
        T::String,
        T::List(Box::new(T::Num)),
        T::String,
    ];
    let number = |s| V::Number(ExactNumber::from_source(s, 128, 128).unwrap());
    let default = V::Record(vec![
        ("count".into(), Some(number("0"))),
        ("items".into(), Some(V::List(vec![]))),
        ("label".into(), Some(V::String("ok".into()))),
        ("mode".into(), Some(V::String("safe".into()))),
    ]);
    for (index, invalid) in [
        (1, number("4")),
        (2, V::String("long".into())),
        (3, V::List(vec![number("1"), number("2"), number("3")])),
        (4, V::String("invalid".into())),
    ] {
        for enabled in [true, false] {
            let mut values = [
                V::Bool(enabled),
                number("2"),
                V::String("ok".into()),
                V::List(vec![number("1")]),
                V::String("fast".into()),
            ];
            values[index] = invalid.clone();
            let bindings = std::array::from_fn::<_, 5, _>(|i| Binding {
                key: BindingKey::Input(&names[i]),
                ty: &types[i],
                state: BindingState::Value(&values[i]),
            });
            let request = EvaluationRequest {
                selected: &selected,
                profiles: &project.ir().semantic_profiles,
                bindings: &bindings,
                associations: &[],
                limits: ExpressionLimits::hard(),
            };
            // The binding's scalar/list type is valid; the selected constructor owns the restriction.
            boundary.validate_bindings(&request, &cancel).unwrap();
            let report = boundary.evaluate(&request, context, &cancel).unwrap();
            assert_eq!(report.project_identity, identity);
            if enabled {
                assert_eq!(
                    report.outcome,
                    R::Failure(EvaluationError::Restriction),
                    "field {index}"
                );
            } else {
                assert_eq!(
                    report.outcome,
                    R::Value {
                        ty: &contract,
                        value: default.clone()
                    }
                );
            }
        }
    }
}

/// Each deferred restriction points to the selected constructor.
fn check_obligations(
    project: &ValidatedExpressionProject,
    contract: &T,
    selected: &ModuleSymbolIdentity,
    cancel: &CancellationToken,
) {
    use neutral_reader::expression::ExpressionViewRequest;
    let view = project
        .derive_view(
            &ExpressionViewRequest {
                schema: profile::PROJECT_VIEW_SCHEMA,
                semantic_profiles: &project.ir().semantic_profiles,
                roots: std::slice::from_ref(selected),
            },
            cancel,
        )
        .unwrap();
    let obligations: std::collections::BTreeSet<_> = view
        .restriction_obligations()
        .map(|debt| {
            assert_eq!(&debt.contract, contract);
            assert_eq!(&debt.site.owner, selected);
            debt.field.as_str()
        })
        .collect();
    assert_eq!(
        obligations,
        ["count", "items", "label", "mode"].into_iter().collect()
    );
}

/// Match the exact published vocabulary revision.
fn pipeline_contract(name: &str) -> T {
    T::VocabularyNominal {
        identity: "PipelineDomain".into(),
        version: "1.0.0".into(),
        name: name.into(),
    }
}
