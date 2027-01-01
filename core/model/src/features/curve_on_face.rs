// SPDX-License-Identifier: MIT
//! Curve on Face (mitcad#3532, GitHub mitcad/Mitcad#1166): a free curve
//! drawn on one face of a body through fit points picked on it, as a 3D
//! curve that lies on the face all along and follows it when it changes.
//! The points are kept in the coordinates of the face's body, where the
//! view's clicks give them; at each recompute each is taken to the face's
//! point nearest to it and the curve is a smooth spline through them in the
//! face's own surface parameters ([`Kernel::curve_on_face`]), so it never
//! leaves the surface between them. A curve that would cross a hole, a
//! notch or the boundary of a trimmed face between two points is refused,
//! saying so, rather than made off the face.
//!
//! The curve may run over several faces of the body (mitcad#4640, GitHub
//! mitcad/Mitcad#1526): `face` and the further `faces`, joined into one
//! through the edges they share. Each point then belongs to the chosen
//! face nearest to it, and where the next point lies on another face the
//! curve crosses the edge between them smoothly, with the same place,
//! direction and curvature along the faces on both sides, found from the
//! fit ([`Kernel::curve_on_faces`]); the pieces are one curve. A curve on
//! one face leaves `faces` out and reads and writes as before.
//!
//! The face may be on a body of another component, linked as an
//! Isoparametric Curve's face is (`links`, mitcad#2554): the body is read in
//! its component and moved, with the points, into the feature's
//! coordinates by the occurrences' placements, so the curve stays on the
//! clicked places of the face when either occurrence moves.
//!
//! The curve is the feature's [`Extras::curve`], one piece named
//! `F5:curve1`, as an Isoparametric Curve's: a path for the features after
//! it (`{"feature": "F5"}`: a Sweep or Surface Sweep path, a Loft rail, a
//! Pipe), taken by Project and Intersect, drawn by the view and listed in
//! the Browser's Construction folder.
//!
//! Each end may be held (mitcad#4145, GitHub mitcad/Mitcad#1380): free (the
//! fit alone), Coincident (G0) at another curve's end or at a point,
//! Tangent (G1) going on from another curve in its direction, or Curvature
//! (G2) with its curvature too ([`CurveOnFaceEnd`]). What the end meets is
//! read again at each recompute, so the curve follows it; the end's fit
//! point is then replaced by what it meets (and picks the nearer end of a
//! curve when none is named), and [`Kernel::curve_on_face_with_ends`] fits
//! the spline in the face's parameters with the ends' derivatives. A held
//! point off the face or a direction square to it is refused in words.
//!
//! What an end meets may be in another component (mitcad#4183), linked as
//! the face is: an edge's or a vertex's body in `links`, a sketch's, a 3D
//! sketch's, a construction point's or a curve feature's in `datum_links`
//! (a construction point's links). It is read in its component and moved
//! into the feature's coordinates by the placements at its point of the
//! timeline, so the end follows the other component's curve when that
//! changes and when its occurrence moves.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::blend_curve::{CurveEnd, curve_space_end};
use super::curve_runs::CurveRunRef;
use super::geom_ref::PathRef;
use super::geom_ref::{GeomRef, Resolver, Want};
use super::mapping::map_params;
use super::path::CurvePath;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo, FeatureOutput,
    References,
};
use crate::datum::Vec3;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{FaceCurveEnd, FaceCurveHold, Kernel};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::sketch::blend::SpaceEnd;
use crate::sweeps::PathCurve;
use mitcad_vec3::{distance, scale};

