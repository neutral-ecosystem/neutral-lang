// SPDX-License-Identifier: Apache-2.0

//! Example-only graph interpretation over fixed, digest-pinned fixture data.
//! No production API, ambient input, or backend execution is involved.

use super::{ExpressionBody, J, V, json};
use std::collections::{BTreeMap, BTreeSet};

/// Reads a named member from independently decoded, closed fixture data.
fn field<'a>(value: &'a V, name: &str) -> &'a V {
    let V::Record(fields) = value else {
        panic!("expected record")
    };
    fields
        .iter()
        .find(|(key, _)| key == name)
        .unwrap()
        .1
        .as_ref()
        .unwrap()
}

/// Reads a list from the known example vocabulary.
fn list(value: &V) -> &[V] {
    let V::List(items) = value else {
        panic!("expected list")
    };
    items
}

/// Reads a string from the known example vocabulary.
fn string(value: &V) -> &str {
    let V::String(value) = value else {
        panic!("expected string")
    };
    value
}

/// Reads a logical reference without dereferencing source or acquiring resources.
fn reference(value: &V) -> &str {
    let V::Reference(owner) = value else {
        panic!("expected reference")
    };
    owner.declaration_name()
}

/// Reads a closed variant used only by the example consumer.
fn variant(value: &V) -> (&str, &V) {
    let V::Variant { tag, payload } = value else {
        panic!("expected variant")
    };
    (tag, payload)
}

/// A fixture-only dependency graph; never execution or core-owned scheduling policy.
type Edges<'a> = BTreeMap<&'a str, Vec<&'a str>>;

/// Derives a canonical topological validation order or the first remaining cycle.
fn order<'a>(edges: &Edges<'a>) -> Result<Vec<&'a str>, Vec<&'a str>> {
    let mut pending = edges.clone();
    let mut ordered = Vec::new();
    while let Some((&name, _)) = pending.iter().find(|(_, needs)| needs.is_empty()) {
        pending.remove(name);
        ordered.push(name);
        for needs in pending.values_mut() {
            needs.retain(|target| *target != name);
        }
    }
    if pending.is_empty() {
        return Ok(ordered);
    }
    // The closed, small fixture graph can enumerate simple paths in sorted order.
    for &name in pending.keys() {
        if let Some(cycle) = cycle_from(&pending, name, &mut vec![name]) {
            return Err(cycle);
        }
    }
    panic!("remaining graph must contain a cycle")
}

/// Finds a simple cycle returning to its canonical starting symbol.
fn cycle_from<'a>(
    edges: &Edges<'a>,
    start: &'a str,
    path: &mut Vec<&'a str>,
) -> Option<Vec<&'a str>> {
    let mut targets = edges[path.last().unwrap()].clone();
    targets.sort_unstable();
    for target in targets {
        if target == start {
            let mut cycle = path.clone();
            cycle.push(start);
            return Some(cycle);
        }
        if target > start && !path.contains(&target) {
            path.push(target);
            if let Some(cycle) = cycle_from(edges, start, path) {
                return Some(cycle);
            }
            path.pop();
        }
    }
    None
}

/// Test protocol result: classification plus independently observed facts, not an artifact receipt.
pub(super) type GraphResult = Result<J, GraphFailure>;

/// Observed consumer classification and optional independently derived failure facts.
pub(super) struct GraphFailure {
    pub(super) status: &'static str,
    pub(super) code: &'static str,
    pub(super) facts: J,
    pub(super) site: Option<(String, J)>,
}

/// Builds an ordinary rejected fixture result, without claiming a source location.
pub(super) fn rejected(code: &'static str) -> GraphFailure {
    GraphFailure {
        status: "rejected",
        code,
        facts: json!({}),
        site: None,
    }
}

/// Retains a typed diagnostic path independently of any source span.
impl GraphFailure {
    /// Attaches the checked public owner and member path.
    fn at(mut self, owner: &str, path: J) -> Self {
        self.site = Some((owner.to_owned(), path));
        self
    }
}

/// Constructs a field path segment for the frozen example report projection.
fn field_segment(name: &str) -> J {
    json!({"kind":"field","name":name})
}

/// Constructs an original zero-based list segment.
fn index_segment(index: usize) -> J {
    json!({"kind":"index","index":index})
}

/// Identifies an input value occurrence.
fn input_path(index: usize) -> Vec<J> {
    vec![
        field_segment("inputs"),
        index_segment(index),
        field_segment("value"),
    ]
}

