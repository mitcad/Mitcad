// SPDX-License-Identifier: MIT
//! Horizontal Finishing in the model (mitcad#6015): the bodies' surfaces,
//! the faces picked as the floors to finish and the sketch profiles picked
//! as the boundary, given to the engine
//! ([`mitcad_cam::ops::horizontal`]).
//!
//! A picked face names a floor, not where the tool's center stays (as the
//! other 3-axis operations' Boundary faces do): the tool runs out over its
//! open edges. It must be planar and level with the work plane.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Map, Value, json};

use super::{SetupFrame, run};
use crate::cam::{CamInput, CamOperation, CamSetup};
use crate::document::Document;
use crate::kernel::Kernel;
use mitcad_cam as engine;
use mitcad_cam::ops::HorizontalOp;
use mitcad_cam::toolpath::Toolpath;

/// Said on an operation that left level areas its tool does not fit onto.
const AREAS_LEFT: &str = "At least one level area is too narrow for the tool and is left as it is: finish it with a smaller tool.";

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamHorizontalOps<K: Kernel> {
    /// The toolpath of a Horizontal Finishing: `value` the engine's
    /// operation but for its boundary and floors, once per profile picked
    /// as the boundary; what it left goes to `notes`.
    #[allow(clippy::too_many_arguments)]
    fn cam_horizontal(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        value: &Value,
        extra: &Map<String, Value>,
        tool: &engine::Tool,
        notes: &mut Vec<String>,
    ) -> Result<Toolpath, String>;
}

impl<K: Kernel> CamHorizontalOps<K> for Document<K> {
    #[allow(clippy::too_many_arguments)]
    fn cam_horizontal(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        value: &Value,
        extra: &Map<String, Value>,
        tool: &engine::Tool,
        notes: &mut Vec<String>,
    ) -> Result<Toolpath, String> {
        let surface = self.cam_surface(setup, sf, op)?;
        let regions = |faces: bool| {
            let mut picked = op.clone();
            picked
                .inputs
                .retain(|i| matches!(i, CamInput::Face { .. }) == faces);
            self.cam_outlines(&picked, sf).map(|o| o.regions)
        };
        let floors: Vec<Value> = regions(true)?
            .iter()
            .map(|(region, z)| json!({"region": region, "z": z}))
            .collect();
        let mut boundaries: Vec<Value> = regions(false)?
            .iter()
            .map(|(region, _)| json!(region))
            .collect();
        if boundaries.is_empty() {
            boundaries.push(Value::Null);
        }
        let mut all = Toolpath::default();
        let mut left = false;
        for boundary in boundaries {
            let mut value = value.clone();
            value["boundary"] = boundary;
            value["floors"] = json!(floors);
            let path = run::<HorizontalOp>(value, extra, |o| {
                let done = engine::ops::horizontal(o, &surface, tool)?;
                left |= done.left;
                Ok(done.toolpath)
            })?;
            all.moves.extend(path.moves);
        }
        if left {
            notes.push(AREAS_LEFT.to_owned());
        }
        let stock = |key: &str| value[key].as_f64().unwrap_or(0.0);
        notes.extend(super::held_by_the_shank(
            &surface,
            tool,
            [stock("stock_to_leave"), stock("floor_stock")],
            &all,
        )?);
        Ok(all)
    }
}
