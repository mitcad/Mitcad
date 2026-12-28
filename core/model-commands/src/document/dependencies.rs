// SPDX-License-Identifier: MIT
//! Dependencies of a design object (mitcad#5752, GitHub mitcad/Mitcad#1809):
//! what a feature, a sketch, a body, a parameter, a component, an
//! occurrence or an origin plane is made from (its parents) and what is
//! made from it (its children), each with why, followed both ways.
//!
//! The design's dependencies are a graph of direct edges, each from a
//! parent to a child with its reason ([`DependencyReason`]): a feature's
//! inputs as its definition names them (a sketch's plane and projections,
//! a feature's profiles, path and other inputs), the geometry of another
//! component it uses at one occurrence (with that occurrence and the one
//! its own component is seen at, as the Browser's chain markers name them,
//! `geometry_links.rs`), parameters and their formulas, the earlier
//! features an active cut scope reaches, the occurrences a positioning
//! feature places and a pattern makes, a component's placements, the file
//! a linked component is read from and, while a design is edited in place,
//! the assembly around it, and the CAM's setups, operations and nests by
//! what they pick and use (`dependencies/cam.rs`). An edge whose parent the
//! design no longer has leads from a missing node, an edge of a projection
//! whose source is gone is `lost`; the nodes say whether a feature fails
//! now.
//!
//! [`dependency_tree`] follows the edges from a selection up (parents) or
//! down (children) as expandable paths: a node already on the path from
//! the selection is a cycle and is not followed again; a node reached
//! before by another path (a shared input) is a repeat, listed with its
//! own branches only where it was first reached. [`Document::dependency_impact`]
//! lists what a change of the selection may affect, read-only: an edit's
//! or a deletion's paths, apart from failures there are now and from what
//! a held preview of the edit evaluated. A path is no result: what the
//! preview left rolled back is `unevaluated`, never `ok`.
//!
//! Nothing here changes the design: no undo step, no recompute, and no
//! file is read (a linked file is as the design last read it; one an
//! importer did not find is broken).

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::components::{followed_link, normalized};
use super::{Document, ModelError, invalid};
use crate::features::{FeatureDef, FeatureEntry, SketchPlane};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::recompute::FeatureStatus;
use crate::sketch::ProjectionSource;

mod cam;

/// One object of the dependency graph.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DependencyNode {
    /// A feature, a sketch or construction geometry of the timeline.
    Feature(FeatureUid),
    /// A user parameter (a feature's own parameters are its feature's).
    Parameter(String),
    /// A component's definition, shared by all its placements.
    Component(ComponentUid),
    /// One occurrence (a placement) of a component.
    Occurrence(OccurrenceUid),
    /// An origin plane of a component: `xy`, `xz` or `yz`.
    Origin(ComponentUid, &'static str),
    /// The file a linked component is read from.
    Link(ComponentUid),
    /// The assembly around the design edited in place, by its file's name
    /// as the design records it.
    Assembly(String),
    /// A feature a reference names that the design no longer has.
    Missing(FeatureUid),
    /// A CAM setup, an operation of one and a nest of parts on sheets, by
    /// their ids (mitcad#7223).
    CamSetup(u32),
    CamOperation(u32),
    CamNest(u32),
}

impl DependencyNode {
    /// The node's key in the query's answer: `feature:F3`,
    /// `parameter:width`, `component:C1`, `occurrence:O2`,
    /// `origin:C0:xy`, `link:C1`, `assembly:holder.mitcad`, `missing:F9`,
    /// `cam_setup:1`, `cam_operation:4`, `cam_nest:1`.
    pub fn key(&self) -> String {
        match self {
            Self::Feature(uid) => format!("feature:{uid}"),
            Self::Parameter(name) => format!("parameter:{name}"),
            Self::Component(uid) => format!("component:{uid}"),
            Self::Occurrence(uid) => format!("occurrence:{uid}"),
            Self::Origin(component, plane) => format!("origin:{component}:{plane}"),
            Self::Link(uid) => format!("link:{uid}"),
            Self::Assembly(file) => format!("assembly:{file}"),
            Self::Missing(uid) => format!("missing:{uid}"),
            Self::CamSetup(id) => format!("cam_setup:{id}"),
            Self::CamOperation(id) => format!("cam_operation:{id}"),
            Self::CamNest(id) => format!("cam_nest:{id}"),
        }
    }

    /// The node of a key ([`DependencyNode::key`]); None for another text.
    pub fn from_key(key: &str) -> Option<Self> {
        let (kind, rest) = key.split_once(':')?;
        Some(match kind {
            "feature" => Self::Feature(rest.parse().ok()?),
            "parameter" => Self::Parameter(rest.to_owned()),
            "component" => Self::Component(rest.parse().ok()?),
            "occurrence" => Self::Occurrence(rest.parse().ok()?),
            "origin" => {
                let (component, plane) = rest.split_once(':')?;
                Self::Origin(component.parse().ok()?, origin_plane(plane)?)
            }
            "link" => Self::Link(rest.parse().ok()?),
            "assembly" => Self::Assembly(rest.to_owned()),
            "missing" => Self::Missing(rest.parse().ok()?),
            "cam_setup" => Self::CamSetup(rest.parse().ok()?),
            "cam_operation" => Self::CamOperation(rest.parse().ok()?),
            "cam_nest" => Self::CamNest(rest.parse().ok()?),
            _ => return None,
        })
    }

