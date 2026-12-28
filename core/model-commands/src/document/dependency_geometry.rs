// SPDX-License-Identifier: MIT
//! What of its parent a dependency uses (mitcad#7005): the faces, edges,
//! vertices, sketch curves and points and construction geometry that the
//! child's definition names on it, each with the body it is on and the
//! occurrence it was picked at.
//!
//! The picks are read from the definition's JSON form (`def_json.rs`), which
//! names them alike for every feature type: a topological name with its
//! `body` beside it or around it, a curve or a point beside its `sketch`,
//! construction geometry by its feature. Beside them is where they were
//! picked: an `occurrence` (`<field>_occurrence` for one field of several)
//! or a `link`, or a link of the feature by the body or the feature
//! ([`FeatureDef::links`]). A path is from the root or from the feature's
//! component, which its first occurrence tells; the answer gives it from
//! the root.
//!
//! What names no such geometry carries nothing: a profile, a whole body, a
//! whole curve feature, a parameter.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::Document;
use super::dependencies::{DependencyEdge, DependencyNode, DependencyReason};
use crate::def_json::{self, PARAM, Place};
use crate::features::construction::datum_kind;
use crate::features::feature_links::{FeatureLink, LinkKey};
use crate::features::{FeatureDef, FeatureEntry, OccurrencePath, Opening, SketchDef};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::links::first_path;
use crate::topo::{FaceName, TopoName};

/// One piece of geometry a definition names.
#[derive(Debug, Clone, PartialEq)]
pub enum NamedGeometry {
    /// A face, an edge or a vertex; without `body` it is on whichever body
    /// has the name.
    Element {
        name: TopoName,
        body: Option<BodyUid>,
    },
    /// Free edges of a surface body, which have no names: those of an
    /// opening (of every one when left out), only those that bound `faces`
    /// when it lists any, only the one nearest `at` when it is given.
    FreeEdges {
        body: Option<BodyUid>,
        opening: Option<Opening>,
        faces: Vec<FaceName>,
        at: Option<[f64; 3]>,
    },
    /// A curve of a sketch by its id (`c3`).
    SketchCurve { sketch: FeatureUid, name: String },
    /// A point of a sketch by its id (`p2`).
    SketchPoint { sketch: FeatureUid, name: String },
    /// A construction plane, axis or point, a coordinate system or a joint
    /// origin.
    Datum(FeatureUid),
    /// A mount frame of a derived part, `F7:mount(end_a)`.
    Mount { feature: FeatureUid, name: String },
}

impl NamedGeometry {
    /// The features its name holds, as the definition's references count
    /// them: those of the faces' names and the one that made the body.
    fn features(&self) -> BTreeSet<FeatureUid> {
        let with = |mut features: BTreeSet<FeatureUid>, body: &Option<BodyUid>| {
            features.extend(body.map(|b| b.feature));
            features
        };
        match self {
            Self::Element { name, body } => with(name_features(name), body),
            Self::FreeEdges {
                body,
                opening,
                faces,
                ..
            } => with(
                opening
                    .iter()
                    .flat_map(|o| &o.faces)
                    .chain(faces)
                    .flat_map(FaceName::features)
                    .collect(),
                body,
            ),
            Self::SketchCurve { sketch, .. } | Self::SketchPoint { sketch, .. } => {
                BTreeSet::from([*sketch])
            }
            Self::Datum(feature) | Self::Mount { feature, .. } => BTreeSet::from([*feature]),
        }
    }

    fn body(&self) -> Option<BodyUid> {
        match self {
            Self::Element { body, .. } | Self::FreeEdges { body, .. } => *body,
            _ => None,
        }
    }

    /// The feature it is geometry of: what made its body or its face, its
    /// sketch or itself.
    fn owner(&self) -> Option<FeatureUid> {
        if let Some(body) = self.body() {
            return Some(body.feature);
        }
        match self {
            Self::Element { name, .. } => match name {
                TopoName::Face(face) => Some(face.feature),
                TopoName::Edge(edge) => edge.faces().first().map(|f| f.feature),
                TopoName::Vertex(vertex) => vertex.faces().first().map(|f| f.feature),
            },
            Self::FreeEdges { opening, faces, .. } => opening
                .iter()
                .flat_map(|o| &o.faces)
                .chain(faces)
                .next()
                .map(|f| f.feature),
            Self::SketchCurve { sketch, .. } | Self::SketchPoint { sketch, .. } => Some(*sketch),
            Self::Datum(feature) | Self::Mount { feature, .. } => Some(*feature),
        }
    }
}

