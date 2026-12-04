// SPDX-License-Identifier: MIT
//! Blend Curve (mitcad#3116, GitHub mitcad/Mitcad#1078): a 3D curve that
//! joins an end of one sketch curve to an end of another, Tangent (G1) or
//! Curvature (G2) continuous at each end, each end with its own choice.
//! The two curves may be in different sketches, planar or 3D, and skew in
//! space. The curve is made again from the sketches on each recompute, so
//! it follows a source curve that moves.
//!
//! The construction is the Sketch tab's Blend Curve's (`sketch::blend`,
//! mitcad#2107) in space: one Bézier span, of degree 3 when both ends are
//! Tangent, else of degree 5, its legs a fraction of the distance between
//! the ends ([`blend_control_space`]). An end of a planar sketch's curve
//! is found as the sketch's blend finds it ([`curve_end`]) and taken into
//! space by the sketch's frame; an end of a 3D sketch's curve from the
//! curve's derivatives at its end ([`space_end`]).
//!
//! The curve is the feature's [`FeatureOutput::curve`], one piece
//! `F5:curve1`, as a Helix Curve's is: a path for the features after it
//! (`{"feature": "F5"}`), a loft rail, and taken by Project and Intersect.
//!
//! An end may also be an end of a model edge (mitcad#3118, GitHub
//! mitcad/Mitcad#1087): a straight or curved edge of a solid or a surface
//! body, by its topological name, in a placed component too (`links`, as an
//! Isoparametric Curve's face). Its point, direction and curvature come
//! from the edge's curve at that end ([`space_end`]) each time the body is
//! recomputed, so the blend stays on the edge's end and tangent to it when
//! a dimension of the body changes.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Resolver, Want};
use super::{
    CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput, References,
};
use crate::datum::Vec3;
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::sketch::blend::{Continuity, SpaceEnd, blend_control_space, curve_end};
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, TopoName};
use mitcad_vec3::{add, distance, dot, scale, sub, unit};

/// Which end of a curve a blend starts from, in the curve's own direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveEnd {
    Start,
    #[default]
    End,
}

/// One end of the blend: a sketch curve or a model edge, which of its
/// ends, and the continuity there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlendEndRef {
    /// One curve of a sketch or a 3D sketch: `{"sketch": "F1", "curve":
    /// "c3"}`; or one edge of a body (mitcad#3118): `{"body": "F2.b0",
    /// "edge": "E{…|…}"}`.
    pub curve: GeomRef,
    /// Its start or its end (the default).
    #[serde(default)]
    pub end: CurveEnd,
    /// Tangent (G1, the default) or Curvature (G2).
    #[serde(default)]
    pub continuity: Continuity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlendCurveDef<P = ParamId> {
    /// Where the blend starts.
    pub first: BlendEndRef,
    /// Where it ends.
    pub second: BlendEndRef,
    /// The bodies of edge ends that are another component's (mitcad#3118,
    /// as an Isoparametric Curve's `links`): read in their component and
    /// moved into the feature's coordinates by the placements at its point
    /// of the timeline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> BlendCurveDef<P> {
    pub const TYPE: &'static str = "blend_curve";
    pub const BASE_NAME: &'static str = "BlendCurve";

    // Written by hand: it has no values.
    pub fn map_params<Q, E>(
        &self,
        _f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<BlendCurveDef<Q>, E> {
        Ok(BlendCurveDef {
            first: self.first.clone(),
            second: self.second.clone(),
            links: self.links.clone(),
            values: PhantomData,
        })
    }
}

/// Which of the two ends, for the messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    First,
    Second,
}

impl Which {
    /// One whole message for each end, so that each is translated whole.
    fn said(self, first: &str, second: &str) -> String {
        match self {
            Which::First => first.to_owned(),
            Which::Second => second.to_owned(),
        }
    }
}

/// What an end's reference picks: one curve of a sketch, or one edge of a
/// body (mitcad#3118).
enum Source<'a> {
    Sketch(FeatureUid, EntityUid),
    Edge(BodyUid, &'a EdgeName),
}

/// Another reference than one sketch curve or one edge, refused.
const NOT_AN_END: &str = "a blend curve joins ends of sketch curves or model edges: pick one \
                          curve of a sketch or a 3D sketch, or one edge of a body";

/// The sketch and the curve, or the body and the edge, of an end's
/// reference.
fn source(curve: &GeomRef) -> Result<Source<'_>, String> {
    match curve {
        GeomRef::SketchCurves { sketch, curves } if curves.len() == 1 => {
            Ok(Source::Sketch(*sketch, curves[0]))
        }
        GeomRef::Edge { body, edge } => Ok(Source::Edge(*body, edge)),
        other => Err(crate::notice::said(
            NOT_AN_END,
            format!("{other} is not one curve of a sketch or one edge of a body"),
        )),
    }
}

