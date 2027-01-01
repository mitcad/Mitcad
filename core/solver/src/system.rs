// SPDX-License-Identifier: MIT
//! The constraint system: storage of points, entities and constraints, and
//! the editing operations.

use std::f64::consts::PI;
use std::sync::Arc;

use crate::prepare::Prepared;
use crate::scalar::{V2, wrap_angle};
use crate::spline::{SplineBasis, clamped_uniform_knots, interpolate_with};
use crate::types::*;

/// How far a line, circle or arc and a spline that touch may be apart, as a
/// share of the sketch's size (mitcad#8057): above what a solve leaves.
const TOUCHES: f64 = 1e-6;
/// Kind of a scalar unknown; decides its weight and how it is kept in range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ParamKind {
    /// A coordinate or a radius (millimetres).
    Length,
    /// A spline parameter, kept inside the parameter range.
    SplineT { lo: f64, hi: f64 },
    /// An ellipse angle parameter.
    Angle,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PointData {
    pub x: usize,
    pub y: usize,
    /// Internal control point of a fitted spline (not addressable by callers).
    pub hidden: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum EntityData {
    Line {
        p1: usize,
        p2: usize,
    },
    Circle {
        c: usize,
        r: usize,
    },
    Arc {
        c: usize,
        s: usize,
        e: usize,
    },
    Ellipse {
        c: usize,
        a: usize,
        b: usize,
    },
    EllipticalArc {
        c: usize,
        a: usize,
        b: usize,
        s: usize,
        e: usize,
        ts: usize,
        te: usize,
    },
    BSpline {
        basis: Arc<SplineBasis>,
        ctrl: Vec<usize>,
    },
    Fitted {
        basis: Arc<SplineBasis>,
        fit: Vec<usize>,
        /// All control points: `fit[0]`, hidden points, `fit[last]`.
        ctrl: Vec<usize>,
        params: Vec<f64>,
        ends: [SplineEnd; 2],
        /// The derivative `C'(t)` a fit point's own tangent holds, by the
        /// index of its parameter in `params` (mitcad#2627); empty or none
        /// for automatic tangents.
        targets: Vec<Option<[f64; 2]>>,
        // Tangent handles (mitcad#3619).
        /// The unknowns `C'(t)` (x, y) of the fit points whose tangent is
        /// free, by fit point index; empty or none for a tangent that is
        /// a fixed input or automatic.
        free: Vec<Option<[usize; 2]>>,
        /// The chord length the parameters are normalised by.
        chord: f64,
    },
}

impl EntityData {
    pub fn kind(&self) -> EntityKind {
        match self {
            EntityData::Line { .. } => EntityKind::Line,
            EntityData::Circle { .. } => EntityKind::Circle,
            EntityData::Arc { .. } => EntityKind::Arc,
            EntityData::Ellipse { .. } => EntityKind::Ellipse,
            EntityData::EllipticalArc { .. } => EntityKind::EllipticalArc,
            EntityData::BSpline { .. } => EntityKind::BSpline,
            EntityData::Fitted { .. } => EntityKind::FittedSpline,
        }
    }

    /// Points that define the entity (for splines: the control points, for
    /// fitted splines: the fit points followed by the hidden control points).
    pub fn points(&self) -> Vec<usize> {
        match self {
            EntityData::Line { p1, p2 } => vec![*p1, *p2],
            EntityData::Circle { c, .. } => vec![*c],
            EntityData::Arc { c, s, e } => vec![*c, *s, *e],
            EntityData::Ellipse { c, a, .. } => vec![*c, *a],
            EntityData::EllipticalArc { c, a, s, e, .. } => vec![*c, *a, *s, *e],
            EntityData::BSpline { ctrl, .. } => ctrl.clone(),
            EntityData::Fitted { fit, ctrl, .. } => {
                let mut v = fit.clone();
                v.extend_from_slice(&ctrl[1..ctrl.len() - 1]);
                v
            }
        }
    }

    /// Scalar unknowns of the entity (radius, minor radius).
    pub fn scalars(&self) -> Vec<usize> {
        match self {
            EntityData::Circle { r, .. } => vec![*r],
            EntityData::Ellipse { b, .. } | EntityData::EllipticalArc { b, .. } => vec![*b],
            _ => Vec::new(),
        }
    }

    /// End points of an open curve.
    pub fn ends(&self) -> Option<[usize; 2]> {
        match self {
            EntityData::Line { p1, p2 } => Some([*p1, *p2]),
            EntityData::Arc { s, e, .. } | EntityData::EllipticalArc { s, e, .. } => Some([*s, *e]),
            EntityData::BSpline { ctrl, .. } | EntityData::Fitted { ctrl, .. } => {
                Some([ctrl[0], ctrl[ctrl.len() - 1]])
            }
            _ => None,
        }
    }

    pub fn centre(&self) -> Option<usize> {
        match self {
            EntityData::Circle { c, .. }
            | EntityData::Arc { c, .. }
            | EntityData::Ellipse { c, .. }
            | EntityData::EllipticalArc { c, .. } => Some(*c),
            _ => None,
        }
    }

    /// Basis and all control points of a spline.
    pub fn spline(&self) -> Option<(&Arc<SplineBasis>, &[usize])> {
        match self {
            EntityData::BSpline { basis, ctrl } | EntityData::Fitted { basis, ctrl, .. } => {
                Some((basis, ctrl))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct EntityRec {
    pub data: EntityData,
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct ConstraintRec {
    pub def: Constraint,
    pub seq: u64,
    /// Orientation sign chosen from the geometry when added (side of a
    /// distance or tangency; for circle tangency 0 = external, otherwise the
    /// sign of `r_a - r_b` for internal).
    pub side: f64,
    /// Angle dimensions: +1, or -1 when the second line's direction is
    /// reversed to pick the quadrant.
    pub flip: f64,
    /// Symmetric lines: the first end point of `a` pairs with the second of `b`.
    pub swap: bool,
    /// Internal unknowns (curve parameters) owned by the constraint.
    pub params: Vec<usize>,
    /// A line, circle or arc tangent to a spline: whether the two touched
    /// already at the contact of its own where it was added (mitcad#8057).
    pub touches: bool,
    /// Value at which the dimension was last satisfied (for continuation).
    pub last_value: f64,
}

/// Spline geometry for the caller (e.g. to build the kernel curve).
#[derive(Clone, Debug, PartialEq)]
pub struct SplineGeometry {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub weights: Vec<f64>,
    pub control_points: Vec<[f64; 2]>,
}

/// A 2D sketch constraint system. See the crate documentation for an
/// example.
#[derive(Clone, Debug, Default)]
pub struct System {
    pub(crate) params: Vec<f64>,
    pub(crate) weights: Vec<f64>,
    pub(crate) pkind: Vec<ParamKind>,
    pub(crate) points: Vec<Option<PointData>>,
    pub(crate) entities: Vec<Option<EntityRec>>,
    pub(crate) constraints: Vec<Option<ConstraintRec>>,
    seq: u64,
    pub(crate) prepared: Option<Prepared>,
}

const HIDDEN_WEIGHT: f64 = 1e-2;

/// How reluctantly the solve slides a Perpendicular's contact seated at a
/// picked place along the spline, against a point moving as far
/// (mitcad#3946): the mirror of [`HIDDEN_WEIGHT`]. The user chose the
/// place, so the line turns about it, and the contact leaves it only where
/// the right angle cannot be had there.
const PICKED_CONTACT_WEIGHT: f64 = 1e2;

impl System {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    fn invalidate(&mut self) {
        self.prepared = None;
    }

    pub(crate) fn new_param(&mut self, v: f64, kind: ParamKind, weight: f64) -> usize {
        self.params.push(v);
        self.pkind.push(kind);
        self.weights.push(weight);
        self.params.len() - 1
    }

    fn new_point(&mut self, x: f64, y: f64, hidden: bool) -> usize {
        let w = if hidden { HIDDEN_WEIGHT } else { 1.0 };
        let px = self.new_param(x, ParamKind::Length, w);
        let py = self.new_param(y, ParamKind::Length, w);
        self.points.push(Some(PointData {
            x: px,
            y: py,
            hidden,
        }));
        self.invalidate();
        self.points.len() - 1
    }

    /// Adds a free point (2 degrees of freedom).
    pub fn add_point(&mut self, x: f64, y: f64) -> PointId {
        PointId(self.new_point(x, y, false) as u32)
    }

    pub(crate) fn pidx(&self, p: PointId) -> Result<usize, Error> {
        match self.points.get(p.index()) {
            Some(Some(d)) if !d.hidden => Ok(p.index()),
            _ => Err(Error::UnknownPoint(p)),
        }
    }

    pub(crate) fn pd(&self, p: usize) -> PointData {
        self.points[p].expect("live point")
    }

    pub(crate) fn xy(&self, p: usize) -> V2<f64> {
        let d = self.pd(p);
        V2::new(self.params[d.x], self.params[d.y])
    }

    pub(crate) fn ent(&self, e: EntityId) -> Result<&EntityData, Error> {
        match self.entities.get(e.index()) {
            Some(Some(r)) => Ok(&r.data),
            _ => Err(Error::UnknownEntity(e)),
        }
    }

    fn add_entity(&mut self, data: EntityData) -> EntityId {
        let seq = self.next_seq();
        self.entities.push(Some(EntityRec { data, seq }));
        self.invalidate();
        EntityId(self.entities.len() as u32 - 1)
    }

    /// Adds a line between two points (4 degrees of freedom when the points
    /// are free).
    pub fn add_line(&mut self, p1: PointId, p2: PointId) -> Result<EntityId, Error> {
        let (a, b) = (self.pidx(p1)?, self.pidx(p2)?);
        if a == b {
            return Err(Error::InvalidValue("a line needs two distinct points"));
        }
        Ok(self.add_entity(EntityData::Line { p1: a, p2: b }))
    }

    /// Adds a circle with a centre point and a radius (3 degrees of freedom).
    pub fn add_circle(&mut self, centre: PointId, radius: f64) -> Result<EntityId, Error> {
        let c = self.pidx(centre)?;
        if !positive(radius) {
            return Err(Error::InvalidValue("radius must be positive"));
        }
        let r = self.new_param(radius, ParamKind::Length, 1.0);
        Ok(self.add_entity(EntityData::Circle { c, r }))
    }

    /// Adds an arc counter-clockwise from `start` to `end` around `centre`.
    /// The arc keeps its end points at equal distance from the centre (5
    /// degrees of freedom).
    pub fn add_arc(
        &mut self,
        centre: PointId,
        start: PointId,
        end: PointId,
    ) -> Result<EntityId, Error> {
        let (c, s, e) = (self.pidx(centre)?, self.pidx(start)?, self.pidx(end)?);
        if c == s || c == e || s == e {
            return Err(Error::InvalidValue("an arc needs three distinct points"));
        }
        Ok(self.add_entity(EntityData::Arc { c, s, e }))
    }

    /// Adds an ellipse by its centre, the end point of its major axis
    /// (`centre + major_radius * direction`) and its minor radius (5 degrees
    /// of freedom).
    pub fn add_ellipse(
        &mut self,
        centre: PointId,
        major: PointId,
        minor_radius: f64,
    ) -> Result<EntityId, Error> {
        let (c, a) = (self.pidx(centre)?, self.pidx(major)?);
        if c == a || !positive(minor_radius) {
            return Err(Error::InvalidValue("ellipse axes must be positive"));
        }
        let b = self.new_param(minor_radius, ParamKind::Length, 1.0);
        Ok(self.add_entity(EntityData::Ellipse { c, a, b }))
    }

    /// Adds an elliptical arc (ellipse as in [`System::add_ellipse`]) from
    /// `start` to `end`, counter-clockwise in the ellipse parameter. The end
    /// points stay on the ellipse (7 degrees of freedom).
    pub fn add_elliptical_arc(
        &mut self,
        centre: PointId,
        major: PointId,
        minor_radius: f64,
        start: PointId,
        end: PointId,
    ) -> Result<EntityId, Error> {
        let (c, a) = (self.pidx(centre)?, self.pidx(major)?);
        let (s, e) = (self.pidx(start)?, self.pidx(end)?);
        if c == a || !positive(minor_radius) {
            return Err(Error::InvalidValue("ellipse axes must be positive"));
        }
        if s == e {
            return Err(Error::InvalidValue(
                "an elliptical arc needs distinct end points",
            ));
        }
        let b = self.new_param(minor_radius, ParamKind::Length, 1.0);
        let ts0 = self.ellipse_angle(c, a, b, s);
        let te0 = self.ellipse_angle(c, a, b, e);
        let w = self.ellipse_param_weight(c, a);
        let ts = self.new_param(ts0, ParamKind::Angle, w);
        let te = self.new_param(te0, ParamKind::Angle, w);
        Ok(self.add_entity(EntityData::EllipticalArc {
            c,
            a,
            b,
            s,
            e,
            ts,
            te,
        }))
    }

    fn ellipse_param_weight(&self, c: usize, a: usize) -> f64 {
        let size = self.xy(a).sub(self.xy(c)).norm();
        (0.1 * size).powi(2).max(1e-6)
    }

    /// Ellipse parameter of the point nearest to `p` (approximately).
    fn ellipse_angle(&self, c: usize, a: usize, b: usize, p: usize) -> f64 {
        let cv = self.xy(c);
        let av = self.xy(a).sub(cv);
        let big = av.norm();
        let u = av.unit();
        let d = self.xy(p).sub(cv);
        let minor = self.params[b];
        (d.dot(u.perp()) / minor).atan2(d.dot(u) / big)
    }

    /// Adds a B-spline by control points. `weights` default to 1 (a
    /// non-rational spline) and `knots` to a clamped uniform knot vector on
    /// [0, 1]. Degree, weights and knots stay fixed; the control points move.
    pub fn add_bspline(
        &mut self,
        degree: usize,
        control_points: &[PointId],
        weights: Option<&[f64]>,
        knots: Option<&[f64]>,
    ) -> Result<EntityId, Error> {
        let n = control_points.len();
        if degree == 0 || n < degree + 1 {
            return Err(Error::InvalidValue(
                "a spline needs degree >= 1 and degree + 1 control points",
            ));
        }
        let ctrl = control_points
            .iter()
            .map(|&p| self.pidx(p))
            .collect::<Result<Vec<_>, _>>()?;
        let weights = match weights {
            Some(w) if w.len() != n || w.iter().any(|&x| !positive(x)) => {
                return Err(Error::InvalidValue("one positive weight per control point"));
            }
            Some(w) => w.to_vec(),
            None => vec![1.0; n],
        };
        let knots = match knots {
            Some(k) if k.len() != n + degree + 1 || k.windows(2).any(|w| w[1] < w[0]) => {
                return Err(Error::InvalidValue(
                    "knots: n + degree + 1 non-decreasing values",
                ));
            }
            Some(k) => k.to_vec(),
            None => clamped_uniform_knots(n, degree),
        };
        if knots[n] <= knots[degree] {
            return Err(Error::InvalidValue("empty spline parameter range"));
        }
        let basis = Arc::new(SplineBasis {
            degree,
            knots,
            weights,
        });
        Ok(self.add_entity(EntityData::BSpline { basis, ctrl }))
    }

    /// Adds a cubic spline through the fit points (at least two). Its
    /// control points are internal unknowns that follow the fit points; the
    /// parameters of the fit points (chord length) are fixed when the
    /// spline is added. With [`SplineEnd::Periodic`] at both ends it is
    /// closed (mitcad#783): it runs on from the last fit point back to the
    /// first (listed once, at least three) and starts and ends there.
    pub fn add_fitted_spline(
        &mut self,
        fit_points: &[PointId],
        ends: [SplineEnd; 2],
    ) -> Result<EntityId, Error> {
        self.add_fitted_spline_with_tangents(fit_points, ends, &[])
    }

    /// [`System::add_fitted_spline`] with fit points of their own tangent
    /// (mitcad#2627): `tangents[j]` is fit point `j`'s tangent `dC/ds` in
    /// the chord length `s` (a length of one keeps about the speed of an
    /// automatic tangent), none or left out for an automatic one. The curve
    /// keeps that tangent at the point, also as the fit points move (the
    /// chord length is taken when the spline is added); an inner one makes
    /// the curve C1 there, its two sides aligned. At an end that a tangent
    /// or smooth constraint takes, the constraint keeps the direction: a
    /// tangency keeps the tangent's length, a smooth join (which holds the
    /// curvature too) nothing of it.
    pub fn add_fitted_spline_with_tangents(
        &mut self,
        fit_points: &[PointId],
        ends: [SplineEnd; 2],
        tangents: &[Option<[f64; 2]>],
    ) -> Result<EntityId, Error> {
        let closed = match ends {
            [SplineEnd::Periodic, SplineEnd::Periodic] => true,
            [SplineEnd::Periodic, _] | [_, SplineEnd::Periodic] => {
                return Err(Error::InvalidValue(
                    "a closed spline is periodic at both ends",
                ));
            }
            _ => false,
        };
        let fit = fit_points
            .iter()
            .map(|&p| self.pidx(p))
            .collect::<Result<Vec<_>, _>>()?;
        let coords: Vec<[f64; 2]> = fit
            .iter()
            .map(|&p| {
                let v = self.xy(p);
                [v.x, v.y]
            })
            .collect();
        let what = if closed {
            "fit points of a closed spline: at least three, consecutive points distinct"
        } else {
            "fit points: at least two, consecutive points distinct"
        };
        if tangents
            .iter()
            .flatten()
            .any(|d| d.iter().any(|v| !v.is_finite()))
        {
            return Err(Error::InvalidValue("a fit point's tangent must be finite"));
        }
        let Some(it) = interpolate_with(&coords, closed, tangents) else {
            return Err(Error::InvalidValue(what));
        };
        let mut ctrl = vec![fit[0]];
        for c in &it.ctrl[1..it.ctrl.len() - 1] {
            ctrl.push(self.new_point(c[0], c[1], true));
        }
        ctrl.push(if closed { fit[0] } else { fit[fit.len() - 1] });
        Ok(self.add_entity(EntityData::Fitted {
            basis: Arc::new(it.basis),
            fit,
            ctrl,
            params: it.params,
            ends,
            targets: it.targets,
            free: Vec::new(),
            chord: it.total,
        }))
    }

    // Tangent handles (mitcad#3619).
    /// [`System::add_fitted_spline_with_tangents`] with fit points whose
    /// tangent is free (`free[j]`, left out for false): two unknowns, the
    /// derivative `C'(t)` there, which the curve keeps as it keeps a fixed
    /// tangent, and which handle constraints
    /// ([`Constraint::HandleLength`] and the others) hold. It starts at the
    /// point's own tangent, or where it has none, at the tangent the
    /// automatic curve has there (the curve keeps its shape). Each free
    /// tangent adds two degrees of freedom; an end that a tangency takes
    /// keeps one (the tangent's length), an end a smooth join takes none.
    pub fn add_fitted_spline_with_handles(
        &mut self,
        fit_points: &[PointId],
        ends: [SplineEnd; 2],
        tangents: &[Option<[f64; 2]>],
        free: &[bool],
    ) -> Result<EntityId, Error> {
        if !free.iter().any(|f| *f) {
            return self.add_fitted_spline_with_tangents(fit_points, ends, tangents);
        }
        let closed = ends == [SplineEnd::Periodic, SplineEnd::Periodic];
        let coords: Vec<[f64; 2]> = fit_points
            .iter()
            .map(|&p| {
                let v = self.xy(self.pidx(p)?);
                Ok([v.x, v.y])
            })
            .collect::<Result<_, Error>>()?;
        // The automatic tangents of the freed points without one: where
        // the curve without them has its tangent.
        let mut own: Vec<Option<[f64; 2]>> = (0..fit_points.len())
            .map(|j| tangents.get(j).copied().flatten())
            .collect();
        if (0..own.len()).any(|j| own[j].is_none() && free.get(j).copied().unwrap_or(false)) {
            let Some(it) = interpolate_with(&coords, closed, tangents) else {
                return Err(Error::InvalidValue(
                    "fit points: at least two, consecutive points distinct",
                ));
            };
            for (j, o) in own.iter_mut().enumerate() {
                if o.is_none() && free.get(j).copied().unwrap_or(false) {
                    let row = it.basis.basis_row(it.params[j], 1);
                    let mut d = [0.0; 2];
                    for (w, c) in row.iter().zip(&it.ctrl) {
                        d[0] += w * c[0];
                        d[1] += w * c[1];
                    }
                    if d[0].hypot(d[1]) <= 1e-12 {
                        return Err(Error::InvalidValue(
                            "the spline has no tangent direction at a fit point",
                        ));
                    }
                    *o = Some([d[0] / it.total, d[1] / it.total]);
                }
            }
        }
        let e = self.add_fitted_spline_with_tangents(fit_points, ends, &own)?;
        let Some(Some(EntityRec {
            data: EntityData::Fitted { targets, .. },
            ..
        })) = self.entities.get(e.index())
        else {
            unreachable!("a fitted spline was added");
        };
        let targets = targets.clone();
        let mut unknowns = vec![None; fit_points.len()];
        // A handle's tip is the derivative times about a third of a
        // stretch's parameter span (1 / (n - 1) of the range): weighted so
        // that a millimetre's step of a tip counts about as a point's.
        let stretches = fit_points.len().max(2) as f64 - 1.0;
        let w = 1.0 / (3.0 * stretches).powi(2);
        for (j, u) in unknowns.iter_mut().enumerate() {
            if !free.get(j).copied().unwrap_or(false) {
                continue;
            }
            let Some(d) = targets.get(j).copied().flatten() else {
                continue;
            };
            let x = self.new_param(d[0], ParamKind::Length, w);
            let y = self.new_param(d[1], ParamKind::Length, w);
            *u = Some([x, y]);
        }
        if let Some(Some(EntityRec {
            data: EntityData::Fitted { free, .. },
            ..
        })) = self.entities.get_mut(e.index())
        {
            *free = unknowns;
        }
        self.invalidate();
        Ok(e)
    }

    /// The free tangent `dC/ds` of fit point `fit` of the fitted spline `e`
    /// as solved (mitcad#3619): its derivative unknown over the chord
    /// length; none for a tangent that is not free.
    pub fn free_tangent(&self, e: EntityId, fit: usize) -> Option<[f64; 2]> {
        let EntityData::Fitted { free, chord, .. } = self.ent(e).ok()? else {
            return None;
        };
        let [x, y] = free.get(fit).copied().flatten()?;
        (*chord > 0.0).then(|| [self.params[x] / chord, self.params[y] / chord])
    }

    /// Where a handle's tip is now (mitcad#6707): the place for the point a
    /// [`Constraint::HandleTip`] holds there. None for a handle the spline
    /// does not have or whose tangent is not free.
    pub fn handle_tip(&self, h: Handle) -> Option<[f64; 2]> {
        let EntityData::Fitted { fit, .. } = self.ent(h.spline).ok()? else {
            return None;
        };
        let from = self.xy(*fit.get(h.fit)?);
        let v = self.handle_vector(h).ok()?;
        Some([from.x + v.x, from.y + v.y])
    }

    /// A tangent handle's vector from its fit point to its tip
    /// (mitcad#3619): `C'(t)` times a third of the stretch's parameter
    /// span on its side, reversed before the point. None for a handle the
    /// spline does not have or a tangent that is not free.
    pub(crate) fn handle_arrow(&self, h: Handle) -> Option<([usize; 2], f64)> {
        let EntityData::Fitted {
            params, free, fit, ..
        } = self.ent(h.spline).ok()?
        else {
            return None;
        };
        let n = fit.len();
        // A closed spline's parameters end with its closing point's.
        let closed = params.len() == n + 1;
        let j = h.fit;
        if j >= n {
            return None;
        }
        let d = free.get(j).copied().flatten()?;
        let span = if h.after {
            if !closed && j + 1 >= n {
                return None;
            }
            params[j + 1] - params[j]
        } else if j > 0 {
            params[j] - params[j - 1]
        } else if closed {
            params[n] - params[n - 1]
        } else {
            return None;
        };
        let k = span / 3.0;
        Some((d, if h.after { k } else { -k }))
    }

    /// A fitted spline with a given basis, fit parameters and hidden
    /// control points (as [`System::add_fitted_spline`] would compute them):
    /// the spatial system's in-plane adapter mirrors its own fitted splines
    /// with it, so that both share one basis (mitcad#1542).
    pub(crate) fn add_fitted_with(
        &mut self,
        fit_points: &[PointId],
        ends: [SplineEnd; 2],
        basis: Arc<SplineBasis>,
        params: Vec<f64>,
        hidden: &[[f64; 2]],
    ) -> Result<EntityId, Error> {
        let fit = fit_points
            .iter()
            .map(|&p| self.pidx(p))
            .collect::<Result<Vec<_>, _>>()?;
        let mut ctrl = vec![fit[0]];
        for c in hidden {
            ctrl.push(self.new_point(c[0], c[1], true));
        }
        ctrl.push(if ends[0] == SplineEnd::Periodic {
            fit[0]
        } else {
            fit[fit.len() - 1]
        });
        Ok(self.add_entity(EntityData::Fitted {
            basis,
            fit,
            ctrl,
            params,
            ends,
            targets: Vec::new(),
            free: Vec::new(),
            chord: 0.0,
        }))
    }

    /// Removes an entity that no constraint refers to. Its points stay.
    pub fn remove_entity(&mut self, e: EntityId) -> Result<(), Error> {
        self.ent(e)?;
        if self
            .live_constraints()
            .any(|(_, c)| constraint_entities(&c.def).contains(&e))
        {
            return Err(Error::InUse);
        }
        if let Some(Some(rec)) = self.entities.get(e.index())
            && let EntityData::Fitted { ctrl, .. } = &rec.data
        {
            let hidden: Vec<usize> = ctrl[1..ctrl.len() - 1].to_vec();
            for h in hidden {
                self.points[h] = None;
            }
        }
        self.entities[e.index()] = None;
        self.invalidate();
        Ok(())
    }

    /// Removes a point that no entity or constraint refers to.
    pub fn remove_point(&mut self, p: PointId) -> Result<(), Error> {
        let i = self.pidx(p)?;
        let used_by_entity = self
            .entities
            .iter()
            .flatten()
            .any(|r| r.data.points().contains(&i));
        let used_by_constraint = self
            .live_constraints()
            .any(|(_, c)| constraint_points(&c.def).contains(&p));
        if used_by_entity || used_by_constraint {
            return Err(Error::InUse);
        }
        self.points[i] = None;
        self.invalidate();
        Ok(())
    }

    pub(crate) fn live_constraints(&self) -> impl Iterator<Item = (usize, &ConstraintRec)> {
        self.constraints
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.as_ref().map(|c| (i, c)))
    }

    /// Adds a constraint or dimension. Orientation choices are taken from
    /// the current geometry (see [`Constraint`]).
    pub fn add_constraint(&mut self, c: Constraint) -> Result<ConstraintId, Error> {
        let mut rec = ConstraintRec {
            def: c,
            seq: 0,
            side: 1.0,
            flip: 1.0,
            swap: false,
            params: Vec::new(),
            touches: false,
            last_value: 0.0,
        };
        self.setup_constraint(&mut rec)?;
        rec.seq = self.next_seq();
        rec.last_value = self.measure_rec(&rec).unwrap_or(0.0);
        self.constraints.push(Some(rec));
        self.invalidate();
        Ok(ConstraintId(self.constraints.len() as u32 - 1))
    }

    /// Removes a constraint.
    pub fn remove_constraint(&mut self, id: ConstraintId) -> Result<(), Error> {
        match self.constraints.get_mut(id.index()) {
            Some(slot @ Some(_)) => {
                *slot = None;
                self.invalidate();
                Ok(())
            }
            _ => Err(Error::UnknownConstraint(id)),
        }
    }

    pub fn constraint(&self, id: ConstraintId) -> Option<&Constraint> {
        self.constraints.get(id.index())?.as_ref().map(|c| &c.def)
    }

    /// All constraints in creation order.
    pub fn constraints(&self) -> impl Iterator<Item = (ConstraintId, &Constraint)> {
        self.live_constraints()
            .map(|(i, c)| (ConstraintId(i as u32), &c.def))
    }

    /// All points (not the internal control points of fitted splines).
    pub fn points(&self) -> impl Iterator<Item = PointId> {
        self.points
            .iter()
            .enumerate()
            .filter(|(_, p)| matches!(p, Some(d) if !d.hidden))
            .map(|(i, _)| PointId(i as u32))
    }

    /// All entities in creation order.
    pub fn entities(&self) -> impl Iterator<Item = EntityId> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.is_some())
            .map(|(i, _)| EntityId(i as u32))
    }

    /// Changes the target value of a dimension. The next solve moves the
    /// geometry (in steps when the change is large).
    pub fn set_dimension_value(&mut self, id: ConstraintId, value: f64) -> Result<(), Error> {
        let rec = self
            .constraints
            .get(id.index())
            .and_then(|c| c.as_ref())
            .ok_or(Error::UnknownConstraint(id))?;
        if !rec.def.is_dimension() {
            return Err(Error::NotADimension(id));
        }
        let mut def = rec.def.clone();
        def.set_value(value);
        check_value(&def)?;
        let rec = self.constraints[id.index()]
            .as_mut()
            .expect("checked above");
        rec.def = def;
        if let Some(p) = &mut self.prepared {
            p.update_values(id.index(), value);
        }
        Ok(())
    }

    /// Target value of a dimension.
    pub fn dimension_value(&self, id: ConstraintId) -> Option<f64> {
        self.constraint(id)?.value()
    }

    /// Current geometric value of a dimension, measured the same way as it is
    /// constrained (for driven dimensions or to check a solve).
    pub fn measure(&self, id: ConstraintId) -> Option<f64> {
        let rec = self.constraints.get(id.index())?.as_ref()?;
        self.measure_rec(rec)
    }

    pub fn point(&self, p: PointId) -> Option<[f64; 2]> {
        let i = self.pidx(p).ok()?;
        let v = self.xy(i);
        Some([v.x, v.y])
    }

    /// Moves a point (for example to start from new imperfect geometry).
    /// Fixed points are fixed where they are when a solve starts.
    pub fn set_point(&mut self, p: PointId, xy: [f64; 2]) -> Result<(), Error> {
        let d = self.pd(self.pidx(p)?);
        self.params[d.x] = xy[0];
        self.params[d.y] = xy[1];
        Ok(())
    }

    /// Radius of a circle or arc.
    pub fn radius(&self, e: EntityId) -> Option<f64> {
        match self.ent(e).ok()? {
            EntityData::Circle { r, .. } => Some(self.params[*r]),
            EntityData::Arc { c, s, .. } => Some(self.xy(*s).sub(self.xy(*c)).norm()),
            _ => None,
        }
    }

    /// Sets the radius of a circle.
    pub fn set_radius(&mut self, e: EntityId, radius: f64) -> Result<(), Error> {
        match *self.ent(e)? {
            EntityData::Circle { r, .. } => {
                self.params[r] = radius;
                Ok(())
            }
            _ => Err(Error::WrongEntityKind {
                entity: e,
                expected: "a circle",
            }),
        }
    }

    /// Minor radius of an ellipse or elliptical arc.
    pub fn minor_radius(&self, e: EntityId) -> Option<f64> {
        match self.ent(e).ok()? {
            EntityData::Ellipse { b, .. } | EntityData::EllipticalArc { b, .. } => {
                Some(self.params[*b])
            }
            _ => None,
        }
    }

    /// Sets the minor radius of an ellipse or elliptical arc (for example
    /// to start from where a linked curve is now, mitcad#1047).
    pub fn set_minor_radius(&mut self, e: EntityId, radius: f64) -> Result<(), Error> {
        match *self.ent(e)? {
            EntityData::Ellipse { b, .. } | EntityData::EllipticalArc { b, .. } => {
                self.params[b] = radius;
                Ok(())
            }
            _ => Err(Error::WrongEntityKind {
                entity: e,
                expected: "an ellipse or an elliptical arc",
            }),
        }
    }

    /// Puts an elliptical arc's end parameters where its end points lie on
    /// its ellipse now, after its points or its minor radius were moved
    /// (to start from where a linked curve is now, mitcad#2408). They were
    /// taken where the arc was added, and a fixed arc holds them: left
    /// there, they would put its ends where it was and contradict its moved
    /// fixed end points. Each turns by at most half a turn, so the arc
    /// keeps its sweep. Other entities have no such parameters: nothing
    /// changes.
    pub fn seat_elliptical_arc_ends(&mut self, e: EntityId) -> Result<(), Error> {
        if let EntityData::EllipticalArc {
            c,
            a,
            b,
            s,
            e: end,
            ts,
            te,
        } = *self.ent(e)?
        {
            for (p, t) in [(s, ts), (end, te)] {
                let now = self.ellipse_angle(c, a, b, p);
                let was = self.params[t];
                self.params[t] = was + wrap_angle(now - was);
            }
        }
        Ok(())
    }

    // Perpendicular to a spline at a picked place (mitcad#3946).
    /// Starts the contact of its own of a Perpendicular of a line and a
    /// spline (`id`) by the place the spline parameter `near` names (where
    /// the spline was picked): where the line, extended both ways, crosses
    /// the spline nearest the spline's point at `near`, as the geometry is
    /// now; where the line crosses it nowhere, at `near` itself. That
    /// crossing, not the one nearest to a right angle, is the branch the
    /// solve then keeps. Where the line meets the spline at a place the two
    /// share already (an end, a fit point, a point held on both), the
    /// relation holds there and leaves this contact unused, as it does for
    /// every other constraint: nothing changes for them.
    pub fn seat_perpendicular_contact(&mut self, id: ConstraintId, near: f64) -> Result<(), Error> {
        let Some(Some(rec)) = self.constraints.get(id.index()) else {
            return Err(Error::UnknownConstraint(id));
        };
        let Constraint::Perpendicular(a, b) = rec.def else {
            return Ok(());
        };
        let Some(&param) = rec.params.first() else {
            return Ok(());
        };
        let is_line = |e: EntityId| matches!(self.ent(e), Ok(EntityData::Line { .. }));
        let is_spline = |e: EntityId| self.ent(e).is_ok_and(|d| d.spline().is_some());
        let (line, spline) = if is_line(a) && is_spline(b) {
            (a, b)
        } else if is_line(b) && is_spline(a) {
            (b, a)
        } else {
            return Ok(());
        };
        let (p1, p2) = self.line(line)?;
        let (basis, ctrl) = self
            .ent(spline)?
            .spline()
            .map(|(b, c)| (b.clone(), c.to_vec()))
            .ok_or(Error::WrongEntityKind {
                entity: spline,
                expected: "a spline",
            })?;
        let t = self.spline_crossing_near(&basis, &ctrl, self.xy(p1), self.xy(p2), near);
        self.params[param] = t;
        // The picked place is the user's choice: the solve slides the
        // contact along the spline far more reluctantly than it moves a
        // point (`PICKED_CONTACT_WEIGHT`), not at a hundredth of a point's
        // cost as a contact it chose itself (`spline_t_param`, a tenth of
        // the spline's length per unit of the parameter). With the cheaper
        // contact, a line turned far to reach its right angle took the
        // contact 3 to 4 mm along the spline to where the spline runs
        // steeper.
        let (lo, hi) = basis.domain();
        let len: f64 = ctrl
            .windows(2)
            .map(|w| self.xy(w[1]).sub(self.xy(w[0])).norm())
            .sum();
        if hi > lo && len.is_finite() {
            self.weights[param] = PICKED_CONTACT_WEIGHT * (len / (hi - lo)).powi(2).max(1e-6);
            self.invalidate();
        }
        Ok(())
    }

    /// The parameter where the infinite line through `a` and `b` crosses
    /// the spline (`basis`, `ctrl`) nearest the spline's point at `near`
    /// (mitcad#3946): every sign change of the side of the line along a
    /// dense sampling, refined by bisection; `near` (kept in the parameter
    /// range) when the line crosses the spline nowhere or has no length.
    fn spline_crossing_near(
        &self,
        basis: &SplineBasis,
        ctrl: &[usize],
        a: V2<f64>,
        b: V2<f64>,
        near: f64,
    ) -> f64 {
        let c: Vec<V2<f64>> = ctrl.iter().map(|&p| self.xy(p)).collect();
        let (lo, hi) = basis.domain();
        let near = near.max(lo.min(hi)).min(hi.max(lo));
        let at = |t: f64| basis.eval(&c, t, 0).p;
        let target = at(near);
        let along = b.sub(a);
        let len = along.norm();
        if !(len.is_finite() && len > 0.0) {
            return near;
        }
        let u = along.mulf(1.0 / len);
        let side = |t: f64| u.cross(at(t).sub(a));
        let mut best: Option<(f64, f64)> = None;
        let mut keep = |t: f64| {
            let d = at(t).sub(target).norm();
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, t));
            }
        };
        let n = 32 * ctrl.len().max(2);
        let mut prev = (lo, side(lo));
        if prev.1 == 0.0 {
            keep(lo);
        }
        for i in 1..=n {
            let t = lo + (hi - lo) * i as f64 / n as f64;
            let s = side(t);
            if s == 0.0 {
                keep(t);
            } else if prev.1 != 0.0 && (prev.1 < 0.0) != (s < 0.0) {
                let (mut l, mut h, mut sl) = (prev.0, t, prev.1);
                for _ in 0..100 {
                    let m = 0.5 * (l + h);
                    let sm = side(m);
                    if sm == 0.0 {
                        (l, h) = (m, m);
                        break;
                    }
                    if (sm < 0.0) == (sl < 0.0) {
                        (l, sl) = (m, sm);
                    } else {
                        h = m;
                    }
                }
                keep(0.5 * (l + h));
            }
            prev = (t, s);
        }
        best.map_or(near, |(_, t)| t)
    }

    pub fn entity_kind(&self, e: EntityId) -> Option<EntityKind> {
        self.ent(e).ok().map(|d| d.kind())
    }

    /// Defining points: line `[p1, p2]`, circle `[centre]`, arc
    /// `[centre, start, end]`, ellipse `[centre, major]`, elliptical arc
    /// `[centre, major, start, end]`, B-spline: control points, fitted
    /// spline: fit points.
    pub fn entity_points(&self, e: EntityId) -> Option<Vec<PointId>> {
        let d = self.ent(e).ok()?;
        let pts = match d {
            EntityData::Fitted { fit, .. } => fit.clone(),
            _ => d.points(),
        };
        Some(pts.into_iter().map(|p| PointId(p as u32)).collect())
    }

    /// Spline geometry (for fitted splines including the internal control
    /// points).
    pub fn spline(&self, e: EntityId) -> Option<SplineGeometry> {
        let (basis, ctrl) = self.ent(e).ok()?.spline()?;
        Some(SplineGeometry {
            degree: basis.degree,
            knots: basis.knots.clone(),
            weights: basis.weights.clone(),
            control_points: ctrl
                .iter()
                .map(|&p| {
                    let v = self.xy(p);
                    [v.x, v.y]
                })
                .collect(),
        })
    }

    /// Point of a spline at parameter `t`.
    pub fn spline_point(&self, e: EntityId, t: f64) -> Option<[f64; 2]> {
        let (basis, ctrl) = self.ent(e).ok()?.spline()?;
        let c: Vec<V2<f64>> = ctrl.iter().map(|&p| self.xy(p)).collect();
        let v = basis.eval(&c, t, 0).p;
        Some([v.x, v.y])
    }

    /// Characteristic size of the sketch: the diagonal of the bounding box of
    /// all points and circles, at least 1 mm.
    pub(crate) fn scale(&self) -> f64 {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in self.points.iter().flatten() {
            let v = [self.params[p.x], self.params[p.y]];
            for k in 0..2 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        let mut size = if lo[0].is_finite() {
            ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2)).sqrt()
        } else {
            0.0
        };
        for r in self.entities.iter().flatten() {
            for s in r.data.scalars() {
                size = size.max(2.0 * self.params[s].abs());
            }
        }
        size.max(1.0)
    }

    /// Union-find classes of points joined by coincident constraints.
    pub(crate) fn point_classes(&self) -> Vec<usize> {
        let mut parent: Vec<usize> = (0..self.points.len()).collect();
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        for (_, c) in self.live_constraints() {
            if let Constraint::Coincident(a, b) = c.def {
                let (ra, rb) = (find(&mut parent, a.index()), find(&mut parent, b.index()));
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb);
                }
            }
        }
        (0..parent.len()).map(|i| find(&mut parent, i)).collect()
    }
}

