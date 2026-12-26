// SPDX-License-Identifier: MIT
//! An assembly's mates as joints (mitcad#2930), after the `.sldasm`
//! import has placed the components where the file keeps them.
//!
//! - **Which components.** Each side of a mate keeps its component's
//!   placement and, in newer files, its name (`instance-1@assembly`, a
//!   path `a-1@top/b-1@a` for a component inside a sub-assembly): the
//!   occurrence placed there (and so named) is that side; the records
//!   without a placement are found by their name alone. The assembly's
//!   own planes are the side at the identity, after a component there. A
//!   mate is taken when its sides give exactly one pair of different
//!   occurrences (a width mate: two sides on each).
//! - **What a mate ties**, from its sides' geometry where the file places
//!   them (metres become mm): coincident or distance between planes (or a
//!   circle's plane), concentric or coincident axes, lines and circles,
//!   coincident circles (their centres), a plane and an axis or line in it
//!   or at a distance, parallel, perpendicular and angle (turns only), a
//!   width mate (the middle planes of two pairs of faces: the gap along
//!   their normal). A mate that does not hold where the file places its
//!   components (a suppressed, broken or out-of-date mate) is left out, as
//!   are the kinds without a counterpart (tangent, slot, and the rest).
//! - **One joint per pair of components**: the motions all their mates
//!   leave free (the null space of the mates' constraints on the relative
//!   motion) give the kind: none rigid, a turn about a line revolute, a
//!   slide slider, a turn and a slide along its axis cylindrical, a turn
//!   and a slide across it pin slot, a turn and the slides across it
//!   planar, three turns about a point ball. Other sets of free motions
//!   have no MitCad joint: their mates are left out and listed.
//! - **Its frames are on the faces the mates name** where they are found:
//!   a side's face record (feature id, stamp, place) names a face of the
//!   part's stored body (its id attribute), and the MitCad face is the
//!   one at a point inside it. A planar face carries the joint's frame as
//!   a relative override, so the frame moves with the face (on a face at
//!   right angles to the joint's axis, the frame lies on that face: a
//!   distance mate's gap becomes the joint's offset); a cylindrical or
//!   conical face on the joint's axis gives its own frame, the joint's
//!   angle, offset and flip relating the two sides. A side whose face is
//!   not found keeps a fixed plane in its component, the same frame. The
//!   joint holds at the stored placements; one that fails or would move a
//!   component is taken back and listed.
//!
//! The bridges' `.sldasm` import (`core/ffi-imports/src/sldprt_import.rs`) calls
//! [`joints`] with its document on OCCT; the module takes any kernel of
//! the model, so that it lives here, below the bridges, where its tests
//! run (mitcad#4444).

use std::collections::HashMap;

use serde_json::{Value, json};

use mitcad_model::datum::{SurfaceGeometry, default_x_axis};
use mitcad_model::features::FrameOverride;
use mitcad_model::joints::{frame, relative_override};
use mitcad_model::{
    BodyUid, ComponentUid, FaceName, FeatureDef, Kernel, OccurrenceUid, Transform, ValueInput,
};
use mitcad_sldprt::history::faces::{FaceKey, inner_point, stored_faces};
use mitcad_sldprt::{Mate, MateEntity, MateKind, Shape};

/// The document the mates' joints go into, on any kernel (the bridges'
/// `.sldasm` import: OCCT's; the tests below need none).
type Doc<K> = mitcad_model::Document<K>;
type V3 = [f64; 3];
type Twist = [f64; 6];

/// A geometric tolerance of the import, mm (mitcad#224).
const TOL: f64 = 0.01;
/// Directions parallel or at right angles within this (sine, cosine).
const TOL_ANGLE: f64 = 1e-5;

/// A reference the import placed: the occurrence of `component` in
/// `parent`, named as the assembly names it (`name-number`), and the name
/// of the model it places.
#[derive(Clone, Debug)]
pub struct Placed {
    pub parent: ComponentUid,
    pub name: String,
    pub model: String,
    pub occurrence: OccurrenceUid,
    pub component: ComponentUid,
}

/// A stored face of a part, for the mates' face records: its id
/// attributes (each of its names) and a point inside it (mm, the part's
/// coordinates).
#[derive(Clone, Debug)]
pub struct StoredProbe {
    pub ids: Vec<Vec<i64>>,
    pub point: V3,
}