/// The agents' text of a failure that a blend's own message wraps.
fn agents(error: &str) -> String {
    crate::notice::FeatureError::from_text(error)
        .agent_text()
        .to_owned()
}

/// The edge of an end is not on its body (mitcad#3118).
fn edge_gone(which: Which, detail: String) -> String {
    crate::notice::said(
        which.said(
            "the edge of the blend's first end is no longer on its body: pick the end again",
            "the edge of the blend's second end is no longer on its body: pick the end again",
        ),
        detail,
    )
}

/// The curve of an end is not in its sketch.
fn gone(which: Which, detail: String) -> String {
    crate::notice::said(
        which.said(
            "the curve of the blend's first end is no longer in its sketch: pick the end again",
            "the curve of the blend's second end is no longer in its sketch: pick the end again",
        ),
        detail,
    )
}

impl BlendEndRef {
    /// A curve of a sketch or a 3D sketch before the blend. Whether the
    /// sketch still has the curve is left to the evaluation: a curve
    /// deleted from its sketch fails the blend with a message on it
    /// instead of refusing the sketch's edit.
    /// An edge of a body made before the blend (mitcad#3118); whether the
    /// body still has the edge is the evaluation's, as for a sketch curve.
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        let sketch = match source(&self.curve)? {
            Source::Sketch(sketch, _) => sketch,
            Source::Edge(..) => return self.curve.check(ctx, Want::EdgeOrFace),
        };
        let entry = ctx.feature(sketch)?;
        match &entry.def {
            FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_) => Ok(()),
            _ => Err(crate::notice::said(
                NOT_AN_END,
                format!("{} ({sketch}) is not a sketch", entry.name),
            )),
        }
    }

    /// The end in the feature's coordinates.
    fn resolve(&self, r: &mut impl Resolver, which: Which) -> Result<SpaceEnd, String> {
        let at_end = self.end == CurveEnd::End;
        let (sketch, curve) = match source(&self.curve)? {
            Source::Sketch(sketch, curve) => (sketch, curve),
            Source::Edge(body, edge) => return edge_end(r, body, edge, at_end, which),
        };
        let name = r.name(sketch);
        let named = format!("curve {} of {name} ({sketch})", curve.curve_name());
        // A 3D sketch's curve (mitcad#1550).
        if let Some(found) = r.spatial_entity(sketch, crate::sketch::Ref::Curve(curve)) {
            let geometry = found.map_err(|e| gone(which, e))?;
            return space_end(&geometry, at_end).map_err(|kind| kind.said(&named));
        }
        let output = r.sketch(sketch).map_err(|e| {
            crate::notice::said(
                which.said(
                    "the sketch of the blend's first end has no result: it was suppressed, \
                     removed or failed",
                    "the sketch of the blend's second end has no result: it was suppressed, \
                     removed or failed",
                ),
                e,
            )
        })?;
        let geometry = output.solved.curves.get(&curve).ok_or_else(|| {
            gone(
                which,
                format!("{name} ({sketch}) has no curve {}", curve.curve_name()),
            )
        })?;
        if geometry.ends().is_none() {
            return Err(EndFault::Closed.said(&named));
        }
        let end = curve_end(geometry, at_end).ok_or_else(|| EndFault::NoDirection.said(&named))?;
        let frame = output.frame;
        Ok(SpaceEnd::of_planar(&end, frame.x_axis, frame.y_axis, |p| {
            frame.point(p)
        }))
    }
}

