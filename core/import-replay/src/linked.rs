// SPDX-License-Identifier: MIT
//! Sketches on geometry of other components, and linked curves as
//! projections (mitcad#225).
//!
//! A sketch may lie on a face of a body of another component, and its
//! linked curves follow edges of the model, its own component's or
//! another's. The model keeps both through occurrence links (mitcad#100,
//! `mitcad_model::links`): a sketch's `plane_link` and a projection's
//! `link`, each the occurrence path from the root to the geometry's
//! component and the one to the sketch's component.
//!
//! The file stores neither the face a sketch lies on nor the geometry a
//! linked curve follows in a form the decoder names (`core/import/docs/f3d-learning.md`,
//! *Sketch curve flags, spline kinds and sketches without a link*): both
//! are found in the replay by where they are. A face is the sketch's plane
//! when it is the only planar face of the other components' bodies, seen
//! through their occurrences, in the sketch's plane (looking along the
//! sketch's normal, else against it). A linked curve follows an edge when
//! that edge is the only one whose projection the curve lies on (the
//! edges in the sketch's plane first, as the file projects the face a
//! sketch lies on), its curve is the edge's only curve, and the curve is
//! where the edge projects (the snap of `snap.rs` put it there). A linked
//! line or spline left follows an edge of any kind, or a chain of edges
//! end to end (mitcad#389: a thread's helix the replay splits per turn;
//! the edges in the sketch's plane first here too, mitcad#2712),
//! when the projection of the pieces lies on it within the geometric
//! tolerance and putting it there keeps the sketch's regions ([`chains`],
//! [`resolve_chains`]); or, where no edges follow it whole, a part of one
//! edge or of edges end to end (mitcad#2921: the replay splits a sweep's
//! side faces in other places than the file's), the projection of that
//! part ([`Projection::part`](mitcad_model::sketch::Projection::part)), a
//! spline becoming the line or arc the replay's edge is; a linked arc the
//! same way. Where two of them meet at a corner of the file's sketch that
//! the replay's edges leave apart, their parts end where the two cross
//! ([`close_corners`]). Every other
//! linked curve stays fixed reference geometry, and the sketch's import
//! note says how many.

use std::collections::HashMap;

use mitcad_model::assembly::{Assembly, inverse};
use mitcad_model::datum::CurveGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::sketch::EntityKind;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::sketch::project::{
    Projected, entities, plane_crossings, project, transform_curve,
};
use mitcad_model::sketch::regions::{Region, RegionCurve, regions};
use mitcad_model::{
    BodyUid, ComponentUid, Curve3, EntityUid, FaceName, OccurrenceUid, SketchFrame, TopoName,
    Transform,
};
use serde_json::{Value, json};

use crate::sketch::SketchParts;
use crate::{Importer, geom, refs, snap};

/// How far (mm) a linked curve's points and radius may lie from where its
/// source projects for the curve to be that projection: the snap put them
/// there, so only rounding is left.
const EXACT: f64 = 1e-6;

/// How far (mm) a face or an edge may lie off the sketch's plane to be in
/// it; the tolerance the sketch's own faces are found with. (A local
/// constant until the import's geometric tolerance option, mitcad#224,
/// replaces it.)
pub(crate) const IN_PLANE: f64 = 1e-4;

/// An occurrence path as the model writes it (`O1/O4`, empty for the
/// root).
pub(crate) fn path_text(path: &[OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

/// The note of a sketch put on a face of component `component`'s body seen
/// through occurrence path `path`: the component and its occurrence, or
/// the component alone when the face is the root component's (the root has
/// no occurrence to name, mitcad#4228).
pub(crate) fn face_note(
    assembly: &Assembly,
    component: ComponentUid,
    path: &[OccurrenceUid],
) -> String {
    let name = assembly.name(component);
    if path.is_empty() {
        format!("on a face of {name}")
    } else {
        format!(
            "on a face of {name} (its occurrence {})",
            assembly.path_name(path)
        )
    }
}

/// An occurrence link (`plane_link`, a projection's `link`).
pub(crate) fn link(source: &[OccurrenceUid], target: &[OccurrenceUid]) -> Value {
    let mut out = json!({});
    if !source.is_empty() {
        out["source"] = json!(path_text(source));
    }
    if !target.is_empty() {
        out["target"] = json!(path_text(target));
    }
    out
}

/// The point of the file's record of the face a sketch is drawn on
/// (mitcad#4081), in the coordinates it was found in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FacePoint {
    /// In the coordinates of the face's body: found by the face's names in
    /// its component's history (the `.f3d` streams' record).
    OnBody([f64; 3]),
    /// In the coordinates of the sketch's frame (an external dump's record,
    /// moved as the frame is).
    InFrame([f64; 3]),
}

/// What the file's record of the face a sketch is drawn on says about
/// where the face is (mitcad#4318): it picks the face among several of
/// other components in the sketch's plane that hold all of its points
/// alike (two sheets placed apart whose back faces lie in one plane), by
/// what the file says, not by the order of the faces.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct FaceOwner {
    /// The component in whose history the face was found by its names
    /// (`_f3d.component`).
    pub component: Option<ComponentUid>,
    /// The placement in the design of the occurrence the face was
    /// selected in (`_f3d.context`, millimetres).
    pub context: Option<Transform>,
}

/// Of `candidates`, those of the occurrence placed where `owner`'s face was
/// selected (`placement_of`: a candidate's occurrence's placement in the
/// design), where any is; then of those, the ones of the component whose
/// history holds the face's names (`component_of`), where any is. The
/// placement comes first: where two components' histories name a face
/// alike, the names were found in the first of them.
pub(crate) fn by_owner(
    candidates: Vec<FaceCandidate>,
    owner: &FaceOwner,
    component_of: &dyn Fn(&FaceCandidate) -> Option<ComponentUid>,
    placement_of: &dyn Fn(&FaceCandidate) -> Transform,
) -> Vec<FaceCandidate> {
    fn keep(
        candidates: Vec<FaceCandidate>,
        wanted: &dyn Fn(&FaceCandidate) -> bool,
    ) -> Vec<FaceCandidate> {
        if candidates.iter().any(wanted) {
            candidates.into_iter().filter(wanted).collect()
        } else {
            candidates
        }
    }
    let mut out = candidates;
    if let Some(context) = &owner.context {
        out = keep(out, &|c| crate::focus::same_pose(&placement_of(c), context));
    }
    if let Some(component) = owner.component {
        out = keep(out, &|c| component_of(c) == Some(component));
    }
    out
}

/// A planar face of another component's body, seen through one of its
/// occurrences, in the sketch's component's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceCandidate {
    /// From the root to the body's component.
    pub path: Vec<OccurrenceUid>,
    pub body: BodyUid,
    pub face: FaceName,
    pub origin: [f64; 3],
    pub normal: [f64; 3],
}

/// The face a sketch with `frame` lies on among `candidates` (planar faces
/// of other components): those in the sketch's plane, looking along its
/// normal where any does; the only one, else the one that holds more of
/// the sketch's points than any other (`points_on` counts them), else
/// None.
pub(crate) fn plane_face(
    frame: &SketchFrame,
    candidates: Vec<FaceCandidate>,
    points_on: &mut dyn FnMut(&FaceCandidate) -> usize,
) -> Option<FaceCandidate> {
    let normal = geom::normal(frame);
    let mut on: Vec<FaceCandidate> = candidates
        .into_iter()
        .filter(|c| geom::coplanar(frame, c.origin, c.normal, IN_PLANE))
        .collect();
    if on.iter().any(|c| geom::dot(c.normal, normal) > 0.0) {
        on.retain(|c| geom::dot(c.normal, normal) > 0.0);
    }
    let mut on = unique(on, |a, b| {
        a.path == b.path && a.body == b.body && a.face == b.face
    });
    if on.len() == 1 {
        return on.pop();
    }
    let mut scored: Vec<(usize, FaceCandidate)> =
        on.into_iter().map(|c| (points_on(&c), c)).collect();
    scored.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let best = matches!(scored.as_slice(),
        [(best, _), rest @ ..] if *best > 0 && rest.iter().all(|(n, _)| n < best));
    best.then(|| scored.swap_remove(0).1)
}

/// Of the faces a sketch may lie on, those through the point of the file's
/// record of its face (`through`, mitcad#4081: the top of a knob split in
/// two by a groove, the sketch drawn on the inner one); all of them when
/// none is (a record whose point the replay's faces do not have).
pub(crate) fn through_point(
    candidates: Vec<FaceCandidate>,
    through: &mut dyn FnMut(&FaceCandidate) -> bool,
) -> Vec<FaceCandidate> {
    let marked: Vec<(bool, FaceCandidate)> =
        candidates.into_iter().map(|c| (through(&c), c)).collect();
    let any = marked.iter().any(|(t, _)| *t);
    marked
        .into_iter()
        .filter(|(t, _)| *t || !any)
        .map(|(_, c)| c)
        .collect()
}

/// Of the faces a sketch may lie on, those seen through the occurrences
/// the file's reference of its face is in (`occurrences`, the paths
/// [`crate::focus`] found at the reference's `_f3d.context`; a path to the
/// occurrence or to one inside it at the same placement), mitcad#4313: a
/// switch's top face in a board document that places the switch several
/// times, its names fitting every copy's, the sketch drawn on one of them.
/// All of them where no occurrence is known or none of them is seen
/// through one.
pub(crate) fn in_occurrences(
    candidates: Vec<FaceCandidate>,
    occurrences: &[Vec<OccurrenceUid>],
) -> Vec<FaceCandidate> {
    let inside = |c: &FaceCandidate| {
        occurrences
            .iter()
            .any(|o| !o.is_empty() && c.path.starts_with(o))
    };
    if !candidates.iter().any(inside) {
        return candidates;
    }
    candidates.into_iter().filter(|c| inside(c)).collect()
}

/// `items` without repeats (by `same`), in their order.
fn unique<T>(items: Vec<T>, same: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for item in items {
        if !out.iter().any(|o| same(o, &item)) {
            out.push(item);
        }
    }
    out
}

/// An edge of the replay a linked curve may follow.
#[derive(Debug, Clone)]
pub struct EdgeSource {
    pub body: BodyUid,
    /// The edge's name, as the kernel lists it (empty for an edge without
    /// one: no source, but the snap may still put a curve on it).
    pub edge: String,
    /// From the root to the body's component; None for the sketch's own
    /// component (no link).
    pub path: Option<Vec<OccurrenceUid>>,
    /// The edge's curve in the sketch's component's coordinates.
    pub curve: CurveGeometry,
}

/// Linked curves made projections.
#[derive(Debug, Default)]
pub struct Resolved {
    /// The sketch definition's `projections`.
    pub projections: Vec<Value>,
    /// Of them, those of other components (with a link).
    pub other: usize,
    /// Of them, those of fixed curves that lie on a linked curve made a
    /// projection and follow its edge too ([`lost_links`], mitcad#3771):
    /// no linked curves of the file.
    pub relinked: usize,
}

/// The import notes on a sketch's `linked` curves: those `resolved` as
/// projections where the sketch came in with them (`used`), and the rest
/// kept fixed, with the reason where their sources were looked for
/// (`looked`), how many the snap put on the model's edges and how many it
/// `left` where the file stored them (a snap would change the regions).
pub(crate) fn notes(
    linked: usize,
    resolved: &Resolved,
    used: bool,
    looked: bool,
    snapped: usize,
    left: usize,
) -> Vec<String> {
    let mut out = Vec::new();
    let relinked = if used { resolved.relinked } else { 0 };
    // (Not the sections of earlier sketches' curves at lone points,
    // mitcad#3765: those are points, noted on their own.)
    let made = if used {
        resolved
            .projections
            .iter()
            .filter(|p| p["section"] != json!(true))
            .count()
            .saturating_sub(relinked)
    } else {
        0
    };
    if made > 0 {
        out.push(format!(
            "{made} linked curves as projections{}",
            if resolved.other > 0 {
                format!(" ({} of other components)", resolved.other)
            } else {
                String::new()
            }
        ));
    }
    if relinked > 0 {
        out.push(format!(
            "{relinked} fixed curves lying on linked curves follow the same edges (copies of \
             earlier projections whose link the file lost)"
        ));
    }
    let rest = linked.saturating_sub(made);
    if rest > 0 {
        let mut why = Vec::new();
        if looked && !used && !resolved.projections.is_empty() {
            why.push("the sketch does not solve with them as projections".to_owned());
        } else if looked {
            why.push("no single edge of the replay they follow".to_owned());
        }
        if snapped > 0 {
            why.push(format!("{snapped} on the model's edges"));
        }
        if left > 0 {
            why.push(format!(
                "{left} left where the file stored them: a snap onto the model's edge would change the sketch's regions"
            ));
        }
        out.push(format!(
            "{rest} linked curves kept as fixed reference geometry{}",
            if why.is_empty() {
                String::new()
            } else {
                format!(" ({})", why.join("; "))
            }
        ));
    }
    out
}

/// The box of a sketch's point positions (sketch mm); None without points.
pub(crate) fn points_box(parts: &SketchParts) -> Option<([f64; 2], [f64; 2])> {
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for (_, p) in &parts.positions {
        for k in 0..2 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    (low[0].is_finite() && high[0].is_finite()).then_some((low, high))
}

/// Whether an edge lies in the sketch's plane.
fn in_plane(curve: &CurveGeometry, frame: &SketchFrame) -> bool {
    let n = geom::normal(frame);
    let on = |p: [f64; 3]| geom::dot(geom::sub(p, frame.origin), n).abs() <= IN_PLANE;
    match curve {
        CurveGeometry::Line { start, end } => on(*start) && on(*end),
        CurveGeometry::Circle { center, normal, .. } => {
            on(*center) && geom::norm(geom::cross(*normal, n)) < 1e-6
        }
        CurveGeometry::Other { .. } => false,
    }
}

/// The point ids of a sketch entity (JSON) in the order of
/// [`EntityKind::points`] for its type; None for other types.
fn point_keys(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "line" => &["start", "end"],
        "circle" => &["center"],
        "arc" => &["center", "start", "end"],
        "ellipse" => &["center", "major"],
        "elliptical_arc" => &["center", "major", "start", "end"],
        _ => return None,
    })
}

/// The position of point `id` among `entities`.
fn point_at(entities: &[Value], id: &str) -> Option<[f64; 2]> {
    let e = entities.iter().find(|e| e["id"] == id)?;
    let at = e["at"].as_array()?;
    Some([at.first()?.as_f64()?, at.get(1)?.as_f64()?])
}

/// The entity ids of a projection of `curves` (the source's, in the
/// sketch's component's coordinates) that the linked curve `entities[i]`
/// already is, in the order the model makes the projection's entities;
/// None unless the curve and its points are where the projection puts
/// them. A line the other way round is turned (`swap`).
fn as_projection(
    entities_json: &[Value],
    i: usize,
    curves: &[Curve3],
    frame: &SketchFrame,
) -> Option<(Vec<String>, bool)> {
    as_projection_at(entities_json, i, curves, frame, &|id| {
        point_at(entities_json, id)
    })
}

/// The positions of the points among `entities` by id, as [`point_at`]
/// gives them (the first entity with the id), for many lookups while they
/// stay where they are (mitcad#5880: [`point_at`] goes through every
/// entity, for each point of each of a sketch's some 4900 linked curves).
fn positions_by_id(entities: &[Value]) -> HashMap<String, Option<[f64; 2]>> {
    let mut out: HashMap<String, Option<[f64; 2]>> = HashMap::new();
    for e in entities {
        let Some(id) = e["id"].as_str() else { continue };
        out.entry(id.to_owned()).or_insert_with(|| {
            let at = e["at"].as_array()?;
            Some([at.first()?.as_f64()?, at.get(1)?.as_f64()?])
        });
    }
    out
}

/// [`as_projection`] with the positions of the points at `at_of` (by id).
fn as_projection_at(
    entities_json: &[Value],
    i: usize,
    curves: &[Curve3],
    frame: &SketchFrame,
    at_of: &dyn Fn(&str) -> Option<[f64; 2]>,
) -> Option<(Vec<String>, bool)> {
    let e = &entities_json[i];
    let kind = e["type"].as_str()?;
    let keys = point_keys(kind)?;
    let mut counter = 0;
    let fresh = entities(&project(curves, frame), &mut || {
        counter += 1;
        EntityUid(counter)
    });
    let curve = fresh.last()?;
    // One curve and its own points.
    if fresh.len() != curve.kind.points().len() + 1 || curve.kind.type_name() != kind {
        return None;
    }
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= EXACT;
    let radius_ok = match &curve.kind {
        EntityKind::Circle { radius, .. } => e["radius"]
            .as_f64()
            .is_some_and(|r| (r - radius).abs() <= EXACT),
        EntityKind::Ellipse { minor_radius, .. }
        | EntityKind::EllipticalArc { minor_radius, .. } => e["minor_radius"]
            .as_f64()
            .is_some_and(|r| (r - minor_radius).abs() <= EXACT),
        _ => true,
    };
    if !radius_ok {
        return None;
    }
    let fresh_at = |id: EntityUid| {
        fresh.iter().find_map(|f| match f.kind {
            EntityKind::Point { at } if f.id == id => Some(at),
            _ => None,
        })
    };
    let points = curve.kind.points();
    let try_keys = |keys: &[&str]| -> Option<Vec<String>> {
        let mut map: Vec<(EntityUid, String)> = Vec::new();
        for (p, key) in points.iter().zip(keys) {
            let id = e[*key].as_str()?;
            if !near(fresh_at(*p)?, at_of(id)?) {
                return None;
            }
            map.push((*p, id.to_owned()));
        }
        let mut refs = Vec::new();
        for f in &fresh {
            if f.id == curve.id {
                refs.push(e["id"].as_str()?.to_owned());
            } else {
                refs.push(map.iter().find(|(p, _)| *p == f.id)?.1.clone());
            }
        }
        Some(refs)
    };
    if let Some(refs) = try_keys(keys) {
        return Some((refs, false));
    }
    // A line the projection draws the other way round.
    if kind == "line" {
        let refs = try_keys(&["end", "start"])?;
        return Some((refs, true));
    }
    None
}

/// What the projection rule decides for a linked curve (`entity`, an
/// index into the sketch's entities): the distinct edges (indices into the
/// edge sources) whose projection it lies on, those in the sketch's plane
/// only where there are any; the curve follows the edge when there is one.
/// The snap takes the first of them too (`snap.rs`), so that the two agree
/// on the edge (mitcad#227).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub entity: usize,
    pub candidates: Vec<usize>,
}

impl Choice {
    /// The edge the curve follows, when the candidates name one.
    pub fn chosen(&self) -> Option<usize> {
        match self.candidates[..] {
            [k] => Some(k),
            _ => None,
        }
    }
}

/// The projection rule's choices for the linked curves of `parts` among
/// `edges` (in the space of the sketch's `frame`): curves no edge projects
/// onto are left out.
pub(crate) fn choices(
    parts: &SketchParts,
    frame: &SketchFrame,
    edges: &[EdgeSource],
) -> Vec<Choice> {
    let geometry: Vec<CurveGeometry> = edges.iter().map(|e| e.curve.clone()).collect();
    snap::sources(parts, frame, &geometry)
        .into_iter()
        .map(|(entity, found)| {
            let planar: Vec<usize> = found
                .iter()
                .copied()
                .filter(|k| in_plane(&edges[*k].curve, frame))
                .collect();
            let candidates = unique(if planar.is_empty() { found } else { planar }, |a, b| {
                let (a, b) = (&edges[*a], &edges[*b]);
                a.body == b.body && a.edge == b.edge && a.path == b.path
            });
            let candidates = one_wall(candidates, edges, frame);
            Choice { entity, candidates }
        })
        .collect()
}

/// Edges of one body, seen through one occurrence, that bound one face and
/// project onto the same curve (`candidates`, the projection rule's): the
/// face runs along the sketch's normal between them (a wall seen end on,
/// mitcad#3358: a groove's profile linked to the two ends of a channel's
/// walls), so they project alike wherever the wall goes, and the curve
/// follows the one nearest the sketch's plane. Other candidates stay as
/// they are (edges of several bodies, or of faces apart, are kept fixed).
fn one_wall(candidates: Vec<usize>, edges: &[EdgeSource], frame: &SketchFrame) -> Vec<usize> {
    let [first, rest @ ..] = &candidates[..] else {
        return candidates;
    };
    if rest.is_empty() {
        return candidates;
    }
    let source = &edges[*first];
    if rest
        .iter()
        .any(|&k| edges[k].body != source.body || edges[k].path != source.path)
    {
        return candidates;
    }
    let faces = |k: usize| -> Option<[FaceName; 2]> {
        match edges[k].edge.parse::<TopoName>().ok()? {
            TopoName::Edge(e) => Some(e.faces().clone()),
            _ => None,
        }
    };
    let Some(shared) = faces(*first) else {
        return candidates;
    };
    let mut shared: Vec<FaceName> = shared.into_iter().collect();
    for &k in rest {
        let Some(theirs) = faces(k) else {
            return candidates;
        };
        shared.retain(|f| theirs.contains(f));
    }
    if shared.is_empty() {
        return candidates;
    }
    let n = geom::normal(frame);
    let height = |k: usize| -> f64 {
        let at = match &edges[k].curve {
            CurveGeometry::Line { start, .. } => *start,
            CurveGeometry::Circle { center, .. } => *center,
            CurveGeometry::Other { start, .. } => *start,
        };
        geom::dot(geom::sub(at, frame.origin), n).abs()
    };
    let nearest = candidates
        .iter()
        .copied()
        .min_by(|a, b| height(*a).total_cmp(&height(*b)));
    nearest.into_iter().collect()
}

/// Where a curve follows the coincident copies of one edge in several
/// bodies of the sketch's own component (a body and its copy in place,
/// mitcad#1175), the copy in `body`, the body whose face the sketch lies
/// on: each projects the same curve. The others stay as they are.
pub(crate) fn prefer_own_body(choices: &mut [Choice], edges: &[EdgeSource], body: BodyUid) {
    for choice in choices {
        if choice.candidates.len() < 2 {
            continue;
        }
        let first = &edges[choice.candidates[0]];
        let copies = choice.candidates.iter().all(|&k| {
            let e = &edges[k];
            e.path.is_none() && same_curve(&e.curve, &first.curve)
        });
        if !copies {
            continue;
        }
        let own: Vec<usize> = choice
            .candidates
            .iter()
            .copied()
            .filter(|&k| edges[k].body == body)
            .collect();
        if own.len() == 1 {
            choice.candidates = own;
        }
    }
}

/// Whether two edges' curves are the same within the geometric tolerance.
fn same_curve(a: &CurveGeometry, b: &CurveGeometry) -> bool {
    let tol = refs::geometric_tolerance();
    let near = |p: &[f64; 3], q: &[f64; 3]| geom::distance(*p, *q) <= tol;
    match (a, b) {
        (CurveGeometry::Line { start, end }, CurveGeometry::Line { start: s2, end: e2 }) => {
            near(start, s2) && near(end, e2)
        }
        (
            CurveGeometry::Circle {
                center,
                radius,
                start,
                end,
                ..
            },
            CurveGeometry::Circle {
                center: c2,
                radius: r2,
                start: s2,
                end: e2,
                ..
            },
        ) => near(center, c2) && (radius - r2).abs() <= tol && near(start, s2) && near(end, e2),
        (
            CurveGeometry::Other { kind, start, end },
            CurveGeometry::Other {
                kind: k2,
                start: s2,
                end: e2,
            },
        ) => kind == k2 && near(start, s2) && near(end, e2),
        _ => false,
    }
}

/// For the snap: each linked curve with the edge it is to be put on first,
/// the first of the projection rule's candidates.
pub(crate) fn preferred(choices: &[Choice]) -> Vec<(usize, usize)> {
    choices
        .iter()
        .filter_map(|c| Some((c.entity, *c.candidates.first()?)))
        .collect()
}

