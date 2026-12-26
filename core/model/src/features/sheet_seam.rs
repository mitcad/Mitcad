// SPDX-License-Identifier: MIT
//! Corner Seam and Rip (mitcad#3123): the seam between two walls of an
//! existing sheet that meet (or nearly meet) at a corner, and a rip through
//! a flat face of an existing sheet. Both edit the faces' material charts
//! as Sheet Cut to a plane does, so the sheet stays a sheet and its Flat
//! Pattern shows the seam or the rip (`sheet/folded/seam.rs`,
//! reference/sheet-metal.md "Corner Seam and Rip").

use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::sheet_folded::FoldLine;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::{BoundaryRef, PanelId, SheetCurveId};
use serde::{Deserialize, Serialize};

/// How the two walls of a corner seam meet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetSeamType {
    /// Neither wall runs over the other: each ends the gap short of the
    /// other wall's inside surface.
    #[default]
    Symmetric,
    /// The first wall runs on over the end of the second, to its outside
    /// surface; the second ends the gap short of the first's inside
    /// surface.
    Overlap,
    /// The second wall runs over the end of the first.
    ReverseOverlap,
    /// A mitre: both walls end on the plane bisecting the corner (45
    /// degrees at a right angle), half the gap off it each way.
    Miter,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetCornerSeamDef<P = ParamId> {
    pub body: BodyUid,
    /// An edge of each of the two walls that meet: the ends of the walls
    /// that face each other at the corner, the first wall first.
    pub edges: [BoundaryRef; 2],
    #[serde(default)]
    pub seam: SheetSeamType,
    /// The gap between the walls; none: the sheet's thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<P>,
    /// Both walls run on to the seam first (Extend Corner): a wall that
    /// ends short of the corner is lengthened along its edge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extend: bool,
}

impl<P> SheetCornerSeamDef<P> {
    pub const TYPE: &'static str = "sheet_corner_seam";
    pub const BASE_NAME: &'static str = "SheetCornerSeam";
    map_params! {
        SheetCornerSeamDef {
            body: copy,
            edges: clone,
            seam: copy,
            gap: option,
            extend: copy,
        }
    }
}

/// Where a rip runs through its face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetRipMode {
    /// Along a sketch line on the face, across the face's whole extent.
    FaceExtents,
    /// From one end of a sketch line on the face to the other; an end on
    /// the face's outline runs out through it.
    PointToPoint,
    /// From a point on a straight edge of the face (a picked point, or the
    /// edge's middle; an offset along the edge from it), square to that
    /// edge, across the face.
    SinglePoint,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetRipDef<P = ParamId> {
    pub body: BodyUid,
    /// The flat face ripped.
    pub panel: PanelId,
    pub mode: SheetRipMode,
    /// The sketch line on the face (Face Extents, Point to Point).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<FoldLine>,
    /// The straight edge of the face the rip starts from (Single Point).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<BoundaryRef>,
    /// Along that edge from the rip's point (`point`, `at` or the edge's
    /// middle) to the rip's middle (Single Point), positive towards the end
    /// of the edge as the face's outline runs round its material; none: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// The width of the rip; none: the sheet's thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<P>,
    /// The point the rip starts from (Single Point, mitcad#3378): a vertex,
    /// a sketch point or a construction point, taken square onto the edge,
    /// so the rip follows it when the model changes; none: `at`, or the
    /// edge's middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<GeomRef>,
    /// A point picked on the edge itself (Single Point, mitcad#3378): how
    /// far along the edge it lies, 0 at its start and 1 at its end as the
    /// face's outline runs (the `along` of `sheet_reference`), so it keeps
    /// its place on the edge when the edge changes length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<f64>,
}

impl<P> SheetRipDef<P> {
    pub const TYPE: &'static str = "sheet_rip";
    pub const BASE_NAME: &'static str = "SheetRip";
    map_params! {
        SheetRipDef {
            body: copy,
            panel: copy,
            mode: copy,
            line: clone,
            edge: clone,
            offset: option,
            gap: option,
            point: clone,
            at: copy,
        }
    }
}

