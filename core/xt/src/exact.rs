// SPDX-License-Identifier: MIT
//! Geometry the file defines implicitly, evaluated exactly (metres, on the
//! file's nodes; mitcad#2929):
//! - the foot of a point on a surface (the surface's point nearest it), by
//!   Newton's method from a start, or from the nearest point of a grid over
//!   the surface's parameters (closed forms for the analytic surfaces);
//! - an intersection curve between its chart's points. The format defines
//!   its point at a parameter between two chart points as where its two
//!   surfaces meet the plane normal to their chord through the chord's
//!   point there. The chart itself is a coarse chordal approximation (its
//!   stored chordal error reaches millimetres in the corpus), so a curve
//!   through the chart's points alone strays from both surfaces between
//!   them: a blend's spine then lies off its supports, an edge off its
//!   faces. Past a B-surface's or a swept surface's range the surfaces
//!   are continued as the file does, linearly from their nearest point
//!   within it ([`crate::geom`]): charts run there;
//! - the parameter of an intersection curve (its chart's: from the chart's
//!   base parameter and scale, and the angles between the curve's tangents
//!   and the chords);
//! - a rolling-ball blend's point: the ball's centre on the spine at u, on
//!   the arc between its contacts with the two supports at the fraction v.
//!
//! Each returns None where a surface cannot be evaluated (blends, blend
//! boundaries, foreign geometry) or the solution is not found; the caller
//! then says so or keeps the chart's points.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::geom::{
    Eval, SurfaceData, SurfaceDerivatives, add, cross, dot, offset_normal, scale, sub, unit,
};
use crate::profile;
use crate::read::{NodeMap, NodeRef, Value, XtFile};
use crate::schema::node;

/// A surface's point nearest a point, the surface's parameters and its
/// unit normal there, and the surface's derivatives there when the point and
/// normal come from one exact evaluation of them (a B-surface within its
/// ranges, a plane, cylinder, cone, sphere or torus): an offset of the
/// surface takes its own point and normal there from them (mitcad#4693).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Foot {
    pub uv: [f64; 2],
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub d: Option<SurfaceDerivatives>,
}

/// The parameter box a foot is searched in: each parameter's bounds when
/// it has them (a B-surface's, a swept or spun surface's curve's).
#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: [f64; 2],
    hi: [f64; 2],
    bounded: [bool; 2],
}

/// How the foot of a point on a surface node is found, read from the node
/// once ([`Exact::plan`]: each foot looked the node, its type, its box, a
/// tube's range and spine and an offset's basis up by name, several field
/// lookups on each of the millions of feet of a part of many blends,
/// mitcad#4693).
#[derive(Clone, Copy)]
enum Plan<'a> {
    /// A rolling-ball blend as the tube its ball sweeps
    /// ([`Exact::tube`]): its spine and radius.
    Tube(NodeRef<'a>, f64),
    /// Another surface the reader evaluates: its node type, its parameter
    /// box and, for an offset surface with a basis, that basis.
    Surface {
        kind: u16,
        bounds: Bounds,
        offset: Option<OffsetPlan>,
    },
}

/// An offset surface's basis node, the basis's node type (where the node is
/// there) and the offset with the surface's sense (where its data is read).
#[derive(Clone, Copy)]
struct OffsetPlan {
    basis: u32,
    basis_kind: Option<u16>,
    offset: Option<f64>,
}

/// A rolling-ball blend node's fields that its points need, read once
/// ([`Exact::blend_plan`]: looked up by name for each blend point,
/// mitcad#4693): its radius, supports, spine, each support's cliff edge
/// ([`Exact::edge_of`]) and whether the spine runs backwards.
#[derive(Clone, Copy)]
struct BlendPlan<'a> {
    radius: f64,
    supports: [u32; 2],
    spine: NodeRef<'a>,
    edges: [Option<NodeRef<'a>>; 2],
    backwards: bool,
}

/// Where a Newton search for a foot began and the surface's exact
/// derivatives there, when it took them there ([`Exact::newton_foot`]): an
/// offset's foot takes the point of its start from them
/// ([`Exact::offset_point`], mitcad#4693).
type Began = ([f64; 2], SurfaceDerivatives);

/// An intersection curve's chart: its points and their parameters.
struct Chart {
    points: Vec<[f64; 3]>,
    params: Vec<f64>,
    surfaces: [u32; 2],
}

/// A blend's contact line with one of its supports: the support, the
/// blend's spine and radius ([`Exact::contact_line`]).
pub(crate) struct ContactLine<'a> {
    support: u32,
    spine: NodeRef<'a>,
    radius: f64,
}

/// Where the iterations of a curve or a blend's points start: the last
/// point's feet (their parameters), so that each next one converges in a
/// few steps.
#[derive(Default)]
pub(crate) struct Warm {
    spine: [Option<[f64; 2]>; 2],
    contacts: [Option<[f64; 2]>; 2],
}

/// How close (metres) a point is taken to lie on a surface, and the
/// iterations' end: well below the import's tolerance (0.01 mm).
const ON: f64 = 1e-9;
/// The step of the differences that give the derivatives.
const H: f64 = 1e-6;
/// The sagitta (metres) a span of the refined curve may keep: with it the
/// cubic through the points lies within micrometres of the curve.
const SPAN_SAGITTA: f64 = 2e-5;
/// The fewest parts a refined curve is made of, over all its spans: a short
/// curve of one span whose bend asked for its middle only (two parts) came
/// out 10 µm off its surfaces between the points, the interpolation through
/// three points having no more to go by (mitcad#2929, a plane cutting a
/// torus along 3.7 mm).
const MIN_PARTS: usize = 8;
/// The most points put into one span of a chart.
const MAX_PER_SPAN: usize = 16;

/// A foot found on an intersection curve: the point and its feet on the
/// curve's two surfaces (a search from it starts with them, not searched
/// again: mitcad#4693).
type LastFoot = ([f64; 3], [Foot; 2]);

/// An intersection's refined points ([`Exact::intersection_points`]) with
/// what they were found from: its points, terminators and closedness.
struct Refined {
    points: Vec<[f64; 3]>,
    terminated: [bool; 2],
    closed: bool,
    out: Option<Vec<[f64; 3]>>,
}

/// What an intersection's continuation ([`Exact::continue_intersection`])
/// was found from: the curve node, the end, the point before it, the step
/// and the length.
type ContinuedFrom = (u32, [u64; 3], [u64; 3], u64, u64);

pub(crate) struct Exact<'a> {
    pub eval: Eval<'a>,
    charts: RefCell<NodeMap<u32, Option<Rc<Chart>>>>,
    /// Per intersection curve node, the last foot found on it and its feet
    /// on its two surfaces: where the next foot's search starts when nearer
    /// than the chart's points ([`Exact::curve_foot`]).
    last_foot: RefCell<NodeMap<u32, LastFoot>>,
    /// Per intersection curve node, its refined points: an edge's curve, a
    /// cliff-edge blend's edge (for each of the blend's faces and each
    /// blend it supports) and a spine are often one curve, refined once
    /// (mitcad#4516: three parts refined the same curves again and again,
    /// most of 14 minutes of reading).
    refined: RefCell<NodeMap<u32, Refined>>,
    /// Intersections' continuations past their ends, by what they were
    /// found from.
    continued: RefCell<HashMap<ContinuedFrom, Vec<[f64; 3]>>>,
    /// Per surface node, its parameter box ([`Exact::bounds`]).
    bounds: RefCell<NodeMap<u32, Option<Bounds>>>,
    /// Per surface node, how a foot on it is found ([`Exact::plan`]).
    plans: RefCell<NodeMap<u32, Option<Plan<'a>>>>,
    /// Per blend node, the fields its points need ([`Exact::blend_plan`]).
    blends: RefCell<NodeMap<u32, Option<BlendPlan<'a>>>>,
}

fn solve3(rows: [[f64; 3]; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let det = dot(rows[0], cross(rows[1], rows[2]));
    if det.abs() < 1e-12 {
        return None;
    }
    // Cramer's rule by the rows' cross products.
    let c0 = cross(rows[1], rows[2]);
    let c1 = cross(rows[2], rows[0]);
    let c2 = cross(rows[0], rows[1]);
    Some(scale(
        add(add(scale(c0, rhs[0]), scale(c1, rhs[1])), scale(c2, rhs[2])),
        1.0 / det,
    ))
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    add(a, scale(sub(b, a), t))
}

/// A blend node's range as the file holds it (not copied: asked on each
/// foot on a ball's tube and each blend point's supports, mitcad#4693).
fn range_of<'n>(blend: NodeRef<'n>) -> &'n [f64] {
    match blend.get("range") {
        Some(Value::Reals(v)) => v,
        Some(Value::Real(v)) => std::slice::from_ref(v),
        _ => &[],
    }
}

/// A node's pointers field as the file holds it (`NodeRef::ptrs` without its
/// copy: an intersection's surfaces are asked on each foot on it, a blend's
/// supports on each of its points, mitcad#4693).
fn ptrs_of<'n>(n: NodeRef<'n>, name: &str) -> &'n [u32] {
    match n.get(name) {
        Some(Value::Ptrs(p)) => p,
        Some(Value::Ptr(p)) => std::slice::from_ref(p),
        _ => &[],
    }
}

impl<'a> Exact<'a> {
    pub(crate) fn new(file: &'a XtFile) -> Exact<'a> {
        Exact {
            eval: Eval::new(file),
            charts: RefCell::default(),
            last_foot: RefCell::default(),
            refined: RefCell::default(),
            continued: RefCell::default(),
            bounds: RefCell::default(),
            plans: RefCell::default(),
            blends: RefCell::default(),
        }
    }

    fn node(&self, i: u32) -> Option<NodeRef<'a>> {
        self.eval.file.node(i)
    }

    /// The foot of p on the surface node, from `start` (its parameters near
    /// the foot) or searched.
    pub(crate) fn foot(&self, surface: u32, p: [f64; 3], start: Option<[f64; 2]>) -> Option<Foot> {
        self.foot_searched(surface, p, start).map(|(f, _)| f)
    }

