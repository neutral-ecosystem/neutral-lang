#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Verify draft matrix projections and UTF-8 mappings using the frozen template oracle."""

import hashlib
import json
from pathlib import Path
import sys

FIXTURES = Path(__file__).resolve().parent
sys.path.insert(0, str(FIXTURES.parents[4] / "portable/conformance/oracles/expressions"))

from authoring_vectors import project
from project_vectors import edited
from verify import require, unique_object


def project_matrix(model):
    """Project the draft's single matrix after the frozen template/application subset."""
    unit, = model["units"]
    *prefix, matrix = unit["declarations"]
    result = project({**model, "units": [{**unit, "declarations": prefix}]})
    templates = {d["id"]: d for d in prefix if d["kind"] == "template"}
    require(set(matrix) == {"id", "kind", "name", "public", "target", "arguments",
                            "axes", "filter", "exclusions"}, "matrix fields")
    require(matrix["kind"] == "matrix" and matrix["target"] in templates, "matrix target")
    template = templates[matrix["target"]]
    require([a["name"] for a in matrix["arguments"]] ==
            [p["name"] for p in template["parameters"]], "argument coverage")
    axes = matrix["axes"]
    require(axes and all(set(axis) == {"id", "name", "values"} for axis in axes), "axis fields")
    binders = {axis["id"]: axis["name"] for axis in axes}
    require(len(binders) == len(set(binders.values())) == len(axes), "duplicate axis")

    def identifiers(node):
        if isinstance(node, dict):
            if "id" in node:
                yield node["id"]
            for value in node.values():
                yield from identifiers(value)
        elif isinstance(node, list):
            for child in node:
                yield from identifiers(child)

    ids = list(identifiers(model))
    require(len(ids) == len(set(ids)), "duplicate model ID")
    output = [result["source_utf8"]]
    mappings = result["mappings"]

    def offset():
        return len("".join(output).encode("utf-8"))

    def end(id, start, role):
        mappings.append({"model_id": id, "source_id": unit["source_id"],
                         "start": start, "end": offset(), "role": role})

    def value(node, scope):
        start = offset()
        kind = node["kind"]
        if kind == "string":
            require(set(node) == {"id", "kind", "value"}, "string fields")
            output.append(json.dumps(node["value"], ensure_ascii=False))
        elif kind == "bound":
            require(set(node) == {"id", "kind", "type", "binder"} and node["binder"] in scope,
                    "bound scope")
            output.append(scope[node["binder"]])
        elif kind == "list":
            require(set(node) == {"id", "kind", "items"}, "list fields")
            output.append("[")
            for index, item in enumerate(node["items"]):
                if index:
                    output.append(", ")
                value(item, scope)
            output.append("]")
        elif kind == "binary":
            require(set(node) == {"id", "kind", "type", "operator", "left", "right"} and
                    node["operator"] == "!=", "comparison fields")
            value(node["left"], scope)
            output.append(" != ")
            value(node["right"], scope)
        else:
            raise ValueError("value outside draft matrix scope")
        end(node["id"], start, "value")

    start = offset()
    if matrix["public"]:
        output.append("public ")
    output.append(f"expand {matrix['name']} = {template['name']}(")
    for index, argument in enumerate(matrix["arguments"]):
        require(set(argument) == {"name", "value"}, "argument fields")
        if index:
            output.append(", ")
        output.append(argument["name"] + ": ")
        value(argument["value"], binders)
    output.append(")\n    for (")
    for index, axis in enumerate(axes):
        if index:
            output.append(", ")
        output.append(axis["name"] + " in ")
        value(axis["values"], {})
    output.append(")")
    if matrix["filter"] is not None:
        output.append("\n    where ")
        value(matrix["filter"], binders)
    if matrix["exclusions"] is not None:
        output.append("\n    exclude [")
        for index, members in enumerate(matrix["exclusions"]):
            require(all(set(m) == {"axis", "value"} for m in members), "exclusion fields")
            require(len(members) == len(binders) and
                    {m["axis"] for m in members} == set(binders), "exclusion axes")
            if index:
                output.append(", ")
            output.append("{ ")
            for member_index, member in enumerate(members):
                if member_index:
                    output.append(", ")
                output.append(binders[member["axis"]] + ": ")
                value(member["value"], {})
            output.append(" }")
        output.append("]")
    end(matrix["id"], start, "declaration")
    output.append("\n")
    return {
        "source_utf8": "".join(output),
        "mappings": sorted(mappings, key=lambda m:
                           (m["source_id"], m["start"], m["end"], m["role"], m["model_id"])),
    }


def main():
    fixture = json.loads((FIXTURES / "authoring-matrix-draft.json").read_text(encoding="utf-8"),
                         object_pairs_hook=unique_object)
    require(fixture["status"] == "draft-for-review", "matrix fixture status")
    for case in fixture["valid"]:
        actual = project_matrix(edited(fixture["model"], case["edits"]))
        expected = case["expected"]
        require(actual == {key: expected[key] for key in actual}, "projection: " + case["id"])
        digest = hashlib.sha256(actual["source_utf8"].encode("utf-8")).hexdigest()
        require(digest == expected["source_sha256"], "projected source digest")
    for case in fixture["invalid"]:
        try:
            project_matrix(edited(fixture["model"], case["edits"]))
        except ValueError as error:
            require(str(error) == case["expected_oracle_rejection"], "matrix rejection")
        else:
            raise ValueError("invalid matrix accepted: " + case["id"])
    print("PASS draft matrix projections, byte mappings and rejections")


if __name__ == "__main__":
    main()
