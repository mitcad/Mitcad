// SPDX-License-Identifier: MIT
//! What named a part's faces, edges and mount frames after the part is made
//! from another source in its place (mitcad#7465, `build_edit` with
//! `part`). The component, its occurrences and its derived part stay, so
//! only names under that feature change: the faces of its section
//! (`F7:part(...)`, named after the source's own) and its mount frames
//! (`F7:mount(slot_x+_1)`). Its ends are `F7:end_a` and `F7:end_b` before
//! and after.
//!
//! - A mount frame goes to the new part's frame of the same name, as Replace
//!   Component pairs them ([`frames::pair_frames`]); one without its name to
//!   a frame of its kind on the same side, those left taken in their order
//!   across the side, and told apart ([`ReplaceMatch::Order`]) when the two
//!   sides do not have as many. What stands centred on a side stays centred
//!   ([`Document::follow_swapped_parts`]'s `centred`).
//! - A face goes to what it is in the section ([`Role`]): the side it is
//!   on, the corner, the slot and which of the slot's faces. One that is
//!   none of these goes by its place, as Replace Component matches faces.
//!   A name alone is no match: another source's face of the same name may
//!   be anywhere. It is one between two rows or versions of one design.
//! - An edge or a vertex goes with its faces where the new part has it so,
//!   else by its place.
//!
//! What has no counterpart is marked as Replace Component marks it: a face
//! no face is ([`FaceName::replaced`]), so that its feature stays and
//! fails until it is given other geometry; a mount frame keeps its name,
//! which the part no longer has.

use std::cell::RefCell;

use super::frames::{Frame, in_words, pair_frames};
use super::picks::{parse_name, slot_name};
use super::*;
use crate::document::save_component::{edit_def, rename_picks, rename_value};
use crate::kernel::BoundingBox;
use crate::recompute::Change;

/// The role of a derived part's faces that are named after its source's.
const PART_ROLE: &str = "part";

/// A part as it is made at its own feature: its bodies and frames, before
/// anything else of the design changed them.
#[derive(Debug, Clone)]
pub struct PartShape<S> {
    pub component: ComponentUid,
    pub part: FeatureUid,
    /// The design's source it is made from.
    pub source: crate::build::SourceId,
    pub bodies: Vec<(BodyUid, S)>,
    /// Its mount frames and the middles of its sides, by name.
    pub frames: BTreeMap<String, Transform>,
    /// The frames' kinds (`end`, `slot`, `face`, `side`), by name.
    pub kinds: BTreeMap<String, String>,
    pub bounds: Option<BoundingBox>,
}

/// Whether a direction is another's, both unit vectors.
fn along(a: Vec3, b: Vec3) -> bool {
    dot(a, b) > 1.0 - 1e-6
}

impl<S> PartShape<S> {
    fn frame_z(&self, name: &str) -> Option<Vec3> {
        Some(crate::build::geometry::z_axis(self.frames.get(name)?))
    }

    /// How far a frame is from the middle of the section, across its side.
    fn across(&self, name: &str) -> Option<f64> {
        let frame = self.frames.get(name)?;
        let bounds = self.bounds?;
        let middle: Vec3 = std::array::from_fn(|i| (bounds.min[i] + bounds.max[i]) / 2.0);
        let across = cross(
            crate::build::geometry::z_axis(frame),
            crate::build::geometry::x_axis(frame),
        );
        Some(dot(sub(frame.translation, middle), across))
    }

    fn is_centred(&self, name: &str) -> bool {
        self.across(name).is_some_and(|a| a.abs() <= TOLERANCE)
    }

    fn kind(&self, name: &str) -> &str {
        self.kinds.get(name).map_or("", String::as_str)
    }
}

/// Where the frames of `old` go among those of `new`, by name.
type FramePairs = BTreeMap<String, (String, ReplaceMatch)>;

/// The frames of `old` with those of `new` that stand for them (see the
/// module documentation).
fn pair_part_frames<S>(old: &PartShape<S>, new: &PartShape<S>) -> FramePairs {
    // One name of a kind on one side, as Replace Component's frames.
    let pair = |olds: &[&String], news: &[&String]| -> Vec<(String, String, ReplaceMatch)> {
        let list = |names: &[&String]| -> Vec<Frame> {
            (1..)
                .zip(names)
                .map(|(i, name)| Frame {
                    at: (Vec::new(), FeatureUid(i)),
                    name: (*name).clone(),
                })
                .collect()
        };
        let (olds, news) = (list(olds), list(news));
        let pairs = pair_frames(&olds, &news, &|_| Some((Vec::new(), ReplaceMatch::Name)));
        olds.iter()
            .filter_map(|o| {
                let to = pairs.get(&o.at)?;
                let new = news.iter().find(|n| n.at == to.at)?;
                Some((o.name.clone(), new.name.clone(), to.how))
            })
            .collect()
    };
    let mut out: FramePairs = pair(
        &old.frames.keys().collect::<Vec<_>>(),
        &new.frames.keys().collect::<Vec<_>>(),
    )
    .into_iter()
    .filter(|(_, _, how)| *how != ReplaceMatch::Order)
    .map(|(from, to, how)| (from, (to, how)))
    .collect();
    let mut taken: BTreeSet<String> = out.values().map(|(to, _)| to.clone()).collect();
    // Those left, of one kind on one side, in their order across it.
    let side_of = |shape: &PartShape<S>, name: &str, z: Vec3, kind: &str| {
        shape.kind(name) == kind && shape.frame_z(name).is_some_and(|d| along(d, z))
    };
    let on_side = |shape: &PartShape<S>, z: Vec3, kind: &str| -> Vec<String> {
        let mut names: Vec<String> = shape
            .frames
            .keys()
            .filter(|n| side_of(shape, n, z, kind))
            .cloned()
            .collect();
        names.sort_by(|a, b| {
            let at = |n: &str| shape.across(n).unwrap_or(0.0);
            at(a).total_cmp(&at(b))
        });
        names
    };
    let left: Vec<String> = old
        .frames
        .keys()
        .filter(|n| !out.contains_key(*n))
        .cloned()
        .collect();
    for name in left {
        if out.contains_key(&name) {
            continue;
        }
        let Some(z) = old.frame_z(&name) else {
            continue;
        };
        // The middle of a side goes to what is in its middle now.
        if old.kind(&name) == "side" {
            if let Some(to) = centred_on(new, z) {
                out.insert(name, (to, ReplaceMatch::Geometry));
            }
            continue;
        }
        let kind = old.kind(&name).to_owned();
        let (olds, news) = (on_side(old, z, &kind), on_side(new, z, &kind));
        let how = if olds.len() == news.len() {
            ReplaceMatch::Geometry
        } else {
            ReplaceMatch::Order
        };
        let olds: Vec<&String> = olds.iter().filter(|n| !out.contains_key(*n)).collect();
        let news: Vec<&String> = news.iter().filter(|n| !taken.contains(*n)).collect();
        let found = pair(&olds, &news);
        for (from, to, _) in found {
            taken.insert(to.clone());
            out.insert(from, (to, how));
        }
    }
    out
}

