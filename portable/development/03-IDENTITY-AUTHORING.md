<!-- SPDX-License-Identifier: Apache-2.0 -->

# 03 — Identity and authoring bridge

Status: accepted operational plan

## Stages 7–8

### Stage 7 — `v0.7.0 -> v0.8.0`

Implement and independently review the identity chain: captured closure,
logical project, derivation, and artifact. Canonical logical form uses stable
module/type/module-symbol identities rather than graph-local labels. Host paths,
aliases, source evidence, roots, and capture order do not change logical
project identity. Literal transcript and SHA-256 vectors are release assets.

The [frozen transcript contract](../specs/contracts/PROJECT-IDENTITY.md) and
[contract and integration review](evidence/stage7-contract-core.md) cover all four
bounded identity layers, validated-reader facts, reader-only probe reporting,
and independently reproduced literal/adversarial vectors.

The Stage 7 checkpoint owns the deferred root-to-project-digest invariance and actual
incremental/cache-versus-clean equivalence assertions from Stage 6. These are
verified against actual caller-owned syntax cache execution: changed units,
fresh vocabulary/controls/source facts, stale-entry rejection, failed-run
recovery, and concurrent schedules. Immutable replay is not labelled caching;
persistent or final-artifact caches are not implemented.

Before `v0.8.0`, complete the newly scheduled vocabulary composition extension
gate in the [implementation checklist](07-IMPLEMENTATION-CHECKLIST.md).
[V1-VOC-005..011](../specs/contracts/CONSUMER-READINESS.md) add a reviewed,
versioned bundle schema for lists, nullable values, typed references, closed
defaults, bounded declarative restrictions, tagged variants, cross-vocabulary
dependencies, and omission/default origin rules. The
[Stage 7 extension evidence](evidence/stage7-contract-core.md#composition-identity-and-registered-corpus-closure-08-10-2026)
records production comparisons through IR, reader validation, and view closure.
Current development uses the [latest-only pipeline](../../docs/compatibility-policy.md).

### Stage 8 — `v0.8.0 -> v0.9.0`

Implement the separately versioned, data-only authoring profile: exact profile
discovery; static core/vocabulary descriptor catalogue; revision-bound project
overlay; closed editable graph model; deterministic source projection and
formatting; and authoring diagnostics. Connections are the only visual form of
ordinary reuse and identity-reference edges. The compiler, not the Editor,
remains the source authority.

Before `v0.9.0`, complete
[V1-CONS-001..016](../specs/contracts/CONSUMER-READINESS.md): project-neutral
operation/input/result/resource data examples, explicit prerequisite/output
connections, structured deferred conditions and symbolic handles, and versioned
capability/mapping-description/report interfaces. Extend authoring discovery and
projection for the composite vocabulary schema. Add precise public source
attribution, typed member selectors, explicit entry
discovery, self-contained contract facts, and producer/reader compatibility
negotiation. The approved V1-CONS-011..016 extension adds bounded pure
comparisons/Boolean expressions, conditional selection and exhaustive matching,
single-`num` deterministic decimal arithmetic (including rounded nonterminating
division), typed string/list construction, explicit static/deferred input
phases, parameterized descriptions, and finite static matrix expansion.
Freeze syntax and one typed semantic contract across source/IR/wire/reader/authoring before
implementation, with independently versioned feature discovery, identities,
diagnostics, and limits. Amend current source exclusions explicitly at activation;
do not reinterpret an existing profile or frozen vector.

Neutral owns a shared pure evaluator for bounded static folding and deferred
evaluation, plus compile-time description expansion under the new contracts.
Compatible consumers supply typed bindings explicitly; the evaluator returns a
validated value, required bindings or an unavailable/failure result. It performs
no acquisition or ambient I/O. Scheduling, mapping execution, binding acquisition,
credentials, authorization, and backend behavior remain external responsibilities.
No executor, mutation, general functions, recursive composition, or unbounded
loops are introduced.

#### Required implementation order

The release target is unchanged, but Stage 8 is not one parallel implementation
batch. Complete each slice's contracts, literal oracles, implementation, public
integration, and boundary tests before starting the dependent slice:

1. Typed selectors, static/deferred input phases, retained restriction
   obligations, entry discovery, and exact feature compatibility.
2. Pure expressions and shared compiler-independent evaluation, deterministic
   static normalization/decimal rounding, guarded deferred dependencies, binding
   and result validation, canonical identities, and independent interpretation.
3. Compile-time typed templates and finite list/matrix expansion over that
   semantic model, with aggregate bounds and expansion/source mappings.
4. Full generic authoring integration over the settled contracts, including
   source-preserving template edits and meaning-preserving expanded IR views.

Catalogue/profile infrastructure may be prepared earlier, but authoring must not
invent semantic rules that later need to be replicated in the compiler.
The [design boundaries](../specs/contracts/CONSUMER-READINESS.md#stage-8-design-boundaries)
govern evaluation phases, structural versus value versus scheduling edges,
deferred restrictions, normalized identity, and the non-callable template model.
Operator grammar, numeric precision, rounding and evaluator states are frozen
in the expression, evaluator and expansion contracts. Current `/3` production
tests compare literal expression results and identity vectors through source,
wire and independent reading. The
[current authoring bridge](../../docs/authoring-matrix-model.md)
validates templates, applications and matrices, plus typed edits and mappings
across multiple sources. Catalogue, overlay and editable graph completion and
the generic Editor probe remain open in the
[operational checklist](07-IMPLEMENTATION-CHECKLIST.md).

#### Stage 9 handoff

Stage 8 exits feature-complete with all approved semantic scope implemented and
independently tested. Stage 9 qualifies those final inputs; it is not a place to
finish deferred features. Defects and migration/compatibility corrections may be
fixed during qualification, but semantic scope changes return to Stage 8 review.
Regenerate affected evidence and rerun final integration after any change.

## Exit evidence

A generic Editor probe must build its palette from discovery, edit a bounded
project model, project source, compile it, reopen it, and no-op round trip
without a handwritten construct table or a private parser/AST dependency.

A separate standalone reader-only probe must inspect the consumer examples,
preserve public dependency closure, and exercise literal supported/unsupported
capability reports with safe source attribution. Prove presentation-only edits
preserve semantic identity, while semantic constraints/defaults change it.
Register these as reviewed fixture families, not completed evidence, until
schema freeze, implementation, hostile/limit testing, and integration pass.
The probe also evaluates pure expressions using the shared evaluator with
explicit bindings, without compiler-private access or backend effects. Compare
it with static folding and an independent interpreter, including skipped outputs,
restrictions, unsupported required features and exact/rounded arithmetic.