    /// [`Exact::foot`] with where its Newton search began and the
    /// surface's exact derivatives there, when it took them there.
    fn foot_searched(
        &self,
        surface: u32,
        p: [f64; 3],
        start: Option<[f64; 2]>,
    ) -> Option<(Foot, Option<Began>)> {
        let (kind, bounds, offset_plan) = match self.plan(surface)? {
            Plan::Tube(spine, r) => {
                let _p = profile::scope("foot.tube");
                return self.tube_foot(spine, r, p, start).map(|f| (f, None));
            }
            Plan::Surface {
                kind,
                bounds,
                offset,
            } => (kind, bounds, offset),
        };
        let _p = profile::scope(profile::foot_on(kind));
        // An analytic surface's foot in closed form (`foot_start`), its
        // angles the period nearest the start's: the search then only
        // confirms it (mitcad#2929: tori, planes and cylinders searched from
        // the last foot took several steps each).
        let periodic: [bool; 2] = match kind {
            node::CYLINDER | node::CONE | node::SPHERE => [true, false],
            node::TORUS => [true, true],
            _ => [false, false],
        };
        let analytic = matches!(
            kind,
            node::PLANE | node::CYLINDER | node::CONE | node::SPHERE | node::TORUS
        );
        let start = match start {
            Some(uv) if analytic => match self.foot_start(surface, p, &bounds) {
                Some(mut closed) if closed.iter().all(|x| x.is_finite()) => {
                    for k in 0..2 {
                        if periodic[k] {
                            let tau = std::f64::consts::TAU;
                            closed[k] += tau * ((uv[k] - closed[k]) / tau).round();
                        }
                    }
                    closed
                }
                _ => uv,
            },
            Some(uv) => uv,
            None => self.foot_start(surface, p, &bounds)?,
        };
        // An offset surface's foot is its basis's at the same parameters (p
        // lies on the basis's normal there, which is the offset's), found
        // without the offset's normal by differences, in whose noise the
        // search on the offset stalled (a quarter of such searches ran to
        // their cap, most of a part's reading time, and some stopped up to
        // 9 µm off the foot: mitcad#2929). The basis's search may also end
        // on its far side (an inward offset of a closed section: the point
        // the other way round, 7 mm off), a point no nearer than where the
        // search started (within a micrometre, a tenth of the import's
        // tolerance: where it started at the foot already the two differ by
        // the offset's own normal by differences, nanometres on an offset of
        // 9.5 mm, and within a nanometre a part read three times as long):
        // then the search on the offset decides.
        if let Some(OffsetPlan {
            basis,
            basis_kind,
            offset,
        }) = offset_plan
            && let Some((f, began)) = self.foot_searched(basis, p, Some(start))
        {
            // An analytic basis offset inwards by more than its radius (a
            // torus's tube of less than a ball of 9.5 mm about it) turns
            // over: the offset's foot is then the basis's point opposite its
            // nearest, round the tube or the axis (mitcad#2929).
            let opposite = match basis_kind {
                Some(node::TORUS) => Some([f.uv[0], f.uv[1] + std::f64::consts::PI]),
                Some(node::CYLINDER) => Some([f.uv[0] + std::f64::consts::PI, f.uv[1]]),
                Some(node::SPHERE) => Some([f.uv[0] + std::f64::consts::PI, -f.uv[1]]),
                _ => None,
            };
            // The offset's point and normal at the basis's foot from the
            // basis's derivatives there, which the basis's search ended on,
            // as the offset's evaluation takes them (the same values to the
            // last bit; evaluated again there, a basis's derivatives twice
            // more for each foot on an offset, which the spines of blends
            // run on: mitcad#4693); else evaluated.
            let exact = f.d.zip(offset);
            let mut best: Option<([f64; 2], [f64; 3], bool)> = None;
            for (uv, at_foot) in std::iter::once((f.uv, true)).chain(opposite.map(|o| (o, false))) {
                let point = match exact {
                    Some((d, offset)) if at_foot => d.normal().map(|n| add(d.s, scale(n, offset))),
                    _ => None,
                }
                .or_else(|| self.eval.surface_point(surface, uv[0], uv[1]));
                if let Some(point) = point
                    && best.is_none_or(|(_, b, _)| dist(p, point) < dist(p, b))
                {
                    best = Some((uv, point, at_foot));
                }
            }
            // A foot within a micrometre of p is no farther than the start's
            // point plus that micrometre whatever that point is: the start's
            // point is then not evaluated (once more the basis's derivatives,
            // for each foot on an offset of the points that lie on it, which
            // the last steps of a meeting of a blend's spine's offsets are:
            // mitcad#4693). Else the start's point is taken from the basis's
            // derivatives there where its search began with them
            // ([`Exact::offset_point`]: the first steps of such a meeting,
            // whose points lie off the offsets).
            if let Some((uv, point, at_foot)) = best
                && (dist(p, point) <= 1e-6
                    || self
                        .offset_point(surface, start, began, offset)
                        .is_some_and(|at_start| dist(p, point) <= dist(p, at_start) + 1e-6))
            {
                let normal = match exact {
                    Some((d, offset)) if at_foot => offset_normal(&d, offset),
                    _ => None,
                };
                let normal = match normal {
                    Some(n) => n,
                    None => self.eval.surface_normal(surface, uv[0], uv[1])?,
                };
                return Some((
                    Foot {
                        uv,
                        point,
                        normal,
                        d: None,
                    },
                    None,
                ));
            }
        }
        self.newton_foot(surface, p, start, &bounds)
    }

    /// An offset surface node's point at `uv`: from its basis's derivatives
    /// there where the basis's search began at `uv` with them (`began`), as
    /// the offset's evaluation takes it (`geom::Eval::surface_point`: the
    /// basis's point out along its normal by the offset, the same values to
    /// the last bit), else evaluated.
    fn offset_point(
        &self,
        surface: u32,
        uv: [f64; 2],
        began: Option<Began>,
        offset: Option<f64>,
    ) -> Option<[f64; 3]> {
        if let (Some((at, d)), Some(offset)) = (began, offset)
            && at.map(f64::to_bits) == uv.map(f64::to_bits)
            && let Some(n) = d.normal()
        {
            return Some(add(d.s, scale(n, offset)));
        }
        self.eval.surface_point(surface, uv[0], uv[1])
    }