/// The frame of `shape` in the middle of its side facing `z`: a slot or a
/// face frame there, else the side's middle between its slots.
fn centred_on<S>(shape: &PartShape<S>, z: Vec3) -> Option<String> {
    let on = |kinds: &[&str]| {
        shape
            .frames
            .keys()
            .find(|n| {
                kinds.contains(&shape.kind(n))
                    && shape.frame_z(n).is_some_and(|d| along(d, z))
                    && shape.is_centred(n)
            })
            .cloned()
    };
    on(&["slot", "face"]).or_else(|| on(&["side"]))
}

/// Which of a slot's faces one is, and on which side of the slot's middle
/// (0: in it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotFace {
    /// Faces out through the opening: the slot's bottom.
    Bottom,
    /// Faces in, behind the opening: the back of a lip.
    Back(i8),
    /// Across the slot: the opening's side or the channel's.
    Wall(i8),
    /// Slanted, on that side.
    Slanted(i8),
}

/// What a face is in a part's section.
#[derive(Debug, Clone, PartialEq)]
enum Role {
    /// On the outer side that faces this way.
    Side(Vec3),
    /// The rounding or the chamfer of the outer corner, by the signs of its
    /// x and y.
    Corner(i8, i8),
    /// A face of the slot whose frame is this one.
    Slot(String, SlotFace),
}

/// A face of a part with its role, and its middle.
struct SectionFace {
    candidate: Candidate,
    role: Option<Role>,
    /// Across its side or, on a slot, in from its opening: what orders the
    /// faces of one role.
    order: f64,
}

/// The sign of a distance, 0 within the tolerance.
fn side_sign(v: f64) -> i8 {
    if v.abs() <= TOLERANCE {
        0
    } else if v > 0.0 {
        1
    } else {
        -1
    }
}

/// The role of a face with the surface `place` and the middle `middle` in
/// the section of `shape`, and what orders it among the faces of its role.
fn role_of<S>(shape: &PartShape<S>, place: Option<&Place>, middle: Vec3) -> Option<(Role, f64)> {
    let Some(Place::Surface(surface)) = place else {
        return None;
    };
    let bounds = shape.bounds?;
    let sign = |i: usize, v: f64| -> i8 {
        if v > (bounds.min[i] + bounds.max[i]) / 2.0 {
            1
        } else {
            -1
        }
    };
    match surface {
        SurfaceGeometry::Plane { origin, normal } => {
            let n = unit(*normal)?;
            // Along the part: its ends, by their own names.
            if n[2].abs() > 1e-6 {
                return None;
            }
            let outer = bounds
                .corners()
                .map(|c| dot(c, n))
                .fold(f64::NEG_INFINITY, f64::max);
            if (outer - dot(*origin, n)).abs() <= TOLERANCE {
                let across = cross([0.0, 0.0, 1.0], n);
                return Some((Role::Side(n), dot(middle, across)));
            }
            // The chamfer of an outer corner cuts both sides, its middle
            // half way between the two cuts.
            if n[0].abs() > 1e-6 && n[1].abs() > 1e-6 {
                let (sx, sy) = (sign(0, middle[0]), sign(1, middle[1]));
                let leg = |i: usize, s: i8| {
                    let outer = if s > 0 { bounds.max[i] } else { bounds.min[i] };
                    (outer - middle[i]) * n[i]
                };
                if n[0] * f64::from(sx) > 0.0
                    && n[1] * f64::from(sy) > 0.0
                    && near(leg(0, sx), leg(1, sy))
                {
                    return Some((Role::Corner(sx, sy), 0.0));
                }
            }
            let slot = slot_at(shape, middle)?;
            let frame = shape.frames.get(&slot)?;
            let (x, z) = (
                crate::build::geometry::x_axis(frame),
                crate::build::geometry::z_axis(frame),
            );
            let y = cross(z, x);
            let rel = sub(middle, frame.translation);
            let (depth, across) = (-dot(rel, z), side_sign(dot(rel, y)));
            let face = if along(n, z) {
                SlotFace::Bottom
            } else if along(n, [-z[0], -z[1], -z[2]]) {
                SlotFace::Back(across)
            } else if dot(n, y).abs() > 1.0 - 1e-6 {
                SlotFace::Wall(across)
            } else {
                SlotFace::Slanted(across)
            };
            Some((Role::Slot(slot, face), depth))
        }
        // A rounding of an outer corner reaches both sides.
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } if parallel(*axis, [0.0, 0.0, 1.0]) => {
            let (sx, sy) = (sign(0, origin[0]), sign(1, origin[1]));
            let reaches = |i: usize, s: i8| {
                let outer = if s > 0 { bounds.max[i] } else { bounds.min[i] };
                near(origin[i] + f64::from(s) * radius, outer)
            };
            (reaches(0, sx) && reaches(1, sy)).then_some((Role::Corner(sx, sy), 0.0))
        }
        _ => None,
    }
}