/// True for finite positive numbers (false for NaN).
fn positive(v: f64) -> bool {
    v > 0.0 && v.is_finite()
}

/// Checks the range of a dimension value.
fn check_value(c: &Constraint) -> Result<(), Error> {
    use Constraint::*;
    let ok = match *c {
        HorizontalDistance {
            value,
            signed: true,
            ..
        }
        | VerticalDistance {
            value,
            signed: true,
            ..
        } => value.is_finite(),
        Distance { value, .. }
        | Length { value, .. }
        | Radius { value, .. }
        | Diameter { value, .. }
        | ArcLength { value, .. }
        | MajorRadius { value, .. }
        | MinorRadius { value, .. }
        | HandleLength { value, .. } => positive(value),
        PointLineDistance { value, .. }
        | LineDistance { value, .. }
        | TangentDistance { value, .. }
        | RadiusGap { value, .. }
        | TangentCircleDistance { value, .. }
        | TangentPointDistance { value, .. }
        | HorizontalDistance { value, .. }
        | VerticalDistance { value, .. } => value == 0.0 || positive(value),
        Angle { value, .. } | HandleAngle { value, .. } => (0.0..=PI).contains(&value),
        ArcSweep { value, .. } => value > 0.0 && value < 2.0 * PI,
        Spacing { value, .. } => positive(value),
        _ => true,
    };
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidValue(match c {
            Angle { .. } | HandleAngle { .. } => "the angle must be between 0 and pi",
            ArcSweep { .. } => "the sweep must be more than 0 and less than 2 pi",
            HorizontalDistance { signed: true, .. } | VerticalDistance { signed: true, .. } => {
                "the signed distance must be a finite number"
            }
            PointLineDistance { .. }
            | LineDistance { .. }
            | TangentDistance { .. }
            | RadiusGap { .. }
            | TangentCircleDistance { .. }
            | TangentPointDistance { .. }
            | HorizontalDistance { .. }
            | VerticalDistance { .. } => "the distance must not be negative",
            _ => "the dimension must be positive",
        }))
    }
}