/// The linked curves of `parts` that follow an edge of `edges` (in the
/// space of the sketch's `frame`), as projections (see the module
/// documentation), by the projection rule's `choices`. `target` is the
/// occurrence path the sketch's component is seen at; `curves_of` gives
/// an edge's curves as the model's projection reads them
/// (`Kernel::curves_of`, moved into the sketch's component's
/// coordinates), None where the name does not resolve. Lines the
/// projection draws the other way round are turned in `parts`.
pub(crate) fn resolve(
    parts: &mut SketchParts,
    frame: &SketchFrame,
    edges: &[EdgeSource],
    choices: &[Choice],
    target: &[OccurrenceUid],
    curves_of: &mut dyn FnMut(&EdgeSource) -> Option<Vec<Curve3>>,
) -> Resolved {
    let mut out = Resolved::default();
    // (The points stay where they are below: lines are only turned.)
    let positions = positions_by_id(&parts.entities);
    let at_of = |id: &str| positions.get(id).copied().flatten();
    for choice in choices {
        let i = choice.entity;
        let Some(k) = choice.chosen() else {
            if crate::tracing() {
                eprintln!(
                    "import:   linked {} follows {} edges: kept fixed",
                    parts.entities[i]["id"],
                    choice.candidates.len()
                );
            }
            continue;
        };
        let source = &edges[k];
        let Some(curves) = curves_of(source) else {
            continue;
        };
        let Some((refs, swap)) = as_projection_at(&parts.entities, i, &curves, frame, &at_of)
        else {
            if crate::tracing() {
                eprintln!(
                    "import:   linked {} is not where {} projects: kept fixed",
                    parts.entities[i]["id"], source.edge
                );
            }
            continue;
        };
        if swap {
            let id = turn_line(parts, i);
            turn_offsets_of(&mut parts.offsets, &id);
        }
        let mut projection = json!({"source": source.edge, "body": source.body.to_string(),
                                    "entities": refs});
        if let Some(path) = &source.path {
            projection["link"] = link(path, target);
            out.other += 1;
        }
        out.projections.push(projection);
    }
    out
}

/// The offsets of the line `id` alone, which [`resolve`] turned: their side
/// goes with it (mitcad#3766). An offset's side is to the left or the right
/// of its source chain's direction, which for one curve is the curve's own
/// (the sketch's `chain_directions`); a longer chain takes its direction
/// from its order, whichever way its curves run, and keeps its side. The
/// side was read on the file's line, so the offset of a linked line that
/// the projection draws the other way round came out on the other side,
/// twice its distance from where the file has it.
fn turn_offsets_of(offsets: &mut [Value], id: &Value) {
    for offset in offsets {
        let alone = offset["curves"]
            .as_array()
            .is_some_and(|c| c.len() == 1 && c[0] == *id);
        if alone {
            let left = offset["left"].as_bool().unwrap_or(false);
            offset["left"] = json!(!left);
        }
    }
}

/// Turns the line `parts.entities[i]` round (its start becomes its end),
/// as a projection draws it, with the angle dimensions on it; its id.
fn turn_line(parts: &mut SketchParts, i: usize) -> Value {
    let e = &mut parts.entities[i];
    let (start, end) = (e["start"].clone(), e["end"].clone());
    e["start"] = end;
    e["end"] = start;
    let id = e["id"].clone();
    turn_angles_of(&mut parts.dimensions, &id);
    id
}

/// The angle dimensions on the line `id`, which a projection turned
/// (mitcad#4232): the side an angle measures is read on the file's line,
/// whose direction its `reverse_a` or `reverse_b` reverses (mitcad#296); on
/// the turned line the same flag measured the supplement (a 30° angle
/// between two lines from one corner came in as their 150° and was made
/// inactive, the file's positions not meeting it). The flag of the turned
/// line is flipped, so that the angle keeps the file's sector.
fn turn_angles_of(dimensions: &mut [Value], id: &Value) {
    for d in dimensions.iter_mut().filter(|d| d["type"] == "angle") {
        for (line, flag) in [("a", "reverse_a"), ("b", "reverse_b")] {
            if d[line] == *id {
                let reverse = d[flag].as_bool().unwrap_or(false);
                d[flag] = json!(!reverse);
            }
        }
    }
}