/// The most fit points one curve takes.
pub const MAX_POINTS: usize = 200;

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveOnFaceDef<P = ParamId> {
    /// The face of a body the curve lies on.
    pub face: GeomRef,
    /// The further faces the curve runs over (mitcad#4640), after `face`:
    /// faces of the same body, joined with `face` into one through the
    /// edges they share. Left out for a curve on one face, which reads and
    /// writes as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<GeomRef>,
    /// The fit points in order, in the coordinates of the face's body (the
    /// feature's component's, or with a link the linked component's): the
    /// curve runs through the face's point nearest to each.
    pub points: Vec<Vec3>,
    /// The face's body when it is another component's (as an Isoparametric
    /// Curve's, mitcad#2554): read in its component and moved, with the
    /// points, into the feature's coordinates by the placements at its
    /// point of the timeline. Also the body of an edge or a vertex an end
    /// meets in another component (mitcad#4183), read and moved the same
    /// way.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// The sketches, 3D sketches, construction points and curve features
    /// of other components that the ends meet (mitcad#4183, as a
    /// construction point's `datum_links`): their curves and points are
    /// moved into the feature's coordinates.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub datum_links: BTreeMap<FeatureUid, OccurrenceLink>,
    /// What holds the curve's start (mitcad#4145): free when left out.
    #[serde(default, skip_serializing_if = "CurveOnFaceEnd::is_free")]
    pub start: CurveOnFaceEnd,
    /// What holds the curve's end, as `start`.
    #[serde(default, skip_serializing_if = "CurveOnFaceEnd::is_free")]
    pub end: CurveOnFaceEnd,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> CurveOnFaceDef<P> {
    pub const TYPE: &'static str = "curve_on_face";
    pub const BASE_NAME: &'static str = "CurveOnFace";

    map_params! {
        CurveOnFaceDef {
            face: clone,
            faces: clone,
            points: clone,
            links: clone,
            datum_links: clone,
            start: clone,
            end: clone,
            values: phantom,
        }
    }
}

/// How an end of a curve on a face meets another curve or a point
/// (mitcad#4145), in Blend Curve's words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndCondition {
    /// The fit alone, as before mitcad#4145.
    #[default]
    Free,
    /// G0: the end lies at the other curve's end or at the point.
    Coincident,
    /// G1: also in the other curve's direction there.
    Tangent,
    /// G2: also with its curvature there.
    Curvature,
}

/// What holds one end of a curve on a face (mitcad#4145): its condition and
/// what it meets, a curve's end (`curve`, a path as an Offset Curve's
/// source: sketch curves, edges, a curve feature's curve, a 3D sketch's
/// curves; `end` which end of it, in its direction, left out: the one
/// nearer the curve's own end point) or, Coincident only, a point (`point`:
/// a sketch point, a vertex, a construction point, a mount frame). Read
/// again at each recompute, so the curve follows what it meets. `flip`:
/// Tangent and Curvature, the other way along the direction.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveOnFaceEnd {
    #[serde(default)]
    pub condition: EndCondition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<CurvePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<CurveEnd>,
    /// Of a curve feature's curve in several runs apart (mitcad#8128): the
    /// run that `end` is an end of, its ends in the coordinates of the
    /// curve feature's component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<CurveRunRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<GeomRef>,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub flip: bool,
}

/// Which end of the curve on the face, for the messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Start,
    End,
}

impl Which {
    /// One whole message for each end, so that each is translated whole.
    fn said(self, start: &str, end: &str) -> String {
        match self {
            Which::Start => start.to_owned(),
            Which::End => end.to_owned(),
        }
    }

    fn word(self) -> &'static str {
        match self {
            Which::Start => "start",
            Which::End => "end",
        }
    }
}

impl CurveOnFaceEnd {
    /// Nothing holds it: left out of the definition.
    pub fn is_free(&self) -> bool {
        *self == Self::default()
    }

    fn add_references(&self, references: &mut References) {
        if let Some(curve) = &self.curve {
            curve.add_references(references);
        }
        if let Some(point) = &self.point {
            point.add_to(references);
        }
    }

    /// Whether it meets a curve or a point of the sketch, construction
    /// point or curve feature `uid` (mitcad#4183).
    pub(crate) fn meets_datum(&self, uid: FeatureUid) -> bool {
        self.datum() == Some(uid)
    }

    /// The body of the edges or the vertex it meets, which `links` may link
    /// (mitcad#4183).
    fn body(&self) -> Option<BodyUid> {
        match (&self.curve, &self.point) {
            (Some(CurvePath::Path(PathRef::Edges { body, .. })), _) => Some(*body),
            (
                _,
                Some(
                    GeomRef::Vertex { body, .. }
                    | GeomRef::Edge { body, .. }
                    | GeomRef::Face { body, .. },
                ),
            ) => Some(*body),
            _ => None,
        }
    }

