// SPDX-License-Identifier: MIT
//! The edges a fillet names that the file's own state before it does not
//! have, kept for the copies of a pattern that do (mitcad#3375).
//!
//! A fillet may name an edge between two faces that do not meet where the
//! fillet was made: the file rounds the others. A pattern that repeats the
//! fillet rounds the edge at the copies whose faces do meet (a fin on a
//! nut, whose top lies above the nut's cylinder at the original and below
//! its upper end at the copies). The edge is then kept in the fillet's set
//! as one rounded only where the body has it (`optional_edges`), by its
//! two faces on the replay:
//!
//! - a face the item's other edges name too is told by the replay edges
//!   found for them ([`crate::unstated_names::solve`], and the faces every
//!   such edge shares), also a face of several names (a joined one);
//! - the edge's stored curve (the edge as the input saw it) lies on both
//!   faces' surfaces, unless the design changed since;
//! - a face's name gives the operation that made it, so the feature.
//!
//! What these leave open (no face, or several that are not pieces of one)
//! keeps the edge left out, as before.
//!
//! The file need not have rounded the edge at every copy that has it: at a
//! copy where its rounding would have run into another cut of the nut, the
//! file's body still has the edge, where the two faces meet at the copy.
//! (The stored curve only tells which part of their meeting it is: it may
//! be older than the design's last change, a fin's top 0.5 mm higher since.)
//! That is read from the file's state after a circular pattern, and the
//! pattern's definition leaves the edge as it is at those copies
//! (`unrounded_edges`, [`Importer::leave_kept_edges`]).

use std::collections::BTreeMap;

use mitcad_dump::{EntityName, Fingerprint, TimelineItem, Vec3};
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::transform::Transform;
use mitcad_model::{EdgeName, FaceName, FeatureDef, FeatureUid, Kernel};
use serde_json::{Value, json};

use crate::geom;
use crate::unstated_names::{FileFace, Pair, solve};
use crate::{Candidate, Importer, InputProvenance, refs};

/// Whether `p` lies on the line or arc `curve`, between its ends, within
/// `tolerance` (mm). Never on another curve type.
fn on_curve(curve: &CurveGeometry, p: Vec3, tolerance: f64) -> bool {
    match curve {
        CurveGeometry::Line { start, end } => {
            let along = geom::sub(*end, *start);
            let length = geom::dot(along, along);
            if length <= 0.0 {
                return false;
            }
            let t = (geom::dot(geom::sub(p, *start), along) / length).clamp(0.0, 1.0);
            geom::distance(p, geom::add(*start, geom::scale(along, t))) <= tolerance
        }
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => {
            let Some(normal) = geom::unit(*normal) else {
                return false;
            };
            let from = geom::sub(p, *center);
            let height = geom::dot(from, normal);
            let out = geom::norm(geom::sub(from, geom::scale(normal, height)));
            if height.hypot(out - radius) > tolerance {
                return false;
            }
            // Its angle from the start, counter-clockwise about the normal.
            let first = geom::sub(*start, *center);
            let angle = |q: Vec3| {
                let q = geom::sub(q, *center);
                geom::dot(normal, geom::cross(first, q))
                    .atan2(geom::dot(first, q))
                    .rem_euclid(std::f64::consts::TAU)
            };
            let (at, slack) = (angle(p), tolerance / radius);
            geom::distance(*start, *end) <= tolerance
                || at <= angle(*end) + slack
                || at >= std::f64::consts::TAU - slack
        }
        CurveGeometry::Other { .. } => false,
    }
}

