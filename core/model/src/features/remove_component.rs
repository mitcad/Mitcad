// SPDX-License-Identifier: MIT
//! Remove Component (mitcad#8216): ends one placement of a component at the
//! feature's point of the timeline, with all that is placed below it. The
//! component, its features and the occurrence stay, so what was made with
//! them before (a Body Transfer out of the component, a joint, a link)
//! evaluates as it did; from the feature on the design shows, counts and
//! picks the placement no more ([`crate::ended_placements`]). Other
//! placements of the component stay.
//!
//! The feature changes no body and no placement: which paths are ended
//! follows from the features before a point. Its evaluation only checks
//! that the path still leads to a placement.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::mapping::map_params;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, OccurrencePath,
    RecomputeRole, References,
};
use crate::kernel::Kernel;
use crate::parameters::ParamId;

/// The occurrence the feature removes is not where its path says.
const PLACE_GONE: &str = "the component it removes is not placed there any more";
/// The occurrence is a pattern's copy that the pattern does not make here.
const NOT_PLACED_HERE: &str =
    "the component it removes is not placed at this point of the timeline";
/// An earlier step ended the placement.
const REMOVED_BEFORE: &str = "the component is removed by an earlier step already";

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveComponentDef<P = ParamId> {
    /// The occurrence path of the placement, from the feature's component.
    pub occurrence: OccurrencePath,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> RemoveComponentDef<P> {
    pub const TYPE: &'static str = "remove_component";
    pub const BASE_NAME: &'static str = "RemoveComponent";

    pub fn new(occurrence: OccurrencePath) -> Self {
        Self {
            occurrence,
            values: PhantomData,
        }
    }

    map_params! {
        RemoveComponentDef {
            occurrence: clone,
            values: phantom,
        }
    }
}

impl FeatureInfo for RemoveComponentDef {
    fn references(&self) -> References {
        References::default()
    }

    fn check(&self, _ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.occurrence.0.is_empty() {
            return Err("no component selected".to_owned());
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        false
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Barrier
    }
}

impl<K: Kernel> Evaluate<K> for RemoveComponentDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // Where the path leads, which occurrences are placed and what
        // earlier steps ended.
        ctx.reads.push(crate::recompute::Read::Structure(
            crate::features::extrude_scope::structure_key(&ctx.env),
        ));
        let path = &self.occurrence.0;
        crate::joints::path_component(ctx.env.assembly, ctx.component(), path)
            .map_err(|detail| crate::notice::said(PLACE_GONE, detail))?;
        if path.iter().any(|uid| !ctx.env.placements.contains_key(uid)) {
            return Err(NOT_PLACED_HERE.to_owned());
        }
        if ctx.env.ended().ends(path) {
            ctx.warn(REMOVED_BEFORE.to_owned());
        }
        Ok(FeatureOutput::default())
    }
}
