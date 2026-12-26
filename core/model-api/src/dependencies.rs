// SPDX-License-Identifier: MIT
//! The `dependencies` query (mitcad#5752, GitHub mitcad/Mitcad#1809): what
//! a design object is made from and what is made from it, followed both
//! ways as expandable paths, and what an edit or a deletion of it may
//! affect. Read-only: no undo step, no recompute, no file read
//! (`core/model-commands/src/document/dependencies.rs`).

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model_commands::{
    DependencyBranch, DependencyChange, DependencyDirection, DependencyEdge, DependencyImpact,
    DependencyNode, DependencyTarget, TrialOutcome, dependency_tree,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// The branches a tree lists at most by default.
const LIMIT: usize = 500;

/// The object whose dependencies are listed: exactly one of its fields.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DependencyOf {
    #[serde(default)]
    feature: Option<FeatureUid>,
    #[serde(default)]
    body: Option<BodyUid>,
    #[serde(default)]
    parameter: Option<String>,
    /// A component's definition (with `origin`: the component of the
    /// origin plane).
    #[serde(default)]
    component: Option<ComponentUid>,
    /// An occurrence's path from the root (`O1/O3`, or its names).
    #[serde(default)]
    occurrence: Option<String>,
    /// An origin plane: `xy`, `xz` or `yz`.
    #[serde(default)]
    origin: Option<String>,
    /// A node's key from an earlier answer.
    #[serde(default)]
    node: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DependenciesQuery {
    of: DependencyOf,
    /// `both` (the default), `parents` or `children`.
    #[serde(default)]
    direction: Option<String>,
    /// `edit` or `delete`: what that change of it may affect.
    #[serde(default)]
    impact: Option<String>,
    /// The branches each tree lists at most.
    #[serde(default)]
    limit: Option<usize>,
}

fn path_text(path: &[OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

fn target<K: Kernel>(doc: &Document<K>, of: &DependencyOf) -> Result<DependencyTarget, ApiError> {
    let given = [
        of.feature.is_some(),
        of.body.is_some(),
        of.parameter.is_some(),
        of.occurrence.is_some(),
        of.origin.is_some(),
        of.node.is_some(),
    ]
    .iter()
    .filter(|g| **g)
    .count();
    if given > 1 || (given == 1 && of.component.is_some() && of.origin.is_none()) {
        return Err(ApiError(
            "dependencies of one object at a time: give one of feature, body, parameter, \
             component, occurrence, origin or node"
                .to_owned(),
        ));
    }
    if let Some(uid) = of.feature {
        return Ok(DependencyTarget::Feature(uid));
    }
    if let Some(body) = of.body {
        return Ok(DependencyTarget::Body(body));
    }
    if let Some(name) = &of.parameter {
        return Ok(DependencyTarget::Parameter(name.clone()));
    }
    if let Some(text) = &of.occurrence {
        let path = doc
            .assembly()
            .find_path(text)
            .filter(|p| !p.is_empty())
            .ok_or_else(|| ApiError(format!("no occurrence {text}")))?;
        return Ok(DependencyTarget::Occurrence(path));
    }
    if let Some(plane) = &of.origin {
        let plane = match plane.trim().to_ascii_lowercase().as_str() {
            "xy" => "xy",
            "xz" => "xz",
            "yz" => "yz",
            _ => return Err(ApiError(format!("no origin plane {plane}: xy, xz or yz"))),
        };
        return Ok(DependencyTarget::Origin(
            of.component.unwrap_or(ComponentUid::ROOT),
            plane,
        ));
    }
    if let Some(key) = &of.node {
        let node = DependencyNode::from_key(key)
            .ok_or_else(|| ApiError(format!("no dependency node {key}")))?;
        return Ok(DependencyTarget::Node(node));
    }
    if let Some(component) = of.component {
        return Ok(DependencyTarget::Component(component));
    }
    Err(ApiError(
        "dependencies of what: give feature, body, parameter, component, occurrence, origin or \
         node"
            .to_owned(),
    ))
}

/// What an answer says of a node, for the rows that show it.
fn node_json<K: Kernel>(doc: &Document<K>, node: &DependencyNode) -> Value {
    let assembly = doc.assembly();
    let component_fields = |value: &mut Value, component: ComponentUid| {
        value["component"] = json!(component);
        if !component.is_root() {
            value["component_name"] = json!(assembly.name(component));
            // A shared definition: every placement of it takes a change.
            let placements = assembly.paths_to(component).len();
            if placements > 1 {
                value["placements"] = json!(placements);
            }
        }
    };
    let mut value = json!({"kind": node.kind()});
    match node {
        DependencyNode::Feature(uid) => {
            value["uid"] = json!(uid);
            if let Some(entry) = doc.feature(*uid) {
                value["name"] = json!(entry.name);
                value["type"] = json!(entry.def.type_name());
                component_fields(&mut value, entry.component);
                if entry.suppressed {
                    value["suppressed"] = json!(true);
                }
            }
            if let Some(status) = doc.status(*uid) {
                value["status"] = json!(status.as_str());
                if let FeatureStatus::Failed(error) = status {
                    value["message"] = json!(error.message);
                }
            }
        }
        DependencyNode::Parameter(name) => {
            value["name"] = json!(name);
            let parameters = &doc.state().parameters;
            if let Some(parameter) = parameters.find(name).and_then(|id| parameters.get(id)) {
                value["expression"] = json!(parameter.expression());
            }
        }
        DependencyNode::Component(uid) => {
            value["uid"] = json!(uid);
            value["name"] = json!(if uid.is_root() {
                assembly.root_name.clone()
            } else {
                assembly.name(*uid)
            });
            component_fields(&mut value, *uid);
            if assembly.component(*uid).is_some_and(|c| c.link.is_some()) {
                value["linked"] = json!(true);
            }
        }
        DependencyNode::Occurrence(uid) => {
            value["uid"] = json!(uid);
            value["name"] = json!(assembly.occurrence_name(*uid));
            if let Some(occurrence) = assembly.occurrence(*uid) {
                component_fields(&mut value, occurrence.component);
                // Its first path from the root, for the view's highlight
                // and the Browser's row.
                let mut path = if occurrence.parent.is_root() {
                    Vec::new()
                } else {
                    assembly
                        .paths_to(occurrence.parent)
                        .into_iter()
                        .next()
                        .unwrap_or_default()
                };
                path.push(*uid);
                value["path"] = json!(path_text(&path));
            }
        }
        DependencyNode::Origin(component, plane) => {
            value["plane"] = json!(plane);
            component_fields(&mut value, *component);
        }
        DependencyNode::Link(component) => {
            value["external"] = json!(true);
            value["name"] = json!(assembly.name(*component));
            component_fields(&mut value, *component);
            if let Some(def) = assembly.component(*component) {
                if let Some(link) = &def.link {
                    value["file"] = json!(link.path);
                }
                if def.missing_file.is_some() {
                    value["broken"] = json!(true);
                }
            }
        }
        DependencyNode::Assembly(file) => {
            value["external"] = json!(true);
            value["file"] = json!(file);
        }
        DependencyNode::Missing(uid) => {
            value["uid"] = json!(uid);
            value["broken"] = json!(true);
        }
    }
    value
}

fn branch_json<K: Kernel>(
    doc: &Document<K>,
    branch: &DependencyBranch,
    edges: &[DependencyEdge],
    nodes: &mut Vec<DependencyNode>,
) -> Value {
    let edge = &edges[branch.edge];
    if !nodes.contains(&branch.node) {
        nodes.push(branch.node.clone());
    }
    let mut value = json!({
        "node": branch.node.key(),
        "reason": edge.reason.as_str(),
        "state": edge.state.as_str(),
    });
    if let Some(detail) = &edge.detail {
        value["detail"] = json!(detail);
    }
    if let Some(body) = edge.body {
        value["body"] = json!(body);
    }
    // The placements by their names too, for the rows.
    let assembly = doc.assembly();
    if let Some(source) = &edge.source {
        value["source"] = json!(path_text(source));
        value["source_name"] = json!(assembly.path_name(source));
    }
    if let Some(target) = &edge.target {
        value["target"] = json!(path_text(target));
        value["target_name"] = json!(assembly.path_name(target));
    }
    if branch.cycle {
        value["cycle"] = json!(true);
    }
    if branch.repeat {
        value["repeat"] = json!(true);
    }
    value["branches"] = Value::Array(
        branch
            .branches
            .iter()
            .map(|b| branch_json(doc, b, edges, nodes))
            .collect(),
    );
    value
}

fn impact_json<K: Kernel>(
    doc: &Document<K>,
    impact: &DependencyImpact,
    change: &str,
    nodes: &mut Vec<DependencyNode>,
) -> Value {
    let items: Vec<Value> = impact
        .items
        .iter()
        .map(|item| {
            for node in item.via.iter().chain([&item.node]) {
                if !nodes.contains(node) {
                    nodes.push(node.clone());
                }
            }
            let mut value = json!({
                "node": item.node.key(),
                "depth": item.depth,
                "via": item.via.iter().map(DependencyNode::key).collect::<Vec<_>>(),
                "loses_input": item.loses_input,
                "failing_now": item.failing_now,
                "trial": item.trial.as_str(),
            });
            if let TrialOutcome::NewError(message) = &item.trial {
                value["message"] = json!(message);
            }
            value
        })
        .collect();
    let assembly = doc.assembly();
    let components: Vec<Value> = impact
        .components
        .iter()
        .map(|c| {
            let name = if c.is_root() {
                assembly.root_name.clone()
            } else {
                assembly.name(*c)
            };
            json!({"uid": c, "name": name})
        })
        .collect();
    json!({
        "change": change,
        "tried": impact.tried,
        "items": items,
        "components": components,
    })
}

/// The answer (see the API reference, "Dependencies of a design object").
pub(super) fn dependencies_json<K: Kernel>(
    doc: &Document<K>,
    query: &DependenciesQuery,
) -> Result<Value, ApiError> {
    let (parents, children) = match query.direction.as_deref().unwrap_or("both") {
        "both" => (true, true),
        "parents" => (true, false),
        "children" => (false, true),
        other => {
            return Err(ApiError(format!(
                "direction {other}: both, parents or children"
            )));
        }
    };
    let change = match query.impact.as_deref() {
        None => None,
        Some("edit") => Some(DependencyChange::Edit),
        Some("delete") => Some(DependencyChange::Delete),
        Some(other) => return Err(ApiError(format!("impact {other}: edit or delete"))),
    };
    let target = target(doc, &query.of)?;
    let start = doc
        .dependency_start(&target)
        .map_err(|e| ApiError(e.to_string()))?;
    let edges = doc.dependency_edges();
    let limit = query.limit.unwrap_or(LIMIT).max(1);
    let mut nodes: Vec<DependencyNode> = start.nodes.iter().cloned().collect();
    let mut truncated = false;
    let mut answer = json!({
        "of": start.nodes.iter().map(DependencyNode::key).collect::<Vec<_>>(),
        "placement": start.placement.as_deref().map(path_text),
    });
    for (wanted, direction, key) in [
        (parents, DependencyDirection::Parents, "parents"),
        (children, DependencyDirection::Children, "children"),
    ] {
        if !wanted {
            continue;
        }
        let (tree, cut) = dependency_tree(&edges, &start, direction, limit);
        truncated |= cut;
        answer[key] = Value::Array(
            tree.iter()
                .map(|b| branch_json(doc, b, &edges, &mut nodes))
                .collect(),
        );
    }
    answer["truncated"] = json!(truncated);
    if let (Some(change), Some(text)) = (change, query.impact.as_deref()) {
        let impact = doc.dependency_impact(&edges, &start, change);
        answer["impact"] = impact_json(doc, &impact, text, &mut nodes);
    }
    let mut described: BTreeMap<String, Value> = BTreeMap::new();
    for node in &nodes {
        described.insert(node.key(), node_json(doc, node));
    }
    answer["nodes"] = Value::Object(described.into_iter().collect::<Map<String, Value>>());
    Ok(answer)
}
