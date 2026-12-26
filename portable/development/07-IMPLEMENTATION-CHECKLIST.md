<!-- SPDX-License-Identifier: Apache-2.0 -->

# 07 — Full implementation and validation checklist

Status: active implementation tracker

This is the operational tracking file for the complete journey from `v0.1.0`
to `v1.0.0`. Check an item only when its linked implementation and retained
validation evidence exist. Design acceptance alone does not complete an item.

Development policy amendment (24-10-2026): the approved
[latest-only cutover](../../docs/compatibility-policy.md) supersedes historical
source/profile and complete-artifact acceptance requirements before stable 1.0.
Earlier checked items below remain historical evidence; they do not require
shipping obsolete pipelines. Current `/3` vectors and all unrelated safety and
qualification requirements remain binding. This checklist is the durable
completion record; temporary implementation plans are not required to retain
the development policy.
The cutover is implemented and fast-validated on 25-10-2026: current CLI,
formatter, cache, independent reader/probe and tool harnesses use `/3` only;
877 tests and CI passed at that checkpoint.

Current Stage 8 status: the `/3` source-to-artifact pipeline, pure evaluation,
finite expansion, independent reading, and syntax-cache behavior have production
coverage. The [current authoring bridge](../../docs/authoring-matrix-model.md)
projects multi-source edits and matches registered source and mapping vectors.
Full consumer protocol/graph comparisons, remaining authoring contract work,
broader Editor qualification across core and vocabulary features, and final candidate qualification remain open. The
[contract checklist](../specs/contracts/v1-checklist.md) summarizes requirement
groups, and the [validation ledger](06-VALIDATION-LEDGER.md) records milestones.

Qualification repair (28-10-2026): a focused rerun catches all 32 survivors from
the latest full mutation run. Added tests pin import classification, raw decoder
policy/tag rejection, standalone restrictions and literal dependency-budget costs.
Fixture verification now recognizes registered suite inputs; refreshed index pins
cover additive registrations without changing original reviewed case records.
Performance report validation accepts and checks the harness's final profile
summary. These repairs do not replace fresh full mutation, coverage, fuzz and
soak evidence on final unchanged inputs; Task 11 and activation remain open.

Structure follow-up (25-10-2026): compiler expression and nominal modules now
follow their physical ownership; core/vocabulary responsibilities are split with
unchanged public root APIs. Active test inventories distinguish historical
records, and five registered current-parser checks replace disconnected legacy
test code. The 882-test suite, CI, locked fuzz-target build, oracle verification
and benchmark smoke pass. This refactor does not renew long-campaign evidence.

File-backed corpus follow-up (25-10-2026): all 59 source-pipeline `.neu` inputs
are explicitly selected. Literal decoded values, nominal reference targets,
import SCCs/diamonds, public closure, changed-source cache results and CLI/probe
results are checked independently of producer round-trip equality. Rejected
sources require the expected compilation phase/code; cross-module private
reference rejection pins its consuming declaration span. All 924 tests and the
70-case integration selection pass; long-campaign qualification remains separate.

Repository-policy follow-up (26-10-2026): release branch/remote and configuration
paths share existing xtask authorities; consumer limit defaults retain their
independent, unchanged ceilings. Workflow checks parse YAML and supported shell
arguments to validate permissions, tag/main preparation, retained reports and
event-tag draft publication. All 929 tests and CI pass. This maintenance work
does not renew coverage, mutation, fuzz or controlled-performance evidence.

Developers choose and review the next unchecked item. `cargo xtask dev` and
`cargo xtask ci pr` retain the toolchain, commit, commands, and results in
ignored workflow logs. This checklist is the routine completion authority;
do not create a separate Markdown evidence note for each small change. Add a
durable review only for a contract decision, exceptional risk, or gate that
needs human interpretation. The [validation ledger](06-VALIDATION-LEDGER.md)
is historical release context, not a duplicate daily tracker.

## Baseline — `v0.1.0`

- [x] Confirm the implementation reports exactly `v0.1.0`.
- [x] Run and retain the complete v0.1 conformance result.
- [x] Confirm `neu "0.1"` remains explicit and no v1 syntax is accepted.
- [x] Freeze the starting public API, dependency, diagnostic, and performance
  snapshots used for regression comparison.
- [x] Verify the reproducible development environment and clean CI baseline.

Baseline exit: all five items pass before Stage 1 implementation starts.

Evidence: [v0.1.0 baseline validation](evidence/v0-baseline.md).

## Stage 1 — profile dispatch and v1 contract freeze

Target transition: `v0.1.0 -> v0.2.0`.

### `v0.1.1` — contract and fixture gate

- [x] Freeze v0.1/v1.0 profile selection and unsupported-profile behavior.
- [x] Freeze v1 exclusions, shared limits, diagnostic families, and migration
  policy.
- [x] Register Stage 1 positive, negative, boundary, and lookalike fixtures.
- [x] Map Stage 1 requirements to fixture/oracle identifiers.

### `v0.1.2` — core implementation gate

- [x] Implement explicit profile dispatch without reinterpreting v0.1.
- [x] Implement deterministic rejection for unavailable v1 capabilities.
- [x] Implement shared limits and stable diagnostic envelopes.

### `v0.1.3` — public integration gate

- [x] Expose profile/capability discovery through public APIs.
- [x] Prove reader and CLI profile reporting agree.
- [x] Prove no public API leaks compiler-private syntax or semantic types.

### `v0.1.4` — validation gate

- [x] Run inherited v0.1 corpus, Stage 1 corpus, dependency audit, limits, and
  deterministic repeated/concurrent tests.
- [x] Review release notes and retained evidence with no skipped required test.
- [x] Mark every Stage 1 item in the v1 contract checklist complete.

Evidence: [Stage 1 profile-foundation validation](evidence/stage1.md).

### Promote to `v0.2.0`

- [x] Confirm `v0.1.4` evidence is complete and immutable.
- [x] Release `v0.2.0`; update the ledger to `released`.

## Stage 2 — complete no-I/O project capture

Target transition: `v0.2.0 -> v0.3.0`.

### `v0.2.1` — contract and fixture gate

- [x] Freeze `CapturedProjectRequest`, processing controls, limits, and failure
  outcomes.
- [x] Register closure, disconnected-unit, duplicate/mismatch, exact-lock, and
  host-mapping fixtures.
- [x] Freeze request/header and logical source/module identity rules.

Evidence: [Stage 2.1 captured-project contract gate](evidence/stage2-1-contract-gate.md).

### `v0.2.2` — core implementation gate

- [x] Implement bounded request validation and immutable capture.
- [x] Implement complete supplied closure and exact vocabulary-lock coverage.
- [x] Reject resolver callbacks and prove capture performs no external I/O.

Evidence: [Stage 2.2 core capture validation](evidence/stage2-2-core-capture.md).

### `v0.2.3` — public integration gate

- [x] Expose capture outcomes and resource facts through public contracts.
- [x] Integrate CLI, tests, and Editor-host request construction through the
  same request schema.
- [x] Verify shuffled source/lock order produces equivalent capture meaning.

Evidence: [Stage 2.3 public capture integration](evidence/stage2-3-public-integration.md).

### `v0.2.4` — validation gate

- [x] Run inherited v0.1 and all active capture suites.
- [x] Run malformed-input, allocation-before-validation, cancellation, and
  structural-limit tests.
- [x] Review closure identity and capture replay evidence.

Evidence: [Stage 2.4 capture validation](evidence/stage2-4-validation.md).