/// The slot a point of the section is in: that of the nearest side with
/// slots, of its slots the nearest across it.
fn slot_at<S>(shape: &PartShape<S>, point: Vec3) -> Option<String> {
    shape
        .frames
        .iter()
        .filter(|(name, _)| shape.kind(name) == "slot")
        .map(|(name, frame)| {
            let (x, z) = (
                crate::build::geometry::x_axis(frame),
                crate::build::geometry::z_axis(frame),
            );
            let rel = sub(point, frame.translation);
            let depth = -dot(rel, z);
            (name, depth, dot(rel, cross(z, x)).abs())
        })
        .min_by(|a, b| {
            if near(a.1, b.1) {
                a.2.total_cmp(&b.2)
            } else {
                a.1.total_cmp(&b.1)
            }
        })
        .map(|(name, ..)| name.clone())
}

/// A name's new text and how it was matched; None: marked.
type Renamed = (String, Option<ReplaceMatch>);

/// What the names under one part become.
struct PartNames {
    part: FeatureUid,
    component: ComponentUid,
    /// Its section's faces, by their text without the pieces later features
    /// split them in.
    faces: HashMap<String, (FaceName, Option<ReplaceMatch>)>,
    /// The edges and vertices of its faces alone that do not go by their
    /// faces' new names.
    elements: HashMap<String, Renamed>,
    frames: FramePairs,
    /// For what stands centred on a side.
    centred: FramePairs,
    /// The part's frames before.
    known: BTreeSet<String>,
}

impl PartNames {
    /// Whether a face is one of the part's section.
    fn is_ours(&self, face: &FaceName) -> bool {
        face.feature == self.part && face.role == PART_ROLE
    }

    /// The new name of a face: the part's own, or another's with the part's
    /// inside its name. None: it stays.
    fn face(&self, face: &FaceName) -> Option<(FaceName, Option<ReplaceMatch>)> {
        if self.is_ours(face) {
            let whole = FaceName {
                split: Vec::new(),
                ..face.clone()
            };
            let (new, how) = self.faces.get(&whole.to_string())?;
            let new = FaceName {
                split: face.split.clone(),
                ..new.clone()
            };
            return Some((new, *how));
        }
        // A derived part's and a replaced face's keys name ids of elsewhere.
        if face.role == PART_ROLE || face.role == crate::topo::REPLACED_ROLE {
            return None;
        }
        let (key, how) = match face.key.as_ref()? {
            RoleKey::Face(inner) => {
                let (new, how) = self.face(inner)?;
                (RoleKey::Face(Box::new(new)), how)
            }
            RoleKey::Edge(edge) => {
                let (new, how) = self.edge(edge)?;
                (RoleKey::Edge(Box::new(new)), how)
            }
            RoleKey::Vertex(vertex) => {
                let (new, how) = self.vertex(vertex)?;
                (RoleKey::Vertex(Box::new(new)), how)
            }
            _ => return None,
        };
        let new = FaceName {
            key: Some(key),
            ..face.clone()
        };
        Some((new, how))
    }

    /// The new names of an edge's or a vertex's faces, and the less sure of
    /// their matches; None when none of them changes.
    fn faces_of(&self, faces: &[FaceName]) -> Option<(Vec<FaceName>, Option<ReplaceMatch>)> {
        let new: Vec<_> = faces.iter().map(|f| self.face(f)).collect();
        if new.iter().all(Option::is_none) {
            return None;
        }
        let mut how = Some(ReplaceMatch::Name);
        for (_, matched) in new.iter().flatten() {
            how = how.zip(*matched).map(|(a, b)| a.max(b));
        }
        let names = new
            .into_iter()
            .zip(faces)
            .map(|(n, old)| n.map_or_else(|| old.clone(), |(n, _)| n))
            .collect();
        Some((names, how))
    }

    fn edge(&self, edge: &EdgeName) -> Option<(EdgeName, Option<ReplaceMatch>)> {
        if let Some((text, how)) = self.elements.get(&edge.to_string()) {
            return Some((text.parse().ok()?, *how));
        }
        let (faces, how) = self.faces_of(edge.faces())?;
        let [a, b] = <[FaceName; 2]>::try_from(faces).ok()?;
        let new = EdgeName::new(a, b);
        let new = match edge.index {
            Some(k) => new.with_index(k),
            None => new,
        };
        Some((new, how))
    }

    fn vertex(&self, vertex: &VertexName) -> Option<(VertexName, Option<ReplaceMatch>)> {
        if let Some((text, how)) = self.elements.get(&vertex.to_string()) {
            return Some((text.parse().ok()?, *how));
        }
        let (faces, how) = self.faces_of(vertex.faces())?;
        let new = VertexName::new(faces)?;
        let new = match vertex.index {
            Some(k) => new.with_index(k),
            None => new,
        };
        Some((new, how))
    }

