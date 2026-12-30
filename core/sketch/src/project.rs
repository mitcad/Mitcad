// SPDX-License-Identifier: MIT
//! Projection of model geometry into a sketch (Project): the
//! kernel lists the curves of an edge, a face's boundary or a vertex
//! ([`mitcad_model_base::Kernel::curves_of`]); a face is its outline seen
//! along the sketch normal instead ([`mitcad_model_base::Kernel::face_outline`],
//! mitcad#1265: its boundary edges without the seams off the outline, and
//! its silhouettes, so that a cylinder seen from the side is a rectangle).
//! They are projected along the sketch
//! normal onto the plane and become fixed reference entities. Lines stay
//! lines, circles in parallel planes stay circles, other circles and
//! ellipses become ellipses (or lines seen edge on), B-splines keep their
//! knots with projected poles (a planar one seen edge on is the line
//! between its extreme points, mitcad#389). Ends that meet share a point;
//! a curve or point the same as another of the source is projected once.
//! A linked projection is recorded ([`Projection`]) and its entities follow the
//! source at every evaluation, each the fresh curve of its kind most like
//! it (mitcad#232); an entity that finds none, and the entities of a lost
//! source, keep their last geometry, and the sketch warns about them. A
//! pairing that would tear an arc from the curves it shares points with
//! (the source changed shape) moves nothing: the whole projection keeps
//! its last geometry and warns (mitcad#249). Projections of earlier
//! versions and imports (no [`Projection::by_geometry`]) follow only a
//! source whose curves come back as they were listed, as there. A
//! projection with a [`Projection::chain`] is one curve, its edges joined
//! ([`join_curves`]); one with [`Projection::section`] is where the
//! sketch's plane cuts its face ([`mitcad_model_base::Kernel::section_curves`]), or the
//! points where the plane crosses its edge ([`mitcad_model_base::Kernel::section_points`],
//! mitcad#736). An edge that runs on a line or a circle but is stored as
//! another curve (a rebuilt sheet's rims are B-splines) comes in as that
//! line or circle; a spline that an earlier version made of it follows it
//! as the spline it is stored as ([`read_curves`], mitcad#7442).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mitcad_vec3::distance;

use super::geometry::dot as dot2;
use super::geometry::{Curve2, P2, add, angle_after, dist, norm, scale, sub};
use super::solve::{SolveError, Solved};
use super::successor::{self, Successor};
use super::{DimensionKind, Entity, EntityKind, Projection, Ref};
use crate::datum::DatumPlane;
use crate::def::SketchDef;
use crate::ids::{BodyUid, EntityUid};
use crate::kernel::Curve3;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::topo::TopoName;
use crate::transform::Transform;
use mitcad_vec3::{cross, dot};

/// A projected primitive in sketch coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Projected {
    Point(P2),
    Curve(Curve2),
}

fn to_sketch(frame: &SketchFrame, p: [f64; 3]) -> P2 {
    let d: [f64; 3] = std::array::from_fn(|i| p[i] - frame.origin[i]);
    [dot(d, frame.x_axis), dot(d, frame.y_axis)]
}

fn direction(frame: &SketchFrame, v: [f64; 3]) -> P2 {
    [dot(v, frame.x_axis), dot(v, frame.y_axis)]
}

/// The principal axes of the ellipse `M (cos t, sin t)` for `M = [a b]`:
/// semi-axes and the major axis direction.
fn principal_axes(a: P2, b: P2) -> (f64, f64, f64) {
    // M M^T = [[p, q], [q, r]].
    let p = a[0] * a[0] + b[0] * b[0];
    let q = a[0] * a[1] + b[0] * b[1];
    let r = a[1] * a[1] + b[1] * b[1];
    let mean = (p + r) / 2.0;
    let spread = (((p - r) / 2.0).powi(2) + q * q).sqrt();
    let major = (mean + spread).max(0.0).sqrt();
    let minor = (mean - spread).max(0.0).sqrt();
    let rotation = 0.5 * (2.0 * q).atan2(p - r);
    (major, minor, rotation)
}

/// Projects model curves onto the sketch plane.
pub fn project(curves: &[Curve3], frame: &SketchFrame) -> Vec<Projected> {
    let mut out = Vec::new();
    for curve in curves {
        match curve {
            Curve3::Point(p) => out.push(Projected::Point(to_sketch(frame, *p))),
            Curve3::Line { start, end } => {
                let (a, b) = (to_sketch(frame, *start), to_sketch(frame, *end));
                // Seen end on: shorter than SAME of its own length (within
                // 1e-7 rad of the view direction), wherever it lies; not a
                // share of its distance from the origin, which made lines
                // shorter than 0.2 mm points 215 km from it (mitcad#3422).
                if dist(a, b) <= SAME * (1.0 + distance(*start, *end)) + FLOAT * norm(a) {
                    out.push(Projected::Point(a));
                } else {
                    out.push(Projected::Curve(Curve2::Line { a, b }));
                }
            }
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
                let y_axis = cross(*normal, *x_axis);
                let c = to_sketch(frame, *center);
                let ax = scale(direction(frame, *x_axis), *major);
                let ay = scale(direction(frame, y_axis), *minor);
                let at = |t: f64| add(c, add(scale(ax, t.cos()), scale(ay, t.sin())));
                let (big, small, rotation) = principal_axes(ax, ay);
                let size = big.max(1e-300);
                if small <= 1e-9 * size {
                    // Seen edge on: the extreme points of the curve, its
                    // ends or where it turns along the line (exactly:
                    // sampled ones fell up to 1e-3 short of an arc's top,
                    // mitcad#955).
                    let u = [rotation.cos(), rotation.sin()];
                    let along = |t: &f64| dot2(sub(at(*t), c), u);
                    let (t0, t1) = (start.min(*end), start.max(*end));
                    let turn = dot2(ay, u).atan2(dot2(ax, u));
                    let mut ts = vec![t0, t1];
                    let first = ((t0 - turn) / std::f64::consts::PI).ceil() as i64;
                    let last = ((t1 - turn) / std::f64::consts::PI).floor() as i64;
                    for k in first..=last.min(first + 8) {
                        ts.push(turn + k as f64 * std::f64::consts::PI);
                    }
                    let lo = ts
                        .iter()
                        .copied()
                        .min_by(|a, b| along(a).total_cmp(&along(b)));
                    let hi = ts
                        .iter()
                        .copied()
                        .max_by(|a, b| along(a).total_cmp(&along(b)));
                    if let (Some(lo), Some(hi)) = (lo, hi) {
                        out.push(Projected::Curve(Curve2::Line {
                            a: at(lo),
                            b: at(hi),
                        }));
                    }
                    continue;
                }
                let round = (big - small).abs() <= 1e-9 * size;
                let ellipse = Curve2::Ellipse {
                    center: c,
                    major: big,
                    minor: small,
                    rotation,
                };
                let param = |p: P2| -> f64 {
                    if round {
                        let v = sub(p, c);
                        v[1].atan2(v[0])
                    } else {
                        ellipse.closest(p).0
                    }
                };
                if *closed {
                    out.push(Projected::Curve(if round {
                        Curve2::Circle {
                            center: c,
                            radius: big,
                            start: 0.0,
                        }
                    } else {
                        ellipse
                    }));
                    continue;
                }
                let (p0, p1, pm) = (at(*start), at(*end), at((start + end) / 2.0));
                let (mut t0, mut t1) = (param(p0), param(p1));
                let tm = param(pm);
                // Counter-clockwise from t0 through the middle to t1, or the
                // other way round.
                if angle_after(t0, tm) > angle_after(t0, t1) {
                    std::mem::swap(&mut t0, &mut t1);
                }
                let t1 = angle_after(t0, t1);
                out.push(Projected::Curve(if round {
                    Curve2::Arc {
                        center: c,
                        radius: big,
                        start: t0,
                        end: t1,
                    }
                } else {
                    Curve2::EllipticalArc {
                        center: c,
                        major: big,
                        minor: small,
                        rotation,
                        start: t0,
                        end: t1,
                    }
                }));
            }
            Curve3::BSpline {
                degree,
                poles,
                weights,
                knots,
            } => {
                let spline = Curve2::Nurbs(super::geometry::Nurbs {
                    degree: *degree as usize,
                    control: poles.iter().map(|p| to_sketch(frame, *p)).collect(),
                    weights: weights.clone(),
                    knots: knots.clone(),
                });
                // Seen edge on (a planar curve whose plane holds the view
                // direction, mitcad#389): the line between its extreme
                // points, as a conic's.
                out.push(Projected::Curve(edge_on(&spline).unwrap_or(spline)));
            }
            // A helix seen along its axis is its circle (mitcad#385); seen
            // otherwise it is no curve a sketch holds, and is left out.
            Curve3::Helix {
                center,
                axis,
                x_axis,
                radius,
                start,
                end,
                ..
            } => {
                let off = cross(*axis, frame.normal());
                if dot(off, off).sqrt() <= 1e-9 {
                    let circle = Curve3::Conic {
                        center: *center,
                        normal: *axis,
                        x_axis: *x_axis,
                        major: *radius,
                        minor: *radius,
                        start: *start,
                        end: *end,
                        closed: end - start >= std::f64::consts::TAU - 1e-12,
                    };
                    out.extend(project(&[circle], frame));
                }
            }
        }
    }
    out
}

/// A projected spline whose control points lie on one line (within 1e-9
/// of its size): the line between the curve's extreme points along it.
fn edge_on(spline: &Curve2) -> Option<Curve2> {
    let Curve2::Nurbs(n) = spline else {
        return None;
    };
    let first = *n.control.first()?;
    let far = n
        .control
        .iter()
        .copied()
        .max_by(|a, b| dist(*a, first).total_cmp(&dist(*b, first)))?;
    let size = dist(far, first);
    if size <= 1e-12 {
        return None;
    }
    let u = scale(sub(far, first), 1.0 / size);
    let off = |p: P2| super::geometry::cross(sub(p, first), u).abs();
    // (Plus the floating-point allowance of poles far from the origin,
    // mitcad#3422.)
    if n.control
        .iter()
        .any(|p| off(*p) > 1e-9 * size + FLOAT * norm(first))
    {
        return None;
    }
    // The extreme parameters along the line: sampled, then narrowed.
    let along = |t: f64| dot2(sub(spline.point(t), first), u);
    let (t0, t1) = spline.domain();
    let ts = spline.sample_params(t0, t1);
    let step = (t1 - t0) / (ts.len().max(2) - 1) as f64;
    let extreme = |sign: f64| {
        let best = ts
            .iter()
            .copied()
            .max_by(|a, b| (sign * along(*a)).total_cmp(&(sign * along(*b))))
            .unwrap_or(t0);
        let (mut lo, mut hi) = ((best - step).max(t0), (best + step).min(t1));
        for _ in 0..100 {
            let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if sign * along(a) >= sign * along(b) {
                hi = b;
            } else {
                lo = a;
            }
        }
        let t = (lo + hi) / 2.0;
        // (An end is exact where it is the extreme.)
        [t0, t1, t]
            .into_iter()
            .max_by(|a, b| (sign * along(*a)).total_cmp(&(sign * along(*b))))
            .unwrap_or(t)
    };
    let (a, b) = (spline.point(extreme(-1.0)), spline.point(extreme(1.0)));
    (dist(a, b) > 1e-12).then_some(Curve2::Line { a, b })
}

/// Entities for projected primitives: fixed reference geometry, with
/// coinciding ends sharing a point. `next` gives fresh ids. Ends coincide
/// within 1e-9 of the size of the largest curve, plus the floating-point
/// allowance ([`FLOAT`]) of geometry far from the sketch's origin, where
/// the ends of curves that meet differ by more than that (mitcad#3422).
pub fn entities(projected: &[Projected], next: &mut dyn FnMut() -> EntityUid) -> Vec<Entity> {
    let mut out: Vec<Entity> = Vec::new();
    let mut points: Vec<(P2, EntityUid)> = Vec::new();
    let mut size = 1.0_f64;
    let mut far = 0.0_f64;
    for p in projected {
        match p {
            Projected::Curve(c) => {
                let (lo, hi) = c.bounds();
                size = size.max(dist(lo, hi));
                far = far.max(norm(lo)).max(norm(hi));
            }
            Projected::Point(at) => far = far.max(norm(*at)),
        }
    }
    let tol = 1e-9 * size + FLOAT * far;
    // Points are made through `point`, curve ids through `next`.
    let ids = std::cell::RefCell::new(next);
    let mut point = |out: &mut Vec<Entity>, at: P2, shared: bool| -> EntityUid {
        if shared && let Some((_, id)) = points.iter().find(|(p, _)| dist(*p, at) <= tol) {
            return *id;
        }
        let id = (ids.borrow_mut())();
        let mut e = Entity::point(id, at);
        e.fixed = true;
        e.reference = true;
        out.push(e);
        if shared {
            points.push((at, id));
        }
        id
    };
    for p in projected {
        let curve = match p {
            Projected::Point(at) => {
                point(&mut out, *at, true);
                continue;
            }
            Projected::Curve(c) => c,
        };
        let id = (ids.borrow_mut())();
        let kind = match curve {
            Curve2::Line { a, b } => EntityKind::Line {
                start: point(&mut out, *a, true),
                end: point(&mut out, *b, true),
                centerline: false,
            },
            Curve2::Circle { center, radius, .. } => EntityKind::Circle {
                center: point(&mut out, *center, false),
                radius: *radius,
                start: 0.0,
            },
            Curve2::Arc { center, .. } => {
                let (s, e) = curve.ends().expect("an arc has ends");
                EntityKind::Arc {
                    center: point(&mut out, *center, false),
                    start: point(&mut out, s, true),
                    end: point(&mut out, e, true),
                }
            }
            Curve2::Ellipse {
                center,
                major,
                minor,
                rotation,
            } => EntityKind::Ellipse {
                center: point(&mut out, *center, false),
                major: point(
                    &mut out,
                    add(*center, scale([rotation.cos(), rotation.sin()], *major)),
                    false,
                ),
                minor_radius: *minor,
            },
            Curve2::EllipticalArc {
                center,
                major,
                minor,
                rotation,
                ..
            } => {
                let (s, e) = curve.ends().expect("an arc has ends");
                EntityKind::EllipticalArc {
                    center: point(&mut out, *center, false),
                    major: point(
                        &mut out,
                        add(*center, scale([rotation.cos(), rotation.sin()], *major)),
                        false,
                    ),
                    minor_radius: *minor,
                    start: point(&mut out, s, true),
                    end: point(&mut out, e, true),
                }
            }
            Curve2::Nurbs(n) => {
                let last = n.control.len() - 1;
                let control = n
                    .control
                    .iter()
                    .enumerate()
                    .map(|(i, c)| point(&mut out, *c, i == 0 || i == last))
                    .collect();
                EntityKind::Spline {
                    degree: n.degree as u32,
                    control,
                    weights: n.weights.clone(),
                    knots: n.knots.clone(),
                }
            }
        };
        let mut e = Entity::new(id, kind);
        e.fixed = true;
        e.reference = true;
        out.push(e);
    }
    out
}