    /// The sketch, 3D sketch, construction point, curve feature or part
    /// with the mount frame it meets, which `datum_links` may link
    /// (mitcad#4183, mitcad#6939).
    fn datum(&self) -> Option<FeatureUid> {
        match (&self.curve, &self.point) {
            (Some(curve), _) => curve.linkable_feature(),
            (_, Some(GeomRef::SketchPoint { sketch, .. })) => Some(*sketch),
            (_, Some(GeomRef::Datum(datum))) => Some(*datum),
            (_, Some(GeomRef::Mount { feature, .. })) => Some(*feature),
            _ => None,
        }
    }

    fn check(&self, ctx: &CheckContext<'_>, which: Which) -> Result<(), String> {
        let at = which.word();
        match self.condition {
            EndCondition::Free => {
                if self.curve.is_some()
                    || self.point.is_some()
                    || self.end.is_some()
                    || self.run.is_some()
                    || self.flip
                {
                    return Err(format!(
                        "the curve on the face's {at} is free: it takes no curve, end, point or flip"
                    ));
                }
                return Ok(());
            }
            EndCondition::Coincident => {
                if self.curve.is_some() == self.point.is_some() {
                    return Err(format!(
                        "a coincident {at} of a curve on a face meets one curve's end or one point: \
                         give `curve` or `point`"
                    ));
                }
            }
            EndCondition::Tangent | EndCondition::Curvature => {
                if self.curve.is_none() || self.point.is_some() {
                    return Err(format!(
                        "a tangent or curvature {at} of a curve on a face goes on from a curve: give \
                         `curve`, not a point, which has no direction"
                    ));
                }
            }
        }
        if self.end.is_some() && self.curve.is_none() {
            return Err(format!(
                "the {at} of a curve on a face takes `end` only with a curve"
            ));
        }
        if let Some(run) = &self.run {
            if self.run_feature().is_none() || self.end.is_none() {
                return Err(format!(
                    "the {at} of a curve on a face takes `run` only with a curve feature and `end`"
                ));
            }
            run.check()?;
        }
        if self.flip && self.condition == EndCondition::Coincident {
            return Err(format!(
                "a coincident {at} of a curve on a face has no direction to flip"
            ));
        }
        if let Some(curve) = &self.curve {
            curve
                .check(ctx)
                .map_err(|e| format!("the curve the {at} of the curve on the face meets: {e}"))?;
        }
        if let Some(point) = &self.point {
            point.check(ctx, Want::Point)?;
        }
        Ok(())
    }

    /// The curve feature whose whole curve it meets, which `run` is a run
    /// of (mitcad#8128).
    pub(crate) fn run_feature(&self) -> Option<FeatureUid> {
        match &self.curve {
            Some(CurvePath::Path(PathRef::FeatureCurve(feature))) => Some(*feature),
            _ => None,
        }
    }