/// The stored faces of a body with ids, each with a point inside it: a
/// planar face's point well inside it; a cylindrical or conical face's
/// point on its surface, half way along its axis at the angle of a point
/// of its boundary.
pub fn probes(body: &mitcad_asm::brep::Body, ids: &[Vec<Vec<i64>>]) -> Vec<StoredProbe> {
    let stored = stored_faces(body, ids);
    let mut out = Vec::new();
    for (face, s) in body.faces.iter().zip(&stored) {
        if s.ids.is_empty() {
            continue;
        }
        let point = match body.surfaces.get(face.surface) {
            Some(mitcad_asm::brep::Surface::Plane { .. }) => {
                inner_point(s).map(|p| scale(p, 1000.0))
            }
            Some(mitcad_asm::brep::Surface::Cone {
                origin,
                axis,
                radius,
                half_angle,
                ..
            }) => {
                let a = unit(*axis);
                let points: Vec<V3> = s
                    .loops
                    .iter()
                    .flatten()
                    .map(|p| scale(*p, 1000.0))
                    .collect();
                let along: Vec<f64> = points.iter().map(|p| dot(sub(*p, *origin), a)).collect();
                match (points.first(), along.first()) {
                    (Some(p0), Some(t0)) => {
                        let lo = along.iter().copied().fold(f64::INFINITY, f64::min);
                        let hi = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                        let mid = (lo + hi) / 2.0;
                        let radial = unit(sub(sub(*p0, *origin), scale(a, *t0)));
                        let r = radius + mid * half_angle.tan();
                        (norm(radial) > 0.5)
                            .then(|| add(add(*origin, scale(a, mid)), scale(radial, r)))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(point) = point {
            out.push(StoredProbe {
                ids: s.ids.clone(),
                point,
            });
        }
    }
    out
}

/// An occurrence under the component the mates are in.
struct Occ {
    path: Vec<OccurrenceUid>,
    /// The names of the occurrences along its path, and the name of the
    /// assembly it is in (empty for the component's own geometry).
    names: Vec<String>,
    assembly: String,
    component: ComponentUid,
    /// Into the component's coordinates, mm.
    world: Transform,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: V3) -> V3 {
    let n = norm(a);
    if n > 0.0 { scale(a, 1.0 / n) } else { a }
}

/// A unit vector at right angles to the unit vector `v`.
fn across(v: V3) -> V3 {
    let other = if v[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    unit(cross(v, other))
}

fn parallel(a: V3, b: V3) -> bool {
    norm(cross(a, b)) <= TOL_ANGLE
}

/// The inverse of a rigid placement.
fn inverse(t: &Transform) -> Transform {
    let linear: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| t.linear[c][r]));
    let back = Transform {
        linear,
        translation: [0.0; 3],
    };
    let o = back.apply_vector(t.translation);
    Transform {
        linear,
        translation: scale(o, -1.0),
    }
}

/// The occurrences under `top` (its own geometry first, as the empty
/// path), each with its placement in `top`.
fn occurrences<K: Kernel>(
    doc: &Doc<K>,
    placed: &[Placed],
    top: ComponentUid,
    top_name: &str,
) -> Vec<Occ> {
    let mut out = vec![Occ {
        path: Vec::new(),
        names: Vec::new(),
        assembly: String::new(),
        component: top,
        world: Transform::IDENTITY,
    }];
    let model_of: HashMap<ComponentUid, &str> = placed
        .iter()
        .map(|p| (p.component, p.model.as_str()))
        .collect();
    let mut stack = vec![(
        top,
        Vec::new(),
        Vec::new(),
        Transform::IDENTITY,
        top_name.to_owned(),
    )];
    while let Some((component, path, names, world, assembly)) = stack.pop() {
        if path.len() > 32 {
            continue;
        }
        for p in placed.iter().filter(|p| p.parent == component) {
            let mut path = path.clone();
            path.push(p.occurrence);
            let mut names = names.clone();
            names.push(p.name.clone());
            let step = doc.placement(p.occurrence).unwrap_or(Transform::IDENTITY);
            let w = world.after(&step);
            out.push(Occ {
                path: path.clone(),
                names: names.clone(),
                assembly: assembly.clone(),
                component: p.component,
                world: w,
            });
            let inner = model_of.get(&p.component).copied().unwrap_or_default();
            stack.push((p.component, path, names, w, inner.to_owned()));
        }
    }
    out
}

/// Whether a stored placement (metres) is the occurrence's.
fn same_place(world: &Transform, m: &[[f64; 3]; 3], t: V3) -> bool {
    (0..3).all(|i| {
        (world.translation[i] - t[i] * 1000.0).abs() <= 1e-3
            && (0..3).all(|j| (world.linear[i][j] - m[i][j]).abs() <= 1e-6)
    })
}

/// The occurrences a side's name (`a-1@top/b-1@a`) gives: the whole chain
/// of instance names from the top, else a chain ending in an assembly of
/// the name's last assembly.
fn named(name: &str, top_name: &str, occs: &[Occ]) -> Vec<usize> {
    // The assembly's own geometry (a default plane of the top assembly).
    if name == top_name {
        return vec![0];
    }
    let wanted = chain(name);
    let Some(last_assembly) = name.rsplit_once('@').map(|(_, a)| a) else {
        return Vec::new();
    };
    // The whole chain of instance names from the top (whatever the top
    // assembly is called: a file saved under another name keeps the old
    // one in its mates), else a chain ending there in an assembly of that
    // name.
    (0..occs.len())
        .filter(|i| {
            let o = &occs[*i];
            let names: Vec<&str> = o.names.iter().map(String::as_str).collect();
            names == wanted || (o.assembly == last_assembly && names.ends_with(&wanted))
        })
        .collect()
}

/// The instance names of a side's name (`a-1@top/b-1@a`: `a-1`, `b-1`).
fn chain(name: &str) -> Vec<&str> {
    name.split('/')
        .filter_map(|p| p.rsplit_once('@').map(|(n, _)| n))
        .collect()
}

/// A reference the file suppresses: not placed, but a mate's side may be
/// on it.
#[derive(Clone, Debug)]
pub struct Left {
    pub parent: ComponentUid,
    pub name: String,
    pub transform: Transform,
}

/// Whether a side is on a component the file suppresses (`left`: each
/// suppressed reference's chain of names and placement in the mates'
/// component).
fn on_left(e: &MateEntity, left: &[(Vec<String>, Transform)]) -> bool {
    left.iter().any(|(names, world)| {
        let by_name = e.component.as_deref().is_some_and(|n| {
            let wanted = chain(n);
            !wanted.is_empty() && names.iter().map(String::as_str).eq(wanted.iter().copied())
        });
        let by_place = e.placement().is_some_and(|(m, t)| same_place(world, &m, t));
        by_name || by_place
    })
}

/// The occurrences a mate's side can be on.
fn candidates(e: &MateEntity, top_name: &str, occs: &[Occ]) -> Vec<usize> {
    // A side with neither a placement nor a name is the assembly's own
    // geometry (16 of 16 such mates checked hold so).
    if e.placement().is_none() && e.component.is_none() {
        return vec![0];
    }
    let by_place: Option<Vec<usize>> = e.placement().map(|(m, t)| {
        (0..occs.len())
            .filter(|i| same_place(&occs[*i].world, &m, t))
            .collect()
    });
    let by_name: Option<Vec<usize>> = e.component.as_deref().map(|n| named(n, top_name, occs));
    match (by_place, by_name) {
        (Some(p), Some(n)) if !n.is_empty() => p.into_iter().filter(|i| n.contains(i)).collect(),
        (Some(p), _) => p,
        (None, Some(n)) => n,
        (None, None) => Vec::new(),
    }
}

/// A side's geometry in mm, relative to `origin`.
#[derive(Clone, Copy, Debug)]
enum Geo {
    Plane(V3, V3),
    /// An axis of a cylinder, a cone or an axis, or a straight edge.
    Axis(V3, V3),
    /// A circle: its centre and the normal of its plane.
    Circle(V3, V3),
    /// A vertex or a sketch point.
    Point(V3),
}

impl Geo {
    fn point_dir(self) -> (V3, V3) {
        match self {
            Geo::Plane(p, n) | Geo::Axis(p, n) | Geo::Circle(p, n) => (p, n),
            Geo::Point(p) => (p, [0.0, 0.0, 1.0]),
        }
    }

    /// A plane, or a circle's plane.
    fn is_flat(self) -> bool {
        matches!(self, Geo::Plane(..) | Geo::Circle(..))
    }
}

fn geo(shape: &Shape, origin: V3) -> Geo {
    let at = |p: V3| sub(scale(p, 1000.0), origin);
    match *shape {
        Shape::Plane { point, normal } => Geo::Plane(at(point), unit(normal)),
        Shape::Axis {
            point, direction, ..
        }
        | Shape::Line { point, direction } => Geo::Axis(at(point), unit(direction)),
        Shape::Circle { centre, normal, .. } => Geo::Circle(at(centre), unit(normal)),
        Shape::Point { point } => Geo::Point(at(point)),
    }
}

/// A force along `f` through `p` on the relative motion (ω, v): it keeps
/// `p` from moving along `f`.
fn force(p: V3, f: V3) -> Twist {
    let m = cross(p, f);
    [m[0], m[1], m[2], f[0], f[1], f[2]]
}

/// A moment about `m`: it keeps the parts from turning about `m`.
fn moment(m: V3) -> Twist {
    [m[0], m[1], m[2], 0.0, 0.0, 0.0]
}

fn not_held() -> String {
    "the mate does not hold where the file places its components".to_owned()
}

/// The constraints a mate between two sides puts on their relative
/// motion, or why it is left out.
fn constraints(kind: MateKind, a: Geo, b: Geo) -> Result<Vec<Twist>, String> {
    let (pa, da) = a.point_dir();
    let (pb, db) = b.point_dir();
    let turns_off = |n: V3| {
        let e1 = across(n);
        vec![moment(e1), moment(cross(n, e1))]
    };
    let coaxial = || -> Result<Vec<Twist>, String> {
        if !parallel(da, db) || norm(cross(sub(pb, pa), da)) > TOL {
            return Err(not_held());
        }
        let e1 = across(da);
        let e2 = cross(da, e1);
        Ok(vec![force(pa, e1), force(pa, e2), moment(e1), moment(e2)])
    };
    // A flat side (plane or circle) and an axis in it (or at a distance).
    let in_plane = |p: V3, n: V3, q: V3, d: V3, at: bool| -> Result<Vec<Twist>, String> {
        if dot(d, n).abs() > TOL_ANGLE || (at && dot(sub(q, p), n).abs() > TOL) {
            return Err(not_held());
        }
        Ok(vec![force(q, n), moment(cross(d, n))])
    };
    let coincident = kind == MateKind::Coincident;
    // Points: on a plane (or at a distance), on an axis, on a point.
    match (kind, a, b) {
        (MateKind::Coincident | MateKind::Distance, Geo::Point(q), g)
        | (MateKind::Coincident | MateKind::Distance, g, Geo::Point(q)) => {
            return match g {
                Geo::Plane(p, n) => {
                    if coincident && dot(sub(q, p), n).abs() > TOL {
                        return Err(not_held());
                    }
                    Ok(vec![force(q, n)])
                }
                Geo::Axis(p, d) if coincident => {
                    if norm(cross(sub(q, p), d)) > TOL {
                        return Err(not_held());
                    }
                    let e1 = across(d);
                    Ok(vec![force(q, e1), force(q, cross(d, e1))])
                }
                Geo::Point(p) if coincident => {
                    if norm(sub(q, p)) > TOL {
                        return Err(not_held());
                    }
                    Ok(vec![
                        force(q, [1.0, 0.0, 0.0]),
                        force(q, [0.0, 1.0, 0.0]),
                        force(q, [0.0, 0.0, 1.0]),
                    ])
                }
                _ => Err(format!(
                    "a {} mate of a point with this geometry is not mapped",
                    kind.as_str()
                )),
            };
        }
        (_, Geo::Point(_), _) | (_, _, Geo::Point(_)) => {
            return Err(format!("a {} mate of a point is not mapped", kind.as_str()));
        }
        _ => {}
    }
    match (kind, a, b) {
        (MateKind::Coincident, Geo::Circle(..), Geo::Circle(..)) => {
            if !parallel(da, db) || norm(sub(pb, pa)) > TOL {
                return Err(not_held());
            }
            let mut rows = vec![
                force(pa, [1.0, 0.0, 0.0]),
                force(pa, [0.0, 1.0, 0.0]),
                force(pa, [0.0, 0.0, 1.0]),
            ];
            rows.extend(turns_off(da));
            Ok(rows)
        }
        (MateKind::Coincident | MateKind::Distance, a, b) if a.is_flat() && b.is_flat() => {
            if !parallel(da, db) || (coincident && dot(sub(pb, pa), da).abs() > TOL) {
                return Err(not_held());
            }
            let mut rows = vec![force(pb, da)];
            rows.extend(turns_off(da));
            Ok(rows)
        }
        (MateKind::Concentric, Geo::Plane(..), _) | (MateKind::Concentric, _, Geo::Plane(..)) => {
            Err("a concentric mate needs two axes or circles".to_owned())
        }
        (MateKind::Concentric, ..) | (MateKind::Coincident, Geo::Axis(..), Geo::Axis(..)) => {
            coaxial()
        }
        (MateKind::Coincident | MateKind::Distance, a, Geo::Axis(q, d)) if a.is_flat() => {
            in_plane(pa, da, q, d, coincident)
        }
        (MateKind::Coincident | MateKind::Distance, Geo::Axis(q, d), b) if b.is_flat() => {
            in_plane(pb, db, q, d, coincident)
        }
        (MateKind::Parallel, a, b) => {
            if a.is_flat() != b.is_flat() {
                if dot(da, db).abs() > TOL_ANGLE {
                    return Err(not_held());
                }
                Ok(vec![moment(cross(da, db))])
            } else {
                if !parallel(da, db) {
                    return Err(not_held());
                }
                Ok(turns_off(da))
            }
        }
        (MateKind::Perpendicular | MateKind::Angle, ..) => {
            if kind == MateKind::Perpendicular && dot(da, db).abs() > TOL_ANGLE {
                return Err(not_held());
            }
            if parallel(da, db) {
                return Err("an angle of zero between its sides is not mapped".to_owned());
            }
            Ok(vec![moment(unit(cross(da, db)))])
        }
        (MateKind::Distance, ..) => {
            Err("a distance between two axes has no joint counterpart yet".to_owned())
        }
        (MateKind::Slot, ..) => {
            Err("a slot mate's slot is not read yet (only its two sides' axes)".to_owned())
        }
        (MateKind::Tangent | MateKind::Width | MateKind::Other, ..) => Err(format!(
            "a {} mate has no joint counterpart yet",
            kind.as_str()
        )),
        (MateKind::Coincident, ..) => {
            Err("a coincident mate between a circle and an axis is not mapped".to_owned())
        }
    }
}

/// A width mate's constraint: the middle plane of one side's two faces
/// stays on the other's (`a` and `b` the two pairs of planes).
fn width(a: [Geo; 2], b: [Geo; 2]) -> Result<Vec<Twist>, String> {
    let planes = [a[0], a[1], b[0], b[1]];
    if !planes.iter().all(|g| matches!(g, Geo::Plane(..))) {
        return Err("a width mate between other faces than planes is not mapped".to_owned());
    }
    let (_, n) = planes[0].point_dir();
    if !planes.iter().all(|g| parallel(g.point_dir().1, n)) {
        return Err(not_held());
    }
    let middle = |pair: [Geo; 2]| {
        let (p, _) = pair[0].point_dir();
        let (q, _) = pair[1].point_dir();
        scale(add(p, q), 0.5)
    };
    let (ma, mb) = (middle(a), middle(b));
    if dot(sub(mb, ma), n).abs() > TOL {
        return Err(not_held());
    }
    Ok(vec![force(mb, n)])
}

/// The null space of the rows (each normalised), by elimination.
fn null_space(rows: &[Twist]) -> Vec<Twist> {
    let mut m: Vec<Twist> = rows
        .iter()
        .filter_map(|r| {
            let n = r.iter().map(|x| x * x).sum::<f64>().sqrt();
            (n > 1e-9).then(|| r.map(|x| x / n))
        })
        .collect();
    let mut pivots: Vec<usize> = Vec::new();
    let mut row = 0;
    for col in 0..6 {
        let Some((best, value)) = (row..m.len())
            .map(|i| (i, m[i][col].abs()))
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            break;
        };
        if value <= 1e-9 {
            continue;
        }
        m.swap(row, best);
        let p = m[row][col];
        for x in m[row].iter_mut() {
            *x /= p;
        }
        let pivot = m[row];
        for (i, r) in m.iter_mut().enumerate() {
            let f = r[col];
            if i != row && f != 0.0 {
                for (x, y) in r.iter_mut().zip(pivot) {
                    *x -= f * y;
                }
            }
        }
        pivots.push(col);
        row += 1;
    }
    (0..6)
        .filter(|c| !pivots.contains(c))
        .map(|free| {
            let mut v = [0.0; 6];
            v[free] = 1.0;
            for (r, &pc) in pivots.iter().enumerate() {
                v[pc] = -m[r][free];
            }
            let n = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            v.map(|x| x / n)
        })
        .collect()
}

/// The joint the free motions make: MitCad's kind, its origin (relative
/// to the mates' origin, mm), z and x; or why there is none.
#[derive(Debug)]
struct Spec {
    kind: &'static str,
    origin: V3,
    z: V3,
    x: V3,
    /// A planar joint whose turn is held (two slides only).
    hold_turn: bool,
}

/// Classifies the free motions (twists of rotations scaled by `length`:
/// (ω·length, v)).
fn classify(free: &[Twist], length: f64, first: Geo) -> Result<Spec, String> {
    let w = |t: &Twist| [t[0] / length, t[1] / length, t[2] / length];
    let v = |t: &Twist| [t[3], t[4], t[5]];
    let spec = |kind, origin, z: V3, x: Option<V3>| Spec {
        kind,
        origin,
        z: unit(z),
        x: x.unwrap_or_else(|| across(unit(z))),
        hold_turn: false,
    };
    // The translations among the free motions: combinations without a
    // turn (elimination on the turn parts).
    let turns: Vec<Twist> = (0..3)
        .map(|i| {
            let mut r = [0.0; 6];
            for (j, t) in free.iter().enumerate().take(6) {
                r[j] = t[i];
            }
            r
        })
        .collect();
    let combos: Vec<Twist> = null_space(&turns)
        .into_iter()
        .filter(|c| c[free.len()..].iter().all(|x| x.abs() < 1e-12))
        .collect();
    // Orthonormal slide directions.
    let mut slides: Vec<V3> = Vec::new();
    for c in &combos {
        let mut t = [0.0; 3];
        for (j, f) in free.iter().enumerate() {
            t = add(t, scale(v(f), c[j]));
        }
        for s in &slides {
            t = sub(t, scale(*s, dot(t, *s)));
        }
        if norm(t) > 1e-9 {
            slides.push(unit(t));
        }
    }
    // A turning motion with the slides taken out of it.
    let turning = free.iter().max_by(|a, b| norm(w(a)).total_cmp(&norm(w(b))));
    let rotation = |t: &Twist| -> (V3, V3) {
        let mut vv = v(t);
        for s in &slides {
            vv = sub(vv, scale(*s, dot(vv, *s)));
        }
        (w(t), vv)
    };
    let pitch = |om: V3, vv: V3| dot(om, vv) / dot(om, om);
    let axis_point = |om: V3, vv: V3| scale(cross(om, vv), 1.0 / dot(om, om));
    let (first_point, first_dir) = first.point_dir();
    let rank = free.len() - slides.len();
    let small = 1e-6 * length.max(1.0);
    match (free.len(), rank) {
        (0, _) => Ok(spec("rigid", first_point, first_dir, None)),
        (1, 0) => Ok(spec("slider", first_point, slides[0], None)),
        (1, 1) | (2, 1) | (3, 1) => {
            let (om, vv) = rotation(turning.expect("a turning motion"));
            if pitch(om, vv).abs() > small {
                return Err("the mates leave a screw motion, which no joint has".to_owned());
            }
            let z = unit(om);
            // Through the axis, at the point nearest the first mate's.
            let p = axis_point(om, vv);
            let origin = add(p, scale(z, dot(sub(first_point, p), z)));
            match slides.as_slice() {
                [] => Ok(spec("revolute", origin, z, None)),
                [s] if parallel(*s, z) => Ok(spec("cylindrical", origin, z, None)),
                [s] if dot(*s, z).abs() <= TOL_ANGLE => Ok(spec("pin_slot", origin, z, Some(*s))),
                [s, t] if dot(*s, z).abs() <= TOL_ANGLE && dot(*t, z).abs() <= TOL_ANGLE => {
                    Ok(spec("planar", origin, z, None))
                }
                _ => Err("the mates leave a turn and slides no joint has".to_owned()),
            }
        }
        (3, 3) => {
            // Three turns about one point c: v = c × ω for each.
            let mut a = [[0.0; 3]; 3];
            let mut b = [0.0; 3];
            for t in free {
                let (om, vv) = (w(t), v(t));
                // v = -[ω]x c: rows of -[ω]x.
                let k = [
                    [0.0, om[2], -om[1]],
                    [-om[2], 0.0, om[0]],
                    [om[1], -om[0], 0.0],
                ];
                // The normal equations: a += kᵀk, b += kᵀv.
                for i in 0..3 {
                    for j in 0..3 {
                        a[i][j] += k.iter().map(|kr| kr[i] * kr[j]).sum::<f64>();
                    }
                    b[i] += k.iter().zip(vv).map(|(kr, x)| kr[i] * x).sum::<f64>();
                }
            }
            let c = solve3(a, b).ok_or("the mates leave three turns, not about one point")?;
            for t in free {
                if norm(sub(v(t), cross(c, w(t)))) > small {
                    return Err("the mates leave three turns, not about one point".to_owned());
                }
            }
            Ok(spec("ball", c, first_dir, None))
        }
        // Two slides in a plane without a turn: a planar joint whose turn
        // is held at where it is (its limits both zero).
        (2, 0) => {
            let mut s = spec("planar", first_point, cross(slides[0], slides[1]), None);
            s.hold_turn = true;
            Ok(s)
        }
        (n, 0) => Err(format!(
            "the mates leave {n} slides without turns, which no joint has"
        )),
        (n, _) => Err(format!(
            "the mates leave {n} free motions of a kind no joint has"
        )),
    }
}

/// Solves a 3 by 3 system (Cramer).
fn solve3(a: [[f64; 3]; 3], b: V3) -> Option<V3> {
    let det = |m: [[f64; 3]; 3]| dot(m[0], cross(m[1], m[2]));
    let d = det(a);
    if d.abs() < 1e-12 {
        return None;
    }
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let mut m = a;
        for (i, row) in m.iter_mut().enumerate() {
            row[k] = b[i];
        }
        *o = det(m) / d;
    }
    Some(out)
}

/// A face of a side's component the joint's frame is on.
#[derive(Clone, Debug)]
struct Anchor {
    body: BodyUid,
    face: String,
    /// The face's frame in the component's coordinates: a plane's point
    /// and outward normal, or an axis's frame (cylinder or cone).
    kind: AnchorKind,
}

#[derive(Clone, Copy, Debug)]
enum AnchorKind {
    Plane(V3, V3),
    Axis(Transform),
}

/// The MitCad face a side's face record names: the stored face of the
/// part with that id, and the face of the component's bodies at a point
/// inside it.
fn anchor_of<K: Kernel>(
    doc: &Doc<K>,
    component: ComponentUid,
    probes: &[StoredProbe],
    key: &FaceKey,
) -> Option<Anchor> {
    let probe = probes
        .iter()
        .find(|p| p.ids.iter().any(|id| key.names(id)))?;
    let kernel = doc.kernel();
    let mut best: Option<(f64, BodyUid, String)> = None;
    for body in doc.component_bodies(component) {
        let Some(shape) = doc.body_shape(body) else {
            continue;
        };
        let Ok(faces) = kernel.faces(shape) else {
            continue;
        };
        for info in faces {
            let Some(name) = info.names.first() else {
                continue;
            };
            let Ok(parsed) = name.parse::<FaceName>() else {
                continue;
            };
            let Ok(near) = kernel.face_point_normal(shape, &parsed, probe.point) else {
                continue;
            };
            let d = norm(sub(near.point, probe.point));
            if d <= TOL && best.as_ref().is_none_or(|(b, ..)| d < *b) {
                best = Some((d, body, name.clone()));
            }
        }
    }
    let (_, body, face) = best?;
    let shape = doc.body_shape(body)?;
    let parsed = face.parse::<FaceName>().ok()?;
    let kind = match kernel.face_geometry(shape, &parsed).ok()? {
        SurfaceGeometry::Plane { origin, normal } => AnchorKind::Plane(origin, unit(normal)),
        SurfaceGeometry::Cylinder { origin, axis, .. }
        | SurfaceGeometry::Cone { origin, axis, .. } => {
            let z = unit(axis);
            AnchorKind::Axis(frame(origin, default_x_axis(z), z))
        }
        _ => return None,
    };
    Some(Anchor { body, face, kind })
}

/// A side of a joint: its JSON origin and its frame where the file places
/// it (in the component the mates are in), and whether it is on a face.
struct Side {
    origin: Value,
    frame: Transform,
    on_face: bool,
}

/// The side of occurrence `occ` for the joint frame `w` (origin, x, z in
/// the mates' component): on the first of `anchors` that can carry it,
/// else a fixed plane.
fn side(occ: &Occ, w: &Transform, kind: &str, anchors: &[Anchor]) -> Side {
    let path: Vec<String> = occ.path.iter().map(ToString::to_string).collect();
    let path = path.join("/");
    let back = inverse(&occ.world);
    let [o, x, _, z] = mitcad_model::joints::frame_parts(w);
    let local = |t: &Transform| {
        let [o, x, _, z] = mitcad_model::joints::frame_parts(t);
        (
            back.apply_point(o),
            back.apply_vector(x),
            back.apply_vector(z),
        )
    };
    // A planar face across the axis: the frame on that face; a planar face
    // otherwise: the frame as it is; a cylinder or cone on the axis: its
    // own frame (not for joints whose x matters: pin slot, ball).
    let across_axis = anchors.iter().find_map(|a| match a.kind {
        AnchorKind::Plane(p, n) => {
            let n_top = occ.world.apply_vector(n);
            let p_top = occ.world.apply_point(p);
            parallel(n_top, z).then(|| (a, frame(add(o, scale(z, dot(sub(p_top, o), z))), x, z)))
        }
        AnchorKind::Axis(_) => None,
    });
    let on_axis = || {
        anchors.iter().find_map(|a| match a.kind {
            AnchorKind::Axis(f) if !matches!(kind, "pin_slot" | "ball") => {
                let top = occ.world.after(&f);
                let [fo, _, _, fz] = mitcad_model::joints::frame_parts(&top);
                (parallel(fz, z) && norm(cross(sub(fo, o), z)) <= TOL).then_some((a, top))
            }
            _ => None,
        })
    };
    let any_plane = || {
        anchors
            .iter()
            .find(|a| matches!(a.kind, AnchorKind::Plane(..)))
            .map(|a| (a, *w))
    };
    let plane_side = |a: &Anchor, f: Transform| {
        let AnchorKind::Plane(p, n) = a.kind else {
            return None;
        };
        let (lo, lx, lz) = local(&f);
        let frame_in = frame(p, default_x_axis(n), n);
        let o = FrameOverride {
            origin: Some(lo),
            z_axis: Some(lz),
            x_axis: Some(lx),
            ..FrameOverride::default()
        };
        let relative = relative_override(&frame_in, &o, true);
        Some(Side {
            origin: json!({
                "occurrence": path,
                "geometry": {"body": a.body.to_string(), "face": a.face},
                "frame_override": serde_json::to_value(relative).ok()?,
            }),
            frame: f,
            on_face: true,
        })
    };
    if let Some(s) = across_axis.and_then(|(a, f)| plane_side(a, f)) {
        return s;
    }
    if let Some((a, f)) = on_axis() {
        return Side {
            origin: json!({
                "occurrence": path,
                "geometry": {"body": a.body.to_string(), "face": a.face},
            }),
            frame: f,
            on_face: true,
        };
    }
    if let Some(s) = any_plane().and_then(|(a, f)| plane_side(a, f)) {
        return s;
    }
    let (lo, lx, lz) = local(w);
    Side {
        origin: json!({
            "occurrence": path,
            "geometry": {"type": "plane", "origin": lo, "normal": lz, "x_axis": lx},
        }),
        frame: *w,
        on_face: false,
    }
}

/// The joint's angle, offset and flip that relate the sides' frames
/// (`frame_b⁻¹ · frame_a`, a turn about z, a slide along it and maybe
/// half a turn about x), or None.
fn alignment_of(a: &Transform, b: &Transform) -> Option<(f64, f64, bool)> {
    let m = inverse(b).after(a);
    let flip = m.linear[2][2] < 0.0;
    // Without the half turn about x: its y and z columns change sign.
    let mut l = m.linear;
    if flip {
        for row in &mut l {
            row[1] = -row[1];
            row[2] = -row[2];
        }
    }
    let t = m.translation;
    let ok = (l[2][2] - 1.0).abs() <= 1e-6
        && l[0][2].abs() <= 1e-6
        && l[1][2].abs() <= 1e-6
        && t[0].abs() <= 1e-4
        && t[1].abs() <= 1e-4;
    ok.then(|| (l[1][0].atan2(l[0][0]), t[2], flip))
}

/// What became of one mate.
struct Item {
    name: String,
    kind: MateKind,
    outcome: &'static str,
    note: String,
    joint: Option<String>,
}

/// A mate taken: its pair of occurrences, its constraints, its first
/// side's geometry, and each side's occurrence with the faces it names
/// (none when its sides' occurrences are not known one by one).
struct Taken {
    index: usize,
    pair: (usize, usize),
    rows: Vec<Twist>,
    first: Geo,
    sides: Vec<(usize, Vec<FaceKey>)>,
}

/// A component at the identity before the assembly's own planes (index
/// 0), which take a side only when nothing else does.
fn preferred(c: &[usize]) -> Vec<usize> {
    if c.len() > 1 {
        c.iter().copied().filter(|i| *i != 0).collect()
    } else {
        c.to_vec()
    }
}

/// The candidates of a side whose part keeps the face its record names,
/// when there are several and some do (components sharing a placement
/// told apart by their parts).
fn by_face(
    c: Vec<usize>,
    e: &MateEntity,
    occs: &[Occ],
    faces: &HashMap<ComponentUid, Vec<StoredProbe>>,
) -> Vec<usize> {
    let Some(key) = e.faces.first() else {
        return c;
    };
    if c.len() < 2 {
        return c;
    }
    let kept: Vec<usize> = c
        .iter()
        .copied()
        .filter(|i| {
            faces
                .get(&occs[*i].component)
                .is_some_and(|ps| ps.iter().any(|p| p.ids.iter().any(|id| key.names(id))))
        })
        .collect();
    if kept.is_empty() { c } else { kept }
}

/// The candidates of a side whose bodies have a face on the side's
/// surface (the plane, or the axis of a cylinder or cone), when there
/// are several and some do: different parts placed alike told apart by
/// their geometry; else those with bodies (a part, not a sub-assembly
/// placed alike). Other sides keep their candidates.
fn by_surface<K: Kernel>(
    doc: &Doc<K>,
    c: Vec<usize>,
    g: Geo,
    origin: V3,
    occs: &[Occ],
) -> Vec<usize> {
    if c.len() < 2 || !matches!(g, Geo::Plane(..) | Geo::Axis(..)) {
        return c;
    }
    let kernel = doc.kernel();
    let (p, d) = g.point_dir();
    let kept: Vec<usize> = c
        .iter()
        .copied()
        .filter(|i| {
            let o = &occs[*i];
            let back = inverse(&o.world);
            let (lp, ld) = (back.apply_point(add(origin, p)), back.apply_vector(d));
            doc.component_bodies(o.component).into_iter().any(|body| {
                let Some(shape) = doc.body_shape(body) else {
                    return false;
                };
                let Ok(faces) = kernel.faces(shape) else {
                    return false;
                };
                faces.iter().any(|info| {
                    let Some(name) = info.names.first().and_then(|n| n.parse::<FaceName>().ok())
                    else {
                        return false;
                    };
                    match (g, kernel.face_geometry(shape, &name)) {
                        (Geo::Plane(..), Ok(SurfaceGeometry::Plane { origin, normal })) => {
                            parallel(unit(normal), ld) && dot(sub(origin, lp), ld).abs() <= TOL
                        }
                        (
                            Geo::Axis(..),
                            Ok(
                                SurfaceGeometry::Cylinder { origin, axis, .. }
                                | SurfaceGeometry::Cone { origin, axis, .. },
                            ),
                        ) => parallel(unit(axis), ld) && norm(cross(sub(origin, lp), ld)) <= TOL,
                        _ => false,
                    }
                })
            })
        })
        .collect();
    if !kept.is_empty() {
        return kept;
    }
    // A face of a part, not of a sub-assembly (which has no bodies of its
    // own) placed alike.
    let parts: Vec<usize> = c
        .iter()
        .copied()
        .filter(|i| !doc.component_bodies(occs[*i].component).is_empty())
        .collect();
    if parts.is_empty() { c } else { parts }
}

/// Reads one mate's sides and constraints.
fn take<K: Kernel>(
    mate: &Mate,
    origin: V3,
    top_name: &str,
    occs: &[Occ],
    faces: &HashMap<ComponentUid, Vec<StoredProbe>>,
    left: &[(Vec<String>, Transform)],
    doc: &Doc<K>,
) -> Result<Taken, String> {
    let candidates = |e: &MateEntity| by_face(candidates(e, top_name, occs), e, occs, faces);
    let suppressed = || "a side is on a component the file suppresses".to_owned();
    let shape = |e: &MateEntity| {
        e.shape.ok_or_else(|| {
            if e.as_xt {
                "a side's geometry is kept in a form not read yet".to_owned()
            } else {
                "a side's geometry was not read".to_owned()
            }
        })
    };
    let side_geo = |e: &MateEntity| -> Result<Geo, String> { Ok(geo(&shape(e)?, origin)) };
    let first_face = |e: &MateEntity| e.faces.first().cloned().into_iter().collect::<Vec<_>>();
    if mate.kind == MateKind::Width && mate.entities.len() == 4 {
        let mut by: Vec<(usize, Geo, Vec<FaceKey>)> = Vec::new();
        for e in &mate.entities {
            let g = side_geo(e)?;
            let c = preferred(&by_surface(doc, candidates(e), g, origin, occs));
            let [o] = c.as_slice() else {
                return Err(
                    "its components could not be told apart (they share a placement)".to_owned(),
                );
            };
            by.push((*o, g, first_face(e)));
        }
        let i = by[0].0;
        let a: Vec<&(usize, Geo, Vec<FaceKey>)> = by.iter().filter(|s| s.0 == i).collect();
        let b: Vec<&(usize, Geo, Vec<FaceKey>)> = by.iter().filter(|s| s.0 != i).collect();
        let ([a0, a1], [b0, b1]) = (a.as_slice(), b.as_slice()) else {
            return Err("its four sides are not two on each of two components".to_owned());
        };
        if b0.0 != b1.0 {
            return Err("its four sides are not two on each of two components".to_owned());
        }
        let rows = width([a0.1, a1.1], [b0.1, b1.1])?;
        let j = b0.0;
        return Ok(Taken {
            index: 0,
            pair: (i.min(j), i.max(j)),
            rows,
            first: a0.1,
            sides: by.iter().map(|s| (s.0, s.2.clone())).collect(),
        });
    }
    // One side, its component's default plane: the other side is the
    // assembly's own origin plane along the same axis.
    if let [a] = mate.entities.as_slice()
        && a.on_default_plane
        && let Geo::Plane(_, n) = side_geo(a)?
        && let Some(axis) = (0..3).find(|i| (n[*i].abs() - 1.0).abs() <= TOL_ANGLE)
    {
        let sa = side_geo(a)?;
        let mut e = [0.0; 3];
        e[axis] = n[axis].signum();
        let sb = Geo::Plane(sub([0.0; 3], origin), e);
        let ca: Vec<usize> = preferred(&by_surface(doc, candidates(a), sa, origin, occs))
            .into_iter()
            .filter(|i| *i != 0)
            .collect();
        let i = match ca.as_slice() {
            [i] => *i,
            [] if on_left(a, left) => return Err(suppressed()),
            [] => return Err("no component is where the file places a side of it".to_owned()),
            _ => {
                return Err(
                    "its components could not be told apart (they share a placement)".to_owned(),
                );
            }
        };
        let rows = constraints(mate.kind, sa, sb)?;
        return Ok(Taken {
            index: 0,
            pair: (0, i),
            rows,
            first: sa,
            sides: vec![(i, first_face(a))],
        });
    }
    let [a, b] = mate.entities.as_slice() else {
        return Err(format!("{} sides were read, not two", mate.entities.len()));
    };
    let (sa, sb) = (side_geo(a)?, side_geo(b)?);
    let (ca, cb) = (
        by_surface(doc, candidates(a), sa, origin, occs),
        by_surface(doc, candidates(b), sb, origin, occs),
    );
    let pairs_of = |ca: &[usize], cb: &[usize]| {
        let mut found: Vec<(usize, usize)> = Vec::new();
        for &i in ca {
            for &j in cb {
                if i != j && !found.contains(&(i, j)) {
                    found.push((i, j));
                }
            }
        }
        found
    };
    let mut found = pairs_of(&preferred(&ca), &preferred(&cb));
    if found.is_empty() {
        found = pairs_of(&ca, &cb);
    }
    let unordered: Vec<(usize, usize)> = found.iter().fold(Vec::new(), |mut v, (i, j)| {
        let p = (*i.min(j), *i.max(j));
        if !v.contains(&p) {
            v.push(p);
        }
        v
    });
    let pair = match unordered.as_slice() {
        [p] => *p,
        [] if ca.is_empty() || cb.is_empty() => {
            let lost = |c: &[usize], e: &MateEntity| c.is_empty() && on_left(e, left);
            if lost(&ca, a) || lost(&cb, b) {
                return Err(suppressed());
            }
            return Err("no component is where the file places a side of it".to_owned());
        }
        [] => return Err("both its sides are on one component".to_owned()),
        _ => {
            return Err(
                "its components could not be told apart (they share a placement)".to_owned(),
            );
        }
    };
    let rows = constraints(mate.kind, sa, sb)?;
    // Each side's occurrence, when only one order fits.
    let sides = match found.as_slice() {
        [(i, j)] => vec![(*i, first_face(a)), (*j, first_face(b))],
        _ => Vec::new(),
    };
    Ok(Taken {
        index: 0,
        pair,
        rows,
        first: sa,
        sides,
    })
}

/// Turns the mates of one assembly (placed as `top`, whose model is
/// `top_name`) into joints of `top`, their frames on the faces the mates
/// name where `faces` (each part component's stored faces) finds them.
/// The report: `read`, `in_joints`, `joints` (made), `not_mapped`,
/// `sides_on_faces` and `sides` (of the joints made), `items` (per mate:
/// `name`, `kind`, `outcome` joint or not mapped, `joint`, `note`),
/// `made` (per joint: `name`, `kind`, `mates`, `feature`, `on_faces`,
/// `offset` mm when not zero).
pub fn joints<K: Kernel>(
    doc: &mut Doc<K>,
    placed: &[Placed],
    faces: &HashMap<ComponentUid, Vec<StoredProbe>>,
    left: &[Left],
    top: ComponentUid,
    top_name: &str,
    mates: &[Mate],
) -> Value {
    let occs = occurrences(doc, placed, top, top_name);
    // The suppressed references under each occurrence of their parent.
    let left: Vec<(Vec<String>, Transform)> = left
        .iter()
        .flat_map(|l| {
            occs.iter()
                .filter(move |o| o.component == l.parent)
                .map(move |o| {
                    let mut names = o.names.clone();
                    names.push(l.name.clone());
                    (names, o.world.after(&l.transform))
                })
        })
        .collect();
    let mut items: Vec<Item> = Vec::new();
    // The constraints are relative to the first read point.
    let origin = mates
        .iter()
        .flat_map(|m| &m.entities)
        .find_map(|e| match e.shape {
            Some(
                Shape::Plane { point, .. }
                | Shape::Axis { point, .. }
                | Shape::Line { point, .. }
                | Shape::Circle { centre: point, .. }
                | Shape::Point { point },
            ) => Some(scale(point, 1000.0)),
            None => None,
        })
        .unwrap_or([0.0; 3]);
    let mut pairs: Vec<((usize, usize), Vec<Taken>)> = Vec::new();
    for mate in mates {
        let index = items.len();
        items.push(Item {
            name: mate.name.clone(),
            kind: mate.kind,
            outcome: "not mapped",
            note: String::new(),
            joint: None,
        });
        match take(mate, origin, top_name, &occs, faces, &left, doc) {
            Ok(mut t) => {
                t.index = index;
                match pairs.iter_mut().find(|(p, _)| *p == t.pair) {
                    Some((_, list)) => list.push(t),
                    None => pairs.push((t.pair, vec![t])),
                }
            }
            Err(why) => items[index].note = why,
        }
    }
    // The placements the file gives, which the joints must keep.
    let before: Vec<Transform> = occs.iter().map(|o| o.world).collect();
    let mut made: Vec<Value> = Vec::new();
    let (mut sides_on_faces, mut sides_total) = (0, 0);
    for ((i, j), list) in pairs {
        let rows: Vec<Twist> = list.iter().flat_map(|t| t.rows.clone()).collect();
        // Rotations scaled by a length of the mates, so that both halves
        // of a twist weigh alike.
        let length = rows
            .iter()
            .map(|r| norm([r[0], r[1], r[2]]))
            .fold(1.0, f64::max);
        let scaled: Vec<Twist> = rows
            .iter()
            .map(|r| {
                [
                    r[0] / length,
                    r[1] / length,
                    r[2] / length,
                    r[3],
                    r[4],
                    r[5],
                ]
            })
            .collect();
        let free = null_space(&scaled);
        let names: Vec<String> = list.iter().map(|t| items[t.index].name.clone()).collect();
        let spec = match classify(&free, length, list[0].first) {
            Ok(s) => s,
            Err(why) => {
                for t in &list {
                    items[t.index].note = why.clone();
                }
                continue;
            }
        };
        let w = frame(add(origin, spec.origin), spec.x, spec.z);
        // The faces each side's mates name, found in its component.
        let view: &Doc<K> = doc;
        let anchors_of = |occ: usize| -> Vec<Anchor> {
            let component = occs[occ].component;
            let Some(probes) = faces.get(&component) else {
                return Vec::new();
            };
            list.iter()
                .flat_map(|t| &t.sides)
                .filter(|(o, _)| *o == occ)
                .flat_map(|(_, keys)| keys)
                .filter_map(|k| anchor_of(view, component, probes, k))
                .collect()
        };
        let (anchors_a, anchors_b) = (anchors_of(i), anchors_of(j));
        let mut a = side(&occs[i], &w, spec.kind, &anchors_a);
        let mut b = side(&occs[j], &w, spec.kind, &anchors_b);
        let mut alignment = alignment_of(&a.frame, &b.frame);
        if alignment.is_none() {
            // Not related by a turn and a slide along the axis: fixed
            // frames on both sides.
            a = side(&occs[i], &w, spec.kind, &[]);
            b = side(&occs[j], &w, spec.kind, &[]);
            alignment = alignment_of(&a.frame, &b.frame);
        }
        let (angle, offset, flip) = alignment.unwrap_or((0.0, 0.0, false));
        let mut def = json!({
            "type": "joint",
            "kind": spec.kind,
            "a": a.origin,
            "b": b.origin,
        });
        if offset.abs() > 1e-9 {
            def["offset"] = json!(format!("{offset} mm"));
        }
        if angle.abs() > 1e-12 {
            def["angle"] = json!(format!("{} deg", angle.to_degrees()));
        }
        if flip {
            def["flip"] = json!(true);
        }
        if spec.hold_turn {
            def["limits"] = json!({"rz": {"min": "0 deg", "max": "0 deg"}});
        }
        let name = names.join(" + ");
        match add_joint(doc, &def, &name, top, &occs, &before) {
            Ok(feature) => {
                for t in &list {
                    items[t.index].outcome = "joint";
                    items[t.index].joint = Some(feature.1.clone());
                }
                let on_faces = usize::from(a.on_face) + usize::from(b.on_face);
                sides_on_faces += on_faces;
                sides_total += 2;
                let mut entry = json!({
                    "name": feature.1,
                    "kind": spec.kind,
                    "mates": names,
                    "feature": feature.0,
                    "on_faces": on_faces,
                });
                if offset.abs() > 1e-9 {
                    entry["offset"] = json!(offset);
                }
                if spec.hold_turn {
                    entry["turn_held"] = json!(true);
                }
                made.push(entry);
            }
            Err(why) => {
                for t in &list {
                    items[t.index].note = why.clone();
                }
            }
        }
    }
    let in_joints = items.iter().filter(|i| i.outcome == "joint").count();
    json!({
        "read": mates.len(),
        "in_joints": in_joints,
        "joints": made.len(),
        "not_mapped": mates.len() - in_joints,
        "sides_on_faces": sides_on_faces,
        "sides": sides_total,
        "made": made,
        "items": items.iter().map(|i| json!({
            "name": i.name,
            "kind": i.kind.as_str(),
            "outcome": i.outcome,
            "joint": i.joint,
            "note": i.note,
        })).collect::<Vec<_>>(),
    })
}

/// Adds the joint; takes it back when it fails or moves a component from
/// where the file places it. Its uid and name, or why not.
fn add_joint<K: Kernel>(
    doc: &mut Doc<K>,
    def: &Value,
    name: &str,
    top: ComponentUid,
    occs: &[Occ],
    before: &[Transform],
) -> Result<(String, String), String> {
    let typed: FeatureDef<ValueInput> =
        serde_json::from_value(def.clone()).map_err(|e| format!("the joint: {e}"))?;
    let added = match doc.add_feature_to(&typed, Some(name), Some(top)) {
        Ok(a) => a,
        Err(_) => doc
            .add_feature_to(&typed, None, Some(top))
            .map_err(|e| e.to_string())?,
    };
    if let Some(error) = doc.status(added.uid).and_then(|s| s.error()) {
        let error = error.to_owned();
        doc.undo();
        return Err(error);
    }
    let moved = occs.iter().zip(before).any(|(o, b)| {
        let mut w = Transform::IDENTITY;
        for x in &o.path {
            w = w.after(&doc.placement(*x).unwrap_or(Transform::IDENTITY));
        }
        (0..3).any(|i| {
            (w.translation[i] - b.translation[i]).abs() > 1e-4
                || (0..3).any(|j| (w.linear[i][j] - b.linear[i][j]).abs() > 1e-8)
        })
    });
    if moved {
        doc.undo();
        return Err("the joint would move a component from where the file places it".to_owned());
    }
    Ok((added.uid.to_string(), added.name))
}

#[cfg(test)]
mod tests {
    //! The mates' constraints, joints, frames and sides, without a kernel;
    //! in the bridges' crate, where they were first, they never ran
    //! (mitcad#4444).
    use super::*;

    fn kind_of(rows: &[Twist], first: Geo) -> Result<Spec, String> {
        let length = rows
            .iter()
            .map(|r| norm([r[0], r[1], r[2]]))
            .fold(1.0, f64::max);
        let scaled: Vec<Twist> = rows
            .iter()
            .map(|r| {
                [
                    r[0] / length,
                    r[1] / length,
                    r[2] / length,
                    r[3],
                    r[4],
                    r[5],
                ]
            })
            .collect();
        classify(&null_space(&scaled), length, first)
    }

    const Z: V3 = [0.0, 0.0, 1.0];
    const X: V3 = [1.0, 0.0, 0.0];

    #[test]
    fn mates_make_the_joint_their_free_motions_make() {
        // A shaft along z through (10, 20, 0) and a shoulder on z = 5.
        let axis = Geo::Axis([10.0, 20.0, 0.0], Z);
        let face = Geo::Plane([10.0, 20.0, 5.0], Z);
        let face_down = Geo::Plane([10.0, 20.0, 5.0], [0.0, 0.0, -1.0]);
        let concentric = constraints(MateKind::Concentric, axis, axis).unwrap();
        let coincident = constraints(MateKind::Coincident, face, face_down).unwrap();
        let both: Vec<Twist> = concentric.iter().chain(&coincident).copied().collect();
        let revolute = kind_of(&both, axis).unwrap();
        assert_eq!(revolute.kind, "revolute");
        assert!(norm(sub(revolute.origin, [10.0, 20.0, 0.0])) < 1e-9);
        assert!(parallel(revolute.z, Z));
        assert_eq!(kind_of(&concentric, axis).unwrap().kind, "cylindrical");
        assert_eq!(kind_of(&coincident, face).unwrap().kind, "planar");
        // Three planes at right angles: rigid.
        let mut three = coincident.clone();
        for n in [X, [0.0, 1.0, 0.0]] {
            three.extend(
                constraints(
                    MateKind::Coincident,
                    Geo::Plane([0.0; 3], n),
                    Geo::Plane([0.0; 3], n),
                )
                .unwrap(),
            );
        }
        assert_eq!(kind_of(&three, face).unwrap().kind, "rigid");
        // Two planes: a slide along their line.
        let mut two = coincident.clone();
        two.extend(
            constraints(
                MateKind::Coincident,
                Geo::Plane([0.0; 3], X),
                Geo::Plane([0.0; 3], X),
            )
            .unwrap(),
        );
        let slider = kind_of(&two, face).unwrap();
        assert_eq!(slider.kind, "slider");
        assert!(parallel(slider.z, [0.0, 1.0, 0.0]));
        // A parallel mate alone leaves too much free.
        let par = constraints(MateKind::Parallel, face, face).unwrap();
        assert!(kind_of(&par, face).is_err());
    }

    #[test]
    fn width_circle_and_line_mates() {
        // A tab 4 mm wide in a slot 10 mm wide, both centred on x = 5.
        let n = X;
        let nn = [-1.0, 0.0, 0.0];
        let slot = [Geo::Plane([0.0; 3], n), Geo::Plane([10.0, 0.0, 0.0], nn)];
        let tab = [
            Geo::Plane([3.0, 0.0, 0.0], n),
            Geo::Plane([7.0, 0.0, 0.0], nn),
        ];
        assert_eq!(width(slot, tab).unwrap().len(), 1);
        let off = [
            Geo::Plane([4.0, 0.0, 0.0], n),
            Geo::Plane([7.0, 0.0, 0.0], nn),
        ];
        assert!(width(slot, off).is_err());
        // Two coincident circles: a turn about their axis.
        let c = Geo::Circle([1.0, 2.0, 3.0], Z);
        let rows = constraints(MateKind::Coincident, c, c).unwrap();
        assert_eq!(kind_of(&rows, c).unwrap().kind, "revolute");
        // A circle on a plane: planar; a line in a plane: two rows.
        let p = Geo::Plane([0.0, 0.0, 3.0], [0.0, 0.0, -1.0]);
        assert_eq!(
            kind_of(&constraints(MateKind::Coincident, c, p).unwrap(), c)
                .unwrap()
                .kind,
            "planar"
        );
        let l = Geo::Axis([0.0, 0.0, 3.0], X);
        assert_eq!(constraints(MateKind::Coincident, p, l).unwrap().len(), 2);
        // Concentric circle and axis.
        let a = Geo::Axis([1.0, 2.0, -7.0], Z);
        assert_eq!(
            kind_of(&constraints(MateKind::Concentric, c, a).unwrap(), c)
                .unwrap()
                .kind,
            "cylindrical"
        );
    }

    #[test]
    fn sides_related_by_a_turn_and_a_slide() {
        let a = frame([0.0, 0.0, 5.0], X, Z);
        let b = frame([0.0, 0.0, 2.0], [0.0, 1.0, 0.0], Z);
        let (angle, offset, flip) = alignment_of(&a, &b).unwrap();
        assert!((offset - 3.0).abs() < 1e-12 && !flip);
        assert!((angle + std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        let down = frame([0.0, 0.0, 2.0], X, [0.0, 0.0, -1.0]);
        let (_, offset, flip) = alignment_of(&a, &down).unwrap();
        assert!(flip && (offset + 3.0).abs() < 1e-12);
        let aside = frame([1.0, 0.0, 5.0], X, Z);
        assert!(alignment_of(&aside, &b).is_none());
    }

    #[test]
    fn points_and_slides_without_a_turn() {
        let floor = Geo::Plane([0.0; 3], Z);
        let wall = Geo::Plane([0.0; 3], X);
        // A coincident and a parallel mate: two slides in the floor, no
        // turn: a planar joint whose turn is held.
        let mut rows = constraints(MateKind::Coincident, floor, floor).unwrap();
        rows.extend(constraints(MateKind::Parallel, wall, wall).unwrap());
        let s = kind_of(&rows, floor).unwrap();
        assert_eq!(s.kind, "planar");
        assert!(s.hold_turn && parallel(s.z, Z));
        // A point on a plane: one row; off it: not held; on a line: two.
        let p = Geo::Point([1.0, 2.0, 0.0]);
        assert_eq!(
            constraints(MateKind::Coincident, p, floor).unwrap().len(),
            1
        );
        assert!(constraints(MateKind::Coincident, Geo::Point([0.0, 0.0, 1.0]), floor).is_err());
        assert!(constraints(MateKind::Distance, Geo::Point([0.0, 0.0, 1.0]), floor).is_ok());
        let line = Geo::Axis([0.0, 2.0, 0.0], X);
        assert_eq!(constraints(MateKind::Coincident, line, p).unwrap().len(), 2);
        assert!(constraints(MateKind::Concentric, p, line).is_err());
    }

    #[test]
    fn sides_found_by_their_chain_of_names() {
        let occ = |names: &[&str], assembly: &str| Occ {
            path: Vec::new(),
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            assembly: assembly.to_owned(),
            component: ComponentUid::ROOT,
            world: Transform::IDENTITY,
        };
        let occs = vec![
            occ(&[], ""),
            occ(&["Base-1"], "Top"),
            occ(&["Sub-1"], "Top"),
            occ(&["Sub-1", "Pin-1"], "Sub"),
        ];
        assert_eq!(chain("Sub-1@Top/Pin-1@Sub"), vec!["Sub-1", "Pin-1"]);
        assert_eq!(named("Sub-1@Top/Pin-1@Sub", "Top", &occs), vec![3]);
        // The file saved under another name: its mates keep the old one.
        assert_eq!(named("Base-1@Old Top", "Top", &occs), vec![1]);
        assert_eq!(named("Pin-1@Sub", "Top", &occs), vec![3]);
        assert_eq!(named("Top", "Top", &occs), vec![0]);
        assert!(named("Gone-1@Top", "Top", &occs).is_empty());
    }

    #[test]
    fn a_mate_that_does_not_hold_is_left_out() {
        let a = Geo::Plane([0.0, 0.0, 0.0], Z);
        let b = Geo::Plane([0.0, 0.0, 1.0], Z);
        assert!(constraints(MateKind::Coincident, a, b).is_err());
        // A distance mate holds at any gap.
        assert!(constraints(MateKind::Distance, a, b).is_ok());
        let off = Geo::Axis([0.5, 0.0, 0.0], Z);
        assert!(constraints(MateKind::Concentric, Geo::Axis([0.0; 3], Z), off).is_err());
        assert!(constraints(MateKind::Tangent, a, b).is_err());
    }
}
