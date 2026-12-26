// SPDX-License-Identifier: MIT
//! Swept Flange (mitcad#6670): an open profile of sketch lines and arcs
//! carried along connected edges of a flat face of a sheet, joined to it.
//! The edges may turn: arcs and curves are kept, sharp corners between two
//! straight edges are rounded to the transverse bend radius. The section's
//! bends run along the flange (longitudinal), the path's turns across it
//! (transverse); each has a bend radius and a K-factor of its own, the
//! sheet's rules' where none is given. The geometry is in
//! `sheet/folded/swept.rs`, the flat pattern in `sheet/folded/swept_map.rs`.

use super::mapping::map_params;
use super::sheet_folded::boundary_ref;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::BoundaryRef;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetSweptFlangeDef<P = ParamId> {
    /// The sheet the flange joins.
    pub body: BodyUid,
    /// The profile's sketch, in a plane square to the path at one of its
    /// ends.
    pub sketch: FeatureUid,
    /// The profile's sketch lines and arcs, joined end to end, from the
    /// edge's corner there on the face's front or back.
    #[serde(with = "mitcad_sketch::internal::curves_serde")]
    pub curves: Vec<EntityUid>,
    /// Free edges of one flat face that follow each other along its outline,
    /// in any order.
    pub path: Vec<BoundaryRef>,
    /// The path goes on along the edges that run on tangent from those
    /// listed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tangent_chain: bool,
    /// The inside radius of the longitudinal bends: those between the
    /// profile's lines, and from the face to its first line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// The K-factor of the longitudinal bends and the profile's arcs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k_factor: Option<P>,
    /// The least radius the flange has where a sharp corner of the path is
    /// rounded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transverse_radius: Option<P>,
    /// The K-factor through the thickness where the path turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transverse_k_factor: Option<P>,
}

impl<P> SheetSweptFlangeDef<P> {
    pub const TYPE: &'static str = "sheet_swept_flange";
    pub const BASE_NAME: &'static str = "SheetSweptFlange";
    map_params! {
        SheetSweptFlangeDef {
            body: copy,
            sketch: copy,
            curves: clone,
            path: clone,
            tangent_chain: copy,
            radius: option,
            k_factor: option,
            transverse_radius: option,
            transverse_k_factor: option,
        }
    }
}

impl FeatureInfo for SheetSweptFlangeDef {
    fn references(&self) -> References {
        let mut refs = References::default();
        refs.body(self.body);
        refs.features.insert(self.sketch);
        for edge in &self.path {
            boundary_ref(&mut refs, edge);
        }
        refs
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        ctx.sketch(self.sketch)?;
        if self.curves.is_empty() {
            return Err(
                "a swept flange needs a flange profile of at least one sketch line or arc".into(),
            );
        }
        for (i, c) in self.curves.iter().enumerate() {
            if self.curves[..i].contains(c) {
                return Err("a curve of the flange profile is picked more than once".into());
            }
        }
        let Some(first) = self.path.first() else {
            return Err("a swept flange needs an edge path of at least one edge".into());
        };
        if self.path.iter().any(|b| b.panel != first.panel) {
            return Err(
                "the edge path runs along edges of several faces: a swept flange runs along edges \
                 of one flat face"
                    .into(),
            );
        }
        for (i, edge) in self.path.iter().enumerate() {
            if self.path[..i].contains(edge) {
                return Err("an edge of the path is picked more than once".into());
            }
        }
        for feature in self.references().features {
            ctx.feature(feature)?;
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let radius = |p: Option<ParamId>| {
            p.map(value)
                .is_none_or(|v| v.is_finite() && v > crate::sheet::TOLERANCE)
        };
        let k = |p: Option<ParamId>| p.map(value).is_none_or(|v| (0.0..=1.0).contains(&v));
        if !radius(self.radius) {
            return Err("the longitudinal bend radius must be positive".into());
        }
        if !radius(self.transverse_radius) {
            return Err("the transverse bend radius must be positive".into());
        }
        if !k(self.k_factor) {
            return Err(
                "the longitudinal K-factor must be from 0 (the bend's inside) to 1 (its outside)"
                    .into(),
            );
        }
        if !k(self.transverse_k_factor) {
            return Err(
                "the transverse K-factor must be from 0 (the bend's inside) to 1 (its outside)"
                    .into(),
            );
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

impl<K: Kernel> Evaluate<K> for SheetSweptFlangeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::swept_flange(&d, ctx)
            .map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}

#[cfg(test)]
#[path = "sheet_swept_flange_tests.rs"]
mod tests;