    /// The name of a mount frame of the part in a reference's text.
    fn frame_in<'t>(&self, text: &'t str) -> Option<&'t str> {
        text.strip_prefix(&self.part.to_string())?
            .strip_prefix(":mount(")?
            .strip_suffix(')')
    }

    /// What a mount frame becomes; None within: it is marked.
    fn frame(&self, name: &str, centred: bool) -> Option<Option<&(String, ReplaceMatch)>> {
        self.known.contains(name).then(|| {
            self.centred
                .get(name)
                .filter(|_| centred)
                .or_else(|| self.frames.get(name))
        })
    }

    /// The new text of a reference that names something of the part.
    fn text(&self, text: &str, centred: bool) -> Option<Renamed> {
        if let Some(name) = self.frame_in(text) {
            return Some(match self.frame(name, centred)? {
                Some((to, how)) => (format!("{}:mount({to})", self.part), Some(*how)),
                None => (text.to_owned(), None),
            });
        }
        match parse_name(text)? {
            TopoName::Face(face) => self.face(&face).map(|(f, how)| (f.to_string(), how)),
            TopoName::Edge(edge) => self.edge(&edge).map(|(e, how)| (e.to_string(), how)),
            TopoName::Vertex(vertex) => self.vertex(&vertex).map(|(v, how)| (v.to_string(), how)),
        }
    }

    /// A junction's id (`C5:end_a|C3:slot_x+_1`) with the part's frames
    /// renamed; None where it stays.
    fn junction(&self, id: &str) -> Option<String> {
        let mut changed = false;
        let sides: Vec<String> = id
            .split('|')
            .map(|side| {
                let to = side
                    .split_once(':')
                    .filter(|(c, _)| c.parse() == Ok(self.component))
                    .and_then(|(c, name)| Some((c, name, self.frame(name, false)??)));
                match to {
                    Some((c, name, (new, _))) if new != name => {
                        changed = true;
                        format!("{c}:{new}")
                    }
                    _ => side.to_owned(),
                }
            })
            .collect();
        changed.then(|| sides.join("|"))
    }

    /// What became of a reference, in words.
    fn message(&self, old: &str, new: &str, how: Option<ReplaceMatch>) -> String {
        let frame = self.frame_in(old).map(in_words);
        let word = if frame.is_some() {
            "mount frame"
        } else {
            name_word(old)
        };
        match (how, frame) {
            (Some(ReplaceMatch::Order), Some(frame)) => {
                let to = self.frame_in(new).map(in_words).unwrap_or_default();
                format!(
                    "the new part has no mount frame {frame}; its mount frame {to} takes its \
                     place, matched by order: check that it is the right one"
                )
            }
            (Some(ReplaceMatch::Name), _) => {
                format!("its {word} is the new part's {word} of the same name")
            }
            (Some(_), _) => {
                format!("its {word} is the new part's {word} at the same place in its section")
            }
            (None, Some(frame)) => format!(
                "the new part has no mount frame for {frame}; it stays, marked as broken, until \
                 it is given new geometry"
            ),
            (None, None) => format!(
                "the new part has no {word} that stands for the old one's; it stays, marked as \
                 broken, until it is given new geometry"
            ),
        }
    }
}

/// A junction's id with the frames of all the parts renamed; None where it
/// stays.
fn rename_junction(names: &[PartNames], id: &str) -> Option<String> {
    if !id.contains('|') {
        return None;
    }
    let mut now: Option<String> = None;
    for part in names {
        if let Some(new) = part.junction(now.as_deref().unwrap_or(id)) {
            now = Some(new);
        }
    }
    now
}

/// The names of a part's own section in the texts of a design.
#[derive(Default)]
struct Named {
    faces: BTreeMap<String, FaceName>,
    edges: BTreeMap<String, EdgeName>,
    vertices: BTreeMap<String, VertexName>,
}

impl Named {
    fn read_face(&mut self, face: &FaceName, part: FeatureUid) {
        if face.role == PART_ROLE {
            if face.feature == part {
                let whole = FaceName {
                    split: Vec::new(),
                    ..face.clone()
                };
                self.faces.insert(whole.to_string(), whole);
            }
            return;
        }
        if face.role == crate::topo::REPLACED_ROLE {
            return;
        }
        match &face.key {
            Some(RoleKey::Face(inner)) => self.read_face(inner, part),
            Some(RoleKey::Edge(edge)) => self.read_edge(edge, part),
            Some(RoleKey::Vertex(vertex)) => self.read_vertex(vertex, part),
            _ => {}
        }
    }

    /// Whether every face is one the part itself makes, one at least of
    /// them its section's: the part alone has the edge or the vertex then.
    fn whole(faces: &[FaceName], part: FeatureUid) -> bool {
        faces
            .iter()
            .all(|f| f.feature == part && f.split.is_empty())
            && faces.iter().any(|f| f.role == PART_ROLE)
    }

    fn read_edge(&mut self, edge: &EdgeName, part: FeatureUid) {
        for face in edge.faces() {
            self.read_face(face, part);
        }
        if Self::whole(edge.faces(), part) {
            self.edges.insert(edge.to_string(), edge.clone());
        }
    }

    fn read_vertex(&mut self, vertex: &VertexName, part: FeatureUid) {
        for face in vertex.faces() {
            self.read_face(face, part);
        }
        if Self::whole(vertex.faces(), part) {
            self.vertices.insert(vertex.to_string(), vertex.clone());
        }
    }

    fn read(&mut self, text: &str, part: FeatureUid) {
        match parse_name(text) {
            Some(TopoName::Face(face)) => self.read_face(&face, part),
            Some(TopoName::Edge(edge)) => self.read_edge(&edge, part),
            Some(TopoName::Vertex(vertex)) => self.read_vertex(&vertex, part),
            None => {}
        }
    }
}