/// The point of an analytic surface nearest `p`; None on another surface
/// type, or where no one point is nearest (on an axis, at a centre).
fn nearest_on(surface: &SurfaceGeometry, p: Vec3) -> Option<Vec3> {
    // `p` about an axis: its height along it, and its distance from it
    // with the direction there.
    let about = |origin: Vec3, axis: Vec3| {
        let from = geom::sub(p, origin);
        let height = geom::dot(from, axis);
        let out = geom::sub(from, geom::scale(axis, height));
        geom::unit(out).map(|direction| (height, geom::norm(out), direction))
    };
    let at = |origin: Vec3, axis: Vec3, height: f64, direction: Vec3, out: f64| {
        geom::add(
            origin,
            geom::add(geom::scale(axis, height), geom::scale(direction, out)),
        )
    };
    Some(match surface {
        SurfaceGeometry::Plane { origin, normal } => {
            let off = geom::dot(geom::sub(p, *origin), *normal);
            geom::sub(p, geom::scale(*normal, off))
        }
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } => {
            let (height, _, direction) = about(*origin, *axis)?;
            at(*origin, *axis, height, direction, *radius)
        }
        SurfaceGeometry::Cone {
            origin,
            axis,
            radius,
            half_angle,
        } => {
            let (height, out, direction) = about(*origin, *axis)?;
            let (sin, cos) = half_angle.sin_cos();
            let along = (out - radius) * sin + height * cos;
            at(*origin, *axis, along * cos, direction, radius + along * sin)
        }
        SurfaceGeometry::Sphere { center, radius } => {
            let out = geom::unit(geom::sub(p, *center))?;
            geom::add(*center, geom::scale(out, *radius))
        }
        SurfaceGeometry::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
        } => {
            let (_, _, direction) = about(*center, *axis)?;
            let middle = at(*center, *axis, 0.0, direction, *major_radius);
            let out = geom::unit(geom::sub(p, middle))?;
            geom::add(middle, geom::scale(out, *minor_radius))
        }
        SurfaceGeometry::Other { .. } => return None,
    })
}

/// `points` moved to where the surfaces `a` and `b` meet, from one surface
/// to the other in turn until they lie on both. None where one does not get
/// there (the surfaces do not meet beside it, or touch).
fn where_they_meet(points: &[Vec3], a: &SurfaceGeometry, b: &SurfaceGeometry) -> Option<Vec<Vec3>> {
    points
        .iter()
        .map(|&start| {
            let mut p = start;
            for _ in 0..100 {
                let on_a = nearest_on(a, p)?;
                p = nearest_on(b, on_a)?;
                if geom::distance(on_a, p) < 1e-7 {
                    return Some(p);
                }
            }
            None
        })
        .collect()
}

/// Whether a body with the edges `edges` still has the edge along `points`
/// ([`Importer::lost_edges`]) at the copy `transform` places: the
/// points a quarter, half and three quarters along it lie on its edges.
/// (Its ends need not: the roundings beside it cut them off.)
fn keeps_edge(
    edges: &[CurveGeometry],
    points: &[Vec3],
    transform: &Transform,
    tolerance: f64,
) -> bool {
    points.len() == 9
        && [2, 4, 6].iter().all(|&i| {
            let p = transform.apply_point(points[i]);
            edges.iter().any(|e| on_curve(e, p, tolerance))
        })
}

/// The one face among `faces`, or the whole face where they are pieces of
/// one (the edge may lie on any piece at a copy).
fn one_face(faces: &[FaceName]) -> Option<FaceName> {
    let (first, rest) = faces.split_first()?;
    if rest.iter().all(|f| f == first) {
        return Some(first.clone());
    }
    let whole = |f: &FaceName| FaceName {
        split: Vec::new(),
        ..f.clone()
    };
    let one = whole(first);
    rest.iter().all(|f| whole(f) == one).then_some(one)
}

/// An edge of the item found on the replay: the names of its two faces in
/// the file (sorted; a face split or joined has several) and the replay's.
struct NamedEdge {
    names: [Vec<FileFace>; 2],
    faces: [FaceName; 2],
}

/// A face's names in the file, sorted.
fn file_faces(names: &[EntityName]) -> Vec<FileFace> {
    let mut files: Vec<FileFace> = names.iter().filter_map(FileFace::of).collect();
    files.sort();
    files.dedup();
    files
}

impl NamedEdge {
    fn of(fp: &Fingerprint, edge: &EdgeName) -> Option<Self> {
        let entities = fp.f3d.as_ref()?.entities.as_deref()?;
        let names = [file_faces(entities.first()?), file_faces(entities.get(1)?)];
        let faces = edge.faces().clone();
        (!names[0].is_empty()
            && !names[1].is_empty()
            && names[0] != names[1]
            && faces[0] != faces[1])
            .then_some(NamedEdge { names, faces })
    }
}