/// The ids a new projection's entities take until [`join_existing`] has
/// decided which of them are added ([`renumber`] gives them their own):
/// above any a sketch gives out, so that renumbering never meets an id in
/// use.
pub const FRESH: u32 = 1 << 30;

/// A new projection's entities joined to the projected geometry already in
/// the sketch ([`join_existing`]).
#[derive(Debug, Default)]
pub struct Joined {
    /// The entities to add, with the ids [`entities`] gave them.
    pub entities: Vec<Entity>,
    /// The new curves left out as the same as one in the sketch, with that
    /// curve: (left out, in the sketch).
    pub same: Vec<(EntityUid, EntityUid)>,
    /// The sketch's entities the projection uses instead of new ones
    /// (mitcad#3836): the curves it left out as the same, and the points
    /// its new curves end on or its new points joined. What takes back
    /// another projection keeps them, so that this one stays whole.
    pub reused: BTreeSet<EntityUid>,
}

/// The entities of the sketch a new projection may join
/// ([`join_existing`]): for a linked one (`linked` with its body and link)
/// those of the linked projections of the same body and link, with the
/// points their curves end on; for an unlinked one the projected entities
/// in no projection. A static curve never shares a point a linked one
/// moves, and a linked one only points that follow the same body. A linked
/// projection of another sketch's geometry (`sketch`, mitcad#904) joins
/// only those of the same sketch, one of model geometry only those of
/// model geometry.
pub fn joinable(
    def: &SketchDef,
    linked: Option<(Option<BodyUid>, Option<&crate::occurrence::OccurrenceLink>)>,
    sketch: Option<crate::ids::FeatureUid>,
) -> BTreeSet<EntityUid> {
    let in_any: BTreeSet<EntityUid> = def
        .projections
        .iter()
        .flat_map(|p| p.entities.iter().map(|r| r.uid()))
        .collect();
    let mut out: BTreeSet<EntityUid> = match linked {
        Some((body, link)) => def
            .projections
            .iter()
            .filter(|p| {
                p.body == body
                    && p.link.as_ref() == link
                    && p.source.sketch().map(|e| e.sketch) == sketch
            })
            .flat_map(|p| p.entities.iter().map(|r| r.uid()))
            .collect(),
        None => def
            .entities
            .iter()
            .filter(|e| e.reference && e.fixed && e.axis.is_none() && !in_any.contains(&e.id))
            .map(|e| e.id)
            .collect(),
    };
    // The points their curves use (a clean-up may have put a curve's end on
    // another projection's point).
    let points: Vec<EntityUid> = def
        .entities
        .iter()
        .filter(|e| out.contains(&e.id))
        .flat_map(|e| e.kind.points())
        .filter(|p| linked.is_some() || !in_any.contains(p))
        .collect();
    out.extend(points);
    out
}

/// A new projection's entities (`fresh`, made by [`entities`] with ids
/// above [`FRESH`]) joined to the sketch's projected geometry (mitcad#741):
///
/// 1. Ends and loose points of its own closer than the tolerance share a
///    point (a model's edges meet within its tolerance).
/// 2. A curve the same as one of `joinable` (the same edge projected
///    again, a face projected after one of its edges) is left out, and the
///    new curves that end on it end on that curve's points.
/// 3. An end or a loose point where an end or a loose point of `joinable`
///    is, is that point.
///
/// A join that would make three curves of the outline's kind end at one
/// point is not made (a face beside a face projected before keeps its own
/// line on the edge they share, so that each outline stays a chain for
/// Chain Selection). The curves left out in step 2 are weighed together,
/// so that an outline projected again is left out whole (mitcad#3422).
/// For a linked projection (`linked`), whose points
/// another projection may move elsewhere when the model changes, a point
/// of an arc is never shared with another projection: a line takes either
/// place and stays a line, an arc would no longer fit its centre. Centres
/// and inner control points stay the curve's own. The tolerance is half of
/// what following the projection allows ([`SAME`] of the size of its
/// geometry wherever it lies, [`tolerance`], mitcad#3422), so that a
/// joined point never tears it.
///
/// The outline's kind is that of the new curves (mitcad#2786): projected
/// as construction geometry, they are left out only for a construction
/// curve already there and count the construction curves at a point;
/// projected as normal geometry, the normal ones. A curve already in the
/// sketch keeps its construction flag either way.
pub fn join_existing(
    def: &SketchDef,
    joinable: &BTreeSet<EntityUid>,
    fresh: Vec<Entity>,
    linked: bool,
) -> Joined {
    let index = super::EntityIndex::new(&def.entities);
    let fresh_points: BTreeMap<EntityUid, P2> = fresh
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    let tol = 0.5 * tolerance(SAME, fresh_points.values().copied());
    let ends_of = |e: &Entity| -> Vec<EntityUid> {
        e.kind.ends().map(|(s, t)| vec![s, t]).unwrap_or_default()
    };
    let bound = |e: &Entity| {
        matches!(
            e.kind,
            EntityKind::Arc { .. } | EntityKind::EllipticalArc { .. }
        )
    };
    let fresh_used: BTreeSet<EntityUid> = fresh.iter().flat_map(|e| e.kind.points()).collect();
    let fresh_ends: BTreeSet<EntityUid> = fresh.iter().flat_map(ends_of).collect();
    let fresh_bound: BTreeSet<EntityUid> = fresh
        .iter()
        .filter(|e| bound(e))
        .flat_map(|e| e.kind.points())
        .collect();
    let old_used: BTreeSet<EntityUid> = def.entities.iter().flat_map(|e| e.kind.points()).collect();
    let old_bound: BTreeSet<EntityUid> = def
        .entities
        .iter()
        .filter(|e| bound(e))
        .flat_map(|e| e.kind.points())
        .collect();
    let old_ends: BTreeSet<EntityUid> = def
        .entities
        .iter()
        .filter(|e| joinable.contains(&e.id))
        .flat_map(ends_of)
        .collect();
    // The outline's kind: construction when the new curves are.
    let construction = fresh.iter().any(|e| !e.is_point() && e.construction);
    // How many of the sketch's curves of the outline's kind end at a point.
    let old_degree = |p: EntityUid| {
        def.entities
            .iter()
            .filter(|e| !e.is_point() && e.construction == construction && ends_of(e).contains(&p))
            .count()
    };
    // Whether a new point may be the sketch's point `old`.
    let shareable = |new: EntityUid, old: EntityUid| {
        !linked || !(fresh_bound.contains(&new) || old_bound.contains(&old))
    };
    // The other end of each new curve: never the same point.
    let mut partners: BTreeMap<EntityUid, Vec<EntityUid>> = BTreeMap::new();
    for e in &fresh {
        if let Some((s, t)) = e.kind.ends() {
            partners.entry(s).or_default().push(t);
            partners.entry(t).or_default().push(s);
        }
    }
    let joins = |e: &Entity| fresh_ends.contains(&e.id) || !fresh_used.contains(&e.id);
    // 1. Its own ends that meet.
    let mut map: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
    let mut anchors: Vec<(EntityUid, P2)> = Vec::new();
    for e in &fresh {
        let EntityKind::Point { at } = e.kind else {
            continue;
        };
        if !joins(e) {
            continue;
        }
        let others = partners.get(&e.id).cloned().unwrap_or_default();
        let found = anchors
            .iter()
            .find(|(id, p)| {
                dist(*p, at) <= tol
                    && !others
                        .iter()
                        .any(|q| q == id || map.get(q).is_some_and(|m| m == id))
            })
            .map(|(id, _)| *id);
        match found {
            Some(id) => {
                map.insert(e.id, id);
            }
            None => anchors.push((e.id, at)),
        }
    }
    // The new curves (not left out) that end at a point, as joined so far.
    let ending =
        |p: EntityUid, map: &BTreeMap<EntityUid, EntityUid>, dropped: &BTreeSet<EntityUid>| {
            let target = resolve(map, p);
            fresh
                .iter()
                .filter(|c| {
                    !c.is_point()
                        && !dropped.contains(&c.id)
                        && ends_of(c).iter().any(|q| resolve(map, *q) == target)
                })
                .collect::<Vec<&Entity>>()
        };
    // 2. Curves the same as one in the sketch.
    let fresh_at = |id: EntityUid| fresh_points.get(&id).copied();
    let old_at = |id: EntityUid| index.point(id);
    let mut out = Joined::default();
    // Each new curve with its twin in the sketch and the points it would
    // end on there.
    type Pairs = Vec<(EntityUid, EntityUid)>;
    let mut twins: Vec<(EntityUid, EntityUid, Pairs)> = Vec::new();
    for e in fresh.iter().filter(|e| !e.is_point()) {
        let twin = def
            .entities
            .iter()
            .filter(|x| !x.is_point() && x.construction == construction && joinable.contains(&x.id))
            .filter_map(|x| {
                unlikeness(&e.kind, &fresh_at, &x.kind, &old_at).map(|(c, back)| (x, c, back))
            })
            .filter(|(_, c, _)| *c <= 2.0 * tol)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((x, _, back)) = twin else {
            continue;
        };
        let (fp, xp) = (e.kind.points(), x.kind.points());
        let n = fp.len();
        let pairs: Vec<(EntityUid, EntityUid)> = fp
            .iter()
            .enumerate()
            .map(|(k, p)| (*p, if back { xp[n - 1 - k] } else { xp[k] }))
            .collect();
        twins.push((e.id, x.id, pairs));
    }
    // The twins left out together: each where the other new curves (those
    // not left out with it) would end on the sketch's points instead
    // without three of the outline's kind at one. A whole outline projected
    // again goes as one (mitcad#3422: one curve at a time, each counted its
    // neighbours, twins too, and none went); a twin that does not fit stays,
    // and the others are weighed again without it.
    let mut going: BTreeSet<EntityUid> = twins.iter().map(|t| t.0).collect();
    loop {
        let stays = twins.iter().find(|(id, _, pairs)| {
            going.contains(id)
                && !pairs.iter().all(|(p, o)| {
                    let on = ending(*p, &map, &going);
                    on.is_empty()
                        || (old_degree(*o) + on.len() <= 2
                            && (!linked
                                || (!old_bound.contains(o) && !on.iter().any(|c| bound(c)))))
                })
        });
        match stays {
            Some((id, _, _)) => {
                going.remove(id);
            }
            None => break,
        }
    }
    let mut dropped: BTreeSet<EntityUid> = BTreeSet::new();
    for (id, kept, pairs) in twins {
        if !going.contains(&id) {
            continue;
        }
        for (p, o) in pairs {
            map.insert(p, o);
        }
        dropped.insert(id);
        out.same.push((id, kept));
    }
    // 3. Ends and loose points on the sketch's.
    let old_anchors: Vec<(EntityUid, P2)> = def
        .entities
        .iter()
        .filter(|e| {
            joinable.contains(&e.id) && (old_ends.contains(&e.id) || !old_used.contains(&e.id))
        })
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    for e in &fresh {
        let EntityKind::Point { at } = e.kind else {
            continue;
        };
        if !joins(e) || map.contains_key(&e.id) {
            continue;
        }
        let degree = ending(e.id, &map, &dropped).len();
        let others = partners.get(&e.id).cloned().unwrap_or_default();
        let found = old_anchors
            .iter()
            .find(|(id, p)| {
                dist(*p, at) <= tol
                    && shareable(e.id, *id)
                    && old_degree(*id) + degree <= 2
                    && !others.iter().any(|q| resolve(&map, *q) == *id)
            })
            .map(|(id, _)| *id);
        if let Some(id) = found {
            map.insert(e.id, id);
        }
    }
    for mut e in fresh {
        if dropped.contains(&e.id) || map.contains_key(&e.id) {
            continue;
        }
        for p in e.kind.points() {
            let to = resolve(&map, p);
            if to != p {
                e.kind.replace_point(p, to);
            }
        }
        out.entities.push(e);
    }
    // Points only left-out curves used.
    let used: BTreeSet<EntityUid> = out.entities.iter().flat_map(|e| e.kind.points()).collect();
    out.entities
        .retain(|e| !e.is_point() || used.contains(&e.id) || !fresh_used.contains(&e.id));
    // The sketch's own entities it uses (mitcad#3836): the curves kept in
    // place of new ones, and the points the new ones were joined to.
    let old = |id: &EntityUid| index.get(*id).is_some();
    out.reused = out.same.iter().map(|(_, kept)| *kept).collect();
    out.reused
        .extend(map.keys().map(|p| resolve(&map, *p)).filter(old));
    out.reused.extend(used.iter().copied().filter(old));
    out
}

/// A point joined to a point that joined another in turn: the last one.
fn resolve(map: &BTreeMap<EntityUid, EntityUid>, id: EntityUid) -> EntityUid {
    let mut id = id;
    while let Some(next) = map.get(&id) {
        id = *next;
    }
    id
}

/// Gives entities [`join_existing`] kept (with ids above [`FRESH`]) the
/// ids `ids`, in the order their ids were given out, so that they are
/// numbered as [`entities`] numbers them.
pub fn renumber(entities: &mut [Entity], ids: &[EntityUid]) {
    let mut order: Vec<EntityUid> = entities.iter().map(|e| e.id).collect();
    order.sort_unstable();
    let map: BTreeMap<EntityUid, EntityUid> = order.into_iter().zip(ids.iter().copied()).collect();
    for e in entities.iter_mut() {
        if let Some(id) = map.get(&e.id) {
            e.id = *id;
        }
        for p in e.kind.points() {
            if let Some(to) = map.get(&p) {
                e.kind.replace_point(p, *to);
            }
        }
    }
}