/// The parts of a definition's JSON form a row is given for, each with its
/// name for people and its fields alone (with the definition's type, which
/// tells what in them is a reference).
fn slots(value: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    let Some(fields) = value.as_object() else {
        return Vec::new();
    };
    let kind = fields.get("type").cloned().unwrap_or_default();
    let alone = |key: &str, item: serde_json::Value| {
        let mut part = serde_json::Map::new();
        part.insert("type".to_owned(), kind.clone());
        part.insert(key.to_owned(), item);
        serde_json::Value::Object(part)
    };
    let mut out = Vec::new();
    for (key, item) in fields.iter().filter(|(key, _)| *key != "type") {
        match item {
            serde_json::Value::Array(items) if items.len() > 1 => {
                for (i, item) in items.iter().enumerate() {
                    let one = serde_json::Value::Array(vec![item.clone()]);
                    out.push((slot_name(key, Some(i)), alone(key, one)));
                }
            }
            _ => out.push((slot_name(key, None), alone(key, item.clone()))),
        }
    }
    out
}

impl<K: Kernel> Document<K> {
    /// A Build part as its own feature makes it now; None for a component
    /// that is none, or whose part failed.
    pub fn part_shape(&self, component: ComponentUid) -> Option<PartShape<K::Shape>> {
        let info = self.part_info(component)?;
        let (part, source) = (info.part?, info.def.as_ref()?.source);
        let result = self.feature_result(part)?;
        let output = result.output.as_ref().filter(|_| result.status.is_ok())?;
        let bodies: Vec<(BodyUid, K::Shape)> = output
            .changes
            .iter()
            .filter_map(|change| match change {
                Change::Set(uid, shape) => Some((*uid, shape.value.clone())),
                Change::Remove(_) => None,
            })
            .collect();
        let shapes: Vec<K::Shape> = bodies.iter().map(|(_, s)| s.clone()).collect();
        let bounds = crate::features::derived_part::bounds_of(self.kernel(), &shapes);
        let frames: BTreeMap<String, Transform> = info
            .middles
            .iter()
            .chain(&info.mounts)
            .map(|(name, t)| (name.clone(), *t))
            .collect();
        let kinds = frames
            .keys()
            .map(|name| (name.clone(), info.frame_kind(name)))
            .collect();
        Some(PartShape {
            component,
            part,
            source,
            bodies,
            frames,
            kinds,
            bounds,
        })
    }

    /// Re-points everything that names the faces, edges and mount frames of
    /// the parts `before`, which are made from another source, row or
    /// values since, to those of the parts as they are now (see the module
    /// documentation), as one undo step named `label`: the features'
    /// definitions, the Build records, the bodies' face appearances and the
    /// stores beside the timeline. `centred` are the features (joints and
    /// bound lengths) of what stands with its axis in the middle of a side,
    /// where it stays though the side has other slots now.
    ///
    /// Each reference is answered with what became of it, in timeline
    /// order. Every part is read before any reference changes, so the
    /// order of `before` makes no difference.
    pub fn follow_swapped_parts(
        &mut self,
        before: &[PartShape<K::Shape>],
        centred: &BTreeSet<FeatureUid>,
        label: &str,
    ) -> Result<Vec<ReplacedReference>, ModelError> {
        let mut names = Vec::with_capacity(before.len());
        for old in before {
            let new = self.part_shape(old.component).ok_or_else(|| {
                invalid(format!(
                    "{} could not be made of the new part",
                    self.state.assembly.name(old.component)
                ))
            })?;
            names.push(self.part_names(old, &new)?);
        }
        let find = |text: &str, centred: bool| -> Option<(Renamed, &PartNames)> {
            names
                .iter()
                .find_map(|n| n.text(text, centred).map(|to| (to, n)))
        };
        // A text may name several of the parts (an edge between two bodies
        // joined later): each renames its own.
        let rename = |text: &str, centred: bool| -> Option<Renamed> {
            let mut now: Option<Renamed> = None;
            for part in &names {
                let from = now.as_ref().map_or(text, |(t, _)| t.as_str());
                if let Some((to, how)) = part.text(from, centred) {
                    let how = match &now {
                        Some((_, before)) => before.zip(how).map(|(a, b)| a.max(b)),
                        None => how,
                    };
                    now = Some((to, how));
                }
            }
            now
        };
        let mut rows = Vec::new();
        let mut edits: Vec<(FeatureUid, FeatureDef)> = Vec::new();
        for entry in &self.state.features {
            let centred = centred.contains(&entry.uid);
            let mut found: Vec<ReplacedReference> = Vec::new();
            let edited = edit_def(&entry.def, &mut |value| {
                let mut seen = BTreeSet::new();
                for (slot, mut part) in slots(value) {
                    crate::def_json::walk_references(&mut part, &mut |text| {
                        if let Some((_, by)) = find(text, centred)
                            && let Some((to, matched)) = rename(text, centred)
                            && seen.insert((slot.clone(), text.clone()))
                        {
                            found.push(ReplacedReference {
                                feature: Some(entry.uid),
                                drawing: None,
                                feature_name: entry.name.clone(),
                                slot: slot.clone(),
                                matched,
                                message: by.message(text, &to, matched),
                            });
                        }
                        false
                    });
                }
                rename_value(value, &|text| {
                    rename(text, centred)
                        .map(|(to, _)| to)
                        .or_else(|| rename_junction(&names, text))
                })
            })?;
            if let Some(def) = edited {
                edits.push((entry.uid, def));
            }
            rows.extend(found);
        }
        self.apply(|state| {
            for (uid, def) in edits {
                let position = state.require(uid)?;
                let entry = FeatureEntry {
                    def,
                    ..(*state.features[position]).clone()
                };
                state.features[position] = Arc::new(entry);
            }
            let plain = |text: &str| rename(text, false).map(|(to, _)| to);
            for annotation in &mut state.annotations {
                rename_picks(annotation, &plain)?;
            }
            for attributes in state.body_attributes.values_mut() {
                attributes.rename_faces(&plain);
            }
            for component in &mut state.assembly.components {
                let Some(record) = component.build.as_mut() else {
                    continue;
                };
                for kept in [
                    &mut record.points,
                    &mut record.spacing,
                    &mut record.framing,
                    &mut record.mount,
                ]
                .into_iter()
                .flatten()
                {
                    rename_value(kept, &plain);
                }
                if let Some(id) = &mut record.junction
                    && let Some(new) = rename_junction(&names, id)
                {
                    *id = new;
                }
            }
            state.follow(&Follow::Renamed(&|value: &mut serde_json::Value| {
                rename_value(value, &plain)
            }));
            Ok((label.to_owned(), rows))
        })
    }