/// The replay face the file names by all of `files`, as the edges found
/// that lie on that same face tell it: the one face of theirs that is not
/// the known face beside it.
fn shared_face(
    files: &[FileFace],
    found: &[NamedEdge],
    known: &BTreeMap<FileFace, FaceName>,
) -> Option<FaceName> {
    let mut may: Option<Vec<FaceName>> = None;
    for edge in found {
        let Some(side) = edge.names.iter().position(|n| n == files) else {
            continue;
        };
        let beside = &edge.names[1 - side];
        let faces: Vec<FaceName> = edge
            .faces
            .iter()
            .filter(|f| !beside.iter().any(|n| known.get(n) == Some(*f)))
            .cloned()
            .collect();
        may = Some(match may {
            None => faces,
            Some(before) => before.into_iter().filter(|f| faces.contains(f)).collect(),
        });
    }
    match may?.as_slice() {
        [face] => Some(face.clone()),
        _ => None,
    }
}

/// The replay face a lost edge names by `names` (a face split or merged
/// has several): as the pairs of the item's other edges settle it
/// (`known`), or those of them on the same face (`found`,
/// [`shared_face`]), else the one face that is on every such edge that names it,
/// carries the lost edge's stored curve (`carrying`) and was made by the
/// feature of one of the names' operations (`feature`). Where a name's
/// operation has no known feature, any feature but those of the edge's
/// other face (`other`).
fn named_face(
    names: &[EntityName],
    other: &[EntityName],
    known: &BTreeMap<FileFace, FaceName>,
    (pairs, found): (&[Pair], &[NamedEdge]),
    carrying: &[FaceName],
    feature: &dyn Fn(i64) -> Option<FeatureUid>,
) -> Option<FaceName> {
    let files = file_faces(names);
    let settled: Vec<FaceName> = files.iter().filter_map(|f| known.get(f).cloned()).collect();
    if !settled.is_empty() {
        return one_face(&settled);
    }
    if let Some(face) = shared_face(&files, found, known) {
        return Some(face);
    }
    let made_by = |names: &[EntityName]| -> Vec<Option<FeatureUid>> {
        names
            .iter()
            .filter_map(FileFace::of)
            .map(|f| feature(f.ops[0]))
            .collect()
    };
    let (own, others) = (made_by(names), made_by(other));
    let may: Vec<FaceName> = carrying
        .iter()
        .filter(|face| {
            pairs
                .iter()
                .filter(|p| p.names.iter().any(|n| files.contains(n)))
                .all(|p| p.faces.contains(face))
        })
        .filter(|face| {
            let made = Some(face.feature);
            own.contains(&made) || (own.contains(&None) && !others.contains(&made))
        })
        .cloned()
        .collect();
    one_face(&may)
}