    /// The node's kind as the answer names it.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Feature(_) => "feature",
            Self::Parameter(_) => "parameter",
            Self::Component(_) => "component",
            Self::Occurrence(_) => "occurrence",
            Self::Origin(..) => "origin",
            Self::Link(_) => "link",
            Self::Assembly(_) => "assembly",
            Self::Missing(_) => "missing",
            Self::CamSetup(_) => "cam_setup",
            Self::CamOperation(_) => "cam_operation",
            Self::CamNest(_) => "cam_nest",
        }
    }
}

/// An origin plane's name as the node keeps it.
pub(crate) fn origin_plane(text: &str) -> Option<&'static str> {
    match text.trim().to_ascii_lowercase().as_str() {
        "xy" => Some("xy"),
        "xz" => Some("xz"),
        "yz" => Some("yz"),
        _ => None,
    }
}

/// Why a child depends on its parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DependencyReason {
    /// A sketch's plane: a face, a construction plane or an origin plane.
    Plane,
    /// A sketch's projection of the parent's face, edge, vertex, curve or
    /// construction geometry.
    Projection,
    /// A sketch's projection of another sketch's curves or points.
    SketchProjection,
    /// A feature's sketch profile.
    Profile,
    /// A Pipe's, a Sweep's or a Loft's path or rail.
    Path,
    /// Another input the definition names (a body, a face, an edge).
    Input,
    /// A field or a dimension whose value uses the parameter.
    Parameter,
    /// A user parameter's formula uses the parent.
    Formula,
    /// An active cut scope reaches the parent's bodies.
    CutScope,
    /// A feature uses geometry at the occurrence.
    UsedAt,
    /// A joint, a move or a captured position places the occurrence.
    Positioning,
    /// A pattern of components made the occurrence.
    Pattern,
    /// The occurrence is a placement of the component.
    Placement,
    /// A linked component is read from the file.
    Link,
    /// A sketch's projection stays linked to the assembly around the
    /// design edited in place.
    AssemblyProjection,
    /// A CAM setup's stock is the parent's body.
    Stock,
    /// A CAM setup's fixture is the parent's body.
    Fixture,
    /// A CAM setup's work zero or an axis of it is picked from the parent.
    WorkZero,
    /// The operation is in the setup.
    Setup,
    /// An operation goes by what another one of its setup cuts (rest
    /// machining, a drilling, a V-Carve Clearance and its V-Carve).
    Operation,
    /// The setup machines a sheet of the nest.
    Nest,
    /// A toolpath pattern of the setup goes along or round the parent's
    /// geometry.
    ToolpathPattern,
}

impl DependencyReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Plane => "plane",
            Self::Projection => "projection",
            Self::SketchProjection => "sketch_projection",
            Self::Profile => "profile",
            Self::Path => "path",
            Self::Input => "input",
            Self::Parameter => "parameter",
            Self::Formula => "formula",
            Self::CutScope => "cut_scope",
            Self::UsedAt => "used_at",
            Self::Positioning => "positioning",
            Self::Pattern => "pattern",
            Self::Placement => "placement",
            Self::Link => "link",
            Self::AssemblyProjection => "assembly_projection",
            Self::Stock => "stock",
            Self::Fixture => "fixture",
            Self::WorkZero => "work_zero",
            Self::Setup => "setup",
            Self::Operation => "operation",
            Self::Nest => "nest",
            Self::ToolpathPattern => "toolpath_pattern",
        }
    }
}

/// How an edge holds now, from good to bad.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeState {
    #[default]
    Ok,
    /// A projection no longer matches its source: its curves keep their
    /// last geometry.
    Stale,
    /// A projection's source is gone.
    Lost,
    /// The parent is missing or cannot be read.
    Broken,
}

impl EdgeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Stale => "stale",
            Self::Lost => "lost",
            Self::Broken => "broken",
        }
    }
}

/// One direct dependency: `child` depends on `parent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyEdge {
    pub parent: DependencyNode,
    pub child: DependencyNode,
    pub reason: DependencyReason,
    pub state: EdgeState,
    /// What the reason is about: the parameter whose value is used.
    pub detail: Option<String>,
    /// The body the used geometry is on, when the reference names it.
    pub body: Option<BodyUid>,
    /// The occurrence path the parent's geometry is used at (another
    /// component's geometry; empty: the root).
    pub source: Option<Vec<OccurrenceUid>>,
    /// The occurrence path the child's component is seen at.
    pub target: Option<Vec<OccurrenceUid>>,
}

/// What a selection is, for [`Document::dependency_start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencyTarget {
    Feature(FeatureUid),
    Parameter(String),
    Component(ComponentUid),
    /// An occurrence by its path from the root: that placement only.
    Occurrence(Vec<OccurrenceUid>),
    /// A body: the feature that made it.
    Body(BodyUid),
    Origin(ComponentUid, &'static str),
    Node(DependencyNode),
}