/// An end of a model edge (mitcad#3118) in the feature's coordinates: the
/// body as the feature reads it (another component's moved by its link),
/// the edge found by its topological name (a renamed one followed, as
/// other edge references are), its point, direction outward and curvature
/// vector from the edge's curve at that end ([`space_end`]).
fn edge_end<R: Resolver>(
    r: &mut R,
    body: BodyUid,
    edge: &EdgeName,
    at_end: bool,
    which: Which,
) -> Result<SpaceEnd, String> {
    let shape = r.shape(body).map_err(|e| {
        crate::notice::said(
            which.said(
                "the body of the blend's first end has no result: it was suppressed, removed \
                 or failed",
                "the body of the blend's second end has no result: it was suppressed, removed \
                 or failed",
            ),
            agents(&e),
        )
    })?;
    let named = format!("{edge} of {body}");
    let found = super::renamed::edge_for(r, &shape, edge)
        .map_err(|e| edge_gone(which, format!("{named}: {}", agents(&e))))?;
    match r.kernel().count_edges(&shape, &found) {
        0 => return Err(edge_gone(which, format!("{edge} is not on {body}"))),
        1 => {}
        _ => {
            return Err(crate::notice::said(
                which.said(
                    "the edge of the blend's first end is now several edges: pick the end again",
                    "the edge of the blend's second end is now several edges: pick the end again",
                ),
                format!("{edge} names several edges on {body}"),
            ));
        }
    }
    let curves = r
        .kernel()
        .curves_of(&shape, &TopoName::Edge(found))
        .map_err(|e| edge_gone(which, format!("{named}: {e}")))?;
    let [curve] = curves.as_slice() else {
        return Err(edge_gone(
            which,
            format!("{named} gives {} curves", curves.len()),
        ));
    };
    // A closed edge (a whole circle, a closed spline) has no end.
    if let Some((start, end)) = mitcad_model_base::curves::curve_ends(curve)
        && distance(start, end) <= MEET
    {
        return Err(EndFault::Closed.said(&named));
    }
    space_end(curve, at_end).map_err(|kind| kind.said(&named))
}

/// Why a curve gives no end to blend from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndFault {
    Closed,
    NoDirection,
}

impl EndFault {
    fn said(self, named: &str) -> String {
        match self {
            // The Sketch tab's Blend Curve's words (mitcad#2107).
            EndFault::Closed => crate::notice::said(
                "a closed curve has no end to blend from: pick an open curve",
                format!("{named} is closed and has no end"),
            ),
            EndFault::NoDirection => crate::notice::said(
                "the curve has no direction at its end to blend from",
                format!("{named} has no direction at its end"),
            ),
        }
    }
}

/// The ends of a 3D curve's parameter range; None for a closed curve or a
/// point.
fn domain(curve: &Curve3) -> Option<(f64, f64)> {
    mitcad_model_base::curves::curve_ends(curve)?;
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { .. } => Some((0.0, 1.0)),
        Curve3::Conic { start, end, .. } | Curve3::Helix { start, end, .. } => Some((*start, *end)),
        Curve3::BSpline {
            degree,
            poles,
            knots,
            ..
        } => {
            let p = *degree as usize;
            (p > 0 && knots.len() == poles.len() + p + 1).then(|| (knots[p], knots[poles.len()]))
        }
    }
}

/// The derivative points of a B-spline in homogeneous coordinates: a
/// B-spline of one degree less on the knots without the first and the
/// last.
fn derived(degree: usize, points: &[[f64; 4]], knots: &[f64]) -> Vec<[f64; 4]> {
    (0..points.len().saturating_sub(1))
        .map(|i| {
            let span = knots[i + degree + 1] - knots[i + 1];
            let f = if span == 0.0 {
                0.0
            } else {
                degree as f64 / span
            };
            std::array::from_fn(|c| f * (points[i + 1][c] - points[i][c]))
        })
        .collect()
}

/// A (rational) B-spline's point and first two derivatives at `t`: the
/// homogeneous curve's derivatives and the quotient rule.
fn bspline_derivatives(
    degree: usize,
    poles: &[Vec3],
    weights: &[f64],
    knots: &[f64],
    t: f64,
) -> Option<[Vec3; 3]> {
    use super::intersection_curve::de_boor;
    let n = poles.len();
    let p = degree;
    if p == 0 || n <= p || knots.len() != n + p + 1 {
        return None;
    }
    let h0: Vec<[f64; 4]> = poles
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let w = weights.get(i).copied().unwrap_or(1.0);
            [q[0] * w, q[1] * w, q[2] * w, w]
        })
        .collect();
    let k1 = &knots[1..knots.len() - 1];
    let h1 = derived(p, &h0, knots);
    let a0 = de_boor(p, &h0, knots, t);
    let a1 = de_boor(p - 1, &h1, k1, t);
    let a2 = if p >= 2 {
        let h2 = derived(p - 1, &h1, k1);
        de_boor(p - 2, &h2, &k1[1..k1.len() - 1], t)
    } else {
        [0.0; 4]
    };
    let w = a0[3];
    if w == 0.0 || !w.is_finite() {
        return None;
    }
    let xyz = |a: [f64; 4]| [a[0], a[1], a[2]];
    let c0 = scale(xyz(a0), 1.0 / w);
    let c1 = scale(sub(xyz(a1), scale(c0, a1[3])), 1.0 / w);
    let c2 = scale(
        sub(sub(xyz(a2), scale(c1, 2.0 * a1[3])), scale(c0, a2[3])),
        1.0 / w,
    );
    Some([c0, c1, c2])
}

