<!-- SPDX-License-Identifier: Apache-2.0 -->

# Matrix editing in Authoring /2

The [Authoring /2 contract](../portable/specs/contracts/EXPRESSION-PROFILE.md#authoring-2)
defines the current in-process source-backed bridge on the capture and artifact
`/3` pipeline, including template declarations, `instantiate`, and matrices.

## Editable declaration and fixture encoding

The editor uses typed Rust structures. The JSON fixture expresses their
expected source projection and mappings for an independent test.

| Object | JSON fixture fields |
| --- | --- |
| Matrix declaration | `id`, `kind: "matrix"`, `name`, `public`, `target`, `arguments`, `axes`, `filter`, `exclusions` |
| Axis | `id`, `name`, `values` |
| Named argument | `name`, `value` |
| Exclusion member | `axis`, `value` |

- `name` is the authored expansion prefix. `target` is the visible template's
  declaration ID. The Rust model preserves explicitly supplied named arguments
  in source order. The compiler checks argument coverage, types and parameter
  phases. Omitted arguments have no entry in the array.
- Each axis has a model-local binder ID and a typed expression for its static
  list. Axis declarations and list elements retain their order. Axis references
  in arguments and the filter use existing `bound` nodes keyed by binder ID.
  Axis value and exclusion expressions use the surrounding source scope.
- `filter` is a static Boolean expression or JSON null for an absent `where`
  clause. `exclusions` is an ordered array of exclusion tuples or JSON null for
  an absent `exclude` clause. Each tuple is an ordered array of members that
  covers every axis exactly once. A member's `axis` is the axis binder ID.
  An explicit `exclude []` stays distinct from an absent clause.
- Template bodies, defaults and matrix clauses retain typed expressions and
  source order. Generated declarations stay in the compiled result. The host
  edits their template, application or matrix through source-backed model IDs.

## Projection and mapping

Project a matrix declaration as `expand` with its named application, ordered
`for` axes, and the optional `where` and `exclude` clauses. Keep the existing
template and direct application forms, including the distinction between an
omitted defaulted argument and an explicitly supplied value.

Map the matrix declaration and its authored value expressions to UTF-8 byte
spans in the projected buffer using the existing declaration and value roles.
After compilation and independent reading, associate generated owners with
compiler-validated application, definition and argument occurrences and original
axis indices. Use the new projected buffers and compiled lineage for each
revision. A filtered tuple has no generated owner, and surviving indices keep
their original positions.

## In-process round trip

Use `neutral_compiler::authoring::discover` for current profiles and core,
construct and locked vocabulary descriptors. `inspect` exposes the project's
modules, declarations, aliases, source locations and origin facts. `open`
also builds the typed editable model from original source before normalization
or expansion.

Use `type_ports` for core, source and locked vocabulary types. The project
overlay also exposes `symbol_ports` for bindings and exported templates. Field
ports carry their presence rules, defaults and restrictions. Variant ports
carry the exact alternative payload types. Template ports carry each parameter's
phase and typed default. Edit actions are available from the catalogue, the
overlay for each captured unit, and authored declarations.

Clone the snapshot's units, edit the model, then pass the units and revision to
`Snapshot::project_units`. For one source, `Snapshot::project` accepts its model.
Projection compiles the replacement sources together and returns the new
capture, UTF-8 mappings for each source and compiler-produced IR. Reopen the
capture to establish the next revision. Hosts can independently validate and
decode the result through the existing artifact pipeline.

The model covers record and variant declarations, exact vocabulary types,
explicit fields, scoped expressions, templates and matrices, and typed output
selectors. Reuse and identity references are connections between input IDs and
declaration IDs. The model exposes each unit's imports and vocabulary uses.
Projection resolves alias edits within the captured source and exact vocabulary
locks. A host that renames a qualifier updates authored type spellings that use
it. The compiler checks types, visibility, defaults and restrictions.

Comments retain their exact line or block text at unit, declaration, or value
anchors. This includes value comments inside interpolation. Comments between
syntax tokens with no adjacent value move to the enclosing declaration's
leading comments during canonical projection.

Use `set_presentation` to attach bounded labels, descriptions and groups to
canonical descriptor IDs. The in-process API orders and fingerprints typed
entries for stale edit detection. The entries stay separate from the captured
sources and compiled contracts.

The [headless Editor probe](../crates/neutral-test-suite/tests/expression_pipeline/editor.rs)
uses public ports and actions to edit a variant output selector, verifies the
compiler diagnostic for an unknown alternative, and reopens the projected
source. It independently verifies default and explicit-null origins through
computed guards, reused values, nested template calls, match payloads, list
concatenation, and composite matrix axis substitutions. Axis defaults follow
the original element index, so equal items each keep their own origins. The
compiler records those origins when normalization produces a complete value.
The general Editor probe remains open.

The [registered fixture](../crates/neutral-test-suite/tests/expression_pipeline/fixtures/authoring-matrix-draft.json)
contains a template, a direct application with a multibyte argument, and a
matrix with both a filter and an exclusion. The initial result is
`choices__1 = "keep"` at axis position `[1]`. Editing the filter changes the
result to `choices__2 = "skip"` at `[2]`. The direct application produces
`direct = "café"` in both cases.

The [independent projector](../crates/neutral-test-suite/tests/expression_pipeline/fixtures/verify_authoring_matrix_draft.py)
checks exact projected bytes, model spans, an out-of-scope axis, and an exclusion
missing an axis. The [compiler integration](../crates/neutral-test-suite/tests/expression_pipeline/source_qualification.rs)
opens source through the production API, projects a no-op and a filter edit,
then verifies each result through independent artifact decoding. It checks that
reopening reproduces the model, source mappings and logical IR, and that stale
revisions and malformed edits leave the accepted snapshot usable.

The [multi-source and composite integration tests](../crates/neutral-test-suite/tests/expression_pipeline/authoring.rs)
exercise cross-module connections, cross-vocabulary types, origin distinctions,
and selectors. The [registered comparisons](../crates/neutral-test-suite/tests/expression_pipeline/registered/authoring.rs)
pass three literal source and mapping vectors and four rejection vectors
through the production typed projector. Two JSON-specific rejections remain
covered by the independent fixture oracle.