fn name_features(name: &TopoName) -> BTreeSet<FeatureUid> {
    match name {
        TopoName::Face(face) => face.features(),
        TopoName::Edge(edge) => edge.features(),
        TopoName::Vertex(vertex) => vertex.faces().iter().flat_map(FaceName::features).collect(),
    }
}

/// Geometry a feature uses, at the occurrence it was picked at.
#[derive(Debug, Clone, PartialEq)]
pub struct UsedGeometry {
    pub geometry: NamedGeometry,
    /// The occurrence path from the root to the geometry's component
    /// (empty: the root); None for a component that is placed nowhere.
    pub source: Option<Vec<OccurrenceUid>>,
}

/// What of its parent an edge's child names
/// ([`DependencyGeometryCommands::dependency_geometry`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DependencyGeometry {
    /// The feature that uses it: the edge's child.
    pub feature: FeatureUid,
    pub items: Vec<UsedGeometry>,
}

/// A piece of geometry as the walk through a definition finds it.
struct Pick {
    geometry: NamedGeometry,
    /// The path written beside it, as it is written.
    path: Option<Vec<OccurrenceUid>>,
    /// It is what a sketch lies on.
    plane: bool,
}

/// What is around a value of a definition.
#[derive(Clone, Default)]
struct Around {
    body: Option<BodyUid>,
    path: Option<Vec<OccurrenceUid>>,
    plane: bool,
}

/// Fields that hold no pick: what a definition remembers and does not read,
/// and texts that would read as another kind of geometry.
const NO_PICKS: [&str; 8] = [
    "unlinked_projections",
    "entities",
    "sketch",
    "spatial_sketch",
    "feature",
    "body",
    "mount",
    "type",
];

fn parsed<T: std::str::FromStr>(value: Option<&Value>) -> Option<T> {
    value?.as_str()?.parse().ok()
}

fn path_of(value: Option<&Value>) -> Option<Vec<OccurrenceUid>> {
    let value = value.filter(|v| v.is_string())?;
    serde_json::from_value::<OccurrencePath>(value.clone())
        .ok()
        .map(|path| path.0)
}

/// The path of a link's object; one without a source is to the root.
fn linked(value: Option<&Value>) -> Option<Vec<OccurrenceUid>> {
    let link = value?.as_object()?;
    match link.get("source") {
        Some(source) => path_of(Some(source)),
        None => Some(Vec::new()),
    }
}

/// The path written beside the field `key`: its own
/// (`from_occurrence` of `from`, `plane_link` of `plane`), or the one of
/// the fields that begin alike (`part_occurrence` of `part_face`).
fn beside(fields: &Map<String, Value>, key: &str) -> Option<Vec<OccurrenceUid>> {
    path_of(fields.get(&format!("{key}_occurrence")))
        .or_else(|| linked(fields.get(&format!("{key}_link"))))
        .or_else(|| {
            let (start, _) = key.split_once('_')?;
            path_of(fields.get(&format!("{start}_occurrence")))
        })
}

/// Three numbers, or a list of one such point.
fn points_of(value: Option<&Value>) -> Vec<[f64; 3]> {
    let point = |value: &Value| serde_json::from_value::<[f64; 3]>(value.clone()).ok();
    let Some(value) = value else {
        return Vec::new();
    };
    match point(value) {
        Some(one) => vec![one],
        None => value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(point)
            .collect(),
    }
}

struct Walk<'a> {
    is_datum: &'a dyn Fn(FeatureUid) -> bool,
    out: Vec<Pick>,
}

