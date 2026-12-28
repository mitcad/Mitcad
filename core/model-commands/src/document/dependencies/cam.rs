// SPDX-License-Identifier: MIT
//! The CAM in the design's dependencies (mitcad#7223): a setup by its
//! bodies, stock, fixtures, work zero and what its toolpath patterns go
//! along or round, an operation by its picks, its
//! setup and the operations it goes by, a nest by its parts, each also by
//! the parameters in its values. What they use is what the CAM itself
//! lists (`mitcad_model::cam`: `sources`, `parameters`,
//! `earlier::followed_operations`), so no input or value is named here.
//!
//! No path comes back to where it began: nothing of the timeline is made
//! from the CAM, and an operation goes by operations before it, but for a
//! V-Carve Clearance, whose V-Carve goes by none.

use std::collections::BTreeSet;

use super::{DependencyNode, DependencyReason, EdgeState, Edges};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use mitcad_model::DocState;
use mitcad_model::cam::earlier::followed_operations;
use mitcad_model::cam::{CamBody, CamSetup, CamSource, CamUse};

fn reason(used_as: CamUse) -> DependencyReason {
    match used_as {
        CamUse::Machined => DependencyReason::Input,
        CamUse::Fixture => DependencyReason::Fixture,
        CamUse::Stock => DependencyReason::Stock,
        CamUse::WorkZero => DependencyReason::WorkZero,
        CamUse::ToolpathPattern => DependencyReason::ToolpathPattern,
    }
}

struct CamEdges<'a> {
    state: &'a DocState,
    edges: &'a mut Edges,
    feature_node: &'a dyn Fn(FeatureUid) -> DependencyNode,
    occurrence_node: &'a dyn Fn(OccurrenceUid) -> DependencyNode,
}

impl CamEdges<'_> {
    /// From the features and the occurrences whose geometry `child` names.
    fn sources(&mut self, child: &DependencyNode, sources: Vec<CamSource>) {
        for source in sources {
            let placed = (!source.occurrence.is_empty()).then(|| source.occurrence.0.clone());
            for feature in source.features {
                let parent = (self.feature_node)(feature);
                let missing = matches!(parent, DependencyNode::Missing(_));
                let edge = self
                    .edges
                    .add(parent, child.clone(), reason(source.used_as));
                edge.body = edge.body.or(source.body);
                if edge.source.is_none() {
                    edge.source.clone_from(&placed);
                }
                if missing {
                    edge.state = EdgeState::Broken;
                }
            }
            // Moving the occurrence moves what is machined.
            if let Some(last) = source.occurrence.0.last() {
                let parent = (self.occurrence_node)(*last);
                let edge = self
                    .edges
                    .add(parent, child.clone(), DependencyReason::UsedAt);
                if edge.source.is_none() {
                    edge.source = placed;
                }
            }
        }
    }

    /// From the parameters in the values of `child`: a user parameter, or
    /// the feature whose own it is.
    fn parameters(&mut self, child: &DependencyNode, names: BTreeSet<String>) {
        let parameters = &self.state.parameters;
        for name in names {
            let Some(id) = parameters.find(&name) else {
                continue;
            };
            let parent = match parameters.owner(id) {
                Some(owner) => (self.feature_node)(owner),
                None => DependencyNode::Parameter(name.clone()),
            };
            let edge = self
                .edges
                .add(parent, child.clone(), DependencyReason::Parameter);
            if edge.detail.is_none() {
                edge.detail = Some(name);
            }
        }
    }
}

/// What a setup that names no bodies machines: every body as placed (`all`),
/// but its stock and its fixtures. One of those named without an occurrence
/// is at its only placement.
fn every_body(setup: &CamSetup, all: &[Placed]) -> Vec<CamSource> {
    let mut held: Vec<CamBody> = setup.fixtures.clone();
    held.extend(setup.stock.body());
    let is_held = |body: &BodyUid, path: &[OccurrenceUid]| {
        held.iter()
            .any(|h| h.body == *body && (h.occurrence.is_empty() || h.occurrence.0 == path))
    };
    all.iter()
        .filter(|(body, path)| !is_held(body, path))
        .map(|(body, path)| CamSource {
            used_as: CamUse::Machined,
            features: BTreeSet::from([body.feature]),
            body: Some(*body),
            occurrence: OccurrencePath(path.clone()),
        })
        .collect()
}

/// A body and the occurrences it is placed through.
pub(super) type Placed = (BodyUid, Vec<OccurrenceUid>);

/// Adds the edges to and between the nests, the setups and their
/// operations; `all_bodies` gives every body as the design places it, asked
/// for only when a setup machines them all.
pub(super) fn add_edges(
    state: &DocState,
    edges: &mut Edges,
    feature_node: &dyn Fn(FeatureUid) -> DependencyNode,
    occurrence_node: &dyn Fn(OccurrenceUid) -> DependencyNode,
    all_bodies: &dyn Fn() -> Vec<Placed>,
) {
    let cam = &state.cam;
    let takes_all = |setup: &CamSetup| setup.bodies.is_empty() && setup.nest.is_none();
    let all = if cam.setups.iter().any(takes_all) {
        all_bodies()
    } else {
        Vec::new()
    };
    let mut graph = CamEdges {
        state,
        edges,
        feature_node,
        occurrence_node,
    };
    for nest in &cam.nests {
        graph.sources(&DependencyNode::CamNest(nest.id), nest.sources());
    }
    for setup in &cam.setups {
        let node = DependencyNode::CamSetup(setup.id);
        if takes_all(setup) {
            graph.sources(&node, every_body(setup, &all));
        }
        graph.sources(&node, setup.sources());
        graph.parameters(&node, setup.parameters());
        if let Some(sheet) = &setup.nest
            && cam.nest(sheet.nest).is_some()
        {
            let nest = DependencyNode::CamNest(sheet.nest);
            graph.edges.add(nest, node.clone(), DependencyReason::Nest);
        }
        for operation in &setup.operations {
            let child = DependencyNode::CamOperation(operation.id);
            graph.sources(&child, operation.sources());
            graph.parameters(&child, operation.parameters());
            graph
                .edges
                .add(node.clone(), child.clone(), DependencyReason::Setup);
            for followed in followed_operations(cam, setup, operation) {
                let parent = DependencyNode::CamOperation(followed.id);
                graph
                    .edges
                    .add(parent, child.clone(), DependencyReason::Operation);
            }
        }
    }
}

/// Whether the design has the setup, the operation or the nest of a node;
/// true for any other node.
pub(super) fn exists(state: &DocState, node: &DependencyNode) -> bool {
    match node {
        DependencyNode::CamSetup(id) => state.cam.setups.iter().any(|s| s.id == *id),
        DependencyNode::CamOperation(id) => state.cam.find_operation(*id).is_some(),
        DependencyNode::CamNest(id) => state.cam.nest(*id).is_some(),
        _ => true,
    }
}