### Promote to `v0.3.0`

- [x] Confirm Stage 2 checklist, manifest, and traceability are complete.
- [x] Release `v0.3.0`; update the ledger to `released`.

## Stage 3 — modules, imports, SCCs, and diagnostics

Target transition: `v0.3.0 -> v0.4.0`.

### `v0.3.1` — contract and fixture gate

- [x] Freeze module-name grammar, one-unit rule, import grammar, alias rules,
  graph ordering, SCC behavior, and diagnostic ordering.
- [x] Register valid cycle, invalid semantic cycle, missing/self/duplicate
  import, alias collision, and graph-limit fixtures.
- [x] Review and pin Stage 3 fixture/oracle outcomes and the governing contract;
  keep executable conformance pending until the implementation gate.

Evidence: [Stage 3.1 module graph contract gate](evidence/stage3-1-contract-gate.md).

### `v0.3.2` — core implementation gate

- [x] Implement module/import parsing and deterministic graph construction.
- [x] Implement SCC condensation and independent per-module import, edge, and
  SCC bounds; condensation depth remains bounded by the source-unit limit.
- [x] Keep imports logical and unable to use paths, URLs, or acquisition.

Evidence: [Stage 3.2 core module graph](evidence/stage3-2-core-graph.md).

### `v0.3.3` — public integration gate

- [x] Expose module/import facts through captured project and diagnostics.
- [x] Verify source maps cover all cross-unit diagnostics.
- [x] Verify incremental and clean graph construction are equivalent.

Evidence: [Stage 3.3 public graph integration](evidence/stage3-3-public-integration.md).

### `v0.3.4` — validation gate

- [x] Run full module/import/SCC corpus under shuffled and concurrent schedules.
- [x] Run graph limit, recovery, ambiguity, and diagnostic-order tests.
- [x] Audit exclusions: wildcard, relative, implicit, re-export, partial module.

Evidence: [Stage 3.4 graph validation](evidence/stage3-4-validation.md).

### Promote to `v0.4.0`

- [x] Confirm Stage 3 checklist, manifest, and traceability are complete.
- [x] Release `v0.4.0`; update the ledger to `released`.

## Stage 4 — public APIs and cross-module semantics

Target transition: `v0.4.0 -> v0.5.0`.

### `v0.4.1` — contract and fixture gate

- [x] Freeze private-by-default/public syntax, public type closure, qualified
  access, reuse/ref rules, and semantic-cycle behavior.
- [x] Register visibility leak, private ref target, type compatibility,
  provenance, and cross-SCC value-cycle fixtures.

### `v0.4.2` — core implementation gate

- [x] Implement visibility-aware name/type/value/ref resolution.
- [x] Implement public signature closure and exposed-reference target checks.
- [x] Implement stable cross-module module-symbol identity edges.

The Stage 4 core analyzer resolves declaration dependencies and validates
visibility before any project-IR publication. Its narrow public-interface
snapshot is independently validated by the reader; complete project IR remains
Stage 6 work. [Stage 4 validation evidence](evidence/stage4-validation.md)
records the integration and compatibility review.

### `v0.4.3` — public integration gate

- [x] Expose public export indices and redacted provenance through the reader.
- [x] Verify private implementation details cannot leak through public views.
- [x] Verify independent consumer enumeration of cross-module values and refs.

### `v0.4.4` — validation gate

- [x] Run visibility, public closure, reuse, ref, semantic cycle, and reader
  security suites.
- [x] Run deterministic ordering and public-API fingerprint tests.
- [x] Review compatibility behavior for all extended v0 semantic rules.

### Promote to `v0.5.0`

- [x] Confirm Stage 4 checklist, manifest, and traceability are complete.
- [x] Release `v0.5.0`; update the ledger to `released`.

## Stage 5 — multiple vocabularies and inert location values

Target transition: `v0.5.0 -> v0.6.0`.

### `v0.5.1` — contract and fixture gate

- [x] Freeze repeated aliased `use`, exact lock coverage, public vocabulary
  types, metadata separation, and `url`/`path` behavior.
- [x] Register multiple-alias, missing/extra/conflicting lock, private type,
  executable payload, and location-value fixtures.

### `v0.5.2` — core implementation gate

- [x] Implement exact multi-vocabulary validation and canonical identities.
- [x] Implement public vocabulary type enforcement.
- [x] Implement distinct inert `url` and `path` source/IR values.

### `v0.5.3` — public integration gate

- [x] Expose canonical vocabulary identities/revisions through IR and reader.
- [x] Verify aliases remain source-local and non-semantic.
- [x] Verify authoring metadata cannot enter semantic vocabulary bundles or
  alter the canonical vocabulary catalogue. The separate presentation-only
  effect is a Stage 8 authoring validation, not a Stage 5 semantic input.

### `v0.5.4` — validation gate

- [x] Run strict schema, duplicate/unknown field, executable-content,
  lock-cover, alias, and location-value suites.
- [x] Prove location values cannot fetch/open/normalize/authorize anything.
- [x] Run hostile vocabulary decoder limits and fuzz tests.

### Promote to `v0.6.0`

- [x] Confirm Stage 5 checklist, manifest, and traceability are complete.
- [x] Release `v0.6.0`; update the ledger to `released`.

## Stage 6 — project IR, reader, and views

Target transition: `v0.6.0 -> v0.7.0`.

### `v0.6.1` — contract and fixture gate

- [x] Freeze project IR, companions, reader validation, result envelopes,
  resource facts, view request, and dependency-closure rules.
- [x] Register complete/private/public/view/malformed artifact fixtures.

### `v0.6.2` — core implementation gate

- [x] Lower only fully valid projects to complete project IR.
- [x] Implement source maps, provenance, derivation/resource facts, and public
  reader validation.
- [x] Implement post-compilation view derivation without changing project IR.

Evidence: [Stage 6 contract and core](evidence/stage6-contract-core.md).
These gates publish an in-process library boundary, not a standalone encoded
project artifact. Project identity transcripts remain Stage 7 work.

### `v0.6.3` — public integration gate

- [x] Implement standalone reader-only project probe.
- [x] Verify views preserve all interpretive dependencies while redacting
  private implementation provenance.
- [x] Verify roots never affect capture, logical equality, complete serialized
  IR, or public-interface fingerprint inputs.

Capture, logical equality, complete serialized IR, and public-interface
fingerprint inputs are verified invariant under root selection. Complete
project identity and its digest assertion are Stage 7 work; that part remains
unclaimed. Evidence: [Stage 6 integration and validation](evidence/stage6-integration-validation.md).

### `v0.6.4` — validation gate

- [x] Run IR round-trip, hostile decoder, source-map, provenance, view, bounds,
  and independent reader-probe suites.
- [x] Run clean capture, captured replay, changed-unit reconstruction, and
  serialization-order equivalence tests.
- [x] Review all public result and failure envelopes.

Clean capture, immutable captured replay, changed-unit reconstruction, shuffled
serialization, and concurrent compilation were verified in Stage 6. That review
did not include an incremental cache; actual cached/clean equivalence is now
verified separately in Stage 7.
The project-digest and actual cache-equivalence assertions are retained as
explicit Stage 7 validation gates below, where their identity APIs belong.

### Promote to `v0.7.0`

- [x] Confirm Stage 6 checklist, manifest, and traceability are complete.
- [x] Release `v0.7.0`; update the ledger to `released`.

## Stage 7 — canonical identity and reproducibility