impl Walk<'_> {
    fn add(&mut self, geometry: NamedGeometry, around: &Around) {
        self.out.push(Pick {
            geometry,
            path: around.path.clone(),
            plane: around.plane,
        });
    }

    fn value(&mut self, value: &Value, at: Place, key: &str, around: &Around) {
        match value {
            Value::String(text) if !text.starts_with(PARAM) => self.text(text, around),
            Value::Array(items) => {
                for item in items {
                    self.value(item, at, key, around);
                }
            }
            Value::Object(fields) => self.object(fields, at, key, around),
            _ => {}
        }
    }

    fn text(&mut self, text: &str, around: &Around) {
        if let Ok(name) = text.parse::<TopoName>() {
            let body = around.body;
            self.add(NamedGeometry::Element { name, body }, around);
        } else if let Ok(uid) = text.parse::<FeatureUid>()
            && (self.is_datum)(uid)
        {
            self.add(NamedGeometry::Datum(uid), around);
        }
    }

    fn object(&mut self, fields: &Map<String, Value>, at: Place, key: &str, around: &Around) {
        let mut around = around.clone();
        if let Some(body) = parsed(fields.get("body")) {
            around.body = Some(body);
        }
        if let Some(path) = path_of(fields.get("occurrence"))
            .or_else(|| path_of(fields.get("body_occurrence")))
            .or_else(|| linked(fields.get("link")))
        {
            around.path = Some(path);
        }
        // Free edges of a surface body, or a whole opening of one: the faces
        // in them tell which opening it is and are no picks.
        match key {
            "openings" | "free_edges" => return self.free_edges(fields, &around),
            "opening" => {
                if let Ok(opening) = serde_json::from_value(Value::Object(fields.clone())) {
                    self.opening(Some(opening), Vec::new(), None, &around);
                }
                return;
            }
            _ => {}
        }
        self.sketch_items(fields, &around);
        if let Some((feature, name)) = fields
            .get("mount")
            .and_then(Value::as_str)
            .and_then(|text| Some((text.split_once(':')?.0.parse().ok()?, text.to_owned())))
        {
            self.add(NamedGeometry::Mount { feature, name }, &around);
        }
        let at = at.within(fields);
        for (key, item) in fields {
            let Some(at) = at.field(key, item) else {
                continue;
            };
            if NO_PICKS.contains(&key.as_str()) {
                continue;
            }
            let mut around = around.clone();
            if let Some(path) = beside(fields, key) {
                around.path = Some(path);
            }
            // A map by faces or edges (a Shell's thicknesses).
            if let Ok(name) = key.parse::<TopoName>() {
                let body = around.body;
                self.add(NamedGeometry::Element { name, body }, &around);
            }
            self.value(item, at, key, &around);
        }
    }

    /// The curves and points named beside their sketch.
    fn sketch_items(&mut self, fields: &Map<String, Value>, around: &Around) {
        let Some(sketch) = parsed::<FeatureUid>(fields.get("sketch"))
            .or_else(|| parsed(fields.get("spatial_sketch")))
        else {
            return;
        };
        for (key, curve) in [
            ("curve", true),
            ("curves", true),
            ("point", false),
            ("points", false),
        ] {
            let names = match fields.get(key) {
                Some(Value::String(name)) => vec![name.clone()],
                Some(Value::Array(names)) => names
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect(),
                _ => Vec::new(),
            };
            for name in names {
                let item = if curve {
                    NamedGeometry::SketchCurve { sketch, name }
                } else {
                    NamedGeometry::SketchPoint { sketch, name }
                };
                self.add(item, around);
            }
        }
    }

    /// An entry of `openings` (`OpeningEdgesRef`).
    fn free_edges(&mut self, fields: &Map<String, Value>, around: &Around) {
        let opening = fields
            .get("opening")
            .and_then(|o| serde_json::from_value::<Opening>(o.clone()).ok());
        let faces: Vec<FaceName> = fields
            .get("faces")
            .and_then(|f| serde_json::from_value(f.clone()).ok())
            .unwrap_or_default();
        let points = points_of(fields.get("at"));
        if points.is_empty() {
            self.opening(opening, faces, None, around);
            return;
        }
        for at in points {
            self.opening(opening.clone(), faces.clone(), Some(at), around);
        }
    }

    fn opening(
        &mut self,
        opening: Option<Opening>,
        faces: Vec<FaceName>,
        at: Option<[f64; 3]>,
        around: &Around,
    ) {
        let body = around.body;
        self.add(
            NamedGeometry::FreeEdges {
                body,
                opening,
                faces,
                at,
            },
            around,
        );
    }
}