/// The nodes a selection stands for, and the placement it is limited to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DependencyStart {
    pub nodes: BTreeSet<DependencyNode>,
    /// An occurrence's path: only the edges at that placement.
    pub placement: Option<Vec<OccurrenceUid>>,
}

/// Up to the parents or down to the children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyDirection {
    Parents,
    Children,
}

/// One branch of a dependency tree: a node reached through `edge`
/// (an index into the edges the tree was made from).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyBranch {
    pub node: DependencyNode,
    pub edge: usize,
    /// The node is already on the path from the selection: not followed.
    pub cycle: bool,
    /// The node was reached before by another path (a shared input): its
    /// branches are listed there.
    pub repeat: bool,
    pub branches: Vec<DependencyBranch>,
}

/// What a change of the selection may do to one object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactItem {
    pub node: DependencyNode,
    /// Its distance from the selection: 1 for a direct child.
    pub depth: usize,
    /// The nodes between the selection and it, nearest the selection first.
    pub via: Vec<DependencyNode>,
    /// The change takes away one of its inputs (a deletion's direct child).
    pub loses_input: bool,
    /// It fails now, before the change.
    pub failing_now: bool,
    /// What a held preview of the edit evaluated for it.
    pub trial: TrialOutcome,
}

/// What a held preview evaluated for an affected feature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrialOutcome {
    /// No preview of the change: only the path is known.
    NotTried,
    /// The preview built it.
    Ok,
    /// The preview failed it and it does not fail now: the user's message.
    NewError(String),
    /// It fails in the preview and fails now.
    StillFailing,
    /// The preview did not evaluate it (rolled back, suppressed): no result.
    Unevaluated,
}

impl TrialOutcome {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::NotTried => "not_tried",
            Self::Ok => "ok",
            Self::NewError(_) => "new_error",
            Self::StillFailing => "still_failing",
            Self::Unevaluated => "unevaluated",
        }
    }
}

/// An edit or a deletion, for [`Document::dependency_impact`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyChange {
    Edit,
    Delete,
}

/// What a change of a selection may affect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyImpact {
    pub items: Vec<ImpactItem>,
    /// The components whose objects are affected, in the order first met.
    pub components: Vec<ComponentUid>,
    /// Whether a held preview of the edit gave results.
    pub tried: bool,
}

/// The graph's edges, each once per parent, child and reason.
#[derive(Default)]
pub(crate) struct Edges {
    edges: Vec<DependencyEdge>,
    index: BTreeMap<(DependencyNode, DependencyNode, DependencyReason), usize>,
}

impl Edges {
    fn add(
        &mut self,
        parent: DependencyNode,
        child: DependencyNode,
        reason: DependencyReason,
    ) -> &mut DependencyEdge {
        if parent == child {
            // A node is no dependency of itself: kept aside, never listed.
            self.edges.push(DependencyEdge {
                parent: parent.clone(),
                child: child.clone(),
                reason,
                state: EdgeState::Ok,
                detail: None,
                body: None,
                source: None,
                target: None,
            });
            let last = self.edges.len() - 1;
            return &mut self.edges[last];
        }
        let key = (parent.clone(), child.clone(), reason);
        let at = match self.index.get(&key) {
            Some(at) => *at,
            None => {
                self.edges.push(DependencyEdge {
                    parent,
                    child,
                    reason,
                    state: EdgeState::Ok,
                    detail: None,
                    body: None,
                    source: None,
                    target: None,
                });
                let at = self.edges.len() - 1;
                self.index.insert(key, at);
                at
            }
        };
        &mut self.edges[at]
    }

    fn into_edges(self) -> Vec<DependencyEdge> {
        self.edges
            .into_iter()
            .filter(|e| e.parent != e.child)
            .collect()
    }
}

/// The features a projection's source is geometry of (as
/// `geometry_links.rs` reads them).
fn projection_features(source: &ProjectionSource) -> Vec<FeatureUid> {
    crate::geometry_links::source_features(source)
}

/// Whether a feature places occurrences: a joint, an as-built joint, a
/// rigid group, a constraint set, a motion link, a move or a captured
/// position of occurrences (as the document's `places_only` names them,
/// suppressed or not).
fn positions(def: &FeatureDef) -> bool {
    (crate::joints::applies(def) && !matches!(def, FeatureDef::PocketInsert(_)))
        || matches!(
            def,
            FeatureDef::MoveOccurrence(_) | FeatureDef::CapturePosition(_)
        )
}

