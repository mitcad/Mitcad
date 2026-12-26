// SPDX-License-Identifier: MIT
//! Extend (mitcad#3117, GitHub #1057): a straight free edge of a flat panel
//! of a sheet moved outward in the panel's plane by a distance. The strip it
//! adds is the panel's own material, through the sheet's thickness: one
//! sheet body, whose Flange, Fold and Flat Pattern take the new edge and the
//! strip (`sheet/folded/extend.rs`). The new edge is the generated curve
//! `<feature>/2` of the Extend, its sides `/1` and `/3`.

use super::mapping::map_params;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::{BoundaryRef, SheetCurveId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetExtendDef<P = ParamId> {
    pub body: BodyUid,
    /// The straight free edge of a flat panel that moves outward, as a
    /// flange's `boundary` names it.
    pub boundary: BoundaryRef,
    /// How far the edge moves, square to it in the panel's plane (mm).
    pub distance: P,
}

impl<P> SheetExtendDef<P> {
    pub const TYPE: &'static str = "sheet_extend";
    pub const BASE_NAME: &'static str = "SheetExtend";
    map_params! {
        SheetExtendDef {
            body: copy,
            boundary: clone,
            distance: param,
        }
    }
}

impl FeatureInfo for SheetExtendDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        r.features.insert(self.boundary.panel.feature);
        r.features.insert(match &self.boundary.curve {
            SheetCurveId::Sketch { sketch, .. } => *sketch,
            SheetCurveId::Generated { feature, .. } => *feature,
        });
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        c.body(self.body)?;
        for f in self.references().features {
            c.feature(f)?;
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let distance = value(self.distance);
        if !(distance.is_finite() && distance > crate::sheet::TOLERANCE) {
            return Err("an edge is extended by a distance above zero".into());
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetExtendDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::extend(&d, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}