/// Entities a constraint refers to.
pub(crate) fn constraint_entities(c: &Constraint) -> Vec<EntityId> {
    use Constraint::*;
    match *c {
        PointOnCurve(_, e)
        | Horizontal(e)
        | Vertical(e)
        | FixEntity(e)
        | Midpoint(_, e)
        | PointLineDistance { line: e, .. }
        | Length { line: e, .. }
        | Radius { entity: e, .. }
        | Diameter { entity: e, .. }
        | ArcLength { arc: e, .. }
        | ArcSweep { arc: e, .. }
        | MajorRadius { ellipse: e, .. }
        | MinorRadius { ellipse: e, .. }
        | SymmetricPoints { axis: e, .. }
        | TangentPointDistance { circle: e, .. } => vec![e],
        Parallel(a, b)
        | Perpendicular(a, b)
        | Tangent(a, b)
        | Smooth(a, b)
        | Equal(a, b)
        | Concentric(a, b)
        | Collinear(a, b)
        | LineDistance { a, b, .. }
        | TangentDistance {
            circle: a, line: b, ..
        }
        | RadiusGap { a, b, .. }
        | TangentCircleDistance { a, b, .. }
        | Angle { a, b, .. }
        | EqualSize(a, b)
        | TangentAt { a, b, .. }
        | SmoothAt { a, b, .. }
        // Size increments of sketch patterns (mitcad#3525).
        | RadiusStep { a, b, .. } => vec![a, b],
        SymmetricEntities { a, b, axis }
        | SymmetricCentres { a, b, axis }
        | SymmetricEnds { a, b, axis } => vec![a, b, axis],
        // Symmetry about a point (mitcad#3394).
        SymmetricAbout { a, b, .. } => vec![a, b],
        // Points on offsets of curves (mitcad#2278).
        PointOnOffset { curve, .. } => vec![curve],
        PointOnOffsetCorner { a, b, .. } => vec![a, b],
        // Circles tangent to offsets of curves (mitcad#3847).
        TangentToOffset { circle, curve, .. } => vec![circle, curve],
        // Perpendicular to the offset of a curve (mitcad#3902).
        OffsetPerpendicular { line, curve, .. } => vec![line, curve],
        EqualSpacing {
            mode: SpacingMode::Along(e),
            ..
        }
        | Spacing {
            mode: SpacingMode::Along(e),
            ..
        } => vec![e],
        // Tangent handles of fitted splines (mitcad#3619).
        HandleHorizontal(h) | HandleVertical(h) | HandleLength { handle: h, .. } => {
            vec![h.spline]
        }
        HandleTip(h, _) => vec![h.spline],
        HandleParallel(h, to)
        | HandlePerpendicular(h, to)
        | HandleEqual(h, to)
        | HandleAngle { handle: h, to, .. } => {
            vec![
                h.spline,
                match to {
                    HandleDir::Line(e) => e,
                    HandleDir::Handle(o) => o.spline,
                },
            ]
        }
        _ => Vec::new(),
    }
}