    /// What the names under a part become, as it was (`old`) and as it is
    /// (`new`).
    fn part_names(
        &self,
        old: &PartShape<K::Shape>,
        new: &PartShape<K::Shape>,
    ) -> Result<PartNames, ModelError> {
        let named = self.named_of_part(old.part)?;
        let frames = pair_part_frames(old, new);
        let centred = old
            .frames
            .keys()
            .filter(|n| matches!(old.kind(n), "slot" | "face" | "side") && old.is_centred(n))
            .filter_map(|name| {
                let to = centred_on(new, old.frame_z(name)?)?;
                let how = if to == *name {
                    ReplaceMatch::Name
                } else {
                    ReplaceMatch::Geometry
                };
                Some((name.clone(), (to, how)))
            })
            .collect();
        let mut names = PartNames {
            part: old.part,
            component: old.component,
            faces: HashMap::new(),
            elements: HashMap::new(),
            frames,
            centred,
            known: old.frames.keys().cloned().collect(),
        };
        if named.faces.is_empty() {
            return Ok(names);
        }
        let olds = self.section_faces(old);
        let news = self.section_faces(new);
        for (text, face) in &named.faces {
            // Not one of the part's faces before either: it is broken by
            // something else, and stays so.
            if !olds.iter().any(|o| o.candidate.names.contains(text)) {
                continue;
            }
            let to = self.match_section_face(old, new, &olds, &news, face, &names.frames);
            let to = match to {
                Some((face, how)) => (face, Some(how)),
                None => (FaceName::replaced(old.part, face.clone()), None),
            };
            names.faces.insert(text.clone(), to);
        }
        self.match_section_edges(old, new, &named, &mut names);
        Ok(names)
    }

    /// The faces, edges and vertices of the part `part`'s own that the
    /// design names anywhere.
    fn named_of_part(&self, part: FeatureUid) -> Result<Named, ModelError> {
        let named = RefCell::new(Named::default());
        let read = |value: &mut serde_json::Value| {
            crate::def_json::read_references(value, &mut |text| {
                named.borrow_mut().read(text, part)
            });
            false
        };
        for entry in &self.state.features {
            edit_def(&entry.def, &mut |value| read(value))?;
        }
        // The stores, on a copy, which the walk asks for; none changes.
        let mut state = self.state.clone();
        state.follow(&Follow::Renamed(&read));
        for annotation in &mut state.annotations {
            super::super::save_component::change_picks(annotation, &read)?;
        }
        for attributes in state.body_attributes.values_mut() {
            attributes.rename_faces(&|text| {
                named.borrow_mut().read(text, part);
                None
            });
        }
        for component in &mut state.assembly.components {
            let Some(record) = component.build.as_mut() else {
                continue;
            };
            for kept in [&mut record.points, &mut record.spacing, &mut record.mount]
                .into_iter()
                .flatten()
            {
                read(kept);
            }
        }
        Ok(named.into_inner())
    }

    /// The faces of a part with what each is in its section.
    fn section_faces(&self, shape: &PartShape<K::Shape>) -> Vec<SectionFace> {
        let kernel = self.kernel();
        let mut out = Vec::new();
        for (body, solid) in &shape.bodies {
            // A face's middle: that of the points spread over it.
            let middles: HashMap<String, Vec3> = kernel
                .face_points(solid)
                .unwrap_or_default()
                .into_iter()
                .filter(|f| !f.points.is_empty())
                .map(|f| {
                    #[allow(clippy::cast_precision_loss)]
                    let n = f.points.len() as f64;
                    let sum = f
                        .points
                        .iter()
                        .fold([0.0; 3], |s: Vec3, p| std::array::from_fn(|i| s[i] + p[i]));
                    (f.name, sum.map(|v| v / n))
                })
                .collect();
            for mut candidate in face_candidates(kernel, *body, solid) {
                // Not described: no place.
                if matches!(
                    candidate.place,
                    Some(Place::Surface(SurfaceGeometry::Other { .. }))
                ) {
                    candidate.place = None;
                }
                let on = match &candidate.place {
                    Some(Place::Surface(SurfaceGeometry::Plane { origin, .. })) => *origin,
                    _ => [0.0; 3],
                };
                let middle = candidate
                    .names
                    .iter()
                    .find_map(|n| middles.get(n))
                    .copied()
                    .unwrap_or(on);
                let role = role_of(shape, candidate.place.as_ref(), middle);
                out.push(SectionFace {
                    candidate,
                    order: role.as_ref().map_or(0.0, |(_, order)| *order),
                    role: role.map(|(role, _)| role),
                });
            }
        }
        out
    }

