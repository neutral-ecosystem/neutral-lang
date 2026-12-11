<!-- SPDX-License-Identifier: Apache-2.0 -->

# Neutral v1 implementation checklist

Status: active release-train checklist

## How to use this checklist

Check an item when its contract, fixtures and public-boundary evidence are
complete. The [operational checklist](../../development/07-IMPLEMENTATION-CHECKLIST.md)
tracks implementation slices and release promotion. Stages 1–7 record their
completed release-train milestones. The
[latest-only policy](../../../docs/compatibility-policy.md) governs current
execution with `neu "1.0"` and the `/3` pipeline.

## Stage 1 — profile and foundation (`v0.1.0 -> v0.2.0`)

- [x] V1-BASE-001 — Historical release-train profile dispatch; the current
  pipeline selects exact `neu "1.0"` and rejects historical selectors.
- [x] V1-BASE-002 — Historical v0.1 regression baseline and frozen corpus.
- [x] V1-BASE-003 — v1 diagnostics/limits have stable public families.
- [x] V1-BASE-004 — No-I/O capture/compile dependency audit.
- [x] V1-BASE-005 — v1 exclusions reject functions, effects, acquisition, and
  product semantics.

## Stage 2 — captured project (`v0.2.0 -> v0.3.0`)

- [x] V1-CAP-001 — Versioned complete `CapturedProjectRequest`.
- [x] V1-CAP-002 — Unique logical module/source identities and header matching.
- [x] V1-CAP-003 — Complete supplied closure, including disconnected modules.
- [x] V1-CAP-004 — Exact lock coverage and conflicting host-mapping rejection.
- [x] V1-CAP-005 — Independent bounds for bytes, modules, imports, SCCs,
  declarations, diagnostics, and output.
- [x] V1-CAP-006 — Capture freezes immutable inputs without resolver/I/O.

## Stage 3 — modules (`v0.3.0 -> v0.4.0`)

- [x] V1-MOD-001 — Exact `neu "1.0"` and qualified module header syntax.
- [x] V1-MOD-002 — One source unit per logical module.
- [x] V1-MOD-003 — Mandatory aliased logical imports and shared alias namespace.
- [x] V1-MOD-004 — Deterministic graph construction and diagnostic ordering.
- [x] V1-MOD-005 — SCC collection permits import cycles.
- [x] V1-MOD-006 — Missing/self/duplicate/relative/wildcard/re-export imports
  fail as specified.

[Stage 3 validation](../../development/evidence/stage3-4-validation.md) records
the graph milestone. Current [/3 cross-module tests](../../../crates/neutral-test-suite/tests/source_pipeline/cross_module.rs)
exercise import cycles, qualified access, and independent decoding.

## Stage 4 — public project semantics (`v0.4.0 -> v0.5.0`)

- [x] V1-VIS-001 — Private-by-default root declarations and explicit `public`.
- [x] V1-VIS-002 — Imported access only through qualified public names.
- [x] V1-VIS-003 — Public signatures close over public reachable types.
- [x] V1-XMOD-001 — Cross-module immutable value reuse and provenance.
- [x] V1-XMOD-002 — Cross-module `Ref<T>` records stable module-symbol identity.
- [x] V1-XMOD-003 — Publicly exposed refs cannot target private bindings.
- [x] V1-XMOD-004 — Semantic-cycle rules remain separate from import SCCs.

## Stage 5 — vocabulary and locations (`v0.5.0 -> v0.6.0`)

- [x] V1-VOC-001 — Multiple aliased exact semantic vocabulary locks.
- [x] V1-VOC-002 — One canonical vocabulary identity has one project revision.
- [x] V1-VOC-003 — Only source-authorable/public vocabulary types can surface.
- [x] V1-LOC-001 — `url` and `path` are typed inert data values.
- [x] V1-LOC-002 — Location values cannot resolve/import/fetch/open/authorize.
- [x] V1-VOC-004 — Vocabulary remains closed and data-only.

## Stage 6 — IR, reader, and views (`v0.6.0 -> v0.7.0`)

- [x] V1-IR-001 — Complete project-level IR and module/export index.
- [x] V1-IR-002 — Private validation content, source maps, and provenance.
- [x] V1-IR-003 — Validated public reader without source/private AST access.
- [x] V1-VIEW-001 — Roots are post-compilation view inputs only.
- [x] V1-VIEW-002 — Views include required public interpretive dependencies.
- [x] V1-API-001 — Capture, compile, validate-reader, and derive-view outcomes
  are bounded, versioned, and deterministic.

