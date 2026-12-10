<!-- SPDX-License-Identifier: Apache-2.0 -->

# Neutral v1 contracts

Status: accepted portable baseline

This index includes frozen historical checkpoints and current contracts. Use
[EXPRESSION-PROFILE.md](EXPRESSION-PROFILE.md) for the current `/3` pipeline
and the [v1 checklist](v1-checklist.md) for implementation and conformance status.

- [SOURCE.md](SOURCE.md): module syntax, imports, visibility, and cross-module
  resolution.
- [PROJECT.md](PROJECT.md): host-neutral capture, IR, identities, reader, and
  views.
- [CAPTURE-REQUEST.md](CAPTURE-REQUEST.md): exact Stage 2 request envelope,
  controls, limits, identities, host boundary, and fail-closed outcomes.
- [MODULE-GRAPH.md](MODULE-GRAPH.md): Stage 3 module grammar, import edges,
  aliases, SCC ordering, limits, and graph diagnostics.
- [PUBLIC-SEMANTICS.md](PUBLIC-SEMANTICS.md): Stage 4 visibility, public type
  closure, qualified resolution, semantic cycles, and identity edges.
- [PROJECT-IR.md](PROJECT-IR.md): Stage 6 complete typed project publication,
  companions, resources, independent reader validation, and public view closure.
- [PROJECT-IDENTITY.md](PROJECT-IDENTITY.md): bounded canonical logical form,
  domain-separated captured/logical/derivation/artifact transcripts and vectors.
- [VOCABULARY.md](VOCABULARY.md): exact data-only vocabulary locks and authoring
  metadata boundary.
- [AUTHORING.md](AUTHORING.md): frozen separately versioned authoring foundation,
  closed model/metadata, stale revisions, deterministic projection/mappings,
  diagnostics and controls. The 26 foundation cases target Authoring /1.
  [Current scalar matrix authoring](../../../docs/authoring-matrix-model.md)
  uses Authoring /2 over capture /3.
- [CONSUMER-READINESS.md](CONSUMER-READINESS.md): scheduled `v0.8.0` composite
  vocabulary schema and `v0.9.0` project-neutral reader/authoring data boundaries;
  schema and fixture review must precede activation.
- [CONSUMER-PROFILE.md](CONSUMER-PROFILE.md): frozen consumer /1 data/reader
  boundary, typed selectors, safe attribution, entry discovery, reports and
  exact producer/reader compatibility. Current `/3` consumer tests exercise the
  typed in-process boundary. Full protocol corpus qualification remains open.
- [EXAMPLE-CONSUMER.md](EXAMPLE-CONSUMER.md): project-neutral captured vocabulary,
  graph/map/condition/capability conventions and 31 literal consumer report cases;
  separate core rejection from consumer interpretation, no backend execution.
- [EXPRESSIONS.md](EXPRESSIONS.md), [EVALUATOR.md](EVALUATOR.md),
  [EXPANSION.md](EXPANSION.md): frozen V1-CONS-011..016 semantic contracts for
  syntax, single-`num` approximate division, shared pure evaluation and finite
  hygienic templates/matrices. Current `/3` tests exercise these contracts
  through the compiler, evaluator and independent reader.
- [EXPRESSION-PROFILE.md](EXPRESSION-PROFILE.md): frozen compatibility for explicit
  capture/IR/wire/identity /3 and authoring /2, source exclusion amendment and
  literal expression/composition vectors. See the [operational checklist](../../development/07-IMPLEMENTATION-CHECKLIST.md)
  for current implementation evidence and open qualification gates.
- [VARIANTS.md](VARIANTS.md): frozen shared source/vocabulary variant grammar,
  typing, nominal ownership and public closure, exercised by current `/3` tests.
- [VOCABULARY-COMPOSITION.md](VOCABULARY-COMPOSITION.md): frozen schema `2.0`
  bundle member sets, composite types, presence/default/restriction semantics,
  and exact dependency closure; standalone validation is separate from activation.
- [COMPOSITION-PROFILE.md](COMPOSITION-PROFILE.md): frozen /2 capture, migration,
  diagnostics/attribution, independent bounds, IR/wire and identity grammar;
  historical composition contract and vectors for the completed Stage 7 milestone.
- [v1-checklist.md](v1-checklist.md): implementation and conformance completion
  checklist, kept separate from design acceptance.