/// Retains the canonical cycle as example-owned validation data.
fn cyclic(kind: &str, cycle: &[&str], ops: &BTreeMap<&str, &V>) -> GraphFailure {
    let owner = cycle[cycle.len() - 2];
    let target = cycle[0];
    let op = ops[owner];
    let path = if kind == "prerequisite" {
        let index = list(field(op, "needs"))
            .iter()
            .position(|v| reference(v) == target)
            .unwrap();
        json!([field_segment("needs"), index_segment(index)])
    } else if let Some(index) = list(field(op, "inputs")).iter().position(|input| {
        let (tag, payload) = variant(field(input, "value"));
        tag == "output" && reference(field(payload, "producer")) == target
    }) {
        json!(input_path(index))
    } else {
        json!([field_segment("when"), field_segment("output")])
    };
    GraphFailure {
        facts: json!({"cycle_kind":kind,"cycle":cycle}),
        ..rejected("EXC-001").at(owner, path)
    }
}

/// Independently collected example structural facts before demand checks.
struct GraphStructure<'a> {
    prerequisites: Edges<'a>,
    outputs: Edges<'a>,
    resources: BTreeSet<&'a str>,
    map_entries: Vec<[&'a str; 2]>,
    output_count: usize,
}

/// Validates closed map/input names and all output members, even disabled ones.
fn structure<'a>(ops: &BTreeMap<&'a str, &'a V>) -> Result<GraphStructure<'a>, GraphFailure> {
    let mut prerequisites = Edges::new();
    let mut outputs = Edges::new();
    let mut resources = BTreeSet::new();
    let mut map_entries = Vec::new();
    let mut output_count = 0;
    for (&name, &op) in ops {
        let mut keys = BTreeSet::new();
        for (index, argument) in list(field(op, "arguments")).iter().enumerate() {
            let key = string(field(argument, "key"));
            if !keys.insert(key) {
                return Err(rejected("EXC-005").at(
                    name,
                    json!([
                        field_segment("arguments"),
                        index_segment(index),
                        field_segment("key")
                    ]),
                ));
            }
            map_entries.push([key, string(field(argument, "value"))]);
        }
        resources.extend(list(field(op, "resources")).iter().map(reference));
        let needs: Vec<_> = list(field(op, "needs")).iter().map(reference).collect();
        prerequisites.insert(name, needs);
        let mut connected = Vec::new();
        let mut input_names = BTreeSet::new();
        for (index, input) in list(field(op, "inputs")).iter().enumerate() {
            if !input_names.insert(string(field(input, "name"))) {
                return Err(rejected("EXC-005").at(
                    name,
                    json!([
                        field_segment("inputs"),
                        index_segment(index),
                        field_segment("name")
                    ]),
                ));
            }
            let (tag, payload) = variant(field(input, "value"));
            if tag == "output" {
                if string(field(payload, "member")) != "value" {
                    let mut path = input_path(index);
                    path.push(field_segment("member"));
                    return Err(rejected("EXC-003").at(name, json!(path)));
                }
                connected.push(reference(field(payload, "producer")));
            }
        }
        let (tag, payload) = variant(field(op, "when"));
        if tag == "equals" {
            let output = field(payload, "output");
            if string(field(output, "member")) != "value" {
                return Err(rejected("EXC-003").at(
                    name,
                    json!([
                        field_segment("when"),
                        field_segment("output"),
                        field_segment("member")
                    ]),
                ));
            }
            connected.push(reference(field(output, "producer")));
        }
        output_count += connected.len();
        outputs.insert(name, connected);
    }
    Ok(GraphStructure {
        prerequisites,
        outputs,
        resources,
        map_entries,
        output_count,
    })
}

