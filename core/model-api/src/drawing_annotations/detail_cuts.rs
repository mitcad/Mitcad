// SPDX-License-Identifier: MIT
//! Edges a detail view's circle cuts (mitcad#4411, GitHub #1522): a pick
//! of an edge on a detail is the piece of it the view draws, and where the
//! circle cuts a drawn edge is a point of its own.
//!
//! - An edge picked whole is cut to the circle by the rule the view draws
//!   its lines with ([`clip::ranges_inside_circle`], as
//!   [`clip::inside_circle`]): a straight edge to its chord inside the
//!   circle, an arc to its piece inside (the one nearest its middle where
//!   the circle cuts it twice), a free-form edge's chord as a straight
//!   edge's. A dimension's extension line then starts at the end the view
//!   draws, not at one far outside the circle. A whole circle stays whole
//!   (its centre and size are what it gives). A straight edge, an arc or a
//!   circle with no piece inside is no pick there.
//! - Where the circle cuts a straight edge, an arc or a circle is a point
//!   of the edge, kept as the edge's pick with the point `detail_start`
//!   (where it first enters the circle from its start) or `detail_end`
//!   (where it last leaves it before its end), found again on every draw
//!   from the edge and the circle, so that it follows both.
//!
//! A section's cut comes first (`seen_edge`), so a detail of a section
//! cuts what lies behind its plane.

use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model_drawing::annotate;
use mitcad_model_drawing::{P2, ViewSpec, clip};
use std::f64::consts::TAU;

/// A curve by a parameter 0 to 1 along it in 3D: a straight edge (or a
/// free-form edge's chord) from its start to its end, an arc
/// counter-clockwise about its normal from its start to its end.
struct Along {
    curve: CurveGeometry,
    /// A circle's or an arc's centre, its unit axes in its plane (from the
    /// centre to its start, and a quarter turn on) and its sweep.
    arc: Option<(Vec3, Vec3, Vec3, f64)>,
}

impl Along {
    fn of(curve: &CurveGeometry) -> Self {
        let arc = match curve {
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => {
                let n = mitcad_vec3::unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
                let u =
                    mitcad_vec3::unit(mitcad_vec3::sub(*start, *center)).unwrap_or([1.0, 0.0, 0.0]);
                let v = mitcad_vec3::cross(n, u);
                let sweep = annotate::arc_sweep(*center, n, *radius, *start, *end);
                Some((*center, u, v, sweep))
            }
            _ => None,
        };
        Self {
            curve: curve.clone(),
            arc,
        }
    }

    fn straight(&self) -> bool {
        self.arc.is_none()
    }

    /// A whole circle.
    fn whole(&self) -> bool {
        self.arc.is_some_and(|(.., sweep)| sweep >= TAU - 1e-9)
    }

    fn at(&self, t: f64) -> Vec3 {
        match (&self.curve, self.arc) {
            (CurveGeometry::Circle { radius, .. }, Some((center, u, v, sweep))) => {
                let (s, c) = (sweep * t).sin_cos();
                mitcad_vec3::add(
                    center,
                    mitcad_vec3::add(
                        mitcad_vec3::scale(u, c * *radius),
                        mitcad_vec3::scale(v, s * *radius),
                    ),
                )
            }
            (
                CurveGeometry::Line { start, end }
                | CurveGeometry::Circle { start, end, .. }
                | CurveGeometry::Other { start, end, .. },
                _,
            ) => mitcad_vec3::add_scaled(*start, mitcad_vec3::sub(*end, *start), t),
        }
    }

