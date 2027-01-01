// SPDX-License-Identifier: MIT
//! Turns the points, entities and constraints of a [`System`] into residual
//! equations, splits them into independent components and precomputes the
//! sparse structure. The result is cached until the structure changes.

use std::collections::HashSet;
use std::sync::Arc;

use crate::analysis_plan::AnalysisPlans;
use crate::equations::{CurvTerm, EqKind, Interval, P, Rad, SplineEq, TParam};
// Points on offsets of curves (mitcad#2278).
use crate::equations::{OffsetSrc, OffsetT};
// Tangent handles of fitted splines (mitcad#3619).
use crate::equations::Arrow;
use crate::sparse::{GramPlan, Rows};
use crate::system::{ConstraintRec, EntityData, System};
use crate::types::{Anchor, Constraint, EntityId, OffsetAt, SpacingMode, SplineEnd};
// Tangent handles of fitted splines (mitcad#3619).
use crate::types::{Handle, HandleDir};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    /// Implicit equation of an entity (arc radius, curve points).
    Entity(usize),
    Constraint(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValueSrc {
    Zero,
    /// The value of a dimension.
    Dim(usize),
    /// The unknown's value when a solve starts (fixed geometry).
    Fixed,
}

#[derive(Clone, Debug)]
pub(crate) struct Equation {
    pub owner: Owner,
    /// Order for the rank analysis: implicit equations first, then
    /// constraints in creation order.
    pub key: (u8, u64, u32),
    /// Global unknowns used, in local order.
    pub vars: Vec<usize>,
    pub kind: EqKind,
    pub value: f64,
    pub src: ValueSrc,
}

impl Equation {
    pub fn constraint(&self) -> Option<usize> {
        match self.owner {
            Owner::Constraint(c) => Some(c),
            Owner::Entity(_) => None,
        }
    }
}

/// Equations that share unknowns (directly or through others).
#[derive(Clone, Debug)]
pub(crate) struct Component {
    /// Equation indices, in analysis order.
    pub eqs: Vec<usize>,
    /// Global unknowns, ascending.
    pub vars: Vec<usize>,
    /// Jacobian pattern (values are overwritten by each evaluation).
    pub jac: Rows,
    /// Inverse weights of the unknowns.
    pub dcol: Vec<f64>,
    /// Gram matrix assembly in a minimum degree order.
    pub plan: Arc<GramPlan>,
    /// The rank analysis's plans, built on first use.
    pub analysis_plans: AnalysisPlans,
    /// The entity of each leading row that is an implicit equation (the
    /// rank analysis may factor these later, mitcad#883).
    pub implicit: Vec<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Prepared {
    pub eqs: Vec<Equation>,
    pub comps: Vec<Component>,
    /// Unknowns that no equation uses (each is one degree of freedom).
    pub free: Vec<usize>,
}

impl Prepared {
    pub fn update_values(&mut self, constraint: usize, value: f64) {
        for eq in &mut self.eqs {
            if eq.src == ValueSrc::Dim(constraint) {
                eq.value = value;
            }
        }
    }

    /// Fixed geometry is fixed where it is when the solve starts.
    pub fn refresh_fixed(&mut self, params: &[f64]) {
        for eq in &mut self.eqs {
            if eq.src == ValueSrc::Fixed
                && let EqKind::Fixed { a } = eq.kind
            {
                eq.value = params[eq.vars[a]];
            }
        }
    }
}

/// Local variable numbering of one equation.
#[derive(Default)]
struct Vars {
    list: Vec<usize>,
}

impl Vars {
    fn v(&mut self, g: usize) -> usize {
        match self.list.iter().position(|&x| x == g) {
            Some(i) => i,
            None => {
                self.list.push(g);
                self.list.len() - 1
            }
        }
    }
}

/// How a tangent constraint is formulated.
enum TanPlan {
    /// Line and circle/arc touching at a shared point.
    LineRoundAt {
        line: usize,
        round: usize,
        x: usize,
    },
    LineRound {
        line: usize,
        round: usize,
    },
    RoundsAt {
        a: usize,
        b: usize,
        x: usize,
    },
    Rounds {
        a: usize,
        b: usize,
    },
    /// G1 join at a spline end (`other` is a line, circle/arc or spline).
    SplineEnd {
        spline: usize,
        end: usize,
        other: usize,
        other_end: Option<usize>,
    },
    /// Contact inside the spline (with a contact parameter).
    SplineInterior {
        spline: usize,
        other: usize,
    },
    /// Contact inside the spline at a point both curves hold already, at
    /// that point's own parameter `t`: only the direction is added
    /// (mitcad#8057).
    SplineShared {
        spline: usize,
        other: usize,
        t: SplineT,
    },
    /// An ellipse or elliptical arc (`oval`) and a circle or arc touching
    /// at a point on both (mitcad#3235).
    EllipseRoundAt {
        round: usize,
        oval: usize,
        x: usize,
    },
    /// An ellipse or elliptical arc and a circle or arc touching at the
    /// ellipse's contact parameter (mitcad#3235).
    EllipseRound {
        round: usize,
        oval: usize,
    },
    /// A line or circular arc joined at the end `end` of the elliptical
    /// arc `arc` (mitcad#3233, a Sketch Fillet's join).
    EllipseEnd {
        arc: usize,
        end: usize,
        other: usize,
    },
    // A line touching a full ellipse (mitcad#4623).
    /// A line and a full ellipse (`oval`) touching at a point on both: the
    /// line square to the ellipse's normal there.
    EllipseLineAt {
        line: usize,
        oval: usize,
        x: usize,
    },
    /// A line and a full ellipse touching at the ellipse's contact
    /// parameter: that point on the line, the line along the ellipse there.
    EllipseLine {
        line: usize,
        oval: usize,
    },
}

// Perpendicular to a spline or to the offset of a curve (mitcad#3902).
/// A spline parameter by a global unknown or a constant.
#[derive(Clone, Copy, Debug)]
enum SplineT {
    Const(f64),
    Var(usize),
}

/// Where a line holds its right angle to a spline or to the offset of a
/// curve. With `shared` the contact is a place the line meets already (a
/// spline end or fit point the line meets, a point of the line held on
/// the spline or on the offset): only the direction is added. Else the
/// contact is the constraint's own parameter, its point on the line too.
#[derive(Clone, Copy, Debug)]
enum PerpPlan {
    Spline {
        line: usize,
        spline: usize,
        t: SplineT,
        shared: bool,
    },
    Offset {
        line: usize,
        curve: usize,
        left: f64,
        at: OffsetAt,
        param: Option<usize>,
        shared: bool,
    },
}

struct Builder<'a> {
    sys: &'a System,
    eqs: Vec<Equation>,
    owner: Owner,
    key: (u8, u64),
    n: u32,
}

impl Builder<'_> {
    fn push(&mut self, src: ValueSrc, f: impl FnOnce(&mut Vars, &Ctx) -> EqKind) {
        let mut vars = Vars::default();
        let ctx = Ctx { sys: self.sys };
        let kind = f(&mut vars, &ctx);
        let value = match src {
            ValueSrc::Dim(c) => self.sys.constraints[c]
                .as_ref()
                .and_then(|r| r.def.value())
                .unwrap_or(0.0),
            _ => 0.0,
        };
        self.eqs.push(Equation {
            owner: self.owner,
            key: (self.key.0, self.key.1, self.n),
            vars: vars.list,
            kind,
            value,
            src,
        });
        self.n += 1;
    }
}

/// Access to the system while building local variables.
struct Ctx<'a> {
    sys: &'a System,
}

impl Ctx<'_> {
    fn p(&self, v: &mut Vars, point: usize) -> P {
        let d = self.sys.pd(point);
        [v.v(d.x), v.v(d.y)]
    }

    fn ent(&self, e: usize) -> &EntityData {
        &self.sys.entities[e].as_ref().expect("live entity").data
    }

    /// Radius of a circle or arc.
    fn rad(&self, v: &mut Vars, e: usize) -> Rad {
        match *self.ent(e) {
            EntityData::Circle { r, .. } => Rad::Param(v.v(r)),
            EntityData::Arc { c, s, .. } => Rad::Dist(self.p(v, c), self.p(v, s)),
            _ => unreachable!("validated as round"),
        }
    }

    fn line(&self, e: usize) -> (usize, usize) {
        match *self.ent(e) {
            EntityData::Line { p1, p2 } => (p1, p2),
            _ => unreachable!("validated as line"),
        }
    }

    fn centre(&self, e: usize) -> usize {
        self.ent(e).centre().expect("validated as round")
    }

    /// Centre, major axis end and minor radius parameter of an ellipse or
    /// an elliptical arc.
    fn oval(&self, e: usize) -> (usize, usize, usize) {
        match *self.ent(e) {
            EntityData::Ellipse { c, a, b } | EntityData::EllipticalArc { c, a, b, .. } => {
                (c, a, b)
            }
            _ => unreachable!("validated as an ellipse"),
        }
    }

    /// An equal spacing's anchor: its two points (a point twice).
    fn anchor(&self, v: &mut Vars, a: Anchor) -> [P; 2] {
        match a {
            Anchor::Point(p) => {
                let q = self.p(v, p.index());
                [q, q]
            }
            Anchor::Mid(p, q) => [self.p(v, p.index()), self.p(v, q.index())],
        }
    }

    /// How an equal spacing measures its intervals.
    fn interval(&self, v: &mut Vars, mode: SpacingMode) -> Interval {
        match mode {
            SpacingMode::Horizontal => Interval::Axis(0),
            SpacingMode::Vertical => Interval::Axis(1),
            SpacingMode::Along(e) => {
                let (p1, p2) = self.line(e.index());
                Interval::Along(self.p(v, p1), self.p(v, p2))
            }
            SpacingMode::PointToPoint => Interval::Distance,
        }
    }
}

pub(crate) fn prepare(sys: &System) -> Prepared {
    let (eqs, _) = compile(sys);
    let (comps, free) = components(sys, &eqs);
    Prepared { eqs, comps, free }
}