/// Checks guard and input availability without executing operations or acquiring handles.
fn binding_facts(
    ops: &BTreeMap<&str, &V>,
    topological_order: &[&str],
    outputs: &mut Edges<'_>,
    request: &J,
) -> GraphResult {
    let mut handles = Vec::new();
    let bindings = &request["bindings"];
    let mut skipped = BTreeSet::new();
    let mut undemanded = Vec::new();
    let mut facts = json!({});
    for &name in topological_order {
        let op = ops[name];
        let (tag, payload) = variant(field(op, "when"));
        let enabled = if tag == "literal" {
            *payload == V::Bool(true)
        } else {
            assert_eq!(tag, "equals");
            let output = field(payload, "output");
            let producer = reference(field(output, "producer"));
            let Some(actual) = bindings["outputs"][producer]["value"].as_str() else {
                return Err(rejected("EXC-002").at(
                    name,
                    json!([field_segment("when"), field_segment("output")]),
                ));
            };
            if skipped.contains(producer) {
                return Err(rejected("EXC-002").at(
                    name,
                    json!([field_segment("when"), field_segment("output")]),
                ));
            }
            let enabled = actual == string(field(payload, "value"));
            facts["left_enabled"] = json!(enabled);
            facts["guard_output"] = json!([producer, "value"]);
            facts["guard_value"] = json!(actual);
            enabled
        };
        if !enabled {
            skipped.insert(name);
            for input in list(field(op, "inputs")) {
                let (tag, payload) = variant(field(input, "value"));
                if tag == "output" {
                    undemanded.push([reference(field(payload, "producer")), "value"]);
                }
            }
            outputs.get_mut(name).unwrap().clear();
        }
    }
    order(outputs).map_err(|cycle| cyclic("demanded-output", &cycle, ops))?;
    for &name in topological_order {
        if skipped.contains(name) {
            continue;
        }
        for (index, input) in list(field(ops[name], "inputs")).iter().enumerate() {
            let (tag, payload) = variant(field(input, "value"));
            match tag {
                "output" => {
                    let target = reference(field(payload, "producer"));
                    if skipped.contains(target)
                        || bindings["outputs"][target]["value"].as_str().is_none()
                    {
                        return Err(rejected("EXC-002").at(name, json!(input_path(index))));
                    }
                }
                "input" => {
                    if bindings["inputs"][string(payload)].as_str().is_none() {
                        return Err(rejected("EXC-002").at(name, json!(input_path(index))));
                    }
                }
                "handle" => {
                    let scope = string(field(payload, "scope"));
                    let handle_name = string(field(payload, "name"));
                    if !bindings["handles"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|handle| {
                            handle["scope"] == scope
                                && handle["name"] == handle_name
                                && handle["state"] == "available"
                        })
                    {
                        return Err(rejected("EXC-002").at(name, json!(input_path(index))));
                    }
                    handles.push([scope, handle_name]);
                }
                "literal" => {}
                other => panic!("unknown fixture tag: {other}"),
            }
        }
    }
    facts["skipped"] = json!(
        topological_order
            .iter()
            .copied()
            .filter(|name| skipped.contains(name))
            .collect::<Vec<_>>()
    );
    facts["undemanded_outputs"] = json!(undemanded);
    facts["symbolic_handles"] = json!(handles);
    facts["credentials_resolved"] = json!(false);
    Ok(facts)
}

/// Derives example-specific policy only from the public typed view and explicit fixture request.
pub(super) fn inspect_graph(
    view: &neutral_reader::expression::ExpressionView,
    request: &J,
) -> GraphResult {
    let mut values = BTreeMap::new();
    for d in view.declarations() {
        if let Some(ExpressionBody::Value(value)) = &d.body {
            values.insert(d.identity.declaration_name(), value);
        }
    }
    let entry = request["entry"][2].as_str().unwrap();
    let graph = values[entry];
    let names: Vec<_> = list(field(graph, "operations"))
        .iter()
        .map(reference)
        .collect();
    let entries: Vec<_> = list(field(graph, "entries"))
        .iter()
        .map(reference)
        .collect();
    let ops: BTreeMap<_, _> = names.iter().map(|&name| (name, values[name])).collect();
    let GraphStructure {
        prerequisites,
        mut outputs,
        resources,
        map_entries,
        output_count,
    } = structure(&ops)?;
    let reject = |code| Err(rejected(code));
    let mut prerequisite_list = Vec::new();
    // Preserve the graph's declared order for the literal edge list, not traversal order.
    for &name in &names {
        prerequisite_list.extend(prerequisites[name].iter().map(|&target| [name, target]));
    }
    for (key, count) in [
        ("operations", ops.len()),
        ("prerequisites", prerequisite_list.len()),
        ("outputs", output_count),
        ("entries", entries.len()),
        ("map_entries", map_entries.len()),
    ] {
        if count as u64 > request["controls"][key].as_u64().unwrap() {
            return reject("EXC-007");
        }
    }
    let topological_order =
        order(&prerequisites).map_err(|cycle| cyclic("prerequisite", &cycle, &ops))?;
    if request["alternative"].is_object() && request["alternative"]["approved"] != true {
        return reject("EXC-009");
    }
    for (&name, &op) in &ops {
        let kind = string(field(op, "kind"));
        if !request["target"]["supported"]
            .as_array()
            .unwrap()
            .contains(&json!(kind))
        {
            return if request["target"]["alternatives"]
                .as_array()
                .unwrap()
                .is_empty()
            {
                Err(rejected("EXC-004").at(name, json!([field_segment("kind")])))
            } else {
                Err(GraphFailure {
                    status: "alternative-required",
                    code: "EXC-004",
                    facts: json!({"alternative":request["target"]["alternatives"][0]["id"],"automatic_selection":false}),
                    site: None,
                }.at(name,json!([field_segment("kind")])))
            };
        }
    }
    let mut facts = binding_facts(&ops, &topological_order, &mut outputs, request)?;
    facts["operations"] = json!(ops.len());
    facts["prerequisites"] = json!(prerequisite_list);
    facts["output_connections"] = json!(output_count);
    facts["resources"] = json!(resources);
    facts["entries"] = json!(entries);
    facts["topological_order"] = json!(topological_order);
    facts["map_entries"] = json!(map_entries);
    facts["duplicate_policy"] = json!("reject");
    if request["alternative"].is_object() {
        facts["alternative"] = request["alternative"]["id"].clone();
        facts["revalidated"] = json!(true);
    }
    Ok(facts)
}