    /// The end of the picked run on `chain`, the curve feature's curve in
    /// this feature's coordinates (mitcad#8128): the run's places are moved
    /// there as the curve is.
    fn run_end<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        run: &CurveRunRef,
        chain: &[PathCurve],
        which: Which,
    ) -> Result<(Option<SpaceEnd>, bool), String> {
        let mut run = run.clone();
        let link = self
            .run_feature()
            .and_then(|feature| ctx.datum_links.get(&feature).cloned());
        if let Some(link) = link {
            let (_, transform) = ctx
                .linked(&link)
                .map_err(|e| format!("a linked curve: {e}"))?;
            for point in run.points_mut() {
                *point = transform.apply_point(*point);
            }
        }
        let (piece, at_end) = run
            .end_on(self.end.unwrap_or_default(), chain)
            .ok_or_else(|| {
                which.said(
                    "the part of the curve that the curve's start meets can no longer be \
                     found: pick it again",
                    "the part of the curve that the curve's end meets can no longer be \
                     found: pick it again",
                )
            })?;
        Ok((curve_space_end(piece, at_end), at_end))
    }

    /// The end held as it says, in the feature's coordinates: where it
    /// lies and how the kernel holds it there; none when free. `own`: the
    /// curve's own end point, which picks the nearer end of a curve
    /// without `end`.
    fn resolve<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        which: Which,
        own: Vec3,
    ) -> Result<Option<(Vec3, FaceCurveEnd)>, String> {
        let hold = match self.condition {
            EndCondition::Free => return Ok(None),
            EndCondition::Coincident => FaceCurveHold::Point,
            EndCondition::Tangent => FaceCurveHold::Tangent,
            EndCondition::Curvature => FaceCurveHold::Curvature,
        };
        if let Some(point) = &self.point {
            let at = ctx.point(point).map_err(|e| {
                crate::notice::said(
                    which.said(
                        "the point the curve's start meets has no place now: pick it again",
                        "the point the curve's end meets has no place now: pick it again",
                    ),
                    format!("the point the {} meets: {e}", which.word()),
                )
            })?;
            return Ok(Some((
                at,
                FaceCurveEnd {
                    hold: FaceCurveHold::Point,
                    ..FaceCurveEnd::default()
                },
            )));
        }
        let Some(curve) = &self.curve else {
            return Err(format!(
                "the {} of the curve on the face is held but meets nothing",
                which.word()
            ));
        };
        let chain = end_curve(&mut *ctx, curve).map_err(|e| {
            crate::notice::said(
                which.said(
                    "the curve the curve's start meets has no result now: pick it again",
                    "the curve the curve's end meets has no result now: pick it again",
                ),
                format!("the curve the {} meets: {e}", which.word()),
            )
        })?;
        let (Some(first), Some(last)) = (chain.first(), chain.last()) else {
            return Err(crate::notice::said(
                which.said(
                    "the curve the curve's start meets has no curves now: pick it again",
                    "the curve the curve's end meets has no curves now: pick it again",
                ),
                format!("the curve the {} meets has no pieces", which.word()),
            ));
        };
        let (end, at_end) = if let Some(run) = &self.run {
            self.run_end(ctx, run, &chain, which)?
        } else {
            let ends = [
                curve_space_end(&first.curve, false),
                curve_space_end(&last.curve, true),
            ];
            let at_end = match (self.end, &ends) {
                (Some(end), _) => end == CurveEnd::End,
                (None, [Some(a), Some(b)]) => distance(b.at, own) < distance(a.at, own),
                (None, [None, Some(_)]) => true,
                (None, _) => false,
            };
            (ends[usize::from(at_end)], at_end)
        };
        let Some(end) = end else {
            return Err(crate::notice::said(
                which.said(
                    "the curve the curve's start meets has no end with a direction there: a closed \
                     curve has no end to meet; pick an open curve",
                    "the curve the curve's end meets has no end with a direction there: a closed \
                     curve has no end to meet; pick an open curve",
                ),
                format!(
                    "the curve the {} meets is closed or has no direction at its {}",
                    which.word(),
                    if at_end { "end" } else { "start" }
                ),
            ));
        };
        // The way this curve runs there: on from the other curve at its
        // start, into it at its end (the other's direction outward from
        // its end, taken back).
        let mut tangent = match which {
            Which::Start => end.dir,
            Which::End => scale(end.dir, -1.0),
        };
        if self.flip {
            tangent = scale(tangent, -1.0);
        }
        Ok(Some((
            end.at,
            FaceCurveEnd {
                hold,
                tangent,
                curvature: end.curvature,
            },
        )))
    }
}

/// The curve an end meets, its pieces in order along it, in the feature's
/// coordinates. One of another component (mitcad#4183) by the feature's
/// links: an edge's body read there and moved, as the face's is (the
/// `geom_links`); a sketch's or a 3D sketch's curves, which a path gives in
/// the sketch's component's coordinates, moved by the sketch's link; a
/// curve feature's moved by its link already ([`EvalContext::feature_curve`]
/// reads the `datum_links`).
fn end_curve<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    curve: &CurvePath,
) -> Result<Vec<PathCurve>, String> {
    if let CurvePath::Path(PathRef::Edges {
        body,
        edges,
        openings,
    }) = curve
        && ctx.geom_links.contains_key(body)
    {
        let shape = Resolver::shape(&mut *ctx, *body)?;
        return super::path::resolve_edges_on(ctx, *body, &shape, edges, openings);
    }
    // Only the ends are read: a curve in several runs apart has them too, its
    // first run's start and its last run's end (mitcad#6788), or those of the
    // run picked (mitcad#8128).
    if let CurvePath::Path(PathRef::FeatureCurve(feature)) = curve {
        return Ok(ctx.feature_curve(*feature)?.as_ref().clone());
    }
    curve.resolve_linked(ctx)
}

