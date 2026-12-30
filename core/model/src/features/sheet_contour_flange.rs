// SPDX-License-Identifier: MIT
//! Contour Flange on an edge (mitcad#3127, GitHub mitcad/Mitcad#877): the
//! bends and walls of a cross-section added to an existing sheet along a
//! straight free edge of it, as one feature on the same body.
//!
//! The cross-section is an open chain of sketch lines in a plane at right
//! angles to the edge, starting on the edge: on its corner line on the
//! panel's front surface or on its back surface. The chain is that surface
//! carried on through the bends: every corner of it, the first one where it
//! leaves the panel among them, is the virtual sharp of a bend of the
//! sheet's rules (or `radius`), and the material lies on the same side of
//! the chain as in the panel. The sheet's thickness, bend radius, allowance
//! and reliefs are its rules'. The section runs along the whole edge, or
//! the part of it `extent` gives (`crate::sheet::folded::contour_flange`).
//!
//! Without an edge the same section with a distance is a new sheet body:
//! the standalone `sheet_contour` ([`super::SheetContourDef`]).

use super::geom_ref::{GeomRef, Want};
use super::sheet::{Relief, warn_legacy_bend_relief};
use super::sheet_contour::{SheetContourLength, SheetContourLine, check_lines};
use super::sheet_folded::{
    SheetMiter, SheetMiterCorner, SheetPosition, boundary_ref, check_flange_position, map_relief,
};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::BoundaryRef;
use serde::{Deserialize, Serialize};

/// The part of the edge the section runs along; the whole edge when a
/// contour flange has none. Distances along the edge are measured in the
/// edge's own direction, as a flange's offsets are: `start` from the end
/// the `sheet_reference` query calls its start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SheetContourExtent<P> {
    /// All of the edge but `start` at its start and `end` at its end.
    Offsets { start: P, end: P },
    /// `width` along the edge from a point: where `from` (a point, or a
    /// plane crossing the edge) meets the edge, else where the section's
    /// plane crosses it; towards the edge's farther end from there, or
    /// towards the nearer one with `reverse`.
    Width {
        width: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<GeomRef>,
        /// `from`, a joint origin, is read as a point, its origin, not as
        /// its plane, as a flange's `length.to_point` reads its pick
        /// (mitcad#6945).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_point: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reverse: bool,
    },
    /// Between two points (vertices, sketch or construction points) or
    /// planes (planar faces, construction or origin planes), each taken
    /// where it meets the edge (a point by its foot on the edge's line).
    /// A joint origin is its plane, or with `from_point` and `to_point` a
    /// point, its origin (mitcad#6945).
    Between {
        from: GeomRef,
        to: GeomRef,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_point: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        to_point: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetContourFlangeDef<P = ParamId> {
    pub body: BodyUid,
    /// The straight free edge the section starts on.
    pub boundary: BoundaryRef,
    /// Further straight free edges connected to it at their ends (a chain
    /// or a loop), mitred where they meet as a flange's on several edges
    /// are, every wall and bend of the section (mitcad#3380); each edge
    /// whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundaries: Vec<BoundaryRef>,
    /// The sketch of the cross-section.
    pub sketch: FeatureUid,
    /// Its lines, joined end to end into one open chain that starts on the
    /// edge; in any order.
    #[serde(with = "mitcad_sketch::internal::curves_serde")]
    pub curves: Vec<EntityUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<SheetContourExtent<P>>,
    /// The bends' inside radius in place of the rules'.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// The bend relief at an end of the span inside the edge in place of
    /// the rules'.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relief: Option<Relief<P>>,
    /// The gap between the walls at a corner of several edges; none: the
    /// sheet's thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_gap: Option<P>,
    /// How the walls meet at the corners of several edges; none: `bisect`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miter: Option<SheetMiter>,
    /// Corners whose walls meet otherwise than `miter` says (the Corners
    /// list, mitcad#3380), each by the indices of its two edges (0 is
    /// `boundary`, 1 the first of `boundaries`), as a flange's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corner_miters: Vec<SheetMiterCorner>,
    /// What the lines' lengths are (Measured, mitcad#7307).
    #[serde(default, skip_serializing_if = "SheetContourLength::is_default")]
    pub length: SheetContourLength,
    /// Lines of the section measured otherwise than `length` says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<SheetContourLine>,
    /// Where the first bend lies against the edge, as a flange's; none: the
    /// section's start is that bend's virtual sharp (Section Start), however
    /// the lines are measured (mitcad#7307).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<SheetPosition>,
}

impl<P> SheetContourFlangeDef<P> {
    pub const TYPE: &'static str = "sheet_contour_flange";
    pub const BASE_NAME: &'static str = "SheetContourFlange";
    // Written by hand: the extent's values map under nested slots.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SheetContourFlangeDef<Q>, E> {
        Ok(SheetContourFlangeDef {
            body: self.body,
            boundary: self.boundary.clone(),
            boundaries: self.boundaries.clone(),
            sketch: self.sketch,
            curves: self.curves.clone(),
            extent: self
                .extent
                .as_ref()
                .map(|extent| {
                    Ok(match extent {
                        SheetContourExtent::Offsets { start, end } => SheetContourExtent::Offsets {
                            start: f("extent.start", start)?,
                            end: f("extent.end", end)?,
                        },
                        SheetContourExtent::Width {
                            width,
                            from,
                            from_point,
                            reverse,
                        } => SheetContourExtent::Width {
                            width: f("extent.width", width)?,
                            from: from.clone(),
                            from_point: *from_point,
                            reverse: *reverse,
                        },
                        SheetContourExtent::Between {
                            from,
                            to,
                            from_point,
                            to_point,
                        } => SheetContourExtent::Between {
                            from: from.clone(),
                            to: to.clone(),
                            from_point: *from_point,
                            to_point: *to_point,
                        },
                    })
                })
                .transpose()?,
            radius: self.radius.as_ref().map(|p| f("radius", p)).transpose()?,
            relief: map_relief(&self.relief, f)?,
            corner_gap: self
                .corner_gap
                .as_ref()
                .map(|p| f("corner_gap", p))
                .transpose()?,
            miter: self.miter,
            corner_miters: self.corner_miters.clone(),
            length: self.length,
            lines: self.lines.clone(),
            position: self.position,
        })
    }

    /// The flange's edges in order: `boundary`, then `boundaries`.
    pub fn edges(&self) -> Vec<&BoundaryRef> {
        std::iter::once(&self.boundary)
            .chain(&self.boundaries)
            .collect()
    }

    /// The points and planes the extent is measured from.
    fn limits(&self) -> Vec<&GeomRef> {
        match &self.extent {
            Some(SheetContourExtent::Width {
                from: Some(from), ..
            }) => vec![from],
            Some(SheetContourExtent::Between { from, to, .. }) => vec![from, to],
            _ => Vec::new(),
        }
    }
}