fn boundary_ref(refs: &mut References, b: &BoundaryRef) {
    refs.features.insert(b.panel.feature);
    refs.features.insert(match &b.curve {
        SheetCurveId::Sketch { sketch, .. } => *sketch,
        SheetCurveId::Generated { feature, .. } => *feature,
    });
}

fn checked(ctx: &CheckContext<'_>, body: BodyUid, refs: References) -> Result<(), String> {
    ctx.body(body)?;
    for f in refs.features {
        ctx.feature(f)?;
    }
    Ok(())
}

impl FeatureInfo for SheetCornerSeamDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        for edge in &self.edges {
            boundary_ref(&mut r, edge);
        }
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        if self.edges[0].panel == self.edges[1].panel {
            return Err(crate::notice::FeatureError::new(
                "both edges of a corner seam are on one wall; pick an edge of each of the two \
                 walls that meet",
            )
            .with_detail(format!(
                "panel {} slot {} holds both edges",
                self.edges[0].panel.feature, self.edges[0].panel.slot
            ))
            .text());
        }
        checked(c, self.body, self.references())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Some(g) = self.gap.map(value)
            && !(g.is_finite() && g >= 0.0)
        {
            return Err(format!("the gap must not be negative, got {g}"));
        }
        Ok(())
    }
    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetCornerSeamDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::corner_seam(&d, ctx)
            .map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}

impl FeatureInfo for SheetRipDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        r.features.insert(self.panel.feature);
        if let Some(line) = &self.line {
            r.features.insert(line.sketch);
        }
        if let Some(edge) = &self.edge {
            boundary_ref(&mut r, edge);
        }
        if let Some(point) = &self.point {
            point.add_to(&mut r);
        }
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        match self.mode {
            SheetRipMode::FaceExtents | SheetRipMode::PointToPoint => {
                let Some(line) = &self.line else {
                    return Err("this rip runs along a sketch line on the face; pick one".into());
                };
                if self.edge.is_some()
                    || self.offset.is_some()
                    || self.point.is_some()
                    || self.at.is_some()
                {
                    return Err(
                        "a rip along a sketch line takes no edge or offset, and no point; those \
                         are a single point rip's"
                            .into(),
                    );
                }
                c.sketch(line.sketch)?;
            }
            SheetRipMode::SinglePoint => {
                let Some(edge) = &self.edge else {
                    return Err("a single point rip needs the straight edge it starts from".into());
                };
                if self.line.is_some() {
                    return Err(
                        "a single point rip takes no sketch line; it runs square to its edge"
                            .into(),
                    );
                }
                if edge.panel != self.panel {
                    return Err(
                        "the edge a single point rip starts from must be an edge of the face it \
                         rips"
                            .into(),
                    );
                }
                if self.point.is_some() && self.at.is_some() {
                    return Err(
                        "a single point rip starts from one point: a picked point or a place \
                         on its edge, not both"
                            .into(),
                    );
                }
                if let Some(at) = self.at
                    && !(at.is_finite() && (0.0..=1.0).contains(&at))
                {
                    return Err(format!(
                        "the place on the edge must be from 0 at its start to 1 at its end, got \
                         {at}"
                    ));
                }
                if let Some(point) = &self.point {
                    point.check(c, Want::Point)?;
                }
            }
        }
        checked(c, self.body, self.references())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Some(g) = self.gap.map(value)
            && !(g.is_finite() && g > crate::sheet::TOLERANCE)
        {
            return Err(format!("the rip's gap must be above 0, got {g}"));
        }
        if let Some(d) = self.offset.map(value)
            && !d.is_finite()
        {
            return Err(format!(
                "the offset along the edge must be a number, got {d}"
            ));
        }
        Ok(())
    }
    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetRipDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::rip(&d, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}