/// Where a curve on a face's held ends lie (mitcad#4413, GitHub
/// mitcad/Mitcad#1515): its curve's start where its start is held, its end
/// where its end is, in the feature's coordinates; none for a free end. A
/// held end's fit point only picks the target's nearer end, so the panel
/// marks the end here, where the model holds it, not at that point. The
/// preview's report gives it as `curve_on_face`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct CurveOnFaceHeld {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<Vec3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<Vec3>,
}

/// [`CurveOnFaceHeld`] of a curve on a face made as `def` says, its curve's
/// pieces in order along it; none when neither end is held or the curve
/// has no length.
pub fn held_ends(def: &CurveOnFaceDef, curve: &[PathCurve]) -> Option<CurveOnFaceHeld> {
    let start = def.start.condition != EndCondition::Free;
    let end = def.end.condition != EndCondition::Free;
    if !start && !end {
        return None;
    }
    let run = super::curve_run(curve)?;
    Some(CurveOnFaceHeld {
        start: start.then_some(run.start),
        end: end.then_some(run.end),
    })
}

/// The fit points checked: two to [`MAX_POINTS`], finite, no two next to
/// each other at one place.
pub(crate) fn check_points(points: &[Vec3]) -> Result<(), String> {
    if points.len() < 2 {
        return Err("a curve on a face needs at least two points on the face".to_owned());
    }
    if points.len() > MAX_POINTS {
        return Err(format!(
            "a curve on a face takes at most {MAX_POINTS} points, got {}",
            points.len()
        ));
    }
    if points.iter().flatten().any(|v| !v.is_finite()) {
        return Err("the points of a curve on a face must be finite".to_owned());
    }
    if points
        .windows(2)
        .any(|pair| mitcad_vec3::distance(pair[0], pair[1]) <= 1e-9)
    {
        return Err("two points of the curve on the face, one after the other, are at the same place: pick each \
             point once"
            .to_owned());
    }
    Ok(())
}

/// The further faces of a curve on several faces checked (mitcad#4640):
/// faces of the body of the first face (`body`), none chosen twice. Whether
/// they meet at edges is the kernel's to tell
/// ([`Kernel::curve_on_faces`]). One Replace Component marked may be on
/// another body of the replacement than those it matched (mitcad#7250): the
/// curve stays, and its evaluation says that the face is gone.
pub(crate) fn check_faces(
    body: Option<BodyUid>,
    face: &GeomRef,
    faces: &[GeomRef],
) -> Result<(), String> {
    if faces.is_empty() {
        return Ok(());
    }
    let elsewhere = |f: &GeomRef| {
        !f.is_marked() && !matches!(f, GeomRef::Face { body: b, .. } if Some(*b) == body)
    };
    if !face.is_marked() && faces.iter().any(elsewhere) {
        return Err(
            "the faces of a curve on several faces must all be faces of one body: pick faces of \
             the first face's body"
                .to_owned(),
        );
    }
    let all: Vec<&GeomRef> = std::iter::once(face).chain(faces).collect();
    if all.iter().enumerate().any(|(i, f)| all[..i].contains(f)) {
        return Err(
            "a face of the curve on several faces is chosen twice: pick each face once".to_owned(),
        );
    }
    Ok(())
}