/// The reasons a feature names its referenced features for, the most
/// telling first: its plane, its projections (with their indices), its
/// profiles, its path, any other input.
fn feature_reasons(
    entry: &FeatureEntry,
) -> (
    BTreeMap<FeatureUid, DependencyReason>,
    BTreeMap<FeatureUid, Vec<usize>>,
) {
    let mut reasons: BTreeMap<FeatureUid, DependencyReason> = BTreeMap::new();
    let mut projections: BTreeMap<FeatureUid, Vec<usize>> = BTreeMap::new();
    if let FeatureDef::Sketch(sketch) = &entry.def {
        match &sketch.plane {
            SketchPlane::Face { face, .. } | SketchPlane::Developed { face, .. } => {
                reasons.insert(face.feature, DependencyReason::Plane);
            }
            SketchPlane::Construction(uid) => {
                reasons.insert(*uid, DependencyReason::Plane);
            }
            SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz => {}
        }
        for (index, projection) in sketch.projections.iter().enumerate() {
            let reason = if matches!(projection.source, ProjectionSource::Sketch(_)) {
                DependencyReason::SketchProjection
            } else {
                DependencyReason::Projection
            };
            for uid in projection_features(&projection.source) {
                reasons.entry(uid).or_insert(reason);
                projections.entry(uid).or_default().push(index);
            }
        }
    }
    for profile in entry.def.info().profiles() {
        reasons
            .entry(profile.sketch)
            .or_insert(DependencyReason::Profile);
    }
    if let Some(links) = entry.def.path_links() {
        for uid in links.keys() {
            reasons.entry(*uid).or_insert(DependencyReason::Path);
        }
    }
    for uid in entry.def.info().references().features {
        reasons.entry(uid).or_insert(DependencyReason::Input);
    }
    (reasons, projections)
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait DependenciesCommands<K: Kernel> {
    /// Every direct dependency of the design (see the module
    /// documentation), the features' in timeline order.
    fn dependency_edges(&self) -> Vec<DependencyEdge>;

    /// The nodes a selection stands for: a feature, a body's feature, a
    /// parameter (its feature for a feature's own), a component's
    /// definition with its features, an occurrence (that placement), an
    /// origin plane, a CAM setup, operation or nest. Refused for what the
    /// design does not have.
    fn dependency_start(&self, target: &DependencyTarget) -> Result<DependencyStart, ModelError>;

    /// What a change of the selection may affect (see the module
    /// documentation): every object below it, nearest first, each once
    /// with the path it was first reached by.
    fn dependency_impact(
        &self,
        edges: &[DependencyEdge],
        start: &DependencyStart,
        change: DependencyChange,
    ) -> DependencyImpact;

    /// The component an object belongs to: a feature's, an occurrence's
    /// (the component it places), a component itself, an origin plane's.
    fn dependency_component(&self, node: &DependencyNode) -> Option<ComponentUid>;
}

impl<K: Kernel> DependenciesCommands<K> for Document<K> {
    fn dependency_edges(&self) -> Vec<DependencyEdge> {
        let state = &self.state;
        let leading = self.in_place_leading();
        // The assembly around a design edited in place: its base feature,
        // its component and occurrence stand for it.
        let mode = self.in_place_mode();
        let around: BTreeSet<FeatureUid> = state.features[..leading.min(state.features.len())]
            .iter()
            .map(|f| f.uid)
            .collect();
        let around_node = mode.map(|m| DependencyNode::Assembly(m.holder.clone()));
        let feature_node = |uid: FeatureUid| -> DependencyNode {
            match &around_node {
                Some(node) if around.contains(&uid) => node.clone(),
                _ if state.position(uid).is_some() => DependencyNode::Feature(uid),
                _ => DependencyNode::Missing(uid),
            }
        };
        let occurrence_node = |uid: OccurrenceUid| -> DependencyNode {
            match (&around_node, mode) {
                (Some(node), Some(m)) if m.occurrence == uid => node.clone(),
                _ => DependencyNode::Occurrence(uid),
            }
        };
        // A projection linked to the assembly records the assembly's file
        // by its path from this design's folder (`../holder.mitcad` from a
        // subfolder of the project), the mode names it by its file's name:
        // one assembly, one node (mitcad#5799). A projection that links to
        // another assembly keeps its own.
        let base = self.source_directory();
        let around_file = self
            .in_place_links
            .as_ref()
            .and_then(|links| links.file.as_deref())
            .map(|file| {
                normalized(&std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf()))
            });
        let assembly_node = |recorded: &str| -> DependencyNode {
            match (&around_node, &around_file) {
                (Some(node), Some(file))
                    if followed_link(recorded, base.as_deref()).is_ok_and(|p| &p == file) =>
                {
                    node.clone()
                }
                _ => DependencyNode::Assembly(recorded.to_owned()),
            }
        };
        let mut edges = Edges::default();
        for entry in state.features.iter().skip(leading) {
            let child = DependencyNode::Feature(entry.uid);
            let (reasons, projections) = feature_reasons(entry);
            // How each projection follows its source at the last
            // evaluation.
            let mut followed: BTreeMap<usize, EdgeState> = BTreeMap::new();
            if let Some(output) = self.sketch_output(entry.uid) {
                for follow in output.follow.iter() {
                    let state = if follow.lost {
                        EdgeState::Lost
                    } else if follow.kept || !follow.unfollowed.is_empty() {
                        EdgeState::Stale
                    } else {
                        EdgeState::Ok
                    };
                    followed.insert(follow.projection, state);
                }
            }
            for (uid, reason) in &reasons {
                let parent = feature_node(*uid);
                let missing = matches!(parent, DependencyNode::Missing(_));
                let worst = projections
                    .get(uid)
                    .into_iter()
                    .flatten()
                    .filter_map(|index| followed.get(index))
                    .copied()
                    .max()
                    .unwrap_or_default();
                let edge = edges.add(parent, child.clone(), *reason);
                edge.state = edge.state.max(worst);
                if missing {
                    edge.state = EdgeState::Broken;
                }
            }
            // A sketch on an origin plane.
            if let FeatureDef::Sketch(sketch) = &entry.def {
                let plane = match sketch.plane {
                    SketchPlane::Xy => Some("xy"),
                    SketchPlane::Xz => Some("xz"),
                    SketchPlane::Yz => Some("yz"),
                    _ => None,
                };
                if let Some(plane) = plane {
                    edges.add(
                        DependencyNode::Origin(entry.component, plane),
                        child.clone(),
                        DependencyReason::Plane,
                    );
                }
                // Projections that stay linked to the assembly around the
                // design edited in place.
                for projection in &sketch.assembly_projections {
                    edges.add(
                        assembly_node(&projection.assembly),
                        child.clone(),
                        DependencyReason::AssemblyProjection,
                    );
                }
            }
            // Another component's geometry, at the occurrence it was
            // picked at.
            let links = crate::geometry_links::geometry_links(entry, &state.assembly, &|f| {
                state.entry(f).map(|e| e.component)
            });
            for link in links {
                let reason = reasons
                    .get(&link.feature)
                    .copied()
                    .unwrap_or(DependencyReason::Input);
                let edge = edges.add(feature_node(link.feature), child.clone(), reason);
                edge.body = edge.body.or(link.body);
                edge.source = Some(link.source.clone());
                edge.target = Some(link.target.clone());
                // Where both components are placed: moving either
                // occurrence moves the geometry in the feature's
                // coordinates.
                for last in [link.source.last(), link.target.last()]
                    .into_iter()
                    .flatten()
                {
                    let edge = edges.add(
                        occurrence_node(*last),
                        child.clone(),
                        DependencyReason::UsedAt,
                    );
                    edge.source = Some(link.source.clone());
                    edge.target = Some(link.target.clone());
                }
            }
            // The occurrences it places or uses.
            let placing = positions(&entry.def);
            for occurrence in crate::joints::referenced_occurrences(&entry.def) {
                if placing {
                    edges.add(
                        child.clone(),
                        occurrence_node(occurrence),
                        DependencyReason::Positioning,
                    );
                } else {
                    edges.add(
                        occurrence_node(occurrence),
                        child.clone(),
                        DependencyReason::UsedAt,
                    );
                }
            }
            // The earlier features an active cut scope reaches.
            if let Some(scope) = entry.def.active_cut_scope() {
                for earlier in state.features.iter().take_while(|f| f.uid != entry.uid) {
                    if scope.depends_on(&state.assembly, earlier) {
                        edges.add(
                            feature_node(earlier.uid),
                            child.clone(),
                            DependencyReason::CutScope,
                        );
                    }
                }
            }
            // Parameters: a field's or a dimension's value, through its own
            // parameter's formula when it has one.
            let mut used: Vec<ParamId> = Vec::new();
            let _ = entry.def.map_params(&mut |_slot, p: &ParamId| {
                if state.parameters.owner(*p) == Some(entry.uid) {
                    if let Some(own) = state.parameters.get(*p) {
                        used.extend(own.dependencies().iter().copied());
                    }
                } else {
                    used.push(*p);
                }
                Ok::<_, ()>(())
            });
            for p in used {
                let name = state.parameters.name(p);
                let parent = match state.parameters.owner(p) {
                    Some(owner) if owner == entry.uid => continue,
                    Some(owner) => feature_node(owner),
                    None if state.parameters.get(p).is_some() => {
                        DependencyNode::Parameter(name.clone())
                    }
                    None => continue,
                };
                let edge = edges.add(parent, child.clone(), DependencyReason::Parameter);
                if edge.detail.is_none() {
                    edge.detail = Some(name);
                }
            }
        }
        // User parameters' formulas.
        for parameter in state.parameters.iter() {
            if state.parameters.owner(parameter.id()).is_some() {
                continue;
            }
            let child = DependencyNode::Parameter(parameter.name().to_owned());
            for p in parameter.dependencies() {
                let name = state.parameters.name(*p);
                let parent = match state.parameters.owner(*p) {
                    Some(owner) => feature_node(owner),
                    None => DependencyNode::Parameter(name.clone()),
                };
                let edge = edges.add(parent, child.clone(), DependencyReason::Formula);
                if edge.detail.is_none() {
                    edge.detail = Some(name);
                }
            }
        }
        // Occurrences: their components and the patterns that made them.
        for occurrence in &state.assembly.occurrences {
            if mode.is_some_and(|m| m.occurrence == occurrence.uid) {
                continue;
            }
            edges.add(
                DependencyNode::Component(occurrence.component),
                DependencyNode::Occurrence(occurrence.uid),
                DependencyReason::Placement,
            );
            if let Some(pattern) = &occurrence.pattern {
                edges.add(
                    feature_node(pattern.feature),
                    DependencyNode::Occurrence(occurrence.uid),
                    DependencyReason::Pattern,
                );
            }
        }
        // Linked components: the file each is read from. Not read here:
        // a file an importer did not find is broken.
        for component in &state.assembly.components {
            let Some(link) = &component.link else {
                continue;
            };
            if mode.is_some_and(|m| m.component == component.uid) {
                continue;
            }
            let state_now = if component.missing_file.is_some() {
                EdgeState::Broken
            } else {
                EdgeState::Ok
            };
            let edge = edges.add(
                DependencyNode::Link(component.uid),
                DependencyNode::Component(component.uid),
                DependencyReason::Link,
            );
            edge.state = state_now;
            if state.position(link.feature).is_some() {
                let edge = edges.add(
                    DependencyNode::Link(component.uid),
                    DependencyNode::Feature(link.feature),
                    DependencyReason::Link,
                );
                edge.state = state_now;
            }
        }
        cam::add_edges(state, &mut edges, &feature_node, &occurrence_node, &|| {
            let placed = self.instances().into_iter();
            placed.map(|i| (i.body, i.path)).collect()
        });
        edges.into_edges()
    }

    fn dependency_start(&self, target: &DependencyTarget) -> Result<DependencyStart, ModelError> {
        let state = &self.state;
        let mut start = DependencyStart::default();
        match target {
            DependencyTarget::Feature(uid) => {
                let position = state.require(*uid)?;
                // The assembly around a design edited in place stands for
                // its base feature.
                match self.in_place_mode() {
                    Some(mode) if position < self.in_place_leading() => {
                        start
                            .nodes
                            .insert(DependencyNode::Assembly(mode.holder.clone()));
                    }
                    _ => {
                        start.nodes.insert(DependencyNode::Feature(*uid));
                    }
                }
            }
            DependencyTarget::Body(body) => {
                if state.position(body.feature).is_none() {
                    return Err(invalid(format!("body {body} does not exist")));
                }
                start.nodes.insert(DependencyNode::Feature(body.feature));
            }
            DependencyTarget::Parameter(name) => {
                let id = state
                    .parameters
                    .find(name.trim())
                    .ok_or_else(|| invalid(format!("unknown parameter {}", name.trim())))?;
                start.nodes.insert(match state.parameters.owner(id) {
                    Some(owner) => DependencyNode::Feature(owner),
                    None => DependencyNode::Parameter(state.parameters.name(id)),
                });
            }
            DependencyTarget::Component(component) => {
                if !component.is_root() && state.assembly.component(*component).is_none() {
                    return Err(invalid(format!("component {component} does not exist")));
                }
                start.nodes.insert(DependencyNode::Component(*component));
                let leading = self.in_place_leading();
                start.nodes.extend(
                    state
                        .features
                        .iter()
                        .skip(leading)
                        .filter(|f| f.component == *component)
                        .map(|f| DependencyNode::Feature(f.uid)),
                );
            }
            DependencyTarget::Occurrence(path) => {
                let Some(last) = path.last() else {
                    return Err(invalid("an occurrence needs its path"));
                };
                if state.assembly.occurrence(*last).is_none() {
                    return Err(invalid(format!("occurrence {last} does not exist")));
                }
                start.nodes.insert(DependencyNode::Occurrence(*last));
                start.placement = Some(path.clone());
            }
            DependencyTarget::Origin(component, plane) => {
                start
                    .nodes
                    .insert(DependencyNode::Origin(*component, plane));
            }
            DependencyTarget::Node(node) => {
                if !cam::exists(state, node) {
                    return Err(invalid(format!("the design has no {}", node.key())));
                }
                start.nodes.insert(node.clone());
            }
        }
        Ok(start)
    }

    fn dependency_impact(
        &self,
        edges: &[DependencyEdge],
        start: &DependencyStart,
        change: DependencyChange,
    ) -> DependencyImpact {
        let children = adjacency(edges, DependencyDirection::Children);
        // A held preview of an edit of one of the selected features.
        let preview = match change {
            DependencyChange::Edit => self
                .preview
                .as_ref()
                .filter(|p| start.nodes.contains(&DependencyNode::Feature(p.uid))),
            DependencyChange::Delete => None,
        };
        let mut seen: BTreeSet<DependencyNode> = start.nodes.clone();
        let mut queue: VecDeque<(DependencyNode, Vec<DependencyNode>)> = VecDeque::new();
        for node in &start.nodes {
            for (index, next) in children.get(node).into_iter().flatten() {
                if !placement_holds(&edges[*index], start) || !seen.insert(next.clone()) {
                    continue;
                }
                queue.push_back((next.clone(), Vec::new()));
            }
        }
        let mut items = Vec::new();
        let mut components: Vec<ComponentUid> = Vec::new();
        while let Some((node, via)) = queue.pop_front() {
            let failing_now = match &node {
                DependencyNode::Feature(uid) => {
                    matches!(self.status(*uid), Some(FeatureStatus::Failed(_)))
                }
                _ => false,
            };
            let trial = match (&node, preview) {
                (DependencyNode::Feature(uid), Some(preview)) => {
                    match preview.result.result(*uid).map(|r| &r.status) {
                        Some(FeatureStatus::Ok) => TrialOutcome::Ok,
                        Some(FeatureStatus::Failed(_)) if failing_now => TrialOutcome::StillFailing,
                        Some(FeatureStatus::Failed(error)) => {
                            TrialOutcome::NewError(error.message.clone())
                        }
                        _ => TrialOutcome::Unevaluated,
                    }
                }
                (DependencyNode::Feature(_), None) => TrialOutcome::NotTried,
                _ if preview.is_some() => TrialOutcome::Unevaluated,
                _ => TrialOutcome::NotTried,
            };
            if let Some(component) = self.dependency_component(&node)
                && !components.contains(&component)
            {
                components.push(component);
            }
            let depth = via.len() + 1;
            let mut next_via = via.clone();
            next_via.push(node.clone());
            for (_, next) in children.get(&node).into_iter().flatten() {
                if seen.insert(next.clone()) {
                    queue.push_back((next.clone(), next_via.clone()));
                }
            }
            items.push(ImpactItem {
                node,
                depth,
                via,
                loses_input: change == DependencyChange::Delete && depth == 1,
                failing_now,
                trial,
            });
        }
        DependencyImpact {
            items,
            components,
            tried: preview.is_some(),
        }
    }

    fn dependency_component(&self, node: &DependencyNode) -> Option<ComponentUid> {
        match node {
            DependencyNode::Feature(uid) => self.state.entry(*uid).map(|e| e.component),
            DependencyNode::Occurrence(uid) => {
                self.state.assembly.occurrence(*uid).map(|o| o.component)
            }
            DependencyNode::Component(uid) | DependencyNode::Origin(uid, _) => Some(*uid),
            _ => None,
        }
    }
}