/// The picks of a definition with the paths written beside them, and the
/// path the feature's own component is seen at where the definition says it
/// (`context`: a pattern's, a move's).
fn picks(
    def: &FeatureDef,
    is_datum: &dyn Fn(FeatureUid) -> bool,
) -> (Vec<Pick>, Option<Vec<OccurrenceUid>>) {
    // Of a sketch only what it lies on and projects: its own curves, tens of
    // thousands in a drawing, are not written out for it.
    let read = match def {
        FeatureDef::Sketch(sketch) => FeatureDef::Sketch(SketchDef {
            plane: sketch.plane.clone(),
            plane_link: sketch.plane_link.clone(),
            projections: sketch.projections.clone(),
            origin: sketch.origin.clone(),
            ..SketchDef::default()
        }),
        _ => def.clone(),
    };
    let Ok((Value::Object(fields), _)) = def_json::to_json(&read) else {
        return (Vec::new(), None);
    };
    let context = path_of(fields.get("context"));
    let lies_on = match def {
        FeatureDef::Sketch(_) => Some("plane"),
        FeatureDef::SpatialSketch(_) => Some("support"),
        _ => None,
    };
    let around = Around {
        // The pocket is in the target: its axis, its exit and the face its
        // offset is measured from are where the target is.
        path: match def {
            FeatureDef::PocketInsert(pocket) => Some(pocket.target.occurrence.0.clone()),
            _ => None,
        },
        ..Around::default()
    };
    let mut walk = Walk {
        is_datum,
        out: Vec::new(),
    };
    // What a sketch lies on by itself, so that it is told from the rest.
    if let Some(key) = lies_on
        && let Some(plane) = fields.get(key)
    {
        let mut around = around.clone();
        around.plane = true;
        around.path = beside(&fields, key);
        walk.value(plane, Place::default().within(&fields), key, &around);
    }
    let rest: Map<String, Value> = fields
        .into_iter()
        .filter(|(key, _)| Some(key.as_str()) != lies_on)
        .collect();
    walk.object(&rest, Place::default(), "", &around);
    (walk.out, context)
}