/// Points a constraint refers to directly.
pub(crate) fn constraint_points(c: &Constraint) -> Vec<PointId> {
    use Constraint::*;
    match *c {
        Coincident(a, b)
        | HorizontalPoints(a, b)
        | VerticalPoints(a, b)
        | SymmetricPoints { a, b, .. }
        | Distance { a, b, .. }
        | HorizontalDistance { a, b, .. }
        | VerticalDistance { a, b, .. }
        | Translated { a, b, .. } => vec![a, b],
        PointOnCurve(p, _)
        | FixPoint(p)
        | Midpoint(p, _)
        | PointLineDistance { point: p, .. }
        | TangentPointDistance { point: p, .. }
        | TangentAt { at: p, .. }
        | SmoothAt { at: p, .. } => vec![p],
        Rotated { center, a, b, .. } => vec![center, a, b],
        TurnedDirection {
            a_center,
            a,
            b_center,
            b,
            ..
        } => vec![a_center, a, b_center, b],
        EqualSpacing { ref anchors, .. } => anchors.iter().flat_map(|a| a.points()).collect(),
        Spacing { a, b, .. } => a.points().into_iter().chain(b.points()).collect(),
        // Points on offsets of curves (mitcad#2278).
        PointOnOffset { point, .. } => vec![point],
        PointOnOffsetCorner { point, corner, .. } => vec![point, corner],
        // Radial rows of sketch circular patterns (mitcad#2693).
        MovedOut {
            center,
            a,
            b,
            ref middle,
            ..
        } => [center, a, b]
            .into_iter()
            .chain(middle.iter().copied())
            .collect(),
        TurnedVector { a0, a, b0, b, .. } => vec![a0, a, b0, b],
        // Symmetry about a point (mitcad#3394).
        SymmetricAbout { center, .. } => vec![center],
        // Guided copies of sketch patterns (mitcad#3525).
        Slid { a, b, .. } => vec![a, b],
        // The stand-in for a handle's tip (mitcad#6707).
        HandleTip(_, p) => vec![p],
        _ => Vec::new(),
    }
}

/// Golden-section search for the least `f` in `(a, b)` around the sample
/// `best` (value, parameter), down to an interval of `tol`: the parameter
/// found, or the sample's when that is lower.
fn golden_min(f: &impl Fn(f64) -> f64, best: (f64, f64), (a, b): (f64, f64), tol: f64) -> f64 {
    const G: f64 = 0.618_033_988_749_894_9;
    let (mut a, mut b) = (a, b);
    let (mut x1, mut x2) = (b - G * (b - a), a + G * (b - a));
    let (mut f1, mut f2) = (f(x1), f(x2));
    for _ in 0..100 {
        if b - a <= tol {
            break;
        }
        if f1 < f2 {
            b = x2;
            (x2, f2) = (x1, f1);
            x1 = b - G * (b - a);
            f1 = f(x1);
        } else {
            a = x1;
            (x1, f1) = (x2, f2);
            x2 = a + G * (b - a);
            f2 = f(x2);
        }
    }
    let t = 0.5 * (a + b);
    if f(t) < best.0 { t } else { best.1 }
}