/// Each node's edges toward `direction`, by the node, in the edges' order:
/// (the edge's index, the node at its other end).
pub fn adjacency(
    edges: &[DependencyEdge],
    direction: DependencyDirection,
) -> BTreeMap<DependencyNode, Vec<(usize, DependencyNode)>> {
    let mut out: BTreeMap<DependencyNode, Vec<(usize, DependencyNode)>> = BTreeMap::new();
    for (index, edge) in edges.iter().enumerate() {
        let (from, to) = match direction {
            DependencyDirection::Children => (&edge.parent, &edge.child),
            DependencyDirection::Parents => (&edge.child, &edge.parent),
        };
        out.entry(from.clone())
            .or_default()
            .push((index, to.clone()));
    }
    out
}

/// Whether an edge of the selection holds at its placement: an occurrence
/// selected by its path takes only what is used at that path.
fn placement_holds(edge: &DependencyEdge, start: &DependencyStart) -> bool {
    let Some(path) = &start.placement else {
        return true;
    };
    match (&edge.source, &edge.target) {
        (None, None) => true,
        (source, target) => source.as_ref() == Some(path) || target.as_ref() == Some(path),
    }
}

/// The selection's parents or children as expandable paths (see the
/// module documentation): at most `limit` branches in all; the flag says
/// whether some were left out.
pub fn dependency_tree(
    edges: &[DependencyEdge],
    start: &DependencyStart,
    direction: DependencyDirection,
    limit: usize,
) -> (Vec<DependencyBranch>, bool) {
    struct Walk {
        next: BTreeMap<DependencyNode, Vec<(usize, DependencyNode)>>,
        path: Vec<DependencyNode>,
        expanded: BTreeSet<DependencyNode>,
        count: usize,
        limit: usize,
        truncated: bool,
    }
    impl Walk {
        fn branch(&mut self, node: &DependencyNode, edge: usize) -> Option<DependencyBranch> {
            if self.count >= self.limit {
                self.truncated = true;
                return None;
            }
            self.count += 1;
            let mut branch = DependencyBranch {
                node: node.clone(),
                edge,
                cycle: false,
                repeat: false,
                branches: Vec::new(),
            };
            if self.path.contains(node) {
                branch.cycle = true;
            } else if !self.expanded.insert(node.clone()) {
                branch.repeat = true;
            } else {
                self.path.push(node.clone());
                let next = self.next.get(node).cloned().unwrap_or_default();
                for (index, other) in next {
                    if let Some(found) = self.branch(&other, index) {
                        branch.branches.push(found);
                    }
                }
                self.path.pop();
            }
            Some(branch)
        }
    }
    let mut walk = Walk {
        next: adjacency(edges, direction),
        path: start.nodes.iter().cloned().collect(),
        expanded: BTreeSet::new(),
        count: 0,
        limit,
        truncated: false,
    };
    let mut out = Vec::new();
    for node in &start.nodes {
        let next = walk.next.get(node).cloned().unwrap_or_default();
        for (index, other) in next {
            // Between the selection's own nodes: no dependency of it.
            if start.nodes.contains(&other) || !placement_holds(&edges[index], start) {
                continue;
            }
            if let Some(found) = walk.branch(&other, index) {
                out.push(found);
            }
        }
    }
    (out, walk.truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature(n: u64) -> DependencyNode {
        DependencyNode::Feature(FeatureUid(n))
    }

    fn edge(parent: DependencyNode, child: DependencyNode) -> DependencyEdge {
        DependencyEdge {
            parent,
            child,
            reason: DependencyReason::Input,
            state: EdgeState::Ok,
            detail: None,
            body: None,
            source: None,
            target: None,
        }
    }

    fn start(nodes: &[DependencyNode]) -> DependencyStart {
        DependencyStart {
            nodes: nodes.iter().cloned().collect(),
            placement: None,
        }
    }

    #[test]
    fn keys_read_back() {
        for node in [
            feature(3),
            DependencyNode::Parameter("hole spacing".to_owned()),
            DependencyNode::Component(ComponentUid(2)),
            DependencyNode::Occurrence(OccurrenceUid(4)),
            DependencyNode::Origin(ComponentUid::ROOT, "xz"),
            DependencyNode::Link(ComponentUid(1)),
            DependencyNode::Assembly("holder.mitcad".to_owned()),
            DependencyNode::Missing(FeatureUid(9)),
            DependencyNode::CamSetup(1),
            DependencyNode::CamOperation(12),
            DependencyNode::CamNest(2),
        ] {
            assert_eq!(
                DependencyNode::from_key(&node.key()),
                Some(node.clone()),
                "{node:?}"
            );
        }
        assert_eq!(DependencyNode::from_key("feature"), None);
        assert_eq!(DependencyNode::from_key("shape:F1"), None);
    }

    #[test]
    fn a_shared_input_reached_twice_is_a_repeat_not_a_cycle() {
        // 1 -> 2 -> 4 and 1 -> 3 -> 4: 4 is reached twice.
        let edges = vec![
            edge(feature(1), feature(2)),
            edge(feature(1), feature(3)),
            edge(feature(2), feature(4)),
            edge(feature(3), feature(4)),
        ];
        let (tree, truncated) = dependency_tree(
            &edges,
            &start(&[feature(1)]),
            DependencyDirection::Children,
            100,
        );
        assert!(!truncated);
        assert_eq!(tree.len(), 2);
        let first = &tree[0].branches[0];
        assert_eq!(first.node, feature(4));
        assert!(!first.cycle && !first.repeat);
        let second = &tree[1].branches[0];
        assert_eq!(second.node, feature(4));
        assert!(second.repeat && !second.cycle, "{second:?}");
        // Up from 4: both paths reach 1, which is reached twice too.
        let (up, _) = dependency_tree(
            &edges,
            &start(&[feature(4)]),
            DependencyDirection::Parents,
            100,
        );
        assert_eq!(up.len(), 2);
        assert!(up.iter().all(|b| !b.cycle));
        assert!(up[1].branches[0].repeat);
    }

    #[test]
    fn a_circular_path_stops_where_it_comes_back() {
        // 1 -> 2 -> 3 -> 1.
        let edges = vec![
            edge(feature(1), feature(2)),
            edge(feature(2), feature(3)),
            edge(feature(3), feature(1)),
        ];
        let (tree, _) = dependency_tree(
            &edges,
            &start(&[feature(1)]),
            DependencyDirection::Children,
            100,
        );
        assert_eq!(tree.len(), 1);
        let three = &tree[0].branches[0];
        assert_eq!(three.node, feature(3));
        // 3's edge leads back to the selection: a cycle, not followed.
        assert_eq!(three.branches.len(), 1);
        assert!(three.branches[0].cycle);
        assert!(three.branches[0].branches.is_empty());
    }

    #[test]
    fn a_limit_leaves_branches_out_and_says_so() {
        let edges: Vec<DependencyEdge> = (2..20).map(|n| edge(feature(1), feature(n))).collect();
        let (tree, truncated) = dependency_tree(
            &edges,
            &start(&[feature(1)]),
            DependencyDirection::Children,
            5,
        );
        assert_eq!(tree.len(), 5);
        assert!(truncated);
    }

    #[test]
    fn a_placement_takes_only_what_is_used_there() {
        let at = |path: &[u32]| Some(path.iter().map(|o| OccurrenceUid(*o)).collect::<Vec<_>>());
        let occurrence = DependencyNode::Occurrence(OccurrenceUid(3));
        let mut here = edge(occurrence.clone(), feature(5));
        here.source = at(&[1, 3]);
        let mut there = edge(occurrence.clone(), feature(6));
        there.source = at(&[2, 3]);
        let edges = vec![here, there];
        let mut selected = start(&[occurrence]);
        selected.placement = at(&[1, 3]);
        let (tree, _) = dependency_tree(&edges, &selected, DependencyDirection::Children, 100);
        assert_eq!(
            tree.iter().map(|b| b.node.clone()).collect::<Vec<_>>(),
            vec![feature(5)]
        );
    }
}