Target transition: `v0.7.0 -> v0.8.0`.

### `v0.7.1` — contract and vector gate

- [x] Freeze canonical logical form, domain tags, transcript framing, SHA-256
  usage, identity exclusions, and artifact derivation inputs.
- [x] Publish literal captured/logical/derivation/artifact vector inputs and
  expected transcripts/digests.

### `v0.7.2` — core implementation gate

- [x] Implement bounded canonical logical form and every identity layer.
- [x] Keep graph-local IDs, host mappings, aliases, roots, capture order, and
  source evidence out of logical identity.
- [x] Implement deterministic artifact identity by kind and format.

Evidence: [Stage 7 contract, vectors, and integration review](evidence/stage7-contract-core.md).
All four typed layers are exposed through the validated reader; the reader-only
probe reports complete logical identity. A retained independent Python encoder
checks literal and adversarial vectors. Actual bounded syntax cache execution
rebuilds semantics and companions and is compared with clean compilation.
No version bump, approval, tag, or release is implied.

### `v0.7.3` — public integration gate

- [x] Expose typed identities and derivation facts through public reader APIs.
- [x] Produce identity vectors from a second independent implementation.
- [x] Verify cache keys use the correct identity layer.

### `v0.7.4` — validation gate

- [x] Compare both implementations for every accepted/adversarial vector.
- [x] Run formatting/order/equivalence/non-equivalence/collision-path tests.
- [x] Verify root selection never changes complete project identity transcripts
  or digests; extend the Stage 6 root-invariance tests to the identity APIs.
- [x] Verify actual incremental/cache execution and clean construction are
  equivalent, including changed units and stale-cache rejection. Captured replay
  alone does not satisfy this gate.
- [x] Review transcript and identity-profile version immutability.

### Promote to `v0.8.0`

- [x] Complete the vocabulary composition extension gate below; existing
  Stage 7 identity evidence does not cover these newly scheduled requirements.
- [x] Confirm Stage 7 checklist, manifest, and traceability are complete.
- [x] Release `v0.8.0`; update the ledger to `released`.

Package publication and extension conformance remain separate evidence; the
explicit successor extension is now covered by the required conformance suite.

### `v0.8.0` — vocabulary composition extension gate

Scope: [V1-VOC-005..011](../specs/contracts/CONSUMER-READINESS.md).
Previously completed `.1`–`.4` identity gates remain historical evidence;
this additional contract -> implementation -> integration -> validation gate
remains required even if a package tag was already created. Package publication
does not establish extension conformance. No frozen schema is amended in place.

The [composition contract](../specs/contracts/VOCABULARY-COMPOSITION.md) and
[profile supplement](../specs/contracts/COMPOSITION-PROFILE.md) freeze bundle,
source/diagnostic, successor IR/wire and identity requirements. Literal inputs
are pinned separately from production activation.
The vocabulary crate's `compatibility_*` tests protect the old schema; passing
those tests alone does not establish implementation or validation of the extension.

#### Completed standalone foundation

- [x] Implement and test the separate composition catalogue boundary and shared
  raw IR model: composite vocabulary types, variants, exact dependency closure,
  closed defaults/restrictions, presence distinctions, limits and cancellation.
  The complete source and artifact evidence is recorded in the later Stage 7
  gates below.
- [x] Expose public composition catalogue facts through compiler-independent
  reader APIs, with exact revision lookup and private-type/debug redaction.
- [x] Register byte-pinned standalone positive/negative/boundary/migration
  catalogue inputs and literal oracles; runtime copies pass without the portable
  plan. The successor identity vectors are registered separately below.
- [x] Share closed supplied-value materialization with the default validator;
  validate variant lists and restrictions, preserve optional absence/explicit
  null/defaulted origins, and keep materialized meaning separate from origin facts.
- [x] Expose independent reader materialization and canonical reference-type
  paths through fields, all variant alternatives, lists, and nullable wrappers;
  redact private/missing roots and reject exhausted traversal/reference/depth
  limits or cancellation without partial enumeration.
- [x] Test supplied values and default expansion at independent node, depth,
  list-item, string-byte, numeric-digit and scale boundaries; test invalid
  fields/tags/payloads/restrictions, ordering and concurrent request isolation.
- [x] Run `cargo xtask test all`: 638 Nextest tests, zero skips, plus the
  compile-fail doctest. Standard `cargo xtask ci pr`, strict Clippy, portable
  verification and all 59 registered fixture/oracle hash checks pass.
- [x] Extend and build the vocabulary fuzz harness to exercise bounded
  supplied-value probes on accepted catalogues. This is build validation, not
  evidence of a completed fuzz campaign or allocation-fault review.

