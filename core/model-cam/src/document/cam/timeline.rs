// SPDX-License-Identifier: MIT
//! The `cam_timeline` query (docs/cam.md "Simulation timeline"): a setup's
//! program, computed now, as a timeline (`mitcad_cam::timeline`; a lathe
//! setup's of two axes `mitcad_cam::turning::timeline`, its moves with the
//! spindle's speed and the feed per revolution, `turning: true`):
//! every move's start and duration in seconds, its kind, feed and end in
//! work coordinates, the post's retracts, tool changes and spin-up
//! between the operations, and the totals per operation and per tool.
//! Machine coordinates are the work coordinates plus `machine_origin`
//! (the setup's work zero machine position), null when it is not set.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::NO_MACHINE;
use super::post_selection::PostSelection;
use crate::cam::SetupRef;
use crate::cam::engine::timeline::{Timeline, TimelineSettings, timeline};
use crate::cam::engine::turning as turn;
use crate::kernel::Kernel;

/// Seconds to the microsecond.
fn secs(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Commands and queries of this file, on a document.
pub trait CamTimelineCommands<K: Kernel> {
    /// The `cam_timeline` query (the module's documentation): the whole
    /// setup, or only `operations` (ids) as Post Process writes them.
    fn cam_timeline_json(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamTimelineCommands<K> for Document<K> {
    fn cam_timeline_json(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let selection = PostSelection::of(&self.state().cam.setups[index], operations, None)?;
        if self.cam_on_lathe(&self.state().cam.setups[index]) {
            return self.turning_timeline_json(index, selection.as_ref());
        }
        let setup = &self.state().cam.setups[index];
        let only = selection.as_ref().map(|s| s.ids.as_slice());
        let run = self.compute_cam_setup(index, only)?;
        let machine = run.machine.ok_or_else(|| invalid(NO_MACHINE))?;
        let (program, placed) = self.cam_program_placed(setup, &run).map_err(invalid)?;
        // Each program operation's id and, in a pattern, copy (PT1).
        let ids: Vec<(u32, Option<u32>)> = placed.iter().map(|p| (p.id, p.copy)).collect();
        let t = timeline(
            &program,
            &TimelineSettings {
                machine: Some(&machine.machine),
                work_origin: setup.placement,
            },
        );
        let mut answer = timeline_answer(
            &t,
            &ids,
            json!({
                "setup": setup.id,
                "work_offset": format!("G{}", 53 + u32::from(program.work_offset.clamp(1, 6))),
                "machine_origin": setup.placement,
                "rapid_feed": machine.machine.rapid_feed,
            }),
        );
        if let Some(selection) = &selection {
            answer["earlier_left_out"] = json!(selection.earlier);
        }
        Ok(answer)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamTimelineOps<K: Kernel> {
    /// `cam_timeline` of a lathe setup (two axes for now): machine
    /// coordinates are not given yet (`machine_origin` null).
    fn turning_timeline_json(
        &self,
        index: usize,
        selection: Option<&PostSelection>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamTimelineOps<K> for Document<K> {
    fn turning_timeline_json(
        &self,
        index: usize,
        selection: Option<&PostSelection>,
    ) -> Result<Value, ModelError> {
        let setup = &self.state().cam.setups[index];
        let only = selection.map(|s| s.ids.as_slice());
        let run = self.compute_turning(index, only)?;
        let program = Self::turn_program(setup, &run).map_err(invalid)?;
        turn::playback::two_axis(&program).map_err(invalid)?;
        let ids: Vec<(u32, Option<u32>)> = run
            .operations
            .iter()
            .filter(|c| matches!(c.result, Some(Ok(_))))
            .map(|c| (c.id, None))
            .collect();
        let machine = &run.machine.machine;
        let t = turn::timeline::timeline(&program, Some(machine));
        let mut answer = timeline_answer(
            &t,
            &ids,
            json!({
                "setup": setup.id,
                "turning": true,
                "work_offset": format!("G{}", 53 + u32::from(program.work_offset.clamp(1, 6))),
                "machine_origin": Value::Null,
                "rapid_feed": machine.rapid_feed,
            }),
        );
        if let Some(selection) = selection {
            answer["earlier_left_out"] = json!(selection.earlier);
        }
        Ok(answer)
    }
}

/// A timeline as `cam_timeline`'s answer, `head` its first fields; the
/// program's operations by their ids (`ids` in the program's order).
/// `ids`: each program operation's setup operation and, in a toolpath
/// pattern (PT1), its copy (written as `copy` only then).
fn timeline_answer(t: &Timeline, ids: &[(u32, Option<u32>)], head: Value) -> Value {
    let turning = head
        .get("turning")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let operations: Vec<Value> = t
        .operations
        .iter()
        .map(|op| {
            let moves: Vec<Value> = op
                .moves
                .iter()
                .map(|m| {
                    let mut row = json!([
                        secs(m.start),
                        secs(m.duration),
                        m.kind,
                        m.feed,
                        m.to[0],
                        m.to[1],
                        m.to[2]
                    ]);
                    // Turning: the spindle's speed and the feed per
                    // revolution (null for a rapid).
                    if let (Some(row), true) = (
                        row.as_array_mut(),
                        m.per_rev.is_some() || m.rpm.is_some() || turning,
                    ) {
                        row.push(json!(m.rpm));
                        row.push(json!(m.per_rev));
                    }
                    row
                })
                .collect();
            let mut row = json!({
                "id": ids.get(op.index).map(|p| p.0),
                "name": op.name,
                "tool": {"number": op.tool, "name": op.tool_name},
                "spindle_rpm": op.spindle_rpm,
                "start": secs(op.start),
                "link": secs(op.link),
                "duration": secs(op.duration),
                "moves": moves,
            });
            if let Some(copy) = ids.get(op.index).and_then(|p| p.1) {
                row["copy"] = json!(copy);
            }
            row
        })
        .collect();
    let events: Vec<Value> = t
        .events
        .iter()
        .map(|e| {
            let mut v = serde_json::to_value(e).unwrap_or_else(|_| json!({}));
            for key in ["start", "duration"] {
                if let Some(x) = v.get(key).and_then(Value::as_f64) {
                    v[key] = json!(secs(x));
                }
            }
            v
        })
        .collect();
    let tools: Vec<Value> = t
        .tools
        .iter()
        .map(|tool| {
            json!({"number": tool.tool, "name": tool.name,
                       "duration": secs(tool.duration), "operations": tool.operations})
        })
        .collect();
    let mut answer = head;
    let rest = json!({
        "total": secs(t.total),
        "tool_changes": t.tool_changes,
        "operator_stops": t.operator_stops,
        "operations": operations,
        "events": events,
        "tools": tools,
    });
    if let (Some(answer), Some(rest)) = (answer.as_object_mut(), rest.as_object()) {
        for (k, v) in rest {
            answer.insert(k.clone(), v.clone());
        }
    }
    answer
}