/// A 3D curve's point and first two derivatives at parameter `t`.
fn derivatives(curve: &Curve3, t: f64) -> Option<[Vec3; 3]> {
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { start, end } => {
            let d = sub(*end, *start);
            Some([add(*start, scale(d, t)), d, [0.0; 3]])
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            ..
        } => {
            let y_axis = mitcad_vec3::cross(*normal, *x_axis);
            let (sin, cos) = t.sin_cos();
            let at = |a: f64, b: f64| add(scale(*x_axis, a), scale(y_axis, b));
            Some([
                add(*center, at(major * cos, minor * sin)),
                at(-major * sin, minor * cos),
                at(-major * cos, -minor * sin),
            ])
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            ..
        } => {
            let y_axis = mitcad_vec3::cross(*axis, *x_axis);
            let (sin, cos) = t.sin_cos();
            let rise = pitch / std::f64::consts::TAU;
            let round = |a: f64, b: f64| add(scale(*x_axis, a), scale(y_axis, b));
            Some([
                add(
                    add(*center, round(radius * cos, radius * sin)),
                    scale(*axis, rise * t),
                ),
                add(round(-radius * sin, radius * cos), scale(*axis, rise)),
                round(-radius * cos, -radius * sin),
            ])
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => bspline_derivatives(*degree as usize, poles, weights, knots, t),
    }
}

/// The end of a 3D curve at its start (`at_end` false) or end, as
/// [`curve_end`] gives a sketch curve's: its point, the direction outward
/// and the curvature vector (the part of the second derivative across the
/// first, over the speed squared).
fn space_end(curve: &Curve3, at_end: bool) -> Result<SpaceEnd, EndFault> {
    let (lo, hi) = domain(curve).ok_or(EndFault::Closed)?;
    let [at, d1, d2] =
        derivatives(curve, if at_end { hi } else { lo }).ok_or(EndFault::NoDirection)?;
    let dir = unit(d1).ok_or(EndFault::NoDirection)?;
    let across = sub(d2, scale(dir, dot(d2, dir)));
    Ok(SpaceEnd {
        at,
        dir: if at_end { dir } else { scale(dir, -1.0) },
        curvature: scale(across, 1.0 / dot(d1, d1)),
    })
}

/// How close two ends may be and still be apart, in millimetres.
const MEET: f64 = 1e-6;

/// The blend from `a` to `b` as a B-spline (one Bézier span); refused in
/// words when the ends meet.
fn blend(
    a: &SpaceEnd,
    a_continuity: Continuity,
    b: &SpaceEnd,
    b_continuity: Continuity,
) -> Result<Curve3, String> {
    let gap = distance(a.at, b.at);
    if gap.is_nan() || gap <= MEET {
        return Err(crate::notice::said(
            "the ends already meet: Blend Curve joins ends with a gap between them",
            format!("the ends are {gap} mm apart"),
        ));
    }
    let poles = blend_control_space(a, a_continuity, b, b_continuity);
    let degree = poles.len() - 1;
    let knots = (0..2 * poles.len())
        .map(|i| if i < poles.len() { 0.0 } else { 1.0 })
        .collect();
    Ok(Curve3::BSpline {
        degree: degree as u32,
        poles,
        weights: Vec::new(),
        knots,
    })
}

impl FeatureInfo for BlendCurveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.first.curve.add_to(&mut references);
        self.second.curve.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.first.check(ctx)?;
        self.second.check(ctx)?;
        if self.first.curve == self.second.curve && self.first.end == self.second.end {
            return Err(crate::notice::said(
                "both picks are at the same end of the curve: pick near the two ends to join",
                format!("{} is picked twice at the same end", self.first.curve),
            ));
        }
        // Only the bodies of edge ends are linked (mitcad#3118).
        let edge_body = |end: &BlendEndRef| match &end.curve {
            GeomRef::Edge { body, .. } => Some(*body),
            _ => None,
        };
        if let Some(body) = self.links.keys().find(|body| {
            edge_body(&self.first) != Some(**body) && edge_body(&self.second) != Some(**body)
        }) {
            return Err(format!(
                "the blend curve links {body}, which is not the body of one of its edges"
            ));
        }
        Ok(())
    }
}