Evidence: [standalone composition catalogue/value validation](evidence/stage7-contract-core.md#standalone-composition-cataloguevalue-slice-06-10-2026),
[literal/value tests](../../crates/neutral-vocabulary/tests/composition_values.rs)
and [independent reader tests](../../crates/neutral-reader/tests/composition.rs).
These completed items do not activate source reference-value edges, complete
project companions, codec/probe support, public views or new identity profiles.

#### Explicit capture and captured-identity integration

- [x] Add a separate `neutral.capture/v2` API with exact required features,
  independent composition controls and no old-compiler fallback/downcast.
- [x] Validate exact source/bundle integrity and complete transitive lock cover
  before publication; retain module-local repeated aliases and exact replay.
- [x] Share validated catalogues with the independent reader without copying
  contracts; inspect restrictions, defaults, public types and reference-type paths.
- [x] Implement separately typed captured identity /2 and compare production
  transcript bytes/digest with the frozen literal vector, including exact/one-over
  byte/frame bounds. Preserve existing /1 transcripts and vectors.
- [x] Validate this slice with `cargo xtask test all` and `cargo xtask ci pr`:
  669 Nextest tests, zero skips, and two compile-fail doctests pass. Portable
  verification and all 64 fixture/oracle checks pass without changing frozen inputs.

Evidence: [capture and captured-identity integration](evidence/stage7-contract-core.md#composition-capture-and-captured-identity-integration-06-10-2026),
[current capture tests](../../crates/neutral-compiler/tests/expression_source/capture.rs)
and [cross-package tests](../../crates/neutral-test-suite/tests/composition_contract/capture.rs).
This is capture/catalogue integration, not source compilation, new project IR,
wire/probe/view support, or complete logical/derivation/artifact identity.

#### Shared resolved source/vocabulary type scope

- [x] Associate source module-symbol owners with the same raw record/variant
  bodies used by vocabularies; validate resolved ownership, all type branches,
  public closure, embedded cycles, restrictions and closed defaults atomically.
- [x] Share contextual value materialization across both nominal origins,
  including heterogeneous variant lists and source-to-vocabulary defaults;
  keep default/supplied origins separate from equivalent materialized meaning.
- [x] Apply the frozen occurrence-depth rule to the new resolved scope: root
  zero, one level per record/list/variant child, nullable visits without extra
  depth. Preserve the standalone catalogue API's existing depth behavior.
- [x] Expose public resolved source/vocabulary contracts and exact reference-type
  paths through a compiler-independent reader; redact private/missing roots and
  private debug information without inventing source spans or binding edges.
- [x] Validate ordering, invalid tags/payloads/defaults/presence, unselected private
  types, embedded versus reference cycles, aggregate/per-module/choice/default
  visit boundaries, Unicode/list restrictions, cancellation and concurrent isolation.
- [x] Run complete workspace tests and standard CI: 699 Nextest tests, zero
  skips, both compile-fail doctests and strict Clippy pass. Portable verification
  and all 64 fixture/oracle pairs pass without manifest or freeze updates.

Evidence: [shared resolved composition scope](evidence/stage7-contract-core.md#shared-resolved-composition-scope-06-10-2026),
[type/value tests](../../crates/neutral-vocabulary/tests/composition_scope.rs)
and [independent reader tests](../../crates/neutral-reader/tests/composition_scope.rs).
This validates resolved contracts, not `.neu` parsing/import resolution, source
binding reuse/ref semantics, compiled project IR, encoded artifacts or public views.
No frozen suite/profile/vector is activated or rewritten by this sub-step.

#### Resolved binding values and independent reference inspection

- [x] Share one structural value model and materializer between closed defaults
  and reference-capable resolved bindings; keep binding references impossible in
  contract defaults by construction.
- [x] Check complete binding indices, invariant target types, forward/cyclic
  non-embedding references and public/external target visibility atomically.
- [x] Materialize defaults/restrictions with cumulative request budgets and retain
  separate origin and actual field/list/payload binding-reference paths.
- [x] Recheck stricter semantic controls against unused contracts/defaults;
  preserve captured-byte/digest validation as a separate capture responsibility.
- [x] Expose public binding values, origins and actual reference targets through
  a compiler-independent reader, with private/missing lookup and debug redaction.
- [x] Validate both nominal origins, numeric/Unicode/list boundaries, omission
  versus null, incompatible/private/dangling targets, cancellation, exact/one-under
  value budgets, ordering and concurrent isolation. Standard CI passes 712 Nextest
  tests with zero skips and three compile-fail doctests.

Evidence: [resolved binding validation and reader inspection](evidence/stage7-contract-core.md#resolved-binding-validation-and-reader-inspection-07-10-2026),
[value/reference tests](../../crates/neutral-vocabulary/tests/composition_bindings.rs)
and [reader tests](../../crates/neutral-reader/tests/composition_bindings.rs).
These are resolved-model binding edges, not `.neu` parsing/reuse/import resolution,
checked original-byte attribution, complete successor IR or encoded probe/views.

#### Complete extension gates

Reviewed 08-10-2026: the explicit successor library pipeline and standalone probe
are covered by the required `composition-contract` suite. Frozen contracts,
fixtures, vectors and the original independent oracle remain unchanged. There is
no implicit fallback or source-header/compiler-CLI activation. Existing JSON
catalogue fixtures are review inputs, not `.nir` artifacts.

- [x] Freeze the new bundle schema, source-aligned list/nullable/reference
  composition, semantic defaults/restrictions, compatibility, diagnostic codes,
  public closure, recursive-type rules, and independent bounds.
- [x] Register literal positive/negative/boundary/migration fixtures and new
  identity vectors before implementation; pin reviewed inputs at activation.
- [x] Implement composition, closed defaults, finite choices, numeric and
  string/list length restrictions through compiler, IR, encoding, and reader.
- [x] Expose complete new contract facts and reference dependencies through
  independent reader/probe APIs with public-view closure and source attribution.
- [x] Pass hostile schema/decoder, invalid default/constraint/reference,
  exact/one-over, cancellation, ordering, clean/cache, and old-schema suites.
- [x] Verify semantic restrictions/defaults affect the appropriate identities,
  presentation does not, and existing identity profiles/vectors remain immutable.
- [x] Freeze and implement closed tagged variants across source, vocabulary,
  semantic typing, IR, wire, reader, and identity; reject wrong/unknown tags and
  payloads and validate heterogeneous typed collections.
- [x] Freeze and implement cross-vocabulary public type dependencies and exact
  transitive lock closure, including diamond/conflicting/private/missing/cyclic
  dependency rules without compilation-time acquisition.
- [x] Freeze required/omitted/null/default distinctions and safe origin facts;
  verify equivalent materialized meaning and distinct source evidence correctly.
- [x] Pass variant, cross-bundle closure, omission/default, old/new schema,
  public-view, hostile-input, exact/one-over, and independent identity suites.

Evidence: [pipeline and consumers](evidence/stage7-contract-core.md#composition-public-views-probe-and-attribution-07-10-2026),
[fallible processing and recovery](evidence/stage7-contract-core.md#replay-and-presentation-allocation-closure-08-10-2026),
and [identity/corpus closure and final validation](evidence/stage7-contract-core.md#composition-identity-and-registered-corpus-closure-08-10-2026).
Both declaration origins share one semantic model. Presentation inputs remain
separate Stage 8 work; the frozen identity exclusion is tested here, not an
unimplemented authoring projection. Source evidence is checked, not authenticated.

## Stage 8 — authoring bridge, pure expressions, and finite composition

Target transition: `v0.8.0 -> v0.9.0`.

Execute in dependency order: (1) selectors/input phases/compatibility,
(2) pure expressions and identities, (3) templates/finite expansion,
(4) full authoring integration. Each slice needs reviewed contracts, literal
oracles, implementation, public integration, and boundary evidence before its
dependent slice starts. The `.1`–`.4` gates below summarize release readiness,
not permission to implement every subsystem before testing any of them.

### `v0.8.1` — contract and fixture gate

This section records the contract-freeze checkpoint. Current production
comparisons and open gates are tracked under `v0.8.2` and later.

- [x] Freeze profile discovery, descriptor catalogue, overlay, editable model,
  mappings, projection, formatting, diagnostics, and authoring limits.
  Foundation: [AUTHORING/1](../specs/contracts/AUTHORING.md), pinned in the
  [freeze record](../specs/contracts/freeze.toml); extensions remain separate gates.
- [x] Register core/vocabulary catalogue, model, stale-revision, projection,
  round-trip, and mismatch fixtures.
  [26 literal requests](../specs/fixtures/authoring/foundation.json) and
  [oracles](../conformance/oracles/authoring/foundation.json) are registered as
  frozen for the Authoring /1 foundation.
- [x] Freeze [V1-CONS-001..010](../specs/contracts/CONSUMER-READINESS.md):
  operation/input/result/resource data, explicit prerequisites/output connections,
  structured conditions/deferred inputs, symbolic handles, capability/mapping
  descriptions, validation reports, and consumer/core ownership boundaries.
  [Consumer/1](../specs/contracts/CONSUMER-PROFILE.md) freezes the protocol and
  ownership boundaries.
- [x] Freeze field/element source attribution, typed member selectors, explicit
  entry discovery, self-contained artifact contracts, required-feature negotiation,
  and the producer/reader compatibility matrix with literal fixture oracles.
  [32 literal cases](../specs/fixtures/consumer/boundary.json) and
  [oracles](../conformance/oracles/consumer/boundary.json) are pinned in the
  [freeze record](../specs/contracts/freeze.toml), frozen but not required-active.
- [x] Register project-neutral operation graph, map-entry, condition/output,
  unsupported-capability, explicit-alternative, source-attribution, privacy,
  and malformed/limit fixtures with literal expected consumer reports.
  Use file-backed `.neu` and captured vocabulary inputs; separate core type
  rejection from core-valid consumer cycle, availability and capability failures.
  [31 literal cases](../specs/fixtures/consumer/graphs/cases.json), 13 source files,
  one captured bundle and [reports](../conformance/oracles/consumer/graphs.json)
  are pinned as frozen. Full corpus comparisons are tracked in the consumer gate.
- [x] Freeze approved V1-CONS-011..016: pure comparisons/Boolean expressions,
  conditional selection/exhaustive matching, single-`num` deterministic decimal
  arithmetic with approximate nonterminating division, typed string/list
  construction, static/deferred inputs, typed parameterized descriptions, and
  finite static matrix expansion; specify syntax, scope, types, short-circuit
  behavior, division precision/rounding, diagnostics, independent bounds, and phases.
  Nontermination is not an error; distinguish division by zero and resource limits.
  Freeze expression/expansion/evaluator profiles separately without changing
  historical numeric values, wire formats or identity vectors.
  Approved and frozen on 12-10-2026: [expressions](../specs/contracts/EXPRESSIONS.md),
  [evaluator](../specs/contracts/EVALUATOR.md), [expansion](../specs/contracts/EXPANSION.md).
  Reviewed bytes are pinned in [freeze.toml](../specs/contracts/freeze.toml).
- [x] Freeze the shared pure evaluator contract: explicit typed bindings;
  validated value, required-bindings and unavailable/failure states; guarded
  dependencies; retained restrictions; independent work/depth/numeric/output
  limits; cancellation, attribution and deterministic failure reports. No ambient
  I/O, credential lookup, scheduling or backend execution.
- [x] Register literal positive/negative/boundary expression/composition fixtures
  and independent result/transcript vectors before implementation; freeze source,
  IR/wire/authoring feature compatibility and explicitly amend source exclusions
  without reinterpreting existing profiles or vectors.
  Approved and frozen on 12-10-2026: [successor compatibility](../specs/contracts/EXPRESSION-PROFILE.md),
  [68 literal cases](../specs/fixtures/expressions/cases.json), 42 source files,
  one bundle and [independent vectors](../specs/fixtures/expressions/vectors.json).
  [Complete residual/template artifacts and ten identity variations](../specs/fixtures/expressions/complete-vectors.json)
  and [authoring projections/rejections](../specs/fixtures/expressions/authoring-vectors.json)
  are registered and independently checked. Written compatibility/source-amendment
  and literal-byte approval is recorded in [freeze.toml](../specs/contracts/freeze.toml).
- [x] Freeze the [Stage 8 design boundaries](../specs/contracts/CONSUMER-READINESS.md#stage-8-design-boundaries):
  guarded static/deferred evaluation, structural/value/scheduling edge separation,
  retained restriction obligations, normalized static/expanded logical identity,
  non-callable template semantics, and distinct source-authoring/semantic IR views.
  Approved and byte-pinned on 12-10-2026 in [freeze.toml](../specs/contracts/freeze.toml).
  Public template contracts are inspectable data. Production evidence is
  tracked in the implementation and validation gates below.

### `v0.8.2` — core implementation gate

Slice 1 — consumer contract foundation:

- [x] Implement the closed data-only capability/report boundary and examples;
  do not add an executor, backend adapter, or implicit deferred evaluation.
  `neutral-reader::consumer` validates typed envelopes against complete decoded
  projects, exact public contracts, explicit features/context and real logical
  identity. File-backed examples test statuses, privacy, limits and atomic failures.
  JSON transport codecs and full consumer-profile activation are not implied.
- [x] Implement bounded public field-level attribution and typed selectors;
  preserve safe supplied/default/reuse origins without runtime evaluation.
  Reader-only typed field/index/alternative lookup checks exact public types and
  retains type-mode availability obligations. Origin projection preserves checked
  default/reuse ownership and safe occurrences with explicit redaction/absence;
  decoded-artifact tests cover independent bounds, allocation faults and cancellation.
- [x] Implement explicit typed entry discovery and complete contract facts in
  standalone artifacts/views with exact profile/feature compatibility discovery.
  Reader/probe APIs select exact public binding contracts, preserve complete
  redacted interpretation closure, and negotiate exact artifact tuples/features.
  Decoded-fixture, independent-bound, allocation/cancellation and recovery tests
  pass; standalone source activation and JSON transport are not implied.
- [x] Retain typed external/output inputs and unresolved restriction obligations;
  expose separately guarded value dependencies and explicit prerequisite data,
  with consumer binding/availability/failure reports and no implicit scheduler.
  Raw `/3` project data and compiler-independent all-branch semantic checks retain
  derived restriction/selector obligations and recompute all seven expression facts.
  Shared work/retention budgets, exact/one-over controls and allocation/cancellation
  recovery tests pass. Public template frames/defaults are typed without instantiation.
  Explicit bounded evaluation and static/residual normalization are implemented;
  output envelopes validate actual complete result roots, not detached scalars.
  Tasks 2–4 component qualification now covers exact revisions/type invariance,
  canonical nullable/reference wrappers (including input-only signatures),
  model/evaluator inclusive boundaries, structural equality, UTF-8 output and
  failure/cancellation recovery across distinct explicit binding generations.
  Oversized string conversion and list concatenation reject before proportional
  output retention. These owning tests do not replace the full registered pipeline.
  Five separately typed `/3` identity partitions and independent complete reader
  authority now check interface digests, retained facts, typed reuse, default owners
  and original-byte expression/expansion companions against complete literal vectors.
  Additional component tests exercise frontend constructors/bounds, selector obligations,
  explicit consumer reports, public projections and reader-only encoded entry probing.
  Nullable list/record/variant constructors preserve their exact declared context;
  selectors still cannot implicitly unwrap nullable values. These tests are partial
  qualification, not activation or completion of the remaining pipeline gates.
  Task 6 complete transport qualification now covers frozen wire literals, hostile
  tuples, observed allocation/cancellation recovery and independent retained limits.
  File-backed integration also covers static/residual/template source-to-artifact
  reading, guarded consumer reports, vocabulary restriction debt and independent
  entry probing. A tighter caller expansion limit is enforced on retained lineage.
  Task 7 public closure qualification now verifies nested/repeated-key guards,
  independently decoded presence/index/alternative and restriction obligations,
  private-origin redaction, exact ordered entry selection and positive shared
  selection/projection budgets with fault recovery. Task 9 now produces checked
  immutable-copy lineage with original occurrences for direct/list/record/variant
  reuse, retained through independent decoding and private-origin redaction.
  Task 8 consumer qualification covers vocabulary-owned prerequisites, exact
  associations/types/revisions, malformed skipped envelopes, null/absence and safe
  unavailable/failure reports. Context, policy and semantic work/storage share one
  request budget; every observed registration/preflight/report allocation and
  cancellation preserves prior authority and recovers. Consumer revisions do not
  rewrite project identity; unretained evaluation attribution is explicit.
  Task 9 compares 67 registered core source/type/evaluation/expansion cases against
  literal oracles through independent decoding; the authoring-service case remains
  separate. All four Task 9 plan subitems are checked, including aggregate matrix
  work/storage qualification. The approved current oracle corrects only two evaluator-limit codes;
  original frozen bytes and identity vectors remain preserved. Empty matrix axes
  reject deferred shape filters and use full Cartesian cardinality. Folding shares
  actual work/storage across roots and filters without discarding copied bodies.
  Producer preparation and nested contract validation share consumed budgets;
  syntax/tree/companion copies preflight retention. Template scratch, queued static
  arguments and payload-aware expansion output obey independent controls. Exact/
  one-over, pre-allocation rejection and allocation/cancellation recovery tests pass;
  final CI passes 1,335 tests (zero skipped), doctests and all seven quality steps.
  Frozen controls and historical wire/identity vectors remain unchanged.
  Task 10 now qualifies real `/3` clean/cold/warm/changed-unit execution through
  the existing caller-owned syntax cache, including current vocabulary locks,
  defaults/restrictions, source evidence and parser policies. Failed/cancelled
  candidates preserve prior generations; dropped captures and grammar changes
  cannot leak stale syntax. Independent probe contracts, guarded ports and literal
  consumer reports agree after wire decoding; roots and binding revisions do not
  rewrite complete identities. CI PR passes 1,346 tests (zero skipped) and doctests.
  The current `/3` reader supports these operations. The
  [registered graph comparison](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/graphs.rs)
  checks all 31 original core dispositions through current capture, compilation
  and independent reading, and compares the 25 applicable graph reports'
  status, diagnostic code, subject, member path and applicable facts using an
  example-only test consumer. Original fixture/oracle bytes remain pinned.
  The two JSON request-shape cases are historical transport records, not
  production typed requests. The four core-negative cases pin current
  `NEU-EXP` classifications separately from historical `NEU-COMP` codes.
  The [explicit binding tests](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/generations.rs)
  additionally compare retained numeric, choice, string and list length
  restrictions under selected and unselected guards. The
  [registered boundary comparison](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/registered_boundary.rs)
  compiles the original pinned source under /3 and compares all seven entry
  dispositions through the standalone encoded reader probe, including canonical
  order, empty views, private-root rejection and unchanged logical identity.
  Three public-origin cases compare supplied classifications and private-owner
  redaction; the original private-reuse occurrence also matches the retained
  provenance range and digest. All 32 boundary IDs have explicit dispositions.
  Fourteen general member-selector requests, two malformed artifact records,
  six historical compatibility requests, and complete report attribution
  (including exact static member spans and public reuse-origin envelopes)
  remain outside this comparison. The current entry API merges private,
  absent and malformed roots into its typed invalid-input error.
  Track the 14 selectors and member attribution under the v0.8.3 standalone
  reader probe. The v0.8.4 member-path, self-contained artifact and compatibility
  suites cover those selectors, both malformed records and all six historical
  compatibility requests. Operation-only assertions count as inventory, not passes.
  comparisons do not activate the frozen suites or close final qualification.

  These partial comparisons do not activate the frozen suites or close final qualification.
- [x] Register current expression source/decoder/consumer fuzz paths and
  runtime-owned seeds; extend reviewed mutation scope without lowering thresholds.
  Four source seeds cover guarded inputs/outputs, nested matching, short-circuit
  demand and finite template expansion. Shared harness smoke tests exercise real
  independent decoding, public probing and explicit consumer reports. All five
  fuzz targets build with nightly; 14 mutation files resolve to 672 mutations.
  Scope registration does not renew campaign evidence or close the deferred gate.

- [x] Qualify the registered headless source/identity/result corpus and fast
  fault/bound/cache suites without claiming authoring or campaign completion.
  Three unchanged complete baselines and six independent supplemental vectors
  cross source compilation, independent decoding and all five identity partitions.
  Literal results are checked against separate rational arithmetic; original
  reviewed bytes remain unchanged. Every source case is an executable test or an
  explicit historical exclusion; nine authoring vectors have named blockers.
  All 995 tests, doctests, formatting and warning-free Clippy pass (13-11-2026).
  The remaining 48 mutation survivors are addressed; focused current-code reruns
  cover 78 affected mutations with 76 caught, two unviable and zero missed/timeouts.
  Final qualification uses receipts that match the release candidate. The
  [quality workflow](../../docs/quality-and-analysis.md) defines the required
  release measurements and optional analysis profiles.

Slice 2 — pure semantics and identity:

- [x] Implement one bounded typed expression model through source, compiler,
  IR, encoding, and reader, including pure static normalization and
  retained deferred operands/dependencies; no external input lookup or effects.
  The [source-to-wire tests](../../crates/neutral-test-suite/tests/expression_pipeline/mod.rs)
  compare folded values and independently decoded guarded dependencies. The
  [transport bounds test](../../crates/neutral-test-suite/tests/expression_pipeline/bounds.rs)
  exercises independent retention limits on complete artifacts.
- [x] Implement a shared compiler-independent pure evaluator used by both static
  folding and deferred evaluation. Keep one `num`; use identical exact/rounded
  decimal semantics and errors in both paths, never host floating-point defaults.
  Accept explicit typed bindings only; report required bindings without acquisition.
  Compiler lowering and reader evaluation use `neutral-semantics`.
  [Arithmetic qualification](../../crates/neutral-semantics/tests/validation/evaluation_qualification.rs)
  compares both paths against literal exact and rounded results.
- [x] Type-check every branch without eagerly evaluating unselected or
  deferred-guarded error paths; resolve every name, define static expression-cycle
  rejection, and never demand outputs from unselected branches.
  [Registered source cases](../../crates/neutral-test-suite/tests/expression_pipeline/registered/mod.rs)
  cover branch name/type errors and value cycles. The
  [reader/evaluator integration](../../crates/neutral-test-suite/tests/expression_pipeline/consumer.rs)
  checks selected demand and output association recovery across binding generations.
- [x] Validate supplied bindings and calculated results against exact types,
  visibility and retained vocabulary restrictions. Keep missing, unavailable,
  explicit null and failed distinct; fail atomically with safe source attribution.
  [Binding generation tests](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/generations.rs)
  distinguish all four states and check visibility, exact types and rejection recovery.
  The [consumer tests](../../crates/neutral-test-suite/tests/expression_pipeline/consumer.rs)
  enforce retained restrictions and verify report attribution or explicit location
  unavailability.
- [x] Implement canonical static-value/deferred-expression identities and
  independent interpretation before dependent expansion/authoring integration.
  [Complete project vectors](../../crates/neutral-test-suite/tests/expression_pipeline/identity_vectors.rs)
  compare the five identity partitions across compiled sources and independently
  decoded literal frames. A
  [separate Python implementation](../../crates/neutral-test-suite/tests/expression_pipeline/fixtures/identity-supplement/README.md)
  checks the supplemental identity transcripts and rational results.

Slice 3 — compile-time description composition:

- [x] Implement hygienic typed parameter binding and finite static list/matrix
  expansion with deterministic identities, source origins, cancellation, and
  fallible independent expansion/work/storage limits; reject recursive templates
  and deferred expansion sizes, generated names or topology. Deferred values may
  populate already expanded descriptions, not control their structure.
  The [compiler expansion tests](../../crates/neutral-compiler/tests/expression_source/expansion.rs)
  cover scope, static/deferred phase checks, tuple order and aggregate ceilings.
  The [fault sweeps](../../crates/neutral-compiler/tests/expression_source/fault_sweeps.rs)
  exercise allocation failure and cancellation recovery. [Registered cases](../../crates/neutral-test-suite/tests/expression_pipeline/registered/mod.rs)
  check recursion and compare matrix expansion with explicit declarations.
- [x] Lower templates to expanded semantic descriptions and retain original
  application, definition, argument and axis lineage separately from logical
  meaning. Reject runtime callable values, generated-name collisions, and
  aggregate nested expansion/work overflow.
  The [source-to-wire expansion test](../../crates/neutral-test-suite/tests/expression_pipeline/mod.rs)
  checks generated declarations and original axis positions after independent
  decoding. The [budget tests](../../crates/neutral-compiler/tests/expression_source/budget_checks.rs)
  exercise independent work and retained payload limits.
- [x] Preserve scalar template, application and matrix source forms and their
  expansion mappings through a single-module editable authoring round trip.
  The [Authoring /2 matrix bridge](../../docs/authoring-matrix-model.md) opens
  original `/3` source, projects edited models with fresh UTF-8 mappings, and
  recompiles through the normal compiler. The
  [production round-trip tests](../../crates/neutral-test-suite/tests/expression_pipeline/source_qualification.rs)
  compare the registered fixture after independent decoding, verify original
  axis positions, reopen canonical source, and reject stale or malformed edits.

Slice 4 — complete authoring integration:

The [Authoring /2 contract](../specs/contracts/EXPRESSION-PROFILE.md#authoring-2)
defines the current /3 bridge. The
[registered authoring tests](../../crates/neutral-test-suite/tests/expression_pipeline/registered/authoring.rs)
compare three literal models with exact projected source and byte mappings
and apply four invalid edits through the typed Rust API. Two JSON-specific
cases remain in the
[fixture dispositions](../../crates/neutral-test-suite/tests/expression_pipeline/fixtures/registered/dispositions.json).

- [x] Discover the exact current profile, static core constructs and locked
  vocabulary contracts. Inspect the revision-bound project facts and aliases.
- [x] Discover typed core, nominal, binding and exported-template ports and
  closed edit actions. Bound the separate presentation hints and tie their
  changes to the editor revision.
- [x] Represent ordinary binding reuse and reference edges only as connections
  in the bounded typed model. Validate scope, visibility and endpoints.
- [x] Edit unit, declaration and value comment anchors, plus import and
  vocabulary directives within the exact captured closure and locks.
  Comments between syntax tokens attach to the enclosing declaration when
  there is no adjacent value.
- [x] Project the complete captured unit set in canonical module order with
  fresh declaration, value and connection mappings. Compile all units together.
- [x] Exercise composite fields, defaults, restrictions, expression forms,
  applications, matrices and output connections against compiler authority.
  The [multi-source and vocabulary tests](../../crates/neutral-test-suite/tests/expression_pipeline/authoring.rs)
  independently decode the projected captures and verify that an invalid edit fails.
- [x] Cover variants, cross-vocabulary types, selectors, and origin distinctions
  through the public Rust authoring API. The
  [headless Editor probe](../../crates/neutral-test-suite/tests/expression_pipeline/editor.rs)
  edits a discovered selector, checks compiler diagnostics, reopens saved source,
  and independently decodes default and explicit-null origins.
- [x] Preserve default origins in normalized results through computed guards,
  value reuse, and nested template results. The headless Editor probe also
  checks match payloads, list concatenation, and independent decoding.
- [x] Preserve origins when a matrix substitutes a composite value materialized
  from an axis list. The headless Editor probe independently decodes equal
  filtered axis items with distinct default and explicit-null origins.

### `v0.8.3` — public integration gate

- [x] Complete the general [Editor probe](../../crates/neutral-test-suite/tests/expression_pipeline/editor.rs)
  from discovery only. Check editable descriptors and unit actions before
  creating a string binding in an empty module. Discover the editable output,
  variant alternatives, and vocabulary fields through the public model and ports.
- [x] Verify create, import, edit, project, compile, save, reopen, and no-op
  round trip without private parser/AST access. Compare projected IR with
  independently compiled and decoded IR, then verify model equality on reopen
  and byte-identical source after a no-op save.
- [x] Verify compiler authority on authoring-preflight disagreement. An unknown
  alternative reaches the compiler and returns `NEU-EXP-008`. The accepted
  model survives and a discovered alternative projects successfully.
- [x] Pass a standalone reader-only consumer probe enumerating typed operations,
  inputs/results, resource/prerequisite/output connections, deferred conditions,
  and their public interpretive closure without compiler-private access.
- [x] Verify reports preserve safe source attribution and bind external plan
  context to mapping/target/input revisions without changing project identity.
- [x] Verify compiler-free readers locate selected members and public entry
  points, explain field-level failures, and discover all necessary contract facts
  without reparsing source, fetching schemas, or depending on another project.
- [x] Expose expression types, static/deferred phase facts, dependencies, and
  parameter/expansion origins through standalone readers and generic authoring;
  verify no-op projection/formatting, public-view closure/redaction, and explicit
  rejection of unsupported expression features by consumer probes.
- [x] Exercise the shared evaluator from a compiler-independent reader consumer;
  negotiate required expression/arithmetic/evaluator features before evaluation,
  and keep explicit prerequisites separate from guarded value dependencies.
- [x] Verify reader-only binding checks retain and enforce unresolved numeric,
  choice, length, and reference restrictions before sample operation dispatch;
  no actual backend operations or credential resolution are performed.
- [x] Verify authoring round trips preserve template/application/matrix source
  structure, while semantic IR round trips preserve expanded meaning without
  requiring template reconstruction from IR.

Evidence for the seven consumer and round-trip checks above:

- The [standalone probe](../../crates/neutral-probe/tests/expression.rs) selects
  the public plan, enumerates operations, resolves result fields and guarded
  outputs, and validates reference targets. The same bytes yield the same
  project identity across mapping, target and input revisions. Reports explicitly
  indicate when occurrence evidence is unavailable.
- The [restriction fixtures](../../crates/neutral-probe/tests/README.md)
  pair public field obligations with isolated failures for count, label, list
  length and mode. The skipped branch returns its valid default. The
  [producer checks](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/generations.rs)
  verify both artifacts against their locked inputs.
- The [authoring and wire test](../../crates/neutral-test-suite/tests/expression_pipeline/source_qualification.rs)
  compares the reopened model, parameter phases, default argument spans,
  original matrix indices and expanded identity. The [public view tests](../../crates/neutral-test-suite/tests/expression_pipeline/projection.rs)
  check redaction and retained obligations.

### `v0.8.4` — validation gate

- [x] Run catalogue identity, overlay revision, limits, stale/cancelled request,
  formatting, diagnostic, and round-trip suites.
- [x] Verify separate vocabulary authoring metadata affects presentation only;
  semantic contracts, project IR, and identity stay unchanged.
- [x] Audit that no adapter or descriptor contains executable callbacks.
- [x] Review authoring/core independent version compatibility.
- [x] Pass bounded consumer-data/protocol and authoring tests for wrong output
  types, unavailable outputs, private dependencies, cyclic consumer graphs,
  unsupported targets, explicit alternatives, and malformed/unknown members.
- [x] Verify data transport is distinguished from consumer interpretation;
  core-valid consumer-invalid graphs cannot be mislabeled compiler failures.

  [Authoring checks](../../crates/neutral-test-suite/tests/expression_pipeline/authoring.rs)
  compare catalogue and overlay descriptors, reopened revisions, IR and mappings.
  [Discovery](../../crates/neutral-compiler/src/frontend/project_semantics/expressions/authoring/discovery.rs)
  accepts authoring /2 with capture /3, IR /3 and frozen semantic profiles.
  Authoring /1 and /3 reject. Descriptor, vocabulary, presentation and consumer
  protocol fields contain data only. The presentation lookup predicate runs
  locally during validation and is never retained.

  The [31 graph cases](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/graphs.rs)
  check compiler acceptance before interpreting consumer policy. Original
  byte spans refer to the original capture. The example request decoder checks
  the closed top-level envelope, including duplicate and unknown keys.

- [x] Pass composite-field/default/constraint projection, formatting, no-op
  identity, cancellation, hostile-input, and clean/incremental equivalence suites.
- [x] Pass member-path/type/bounds, ambiguous/private/missing-root, attribution
  redaction, static fan-out/join, self-contained artifact, and producer/reader
  compatibility/unknown-required-feature suites, including old-profile regressions.
- [x] Pass expression typing, short-circuit/unselected-branch errors, exhaustive
  matching, arithmetic/division boundaries, Unicode/conversion, parameter scope,
  duplicate generated symbols, finite matrix ordering and exact/one-over suites.
- [x] Compare static folding, the shared deferred evaluator and an independent
  interpreter against literal exact/rounded decimal vectors: `1 / 8`, `1 / 3`,
  signed rounding, precision boundaries, division by zero and resource limits.
  Prove skipped branches do not demand unavailable outputs or evaluate errors.
- [x] Pass static/deferred phase and missing/skipped-output consumer cases,
  cancellation/allocation faults, independent interpretation, expression identity
  vectors, and actual clean/cache equivalence without running backend operations.
- [x] Compare selected/unselected unavailable and invalid-value paths; verify
  structural typing checks all branches, guarded outputs do not become implicit
  prerequisites, and bound values/results obey retained restrictions.
- [x] Prove static-expression/literal and template/explicit-expansion logical
  equivalence, captured/source-evidence differences, canonical deferred-expression
  non-equivalence, and external-binding/project-identity separation.

Validation evidence for the remaining seven checks. `cargo xtask ci pr`
passed all 1,055 tests across 42 binaries with zero skipped.

- [Authoring](../../crates/neutral-test-suite/tests/expression_pipeline/authoring.rs),
  [formatting](../../crates/neutral-compiler/tests/expression_source/current_formatter.rs)
  and [cache comparisons](../../crates/neutral-test-suite/tests/expression_pipeline/cache.rs)
  cover composite defaults and restrictions, retry after faults, and changed
  source and vocabulary inputs.
- [Reader selection](../../crates/neutral-reader/tests/expression/selection.rs),
  [selector validation](../../crates/neutral-semantics/tests/validation/selectors.rs)
  and [consumer graphs](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/graphs.rs)
  check public visibility, typed paths, attribution and graph structure.
  [Registered cases](../../crates/neutral-test-suite/tests/expression_pipeline/registered/mod.rs)
  cover feature negotiation, branch typing, matching, conversion and expansion.
- [Seven division vectors](../../crates/neutral-test-suite/tests/expression_pipeline/fixtures/identity-supplement/division.json)
  supply the same literals to the [compiler and deferred evaluator](../../crates/neutral-test-suite/tests/expression_pipeline/consumer.rs)
  and the [independent rational checker](../../crates/neutral-test-suite/tests/expression_pipeline/fixtures/identity-supplement/verify.py).
  The evaluator rejects exhausted work and an undersized coefficient budget.
  [Exact and one-over controls](../../crates/neutral-semantics/tests/validation/evaluation_qualification.rs)
  also cover allocation failure, cancellation and recovery.
- [Binding generations](../../crates/neutral-test-suite/tests/expression_pipeline/consumer/generations.rs)
  and [guard paths](../../crates/neutral-test-suite/tests/expression_pipeline/projection.rs)
  distinguish structural rejection from selected demand. The registered
  static/literal and matrix/explicit pairs compare captured and logical identity.
  [Frozen identity partitions](../../crates/neutral-ir/tests/expression_identity.rs)
  distinguish residual operand order and exclude caller-supplied values.

### Promote to `v0.9.0`

- [ ] Confirm Stage 8 checklist, manifest, and traceability are complete.
- [ ] Confirm V1-VOC-005..011 and V1-CONS-001..016 have complete public evidence
  and no dependency on a separate product implementation.
- [ ] Release `v0.9.0`; update the ledger to `released`.

## Stage 9 — full conformance and `v1.0.0` qualification

Target transition: `v0.9.0 -> v1.0.0`.

Entry requires feature-complete Stage 8 with no deferred semantic implementation.
Stage 9 permits defect fixes, migration work, and compatibility corrections only.
New features or changed operator/type/identity semantics return to Stage 8 contract
review and invalidate affected evidence; changes require fresh final integration
and all source-bound measurements invalidated by the changed inputs.

### `v0.9.1` — complete contract and corpus gate

- [ ] Freeze all v1 requirements, contracts, diagnostic registries, examples,
  fixtures, oracles, vectors, manifest, and traceability.
- [ ] Confirm there are no planned active cases or unresolved portability
  exceptions.
- [ ] Audit the already frozen V1-CONS-011..016 operator/type/phase and bounded
  composition corpus, compatibility matrix, literal results, diagnostics, and
  identity vectors; unresolved division, conversion, or expansion semantics
  block entry and return to Stage 8 rather than being designed during qualification.

### `v0.9.2` — defect closure and migration gate

- [ ] Confirm all approved v1 features are implemented; close qualification
  defects and remove temporary gates not part of the public profile contract.
  Return missing semantic features to Stage 8; do not expand release scope here.
- [ ] Document the current-only development boundary and the first stable
  compatibility baseline without altering historical release records.
- [ ] Revalidate affected contracts/oracles and regenerate invalidated evidence
  after fixes; rerun final public integration against the corrected inputs.

### `v0.9.3` — public consumer gate

- [ ] Pass independent Reader probe over the complete v1 corpus.
- [ ] Pass generic Editor probe over core and captured vocabulary features.
- [ ] Pass the project-neutral consumer boundary probe over composite vocabulary
  data, conditions/output connections, capability reports, source attribution,
  and identity separation without mapper execution or core-owned product semantics.
- [ ] Pass independent pure-expression interpretation against literal oracles
  and reader-only end-to-end examples combining typed parameters, finite matrices,
  output selectors, and conditions; preserve unavailable/skipped-output failures
  and reject unsupported capabilities without silent semantic degradation.
  Compare compiler folding and compiler-independent shared evaluation under the
  identical arithmetic/profile context; unsupported required features fail closed.

### `v0.9.4` — release validation gate

- [ ] Pass the complete current v1 conformance suites; preserve historical
  fixture/vector bytes without requiring obsolete production implementations.
- [ ] Pass formatter/linter/docs, unit/integration/system/property/fuzz,
  malformed/hostile input, limits, determinism, concurrency, soak, performance,
  security, dependency, and license gates.
- [ ] Pass all identity vectors and clean/incremental equivalence tests.
- [ ] Pass expression/composition hostile-input, arithmetic-growth, short-circuit,
  exact/one-over expansion, cancellation/allocation, concurrent determinism, and
  clean/cache suites. Verify semantic expression/parameter changes affect the
  correct identities only when normalized meaning or exported contracts change;
  equivalent static values/expansions remain logically equal, while external
  bindings remain consumer plan context. Test deferred restriction enforcement
  and guarded dependencies independently from consumer scheduling.
- [ ] Verify every checklist item and traceability row has retained evidence.
- [ ] Review release notes, supported profiles, limits, exclusions, and public
  compatibility policy.

### Promote to `v1.0.0`

- [ ] Approve immutable `v0.9.4` evidence and release candidate artifacts.
- [ ] Publish `v1.0.0` and its portable conformance bundle.
- [ ] Mark all nine ledger rows `released`; archive the completed checklist.

## Final validation

- [ ] No unchecked item remains in this file.
- [ ] No unchecked item remains in the
  [v1 contract checklist](../specs/contracts/v1-checklist.md).
- [ ] No active manifest case is missing, skipped, flaky, retried, or
  indeterminate.
- [ ] Documentation links, standalone portable paths, and website publication
  validation pass.
- [ ] v1 is claimed conformant only after all preceding evidence is complete.
