// SPDX-License-Identifier: MIT
//! The `cam_tool_bodies` query (simulation S4a, docs/cam.md "Simulation
//! playback"): what Simulate's player draws for each operation's tool, as
//! outlines the app turns into solids. A milling tool: its revolved
//! outline from the tip up (`CamTool::profile`), its holder of the holder
//! library above its stick-out (TL6a) or, without one, the machine's
//! spindle nose (the one cylinder that stands for the holder and the
//! spindle). A turning tool or boring bar: its insert and holder as `[x,
//! z]` polygons from the controlled point (`InsertGeometry::outline`, the
//! insert codes' or the usual 80° insert in a 95° holder without codes),
//! with the insert's thickness and the holder's size to give them depth.
//! Other lathe tools have no body yet (null): the player draws them as
//! before. Nothing is computed but the outlines; the design is unchanged.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::NO_MACHINE;
use crate::cam::SetupRef;
use crate::kernel::Kernel;

/// Commands and queries of this file, on a document.
pub trait CamToolBodiesCommands<K: Kernel> {
    /// The `cam_tool_bodies` query (the module's documentation): the
    /// setup's operations, each with its tool's body.
    fn cam_tool_bodies_json(&self, setup: &SetupRef) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamToolBodiesCommands<K> for Document<K> {
    fn cam_tool_bodies_json(&self, setup: &SetupRef) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .ok_or_else(|| invalid(NO_MACHINE))?;
        let operations: Vec<Value> = setup
            .operations
            .iter()
            .map(|op| {
                let tool = machine.tools.tools.iter().find(|t| t.number == op.tool);
                json!({
                    "id": op.id,
                    "tool": op.tool,
                    "body": tool.map_or(Value::Null, |t| {
                        let mut body = t.body(&machine.machine);
                        // A holder of the user's own (TL6b): its outline
                        // and its picture, instead of the spindle nose.
                        let (holder, _) = self.cam_tool_holder(t, true, None);
                        if body.get("kind").and_then(Value::as_str) == Some("mill")
                            && holder.get("own").is_some()
                        {
                            body["holder"] = holder;
                            body["spindle"] = Value::Null;
                        }
                        body
                    }),
                })
            })
            .collect();
        Ok(json!({"setup": setup.id, "operations": operations}))
    }
}