    /// The face of `new` that stands for `face` of `old`.
    fn match_section_face(
        &self,
        old: &PartShape<K::Shape>,
        new: &PartShape<K::Shape>,
        olds: &[SectionFace],
        news: &[SectionFace],
        face: &FaceName,
        frames: &FramePairs,
    ) -> Option<(FaceName, ReplaceMatch)> {
        let text = face.to_string();
        let has = |f: &&SectionFace| f.candidate.names.contains(&text);
        let was = olds.iter().find(has);
        let same_name = news.iter().find(has);
        let of = |f: &SectionFace| match &f.candidate.element {
            Element::Face(face) => Some(face.clone()),
            _ => None,
        };
        let place = was.and_then(|w| w.candidate.place.as_ref());
        // One design in another row or version: its own name for the face,
        // where that is still the same kind of face with the same role.
        if let Some(named) = same_name
            && compatible(place, named.candidate.place.as_ref())
        {
            let role = |f: Option<&SectionFace>| f.and_then(|f| self.role_after(f, frames));
            let kept = old.source == new.source
                || place.is_none()
                || same_or_unknown(place, named.candidate.place.as_ref());
            if kept && (place.is_none() || role(was) == named.role) {
                return Some((face.clone(), ReplaceMatch::Name));
            }
        }
        let was = was?;
        let Some(role) = self.role_after(was, frames) else {
            // Nothing the section names: by its place alone, unless it is a
            // slot's face whose slot has no counterpart.
            if was.role.is_some() {
                return None;
            }
            let place = place?;
            return [false, true].into_iter().find_map(|loose| {
                news.iter()
                    .find(|n| {
                        n.candidate
                            .place
                            .as_ref()
                            .is_some_and(|p| same_place(place, p, loose))
                    })
                    .and_then(of)
                    .map(|f| (f, ReplaceMatch::Geometry))
            });
        };
        // The faces of that role on both, in their order.
        let ordered = |faces: &mut Vec<&SectionFace>| {
            faces.sort_by(|a, b| a.order.total_cmp(&b.order));
        };
        let mut mine: Vec<&SectionFace> = olds.iter().filter(|o| o.role == was.role).collect();
        let mut theirs: Vec<&SectionFace> = news
            .iter()
            .filter(|n| same_role(n.role.as_ref(), &role))
            .collect();
        ordered(&mut mine);
        ordered(&mut theirs);
        let rank = mine.iter().position(|o| std::ptr::eq(*o, was))?;
        let to = if mine.len() == theirs.len() {
            theirs.get(rank).copied()
        } else {
            match &role {
                // One side is one plane: the piece of it nearest across.
                Role::Side(_) => theirs.iter().copied().min_by(|a, b| {
                    let off = |f: &SectionFace| (f.order - was.order).abs();
                    off(a).total_cmp(&off(b))
                }),
                Role::Corner(..) => theirs.first().copied(),
                // The one nearest the opening is that in both.
                Role::Slot(..) if rank == 0 => theirs.first().copied(),
                Role::Slot(..) => None,
            }
        };
        to.and_then(of).map(|f| (f, ReplaceMatch::Geometry))
    }

    /// A face's role with its slot as the new part names it; None when it
    /// has none, or its slot no counterpart.
    fn role_after(&self, face: &SectionFace, frames: &FramePairs) -> Option<Role> {
        match face.role.as_ref()? {
            Role::Slot(name, which) => {
                let (to, _) = frames.get(name)?;
                Some(Role::Slot(to.clone(), *which))
            }
            role => Some(role.clone()),
        }
    }

    /// Where the edges and vertices of the part's own faces go that do not
    /// go with their faces: the new part has none between those faces.
    fn match_section_edges(
        &self,
        old: &PartShape<K::Shape>,
        new: &PartShape<K::Shape>,
        named: &Named,
        names: &mut PartNames,
    ) {
        let kernel = self.kernel();
        let elements: Vec<Element> = named
            .edges
            .values()
            .cloned()
            .map(Element::Edge)
            .chain(named.vertices.values().cloned().map(Element::Vertex))
            .collect();
        let candidates = |edges: bool| -> Vec<Candidate> {
            new.bodies
                .iter()
                .flat_map(|(body, shape)| {
                    if edges {
                        edge_candidates(kernel, *body, shape)
                    } else {
                        vertex_candidates(kernel, *body, shape)
                    }
                })
                .collect()
        };
        let edges = if named.edges.is_empty() {
            Vec::new()
        } else {
            candidates(true)
        };
        let vertices = if named.vertices.is_empty() {
            Vec::new()
        } else {
            candidates(false)
        };
        for element in elements {
            let (list, with_faces) = match &element {
                Element::Edge(edge) => (
                    &edges,
                    names.edge(edge).map(|(e, how)| (e.to_string(), how)),
                ),
                Element::Vertex(vertex) => (
                    &vertices,
                    names.vertex(vertex).map(|(v, how)| (v.to_string(), how)),
                ),
                Element::Face(_) => continue,
            };
            // None listed: the kernel does not tell, the faces decide.
            if list.is_empty()
                || with_faces.as_ref().is_some_and(|(to, how)| {
                    how.is_some() && list.iter().any(|c| c.names.contains(to))
                })
            {
                continue;
            }
            let place = old
                .bodies
                .iter()
                .find_map(|(_, shape)| element.place(kernel, shape));
            let at = place.as_ref().and_then(|place| {
                list.iter().find(|c| {
                    c.place
                        .as_ref()
                        .is_some_and(|p| same_place(place, p, false))
                })
            });
            let to = match at {
                Some(c) => (c.element.text(), Some(ReplaceMatch::Geometry)),
                None => {
                    let body = BodyUid::new(old.part, 0);
                    match geometry_text(&marked(&element.geom_ref(body), body)) {
                        Some(text) => (text, None),
                        None => continue,
                    }
                }
            };
            names.elements.insert(element.text(), to);
        }
    }
}