/// Fixed curves of `parts` that the file keeps where a linked curve made a
/// projection lies (mitcad#3771) follow that curve's edge too, as
/// projections added to `resolved`. Such a curve is not linked in the file
/// (its fixed flag set, its linked flag not) but lies exactly on the
/// projection of the edge a linked curve of the same sketch follows: the
/// file's copy of an earlier projection of that edge, whose link was lost
/// when the edge was projected again (a sketch placed on its face anew
/// projects the face's outline again, the earlier projections stay as
/// fixed curves, and what was drawn on them still hangs on them). Kept
/// fixed in place, the sketch's own curves that hang on it would stay
/// where they were while the linked copy follows its edge (a vise's jaw
/// outline, centred on the middle of such a line at the end of the face
/// it lies on, stayed put when the face grew longer or moved, and the
/// roundings at the jaw's end lost their edges). A fixed curve on no
/// projected linked curve, or on several that follow different edges,
/// stays as the file keeps it. `curves_of` as for [`resolve`].
pub(crate) fn lost_links(
    parts: &mut SketchParts,
    frame: &SketchFrame,
    edges: &[EdgeSource],
    choices: &[Choice],
    target: &[OccurrenceUid],
    resolved: &mut Resolved,
    curves_of: &mut dyn FnMut(&EdgeSource) -> Option<Vec<Curve3>>,
) {
    // (Sets: looked up for each of a sketch's some 4900 linked curves,
    // mitcad#5880.)
    let projected: std::collections::HashSet<String> = resolved
        .projections
        .iter()
        .flat_map(|p| p["entities"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    // Of them, those of edges (not of an earlier sketch's curve, mitcad#3767).
    let of_edges: std::collections::HashSet<&str> = resolved
        .projections
        .iter()
        .filter(|p| p["source"]["sketch"].is_null())
        .flat_map(|p| p["entities"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    // The edges linked curves made projections follow, each once.
    let mut followed: Vec<usize> = Vec::new();
    let mut seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for choice in choices {
        let Some(k) = choice.chosen() else { continue };
        let made = parts.entities[choice.entity]["id"]
            .as_str()
            .is_some_and(|id| of_edges.contains(id));
        if made && seen.insert(k) {
            followed.push(k);
        }
    }
    if followed.is_empty() {
        return;
    }
    let mut curves: Vec<(usize, Vec<Curve3>)> = Vec::new();
    for &k in &followed {
        if let Some(c) = curves_of(&edges[k]) {
            curves.push((k, c));
        }
    }
    let mut positions: Option<HashMap<String, Option<[f64; 2]>>> = None;
    for i in 0..parts.entities.len() {
        let e = &parts.entities[i];
        let lost = e["type"].as_str().is_some_and(|t| t != "point")
            && e["fixed"] == json!(true)
            && e["reference"] != json!(true)
            && e["id"].as_str().is_some_and(|id| !projected.contains(id));
        if !lost {
            continue;
        }
        // (The points stay where they are here: lines are only turned.)
        let positions = positions.get_or_insert_with(|| positions_by_id(&parts.entities));
        let at_of = |id: &str| positions.get(id).copied().flatten();
        let on: Vec<(usize, Vec<String>, bool)> = curves
            .iter()
            .filter_map(|(k, c)| {
                as_projection_at(&parts.entities, i, c, frame, &at_of)
                    .map(|(refs, swap)| (*k, refs, swap))
            })
            .collect();
        let [(k, refs, swap)] = on.as_slice() else {
            if crate::tracing() && on.len() > 1 {
                eprintln!(
                    "import:   fixed {} lies on {} projected edges: kept fixed",
                    parts.entities[i]["id"],
                    on.len()
                );
            }
            continue;
        };
        let source = &edges[*k];
        if *swap {
            turn_line(parts, i);
        }
        let e = &mut parts.entities[i];
        e["reference"] = json!(true);
        if crate::tracing() {
            eprintln!(
                "import:   fixed {} lies on a linked curve's edge {}: follows it",
                e["id"], source.edge
            );
        }
        let mut projection = json!({"source": source.edge, "body": source.body.to_string(),
                                    "entities": refs});
        if let Some(path) = &source.path {
            projection["link"] = link(path, target);
            resolved.other += 1;
        }
        resolved.projections.push(projection);
        resolved.relinked += 1;
    }
}

/// A linked curve of the sketch as a curve of the sketch's plane (sketch
/// mm): a line, an arc (mitcad#2921: a face's rim the replay's outline
/// meets), or a spline from its control points; None for other kinds.
fn file_curve(entities: &[Value], e: &Value) -> Option<Curve2> {
    match e["type"].as_str()? {
        "arc" => {
            let at = |id: &Value| id.as_str().and_then(|id| point_at(entities, id));
            snap::curve_of(e, &at, None)
        }
        "line" => Some(Curve2::Line {
            a: point_at(entities, e["start"].as_str()?)?,
            b: point_at(entities, e["end"].as_str()?)?,
        }),
        "spline" => spline_curve(e, &|id| point_at(entities, id)),
        _ => None,
    }
}

/// A spline entity as a curve of the plane, its control points at `at`
/// (by point id).
fn spline_curve(e: &Value, at: &dyn Fn(&str) -> Option<[f64; 2]>) -> Option<Curve2> {
    let control = e["control"]
        .as_array()?
        .iter()
        .map(|id| at(id.as_str()?))
        .collect::<Option<Vec<_>>>()?;
    let degree = e["degree"].as_u64()? as usize;
    let knots: Vec<f64> = serde_json::from_value(e["knots"].clone()).ok()?;
    let weights: Vec<f64> = serde_json::from_value(e["weights"].clone()).unwrap_or_default();
    (knots.len() == control.len() + degree + 1).then_some(Curve2::Nurbs(Nurbs {
        degree,
        control,
        weights,
        knots,
    }))
}

/// How far (mm) the points of `piece` lie from `curve` at most, sampled:
/// at least 16 stretches along it (a line's own samples are its two ends,
/// and a chord between a curve's ends has both on it, mitcad#2712).
fn off_curve(piece: &Curve2, curve: &Curve2) -> f64 {
    const AT_LEAST: usize = 16;
    let (t0, t1) = piece.domain();
    let mut params = piece.sample_params(t0, t1);
    if params.len() <= AT_LEAST {
        params = (0..=AT_LEAST)
            .map(|i| t0 + (t1 - t0) * i as f64 / AT_LEAST as f64)
            .collect();
    }
    params
        .into_iter()
        .map(|t| curve.closest(piece.point(t)).1)
        .fold(0.0, f64::max)
}

/// For the trace of a linked curve no chain was found for: how far (mm)
/// outside the curve's box an edge's ends may lie for the edge to be named
/// as near.
const NEAR_TRACE: f64 = 0.1;

/// For the trace: an edge near a linked curve that is no piece of it, and
/// why: unnamed (of the body), its name gives no single curve (or it
/// projects to a point), or its projection (from, to) lies off the curve
/// by as much (mm).
#[derive(Debug)]
#[allow(dead_code)] // (Read through `Debug`.)
enum Missed {
    Unnamed(BodyUid),
    NoCurve(String),
    Off(String, [f64; 2], [f64; 2], f64),
}

/// An edge's two ends (a closed one's twice).
fn geometry_ends(g: &CurveGeometry) -> ([f64; 3], [f64; 3]) {
    match g {
        CurveGeometry::Line { start, end }
        | CurveGeometry::Circle { start, end, .. }
        | CurveGeometry::Other { start, end, .. } => (*start, *end),
    }
}

fn same_point(a: [f64; 2], b: [f64; 2], tolerance: f64) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= tolerance
}

/// A linked curve that is the projection of a chain of edges (mitcad#389):
/// the entity, the edges (indices into the edge sources) in order along
/// it, and their curves (as `curves_of` gives them) joined into one; or
/// the part of one edge's curve the linked curve lies on (`part`, its
/// fractions of the edge's parameter range, and `curve` that part;
/// mitcad#2921). `whole` is the edges' curve joined, `curve` without a
/// part.
#[derive(Debug, Clone)]
pub struct Chain {
    pub entity: usize,
    pub edges: Vec<usize>,
    pub curve: Curve3,
    pub part: Option<[f64; 2]>,
    pub whole: Curve3,
}

/// How near (a fraction of the joined curve's parameter range) a part's
/// end may be to the curve's own end and still be that end: a part
/// reaching both is the whole curve.
const WHOLE: f64 = 1e-9;

/// Whether a projection of this kind may stand for a linked curve of the
/// file's `kind`: a line for a line; for a spline a spline, or the line or
/// arc the replay's edge is where the file's is a spline (mitcad#2921: the
/// replay's sweep makes the sides that straight profile edges along its
/// axis sweep exact cylinders, which the sketch's plane cuts in arcs; the
/// file's are splines); an arc for an arc (a part of a face's rim).
fn kind_fits(seen: &Curve2, kind: Option<&str>) -> bool {
    matches!(
        (seen, kind),
        (Curve2::Line { .. }, Some("line"))
            | (Curve2::Arc { .. }, Some("arc"))
            | (
                Curve2::Nurbs(_) | Curve2::Line { .. } | Curve2::Arc { .. },
                Some("spline")
            )
    )
}

/// The fraction of `whole`'s parameter range (0 its start, 1 its end) at
/// the point `p` of the sketch, which lies on `seen`, its projection: a
/// projection keeps a line's and a B-spline's parameters; a conic's angle
/// is found from where `p` lies against its projected axes. None for other
/// curves and a conic seen edge on.
fn fraction_at(whole: &Curve3, seen: &Curve2, frame: &SketchFrame, p: [f64; 2]) -> Option<f64> {
    match whole {
        Curve3::Conic { .. } => {
            let (t, lo, hi) = conic_angle(whole, frame, p)?;
            // The angle in the turn from the range's start; past its end,
            // the nearer end.
            let tau = std::f64::consts::TAU;
            let mut a = lo + (t - lo).rem_euclid(tau);
            if a > hi {
                a = if a - hi <= lo + tau - a { hi } else { lo };
            }
            Some((a - lo) / (hi - lo))
        }
        Curve3::Line { .. } | Curve3::BSpline { .. } => {
            let (d0, d1) = seen.domain();
            (d1 > d0).then(|| ((seen.closest(p).0 - d0) / (d1 - d0)).clamp(0.0, 1.0))
        }
        Curve3::Point(_) | Curve3::Helix { .. } => None,
    }
}

/// The angle of the point `p` of the sketch on a conic, found from where
/// `p` lies against the conic's projected axes (in -π to π), with the
/// conic's parameter range (a closed one's 0 to 2π). None for other
/// curves, an empty range and a conic seen edge on.
fn conic_angle(whole: &Curve3, frame: &SketchFrame, p: [f64; 2]) -> Option<(f64, f64, f64)> {
    let Curve3::Conic {
        center,
        normal,
        x_axis,
        major,
        minor,
        start,
        end,
        closed,
    } = whole
    else {
        return None;
    };
    let along = |v: [f64; 3]| [geom::dot(v, frame.x_axis), geom::dot(v, frame.y_axis)];
    let y_axis = geom::cross(*normal, *x_axis);
    let ax = along(x_axis.map(|c| c * major));
    let ay = along(y_axis.map(|c| c * minor));
    let c = geom::to_sketch(frame, *center);
    let d = [p[0] - c[0], p[1] - c[1]];
    let det = ax[0] * ay[1] - ax[1] * ay[0];
    if det.abs() <= 1e-9 * major.max(*minor).powi(2) {
        return None;
    }
    let cos = (d[0] * ay[1] - d[1] * ay[0]) / det;
    let sin = (ax[0] * d[1] - ax[1] * d[0]) / det;
    let (lo, hi) = if *closed {
        (0.0, std::f64::consts::TAU)
    } else {
        (*start, *end)
    };
    (hi > lo).then_some((sin.atan2(cos), lo, hi))
}

/// The point of the sketch at the fraction `f` of `whole`'s parameter
/// range (`seen` its projection), as [`curve_part`](mitcad_model::sketch::project::curve_part)
/// cuts it: a line's and a conic's also past their ends, along the same
/// line or conic; a B-spline's within them. None for other curves.
fn point_at_fraction(
    whole: &Curve3,
    seen: &Curve2,
    frame: &SketchFrame,
    f: f64,
) -> Option<[f64; 2]> {
    match whole {
        Curve3::Line { start, end } => Some(geom::to_sketch(
            frame,
            std::array::from_fn(|k| start[k] + (end[k] - start[k]) * f),
        )),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let (lo, hi) = if *closed {
                (0.0, std::f64::consts::TAU)
            } else {
                (*start, *end)
            };
            let (s, c) = (lo + (hi - lo) * f).sin_cos();
            let y_axis = geom::cross(*normal, *x_axis);
            let p = geom::add(
                *center,
                geom::add(
                    geom::scale(*x_axis, major * c),
                    geom::scale(y_axis, minor * s),
                ),
            );
            Some(geom::to_sketch(frame, p))
        }
        Curve3::BSpline { .. } if (0.0..=1.0).contains(&f) => {
            let (d0, d1) = seen.domain();
            Some(seen.point(d0 + (d1 - d0) * f))
        }
        _ => None,
    }
}

/// The fraction of `whole`'s parameter range (`seen` its projection) at
/// the point of it nearest to `p` of the sketch, near the fraction `hint`:
/// a line's and a conic's also past their ends (a conic's in the turn
/// about `hint`), a B-spline's within them. None for other curves.
fn nearest_fraction(
    whole: &Curve3,
    seen: &Curve2,
    frame: &SketchFrame,
    p: [f64; 2],
    hint: f64,
) -> Option<f64> {
    match (whole, seen) {
        (Curve3::Line { .. }, Curve2::Line { a, b }) => {
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            (len2 > 0.0).then(|| ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2)
        }
        (Curve3::Conic { .. }, _) => {
            let (t, lo, hi) = conic_angle(whole, frame, p)?;
            let near = lo + (hi - lo) * hint;
            let pi = std::f64::consts::PI;
            let angle = near + (t - near + pi).rem_euclid(std::f64::consts::TAU) - pi;
            Some((angle - lo) / (hi - lo))
        }
        (Curve3::BSpline { .. }, _) => {
            let (d0, d1) = seen.domain();
            (d1 > d0).then(|| {
                let u = seen
                    .closest_near(p, d0 + (d1 - d0) * hint.clamp(0.0, 1.0))
                    .0;
                ((u - d0) / (d1 - d0)).clamp(0.0, 1.0)
            })
        }
        _ => None,
    }
}

/// How near (mm) two linked curves' ends lie in the file's sketch to be
/// one corner of it.
const CORNER: f64 = 1e-5;

/// How near (mm) the replay's ends of two linked curves at a corner of
/// the file's sketch come once [`close_corners`] has closed it: a fifth
/// of the 1e-5 mm at which a sketch's curves meet and a profile's faces
/// heal (`core/sketch/src/regions.rs`, `RESOLUTION`). Not nearer: where a
/// B-spline edge of the replay's sweep ends 1.2e-6 mm outside the
/// cylinder its neighbour lies on, the two do not cross, and neither
/// curve goes on past that end.
const CLOSED: f64 = 2e-6;

/// The corners of the file's sketch where two linked curves of `found`
/// meet (their ends within [`CORNER`] in the file, no third curve's end
/// there) closed on the replay's geometry (mitcad#2921): where the two
/// curves' parts end apart (an end placed where the file's corner lies
/// nearest, micrometres from where the replay's neighbouring edge ends;
/// a whole edge ending a fraction of a micrometre short of the circle its
/// neighbour follows; a B-spline edge ending outside the cylinder beside
/// it), each end moves along its curve to where the two meet, the
/// intersection of the two curves nearest the corner (a line's and a
/// conic's end may move past the edge's end, along the same line or
/// conic; a B-spline's only within it). A corner is closed when the ends
/// then lie within [`CLOSED`] and neither moved more than `tolerance`;
/// else its curves stay as they are (the region check of
/// [`resolve_chains`] then keeps them fixed).
pub(crate) fn close_corners(
    entities: &[Value],
    frame: &SketchFrame,
    found: &mut [Chain],
    tolerance: f64,
) {
    let seen: Vec<Option<Curve2>> = found
        .iter()
        .map(
            |c| match project(std::slice::from_ref(&c.whole), frame).pop() {
                Some(Projected::Curve(s)) => Some(s),
                _ => None,
            },
        )
        .collect();
    // The file's ends of each curve: (index in `found`, the point).
    let mut ends: Vec<(usize, [f64; 2])> = Vec::new();
    for (k, c) in found.iter().enumerate() {
        let Some((a, b)) = entities
            .get(c.entity)
            .and_then(|e| file_curve(entities, e))
            .and_then(|f| f.ends())
        else {
            continue;
        };
        ends.push((k, a));
        ends.push((k, b));
    }
    for x in 0..ends.len() {
        for y in x + 1..ends.len() {
            let ((i, at_i), (j, at_j)) = (ends[x], ends[y]);
            if i == j || !same_point(at_i, at_j, CORNER) {
                continue;
            }
            let third = ends
                .iter()
                .enumerate()
                .any(|(z, e)| z != x && z != y && same_point(e.1, at_i, CORNER));
            if third {
                continue;
            }
            let (Some(si), Some(sj)) = (&seen[i], &seen[j]) else {
                continue;
            };
            let Some((ci, cj)) = close_corner(
                (&found[i], si, at_i),
                (&found[j], sj, at_j),
                frame,
                tolerance,
                entities,
            ) else {
                continue;
            };
            found[i] = ci;
            found[j] = cj;
        }
    }
}

/// One corner of [`close_corners`]: the two curves (each its chain, its
/// whole curve's projection and its end's place in the file's sketch)
/// with their ends there where the two meet; None where they stay.
fn close_corner(
    (a, seen_a, file_a): (&Chain, &Curve2, [f64; 2]),
    (b, seen_b, file_b): (&Chain, &Curve2, [f64; 2]),
    frame: &SketchFrame,
    tolerance: f64,
    entities: &[Value],
) -> Option<(Chain, Chain)> {
    let dist = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
    // Which end of its part is at the corner: (0 or 1, its fraction, its
    // point).
    let side = |c: &Chain, seen: &Curve2, file: [f64; 2]| {
        let part = c.part.unwrap_or([0.0, 1.0]);
        let p0 = point_at_fraction(&c.whole, seen, frame, part[0])?;
        let p1 = point_at_fraction(&c.whole, seen, frame, part[1])?;
        Some(if dist(p0, file) <= dist(p1, file) {
            (0, part[0], p0)
        } else {
            (1, part[1], p1)
        })
    };
    let (end_a, fa, ra) = side(a, seen_a, file_a)?;
    let (end_b, fb, rb) = side(b, seen_b, file_b)?;
    let gap = dist(ra, rb);
    if gap <= CLOSED || gap > tolerance {
        return None;
    }
    // From between the two ends, onto one curve and the other in turn:
    // the place where they cross, or come nearest.
    let (mut u, mut v) = (fa, fb);
    let (mut pa, mut pb) = (ra, rb);
    let mut p = [0.5 * (ra[0] + rb[0]), 0.5 * (ra[1] + rb[1])];
    for _ in 0..500 {
        u = nearest_fraction(&a.whole, seen_a, frame, p, u)?;
        pa = point_at_fraction(&a.whole, seen_a, frame, u)?;
        v = nearest_fraction(&b.whole, seen_b, frame, pa, v)?;
        pb = point_at_fraction(&b.whole, seen_b, frame, v)?;
        let step = dist(pb, p);
        p = pb;
        if dist(pa, pb) <= 1e-3 * CLOSED || step <= 1e-13 {
            break;
        }
    }
    let after = dist(pa, pb);
    let id = |c: &Chain| {
        entities
            .get(c.entity)
            .map_or(Value::Null, |e| e["id"].clone())
    };
    let closed = after <= CLOSED && dist(pa, ra) <= tolerance && dist(pb, rb) <= tolerance;
    if crate::tracing() {
        eprintln!(
            "import:   linked {} and {} meet {gap:.2e} mm apart: {} ({after:.2e} mm, {} end {end_a} {fa:.6} -> {u:.6}, {} end {end_b} {fb:.6} -> {v:.6})",
            id(a),
            id(b),
            if closed { "closed" } else { "not closed" },
            id(a),
            id(b)
        );
    }
    if !closed {
        return None;
    }
    // An end already where they meet stays.
    let u = if dist(ra, pb) <= CLOSED { fa } else { u };
    let v = if dist(rb, pa) <= CLOSED { fb } else { v };
    Some((with_end(a, end_a, u)?, with_end(b, end_b, v)?))
}

/// The chain with the end `end` (0 its start, 1 its end) of its part at
/// the fraction `f`: the whole curve where the part is 0 to 1 again.
fn with_end(c: &Chain, end: usize, f: f64) -> Option<Chain> {
    let mut part = c.part.unwrap_or([0.0, 1.0]);
    part[end] = f;
    if part[0] >= part[1] {
        return None;
    }
    let mut out = c.clone();
    if part == [0.0, 1.0] {
        out.part = None;
        out.curve = c.whole.clone();
    } else {
        out.curve = mitcad_model::sketch::project::curve_part(&c.whole, part)?;
        out.part = Some(part);
    }
    Some(out)
}

/// How far (mm) the points of `piece` between its parameters `u0` and `u1`
/// lie from `curve` at most, sampled; of a closed circle or ellipse, the
/// nearer of the two ways round between them (a rim's arc over its seam).
fn off_between(piece: &Curve2, u0: f64, u1: f64, curve: &Curve2) -> f64 {
    const SAMPLES: usize = 24;
    let (a, b) = (u0.min(u1), u0.max(u1));
    let off = |a: f64, b: f64| {
        (0..=SAMPLES)
            .map(|i| a + (b - a) * i as f64 / SAMPLES as f64)
            .map(|t| curve.closest(piece.point(t)).1)
            .fold(0.0, f64::max)
    };
    if piece.is_periodic() {
        off(a, b).min(off(b, a + std::f64::consts::TAU))
    } else {
        off(a, b)
    }
}

/// Of several edges (indices into `edges`) a linked curve may follow at one
/// place, as [`chains`] narrows them: one edge's copies as they are; else
/// those in the sketch's plane where any are, then of coincident copies in
/// bodies of the sketch's own component the one in `own_body`.
fn narrow_edges(
    found: Vec<usize>,
    edges: &[EdgeSource],
    projected: &HashMap<usize, Option<(Curve3, Curve2)>>,
    frame: &SketchFrame,
    own_body: Option<BodyUid>,
) -> Vec<usize> {
    let same_edge = |x: usize, y: usize| {
        let (x, y) = (&edges[x], &edges[y]);
        x.body == y.body && x.edge == y.edge && x.path == y.path
    };
    let one_edge = |found: &[usize]| found.iter().all(|&k| same_edge(k, found[0]));
    let mut found = found;
    if found.is_empty() || one_edge(&found) {
        return found;
    }
    let planar: Vec<usize> = found
        .iter()
        .copied()
        .filter(|k| {
            projected
                .get(k)
                .and_then(Option::as_ref)
                .is_some_and(|(c, _)| curve_in_plane(c, frame))
        })
        .collect();
    if !planar.is_empty() {
        found = planar;
    }
    if !one_edge(&found)
        && let Some(body) = own_body
        && found.iter().all(|&k| edges[k].path.is_none())
    {
        let own: Vec<usize> = found
            .iter()
            .copied()
            .filter(|&k| edges[k].body == body)
            .collect();
        if !own.is_empty() {
            found = own;
        }
    }
    found
}

/// For a linked line or spline (`curve`, of `kind`) that no edges follow
/// whole: a part of the projection of one edge, or of several edges end to
/// end whose first starts before the curve's start or whose last ends past
/// its end (mitcad#2921: the replay's sweep splits its side faces in other
/// places than the file's, so a curve the file projects from a whole edge
/// of its own lies on a piece of a longer replay edge, or runs on over the
/// replay's next edge), with that part as a [`Chain`] of `entity`. From the
/// curve's start, each step follows an edge whose projection passes there
/// (after the first, starts there) along the curve within `tolerance`, to
/// the edge's other end or to the curve's end; where several edges' steps
/// start at one place they are narrowed as [`chains`] narrows them
/// ([`narrow_edges`]), else none is taken. The edges' curves are joined
/// as the model joins a chain, and the part between the curve's ends
/// (fractions of the joined curve's parameter range) must lie on the curve
/// and the curve on it, both ways within `tolerance`, and be of a kind
/// that fits it ([`kind_fits`]). `projected` holds each edge's curve and
/// its projection (as [`chains`] read them).
#[allow(clippy::too_many_arguments)]
fn partial_chain(
    entity: usize,
    id: &Value,
    curve: &Curve2,
    kind: Option<&str>,
    frame: &SketchFrame,
    edges: &[EdgeSource],
    projected: &HashMap<usize, Option<(Curve3, Curve2)>>,
    own_body: Option<BodyUid>,
    tolerance: f64,
) -> Option<Chain> {
    let (low, high) = curve.bounds();
    let (t0, t1) = curve.domain();
    let (start, end) = (curve.point(t0), curve.point(t1));
    let mut near: Vec<usize> = projected
        .iter()
        .filter_map(|(k, p)| {
            let (_, piece) = p.as_ref()?;
            let (lo, hi) = piece.bounds();
            (!(0..2).any(|n| hi[n] < low[n] - tolerance || lo[n] > high[n] + tolerance))
                .then_some(*k)
        })
        .collect();
    near.sort_unstable();
    let piece = |k: usize| projected.get(&k).and_then(Option::as_ref).map(|p| &p.1);
    let mut chain: Vec<usize> = Vec::new();
    let mut at = start;
    let mut along = t0;
    let mut done = false;
    for _ in 0..=near.len() {
        // The steps from `at`: (edge, the parameter on it the step ends at,
        // whether that is the curve's end).
        let mut steps: Vec<(usize, f64, bool)> = Vec::new();
        for &k in &near {
            if chain.contains(&k) {
                continue;
            }
            let Some(p) = piece(k) else { continue };
            let (d0, d1) = p.domain();
            let (u, d) = p.closest(at);
            if d > tolerance {
                continue;
            }
            if !chain.is_empty()
                && !same_point(p.point(d0), at, tolerance)
                && !same_point(p.point(d1), at, tolerance)
            {
                continue;
            }
            let (ue, de) = p.closest(end);
            if de <= tolerance
                && !same_point(p.point(ue), at, tolerance)
                && off_between(p, u, ue, curve) <= tolerance
            {
                steps.push((k, ue, true));
                continue;
            }
            for side in [d0, d1] {
                if !same_point(p.point(side), at, tolerance)
                    && off_between(p, u, side, curve) <= tolerance
                {
                    steps.push((k, side, false));
                }
            }
        }
        // Forward along the curve only.
        steps.retain(|(k, u, _)| piece(*k).is_some_and(|p| curve.closest(p.point(*u)).0 > along));
        let ks: Vec<usize> = steps.iter().map(|s| s.0).collect();
        let narrowed = narrow_edges(ks, edges, projected, frame, own_body);
        let Some(&k) = narrowed.first() else {
            break;
        };
        let distinct = narrowed.iter().any(|&j| {
            let (x, y) = (&edges[j], &edges[k]);
            x.body != y.body || x.edge != y.edge || x.path != y.path
        });
        if distinct {
            if crate::tracing() {
                eprintln!(
                    "import:   linked {id}: {} edges go on from {at:?}: {:?}",
                    narrowed.len(),
                    narrowed.iter().map(|j| &edges[*j].edge).collect::<Vec<_>>()
                );
            }
            return None;
        }
        if let Some(last) = chain.last()
            && (edges[*last].body != edges[k].body || edges[*last].path != edges[k].path)
        {
            return None;
        }
        // The step of that edge that goes farthest along the curve.
        let p = piece(k)?;
        let (_, u, last) = steps
            .iter()
            .filter(|s| s.0 == k)
            .max_by(|a, b| {
                curve
                    .closest(p.point(a.1))
                    .0
                    .total_cmp(&curve.closest(p.point(b.1)).0)
            })
            .copied()?;
        chain.push(k);
        if last {
            done = true;
            break;
        }
        at = p.point(u);
        along = curve.closest(at).0;
    }
    if !done || chain.is_empty() {
        return None;
    }
    let curves: Vec<Curve3> = chain
        .iter()
        .filter_map(|k| {
            projected
                .get(k)
                .and_then(Option::as_ref)
                .map(|p| p.0.clone())
        })
        .collect();
    let joined = mitcad_model::sketch::project::join_curves(&curves)?;
    let Some(Projected::Curve(seen_whole)) = project(std::slice::from_ref(&joined), frame).pop()
    else {
        return None;
    };
    let fa = fraction_at(&joined, &seen_whole, frame, start)?;
    let fb = fraction_at(&joined, &seen_whole, frame, end)?;
    let mut part = [fa.min(fb), fa.max(fb)];
    // Of a closed circle or ellipse, the way round the curve takes: over
    // the seam where its middle lies outside the two fractions.
    if matches!(joined, Curve3::Conic { closed: true, .. }) {
        let middle = curve.point(0.5 * (t0 + t1));
        let fm = fraction_at(&joined, &seen_whole, frame, middle)?;
        if fm < part[0] || fm > part[1] {
            part = [part[1], part[0] + 1.0];
        }
    }
    if part[0] <= WHOLE && part[1] >= 1.0 - WHOLE {
        // The whole curve: [`chains`]' own case.
        return None;
    }
    let trimmed = mitcad_model::sketch::project::curve_part(&joined, part)?;
    let Some(Projected::Curve(seen)) = project(std::slice::from_ref(&trimmed), frame).pop() else {
        return None;
    };
    let kind_ok = kind_fits(&seen, kind);
    let off = off_curve(curve, &seen).max(off_curve(&seen, curve));
    if crate::tracing() {
        eprintln!(
            "import:   linked {id} on {:.4}..{:.4} of {} edges from {}, {off:.2e} mm off{}",
            part[0],
            part[1],
            chain.len(),
            edges[chain[0]].edge,
            if kind_ok {
                ""
            } else {
                ", not of a kind that fits it"
            }
        );
    }
    if !kind_ok || off > tolerance {
        return None;
    }
    Some(Chain {
        entity,
        edges: chain,
        curve: trimmed,
        part: Some(part),
        whole: joined,
    })
}

/// Whether an edge's curve (in the sketch's component's coordinates) lies
/// in the sketch's plane within [`IN_PLANE`]: a spline where all its poles
/// do (the curve lies in their hull).
fn curve_in_plane(curve: &Curve3, frame: &SketchFrame) -> bool {
    let n = geom::normal(frame);
    let on = |p: &[f64; 3]| geom::dot(geom::sub(*p, frame.origin), n).abs() <= IN_PLANE;
    match curve {
        Curve3::Point(p) => on(p),
        Curve3::Line { start, end } => on(start) && on(end),
        Curve3::Conic { center, normal, .. } => {
            on(center) && geom::norm(geom::cross(*normal, n)) < 1e-6
        }
        Curve3::BSpline { poles, .. } => poles.iter().all(on),
        Curve3::Helix { .. } => false,
    }
}

/// The linked lines and splines of `parts` (other than `skip`, those made
/// projections already) that are the projection of one edge, or of
/// several edges end to end (a thread's helix the replay splits into a
/// piece per turn), of one body seen through one occurrence path: every
/// sampled point of each edge's projection within `tolerance` of the
/// curve, the pieces following one another from the curve's start to its
/// end, one way only, and their projection joined of the curve's kind.
/// Where several edges' pieces start at the same point, the edges in the
/// sketch's plane are taken, as the projection rule takes them
/// ([`choices`]): a side face swept along the sketch's normal has an edge
/// at each end that projects onto the same curve (mitcad#2712). Of
/// coincident copies in several bodies of the sketch's own component the
/// copy in `own_body`, the body whose face the sketch lies on, is taken
/// ([`prefer_own_body`]). `curves_of` gives an edge's curves in the
/// sketch's component's coordinates (one curve, or it is no piece).
pub(crate) fn chains(
    parts: &SketchParts,
    frame: &SketchFrame,
    edges: &[EdgeSource],
    skip: &[usize],
    own_body: Option<BodyUid>,
    tolerance: f64,
    curves_of: &mut dyn FnMut(&EdgeSource) -> Option<Vec<Curve3>>,
) -> Vec<Chain> {
    // An edge's piece on the curve: the edge, where it starts along the
    // curve, and its two ends in that order.
    type Piece = (usize, f64, [f64; 2], [f64; 2]);
    let mut out = Vec::new();
    // Each edge's projection, read once, for the curves that need them.
    let mut projected: HashMap<usize, Option<(Curve3, Curve2)>> = HashMap::new();
    for (i, e) in parts.entities.iter().enumerate() {
        if e["reference"] != json!(true) || skip.contains(&i) {
            continue;
        }
        let Some(curve) = file_curve(&parts.entities, e) else {
            continue;
        };
        let (t0, t1) = curve.domain();
        let (low, high) = curve.bounds();
        let (start, end) = (curve.point(t0), curve.point(t1));
        // The pieces on the curve, each turned to run along it.
        let mut pieces: Vec<Piece> = Vec::new();
        // For the trace: the edges near the curve that are no piece of it,
        // and why.
        let mut missed: Vec<(f64, Missed)> = Vec::new();
        let near_curve = |g: &CurveGeometry| {
            let (a, b) = geometry_ends(g);
            [a, b].iter().any(|p| {
                let q = geom::to_sketch(frame, *p);
                (0..2).all(|n| q[n] >= low[n] - NEAR_TRACE && q[n] <= high[n] + NEAR_TRACE)
            })
        };
        for (k, source) in edges.iter().enumerate() {
            if source.edge.is_empty() {
                if crate::tracing() && near_curve(&source.curve) {
                    missed.push((0.0, Missed::Unnamed(source.body)));
                }
                continue;
            }
            let entry = projected.entry(k).or_insert_with(|| {
                let curves = curves_of(source)?;
                let [c] = curves.as_slice() else {
                    return None;
                };
                match project(std::slice::from_ref(c), frame).pop()? {
                    Projected::Curve(p) => Some((c.clone(), p)),
                    Projected::Point(_) => None,
                }
            });
            let Some((_, piece)) = entry else {
                if crate::tracing() && near_curve(&source.curve) {
                    missed.push((0.0, Missed::NoCurve(source.edge.clone())));
                }
                continue;
            };
            let Some((a, b)) = piece.ends() else {
                continue;
            };
            let (lo, hi) = piece.bounds();
            if (0..2).any(|n| hi[n] < low[n] - tolerance || lo[n] > high[n] + tolerance) {
                continue;
            }
            let off = off_curve(piece, &curve);
            if off > tolerance {
                if crate::tracing() {
                    missed.push((off, Missed::Off(source.edge.clone(), a, b, off)));
                }
                continue;
            }
            let (ta, tb) = (curve.closest(a).0, curve.closest(b).0);
            if ta <= tb {
                pieces.push((k, ta, a, b));
            } else {
                pieces.push((k, tb, b, a));
            }
        }
        let same_edge = |x: usize, y: usize| {
            let (x, y) = (&edges[x], &edges[y]);
            x.body == y.body && x.edge == y.edge && x.path == y.path
        };
        // (Pieces by their index in `pieces`.)
        let one_edge = |next: &[usize]| {
            next.iter()
                .all(|&j| same_edge(pieces[j].0, pieces[next[0]].0))
        };
        // Of several edges starting at one point, those in the sketch's
        // plane; then of coincident copies, the one in the sketch's body.
        let narrow = |next: Vec<usize>| -> Vec<usize> {
            if next.is_empty() || one_edge(&next) {
                return next;
            }
            let planar: Vec<usize> = next
                .iter()
                .copied()
                .filter(|&j| {
                    projected
                        .get(&pieces[j].0)
                        .and_then(Option::as_ref)
                        .is_some_and(|(c, _)| curve_in_plane(c, frame))
                })
                .collect();
            let next = if planar.is_empty() { next } else { planar };
            if one_edge(&next) {
                return next;
            }
            let copies = next.iter().all(|&j| {
                edges[pieces[j].0].path.is_none()
                    && same_point(pieces[j].3, pieces[next[0]].3, tolerance)
            });
            if copies && let Some(body) = own_body {
                let own: Vec<usize> = next
                    .iter()
                    .copied()
                    .filter(|&j| edges[pieces[j].0].body == body)
                    .collect();
                if !own.is_empty() && one_edge(&own) {
                    return own;
                }
            }
            next
        };
        // From the curve's start to its end, one piece after another.
        let mut chain: Vec<usize> = Vec::new();
        let mut at = start;
        let mut done = false;
        for _ in 0..pieces.len() {
            let next: Vec<&Piece> = narrow(
                (0..pieces.len())
                    .filter(|&j| {
                        same_point(pieces[j].2, at, tolerance) && !chain.contains(&pieces[j].0)
                    })
                    .collect(),
            )
            .into_iter()
            .map(|j| &pieces[j])
            .collect();
            let Some(first) = next.first() else {
                break;
            };
            if next.iter().any(|p| !same_edge(p.0, first.0)) {
                if crate::tracing() {
                    eprintln!(
                        "import:   linked {}: {} edges start at {at:?}: {:?}",
                        e["id"],
                        next.len(),
                        next.iter().map(|p| &edges[p.0].edge).collect::<Vec<_>>()
                    );
                }
                chain.clear();
                break;
            }
            if let Some(last) = chain.last()
                && (edges[*last].body != edges[first.0].body
                    || edges[*last].path != edges[first.0].path)
            {
                chain.clear();
                break;
            }
            chain.push(first.0);
            at = first.3;
            if same_point(at, end, tolerance) {
                done = true;
                break;
            }
        }
        if !done || chain.is_empty() {
            // On a part of one edge, or of edges end to end (mitcad#2921).
            if let Some(part) = partial_chain(
                i,
                &e["id"],
                &curve,
                e["type"].as_str(),
                frame,
                edges,
                &projected,
                own_body,
                tolerance,
            ) {
                out.push(part);
                continue;
            }
            if crate::tracing() && !pieces.is_empty() {
                eprintln!(
                    "import:   linked {} from {start:?} to {end:?}: no chain of its {} pieces {:?}",
                    e["id"],
                    pieces.len(),
                    pieces
                        .iter()
                        .map(|p| (&edges[p.0].edge, p.1, p.2, p.3))
                        .collect::<Vec<_>>()
                );
            }
            if crate::tracing() && !missed.is_empty() {
                // The closest first.
                missed.sort_by(|a, b| a.0.total_cmp(&b.0));
                eprintln!(
                    "import:   linked {} from {start:?} to {end:?}: {} near edges are no piece of it: {:?}",
                    e["id"],
                    missed.len(),
                    missed.iter().take(12).map(|(_, m)| m).collect::<Vec<_>>()
                );
            }
            continue;
        }
        let curves: Vec<Curve3> = chain
            .iter()
            .filter_map(|k| {
                projected
                    .get(k)
                    .and_then(|p| p.as_ref())
                    .map(|p| p.0.clone())
            })
            .collect();
        let Some(joined) = mitcad_model::sketch::project::join_curves(&curves) else {
            continue;
        };
        // Of the curve's kind, and all of it on the joined curve.
        let Some(Projected::Curve(whole)) = project(std::slice::from_ref(&joined), frame).pop()
        else {
            continue;
        };
        let kind_ok = kind_fits(&whole, e["type"].as_str());
        if !kind_ok || off_curve(&curve, &whole) > tolerance {
            if crate::tracing() {
                eprintln!(
                    "import:   linked {} on {} edges: not a projection of its kind",
                    e["id"],
                    chain.len()
                );
            }
            continue;
        }
        if crate::tracing() {
            eprintln!(
                "import:   linked {} on {} edges, {:.2e} mm off",
                e["id"],
                chain.len(),
                off_curve(&curve, &whole).max(off_curve(&whole, &curve))
            );
        }
        out.push(Chain {
            entity: i,
            edges: chain,
            curve: joined.clone(),
            part: None,
            whole: joined,
        });
    }
    out
}

/// The keys of the regions [`held_regions`] finds ([`keys_of`]).
#[cfg(test)]
fn region_keys(entities: &[Value], constraints: &[Value]) -> Vec<String> {
    keys_of(&held_regions(entities, constraints))
}

/// The keys of `regions` (those of [`held_regions`]), sorted, each with
/// its curves' directions left out (a line turned to run as its edge
/// bounds the same region): the regions' keys compare the sketch's
/// regions, found once for the keys and the areas (mitcad#5880).
fn keys_of(regions: &[Region]) -> Vec<String> {
    let mut keys: Vec<String> = regions
        .iter()
        .map(|r| unoriented(&r.profile.key.to_string()))
        .collect();
    keys.sort();
    keys
}

/// The regions the sketch's curves (not construction ones) bound, where
/// the entities place them with the points the file holds on a curve
/// (`coincident` with a curve) on it and those it holds on a point at that
/// point, as the solver puts them: a change that keeps them keeps the
/// profiles the features after the sketch name.
fn held_regions(entities: &[Value], constraints: &[Value]) -> Vec<Region> {
    let mut held: Vec<Value> = entities.to_vec();
    // The entities by id, in their order, and the lines of the sketch's
    // own by their end points: looked up, not searched for through every
    // entity per coincidence (mitcad#5880: a sketch of about 4900 linked
    // curves held by as many coincidences). Only the positions and radii
    // of `held` change below, never ids, kinds or ends.
    let mut by_id: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut lines_at: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, e) in entities.iter().enumerate() {
        if let Some(id) = e["id"].as_str() {
            by_id.entry(id).or_default().push(i);
        }
        if e["type"] == "line" && e["construction"] != json!(true) {
            for key in ["start", "end"] {
                if let Some(p) = e[key].as_str() {
                    let list = lines_at.entry(p).or_default();
                    if list.last() != Some(&i) {
                        list.push(i);
                    }
                }
            }
        }
    }
    // The first entity with id `id` that `kind` takes.
    let first = |held: &[Value], id: &str, kind: &dyn Fn(&Value) -> bool| -> Option<usize> {
        by_id.get(id)?.iter().copied().find(|k| kind(&held[*k]))
    };
    // Where `id` is (the first entity with that id, as [`point_at`]).
    let at_in = |held: &[Value], id: &str| -> Option<[f64; 2]> {
        let e = &held[*by_id.get(id)?.first()?];
        let at = e["at"].as_array()?;
        Some([at.first()?.as_f64()?, at.get(1)?.as_f64()?])
    };
    let is_point = |e: &Value| e["type"] == "point";
    // The points a fixed curve (a linked curve the replay's edge places)
    // ends on or passes through: the solver keeps them.
    let on_fixed: std::collections::HashSet<String> = entities
        .iter()
        .filter(|e| e["type"] != "point" && e["fixed"] == json!(true))
        .flat_map(|e| {
            ["start", "end", "center"]
                .iter()
                .filter_map(|k| e[*k].as_str().map(str::to_owned))
                .chain(
                    e["control"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_owned)),
                )
                .collect::<Vec<_>>()
        })
        .collect();
    for c in constraints {
        let (Some("coincident"), Some(point), Some(on)) = (
            c["type"].as_str(),
            c["point"].as_str(),
            c["entity"].as_str(),
        ) else {
            continue;
        };
        // A point coincident with a point is where that one is, as the
        // solver puts it (a corner on a projected curve's end that the
        // replay's edge gives micrometres off the file's).
        if let Some(target) = first(&held, on, &is_point)
            .map(|k| held[k]["at"].clone())
            .filter(|at| at.is_array())
        {
            if let Some(k) = first(&held, point, &is_point) {
                held[k]["at"] = target;
            }
            continue;
        }
        // A fixed point (a linked curve's end, where the replay's edge puts
        // it) on a circle of the sketch's own: the solver keeps the point
        // and the circle's radius goes through it (mitcad#2921: a circle
        // the file holds through an outline's corner, which the replay's
        // edges put micrometres off the file's).
        let fixed_at = first(&held, point, &|e| {
            is_point(e) && (e["fixed"] == json!(true) || on_fixed.contains(point))
        })
        .and_then(|k| held[k]["id"].as_str())
        .and_then(|id| at_in(&held, id));
        let free_circle = first(&held, on, &|e| {
            e["type"] == "circle" && e["fixed"] != json!(true)
        });
        if let (Some(p), Some(k)) = (fixed_at, free_circle)
            && let Some(c) = held[k]["center"].as_str().and_then(|id| at_in(&held, id))
        {
            held[k]["radius"] = json!((p[0] - c[0]).hypot(p[1] - c[1]));
            continue;
        }
        let Some(curve) = first(&held, on, &|e| e["type"] != "point")
            .and_then(|k| entity_curve_with(&held[k], &|id| at_in(&held, id)))
        else {
            continue;
        };
        let Some(at) = first(&held, point, &is_point).and_then(|k| {
            let p = &mut held[k];
            let at = p["at"]
                .as_array()
                .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))?;
            let at = on_carrier(&curve, at);
            p["at"] = json!(at);
            Some(at)
        }) else {
            continue;
        };
        // A line's end held on a circle the line touches is the touch.
        let lines = lines_at.get(point).map_or(&[][..], Vec::as_slice);
        if let Some(touch) = touch_of_end(&held, lines, point, &curve, at, &|id| at_in(&held, id))
            && let Some(k) = first(&held, point, &is_point)
        {
            held[k]["at"] = json!(touch);
        }
    }
    let curves: Vec<(u32, Curve2)> = held
        .iter()
        .filter(|e| e["construction"] != json!(true) && e["type"] != "point")
        .filter_map(|e| {
            let curve = entity_curve_with(e, &|id| at_in(&held, id))?;
            let n: u32 = e["id"].as_str()?.get(1..)?.parse().ok()?;
            Some((n, curve))
        })
        .collect();
    regions_once(curves)
}