/// A point or a plane that crosses the edge.
fn check_limit(limit: &GeomRef, c: &CheckContext<'_>) -> Result<(), String> {
    limit
        .check(c, Want::Point)
        .or_else(|_| limit.check(c, Want::Plane))
        .map_err(|_| {
            "A limit of the contour flange's width is a point or a plane that crosses its edge."
                .to_string()
        })
}

impl FeatureInfo for SheetContourFlangeDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        for edge in self.edges() {
            boundary_ref(&mut r, edge);
        }
        r.features.insert(self.sketch);
        for limit in self.limits() {
            limit.add_to(&mut r);
        }
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        c.body(self.body)?;
        c.sketch(self.sketch)?;
        if self.curves.is_empty() {
            return Err("A contour flange needs the lines of a cross-section.".into());
        }
        for (i, curve) in self.curves.iter().enumerate() {
            if self.curves[..i].contains(curve) {
                return Err("A line of the contour flange's cross-section is listed twice.".into());
            }
        }
        check_lines(&self.lines, &self.curves)?;
        if let Some(position) = self.position {
            check_flange_position(position)?;
        }
        let edges = self.edges();
        for (i, edge) in edges.iter().enumerate() {
            if edges[..i].contains(edge) {
                return Err("The contour flange's edges include the same edge twice.".into());
            }
        }
        for corner in &self.corner_miters {
            let [a, b] = corner.edges;
            if a == b || a as usize >= edges.len() || b as usize >= edges.len() {
                return Err(
                    "A corner of the contour flange names edges it does not have; a corner is \
                     two different edges of the flange."
                        .into(),
                );
            }
        }
        for limit in self.limits() {
            check_limit(limit, c)?;
        }
        for f in self.references().features {
            c.feature(f)?;
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let positive = |v: f64| v.is_finite() && v > crate::sheet::TOLERANCE;
        match &self.extent {
            Some(SheetContourExtent::Offsets { start, end }) => {
                let (start, end) = (value(*start), value(*end));
                if !(start.is_finite() && end.is_finite() && start >= 0.0 && end >= 0.0) {
                    return Err("The contour flange's offsets must not be negative.".into());
                }
            }
            Some(SheetContourExtent::Width { width, .. }) if !positive(value(*width)) => {
                return Err("The contour flange's width must be above zero.".into());
            }
            _ => {}
        }
        if self.radius.is_some_and(|r| !positive(value(r))) {
            return Err("The contour flange's bend radius must be above zero.".into());
        }
        if self
            .corner_gap
            .is_some_and(|g| !(value(g).is_finite() && value(g) >= 0.0))
        {
            return Err("The Corner Gap must not be negative.".into());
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

impl<K: Kernel> Evaluate<K> for SheetContourFlangeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        warn_legacy_bend_relief(d.relief.as_ref(), ctx);
        crate::sheet::folded::contour_flange(&d, ctx)
            .map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}
