<!-- SPDX-License-Identifier: Apache-2.0 -->

# Matrix editing in Authoring /2

The [Authoring /2 contract](../portable/specs/contracts/EXPRESSION-PROFILE.md#authoring-2)
defines template declarations and `instantiate` nodes. The current in-process
bridge implements a single-module, scalar subset on the capture and artifact
`/3` pipeline.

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

Use `neutral_compiler::authoring::open` with the original capture. Clone the
snapshot's model, edit its typed expressions, then call `Snapshot::project`
with the current snapshot revision. The projection returns the new capture,
source mappings, and compiler-produced IR. Reopen that capture to establish the
next revision. The host can independently validate and decode the projected IR
through the existing artifact pipeline.

The bridge accepts scalar template parameters and defaults, scalar bindings,
direct applications, finite axes, and supported literal, lexical, list and
equality expressions. Sources requiring multiple modules, imports, vocabulary
types, comment anchors, or other expression and declaration forms report
`NEU-AUTH-005`. The bridge does not advertise complete Authoring `/2` discovery.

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
