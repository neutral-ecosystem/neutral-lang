<!-- SPDX-License-Identifier: Apache-2.0 -->

# Neutral v1 conformance

[manifest.toml](manifest.toml) registers fixture families and their activation
status. Each registered case names exact fixture and oracle bytes. The
[operational checklist](../development/07-IMPLEMENTATION-CHECKLIST.md) records
the production evidence and remaining promotion gates.

The [latest-only development policy](../../docs/compatibility-policy.md) applies
to executable conformance. The current pipeline uses `neu "1.0"` and capture,
IR and wire `/3`. Historical contracts, vectors and recorded results document
their original checkpoints. Current tests explicitly reject obsolete selectors.

| Fixture family | Evidence and scope |
| --- | --- |
| Composition catalogue and contract | Stage 7 qualified the composite vocabulary and the then-current `/2` project pipeline, including 26 requests, identity vectors and rejection cases. Current `/3` retains the applicable composition semantics. [Stage 7 evidence](../development/evidence/stage7-contract-core.md#composition-identity-and-registered-corpus-closure-08-10-2026) |
| Expression and finite composition | The 68-case reviewed corpus has named [production test dispositions](../../crates/neutral-test-suite/tests/expression_pipeline/fixtures/registered/dispositions.json). Current [source-to-wire tests](../../crates/neutral-test-suite/tests/expression_pipeline/registered/mod.rs) compile and independently decode applicable cases. Separate [identity/result comparisons](../../crates/neutral-test-suite/tests/expression_pipeline/identity_vectors.rs) use pinned vectors and an independent checker. |
| Consumer boundary and graphs | The manifest records 32 boundary cases and 31 graph/report cases. [Current consumer tests](../../crates/neutral-test-suite/tests/expression_pipeline/consumer.rs) exercise decoded bindings, guarded demand, restrictions and reports. Full protocol/graph production comparisons remain a Stage 8 gate. |
| Authoring | The 26 Authoring /1 foundation cases are historical. The registered Authoring /2 matrix fixture passes a [production round trip](../../docs/authoring-matrix-model.md) for a single module with scalar templates, direct applications and matrices. The full editable model, catalogue and generic Editor probe remain open. |

Core acceptance and consumer interpretation have separate oracles. Final
`v1.0.0` qualification requires the applicable v1 corpus, independent public
probes, and retained evidence for the final candidate. See the [release plan](../PLAN.md)
and [testing rules](../development/04-TESTING-CONFORMANCE.md).