fn sign(v: f64) -> f64 {
    if v < 0.0 { -1.0 } else { 1.0 }
}

impl System {
    fn line(&self, e: EntityId) -> Result<(usize, usize), Error> {
        match *self.ent(e)? {
            EntityData::Line { p1, p2 } => Ok((p1, p2)),
            _ => Err(Error::WrongEntityKind {
                entity: e,
                expected: "a line",
            }),
        }
    }

    fn is_round(&self, e: EntityId) -> Result<bool, Error> {
        Ok(matches!(
            self.ent(e)?,
            EntityData::Circle { .. } | EntityData::Arc { .. }
        ))
    }

    fn is_ellipse(&self, e: EntityId) -> Result<bool, Error> {
        Ok(matches!(
            self.ent(e)?,
            EntityData::Ellipse { .. } | EntityData::EllipticalArc { .. }
        ))
    }

    fn round(&self, e: EntityId) -> Result<(usize, f64), Error> {
        match *self.ent(e)? {
            EntityData::Circle { c, r } => Ok((c, self.params[r])),
            EntityData::Arc { c, s, .. } => Ok((c, self.xy(s).sub(self.xy(c)).norm())),
            _ => Err(Error::WrongEntityKind {
                entity: e,
                expected: "a circle or an arc",
            }),
        }
    }

    /// The point in the middle of an arc's sweep, counter-clockwise from its
    /// start; none for another entity (mitcad#3901).
    fn arc_middle(&self, arc: EntityId) -> Option<V2<f64>> {
        let EntityData::Arc { c, s, e } = *self.ent(arc).ok()? else {
            return None;
        };
        let (c, s, e) = (self.xy(c), self.xy(s), self.xy(e));
        let (u, w) = (s.sub(c), e.sub(c));
        let from = u.y.atan2(u.x);
        let sweep = (w.y.atan2(w.x) - from).rem_euclid(std::f64::consts::TAU);
        let at = from + sweep / 2.0;
        Some(c.add(V2::new(at.cos(), at.sin()).mulf(u.norm())))
    }

    fn signed_dist(&self, p: V2<f64>, a: usize, b: usize) -> f64 {
        let (a, b) = (self.xy(a), self.xy(b));
        b.sub(a).unit().cross(p.sub(a))
    }

    /// Validates a constraint and fills in the orientation choices and
    /// internal parameters from the current geometry.
    fn setup_constraint(&mut self, rec: &mut ConstraintRec) -> Result<(), Error> {
        use Constraint::*;
        check_value(&rec.def)?;
        for p in constraint_points(&rec.def) {
            self.pidx(p)?;
        }
        for e in constraint_entities(&rec.def) {
            self.ent(e)?;
        }
        match rec.def.clone() {
            // Tangent handles of fitted splines (mitcad#3619).
            HandleHorizontal(h)
            | HandleVertical(h)
            | HandleTip(h, _)
            | HandleLength { handle: h, .. } => {
                self.check_handle(h)?;
            }
            HandleParallel(h, to) | HandlePerpendicular(h, to) | HandleEqual(h, to) => {
                self.check_handle(h)?;
                self.direction_of(to)?;
            }
            HandleAngle {
                handle,
                to,
                reverse,
                ..
            } => {
                let a = self.handle_vector(handle)?;
                let flip = if reverse { -1.0 } else { 1.0 };
                let b = self.direction_of(to)?.mulf(flip);
                let theta = a.cross(b).atan2(a.dot(b));
                rec.flip = flip;
                rec.side = sign(theta);
            }
            Coincident(..)
            | FixPoint(_)
            | FixEntity(_)
            | HorizontalPoints(..)
            | VerticalPoints(..)
            | Distance { .. } => {}
            Translated { by, .. } => {
                if !by.iter().all(|v| v.is_finite()) {
                    return Err(Error::InvalidValue("the move must be finite"));
                }
            }
            Rotated { angle, .. } | TurnedDirection { angle, .. } | TurnedVector { angle, .. } => {
                if !angle.is_finite() {
                    return Err(Error::InvalidValue("the angle must be finite"));
                }
            }
            // Guided copies and size increments of sketch patterns
            // (mitcad#3525).
            Slid { by, direction, .. } => {
                if !by.iter().chain(&direction).all(|v| v.is_finite()) {
                    return Err(Error::InvalidValue("the move must be finite"));
                }
                if (direction[0].hypot(direction[1]) - 1.0).abs() > 1e-9 {
                    return Err(Error::InvalidValue("the direction must be a unit vector"));
                }
            }
            RadiusStep { a, b, by } => {
                if !by.is_finite() {
                    return Err(Error::InvalidValue("the radius step must be finite"));
                }
                if !matches!(self.ent(a)?, EntityData::Circle { .. })
                    || !matches!(self.ent(b)?, EntityData::Circle { .. })
                {
                    return Err(Error::Unsupported("a radius step needs two circles"));
                }
            }
            // Radial rows of sketch circular patterns (mitcad#2693).
            MovedOut {
                center,
                angle,
                distance,
                middle,
                ..
            } => {
                if !(angle.is_finite() && distance.is_finite()) {
                    return Err(Error::InvalidValue(
                        "the angle and the distance must be finite",
                    ));
                }
                if middle.is_empty() {
                    return Err(Error::InvalidValue("a move outward needs points"));
                }
                let mut sum = V2::new(0.0, 0.0);
                for p in &middle {
                    sum = sum.add(self.xy(p.index()));
                }
                let mean = sum.mulf(1.0 / middle.len() as f64);
                if mean.sub(self.xy(center.index())).norm() <= 1e-9 {
                    return Err(Error::InvalidValue(
                        "the middle of the points is at the center: no direction outward",
                    ));
                }
            }
            EqualSize(a, b) => {
                let size = |d: &EntityData| match d {
                    EntityData::Circle { .. } => Some(0),
                    EntityData::Ellipse { .. } | EntityData::EllipticalArc { .. } => Some(1),
                    _ => None,
                };
                let (sa, sb) = (size(self.ent(a)?), size(self.ent(b)?));
                if sa.is_none() || sa != sb {
                    return Err(Error::Unsupported(
                        "equal size needs two circles or two ellipses",
                    ));
                }
            }
            PointOnCurve(p, e) => {
                let p = self.pidx(p)?;
                match self.ent(e)?.clone() {
                    EntityData::Ellipse { c, a, b } | EntityData::EllipticalArc { c, a, b, .. } => {
                        let t = self.ellipse_angle(c, a, b, p);
                        let w = self.ellipse_param_weight(c, a);
                        rec.params.push(self.new_param(t, ParamKind::Angle, w));
                    }
                    EntityData::BSpline { basis, ctrl }
                    | EntityData::Fitted { basis, ctrl, .. } => {
                        let target = self.xy(p);
                        let t = self.spline_param(&basis, &ctrl, |pt, _| {
                            pt.sub(target).dot(pt.sub(target))
                        });
                        rec.params.push(self.spline_t_param(&basis, &ctrl, t));
                    }
                    _ => {}
                }
            }
            Horizontal(e) | Vertical(e) | Length { line: e, .. } => {
                self.line(e)?;
            }
            Parallel(a, b) | Collinear(a, b) => {
                self.line(a)?;
                self.line(b)?;
            }
            // Two lines, a line and a circle or arc in either order, or two
            // circles or arcs (mitcad#2114).
            // A line and a spline in either order, at right angles where
            // they meet (mitcad#3902).
            Perpendicular(a, b)
                if [(a, b), (b, a)].iter().any(|&(l, s)| {
                    matches!(self.ent(l), Ok(EntityData::Line { .. }))
                        && self.ent(s).is_ok_and(|d| d.spline().is_some())
                }) =>
            {
                let (line, spline) = if matches!(self.ent(a)?, EntityData::Line { .. }) {
                    (a, b)
                } else {
                    (b, a)
                };
                self.setup_spline_perpendicular(rec, line, spline)?;
            }
            Perpendicular(a, b) => {
                for e in [a, b] {
                    if !(self.is_round(e)? || matches!(self.ent(e)?, EntityData::Line { .. })) {
                        return Err(Error::WrongEntityKind {
                            entity: e,
                            expected: "a line, a circle or an arc",
                        });
                    }
                }
            }
            Angle {
                a,
                b,
                value,
                supplement,
            } => {
                let (a1, a2) = self.line(a)?;
                let (b1, b2) = self.line(b)?;
                let da = self.xy(a2).sub(self.xy(a1));
                let db = self.xy(b2).sub(self.xy(b1));
                let phi = da.cross(db).atan2(da.dot(db));
                let alt = wrap_angle(phi + PI);
                let closer = (alt.abs() - value).abs() < (phi.abs() - value).abs() - 1e-12;
                let (flip, theta) = if supplement.unwrap_or(closer) {
                    (-1.0, alt)
                } else {
                    (1.0, phi)
                };
                rec.flip = flip;
                rec.side = sign(theta);
            }
            Tangent(a, b) => self.setup_tangent(rec, a, b)?,
            Smooth(a, b) => self.setup_smooth(a, b)?,
            TangentAt { a, b, .. } => self.setup_tangent(rec, a, b)?,
            SmoothAt { a, b, .. } => self.setup_smooth(a, b)?,
            Equal(a, b) => {
                let la = matches!(self.ent(a)?, EntityData::Line { .. });
                let lb = matches!(self.ent(b)?, EntityData::Line { .. });
                let ellipses = self.is_ellipse(a)? && self.is_ellipse(b)?;
                if la != lb || (!la && !ellipses && !(self.is_round(a)? && self.is_round(b)?)) {
                    return Err(Error::Unsupported(
                        "equal needs two lines, two circles/arcs or two ellipses",
                    ));
                }
            }
            Midpoint(_, e) => {
                if !matches!(
                    self.ent(e)?,
                    EntityData::Line { .. } | EntityData::Arc { .. }
                ) {
                    return Err(Error::WrongEntityKind {
                        entity: e,
                        expected: "a line or an arc",
                    });
                }
            }
            Concentric(a, b) => {
                for e in [a, b] {
                    if self.ent(e)?.centre().is_none() {
                        return Err(Error::WrongEntityKind {
                            entity: e,
                            expected: "a circle, arc, ellipse or elliptical arc",
                        });
                    }
                }
            }
            SymmetricPoints { axis, .. } => {
                self.line(axis)?;
            }
            // Two arcs' ends, their centres held elsewhere (mitcad#3491).
            SymmetricEnds { a, b, axis } => {
                self.line(axis)?;
                match (self.ent(a)?, self.ent(b)?) {
                    (EntityData::Arc { .. }, EntityData::Arc { .. }) => {}
                    _ => {
                        return Err(Error::Unsupported(
                            "a symmetry without its centers needs two arcs",
                        ));
                    }
                }
            }
            SymmetricEntities { a, b, axis } | SymmetricCentres { a, b, axis } => {
                let (x1, x2) = self.line(axis)?;
                match (self.ent(a)?.clone(), self.ent(b)?.clone()) {
                    (EntityData::Line { p1, .. }, EntityData::Line { p1: q1, p2: q2 }) => {
                        let m = self.mirror(self.xy(p1), x1, x2);
                        rec.swap = m.sub(self.xy(q2)).norm() < m.sub(self.xy(q1)).norm();
                    }
                    (EntityData::Circle { .. }, EntityData::Circle { .. })
                    | (EntityData::Arc { .. }, EntityData::Arc { .. }) => {}
                    _ => {
                        return Err(Error::Unsupported(
                            "symmetry needs two lines, two circles or two arcs",
                        ));
                    }
                }
            }
            // Symmetry about a point (mitcad#3394): a line's ends pair as
            // they are nearest after the half turn.
            SymmetricAbout { a, b, center, .. } => {
                let o = self.xy(self.pidx(center)?);
                match (self.ent(a)?.clone(), self.ent(b)?.clone()) {
                    (EntityData::Line { p1, .. }, EntityData::Line { p1: q1, p2: q2 }) => {
                        let turned = o.mulf(2.0).sub(self.xy(p1));
                        rec.swap = turned.sub(self.xy(q2)).norm() < turned.sub(self.xy(q1)).norm();
                    }
                    (EntityData::Circle { .. }, EntityData::Circle { .. })
                    | (EntityData::Arc { .. }, EntityData::Arc { .. }) => {}
                    _ => {
                        return Err(Error::Unsupported(
                            "symmetry needs two lines, two circles or two arcs",
                        ));
                    }
                }
            }
            PointLineDistance { point, line, .. } => {
                let (a1, a2) = self.line(line)?;
                let p = self.xy(self.pidx(point)?);
                rec.side = sign(self.signed_dist(p, a1, a2));
            }
            LineDistance { a, b, .. } => {
                let (a1, a2) = self.line(a)?;
                let (b1, b2) = self.line(b)?;
                let mid = self.xy(b1).add(self.xy(b2)).mulf(0.5);
                rec.side = sign(self.signed_dist(mid, a1, a2));
            }
            TangentDistance {
                circle,
                line,
                inside,
                left,
                ..
            } => {
                let (a1, a2) = self.line(line)?;
                let (c, _) = self.round(circle)?;
                rec.side = sign(self.signed_dist(self.xy(c), a1, a2));
                // Inside (mitcad#3901): the cap across the line is the one
                // the middle of an arc is in, also once a depth past the
                // radius has taken the centre across the line; a circle's
                // is the one away from its centre. The side given with the
                // constraint wins (mitcad#3971): a full circle's centre
                // across the line does not turn its cap over.
                if inside {
                    if let Some(left) = left {
                        rec.side = if left { -1.0 } else { 1.0 };
                    } else if let Some(middle) = self.arc_middle(circle) {
                        rec.side = -sign(self.signed_dist(middle, a1, a2));
                    }
                }
            }
            RadiusGap { a, b, .. } => {
                let (_, ra) = self.round(a)?;
                let (_, rb) = self.round(b)?;
                rec.side = sign(rb - ra);
            }
            // Inside: which one holds the other, the larger one now.
            TangentCircleDistance { a, b, .. } => {
                let (_, ra) = self.round(a)?;
                let (_, rb) = self.round(b)?;
                rec.side = sign(ra - rb);
            }
            TangentPointDistance { circle, .. } => {
                self.round(circle)?;
            }
            // A signed one keeps side 1: its value carries the side.
            HorizontalDistance { a, b, signed, .. } => {
                let (a, b) = (self.xy(self.pidx(a)?), self.xy(self.pidx(b)?));
                rec.side = if signed { 1.0 } else { sign(b.x - a.x) };
            }
            VerticalDistance { a, b, signed, .. } => {
                let (a, b) = (self.xy(self.pidx(a)?), self.xy(self.pidx(b)?));
                rec.side = if signed { 1.0 } else { sign(b.y - a.y) };
            }
            Radius { entity, .. } | Diameter { entity, .. } => {
                self.round(entity)?;
            }
            ArcLength { arc, .. } | ArcSweep { arc, .. } => {
                if !matches!(self.ent(arc)?, EntityData::Arc { .. }) {
                    return Err(Error::WrongEntityKind {
                        entity: arc,
                        expected: "an arc",
                    });
                }
            }
            MajorRadius { ellipse, .. } | MinorRadius { ellipse, .. } => {
                if !matches!(
                    self.ent(ellipse)?,
                    EntityData::Ellipse { .. } | EntityData::EllipticalArc { .. }
                ) {
                    return Err(Error::WrongEntityKind {
                        entity: ellipse,
                        expected: "an ellipse",
                    });
                }
            }
            EqualSpacing { anchors, mode } => {
                if anchors.len() < 3 {
                    return Err(Error::InvalidValue(
                        "an equal spacing needs at least three anchors",
                    ));
                }
                if let SpacingMode::Along(e) = mode {
                    self.line(e)?;
                }
            }
            Spacing { a, b, mode, .. } => {
                if let SpacingMode::Along(e) = mode {
                    self.line(e)?;
                }
                if mode != SpacingMode::PointToPoint {
                    rec.side = sign(self.interval(a, b, mode).unwrap_or(0.0));
                }
            }
            // Points on offsets of curves (mitcad#2278).
            PointOnOffset {
                curve, left, at, ..
            } => {
                if !left.is_finite() {
                    return Err(Error::InvalidValue("the offset must be finite"));
                }
                self.offset_end(curve, at)?;
                if let OffsetAt::Along { t, range } = at {
                    let p = self.offset_param(curve, t, range)?;
                    rec.params.push(p);
                }
            }
            PointOnOffsetCorner {
                a,
                a_at,
                a_left,
                b,
                b_at,
                b_left,
                s,
                ..
            } => {
                if !(a_left.is_finite() && b_left.is_finite() && a_left != 0.0 && b_left != 0.0) {
                    return Err(Error::InvalidValue(
                        "the offset of a round corner must be finite and not zero",
                    ));
                }
                for (e, at) in [(a, a_at), (b, b_at)] {
                    if matches!(at, OffsetAt::Along { .. }) {
                        return Err(Error::Unsupported(
                            "a round corner is between fixed places of its curves",
                        ));
                    }
                    self.offset_end(e, at)?;
                }
                let w = (0.1 * a_left).powi(2).max(1e-6);
                let s = if s.is_finite() {
                    s.clamp(0.0, 1.0)
                } else {
                    0.5
                };
                rec.params
                    .push(self.new_param(s, ParamKind::SplineT { lo: 0.0, hi: 1.0 }, w));
            }
            // Circles tangent to offsets of curves (mitcad#3847).
            TangentToOffset {
                circle,
                curve,
                left,
                side,
                at,
            } => {
                if !left.is_finite() {
                    return Err(Error::InvalidValue("the offset must be finite"));
                }
                if side != 1.0 && side != -1.0 {
                    return Err(Error::InvalidValue(
                        "a circle is on one side of an offset or the other",
                    ));
                }
                if circle == curve {
                    return Err(Error::InvalidValue(
                        "a circle cannot touch an offset of itself",
                    ));
                }
                self.round(circle)?;
                self.offset_end(curve, at)?;
                if let OffsetAt::Along { t, range } = at {
                    let p = self.offset_param(curve, t, range)?;
                    rec.params.push(p);
                }
            }
            // Perpendicular to the offset of a curve (mitcad#3902): a
            // contact of its own when no point of the line is held on the
            // offset (unused parameters are not unknowns).
            OffsetPerpendicular {
                line,
                curve,
                left,
                at,
            } => {
                self.line(line)?;
                if !left.is_finite() {
                    return Err(Error::InvalidValue("the offset must be finite"));
                }
                self.offset_end(curve, at)?;
                if let OffsetAt::Along { t, range } = at {
                    let p = self.offset_param(curve, t, range)?;
                    rec.params.push(p);
                }
            }
        }
        Ok(())
    }