/// Where the line that ends at `point` (at `at`, held on the circle or arc
/// `round`) touches `round`'s circle, when it does within
/// [`crate::sketch::touches::TOUCH`] and its end lies within the geometric
/// tolerance of the touch: a smooth join the file's numbers hold to a double
/// root, whose end they place only to the square root of their error
/// (mitcad#4391: a line tangent to a circle of 5 within 7e-12 mm, its end
/// held on the circle 2.9e-5 mm before the touch, where the regions'
/// arrangement merges points within 1e-5 mm: the line's end and its touch
/// two points, the line bounding no region; at the circle's other side the
/// same join's end lay 4.4e-7 mm from its touch, one point).
/// `lines` are the indices into `entities`, in order, of the lines of the
/// sketch's own (not construction) that start or end at `point`; `at_of`
/// where a point is (by id).
fn touch_of_end(
    entities: &[Value],
    lines: &[usize],
    point: &str,
    round: &Curve2,
    at: [f64; 2],
    at_of: &dyn Fn(&str) -> Option<[f64; 2]>,
) -> Option<[f64; 2]> {
    let (Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. }) = round else {
        return None;
    };
    lines.iter().map(|k| &entities[*k]).find_map(|e| {
        let other = if e["start"] == point {
            e["end"].as_str()?
        } else if e["end"] == point {
            e["start"].as_str()?
        } else {
            return None;
        };
        let q = at_of(other)?;
        let d = [at[0] - q[0], at[1] - q[1]];
        let len = d[0].hypot(d[1]);
        if len <= 0.0 {
            return None;
        }
        let u = [d[0] / len, d[1] / len];
        let s = (center[0] - q[0]) * u[0] + (center[1] - q[1]) * u[1];
        let foot = [q[0] + s * u[0], q[1] + s * u[1]];
        let off = (center[0] - foot[0]).hypot(center[1] - foot[1]);
        ((off - radius).abs() <= crate::sketch::touches::TOUCH
            && (foot[0] - at[0]).hypot(foot[1] - at[1]) <= refs::geometric_tolerance())
        .then_some(foot)
    })
}

/// The point of `curve`'s carrier nearest to `at`: of a line's infinite
/// extension, an arc's full circle, an elliptical arc's full ellipse, as
/// the solver holds a point on a curve (`Constraint::PointOnCurve`); a
/// spline's own range. A centre held on a short construction line's
/// extension stays where it is (mitcad#4391: the centre of an arc of radius
/// 8, on a vertical construction line 8 to 10 mm above it, was taken to the
/// line's end, and the arc bulged across a concentric arc of radius 10:
/// regions the file's sketch has not).
fn on_carrier(curve: &Curve2, at: [f64; 2]) -> [f64; 2] {
    let carrier = match curve {
        Curve2::Line { a, b } => {
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            if len2 > 0.0 {
                let t = ((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / len2;
                return [a[0] + t * d[0], a[1] + t * d[1]];
            }
            return *a;
        }
        Curve2::Arc { center, radius, .. } => Curve2::Circle {
            center: *center,
            radius: *radius,
            start: 0.0,
        },
        Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            ..
        } => Curve2::Ellipse {
            center: *center,
            major: *major,
            minor: *minor,
            rotation: *rotation,
        },
        other => other.clone(),
    };
    carrier.point(carrier.closest(at).0)
}

/// The regions the profile curves `curves` (by entity number) bound, a
/// curve drawn twice once.
fn regions_once(mut curves: Vec<(u32, Curve2)>) -> Vec<Region> {
    // A curve the sketch draws twice (mitcad#4069: a second line on the
    // first, between points of its own) bounds nothing the first does not:
    // once, the first by its id. Left in, the two lie apart by whatever
    // the last digits of their numbers give, and the regions along them
    // depend on that (the file's numbers put them 1e-14 mm apart, a solve
    // 1.4e-5 mm, where two regions beside them came out as one).
    curves.sort_by_key(|(n, _)| *n);
    let mut once: Vec<(u32, Curve2)> = Vec::with_capacity(curves.len());
    for (n, curve) in curves {
        if !once
            .iter()
            .any(|(_, c)| drawn_twice(c, &curve, DRAWN_TWICE))
        {
            once.push((n, curve));
        }
    }
    let curves: Vec<RegionCurve> = once
        .into_iter()
        .map(|(n, curve)| RegionCurve::new(EntityUid(n), curve))
        .collect();
    regions(&curves)
}

/// How far apart (mm) the ends and centres of two curves may lie for the
/// one to be the other drawn twice ([`drawn_twice`]).
const DRAWN_TWICE: f64 = 1e-4;

/// Whether `a` and `b` are one curve drawn twice: two lines with the same
/// ends (either way round), two circles with the same centre and radius,
/// two arcs with the same centre, radius and ends, all within `tolerance`.
fn drawn_twice(a: &Curve2, b: &Curve2, tolerance: f64) -> bool {
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= tolerance;
    let at = |c: [f64; 2], r: f64, angle: f64| [c[0] + r * angle.cos(), c[1] + r * angle.sin()];
    match (a, b) {
        (Curve2::Line { a: p, b: q }, Curve2::Line { a: r, b: s }) => {
            (near(*p, *r) && near(*q, *s)) || (near(*p, *s) && near(*q, *r))
        }
        (
            Curve2::Circle {
                center: c,
                radius: r,
                ..
            },
            Curve2::Circle {
                center: d,
                radius: s,
                ..
            },
        ) => near(*c, *d) && (r - s).abs() <= tolerance,
        (
            Curve2::Arc {
                center: c,
                radius: r,
                start: a0,
                end: a1,
            },
            Curve2::Arc {
                center: d,
                radius: s,
                start: b0,
                end: b1,
            },
        ) => {
            near(*c, *d)
                && (r - s).abs() <= tolerance
                && near(at(*c, *r, *a0), at(*d, *s, *b0))
                && near(at(*c, *r, *a1), at(*d, *s, *b1))
        }
        _ => false,
    }
}

/// Whether two sets of a sketch's regions are the same areas within
/// `tolerance` (mm), where their keys differ (mitcad#2921): every region
/// wider than `tolerance` (twice its area over its boundary's length) of
/// one has one of the other with as many holes, its area within
/// `tolerance` times its boundary's length and its centroid within
/// `tolerance`; regions no wider are left out. The replay's outline lies
/// on a circle of the sketch's own where the file's splines run beside it
/// micrometres away: the sliver between them is gone, and the region
/// beside it is bounded by the circle alone along there.
fn regions_alike(before: &[Region], after: &[Region], tolerance: f64) -> bool {
    let length = |ring: &[[f64; 2]]| {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
            .sum::<f64>()
    };
    let boundary = |r: &Region| length(&r.outline) + r.holes.iter().map(|h| length(h)).sum::<f64>();
    let wide = |r: &&Region| 2.0 * r.area > tolerance * boundary(r);
    let before: Vec<&Region> = before.iter().filter(wide).collect();
    let mut after: Vec<&Region> = after.iter().filter(wide).collect();
    if before.len() != after.len() {
        return false;
    }
    before.iter().all(|r| {
        let reach = tolerance * boundary(r);
        let Some(k) = after.iter().position(|s| {
            s.holes.len() == r.holes.len()
                && (s.area - r.area).abs() <= reach
                && (s.centroid[0] - r.centroid[0]).hypot(s.centroid[1] - r.centroid[1]) <= tolerance
        }) else {
            return false;
        };
        after.swap_remove(k);
        true
    })
}

/// Whether the sketch solved bounds the regions the file's numbers do
/// ([`held_regions`], [`keys_of`]): `solved` the points where the solver put them
/// (mitcad#396; a solve that moves points within the import's geometric
/// tolerance is the file's sketch only where its regions stay).
pub(crate) fn regions_kept(
    entities: &[Value],
    constraints: &[Value],
    solved: &std::collections::BTreeMap<EntityUid, [f64; 2]>,
) -> bool {
    let moved: Vec<Value> = entities
        .iter()
        .map(|e| {
            let mut e = e.clone();
            if e["type"] == "point"
                && let Some(at) = e["id"]
                    .as_str()
                    .and_then(|id| id.strip_prefix('p')?.parse::<u32>().ok())
                    .and_then(|n| solved.get(&EntityUid(n)))
            {
                e["at"] = json!(at);
            }
            e
        })
        .collect();
    // (Each set of regions found once, for the keys and the areas.)
    let (file, solve) = (
        held_regions(entities, constraints),
        held_regions(&moved, constraints),
    );
    if keys_of(&file) == keys_of(&solve) {
        return true;
    }
    // The same areas within the import's tolerance (mitcad#4069, as
    // mitcad#2921's [`regions_alike`]): where the sketch draws a curve twice
    // (two lines along one another, end to end alike), which of the two
    // bounds a region turns on the last digits of their numbers, so the
    // keys of the same regions name the one or the other. Region for
    // region: two regions the file's numbers part only at a point (a circle
    // its sizes put on a line) that a solve makes one (the circle
    // micrometres off the line) are a change: the bodies made of them have
    // other faces (mitcad#4069: an extrusion of such a solve gave 32 faces
    // where the file's has 40, and the next feature's faces missed the
    // file's).
    let alike = regions_alike(&file, &solve, refs::geometric_tolerance());
    if crate::tracing() {
        eprintln!(
            "import:   the solve's regions have other keys than the file's numbers'; the same \
             areas: {alike}"
        );
        if !alike {
            let list = |rs: &[Region]| -> Vec<String> {
                rs.iter()
                    .map(|r| {
                        format!(
                            "{:.4}@{:.3},{:.3}/{}",
                            r.area, r.centroid[0], r.centroid[1], r.profile.key
                        )
                    })
                    .collect()
            };
            eprintln!("import:     file: {:?}", list(&file));
            eprintln!("import:     solve: {:?}", list(&solve));
        }
    }
    alike
}

/// Whether the curves of a solved sketch (`curves`, by entity number: the
/// solver's own, radii included) bound the regions the file's numbers do
/// (mitcad#4168), as [`regions_kept`] checks with the solved points. A
/// circle the solve keeps tangent to a line by a constraint the import adds
/// (the file's sizes put it there, `sketch::touches`) can have another
/// radius or centre than its points and the file's radius give, and only
/// the solved curve touches the line.
pub(crate) fn regions_kept_by_curves(
    entities: &[Value],
    constraints: &[Value],
    curves: &std::collections::BTreeMap<EntityUid, Curve2>,
) -> bool {
    let solved: Vec<(u32, Curve2)> = entities
        .iter()
        .filter(|e| e["construction"] != json!(true) && e["type"] != "point")
        .filter_map(|e| {
            let n: u32 = e["id"].as_str()?.strip_prefix('c')?.parse().ok()?;
            Some((n, curves.get(&EntityUid(n))?.clone()))
        })
        .collect();
    let file = held_regions(entities, constraints);
    let solve = regions_once(solved);
    let keys = |rs: &[Region]| {
        let mut keys: Vec<String> = rs
            .iter()
            .map(|r| unoriented(&r.profile.key.to_string()))
            .collect();
        keys.sort();
        keys
    };
    let kept =
        keys(&file) == keys(&solve) || regions_alike(&file, &solve, refs::geometric_tolerance());
    if crate::tracing() {
        eprintln!("import:   the solved curves bound the file's regions: {kept}");
        if !kept {
            // The regions of either side the other has not (by key).
            let (a, b) = (keys(&file), keys(&solve));
            let only = |x: &[String], y: &[String]| -> Vec<String> {
                x.iter().filter(|k| !y.contains(k)).cloned().collect()
            };
            let area = |rs: &[Region], ks: &[String]| -> Vec<String> {
                rs.iter()
                    .filter(|r| ks.contains(&unoriented(&r.profile.key.to_string())))
                    .map(|r| {
                        format!(
                            "{:.4}@{:.3},{:.3}/{}",
                            r.area, r.centroid[0], r.centroid[1], r.profile.key
                        )
                    })
                    .collect()
            };
            eprintln!(
                "import:     only the file's: {:?}\nimport:     only the solve's: {:?}",
                area(&file, &only(&a, &b)),
                area(&solve, &only(&b, &a))
            );
            // The curves those regions name, the file's and the solve's.
            let named: std::collections::BTreeSet<u32> = only(&a, &b)
                .iter()
                .chain(&only(&b, &a))
                .flat_map(|k| {
                    k.split(|ch: char| !ch.is_ascii_alphanumeric())
                        .filter_map(|w| w.strip_prefix('c')?.parse::<u32>().ok())
                        .collect::<Vec<_>>()
                })
                .collect();
            for e in entities {
                let Some(n) = e["id"]
                    .as_str()
                    .and_then(|id| id.strip_prefix('c')?.parse::<u32>().ok())
                else {
                    continue;
                };
                if named.contains(&n) {
                    eprintln!(
                        "import:     c{n}: file {:?}; solve {:?}",
                        entity_curve(entities, e),
                        curves.get(&EntityUid(n))
                    );
                }
            }
        }
    }
    kept
}

/// A sketch curve entity as a curve of the plane.
fn entity_curve(entities: &[Value], e: &Value) -> Option<Curve2> {
    entity_curve_with(e, &|id| point_at(entities, id))
}

/// [`entity_curve`] with its points at `at` (by point id).
fn entity_curve_with(e: &Value, at: &dyn Fn(&str) -> Option<[f64; 2]>) -> Option<Curve2> {
    match e["type"].as_str()? {
        "spline" => spline_curve(e, at),
        _ => snap::curve_of(e, &|id: &Value| id.as_str().and_then(at), None),
    }
}

/// A region key with each segment's two neighbours in order, and the
/// segments sorted: `r{c3[c1,c2],c1[c3,c2]}` and `r{c1[c2,c3],c3[c1,c2]}`
/// are the same.
fn unoriented(key: &str) -> String {
    let inner = key
        .strip_prefix("r{")
        .and_then(|k| k.strip_suffix('}'))
        .unwrap_or(key);
    let mut segments: Vec<String> = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (i, ch) in inner.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => depth -= 1,
            ',' if depth == 0 => {
                segments.push(inner[start..i].to_owned());
                start = i + 1;
            }
            _ => {}
        }
    }
    segments.push(inner[start..].to_owned());
    let mut segments: Vec<String> = segments
        .into_iter()
        .map(|s| match (s.find('['), s.find(']')) {
            (Some(open), Some(close)) if close > open => {
                let mut ends: Vec<&str> = s[open + 1..close].split(',').collect();
                ends.sort_unstable();
                format!("{}[{}]{}", &s[..open], ends.join(","), &s[close + 1..])
            }
            _ => s,
        })
        .collect();
    segments.sort();
    format!("r{{{}}}", segments.join(","))
}