impl<K: Kernel> Importer<'_, K> {
    /// Adds to fillet candidate `c`, made of the edges `kept` of the sets
    /// `all`, the others as edges its sets round only where the body has
    /// them (the module's documentation). An edge whose two faces are not
    /// told, or that the replay's body has though the file's does not,
    /// stays left out.
    pub(crate) fn keep_lost_edges(
        &self,
        c: &mut Candidate,
        all: &[Vec<&Fingerprint>],
        kept: &[Vec<&Fingerprint>],
    ) {
        // One fillet of one body, its sets those with an edge left.
        let [def] = c.defs.as_mut_slice() else {
            return;
        };
        if def["type"] != "fillet" {
            return;
        }
        let with_edges: Vec<usize> = (0..kept.len()).filter(|&i| !kept[i].is_empty()).collect();
        if def["sets"].as_array().map(Vec::len) != Some(with_edges.len()) {
            return;
        }
        let Some((body, shape)) = crate::body_scope::bodies(self.doc)
            .iter()
            .find(|b| def["body"].as_str() == Some(b.uid.to_string().as_str()))
            .map(|b| (b.uid, b.shape.clone()))
        else {
            return;
        };
        let replay = refs::ReplayEdges::of(self.doc);
        let mut pairs: Vec<Pair> = Vec::new();
        let mut found: Vec<NamedEdge> = Vec::new();
        for fp in kept.iter().flatten() {
            let Ok(edges) = self.match_dressup_edge(&replay, fp) else {
                continue;
            };
            let Some((first, rest)) = edges.split_first() else {
                continue;
            };
            if rest.iter().all(|e| e.name.faces() == first.name.faces()) {
                pairs.extend(Pair::of(fp, &first.name));
                found.extend(NamedEdge::of(fp, &first.name));
            }
        }
        let known = solve(&pairs).unwrap_or_default();
        let surfaces = self
            .doc
            .kernel()
            .face_geometries(&shape)
            .unwrap_or_default();
        let surface = |face: &FaceName| {
            let name = face.to_string();
            surfaces
                .iter()
                .find(|(names, _)| names.contains(&name))
                .map(|(_, surface)| surface)
        };
        for (k, &i) in with_edges.iter().enumerate() {
            let mut names: Vec<String> = Vec::new();
            for fp in &all[i] {
                if kept[i].iter().any(|other| std::ptr::eq(*other, *fp)) {
                    continue;
                }
                let edge = self.lost_edge(fp, body, &known, (&pairs, &found));
                if crate::tracing() {
                    eprintln!(
                        "import: edge set {i}: an edge the file no longer has, by its faces for \
                         the copies: {:?}",
                        edge.as_ref().map(ToString::to_string)
                    );
                }
                let Some(edge) = edge else {
                    continue;
                };
                let name = edge.to_string();
                if self.doc.kernel().count_edges(&shape, &edge) == 0 && !names.contains(&name) {
                    let [a, b] = edge.faces();
                    if let (Some(points), Some(a), Some(b)) =
                        (refs::stored_curve_points(fp), surface(a), surface(b))
                        && let Some(points) = where_they_meet(&points, a, b)
                    {
                        self.lost_edges.borrow_mut().insert(name.clone(), points);
                    }
                    names.push(name);
                }
            }
            if !names.is_empty() {
                def["sets"][k]["optional_edges"] = json!(names);
            }
        }
    }

    /// The edge a lost input names, between its two faces on the replay.
    fn lost_edge(
        &self,
        fp: &Fingerprint,
        body: mitcad_model::BodyUid,
        known: &BTreeMap<FileFace, FaceName>,
        others: (&[Pair], &[NamedEdge]),
    ) -> Option<EdgeName> {
        let f3d = fp.f3d.as_ref()?;
        let entities = f3d.entities.as_deref()?;
        let (a, b) = (entities.first()?, entities.get(1)?);
        // (Operations are numbered per component.)
        let component = f3d
            .producer
            .and_then(|p| self.item_at(p))
            .and_then(|it| it.f3d.as_ref())
            .and_then(|f| f.component);
        let feature = |op: i64| {
            let item = self.item_of_operation(op, component)?;
            self.features.get(&item).copied()
        };
        let carrying: Vec<FaceName> = refs::faces_carrying_stored_curve(self.doc, &[body], fp)
            .iter()
            .filter_map(|name| name.parse().ok())
            .collect();
        if crate::tracing() {
            let made = |names: &[EntityName]| -> Vec<_> {
                names
                    .iter()
                    .map(|n| {
                        (
                            n.tag.clone(),
                            n.ops.clone(),
                            n.ops.first().map(|&o| feature(o)),
                        )
                    })
                    .collect()
            };
            eprintln!(
                "import: a lost edge's faces {:?} and {:?}, {} names known, faces carrying its \
                 curve {:?}",
                made(a),
                made(b),
                known.len(),
                carrying.iter().map(ToString::to_string).collect::<Vec<_>>()
            );
        }
        let first = named_face(a, b, known, others, &carrying, &feature)?;
        let second = named_face(b, a, known, others, &carrying, &feature)?;
        (first != second).then(|| EdgeName::new(first, second))
    }
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The edges the fillets among a circular pattern's features round only
    /// where the body has them, whose places are known.
    fn lost_edges_among(&self, def: &Value) -> Vec<String> {
        if def["type"] != "circular_pattern" || def["objects"]["type"] != "features" {
            return Vec::new();
        }
        let known = self.lost_edges.borrow();
        let mut out = Vec::new();
        for uid in def["objects"]["features"].as_array().into_iter().flatten() {
            let feature = uid
                .as_str()
                .and_then(|u| u.parse::<FeatureUid>().ok())
                .and_then(|u| self.doc.feature(u));
            if let Some(FeatureDef::Fillet(fillet)) = feature.map(|f| &f.def) {
                for edge in fillet.sets.iter().flat_map(|s| s.optional()) {
                    let name = edge.to_string();
                    if known.contains_key(&name) && !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
        }
        out
    }

    /// Has a circular pattern's definitions leave a fillet's lost edges as
    /// they are at the copies where the file's state after the pattern
    /// still has them (the module's documentation): one reading of the
    /// file's body, no definition tried. Not for a symmetric pattern, or
    /// without the state or the axis.
    pub(crate) fn leave_kept_edges(&mut self, item: &TimelineItem, candidates: &mut [Candidate]) {
        if !self.oracle.enabled || self.lost_edges.borrow().is_empty() {
            return;
        }
        let among: Vec<Vec<String>> = candidates
            .iter()
            .map(|c| match c.defs.as_slice() {
                [def] if def["symmetric"] != true => self.lost_edges_among(def),
                _ => Vec::new(),
            })
            .collect();
        let (Some(state), true) = (self.own_state, among.iter().any(|a| !a.is_empty())) else {
            return;
        };
        let Some((origin, direction, angles)) = self.pattern_rotations(item) else {
            return;
        };
        // The replay's axis may point against the file's; the definition's
        // angle is then the other way round (`circular_angle`).
        let against = crate::ops::detail_map(item)
            .get("_f3d_axis")
            .and_then(|a| serde_json::from_value::<Vec3>(a.get("direction")?.clone()).ok())
            .is_some_and(|stored| geom::dot(stored, direction) < 0.0);
        let kernel = self.doc.kernel();
        let Ok(bodies) = self.oracle.state(kernel, state) else {
            return;
        };
        let edges: Vec<Vec<CurveGeometry>> = bodies
            .iter()
            .map(|(body, _)| {
                kernel
                    .edge_geometries(&body.shape)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(_, curve)| curve)
                    .collect()
            })
            .collect();
        let tolerance = refs::geometric_tolerance();
        let known = self.lost_edges.borrow();
        // (Each element's angle both ways round, [`Importer::pattern_rotations`].)
        let turns: Vec<Transform> = angles
            .as_chunks::<2>()
            .0
            .iter()
            .filter_map(|both| Transform::rotation(origin, direction, both[usize::from(against)]))
            .collect();
        for (c, names) in candidates.iter_mut().zip(&among) {
            let mut left = Vec::new();
            for (k, turn) in turns.iter().enumerate() {
                let kept: Vec<&String> = names
                    .iter()
                    .filter(|name| {
                        edges
                            .iter()
                            .any(|e| keeps_edge(e, &known[*name], turn, tolerance))
                    })
                    .collect();
                if !kept.is_empty() {
                    if crate::tracing() {
                        eprintln!(
                            "import: state {state} still has {kept:?} at copy {}: left as they are",
                            k + 1
                        );
                    }
                    left.push(json!({"element": k + 1, "edges": kept}));
                }
            }
            if !left.is_empty() {
                c.defs[0]["unrounded_edges"] = json!(left);
                c.input_provenance = InputProvenance::Inferred;
            }
        }
    }
}