    /// The piece from `t0` to `t1` of it, as the same kind of curve.
    fn piece(&self, t0: f64, t1: f64) -> CurveGeometry {
        let (start, end) = (self.at(t0), self.at(t1));
        match &self.curve {
            CurveGeometry::Line { .. } => CurveGeometry::Line { start, end },
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                ..
            } => CurveGeometry::Circle {
                center: *center,
                normal: *normal,
                radius: *radius,
                start,
                end,
            },
            CurveGeometry::Other { kind, .. } => CurveGeometry::Other {
                kind: kind.clone(),
                start,
                end,
            },
        }
    }

    /// The ranges of it a detail's circle (view mm) keeps, as the view
    /// draws them.
    fn inside(&self, spec: &ViewSpec, center: P2, radius: f64) -> Vec<(f64, f64)> {
        // An arc whose projection lies wholly inside or wholly outside the
        // circle (its true radius is the farthest its points lie from its
        // centre in any view): no point is tried.
        if let (CurveGeometry::Circle { radius: r, .. }, Some((c, ..))) = (&self.curve, self.arc) {
            let p = spec.project(c);
            let d = (p[0] - center[0]).hypot(p[1] - center[1]);
            if d + r <= radius {
                return vec![(0.0, 1.0)];
            }
            if d - r > radius {
                return Vec::new();
            }
        }
        clip::ranges_inside_circle(
            &|t| spec.project(self.at(t)),
            self.straight(),
            center,
            radius,
        )
    }
}

/// An edge picked whole on a detail view whose circle (view mm) is
/// `circle`: the piece of it the view draws.
pub(super) fn edge_in_circle(
    spec: &ViewSpec,
    curve: &CurveGeometry,
    (center, radius): (P2, f64),
) -> Result<CurveGeometry, String> {
    let along = Along::of(curve);
    let ranges = along.inside(spec, center, radius);
    let free_form = matches!(curve, CurveGeometry::Other { .. });
    if ranges.is_empty() {
        // A free-form edge's chord may miss a circle its curve reaches:
        // kept as it was.
        if free_form {
            return Ok(curve.clone());
        }
        return Err("the edge lies outside the detail's circle".to_owned());
    }
    if along.whole() {
        return Ok(curve.clone());
    }
    let off = |(s, e): (f64, f64)| {
        if s <= 0.5 && 0.5 <= e {
            0.0
        } else {
            (s - 0.5).abs().min((e - 0.5).abs())
        }
    };
    let (t0, t1) = ranges
        .iter()
        .copied()
        .min_by(|a, b| off(*a).total_cmp(&off(*b)))
        .unwrap_or((0.0, 1.0));
    if t0 <= 0.0 && t1 >= 1.0 {
        return Ok(curve.clone());
    }
    Ok(along.piece(t0, t1))
}

/// Where a detail's circle (view mm) cuts an edge (mitcad#4411), the
/// model point: where it first enters the circle from its start
/// (`entering`), else where it last leaves it before its end. Where the
/// circle does not cut it on that side because that end lies inside (a
/// circle grown past it), that end, so that a dimension to it is not
/// broken; `strict` (the points a click is offered) refuses it instead.
/// An edge with no piece inside the circle is refused either way.
pub(super) fn circle_cut_point(
    spec: &ViewSpec,
    curve: &CurveGeometry,
    (center, radius): (P2, f64),
    entering: bool,
    strict: bool,
) -> Result<Vec3, String> {
    if matches!(curve, CurveGeometry::Other { .. }) {
        return Err(
            "only a straight edge, an arc or a circle is cut where the detail's circle crosses it"
                .to_owned(),
        );
    }
    let along = Along::of(curve);
    let ranges = along.inside(spec, center, radius);
    if ranges.is_empty() {
        return Err("the edge lies outside the detail's circle".to_owned());
    }
    match clip::circle_cut(&ranges, entering) {
        Some(t) => Ok(along.at(t)),
        // That end lies inside the circle.
        None if !strict => Ok(along.at(if entering { 0.0 } else { 1.0 })),
        None if entering => {
            Err("the detail's circle does not cut the edge on its start's side".to_owned())
        }
        None => Err("the detail's circle does not cut the edge on its end's side".to_owned()),
    }
}