/// The kind of each entity, to tell whether new geometry fits old ids.
fn shape_of(entities: &[Entity]) -> Vec<(&'static str, Vec<usize>)> {
    let position: BTreeMap<EntityUid, usize> = entities
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id, i))
        .collect();
    entities
        .iter()
        .map(|e| {
            (
                e.kind.type_name(),
                e.kind
                    .points()
                    .iter()
                    .map(|p| position.get(p).copied().unwrap_or(usize::MAX))
                    .collect(),
            )
        })
        .collect()
}

/// The curves one linked projection follows (mitcad#736): its source and
/// the faces its curve continues into, or none for curves that come in
/// unlinked (a section's pieces on faces without names). A curve or point
/// of another sketch is a source of its own (mitcad#904).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceCurves {
    pub source: Option<super::ProjectionSource>,
    pub chain: Vec<TopoName>,
    pub curves: Vec<Curve3>,
    /// The curves are a face's outline (mitcad#1265, [`Projection::outline`]).
    pub outline: bool,
}

/// A whole body's section (Intersect of a body, mitcad#736) as the
/// sections of its faces: the pieces on one face are one projection of
/// that face's section, a B-spline joined across faces one of the first
/// face's section with the others as its chain (as a face's own section
/// joins it, [`join_curves`]), and pieces on faces without names one
/// group without a source. In the order the kernel lists the pieces.
pub fn section_groups(found: Vec<crate::kernel::SectionCurve>) -> Vec<SourceCurves> {
    let mut groups: Vec<SourceCurves> = Vec::new();
    for piece in found {
        let faces: Vec<TopoName> = piece.faces.into_iter().map(TopoName::Face).collect();
        let joined = matches!(piece.curve, Curve3::BSpline { .. }) && faces.len() > 1;
        let (source, chain): (Option<super::ProjectionSource>, Vec<TopoName>) =
            match faces.split_first() {
                Some((first, rest)) if joined => (Some(first.clone().into()), rest.to_vec()),
                Some((first, _)) => (Some(first.clone().into()), Vec::new()),
                None => (None, Vec::new()),
            };
        match groups
            .iter_mut()
            .find(|g| !joined && g.chain.is_empty() && g.source == source)
        {
            Some(group) => group.curves.push(piece.curve),
            None => groups.push(SourceCurves {
                source,
                chain,
                curves: vec![piece.curve],
                outline: false,
            }),
        }
    }
    groups
}

/// How far apart (mm) the ends of two pieces of a chain may be and still
/// join ([`join_curves`]): the model's edges meet within their tolerance.
const JOIN: f64 = 1e-4;

/// A clamped, non-rational B-spline: degree, poles, knots.
type Spline = (u32, Vec<[f64; 3]>, Vec<f64>);

/// A piece as a clamped, non-rational B-spline of `degree` (a line raised
/// to it exactly); None for conics, rational and unclamped splines and
/// other degrees.
fn as_spline(curve: &Curve3, degree: u32) -> Option<Spline> {
    match curve {
        Curve3::Line { start, end } => {
            let p = degree.max(1) as usize;
            let poles = (0..=p)
                .map(|i| {
                    let t = i as f64 / p as f64;
                    std::array::from_fn(|k| start[k] + t * (end[k] - start[k]))
                })
                .collect();
            let knots = std::iter::repeat_n(0.0, p + 1)
                .chain(std::iter::repeat_n(1.0, p + 1))
                .collect();
            Some((degree.max(1), poles, knots))
        }
        Curve3::BSpline {
            degree: d,
            poles,
            weights,
            knots,
        } if *d == degree => {
            let p = degree as usize;
            let rational = weights.windows(2).any(|w| (w[0] - w[1]).abs() > 1e-12);
            let clamped = knots.len() == poles.len() + p + 1
                && knots[..=p].iter().all(|k| *k == knots[0])
                && knots[knots.len() - p - 1..]
                    .iter()
                    .all(|k| *k == knots[knots.len() - 1]);
            (!rational && clamped).then(|| (degree, poles.clone(), knots.clone()))
        }
        _ => None,
    }
}

fn reversed((degree, poles, knots): Spline) -> Spline {
    let (first, last) = (knots[0], knots[knots.len() - 1]);
    (
        degree,
        poles.into_iter().rev().collect(),
        knots.iter().rev().map(|k| first + last - k).collect(),
    )
}

/// Curves joined end to end into one B-spline, exactly (continuous in
/// position where they meet; mitcad#389), in the order given, each turned
/// to start where the one before ends. Lines join B-splines of the degree
/// of the first B-spline; None when the pieces do not meet within
/// [`JOIN`], or one is a conic, rational or unclamped, or of another
/// degree. One curve is itself.
pub fn join_curves(curves: &[Curve3]) -> Option<Curve3> {
    if curves.len() == 1 {
        return Some(curves[0].clone());
    }
    let degree = curves
        .iter()
        .find_map(|c| match c {
            Curve3::BSpline { degree, .. } => Some(*degree),
            _ => None,
        })
        .unwrap_or(1);
    let pieces: Vec<Spline> = curves
        .iter()
        .map(|c| as_spline(c, degree))
        .collect::<Option<_>>()?;
    let ends = |s: &Spline| (s.1[0], s.1[s.1.len() - 1]);
    // The first piece runs towards the second.
    let mut joined = pieces[0].clone();
    let (a0, a1) = ends(&joined);
    let (b0, b1) = ends(&pieces[1]);
    if distance(a1, b0).min(distance(a1, b1)) > distance(a0, b0).min(distance(a0, b1)) {
        joined = reversed(joined);
    }
    let p = degree as usize;
    for piece in &pieces[1..] {
        let end = joined.1[joined.1.len() - 1];
        let (s0, s1) = ends(piece);
        let piece = if distance(end, s0) <= distance(end, s1) {
            piece.clone()
        } else {
            reversed(piece.clone())
        };
        if distance(end, piece.1[0]) > JOIN {
            return None;
        }
        let at = joined.2[joined.2.len() - 1];
        let shift = at - piece.2[0];
        // The joint is a knot of multiplicity p: drop one of the
        // joined end knots (p + 1 each) from each side.
        let mut knots: Vec<f64> = joined.2[..joined.2.len() - 1].to_vec();
        knots.extend(piece.2[p + 1..].iter().map(|k| k + shift));
        let mut poles = joined.1.clone();
        poles.extend_from_slice(&piece.1[1..]);
        joined = (degree, poles, knots);
    }
    Some(Curve3::BSpline {
        degree,
        poles: joined.1,
        weights: Vec::new(),
        knots: joined.2,
    })
}

/// The part of `curve` between the fractions `part[0] < part[1]` of its
/// parameter range (0 its start, 1 its end; [`Projection::part`],
/// mitcad#2921), of the same kind: a line between its two points, a
/// conic's or helix's arc between its two angles, a B-spline's piece as a
/// clamped B-spline with the same points at the same parameters. A line's
/// and a conic's part may reach past the curve's ends (fractions below 0
/// or above 1), along the same line, circle or ellipse, a conic's by at
/// most one turn in all (an outline's corner where the replay's edge ends
/// a fraction of a micrometre short of its neighbour, mitcad#2921). None
/// for a point, for fractions not in order, for a helix's or a
/// B-spline's outside 0 to 1, and for a B-spline's piece empty once its
/// ends snap to its knots (mitcad#3402).
pub fn curve_part(curve: &Curve3, part: [f64; 2]) -> Option<Curve3> {
    let [a, b] = part;
    if !a.is_finite() || !b.is_finite() || a >= b {
        return None;
    }
    let within = (0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b);
    if !within && !matches!(curve, Curve3::Line { .. } | Curve3::Conic { .. }) {
        return None;
    }
    let lerp = |lo: f64, hi: f64, f: f64| lo + (hi - lo) * f;
    Some(match curve {
        Curve3::Point(_) => return None,
        Curve3::Line { start, end } => {
            let at = |f: f64| std::array::from_fn(|k| lerp(start[k], end[k], f));
            Curve3::Line {
                start: at(a),
                end: at(b),
            }
        }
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
            // At most one turn.
            if (hi - lo) * (b - a) > std::f64::consts::TAU * (1.0 + 1e-12) {
                return None;
            }
            Curve3::Conic {
                center: *center,
                normal: *normal,
                x_axis: *x_axis,
                major: *major,
                minor: *minor,
                start: lerp(lo, hi, a),
                end: lerp(lo, hi, b),
                closed: false,
            }
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => Curve3::Helix {
            center: *center,
            axis: *axis,
            x_axis: *x_axis,
            radius: *radius,
            pitch: *pitch,
            start: lerp(*start, *end, a),
            end: lerp(*start, *end, b),
        },
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let p = *degree as usize;
            if p == 0 || knots.len() != poles.len() + p + 1 {
                return None;
            }
            let (lo, hi) = (knots[p], knots[poles.len()]);
            let (t0, t1) = (lerp(lo, hi, a), lerp(lo, hi, b));
            // Knot insertion works on each coordinate alone (the weights
            // are the same for all): the piece of (x, y) and of (z, 0).
            let plane = |pick: &dyn Fn(&[f64; 3]) -> P2| super::geometry::Nurbs {
                degree: p,
                control: poles.iter().map(pick).collect(),
                weights: weights.clone(),
                knots: knots.clone(),
            };
            // None for a piece empty once its ends snap to the knots
            // (mitcad#3402).
            let xy = plane(&|q| [q[0], q[1]]).piece(t0, t1)?;
            let z = plane(&|q| [q[2], 0.0]).piece(t0, t1)?;
            if xy.control.len() != z.control.len() {
                return None;
            }
            Curve3::BSpline {
                degree: *degree,
                poles: xy
                    .control
                    .iter()
                    .zip(&z.control)
                    .map(|(q, r)| [q[0], q[1], r[0]])
                    .collect(),
                weights: xy.weights,
                knots: xy.knots,
            }
        }
    })
}

/// A plane moved by a rigid transform.
pub fn section_plane(t: &Transform, plane: &DatumPlane) -> DatumPlane {
    DatumPlane {
        origin: t.apply_point(plane.origin),
        x_axis: t.apply_vector(plane.x_axis),
        y_axis: t.apply_vector(plane.y_axis),
    }
}

/// A model curve moved by a rigid transform.
pub fn transform_curve(t: &Transform, curve: &Curve3) -> Curve3 {
    match curve {
        Curve3::Point(p) => Curve3::Point(t.apply_point(*p)),
        Curve3::Line { start, end } => Curve3::Line {
            start: t.apply_point(*start),
            end: t.apply_point(*end),
        },
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => Curve3::Conic {
            center: t.apply_point(*center),
            normal: t.apply_vector(*normal),
            x_axis: t.apply_vector(*x_axis),
            major: *major,
            minor: *minor,
            start: *start,
            end: *end,
            closed: *closed,
        },
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => Curve3::BSpline {
            degree: *degree,
            poles: poles.iter().map(|p| t.apply_point(*p)).collect(),
            weights: weights.clone(),
            knots: knots.clone(),
        },
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => Curve3::Helix {
            center: t.apply_point(*center),
            axis: t.apply_vector(*axis),
            x_axis: t.apply_vector(*x_axis),
            radius: *radius,
            pitch: *pitch,
            start: *start,
            end: *end,
        },
    }
}

/// How far from a plane (mm) a point of a curve may be and still lie on
/// it, for [`plane_crossings`].
const ON_PLANE: f64 = 1e-7;