    // Perpendicular to a spline (mitcad#3902).
    /// A line at right angles to a spline: the parameter of a contact of
    /// its own (used where the line meets the spline at no point the two
    /// share, prepare's `perpendicular_plan`), where the spline is nearest
    /// to crossing the line at right angles.
    fn setup_spline_perpendicular(
        &mut self,
        rec: &mut ConstraintRec,
        line: EntityId,
        spline: EntityId,
    ) -> Result<(), Error> {
        let (p1, p2) = self.line(line)?;
        let (basis, ctrl) = self
            .ent(spline)?
            .spline()
            .map(|(b, c)| (b.clone(), c.to_vec()))
            .ok_or(Error::WrongEntityKind {
                entity: spline,
                expected: "a spline",
            })?;
        let (a, b) = (self.xy(p1), self.xy(p2));
        let u = b.sub(a).unit();
        let len = b.sub(a).norm();
        let t = self.spline_param(&basis, &ctrl, |pt, d1| {
            let dist = u.cross(pt.sub(a));
            let s = u.dot(d1.unit()) * len;
            dist * dist + s * s
        });
        rec.params.push(self.spline_t_param(&basis, &ctrl, t));
        Ok(())
    }

    // Points on offsets of curves (mitcad#2278).
    /// Checks where [`Constraint::PointOnOffset`] holds a point on `curve`:
    /// a finite parameter, and an end only on a curve that has ends.
    fn offset_end(&self, curve: EntityId, at: OffsetAt) -> Result<(), Error> {
        let data = self.ent(curve)?;
        match at {
            OffsetAt::Along { t, range } => {
                let bad =
                    range.is_some_and(|(lo, hi)| !(lo.is_finite() && hi.is_finite()) || lo > hi);
                if !t.is_finite() || bad {
                    return Err(Error::InvalidValue(
                        "the parameter on an offset must be finite, its range lower first",
                    ));
                }
            }
            OffsetAt::At(t) => {
                if !t.is_finite() {
                    return Err(Error::InvalidValue(
                        "the parameter on an offset must be finite",
                    ));
                }
            }
            OffsetAt::Start | OffsetAt::End => {
                if data.ends().is_none() {
                    return Err(Error::Unsupported(
                        "a circle or an ellipse has no ends to hold an offset point at",
                    ));
                }
            }
        }
        Ok(())
    }

    /// The unknown parameter of a point free along the offset of `curve`,
    /// starting at `t` and kept in `range` (a spline's whole range without
    /// one).
    fn offset_param(
        &mut self,
        curve: EntityId,
        t: f64,
        range: Option<(f64, f64)>,
    ) -> Result<usize, Error> {
        let data = self.ent(curve)?.clone();
        // The weight of a parameter step: about a tenth of the curve's size
        // per unit of the parameter, as a point on a curve's.
        let (w, range) = match &data {
            EntityData::Line { p1, p2 } => {
                let len = self.xy(*p2).sub(self.xy(*p1)).norm();
                ((0.1 * len).powi(2).max(1e-6), range)
            }
            EntityData::Circle { r, .. } => ((0.1 * self.params[*r]).powi(2).max(1e-6), range),
            EntityData::Arc { c, s, .. } => {
                let r = self.xy(*s).sub(self.xy(*c)).norm();
                ((0.1 * r).powi(2).max(1e-6), range)
            }
            EntityData::Ellipse { c, a, .. } | EntityData::EllipticalArc { c, a, .. } => {
                (self.ellipse_param_weight(*c, *a), range)
            }
            EntityData::BSpline { basis, ctrl } | EntityData::Fitted { basis, ctrl, .. } => {
                let (lo, hi) = basis.domain();
                let mut len = 0.0;
                for w in ctrl.windows(2) {
                    len += self.xy(w[1]).sub(self.xy(w[0])).norm();
                }
                let w = (0.1 * len / (hi - lo)).powi(2).max(1e-6);
                // Inside the spline's own range without one; a range given
                // past an end reaches along the straight run on there (a
                // sharp offset's corner, mitcad#5533).
                (w, Some(range.unwrap_or((lo, hi))))
            }
        };
        Ok(match range {
            Some((lo, hi)) => self.new_param(t.clamp(lo, hi), ParamKind::SplineT { lo, hi }, w),
            None => self.new_param(t, ParamKind::Angle, w),
        })
    }

    /// Where an anchor is.
    pub(crate) fn anchor_xy(&self, a: Anchor) -> V2<f64> {
        match a {
            Anchor::Point(p) => self.xy(p.index()),
            Anchor::Mid(p, q) => self.xy(p.index()).add(self.xy(q.index())).mulf(0.5),
        }
    }

    /// The interval from anchor `a` to `b` as an equal spacing measures it
    /// (signed for the directional modes).
    pub(crate) fn interval(&self, a: Anchor, b: Anchor, mode: SpacingMode) -> Option<f64> {
        let d = self.anchor_xy(b).sub(self.anchor_xy(a));
        Some(match mode {
            SpacingMode::Horizontal => d.x,
            SpacingMode::Vertical => d.y,
            SpacingMode::Along(e) => {
                let (p, q) = self.line(e).ok()?;
                d.dot(self.xy(q).sub(self.xy(p)).unit())
            }
            SpacingMode::PointToPoint => d.norm(),
        })
    }

