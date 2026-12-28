// SPDX-License-Identifier: MIT
//! A Manufacturing Check kept in the document (mitcad#7292): whether the
//! components of its bodies can be made by the method each has
//! (`manufacturing_method.rs`), listed in the browser's Analysis folder as
//! an Interference check is. Here are its definition and what it needs of
//! the design to be kept; what it finds is the `manufacturing_check`
//! query's, worked out again whenever it is opened.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Document, DraftAnalysis};
use crate::datum::Vec3;
use crate::features::geom_ref::GeomRef;
use crate::features::{OccurrencePath, is_false};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use mitcad_model_leaves::manufacturing::limits::check_limit;

/// A Manufacturing Check (mitcad#7292): the components of `bodies`, each
/// once however often it is placed, with the limits the user set in place
/// of what the design or the defaults give, and a mold's pull direction.
/// Without bodies it checks every visible solid body when it runs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManufacturingAnalysis {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<BodyUid>,
    /// The user's limits by their keys
    /// ([`mitcad_model_leaves::manufacturing::limits`]): mm, degrees, a
    /// ratio or a count.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub limits: BTreeMap<String, f64>,
    /// The pull direction of a mold, as [`DraftAnalysis::pull`]; none: the
    /// component's axis with the fewest undercuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<GeomRef>,
    /// The pull reference's occurrence, from the design root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    /// The pull direction reversed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
}

impl ManufacturingAnalysis {
    /// Why the settings cannot be kept, if they cannot (not the geometry).
    pub fn check(&self) -> Result<(), String> {
        let twice = self
            .bodies
            .iter()
            .enumerate()
            .any(|(i, body)| self.bodies[..i].contains(body));
        if twice {
            return Err("the manufacturing check lists a body more than once".to_owned());
        }
        for (key, value) in &self.limits {
            check_limit(key, *value)?;
        }
        Ok(())
    }
}

impl<K: Kernel> Document<K> {
    /// Why a manufacturing check's bodies or pull direction are not there
    /// at the marker, if they are not: in words, with what to do.
    pub fn manufacturing_analysis_check(&self, def: &ManufacturingAnalysis) -> Result<(), String> {
        let gone = def
            .bodies
            .iter()
            .filter(|body| self.body_shape(**body).is_none())
            .count();
        match gone {
            0 => {}
            1 => {
                return Err(
                    "one of its bodies is not in the design at the timeline marker: \
                     edit the check to choose its bodies again"
                        .to_owned(),
                );
            }
            n => {
                return Err(format!(
                    "{n} of its bodies are not in the design at the timeline marker: \
                     edit the check to choose its bodies again"
                ));
            }
        }
        self.manufacturing_pull(def).map(|_| ())
    }

    /// The pull direction picked for a manufacturing check (unit, design
    /// coordinates), as Draft Analysis takes it; none when none is picked.
    pub fn manufacturing_pull(&self, def: &ManufacturingAnalysis) -> Result<Option<Vec3>, String> {
        let Some(pull) = &def.pull else {
            return Ok(None);
        };
        self.draft_pull(&DraftAnalysis {
            bodies: Vec::new(),
            pull: Some(pull.clone()),
            occurrence: def.occurrence.clone(),
            flip: def.flip,
            angle: super::analyses::DEFAULT_DRAFT_ANGLE,
            refinement: Default::default(),
        })
        .map(Some)
    }
}