/// Leaves a set's optional edges out of the definition of a chain after the
/// first: the set's chains are one fillet each, and one of them rounds the
/// edge.
pub(crate) fn without_optional_edges(set: &mut Value) {
    if let Some(set) = set.as_object_mut() {
        set.remove("optional_edges");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(text: &str) -> FaceName {
        text.parse().unwrap()
    }

    fn entity(names: &[(&str, i64)]) -> Vec<EntityName> {
        names
            .iter()
            .map(|(tag, op)| {
                serde_json::from_value(json!({"tag": tag, "kind": 0, "ops": [op]})).unwrap()
            })
            .collect()
    }

    fn file(tag: &str, op: i64) -> FileFace {
        FileFace {
            tag: tag.to_owned(),
            ops: vec![op],
        }
    }

    /// The arc of radius 25 about the z axis from `a` to `b` (degrees).
    fn arc(a: f64, b: f64) -> CurveGeometry {
        CurveGeometry::Circle {
            center: [0.0, 0.0, 41.0],
            normal: [0.0, 0.0, 1.0],
            radius: 25.0,
            start: on_arc(a),
            end: on_arc(b),
        }
    }

    fn on_arc(degrees: f64) -> Vec3 {
        let t = degrees.to_radians();
        [25.0 * t.cos(), 25.0 * t.sin(), 41.0]
    }

    /// A fin's edge from 84° to 96° whose copies stand 72° apart: the body
    /// after the pattern has most of the edge left at the first copy (156°
    /// to 168°), and at the second only a stump at one end.
    #[test]
    fn a_copy_keeps_an_edge_the_files_body_still_has_there() {
        let points: Vec<Vec3> = (0..9).map(|i| on_arc(84.0 + 1.5 * f64::from(i))).collect();
        let turn = |k: f64| {
            Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], (72.0 * k).to_radians()).unwrap()
        };
        let body = [arc(157.3, 166.7), arc(228.0, 229.5)];
        assert!(keeps_edge(&body, &points, &turn(1.0), 0.01));
        assert!(!keeps_edge(&body, &points, &turn(2.0), 0.01));
        assert!(!keeps_edge(&body, &points, &turn(3.0), 0.01));
        // Over the start angle of a full circle, and on an arc that runs
        // past it.
        assert!(keeps_edge(&[arc(0.0, 0.0)], &points, &turn(1.0), 0.01));
        assert!(keeps_edge(&[arc(300.0, 200.0)], &points, &turn(1.0), 0.01));
        // Off the curve by more than the tolerance.
        let higher: Vec<Vec3> = points.iter().map(|p| [p[0], p[1], p[2] + 0.02]).collect();
        assert!(!keeps_edge(&body, &higher, &turn(1.0), 0.01));
        // In two pieces that meet at its middle.
        let halves = [arc(157.0, 162.0), arc(162.0, 167.0)];
        assert!(keeps_edge(&halves, &points, &turn(1.0), 0.01));
        // A straight edge: on it, and past its end.
        let line = [CurveGeometry::Line {
            start: [0.0; 3],
            end: [10.0, 0.0, 0.0],
        }];
        let from = |x: f64| -> Vec<Vec3> {
            (0..9)
                .map(|i| [x + 1.25 * f64::from(i), 0.005, 0.0])
                .collect()
        };
        assert!(keeps_edge(&line, &from(0.0), &Transform::IDENTITY, 0.01));
        assert!(!keeps_edge(&line, &from(20.0), &Transform::IDENTITY, 0.01));
    }

    /// A fin (F5, operation 515) on a nut (F2, operation 348): the fin's top
    /// and side are on an edge found, the fin's inner side lies on the nut's
    /// cylinder, so that three faces carry the lost edge's arc.
    #[test]
    fn a_lost_edges_faces_are_told_by_its_curve_its_operations_and_the_other_edges() {
        let (top, side, inner) = (face("F5:start"), face("F5:side(c1)"), face("F5:side(c2)"));
        let nut = face("F2:side(c7)");
        let pairs = [Pair {
            names: [file("1", 515), file("3", 515)],
            faces: [top.clone(), side],
        }];
        let known = solve(&pairs).unwrap();
        assert!(known.is_empty());
        let carrying = [top.clone(), inner, nut.clone()];
        let (a, b) = (entity(&[("1", 515)]), entity(&[("4", 348), ("3", 359)]));
        let f2: FeatureUid = "F2".parse().unwrap();
        let f5: FeatureUid = "F5".parse().unwrap();
        let feature = |op: i64| match op {
            348 => Some(f2),
            515 => Some(f5),
            _ => None,
        };
        let named = |a: &[EntityName], b: &[EntityName], carrying: &[FaceName]| {
            named_face(a, b, &known, (&pairs, &[]), carrying, &feature)
        };
        assert_eq!(named(&a, &b, &carrying), Some(top.clone()));
        assert_eq!(named(&b, &a, &carrying), Some(nut.clone()));
        // Pieces of the cylinder are the cylinder.
        let pieces = [top.clone(), face("F2:side(c7)#0"), face("F2:side(c7)#1")];
        assert_eq!(named(&b, &a, &pieces), Some(nut.clone()));
        // Two faces of the nut on the curve: not told.
        assert_eq!(named(&b, &a, &[nut, face("F2:side(c8)")]), None);
        // No face on the curve: not told.
        assert_eq!(named(&b, &a, &[]), None);
        // A face the other edges settle needs no curve.
        let known = BTreeMap::from([(file("1", 515), top.clone())]);
        assert_eq!(
            named_face(&a, &b, &known, (&pairs, &[]), &[], &feature),
            Some(top)
        );
    }

    /// The nut's wall joined of two features' faces (F2 and F3, operations
    /// 348 and 359): both names' faces carry the lost edge's curve, and the
    /// fin's foot, found, lies on the same wall.
    #[test]
    fn a_joined_face_is_told_by_an_edge_found_on_it() {
        let (top, foot, side) = (face("F5:start"), face("F5:end"), face("F5:side(c1)"));
        let wall = face("F2:side(c7)");
        let pairs = [
            Pair {
                names: [file("1", 515), file("3", 515)],
                faces: [top.clone(), side.clone()],
            },
            Pair {
                names: [file("2", 515), file("3", 515)],
                faces: [foot.clone(), side],
            },
        ];
        let known = solve(&pairs).unwrap();
        assert_eq!(known.len(), 3);
        let (a, b) = (entity(&[("4", 348), ("3", 359)]), entity(&[("1", 515)]));
        let feature = |op: i64| -> Option<FeatureUid> {
            let uid = match op {
                348 => "F2",
                359 => "F3",
                _ => "F5",
            };
            uid.parse().ok()
        };
        let carrying = [wall.clone(), face("F3:side(c15)")];
        let on_wall = |names: &[(&str, i64)]| NamedEdge {
            names: [file_faces(&entity(names)), vec![file("2", 515)]],
            faces: [foot.clone(), wall.clone()],
        };
        let named = |a: &[EntityName], b: &[EntityName], found: &[NamedEdge]| {
            named_face(a, b, &known, (&pairs, found), &carrying, &feature)
        };
        // Without the foot: two faces by their names, not told.
        assert_eq!(named(&a, &b, &[]), None);
        // (The names in any order.)
        let same = [on_wall(&[("3", 359), ("4", 348)])];
        assert_eq!(named(&a, &b, &same), Some(wall.clone()));
        assert_eq!(named(&b, &a, &same), Some(top));
        // An edge on a face of one of the names only is not on this one.
        assert_eq!(named(&a, &b, &[on_wall(&[("4", 348)])]), None);
    }

    /// A stored arc 0.5 below the fin's top as it is now, on the nut's wall:
    /// the edge lies where the two meet.
    #[test]
    fn a_lost_edge_lies_where_its_faces_meet_now() {
        let top = SurfaceGeometry::Plane {
            origin: [3.0, 4.0, 41.0],
            normal: [0.0, 0.0, 1.0],
        };
        let wall = SurfaceGeometry::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 25.0,
        };
        let stored: Vec<Vec3> = (0..9)
            .map(|i| {
                let p = on_arc(84.0 + 1.5 * f64::from(i));
                [p[0], p[1], p[2] - 0.5]
            })
            .collect();
        let points = where_they_meet(&stored, &top, &wall).unwrap();
        for (i, p) in (0..9).zip(&points) {
            assert!(geom::distance(*p, on_arc(84.0 + 1.5 * f64::from(i))) < 1e-6);
        }
        // Surfaces that do not meet have no such place.
        let inner = SurfaceGeometry::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 24.0,
        };
        assert!(where_they_meet(&stored, &inner, &wall).is_none());
        // Every point lands on its surface.
        let p = [7.0, 9.0, 3.0];
        for surface in [
            SurfaceGeometry::Cone {
                origin: [1.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: 5.0,
                half_angle: 0.3,
            },
            SurfaceGeometry::Sphere {
                center: [1.0, 2.0, 3.0],
                radius: 4.0,
            },
            SurfaceGeometry::Torus {
                center: [0.0, 1.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                major_radius: 9.0,
                minor_radius: 2.0,
            },
        ] {
            let on = nearest_on(&surface, p).unwrap();
            let again = nearest_on(&surface, on).unwrap();
            assert!(geom::distance(on, again) < 1e-9, "{surface:?}");
            assert!(geom::distance(on, p) > 1e-3, "{surface:?}");
        }
    }
}