/// The equations of a system's entities and constraints in the rank
/// analysis's order (implicit equations first, then the constraints in
/// creation order), and the fitted spline ends a tangent controls (whose
/// natural end equations are left out): the planar row compilation, shared
/// by [`prepare`] and the spatial system's in-plane adapter
/// ([`compile_mapped`]).
pub(crate) fn compile(sys: &System) -> (Vec<Equation>, HashSet<(usize, usize)>) {
    let classes = sys.point_classes();
    // Points known to lie on each entity (by coincidence class): its end
    // points, the end of an ellipse's own major axis (mitcad#6135) and the
    // points every constraint that puts a point on a curve holds there:
    // point on curve, a midpoint (of a line or an arc), and collinear lines'
    // end points on each other's line. A tangent through one of them is a
    // join there (mitcad#2006: an arc starting at a line's midpoint; the
    // distance form is then implied by the midpoint).
    let mut on: Vec<Vec<(usize, usize)>> = vec![Vec::new(); sys.entities.len()];
    for (i, r) in sys.entities.iter().enumerate() {
        if let Some(r) = r
            && let Some(ends) = r.data.ends()
        {
            for p in ends {
                on[i].push((classes[p], p));
            }
        }
        if let Some(EntityData::Ellipse { a, .. } | EntityData::EllipticalArc { a, .. }) =
            r.as_ref().map(|r| &r.data)
        {
            on[i].push((classes[*a], *a));
        }
    }
    for (_, c) in sys.live_constraints() {
        match c.def {
            Constraint::PointOnCurve(p, e) | Constraint::Midpoint(p, e) => {
                on[e.index()].push((classes[p.index()], p.index()));
            }
            Constraint::Collinear(l1, l2) => {
                for (from, to) in [(l2, l1), (l1, l2)] {
                    if let Some(EntityData::Line { p1, p2 }) =
                        sys.entities[from.index()].as_ref().map(|r| &r.data)
                    {
                        for p in [*p1, *p2] {
                            on[to.index()].push((classes[p], p));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Tangent formulations, and fitted spline ends controlled by tangents.
    let mut tangent_plans: Vec<Option<TanPlan>> = Vec::new();
    let mut controlled: HashSet<(usize, usize)> = HashSet::new();
    // The spline ends of those that are smooth joins (mitcad#2627): they
    // hold the curvature too, so a fit point's own tangent there gives way
    // entirely, where a tangency keeps its length.
    let mut smooth: HashSet<(usize, usize)> = HashSet::new();
    for (i, c) in sys.constraints.iter().enumerate() {
        let joins_smoothly = matches!(
            c,
            Some(ConstraintRec {
                def: Constraint::Smooth(..) | Constraint::SmoothAt { .. },
                ..
            })
        );
        let plan = match c {
            Some(
                rec @ ConstraintRec {
                    def: Constraint::Tangent(a, b),
                    ..
                },
            ) => Some(tangent_plan(sys, &classes, &on, rec, *a, *b, None)),
            Some(ConstraintRec {
                def: Constraint::Smooth(a, b),
                ..
            }) => Some(smooth_plan(sys, &classes, *a, *b, None)),
            Some(
                rec @ ConstraintRec {
                    def: Constraint::TangentAt { a, b, at },
                    ..
                },
            ) => Some(tangent_plan(
                sys,
                &classes,
                &on,
                rec,
                *a,
                *b,
                Some(at.index()),
            )),
            Some(ConstraintRec {
                def: Constraint::SmoothAt { a, b, at },
                ..
            }) => Some(smooth_plan(sys, &classes, *a, *b, Some(at.index()))),
            _ => None,
        };
        if let Some(TanPlan::SplineEnd {
            spline,
            end,
            other,
            other_end,
        }) = &plan
        {
            controlled.insert((*spline, *end));
            if let Some(oe) = other_end {
                controlled.insert((*other, *oe));
            }
            if joins_smoothly {
                smooth.insert((*spline, *end));
                if let Some(oe) = other_end {
                    smooth.insert((*other, *oe));
                }
            }
        }
        tangent_plans.push(plan);
        debug_assert_eq!(tangent_plans.len(), i + 1);
    }

    let mut b = Builder {
        sys,
        eqs: Vec::new(),
        owner: Owner::Entity(0),
        key: (0, 0),
        n: 0,
    };
    for (i, r) in sys.entities.iter().enumerate() {
        let Some(r) = r else { continue };
        b.owner = Owner::Entity(i);
        b.key = (0, r.seq);
        b.n = 0;
        entity_equations(&mut b, &r.data, i, &controlled, &smooth);
    }
    // Perpendicular to a spline or to the offset of a curve (mitcad#3902).
    let perp_plans: Vec<Option<PerpPlan>> = sys
        .constraints
        .iter()
        .map(|c| {
            c.as_ref()
                .and_then(|r| perpendicular_plan(sys, &classes, &on, r))
        })
        .collect();
    for (i, r) in sys.live_constraints() {
        b.owner = Owner::Constraint(i);
        b.key = (1, r.seq);
        b.n = 0;
        if let Some(plan) = &perp_plans[i] {
            perpendicular_equations(&mut b, plan);
            continue;
        }
        constraint_equations(&mut b, r, i, &classes, tangent_plans[i].as_ref());
    }
    let mut eqs = b.eqs;
    eqs.sort_by_key(|e| e.key);
    (eqs, controlled)
}

/// The in-plane adapter of the spatial system (mitcad#1542): [`compile`]'s
/// equations of the constraints `keep` selects, each unknown of `sys`
/// replaced by `column(unknown)` (the spatial system's column of the same
/// coordinate or scalar), and the fitted spline ends tangents control. The
/// residuals are the planar ones; only their columns change.
pub(crate) fn compile_mapped(
    sys: &System,
    keep: impl Fn(usize) -> bool,
    column: impl Fn(usize) -> usize,
) -> (Vec<Equation>, HashSet<(usize, usize)>) {
    let (eqs, controlled) = compile(sys);
    let eqs = eqs
        .into_iter()
        .filter(|e| e.constraint().is_some_and(&keep))
        .map(|mut e| {
            for g in &mut e.vars {
                *g = column(*g);
            }
            e
        })
        .collect();
    (eqs, controlled)
}

fn entity_equations(
    b: &mut Builder,
    data: &EntityData,
    idx: usize,
    controlled: &HashSet<(usize, usize)>,
    smooth: &HashSet<(usize, usize)>,
) {
    match data {
        EntityData::Arc { c, s, e } => {
            let (c, s, e) = (*c, *s, *e);
            b.push(ValueSrc::Zero, |v, x| EqKind::RadDiff {
                a: Rad::Dist(x.p(v, c), x.p(v, e)),
                b: Rad::Dist(x.p(v, c), x.p(v, s)),
            });
        }
        EntityData::EllipticalArc {
            c,
            a,
            b: minor,
            s,
            e,
            ts,
            te,
        } => {
            for (p, t) in [(*s, *ts), (*e, *te)] {
                for axis in 0..2 {
                    b.push(ValueSrc::Zero, |v, x| EqKind::Ellipse {
                        p: x.p(v, p),
                        c: x.p(v, *c),
                        a: x.p(v, *a),
                        b: v.v(*minor),
                        t: v.v(t),
                        axis,
                    });
                }
            }
        }
        EntityData::Fitted {
            basis,
            fit,
            ctrl,
            params,
            ends,
            targets,
            free,
            ..
        } => {
            // The fit points at the parameters (a closed spline's last
            // parameter is its first point's again).
            let k = params.len() - 1;
            let support_eq =
                |b: &mut Builder, t: f64, what: &dyn Fn(&mut Vars, &Ctx) -> SplineEq| {
                    let range = basis.support(t);
                    let first = *range.start();
                    b.push(ValueSrc::Zero, |v, x| EqKind::Spline {
                        basis: basis.clone(),
                        first,
                        ctrl: range.clone().map(|i| x.p(v, ctrl[i])).collect(),
                        t: TParam::Const(t),
                        what: what(v, x),
                    });
                };
            // A fit point's own tangent (mitcad#2627), by parameter index.
            let target = |j: usize| targets.get(j).copied().flatten();
            // A free one's unknowns (mitcad#3619), by parameter index (a
            // closed spline's closing point's are its first point's).
            let unknown = |j: usize| {
                let j = if j == fit.len() { 0 } else { j };
                free.get(j).copied().flatten()
            };
            // `C'(t)` at parameter index `j` is its own tangent: the fixed
            // value, or the free unknowns.
            let first = |b: &mut Builder, j: usize, t: f64, d: [f64; 2]| {
                for (axis, &value) in d.iter().enumerate() {
                    match unknown(j) {
                        Some(u) => support_eq(b, t, &|v, _| SplineEq::FirstVar {
                            axis,
                            d: v.v(u[axis]),
                        }),
                        None => support_eq(b, t, &|_, _| SplineEq::First { axis, value }),
                    }
                }
            };
            for j in 1..k {
                for axis in 0..2 {
                    let p = fit[j];
                    support_eq(b, params[j], &|v, x| SplineEq::Coord { p: x.p(v, p), axis });
                }
                if let Some(d) = target(j) {
                    first(b, j, params[j], d);
                }
            }
            let (lo, hi) = basis.domain();
            let periodic = ends[0] == SplineEnd::Periodic;
            for (end, t) in [(0, lo), (1, hi)] {
                let taken = controlled.contains(&(idx, end));
                let j = if end == 0 { 0 } else { k };
                match target(j) {
                    // A closed spline's first point: below.
                    Some(_) if periodic => {}
                    Some(d) if !taken => first(b, j, t, d),
                    // A free tangent at an end a tangency or a smooth join
                    // takes (mitcad#3619): the curve's, so that the join
                    // holds its direction (and a smooth one its length).
                    Some(d) if unknown(j).is_some() => first(b, j, t, d),
                    // A tangency takes the direction; the tangent's length
                    // stays. A smooth join takes both.
                    Some(d) if !smooth.contains(&(idx, end)) => {
                        support_eq(b, t, &|_, _| SplineEq::Speed {
                            value: d[0].hypot(d[1]),
                        });
                    }
                    Some(_) => {}
                    None => {
                        if ends[end] == SplineEnd::Natural && !taken {
                            for axis in 0..2 {
                                support_eq(b, t, &|_, _| SplineEq::Second { axis });
                            }
                        }
                    }
                }
            }
            if periodic && let Some(d) = target(0) {
                // A closed spline whose first point has its own tangent: it
                // at both ends, or where a tangency takes the direction,
                // the same first derivative at both ends and its length.
                if controlled.contains(&(idx, 0)) {
                    for axis in 0..2 {
                        b.push(ValueSrc::Zero, |v, x| EqKind::Spline {
                            basis: basis.clone(),
                            first: 0,
                            ctrl: ctrl.iter().map(|&p| x.p(v, p)).collect(),
                            t: TParam::Const(lo),
                            what: SplineEq::Periodic { order: 1, axis },
                        });
                    }
                    if unknown(0).is_some() {
                        // Free (mitcad#3619): the curve's, its length free.
                        first(b, 0, lo, d);
                    } else {
                        support_eq(b, lo, &|_, _| SplineEq::Speed {
                            value: d[0].hypot(d[1]),
                        });
                    }
                } else {
                    for t in [lo, hi] {
                        first(b, 0, t, d);
                    }
                }
            } else if periodic {
                // A closed spline (mitcad#783): the same first and second
                // derivatives at both ends, over all control points (the
                // supports of both ends). A tangent at the closing point
                // keeps them.
                for order in 1..=2 {
                    for axis in 0..2 {
                        b.push(ValueSrc::Zero, |v, x| EqKind::Spline {
                            basis: basis.clone(),
                            first: 0,
                            ctrl: ctrl.iter().map(|&p| x.p(v, p)).collect(),
                            t: TParam::Const(lo),
                            what: SplineEq::Periodic { order, axis },
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

/// The end of an open curve (`ends`) at the point `at` (mitcad#783): the one
/// joined to it, else the nearer one.
fn end_at(sys: &System, classes: &[usize], ends: [usize; 2], at: usize) -> usize {
    let d = |p: usize| {
        if classes[p] == classes[at] {
            -1.0
        } else {
            sys.xy(p).sub(sys.xy(at)).norm()
        }
    };
    usize::from(d(ends[1]) < d(ends[0]))
}

/// A spline tangent or smooth to itself (mitcad#783): its start joined to
/// its end, where its two ends meet.
fn self_join(spline: usize) -> TanPlan {
    TanPlan::SplineEnd {
        spline,
        end: 0,
        other: spline,
        other_end: Some(1),
    }
}

/// How the tangent `rec` of `a` and `b` is formulated; `at` is the point of a
/// tangent at a chosen end (mitcad#783). A line, circle or arc and a spline
/// touch at a point they share when there is one, else at the contact of
/// `rec`'s own.
fn tangent_plan(
    sys: &System,
    classes: &[usize],
    on: &[Vec<(usize, usize)>],
    rec: &ConstraintRec,
    a: EntityId,
    b: EntityId,
    at: Option<usize>,
) -> TanPlan {
    if a == b {
        return self_join(a.index());
    }
    // Splines last: a spline is `hi` whenever one takes part. An ellipse or
    // elliptical arc (kind 2) touches a circle or arc (mitcad#3235), and an
    // elliptical arc joins a spline at their ends (setup_tangent).
    let kind = |e: usize| match sys.entities[e].as_ref().expect("live").data {
        EntityData::Line { .. } => 0,
        EntityData::Circle { .. } | EntityData::Arc { .. } => 1,
        EntityData::Ellipse { .. } | EntityData::EllipticalArc { .. } => 2,
        _ => 3,
    };
    let (mut lo, mut hi) = (a.index(), b.index());
    if kind(lo) > kind(hi) {
        std::mem::swap(&mut lo, &mut hi);
    }
    // A point on both curves: the chosen one when it is.
    let common = |x: &[(usize, usize)], y: &[(usize, usize)]| {
        let shared = |c: usize| y.iter().any(|&(cy, _)| cy == c);
        let both = |c: usize| x.iter().any(|&(cx, _)| cx == c) && shared(c);
        let chosen = at.map(|at| classes[at]).filter(|&c| both(c));
        x.iter()
            .find(|&&(cx, _)| chosen.is_none_or(|c| c == cx) && shared(cx))
            .map(|&(_, p)| p)
    };
    let spline_ends = |e: usize| {
        sys.entities[e]
            .as_ref()
            .expect("live")
            .data
            .ends()
            .expect("open")
    };
    match (kind(lo), kind(hi)) {
        (0, 1) => match common(&on[lo], &on[hi]) {
            Some(x) => TanPlan::LineRoundAt {
                line: lo,
                round: hi,
                x,
            },
            None => TanPlan::LineRound {
                line: lo,
                round: hi,
            },
        },
        (1, 1) => match common(&on[lo], &on[hi]) {
            Some(x) => TanPlan::RoundsAt { a: lo, b: hi, x },
            None => TanPlan::Rounds { a: lo, b: hi },
        },
        // At a point on both curves (an end of the arc held on the ellipse,
        // a shared end, a point on both), else where the contact parameter
        // puts it. A circular arc and an elliptical arc that share an end
        // there are held as a Sketch Fillet's join (mitcad#3233).
        (1, 2) => {
            let x = common(&on[lo], &on[hi]);
            let shared_end = x.and_then(|x| {
                let arc = sys.entities[hi].as_ref().expect("live");
                if !matches!(arc.data, EntityData::EllipticalArc { .. }) {
                    return None;
                }
                let other = sys.entities[lo].as_ref().and_then(|r| r.data.ends())?;
                let end = arc
                    .data
                    .ends()?
                    .iter()
                    .position(|&p| classes[p] == classes[x])?;
                other
                    .iter()
                    .any(|&q| classes[q] == classes[x])
                    .then_some(end)
            });
            match (x, shared_end) {
                (_, Some(end)) => TanPlan::EllipseEnd {
                    arc: hi,
                    end,
                    other: lo,
                },
                (Some(x), None) => TanPlan::EllipseRoundAt {
                    round: lo,
                    oval: hi,
                    x,
                },
                (None, None) => TanPlan::EllipseRound {
                    round: lo,
                    oval: hi,
                },
            }
        }
        // A line and a full ellipse (mitcad#4623): at a point on both (an
        // end of the line held on the ellipse by a coincident, the chosen
        // one when it is), else at the contact parameter.
        (0, 2)
            if matches!(
                sys.entities[hi].as_ref().expect("live").data,
                EntityData::Ellipse { .. }
            ) =>
        {
            match common(&on[lo], &on[hi]) {
                Some(x) => TanPlan::EllipseLineAt {
                    line: lo,
                    oval: hi,
                    x,
                },
                None => TanPlan::EllipseLine { line: lo, oval: hi },
            }
        }
        // A line at an end of an elliptical arc (mitcad#3233): the chosen
        // end, else the one the line ends at (setup_tangent allows only a
        // shared end).
        (0, 2) => {
            let ends = spline_ends(hi);
            let end = match at {
                Some(at) => end_at(sys, classes, ends, at),
                None => {
                    let other = sys.entities[lo].as_ref().and_then(|r| r.data.ends());
                    let joined = |p: usize| {
                        other.is_some_and(|o| o.iter().any(|&q| classes[q] == classes[p]))
                    };
                    usize::from(!joined(ends[0]) && joined(ends[1]))
                }
            };
            TanPlan::EllipseEnd {
                arc: hi,
                end,
                other: lo,
            }
        }
        (k, _) => {
            let ends = spline_ends(hi);
            // Two splines, or a spline and an elliptical arc: end to end.
            if k >= 2 {
                let other = spline_ends(lo);
                if let Some(at) = at {
                    return TanPlan::SplineEnd {
                        spline: hi,
                        end: end_at(sys, classes, ends, at),
                        other: lo,
                        other_end: Some(end_at(sys, classes, other, at)),
                    };
                }
                let mut best = (f64::INFINITY, 0, 0);
                for (i, &p) in ends.iter().enumerate() {
                    for (j, &q) in other.iter().enumerate() {
                        let d = if classes[p] == classes[q] {
                            -1.0
                        } else {
                            sys.xy(p).sub(sys.xy(q)).norm()
                        };
                        if d < best.0 {
                            best = (d, i, j);
                        }
                    }
                }
                return TanPlan::SplineEnd {
                    spline: hi,
                    end: best.1,
                    other: lo,
                    other_end: Some(best.2),
                };
            }
            // A chosen point the two share inside the spline (mitcad#8057).
            let places = places_inside(sys, classes, on, hi, lo);
            let chosen = at.and_then(|at| places.iter().find(|p| p.class == classes[at]));
            if let Some(place) = chosen {
                return TanPlan::SplineShared {
                    spline: hi,
                    other: lo,
                    t: place.t,
                };
            }
            // The spline's end on the other curve: the chosen one, or the
            // first one; inside the spline when the end is not on it.
            let on_other = |end: usize| on[lo].iter().any(|&(c, _)| c == classes[ends[end]]);
            let end = match at {
                Some(at) => {
                    let end = end_at(sys, classes, ends, at);
                    on_other(end).then_some(end)
                }
                None => (0..2).find(|&end| on_other(end)),
            };
            if let Some(end) = end {
                return TanPlan::SplineEnd {
                    spline: hi,
                    end,
                    other: lo,
                    other_end: None,
                };
            }
            match touching_place(sys, rec, hi, lo, &places) {
                Some(t) => TanPlan::SplineShared {
                    spline: hi,
                    other: lo,
                    t,
                },
                None => TanPlan::SplineInterior {
                    spline: hi,
                    other: lo,
                },
            }
        }
    }
}

// A line, circle or arc tangent to a spline at a point the two share inside
// the spline (mitcad#8057).
/// How near the shared point, as a share of the sketch's size, a contact of
/// the tangent's own is the same place.
const SAME_CONTACT: f64 = 1e-3;

/// A point inside a spline (not one of its ends) that another curve meets.
struct SplinePlace {
    /// The point's coincidence class.
    class: usize,
    /// The spline's parameter there, and its value now.
    t: SplineT,
    value: f64,
}

/// The places inside the spline `spline` where the curve `other` meets it: a
/// fitted spline's fit points on `other`, and the points on `other` that a
/// point on curve holds on the spline, at that constraint's parameter.
fn places_inside(
    sys: &System,
    classes: &[usize],
    on: &[Vec<(usize, usize)>],
    spline: usize,
    other: usize,
) -> Vec<SplinePlace> {
    let data = &sys.entities[spline].as_ref().expect("live").data;
    let ends = data.ends();
    let inside = |p: usize| {
        let at_end = ends.is_some_and(|e| e.iter().any(|&q| classes[q] == classes[p]));
        !at_end && on[other].iter().any(|&(c, _)| c == classes[p])
    };
    let mut places = Vec::new();
    if let EntityData::Fitted { fit, params, .. } = data {
        for (&p, &t) in fit.iter().zip(params) {
            if inside(p) {
                places.push(SplinePlace {
                    class: classes[p],
                    t: SplineT::Const(t),
                    value: t,
                });
            }
        }
    }
    for (_, r) in sys.live_constraints() {
        if let Constraint::PointOnCurve(p, e) = r.def
            && e.index() == spline
            && inside(p.index())
            && let Some(&g) = r.params.first()
        {
            places.push(SplinePlace {
                class: classes[p.index()],
                t: SplineT::Var(g),
                value: sys.params[g],
            });
        }
    }
    places
}

/// The one of `places` where the tangent `rec` of `other` and the spline
/// holds: where the two run nearest to the same direction. A tangent that
/// touched the spline already, when it was added or as the geometry is now,
/// keeps that contact: the place it is at, or None when it is elsewhere (a
/// line with an end held on the spline that touches it farther along).
fn touching_place(
    sys: &System,
    rec: &ConstraintRec,
    spline: usize,
    other: usize,
    places: &[SplinePlace],
) -> Option<SplineT> {
    let turn = |place: &SplinePlace| {
        let (p, d1) = sys.spline_frame(spline, place.value);
        sys.touch_gap(other, p, d1).1.abs()
    };
    let own = rec
        .params
        .first()
        .map(|&g| sys.params[g])
        .filter(|&t| rec.touches || sys.touches_spline(other, spline, t));
    let Some(own) = own else {
        return places
            .iter()
            .min_by(|x, y| turn(x).total_cmp(&turn(y)))
            .map(|place| place.t);
    };
    let contact = sys.spline_frame(spline, own).0;
    let away = |place: &SplinePlace| {
        let (p, _) = sys.spline_frame(spline, place.value);
        p.sub(contact).norm()
    };
    places
        .iter()
        .min_by(|x, y| away(x).total_cmp(&away(y)))
        .filter(|place| {
            away(place) <= SAME_CONTACT * sys.scale()
                || sys.touches_spline(other, spline, place.value)
        })
        .map(|place| place.t)
}

/// The joined ends of a smooth (G2) constraint: the spline's end and the
/// other curve's end (nearest ends if they are not joined), those at `at`
/// when it is given (mitcad#783).
fn smooth_plan(
    sys: &System,
    classes: &[usize],
    a: EntityId,
    b: EntityId,
    at: Option<usize>,
) -> TanPlan {
    if a == b {
        return self_join(a.index());
    }
    let data = |e: usize| &sys.entities[e].as_ref().expect("live").data;
    let (spline, other) = if data(a.index()).spline().is_some() {
        (a.index(), b.index())
    } else {
        (b.index(), a.index())
    };
    let (es, eo) = (
        data(spline).ends().expect("open"),
        data(other).ends().expect("open"),
    );
    if let Some(at) = at {
        return TanPlan::SplineEnd {
            spline,
            end: end_at(sys, classes, es, at),
            other,
            other_end: Some(end_at(sys, classes, eo, at)),
        };
    }
    let mut best = (f64::INFINITY, 0, 0);
    for (i, &p) in es.iter().enumerate() {
        for (j, &q) in eo.iter().enumerate() {
            let d = if classes[p] == classes[q] {
                -1.0
            } else {
                sys.xy(p).sub(sys.xy(q)).norm()
            };
            if d < best.0 {
                best = (d, i, j);
            }
        }
    }
    TanPlan::SplineEnd {
        spline,
        end: best.1,
        other,
        other_end: Some(best.2),
    }
}

/// Signed curvature at an end, parametrized from the end into the curve.
fn curvature_term(v: &mut Vars, x: &Ctx, e: usize, end: usize) -> CurvTerm {
    let sign = if end == 0 { 1.0 } else { -1.0 };
    match x.ent(e) {
        EntityData::Arc { c, s, .. } => CurvTerm::Arc {
            c: x.p(v, *c),
            s: x.p(v, *s),
            sign,
        },
        EntityData::BSpline { basis, ctrl } | EntityData::Fitted { basis, ctrl, .. } => {
            let (lo, hi) = basis.domain();
            CurvTerm::Spline {
                basis: basis.clone(),
                ctrl: ctrl.iter().map(|&p| x.p(v, p)).collect(),
                t: if end == 0 { lo } else { hi },
                sign,
            }
        }
        // At the arc's end parameter (mitcad#2107).
        EntityData::EllipticalArc {
            c,
            a,
            b: minor,
            ts,
            te,
            ..
        } => CurvTerm::Ellipse {
            c: x.p(v, *c),
            a: x.p(v, *a),
            b: v.v(*minor),
            t: v.v(if end == 0 { *ts } else { *te }),
            sign,
        },
        _ => CurvTerm::Zero,
    }
}

/// End point and the neighbouring control point of a spline end.
fn spline_leg(data: &EntityData, end: usize) -> (usize, usize) {
    let (_, ctrl) = data.spline().expect("spline");
    let n = ctrl.len() - 1;
    if end == 0 {
        (ctrl[0], ctrl[1])
    } else {
        (ctrl[n], ctrl[n - 1])
    }
}

// Perpendicular to a spline or to the offset of a curve (mitcad#3902).
/// Where a Perpendicular of a line and a spline, or a line at right angles
/// to the offset of a curve, holds: at a place the line meets already
/// when there is one (a spline end with clamped knots, a fitted spline's
/// fit point, a point of the line held on the spline by point on curve or
/// on the same offset), else at the constraint's own contact. None for
/// every other constraint.
fn perpendicular_plan(
    sys: &System,
    classes: &[usize],
    on: &[Vec<(usize, usize)>],
    rec: &ConstraintRec,
) -> Option<PerpPlan> {
    let data = |e: usize| sys.entities[e].as_ref().map(|r| &r.data);
    // A point the line meets: one of its ends, or a point held on it.
    let meets = |line: usize, p: usize| on[line].iter().any(|&(c, _)| c == classes[p]);
    match rec.def {
        Constraint::Perpendicular(a, b) => {
            let (line, spline) = [(a, b), (b, a)]
                .into_iter()
                .map(|(l, s)| (l.index(), s.index()))
                .find(|&(l, s)| {
                    matches!(data(l), Some(EntityData::Line { .. }))
                        && data(s).is_some_and(|d| d.spline().is_some())
                })?;
            let d = data(spline)?;
            let (basis, _) = d.spline()?;
            let shared = |t: SplineT| PerpPlan::Spline {
                line,
                spline,
                t,
                shared: true,
            };
            let (lo, hi) = basis.domain();
            if basis.is_clamped()
                && let Some(ends) = d.ends()
            {
                for (p, t) in [(ends[0], lo), (ends[1], hi)] {
                    if meets(line, p) {
                        return Some(shared(SplineT::Const(t)));
                    }
                }
            }
            if let EntityData::Fitted { fit, params, .. } = d {
                for (&p, &t) in fit.iter().zip(params) {
                    if meets(line, p) {
                        return Some(shared(SplineT::Const(t)));
                    }
                }
            }
            for (_, r) in sys.live_constraints() {
                if let Constraint::PointOnCurve(p, e) = r.def
                    && e.index() == spline
                    && meets(line, p.index())
                    && let Some(&g) = r.params.first()
                {
                    return Some(shared(SplineT::Var(g)));
                }
            }
            Some(PerpPlan::Spline {
                line,
                spline,
                t: SplineT::Var(*rec.params.first()?),
                shared: false,
            })
        }
        Constraint::OffsetPerpendicular {
            line,
            curve,
            left,
            at,
        } => {
            let line = line.index();
            let same_side = |l: f64| (l - left).abs() <= 1e-9 * left.abs().max(1.0);
            for (_, r) in sys.live_constraints() {
                if let Constraint::PointOnOffset {
                    point,
                    curve: c,
                    left: l,
                    at: held,
                } = r.def
                    && c == curve
                    && same_side(l)
                    && meets(line, point.index())
                {
                    return Some(PerpPlan::Offset {
                        line,
                        curve: curve.index(),
                        left,
                        at: held,
                        param: r.params.first().copied(),
                        shared: true,
                    });
                }
            }
            Some(PerpPlan::Offset {
                line,
                curve: curve.index(),
                left,
                at,
                param: rec.params.first().copied(),
                shared: false,
            })
        }
        _ => None,
    }
}

/// The rows of a [`PerpPlan`]: the line across the curve's tangent at the
/// contact, and with a contact of its own the contact on the line.
fn perpendicular_equations(b: &mut Builder, plan: &PerpPlan) {
    let z = ValueSrc::Zero;
    match *plan {
        PerpPlan::Spline {
            line,
            spline,
            t,
            shared,
        } => {
            let rows: &[bool] = if shared { &[true] } else { &[false, true] };
            for &across in rows {
                b.push(z, |v, x| {
                    let (basis, ctrl) = x.ent(spline).spline().expect("spline");
                    let (p1, p2) = x.line(line);
                    let (a, bb) = (x.p(v, p1), x.p(v, p2));
                    let ctrl: Vec<P> = ctrl.iter().map(|&p| x.p(v, p)).collect();
                    let t = match t {
                        SplineT::Const(c) => TParam::Const(c),
                        SplineT::Var(g) => TParam::Var(v.v(g)),
                    };
                    EqKind::Spline {
                        basis: basis.clone(),
                        first: 0,
                        ctrl,
                        t,
                        what: if across {
                            SplineEq::PerpLine { a, b: bb }
                        } else {
                            SplineEq::OnLine { a, b: bb }
                        },
                    }
                });
            }
        }
        PerpPlan::Offset {
            line,
            curve,
            left,
            at,
            param,
            shared,
        } => {
            let rows: &[bool] = if shared { &[true] } else { &[false, true] };
            for &normal in rows {
                b.push(z, |v, x| {
                    let (src, t) = x.offset_src(v, curve, at, param);
                    let (p1, p2) = x.line(line);
                    EqKind::OffsetLine {
                        a: x.p(v, p1),
                        b: x.p(v, p2),
                        src,
                        t,
                        left,
                        normal,
                    }
                });
            }
        }
    }
}

fn tangent_equations(b: &mut Builder, rec: &ConstraintRec, plan: &TanPlan) {
    let z = ValueSrc::Zero;
    match *plan {
        TanPlan::LineRoundAt {
            line,
            round,
            x: contact,
        } => b.push(z, |v, x| {
            let (p1, p2) = x.line(line);
            EqKind::TanLineAt {
                a: x.p(v, p1),
                b: x.p(v, p2),
                e: x.p(v, contact),
                c: x.p(v, x.centre(round)),
            }
        }),
        TanPlan::LineRound { line, round } => b.push(z, |v, x| {
            let (p1, p2) = x.line(line);
            EqKind::TanLineCircle {
                a: x.p(v, p1),
                b: x.p(v, p2),
                c: x.p(v, x.centre(round)),
                r: x.rad(v, round),
                side: rec.side,
            }
        }),
        TanPlan::RoundsAt {
            a,
            b: bb,
            x: contact,
        } => b.push(z, |v, x| EqKind::TanCirclesAt {
            e: x.p(v, contact),
            c1: x.p(v, x.centre(a)),
            c2: x.p(v, x.centre(bb)),
        }),
        TanPlan::Rounds { a, b: bb } => b.push(z, |v, x| EqKind::TanCircles {
            c1: x.p(v, x.centre(a)),
            r1: x.rad(v, a),
            c2: x.p(v, x.centre(bb)),
            r2: x.rad(v, bb),
            internal: rec.side,
        }),
        TanPlan::SplineEnd {
            spline,
            end,
            other,
            other_end,
        } => b.push(z, |v, x| {
            // The leg points from the end into the curve; only its direction
            // up to sign matters for lines, and for circles the radius at the
            // end point is perpendicular to it.
            let (e0, e1) = spline_leg(x.ent(spline), end);
            let (l0, l1) = (x.p(v, e0), x.p(v, e1));
            match x.ent(other) {
                EntityData::Line { p1, p2 } => EqKind::DirParallel {
                    a1: x.p(v, *p1),
                    a2: x.p(v, *p2),
                    b1: l0,
                    b2: l1,
                },
                EntityData::Circle { .. } | EntityData::Arc { .. } => EqKind::DirPerp {
                    a1: x.p(v, x.centre(other)),
                    a2: l0,
                    b1: l0,
                    b2: l1,
                },
                // Along the elliptical arc's tangent at its joined end
                // (mitcad#2107).
                EntityData::EllipticalArc {
                    c,
                    a,
                    b: minor,
                    ts,
                    te,
                    ..
                } => EqKind::DirEllipse {
                    c: x.p(v, *c),
                    a: x.p(v, *a),
                    b: v.v(*minor),
                    t: v.v(if other_end.unwrap_or(0) == 0 {
                        *ts
                    } else {
                        *te
                    }),
                    l1: l0,
                    l2: l1,
                },
                _ => {
                    let (f0, f1) = spline_leg(x.ent(other), other_end.unwrap_or(0));
                    EqKind::DirParallel {
                        a1: x.p(v, f0),
                        a2: x.p(v, f1),
                        b1: l0,
                        b2: l1,
                    }
                }
            }
        }),
        TanPlan::EllipseEnd { arc, end, other } => b.push(z, |v, x| {
            let EntityData::EllipticalArc {
                c,
                a,
                b: minor,
                s,
                e,
                ts,
                te,
            } = *x.ent(arc)
            else {
                unreachable!("the plan's arc is an elliptical arc")
            };
            let (join, t) = if end == 0 { (s, ts) } else { (e, te) };
            let (c, a, minor, t) = (x.p(v, c), x.p(v, a), v.v(minor), v.v(t));
            match x.ent(other) {
                // The line along the elliptical arc's tangent at the join.
                EntityData::Line { p1, p2 } => EqKind::DirEllipse {
                    c,
                    a,
                    b: minor,
                    t,
                    l1: x.p(v, *p1),
                    l2: x.p(v, *p2),
                },
                // The circular arc's radius to the join across it.
                _ => EqKind::DirEllipsePerp {
                    c,
                    a,
                    b: minor,
                    t,
                    l1: x.p(v, x.centre(other)),
                    l2: x.p(v, join),
                },
            }
        }),
        TanPlan::SplineInterior { spline, other } => {
            spline_tangent_rows(b, spline, other, SplineT::Var(rec.params[0]), false);
        }
        TanPlan::SplineShared { spline, other, t } => {
            spline_tangent_rows(b, spline, other, t, true);
        }
        TanPlan::EllipseRoundAt {
            round,
            oval,
            x: contact,
        } => b.push(z, |v, x| {
            let (c, a, minor) = x.oval(oval);
            EqKind::TanEllipseAt {
                e: x.p(v, contact),
                c: x.p(v, c),
                a: x.p(v, a),
                b: v.v(minor),
                centre: x.p(v, x.centre(round)),
            }
        }),
        TanPlan::EllipseRound { round, oval } => {
            let t = rec.params[0];
            for tangent in [false, true] {
                b.push(z, |v, x| {
                    let (c, a, minor) = x.oval(oval);
                    EqKind::TanEllipseCircle {
                        c: x.p(v, c),
                        a: x.p(v, a),
                        b: v.v(minor),
                        t: v.v(t),
                        centre: x.p(v, x.centre(round)),
                        r: x.rad(v, round),
                        tangent,
                    }
                });
            }
        }
        // A line touching a full ellipse (mitcad#4623).
        TanPlan::EllipseLineAt {
            line,
            oval,
            x: contact,
        } => b.push(z, |v, x| {
            let (c, a, minor) = x.oval(oval);
            let (p1, p2) = x.line(line);
            EqKind::TanEllipseLineAt {
                e: x.p(v, contact),
                c: x.p(v, c),
                a: x.p(v, a),
                b: v.v(minor),
                l1: x.p(v, p1),
                l2: x.p(v, p2),
            }
        }),
        TanPlan::EllipseLine { line, oval } => {
            let t = rec.params[0];
            for along in [false, true] {
                b.push(z, |v, x| {
                    let (c, a, minor) = x.oval(oval);
                    let (p1, p2) = x.line(line);
                    let (c, a, minor, t) = (x.p(v, c), x.p(v, a), v.v(minor), v.v(t));
                    let (l1, l2) = (x.p(v, p1), x.p(v, p2));
                    if along {
                        EqKind::DirEllipse {
                            c,
                            a,
                            b: minor,
                            t,
                            l1,
                            l2,
                        }
                    } else {
                        EqKind::EllipseOnLine {
                            c,
                            a,
                            b: minor,
                            t,
                            l1,
                            l2,
                        }
                    }
                });
            }
        }
    }
}

/// The rows of a line, circle or arc (`other`) touching the inside of a
/// spline at the parameter `t`: its direction there, and the point on it
/// unless the two share that point already (`shared`).
fn spline_tangent_rows(b: &mut Builder, spline: usize, other: usize, t: SplineT, shared: bool) {
    let rows: &[bool] = if shared { &[true] } else { &[false, true] };
    for &tangent in rows {
        b.push(ValueSrc::Zero, |v, x| {
            let (basis, ctrl) = x.ent(spline).spline().expect("spline");
            let ctrl: Vec<P> = ctrl.iter().map(|&p| x.p(v, p)).collect();
            let what = match x.ent(other) {
                EntityData::Line { p1, p2 } => {
                    let (a, bb) = (x.p(v, *p1), x.p(v, *p2));
                    if tangent {
                        SplineEq::TanLine { a, b: bb }
                    } else {
                        SplineEq::OnLine { a, b: bb }
                    }
                }
                _ => {
                    let c = x.p(v, x.centre(other));
                    if tangent {
                        SplineEq::TanCircle { c }
                    } else {
                        SplineEq::OnCircle {
                            c,
                            r: x.rad(v, other),
                        }
                    }
                }
            };
            let t = match t {
                SplineT::Const(c) => TParam::Const(c),
                SplineT::Var(g) => TParam::Var(v.v(g)),
            };
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl,
                t,
                what,
            }
        });
    }
}

fn constraint_equations(
    b: &mut Builder,
    rec: &ConstraintRec,
    idx: usize,
    classes: &[usize],
    tangent: Option<&TanPlan>,
) {
    use Constraint::*;
    let z = ValueSrc::Zero;
    let dim = ValueSrc::Dim(idx);
    // `p1 - p2` per axis.
    let diff = |b: &mut Builder, p: usize, q: usize, axis: usize, src: ValueSrc, side: f64| {
        b.push(src, |v, x| {
            let (pp, qq) = (x.p(v, p), x.p(v, q));
            EqKind::Diff {
                a: pp[axis],
                b: qq[axis],
                side,
            }
        })
    };
    let sym = |b: &mut Builder, p: usize, q: usize, axis: usize| {
        b.push(z, |v, x| {
            let (a1, a2) = x.line(axis);
            EqKind::SymMid {
                p: x.p(v, p),
                q: x.p(v, q),
                a: x.p(v, a1),
                b: x.p(v, a2),
            }
        });
        b.push(z, |v, x| {
            let (a1, a2) = x.line(axis);
            EqKind::SymPerp {
                p: x.p(v, p),
                q: x.p(v, q),
                a: x.p(v, a1),
                b: x.p(v, a2),
            }
        });
    };
    let fixed = |b: &mut Builder, g: usize| {
        b.push(ValueSrc::Fixed, |v, _| EqKind::Fixed { a: v.v(g) });
    };
    let sys = b.sys;
    let ent = |e: EntityId| &sys.entities[e.index()].as_ref().expect("live").data;
    match rec.def {
        Coincident(p, q) => {
            for axis in 0..2 {
                diff(b, p.index(), q.index(), axis, z, 1.0);
            }
        }
        PointOnCurve(p, e) => {
            let p = p.index();
            match ent(e).clone() {
                EntityData::Line { p1, p2 } => b.push(z, |v, x| EqKind::PointLine {
                    p: x.p(v, p),
                    a: x.p(v, p1),
                    b: x.p(v, p2),
                    side: 1.0,
                }),
                EntityData::Circle { c, .. } | EntityData::Arc { c, .. } => {
                    b.push(z, |v, x| EqKind::OnCircle {
                        p: x.p(v, p),
                        c: x.p(v, c),
                        r: x.rad(v, e.index()),
                    })
                }
                EntityData::Ellipse { c, a, b: minor }
                | EntityData::EllipticalArc { c, a, b: minor, .. } => {
                    for axis in 0..2 {
                        b.push(z, |v, x| EqKind::Ellipse {
                            p: x.p(v, p),
                            c: x.p(v, c),
                            a: x.p(v, a),
                            b: v.v(minor),
                            t: v.v(rec.params[0]),
                            axis,
                        });
                    }
                }
                EntityData::BSpline { basis, ctrl } | EntityData::Fitted { basis, ctrl, .. } => {
                    for axis in 0..2 {
                        b.push(z, |v, x| EqKind::Spline {
                            basis: basis.clone(),
                            first: 0,
                            ctrl: ctrl.iter().map(|&q| x.p(v, q)).collect(),
                            t: TParam::Var(v.v(rec.params[0])),
                            what: SplineEq::Coord { p: x.p(v, p), axis },
                        });
                    }
                }
            }
        }
        Horizontal(l) | Vertical(l) => {
            let axis = if matches!(rec.def, Horizontal(_)) {
                1
            } else {
                0
            };
            let EntityData::Line { p1, p2 } = *ent(l) else {
                return;
            };
            diff(b, p2, p1, axis, z, 1.0);
        }
        HorizontalPoints(p, q) => diff(b, q.index(), p.index(), 1, z, 1.0),
        VerticalPoints(p, q) => diff(b, q.index(), p.index(), 0, z, 1.0),
        // A line and a circle or arc: the center on the infinite line, as
        // point on curve writes it; two circles or arcs: they cross at right
        // angles (mitcad#2114).
        Perpendicular(e1, e2)
            if !matches!(
                (ent(e1), ent(e2)),
                (EntityData::Line { .. }, EntityData::Line { .. })
            ) =>
        {
            match (ent(e1), ent(e2)) {
                (EntityData::Line { p1, p2 }, round) | (round, EntityData::Line { p1, p2 }) => {
                    let (p1, p2) = (*p1, *p2);
                    let c = round.centre().expect("round");
                    b.push(z, |v, x| EqKind::PointLine {
                        p: x.p(v, c),
                        a: x.p(v, p1),
                        b: x.p(v, p2),
                        side: 1.0,
                    });
                }
                _ => {
                    let (i1, i2) = (e1.index(), e2.index());
                    b.push(z, |v, x| EqKind::PerpCircles {
                        c1: x.p(v, x.centre(i1)),
                        r1: x.rad(v, i1),
                        c2: x.p(v, x.centre(i2)),
                        r2: x.rad(v, i2),
                    });
                }
            }
        }
        Parallel(l1, l2) | Perpendicular(l1, l2) => {
            let par = matches!(rec.def, Parallel(..));
            b.push(z, |v, x| {
                let (a1, a2) = x.line(l1.index());
                let (b1, b2) = x.line(l2.index());
                let (a1, a2, b1, b2) = (x.p(v, a1), x.p(v, a2), x.p(v, b1), x.p(v, b2));
                if par {
                    EqKind::Parallel { a1, a2, b1, b2 }
                } else {
                    EqKind::Perpendicular { a1, a2, b1, b2 }
                }
            });
        }
        Tangent(..) | TangentAt { .. } => {
            if let Some(plan) = tangent {
                tangent_equations(b, rec, plan);
            }
        }
        Smooth(..) | SmoothAt { .. } => {
            if let Some(
                plan @ TanPlan::SplineEnd {
                    spline,
                    end,
                    other,
                    other_end,
                },
            ) = tangent
            {
                tangent_equations(b, rec, plan);
                let (spline, end, other) = (*spline, *end, *other);
                let other_end = other_end.unwrap_or(0);
                b.push(z, |v, x| EqKind::Curvature {
                    a: curvature_term(v, x, spline, end),
                    b: curvature_term(v, x, other, other_end),
                });
            }
        }
        Equal(e1, e2) => {
            if matches!(ent(e1), EntityData::Line { .. }) {
                b.push(z, |v, x| {
                    let (a1, a2) = x.line(e1.index());
                    let (b1, b2) = x.line(e2.index());
                    EqKind::EqualLength {
                        a1: x.p(v, a1),
                        a2: x.p(v, a2),
                        b1: x.p(v, b1),
                        b2: x.p(v, b2),
                    }
                });
            } else if let (
                EntityData::Ellipse { b: s1, .. } | EntityData::EllipticalArc { b: s1, .. },
                EntityData::Ellipse { b: s2, .. } | EntityData::EllipticalArc { b: s2, .. },
            ) = (ent(e1), ent(e2))
            {
                // Ellipses are equal in their minor radius.
                let (s1, s2) = (*s1, *s2);
                b.push(z, |v, _| EqKind::RadDiff {
                    a: Rad::Param(v.v(s1)),
                    b: Rad::Param(v.v(s2)),
                });
            } else {
                b.push(z, |v, x| EqKind::RadDiff {
                    a: x.rad(v, e1.index()),
                    b: x.rad(v, e2.index()),
                });
            }
        }
        FixPoint(p) => {
            let d = b.sys.pd(p.index());
            fixed(b, d.x);
            fixed(b, d.y);
        }
        FixEntity(e) => {
            let data = ent(e).clone();
            // Only as many equations as the entity has degrees of freedom, so
            // that fixing it is never reported as redundant.
            match data {
                EntityData::Arc { c, s, e: end } => {
                    for p in [c, s] {
                        let d = sys.pd(p);
                        fixed(b, d.x);
                        fixed(b, d.y);
                    }
                    // The end point is on the circle: fix the coordinate that
                    // moves most along it.
                    let r = sys.xy(end).sub(sys.xy(c));
                    let d = sys.pd(end);
                    fixed(b, if r.y.abs() >= r.x.abs() { d.x } else { d.y });
                    return;
                }
                EntityData::EllipticalArc {
                    c,
                    a,
                    b: minor,
                    ts,
                    te,
                    ..
                } => {
                    for p in [c, a] {
                        let d = sys.pd(p);
                        fixed(b, d.x);
                        fixed(b, d.y);
                    }
                    for g in [minor, ts, te] {
                        fixed(b, g);
                    }
                    return;
                }
                _ => {}
            }
            let mut pts = match &data {
                EntityData::Fitted { fit, .. } => fit.clone(),
                _ => data.points(),
            };
            if let EntityData::Fitted { ctrl, ends, .. } = &data {
                // Free ends: their tangent handles are fixed too.
                if ends[0] == SplineEnd::Free {
                    pts.push(ctrl[1]);
                }
                if ends[1] == SplineEnd::Free && ctrl.len() > 3 {
                    pts.push(ctrl[ctrl.len() - 2]);
                }
            }
            for p in pts {
                let d = b.sys.pd(p);
                fixed(b, d.x);
                fixed(b, d.y);
            }
            for s in data.scalars() {
                fixed(b, s);
            }
            // Free tangents (mitcad#3619) stay as they are too.
            if let EntityData::Fitted { free, .. } = &data {
                for u in free.iter().flatten() {
                    fixed(b, u[0]);
                    fixed(b, u[1]);
                }
            }
        }
        Midpoint(p, e) => {
            let p = p.index();
            match *ent(e) {
                EntityData::Line { p1, p2 } => {
                    for axis in 0..2 {
                        b.push(z, |v, x| EqKind::Mid {
                            m: x.p(v, p)[axis],
                            a: x.p(v, p1)[axis],
                            b: x.p(v, p2)[axis],
                        });
                    }
                }
                EntityData::Arc { c, s, e } => {
                    for axis in 0..2 {
                        b.push(z, |v, x| EqKind::ArcMid {
                            m: x.p(v, p),
                            c: x.p(v, c),
                            s: x.p(v, s),
                            e: x.p(v, e),
                            axis,
                        });
                    }
                }
                _ => {}
            }
        }
        Concentric(e1, e2) => {
            let (c1, c2) = (
                ent(e1).centre().expect("round"),
                ent(e2).centre().expect("round"),
            );
            for axis in 0..2 {
                diff(b, c1, c2, axis, z, 1.0);
            }
        }
        Collinear(l1, l2) => {
            let EntityData::Line { p1: a1, p2: a2 } = *ent(l1) else {
                return;
            };
            let EntityData::Line { p1: q1, p2: q2 } = *ent(l2) else {
                return;
            };
            for q in [q1, q2] {
                if classes[q] == classes[a1] || classes[q] == classes[a2] {
                    continue;
                }
                b.push(z, |v, x| EqKind::PointLine {
                    p: x.p(v, q),
                    a: x.p(v, a1),
                    b: x.p(v, a2),
                    side: 1.0,
                });
            }
        }
        SymmetricPoints { a, b: q, axis } => sym(b, a.index(), q.index(), axis.index()),
        SymmetricEntities { a, b: e2, axis } | SymmetricCentres { a, b: e2, axis } => {
            let ax = axis.index();
            // SymmetricCentres leaves the radii to the other constraints
            // (mitcad#865).
            let radii = matches!(rec.def, SymmetricEntities { .. });
            match (ent(a).clone(), ent(e2).clone()) {
                (EntityData::Line { p1, p2 }, EntityData::Line { p1: q1, p2: q2 }) => {
                    let (m1, m2) = if rec.swap { (q2, q1) } else { (q1, q2) };
                    sym(b, p1, m1, ax);
                    sym(b, p2, m2, ax);
                }
                (EntityData::Circle { c: c1, .. }, EntityData::Circle { c: c2, .. }) => {
                    sym(b, c1, c2, ax);
                    if radii {
                        b.push(z, |v, x| EqKind::RadDiff {
                            a: x.rad(v, a.index()),
                            b: x.rad(v, e2.index()),
                        });
                    }
                }
                (
                    EntityData::Arc {
                        c: c1,
                        s: s1,
                        e: f1,
                    },
                    EntityData::Arc {
                        c: c2,
                        s: s2,
                        e: f2,
                    },
                ) if !radii => {
                    // Mirrored centres, and each end of `b` in the mirrored
                    // direction of the other end of `a` (start <-> end),
                    // whatever the radii.
                    sym(b, c1, c2, ax);
                    for (e, rp) in [(s2, f1), (f2, s1)] {
                        b.push(z, |v, x| {
                            let (a1, a2) = x.line(ax);
                            EqKind::MirrorDir {
                                c: x.p(v, c2),
                                e: x.p(v, e),
                                rc: x.p(v, c1),
                                rp: x.p(v, rp),
                                a: x.p(v, a1),
                                b: x.p(v, a2),
                            }
                        });
                    }
                }
                (
                    EntityData::Arc {
                        c: c1,
                        s: s1,
                        e: f1,
                    },
                    EntityData::Arc {
                        c: c2,
                        s: s2,
                        e: f2,
                    },
                ) => {
                    // Mirroring reverses the direction: start <-> end.
                    sym(b, c1, c2, ax);
                    sym(b, f1, s2, ax);
                    // The end of `b` is on its circle already; its direction
                    // from the centre mirrors that of the start of `a`.
                    b.push(z, |v, x| {
                        let (a1, a2) = x.line(ax);
                        EqKind::MirrorDir {
                            c: x.p(v, c2),
                            e: x.p(v, f2),
                            rc: x.p(v, c1),
                            rp: x.p(v, s1),
                            a: x.p(v, a1),
                            b: x.p(v, a2),
                        }
                    });
                }
                _ => {}
            }
        }
        // Two arcs' ends, their centres held elsewhere (mitcad#3491): as
        // SymmetricEntities without the centres' symmetry.
        SymmetricEnds { a, b: e2, axis } => {
            let ax = axis.index();
            if let (
                EntityData::Arc {
                    c: c1,
                    s: s1,
                    e: f1,
                },
                EntityData::Arc {
                    c: c2,
                    s: s2,
                    e: f2,
                },
            ) = (ent(a).clone(), ent(e2).clone())
            {
                sym(b, f1, s2, ax);
                b.push(z, |v, x| {
                    let (a1, a2) = x.line(ax);
                    EqKind::MirrorDir {
                        c: x.p(v, c2),
                        e: x.p(v, f2),
                        rc: x.p(v, c1),
                        rp: x.p(v, s1),
                        a: x.p(v, a1),
                        b: x.p(v, a2),
                    }
                });
            }
        }
        Distance { a, b: q, .. } => b.push(dim, |v, x| EqKind::Distance {
            p: x.p(v, a.index()),
            q: x.p(v, q.index()),
        }),
        PointLineDistance { point, line, .. } => b.push(dim, |v, x| {
            let (a1, a2) = x.line(line.index());
            EqKind::PointLine {
                p: x.p(v, point.index()),
                a: x.p(v, a1),
                b: x.p(v, a2),
                side: rec.side,
            }
        }),
        TangentDistance {
            circle,
            line,
            far,
            inside,
            ..
        } => b.push(dim, |v, x| {
            let (a1, a2) = x.line(line.index());
            // Inside (mitcad#3901): `r - side * dist = value`, the far form
            // seen from the line's other side.
            EqKind::CircleLine {
                c: x.p(v, x.centre(circle.index())),
                r: x.rad(v, circle.index()),
                a: x.p(v, a1),
                b: x.p(v, a2),
                side: if inside { -rec.side } else { rec.side },
                near: if far || inside { -1.0 } else { 1.0 },
            }
        }),
        RadiusGap { a, b: q, .. } => b.push(dim, |v, x| EqKind::RadGap {
            a: x.rad(v, a.index()),
            b: x.rad(v, q.index()),
            side: rec.side,
        }),
        TangentCircleDistance {
            a,
            b: q,
            inside,
            far_a,
            far_b,
            ..
        } => b.push(dim, |v, x| EqKind::CircleGap {
            c1: x.p(v, x.centre(a.index())),
            r1: x.rad(v, a.index()),
            c2: x.p(v, x.centre(q.index())),
            r2: x.rad(v, q.index()),
            inside: if inside { rec.side } else { 0.0 },
            f1: if far_a { 1.0 } else { -1.0 },
            f2: if far_b { 1.0 } else { -1.0 },
        }),
        TangentPointDistance {
            circle,
            point,
            inside,
            far,
            ..
        } => b.push(dim, |v, x| {
            // Far (mitcad#2451): |p - c| + r, whichever side the point is.
            let side = if inside && !far { -1.0 } else { 1.0 };
            EqKind::CirclePointGap {
                c: x.p(v, x.centre(circle.index())),
                r: x.rad(v, circle.index()),
                p: x.p(v, point.index()),
                side,
                near: if far { -1.0 } else { side },
            }
        }),
        LineDistance { a, b: l2, .. } => b.push(dim, |v, x| {
            let (a1, a2) = x.line(a.index());
            let (b1, b2) = x.line(l2.index());
            EqKind::LineLine {
                a1: x.p(v, a1),
                a2: x.p(v, a2),
                b1: x.p(v, b1),
                b2: x.p(v, b2),
                side: rec.side,
            }
        }),
        HorizontalDistance { a, b: q, .. } => diff(b, q.index(), a.index(), 0, dim, rec.side),
        VerticalDistance { a, b: q, .. } => diff(b, q.index(), a.index(), 1, dim, rec.side),
        Length { line, .. } => b.push(dim, |v, x| {
            let (a1, a2) = x.line(line.index());
            EqKind::Distance {
                p: x.p(v, a1),
                q: x.p(v, a2),
            }
        }),
        Angle { a, b: l2, .. } => b.push(dim, |v, x| {
            let (a1, a2) = x.line(a.index());
            let (b1, b2) = x.line(l2.index());
            EqKind::Angle {
                a1: x.p(v, a1),
                a2: x.p(v, a2),
                b1: x.p(v, b1),
                b2: x.p(v, b2),
                flip: rec.flip,
                sigma: rec.side,
            }
        }),
        Radius { entity, .. } | Diameter { entity, .. } => {
            let factor = if matches!(rec.def, Diameter { .. }) {
                2.0
            } else {
                1.0
            };
            b.push(dim, |v, x| EqKind::Radius {
                r: x.rad(v, entity.index()),
                factor,
            });
        }
        ArcLength { arc, .. } => {
            let EntityData::Arc { c, s, e } = *ent(arc) else {
                return;
            };
            b.push(dim, |v, x| EqKind::ArcLen {
                c: x.p(v, c),
                s: x.p(v, s),
                e: x.p(v, e),
            });
        }
        // An arc's sweep (mitcad#3389).
        ArcSweep { arc, .. } => {
            let EntityData::Arc { c, s, e } = *ent(arc) else {
                return;
            };
            b.push(dim, |v, x| EqKind::ArcSweep {
                c: x.p(v, c),
                s: x.p(v, s),
                e: x.p(v, e),
            });
        }
        MajorRadius { ellipse, .. } => {
            let (EntityData::Ellipse { c, a, .. } | EntityData::EllipticalArc { c, a, .. }) =
                *ent(ellipse)
            else {
                return;
            };
            b.push(dim, |v, x| EqKind::Distance {
                p: x.p(v, c),
                q: x.p(v, a),
            });
        }
        MinorRadius { ellipse, .. } => {
            let (EntityData::Ellipse { b: minor, .. } | EntityData::EllipticalArc { b: minor, .. }) =
                *ent(ellipse)
            else {
                return;
            };
            b.push(dim, |v, _| EqKind::Radius {
                r: Rad::Param(v.v(minor)),
                factor: 1.0,
            });
        }
        Translated { a, b: q, by } => {
            for axis in 0..2 {
                b.push(z, |v, x| {
                    let (pa, pq) = (x.p(v, a.index()), x.p(v, q.index()));
                    EqKind::Shift {
                        a: pa[axis],
                        b: pq[axis],
                        by: by[axis],
                    }
                });
            }
        }
        Rotated {
            center,
            a,
            b: q,
            angle,
        } => {
            let (sin, cos) = angle.sin_cos();
            for axis in 0..2 {
                b.push(z, |v, x| EqKind::Turned {
                    c: x.p(v, center.index()),
                    p: x.p(v, a.index()),
                    q: x.p(v, q.index()),
                    cos,
                    sin,
                    axis,
                });
            }
        }
        TurnedDirection {
            a_center,
            a,
            b_center,
            b: q,
            angle,
        } => {
            let (sin, cos) = angle.sin_cos();
            b.push(z, |v, x| EqKind::TurnedDir {
                ca: x.p(v, a_center.index()),
                a: x.p(v, a.index()),
                cb: x.p(v, b_center.index()),
                b: x.p(v, q.index()),
                cos,
                sin,
            });
        }
        EqualSize(e1, e2) => {
            let size = |e: EntityId| match *ent(e) {
                EntityData::Circle { r, .. } => r,
                EntityData::Ellipse { b: minor, .. }
                | EntityData::EllipticalArc { b: minor, .. } => minor,
                _ => unreachable!("validated as a circle or an ellipse"),
            };
            let (s1, s2) = (size(e1), size(e2));
            b.push(z, |v, _| EqKind::RadDiff {
                a: Rad::Param(v.v(s1)),
                b: Rad::Param(v.v(s2)),
            });
        }
        EqualSpacing { ref anchors, mode } => {
            // Each interval equal to the next: n - 2 equations.
            for w in anchors.windows(3) {
                let (a0, a1, a2) = (w[0], w[1], w[2]);
                b.push(z, |v, x| EqKind::EqualSpacing {
                    a: x.anchor(v, a0),
                    b: x.anchor(v, a1),
                    c: x.anchor(v, a2),
                    how: x.interval(v, mode),
                });
            }
        }
        Spacing {
            a: a0, b: a1, mode, ..
        } => b.push(dim, |v, x| EqKind::Spacing {
            a: x.anchor(v, a0),
            b: x.anchor(v, a1),
            how: x.interval(v, mode),
            side: rec.side,
        }),
        // Points on offsets of curves (mitcad#2278).
        PointOnOffset {
            point,
            curve,
            left,
            at,
        } => {
            let param = rec.params.first().copied();
            for axis in 0..2 {
                b.push(z, |v, x| {
                    let (src, t) = x.offset_src(v, curve.index(), at, param);
                    EqKind::OnOffset {
                        p: x.p(v, point.index()),
                        src,
                        t,
                        left,
                        axis,
                    }
                });
            }
        }
        PointOnOffsetCorner {
            point,
            corner,
            a,
            a_at,
            a_left,
            b: e_b,
            b_at,
            b_left,
            ..
        } => {
            let s = rec.params[0];
            for axis in 0..2 {
                b.push(z, |v, x| EqKind::OnOffsetCorner {
                    p: x.p(v, point.index()),
                    corner: x.p(v, corner.index()),
                    a: {
                        let (src, t) = x.offset_src(v, a.index(), a_at, None);
                        (src, t, a_left)
                    },
                    b: {
                        let (src, t) = x.offset_src(v, e_b.index(), b_at, None);
                        (src, t, b_left)
                    },
                    s: v.v(s),
                    axis,
                });
            }
        }
        // Radial rows of sketch circular patterns (mitcad#2693).
        MovedOut {
            center,
            a,
            b: q,
            angle,
            distance,
            ref middle,
        } => {
            let (sin, cos) = angle.sin_cos();
            for axis in 0..2 {
                b.push(z, |v, x| EqKind::MovedOut {
                    c: x.p(v, center.index()),
                    p: x.p(v, a.index()),
                    q: x.p(v, q.index()),
                    m: middle.iter().map(|m| x.p(v, m.index())).collect(),
                    cos,
                    sin,
                    distance,
                    axis,
                });
            }
        }
        TurnedVector {
            a0,
            a,
            b0,
            b: q,
            angle,
        } => {
            let (sin, cos) = angle.sin_cos();
            for axis in 0..2 {
                b.push(z, |v, x| EqKind::TurnedVec {
                    p0: x.p(v, a0.index()),
                    p: x.p(v, a.index()),
                    q0: x.p(v, b0.index()),
                    q: x.p(v, q.index()),
                    cos,
                    sin,
                    axis,
                });
            }
        }
        // Tangent handles of fitted splines (mitcad#3619); setup checked
        // the handles.
        HandleHorizontal(h) | HandleVertical(h) => {
            let axis = usize::from(matches!(rec.def, HandleHorizontal(_)));
            b.push(z, |v, x| EqKind::ArrowAxis {
                a: x.handle(v, h),
                axis,
            });
        }
        HandleParallel(h, to) => b.push(z, |v, x| EqKind::ArrowParallel {
            a: x.direction(v, to),
            b: x.handle(v, h),
        }),
        HandlePerpendicular(h, to) => b.push(z, |v, x| EqKind::ArrowPerp {
            a: x.direction(v, to),
            b: x.handle(v, h),
        }),
        HandleEqual(h, to) => b.push(z, |v, x| EqKind::ArrowEqual {
            a: x.handle(v, h),
            b: x.direction(v, to),
        }),
        HandleTip(h, tip) => {
            let EntityData::Fitted { fit, .. } = ent(h.spline) else {
                return;
            };
            let from = fit[h.fit];
            for axis in 0..2 {
                b.push(z, |v, x| EqKind::ArrowTip {
                    p: x.p(v, tip.index()),
                    from: x.p(v, from),
                    a: x.handle(v, h),
                    axis,
                });
            }
        }
        HandleLength { handle, .. } => b.push(dim, |v, x| EqKind::ArrowLength {
            a: x.handle(v, handle),
        }),
        HandleAngle { handle, to, .. } => b.push(dim, |v, x| EqKind::ArrowAngle {
            a: x.handle(v, handle),
            b: x.direction(v, to),
            flip: rec.flip,
            sigma: rec.side,
        }),
        // Symmetry about a point (mitcad#3394): half turns, exact (cos -1,
        // sin 0).
        SymmetricAbout {
            a,
            b: e2,
            center,
            radii,
        } => {
            let o = center.index();
            // `q` the half-turn image of `p`.
            let half = |b: &mut Builder, p: usize, q: usize| {
                for axis in 0..2 {
                    b.push(z, |v, x| EqKind::Turned {
                        c: x.p(v, o),
                        p: x.p(v, p),
                        q: x.p(v, q),
                        cos: -1.0,
                        sin: 0.0,
                        axis,
                    });
                }
            };
            // The direction from `cq` to `q` that from `cp` to `p` turned
            // by half a turn: the oriented angle from `p - cp` to
            // `-(q - cq)` is zero (mitcad#3455). Wrapped, it has no root at
            // the opposite direction, where a cross product of the two
            // vanishes too, so a large drag cannot flip the arc's end.
            let half_dir = |b: &mut Builder, cp: usize, p: usize, cq: usize, q: usize| {
                b.push(z, |v, x| EqKind::Angle {
                    a1: x.p(v, cp),
                    a2: x.p(v, p),
                    b1: x.p(v, cq),
                    b2: x.p(v, q),
                    flip: -1.0,
                    sigma: 1.0,
                })
            };
            match (ent(a).clone(), ent(e2).clone()) {
                (EntityData::Line { p1, p2 }, EntityData::Line { p1: q1, p2: q2 }) => {
                    let (m1, m2) = if rec.swap { (q2, q1) } else { (q1, q2) };
                    half(b, p1, m1);
                    half(b, p2, m2);
                }
                (EntityData::Circle { c: c1, .. }, EntityData::Circle { c: c2, .. }) => {
                    half(b, c1, c2);
                    if radii {
                        b.push(z, |v, x| EqKind::RadDiff {
                            a: x.rad(v, a.index()),
                            b: x.rad(v, e2.index()),
                        });
                    }
                }
                (
                    EntityData::Arc {
                        c: c1,
                        s: s1,
                        e: f1,
                    },
                    EntityData::Arc {
                        c: c2,
                        s: s2,
                        e: f2,
                    },
                ) => {
                    // A half turn keeps an arc's direction: start <-> start.
                    half(b, c1, c2);
                    if radii {
                        // The end of `b` is on its circle already.
                        half(b, s1, s2);
                    } else {
                        half_dir(b, c1, s1, c2, s2);
                    }
                    half_dir(b, c1, f1, c2, f2);
                }
                _ => {}
            }
        }
        // Guided copies and size increments of sketch patterns
        // (mitcad#3525).
        Slid {
            a,
            b: q,
            by,
            direction,
        } => b.push(z, |v, x| EqKind::Slid {
            a: x.p(v, a.index()),
            b: x.p(v, q.index()),
            by,
            dir: direction,
        }),
        RadiusStep { a, b: q, by } => b.push(z, |v, x| EqKind::RadStep {
            a: x.rad(v, a.index()),
            b: x.rad(v, q.index()),
            by,
        }),
        // Circles tangent to offsets of curves (mitcad#3847).
        TangentToOffset {
            circle,
            curve,
            left,
            side,
            at,
        } => {
            let param = rec.params.first().copied();
            for axis in 0..2 {
                b.push(z, |v, x| {
                    let c = x.p(v, x.centre(circle.index()));
                    let r = x.rad(v, circle.index());
                    let (src, t) = x.offset_src(v, curve.index(), at, param);
                    EqKind::TangentOffset {
                        c,
                        r,
                        src,
                        t,
                        left,
                        side,
                        axis,
                    }
                });
            }
        }
        // Perpendicular to the offset of a curve (mitcad#3902): its rows
        // come from its plan (`perpendicular_equations`).
        OffsetPerpendicular { .. } => {}
    }
}

impl Ctx<'_> {
    // Tangent handles of fitted splines (mitcad#3619).
    /// A handle as an arrow from its fit point to its tip: its tangent's
    /// unknowns times its factor.
    fn handle(&self, v: &mut Vars, h: Handle) -> Arrow {
        let (d, k) = self.sys.handle_arrow(h).expect("checked when added");
        Arrow::Scaled([v.v(d[0]), v.v(d[1])], k)
    }

    /// A direction a handle relation refers to.
    fn direction(&self, v: &mut Vars, to: HandleDir) -> Arrow {
        match to {
            HandleDir::Line(e) => {
                let (p1, p2) = self.line(e.index());
                Arrow::Between(self.p(v, p1), self.p(v, p2))
            }
            HandleDir::Handle(h) => self.handle(v, h),
        }
    }

    // Points on offsets of curves (mitcad#2278).
    /// The curve `e` as an offset's source, and the parameter `at` gives
    /// on it (`param`, the constraint's unknown, for
    /// [`OffsetAt::Along`]).
    fn offset_src(
        &self,
        v: &mut Vars,
        e: usize,
        at: OffsetAt,
        param: Option<usize>,
    ) -> (OffsetSrc, OffsetT) {
        let data = self.ent(e).clone();
        let src = match &data {
            EntityData::Line { p1, p2 } => OffsetSrc::Line {
                a: self.p(v, *p1),
                b: self.p(v, *p2),
            },
            EntityData::Circle { c, .. } | EntityData::Arc { c, .. } => OffsetSrc::Round {
                c: self.p(v, *c),
                r: self.rad(v, e),
            },
            EntityData::Ellipse { c, a, b } | EntityData::EllipticalArc { c, a, b, .. } => {
                OffsetSrc::Ellipse {
                    c: self.p(v, *c),
                    a: self.p(v, *a),
                    b: v.v(*b),
                }
            }
            EntityData::BSpline { basis, ctrl } | EntityData::Fitted { basis, ctrl, .. } => {
                OffsetSrc::Spline {
                    basis: basis.clone(),
                    ctrl: ctrl.iter().map(|&q| self.p(v, q)).collect(),
                }
            }
        };
        let last = match at {
            OffsetAt::Along { t, .. } => {
                let t = match param {
                    Some(g) => OffsetT::Var(v.v(g)),
                    None => OffsetT::Const(t),
                };
                return (src, t);
            }
            OffsetAt::At(t) => return (src, OffsetT::Const(t)),
            OffsetAt::Start => false,
            OffsetAt::End => true,
        };
        let t = match &data {
            EntityData::Line { .. } => OffsetT::Const(if last { 1.0 } else { 0.0 }),
            EntityData::Arc { s, e, .. } => OffsetT::At(self.p(v, if last { *e } else { *s })),
            EntityData::EllipticalArc { ts, te, .. } => {
                OffsetT::Var(v.v(if last { *te } else { *ts }))
            }
            EntityData::BSpline { basis, .. } | EntityData::Fitted { basis, .. } => {
                let (lo, hi) = basis.domain();
                OffsetT::Const(if last { hi } else { lo })
            }
            // Validated: a closed curve has no ends.
            EntityData::Circle { .. } | EntityData::Ellipse { .. } => OffsetT::Const(0.0),
        };
        (src, t)
    }
}

/// Splits the equations into components connected by shared unknowns.
fn components(sys: &System, eqs: &[Equation]) -> (Vec<Component>, Vec<usize>) {
    let rows: Vec<&[usize]> = eqs.iter().map(|e| e.vars.as_slice()).collect();
    let (mut comps, used) = connected_components(sys.params.len(), &rows, &sys.weights);
    for comp in &mut comps {
        comp.implicit = comp
            .eqs
            .iter()
            .map_while(|&i| match eqs[i].owner {
                Owner::Entity(e) => Some(e),
                Owner::Constraint(_) => None,
            })
            .collect();
    }
    // Free unknowns: point coordinates and entity scalars without equations.
    let mut free = Vec::new();
    for p in sys.points.iter().flatten() {
        for g in [p.x, p.y] {
            if !used[g] {
                free.push(g);
            }
        }
    }
    for r in sys.entities.iter().flatten() {
        for g in r.data.scalars() {
            if !used[g] {
                free.push(g);
            }
        }
    }
    (comps, free)
}

/// Splits rows (each the global unknowns it uses, in its local order) of
/// `n` unknowns into components connected by shared unknowns: each with
/// its rows in the given order, its unknowns ascending, the Jacobian
/// pattern, the Gram matrix plan and the inverse `weights`, without
/// implicit rows. Rows without unknowns are in no component. Also returns
/// which unknowns some row uses. Shared by the planar sketch and the
/// spatial point/line system (`spatial.rs`).
pub(crate) fn connected_components(
    n: usize,
    rows: &[&[usize]],
    weights: &[f64],
) -> (Vec<Component>, Vec<bool>) {
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut used = vec![false; n];
    for vars in rows {
        for &g in *vars {
            used[g] = true;
        }
        if let Some(&first) = vars.first() {
            let r0 = find(&mut parent, first);
            for &g in vars.iter().skip(1) {
                let r = find(&mut parent, g);
                if r != r0 {
                    parent[r] = r0;
                }
            }
        }
    }
    let mut comp_of_root = vec![usize::MAX; n];
    let mut comps_eqs: Vec<Vec<usize>> = Vec::new();
    for (i, vars) in rows.iter().enumerate() {
        let Some(&first) = vars.first() else {
            continue;
        };
        let r = find(&mut parent, first);
        if comp_of_root[r] == usize::MAX {
            comp_of_root[r] = comps_eqs.len();
            comps_eqs.push(Vec::new());
        }
        comps_eqs[comp_of_root[r]].push(i);
    }
    let mut comps_vars: Vec<Vec<usize>> = vec![Vec::new(); comps_eqs.len()];
    for (g, &u) in used.iter().enumerate() {
        if u {
            let r = find(&mut parent, g);
            comps_vars[comp_of_root[r]].push(g);
        }
    }
    let mut col = vec![usize::MAX; n];
    let mut comps = Vec::with_capacity(comps_eqs.len());
    for (ce, cv) in comps_eqs.into_iter().zip(comps_vars) {
        for (k, &g) in cv.iter().enumerate() {
            col[g] = k;
        }
        let row_cols: Vec<Vec<usize>> = ce
            .iter()
            .map(|&i| rows[i].iter().map(|&g| col[g]).collect())
            .collect();
        let mut jac = Rows {
            ptr: vec![0],
            ..Rows::default()
        };
        for cols in &row_cols {
            jac.col.extend(cols);
            jac.ptr.push(jac.col.len());
        }
        jac.val = vec![0.0; jac.col.len()];
        let plan = GramPlan::shared(&row_cols, cv.len(), None);
        let dcol = cv.iter().map(|&g| 1.0 / weights[g]).collect();
        comps.push(Component {
            eqs: ce,
            vars: cv,
            jac,
            dcol,
            plan,
            analysis_plans: AnalysisPlans::default(),
            implicit: Vec::new(),
        });
    }
    (comps, used)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Constraint::*;

    /// The extracted row compilation (mitcad#1542): with every constraint
    /// kept and the identity mapping it gives exactly the constraint
    /// equations `prepare` solves, and a mapping moves only their columns.
    #[test]
    fn mapped_compilation_is_the_planar_one() {
        let mut s = System::new();
        let p: Vec<_> = [[0.0, 0.0], [10.0, 0.5], [10.5, 6.0], [-0.5, 5.0]]
            .iter()
            .map(|q| s.add_point(q[0], q[1]))
            .collect();
        let l: Vec<_> = (0..4)
            .map(|i| s.add_line(p[i], p[(i + 1) % 4]).unwrap())
            .collect();
        let c = s.add_point(6.0, 3.0);
        let f = s.add_point(10.0, 3.2);
        let arc = s.add_arc(c, f, p[2]).unwrap();
        let q = s.add_point(-3.0, 2.5);
        let spline = s
            .add_fitted_spline(&[p[3], q, p[0]], [SplineEnd::Natural; 2])
            .unwrap();
        for k in [
            Horizontal(l[0]),
            Vertical(l[1]),
            Length {
                line: l[0],
                value: 12.0,
            },
            FixPoint(p[0]),
            Radius {
                entity: arc,
                value: 4.0,
            },
            TangentAt {
                a: l[0],
                b: spline,
                at: p[0],
            },
        ] {
            s.add_constraint(k).unwrap();
        }
        fn text(e: &Equation) -> String {
            format!("{:?} {:?} {:?} {:?}", e.owner, e.key, e.kind, e.value)
        }
        let planar = prepare(&s);
        let constraint_eqs: Vec<&Equation> = planar
            .eqs
            .iter()
            .filter(|e| e.constraint().is_some())
            .collect();
        let (same, controlled) = compile_mapped(&s, |_| true, |g| g);
        assert_eq!(same.len(), constraint_eqs.len());
        for (a, b) in same.iter().zip(&constraint_eqs) {
            assert_eq!(text(a), text(b));
            assert_eq!(a.vars, b.vars);
        }
        // The tangent at the spline's natural end (its last fit point)
        // controls that end.
        assert!(controlled.contains(&(spline.index(), 1)));
        // A mapping moves the columns only; `keep` selects constraints.
        let (moved, _) = compile_mapped(&s, |c| c != 0, |g| 3 * g + 1);
        let kept: Vec<&&Equation> = constraint_eqs
            .iter()
            .filter(|e| e.constraint() != Some(0))
            .collect();
        assert_eq!(moved.len(), kept.len());
        for (a, b) in moved.iter().zip(kept) {
            assert_eq!(text(a), text(b));
            let want: Vec<usize> = b.vars.iter().map(|&g| 3 * g + 1).collect();
            assert_eq!(a.vars, want);
        }
    }
}