impl<K: Kernel> Evaluate<K> for BlendCurveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // An edge of another component's body (mitcad#3118): read there and
        // moved into the feature's coordinates.
        ctx.geom_links.clone_from(&self.links);
        let a = self.first.resolve(&mut *ctx, Which::First)?;
        let b = self.second.resolve(&mut *ctx, Which::Second)?;
        let curve = blend(&a, self.first.continuity, &b, self.second.continuity)?;
        Ok(FeatureOutput {
            curve: Some(vec![PathCurve {
                name: format!("{}:curve1", ctx.uid),
                curve,
            }]),
            ..FeatureOutput::default()
        })
    }
}

impl<K: Kernel> crate::Document<K> {
    /// The start and the end of a sketch curve (`{"sketch", "curve"}`, a
    /// planar or a 3D sketch's) or of a model edge (`{"body", "edge"}`,
    /// mitcad#3118) at the timeline marker, in its component's
    /// coordinates, as a Blend Curve takes them (mitcad#3116: the
    /// `sketch_curve_ends` query, which tells the panel the end nearest a
    /// click).
    pub fn sketch_curve_ends(&self, curve: &GeomRef) -> Result<[Vec3; 2], String> {
        let mut resolver = self.resolver();
        let at = |end| BlendEndRef {
            curve: curve.clone(),
            end,
            continuity: Continuity::Tangent,
        };
        let start = at(CurveEnd::Start).resolve(&mut resolver, Which::First)?;
        let end = at(CurveEnd::End).resolve(&mut resolver, Which::First)?;
        Ok([start.at, end.at])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        distance(a, b) < 1e-9
    }

    #[test]
    fn the_ends_of_a_line_have_no_curvature() {
        let line = Curve3::Line {
            start: [0.0, 0.0, 0.0],
            end: [10.0, 0.0, 0.0],
        };
        let end = space_end(&line, true).unwrap();
        assert!(close(end.at, [10.0, 0.0, 0.0]));
        assert!(close(end.dir, [1.0, 0.0, 0.0]));
        assert!(close(end.curvature, [0.0; 3]));
        let start = space_end(&line, false).unwrap();
        assert!(close(start.at, [0.0; 3]));
        assert!(close(start.dir, [-1.0, 0.0, 0.0]), "outward from the start");
    }

    #[test]
    fn an_arcs_curvature_points_to_its_centre_from_either_end() {
        // A quarter of a circle of radius 5 about (1, 2, 3) in a plane
        // normal to X, from its x axis (along Y) a quarter turn round.
        let arc = Curve3::Conic {
            center: [1.0, 2.0, 3.0],
            normal: [1.0, 0.0, 0.0],
            x_axis: [0.0, 1.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
            closed: false,
        };
        let start = space_end(&arc, false).unwrap();
        assert!(close(start.at, [1.0, 7.0, 3.0]), "{start:?}");
        assert!(close(start.dir, [0.0, 0.0, -1.0]), "{start:?}");
        assert!(close(start.curvature, [0.0, -0.2, 0.0]), "{start:?}");
        let end = space_end(&arc, true).unwrap();
        assert!(close(end.at, [1.0, 2.0, 8.0]), "{end:?}");
        assert!(close(end.dir, [0.0, -1.0, 0.0]), "{end:?}");
        assert!(close(end.curvature, [0.0, 0.0, -0.2]), "{end:?}");
    }

    #[test]
    fn a_bspline_arc_has_the_circles_curvature() {
        // A rational quadratic quarter circle of radius 2 in XY.
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let arc = Curve3::BSpline {
            degree: 2,
            poles: vec![[2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]],
            weights: vec![1.0, h, 1.0],
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        let end = space_end(&arc, true).unwrap();
        assert!(close(end.at, [0.0, 2.0, 0.0]), "{end:?}");
        assert!(close(end.dir, [-1.0, 0.0, 0.0]), "{end:?}");
        assert!(close(end.curvature, [0.0, -0.5, 0.0]), "{end:?}");
        let start = space_end(&arc, false).unwrap();
        assert!(close(start.curvature, [-0.5, 0.0, 0.0]), "{start:?}");
    }

    #[test]
    fn closed_curves_and_meeting_ends_are_refused() {
        let circle = Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        assert_eq!(space_end(&circle, true), Err(EndFault::Closed));
        let end = SpaceEnd {
            at: [1.0, 2.0, 3.0],
            dir: [1.0, 0.0, 0.0],
            curvature: [0.0; 3],
        };
        let refused = blend(&end, Continuity::Tangent, &end, Continuity::Curvature).unwrap_err();
        let said = crate::notice::FeatureError::from_text(&refused).message;
        assert_eq!(
            said,
            "the ends already meet: Blend Curve joins ends with a gap between them"
        );
    }
}
