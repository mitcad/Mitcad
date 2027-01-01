// SPDX-License-Identifier: MIT
//! The `dependencies` query (mitcad#5752, GitHub mitcad/Mitcad#1809): what
//! a design object is made from and what is made from it, followed both
//! ways as expandable paths, and what an edit or a deletion of it may
//! affect. Read-only: no undo step, no recompute, no file read
//! (`core/model-commands/src/document/dependencies.rs`).

use mitcad_model_commands::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::cam::{CamSource, CamState};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::TopoName;
use mitcad_model_commands::{
    DependencyBranch, DependencyChange, DependencyDirection, DependencyEdge, DependencyGeometry,
    DependencyImpact, DependencyNode, DependencyTarget, NamedGeometry, TrialOutcome, UsedGeometry,
    dependency_tree,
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
    /// A CAM setup or an operation, by its id (mitcad#7223).
    #[serde(default)]
    cam_setup: Option<u32>,
    #[serde(default)]
    cam_operation: Option<u32>,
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
        of.cam_setup.is_some(),
        of.cam_operation.is_some(),
    ]
    .iter()
    .filter(|g| **g)
    .count();
    if given > 1 || (given == 1 && of.component.is_some() && of.origin.is_none()) {
        return Err(ApiError(
            "dependencies of one object at a time: give one of feature, body, parameter, \
             component, occurrence, origin, node, cam_setup or cam_operation"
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
    if let Some(id) = of.cam_setup {
        return Ok(DependencyTarget::Node(DependencyNode::CamSetup(id)));
    }
    if let Some(id) = of.cam_operation {
        return Ok(DependencyTarget::Node(DependencyNode::CamOperation(id)));
    }
    if let Some(component) = of.component {
        return Ok(DependencyTarget::Component(component));
    }
    Err(ApiError(
        "dependencies of what: give feature, body, parameter, component, occurrence, origin, \
         node, cam_setup or cam_operation"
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
            let placements = doc.live_assembly().paths_to(component).len();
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
        DependencyNode::CamSetup(_)
        | DependencyNode::CamOperation(_)
        | DependencyNode::CamNest(_) => cam_node_json(&doc.state().cam, node, &mut value),
    }
    value
}

/// A piece of geometry a dependency uses (mitcad#7005): what it is, by its
/// names, and the occurrence path from the root it was picked at.
fn geometry_json(used: &UsedGeometry) -> Value {
    let mut value = match &used.geometry {
        NamedGeometry::Element { name, body } => {
            let kind = match name {
                TopoName::Face(_) => "face",
                TopoName::Edge(_) => "edge",
                TopoName::Vertex(_) => "vertex",
            };
            let mut value = json!({"kind": kind, "name": name.to_string()});
            if let Some(body) = body {
                value["body"] = json!(body);
            }
            value
        }
        NamedGeometry::FreeEdges {
            body,
            opening,
            faces,
            at,
        } => {
            let mut value = json!({"kind": "free_edges"});
            if let Some(body) = body {
                value["body"] = json!(body);
            }
            if let Some(opening) = opening {
                value["opening"] = json!(opening);
            }
            if !faces.is_empty() {
                value["faces"] = json!(faces);
            }
            if let Some(at) = at {
                value["at"] = json!(at);
            }
            value
        }
        NamedGeometry::SketchCurve { sketch, name } => {
            json!({"kind": "sketch_curve", "sketch": sketch, "name": name})
        }
        NamedGeometry::SketchPoint { sketch, name } => {
            json!({"kind": "sketch_point", "sketch": sketch, "name": name})
        }
        NamedGeometry::Datum(feature) => json!({"kind": "datum", "feature": feature}),
        NamedGeometry::Mount { feature, name } => {
            json!({"kind": "mount", "feature": feature, "name": name})
        }
    };
    if let Some(source) = &used.source {
        value["source"] = json!(path_text(source));
    }
    value
}

/// The edges a tree's branches were reached through.
fn branch_edges(branches: &[DependencyBranch], out: &mut BTreeSet<usize>) {
    for branch in branches {
        out.insert(branch.edge);
        branch_edges(&branch.branches, out);
    }
}

/// What an answer says of a setup, an operation or a nest (mitcad#7223).
fn cam_node_json(cam: &CamState, node: &DependencyNode, value: &mut Value) {
    match node {
        DependencyNode::CamSetup(id) => {
            value["id"] = json!(id);
            if let Some(setup) = cam.setups.iter().find(|s| s.id == *id) {
                value["name"] = json!(setup.name);
            }
        }
        DependencyNode::CamOperation(id) => {
            value["id"] = json!(id);
            if let Some((setup, operation)) = cam.find_operation(*id) {
                let setup = &cam.setups[setup];
                let operation = &setup.operations[operation];
                value["name"] = json!(operation.name);
                value["type"] = json!(operation.kind.id());
                value["setup"] = json!(setup.id);
                value["setup_name"] = json!(setup.name);
                if operation.suppressed {
                    value["suppressed"] = json!(true);
                }
            }
        }
        DependencyNode::CamNest(id) => {
            value["id"] = json!(id);
            if let Some(nest) = cam.nest(*id) {
                value["name"] = json!(nest.name);
            }
        }
        _ => {}
    }
}

fn branch_json<K: Kernel>(
    doc: &Document<K>,
    branch: &DependencyBranch,
    edges: &[DependencyEdge],
    geometry: &BTreeMap<usize, DependencyGeometry>,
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
    // What of the parent the child names, and the child (mitcad#7005).
    if let Some(used) = geometry.get(&branch.edge) {
        value["geometry"] = used.items.iter().map(geometry_json).collect();
        value["used_by"] = json!(used.feature);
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
            .map(|b| branch_json(doc, b, edges, geometry, nodes))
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
        let mut reached = BTreeSet::new();
        branch_edges(&tree, &mut reached);
        let geometry = doc.dependency_geometry(&edges, &reached);
        answer[key] = Value::Array(
            tree.iter()
                .map(|b| branch_json(doc, b, &edges, &geometry, &mut nodes))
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

/// The CAM setups, operations and nests that use the feature or one that
/// goes with it when it is deleted (the `dependents` query), in the
/// design's order: they stay, without what they used (mitcad#7223).
pub(super) fn cam_users_json<K: Kernel>(
    doc: &Document<K>,
    uid: FeatureUid,
) -> Result<Vec<Value>, ApiError> {
    let cam = &doc.state().cam;
    if cam.setups.is_empty() && cam.nests.is_empty() {
        return Ok(Vec::new());
    }
    let mut gone: BTreeSet<FeatureUid> = doc.feature_dependents(uid)?.into_iter().collect();
    gone.insert(uid);
    Ok(cam_users_of(doc, &gone))
}

/// The CAM setups, operations and nests that use a feature of `gone`, in
/// the design's order, each once.
pub(super) fn cam_users_of<K: Kernel>(
    doc: &Document<K>,
    gone: &BTreeSet<FeatureUid>,
) -> Vec<Value> {
    let cam = &doc.state().cam;
    let uses = |sources: Vec<CamSource>| sources.iter().any(|s| !s.features.is_disjoint(gone));
    let mut users = Vec::new();
    for nest in cam.nests.iter().filter(|n| uses(n.sources())) {
        users.push(json!({"cam_nest": nest.id, "name": nest.name}));
    }
    for setup in &cam.setups {
        if uses(setup.sources()) {
            users.push(json!({"cam_setup": setup.id, "name": setup.name}));
        }
        for operation in setup.operations.iter().filter(|o| uses(o.sources())) {
            users.push(json!({
                "cam_operation": operation.id,
                "name": operation.name,
                "setup": setup.id,
                "setup_name": setup.name,
            }));
        }
    }
    users
}