/// The path of a read link to the geometry, by the link's key.
fn link_path(links: &[FeatureLink<'_>], geometry: &NamedGeometry) -> Option<Vec<OccurrenceUid>> {
    let body = geometry.body();
    let features = geometry.features();
    links
        .iter()
        .find(|link| match &link.key {
            LinkKey::Body(of) => body == Some(*of),
            LinkKey::Feature(of) => body.is_none() && geometry.owner() == Some(*of),
            LinkKey::Geometry(of) => *of == features,
            LinkKey::Origin => false,
        })
        .map(|link| link.link.source.0.clone())
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait DependencyGeometryCommands<K: Kernel> {
    /// The geometry that the children of the edges at `wanted` (indices
    /// into `edges`) name on their parents (see the module documentation),
    /// by the edge's index; an edge that names none is left out.
    fn dependency_geometry(
        &self,
        edges: &[DependencyEdge],
        wanted: &BTreeSet<usize>,
    ) -> BTreeMap<usize, DependencyGeometry>;
}

impl<K: Kernel> DependencyGeometryCommands<K> for Document<K> {
    fn dependency_geometry(
        &self,
        edges: &[DependencyEdge],
        wanted: &BTreeSet<usize>,
    ) -> BTreeMap<usize, DependencyGeometry> {
        // Each feature's definition is read once, however many edges it has.
        let mut read: BTreeMap<FeatureUid, Vec<(UsedGeometry, bool)>> = BTreeMap::new();
        let mut out = BTreeMap::new();
        for index in wanted {
            let Some(edge) = edges.get(*index) else {
                continue;
            };
            let DependencyNode::Feature(feature) = edge.child else {
                continue;
            };
            let on_plane = match edge.reason {
                DependencyReason::Plane => true,
                DependencyReason::Projection
                | DependencyReason::SketchProjection
                | DependencyReason::Path
                | DependencyReason::Input
                | DependencyReason::UsedAt => false,
                _ => continue,
            };
            let used = read
                .entry(feature)
                .or_insert_with(|| used_geometry(self, feature));
            let mut items: Vec<UsedGeometry> = Vec::new();
            for (item, plane) in used.iter() {
                let on_parent = match &edge.parent {
                    DependencyNode::Feature(parent) => {
                        (*plane || !on_plane) && item.geometry.features().contains(parent)
                    }
                    DependencyNode::Occurrence(occurrence) => {
                        item.source.as_ref().and_then(|path| path.last()) == Some(occurrence)
                    }
                    _ => false,
                };
                if on_parent && !items.contains(item) {
                    items.push(item.clone());
                }
            }
            if !items.is_empty() {
                out.insert(*index, DependencyGeometry { feature, items });
            }
        }
        out
    }
}

/// Everything a feature's definition names, placed, each with whether
/// it is what a sketch lies on.
fn used_geometry<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Vec<(UsedGeometry, bool)> {
    let Some(entry) = doc.feature(uid) else {
        return Vec::new();
    };
    let is_datum = |uid: FeatureUid| {
        doc.feature(uid)
            .is_some_and(|f| datum_kind(&f.def).is_some())
    };
    let links: Vec<FeatureLink<'_>> = entry
        .def
        .links()
        .into_iter()
        .filter(FeatureLink::is_read)
        .collect();
    let (picks, context) = picks(&entry.def, &is_datum);
    // Where the feature's own component is seen: as the definition or
    // its links say, else at its first occurrence that is shown, where
    // the application draws the feature's result.
    let seen = context
        .as_deref()
        .or_else(|| links.first().map(|link| link.link.target.0.as_slice()));
    let shown = || {
        let assembly = doc.assembly();
        assembly.paths_to(entry.component).into_iter().find(|path| {
            path.iter()
                .all(|o| assembly.occurrence(*o).is_some_and(|o| o.visible))
        })
    };
    let shown = if seen.is_none() { shown() } else { None };
    let own = shown.or_else(|| first_path(doc.assembly(), entry.component, seen).ok());
    picks
        .into_iter()
        .map(|pick| {
            let source = placed_at(doc, entry, &pick, &links, own.as_deref());
            let geometry = pick.geometry;
            (UsedGeometry { geometry, source }, pick.plane)
        })
        .collect()
}

/// The path from the root to where a pick was picked: the one written
/// beside it, its link's or the feature's own component's, the first
/// that ends in the component the geometry is in.
fn placed_at<K: Kernel>(
    doc: &Document<K>,
    entry: &FeatureEntry,
    pick: &Pick,
    links: &[FeatureLink<'_>],
    own: Option<&[OccurrenceUid]>,
) -> Option<Vec<OccurrenceUid>> {
    let assembly = doc.assembly();
    let written = pick.path.as_ref().and_then(|path| {
        let Some(first) = path.first() else {
            return Some(Vec::new()); // the root
        };
        let parent = assembly.occurrence(*first)?.parent;
        if parent == ComponentUid::ROOT {
            return Some(path.clone());
        }
        // From the feature's component on.
        (parent == entry.component)
            .then(|| own.map(|own| own.iter().chain(path).copied().collect()))
            .flatten()
    });
    let candidates: Vec<Vec<OccurrenceUid>> = [
        written,
        link_path(links, &pick.geometry),
        own.map(<[OccurrenceUid]>::to_vec),
    ]
    .into_iter()
    .flatten()
    .collect();
    let component = pick
        .geometry
        .body()
        .and_then(|body| doc.body_component(body))
        .or_else(|| doc.feature(pick.geometry.owner()?).map(|f| f.component));
    candidates
        .iter()
        .find(|path| {
            component.is_some()
                && path_component(assembly, ComponentUid::ROOT, path).ok() == component
        })
        // A body that a later feature moved into a component of its own
        // was in the feature's component when it was picked.
        .or(candidates.first())
        .cloned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The picks of a definition's JSON form as `<geometry> @<path>`; `F9`
    /// is construction geometry.
    fn found(value: Value) -> Vec<String> {
        let mut walk = Walk {
            is_datum: &|uid| uid == FeatureUid(9),
            out: Vec::new(),
        };
        walk.value(&value, Place::default(), "", &Around::default());
        walk.out
            .iter()
            .map(|pick| {
                let geometry = match &pick.geometry {
                    NamedGeometry::Element { name, body } => match body {
                        Some(body) => format!("{name} of {body}"),
                        None => name.to_string(),
                    },
                    NamedGeometry::FreeEdges { opening, at, .. } => format!(
                        "opening {}{}",
                        opening.as_ref().map_or(0, |o| o.index),
                        if at.is_some() { " at a point" } else { "" }
                    ),
                    NamedGeometry::SketchCurve { sketch, name }
                    | NamedGeometry::SketchPoint { sketch, name } => format!("{name} of {sketch}"),
                    NamedGeometry::Datum(uid) => uid.to_string(),
                    NamedGeometry::Mount { name, .. } => name.clone(),
                };
                let path = pick.path.as_ref().map_or("-".to_owned(), |path| {
                    path.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("/")
                });
                format!("{geometry} @{path}")
            })
            .collect()
    }

    #[test]
    fn a_constraint_s_sides_are_at_their_occurrences() {
        assert_eq!(
            found(json!({"type": "constraint_set", "rows": [
                {"type": "align",
                 "a": {"occurrence": "O1/O4", "geometry": {"body": "F2.b0", "face": "F2:import(3)"}},
                 "b": {"occurrence": "O2", "geometry": "F9"}}]})),
            ["F2:import(3) of F2.b0 @O1/O4", "F9 @O2"]
        );
    }

    #[test]
    fn a_body_beside_its_edges_and_a_map_by_faces_are_read() {
        assert_eq!(
            found(json!({"type": "fillet", "body": "F2.b0",
                         "sets": [{"edges": ["E{F2:a|F2:b}"], "radius": "\u{1}0"}]})),
            ["E{F2:a|F2:b} of F2.b0 @-"]
        );
        assert_eq!(
            found(json!({"type": "shell", "body": "F2.b0", "faces": ["F2:a"],
                         "thicknesses": {"F2:b": "\u{1}0"}})),
            ["F2:a of F2.b0 @-", "F2:b of F2.b0 @-"]
        );
    }

    #[test]
    fn paths_beside_a_field_and_links_are_read() {
        assert_eq!(
            found(
                json!({"type": "move", "from": {"body": "F2.b0", "vertex": "V{F2:a|F2:b}"},
                         "from_occurrence": "", "to": {"sketch": "F1", "point": "p2"},
                         "to_occurrence": "O3"})
            ),
            ["V{F2:a|F2:b} of F2.b0 @", "p2 of F1 @O3"]
        );
        assert_eq!(
            found(json!({"projections": [
                {"source": "E{F2:a|F2:b}", "body": "F2.b0", "entities": ["c1"],
                 "link": {"source": "O1", "target": "O2"}}],
                "unlinked_projections": [{"source": "F2:a", "body": "F2.b0", "entities": []}]})),
            ["E{F2:a|F2:b} of F2.b0 @O1"]
        );
    }

    #[test]
    fn a_profile_and_a_whole_body_name_no_geometry() {
        assert!(
            found(
                json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
                         "participants": ["F2.b0"], "features": ["F3"],
                         "curve": {"feature": "F9"}})
            )
            .is_empty()
        );
    }

    #[test]
    fn free_edges_are_named_by_their_opening() {
        assert_eq!(
            found(
                json!({"type": "ruled_surface", "body": "F2.b0", "openings": [
                {"opening": {"faces": ["F2:a"], "index": 1}, "at": [[0, 0, 0], [1, 0, 0]]},
                {"opening": {"faces": ["F2:a"]}}]})
            ),
            [
                "opening 1 at a point @-",
                "opening 1 at a point @-",
                "opening 0 @-"
            ]
        );
    }
}
