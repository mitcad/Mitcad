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
//! The face may be on a body of another component, linked as an
//! Isoparametric Curve's face is (`links`, mitcad#2554): the body is read in
//! its component and moved, with the points, into the feature's
//! coordinates by the occurrences' placements, so the curve stays on the
//! clicked places of the face when either occurrence moves.
//!
//! The curve is the feature's [`FeatureOutput::curve`], one piece named
//! `F5:curve1`, as an Isoparametric Curve's: a path for the features after
//! it (`{"feature": "F5"}`: a Sweep or Surface Sweep path, a Loft rail, a
//! Pipe), taken by Project and Intersect, drawn by the view and listed in
//! the Browser's Construction folder.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Resolver, Want};
use super::mapping::map_params;
use super::{CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References};
use crate::datum::Vec3;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;

/// The most fit points one curve takes.
pub const MAX_POINTS: usize = 200;

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveOnFaceDef<P = ParamId> {
    /// The face of a body the curve lies on.
    pub face: GeomRef,
    /// The fit points in order, in the coordinates of the face's body (the
    /// feature's component's, or with a link the linked component's): the
    /// curve runs through the face's point nearest to each.
    pub points: Vec<Vec3>,
    /// The face's body when it is another component's (as an Isoparametric
    /// Curve's, mitcad#2554): read in its component and moved, with the
    /// points, into the feature's coordinates by the placements at its
    /// point of the timeline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> CurveOnFaceDef<P> {
    pub const TYPE: &'static str = "curve_on_face";
    pub const BASE_NAME: &'static str = "CurveOnFace";

    map_params! {
        CurveOnFaceDef {
            face: clone,
            points: clone,
            links: clone,
            values: phantom,
        }
    }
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

impl FeatureInfo for CurveOnFaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.face.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_points(&self.points)?;
        self.face.check(ctx, Want::Face)?;
        // Only the face's body is linked.
        let face_body = match &self.face {
            GeomRef::Face { body, .. } => Some(*body),
            _ => None,
        };
        if self.links.keys().any(|body| Some(*body) != face_body) {
            return Err(
                "the curve on a face links a body that is not the one of its face".to_owned(),
            );
        }
        Ok(())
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
        let found = super::renamed::face_for(&mut *ctx, &shape, face)?;
        let curve = ctx
            .kernel
            .curve_on_face(&shape, &found, &points)
            .map_err(|e| format!("curve on face: {e}"))?;
        let uid = ctx.uid;
        Ok(FeatureOutput {
            curve: Some(vec![PathCurve {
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