    pub(crate) fn mirror(&self, p: V2<f64>, a: usize, b: usize) -> V2<f64> {
        let (a, b) = (self.xy(a), self.xy(b));
        let u = b.sub(a).unit();
        let d = p.sub(a);
        a.add(u.mulf(2.0 * d.dot(u))).sub(d)
    }

    fn setup_tangent(
        &mut self,
        rec: &mut ConstraintRec,
        a: EntityId,
        b: EntityId,
    ) -> Result<(), Error> {
        if a == b {
            return self.setup_self_join(a);
        }
        let (da, db) = (self.ent(a)?.clone(), self.ent(b)?.clone());
        // An ellipse or elliptical arc and a circle or arc (mitcad#3235),
        // in either order; a circular arc sharing an end with an elliptical
        // arc is then held there as a Sketch Fillet's join (mitcad#3233,
        // tangent_plan).
        let oval = |d: &EntityData| {
            matches!(
                d,
                EntityData::Ellipse { .. } | EntityData::EllipticalArc { .. }
            )
        };
        let round =
            |d: &EntityData| matches!(d, EntityData::Circle { .. } | EntityData::Arc { .. });
        if oval(&da) && round(&db) {
            return self.setup_ellipse_round(rec, &da, b);
        }
        if round(&da) && oval(&db) {
            return self.setup_ellipse_round(rec, &db, a);
        }
        // A line and a full ellipse (mitcad#4623), in either order.
        let full = |d: &EntityData| matches!(d, EntityData::Ellipse { .. });
        let line = |d: &EntityData| matches!(d, EntityData::Line { .. });
        if full(&da) && line(&db) {
            return self.setup_ellipse_line(rec, &da, &db);
        }
        if line(&da) && full(&db) {
            return self.setup_ellipse_line(rec, &db, &da);
        }
        // An elliptical arc and a spline joined at their ends (mitcad#2107),
        // or a line or circular arc at an end of the elliptical arc
        // (mitcad#3233, Sketch Fillet).
        let elliptical = |d: &EntityData| matches!(d, EntityData::EllipticalArc { .. });
        if elliptical(&da) || elliptical(&db) {
            let (arc, other) = if elliptical(&da) {
                (&da, &db)
            } else {
                (&db, &da)
            };
            if matches!(other, EntityData::Line { .. } | EntityData::Arc { .. }) {
                return self.setup_ellipse_end_join(arc, other);
            }
            return self.setup_ellipse_join(arc, other);
        }
        let kind = |d: &EntityData| match d {
            EntityData::Line { .. } => 0,
            EntityData::Circle { .. } | EntityData::Arc { .. } => 1,
            EntityData::BSpline { .. } | EntityData::Fitted { .. } => 2,
            _ => 3,
        };
        let (ka, kb) = (kind(&da), kind(&db));
        if ka == 3 || kb == 3 {
            return Err(Error::Unsupported(
                "an ellipse is tangent only to a line, a circle or an arc",
            ));
        }
        if ka == 0 && kb == 0 {
            return Err(Error::Unsupported(
                "two lines are not tangent to each other: collinear puts them on one line",
            ));
        }
        // Order: line < round < spline.
        let (lo, hi, dlo, dhi) = if ka <= kb {
            (a, b, da, db)
        } else {
            (b, a, db, da)
        };
        match (kind(&dlo), kind(&dhi)) {
            (0, 1) => {
                let (p1, p2) = self.line(lo)?;
                let (c, _) = self.round(hi)?;
                rec.side = sign(self.signed_dist(self.xy(c), p1, p2));
            }
            (1, 1) => {
                let (c1, r1) = self.round(lo)?;
                let (c2, r2) = self.round(hi)?;
                let d = self.xy(c2).sub(self.xy(c1)).norm();
                let ext = (d - (r1 + r2)).abs();
                let int = (d - (r1 - r2).abs()).abs();
                rec.side = if int < ext { sign(r1 - r2) } else { 0.0 };
            }
            (_, 2) => {
                // Interior tangency needs a contact parameter; an end-point
                // join does not use it (unused parameters are not unknowns).
                let (basis, ctrl) = dhi
                    .spline()
                    .map(|(b, c)| (b.clone(), c.to_vec()))
                    .expect("spline");
                if kind(&dlo) == 2 {
                    let classes = self.point_classes();
                    let ea = dlo.ends().expect("spline ends");
                    let eb = dhi.ends().expect("spline ends");
                    let joined = ea
                        .iter()
                        .any(|x| eb.iter().any(|y| classes[*x] == classes[*y]));
                    if !joined {
                        return Err(Error::Unsupported(
                            "tangent splines must share an end point",
                        ));
                    }
                    if !basis.is_clamped() || !dlo.spline().expect("spline").0.is_clamped() {
                        return Err(Error::Unsupported(
                            "spline end tangency needs clamped knots",
                        ));
                    }
                    return Ok(());
                }
                // Where the curves are nearest to touching; whether they
                // touch there already is kept (mitcad#8057).
                let t = self.spline_param(&basis, &ctrl, |pt, d1| {
                    let (off, turn) = self.touch_gap(lo.index(), pt, d1);
                    off * off + turn * turn
                });
                rec.touches = self.touches_spline(lo.index(), hi.index(), t);
                rec.params.push(self.spline_t_param(&basis, &ctrl, t));
            }
            _ => unreachable!("ordered kinds"),
        }
        Ok(())
    }

    // A line, circle or arc touching a spline (mitcad#8057).
    /// How far the line, circle or arc `e` is from touching a curve at its
    /// point `p` with the derivative `d1`: the distance between them, and
    /// the turn between their directions as a length at the size of `e`.
    pub(crate) fn touch_gap(&self, e: usize, p: V2<f64>, d1: V2<f64>) -> (f64, f64) {
        let round = |c: usize, r: f64| {
            let out = p.sub(self.xy(c));
            (out.norm() - r, out.unit().dot(d1.unit()) * r)
        };
        match self.entities[e].as_ref().expect("live").data {
            EntityData::Line { p1, p2 } => {
                let a = self.xy(p1);
                let along = self.xy(p2).sub(a);
                let u = along.unit();
                (u.cross(p.sub(a)), u.cross(d1.unit()) * along.norm())
            }
            EntityData::Circle { c, r } => round(c, self.params[r]),
            EntityData::Arc { c, s, .. } => round(c, self.xy(s).sub(self.xy(c)).norm()),
            _ => (f64::INFINITY, f64::INFINITY),
        }
    }

    /// The point and the derivative of the spline `e` at `t`.
    pub(crate) fn spline_frame(&self, e: usize, t: f64) -> (V2<f64>, V2<f64>) {
        let data = &self.entities[e].as_ref().expect("live").data;
        let (basis, ctrl) = data.spline().expect("spline");
        let ctrl: Vec<V2<f64>> = ctrl.iter().map(|&p| self.xy(p)).collect();
        let at = basis.eval(&ctrl, t, 1);
        (at.p, at.d1)
    }

    /// Whether the line, circle or arc `e` touches the spline `spline` at
    /// `t`, as the geometry is now.
    pub(crate) fn touches_spline(&self, e: usize, spline: usize, t: f64) -> bool {
        let (p, d1) = self.spline_frame(spline, t);
        let (off, turn) = self.touch_gap(e, p, d1);
        off.hypot(turn) <= TOUCHES * self.scale()
    }

    /// A tangent between an elliptical arc and a spline (mitcad#2107): only
    /// where an end of the spline (clamped knots) is an end of the arc, its
    /// leg then along the arc's tangent there.
    fn setup_ellipse_join(&self, arc: &EntityData, spline: &EntityData) -> Result<(), Error> {
        let Some((basis, _)) = spline.spline() else {
            return Err(Error::Unsupported(
                "an elliptical arc is tangent only to a circle, an arc, or a line or spline that ends at one of its ends",
            ));
        };
        let classes = self.point_classes();
        let (ea, es) = (
            arc.ends().expect("arc ends"),
            spline.ends().expect("spline ends"),
        );
        if !ea
            .iter()
            .any(|x| es.iter().any(|y| classes[*x] == classes[*y]))
        {
            return Err(Error::Unsupported(
                "an elliptical arc is tangent only to a circle, an arc, or a line or spline that ends at one of its ends",
            ));
        }
        if !basis.is_clamped() {
            return Err(Error::Unsupported(
                "spline end tangency needs clamped knots",
            ));
        }
        Ok(())
    }

    /// A tangent between an elliptical arc and a line or a circular arc
    /// (mitcad#3233): only where an end of the line or arc is an end of the
    /// elliptical arc, the other curve then along the elliptical arc's
    /// tangent there (a Sketch Fillet's join).
    fn setup_ellipse_end_join(&self, arc: &EntityData, other: &EntityData) -> Result<(), Error> {
        let classes = self.point_classes();
        let (ea, eo) = (
            arc.ends().expect("arc ends"),
            other.ends().expect("open curve ends"),
        );
        if !ea
            .iter()
            .any(|x| eo.iter().any(|y| classes[*x] == classes[*y]))
        {
            return Err(Error::Unsupported(
                "an elliptical arc is tangent only to a circle, an arc, or a line or spline that ends at one of its ends",
            ));
        }
        Ok(())
    }

    /// A spline tangent or smooth to itself (mitcad#783): an open spline
    /// (clamped knots) whose two ends are at one point, joined there.
    fn setup_self_join(&self, e: EntityId) -> Result<(), Error> {
        let d = self.ent(e)?;
        let Some((basis, _)) = d.spline() else {
            return Err(Error::Unsupported(
                "a curve is tangent to itself only where a spline's two ends meet",
            ));
        };
        if let EntityData::Fitted { ends, .. } = d
            && ends[0] == SplineEnd::Periodic
        {
            return Err(Error::Unsupported(
                "a closed spline is smooth through its first point already",
            ));
        }
        let ends = d.ends().expect("spline ends");
        let classes = self.point_classes();
        if classes[ends[0]] != classes[ends[1]] {
            return Err(Error::Unsupported(
                "a spline is tangent to itself only where its two ends meet",
            ));
        }
        if !basis.is_clamped() {
            return Err(Error::Unsupported(
                "spline end tangency needs clamped knots",
            ));
        }
        Ok(())
    }

    /// A spline joined at an end point to a line, arc or spline.
    fn setup_smooth(&self, a: EntityId, b: EntityId) -> Result<(), Error> {
        if a == b {
            return self.setup_self_join(a);
        }
        let (da, db) = (self.ent(a)?, self.ent(b)?);
        let spline = |d: &EntityData| d.spline().map(|(basis, _)| basis.is_clamped());
        let ok_other = |d: &EntityData| {
            matches!(
                d,
                EntityData::Line { .. } | EntityData::Arc { .. } | EntityData::EllipticalArc { .. }
            )
        };
        let valid = match (spline(da), spline(db)) {
            (Some(ca), Some(cb)) => ca && cb,
            (Some(c), None) => c && ok_other(db),
            (None, Some(c)) => c && ok_other(da),
            (None, None) => false,
        };
        if !valid {
            return Err(Error::Unsupported(
                "curvature continuity joins a spline (clamped knots) with a line, arc, elliptical arc or spline",
            ));
        }
        let classes = self.point_classes();
        let (ea, eb) = (
            da.ends().expect("open curve"),
            db.ends().expect("open curve"),
        );
        if !ea
            .iter()
            .any(|x| eb.iter().any(|y| classes[*x] == classes[*y]))
        {
            return Err(Error::Unsupported("smooth curves must share an end point"));
        }
        Ok(())
    }

    fn spline_t_param(&mut self, basis: &SplineBasis, ctrl: &[usize], t: f64) -> usize {
        let (lo, hi) = basis.domain();
        let mut len = 0.0;
        for w in ctrl.windows(2) {
            len += self.xy(w[1]).sub(self.xy(w[0])).norm();
        }
        let w = (0.1 * len / (hi - lo)).powi(2).max(1e-6);
        self.new_param(t, ParamKind::SplineT { lo, hi }, w)
    }