impl FeatureInfo for CurveOnFaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.face.add_to(&mut references);
        for face in &self.faces {
            face.add_to(&mut references);
        }
        self.start.add_references(&mut references);
        self.end.add_references(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_points(&self.points)?;
        self.face.check(ctx, Want::Face)?;
        for face in &self.faces {
            face.check(ctx, Want::Face)?;
        }
        self.start.check(ctx, Which::Start)?;
        self.end.check(ctx, Which::End)?;
        // Only the faces' body is linked (a marked one's too, mitcad#7250),
        // and the body of an edge or a vertex an end meets (mitcad#4183).
        let face_body = match &self.face {
            GeomRef::Face { body, .. } => Some(*body),
            _ => None,
        };
        // Several faces (mitcad#4640): of the face's body, each once.
        check_faces(face_body, &self.face, &self.faces)?;
        let ends = [&self.start, &self.end];
        let of_faces = |body: &BodyUid| {
            Some(*body) == face_body
                || self
                    .faces
                    .iter()
                    .any(|f| matches!(f, GeomRef::Face { body: b, .. } if b == body))
        };
        if self
            .links
            .keys()
            .any(|body| !of_faces(body) && ends.iter().all(|end| end.body() != Some(*body)))
        {
            return Err(
                "the curve on a face links a body that is not the one of its face or of an edge \
                 or a vertex its ends meet"
                    .to_owned(),
            );
        }
        // And the sketches, construction points and curve features the
        // ends meet (mitcad#4183).
        if let Some(datum) = self
            .datum_links
            .keys()
            .find(|datum| ends.iter().all(|end| end.datum() != Some(**datum)))
        {
            return Err(format!(
                "the curve on a face links {datum}, which none of its ends meets"
            ));
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

impl<K: Kernel> Evaluate<K> for CurveOnFaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let GeomRef::Face { body, face } = &self.face else {
            return Err("a curve on a face needs a face of a body".to_owned());
        };
        check_points(&self.points)?;
        // A face of another component's body: read there and moved into
        // the feature's coordinates, the points with it.
        ctx.geom_links.clone_from(&self.links);
        // What the ends meet in other components (mitcad#4183): sketches,
        // construction points and curve features by their links.
        ctx.datum_links.clone_from(&self.datum_links);
        let shape = Resolver::shape(&mut *ctx, *body)?;
        let mut points = self.points.clone();
        if let Some(link) = self.links.get(body) {
            let (_, transform) = ctx
                .linked(link)
                .map_err(|e| format!("a linked body: {e}"))?;
            for point in &mut points {
                *point = transform.apply_point(*point);
            }
        }
        let found = super::renamed::face_for(&mut *ctx, (*body, &shape), face)?;
        // The further faces of a curve on several faces (mitcad#4640), of
        // the same body.
        let mut faces = Vec::new();
        if !self.faces.is_empty() {
            faces.push(found.clone());
            for more in &self.faces {
                let GeomRef::Face { face, .. } = more else {
                    return Err("a curve on several faces needs faces of a body".to_owned());
                };
                faces.push(super::renamed::face_for(&mut *ctx, (*body, &shape), face)?);
            }
        }
        // Held ends (mitcad#4145): each at what it meets, the curve's own
        // end point picking the nearer end of a curve.
        let last = points.len() - 1;
        let start = self.start.resolve(&mut *ctx, Which::Start, points[0])?;
        let end = self.end.resolve(&mut *ctx, Which::End, points[last])?;
        let free = start.is_none() && end.is_none();
        let mut ends = [FaceCurveEnd::default(); 2];
        if let Some((at, held)) = start {
            points[0] = at;
            ends[0] = held;
        }
        if let Some((at, held)) = end {
            points[last] = at;
            ends[1] = held;
        }
        let curve = if !faces.is_empty() {
            ctx.kernel.curve_on_faces(&shape, &faces, &points, &ends)
        } else if free {
            ctx.kernel.curve_on_face(&shape, &found, &points)
        } else {
            ctx.kernel
                .curve_on_face_with_ends(&shape, &found, &points, &ends)
        }
        .map_err(|e| format!("curve on face: {e}"))?;
        let uid = ctx.uid;
        Ok(FeatureOutput {
            extras: Extras::of_curve(vec![PathCurve {
                name: format!("{uid}:curve1"),
                curve,
            }]),
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_checked() {
        assert!(check_points(&[[0.0; 3], [1.0, 0.0, 0.0]]).is_ok());
        assert!(
            check_points(&[[0.0; 3]])
                .unwrap_err()
                .contains("at least two")
        );
        assert!(
            check_points(&[[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0]])
                .unwrap_err()
                .contains("same place")
        );
        assert!(
            check_points(&[[0.0; 3], [f64::NAN, 0.0, 0.0]])
                .unwrap_err()
                .contains("finite")
        );
        let many: Vec<Vec3> = (0..=MAX_POINTS).map(|i| [i as f64, 0.0, 0.0]).collect();
        assert!(check_points(&many).unwrap_err().contains("at most"));
    }
}