    /// How a foot on a surface node is found (read once; None where the
    /// reader cannot evaluate the surface, as [`Exact::foot`] then gives).
    fn plan(&self, surface: u32) -> Option<Plan<'a>> {
        if let Some(plan) = self.plans.borrow().get(&surface) {
            return *plan;
        }
        let plan = self.plan_anew(surface);
        self.plans.borrow_mut().insert(surface, plan);
        plan
    }

    fn plan_anew(&self, surface: u32) -> Option<Plan<'a>> {
        if let Some((spine, r)) = self.tube(surface) {
            return Some(Plan::Tube(spine, r));
        }
        let s = self.node(surface)?;
        let kind = s.node_type();
        let bounds = self.bounds(surface)?;
        let offset = if kind == node::OFFSET_SURF {
            s.ptr("surface").map(|basis| OffsetPlan {
                basis,
                basis_kind: self.node(basis).map(|b| b.node_type()),
                offset: match self.eval.surface_data(surface).as_deref() {
                    Some(SurfaceData::Offset { offset, .. }) => Some(*offset),
                    _ => None,
                },
            })
        } else {
            None
        };
        Some(Plan::Surface {
            kind,
            bounds,
            offset,
        })
    }

    /// A rolling-ball blend node's fields for its points (read once; None
    /// where [`Exact::blend_point`] gives none whatever the point: no node,
    /// no radius, not two supports or no spine).
    fn blend_plan(&self, blend: u32) -> Option<BlendPlan<'a>> {
        if let Some(plan) = self.blends.borrow().get(&blend) {
            return *plan;
        }
        let plan = self.blend_plan_anew(blend);
        self.blends.borrow_mut().insert(blend, plan);
        plan
    }

    fn blend_plan_anew(&self, blend: u32) -> Option<BlendPlan<'a>> {
        let n = self.node(blend)?;
        let radius = range_of(n).iter().map(|x| x.abs()).fold(0.0, f64::max);
        let supports = ptrs_of(n, "surface");
        if radius <= 0.0 || supports.len() != 2 {
            return None;
        }
        let supports = [supports[0], supports[1]];
        let spine = n.to("spine")?;
        Some(BlendPlan {
            radius,
            supports,
            spine,
            edges: supports.map(|s| self.edge_of(s)),
            backwards: spine.char("sense") == Some('-'),
        })
    }

    /// A rolling-ball blend node as the tube its ball sweeps (the blend's
    /// surface is part of it): its spine and radius. A cliff-edge blend's
    /// spine is where a plane meets such a tube about the cliff's edge.
    fn tube(&self, surface: u32) -> Option<(NodeRef<'a>, f64)> {
        let s = self.node(surface)?;
        if s.node_type() != node::BLENDED_EDGE {
            return None;
        }
        let r = range_of(s).iter().map(|x| x.abs()).fold(0.0, f64::max);
        (r > 0.0).then_some(())?;
        Some((s.to("spine")?, r))
    }

    /// The edge of a cliff-edge blend's support that is a blend of no
    /// extent (its range [0, 0]): its spine.
    fn edge_of(&self, surface: u32) -> Option<NodeRef<'a>> {
        let s = self.node(surface)?;
        if s.node_type() != node::BLENDED_EDGE {
            return None;
        }
        let range = range_of(s);
        (!range.is_empty() && range.iter().all(|r| *r == 0.0)).then_some(())?;
        s.to("spine")
    }

    /// The foot of p on the tube of radius r about a spine: out from the
    /// spine's point nearest p (its parameter the foot's first, `start`'s
    /// first where the search starts).
    fn tube_foot(
        &self,
        spine: NodeRef<'a>,
        r: f64,
        p: [f64; 3],
        start: Option<[f64; 2]>,
    ) -> Option<Foot> {
        let (t, c) = self.curve_foot(spine, p, start.map(|uv| uv[0]))?;
        let w = sub(p, c);
        let len = dot(w, w).sqrt();
        if len <= 0.0 {
            return None;
        }
        let normal = scale(w, 1.0 / len);
        Some(Foot {
            uv: [t, 0.0],
            point: add(c, scale(normal, r)),
            normal,
            d: None,
        })
    }

    /// The point of a curve node nearest p (an intersection's exactly on
    /// both its surfaces).
    pub(crate) fn nearest_on_curve(&self, c: NodeRef<'_>, p: [f64; 3]) -> Option<[f64; 3]> {
        self.curve_foot(self.node(c.index())?, p, None)
            .map(|(_, x)| x)
    }

    /// The point of a curve node nearest p and its parameter (an
    /// intersection's: none, 0): Newton's method from `start` or from the
    /// nearest of points along the curve; on an intersection the point
    /// where the plane through p normal to the curve's tangent meets it,
    /// the tangent taken again there until it stays.
    fn curve_foot(
        &self,
        c: NodeRef<'a>,
        p: [f64; 3],
        start: Option<f64>,
    ) -> Option<(f64, [f64; 3])> {
        let _p = profile::scope("curve_foot");
        match c.node_type() {
            node::TRIMMED_CURVE => self.curve_foot(c.to("basis_curve")?, p, start),
            node::LINE => {
                let o = c.vector("pvec")?;
                let d = c.vector("direction")?;
                let t = dot(sub(p, o), d) / dot(d, d);
                Some((t, add(o, scale(d, t))))
            }
            node::INTERSECTION => {
                let surfaces = self.intersection_surfaces(c)?;
                // The chart's points as the file holds them (not copied on
                // each of the many feet a blend's spine gives).
                let chart: &[[f64; 3]] = match c.to("chart")?.get("hvec")? {
                    Value::Vectors(v) => v,
                    Value::Vector(v) => std::slice::from_ref(v),
                    _ => return None,
                };
                // The nearest, the first of equally near ones, each point's
                // distance taken once (not twice for each comparison: a scan
                // of the whole chart for each foot on the curve, mitcad#4693).
                let mut nearest: Option<([f64; 3], f64)> = None;
                for &q in chart {
                    let d = dist(q, p);
                    if nearest.is_none_or(|(_, e)| d.total_cmp(&e).is_lt()) {
                        nearest = Some((q, d));
                    }
                }
                let (mut x, near) = nearest?;
                let mut feet = [None, None];
                // The surfaces' feet at x where they are known: the last
                // foot's, then those the step's meeting found at its point
                // (searched again from themselves, two more feet each step,
                // each on a spine's support an offset, on a tube a search
                // on its own spine: mitcad#4693).
                let mut at_x: Option<[Foot; 2]> = None;
                // From the last foot found on the curve where it is nearer
                // (the feet on a ball's tube about its spine come one after
                // another along the spine; each search from the chart's
                // points, with the surfaces' feet searched afresh, took most
                // of a part's 36 minutes of reading: mitcad#2929).
                if let Some(&(last, last_feet)) = self.last_foot.borrow().get(&c.index())
                    && dist(last, p) < near
                {
                    x = last;
                    feet = last_feet.map(|f| Some(f.uv));
                    at_x = Some(last_feet);
                }
                // Each step takes the curve's point in the plane through p
                // normal to its tangent at the iterate, met from the iterate
                // moved into that plane. Far from the curve (as far as its
                // radius of curvature: a ball's tube about a spine that
                // bends as tightly as the ball is large) those steps swing
                // to and fro about the foot, or away (mitcad#2929: no foot
                // 10 mm from a spine, and a blend's contact lines kept their
                // charts' chords, which crossed a face's other edges): the
                // step is then taken by the secant of the steps' lengths
                // along the first tangent, the point there met in the plane
                // normal to it.
                let mut axis: Option<([f64; 3], [f64; 3])> = None;
                let mut before: Option<(f64, f64)> = None;
                for _ in 0..30 {
                    let [f0, f1] = match at_x.take() {
                        Some(known) => known,
                        None => [
                            self.foot(surfaces[0], x, feet[0])?,
                            self.foot(surfaces[1], x, feet[1])?,
                        ],
                    };
                    feet = [Some(f0.uv), Some(f1.uv)];
                    let tangent = cross(f0.normal, f1.normal);
                    if dot(tangent, tangent) <= 0.0 {
                        return None;
                    }
                    let d = unit(tangent);
                    let into_plane = add(x, scale(d, dot(sub(p, x), d)));
                    let (mut next, mut next_feet) =
                        self.meet_with_feet(surfaces, p, d, into_plane, &mut feet)?;
                    let (x0, t0) = *axis.get_or_insert((x, d));
                    let at = dot(sub(x, x0), t0);
                    let step = dot(sub(next, x), t0);
                    // Not where the step itself is below a nanometre: the
                    // foot is found, and the secant's point is the same
                    // within it (a meeting more, two feet or more, on the
                    // last step of each foot on the curve: mitcad#4693).
                    if let Some((at_before, step_before)) = before
                        && step != step_before
                        && dist(next, x) >= ON
                    {
                        let target = at - step * (at - at_before) / (step - step_before);
                        let wanted = add(x0, scale(t0, target));
                        let start = add(next, scale(t0, target - (at + step)));
                        let mut tried = feet;
                        if let Some((y, y_feet)) =
                            self.meet_with_feet(surfaces, wanted, t0, start, &mut tried)
                            && dist(y, p) <= dist(next, p) + ON
                        {
                            next = y;
                            next_feet = y_feet;
                            feet = tried;
                        }
                    }
                    before = Some((at, step));
                    let moved = dist(next, x);
                    x = next;
                    at_x = Some(next_feet);
                    if moved < ON {
                        self.last_foot
                            .borrow_mut()
                            .insert(c.index(), (x, next_feet));
                        return Some((0.0, x));
                    }
                }
                None
            }
            _ => {
                let (a, b, bounded) = self.curve_range(c.index())?;
                let at = |t: f64| self.eval.curve_point(c.index(), t);
                let mut t = match start {
                    Some(t) => t,
                    None => {
                        let n = 64;
                        let mut best: Option<(f64, f64)> = None;
                        for i in 0..=n {
                            let t = a + (b - a) * f64::from(i) / f64::from(n);
                            let d = dist(at(t)?, p);
                            if best.is_none_or(|(e, _)| d < e) {
                                best = Some((d, t));
                            }
                        }
                        best?.1
                    }
                };
                for _ in 0..40 {
                    let (q, qp, qn) = (at(t)?, at(t + H)?, at(t - H)?);
                    let d1 = scale(sub(qp, qn), 0.5 / H);
                    let d2 = scale(add(sub(qp, scale(q, 2.0)), qn), 1.0 / (H * H));
                    let w = sub(q, p);
                    let mut f1 = dot(d1, d1) + dot(w, d2);
                    if f1 <= 0.0 {
                        f1 = dot(d1, d1);
                    }
                    if f1 <= 0.0 {
                        return None;
                    }
                    let mut next = t - dot(w, d1) / f1;
                    if bounded {
                        next = next.clamp(a, b);
                    }
                    let moved = (next - t).abs() * dot(d1, d1).sqrt();
                    t = next;
                    if moved < ON * 1e-2 {
                        break;
                    }
                }
                Some((t, at(t)?))
            }
        }
    }

    /// The parameter box of a surface node (found once: each foot's search
    /// asks for it).
    fn bounds(&self, surface: u32) -> Option<Bounds> {
        if let Some(b) = self.bounds.borrow().get(&surface) {
            return *b;
        }
        let b = self.bounds_anew(surface);
        self.bounds.borrow_mut().insert(surface, b);
        b
    }

    fn bounds_anew(&self, surface: u32) -> Option<Bounds> {
        let _p = profile::scope("bounds");
        let s = self.node(surface)?;
        let open = Bounds {
            lo: [f64::NEG_INFINITY; 2],
            hi: [f64::INFINITY; 2],
            bounded: [false; 2],
        };
        Some(match s.node_type() {
            node::PLANE | node::CYLINDER | node::CONE | node::SPHERE | node::TORUS => open,
            node::B_SURFACE => {
                // The surface goes on past its ranges
                // (`geom::NurbsSurface::eval_continued`): they are only
                // where a foot's search starts.
                let n = self.eval.nurbs_surface(s.to("nurbs")?)?;
                let (u0, u1) = n.u_range();
                let (v0, v1) = n.v_range();
                Bounds {
                    lo: [u0, v0],
                    hi: [u1, v1],
                    bounded: [false, false],
                }
            }
            node::SWEPT_SURF | node::SPUN_SURF => {
                let swept = s.node_type() == node::SWEPT_SURF;
                let curve = if swept {
                    s.ptr("section")?
                } else {
                    s.ptr("profile")?
                };
                let (a, b, bounded) = self.curve_range(curve)?;
                // A swept surface's B-curve section goes on past its range
                // along its end's tangent (`geom::Nurbs::eval_continued`):
                // its range is only where a foot's search starts.
                let continued =
                    swept && self.node(curve).map(|c| c.node_type()) == Some(node::B_CURVE);
                Bounds {
                    lo: [a, f64::NEG_INFINITY],
                    hi: [b, f64::INFINITY],
                    bounded: [bounded && !continued, false],
                }
            }
            node::OFFSET_SURF => self.bounds(s.ptr("surface")?)?,
            _ => return None,
        })
    }

    /// A surface node's parameter ranges past which the file continues it
    /// (a B-surface's knot domain, a swept surface's B-curve section's
    /// range): the lows, the highs, and which of them a point may lie past
    /// (not a periodic direction's). None for surfaces without such ranges.
    fn range_box(&self, surface: u32) -> Option<([f64; 2], [f64; 2], [bool; 2])> {
        let s = self.node(surface)?;
        match s.node_type() {
            node::B_SURFACE => {
                let n = self.eval.nurbs_surface(s.to("nurbs")?)?;
                let (u0, u1) = n.u_range();
                let (v0, v1) = n.v_range();
                Some(([u0, v0], [u1, v1], [!n.u_periodic, !n.v_periodic]))
            }
            node::SWEPT_SURF => {
                let section = s.ptr("section")?;
                if self.node(section)?.node_type() != node::B_CURVE {
                    return None;
                }
                let (a, b, bounded) = self.curve_range(section)?;
                Some(([a, f64::NEG_INFINITY], [b, f64::INFINITY], [bounded, false]))
            }
            _ => None,
        }
    }

    /// A curve node's parameter range for a search over it, and whether
    /// it bounds the parameter (a closed curve's does not).
    fn curve_range(&self, curve: u32) -> Option<(f64, f64, bool)> {
        let c = self.node(curve)?;
        match c.node_type() {
            node::B_CURVE => {
                let n = self.eval.nurbs_curve(c.to("nurbs")?)?;
                let (a, b) = n.range();
                Some((a, b, !n.periodic))
            }
            node::CIRCLE | node::ELLIPSE => Some((0.0, std::f64::consts::TAU, false)),
            node::TRIMMED_CURVE => {
                let (p1, p2) = (c.real("parm_1")?, c.real("parm_2")?);
                Some((p1.min(p2), p1.max(p2), true))
            }
            _ => None,
        }
    }

    /// Where Newton's method starts for the foot of p: the closed form on
    /// an analytic surface, else the nearest point of a grid.
    fn foot_start(&self, surface: u32, p: [f64; 3], bounds: &Bounds) -> Option<[f64; 2]> {
        let _p = profile::scope("foot_start");
        let s = self.node(surface)?;
        let angle = |q: [f64; 3], x: [f64; 3], y: [f64; 3]| dot(q, y).atan2(dot(q, x));
        // The analytic surfaces' frames as their evaluation reads them once
        // (mitcad#4516: looked up by name for each of millions of feet).
        match s.node_type() {
            node::PLANE | node::CYLINDER | node::CONE | node::SPHERE | node::TORUS => {
                Some(match &*self.eval.surface_data(surface)? {
                    SurfaceData::Plane { origin, x, y } => {
                        let q = sub(p, *origin);
                        [dot(q, *x), dot(q, *y)]
                    }
                    SurfaceData::Cylinder {
                        origin, axis, x, y, ..
                    } => {
                        let q = sub(p, *origin);
                        [angle(q, *x, *y), dot(q, *axis)]
                    }
                    SurfaceData::Cone {
                        origin,
                        axis,
                        x,
                        y,
                        radius,
                        tan,
                    } => {
                        let (a, tan) = (*axis, *tan);
                        let q = sub(p, *origin);
                        let z = dot(q, a);
                        let rho = dist(q, scale(a, z));
                        let v = (tan * (rho - radius) + z) / (1.0 + tan * tan);
                        [angle(q, *x, *y), v]
                    }
                    SurfaceData::Sphere {
                        centre, axis, x, y, ..
                    } => {
                        let a = *axis;
                        let q = sub(p, *centre);
                        let z = dot(q, a);
                        [angle(q, *x, *y), z.atan2(dist(q, scale(a, z)))]
                    }
                    SurfaceData::Torus {
                        centre,
                        axis,
                        x,
                        y,
                        major,
                        ..
                    } => {
                        let a = *axis;
                        let q = sub(p, *centre);
                        let radial = unit(sub(q, scale(a, dot(q, a))));
                        let w = sub(q, scale(radial, *major));
                        [angle(q, *x, *y), dot(w, a).atan2(dot(w, radial))]
                    }
                    _ => return None,
                })
            }
            node::B_SURFACE => {
                let n = 12;
                let mut best: Option<(f64, [f64; 2])> = None;
                for i in 0..=n {
                    for j in 0..=n {
                        let u = bounds.lo[0] + (bounds.hi[0] - bounds.lo[0]) * i as f64 / n as f64;
                        let v = bounds.lo[1] + (bounds.hi[1] - bounds.lo[1]) * j as f64 / n as f64;
                        let d = dist(self.eval.surface_point(surface, u, v)?, p);
                        if best.is_none_or(|(b, _)| d < b) {
                            best = Some((d, [u, v]));
                        }
                    }
                }
                best.map(|(_, uv)| uv)
            }
            node::SWEPT_SURF | node::SPUN_SURF => {
                let swept = s.node_type() == node::SWEPT_SURF;
                let curve = if swept {
                    s.ptr("section")?
                } else {
                    s.ptr("profile")?
                };
                let n = 48;
                let mut best: Option<(f64, [f64; 2])> = None;
                for i in 0..=n {
                    let u = bounds.lo[0] + (bounds.hi[0] - bounds.lo[0]) * i as f64 / n as f64;
                    let c = self.eval.curve_point(curve, u)?;
                    let v = if swept {
                        let w = s.vector("sweep")?;
                        dot(sub(p, c), w) / dot(w, w)
                    } else {
                        // The turn about the axis from the profile's point
                        // to p's half-plane.
                        let base = s.vector("base")?;
                        let a = unit(s.vector("axis")?);
                        let rc = sub(sub(c, base), scale(a, dot(sub(c, base), a)));
                        let rp = sub(sub(p, base), scale(a, dot(sub(p, base), a)));
                        dot(cross(rc, rp), a).atan2(dot(rc, rp))
                    };
                    let d = dist(self.eval.surface_point(surface, u, v)?, p);
                    if best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, [u, v]));
                    }
                }
                best.map(|(_, uv)| uv)
            }
            node::OFFSET_SURF => {
                let basis = s.ptr("surface")?;
                let b = self.bounds(basis)?;
                self.foot_start(basis, p, &b)
            }
            _ => None,
        }
    }

    /// Newton's method on the squared distance from p, the derivatives exact
    /// where the surface has them, else by differences, within the
    /// surface's bounds; with where it began and the exact derivatives
    /// there when it took them there.
    fn newton_foot(
        &self,
        surface: u32,
        p: [f64; 3],
        start: [f64; 2],
        b: &Bounds,
    ) -> Option<(Foot, Option<Began>)> {
        let _p = profile::scope("newton");
        let at = |u: f64, v: f64| self.eval.surface_point(surface, u, v);
        // The surface's data looked up once for all the steps
        // (`Eval::surface_derivatives` on it).
        let data = self.eval.surface_data(surface);
        let exact_at = |u: f64, v: f64| data.as_deref().and_then(|d| d.derivatives(u, v));
        let clamp = |uv: [f64; 2]| {
            let bound = |k: usize| {
                if b.bounded[k] {
                    uv[k].clamp(b.lo[k], b.hi[k])
                } else {
                    uv[k]
                }
            };
            [bound(0), bound(1)]
        };
        // A B-surface's point and derivatives within its ranges from one
        // evaluation of them, past them its continuation's from three (and
        // an analytic surface's in closed form: `Eval::surface_derivatives`),
        // else by the differences of nine points (mitcad#4610: the
        // differences' points were most of the reading time of parts of
        // many blends; mitcad#4693: past a B-surface's ranges, where the
        // spines of blends run, still so until round 7).
        let differences = |u: f64, v: f64| -> Option<SurfaceDerivatives> {
            let s = at(u, v)?;
            let (sup, sun) = (at(u + H, v)?, at(u - H, v)?);
            let (svp, svn) = (at(u, v + H)?, at(u, v - H)?);
            Some(SurfaceDerivatives {
                s,
                su: scale(sub(sup, sun), 0.5 / H),
                sv: scale(sub(svp, svn), 0.5 / H),
                suu: scale(add(sub(sup, scale(s, 2.0)), sun), 1.0 / (H * H)),
                svv: scale(add(sub(svp, scale(s, 2.0)), svn), 1.0 / (H * H)),
                suv: scale(
                    sub(
                        sub(at(u + H, v + H)?, at(u + H, v - H)?),
                        sub(at(u - H, v + H)?, at(u - H, v - H)?),
                    ),
                    0.25 / (H * H),
                ),
            })
        };
        let mut uv = clamp(start);
        let mut last_moved = f64::INFINITY;
        // The exact derivatives at uv where the search ends on them.
        let mut at_end: Option<SurfaceDerivatives> = None;
        let mut began: Option<Began> = None;
        for step in 0..40 {
            let [u, v] = uv;
            let exact = exact_at(u, v);
            if step == 0 {
                began = exact.map(|d| (uv, d));
            }
            let SurfaceDerivatives {
                s,
                su,
                sv,
                suu,
                suv,
                svv,
            } = match exact {
                Some(d) => d,
                None => differences(u, v)?,
            };
            let d = sub(s, p);
            let g = [dot(su, d), dot(sv, d)];
            // The Hessian, else (not positive) its Gauss-Newton part.
            let mut h = [
                dot(su, su) + dot(suu, d),
                dot(su, sv) + dot(suv, d),
                dot(sv, sv) + dot(svv, d),
            ];
            if h[0] <= 0.0 || h[0] * h[2] - h[1] * h[1] <= 0.0 {
                h = [dot(su, su), dot(su, sv), dot(sv, sv)];
            }
            let det = h[0] * h[2] - h[1] * h[1];
            if det.abs() < 1e-30 {
                return None;
            }
            let du = -(h[2] * g[0] - h[1] * g[1]) / det;
            let dv = -(h[0] * g[1] - h[1] * g[0]) / det;
            let next = clamp([u + du, v + dv]);
            let moved = dist(
                add(scale(su, next[0] - u), scale(sv, next[1] - v)),
                [0.0; 3],
            );
            // Below a hundredth of a nanometre the foot is found. Below a
            // tenth of a nanometre a step that no longer halves is the
            // derivatives' differences' noise (an offset surface's normal is
            // itself by differences): the foot is found too. (Such searches
            // ran to the cap, 40 steps; a quarter of the feet and most of a
            // part's reading time: mitcad#2929.)
            let found = moved < ON * 1e-2 || (moved < ON * 0.1 && moved > 0.5 * last_moved);
            // On exact derivatives that last step is left: the foot is
            // where they were taken (within the step, a hundredth or a tenth
            // of a nanometre), its point and normal theirs. (Taken, the
            // surface was evaluated once more for them, one evaluation in
            // two of a foot searched from a start at it, which most of the
            // feet of intersections and blends are: mitcad#4693.)
            if found && exact.is_some() {
                at_end = exact;
                break;
            }
            uv = next;
            if found {
                break;
            }
            last_moved = moved;
        }
        let [u, v] = uv;
        if let Some(d) = at_end.or_else(|| exact_at(u, v))
            && let Some(normal) = d.normal()
        {
            return Some((
                Foot {
                    uv,
                    point: d.s,
                    normal,
                    d: Some(d),
                },
                began,
            ));
        }
        let point = at(u, v)?;
        let normal = self.eval.surface_normal(surface, u, v)?;
        Some((
            Foot {
                uv,
                point,
                normal,
                d: None,
            },
            began,
        ))
    }

    /// The point where the two surfaces meet in the plane through q normal
    /// to d, by Newton's method on the surfaces' tangent planes at the feet
    /// of the iterate, the feet started from `feet` (updated).
    fn meet(
        &self,
        surfaces: [u32; 2],
        q: [f64; 3],
        d: [f64; 3],
        feet: &mut [Option<[f64; 2]>; 2],
    ) -> Option<[f64; 3]> {
        self.meet_from(surfaces, q, d, q, feet)
    }

    /// `meet`, Newton's method started from `start`.
    fn meet_from(
        &self,
        surfaces: [u32; 2],
        q: [f64; 3],
        d: [f64; 3],
        start: [f64; 3],
        feet: &mut [Option<[f64; 2]>; 2],
    ) -> Option<[f64; 3]> {
        self.meet_with_feet(surfaces, q, d, start, feet)
            .map(|(x, _)| x)
    }

    /// `meet_from` with the two surfaces' feet at the point found (its last
    /// step's, which a search on from that point needs, mitcad#4693).
    fn meet_with_feet(
        &self,
        surfaces: [u32; 2],
        q: [f64; 3],
        d: [f64; 3],
        start: [f64; 3],
        feet: &mut [Option<[f64; 2]>; 2],
    ) -> Option<([f64; 3], [Foot; 2])> {
        let _p = profile::scope("meet");
        let d = unit(d);
        let mut x = start;
        for _ in 0..30 {
            let f0 = self.foot(surfaces[0], x, feet[0])?;
            let f1 = self.foot(surfaces[1], x, feet[1])?;
            feet[0] = Some(f0.uv);
            feet[1] = Some(f1.uv);
            if dist(f0.point, x) < ON && dist(f1.point, x) < ON {
                return Some((x, [f0, f1]));
            }
            x = solve3(
                [f0.normal, f1.normal, d],
                [
                    dot(f0.normal, f0.point),
                    dot(f1.normal, f1.point),
                    dot(d, q),
                ],
            )?;
        }
        None
    }

    /// The points continuing an intersection curve node past its end `p`
    /// (away from the point before it, `prev`), about `step` apart, for
    /// `length`: where its surfaces meet in the planes normal to it along
    /// it, as far as they meet. For a cliff-edge blend, whose ball may roll
    /// past the edge's stored extent (the import lab, mitcad#2929).
    pub(crate) fn continue_intersection(
        &self,
        c: NodeRef<'_>,
        p: [f64; 3],
        prev: [f64; 3],
        step: f64,
        length: f64,
    ) -> Vec<[f64; 3]> {
        // A cliff-edge blend's edge is continued for each of the blend's
        // faces, the same way each time: once.
        let key = (
            c.index(),
            p.map(f64::to_bits),
            prev.map(f64::to_bits),
            step.to_bits(),
            length.to_bits(),
        );
        if let Some(out) = self.continued.borrow().get(&key) {
            return out.clone();
        }
        let out = self.continue_intersection_anew(c, p, prev, step, length);
        self.continued.borrow_mut().insert(key, out.clone());
        out
    }

    fn continue_intersection_anew(
        &self,
        c: NodeRef<'_>,
        p: [f64; 3],
        prev: [f64; 3],
        step: f64,
        length: f64,
    ) -> Vec<[f64; 3]> {
        let _p = profile::scope("intersection.continue");
        let mut out = Vec::new();
        let Some(surfaces) = self.intersection_surfaces(c) else {
            return out;
        };
        let mut feet = [None, None];
        let (mut x, mut dir) = (p, unit(sub(p, prev)));
        // The surfaces' feet at x where the meeting found them (not searched
        // again from themselves, mitcad#4693).
        let mut at_x: Option<[Foot; 2]> = None;
        let mut gone = 0.0;
        while gone < length && out.len() < 1000 {
            let [f0, f1] = match at_x.take() {
                Some(known) => known,
                None => match (
                    self.foot(surfaces[0], x, feet[0]),
                    self.foot(surfaces[1], x, feet[1]),
                ) {
                    (Some(f0), Some(f1)) => [f0, f1],
                    _ => break,
                },
            };
            feet = [Some(f0.uv), Some(f1.uv)];
            let mut t = unit(cross(f0.normal, f1.normal));
            if dot(t, dir) < 0.0 {
                t = scale(t, -1.0);
            }
            let q = add(x, scale(t, step));
            let Some((next, next_feet)) = self.meet_with_feet(surfaces, q, t, q, &mut feet) else {
                break;
            };
            let d = dist(next, x);
            if d < 0.5 * step {
                break;
            }
            gone += d;
            dir = unit(sub(next, x));
            x = next;
            at_x = Some(next_feet);
            out.push(next);
        }
        out
    }

    /// The surfaces of an intersection curve node, when both can be
    /// evaluated.
    fn intersection_surfaces(&self, c: NodeRef<'_>) -> Option<[u32; 2]> {
        let s = ptrs_of(c, "surface");
        let s: [u32; 2] = [*s.first()?, *s.get(1)?];
        // A tube, else a surface with its parameter box (asked on each foot
        // on the curve: the plans read once, mitcad#4693).
        for &i in &s {
            self.plan(i)?;
        }
        Some(s)
    }

    /// The points of an intersection curve node through its chart's
    /// `points` (and its terminators' ends: `terminated`, whether the first
    /// and the last span end at one, which the refinement leaves; a closed
    /// curve's points without the first again at the end, `closed`), with
    /// exact points put into each span as many as its bend needs. A span is
    /// refined from an end whose chart point lies on both surfaces. A chart
    /// may run past a B-surface's or a swept surface's range, where the
    /// file continues the surface linearly (`geom::NurbsSurface::
    /// eval_continued`, mitcad#2929): its points lie on the surfaces so
    /// continued. A span whose points lie on neither keeps the chart's
    /// points. None when no span is refined.
    pub(crate) fn intersection_points(
        &self,
        c: NodeRef<'_>,
        points: &[[f64; 3]],
        terminated: [bool; 2],
        closed: bool,
    ) -> Option<Vec<[f64; 3]>> {
        if let Some(r) = self.refined.borrow().get(&c.index())
            && r.points == points
            && r.terminated == terminated
            && r.closed == closed
        {
            return r.out.clone();
        }
        let out = self.intersection_points_anew(c, points, terminated, closed);
        self.refined.borrow_mut().insert(
            c.index(),
            Refined {
                points: points.to_vec(),
                terminated,
                closed,
                out: out.clone(),
            },
        );
        out
    }

    fn intersection_points_anew(
        &self,
        c: NodeRef<'_>,
        points: &[[f64; 3]],
        terminated: [bool; 2],
        closed: bool,
    ) -> Option<Vec<[f64; 3]>> {
        let _p = profile::scope("intersection.points");
        if let Some(line) = self.contact_line(c) {
            return self.contact_points(&line, points, closed);
        }
        let surfaces = self.intersection_surfaces(c)?;
        let n = points.len();
        let spans = if closed { n } else { n.saturating_sub(1) };
        // The feet of each chart point on both surfaces, where it lies on
        // them (within a micrometre: the chart's points are the curve's,
        // rounded); each searched from the last one's.
        let mut on: Vec<Option<[[f64; 2]; 2]>> = Vec::with_capacity(n);
        let mut last: [Option<[f64; 2]>; 2] = [None, None];
        for &p in points {
            let mut feet = [[0.0; 2]; 2];
            let mut all = true;
            for k in 0..2 {
                let f = self
                    .foot(surfaces[k], p, last[k])
                    .filter(|f| dist(f.point, p) <= 1e-6)
                    .or_else(|| {
                        self.foot(surfaces[k], p, None)
                            .filter(|f| dist(f.point, p) <= 1e-6)
                    });
                match f {
                    Some(f) => {
                        feet[k] = f.uv;
                        last[k] = Some(f.uv);
                    }
                    None => {
                        all = false;
                        last[k] = None;
                    }
                }
            }
            on.push(all.then_some(feet));
        }
        // Within what a closed curve's interpolation takes whole.
        let cap = (1200 / spans.max(1)).clamp(2, MAX_PER_SPAN);
        let least = (MIN_PARTS / spans.max(1)).clamp(2, cap);
        let mut out = Vec::with_capacity(n * 4);
        let mut refined = 0;
        for i in 0..spans {
            let (a, b) = (points[i], points[(i + 1) % n]);
            out.push(a);
            let end_span =
                (i == 0 && terminated[0]) || (i + 1 == n - 1 && terminated[1] && !closed);
            // From the end of the span on both surfaces (a span may run
            // past a surface's domain from it: its exact points up to there).
            let ends = [on[i], on[(i + 1) % n]];
            let chord = sub(b, a);
            if ends.iter().all(Option::is_none) || end_span || dot(chord, chord) <= 0.0 {
                continue;
            }
            let inside = self.refine_span(surfaces, [a, b], ends, cap, least);
            if !inside.is_empty() {
                out.extend(inside);
                refined += 1;
            }
        }
        if !closed {
            out.push(points[n - 1]);
        }
        (refined > 0).then_some(out)
    }

    /// An intersection curve node that is a blend's contact line with one of
    /// its supports: one of its surfaces the blend's boundary surface
    /// (`BLEND_BOUND`), the other one of that blend's supports (in the
    /// corpus the one opposite the boundary's index, 32 of 32 in one part:
    /// mitcad#2929), one the reader evaluates. The reader cannot evaluate a
    /// boundary surface, so such a curve kept its chart's points, which
    /// strayed a tenth of a millimetre from its faces, and healing split
    /// faces along it.
    fn contact_line(&self, c: NodeRef<'_>) -> Option<ContactLine<'a>> {
        let s = c.ptrs("surface");
        let (&s0, &s1) = (s.first()?, s.get(1)?);
        let (bound, other) = match (self.node(s0)?.node_type(), self.node(s1)?.node_type()) {
            (node::BLEND_BOUND, _) => (s0, s1),
            (_, node::BLEND_BOUND) => (s1, s0),
            _ => return None,
        };
        let blend = self.node(bound)?.to("blend")?;
        if blend.node_type() != node::BLENDED_EDGE || !blend.ptrs("surface").contains(&other) {
            return None;
        }
        let radius = blend
            .reals("range")
            .iter()
            .map(|x| x.abs())
            .fold(0.0, f64::max);
        if radius <= 0.0 {
            return None;
        }
        self.plan(other)?;
        Some(ContactLine {
            support: other,
            spine: blend.to("spine")?,
            radius,
        })
    }

    /// The point of a contact line near q: the foot on the support of the
    /// spine's point nearest q (where the ball centred there touches it).
    /// `warm`: the last contact's parameters on the support (updated).
    fn contact_at(
        &self,
        line: &ContactLine<'a>,
        q: [f64; 3],
        warm: &mut Option<[f64; 2]>,
    ) -> Option<[f64; 3]> {
        let _p = profile::scope("contact.at");
        let (_, centre) = self.curve_foot(line.spine, q, None)?;
        // From the last contact where the foot found from it touches the
        // ball (at its radius from the centre, within a micrometre: a nearer
        // point of the support would lie inside the ball), else searched
        // over the whole support (a B-surface's from a grid of 169 of its
        // points, for each point of a contact line: mitcad#4693).
        let f = warm
            .and_then(|uv| self.foot(line.support, centre, Some(uv)))
            .filter(|f| (dist(f.point, centre) - line.radius).abs() <= 1e-6)
            .or_else(|| self.foot(line.support, centre, None));
        *warm = f.map(|f| f.uv);
        Some(f?.point)
    }

    /// Whether p lies on a contact line within a micrometre: on the
    /// support, at the radius from the spine. `warm`: the last point's
    /// parameters on the support (updated).
    fn on_contact(&self, line: &ContactLine<'a>, p: [f64; 3], warm: &mut Option<[f64; 2]>) -> bool {
        let centre = self.curve_foot(line.spine, p, None);
        // From the last point's foot where the one found from it lies on p
        // (within a micrometre, what is asked), else searched over the whole
        // support (mitcad#4693, as `contact_at`).
        let f = warm
            .and_then(|uv| self.foot(line.support, p, Some(uv)))
            .filter(|f| dist(f.point, p) <= 1e-6)
            .or_else(|| self.foot(line.support, p, None));
        *warm = f.map(|f| f.uv);
        let (Some((_, centre)), Some(f)) = (centre, f) else {
            return false;
        };
        dist(f.point, p) <= 1e-6 && (dist(centre, p) - line.radius).abs() <= 1e-6
    }

    /// The points of a contact line through its chart's `points` (a closed
    /// one's without the first again), with exact points put into each span
    /// whose ends lie on it, as many as its bend needs. None when no span is
    /// refined (the chart's points not on the line: not a contact line).
    fn contact_points(
        &self,
        line: &ContactLine<'a>,
        points: &[[f64; 3]],
        closed: bool,
    ) -> Option<Vec<[f64; 3]>> {
        let _p = profile::scope("contact.points");
        let n = points.len();
        let spans = if closed { n } else { n.saturating_sub(1) };
        let mut warm = None;
        let on: Vec<bool> = points
            .iter()
            .map(|&p| self.on_contact(line, p, &mut warm))
            .collect();
        let cap = (1200 / spans.max(1)).clamp(2, MAX_PER_SPAN);
        let least = (MIN_PARTS / spans.max(1)).clamp(2, cap);
        let mut out = Vec::with_capacity(n * 4);
        let mut refined = 0;
        let mut warm = None;
        for i in 0..spans {
            let (a, b) = (points[i], points[(i + 1) % n]);
            out.push(a);
            if !(on[i] && on[(i + 1) % n]) {
                continue;
            }
            let Some(mid) = self.contact_at(line, lerp(a, b, 0.5), &mut warm) else {
                continue;
            };
            let sagitta = dist(mid, lerp(a, b, 0.5));
            let k = ((sagitta / SPAN_SAGITTA).sqrt().ceil() as usize).clamp(least, cap);
            let inside: Vec<[f64; 3]> = (1..k)
                .filter_map(|j| self.contact_at(line, lerp(a, b, j as f64 / k as f64), &mut warm))
                .collect();
            if !inside.is_empty() {
                out.extend(inside);
                refined += 1;
            }
        }
        if !closed && n > 0 {
            out.push(points[n - 1]);
        }
        (refined > 0).then_some(out)
    }

    /// The exact points inside the span from a to b, from the feet of one
    /// of its ends, as many as its bend needs (at most `cap` parts): those
    /// where the surfaces meet in the span's planes within their domains (a
    /// span running past a surface's domain keeps the points up to there).
    /// `ends`: the feet of a and b on both surfaces where they lie on them
    /// (found for the chart's points already; one at least).
    fn refine_span(
        &self,
        surfaces: [u32; 2],
        [a, b]: [[f64; 3]; 2],
        ends: [Option<[[f64; 2]; 2]>; 2],
        cap: usize,
        least: usize,
    ) -> Vec<[f64; 3]> {
        let _p = profile::scope("refine");
        let Some(start) = ends[0].or(ends[1]) else {
            return Vec::new();
        };
        let chord = sub(b, a);
        // In a span between two points within its surfaces' ranges, a point
        // whose foot lies past a range may be a plane meeting a surface's
        // continuation where it also meets the surface within its range
        // (mitcad#2929: by the end of a B-surface wall the span's planes met
        // the wall's straight continuation too, some points came out there
        // and out of order, and the curve through them wiggled 0.1 mm off
        // the wall): it is searched again from its feet put back within the
        // ranges, then afresh (from the surfaces' nearest points within
        // them), and such a point taken where there is one (where there is
        // none the curve itself runs past the range: the point stays).
        let ranges = [self.range_box(surfaces[0]), self.range_box(surfaces[1])];
        let within = |k: usize, uv: [f64; 2]| {
            ranges[k].is_none_or(|(lo, hi, check)| {
                (0..2).all(|i| {
                    let e = 1e-9 * (hi[i] - lo[i]).abs().max(1.0);
                    !check[i] || (uv[i] >= lo[i] - e && uv[i] <= hi[i] + e)
                })
            })
        };
        let clamped = |k: usize, uv: [f64; 2]| match ranges[k] {
            Some((lo, hi, check)) => [0, 1].map(|i| {
                if check[i] {
                    uv[i].clamp(lo[i], hi[i])
                } else {
                    uv[i]
                }
            }),
            None => uv,
        };
        // (The ends' feet as the chart's points' were found, not searched
        // again: four searches a span, mitcad#4516.)
        let span_within = ends
            .iter()
            .all(|e| e.is_some_and(|feet| (0..2).all(|k| within(k, feet[k]))));
        let kept = |feet: &[Option<[f64; 2]>; 2]| {
            !span_within || (0..2).all(|k| feet[k].is_some_and(|uv| within(k, uv)))
        };
        // The curve between two chart points stays near their chord (the
        // chart's chords follow it within its chordal error, each turning
        // less than a half turn): a point farther from the chord's point than
        // the chord is long is another branch where the span's plane meets
        // the surfaces (mitcad#2929: across a ball's tube cut by a cylinder,
        // points on the tube's far side, two radii off, and the edge's curve
        // looped out of its face).
        let length = dot(chord, chord).sqrt();
        let near = |x: [f64; 3], q: [f64; 3]| dist(x, q) <= length;
        let meet_within = |q: [f64; 3], feet: &mut [Option<[f64; 2]>; 2]| {
            let p = self.meet(surfaces, q, chord, feet)?;
            if kept(feet) && near(p, q) {
                return Some(p);
            }
            // (One about as near the chord as that point: another branch of
            // the curve met in the plane far off is not it.)
            let reach = if near(p, q) {
                dist(p, q) + 0.05 * length
            } else {
                length
            };
            // Again from its feet put back within the ranges, afresh, then
            // from the span's end's feet.
            for mut again in [
                [0, 1].map(|k| feet[k].map(|uv| clamped(k, uv))),
                [None, None],
                [Some(start[0]), Some(start[1])],
            ] {
                if let Some(inside) = self
                    .meet(surfaces, q, chord, &mut again)
                    .filter(|x| kept(&again) && dist(*x, q) <= reach)
                {
                    *feet = again;
                    return Some(inside);
                }
            }
            near(p, q).then_some(p)
        };
        let mut feet = [Some(start[0]), Some(start[1])];
        let mid = meet_within(lerp(a, b, 0.5), &mut feet);
        // The bend from the middle's sagitta (unknown past a domain: the
        // most points).
        let k = match mid {
            Some(m) => {
                let sagitta = dist(m, lerp(a, b, 0.5));
                ((sagitta / SPAN_SAGITTA).sqrt().ceil() as usize).clamp(least, cap)
            }
            None => cap,
        };
        let mut feet = [Some(start[0]), Some(start[1])];
        let mut inside = Vec::with_capacity(k);
        for j in 1..k {
            let t = j as f64 / k as f64;
            let p = match mid {
                Some(m) if 2 * j == k => Some(m),
                _ => meet_within(lerp(a, b, t), &mut feet),
            };
            match p {
                Some(p) => inside.push(p),
                // Past the domain: the next one starts again from the end's
                // feet.
                None => feet = [Some(start[0]), Some(start[1])],
            }
        }
        inside
    }

    /// An intersection curve node's chart with its parameters (the
    /// format's: from the chart's base parameter and scale and the angles
    /// between the curve's tangent, the cross product of its surfaces'
    /// normals, and the chords on either side).
    fn chart(&self, c: NodeRef<'_>) -> Option<Rc<Chart>> {
        let key = c.index();
        if let Some(chart) = self.charts.borrow().get(&key) {
            return chart.clone();
        }
        let chart = self.make_chart(c).map(Rc::new);
        self.charts.borrow_mut().insert(key, chart.clone());
        chart
    }

    fn make_chart(&self, c: NodeRef<'_>) -> Option<Chart> {
        let _p = profile::scope("chart");
        let surfaces = self.intersection_surfaces(c)?;
        let ch = c.to("chart")?;
        let points = ch.vectors("hvec");
        let n = points.len();
        if n < 2 {
            return None;
        }
        let mut feet = [None, None];
        let mut tangents = Vec::with_capacity(n);
        for (i, &p) in points.iter().enumerate() {
            // Along the chart's order.
            let along = if i + 1 < n {
                sub(points[i + 1], p)
            } else {
                sub(p, points[i - 1])
            };
            let on = |k: usize, start: Option<[f64; 2]>| {
                self.foot(surfaces[k], p, start)
                    .filter(|f| dist(f.point, p) <= 1e-6)
            };
            let exact = match (on(0, feet[0]), on(1, feet[1])) {
                (Some(f0), Some(f1)) => {
                    feet = [Some(f0.uv), Some(f1.uv)];
                    Some(unit(cross(f0.normal, f1.normal)))
                }
                _ => {
                    feet = [None, None];
                    None
                }
            };
            // Past a surface's domain (the chart may run there): the
            // tangent of the circle through it and its neighbours, the
            // chords weighted by each other's lengths.
            let mut t = match exact {
                Some(t) => t,
                None if i > 0 && i + 1 < n => {
                    let (back, next) = (sub(p, points[i - 1]), sub(points[i + 1], p));
                    let (lb, ln) = (dist(p, points[i - 1]), dist(points[i + 1], p));
                    unit(add(scale(back, ln / lb), scale(next, lb / ln)))
                }
                None => unit(along),
            };
            if dot(t, along) < 0.0 {
                t = scale(t, -1.0);
            }
            tangents.push(t);
        }
        let mut params = Vec::with_capacity(n);
        let mut t = ch.real("base_parameter")?;
        let mut f = ch.real("base_scale").filter(|s| *s > 0.0).unwrap_or(1.0);
        params.push(t);
        for i in 1..n {
            let chord = dist(points[i], points[i - 1]);
            t += chord * f;
            params.push(t);
            if i + 1 < n {
                let next = sub(points[i + 1], points[i]);
                let cos_a = dot(tangents[i], next) / dist(points[i + 1], points[i]);
                let cos_b = dot(tangents[i], sub(points[i], points[i - 1])) / chord;
                if cos_a <= 0.0 || cos_b <= 0.0 {
                    return None;
                }
                f *= cos_b / cos_a;
            }
        }
        Some(Chart {
            points,
            params,
            surfaces,
        })
    }

    /// The point of an intersection curve node at its parameter t (within
    /// its chart).
    fn intersection_at(
        &self,
        c: NodeRef<'_>,
        t: f64,
        feet: &mut [Option<[f64; 2]>; 2],
    ) -> Option<[f64; 3]> {
        let chart = self.chart(c)?;
        let ts = &chart.params;
        let last = ts.len() - 1;
        let slack = 1e-9 * (ts[last] - ts[0]).abs().max(1e-9);
        if t < ts[0] - slack || t > ts[last] + slack {
            return None;
        }
        let i = ts.partition_point(|x| *x <= t).clamp(1, last) - 1;
        let (a, b) = (chart.points[i], chart.points[i + 1]);
        let w = ((t - ts[i]) / (ts[i + 1] - ts[i])).clamp(0.0, 1.0);
        if w <= 0.0 || w >= 1.0 {
            return Some(if w <= 0.0 { a } else { b });
        }
        self.meet(chart.surfaces, lerp(a, b, w), sub(b, a), feet)
    }

    /// The point of a curve node at its parameter (an intersection's too).
    fn curve_at(
        &self,
        c: NodeRef<'_>,
        t: f64,
        feet: &mut [Option<[f64; 2]>; 2],
    ) -> Option<[f64; 3]> {
        match c.node_type() {
            node::INTERSECTION => self.intersection_at(c, t, feet),
            node::TRIMMED_CURVE => self.curve_at(c.to("basis_curve")?, t, feet),
            _ => self.eval.curve_point(c.index(), t),
        }
    }

    /// The point of a rolling-ball blend node at (u, v): the ball's centre
    /// on the spine at u, on the arc from its contact with the first support
    /// (the second when the spine's sense is negative) at the fraction v of
    /// the arc's angle.
    pub(crate) fn blend_point(
        &self,
        blend: u32,
        u: f64,
        v: f64,
        warm: &mut Warm,
    ) -> Option<[f64; 3]> {
        let _p = profile::scope("blend_point");
        let BlendPlan {
            radius: r,
            supports,
            spine,
            edges,
            backwards,
        } = self.blend_plan(blend)?;
        let centre = self.curve_at(spine, u, &mut warm.spine)?;
        let mut contacts = [[0.0; 3]; 2];
        for k in 0..2 {
            // A cliff-edge blend's edge (a support blend of no extent): the
            // ball touches its curve, the spine of that blend.
            if let Some(edge) = edges[k] {
                let (t, p) = self.curve_foot(edge, centre, warm.contacts[k].map(|uv| uv[0]))?;
                warm.contacts[k] = Some([t, 0.0]);
                contacts[k] = p;
                continue;
            }
            let f = self.foot(supports[k], centre, warm.contacts[k])?;
            warm.contacts[k] = Some(f.uv);
            contacts[k] = f.point;
        }
        if backwards {
            contacts.swap(0, 1);
        }
        let x = unit(sub(contacts[0], centre));
        let w = sub(contacts[1], centre);
        let y = unit(sub(w, scale(x, dot(w, x))));
        let angle = dot(w, y).atan2(dot(w, x));
        let a = v * angle;
        Some(add(
            centre,
            scale(add(scale(x, a.cos()), scale(y, a.sin())), r),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::Value;
    use crate::write::{Writer, base_node};

    fn plane(w: &mut Writer, i: u32, p: [f64; 3], n: [f64; 3], x: [f64; 3]) {
        w.node(base_node(
            node::PLANE,
            i,
            &[
                ("sense", Value::Int(i64::from(b'+'))),
                ("pvec", Value::Vector(p)),
                ("normal", Value::Vector(n)),
                ("x_axis", Value::Vector(x)),
            ],
        ));
    }

    /// A cylinder of radius 10 mm about z and the plane x + z = 5 mm; a
    /// chart of four points on their ellipse.
    fn ellipse_file() -> XtFile {
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::INTERSECTION,
            2,
            &[
                ("sense", ch(b'+')),
                ("surface", Value::Ptrs(vec![3, 4])),
                ("chart", Value::Ptr(5)),
            ],
        ));
        w.node(base_node(
            node::CYLINDER,
            3,
            &[
                ("sense", ch(b'+')),
                ("pvec", Value::Vector([0.0; 3])),
                ("axis", Value::Vector([0.0, 0.0, 1.0])),
                ("radius", Value::Real(0.01)),
                ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
            ],
        ));
        let s = 0.5f64.sqrt();
        plane(&mut w, 4, [0.005, 0.0, 0.0], [s, 0.0, s], [s, 0.0, -s]);
        let points: Vec<[f64; 3]> = (0..4)
            .map(|i| {
                let a = f64::from(i) * 0.5;
                let (x, y) = (0.01 * a.cos(), 0.01 * a.sin());
                [x, y, 0.005 - x]
            })
            .collect();
        w.node(base_node(
            node::CHART,
            5,
            &[
                ("base_parameter", Value::Real(0.0)),
                ("base_scale", Value::Real(1.0)),
                ("chart_count", Value::Int(4)),
                ("hvec", Value::Vectors(points)),
            ],
        ));
        XtFile::parse(&w.finish()).unwrap()
    }

    fn on_ellipse(p: [f64; 3]) -> bool {
        ((p[0] * p[0] + p[1] * p[1]).sqrt() - 0.01).abs() < 1e-9
            && (p[0] + p[2] - 0.005).abs() < 1e-9
    }

    /// A foot on a B-surface and on an offset of it, from its derivatives
    /// (mitcad#4610): a rational B-surface that is a quarter of the
    /// cylinder of radius 10 mm about z from z = 0 to 10 mm, and its offset
    /// by 2 mm; feet of a point 20 mm from the axis, searched and from a
    /// start.
    #[test]
    fn a_foot_on_a_b_surface_is_the_nearest_point() {
        let file = quarter_cylinder_file();
        let r = 0.01;
        let e = Exact::new(&file);
        let (c, sn) = (0.8, 0.6);
        let p = [0.02 * c, 0.02 * sn, 0.003];
        let radial = |f: &Foot, radius: f64| {
            assert!(
                dist(f.point, [radius * c, radius * sn, 0.003]) < 1e-9,
                "{:?}",
                f.point
            );
            assert!(dist(f.normal, [c, sn, 0.0]) < 1e-9 || dist(f.normal, [-c, -sn, 0.0]) < 1e-9);
        };
        for start in [None, Some([0.5, 0.5]), Some([0.1, 0.9])] {
            let f = e.foot(3, p, start).unwrap();
            radial(&f, r);
            assert!(e.eval.surface_derivatives(3, f.uv[0], f.uv[1]).is_some());
            // The foot's point and normal are the derivatives' it carries,
            // taken at its parameters (mitcad#4693: the search's last step
            // below a hundredth of a nanometre is left, not evaluated again).
            let d =
                f.d.expect("a B-surface's foot within its ranges carries its derivatives");
            let at = e.eval.surface_derivatives(3, f.uv[0], f.uv[1]).unwrap();
            assert_eq!((d.s, d.su, d.sv), (at.s, at.su, at.sv));
            assert_eq!((f.point, Some(f.normal)), (d.s, d.normal()));
            let f = e.foot(9, p, start).unwrap();
            radial(&f, r + 0.002);
            // The offset's point and normal, taken from its basis's foot's
            // derivatives, are its evaluation's at the foot to the last bit.
            assert_eq!(Some(f.point), e.eval.surface_point(9, f.uv[0], f.uv[1]));
            assert_eq!(Some(f.normal), e.eval.surface_normal(9, f.uv[0], f.uv[1]));
        }
    }

    #[test]
    fn an_offsets_start_point_comes_from_its_basis_search_to_the_last_bit() {
        // The quarter cylinder (node 3) and its offset out by 2 mm (node 9),
        // each read once into its plan (mitcad#4693): the basis's search
        // from a start within its ranges begins there with its exact
        // derivatives, and the offset's point at the start taken from them
        // is its evaluation's to the last bit; elsewhere it is evaluated.
        let file = quarter_cylinder_file();
        let e = Exact::new(&file);
        assert!(matches!(
            e.plan(9),
            Some(Plan::Surface {
                kind: node::OFFSET_SURF,
                offset: Some(OffsetPlan {
                    basis: 3,
                    basis_kind: Some(node::B_SURFACE),
                    offset: Some(o),
                }),
                ..
            }) if o == 0.002
        ));
        assert!(matches!(
            e.plan(3),
            Some(Plan::Surface {
                kind: node::B_SURFACE,
                offset: None,
                ..
            })
        ));
        assert!(e.plan(99).is_none() && e.foot(99, [0.0; 3], None).is_none());
        let (c, sn) = (0.8, 0.6);
        let p = [0.02 * c, 0.02 * sn, 0.003];
        let offset = Some(0.002);
        for start in [[0.5, 0.5], [0.1, 0.9], [0.9, 0.1]] {
            let (f, began) = e.foot_searched(3, p, Some(start)).unwrap();
            let (at, d) = began.expect("the search begins on exact derivatives");
            assert_eq!(at, start);
            let exact = e.eval.surface_derivatives(3, start[0], start[1]).unwrap();
            assert_eq!((d.s, d.su, d.sv), (exact.s, exact.su, exact.sv));
            assert_eq!(
                e.offset_point(9, start, began, offset),
                e.eval.surface_point(9, start[0], start[1])
            );
            assert_eq!(
                e.offset_point(9, f.uv, began, offset),
                e.eval.surface_point(9, f.uv[0], f.uv[1])
            );
            // The offset's foot of a point 8 mm off it, its start's point
            // so taken: the point on the offset under it.
            let f = e.foot(9, p, Some(start)).unwrap();
            assert!(
                dist(f.point, [0.012 * c, 0.012 * sn, 0.003]) < 1e-9,
                "{:?} from {start:?}",
                f.point
            );
        }
        // Past the basis's ranges the search begins on its continuation's
        // exact derivatives too (mitcad#4693, round 7), and the offset's
        // point there taken from them is its evaluation's to the last bit.
        let past = [1.5, 0.5];
        let (_, began) = e.foot_searched(3, p, Some(past)).unwrap();
        let (at, d) = began.expect("the search past the ranges begins on exact derivatives");
        assert_eq!(at, past);
        let exact = e.eval.surface_derivatives(3, past[0], past[1]).unwrap();
        assert_eq!((d.s, d.su, d.sv), (exact.s, exact.su, exact.sv));
        assert_eq!(
            e.offset_point(9, past, began, offset),
            e.eval.surface_point(9, past[0], past[1])
        );
    }

    /// A foot past a B-surface's ranges, on its linear continuation, and
    /// on its offset there (mitcad#4693, round 7: the spines of blends
    /// whose supports end before them run there): the quarter cylinder
    /// continued past its top (z 10 mm) is the cylinder going on, so the
    /// feet of a point 3 mm above it are the points under it at radius
    /// 10 mm and 12 mm; the B-surface's foot carries its continuation's
    /// derivatives, and the offset's point and normal are its evaluation's
    /// to the last bit.
    #[test]
    fn a_foot_past_a_b_surfaces_ranges_is_on_its_continuation() {
        let file = quarter_cylinder_file();
        let e = Exact::new(&file);
        let (c, sn) = (0.8, 0.6);
        let p = [0.02 * c, 0.02 * sn, 0.013];
        let radial = |f: &Foot, radius: f64| {
            assert!(
                dist(f.point, [radius * c, radius * sn, 0.013]) < 1e-9,
                "{:?}",
                f.point
            );
            assert!(dist(f.normal, [c, sn, 0.0]) < 1e-9 || dist(f.normal, [-c, -sn, 0.0]) < 1e-9);
        };
        for start in [None, Some([0.5, 0.9]), Some([0.2, 1.2])] {
            let f = e.foot(3, p, start).unwrap();
            radial(&f, 0.01);
            assert!(f.uv[1] > 1.0, "{:?}", f.uv);
            let d = f.d.expect(
                "a B-surface's foot past its ranges carries its continuation's derivatives",
            );
            assert_eq!((f.point, Some(f.normal)), (d.s, d.normal()));
            let f = e.foot(9, p, start).unwrap();
            radial(&f, 0.012);
            assert_eq!(Some(f.point), e.eval.surface_point(9, f.uv[0], f.uv[1]));
            assert_eq!(Some(f.normal), e.eval.surface_normal(9, f.uv[0], f.uv[1]));
        }
    }

    /// A quarter of a cylinder of 10 mm about z, 10 mm high, as a rational
    /// B-surface (node 3), and that surface offset out by 2 mm (node 9).
    fn quarter_cylinder_file() -> XtFile {
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::B_SURFACE,
            3,
            &[("sense", ch(b'+')), ("nurbs", Value::Ptr(4))],
        ));
        w.node(base_node(
            node::NURBS_SURF,
            4,
            &[
                ("u_degree", Value::Int(2)),
                ("v_degree", Value::Int(1)),
                ("n_u_vertices", Value::Int(3)),
                ("n_v_vertices", Value::Int(2)),
                ("vertex_dim", Value::Int(4)),
                ("rational", Value::Int(1)),
                ("n_u_knots", Value::Int(2)),
                ("n_v_knots", Value::Int(2)),
                ("bspline_vertices", Value::Ptr(5)),
                ("u_knot_mult", Value::Ptr(6)),
                ("u_knots", Value::Ptr(8)),
                ("v_knot_mult", Value::Ptr(7)),
                ("v_knots", Value::Ptr(8)),
            ],
        ));
        let r = 0.01;
        let s = 0.5f64.sqrt();
        let mut vertices = Vec::new();
        for (x, y, wt) in [(r, 0.0, 1.0), (r, r, s), (0.0, r, 1.0)] {
            for z in [0.0, 0.01] {
                vertices.extend([x * wt, y * wt, z * wt, wt]);
            }
        }
        w.node(base_node(
            node::BSPLINE_VERTICES,
            5,
            &[("vertices", Value::Reals(vertices))],
        ));
        w.node(base_node(
            node::KNOT_MULT,
            6,
            &[("mult", Value::Ints(vec![3, 3]))],
        ));
        w.node(base_node(
            node::KNOT_MULT,
            7,
            &[("mult", Value::Ints(vec![2, 2]))],
        ));
        w.node(base_node(
            node::KNOT_SET,
            8,
            &[("knots", Value::Reals(vec![0.0, 1.0]))],
        ));
        w.node(base_node(
            node::OFFSET_SURF,
            9,
            &[
                ("sense", ch(b'+')),
                ("surface", Value::Ptr(3)),
                ("offset", Value::Real(0.002)),
            ],
        ));
        XtFile::parse(&w.finish()).unwrap()
    }

    #[test]
    fn a_foot_is_the_nearest_point() {
        let file = ellipse_file();
        let e = Exact::new(&file);
        let f = e.foot(3, [0.02, 0.0, 0.003], None).unwrap();
        assert!(dist(f.point, [0.01, 0.0, 0.003]) < 1e-9, "{:?}", f.point);
        assert!(dist(f.normal, [1.0, 0.0, 0.0]) < 1e-6 || dist(f.normal, [-1.0, 0.0, 0.0]) < 1e-6);
        let f = e.foot(4, [0.0; 3], None).unwrap();
        assert!(dist(f.point, [0.0025, 0.0, 0.0025]) < 1e-9, "{:?}", f.point);
    }

    #[test]
    fn an_intersection_is_refined_onto_both_surfaces() {
        let file = ellipse_file();
        let e = Exact::new(&file);
        let c = file.node(2).unwrap();
        let chart = c.to("chart").unwrap().vectors("hvec");
        let points = e
            .intersection_points(c, &chart, [false, false], false)
            .unwrap();
        // Chords of half a radian on a 10 mm cylinder bend over 0.3 mm:
        // several points in each span, all on the ellipse.
        assert!(points.len() > 3 * 4, "{}", points.len());
        assert!(points.iter().all(|p| on_ellipse(*p)));
        assert_eq!(points[0], chart[0]);
        assert_eq!(*points.last().unwrap(), chart[3]);
        // Its parameter: the chart's points at their chord lengths times
        // the scales; a point between them on the ellipse.
        let mut warm = [None, None];
        let ts = e.chart(c).unwrap().params.clone();
        assert_eq!(ts[0], 0.0);
        assert!(ts.windows(2).all(|w| w[1] > w[0]));
        let p = e
            .intersection_at(c, 0.5 * (ts[1] + ts[2]), &mut warm)
            .unwrap();
        assert!(on_ellipse(p), "{p:?}");
        assert!(e.intersection_at(c, ts[3] + 1.0, &mut warm).is_none());
    }

    /// An intersection is refined once (mitcad#4516: an edge's curve and a
    /// cliff-edge blend's edge, for each of the blend's faces, were refined
    /// again each time): asked again with the same points it gives the same
    /// points from what it found; with other points (another curve's
    /// conversion, none in the files) it is refined anew. Its continuation
    /// past an end alike.
    #[test]
    fn an_intersection_is_refined_once() {
        let file = ellipse_file();
        let e = Exact::new(&file);
        let c = file.node(2).unwrap();
        let chart = c.to("chart").unwrap().vectors("hvec");
        let first = e
            .intersection_points(c, &chart, [false, false], false)
            .unwrap();
        assert_eq!(e.refined.borrow().len(), 1);
        // The same points, found from the cache (a fresh search on another
        // evaluator gives them too).
        let again = e
            .intersection_points(c, &chart, [false, false], false)
            .unwrap();
        assert_eq!(first, again);
        let fresh = Exact::new(&file)
            .intersection_points(c, &chart, [false, false], false)
            .unwrap();
        assert_eq!(first, fresh);
        // Three of the four chart points: refined anew.
        let fewer = e
            .intersection_points(c, &chart[..3], [false, false], false)
            .unwrap();
        assert!(fewer.len() < first.len());
        assert!(fewer.iter().all(|p| on_ellipse(*p)));
        let n = first.len();
        let ahead = e.continue_intersection(c, first[n - 1], first[n - 2], 1e-3, 4e-3);
        assert!(!ahead.is_empty() && ahead.iter().all(|p| on_ellipse(*p)));
        assert_eq!(e.continued.borrow().len(), 1);
        let ahead_again = e.continue_intersection(c, first[n - 1], first[n - 2], 1e-3, 4e-3);
        assert_eq!(ahead, ahead_again);
        assert_eq!(e.continued.borrow().len(), 1);
    }

    /// The foot on an intersection of a point nearly as far from it as its
    /// radius of curvature (mitcad#2929): 6.5 mm inside the ellipse's end
    /// of 7.07 mm radius of curvature, 0.3 mm off its axis. Each plane
    /// normal to the curve through the point moves the iterate only a
    /// little; the secant steps find the nearest point.
    #[test]
    fn a_foot_on_an_intersection_from_near_its_centre_of_curvature() {
        let file = ellipse_file();
        let e = Exact::new(&file);
        let c = file.node(2).unwrap();
        let s = 0.5f64.sqrt();
        let p = [0.01 - 0.0065 * s, 0.0003, -0.005 + 0.0065 * s];
        let x = e.nearest_on_curve(c, p).unwrap();
        assert!(on_ellipse(x), "{x:?}");
        let at = |a: f64| [0.01 * a.cos(), 0.01 * a.sin(), 0.005 - 0.01 * a.cos()];
        let nearest = (0..=200_000)
            .map(|i| dist(at(-0.5 + f64::from(i) * 5e-6), p))
            .fold(f64::INFINITY, f64::min);
        assert!(dist(x, p) <= nearest + 1e-9, "{} {}", dist(x, p), nearest);
    }

    /// Feet on an intersection one after another along it (a ball's tube
    /// about its spine): each search starts from the last foot with the
    /// surfaces' feet found there, and each step from the feet its meeting
    /// found, not searched again (mitcad#4693). The feet are those of a
    /// fresh search for each point, within a nanometre.
    #[test]
    fn feet_along_an_intersection_start_from_the_feet_found() {
        let file = ellipse_file();
        let e = Exact::new(&file);
        let c = file.node(2).unwrap();
        let s = 0.5f64.sqrt();
        for i in 0..12 {
            let a = -0.2 + 0.1 * f64::from(i);
            // 2 mm out from the ellipse's point at the angle a, in its
            // cylinder's radial direction, and 1 mm along the plane's normal.
            let on = [0.01 * a.cos(), 0.01 * a.sin(), 0.005 - 0.01 * a.cos()];
            let p = add(
                add(on, scale([a.cos(), a.sin(), 0.0], 0.002)),
                scale([s, 0.0, s], 0.001),
            );
            let x = e.nearest_on_curve(c, p).unwrap();
            assert!(on_ellipse(x), "{x:?}");
            let fresh = Exact::new(&file).nearest_on_curve(c, p).unwrap();
            assert!(dist(x, fresh) < 1e-9, "{x:?} {fresh:?}");
            let (last, feet) = *e.last_foot.borrow().get(&2).unwrap();
            assert_eq!(last, x);
            for (k, f) in feet.iter().enumerate() {
                assert!(dist(f.point, x) < ON, "{k}: {:?}", f.point);
            }
        }
    }

    #[test]
    fn a_foot_on_a_swept_surface_may_lie_past_its_section() {
        // The section a quadratic B-curve on [0, 1] in z = 0, from (0, 0)
        // over (5, 5) to (10, 0) mm, swept along z: its end tangent is
        // 2 (P2 - P1) = (10, -10) mm per unit.
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::SWEPT_SURF,
            2,
            &[
                ("sense", ch(b'+')),
                ("section", Value::Ptr(3)),
                ("sweep", Value::Vector([0.0, 0.0, 1.0])),
            ],
        ));
        w.node(base_node(
            node::B_CURVE,
            3,
            &[("sense", ch(b'+')), ("nurbs", Value::Ptr(4))],
        ));
        w.node(base_node(
            node::NURBS_CURVE,
            4,
            &[
                ("degree", Value::Int(2)),
                ("n_vertices", Value::Int(3)),
                ("vertex_dim", Value::Int(3)),
                ("n_knots", Value::Int(2)),
                ("bspline_vertices", Value::Ptr(5)),
                ("knot_mult", Value::Ptr(6)),
                ("knots", Value::Ptr(7)),
            ],
        ));
        w.node(base_node(
            node::BSPLINE_VERTICES,
            5,
            &[(
                "vertices",
                Value::Reals(vec![0.0, 0.0, 0.0, 0.005, 0.005, 0.0, 0.01, 0.0, 0.0]),
            )],
        ));
        w.node(base_node(
            node::KNOT_MULT,
            6,
            &[("mult", Value::Ints(vec![3, 3]))],
        ));
        w.node(base_node(
            node::KNOT_SET,
            7,
            &[("knots", Value::Reals(vec![0.0, 1.0]))],
        ));
        let file = XtFile::parse(&w.finish()).unwrap();
        let e = Exact::new(&file);
        // Within the section's range: its own point.
        let f = e.foot(2, [0.005, 0.0025, 0.001], None).unwrap();
        assert!(
            dist(f.point, [0.005, 0.0025, 0.001]) < 1e-9,
            "{:?}",
            f.point
        );
        // Half a unit past its end: on the end's tangent, (15, -5) mm, not
        // at the end (10, 0) mm.
        let p = [0.015, -0.005, 0.002];
        let f = e.foot(2, p, None).unwrap();
        assert!(dist(f.point, p) < 1e-9, "{:?}", f.point);
        assert!((f.uv[0] - 1.5).abs() < 1e-6, "{:?}", f.uv);
    }

    #[test]
    fn a_blends_contact_line_gets_its_exact_points() {
        // A ball of 2 mm between the floor z = 0 (node 3) and the wall x = 0
        // (node 4), its centre on the line (2, y, 2) mm; its contact line
        // with the wall, (0, y, 2) mm, stored as the intersection of the
        // blend's boundary surface (node 6) with the wall.
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::BLENDED_EDGE,
            2,
            &[
                ("sense", ch(b'+')),
                ("blend_type", ch(b'R')),
                ("surface", Value::Ptrs(vec![3, 4])),
                ("spine", Value::Ptr(5)),
                ("range", Value::Reals(vec![0.002, 0.002])),
            ],
        ));
        plane(&mut w, 3, [0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        plane(&mut w, 4, [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        w.node(base_node(
            node::LINE,
            5,
            &[
                ("sense", ch(b'+')),
                ("pvec", Value::Vector([0.002, 0.0, 0.002])),
                ("direction", Value::Vector([0.0, 1.0, 0.0])),
            ],
        ));
        w.node(base_node(
            node::BLEND_BOUND,
            6,
            &[
                ("sense", ch(b'+')),
                ("boundary", Value::Int(0)),
                ("blend", Value::Ptr(2)),
            ],
        ));
        w.node(base_node(
            node::INTERSECTION,
            7,
            &[("sense", ch(b'+')), ("surface", Value::Ptrs(vec![6, 4]))],
        ));
        let file = XtFile::parse(&w.finish()).unwrap();
        let e = Exact::new(&file);
        let c = file.node(7).unwrap();
        // Chart points on the line: refined with points on it too.
        let chart = [[0.0, 0.0, 0.002], [0.0, 0.01, 0.002]];
        let points = e
            .intersection_points(c, &chart, [false, false], false)
            .unwrap();
        assert!(points.len() > 2, "{}", points.len());
        for p in &points {
            assert!(dist(*p, [0.0, p[1], 0.002]) < 1e-9, "{p:?}");
        }
        // Points off it (a millimetre high): not this blend's contact line.
        let off = [[0.0, 0.0, 0.003], [0.0, 0.01, 0.003]];
        assert!(
            e.intersection_points(c, &off, [false, false], false)
                .is_none()
        );
    }

    #[test]
    fn a_cliff_edge_blend_point_touches_its_edge() {
        // A ball of 2 mm on the floor z = 0 against the edge along y at
        // x = 0, 1 mm high: its centre on the line (√3, y, 2) mm.
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::BLENDED_EDGE,
            2,
            &[
                ("sense", ch(b'+')),
                ("blend_type", ch(b'E')),
                ("surface", Value::Ptrs(vec![3, 4])),
                ("spine", Value::Ptr(5)),
                ("range", Value::Reals(vec![0.002, 0.0])),
            ],
        ));
        plane(&mut w, 3, [0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        // The edge: a blend of no extent whose spine is the edge's line.
        w.node(base_node(
            node::BLENDED_EDGE,
            4,
            &[
                ("sense", ch(b'+')),
                ("blend_type", ch(b'R')),
                ("spine", Value::Ptr(6)),
                ("range", Value::Reals(vec![0.0, 0.0])),
            ],
        ));
        let line = |w: &mut Writer, i: u32, p: [f64; 3]| {
            w.node(base_node(
                node::LINE,
                i,
                &[
                    ("sense", ch(b'+')),
                    ("pvec", Value::Vector(p)),
                    ("direction", Value::Vector([0.0, 1.0, 0.0])),
                ],
            ));
        };
        let x = 3f64.sqrt() * 0.001;
        line(&mut w, 5, [x, 0.0, 0.002]);
        line(&mut w, 6, [0.0, 0.0, 0.001]);
        let file = XtFile::parse(&w.finish()).unwrap();
        let e = Exact::new(&file);
        let mut warm = Warm::default();
        let p = e.blend_point(2, 0.003, 0.0, &mut warm).unwrap();
        assert!(dist(p, [x, 0.003, 0.0]) < 1e-9, "{p:?}");
        let p = e.blend_point(2, 0.003, 1.0, &mut warm).unwrap();
        assert!(dist(p, [0.0, 0.003, 0.001]) < 1e-9, "{p:?}");
        // On the arc between them, 2 mm from the centre.
        let p = e.blend_point(2, 0.003, 0.5, &mut warm).unwrap();
        assert!((dist(p, [x, 0.003, 0.002]) - 0.002).abs() < 1e-9, "{p:?}");
    }

    #[test]
    fn a_blend_point_is_on_the_arc_between_its_contacts() {
        // A ball of 2 mm between the floor z = 0 and the wall x = 0, its
        // centre on the line (2, y, 2) mm.
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::BLENDED_EDGE,
            2,
            &[
                ("sense", ch(b'+')),
                ("blend_type", ch(b'R')),
                ("surface", Value::Ptrs(vec![3, 4])),
                ("spine", Value::Ptr(5)),
                ("range", Value::Reals(vec![0.002, 0.002])),
            ],
        ));
        plane(&mut w, 3, [0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        plane(&mut w, 4, [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        w.node(base_node(
            node::LINE,
            5,
            &[
                ("sense", ch(b'+')),
                ("pvec", Value::Vector([0.002, 0.0, 0.002])),
                ("direction", Value::Vector([0.0, 1.0, 0.0])),
            ],
        ));
        let file = XtFile::parse(&w.finish()).unwrap();
        let e = Exact::new(&file);
        let mut warm = Warm::default();
        // v = 0 on the first support (the floor), 1 on the wall.
        let p = e.blend_point(2, 0.003, 0.0, &mut warm).unwrap();
        assert!(dist(p, [0.002, 0.003, 0.0]) < 1e-9, "{p:?}");
        let p = e.blend_point(2, 0.003, 1.0, &mut warm).unwrap();
        assert!(dist(p, [0.0, 0.003, 0.002]) < 1e-9, "{p:?}");
        // Half way: at 45 degrees towards the corner.
        let p = e.blend_point(2, 0.003, 0.5, &mut warm).unwrap();
        let c = 0.002 - 0.002 * 0.5f64.sqrt();
        assert!(dist(p, [c, 0.003, c]) < 1e-9, "{p:?}");
        // As the tube its ball sweeps: a point's foot out from the spine.
        let f = e.foot(2, [0.002, 0.003, 0.006], None).unwrap();
        assert!(dist(f.point, [0.002, 0.003, 0.004]) < 1e-9, "{:?}", f.point);
    }

    #[test]
    fn feet_on_an_offset_and_on_a_torus_from_a_far_start() {
        // The plane z = 0 (node 3) offset by 2 mm (node 2), and a torus of
        // 10 mm about z with a tube of 2 mm (node 4) (mitcad#2929: an
        // offset's foot from any start; an analytic surface's in closed
        // form, its angles the period nearest the start's).
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::OFFSET_SURF,
            2,
            &[
                ("sense", ch(b'+')),
                ("surface", Value::Ptr(3)),
                ("offset", Value::Real(0.002)),
            ],
        ));
        plane(&mut w, 3, [0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        w.node(base_node(
            node::TORUS,
            4,
            &[
                ("sense", ch(b'+')),
                ("centre", Value::Vector([0.0; 3])),
                ("axis", Value::Vector([0.0, 0.0, 1.0])),
                ("major_radius", Value::Real(0.01)),
                ("minor_radius", Value::Real(0.002)),
                ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
            ],
        ));
        let file = XtFile::parse(&w.finish()).unwrap();
        let e = Exact::new(&file);
        for start in [None, Some([0.0, 0.0]), Some([0.05, -0.03])] {
            let f = e.foot(2, [0.01, 0.02, 0.007], start).unwrap();
            assert!(dist(f.point, [0.01, 0.02, 0.002]) < 1e-12, "{:?}", f.point);
            assert!(dist2(f.uv, [0.01, 0.02]) < 1e-12, "{:?}", f.uv);
        }
        // A point 5 mm out and 3 mm up from the tube's centre circle at
        // u = 0: its foot 2 mm from the circle towards it, at u = 2π from a
        // start a turn round.
        let p = [0.015, 0.0, 0.003];
        let w0 = [0.005, 0.0, 0.003];
        let len = dot(w0, w0).sqrt();
        let expected = add([0.01, 0.0, 0.0], scale(w0, 0.002 / len));
        for start in [None, Some([6.0, 0.5]), Some([0.2, 0.7])] {
            let f = e.foot(4, p, start).unwrap();
            assert!(
                dist(f.point, expected) < 1e-9,
                "{:?} from {start:?}",
                f.point
            );
        }
        let f = e.foot(4, p, Some([6.0, 0.5])).unwrap();
        assert!((f.uv[0] - std::f64::consts::TAU).abs() < 1e-9, "{:?}", f.uv);
    }

    #[test]
    fn a_point_on_an_offset_is_its_own_foot_from_any_start() {
        // A torus of 10 mm about z with a tube of 2 mm (node 3), offset out
        // by 1 mm (node 2): a point on the offset is its own foot from near
        // and far starts, the start's point not evaluated for it
        // (mitcad#4693), as from the starts' points compared before.
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        w.node(base_node(
            node::OFFSET_SURF,
            2,
            &[
                ("sense", ch(b'+')),
                ("surface", Value::Ptr(3)),
                ("offset", Value::Real(0.001)),
            ],
        ));
        w.node(base_node(
            node::TORUS,
            3,
            &[
                ("sense", ch(b'+')),
                ("centre", Value::Vector([0.0; 3])),
                ("axis", Value::Vector([0.0, 0.0, 1.0])),
                ("major_radius", Value::Real(0.01)),
                ("minor_radius", Value::Real(0.002)),
                ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
            ],
        ));
        let file = XtFile::parse(&w.finish()).unwrap();
        let e = Exact::new(&file);
        let w0 = [0.005, 0.0, 0.003];
        let p = add([0.01, 0.0, 0.0], scale(w0, 0.003 / dot(w0, w0).sqrt()));
        for start in [None, Some([0.0, 0.5]), Some([6.0, 0.5]), Some([3.0, -2.0])] {
            let f = e.foot(2, p, start).unwrap();
            assert!(dist(f.point, p) < 1e-12, "{:?} from {start:?}", f.point);
            assert!(dist(f.normal, unit(w0)) < 1e-9, "{:?}", f.normal);
        }
        // A point 2 mm out from the offset (its foot compared with its
        // start's point): its foot is the point on the offset under it.
        let q = add(p, scale(unit(w0), 0.002));
        let f = e.foot(2, q, Some([0.0, 0.5])).unwrap();
        assert!(dist(f.point, p) < 1e-12, "{:?}", f.point);
    }

    fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
    }

    #[test]
    fn a_cut_across_a_balls_tube_stays_on_its_near_arc() {
        // A ball of 0.5 mm whose centre runs along z (the tube node 2, its
        // spine the line node 5), cut across by the plane z = 0.1 x (node
        // 3), as a cylinder cut a blend's end in the corpus (mitcad#2929):
        // the cut is an arc of 2.2 rad round the tube, charted by 8 points.
        // The span's planes meet the tube on its far side too, two radii
        // off; the refined points stay on the arc between the chart's,
        // each next one nearer than a chord.
        let mut w = Writer::part(true);
        let ch = |c: u8| Value::Int(i64::from(c));
        let r = 0.0005;
        w.node(base_node(
            node::BLENDED_EDGE,
            2,
            &[
                ("sense", ch(b'+')),
                ("blend_type", ch(b'R')),
                ("surface", Value::Ptrs(vec![3, 3])),
                ("spine", Value::Ptr(5)),
                ("range", Value::Reals(vec![r, r])),
            ],
        ));
        let k = 1.0 / 1.01f64.sqrt();
        plane(&mut w, 3, [0.0; 3], [-0.1 * k, 0.0, k], [k, 0.0, 0.1 * k]);
        w.node(base_node(
            node::LINE,
            5,
            &[
                ("sense", ch(b'+')),
                ("pvec", Value::Vector([0.0; 3])),
                ("direction", Value::Vector([0.0, 0.0, 1.0])),
            ],
        ));
        w.node(base_node(
            node::INTERSECTION,
            7,
            &[("sense", ch(b'+')), ("surface", Value::Ptrs(vec![2, 3]))],
        ));
        let file = XtFile::parse(&w.finish()).unwrap();
        let e = Exact::new(&file);
        let c = file.node(7).unwrap();
        let at = |a: f64| [r * a.cos(), r * a.sin(), 0.1 * r * a.cos()];
        let step = 2.2 / 7.0;
        let chart: Vec<[f64; 3]> = (0..8).map(|i| at(f64::from(i) * step)).collect();
        let points = e
            .intersection_points(c, &chart, [false, false], false)
            .unwrap();
        assert!(points.len() > chart.len(), "{}", points.len());
        let chord = dist(chart[0], chart[1]);
        for p in &points {
            let off_tube = ((p[0] * p[0] + p[1] * p[1]).sqrt() - r).abs();
            assert!(off_tube < 1e-9, "{p:?}");
            assert!((p[2] - 0.1 * p[0]).abs() < 1e-9, "{p:?}");
            // On the arc's side of the tube.
            let a = p[1].atan2(p[0]);
            assert!((-1e-9..=2.2 + 1e-9).contains(&a), "{p:?}");
        }
        assert!(points.windows(2).all(|w| dist(w[0], w[1]) <= chord + 1e-12));
    }
}