    /// Parameter minimizing `cost(point, derivative)` over a dense sampling,
    /// refined between the samples next to the best one.
    fn spline_param(
        &self,
        basis: &SplineBasis,
        ctrl: &[usize],
        cost: impl Fn(V2<f64>, V2<f64>) -> f64,
    ) -> f64 {
        let c: Vec<V2<f64>> = ctrl.iter().map(|&p| self.xy(p)).collect();
        let (lo, hi) = basis.domain();
        let f = |t: f64| {
            let e = basis.eval(&c, t, 1);
            cost(e.p, e.d1)
        };
        let n = 32 * ctrl.len();
        let mut best = (f64::INFINITY, lo);
        for i in 0..=n {
            let t = lo + (hi - lo) * i as f64 / n as f64;
            let v = f(t);
            if v < best.0 {
                best = (v, t);
            }
        }
        // The sampling alone leaves the parameter up to half a step off:
        // the solve then shares the gap between the parameter and the
        // point, and a point already on the curve slides along it (1.3 µm
        // on a spline of 105 control points, mitcad#396). A golden-section
        // search between the neighbouring samples finds the minimum.
        let step = (hi - lo) / n as f64;
        golden_min(
            &f,
            best,
            ((best.1 - step).max(lo), (best.1 + step).min(hi)),
            4.0 * f64::EPSILON * (hi - lo).abs().max(1.0),
        )
    }

    /// A tangent between an ellipse (or elliptical arc) and a circle or arc
    /// (mitcad#3235): the contact parameter on the ellipse, started where
    /// the two curves come nearest to touching. Where a point on both curves
    /// gives the contact (a shared end, a point on curve), the tangent holds
    /// there instead and leaves the parameter unused (prepare.rs).
    fn setup_ellipse_round(
        &mut self,
        rec: &mut ConstraintRec,
        oval: &EntityData,
        round: EntityId,
    ) -> Result<(), Error> {
        let (EntityData::Ellipse { c, a, b } | EntityData::EllipticalArc { c, a, b, .. }) = *oval
        else {
            unreachable!("an ellipse or an elliptical arc");
        };
        let (centre, r) = self.round(round)?;
        let t = self.ellipse_contact(c, a, b, self.xy(centre), r);
        let w = self.ellipse_param_weight(c, a);
        rec.params.push(self.new_param(t, ParamKind::Angle, w));
        Ok(())
    }

    /// The parameter where the ellipse (centre `c`, major axis end `a`,
    /// minor radius `b`) comes nearest to touching the circle about
    /// `centre` with radius `r`: least `(|E - centre| - r)^2 + (r cos)^2`,
    /// `cos` that of the angle between the radius to `E` and the ellipse's
    /// tangent there; sampled, then refined between the neighbouring
    /// samples.
    fn ellipse_contact(&self, c: usize, a: usize, b: usize, centre: V2<f64>, r: f64) -> f64 {
        let cv = self.xy(c);
        let av = self.xy(a).sub(cv);
        let bv = av.perp().mulf(self.params[b] / av.norm());
        let f = |t: f64| {
            let p = cv.add(av.mulf(t.cos())).add(bv.mulf(t.sin()));
            let d1 = av.mulf(-t.sin()).add(bv.mulf(t.cos()));
            let radial = p.sub(centre);
            let dist = radial.norm() - r;
            let s = radial.unit().dot(d1.unit()) * r;
            dist * dist + s * s
        };
        const N: usize = 720;
        let step = 2.0 * PI / N as f64;
        let mut best = (f64::INFINITY, 0.0);
        for i in 0..N {
            let t = -PI + step * i as f64;
            let v = f(t);
            if v < best.0 {
                best = (v, t);
            }
        }
        let t = golden_min(&f, best, (best.1 - step, best.1 + step), 1e-12);
        wrap_angle(t)
    }

    // A line touching a full ellipse (mitcad#4623).
    /// A tangent between a line and a full ellipse: the contact parameter
    /// on the ellipse, started at the nearer of the two points where the
    /// ellipse runs along the line (`ellipse_line_contact`), so
    /// that the line keeps the side it is on and the solve then holds that
    /// contact as the sketch changes. Where a point on both curves gives the
    /// contact (an end of the line held on the ellipse by a coincident), the
    /// tangent holds there instead and leaves the parameter unused
    /// (prepare.rs).
    fn setup_ellipse_line(
        &mut self,
        rec: &mut ConstraintRec,
        oval: &EntityData,
        line: &EntityData,
    ) -> Result<(), Error> {
        let (EntityData::Ellipse { c, a, b }, EntityData::Line { p1, p2 }) = (oval, line) else {
            unreachable!("a full ellipse and a line");
        };
        let (c, a, b) = (*c, *a, *b);
        let t = self.ellipse_line_contact(c, a, b, self.xy(*p1), self.xy(*p2));
        let w = self.ellipse_param_weight(c, a);
        rec.params.push(self.new_param(t, ParamKind::Angle, w));
        Ok(())
    }

    /// The parameter where the ellipse (centre `c`, major axis end `a`,
    /// minor radius `b`) runs along the line `p q` and is nearer to it:
    /// `E'(t) = -A sin t + B cos t` is along `u = q - p` where
    /// `tan t = (B x u) / (A x u)`, at `t` and `t + pi`, the two sides of
    /// the ellipse; of those the one nearer to the segment `p q`.
    fn ellipse_line_contact(&self, c: usize, a: usize, b: usize, p: V2<f64>, q: V2<f64>) -> f64 {
        let cv = self.xy(c);
        let av = self.xy(a).sub(cv);
        let bv = av.perp().mulf(self.params[b] / av.norm());
        let u = q.sub(p);
        let t0 = bv.cross(u).atan2(av.cross(u));
        let at = |t: f64| cv.add(av.mulf(t.cos())).add(bv.mulf(t.sin()));
        let len2 = u.dot(u);
        let gap = |t: f64| {
            let e = at(t);
            let s = if len2 > 0.0 {
                (e.sub(p).dot(u) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            e.sub(p.add(u.mulf(s))).norm()
        };
        let t1 = wrap_angle(t0 + PI);
        if gap(t1) < gap(t0) { t1 } else { t0 }
    }

    pub(crate) fn measure_rec(&self, rec: &ConstraintRec) -> Option<f64> {
        use Constraint::*;
        let pt = |p: PointId| self.xy(p.index());
        let line = |e: EntityId| self.line(e).ok();
        Some(match rec.def {
            Distance { a, b, .. } => pt(b).sub(pt(a)).norm(),
            Length { line: l, .. } => {
                let (a, b) = line(l)?;
                self.xy(b).sub(self.xy(a)).norm()
            }
            PointLineDistance { point, line: l, .. } => {
                let (a, b) = line(l)?;
                rec.side * self.signed_dist(pt(point), a, b)
            }
            LineDistance { a, b, .. } => {
                let (a1, a2) = line(a)?;
                let (b1, b2) = line(b)?;
                let mid = self.xy(b1).add(self.xy(b2)).mulf(0.5);
                rec.side * self.signed_dist(mid, a1, a2)
            }
            TangentDistance {
                circle,
                line: l,
                far,
                inside,
                ..
            } => {
                let (a, b) = line(l)?;
                let (c, radius) = self.round(circle).ok()?;
                let centre = rec.side * self.signed_dist(self.xy(c), a, b);
                // To the far side (mitcad#2451); inside, the depth of the
                // cap across the line (mitcad#3901).
                if inside {
                    radius - centre
                } else if far {
                    centre + radius
                } else {
                    centre - radius
                }
            }
            RadiusGap { a, b, .. } => rec.side * (self.round(b).ok()?.1 - self.round(a).ok()?.1),
            TangentCircleDistance {
                a,
                b,
                inside,
                far_a,
                far_b,
                ..
            } => {
                let (ca, ra) = self.round(a).ok()?;
                let (cb, rb) = self.round(b).ok()?;
                let d = self.xy(cb).sub(self.xy(ca)).norm();
                let side = |far: bool, r: f64| if far { r } else { -r };
                if inside {
                    rec.side * (ra - rb) - d
                } else {
                    d + side(far_a, ra) + side(far_b, rb)
                }
            }
            TangentPointDistance {
                circle,
                point,
                inside,
                far,
                ..
            } => {
                let (c, r) = self.round(circle).ok()?;
                let d = pt(point).sub(self.xy(c)).norm();
                if far {
                    d + r
                } else if inside {
                    r - d
                } else {
                    d - r
                }
            }
            HorizontalDistance { a, b, .. } => rec.side * (pt(b).x - pt(a).x),
            VerticalDistance { a, b, .. } => rec.side * (pt(b).y - pt(a).y),
            Angle { a, b, .. } => {
                let (a1, a2) = line(a)?;
                let (b1, b2) = line(b)?;
                let da = self.xy(a2).sub(self.xy(a1));
                let db = self.xy(b2).sub(self.xy(b1)).mulf(rec.flip);
                rec.side * da.cross(db).atan2(da.dot(db))
            }
            Radius { entity, .. } => self.round(entity).ok()?.1,
            Diameter { entity, .. } => 2.0 * self.round(entity).ok()?.1,
            ArcLength { arc, .. } => match *self.ent(arc).ok()? {
                EntityData::Arc { c, s, e } => {
                    let (vs, ve) = (self.xy(s).sub(self.xy(c)), self.xy(e).sub(self.xy(c)));
                    let mut sweep = vs.cross(ve).atan2(vs.dot(ve));
                    if sweep <= 0.0 {
                        sweep += 2.0 * PI;
                    }
                    vs.norm() * sweep
                }
                _ => return None,
            },
            ArcSweep { arc, .. } => match *self.ent(arc).ok()? {
                EntityData::Arc { c, s, e } => {
                    let (vs, ve) = (self.xy(s).sub(self.xy(c)), self.xy(e).sub(self.xy(c)));
                    let sweep = vs.cross(ve).atan2(vs.dot(ve));
                    if sweep <= 0.0 {
                        sweep + 2.0 * PI
                    } else {
                        sweep
                    }
                }
                _ => return None,
            },
            MajorRadius { ellipse, .. } => match *self.ent(ellipse).ok()? {
                EntityData::Ellipse { c, a, .. } | EntityData::EllipticalArc { c, a, .. } => {
                    self.xy(a).sub(self.xy(c)).norm()
                }
                _ => return None,
            },
            MinorRadius { ellipse, .. } => match *self.ent(ellipse).ok()? {
                EntityData::Ellipse { b, .. } | EntityData::EllipticalArc { b, .. } => {
                    self.params[b]
                }
                _ => return None,
            },
            Spacing { a, b, mode, .. } => rec.side * self.interval(a, b, mode)?,
            // Tangent handles of fitted splines (mitcad#3619).
            HandleLength { handle, .. } => self.handle_vector(handle).ok()?.norm(),
            HandleAngle { handle, to, .. } => {
                let a = self.handle_vector(handle).ok()?;
                let b = self.direction_of(to).ok()?.mulf(rec.flip);
                rec.side * a.cross(b).atan2(a.dot(b))
            }
            _ => return None,
        })
    }

    // Tangent handles of fitted splines (mitcad#3619).
    /// Checks that a handle is one the spline has, with a free tangent.
    fn check_handle(&self, h: Handle) -> Result<(), Error> {
        match self.ent(h.spline)? {
            EntityData::Fitted { .. } => {}
            _ => {
                return Err(Error::WrongEntityKind {
                    entity: h.spline,
                    expected: "a fitted spline",
                });
            }
        }
        self.handle_arrow(h).map(|_| ()).ok_or(Error::InvalidValue(
            "a handle of a fit point whose tangent is free, on a side the spline has",
        ))
    }

    /// A handle's vector from its fit point to its tip, where it is now.
    fn handle_vector(&self, h: Handle) -> Result<V2<f64>, Error> {
        self.check_handle(h)?;
        let (d, k) = self.handle_arrow(h).expect("checked");
        Ok(V2::new(self.params[d[0]], self.params[d[1]]).mulf(k))
    }

    /// The direction a handle relation refers to, where it is now: a
    /// line's (start to end) or a handle's.
    fn direction_of(&self, to: HandleDir) -> Result<V2<f64>, Error> {
        match to {
            HandleDir::Line(e) => {
                let (a, b) = self.line(e)?;
                Ok(self.xy(b).sub(self.xy(a)))
            }
            HandleDir::Handle(h) => self.handle_vector(h),
        }
    }
}
