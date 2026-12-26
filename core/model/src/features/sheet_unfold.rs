// SPDX-License-Identifier: MIT
//! Chosen-bend Unfold and Refold timeline features (mitcad#208). They change
//! the actual evaluated sheet between folded and developed configurations
//! while keeping every panel, bend and curve identity.

use super::mapping::map_params;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::{BendId, PanelId};
use serde::{Deserialize, Serialize};
use std::marker::PhantomData;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetUnfoldDef<P = ParamId> {
    pub body: BodyUid,
    /// The panel held fixed while the selected bends are developed.
    pub stationary: PanelId,
    /// With `bends` arcs of a Contour Roll, the point of the roll's blank
    /// (chart coordinates, mm) where the fixed face was picked: the region
    /// of the roll it lies in stays in place (mitcad#6200). None: the
    /// roll's start stays. Of no effect on other sheets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stationary_at: Option<[f64; 2]>,
    /// The bends to open; unselected bends keep their folded shape. Empty:
    /// the curved panel `stationary` is laid flat (mitcad#3393).
    pub bends: Vec<BendId>,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetRefoldDef<P = ParamId> {
    pub body: BodyUid,
    /// The earlier `sheet_unfold` whose open bends are closed again.
    pub unfold: FeatureUid,
    /// The subset to close; empty closes every bend still open by `unfold`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<BendId>,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

impl<P> SheetUnfoldDef<P> {
    pub const TYPE: &'static str = "sheet_unfold";
    pub const BASE_NAME: &'static str = "SheetUnfold";
    map_params! {
        SheetUnfoldDef {
            body: copy,
            stationary: copy,
            stationary_at: copy,
            bends: clone,
            marker: phantom,
        }
    }
}

impl<P> SheetRefoldDef<P> {
    pub const TYPE: &'static str = "sheet_refold";
    pub const BASE_NAME: &'static str = "SheetRefold";
    map_params! {
        SheetRefoldDef {
            body: copy,
            unfold: copy,
            bends: clone,
            marker: phantom,
        }
    }
}

fn distinct(bends: &[BendId]) -> Result<(), String> {
    for (i, bend) in bends.iter().enumerate() {
        if bends[..i].contains(bend) {
            return Err(format!(
                "bend {} slot {} is selected more than once",
                bend.feature, bend.slot
            ));
        }
    }
    Ok(())
}

impl FeatureInfo for SheetUnfoldDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        r.features.insert(self.stationary.feature);
        r.features.extend(self.bends.iter().map(|b| b.feature));
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        // No bends lays a curved fixed face flat (mitcad#3393); whether it
        // is one is known when the sheet is evaluated.
        distinct(&self.bends)?;
        c.body(self.body)?;
        for f in self.references().features {
            c.feature(f)?;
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

impl FeatureInfo for SheetRefoldDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        r.features.insert(self.unfold);
        r.features.extend(self.bends.iter().map(|b| b.feature));
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        distinct(&self.bends)?;
        c.body(self.body)?;
        for f in self.references().features {
            c.feature(f)?;
        }
        match &c.feature(self.unfold)?.def {
            FeatureDef::SheetUnfold(unfold) if unfold.body == self.body => Ok(()),
            FeatureDef::SheetUnfold(_) => Err(format!(
                "sheet Unfold {} does not develop body {}",
                self.unfold, self.body
            )),
            _ => Err(format!("{} is not a sheet Unfold", self.unfold)),
        }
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

impl<K: Kernel> Evaluate<K> for SheetUnfoldDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        crate::sheet::folded::unfold(self, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}

impl<K: Kernel> Evaluate<K> for SheetRefoldDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        crate::sheet::folded::refold(self, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}
