<!-- SPDX-License-Identifier: Apache-2.0 -->

# Expressions and finite expansion — frozen corpus

This directory owns frozen review inputs for V1-CONS-011..016.
[EXPRESSION-PROFILE](../../contracts/EXPRESSION-PROFILE.md) defines current
capture/IR/wire/identity /3 and authoring /2. The
[registered production tests](../../../../crates/neutral-test-suite/tests/expression_pipeline/registered/mod.rs)
compare applicable source cases through the compiler and independent decoder.

- `positive/`: arithmetic, guards, matching, construction, input/output values,
  restrictions, definition-scoped templates and finite matrices.
- `negative/`: syntax/type/scope errors, selected arithmetic failure, invalid
  templates, deferred shape, collisions, restrictions and imperative exclusions.
- `boundary/`: caller controls exactly at and one below required numeric, byte,
  depth, node and Cartesian-product consumption (one-over consumption rejects).
- [bundle.json](bundle.json): host-supplied closed schema 2.0 restriction/default
  contracts; it contains no executable expressions or acquisition instructions.
- [cases.json](cases.json): exact files/digests, explicit successor selection,
  per-case bindings/controls and review operations. Numeric result strings denote
  decimal `num`, not string-valued bindings. Omitted bindings differ from null.
- [vectors.json](vectors.json): literal independent numeric results, complete
  minimal captured/logical/interface/derivation/artifact NHT vectors, a complete
  minimal static binary envelope, scoped residual-node fragments and matrices.
- [complete-vectors.json](complete-vectors.json): complete guarded-residual and
  public-template envelopes, all five identity transcripts, source companions,
  expansion attribution and ten controlled identity variations.
- [authoring-vectors.json](authoring-vectors.json): three literal editable-model
  projections with byte mappings and six negative model cases. The independent
  projector covers only these named constructs, not the full authoring service.

The current [result projections](../../../conformance/oracles/expressions/results-v2.json)
are literal review expectations, not production observations or complete result
envelopes. A supplied malformed binding fails preflight even on a skipped branch;
a valid unavailable/failed binding is demanded only on a selected branch.
Core errors do not impersonate consumer scheduling/availability policy failures.

Oracle revision /2 was approved on 20-10-2026. It corrects only the two explicit
evaluator-limit cases to `NEU-EVAL-006`, as required by the evaluator contract.
The [prior oracle](../../../conformance/oracles/expressions/results.json) is
deprecated but immutable. Source/case/contract/identity/wire snapshots are unchanged;
the revision is pinned in `freeze.toml` and selected by the conformance manifest.

Run the independent integrity check from the repository root:

```bash
python3 -B portable/conformance/oracles/expressions/verify_revision.py
```

It checks file pins, case/oracle correspondence, rational division results,
explicit frame bytes/digests, restricted-CBOR encoding and matrix enumeration.
It also reconstructs all five complete identity partitions, checks source
occurrences, and compares minimal authoring projections and UTF-8 mappings.
It does not parse Neutral source, validate complete IR, simulate resource/fault
behavior, implement the shared evaluator, or compare against production.

The exact profile tuple, lexical binding representation, transport layout,
identity framing, source amendment and literal vectors were approved on 12-10-2026.
The suite is `frozen`, not `required`. Embedded candidate status strings and
candidate-named IDs are retained as part of the reviewed immutable snapshots;
[freeze.toml](../../contracts/freeze.toml) and the manifest govern acceptance.
The [source and authoring dispositions](../../../../crates/neutral-test-suite/tests/expression_pipeline/fixtures/registered/dispositions.json)
identify historical and JSON-specific fixture cases. The
[production typed comparisons](../../../../crates/neutral-test-suite/tests/expression_pipeline/registered/authoring.rs)
check three exact source and mapping projections and four malformed edits.
The [current bridge](../../../../docs/authoring-matrix-model.md) also tests
multi-source and matrix edits. The
[operational checklist](../../../development/07-IMPLEMENTATION-CHECKLIST.md)
tracks the remaining corpus and final qualification work.
