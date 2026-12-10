<!-- SPDX-License-Identifier: Apache-2.0 -->

# Draft matrix model for Authoring /2

The [Authoring /2 contract](../portable/specs/contracts/EXPRESSION-PROFILE.md#authoring-2)
defines template declarations and `instantiate` nodes. This proposal supplies the
matrix declaration shape and its link to expansion lineage for review before
fixture registration.

## Editable declaration

| Object | Proposed exact fields |
| --- | --- |
| Matrix declaration | `id`, `kind: "matrix"`, `name`, `public`, `target`, `arguments`, `axes`, `filter`, `exclusions` |
| Axis | `id`, `name`, `values` |
| Named argument | `name`, `value` |
| Exclusion member | `axis`, `value` |

- `name` is the authored expansion prefix. `target` is the visible template's
  declaration ID. Arguments are the explicitly supplied named expressions in
  template parameter order. The compiler checks argument coverage, types and parameter
  phases. Omitted arguments are represented by their absence from the array.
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

## First round-trip fixture

Use the source in
[`integration_formatted_templates_and_matrices_retain_expansion_lineage`](../crates/neutral-test-suite/tests/expression_pipeline/source_qualification.rs).
It contains a template, a direct application with a multibyte argument, and a
matrix with both a filter and an exclusion. The expected generated result is
`choices__1 = "keep"` with original axis position `[1]`. The direct application
produces `direct = "café"` with an empty axis path.

The authoring fixture should compare the exact projected bytes and model spans,
then verify the compiled result and lineage through the independent reader. A
second open and projection should reproduce the same canonical source and
logical identity. Add negative cases for an out-of-scope axis, an exclusion
missing an axis, and a stale source revision. The formatter integration test
covers source and compiler lineage through wire decoding. The editable-model
comparison requires the authoring bridge.