/// Where a model curve crosses the plane through `origin` with the unit
/// `normal` (mitcad#998: the section of another sketch's curve, as
/// `Kernel::section_points` gives an edge's): a point where it passes
/// through or touches the plane, in the curve's order; a curve lying in
/// the plane gives its ends (none for a closed one); a point on the plane
/// itself. Lines and conics exactly; splines and helices by their sign
/// changes refined by bisection (a touch between samples is missed).
pub fn plane_crossings(curve: &Curve3, origin: [f64; 3], normal: [f64; 3]) -> Vec<[f64; 3]> {
    let side = |p: [f64; 3]| dot(mitcad_vec3::sub(p, origin), normal);
    let on = |d: f64| d.abs() <= ON_PLANE;
    let mut out: Vec<[f64; 3]> = Vec::new();
    match curve {
        Curve3::Point(p) => {
            if on(side(*p)) {
                out.push(*p);
            }
        }
        Curve3::Line { start, end } => {
            let (a, b) = (side(*start), side(*end));
            if on(a) {
                out.push(*start);
            }
            if !on(a) && !on(b) && (a < 0.0) != (b < 0.0) {
                out.push(mitcad_vec3::add_scaled(
                    *start,
                    mitcad_vec3::sub(*end, *start),
                    a / (a - b),
                ));
            }
            if on(b) {
                out.push(*end);
            }
        }
        Curve3::Conic {
            center,
            normal: axis,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            // side(t) = c + p cos t + q sin t = c + r cos(t − φ).
            let y_axis = cross(*axis, *x_axis);
            let c = side(*center);
            let p = major * dot(*x_axis, normal);
            let q = minor * dot(y_axis, normal);
            let r = p.hypot(q);
            let at = |t: f64| {
                mitcad_model_base::curves::conic_point(*center, *axis, *x_axis, (*major, *minor), t)
            };
            let tau = std::f64::consts::TAU;
            if r <= ON_PLANE {
                // Parallel to the plane: lying in it, its ends.
                if on(c) && !closed {
                    out.push(at(*start));
                    out.push(at(*end));
                }
            } else if c.abs() <= r + ON_PLANE {
                let phi = q.atan2(p);
                let a = (-c / r).clamp(-1.0, 1.0).acos();
                let mut ts: Vec<f64> = Vec::new();
                for t in [phi + a, phi - a] {
                    // Its parameter from the start, within one turn.
                    let from = (t - start).rem_euclid(tau);
                    // At the start, from below.
                    let from = if tau - from <= 1e-9 { 0.0 } else { from };
                    if *closed || from <= end - start + 1e-9 {
                        ts.push(start + from);
                    }
                }
                ts.sort_by(f64::total_cmp);
                out.extend(ts.into_iter().map(at));
            }
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let d = *degree as usize;
            if poles.len() <= d || knots.len() != poles.len() + d + 1 {
                return Vec::new();
            }
            let at = |t: f64| mitcad_model_base::curves::bspline_point(d, poles, weights, knots, t);
            // Samples: each knot span cut in 16.
            let (t0, t1) = (knots[d], knots[poles.len()]);
            let mut ts: Vec<f64> = Vec::new();
            for w in knots[d..=poles.len()].windows(2) {
                if w[1] > w[0] {
                    ts.extend((0..16).map(|k| w[0] + (w[1] - w[0]) * f64::from(k) / 16.0));
                }
            }
            ts.push(t1);
            if t1 > t0 {
                out = sampled_crossings(&ts, &at, &side);
            }
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => {
            let at = |t: f64| {
                mitcad_model_base::curves::helix_point(
                    *center,
                    *axis,
                    *x_axis,
                    (*radius, *pitch),
                    t,
                )
            };
            // Samples: 64 a turn.
            let steps = (((end - start) / std::f64::consts::TAU) * 64.0)
                .ceil()
                .max(1.0);
            let n = steps.min(1e6) as usize;
            let ts: Vec<f64> = (0..=n)
                .map(|k| start + (end - start) * k as f64 / n as f64)
                .collect();
            out = sampled_crossings(&ts, &at, &side);
        }
    }
    // A crossing at a point found twice (a tangent, an end) once.
    let mut kept: Vec<[f64; 3]> = Vec::new();
    for p in out {
        if !kept.iter().any(|k| distance(*k, p) <= ON_PLANE) {
            kept.push(p);
        }
    }
    kept
}

/// The crossings of a curve with a plane from samples of its parameter
/// (`ts`, rising): samples on the plane, and a point found by bisection
/// between two samples on either side of it. A curve whose samples all lie
/// on the plane gives its ends.
fn sampled_crossings(
    ts: &[f64],
    at: &dyn Fn(f64) -> [f64; 3],
    side: &dyn Fn([f64; 3]) -> f64,
) -> Vec<[f64; 3]> {
    let values: Vec<f64> = ts.iter().map(|t| side(at(*t))).collect();
    let on = |d: f64| d.abs() <= ON_PLANE;
    if values.iter().all(|d| on(*d)) {
        return match (ts.first(), ts.last()) {
            (Some(a), Some(b)) => vec![at(*a), at(*b)],
            _ => Vec::new(),
        };
    }
    let mut out = Vec::new();
    for (i, t) in ts.iter().enumerate() {
        if on(values[i]) {
            out.push(at(*t));
            continue;
        }
        let Some(&next) = values.get(i + 1) else {
            continue;
        };
        if on(next) || (values[i] < 0.0) == (next < 0.0) {
            continue;
        }
        let (mut lo, mut hi) = (*t, ts[i + 1]);
        let low_side = values[i] < 0.0;
        for _ in 0..100 {
            let mid = 0.5 * (lo + hi);
            if (side(at(mid)) < 0.0) == low_side {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        out.push(at(0.5 * (lo + hi)));
    }
    out
}

/// How a linked projection followed its source at an evaluation, when
/// anything of it did not (mitcad#232).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProjectionFollow {
    /// The projection's index in the definition's `projections`.
    pub projection: usize,
    /// Its curves and loose points that found nothing like them in the
    /// source: they keep their last geometry.
    pub unfollowed: Vec<EntityUid>,
    /// The source's curves and points no entity of the projection follows
    /// (a projection of some of a face's edges, an edge the face gained).
    pub unmatched: usize,
    /// The source has no curves (it is gone): everything kept.
    pub lost: bool,
    /// Its curves no longer match the source's (mitcad#249): following by
    /// geometry would tear its arcs from the curves they share points with,
    /// or a projection that follows by position finds the source's curves
    /// changed in kind, order or joints. Everything kept.
    pub kept: bool,
    /// Its curves that, where they are now, match none of the source's
    /// current curves (all of them for a lost source): stale curves Clean
    /// Up Stale Projections tidies (mitcad#252).
    pub stale: Vec<EntityUid>,
    /// The source's curves as they are now, projected onto the sketch's
    /// plane without repeats ([`distinct`]): what Project Again projects
    /// in their place (mitcad#1303). Empty for a lost source.
    pub current: Vec<Projected>,
    /// The edge it follows in its source's place, an edge on the same curve
    /// its source was merged with or split from (mitcad#1784,
    /// [`crate::successor`]); its own source's name where that finds the
    /// pieces. Everything followed; the evaluation tells it as information
    /// ([`ProjectionFollow::info`]).
    pub successor: Option<String>,
    /// For a lost source of an edge: the edges on a curve of its kind that
    /// could have taken its place, none of them alone (mitcad#1784), each
    /// with its curves projected onto the sketch's plane. Project Again
    /// takes one that is named ([`crate::edit::SketchEdit::project_again_from`]).
    pub candidates: Vec<(String, Vec<Projected>)>,
}

impl ProjectionFollow {
    /// The evaluation's warning about it; None when its entities all
    /// followed (source curves nothing follows are no warning: a
    /// projection may hold only some of its source's curves). The
    /// source's name is shown as its kind ("the projection of an edge",
    /// mitcad#1650), and the entities that do not follow as their kinds
    /// ("with a curve", "with curves and a point", mitcad#1651), each
    /// sentence whole for its translation.
    pub fn warning(&self, projection: &Projection) -> Option<String> {
        let topo = &projection.source;
        if self.lost {
            return Some(format!(
                "the projection of {topo} does not follow it: it is gone, and its entities keep \
                 their last geometry"
            ));
        }
        if self.kept {
            return Some(format!(
                "the projection of {topo} does not follow it: its curves no longer match the \
                 source's, and they keep their last geometry"
            ));
        }
        if self.unfollowed.is_empty() {
            return None;
        }
        // Its curves and its loose points, each after the word of its kind
        // and each count in a sentence of its own (mitcad#1651): a person
        // reads "with a curve", "with curves and a point", each translated
        // whole; the ids are the agents' (`warnings`, and the warning's
        // entities).
        let (points, curves): (Vec<Ref>, Vec<Ref>) = self
            .unfollowed
            .iter()
            .map(|id| entity_ref(projection, *id))
            .partition(|r| r.is_point());
        let listed = |refs: &[Ref]| {
            refs.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (curve_ids, point_ids) = (listed(&curves), listed(&points));
        Some(match (curves.len(), points.len()) {
            (1, 0) => {
                let curve = curve_ids;
                format!(
                    "the projection of {topo} does not follow it with curve {curve}: nothing like \
                     it is in it now, so it keeps its last geometry"
                )
            }
            (_, 0) => {
                let curves = curve_ids;
                format!(
                    "the projection of {topo} does not follow it with curves {curves}: nothing \
                     like them is in it now, so they keep their last geometry"
                )
            }
            (0, 1) => {
                let point = point_ids;
                format!(
                    "the projection of {topo} does not follow it with point {point}: nothing like \
                     it is in it now, so it keeps its last geometry"
                )
            }
            (0, _) => {
                let points = point_ids;
                format!(
                    "the projection of {topo} does not follow it with points {points}: nothing \
                     like them is in it now, so they keep their last geometry"
                )
            }
            (1, 1) => {
                let (curve, point) = (curve_ids, point_ids);
                format!(
                    "the projection of {topo} does not follow it with curve {curve} and point \
                     {point}: nothing like them is in it now, so they keep their last geometry"
                )
            }
            (_, 1) => {
                let (curves, point) = (curve_ids, point_ids);
                format!(
                    "the projection of {topo} does not follow it with curves {curves} and point \
                     {point}: nothing like them is in it now, so they keep their last geometry"
                )
            }
            (1, _) => {
                let (curve, points) = (curve_ids, point_ids);
                format!(
                    "the projection of {topo} does not follow it with curve {curve} and points \
                     {points}: nothing like them is in it now, so they keep their last geometry"
                )
            }
            _ => {
                let (curves, points) = (curve_ids, point_ids);
                format!(
                    "the projection of {topo} does not follow it with curves {curves} and points \
                     {points}: nothing like them is in it now, so they keep their last geometry"
                )
            }
        })
    }

    /// The evaluation's information about it when it follows an edge in
    /// its source's place (mitcad#1784): no warning, as it followed. A
    /// person reads the kinds ("the projection of an edge follows an
    /// edge"), the names are its places and the agents'.
    pub fn info(&self, projection: &Projection) -> Option<String> {
        let edge = self.successor.as_ref()?;
        let topo = &projection.source;
        Some(format!(
            "the projection of {topo} follows {edge} on the same curve, which took its place \
             when edges were merged or split"
        ))
    }
}

/// The entity `id` of the projection as it lists it (`p7`, `c9`); a curve
/// when it does not list it.
fn entity_ref(projection: &Projection, id: EntityUid) -> Ref {
    projection
        .entities
        .iter()
        .copied()
        .find(|r| r.uid() == id)
        .unwrap_or(Ref::Curve(id))
}

/// What [`follow_links`] did.
#[derive(Debug, Clone, Default)]
pub struct Followed {
    /// The definition with linked projections moved to their sources'
    /// current geometry, or None when nothing moved.
    pub def: Option<SketchDef>,
    /// The projections that did not follow all the way.
    pub reports: Vec<ProjectionFollow>,
}

/// The definition with linked projections moved to their sources' current
/// geometry (None when there are none or nothing moved), and what of them
/// could not follow. Each entity follows the fresh curve of its kind most
/// like it ([`pair`]); one that finds none keeps its last geometry.
pub fn follow_links(
    def: &SketchDef,
    frame: &SketchFrame,
    source_curves: &mut dyn FnMut(&Projection) -> Result<Vec<Curve3>, String>,
) -> Result<Followed, String> {
    follow_links_with(def, frame, &mut |projection| {
        Ok(Found {
            curves: source_curves(projection)?,
            ..Found::default()
        })
    })
}

/// What a linked projection's source gives at an evaluation
/// ([`follow_links_with`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// Its curves as they are stored; none when it is gone.
    pub curves: Vec<Curve3>,
    /// Each of `curves` as the line or circle it runs on
    /// ([`mitcad_model_base::Kernel::recognised_curves`], mitcad#7442), the
    /// others as they are; empty when all are as they are stored.
    pub recognised: Vec<Curve3>,
    /// For a source of an edge that is gone: the edges that may have taken
    /// its place (mitcad#1784), those between the faces it lay between.
    pub successors: Vec<Successor>,
}

/// Whether a curve comes into a sketch as a spline ([`project`]).
fn comes_as_spline(curve: &Curve3, frame: &SketchFrame) -> bool {
    matches!(
        project(std::slice::from_ref(curve), frame).as_slice(),
        [Projected::Curve(Curve2::Nurbs(_))]
    )
}

/// A source's curves as a projection of it takes them (mitcad#7442):
/// `stored` as the body stores them, `recognised` as the lines and circles
/// they run on ([`Found::recognised`]). A curve that would come in as a
/// spline comes in as the line or circle it runs on, any other as it is
/// stored. For the projection that has the entities `old` (their points'
/// places from `old_at`; none for a new one) each entity takes the curve
/// and the form of it, stored or recognised, that is of its kind and most
/// like it, nearest first: a spline that a version before mitcad#7442 made
/// of a circle follows the spline that is stored, so that what holds it
/// stays, and a circle the circle.
pub fn read_curves(
    stored: &[Curve3],
    recognised: &[Curve3],
    frame: &SketchFrame,
    old: &[Entity],
    old_at: &dyn Fn(EntityUid) -> Option<P2>,
) -> Vec<Curve3> {
    if recognised.len() != stored.len() {
        return stored.to_vec();
    }
    let mut read: Vec<bool> = stored
        .iter()
        .zip(recognised)
        .map(|(s, r)| s != r && comes_as_spline(s, frame))
        .collect();
    let splines = old
        .iter()
        .any(|e| matches!(e.kind, EntityKind::Spline { .. }));
    if splines && read.contains(&true) {
        // Every curve in each form it has, with its points' places.
        let made = |curve: &Curve3| -> Vec<Entity> {
            let mut id = 0;
            entities(&project(std::slice::from_ref(curve), frame), &mut || {
                id += 1;
                EntityUid(id)
            })
        };
        let olds: Vec<&Entity> = old.iter().filter(|e| !e.is_point()).collect();
        // The old entity, the curve, whether as recognised, how unlike.
        let mut candidates: Vec<(usize, usize, bool, f64)> = Vec::new();
        for (j, (s, r)) in stored.iter().zip(recognised).enumerate() {
            for (form, curve) in [(false, s), (true, r)] {
                if form && !read[j] {
                    continue;
                }
                let fresh = made(curve);
                let at = |id: EntityUid| {
                    fresh
                        .iter()
                        .find(|e| e.id == id)
                        .and_then(|e| match e.kind {
                            EntityKind::Point { at } => Some(at),
                            _ => None,
                        })
                };
                let Some(drawn) = fresh.iter().find(|e| !e.is_point()) else {
                    continue;
                };
                for (i, o) in olds.iter().enumerate() {
                    if let Some((c, _)) = unlikeness(&o.kind, old_at, &drawn.kind, &at) {
                        candidates.push((i, j, form, c));
                    }
                }
            }
        }
        candidates.sort_by(|a, b| a.3.total_cmp(&b.3));
        let (mut old_taken, mut taken) = (vec![false; olds.len()], vec![false; stored.len()]);
        for (i, j, form, _) in candidates {
            if !old_taken[i] && !taken[j] {
                old_taken[i] = true;
                taken[j] = true;
                read[j] = form;
            }
        }
    }
    stored
        .iter()
        .zip(recognised)
        .zip(read)
        .map(|((s, r), read)| if read { r.clone() } else { s.clone() })
        .collect()
}

/// [`follow_links`] where a projection whose source edge is gone follows an
/// edge on the same curve that took its place, and one whose source's name
/// finds its pieces follows the piece that holds its used points
/// ([`crate::successor`], mitcad#1784).
pub fn follow_links_with(
    def: &SketchDef,
    frame: &SketchFrame,
    source: &mut dyn FnMut(&Projection) -> Result<Found, String>,
) -> Result<Followed, String> {
    let mut out = Followed::default();
    if def.projections.is_empty() {
        return Ok(out);
    }
    let mut updated = def.clone();
    let mut changed = false;
    let index = super::EntityIndex::new(&def.entities);
    let old_at = |id: EntityUid| index.point(id);
    // Where each entity is in the list (the first of an id, as
    // `SketchDef::entity` finds it): `updated` keeps the order. Looked up
    // instead of searched for each projection's entities (mitcad#889: a
    // sketch of 5 000 projections searched its 10 000 entities 30 000
    // times).
    let at = positions(&def.entities);
    // Fresh ids above the sketch's: the old ids replace them one at a
    // time, so no old id may also be a fresh one still to replace.
    let top = def.entities.iter().map(|e| e.id.0).max().unwrap_or(0);
    for (k, projection) in def.projections.iter().enumerate() {
        let Found {
            curves,
            recognised,
            successors,
        } = source(projection)?;
        if curves.is_empty() {
            // An edge that took its place on the same curve (mitcad#1784).
            let mut candidates = Vec::new();
            if !successors.is_empty() {
                let old = linked_entities_at(def, &at, projection);
                match successor::follow(def, &old, &old_at, &successors, frame, false) {
                    successor::Outcome::Followed {
                        kinds,
                        name,
                        current,
                    } => {
                        changed |= apply_kinds(&mut updated, &at, kinds);
                        out.reports.push(ProjectionFollow {
                            projection: k,
                            successor: Some(name),
                            current,
                            ..ProjectionFollow::default()
                        });
                        continue;
                    }
                    successor::Outcome::Open(open) => candidates = open,
                }
            }
            // A lost projection keeps its last geometry.
            out.reports.push(ProjectionFollow {
                projection: k,
                lost: true,
                stale: linked_entities_at(def, &at, projection)
                    .iter()
                    .filter(|e| !e.is_point())
                    .map(|e| e.id)
                    .collect(),
                candidates,
                ..ProjectionFollow::default()
            });
            continue;
        }
        let mut counter = top;
        let mut fresh_id = || {
            counter += 1;
            EntityUid(counter)
        };
        let old: Vec<Entity> = linked_entities_at(def, &at, projection);
        // An edge stored as a spline as the circle it runs on (mitcad#7442).
        let curves = read_curves(&curves, &recognised, frame, &old, &old_at);
        if !projection.by_geometry {
            // A projection of an earlier version or an import follows as
            // there: only a source whose curves come back as they were
            // listed, of the same kinds and joined the same way, entity by
            // entity (mitcad#249).
            let fresh = entities(&project(&curves, frame), &mut fresh_id);
            if shape_of(&fresh) != shape_of(&old) {
                // Or the same curves listed in another order or from
                // another start, only moved or resized (mitcad#1303): every
                // entity pairs with a fresh one of its kind, none is left
                // over and nothing tears; then it follows by geometry.
                let current = distinct(project(&curves, frame));
                let fresh = entities(&current, &mut fresh_id);
                let pairing = pair(&old, &old_at, &fresh);
                if !pairing.kept
                    && pairing.unfollowed.is_empty()
                    && pairing.unmatched == 0
                    && kinds(&old) == kinds(&fresh)
                {
                    for (id, kind) in pairing.kinds {
                        if let Some(target) = at.get(&id).map(|&i| &mut updated.entities[i])
                            && target.kind != kind
                        {
                            target.kind = kind;
                            changed = true;
                        }
                    }
                    continue;
                }
                out.reports.push(ProjectionFollow {
                    projection: k,
                    kept: true,
                    stale: stale_curves(&updated, projection, &fresh),
                    current,
                    ..ProjectionFollow::default()
                });
                continue;
            }
            for (new, old) in fresh.iter().zip(&old) {
                if let Some(target) = at.get(&old.id).map(|&i| &mut updated.entities[i]) {
                    let mut kind = new.kind.clone();
                    // Keep the old point ids.
                    for (from, to) in new.kind.points().iter().zip(old.kind.points()) {
                        kind.replace_point(*from, to);
                    }
                    // Where a circle starts is no geometry of its source.
                    if let (
                        EntityKind::Circle { start, .. },
                        EntityKind::Circle {
                            start: old_start, ..
                        },
                    ) = (&mut kind, &old.kind)
                    {
                        *start = *old_start;
                    }
                    if target.kind != kind {
                        target.kind = kind;
                        changed = true;
                    }
                }
            }
            continue;
        }
        let current = distinct(project(&curves, frame));
        let fresh = entities(&current, &mut fresh_id);
        let pairing = pair(&old, &old_at, &fresh);
        // An edge its name now finds in pieces on one curve, or whose curve
        // came back of the other round kind (an arc that became a whole
        // circle): the piece that holds its used points (mitcad#1784).
        let whole = !pairing.kept && pairing.unfollowed.is_empty() && pairing.unmatched == 0;
        if !whole && one_edge(projection) {
            let pieces = Successor {
                name: projection.source.to_string(),
                curves: curves.clone(),
            };
            if let successor::Outcome::Followed {
                kinds,
                name,
                current,
            } = successor::follow(
                def,
                &old,
                &old_at,
                std::slice::from_ref(&pieces),
                frame,
                true,
            ) {
                changed |= apply_kinds(&mut updated, &at, kinds);
                out.reports.push(ProjectionFollow {
                    projection: k,
                    successor: Some(name),
                    current,
                    ..ProjectionFollow::default()
                });
                continue;
            }
        }
        if pairing.kept {
            // A pairing that tears the projection's joints moves nothing
            // (mitcad#249).
            out.reports.push(ProjectionFollow {
                projection: k,
                kept: true,
                stale: stale_curves(&updated, projection, &fresh),
                current,
                ..ProjectionFollow::default()
            });
            continue;
        }
        for (id, kind) in pairing.kinds {
            if let Some(target) = at.get(&id).map(|&i| &mut updated.entities[i])
                && target.kind != kind
            {
                target.kind = kind;
                changed = true;
            }
        }
        if !pairing.unfollowed.is_empty() || pairing.unmatched > 0 {
            // Where its entities are now: those that followed match.
            let stale = if pairing.unfollowed.is_empty() {
                Vec::new()
            } else {
                stale_curves(&updated, projection, &fresh)
            };
            out.reports.push(ProjectionFollow {
                projection: k,
                unfollowed: pairing.unfollowed,
                unmatched: pairing.unmatched,
                stale,
                current,
                ..ProjectionFollow::default()
            });
        }
    }
    out.def = changed.then_some(updated);
    Ok(out)
}

/// Sets the entities `kinds` names in `updated` (where `at` has them) to
/// their kinds; true when any changed.
fn apply_kinds(
    updated: &mut SketchDef,
    at: &HashMap<EntityUid, usize>,
    kinds: Vec<(EntityUid, EntityKind)>,
) -> bool {
    let mut changed = false;
    for (id, kind) in kinds {
        if let Some(target) = at.get(&id).map(|&i| &mut updated.entities[i])
            && target.kind != kind
        {
            target.kind = kind;
            changed = true;
        }
    }
    changed
}

/// Whether a projection is of one edge's curve, the curve projected
/// (mitcad#1784): no section, no chain, no outline, not a part of it
/// (mitcad#2921).
fn one_edge(projection: &Projection) -> bool {
    matches!(projection.source.topo(), Some(TopoName::Edge(_)))
        && !projection.section
        && !projection.outline
        && projection.chain.is_empty()
        && projection.part.is_none()
}

/// How far apart, relative to the size of the geometry, two curves or
/// points may be and still be the same.
pub(crate) const SAME: f64 = 1e-7;

/// How far apart, relative to the size of the geometry, a projected curve
/// and a curve of its source may be and still match: looser than [`SAME`],
/// as an imported projection's numbers come from the file.
const MATCH: f64 = 1e-6;

/// The floating-point allowance of coordinates far from the sketch's
/// origin, relative to their distance from it: many times what rounding
/// leaves of a number that size, and far below any size a design draws
/// (2 µm at 200 km).
pub(crate) const FLOAT: f64 = 1e-11;

/// How far apart points of one projection may be and still be the same:
/// `relative` (such as [`SAME`] or [`MATCH`]) of the size of the geometry
/// (the diagonal of the box around `points`, at least 1), plus [`FLOAT`] of
/// how far it lies from the sketch's origin. Not a share of the distance
/// from the origin: that made a 10 mm rectangle 215 km from it one line,
/// and new edges of a body there the same as those already projected
/// (mitcad#3422).
pub(crate) fn tolerance(relative: f64, points: impl IntoIterator<Item = P2>) -> f64 {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut far = 0.0_f64;
    for p in points {
        if !(p[0].is_finite() && p[1].is_finite()) {
            continue;
        }
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        far = far.max(norm(p));
    }
    let size = if lo[0] <= hi[0] { dist(lo, hi) } else { 0.0 };
    relative * size.max(1.0) + FLOAT * far
}

/// The curves of a projection that match none of `fresh` (entities made
/// from its source's current curves), where `def` has them (mitcad#252).
fn stale_curves(def: &SketchDef, projection: &Projection, fresh: &[Entity]) -> Vec<EntityUid> {
    let index = super::EntityIndex::new(&def.entities);
    let at = |id: EntityUid| index.point(id);
    let fresh_points: BTreeMap<EntityUid, P2> = fresh
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    let fresh_at = |id: EntityUid| fresh_points.get(&id).copied();
    let old = linked_entities(def, projection);
    let tol = tolerance(
        MATCH,
        fresh_points
            .values()
            .copied()
            .chain(old.iter().filter_map(|e| match e.kind {
                EntityKind::Point { at } => Some(at),
                _ => None,
            })),
    );
    old.iter()
        .filter(|e| !e.is_point())
        .filter(|e| {
            !fresh.iter().any(|f| {
                !f.is_point()
                    && unlikeness(&e.kind, &at, &f.kind, &fresh_at).is_some_and(|(c, _)| c <= tol)
            })
        })
        .map(|e| e.id)
        .collect()
}

/// The projected primitives without repeats: a curve or point the same as
/// an earlier one (a seam edge a face lists twice, edges seen edge on that
/// project onto one line) is left out (mitcad#232). Within [`SAME`] of the
/// size of the projected geometry, wherever it lies ([`tolerance`],
/// mitcad#3422).
pub fn distinct(projected: Vec<Projected>) -> Vec<Projected> {
    let tol = tolerance(
        SAME,
        projected.iter().flat_map(|p| match p {
            Projected::Curve(c) => {
                let (lo, hi) = c.bounds();
                vec![lo, hi]
            }
            Projected::Point(at) => vec![*at],
        }),
    );
    let mut out: Vec<Projected> = Vec::new();
    for p in projected {
        if !out.iter().any(|o| same_projected(o, &p, tol)) {
            out.push(p);
        }
    }
    out
}

fn same_projected(a: &Projected, b: &Projected, tol: f64) -> bool {
    match (a, b) {
        (Projected::Point(p), Projected::Point(q)) => dist(*p, *q) <= tol,
        (Projected::Curve(a), Projected::Curve(b)) => same_curve(a, b, tol),
        _ => false,
    }
}

/// Whether two curves are the same within `tol`: of one kind, on the same
/// place, a line or a spline either way round (a curve projected twice,
/// mitcad#232 and mitcad#741).
#[doc(hidden)]
pub fn same_curve(a: &Curve2, b: &Curve2, tol: f64) -> bool {
    let near = |p: P2, q: P2| dist(p, q) <= tol;
    let close = |x: f64, y: f64| (x - y).abs() <= tol;
    let ends = |a: &Curve2, b: &Curve2| {
        a.ends()
            .zip(b.ends())
            .is_some_and(|(x, y)| near(x.0, y.0) && near(x.1, y.1))
    };
    let middle = |c: &Curve2| {
        let (t0, t1) = c.domain();
        c.point((t0 + t1) / 2.0)
    };
    match (a, b) {
        (Curve2::Line { a: a0, b: a1 }, Curve2::Line { a: b0, b: b1 }) => {
            (near(*a0, *b0) && near(*a1, *b1)) || (near(*a0, *b1) && near(*a1, *b0))
        }
        (
            Curve2::Circle {
                center: c0,
                radius: r0,
                ..
            },
            Curve2::Circle {
                center: c1,
                radius: r1,
                ..
            },
        ) => near(*c0, *c1) && close(*r0, *r1),
        (Curve2::Arc { .. }, Curve2::Arc { .. })
        | (Curve2::EllipticalArc { .. }, Curve2::EllipticalArc { .. }) => {
            ends(a, b) && near(middle(a), middle(b))
        }
        (
            Curve2::Ellipse {
                center: c0,
                major: m0,
                minor: n0,
                rotation: t0,
            },
            Curve2::Ellipse {
                center: c1,
                major: m1,
                minor: n1,
                rotation: t1,
            },
        ) => {
            // The major axis either way round.
            let turn = (t0 - t1).rem_euclid(std::f64::consts::PI);
            let turn = turn.min(std::f64::consts::PI - turn);
            near(*c0, *c1) && close(*m0, *m1) && close(*n0, *n1) && turn * m0.max(1.0) <= tol
        }
        (Curve2::Nurbs(x), Curve2::Nurbs(y)) => {
            x.degree == y.degree
                && x.control.len() == y.control.len()
                && x.weights.len() == y.weights.len()
                && x.knots.len() == y.knots.len()
                && (x.control.iter().zip(&y.control).all(|(p, q)| near(*p, *q))
                    || x.control
                        .iter()
                        .zip(y.control.iter().rev())
                        .all(|(p, q)| near(*p, *q)))
        }
        _ => false,
    }
}

/// An entity's geometry to compare with another of its kind: its points'
/// positions and its sizes; None for a kind projections do not make or a
/// point that is missing.
fn anchors(kind: &EntityKind, at: &dyn Fn(EntityUid) -> Option<P2>) -> Option<(Vec<P2>, Vec<f64>)> {
    let points = |ids: &[EntityUid]| ids.iter().map(|id| at(*id)).collect::<Option<Vec<P2>>>();
    Some(match kind {
        EntityKind::Point { at } => (vec![*at], Vec::new()),
        EntityKind::Circle { center, radius, .. } => (points(&[*center])?, vec![*radius]),
        EntityKind::Ellipse { minor_radius, .. }
        | EntityKind::EllipticalArc { minor_radius, .. } => {
            (points(&kind.points())?, vec![*minor_radius])
        }
        EntityKind::Line { .. } | EntityKind::Arc { .. } => (points(&kind.points())?, Vec::new()),
        EntityKind::Spline {
            degree,
            control,
            weights,
            knots,
        } => {
            let mut sizes = vec![f64::from(*degree), knots.len() as f64];
            sizes.extend(weights);
            (points(control)?, sizes)
        }
        // Projections make no fitted splines or conics.
        EntityKind::FittedSpline { .. } | EntityKind::Conic { .. } => return None,
    })
}

/// How unlike two entities' geometry is (the distances of their points
/// plus the differences of their sizes), and whether the second runs the
/// other way round (lines and splines); None when they are not of one kind
/// and form.
pub(crate) fn unlikeness(
    a: &EntityKind,
    a_at: &dyn Fn(EntityUid) -> Option<P2>,
    b: &EntityKind,
    b_at: &dyn Fn(EntityUid) -> Option<P2>,
) -> Option<(f64, bool)> {
    if a.type_name() != b.type_name() {
        return None;
    }
    let (pa, sa) = anchors(a, a_at)?;
    let (pb, sb) = anchors(b, b_at)?;
    if pa.len() != pb.len() || sa.len() != sb.len() {
        return None;
    }
    let sizes: f64 = sa.iter().zip(&sb).map(|(x, y)| (x - y).abs()).sum();
    let ahead: f64 = pa.iter().zip(&pb).map(|(p, q)| dist(*p, *q)).sum();
    if matches!(a, EntityKind::Line { .. } | EntityKind::Spline { .. }) {
        let back: f64 = pa
            .iter()
            .zip(pb.iter().rev())
            .map(|(p, q)| dist(*p, *q))
            .sum();
        if back < ahead {
            return Some((back + sizes, true));
        }
    }
    Some((ahead + sizes, false))
}

/// How a projection's entities follow fresh ones made from its source.
#[derive(Debug, Default)]
struct Pairing {
    /// The new kinds of the old entities that follow, points included.
    kinds: Vec<(EntityUid, EntityKind)>,
    unfollowed: Vec<EntityUid>,
    unmatched: usize,
    /// The pairs would tear points the projection's curves share: nothing
    /// follows (mitcad#249).
    kept: bool,
    /// The pairs put an end the projection's lines share in two places:
    /// lines are lost or lie on each other (mitcad#7154). Taken only where
    /// no other pairing keeps the ends together.
    parted: bool,
}

/// A pair of an old and a fresh entity (indices), how unlike they are and
/// whether the fresh one runs the other way round.
type Pair = (usize, usize, f64, bool);

/// Pairs a projection's entities (`old`, their points' positions from
/// `old_at`) with `fresh` ones made from its source's current curves: each
/// with the fresh one of its kind most like it, in the order of the lists
/// when that is as good (the kernel lists a source's curves the same way
/// each time) and nearest first otherwise, so that a projection of some of
/// a source's curves, or of curves listed in another order or from another
/// start, follows. An entity the same as another of the projection (a
/// curve projected twice) follows the same fresh one. When that pairing
/// tears the points its arcs share, the other of the two is taken where
/// everything follows with it, and for the same curves only moved or
/// resized the nearest once the old outline's bounds are laid over the new
/// one's ([`aligned_pairs`], mitcad#1303); else nothing follows (`kept`).
/// One that puts an end its lines share in two places gives way to the
/// same others, and to the order of the lists with every curve in its listed
/// direction, where one keeps the shared ends together (a square turned
/// about its corner, mitcad#7154); else it stands: the source's own lines
/// may have come apart there.
/// When that leaves anything over, the source's arcs that run as several of
/// the projection's arcs of one circle run are split as those are
/// ([`split_like`], mitcad#1325), and that pairing is taken where
/// everything follows with it.
fn pair(old: &[Entity], old_at: &dyn Fn(EntityUid) -> Option<P2>, fresh: &[Entity]) -> Pairing {
    let whole = |p: &Pairing| !p.kept && p.unfollowed.is_empty() && p.unmatched == 0;
    let out = pair_once(old, old_at, fresh);
    if whole(&out) {
        return out;
    }
    if let Some(split) = split_like(old, old_at, fresh) {
        let again = pair_once(old, old_at, &split);
        if whole(&again) {
            return again;
        }
    }
    out
}

/// `fresh` with the arc nearest to each run of the projection's arcs
/// (`old`) about one circle, end to end, that sweeps the run's angle split
/// where the run's arcs join, at the same angles from its start: a source
/// whose kernel now lists in one piece an arc the projection has in several
/// (where its seam was, or a fillet's ends), as on a face whose rounded end
/// came back as one arc where it was two (mitcad#1325). An arc two runs
/// would split differently stays whole. None when no arc is split.
fn split_like(
    old: &[Entity],
    old_at: &dyn Fn(EntityUid) -> Option<P2>,
    fresh: &[Entity],
) -> Option<Vec<Entity>> {
    let fresh_points: BTreeMap<EntityUid, P2> = fresh
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    let fresh_at = |id: EntityUid| fresh_points.get(&id).copied();
    // An arc's centre, radius, start angle and sweep.
    let round = |kind: &EntityKind, at: &dyn Fn(EntityUid) -> Option<P2>| {
        let EntityKind::Arc { center, start, end } = *kind else {
            return None;
        };
        let (c, s, e) = (at(center)?, at(start)?, at(end)?);
        let from = (s[1] - c[1]).atan2(s[0] - c[0]);
        let to = angle_after(from, (e[1] - c[1]).atan2(e[0] - c[0]));
        Some((c, dist(c, s), from, to - from))
    };
    let tol = tolerance(
        MATCH,
        old.iter()
            .flat_map(|e| anchors(&e.kind, old_at).map(|a| a.0).unwrap_or_default()),
    );
    // How many of the projection's curves end on each point: a run joins
    // only where nothing else does.
    let mut uses: BTreeMap<EntityUid, usize> = BTreeMap::new();
    for e in old.iter().filter(|e| !e.is_point()) {
        for id in e.kind.points() {
            *uses.entry(id).or_default() += 1;
        }
    }
    let arcs: Vec<(EntityUid, EntityUid, P2, f64, f64)> = old
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Arc { start, end, .. } => {
                round(&e.kind, old_at).map(|(c, r, _, sweep)| (start, end, c, r, sweep))
            }
            _ => None,
        })
        .collect();
    let same_circle = |a: usize, b: usize| {
        dist(arcs[a].2, arcs[b].2) <= tol && (arcs[a].3 - arcs[b].3).abs() <= tol
    };
    let next = |a: usize| {
        (0..arcs.len()).find(|&b| {
            b != a
                && arcs[b].0 == arcs[a].1
                && uses.get(&arcs[a].1) == Some(&2)
                && same_circle(a, b)
        })
    };
    // The runs of two or more arcs, from those no arc of them runs into:
    // their centre, radius, start and end, and their pieces' sweeps.
    struct Run {
        center: P2,
        radius: f64,
        ends: [P2; 2],
        sweeps: Vec<f64>,
    }
    let mut runs: Vec<Run> = Vec::new();
    for head in 0..arcs.len() {
        if (0..arcs.len()).any(|a| next(a) == Some(head)) {
            continue;
        }
        let mut sweeps = vec![arcs[head].4];
        let mut at = head;
        while let Some(b) = next(at) {
            if sweeps.len() > arcs.len() {
                break;
            }
            sweeps.push(arcs[b].4);
            at = b;
        }
        if sweeps.len() > 1
            && let (Some(first), Some(last)) = (old_at(arcs[head].0), old_at(arcs[at].1))
        {
            runs.push(Run {
                center: arcs[head].2,
                radius: arcs[head].3,
                ends: [first, last],
                sweeps,
            });
        }
    }
    if runs.is_empty() {
        return None;
    }
    // Each run splits the fresh arc of its sweep nearest to it (by centre,
    // ends and radius); a fresh arc two runs would split differently stays
    // whole.
    let fresh_arcs: Vec<Option<(P2, f64, f64, f64)>> =
        fresh.iter().map(|e| round(&e.kind, &fresh_at)).collect();
    let mut splits: BTreeMap<usize, Vec<&[f64]>> = BTreeMap::new();
    for run in &runs {
        let whole: f64 = run.sweeps.iter().sum();
        let nearest = fresh
            .iter()
            .zip(&fresh_arcs)
            .enumerate()
            .filter_map(|(j, (e, found))| {
                let (c, r, _, sweep) = (*found)?;
                if (whole - sweep).abs() * r.max(run.radius) > tol {
                    return None;
                }
                let EntityKind::Arc { start, end, .. } = e.kind else {
                    return None;
                };
                let cost = dist(c, run.center)
                    + dist(fresh_at(start)?, run.ends[0])
                    + dist(fresh_at(end)?, run.ends[1])
                    + (r - run.radius).abs();
                Some((j, cost))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((j, _)) = nearest {
            splits.entry(j).or_default().push(&run.sweeps);
        }
    }
    let mut top = old.iter().chain(fresh).map(|e| e.id.0).max().unwrap_or(0);
    let mut out: Vec<Entity> = Vec::with_capacity(fresh.len());
    let mut split = false;
    for (j, e) in fresh.iter().enumerate() {
        let (Some((c, r, from, _)), Some(wanted)) = (fresh_arcs[j], splits.get(&j)) else {
            out.push(e.clone());
            continue;
        };
        let EntityKind::Arc { center, start, end } = e.kind else {
            unreachable!("only arcs have a sweep");
        };
        let pieces = wanted[0];
        let alike = |other: &&[f64]| {
            other.len() == pieces.len()
                && other
                    .iter()
                    .zip(pieces)
                    .all(|(x, y)| (x - y).abs() * r <= tol)
        };
        if !wanted.iter().all(alike) {
            out.push(e.clone());
            continue;
        }
        split = true;
        let mut angle = from;
        let mut first = start;
        for (k, piece) in pieces.iter().enumerate() {
            let last = if k + 1 == pieces.len() {
                end
            } else {
                angle += piece;
                top += 1;
                let mut joint = Entity::point(
                    EntityUid(top),
                    [c[0] + r * angle.cos(), c[1] + r * angle.sin()],
                );
                joint.fixed = true;
                joint.reference = true;
                out.push(joint);
                EntityUid(top)
            };
            let mut arc = e.clone();
            if k > 0 {
                top += 1;
                arc.id = EntityUid(top);
            }
            arc.kind = EntityKind::Arc {
                center,
                start: first,
                end: last,
            };
            out.push(arc);
            first = last;
        }
    }
    split.then_some(out)
}

/// [`pair`]'s pairings of `old` with `fresh` as they are.
fn pair_once(
    old: &[Entity],
    old_at: &dyn Fn(EntityUid) -> Option<P2>,
    fresh: &[Entity],
) -> Pairing {
    let fresh_points: BTreeMap<EntityUid, P2> = fresh
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    let fresh_at = |id: EntityUid| fresh_points.get(&id).copied();
    // Curves, then the points no curve of the list uses.
    let items = |list: &[Entity]| -> Vec<Entity> {
        let used: std::collections::BTreeSet<EntityUid> =
            list.iter().flat_map(|e| e.kind.points()).collect();
        let curves = list.iter().filter(|e| !e.is_point());
        let loose = list
            .iter()
            .filter(|e| e.is_point() && !used.contains(&e.id));
        curves.chain(loose).cloned().collect()
    };
    let (olds, news) = (items(old), items(fresh));
    let cost = |i: usize, j: usize| unlikeness(&olds[i].kind, old_at, &news[j].kind, &fresh_at);
    // In the order of the lists.
    let in_order: Option<Vec<Pair>> = (olds.len() == news.len()
        && shape_of(old) == shape_of(fresh))
    .then(|| {
        (0..olds.len())
            .map(|i| cost(i, i).map(|(c, back)| (i, i, c, back)))
            .collect::<Option<Vec<_>>>()
    })
    .flatten();
    // Nearest first.
    let nearest = nearest_first(olds.len(), news.len(), &cost);
    let total = |pairs: &[Pair]| pairs.iter().map(|p| p.2).sum::<f64>();
    // The pairing taken, then the other one when that tears (mitcad#1303);
    // each with whether it is the order of the lists.
    let mut tries: Vec<(Vec<Pair>, bool)> = Vec::new();
    match in_order {
        Some(in_order)
            if in_order.len() > nearest.len()
                || total(&in_order) <= total(&nearest) * (1.0 + 1e-9) + 1e-12 =>
        {
            tries.push((in_order, true));
            tries.push((nearest, false));
        }
        Some(in_order) => {
            tries.push((nearest, false));
            tries.push((in_order, true));
        }
        None => tries.push((nearest, false)),
    }
    // What counts as the same, by the size of the projection's geometry
    // (wherever it lies, mitcad#3422).
    let tol = tolerance(
        SAME,
        olds.iter()
            .flat_map(|e| anchors(&e.kind, old_at).map(|a| a.0).unwrap_or_default()),
    );
    // The first pairing that only parts ends its lines share: taken when no
    // other keeps them together (mitcad#7154).
    let mut parted: Option<Pairing> = None;
    for (k, (pairs, in_order)) in tries.into_iter().enumerate() {
        // Every curve in its listed direction: of a line that turned far
        // the nearer direction is the wrong one (mitcad#7154).
        let listed: Option<Vec<Pair>> =
            in_order.then(|| pairs.iter().map(|p| (p.0, p.1, p.2, false)).collect());
        let out = settle_pairs(&olds, old_at, &news, &fresh_at, pairs, &cost, tol);
        // The other pairing only when everything follows with it.
        if !out.kept && (k == 0 || out.unfollowed.is_empty()) {
            if !out.parted {
                return out;
            }
            parted = parted.or(Some(out));
        }
        if parted.is_some()
            && let Some(listed) = listed
        {
            let out = settle_pairs(&olds, old_at, &news, &fresh_at, listed, &cost, tol);
            if !out.kept && !out.parted && out.unfollowed.is_empty() {
                return out;
            }
        }
    }
    // An outline that only moved or was resized, of the same curves
    // (mitcad#1303): each with the nearest once the old outline's bounds
    // are laid over the new one's, when everything follows so.
    if kinds(&olds) == kinds(&news)
        && let Some(pairs) = aligned_pairs(&olds, old_at, &news, &fresh_at)
    {
        let out = settle_pairs(&olds, old_at, &news, &fresh_at, pairs, &cost, tol);
        if !out.kept && out.unfollowed.is_empty() && out.unmatched == 0 {
            if !out.parted {
                return out;
            }
            parted = parted.or(Some(out));
        }
    }
    parted.unwrap_or_else(|| Pairing {
        kept: true,
        ..Pairing::default()
    })
}

/// The pairs of old and fresh entities (indices) by `cost`, cheapest first,
/// each entity once.
fn nearest_first(
    olds: usize,
    news: usize,
    cost: &dyn Fn(usize, usize) -> Option<(f64, bool)>,
) -> Vec<Pair> {
    let mut candidates: Vec<Pair> = Vec::new();
    for i in 0..olds {
        for j in 0..news {
            if let Some((c, back)) = cost(i, j) {
                candidates.push((i, j, c, back));
            }
        }
    }
    candidates.sort_by(|a, b| a.2.total_cmp(&b.2));
    let (mut old_taken, mut new_taken) = (vec![false; olds], vec![false; news]);
    let mut nearest: Vec<Pair> = Vec::new();
    for (i, j, c, back) in candidates {
        if !old_taken[i] && !new_taken[j] {
            old_taken[i] = true;
            new_taken[j] = true;
            nearest.push((i, j, c, back));
        }
    }
    nearest
}

/// The kinds of a list's curves and of the points no curve of it uses,
/// sorted: two lists of the same curves (mitcad#1303).
fn kinds(list: &[Entity]) -> Vec<&'static str> {
    let used: BTreeSet<EntityUid> = list.iter().flat_map(|e| e.kind.points()).collect();
    let mut out: Vec<&'static str> = list
        .iter()
        .filter(|e| !e.is_point() || !used.contains(&e.id))
        .map(|e| e.kind.type_name())
        .collect();
    out.sort_unstable();
    out
}

/// [`nearest_first`] of a projection's entities (`olds`) and fresh ones
/// once the old geometry's bounds are laid over the fresh geometry's
/// (moved, and scaled along each axis where both have an extent there):
/// an outline that only moved or was resized pairs each curve with its own
/// although another of the fresh ones lies nearer to it (mitcad#1303).
/// None when either has no points.
fn aligned_pairs(
    olds: &[Entity],
    old_at: &dyn Fn(EntityUid) -> Option<P2>,
    news: &[Entity],
    fresh_at: &dyn Fn(EntityUid) -> Option<P2>,
) -> Option<Vec<Pair>> {
    let bounds = |list: &[Entity], at: &dyn Fn(EntityUid) -> Option<P2>| -> Option<(P2, P2)> {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for e in list {
            for p in anchors(&e.kind, at).map(|a| a.0).unwrap_or_default() {
                for i in 0..2 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
        }
        lo[0].is_finite().then_some((lo, hi))
    };
    let (old_lo, old_hi) = bounds(olds, old_at)?;
    let (new_lo, new_hi) = bounds(news, fresh_at)?;
    let factor: [f64; 2] = std::array::from_fn(|i| {
        let (was, now) = (old_hi[i] - old_lo[i], new_hi[i] - new_lo[i]);
        if was > 1e-12 && now > 1e-12 {
            now / was
        } else {
            1.0
        }
    });
    let laid = |id: EntityUid| -> Option<P2> {
        old_at(id).map(|p| {
            std::array::from_fn(|i| {
                0.5 * (new_lo[i] + new_hi[i]) + (p[i] - 0.5 * (old_lo[i] + old_hi[i])) * factor[i]
            })
        })
    };
    let cost = |i: usize, j: usize| unlikeness(&olds[i].kind, &laid, &news[j].kind, fresh_at);
    Some(nearest_first(olds.len(), news.len(), &cost))
}

/// The kinds a pairing of a projection's entities (`olds`) with fresh ones
/// (`news`) gives them, with the repeats of a paired entity (a curve
/// projected twice) following its fresh one, or `kept` when the pairs tear
/// the points its arcs share (mitcad#249); `parted` when they put another
/// shared point in two places (mitcad#7154). `tol` is how far apart two
/// places may be and still be the same ([`SAME`] of the size of the
/// projection's geometry, [`tolerance`]).
fn settle_pairs(
    olds: &[Entity],
    old_at: &dyn Fn(EntityUid) -> Option<P2>,
    news: &[Entity],
    fresh_at: &dyn Fn(EntityUid) -> Option<P2>,
    mut pairs: Vec<Pair>,
    cost: &dyn Fn(usize, usize) -> Option<(f64, bool)>,
    tol: f64,
) -> Pairing {
    // Repeats of a paired entity follow its fresh one.
    let paired: Vec<(usize, usize)> = pairs.iter().map(|p| (p.0, p.1)).collect();
    for i in 0..olds.len() {
        if paired.iter().any(|p| p.0 == i) {
            continue;
        }
        let twin = paired.iter().find(|(k, _)| {
            unlikeness(&olds[i].kind, old_at, &olds[*k].kind, old_at).is_some_and(|(c, _)| c <= tol)
        });
        if let Some(&(_, j)) = twin
            && let Some((c, back)) = cost(i, j)
        {
            pairs.push((i, j, c, back));
        }
    }
    let mut out = Pairing::default();
    let mut moved: BTreeMap<EntityUid, P2> = BTreeMap::new();
    // A point of an arc the pairs would put in two places tears the
    // projection's joints: the arc's centre and ends would no longer fit
    // (mitcad#249). Lines take either place and stay lines, but may lose
    // their length or fall on each other: `parted` (mitcad#7154).
    let bound = |kind: &EntityKind| {
        matches!(
            kind,
            EntityKind::Arc { .. } | EntityKind::EllipticalArc { .. }
        )
    };
    let arc_points: std::collections::BTreeSet<EntityUid> = olds
        .iter()
        .filter(|e| bound(&e.kind))
        .flat_map(|e| e.kind.points())
        .collect();
    let mut torn = false;
    for &(i, j, _, back) in &pairs {
        let (o, f) = (&olds[i], &news[j]);
        if let (EntityKind::Point { .. }, EntityKind::Point { at }) = (&o.kind, &f.kind) {
            moved.entry(o.id).or_insert(*at);
            continue;
        }
        let (op, fp) = (o.kind.points(), f.kind.points());
        let n = op.len();
        for (k, id) in op.iter().enumerate() {
            let from = if back { fp[n - 1 - k] } else { fp[k] };
            if let Some(at) = fresh_at(from) {
                let to = *moved.entry(*id).or_insert(at);
                if dist(to, at) > tol {
                    torn |= arc_points.contains(id);
                    out.parted = true;
                }
            }
        }
        let kind = match (&o.kind, &f.kind) {
            // A line is its points (and the user's centre line flag).
            (EntityKind::Line { .. }, _) => o.kind.clone(),
            (
                EntityKind::Spline { .. },
                EntityKind::Spline {
                    degree,
                    weights,
                    knots,
                    ..
                },
            ) if back => {
                let (lo, hi) = (
                    knots.first().copied().unwrap_or(0.0),
                    knots.last().copied().unwrap_or(1.0),
                );
                EntityKind::Spline {
                    degree: *degree,
                    control: op.clone(),
                    weights: weights.iter().rev().copied().collect(),
                    knots: knots.iter().rev().map(|k| lo + hi - k).collect(),
                }
            }
            _ => {
                let mut kind = f.kind.clone();
                // Keep the old point ids.
                for (from, to) in fp.iter().zip(&op) {
                    kind.replace_point(*from, *to);
                }
                // Where a circle starts (its seam, an import's) is no
                // geometry of its source: kept.
                if let (
                    EntityKind::Circle { start, .. },
                    EntityKind::Circle {
                        start: old_start, ..
                    },
                ) = (&mut kind, &o.kind)
                {
                    *start = *old_start;
                }
                kind
            }
        };
        out.kinds.push((o.id, kind));
    }
    out.unfollowed = (0..olds.len())
        .filter(|i| !pairs.iter().any(|p| p.0 == *i))
        .map(|i| olds[i].id)
        .collect();
    // An arc that keeps its geometry while a point of it moves with
    // another curve tears too.
    torn |= olds
        .iter()
        .filter(|e| bound(&e.kind) && out.unfollowed.contains(&e.id))
        .flat_map(|e| e.kind.points())
        .any(|id| {
            moved
                .get(&id)
                .zip(old_at(id))
                .is_some_and(|(to, from)| dist(*to, from) > tol)
        });
    if torn {
        return Pairing {
            kept: true,
            ..Pairing::default()
        };
    }
    for (id, at) in moved {
        out.kinds.push((id, EntityKind::Point { at }));
    }
    out.unmatched = (0..news.len())
        .filter(|j| !pairs.iter().any(|p| p.1 == *j))
        .count();
    out
}

/// Solves a definition whose linked projections [`follow_links`] moved
/// (`followed`) as if they were dragged there from where `def` has them.
/// Every orientation choice of the solve (the side of a point-line,
/// line-line or tangent distance, of an offset, of a tangency, an angle's
/// quadrant) is the one of `def`, the sketch as stored
/// ([`SketchDef::solve_oriented`]), whatever the size of the move: a point
/// dimensioned 0.5 mm from a projected line that moved 0.5 mm toward it
/// lay on the moved line at the solve's start, and its side came out by
/// chance (mitcad#1047). A large move is solved in steps besides, each
/// starting from the last one's solution, as a dimension change is (the
/// solver's continuation); one solve when they moved little or a step
/// does not solve.
///
/// The steps are first those of the sketch's size alone
/// ([`FollowSteps::by_size`]), as up to 0.84. The finer steps that an
/// aligned distance shorter than a step asks for (mitcad#3766) are taken
/// only when those come out with such a distance turned round, or do not
/// solve (mitcad#4248): a solve whose fixed geometry is not exact (a linked
/// curve whose end lies a few millionths of a millimetre off its arc) ends a
/// few millionths of a millimetre elsewhere after other steps, and a
/// reported design whose sketch on a face followed a 5 mm move with a
/// 0.2 mm distance in it came out so after 16 steps instead of one: a sweep
/// of its profile then joined a 0.2 mm side face into its neighbour on the
/// same plane, and nine later features failed. Designs keep the result
/// they were built on.
pub fn solve_followed(
    def: &SketchDef,
    followed: &SketchDef,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    name: &dyn Fn(ParamId) -> String,
) -> Result<Solved, SolveError> {
    let steps = follow_steps(def, followed);
    let solved = solve_followed_in(def, followed, steps.by_size, value, name);
    let turned = match &solved {
        Ok(solved) => distance_turned(def, solved),
        Err(_) => true,
    };
    if steps.by_reach > steps.by_size
        && turned
        && let Some(stepped) = solve_in_steps(def, followed, steps.by_reach, value, name)
    {
        return Ok(stepped);
    }
    solved
}

/// [`solve_followed`] in `steps` steps: one solve when that is one or a
/// step does not solve, and finer steps after one solve that put an arc on
/// the other side of its chord.
fn solve_followed_in(
    def: &SketchDef,
    followed: &SketchDef,
    steps: usize,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    name: &dyn Fn(ParamId) -> String,
) -> Result<Solved, SolveError> {
    if steps > 1
        && let Some(solved) = solve_in_steps(def, followed, steps, value, name)
    {
        return Ok(solved);
    }
    let solved = followed.solve_oriented(value, name, &def.entities)?;
    // One solve that put an arc on the other side of its chord (after the
    // steps, if a step did not solve): in finer steps (mitcad#1774), which
    // keep it where they can.
    if flipped(&arc_sides(&def.entities), &solved_sides(&solved))
        && let Some(stepped) = solve_in_steps(def, followed, (2 * steps).clamp(4, 16), value, name)
    {
        return Ok(stepped);
    }
    Ok(solved)
}

/// The most times a step of [`solve_in_steps`] is halved because an arc
/// came out on the other side of its chord (mitcad#1774).
const MAX_SPLITS: usize = 6;

/// How far from a half circle (the sine of its sweep) an arc's side counts.
const SIDE_MARGIN: f64 = 0.1;

/// The side of its chord each arc of `entities` lies on (mitcad#1774): the
/// sine of its sweep counter-clockwise from its start to its end, positive
/// for an arc shorter than a half circle. Fixed and projected arcs, which
/// follow what they are fixed to, are left out.
fn arc_sides(entities: &[Entity]) -> BTreeMap<EntityUid, f64> {
    let at: HashMap<EntityUid, P2> = entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    entities
        .iter()
        .filter(|e| !e.fixed && !e.reference)
        .filter_map(|e| match e.kind {
            EntityKind::Arc { center, start, end } => {
                let c = *at.get(&center)?;
                let (a, b) = (sub(*at.get(&start)?, c), sub(*at.get(&end)?, c));
                let r2 = dot2(a, a);
                (r2 > 0.0).then(|| (e.id, (a[0] * b[1] - a[1] * b[0]) / r2))
            }
            _ => None,
        })
        .collect()
}

/// [`arc_sides`] of a solved sketch.
fn solved_sides(solved: &Solved) -> BTreeMap<EntityUid, f64> {
    solved
        .curves
        .iter()
        .filter_map(|(id, c)| match c {
            Curve2::Arc { start, end, .. } => Some((*id, (end - start).sin())),
            _ => None,
        })
        .collect()
}

/// Whether an arc lies clearly on the other side of its chord in `now`
/// than in `before`.
fn flipped(before: &BTreeMap<EntityUid, f64>, now: &BTreeMap<EntityUid, f64>) -> bool {
    before.iter().any(|(id, b)| {
        now.get(id).is_some_and(|n| {
            b.abs() > SIDE_MARGIN && n.abs() > SIDE_MARGIN && b.signum() != n.signum()
        })
    })
}

/// Whether a driving aligned distance between two points of `def` points
/// the other way in `solved` than in the stored sketch (mitcad#3766,
/// mitcad#4248): such a distance has no side, and a point held 0.5 mm from
/// the end of a projected line that moved 1.2 mm in a step came out 0.5 mm
/// on the other side of it.
fn distance_turned(def: &SketchDef, solved: &Solved) -> bool {
    let stored: HashMap<EntityUid, P2> = def
        .entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    def.dimensions
        .iter()
        .filter(|d| d.value.is_some())
        .any(|d| match d.kind {
            DimensionKind::Distance {
                a: Ref::Point(a),
                b: Ref::Point(b),
            } => {
                let (Some(&a0), Some(&b0), Some(&a1), Some(&b1)) = (
                    stored.get(&a),
                    stored.get(&b),
                    solved.points.get(&a),
                    solved.points.get(&b),
                ) else {
                    return false;
                };
                let (before, now) = (sub(b0, a0), sub(b1, a1));
                norm(before) > 1e-6 && dot2(before, now) < 0.0
            }
            _ => false,
        })
}

/// The steps of [`solve_followed`] (mitcad#4248).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FollowSteps {
    /// One for each tenth of the sketch's size the farthest point moves,
    /// at most 16: the steps up to 0.84, taken first.
    pub by_size: usize,
    /// As many again where a step also moves less than half the shortest
    /// aligned distance the driving dimensions hold between two points
    /// (mitcad#3766), at most 16; at least `by_size`.
    pub by_reach: usize,
}

/// The steps of [`solve_followed`]: one for each tenth of the sketch's
/// size the farthest point moves, at most 16; and the finer ones in which a
/// step also moves less than half the shortest aligned distance its
/// driving dimensions hold between two points (mitcad#3766): such a
/// distance has no side, and a point held 0.5 mm from the end of a
/// projected line that moved 1.2 mm in a step came out 0.5 mm on the other
/// side of it, off the line's piece, and the triangle it closed was no
/// profile any more.
pub(crate) fn follow_steps(def: &SketchDef, followed: &SketchDef) -> FollowSteps {
    let at = |e: &Entity| match e.kind {
        EntityKind::Point { at } => Some(at),
        _ => None,
    };
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in def.entities.iter().chain(&followed.entities).filter_map(at) {
        for i in 0..2 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    }
    let size = dist(low, high);
    let farthest = def
        .entities
        .iter()
        .zip(&followed.entities)
        .filter_map(|(old, new)| Some(dist(at(old)?, at(new)?)))
        .fold(0.0, f64::max);
    if !(size.is_finite() && size > 0.0) {
        return FollowSteps {
            by_size: 1,
            by_reach: 1,
        };
    }
    let count = |step: f64| ((farthest / step).ceil() as usize).clamp(1, 16);
    let points: HashMap<EntityUid, P2> = def
        .entities
        .iter()
        .filter_map(|e| Some((e.id, at(e)?)))
        .collect();
    let reach = def
        .dimensions
        .iter()
        .filter(|d| d.value.is_some())
        .filter_map(|d| match d.kind {
            DimensionKind::Distance {
                a: Ref::Point(a),
                b: Ref::Point(b),
            } => Some(dist(*points.get(&a)?, *points.get(&b)?)),
            _ => None,
        })
        .filter(|d| *d > 1e-6)
        .fold(f64::INFINITY, f64::min);
    let by_size = count(0.1 * size);
    FollowSteps {
        by_size,
        by_reach: count((0.1 * size).min(0.5 * reach)).max(by_size),
    }
}

fn solve_in_steps(
    def: &SketchDef,
    followed: &SketchDef,
    steps: usize,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    name: &dyn Fn(ParamId) -> String,
) -> Option<Solved> {
    // Start at the stored positions with the same source joins as the
    // followed definition, and keep them through the intermediate solves.
    let mut current = def.clone();
    for (offset, followed) in current.offsets.iter_mut().zip(&followed.offsets) {
        offset.point_aliases = followed.point_aliases.clone();
    }
    current
        .solve_with(value, name)
        .ok()?
        .store(&mut current.entities);
    // Each arc stays on its side of its chord (mitcad#1774): a step after
    // which one lies on the other side is taken again in halves.
    let mut sides = arc_sides(&current.entities);
    let mut done = 0.0;
    let base = 1.0 / steps as f64;
    let mut step = base;
    let mut splits = 0;
    loop {
        let t = if done + step >= 1.0 - 1e-12 {
            1.0
        } else {
            done + step
        };
        let mut next = current.clone();
        for ((entity, old), new) in next
            .entities
            .iter_mut()
            .zip(&def.entities)
            .zip(&followed.entities)
        {
            if old.kind != new.kind {
                entity.kind = between(&old.kind, &new.kind, t);
            }
        }
        // The sides stay those of the stored sketch (mitcad#1047).
        let solved = next.solve_oriented(value, name, &def.entities).ok()?;
        let now = solved_sides(&solved);
        if splits < MAX_SPLITS && flipped(&sides, &now) {
            step /= 2.0;
            splits += 1;
            continue;
        }
        if t >= 1.0 {
            return Some(solved);
        }
        solved.store(&mut next.entities);
        current = next;
        sides = now;
        step = (2.0 * step).min(base);
        done = t;
    }
}

/// An entity's kind the part `t` of the way from `old` to `new`: points
/// and radii in between, the rest as `new`.
fn between(old: &EntityKind, new: &EntityKind, t: f64) -> EntityKind {
    let mix = |a: f64, b: f64| if t >= 1.0 { b } else { a + (b - a) * t };
    let mut kind = new.clone();
    match (old, &mut kind) {
        (EntityKind::Point { at: a }, EntityKind::Point { at: b }) => {
            *b = [mix(a[0], b[0]), mix(a[1], b[1])];
        }
        (EntityKind::Circle { radius: a, .. }, EntityKind::Circle { radius: b, .. })
        | (
            EntityKind::Ellipse {
                minor_radius: a, ..
            },
            EntityKind::Ellipse {
                minor_radius: b, ..
            },
        )
        | (
            EntityKind::EllipticalArc {
                minor_radius: a, ..
            },
            EntityKind::EllipticalArc {
                minor_radius: b, ..
            },
        ) => *b = mix(*a, *b),
        _ => {}
    }
    kind
}

/// The entities of `solution` (the definition as it evaluated, solved)
/// that differ from `def`'s: a sketch output keeps them.
pub fn moved_entities(def: &SketchDef, solution: &SketchDef) -> Vec<Entity> {
    solution
        .entities
        .iter()
        .zip(&def.entities)
        .filter(|(new, old)| new.id == old.id && new.kind != old.kind)
        .map(|(new, _)| new.clone())
        .collect()
}

/// The definition with the entities the last evaluation moved (a sketch
/// output's `moved`) in place, or None when none applies. The stored
/// definition keeps linked projections, and what is constrained to them,
/// where the last edit left them; this is the sketch as it evaluated,
/// which queries show and edits start from. Moved entities the definition
/// no longer has as the same kind of entity on the same points, and fixed
/// ones outside linked projections, are left out. One kind change is
/// taken (mitcad#1794, [`crate::successor`]): a linked arc that followed
/// its source onto one whole circle is that circle about the same centre,
/// and its ends, which nothing else has, go with it (from the sketch's
/// entities and from the projections that list them).
pub fn with_moved(def: &SketchDef, moved: &[Entity]) -> Option<SketchDef> {
    let mut out: Option<SketchDef> = None;
    let mut loose: BTreeSet<EntityUid> = BTreeSet::new();
    for entity in moved {
        let Some(old) = def.entity(entity.id) else {
            continue;
        };
        let linked = || {
            def.projections
                .iter()
                .any(|p| p.entities.iter().any(|r| r.uid() == entity.id))
        };
        if let (
            EntityKind::Arc { center, start, end },
            EntityKind::Circle {
                center: circle_center,
                ..
            },
        ) = (&old.kind, &entity.kind)
            && center == circle_center
            && linked()
        {
            loose.extend([*start, *end]);
            if let Some(target) = out.get_or_insert_with(|| def.clone()).entity_mut(entity.id) {
                target.kind = entity.kind.clone();
            }
            continue;
        }
        if old.kind == entity.kind
            || old.kind.type_name() != entity.kind.type_name()
            || old.kind.points() != entity.kind.points()
            || (old.fixed && !linked())
        {
            continue;
        }
        if let Some(target) = out.get_or_insert_with(|| def.clone()).entity_mut(entity.id) {
            target.kind = entity.kind.clone();
        }
    }
    if let Some(sketch) = out.as_mut()
        && !loose.is_empty()
    {
        drop_loose_points(sketch, &loose);
    }
    out
}

/// Leaves out of `def` the points of `loose` that nothing in it has: no
/// curve ends on them, no constraint, dimension, pattern or text refers to
/// them, and at most one projection lists them (the ends of a linked arc
/// that became a circle, mitcad#1794). The projections stop listing those
/// that go.
fn drop_loose_points(def: &mut SketchDef, loose: &BTreeSet<EntityUid>) {
    let mut used: BTreeSet<EntityUid> = BTreeSet::new();
    for e in &def.entities {
        used.extend(e.kind.points());
    }
    for c in &def.constraints {
        used.extend(c.kind.refs().iter().map(|r| r.uid()));
    }
    for d in &def.dimensions {
        used.extend(d.kind.refs().iter().map(|r| r.uid()));
    }
    for p in &def.patterns {
        used.extend(p.entities.iter().map(|r| r.uid()));
        for copy in &p.copies {
            used.extend(copy.entities.iter().flat_map(|(a, b)| [a.uid(), b.uid()]));
        }
        if let super::pattern::PatternKind::Circular { center, .. } = &p.kind {
            used.insert(*center);
        }
        // A guide curve (mitcad#3525).
        used.extend(p.guide().map(|g| g.curve));
    }
    for t in &def.texts {
        used.extend(t.frame.iter().copied());
    }
    for id in loose {
        let listed = def
            .projections
            .iter()
            .filter(|p| p.entities.iter().any(|r| r.uid() == *id))
            .count();
        if listed > 1 {
            used.insert(*id);
        }
    }
    let gone: BTreeSet<EntityUid> = loose.difference(&used).copied().collect();
    if gone.is_empty() {
        return;
    }
    def.entities.retain(|e| !gone.contains(&e.id));
    for p in &mut def.projections {
        p.entities.retain(|r| !gone.contains(&r.uid()));
    }
    // Assembly projections (mitcad#3496) likewise.
    for p in &mut def.assembly_projections {
        p.entities.retain(|r| !gone.contains(&r.uid()));
    }
    def.assembly_projections.retain(|p| !p.entities.is_empty());
}

/// The entities of a projection with the points they use, in order:
/// each curve after its points, as [`entities`] makes them.
pub fn linked_entities(def: &SketchDef, projection: &Projection) -> Vec<Entity> {
    linked_entities_at(def, &positions(&def.entities), projection)
}

/// Where each entity id is first in `entities`, as [`SketchDef::entity`]
/// finds it.
fn positions(entities: &[Entity]) -> HashMap<EntityUid, usize> {
    let mut at = HashMap::with_capacity(entities.len());
    for (i, e) in entities.iter().enumerate() {
        at.entry(e.id).or_insert(i);
    }
    at
}

/// [`linked_entities`] with the entities' [`positions`] in `def`.
fn linked_entities_at(
    def: &SketchDef,
    at: &HashMap<EntityUid, usize>,
    projection: &Projection,
) -> Vec<Entity> {
    let mut out: Vec<Entity> = Vec::new();
    for r in &projection.entities {
        let Some(e) = at.get(&r.uid()).map(|&i| &def.entities[i]) else {
            continue;
        };
        if !out.iter().any(|o| o.id == e.id) {
            out.push(e.clone());
        }
    }
    out
}

/// The refs of entities, points included, for a projection record.
pub fn refs(entities: &[Entity]) -> Vec<Ref> {
    entities.iter().map(Entity::as_ref).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_xz() -> SketchFrame {
        SketchFrame {
            origin: [0.0; 3],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, -1.0],
        }
    }

    #[test]
    fn conics_project_to_circles_ellipses_or_lines() {
        // A circle in the XY plane seen from XY: a circle.
        let circle = Curve3::Conic {
            center: [1.0, 2.0, 5.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 3.0,
            minor: 3.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        let out = project(std::slice::from_ref(&circle), &SketchFrame::XY);
        assert_eq!(
            out,
            vec![Projected::Curve(Curve2::Circle {
                center: [1.0, 2.0],
                radius: 3.0,
                start: 0.0
            })]
        );
        // Seen edge on from XZ: a line across its diameter.
        let out = project(std::slice::from_ref(&circle), &frame_xz());
        let Projected::Curve(Curve2::Line { a, b }) = &out[0] else {
            panic!("{out:?}");
        };
        assert!((dist(*a, *b) - 6.0).abs() < 1e-9);
        // Tilted 60 degrees: an ellipse with half the minor radius.
        let tilted = Curve3::Conic {
            center: [1.0, 2.0, 5.0],
            normal: [0.0, (60f64).to_radians().sin(), (60f64).to_radians().cos()],
            x_axis: [1.0, 0.0, 0.0],
            major: 3.0,
            minor: 3.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        let Projected::Curve(Curve2::Ellipse { major, minor, .. }) =
            &project(&[tilted], &SketchFrame::XY)[0]
        else {
            panic!("an ellipse");
        };
        assert!((major - 3.0).abs() < 1e-9 && (minor - 1.5).abs() < 1e-9);
    }

    #[test]
    fn an_arc_seen_edge_on_reaches_its_exact_extreme() {
        // (mitcad#955) An arc in the XY plane from -50 to 70 degrees, seen
        // from XZ: the line from its far end to its exact top at 0 degrees,
        // not to the nearest of sampled points.
        let arc = Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 25.0,
            minor: 25.0,
            start: (-50f64).to_radians(),
            end: 70f64.to_radians(),
            closed: false,
        };
        let out = project(std::slice::from_ref(&arc), &frame_xz());
        let Projected::Curve(Curve2::Line { a, b }) = &out[0] else {
            panic!("{out:?}");
        };
        let (lo, hi) = (a[0].min(b[0]), a[0].max(b[0]));
        assert!((hi - 25.0).abs() < 1e-12, "{out:?}");
        assert!(
            (lo - 25.0 * 70f64.to_radians().cos()).abs() < 1e-12,
            "{out:?}"
        );
    }
}