The in-process contract/core boundary is verified in
[Stage 6 evidence](../../development/evidence/stage6-contract-core.md).
Encoded integration and the cross-boundary envelope review are recorded in
[Stage 6 integration evidence](../../development/evidence/stage6-integration-validation.md).
Validated-reader identity/root digest integration and actual syntax-cache
equivalence are verified in the explicit
[Stage 7 validation gates](../../development/07-IMPLEMENTATION-CHECKLIST.md#v074--validation-gate);
replay is not labelled caching. Stage 6 promotion confirmation covers only the
implemented guarantees above; the additional identity/cache review belongs to Stage 7.

## Stage 7 — identity (`v0.7.0 -> v0.8.0`)

- [x] V1-ID-001 — Captured-closure identity is distinct from logical identity.
- [x] V1-ID-002 — Canonical logical form ignores host paths, aliases, capture
  order, source evidence, roots, and derivation options.
- [x] V1-ID-003 — Logical project identity uses a versioned canonical transcript
  and SHA-256 digest.
- [x] V1-ID-004 — Derivation and artifact identities include only their stated
  additional context.
- [x] V1-ID-005 — Independent implementations agree on literal identity vectors.

The [frozen identity contract](PROJECT-IDENTITY.md), pinned literal vectors,
public reader/capture-adapter tests, independent Python encoder, and
[contract and integration review](../../development/evidence/stage7-contract-core.md)
complete V1-ID-001..005. Literal/adversarial framing, root-invariant complete
identities, reader-only probe reporting, and actual bounded syntax-cache
equivalence are verified. Release promotion remains a separate gate.

## Stage 8 — authoring and finite composition (`v0.8.0 -> v0.9.0`)

The V1-VOC-005..011 composition extension was qualified in Stage 7. Stage 8
promotion also requires V1-CONS-001..016, with scope in
[consumer readiness](CONSUMER-READINESS.md) and remaining work tracked in the
[operational checklist](../../development/07-IMPLEMENTATION-CHECKLIST.md).

- [x] V1-AUTH-001 — Exact core/authoring profile compatibility discovery for the
  current `/3` pipeline.
- [ ] V1-AUTH-002 — Deterministic core/vocabulary descriptor catalogue.
- [ ] V1-AUTH-003 — Revision-bound project descriptor overlay; separate
  vocabulary metadata changes presentation only, never semantics or identity.
- [ ] V1-AUTH-004 — Closed bounded editable model and one edge representation.
- [ ] V1-AUTH-005 — Deterministic projection, mappings, formatting, and no-op
  round trip.
- [ ] V1-AUTH-006 — Generic Editor probe has no compiler-private dependency.

Current `/3` implements bounded pure expressions, exact and rounded decimal
arithmetic, typed construction, static/deferred inputs, canonical identities, and
finite template and matrix expansion. The
[current authoring bridge](../../../docs/authoring-matrix-model.md) verifies typed
ports, edit actions, comments with model anchors, editable dependency directives,
revision-bound presentation, and multi-source projection with UTF-8 mappings.
The generic Editor probe and full consumer corpus qualification remain open.
See the
[design boundaries](CONSUMER-READINESS.md#stage-8-design-boundaries) for guarded
dependencies, deferred restrictions, and how source-preserving authoring relates
to expanded semantic IR.
Require a shared compiler-independent pure evaluator for both static folding and
explicit deferred bindings, with guarded dependencies, type/restriction checks,
distinct required/unavailable/null/failure states, independent budgets and safe
diagnostics. Consumers retain acquisition, scheduling, authorization, credentials
and effects. Nonterminating division is approximated under a separately frozen
precision/rounding context, not rejected; division by zero and resource limits
remain errors. Templates/matrices have static cardinality, names and topology.
New expression/expansion/evaluator features require explicit compatibility and
new profile vectors; historical wire formats and identities remain unchanged.

## Stage 9 — release (`v0.9.0 -> v1.0.0`)

Entry requires all Stage 8 semantic features implemented and reviewed. Only
qualification defects and migration/compatibility corrections belong here;
missing features or changed semantics return to Stage 8 and invalidate affected
evidence. Final integration and source-bound measurements must match final inputs.

- [ ] V1-CONF-001 — Every v1 requirement has fixture/oracle and traceability.
- [ ] V1-CONF-002 — All named core and authoring diagnostics have negative cases.
- [ ] V1-CONF-003 — Reader, generic authoring, and project-neutral consumer-boundary probes pass.
- [ ] V1-CONF-004 — Limits, hostile input, deterministic, concurrency, and
  clean/incremental-equivalence evidence pass.
- [ ] V1-CONF-005 — Independent expression/composition oracles, static/deferred
  consumer examples, arithmetic/expansion boundaries, compatibility rejection,
  and identity/clean-cache equivalence pass against final inputs.
- [ ] V1-REL-001 — Release notes publish profiles, limits, exclusions, and
  migration behavior.
- [ ] V1-REL-002 — Retained evidence approves `v0.9.4 -> v1.0.0`.