/// The linked curves that are projections of `found` chains of edges
/// (mitcad#389) put where the projection of the joined edges is, with the
/// projections recording them (a chain of several edges as the first
/// edge's projection with the rest in its `chain`). A line keeps its
/// points; a spline its end points, its other control points made anew
/// (the file's are dropped). `target` is the occurrence path the sketch's
/// component is seen at.
pub(crate) fn resolve_chains(
    parts: &mut SketchParts,
    frame: &SketchFrame,
    edges: &[EdgeSource],
    found: &[Chain],
    target: &[OccurrenceUid],
    out: &mut Resolved,
) {
    // Nothing to put anywhere (mitcad#5880: the regions of a sketch of
    // about 4900 curves were found three times over for none).
    if found.is_empty() {
        return;
    }
    // New points are numbered after every entity and text: points, curves
    // and texts share one numbering, and the sketch's texts take the
    // numbers after its entities (mitcad#3358: a new point had a text's
    // number, and the sketch was refused).
    let first_new = parts
        .entities
        .iter()
        .chain(&parts.texts)
        .filter_map(|e| e["id"].as_str()?.get(1..)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    // (By id: a spline's replaced control points leave the entities.)
    let found: Vec<(Value, &Chain)> = found
        .iter()
        .map(|c| (parts.entities[c.entity]["id"].clone(), c))
        .collect();
    let before_regions = held_regions(&parts.entities, &parts.constraints);
    let before = keys_of(&before_regions);
    // The regions kept: the same keys, or the same areas within the
    // import's tolerance (mitcad#2921, [`regions_alike`]); `after` the
    // regions now and their keys.
    let kept = |(regions, keys): &(Vec<Region>, Vec<String>)| {
        *keys == before || regions_alike(&before_regions, regions, refs::geometric_tolerance())
    };
    let now = |parts: &SketchParts| {
        let regions = held_regions(&parts.entities, &parts.constraints);
        let keys = keys_of(&regions);
        (regions, keys)
    };
    let saved = (parts.entities.clone(), parts.positions.clone());
    // All of them at once (curves the file's numbers join where the
    // replay's edges meet: each alone would open the loop), else one at a
    // time.
    let mut next = first_new;
    let made: Vec<(Value, bool)> = found
        .iter()
        .filter_map(|(id, chain)| apply_chain(parts, frame, edges, id, chain, target, &mut next))
        .collect();
    let after = (!made.is_empty()).then(|| now(parts));
    let all_kept = after.as_ref().is_some_and(kept);
    if crate::tracing()
        && let Some((_, after)) = &after
        && *after != before
    {
        if all_kept {
            eprintln!(
                "import:   linked curves on chains of edges: the regions' keys change, their areas stay within the tolerance"
            );
        }
        eprintln!(
            "import:   linked curves on chains of edges: the regions {:?} would be {:?}",
            before
                .iter()
                .filter(|k| !after.contains(k))
                .collect::<Vec<_>>(),
            after
                .iter()
                .filter(|k| !before.contains(k))
                .collect::<Vec<_>>()
        );
        // Where each curve starts and ends, and of what kind, before and
        // after.
        let ends_of = |entities: &[Value], id: &Value| {
            let e = entities.iter().find(|x| x["id"] == *id)?;
            let curve = entity_curve(entities, e)?;
            Some((e["type"].clone(), curve.ends()))
        };
        // (The first 40 of a large sketch.)
        let curves = saved.0.iter().filter(|e| e["type"] != "point").take(40);
        for id in curves.map(|e| &e["id"]) {
            eprintln!(
                "import:     {id}: {:?} -> {:?}",
                ends_of(&saved.0, id),
                ends_of(&parts.entities, id)
            );
        }
    }
    if all_kept {
        for (projection, other) in made {
            out.other += usize::from(other);
            out.projections.push(projection);
        }
        return;
    }
    (parts.entities, parts.positions) = saved;
    let mut next = first_new;
    for (id, chain) in &found {
        let saved = (parts.entities.clone(), parts.positions.clone());
        let Some((projection, other)) =
            apply_chain(parts, frame, edges, id, chain, target, &mut next)
        else {
            continue;
        };
        // Where the replay's curve would change the regions the file's
        // numbers make (as a snap must not, mitcad#227), the curve stays.
        if !kept(&now(parts)) {
            if crate::tracing() {
                eprintln!(
                    "import:   linked {id} on {} edges: kept, the regions would change",
                    chain.edges.len()
                );
            }
            (parts.entities, parts.positions) = saved;
            continue;
        }
        out.other += usize::from(other);
        out.projections.push(projection);
    }
}

/// One linked curve of [`resolve_chains`] put where its chain projects:
/// its projection and whether it is of another component; None, `parts`
/// as it was, where it cannot be.
fn apply_chain(
    parts: &mut SketchParts,
    frame: &SketchFrame,
    edges: &[EdgeSource],
    id: &Value,
    chain: &Chain,
    target: &[OccurrenceUid],
    next: &mut u32,
) -> Option<(Value, bool)> {
    let i = parts.entities.iter().position(|x| x["id"] == *id)?;
    let saved = (parts.entities.clone(), parts.positions.clone());
    let mut counter = 0;
    let fresh = entities(
        &project(std::slice::from_ref(&chain.curve), frame),
        &mut || {
            counter += 1;
            EntityUid(counter)
        },
    );
    let curve = fresh.last()?;
    let at = |id: EntityUid| {
        fresh.iter().find_map(|f| match f.kind {
            EntityKind::Point { at } if f.id == id => Some(at),
            _ => None,
        })
    };
    let points = curve.kind.points();
    let e = parts.entities[i].clone();
    // The file's points the fresh ones become, by position: a line's
    // ends, a spline's end control points; the rest are new.
    let ends: Vec<String> = match e["type"].as_str() {
        Some("line" | "arc") => vec![
            e["start"].as_str().unwrap_or_default().to_owned(),
            e["end"].as_str().unwrap_or_default().to_owned(),
        ],
        _ => {
            let control = e["control"].as_array().cloned().unwrap_or_default();
            vec![
                control
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                control
                    .last()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            ]
        }
    };
    let (first, last) = curve.kind.ends()?;
    let (first, last) = (&first, &last);
    // Its other points: a spline's inner control points, an arc's centre.
    let others: Vec<EntityUid> = points
        .iter()
        .copied()
        .filter(|p| p != first && p != last)
        .collect();
    // (The projection may run the other way round.)
    let swap = match (
        at(*first),
        point_at(&parts.entities, &ends[0]),
        point_at(&parts.entities, &ends[1]),
    ) {
        (Some(a), Some(s), Some(t)) => {
            (a[0] - t[0]).hypot(a[1] - t[1]) < (a[0] - s[0]).hypot(a[1] - s[1])
        }
        _ => false,
    };
    let mut ids: HashMap<EntityUid, String> = HashMap::new();
    ids.insert(*first, ends[usize::from(swap)].clone());
    ids.insert(*last, ends[1 - usize::from(swap)].clone());
    ids.insert(curve.id, e["id"].as_str().unwrap_or_default().to_owned());
    // An arc's centre stays the file's point, where the projection's is.
    if e["type"] == "arc"
        && let (EntityKind::Arc { center, .. }, Some(id)) = (&curve.kind, e["center"].as_str())
    {
        ids.insert(*center, id.to_owned());
    }
    // A spline's other control points (or the centre of the arc it
    // becomes), new; the file's go.
    if e["type"] == "spline" {
        let old: Vec<String> = e["control"]
            .as_array()
            .map(|c| {
                c.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .filter(|id| !ends.contains(id))
                    .collect()
            })
            .unwrap_or_default();
        let used_elsewhere = |id: &str| {
            parts.entities.iter().enumerate().any(|(k, x)| {
                k != i && x["id"] != id && x.to_string().contains(&format!("\"{id}\""))
            }) || parts
                .constraints
                .iter()
                .chain(&parts.dimensions)
                .any(|c| c.to_string().contains(&format!("\"{id}\"")))
        };
        if old.iter().any(|id| used_elsewhere(id)) {
            return None;
        }
        parts.entities.retain(|x| {
            !x["id"]
                .as_str()
                .is_some_and(|id| old.iter().any(|o| o == id))
        });
        let old_numbers: Vec<u32> = old
            .iter()
            .filter_map(|id| id.get(1..)?.parse().ok())
            .collect();
        parts.positions.retain(|(n, _)| !old_numbers.contains(n));
        for p in &others {
            *next += 1;
            let next = *next;
            ids.insert(*p, format!("p{next}"));
            if let Some(xy) = at(*p) {
                parts.entities.push(
                    json!({"id": format!("p{next}"), "type": "point", "at": xy, "fixed": true}),
                );
                parts.positions.push((next, xy));
            }
        }
    }
    let Some(i) = parts.entities.iter().position(|x| x["id"] == e["id"]) else {
        (parts.entities, parts.positions) = saved;
        return None;
    };
    // The curve and its points where the projection puts them.
    for p in &points {
        let (Some(id), Some(xy)) = (ids.get(p), at(*p)) else {
            continue;
        };
        if let Some(x) = parts.entities.iter_mut().find(|x| x["id"] == id.as_str()) {
            x["at"] = json!(xy);
        }
        if let Some(n) = id.get(1..).and_then(|n| n.parse::<u32>().ok())
            && let Some(pos) = parts.positions.iter_mut().find(|(m, _)| *m == n)
        {
            pos.1 = xy;
        }
    }
    let entity = &mut parts.entities[i];
    // A spline the replay's line or arc stands for (mitcad#2921,
    // [`kind_fits`]) loses its spline's fields.
    let unspline = |entity: &mut Value, kind: &str| {
        entity["type"] = json!(kind);
        if let Some(m) = entity.as_object_mut() {
            for key in ["degree", "control", "knots", "weights"] {
                m.remove(key);
            }
        }
    };
    match &curve.kind {
        EntityKind::Line { .. } if e["type"] == "line" => {
            entity["start"] = json!(ids[first]);
            entity["end"] = json!(ids[last]);
        }
        EntityKind::Line { .. } if e["type"] == "spline" => {
            unspline(entity, "line");
            entity["start"] = json!(ids[first]);
            entity["end"] = json!(ids[last]);
        }
        EntityKind::Arc { center, .. } if e["type"] == "arc" && ids.contains_key(center) => {
            entity["center"] = json!(ids[center]);
            entity["start"] = json!(ids[first]);
            entity["end"] = json!(ids[last]);
        }
        EntityKind::Arc { center, .. } if e["type"] == "spline" => {
            unspline(entity, "arc");
            entity["center"] = json!(ids[center]);
            entity["start"] = json!(ids[first]);
            entity["end"] = json!(ids[last]);
        }
        EntityKind::Spline {
            degree,
            control,
            weights,
            knots,
        } => {
            entity["degree"] = json!(degree);
            entity["control"] = json!(control.iter().map(|p| ids[p].clone()).collect::<Vec<_>>());
            entity["knots"] = json!(knots);
            if weights.is_empty() {
                if let Some(m) = entity.as_object_mut() {
                    m.remove("weights");
                }
            } else {
                entity["weights"] = json!(weights);
            }
        }
        _ => {
            (parts.entities, parts.positions) = saved;
            return None;
        }
    }
    let refs: Vec<String> = fresh
        .iter()
        .filter_map(|f| ids.get(&f.id).cloned())
        .collect();
    let source = &edges[chain.edges[0]];
    let mut projection = json!({"source": source.edge, "body": source.body.to_string(),
                                "entities": refs});
    if chain.edges.len() > 1 {
        projection["chain"] = json!(
            chain.edges[1..]
                .iter()
                .map(|k| edges[*k].edge.clone())
                .collect::<Vec<_>>()
        );
    }
    if let Some(part) = chain.part {
        projection["part"] = json!(part);
    }
    if let Some(path) = &source.path {
        projection["link"] = link(path, target);
    }
    Some((projection, source.path.is_some()))
}

/// A curve of an edge moved by a rigid transform (lines and circles; the
/// rest is no source [`snap::sources`] matches).
fn moved(t: &Transform, curve: &CurveGeometry) -> Option<CurveGeometry> {
    Some(match curve {
        CurveGeometry::Line { start, end } => CurveGeometry::Line {
            start: t.apply_point(*start),
            end: t.apply_point(*end),
        },
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => CurveGeometry::Circle {
            center: t.apply_point(*center),
            normal: t.apply_vector(*normal),
            radius: *radius,
            start: t.apply_point(*start),
            end: t.apply_point(*end),
        },
        CurveGeometry::Other { .. } => return None,
    })
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The occurrence path the item's component is seen at: the first of
    /// its paths (the original the file's features are made in, as
    /// [`Importer::original_placement_at`]); None where it is placed
    /// nowhere.
    pub(crate) fn sketch_target(&self) -> Option<Vec<OccurrenceUid>> {
        self.doc
            .assembly()
            .paths_to(self.component)
            .into_iter()
            .min()
    }

    /// From the coordinates of the occurrence path `path`'s component into
    /// the item's component's, seen at `target`, by the placements at the
    /// marker (those the model moves linked geometry by).
    fn to_target(&self, path: &[OccurrenceUid], target: &[OccurrenceUid]) -> Transform {
        inverse(&self.doc.path_transform(target)).after(&self.doc.path_transform(path))
    }

    /// The planar face of another component's body, seen through one of
    /// its occurrences, that a sketch of the item's component with `frame`
    /// lies on (see the module documentation): the definition's `plane`
    /// and `plane_link`, the face's frame in the sketch's component and
    /// an import note.
    ///
    /// Of several faces in the plane (a face split in two by a groove),
    /// those through `face_point` (the file's record of the face the sketch
    /// is drawn on) where any is (mitcad#4081); then the sketch's points
    /// decide ([`plane_face`]). Faces seen through several occurrences of
    /// one component (a part placed several times) are first narrowed to
    /// those of the occurrences the file's reference of the face is in
    /// (`occurrences`, [`in_occurrences`], mitcad#4313); then to those of
    /// the placement and the component the file's record of the face names
    /// (`owner`, [`by_owner`], mitcad#4318: faces of components placed
    /// apart), each where any are.
    pub(crate) fn linked_face_plane(
        &self,
        frame: &SketchFrame,
        points: &[(u32, [f64; 2])],
        face_point: Option<FacePoint>,
        occurrences: &[Vec<OccurrenceUid>],
        owner: &FaceOwner,
    ) -> Option<(Value, Value, SketchFrame, String)> {
        let target = self.sketch_target()?;
        let into = inverse(&self.doc.path_transform(&target));
        // Each body's planar faces, those of the copies of other documents
        // too: the body view leaves those out while the design is replayed,
        // and a sketch on a face of one came in on a fixed plane
        // (mitcad#3120).
        let mut planes: HashMap<BodyUid, mitcad_import_base::planes::Planes> = HashMap::new();
        let mut candidates = Vec::new();
        let sources = self.derive_sources();
        for instance in self.doc.instances() {
            if instance.component == self.component
                || instance.path.iter().any(|o| sources.contains(o))
            {
                continue;
            }
            let faces = planes
                .entry(instance.body)
                .or_insert_with(|| {
                    mitcad_import_base::planes::body_planar_faces(self.doc, instance.body)
                })
                .clone();
            let t = into.after(&instance.transform);
            for (face, plane) in faces.iter() {
                let (origin, normal) = (t.apply_point(plane.origin), t.apply_vector(plane.normal));
                if geom::coplanar(frame, origin, normal, IN_PLANE) {
                    candidates.push(FaceCandidate {
                        path: instance.path.clone(),
                        body: instance.body,
                        face: face.clone(),
                        origin,
                        normal,
                    });
                }
            }
        }
        if crate::tracing() && !candidates.is_empty() {
            let n = geom::normal(frame);
            eprintln!(
                "import:   {} faces of other components in the sketch's plane",
                candidates.len()
            );
            for c in candidates.iter().filter(|c| geom::dot(c.normal, n) > 0.0) {
                eprintln!(
                    "import:     along its normal: {} {} at {}",
                    c.body,
                    c.face,
                    self.doc.assembly().path_name(&c.path)
                );
            }
        }
        // The sketch's points (at most 256 of them) in a candidate's body.
        let step = points.len().div_ceil(256).max(1);
        let kernel = self.doc.kernel();
        let mut points_on = |c: &FaceCandidate| -> usize {
            let Some(shape) = crate::body_scope::shape(self.doc, c.body) else {
                return 0;
            };
            let back = inverse(&into.after(&self.doc.path_transform(&c.path)));
            points
                .iter()
                .step_by(step)
                .filter(|(_, p)| {
                    let at = back.apply_point(frame.point(*p));
                    crate::tick();
                    kernel
                        .face_point_normal(shape, &c.face, at)
                        .is_ok_and(|near| geom::distance(near.point, at) <= IN_PLANE)
                })
                .count()
        };
        let candidates = if occurrences.is_empty() {
            candidates
        } else {
            let all = candidates.len();
            let kept = in_occurrences(candidates, occurrences);
            if crate::tracing() && kept.len() < all {
                eprintln!(
                    "import:     {} of the {all} faces seen through the occurrence the file's reference names",
                    kept.len()
                );
            }
            kept
        };
        let candidates = by_owner(
            candidates,
            owner,
            &|c: &FaceCandidate| self.doc.body_component(c.body),
            &|c: &FaceCandidate| self.doc.path_transform(&c.path),
        );
        if crate::tracing() && *owner != FaceOwner::default() {
            eprintln!(
                "import:     the file's record names component {:?} (a placement: {}): {} faces left",
                owner.component,
                owner.context.is_some(),
                candidates.len()
            );
        }
        let candidates = match face_point {
            Some(at) => through_point(candidates, &mut |c: &FaceCandidate| {
                let p = match at {
                    FacePoint::OnBody(p) => p,
                    FacePoint::InFrame(p) => {
                        inverse(&into.after(&self.doc.path_transform(&c.path))).apply_point(p)
                    }
                };
                let through = self.through_face(c.body, &c.face, p);
                if crate::tracing() && through {
                    eprintln!(
                        "import:     through the file's face point: {} {}",
                        c.body, c.face
                    );
                }
                through
            }),
            None => candidates,
        };
        let c = plane_face(frame, candidates, &mut points_on)?;
        let f = SketchPlane::face_frame(c.origin, c.normal);
        let note = face_note(
            self.doc.assembly(),
            self.doc
                .body_component(c.body)
                .unwrap_or(ComponentUid::ROOT),
            &c.path,
        );
        Some((
            json!({"face": c.face.to_string(), "body": c.body.to_string()}),
            link(&c.path, &target),
            f,
            note,
        ))
    }

    /// Whether face `face` of body `body` passes through `at` (in the
    /// body's coordinates) within the import's geometric tolerance: the
    /// file's record point of a face lies on it, perhaps micrometres off
    /// the replay's (rounded stored values, mitcad#224).
    pub(crate) fn through_face(&self, body: BodyUid, face: &FaceName, at: [f64; 3]) -> bool {
        let Some(shape) = crate::body_scope::shape(self.doc, body) else {
            return false;
        };
        crate::tick();
        self.doc
            .kernel()
            .face_point_normal(shape, face, at)
            .is_ok_and(|near| geom::distance(near.point, at) <= crate::refs::geometric_tolerance())
    }

    /// The edges a linked curve of a sketch of the item's component seen at
    /// `target` may follow: its own component's, and those of the other
    /// components' bodies through each of their occurrences, moved into
    /// its coordinates; bodies whose box does not come near `near` (the
    /// box of the sketch's points in `frame`, mm) are left out.
    pub(crate) fn edge_sources(
        &self,
        target: &[OccurrenceUid],
        frame: &SketchFrame,
        near: Option<([f64; 2], [f64; 2])>,
    ) -> Vec<EdgeSource> {
        let kernel = self.doc.kernel();
        let into = inverse(&self.doc.path_transform(target));
        let mut out = Vec::new();
        let mut edges_of: HashMap<BodyUid, Vec<(Option<String>, CurveGeometry)>> = HashMap::new();
        let mut read = |body: BodyUid| -> Option<Vec<(Option<String>, CurveGeometry)>> {
            if let Some(edges) = edges_of.get(&body) {
                return Some(edges.clone());
            }
            crate::tick();
            let edges = kernel
                .edge_geometries(crate::body_scope::shape(self.doc, body)?)
                .ok()?;
            edges_of.insert(body, edges.clone());
            Some(edges)
        };
        for body in self.doc.component_bodies(self.component) {
            // (Unnamed edges too: the snap puts curves on them.)
            for (name, curve) in read(body).unwrap_or_default() {
                out.push(EdgeSource {
                    body,
                    edge: name.unwrap_or_default(),
                    path: None,
                    curve,
                });
            }
        }
        let comes_near = |shape: &K::Shape, t: &Transform| -> bool {
            let Some((low, high)) = near else {
                return true;
            };
            let Ok(Some(b)) = kernel.bounding_box(shape) else {
                return true;
            };
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for i in 0..8 {
                let corner =
                    std::array::from_fn(|k| if i >> k & 1 == 0 { b.min[k] } else { b.max[k] });
                let p = geom::to_sketch(frame, t.apply_point(corner));
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let margin = 1.0;
            (0..2).all(|k| hi[k] >= low[k] - margin && lo[k] <= high[k] + margin)
        };
        // (Not through derives' hidden sources, mitcad#324.)
        let sources = self.derive_sources();
        for instance in self.doc.instances() {
            if instance.component == self.component
                || instance.path.iter().any(|o| sources.contains(o))
            {
                continue;
            }
            let t = into.after(&instance.transform);
            let Some(shape) = crate::body_scope::shape(self.doc, instance.body) else {
                continue;
            };
            if !comes_near(shape, &t) {
                continue;
            }
            for (name, curve) in read(instance.body).unwrap_or_default() {
                if let Some(curve) = moved(&t, &curve) {
                    out.push(EdgeSource {
                        body: instance.body,
                        edge: name.unwrap_or_default(),
                        path: Some(instance.path.clone()),
                        curve,
                    });
                }
            }
        }
        out
    }

    /// The curves of an edge as the model's projection reads them, in the
    /// item's component's coordinates seen at `target`: one curve, else
    /// None.
    pub(crate) fn edge_curves(
        &self,
        source: &EdgeSource,
        target: &[OccurrenceUid],
    ) -> Option<Vec<Curve3>> {
        let name: TopoName = source.edge.parse().ok()?;
        let shape = crate::body_scope::shape(self.doc, source.body)?;
        let curves = self.doc.kernel().curves_of(shape, &name).ok()?;
        if curves.len() != 1 {
            return None;
        }
        Some(match &source.path {
            Some(path) => {
                let t = self.to_target(path, target);
                curves.iter().map(|c| transform_curve(&t, c)).collect()
            }
            None => curves,
        })
    }

    /// The curves of the item's component's sketches before the marker
    /// that a linked curve may follow (mitcad#3767, see
    /// [`resolve_sketch_curves`]), each where its sketch last solved it;
    /// also the curves whose crossings with its plane its lone points may
    /// be (mitcad#3765, see [`resolve_sketch_sections`]).
    pub(crate) fn sketch_curve_sources(&self, frame: &SketchFrame) -> Vec<SketchCurve> {
        let mut out = Vec::new();
        for entry in self.doc.features().take(self.doc.marker()) {
            let mitcad_model::FeatureDef::Sketch(def) = &entry.def else {
                continue;
            };
            if entry.suppressed || entry.component != self.component {
                continue;
            }
            let Some(output) = self.doc.sketch_output(entry.uid) else {
                continue;
            };
            for id in output.solved.curves.keys() {
                let own = def
                    .entities
                    .iter()
                    .find(|e| e.id == *id)
                    .is_some_and(|e| !e.reference && !e.construction);
                let Some(geometry) = self
                    .doc
                    .sketch_entity_curve(entry.uid, mitcad_model::sketch::Ref::Curve(*id))
                else {
                    continue;
                };
                out.push(SketchCurve::new(entry.uid, *id, own, geometry, frame));
            }
        }
        out
    }
}

/// How far (mm) a point of the sketch may lie from where an earlier
/// sketch's curve crosses its plane and still be taken for that crossing
/// ([`resolve_sketch_sections`]).
const CROSSING: f64 = 1e-6;

/// The points of the sketch that stand alone (no curve of it names them,
/// not fixed, not reference geometry) and lie where one curve of an earlier
/// sketch crosses the sketch's plane (mitcad#3765): each curve's such
/// points made a linked section of it, its points following the fresh
/// crossings, as `sketch.project` with `"section": true` and the curve as
/// its `source` makes them. The file draws a revolution's profile on a
/// plane through the axis and ends its outer line on the point where the
/// wings' tip arc crosses that plane, its bore's line on the hole circle's
/// crossing: so the profile follows the wings' radius and the hole. The
/// file does not mark such points (its points carry no link), so the link
/// is inferred from where they lie: a curve that crosses the plane is
/// taken before a line lying in it (whose ends cross it too), and a point
/// where several of either cross stays as it is. Returns how many points
/// were made sections.
pub(crate) fn resolve_sketch_sections(
    parts: &mut SketchParts,
    frame: &SketchFrame,
    sources: &[SketchCurve],
    resolved: &mut Resolved,
) -> usize {
    let lone = lone_points(parts, resolved);
    if lone.is_empty() || sources.is_empty() {
        return 0;
    }
    let normal = frame.normal();
    let on_plane = |p: [f64; 3]| {
        let d = [
            p[0] - frame.origin[0],
            p[1] - frame.origin[1],
            p[2] - frame.origin[2],
        ];
        (d[0] * normal[0] + d[1] * normal[1] + d[2] * normal[2]).abs() <= CROSSING
    };
    // Each curve's crossings, and whether it lies in the plane.
    let crossings: Vec<(Vec<[f64; 3]>, bool)> = sources
        .iter()
        .map(|s| {
            let lying = matches!(s.geometry, Curve3::Line { start, end } if on_plane(start) && on_plane(end));
            (plane_crossings(&s.geometry, frame.origin, normal), lying)
        })
        .collect();
    // Per curve: (its crossing's index, the point's index among the entities).
    let mut by_source: Vec<Vec<(usize, usize)>> = vec![Vec::new(); sources.len()];
    for (i, id, at) in lone {
        let p = frame.point(at);
        let near = |c: &[f64; 3]| {
            ((c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) + (c[2] - p[2]).powi(2)).sqrt()
                <= CROSSING
        };
        let candidates: Vec<(usize, usize, bool)> = crossings
            .iter()
            .enumerate()
            .filter_map(|(k, (points, lying))| points.iter().position(near).map(|j| (k, j, *lying)))
            .collect();
        let across: Vec<&(usize, usize, bool)> = candidates.iter().filter(|c| !c.2).collect();
        let chosen = match (across.as_slice(), candidates.as_slice()) {
            ([one], _) => **one,
            ([], [one]) => *one,
            _ => {
                if crate::tracing() && !candidates.is_empty() {
                    eprintln!(
                        "import:   point {id} is where {} curves of earlier sketches cross the plane: kept",
                        candidates.len()
                    );
                }
                continue;
            }
        };
        by_source[chosen.0].push((chosen.1, i));
    }
    let mut count = 0;
    for (k, mut points) in by_source.into_iter().enumerate() {
        if points.is_empty() {
            continue;
        }
        // In the curve's order, one point per crossing.
        points.sort();
        points.dedup_by_key(|(j, _)| *j);
        let source = &sources[k];
        let mut ids = Vec::new();
        for (_, i) in &points {
            let e = &mut parts.entities[*i];
            e["fixed"] = json!(true);
            e["reference"] = json!(true);
            if let Some(id) = e["id"].as_str() {
                ids.push(id.to_owned());
            }
        }
        if crate::tracing() {
            eprintln!(
                "import:   points {ids:?} are where {}/{} crosses the plane",
                source.sketch,
                source.curve.curve_name()
            );
        }
        count += ids.len();
        resolved.projections.push(json!({
            "source": {"sketch": source.sketch.to_string(), "curve": source.curve.curve_name()},
            "entities": ids,
            "section": true,
            "by_geometry": true,
        }));
    }
    count
}

/// The points of the sketch that stand alone: no curve of it and no
/// projection made yet (`resolved`) names them, not fixed, not reference
/// geometry; each with its index among the entities, its id and where it
/// is (sketch mm). The points [`resolve_sketch_sections`] may make
/// sections, asked first so that a sketch without them does not gather the
/// earlier sketches' curves.
pub(crate) fn lone_points(
    parts: &SketchParts,
    resolved: &Resolved,
) -> Vec<(usize, String, [f64; 2])> {
    // The points the sketch's curves name, and those projections hold.
    let mut named: Vec<String> = Vec::new();
    for e in &parts.entities {
        if e["type"] == "point" {
            continue;
        }
        for (key, value) in e.as_object().into_iter().flatten() {
            if key == "id" || key == "type" {
                continue;
            }
            match value {
                Value::String(s) => named.push(s.clone()),
                Value::Array(items) => {
                    named.extend(items.iter().filter_map(Value::as_str).map(str::to_owned));
                }
                _ => {}
            }
        }
    }
    named.extend(
        resolved
            .projections
            .iter()
            .flat_map(|p| p["entities"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .map(str::to_owned),
    );
    let mut out = Vec::new();
    for (i, e) in parts.entities.iter().enumerate() {
        if e["type"] != "point" || e["fixed"] == json!(true) || e["reference"] == json!(true) {
            continue;
        }
        let Some(id) = e["id"].as_str() else {
            continue;
        };
        if named.iter().any(|n| n == id) {
            continue;
        }
        let Some(at) = e["at"]
            .as_array()
            .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
        else {
            continue;
        };
        out.push((i, id.to_owned(), at));
    }
    out
}

/// A curve of an earlier sketch a linked curve may follow (mitcad#3767):
/// the sketch, the curve's id there, whether it is the sketch's own curve
/// (not reference or construction geometry), its geometry in the sketch's
/// component's coordinates and the points of its projection onto the
/// importing sketch's plane (sketch mm), to pass over the curves whose
/// points are elsewhere quickly.
#[derive(Debug, Clone)]
pub struct SketchCurve {
    pub sketch: mitcad_model::FeatureUid,
    pub curve: EntityUid,
    pub own: bool,
    pub geometry: Curve3,
    points: Vec<[f64; 2]>,
}

impl SketchCurve {
    pub fn new(
        sketch: mitcad_model::FeatureUid,
        curve: EntityUid,
        own: bool,
        geometry: Curve3,
        frame: &SketchFrame,
    ) -> Self {
        let mut counter = 0;
        let points = entities(
            &project(std::slice::from_ref(&geometry), frame),
            &mut || {
                counter += 1;
                EntityUid(counter)
            },
        )
        .into_iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some(at),
            _ => None,
        })
        .collect();
        Self {
            sketch,
            curve,
            own,
            geometry,
            points,
        }
    }
}

/// The linked curves of `parts` that no edge made a projection of but that
/// are the projection of a curve of an earlier sketch (mitcad#3767), as
/// projections of that curve (`{"source": {"sketch", "curve"}}`), added to
/// `resolved`. The file links a sketch's curves to another sketch's as it
/// links them to edges and stores no source either way: a storage bin's
/// label sketch traces the rectangle the bin's pocket is cut from, whose
/// edges a later rounding shortened on the body, so no edge follows the
/// whole line and the label stayed where it was when the bin grew. A curve
/// follows a sketch's curve when the curve and its points are where that
/// curve projects (within [`EXACT`]) and it is the only such curve, the
/// sketches' own curves before their reference and construction ones;
/// every other curve is left as it was. Lines the projection draws the
/// other way round are turned in `parts`.
pub(crate) fn resolve_sketch_curves(
    parts: &mut SketchParts,
    frame: &SketchFrame,
    sources: &[SketchCurve],
    resolved: &mut Resolved,
) -> usize {
    let mut made: Vec<String> = resolved
        .projections
        .iter()
        .flat_map(|p| p["entities"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let mut count = 0;
    for i in 0..parts.entities.len() {
        let e = &parts.entities[i];
        let Some(id) = e["id"].as_str() else {
            continue;
        };
        let Some(keys) = e["type"].as_str().and_then(point_keys) else {
            continue;
        };
        if e["reference"] != true || made.iter().any(|m| m == id) {
            continue;
        }
        let Some(own_points) = keys
            .iter()
            .map(|k| point_at(&parts.entities, e[*k].as_str()?))
            .collect::<Option<Vec<[f64; 2]>>>()
        else {
            continue;
        };
        let mut found: Vec<(&SketchCurve, Vec<String>, bool)> = Vec::new();
        for source in sources {
            let near = |p: &[f64; 2]| source.points.iter().any(|q| same_point(*p, *q, EXACT));
            if !own_points.iter().all(near) {
                continue;
            }
            let curves = std::slice::from_ref(&source.geometry);
            if let Some((refs, swap)) = as_projection(&parts.entities, i, curves, frame) {
                found.push((source, refs, swap));
            }
        }
        if found.iter().any(|(s, _, _)| s.own) {
            found.retain(|(s, _, _)| s.own);
        }
        let [(source, refs, swap)] = found.as_slice() else {
            if crate::tracing() && !found.is_empty() {
                eprintln!(
                    "import:   linked {id} is where {} sketch curves project: kept fixed",
                    found.len()
                );
            }
            continue;
        };
        if crate::tracing() {
            eprintln!(
                "import:   linked {id} follows {}/c{} of an earlier sketch",
                source.sketch, source.curve.0
            );
        }
        let projection = json!({
            "source": {"sketch": source.sketch.to_string(),
                       "curve": format!("c{}", source.curve.0)},
            "entities": refs,
            "by_geometry": true,
        });
        made.extend(refs.iter().cloned());
        if *swap {
            turn_line(parts, i);
        }
        resolved.projections.push(projection);
        count += 1;
    }
    count
}

#[cfg(test)]
mod sketch_curve_tests;

#[cfg(test)]
mod carrier_4391_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn body(n: u64) -> BodyUid {
        format!("F{n}.b0").parse().unwrap()
    }

    fn face(name: &str) -> FaceName {
        name.parse().unwrap()
    }

    fn candidate(path: &[u32], z: f64, nz: f64) -> FaceCandidate {
        FaceCandidate {
            path: path.iter().map(|o| OccurrenceUid(*o)).collect(),
            body: body(2),
            face: face(if nz > 0.0 { "F2:end" } else { "F2:start" }),
            origin: [0.0, 0.0, z],
            normal: [0.0, 0.0, nz],
        }
    }

    fn at(z: f64) -> SketchFrame {
        SketchFrame {
            origin: [0.0, 0.0, z],
            ..SketchFrame::XY
        }
    }

    /// mitcad#4228: a sketch on a face of a body of the root component (a
    /// reported design's sketch on a root body's face) named an empty
    /// occurrence, "(its occurrence )": the root has none, so its note
    /// names the component alone; a sub-component's keeps its occurrence.
    #[test]
    fn a_root_component_face_s_note_names_no_occurrence() {
        let mut assembly = Assembly::default();
        assembly.root_name = "Knob".to_owned();
        let root = face_note(&assembly, ComponentUid::ROOT, &[]);
        assert_eq!(root, "on a face of Knob");
        assert!(!root.contains("occurrence"), "{root}");
        let insert = assembly.create(Some("Insert"), None);
        assert_eq!(
            face_note(&assembly, insert, &[OccurrenceUid(4)]),
            "on a face of Insert (its occurrence O4)"
        );
    }

    #[test]
    fn the_one_face_in_the_plane_looking_along_the_sketch() {
        let mut none = |_: &FaceCandidate| 0;
        // The board's top face (looking up) and a part's bottom face on it
        // (looking down): the top one.
        let up = candidate(&[1], 1.6, 1.0);
        let down = candidate(&[2], 1.6, -1.0);
        let below = candidate(&[1], 0.0, -1.0);
        assert_eq!(
            plane_face(
                &at(1.6),
                vec![down.clone(), up.clone(), below.clone()],
                &mut none
            ),
            Some(up.clone())
        );
        // Only one against the normal: that one.
        assert_eq!(
            plane_face(&at(0.0), vec![up.clone(), below.clone()], &mut none),
            Some(below)
        );
        // Two faces of different occurrences in the plane: the one holding
        // more of the sketch's points, none when neither holds more.
        let pad = candidate(&[3], 1.6, 1.0);
        let both = vec![up.clone(), pad.clone()];
        let mut board_points = |c: &FaceCandidate| if c.path == up.path { 40 } else { 2 };
        assert_eq!(
            plane_face(&at(1.6), both.clone(), &mut board_points),
            Some(up.clone())
        );
        let mut same = |_: &FaceCandidate| 3;
        assert_eq!(plane_face(&at(1.6), both.clone(), &mut same), None);
        assert_eq!(plane_face(&at(1.6), both, &mut none), None);
        assert_eq!(plane_face(&at(5.0), vec![up], &mut none), None);
    }

    /// mitcad#4081: a knob's top split in two by a groove, a disc inside it
    /// and a rim outside it, and a sketch drawn on the disc across the
    /// groove, half of its points on each face: the file's record point of
    /// the face picks the disc, where the points alone pick neither.
    #[test]
    fn the_face_through_the_file_s_face_point_of_a_split_top() {
        let disc = FaceCandidate {
            face: face("F2:end(c9)#0"),
            ..candidate(&[], 13.0, 1.0)
        };
        let rim = FaceCandidate {
            face: face("F2:end(c9)#1"),
            ..candidate(&[], 13.0, 1.0)
        };
        let both = vec![disc.clone(), rim.clone()];
        let mut halves = |_: &FaceCandidate| 12;
        assert_eq!(plane_face(&at(13.0), both.clone(), &mut halves), None);
        let mut on_disc = |c: &FaceCandidate| c.face == disc.face;
        let kept = through_point(both.clone(), &mut on_disc);
        assert_eq!(kept, vec![disc.clone()]);
        assert_eq!(plane_face(&at(13.0), kept, &mut halves), Some(disc));
        // A point on neither face (a record the replay's faces do not
        // have) leaves the choice to the points.
        let mut nowhere = |_: &FaceCandidate| false;
        assert_eq!(through_point(both.clone(), &mut nowhere), both);
    }

    /// mitcad#4313: a switch placed twice inside a board document, its top
    /// faces side by side in one plane, the sketch's points on both (the
    /// edge of one projected, a circle drawn over the other): the points
    /// pick neither, the file's reference of the face names the occurrence
    /// it is in (found at its `_f3d.context`, perhaps as the path to the
    /// occurrence above the body's component), which picks its face.
    #[test]
    fn the_face_of_the_occurrence_the_reference_names() {
        let fourth = candidate(&[1, 4, 7], 7.65, 1.0);
        let fifth = candidate(&[1, 5, 8], 7.65, 1.0);
        let both = vec![fifth.clone(), fourth.clone()];
        let mut on_both = |_: &FaceCandidate| 6;
        assert_eq!(plane_face(&at(7.65), both.clone(), &mut on_both), None);
        let named = vec![vec![OccurrenceUid(1), OccurrenceUid(4)]];
        let kept = in_occurrences(both.clone(), &named);
        assert_eq!(kept, vec![fourth.clone()]);
        assert_eq!(plane_face(&at(7.65), kept, &mut on_both), Some(fourth));
        // The path to the body's own component names it too.
        let deep = vec![vec![OccurrenceUid(1), OccurrenceUid(5), OccurrenceUid(8)]];
        assert_eq!(in_occurrences(both.clone(), &deep), vec![fifth]);
        // No occurrence known, or one that sees none of them: all of them.
        assert_eq!(in_occurrences(both.clone(), &[]), both);
        let elsewhere = vec![vec![OccurrenceUid(2)]];
        assert_eq!(in_occurrences(both.clone(), &elsewhere), both);
        assert_eq!(in_occurrences(both.clone(), &[Vec::new()]), both);
    }

    /// mitcad#4318: a sketch of the root on the back faces of two sheets
    /// of two components placed apart, whose faces lie in one plane under
    /// all of its points: the points pick neither; the occurrence the file
    /// selected the face in picks one, the component whose history holds
    /// its names where no placement is recorded.
    #[test]
    fn the_face_of_the_occurrence_and_component_the_file_names() {
        let third = candidate(&[3], 1.0, 1.0);
        let fourth = FaceCandidate {
            body: body(5),
            ..candidate(&[4], 1.0, 1.0)
        };
        let both = vec![third.clone(), fourth.clone()];
        let mut all = |_: &FaceCandidate| 40;
        assert_eq!(plane_face(&at(1.0), both.clone(), &mut all), None);
        let component_of =
            |c: &FaceCandidate| Some(ComponentUid(if c.body == body(5) { 4 } else { 3 }));
        let placement_of = |c: &FaceCandidate| {
            Transform::translation([0.0, if c.path == fourth.path { 60.0 } else { 0.0 }, 1.0])
        };
        let pick = |owner: FaceOwner| by_owner(both.clone(), &owner, &component_of, &placement_of);
        // Selected in the fourth component's occurrence (within the files'
        // rounding).
        let at_fourth = FaceOwner {
            component: None,
            context: Some(Transform::translation([0.0, 60.001, 1.0])),
        };
        let kept = pick(at_fourth);
        assert_eq!(kept, vec![fourth.clone()]);
        assert_eq!(plane_face(&at(1.0), kept, &mut all), Some(fourth.clone()));
        // Its names found in the third component's history, no placement.
        let named = FaceOwner {
            component: Some(ComponentUid(3)),
            context: None,
        };
        assert_eq!(pick(named), vec![third.clone()]);
        // The placement first: the names may be found in the first of two
        // histories that name the face alike.
        assert_eq!(
            pick(FaceOwner {
                component: Some(ComponentUid(3)),
                ..at_fourth
            }),
            vec![fourth.clone()]
        );
        // What matches no candidate (an occurrence moved since, a
        // component without faces here) leaves the choice as it was.
        let elsewhere = FaceOwner {
            component: Some(ComponentUid(9)),
            context: Some(Transform::translation([5.0, 5.0, 5.0])),
        };
        assert_eq!(pick(elsewhere), both);
        assert_eq!(pick(FaceOwner::default()), both);
    }

    #[test]
    fn links_name_both_paths() {
        assert_eq!(
            link(&[OccurrenceUid(1), OccurrenceUid(4)], &[]),
            json!({"source": "O1/O4"})
        );
        assert_eq!(
            link(&[OccurrenceUid(2)], &[OccurrenceUid(3)]),
            json!({"source": "O2", "target": "O3"})
        );
    }

    fn parts(entities: Vec<Value>) -> SketchParts {
        SketchParts {
            entities,
            linked: 3,
            ..SketchParts::default()
        }
    }

    fn line_edge(
        body_n: u64,
        name: &str,
        a: [f64; 3],
        b: [f64; 3],
        path: Option<Vec<u32>>,
    ) -> EdgeSource {
        EdgeSource {
            body: body(body_n),
            edge: name.to_owned(),
            path: path.map(|p| p.into_iter().map(OccurrenceUid).collect()),
            curve: CurveGeometry::Line { start: a, end: b },
        }
    }

    fn curve_of(edge: &EdgeSource) -> Option<Vec<Curve3>> {
        match &edge.curve {
            CurveGeometry::Line { start, end } => Some(vec![Curve3::Line {
                start: *start,
                end: *end,
            }]),
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                ..
            } => Some(vec![Curve3::Conic {
                center: *center,
                normal: *normal,
                x_axis: [1.0, 0.0, 0.0],
                major: *radius,
                minor: *radius,
                start: 0.0,
                end: std::f64::consts::TAU,
                closed: true,
            }]),
            CurveGeometry::Other { .. } => None,
        }
    }

    #[test]
    fn linked_curves_on_one_edge_each_become_projections() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true, "reference": true});
        let mut p = parts(vec![
            point("p1", 0.0, 0.0),
            point("p2", 10.0, 0.0),
            point("p3", 10.0, 5.0),
            point("p4", 20.0, 20.0),
            json!({"id": "c5", "type": "line", "start": "p1", "end": "p2",
                   "fixed": true, "reference": true}),
            // Drawn from (10, 5) to (10, 0); the edge runs up.
            json!({"id": "c6", "type": "line", "start": "p3", "end": "p2",
                   "fixed": true, "reference": true}),
            json!({"id": "c7", "type": "circle", "center": "p4", "radius": 3.0,
                   "fixed": true, "reference": true}),
            // Two edges of other bodies project onto it: kept fixed.
            point("p8", 0.0, 30.0),
            point("p9", 5.0, 30.0),
            json!({"id": "c10", "type": "line", "start": "p8", "end": "p9",
                   "fixed": true, "reference": true}),
        ]);
        let frame = at(1.6);
        let edges = vec![
            // The sketch's own face's edge, and one under it (a wall's
            // bottom edge) that projects onto the same line.
            line_edge(1, "E1", [0.0, 0.0, 1.6], [10.0, 0.0, 1.6], None),
            line_edge(1, "E2", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0], None),
            // Another component's edge, running up.
            line_edge(3, "E3", [10.0, 0.0, 1.6], [10.0, 5.0, 1.6], Some(vec![2])),
            EdgeSource {
                body: body(3),
                edge: "E4".to_owned(),
                path: Some(vec![OccurrenceUid(2)]),
                curve: CurveGeometry::Circle {
                    center: [20.0, 20.0, 1.6],
                    normal: [0.0, 0.0, 1.0],
                    radius: 3.0,
                    start: [23.0, 20.0, 1.6],
                    end: [23.0, 20.0, 1.6],
                },
            },
            line_edge(4, "E5", [0.0, 30.0, 0.0], [5.0, 30.0, 0.0], None),
            line_edge(5, "E6", [0.0, 30.0, 9.0], [5.0, 30.0, 9.0], None),
        ];
        let c = choices(&p, &frame, &edges);
        let r = resolve(&mut p, &frame, &edges, &c, &[], &mut curve_of);
        assert_eq!(r.projections.len(), 3, "{:?}", r.projections);
        assert_eq!(r.other, 2);
        assert_eq!(
            r.projections[0],
            json!({"source": "E1", "body": "F1.b0", "entities": ["p1", "p2", "c5"]})
        );
        // The line is turned to run as its edge.
        assert_eq!(
            r.projections[1],
            json!({"source": "E3", "body": "F3.b0", "entities": ["p2", "p3", "c6"],
                   "link": {"source": "O2"}})
        );
        assert_eq!(
            (&p.entities[5]["start"], &p.entities[5]["end"]),
            (&json!("p2"), &json!("p3"))
        );
        assert_eq!(
            r.projections[2],
            json!({"source": "E4", "body": "F3.b0", "entities": ["p4", "c7"],
                   "link": {"source": "O2"}})
        );
    }

    /// mitcad#3766: a linked line drawn against its edge's direction is the
    /// source of an offset of its own, 2 mm below it; the side was read on
    /// the file's line (to its left, the line running from right to left).
    /// The projection turns the line to run as its edge, and the offset's
    /// side turns with it, so that the offset stays below the line rather
    /// than going 2 mm above it. An offset of a chain of two keeps its side:
    /// the chain's direction is its order's.
    #[test]
    fn the_offset_of_a_linked_line_the_projection_turns_keeps_its_side() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true, "reference": true});
        let mut p = parts(vec![
            point("p1", 10.0, 5.0),
            point("p2", 0.0, 5.0),
            json!({"id": "c3", "type": "line", "start": "p1", "end": "p2",
                   "fixed": true, "reference": true}),
            json!({"id": "p4", "type": "point", "at": [10.0, 3.0]}),
            json!({"id": "p5", "type": "point", "at": [0.0, 3.0]}),
            json!({"id": "c6", "type": "line", "start": "p4", "end": "p5"}),
        ]);
        p.linked = 1;
        p.offsets = vec![
            json!({"curves": ["c3"], "distance": 2.0, "left": true, "results": ["c6"]}),
            json!({"curves": ["c3", "c7"], "distance": 1.0, "left": true, "results": ["c8", "c9"]}),
        ];
        let frame = SketchFrame::XY;
        let edges = vec![line_edge(1, "E1", [0.0, 5.0, 0.0], [10.0, 5.0, 0.0], None)];
        let c = choices(&p, &frame, &edges);
        let r = resolve(&mut p, &frame, &edges, &c, &[], &mut curve_of);
        assert_eq!(
            r.projections,
            vec![json!({"source": "E1", "body": "F1.b0", "entities": ["p2", "p1", "c3"]})]
        );
        assert_eq!(
            (&p.entities[2]["start"], &p.entities[2]["end"]),
            (&json!("p2"), &json!("p1"))
        );
        // Below the line, now running from left to right: its right.
        assert_eq!(p.offsets[0]["left"], json!(false));
        assert_eq!(p.offsets[1]["left"], json!(true));
    }

    /// mitcad#4232: a linked line drawn from right to left along the top
    /// edge of a face, and a line of the sketch's own from its left end
    /// down to the right, 30° below it. The file's angle measures the
    /// sector between the line's left end and the own line's: on the file's
    /// line its ray is the line reversed (`reverse_a`). The projection turns
    /// the line to run as its edge, left to right; the angle's flag turns
    /// with it, so that it still measures 30°, not the 150° on the other
    /// side (which the file's positions do not meet: the sketch came in
    /// with the angle inactive). An angle naming the line second turns its
    /// second flag; other dimensions and angles stay.
    #[test]
    fn the_angle_on_a_linked_line_the_projection_turns_keeps_its_side() {
        use mitcad_model::sketch::geometry::angle_on_side;
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true, "reference": true});
        let low = 30.0 - 28.5 * (30f64).to_radians().tan();
        let mut p = parts(vec![
            point("p1", 14.25, 30.0),
            point("p2", -14.25, 30.0),
            json!({"id": "c3", "type": "line", "start": "p1", "end": "p2",
                   "fixed": true, "reference": true}),
            json!({"id": "p4", "type": "point", "at": [14.25, low]}),
            json!({"id": "c5", "type": "line", "start": "p2", "end": "p4"}),
            json!({"id": "p6", "type": "point", "at": [14.25, 0.0]}),
            json!({"id": "c7", "type": "line", "start": "p4", "end": "p6"}),
        ]);
        p.linked = 1;
        p.dimensions = vec![
            json!({"id": "k1", "type": "angle", "a": "c3", "b": "c5",
                   "reverse_a": true, "reverse_b": false, "value": "d1"}),
            json!({"id": "k2", "type": "angle", "a": "c5", "b": "c3", "value": "d2"}),
            json!({"id": "k3", "type": "length", "line": "c3"}),
            json!({"id": "k4", "type": "angle", "a": "c5", "b": "c7",
                   "reverse_a": true, "reverse_b": false, "value": "d3"}),
        ];
        let ends = |p: &SketchParts, line: &str| {
            let e = p.entities.iter().find(|e| e["id"] == line).unwrap();
            let at = |k: &str| point_at(&p.entities, e[k].as_str().unwrap()).unwrap();
            (at("start"), at("end"))
        };
        let measured = |p: &SketchParts, k: usize| {
            let d = &p.dimensions[k];
            let side = [
                d["reverse_a"].as_bool().unwrap_or(false),
                d["reverse_b"].as_bool().unwrap_or(false),
            ];
            angle_on_side(
                ends(p, d["a"].as_str().unwrap()),
                ends(p, d["b"].as_str().unwrap()),
                side,
            )
            .to_degrees()
        };
        assert!((measured(&p, 0) - 30.0).abs() < 1e-9, "{}", measured(&p, 0));
        let before_k2 = measured(&p, 1);
        let before_k4 = measured(&p, 3);
        let frame = SketchFrame::XY;
        let edges = vec![line_edge(
            1,
            "E1",
            [-14.25, 30.0, 0.0],
            [14.25, 30.0, 0.0],
            None,
        )];
        let c = choices(&p, &frame, &edges);
        let r = resolve(&mut p, &frame, &edges, &c, &[], &mut curve_of);
        assert_eq!(
            r.projections,
            vec![json!({"source": "E1", "body": "F1.b0", "entities": ["p2", "p1", "c3"]})]
        );
        assert_eq!(
            (&p.entities[2]["start"], &p.entities[2]["end"]),
            (&json!("p2"), &json!("p1"))
        );
        assert_eq!(
            (&p.dimensions[0]["reverse_a"], &p.dimensions[0]["reverse_b"]),
            (&json!(false), &json!(false))
        );
        assert!((measured(&p, 0) - 30.0).abs() < 1e-9, "{}", measured(&p, 0));
        assert_eq!(p.dimensions[1]["reverse_b"], json!(true));
        assert!(p.dimensions[1].get("reverse_a").is_none());
        assert!((measured(&p, 1) - before_k2).abs() < 1e-9);
        assert_eq!(
            p.dimensions[2],
            json!({"id": "k3", "type": "length", "line": "c3"})
        );
        assert_eq!(
            (&p.dimensions[3]["reverse_a"], &p.dimensions[3]["reverse_b"]),
            (&json!(true), &json!(false))
        );
        assert!((measured(&p, 3) - before_k4).abs() < 1e-9);
    }

    /// mitcad#3771: a sketch on a face holds two copies of an edge of the
    /// face's outline: a linked line, which follows the edge, and a fixed
    /// line the file keeps unlinked at the same place (an earlier
    /// projection whose link was lost; the sketch's own curves hang on
    /// it). The fixed copy follows the same edge; a fixed line on an edge
    /// no linked curve follows stays fixed.
    #[test]
    fn a_fixed_copy_of_a_projected_linked_curve_follows_its_edge() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y]});
        let reference = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true, "reference": true});
        let mut p = SketchParts {
            entities: vec![
                point("p1", 0.0, 0.0),
                point("p2", 10.0, 0.0),
                // The copy, drawn the other way round.
                json!({"id": "c3", "type": "line", "start": "p2", "end": "p1", "fixed": true}),
                reference("p4", 0.0, 0.0),
                reference("p5", 10.0, 0.0),
                json!({"id": "c6", "type": "line", "start": "p4", "end": "p5",
                       "fixed": true, "reference": true}),
                // Fixed on an edge, but no linked curve follows that edge.
                point("p7", 0.0, 5.0),
                point("p8", 10.0, 5.0),
                json!({"id": "c9", "type": "line", "start": "p7", "end": "p8", "fixed": true}),
            ],
            linked: 1,
            ..SketchParts::default()
        };
        let frame = at(1.6);
        let edges = vec![
            line_edge(1, "E1", [0.0, 0.0, 1.6], [10.0, 0.0, 1.6], None),
            line_edge(1, "E2", [0.0, 5.0, 1.6], [10.0, 5.0, 1.6], None),
        ];
        let c = choices(&p, &frame, &edges);
        let mut r = resolve(&mut p, &frame, &edges, &c, &[], &mut curve_of);
        assert_eq!(r.projections.len(), 1, "{:?}", r.projections);
        lost_links(&mut p, &frame, &edges, &c, &[], &mut r, &mut curve_of);
        assert_eq!(r.projections.len(), 2, "{:?}", r.projections);
        assert_eq!(r.relinked, 1);
        assert_eq!(
            r.projections[1],
            json!({"source": "E1", "body": "F1.b0", "entities": ["p1", "p2", "c3"]})
        );
        // Turned to run as its edge, and reference geometry now.
        assert_eq!(
            (&p.entities[2]["start"], &p.entities[2]["end"]),
            (&json!("p1"), &json!("p2"))
        );
        assert_eq!(p.entities[2]["reference"], json!(true));
        assert_eq!(p.entities[8]["reference"], Value::Null);
        // The notes count the file's linked curves apart from the copies.
        assert_eq!(
            notes(1, &r, true, true, 0, 0),
            vec![
                "1 linked curves as projections".to_owned(),
                "1 fixed curves lying on linked curves follow the same edges (copies of earlier \
                 projections whose link the file lost)"
                    .to_owned(),
            ]
        );
    }

    /// mitcad#3358: a groove's profile linked to a channel of another
    /// component, whose walls run along the sketch's normal: each line
    /// lies on the projections of both ends of one wall, two edges of one
    /// body that bound one face. It follows the end nearer the sketch's
    /// plane (they project alike wherever the wall goes). Two edges of one
    /// body that share no face stay ambiguous, so does one edge of each of
    /// two bodies (above).
    #[test]
    fn a_curve_on_both_ends_of_one_wall_follows_the_nearer_end() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true, "reference": true});
        let mut p = parts(vec![
            point("p1", 0.0, 30.0),
            point("p2", 5.0, 30.0),
            json!({"id": "c3", "type": "line", "start": "p1", "end": "p2",
                   "fixed": true, "reference": true}),
            point("p4", 0.0, 40.0),
            point("p5", 5.0, 40.0),
            json!({"id": "c6", "type": "line", "start": "p4", "end": "p5",
                   "fixed": true, "reference": true}),
        ]);
        let frame = at(9.5);
        let edges = vec![
            // The wall F1:side(c1) between the channel's two ends.
            line_edge(
                1,
                "E{F1:side(c1)|F1:side(c2)}",
                [0.0, 30.0, 0.0],
                [5.0, 30.0, 0.0],
                Some(vec![2]),
            ),
            line_edge(
                1,
                "E{F1:side(c1)|F1:side(c3)}",
                [0.0, 30.0, 9.0],
                [5.0, 30.0, 9.0],
                Some(vec![2]),
            ),
            // Two edges of the body with no face in common.
            line_edge(
                1,
                "E{F1:side(c4)|F1:side(c5)}",
                [0.0, 40.0, 0.0],
                [5.0, 40.0, 0.0],
                Some(vec![2]),
            ),
            line_edge(
                1,
                "E{F1:side(c6)|F1:side(c7)}",
                [0.0, 40.0, 9.0],
                [5.0, 40.0, 9.0],
                Some(vec![2]),
            ),
        ];
        let c = choices(&p, &frame, &edges);
        assert_eq!(
            c.iter().map(|c| c.candidates.clone()).collect::<Vec<_>>(),
            vec![vec![1], vec![2, 3]]
        );
        let r = resolve(&mut p, &frame, &edges, &c, &[], &mut curve_of);
        assert_eq!(
            r.projections,
            vec![
                json!({"source": "E{F1:side(c1)|F1:side(c3)}", "body": "F1.b0",
                        "entities": ["p1", "p2", "c3"], "link": {"source": "O2"}})
            ]
        );
    }

    #[test]
    fn a_curve_off_its_edge_stays_fixed() {
        let mut p = parts(vec![
            json!({"id": "p1", "type": "point", "at": [0.0, 0.001], "reference": true}),
            json!({"id": "p2", "type": "point", "at": [10.0, 0.0], "reference": true}),
            json!({"id": "c3", "type": "line", "start": "p1", "end": "p2", "reference": true}),
        ]);
        let edges = vec![line_edge(1, "E1", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0], None)];
        // Within the snap's reach but not on the projection: not snapped,
        // so no projection.
        let c = choices(&p, &SketchFrame::XY, &edges);
        let r = resolve(&mut p, &SketchFrame::XY, &edges, &c, &[], &mut curve_of);
        assert!(r.projections.is_empty());
    }

    /// mitcad#2921: the replay's edge lies 8.3 µm off the file's (an
    /// earlier sweep built with an exact union), beyond the snap's 2 µm
    /// but within the import's geometric tolerance. The projection rule
    /// picks the edge, the snap puts the line on its projection and the
    /// line becomes the edge's projection, as with the stored numbers'
    /// rounding; the edge 8.3 µm under the sketch's plane is not taken.
    #[test]
    fn a_linked_line_micrometres_off_its_edge_becomes_a_projection() {
        let mut p = parts(vec![
            json!({"id": "p1", "type": "point", "at": [0.0, 0.0], "reference": true}),
            json!({"id": "p2", "type": "point", "at": [10.0, 0.0], "reference": true}),
            json!({"id": "c3", "type": "line", "start": "p1", "end": "p2", "reference": true}),
        ]);
        p.linked = 1;
        let edges = vec![
            line_edge(1, "E1", [0.0, -5.0, 0.0], [0.0, 5.0, 0.0], None),
            line_edge(1, "E2", [0.0, 0.0083, -3.0], [10.0, 0.0083, -3.0], None),
            line_edge(1, "E3", [0.0, 0.0083, 0.0], [10.0, 0.0083, 0.0], None),
        ];
        let frame = SketchFrame::XY;
        let mut c = choices(&p, &frame, &edges);
        assert_eq!(
            c,
            vec![Choice {
                entity: 2,
                candidates: vec![2]
            }]
        );
        prefer_own_body(&mut c, &edges, body(1));
        let geometry: Vec<CurveGeometry> = edges.iter().map(|e| e.curve.clone()).collect();
        let snapped =
            snap::snap_linked_keeping(&mut p, &frame, &geometry, &HashMap::new(), &preferred(&c));
        assert_eq!((snapped.moved, snapped.left), (1, 0));
        let r = resolve(&mut p, &frame, &edges, &c, &[], &mut curve_of);
        assert_eq!(
            r.projections,
            vec![json!({"source": "E3", "body": "F1.b0", "entities": ["p1", "p2", "c3"]})]
        );
        assert_eq!(p.entities[1]["at"], json!([10.0, 0.0083]));
    }

    /// A linked line of a sketch on a vertical plane that lies where a line
    /// of an earlier sketch on the ground plane projects (mitcad#3765: a
    /// revolution's profile linked to the radius line of the wings' sketch)
    /// becomes a linked projection of that line, following it by geometry;
    /// drawn the other way round, its ends are swapped. Where two earlier
    /// lines project there it stays fixed.
    #[test]
    fn a_linked_line_on_an_earlier_sketch_s_line_becomes_its_projection() {
        let frame = SketchFrame {
            origin: [0.0, 0.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        };
        let sketch_parts = |start: &str, end: &str| {
            let mut p = parts(vec![
                json!({"id": "p1", "type": "point", "at": [0.0, 0.0], "reference": true}),
                json!({"id": "p2", "type": "point", "at": [-19.887, 0.0], "reference": true}),
                json!({"id": "c3", "type": "line", "start": start, "end": end, "reference": true}),
                json!({"id": "c4", "type": "line", "start": "p1", "end": "p2"}),
            ]);
            p.linked = 1;
            p
        };
        let line = |sketch: u64, curve: u32, start: [f64; 3], end: [f64; 3]| {
            SketchCurve::new(
                mitcad_model::FeatureUid(sketch),
                EntityUid(curve),
                true,
                Curve3::Line { start, end },
                &frame,
            )
        };
        let radius = line(1, 7, [0.0, 0.0, 0.0], [-19.887, 0.0, 0.0]);
        let elsewhere = line(1, 8, [0.0, 5.0, 0.0], [10.0, 5.0, 0.0]);
        let sources = vec![elsewhere.clone(), radius.clone()];
        let expected = json!({"source": {"sketch": "F1", "curve": "c7"},
                              "entities": ["p1", "p2", "c3"], "by_geometry": true});

        let mut p = sketch_parts("p1", "p2");
        let mut r = Resolved::default();
        assert_eq!(resolve_sketch_curves(&mut p, &frame, &sources, &mut r), 1);
        assert_eq!(r.projections, vec![expected.clone()]);

        let mut p = sketch_parts("p2", "p1");
        let mut r = Resolved::default();
        assert_eq!(resolve_sketch_curves(&mut p, &frame, &sources, &mut r), 1);
        assert_eq!(r.projections, vec![expected]);
        assert_eq!(
            (&p.entities[2]["start"], &p.entities[2]["end"]),
            (&json!("p1"), &json!("p2"))
        );

        // The same line in a later sketch too: which one the file follows
        // is not known.
        let twice = vec![radius, line(2, 3, [0.0, 0.0, 0.0], [-19.887, 0.0, 0.0])];
        let mut p = sketch_parts("p1", "p2");
        let mut r = Resolved::default();
        assert_eq!(resolve_sketch_curves(&mut p, &frame, &twice, &mut r), 0);
        assert!(r.projections.is_empty());
        // Nor a line that no earlier line lies on.
        let mut p = sketch_parts("p1", "p2");
        let mut r = Resolved::default();
        assert_eq!(
            resolve_sketch_curves(&mut p, &frame, &[elsewhere], &mut r),
            0
        );
    }

    /// Lone points of a sketch on a vertical plane through the axis where
    /// curves of an earlier sketch on the ground plane cross it
    /// (mitcad#3765: a revolution's profile ending on the wings' tip arc
    /// and the hole circle) become linked sections of those curves: the tip
    /// arc's crossing rather than the end of a line lying in the plane
    /// there, both crossings of the hole circle in one record; a point
    /// where two lines cross stays as it is, and so does a point a curve of
    /// the sketch names.
    #[test]
    fn lone_points_where_earlier_curves_cross_the_plane_become_their_sections() {
        let frame = SketchFrame {
            origin: [0.0, 0.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        };
        let point = |id: &str, x: f64| json!({"id": id, "type": "point", "at": [x, 0.0]});
        let mut p = parts(vec![
            point("p1", -19.887),
            point("p2", -4.115),
            point("p3", 4.115),
            point("p4", -7.3785),
            point("p5", 0.0),
            point("p7", 4.115),
            json!({"id": "p8", "type": "point", "at": [4.115, 3.0]}),
            json!({"id": "c9", "type": "line", "start": "p7", "end": "p8"}),
        ]);
        p.linked = 0;
        let source = |curve: u32, geometry: Curve3| {
            SketchCurve::new(
                mitcad_model::FeatureUid(1),
                EntityUid(curve),
                true,
                geometry,
                &frame,
            )
        };
        let circle =
            |center: [f64; 3], radius: f64, start: f64, end: f64, closed: bool| Curve3::Conic {
                center,
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: radius,
                minor: radius,
                start,
                end,
                closed,
            };
        let pi = std::f64::consts::PI;
        let tip = 19.887 - 3.217;
        let sources = vec![
            source(
                10,
                circle([-tip, 0.0, 0.0], 3.217, 0.8 * pi, 1.2 * pi, false),
            ),
            source(
                11,
                circle([0.0, 0.0, 0.0], 4.115, 0.3, 0.3 + 2.0 * pi, true),
            ),
            source(
                12,
                Curve3::Line {
                    start: [-7.3785, 0.0, 0.0],
                    end: [-5.0, 3.0, 0.0],
                },
            ),
            source(
                13,
                Curve3::Line {
                    start: [-7.3785, 0.0, 0.0],
                    end: [-5.0, -3.0, 0.0],
                },
            ),
            source(
                14,
                Curve3::Line {
                    start: [0.0, 0.0, 0.0],
                    end: [-19.887, 0.0, 0.0],
                },
            ),
        ];
        let mut r = Resolved::default();
        assert_eq!(resolve_sketch_sections(&mut p, &frame, &sources, &mut r), 4);
        let records: Vec<(String, Vec<String>)> = r
            .projections
            .iter()
            .map(|record| {
                assert_eq!(record["section"], json!(true));
                assert_eq!(record["by_geometry"], json!(true));
                assert_eq!(record["source"]["sketch"], json!("F1"));
                let mut ids: Vec<String> =
                    serde_json::from_value(record["entities"].clone()).unwrap();
                ids.sort();
                (record["source"]["curve"].as_str().unwrap().to_owned(), ids)
            })
            .collect();
        let owned = |curve: &str, ids: &[&str]| {
            (
                curve.to_owned(),
                ids.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            records,
            vec![
                owned("c10", &["p1"]),
                owned("c11", &["p2", "p3"]),
                owned("c14", &["p5"])
            ]
        );
        assert_eq!(
            (&p.entities[0]["fixed"], &p.entities[0]["reference"]),
            (&json!(true), &json!(true))
        );
        assert!(p.entities[3]["fixed"].is_null());
        assert!(p.entities[5]["fixed"].is_null());
    }

    #[test]
    fn the_note_says_what_became_projections_and_why_the_rest_did_not() {
        let resolved = Resolved {
            projections: vec![json!({}); 3],
            other: 2,
            relinked: 0,
        };
        assert_eq!(
            notes(5, &resolved, true, true, 4, 0),
            [
                "3 linked curves as projections (2 of other components)",
                "2 linked curves kept as fixed reference geometry (no single edge of the replay \
                 they follow; 4 on the model's edges)"
            ]
        );
        assert_eq!(
            notes(5, &resolved, true, true, 3, 1),
            [
                "3 linked curves as projections (2 of other components)",
                "2 linked curves kept as fixed reference geometry (no single edge of the replay \
                 they follow; 3 on the model's edges; 1 left where the file stored them: a snap \
                 onto the model's edge would change the sketch's regions)"
            ]
        );
        assert_eq!(
            notes(5, &resolved, false, true, 0, 0),
            [
                "5 linked curves kept as fixed reference geometry (the sketch does not solve with \
              them as projections)"
            ]
        );
        // A copy in another component: not looked for.
        assert_eq!(
            notes(2, &Resolved::default(), false, false, 0, 0),
            ["2 linked curves kept as fixed reference geometry"]
        );
    }

    /// A linked spline that is the projection of two edges end to end
    /// (a helix the replay splits per turn, mitcad#389): one projection of
    /// the first edge with the second in its chain, the spline where the
    /// joined edges project, its inner control points new.
    #[test]
    fn a_linked_spline_on_a_chain_of_edges_becomes_one_projection() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
        let mut p = parts(vec![
            point("p1", 0.0, 0.0),
            point("p2", 1.0, 1.000002),
            point("p3", 2.0, 0.0),
            point("p4", 3.0, -0.999998),
            point("p5", 4.0, 0.0),
            json!({"id": "c6", "type": "spline", "degree": 2,
                   "control": ["p1", "p2", "p3", "p4", "p5"],
                   "knots": [0, 0, 0, 1, 1, 2, 2, 2], "fixed": true, "reference": true}),
        ]);
        let quadratic = |poles: [[f64; 3]; 3]| Curve3::BSpline {
            degree: 2,
            poles: poles.to_vec(),
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        let other = |name: &str| EdgeSource {
            body: body(1),
            edge: name.to_owned(),
            path: None,
            curve: CurveGeometry::Other {
                kind: "bspline".to_owned(),
                start: [0.0; 3],
                end: [0.0; 3],
            },
        };
        let edges = vec![other("E1"), other("E2"), other("E3")];
        let mut curves_of = |e: &EdgeSource| -> Option<Vec<Curve3>> {
            Some(vec![match e.edge.as_str() {
                "E1" => quadratic([[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]]),
                // (Listed the other way round.)
                "E2" => quadratic([[4.0, 0.0, 0.0], [3.0, -1.0, 0.0], [2.0, 0.0, 0.0]]),
                _ => quadratic([[0.0, 5.0, 0.0], [1.0, 6.0, 0.0], [2.0, 5.0, 0.0]]),
            }])
        };
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].edges, vec![0, 1]);
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(
            r.projections,
            vec![json!({"source": "E1", "chain": ["E2"], "body": "F1.b0",
                        "entities": ["p1", "p7", "p8", "p9", "p5", "c6"]})]
        );
        let spline = p.entities.iter().find(|e| e["id"] == "c6").unwrap();
        assert_eq!(spline["control"], json!(["p1", "p7", "p8", "p9", "p5"]));
        assert_eq!(point_at(&p.entities, "p7"), Some([1.0, 1.0]));
        assert_eq!(point_at(&p.entities, "p9"), Some([3.0, -1.0]));
        assert!(point_at(&p.entities, "p2").is_none());
    }

    /// The spline above in a sketch with a text, which takes the number
    /// after the file's entities (mitcad#3358): the new control points are
    /// numbered after the text, so no point has the text's number.
    #[test]
    fn new_points_of_a_linked_spline_take_no_text_s_number() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
        let mut p = parts(vec![
            point("p1", 0.0, 0.0),
            point("p2", 1.0, 1.000002),
            point("p3", 2.0, 0.0),
            point("p4", 3.0, -0.999998),
            point("p5", 4.0, 0.0),
            json!({"id": "c6", "type": "spline", "degree": 2,
                   "control": ["p1", "p2", "p3", "p4", "p5"],
                   "knots": [0, 0, 0, 1, 1, 2, 2, 2], "fixed": true, "reference": true}),
        ]);
        p.texts = vec![json!({"id": "t7", "text": "A", "at": [0.0, 5.0], "height": 2.0})];
        let quadratic = |poles: [[f64; 3]; 3]| Curve3::BSpline {
            degree: 2,
            poles: poles.to_vec(),
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        let other = |name: &str| EdgeSource {
            body: body(1),
            edge: name.to_owned(),
            path: None,
            curve: CurveGeometry::Other {
                kind: "bspline".to_owned(),
                start: [0.0; 3],
                end: [0.0; 3],
            },
        };
        let edges = vec![other("E1"), other("E2")];
        let mut curves_of = |e: &EdgeSource| -> Option<Vec<Curve3>> {
            Some(vec![match e.edge.as_str() {
                "E1" => quadratic([[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]]),
                _ => quadratic([[4.0, 0.0, 0.0], [3.0, -1.0, 0.0], [2.0, 0.0, 0.0]]),
            }])
        };
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1);
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(
            r.projections,
            vec![json!({"source": "E1", "chain": ["E2"], "body": "F1.b0",
                        "entities": ["p1", "p8", "p9", "p10", "p5", "c6"]})]
        );
        assert!(p.entities.iter().all(|e| e["id"] != "p7"));
        assert_eq!(point_at(&p.entities, "p8"), Some([1.0, 1.0]));
    }

    #[test]
    fn region_keys_are_compared_without_the_curves_directions() {
        assert_eq!(
            unoriented("r{c12[c13,c14],c13[c14,c12],c14[c13,c12]}"),
            unoriented("r{c13[c12,c14],c12[c13,c14],c14[c13,c12]}")
        );
        assert_ne!(
            unoriented("r{c12[c13,c14],c13[c14,c12]}"),
            unoriented("r{c12[c13+c15,c14],c13[c14,c12]}")
        );
        assert_eq!(unoriented("r{c3}"), "r{c3}");
    }

    /// A corner the file holds on a linked curve's end, which the replay's
    /// edge gives 0.3 µm off (round 11 of mitcad#343): the solve moving the
    /// corner there keeps the regions the file's numbers bound with the
    /// corner held on that end.
    #[test]
    fn a_corner_held_on_a_point_counts_as_there_in_the_file_s_regions() {
        let end = [1.0, 3.0e-4];
        let entities = vec![
            json!({"id": "p1", "type": "point", "at": [0.0, 0.0]}),
            json!({"id": "p2", "type": "point", "at": [1.0, 0.0]}),
            json!({"id": "p3", "type": "point", "at": [1.0, 1.0]}),
            json!({"id": "p4", "type": "point", "at": [0.0, 1.0]}),
            json!({"id": "p5", "type": "point", "at": end}),
            json!({"id": "c7", "type": "line", "start": "p1", "end": "p2"}),
            json!({"id": "c8", "type": "line", "start": "p2", "end": "p3"}),
            json!({"id": "c9", "type": "line", "start": "p3", "end": "p4"}),
            json!({"id": "c10", "type": "line", "start": "p4", "end": "p1"}),
            json!({"id": "c11", "type": "line", "start": "p5", "end": "p4", "reference": true}),
        ];
        let constraints =
            vec![json!({"id": "k0", "type": "coincident", "point": "p2", "entity": "p5"})];
        let solved = std::collections::BTreeMap::from([(EntityUid(2), end)]);
        assert!(regions_kept(&entities, &constraints, &solved));
        // Without the constraint the solved corner meets the linked line,
        // the file's does not: the regions' keys differ.
        let mut moved = entities.clone();
        moved[1]["at"] = json!(end);
        assert_ne!(region_keys(&entities, &[]), region_keys(&moved, &[]));
    }

    /// A tooth of a profile swept 5 mm down from the sketch's plane: a
    /// cubic spline flank from (0, 0) to (3, 0) closed by a line, as the
    /// replay's body has it (mitcad#2712). The spline's side face has an
    /// edge at each end, and both project onto the sketch's spline. The
    /// closing line is a chord with both ends on the spline: no piece of
    /// it (sampled at its ends only, it was one).
    fn swept_tooth(body_n: u64, prefix: &str) -> Vec<(EdgeSource, Curve3)> {
        let flank = |z: f64| Curve3::BSpline {
            degree: 3,
            poles: vec![[0.0, 0.0, z], [1.0, 1.0, z], [2.0, 1.0, z], [3.0, 0.0, z]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        };
        let line = |a: [f64; 3], b: [f64; 3]| Curve3::Line { start: a, end: b };
        let edge = |name: &str, curve: Curve3| {
            let geometry = match &curve {
                Curve3::Line { start, end } => CurveGeometry::Line {
                    start: *start,
                    end: *end,
                },
                _ => CurveGeometry::Other {
                    kind: "bspline".to_owned(),
                    start: [0.0; 3],
                    end: [0.0; 3],
                },
            };
            let source = EdgeSource {
                body: body(body_n),
                edge: format!("{prefix}{name}"),
                path: None,
                curve: geometry,
            };
            (source, curve)
        };
        // The far end's edges first: listed before the face's own, they
        // were the first the chain met.
        vec![
            edge("bottom-flank", flank(-5.0)),
            edge("bottom-base", line([3.0, 0.0, -5.0], [0.0, 0.0, -5.0])),
            edge("side-start", line([0.0, 0.0, 0.0], [0.0, 0.0, -5.0])),
            edge("side-end", line([3.0, 0.0, 0.0], [3.0, 0.0, -5.0])),
            edge("top-flank", flank(0.0)),
            edge("top-base", line([3.0, 0.0, 0.0], [0.0, 0.0, 0.0])),
        ]
    }

    /// A sketch on the tooth's top face: its flank linked (the file's
    /// numbers rounded) and a line of its own across, bounding the region
    /// an extrusion of the sketch names.
    fn sketch_on_the_tooth() -> SketchParts {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
        parts(vec![
            point("p1", 0.0, 0.0),
            point("p2", 1.000001, 0.999999),
            point("p3", 1.999999, 1.000001),
            point("p4", 3.0, 0.0),
            json!({"id": "c5", "type": "spline", "degree": 3,
                   "control": ["p1", "p2", "p3", "p4"],
                   "knots": [0, 0, 0, 0, 1, 1, 1, 1], "fixed": true, "reference": true}),
            json!({"id": "c6", "type": "line", "start": "p4", "end": "p1"}),
        ])
    }

    /// The reported case of mitcad#2712: a sketch's projected splines
    /// stayed fixed geometry, as each one's edge on the face the sketch lies
    /// on and the side face's edge at the far end of the sweep both project
    /// onto it. The edge in the sketch's plane is the one it follows, as
    /// for lines and arcs; the region the extrusion names stays.
    #[test]
    fn a_linked_spline_follows_the_edge_in_the_sketch_s_plane_not_the_far_one() {
        let tooth = swept_tooth(1, "");
        let edges: Vec<EdgeSource> = tooth.iter().map(|(e, _)| e.clone()).collect();
        let mut curves_of = |e: &EdgeSource| -> Option<Vec<Curve3>> {
            let (_, c) = tooth.iter().find(|(s, _)| s.edge == e.edge)?;
            Some(vec![c.clone()])
        };
        let mut p = sketch_on_the_tooth();
        let before = region_keys(&p.entities, &p.constraints);
        assert_eq!(before.len(), 1, "{before:?}");
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            Some(body(1)),
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].entity, 4);
        assert_eq!(found[0].edges, vec![4], "the top face's flank");
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(
            r.projections,
            vec![json!({"source": "top-flank", "body": "F1.b0",
                        "entities": ["p1", "p7", "p8", "p4", "c5"]})]
        );
        // The spline where the edge projects, its inner control points new.
        let spline = p.entities.iter().find(|e| e["id"] == "c5").unwrap();
        assert_eq!(spline["control"], json!(["p1", "p7", "p8", "p4"]));
        assert_eq!(point_at(&p.entities, "p7"), Some([1.0, 1.0]));
        assert_eq!(point_at(&p.entities, "p8"), Some([2.0, 1.0]));
        assert!(point_at(&p.entities, "p2").is_none());
        // The extrusion's profile is the same region.
        assert_eq!(region_keys(&p.entities, &p.constraints), before);

        // Two edges off the plane that both project onto the spline still
        // name none: neither is the face's.
        let off: Vec<EdgeSource> = edges
            .iter()
            .filter(|e| e.edge != "top-flank")
            .cloned()
            .chain([EdgeSource {
                edge: "middle-flank".to_owned(),
                ..edges[0].clone()
            }])
            .collect();
        let mut off_curves = |e: &EdgeSource| -> Option<Vec<Curve3>> {
            let name = if e.edge == "middle-flank" {
                "bottom-flank"
            } else {
                e.edge.as_str()
            };
            let (_, c) = tooth.iter().find(|(s, _)| s.edge == name)?;
            Some(vec![c.clone()])
        };
        let p = sketch_on_the_tooth();
        let none = chains(
            &p,
            &SketchFrame::XY,
            &off,
            &[],
            Some(body(1)),
            0.01,
            &mut off_curves,
        );
        assert!(none.is_empty(), "{none:?}");
    }

    /// The same tooth in two bodies of the sketch's component, one a copy
    /// of the other in place: the spline follows the edge of the body whose
    /// face the sketch lies on, as `prefer_own_body` decides for lines and
    /// arcs; without that body neither is taken.
    #[test]
    fn a_linked_spline_on_copies_in_place_follows_the_sketch_s_body() {
        let tooth: Vec<(EdgeSource, Curve3)> = swept_tooth(1, "a-")
            .into_iter()
            .chain(swept_tooth(2, "b-"))
            .collect();
        let edges: Vec<EdgeSource> = tooth.iter().map(|(e, _)| e.clone()).collect();
        let mut curves_of = |e: &EdgeSource| -> Option<Vec<Curve3>> {
            let (_, c) = tooth.iter().find(|(s, _)| s.edge == e.edge)?;
            Some(vec![c.clone()])
        };
        let p = sketch_on_the_tooth();
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            Some(body(2)),
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(edges[found[0].edges[0]].edge, "b-top-flank");
        let neither = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert!(neither.is_empty(), "{neither:?}");
    }

    /// mitcad#2921: the file's linked spline is the projection of a whole
    /// edge of its own, which the replay's model makes the first half of a
    /// longer edge (a sweep that splits its side faces in other places),
    /// 5 µm off the file's numbers. It becomes the projection of that part
    /// of the edge, its points where the part projects; a spline on no
    /// edge, and one on parts of two coincident edges of two bodies, stay
    /// fixed.
    #[test]
    fn a_linked_spline_on_a_part_of_an_edge_becomes_a_projection_of_that_part() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
        let sketch = || {
            parts(vec![
                point("p1", 0.0, 0.0),
                point("p2", 1.0, 1.000005),
                point("p3", 2.0, 0.0),
                json!({"id": "c4", "type": "spline", "degree": 2,
                       "control": ["p1", "p2", "p3"],
                       "knots": [0, 0, 0, 1, 1, 1], "fixed": true, "reference": true}),
            ])
        };
        let other = |n: u64, name: &str| EdgeSource {
            body: body(n),
            edge: name.to_owned(),
            path: None,
            curve: CurveGeometry::Other {
                kind: "bspline".to_owned(),
                start: [0.0; 3],
                end: [0.0; 3],
            },
        };
        // The replay's edge: two quadratic spans, the first the file's.
        let long = Curve3::BSpline {
            degree: 2,
            poles: vec![
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [2.0, 0.0, 0.0],
                [3.0, -1.0, 0.0],
                [4.0, 0.0, 0.0],
            ],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0],
        };
        let edges = vec![other(1, "E1")];
        let mut curves_of = |_: &EdgeSource| -> Option<Vec<Curve3>> { Some(vec![long.clone()]) };
        let mut p = sketch();
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].edges, vec![0]);
        let part = found[0].part.expect("a part");
        assert!(
            part[0].abs() < 1e-9 && (part[1] - 0.5).abs() < 1e-6,
            "{part:?}"
        );
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(r.projections.len(), 1, "{:?}", r.projections);
        let projection = &r.projections[0];
        assert_eq!(projection["source"], "E1");
        assert_eq!(projection["entities"], json!(["p1", "p5", "p3", "c4"]));
        assert!(projection.get("chain").is_none());
        let written = projection["part"].as_array().expect("its part");
        assert!((written[1].as_f64().unwrap() - 0.5).abs() < 1e-6);
        // The inner control point where the part's is, the file's gone.
        let inner = point_at(&p.entities, "p5").unwrap();
        assert!(
            (inner[0] - 1.0).abs() < 1e-6 && (inner[1] - 1.0).abs() < 1e-6,
            "{inner:?}"
        );
        assert!(point_at(&p.entities, "p2").is_none());

        // An edge elsewhere: none.
        let mut away = |_: &EdgeSource| -> Option<Vec<Curve3>> {
            Some(vec![transform_curve(
                &Transform::translation([0.0, 0.5, 0.0]),
                &long,
            )])
        };
        let none = chains(
            &sketch(),
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut away,
        );
        assert!(none.is_empty(), "{none:?}");
        // The same edge in two bodies, with no body of the sketch's face:
        // neither.
        let two = vec![other(1, "E1"), other(2, "E1")];
        let neither = chains(
            &sketch(),
            &SketchFrame::XY,
            &two,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert!(neither.is_empty(), "{neither:?}");
    }

    fn quarter_spline_sketch() -> SketchParts {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
        let w = std::f64::consts::FRAC_1_SQRT_2;
        parts(vec![
            point("p1", 5.0, 0.0),
            point("p2", 5.0, 5.0),
            point("p3", 0.0, 5.0),
            json!({"id": "c4", "type": "spline", "degree": 2,
                   "control": ["p1", "p2", "p3"], "weights": [1.0, w, 1.0],
                   "knots": [0, 0, 0, 1, 1, 1], "fixed": true, "reference": true}),
        ])
    }

    /// mitcad#2921: the replay makes the side a straight profile edge
    /// along the sweep's axis sweeps an exact cylinder, which the sketch's
    /// plane cuts in an arc; the file's linked curve there is a spline, on
    /// a part of that arc. It becomes an arc, the projection of that part.
    #[test]
    fn a_linked_spline_on_a_part_of_an_arc_edge_becomes_an_arc() {
        let mut p = quarter_spline_sketch();
        let other = EdgeSource {
            body: body(1),
            edge: "E1".to_owned(),
            path: None,
            curve: CurveGeometry::Other {
                kind: "circle".to_owned(),
                start: [0.0; 3],
                end: [0.0; 3],
            },
        };
        // Half a circle of radius 5, from (5, 0) round to (-5, 0).
        let half = Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::PI,
            closed: false,
        };
        let edges = vec![other];
        let mut curves_of = |_: &EdgeSource| -> Option<Vec<Curve3>> { Some(vec![half.clone()]) };
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        let part = found[0].part.expect("a part");
        assert!(
            part[0].abs() < 1e-9 && (part[1] - 0.5).abs() < 1e-9,
            "{part:?}"
        );
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(r.projections.len(), 1, "{:?}", r.projections);
        let listed = r.projections[0]["entities"].as_array().unwrap().clone();
        for id in ["p1", "p3", "p5", "c4"] {
            assert!(listed.contains(&json!(id)), "{listed:?}");
        }
        let arc = p.entities.iter().find(|e| e["id"] == "c4").unwrap();
        assert_eq!(arc["type"], "arc");
        assert!(arc.get("control").is_none() && arc.get("weights").is_none());
        assert_eq!(arc["center"], "p5");
        let center = point_at(&p.entities, "p5").unwrap();
        assert!(
            center[0].abs() < 1e-9 && center[1].abs() < 1e-9,
            "{center:?}"
        );
        // Counter-clockwise from (5, 0) to (0, 5).
        assert_eq!((&arc["start"], &arc["end"]), (&json!("p1"), &json!("p3")));
        assert!(point_at(&p.entities, "p2").is_none());
    }

    /// mitcad#2921: a linked spline that runs along one whole edge and on
    /// over half of the next: one projection of the two edges joined, the
    /// part up to the curve's end.
    #[test]
    fn a_linked_spline_over_an_edge_and_a_part_of_the_next_is_one_projection() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
        let mut p = parts(vec![
            point("p1", 0.0, 0.0),
            point("p2", 1.0, 1.0),
            point("p3", 2.0, 0.0),
            point("p4", 2.5, -0.5),
            point("p5", 3.0, -0.5),
            json!({"id": "c6", "type": "spline", "degree": 2,
                   "control": ["p1", "p2", "p3", "p4", "p5"],
                   "knots": [0, 0, 0, 1, 1, 2, 2, 2], "fixed": true, "reference": true}),
        ]);
        let quadratic = |poles: [[f64; 3]; 3]| Curve3::BSpline {
            degree: 2,
            poles: poles.to_vec(),
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        let other = |name: &str| EdgeSource {
            body: body(1),
            edge: name.to_owned(),
            path: None,
            curve: CurveGeometry::Other {
                kind: "bspline".to_owned(),
                start: [0.0; 3],
                end: [0.0; 3],
            },
        };
        let edges = vec![other("E1"), other("E2")];
        let mut curves_of = |e: &EdgeSource| -> Option<Vec<Curve3>> {
            Some(vec![match e.edge.as_str() {
                "E1" => quadratic([[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]]),
                _ => quadratic([[2.0, 0.0, 0.0], [3.0, -1.0, 0.0], [4.0, 0.0, 0.0]]),
            }])
        };
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].edges, vec![0, 1]);
        let part = found[0].part.expect("a part");
        assert!(
            part[0].abs() < 1e-9 && (part[1] - 0.75).abs() < 1e-6,
            "{part:?}"
        );
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(r.projections.len(), 1, "{:?}", r.projections);
        assert_eq!(r.projections[0]["source"], "E1");
        assert_eq!(r.projections[0]["chain"], json!(["E2"]));
        let end = point_at(&p.entities, "p5").unwrap();
        assert!(
            (end[0] - 3.0).abs() < 1e-6 && (end[1] + 0.5).abs() < 1e-6,
            "{end:?}"
        );
    }

    /// mitcad#2921, the outline of the nut's top: a linked spline on an
    /// arc edge of the replay's sweep, the edge ending 0.2 µm short of the
    /// corner where the linked line on the next edge starts (as the file's
    /// corner, out on the circle). The arc's projection goes on along its
    /// circle to the line's end, and the two meet there.
    #[test]
    fn an_outline_s_corner_the_replay_s_edges_leave_apart_is_closed() {
        let mut p = quarter_spline_sketch();
        p.entities
            .push(json!({"id": "p5", "type": "point", "at": [0.0, 8.0], "fixed": true}));
        p.entities.push(
            json!({"id": "c6", "type": "line", "start": "p3", "end": "p5",
                               "fixed": true, "reference": true}),
        );
        let source = |name: &str, kind: &str| EdgeSource {
            body: body(1),
            edge: name.to_owned(),
            path: None,
            curve: CurveGeometry::Other {
                kind: kind.to_owned(),
                start: [0.0; 3],
                end: [0.0; 3],
            },
        };
        let short = std::f64::consts::FRAC_PI_2 - 0.2e-3 / 5.0;
        let arc = Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: short,
            closed: false,
        };
        let line = Curve3::Line {
            start: [0.0, 5.0, 0.0],
            end: [0.0, 8.0, 0.0],
        };
        let edges = vec![source("E1", "circle"), source("E2", "line")];
        let mut curves_of = |e: &EdgeSource| -> Option<Vec<Curve3>> {
            Some(vec![if e.edge == "E1" {
                arc.clone()
            } else {
                line.clone()
            }])
        };
        let mut found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 2, "{found:?}");
        let spline = found.iter().position(|c| c.entity == 3).unwrap();
        // Before: the arc's end 0.2 µm short of the corner.
        assert!(found[spline].part.is_none());
        close_corners(&p.entities, &SketchFrame::XY, &mut found, 0.01);
        let part = found[spline].part.expect("a part past the edge's end");
        assert!(part[0] == 0.0 && part[1] > 1.0, "{part:?}");
        let Some(Projected::Curve(seen)) =
            project(std::slice::from_ref(&found[spline].curve), &SketchFrame::XY).pop()
        else {
            panic!();
        };
        let (_, end) = seen.ends().unwrap();
        assert!(
            end[0].abs() < 1e-9 && (end[1] - 5.0).abs() < 1e-9,
            "{end:?}"
        );
        // The line, a whole edge already at the corner, stays whole.
        let other = 1 - spline;
        assert!(found[other].part.is_none());
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(r.projections.len(), 2, "{:?}", r.projections);
        let written = r
            .projections
            .iter()
            .find(|x| x["source"] == "E1")
            .and_then(|x| x["part"].as_array())
            .expect("the arc's part");
        assert!(written[1].as_f64().unwrap() > 1.0, "{written:?}");
        let corner = point_at(&p.entities, "p3").unwrap();
        assert!(
            corner[0].abs() < 1e-9 && (corner[1] - 5.0).abs() < 1e-9,
            "{corner:?}"
        );

        // Ends a whole millimetre apart are no corner to close.
        let mut far = found.clone();
        let moved = transform_curve(&Transform::translation([0.0, 1.0, 0.0]), &line);
        far[other].whole = moved.clone();
        far[other].curve = moved;
        let before = far[spline].clone();
        close_corners(&p.entities, &SketchFrame::XY, &mut far, 0.01);
        assert_eq!(far[spline].part, before.part);
    }

    /// mitcad#2921: a linked arc of a face's rim, over the seam of the
    /// rim's whole circle, is the projection of that part of it, the part
    /// running past the circle's end.
    #[test]
    fn a_linked_arc_over_a_circle_s_seam_is_a_part_of_it() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
        let (c, s) = (
            5.0 * (std::f64::consts::PI / 6.0).cos(),
            5.0 * (std::f64::consts::PI / 6.0).sin(),
        );
        let mut p = parts(vec![
            point("p1", 0.0, 0.0),
            point("p2", c, -s),
            point("p3", c, s),
            json!({"id": "c4", "type": "arc", "center": "p1", "start": "p2", "end": "p3",
                   "fixed": true, "reference": true}),
        ]);
        let edges = vec![EdgeSource {
            body: body(1),
            edge: "E1".to_owned(),
            path: None,
            curve: CurveGeometry::Other {
                kind: "circle".to_owned(),
                start: [0.0; 3],
                end: [0.0; 3],
            },
        }];
        let circle = Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: 0.0,
            closed: true,
        };
        let mut curves_of = |_: &EdgeSource| -> Option<Vec<Curve3>> { Some(vec![circle.clone()]) };
        let found = chains(
            &p,
            &SketchFrame::XY,
            &edges,
            &[],
            None,
            0.01,
            &mut curves_of,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        let part = found[0].part.expect("a part");
        assert!(
            (part[0] - 11.0 / 12.0).abs() < 1e-9 && (part[1] - 13.0 / 12.0).abs() < 1e-9,
            "{part:?}"
        );
        let mut r = Resolved::default();
        resolve_chains(&mut p, &SketchFrame::XY, &edges, &found, &[], &mut r);
        assert_eq!(r.projections.len(), 1, "{:?}", r.projections);
        let arc = p.entities.iter().find(|e| e["id"] == "c4").unwrap();
        assert_eq!(arc["type"], "arc");
        assert_eq!(
            (&arc["center"], &arc["start"], &arc["end"]),
            (&json!("p1"), &json!("p2"), &json!("p3"))
        );
        let listed = r.projections[0]["entities"].as_array().unwrap();
        for id in ["p1", "p2", "p3", "c4"] {
            assert!(listed.contains(&json!(id)), "{listed:?}");
        }
    }

    /// mitcad#2921: a circle of the sketch's own held through a corner of
    /// fixed linked curves passes through the corner where the replay's
    /// edges put it, 8 µm off the file's, as the solver makes it; the
    /// corner stays, so the curves meeting there still meet.
    #[test]
    fn a_free_circle_through_a_fixed_corner_follows_the_corner() {
        let sketch = |y: f64| {
            let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y]});
            vec![
                point("p1", 0.0, 0.0),
                point("p2", 0.0, y),
                point("p3", 0.0, 8.0),
                point("p4", 0.0, y),
                point("p5", 3.0, 8.0),
                json!({"id": "c6", "type": "circle", "center": "p1", "radius": 5.0}),
                json!({"id": "c7", "type": "line", "start": "p2", "end": "p3", "fixed": true, "reference": true}),
                json!({"id": "c8", "type": "line", "start": "p4", "end": "p5", "fixed": true, "reference": true}),
                json!({"id": "c9", "type": "line", "start": "p3", "end": "p5", "fixed": true, "reference": true}),
            ]
        };
        let constraints = vec![json!({"type": "coincident", "point": "p2", "entity": "c6"})];
        let file = region_keys(&sketch(5.0), &constraints);
        assert_eq!(file.len(), 2, "{file:?}");
        assert_eq!(region_keys(&sketch(5.008), &constraints), file);
    }

    /// mitcad#2921: regions are the same areas when only a sliver thinner
    /// than the tolerance is gone (the file's splines micrometres beside a
    /// circle the replay's arcs lie on), not when a wider one is.
    #[test]
    fn regions_alike_leave_out_slivers_thinner_than_the_tolerance() {
        let square = |cut: Option<f64>| {
            let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y]});
            let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
            let mut e = vec![
                point("p1", 0.0, 0.0),
                point("p2", 10.0, 0.0),
                point("p3", 10.0, 10.0),
                point("p4", 0.0, 10.0),
                line("c5", "p1", "p2"),
                line("c6", "p2", "p3"),
                line("c7", "p3", "p4"),
                line("c8", "p4", "p1"),
            ];
            if let Some(y) = cut {
                e.push(point("p9", 0.0, y));
                e.push(point("p10", 10.0, y));
                e.push(line("c11", "p9", "p10"));
            }
            e
        };
        let whole = held_regions(&square(None), &[]);
        let sliver = held_regions(&square(Some(0.005)), &[]);
        let strip = held_regions(&square(Some(1.0)), &[]);
        assert_eq!((whole.len(), sliver.len(), strip.len()), (1, 2, 2));
        assert!(regions_alike(&sliver, &whole, 0.01));
        assert!(regions_alike(&whole, &sliver, 0.01));
        assert!(!regions_alike(&strip, &whole, 0.01));
        assert!(!regions_alike(&sliver, &whole, 0.001));
    }

    /// mitcad#4069: a sketch that draws a side twice (a second line on the
    /// first, between points of its own) keeps the file's regions where the
    /// solve moves the second line micrometres off the first, whichever of
    /// the two then bounds the square; not where it moves a millimetre in.
    #[test]
    fn a_solve_keeps_the_regions_of_a_side_drawn_twice() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y]});
        let line =
            |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
        let entities = vec![
            point("p1", 0.0, 0.0),
            point("p2", 10.0, 0.0),
            point("p3", 10.0, 10.0),
            point("p4", 0.0, 10.0),
            line("c5", "p1", "p2"),
            line("c6", "p2", "p3"),
            line("c7", "p3", "p4"),
            line("c8", "p4", "p1"),
            point("p9", 10.0, 0.0),
            point("p10", 10.0, 10.0),
            line("c11", "p9", "p10"),
        ];
        let solved = |x: f64| -> std::collections::BTreeMap<EntityUid, [f64; 2]> {
            [
                (1, [0.0, 0.0]),
                (2, [10.0, 0.0]),
                (3, [10.0, 10.0]),
                (4, [0.0, 10.0]),
                (9, [x, 0.0]),
                (10, [x, 10.0]),
            ]
            .into_iter()
            .map(|(n, at)| (EntityUid(n), at))
            .collect()
        };
        for x in [10.0 - 1e-6, 10.0 - 1.4e-5, 10.0 - 1e-9, 10.0 + 1e-9] {
            assert!(regions_kept(&entities, &[], &solved(x)), "{x}");
        }
        assert!(!regions_kept(&entities, &[], &solved(9.0)));
    }

    /// mitcad#4069: a circle the file's numbers put on the square's right
    /// side (tangent by its sizes) parts the regions above and below it
    /// there; a solve that leaves it 2 µm off the side makes them one: not
    /// the file's regions (the bodies made of them have other faces), even
    /// though the area is the same. Moved a millimetre off, not either.
    #[test]
    fn a_solve_that_lifts_a_touching_circle_off_changes_the_regions() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y]});
        let line =
            |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
        let entities = vec![
            point("p1", 0.0, 0.0),
            point("p2", 10.0, 0.0),
            point("p3", 10.0, 10.0),
            point("p4", 0.0, 10.0),
            line("c5", "p1", "p2"),
            line("c6", "p2", "p3"),
            line("c7", "p3", "p4"),
            line("c8", "p4", "p1"),
            point("p9", 3.0, 0.0),
            point("p10", 3.0, 10.0),
            line("c11", "p9", "p10"),
            point("p12", 6.0, 5.0),
            json!({"id": "c13", "type": "circle", "center": "p12", "radius": 4.0}),
        ];
        let solved = |x: f64| -> std::collections::BTreeMap<EntityUid, [f64; 2]> {
            [
                (1, [0.0, 0.0]),
                (2, [10.0, 0.0]),
                (3, [10.0, 10.0]),
                (4, [0.0, 10.0]),
                (9, [3.0, 0.0]),
                (10, [3.0, 10.0]),
                (12, [x, 5.0]),
            ]
            .into_iter()
            .map(|(n, at)| (EntityUid(n), at))
            .collect()
        };
        assert!(regions_kept(&entities, &[], &solved(6.0)));
        assert!(!regions_kept(&entities, &[], &solved(6.0 - 0.002)));
        assert!(!regions_kept(&entities, &[], &solved(5.0)));
    }

    /// mitcad#4168: a solve that keeps the circle on the side by a
    /// constraint the import adds, with another centre and radius than the
    /// file's (2 µm left, 2 µm larger): its solved curves bound the file's
    /// regions, though the solved centre with the file's radius would not.
    /// The same circle with the file's radius, off the side, does not.
    #[test]
    fn the_solved_curves_tell_a_circle_kept_on_a_line() {
        let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y]});
        let line =
            |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
        let entities = vec![
            point("p1", 0.0, 0.0),
            point("p2", 10.0, 0.0),
            point("p3", 10.0, 10.0),
            point("p4", 0.0, 10.0),
            line("c5", "p1", "p2"),
            line("c6", "p2", "p3"),
            line("c7", "p3", "p4"),
            line("c8", "p4", "p1"),
            point("p9", 3.0, 0.0),
            point("p10", 3.0, 10.0),
            line("c11", "p9", "p10"),
            point("p12", 6.0, 5.0),
            json!({"id": "c13", "type": "circle", "center": "p12", "radius": 4.0}),
        ];
        let x = 6.0 - 0.002;
        let points: std::collections::BTreeMap<EntityUid, [f64; 2]> = [
            (1, [0.0, 0.0]),
            (2, [10.0, 0.0]),
            (3, [10.0, 10.0]),
            (4, [0.0, 10.0]),
            (9, [3.0, 0.0]),
            (10, [3.0, 10.0]),
            (12, [x, 5.0]),
        ]
        .into_iter()
        .map(|(n, at)| (EntityUid(n), at))
        .collect();
        let curves = |radius: f64| -> std::collections::BTreeMap<EntityUid, Curve2> {
            let l = |a: [f64; 2], b: [f64; 2]| Curve2::Line { a, b };
            [
                (5, l([0.0, 0.0], [10.0, 0.0])),
                (6, l([10.0, 0.0], [10.0, 10.0])),
                (7, l([10.0, 10.0], [0.0, 10.0])),
                (8, l([0.0, 10.0], [0.0, 0.0])),
                (11, l([3.0, 0.0], [3.0, 10.0])),
                (
                    13,
                    Curve2::Circle {
                        center: [x, 5.0],
                        radius,
                        start: 0.0,
                    },
                ),
            ]
            .into_iter()
            .map(|(n, c)| (EntityUid(n), c))
            .collect()
        };
        assert!(!regions_kept(&entities, &[], &points));
        assert!(regions_kept_by_curves(&entities, &[], &curves(4.0 + 0.002)));
        assert!(!regions_kept_by_curves(&entities, &[], &curves(4.0)));
    }
}