/// Whether a face of the new part has the role a face of the old one had.
fn same_role(a: Option<&Role>, b: &Role) -> bool {
    match (a, b) {
        (Some(Role::Side(a)), Role::Side(b)) => along(*a, *b),
        (Some(a), b) => a == b,
        (None, _) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame at `origin` facing `z`, its x along the part.
    fn frame(origin: Vec3, z: Vec3) -> Transform {
        crate::joints::frame(origin, [0.0, 0.0, 1.0], z)
    }

    /// A section `w` wide and high with slot frames on its +x side at
    /// `slots` across it, numbered as a library does.
    fn section(w: f64, slots: &[f64]) -> PartShape<()> {
        let mut frames = BTreeMap::from([
            ("end_a".to_owned(), frame([0.0; 3], [0.0, 0.0, -1.0])),
            (
                "end_b".to_owned(),
                frame([0.0, 0.0, 100.0], [0.0, 0.0, 1.0]),
            ),
        ]);
        for (i, at) in slots.iter().enumerate() {
            let name = format!("slot_x+_{}", i + 1);
            frames.insert(name, frame([w / 2.0, *at, 0.0], [1.0, 0.0, 0.0]));
        }
        frames.extend(crate::build::side_middles(&frames));
        let kinds = frames
            .keys()
            .map(|n| {
                let kind = n.split('_').next().unwrap_or_default();
                (n.clone(), kind.to_owned())
            })
            .collect();
        PartShape {
            component: ComponentUid(2),
            part: FeatureUid(7),
            source: crate::build::SourceId(1),
            bodies: Vec::new(),
            frames,
            kinds,
            bounds: Some(BoundingBox {
                min: [-w / 2.0, -w / 2.0, 0.0],
                max: [w / 2.0, w / 2.0, 100.0],
            }),
        }
    }

    #[test]
    fn frames_go_by_name_then_by_their_order_across_the_side() {
        let (one, two) = (section(20.0, &[0.0]), section(40.0, &[-10.0, 10.0]));
        // From two slots to one: the second has none left.
        let pairs = pair_part_frames(&two, &one);
        assert_eq!(
            pairs.get("slot_x+_1"),
            Some(&("slot_x+_1".to_owned(), ReplaceMatch::Name))
        );
        assert_eq!(pairs.get("slot_x+_2"), None);
        // The middle between the two is the one slot.
        assert_eq!(
            pairs.get("side_x+"),
            Some(&("slot_x+_1".to_owned(), ReplaceMatch::Geometry))
        );
        // What stood in the middle stays there.
        assert_eq!(
            centred_on(&two, [1.0, 0.0, 0.0]).as_deref(),
            Some("side_x+")
        );
        // Another library's names, as many slots: by their places.
        let mut other = section(40.0, &[-10.0, 10.0]);
        for (from, to) in [("slot_x+_1", "groove_2"), ("slot_x+_2", "groove_1")] {
            let at = other.frames.remove(from).unwrap();
            other.frames.insert(to.to_owned(), at);
            other.kinds.insert(to.to_owned(), "slot".to_owned());
        }
        let pairs = pair_part_frames(&two, &other);
        assert_eq!(
            pairs.get("slot_x+_1"),
            Some(&("groove_2".to_owned(), ReplaceMatch::Geometry))
        );
    }

    #[test]
    fn a_face_is_its_side_its_corner_or_its_slot_s() {
        let shape = section(20.0, &[0.0]);
        let plane =
            |origin: Vec3, normal: Vec3| Place::Surface(SurfaceGeometry::Plane { origin, normal });
        let role = |place: &Place, middle: Vec3| role_of(&shape, Some(place), middle);
        let side = [10.0, 6.0, 50.0];
        assert_eq!(
            role(&plane(side, [1.0, 0.0, 0.0]), side),
            Some((Role::Side([1.0, 0.0, 0.0]), 6.0))
        );
        let slot = |face| Role::Slot("slot_x+_1".to_owned(), face);
        let bottom = [4.0, 0.0, 50.0];
        assert_eq!(
            role(&plane(bottom, [1.0, 0.0, 0.0]), bottom),
            Some((slot(SlotFace::Bottom), 6.0))
        );
        let lip = [8.0, 4.0, 50.0];
        assert!(matches!(
            role(&plane(lip, [-1.0, 0.0, 0.0]), lip),
            Some((Role::Slot(_, SlotFace::Back(_)), depth)) if near(depth, 2.0)
        ));
        // A slot's slanted face, and a corner's chamfer.
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let slant = [5.0, 3.0, 50.0];
        assert!(matches!(
            role(&plane(slant, [s, -s, 0.0]), slant),
            Some((Role::Slot(_, SlotFace::Slanted(_)), _))
        ));
        let chamfer = [9.5, 9.5, 50.0];
        assert_eq!(
            role(&plane(chamfer, [s, s, 0.0]), chamfer),
            Some((Role::Corner(1, 1), 0.0))
        );
        // The end faces have names of their own.
        assert_eq!(role(&plane([0.0; 3], [0.0, 0.0, -1.0]), [0.0; 3]), None);
        let round = |x: f64, y: f64, radius: f64| {
            Place::Surface(SurfaceGeometry::Cylinder {
                origin: [x, y, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius,
            })
        };
        assert_eq!(
            role(&round(-8.5, 8.5, 1.5), [0.0; 3]),
            Some((Role::Corner(-1, 1), 0.0))
        );
        // A bore in the middle is no part of the section's sides.
        assert_eq!(role(&round(0.0, 0.0, 2.0), [0.0; 3]), None);
    }
}
