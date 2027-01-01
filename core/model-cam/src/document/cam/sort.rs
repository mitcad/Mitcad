// SPDX-License-Identifier: MIT
//! Sort by Tool (PT3, `cam_setup_sort_by_tool`): a mill setup's operations
//! grouped by their tool ([`engine::sort`]), never one moved ahead of an
//! operation it depends on: one that cuts where it cuts with another tool,
//! the one a rest machining follows, an earlier one of its tool. Nothing
//! moves past an operation with manual G-code after it, a suppressed one
//! (its toolpath is not known) or a rest machining of the previous
//! operations (which ones those are would change). A pattern's operations
//! move as one block. The same sort orders a pattern's operations when the
//! pattern is ordered by tool.

#[allow(unused_imports)]
use crate::ops::*;

use crate::cam::engine::timeline::{TimelineSettings, timeline};
use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::{SetupRun, rest_previous};
use crate::cam::engine::sort::{self, Kept, SortItem};
use crate::cam::engine::{self, Toolpath};
use crate::cam::{CamOperation, CamSetup, RestSource, SetupRef};
use crate::kernel::Kernel;

/// What a rest machining follows: the operations of its source (none for
/// another kind), or `None` for the previous operations (all before it).
fn rest_sources(setup: &CamSetup, op: &CamOperation) -> Option<Vec<u32>> {
    match op.kind.rest_source() {
        Some(RestSource::PreviousOperations) => None,
        Some(RestSource::Operation {
            operation: Some(id),
        }) => Some(vec![id]),
        Some(RestSource::BiggerTool) => {
            Some(rest_previous(setup, op).map(|o| o.id).into_iter().collect())
        }
        _ => Some(Vec::new()),
    }
}

/// Why an operation is fixed in its place, if it is.
pub(super) fn fixed_why(setup: &CamSetup, op: &CamOperation) -> Option<&'static str> {
    if setup.manual_code.iter().any(|b| b.after == Some(op.id)) {
        Some("manual_code")
    } else if op.suppressed {
        Some("suppressed")
    } else if rest_sources(setup, op).is_none() {
        Some("rest_previous")
    } else {
        None
    }
}

/// The sort's items and what tells why: each unit's operations (its index
/// in the setup's list), its item, and the explicit rest sources it needs.
pub(super) struct Units {
    ops: Vec<Vec<usize>>,
    pub(super) items: Vec<SortItem>,
    pub(super) rest: Vec<Vec<usize>>,
}

/// Builds the sort's items of `units` (operation indices of `setup`, each
/// unit cut as a block), what each cuts given by `cuts`.
pub(super) fn sort_units(
    setup: &CamSetup,
    units: Vec<Vec<usize>>,
    cuts: &[sort::Cuts<'_>],
) -> Units {
    let unit_of = |id: u32| {
        units
            .iter()
            .position(|u| u.iter().any(|&o| setup.operations[o].id == id))
    };
    let tools: Vec<Vec<u32>> = units
        .iter()
        .map(|u| {
            let mut tools: Vec<u32> = Vec::new();
            for &o in u {
                let op = &setup.operations[o];
                if !op.suppressed && tools.last() != Some(&op.tool) {
                    tools.push(op.tool);
                }
            }
            tools
        })
        .collect();
    let overlap = sort::overlaps(cuts);
    let mut needs = sort::dependencies(&tools, &overlap);
    let mut rest: Vec<Vec<usize>> = vec![Vec::new(); units.len()];
    for (j, u) in units.iter().enumerate() {
        for &o in u {
            for id in rest_sources(setup, &setup.operations[o]).unwrap_or_default() {
                if let Some(i) = unit_of(id).filter(|&i| i < j) {
                    rest[j].push(i);
                    if !needs[j].contains(&i) {
                        needs[j].push(i);
                    }
                }
            }
        }
    }
    let items = tools
        .into_iter()
        .zip(needs)
        .zip(&units)
        .map(|((tools, needs), u)| SortItem {
            tools,
            needs,
            fixed: u
                .iter()
                .any(|&o| fixed_why(setup, &setup.operations[o]).is_some()),
        })
        .collect();
    Units {
        ops: units,
        items,
        rest,
    }
}

/// A pattern's operations (their `(id, program operation)`, in the setup's
/// order) ordered by tool (PT3): sorted as a setup's are, each operation a
/// unit, from where each cuts before it is copied.
pub(super) fn members_by_tool(
    setup: &CamSetup,
    members: Vec<(u32, engine::ProgramOp)>,
) -> Vec<(u32, engine::ProgramOp)> {
    let index = |id: u32| setup.operations.iter().position(|o| o.id == id);
    let Some(units) = members
        .iter()
        .map(|(id, _)| index(*id).map(|i| vec![i]))
        .collect::<Option<Vec<_>>>()
    else {
        return members;
    };
    let cuts: Vec<sort::Cuts<'_>> = members
        .iter()
        .map(|(_, op)| Some(vec![(&op.toolpath, op.tool.diameter / 2.0)]))
        .collect();
    let units = sort_units(setup, units, &cuts);
    let order = sort::by_tool(&units.items).order;
    let mut slots: Vec<Option<(u32, engine::ProgramOp)>> = members.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// Commands and queries of this file, on a document.
pub trait CamSortCommands<K: Kernel> {
    /// Sorts a mill setup's operations by tool (`cam_setup_sort_by_tool`,
    /// PT3) as one undo step: the operations computed for it (refused when
    /// one fails). Gives the tool changes before and after, whether the
    /// order changed, and each operation kept from the others of its tool
    /// (`kept`: the operation, the one it stays after, and why: `cuts_there`,
    /// `rest`, `manual_code`, `suppressed` or `rest_previous`).
    fn sort_cam_setup_by_tool(&mut self, setup: &SetupRef) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamSortCommands<K> for Document<K> {
    fn sort_cam_setup_by_tool(&mut self, setup: &SetupRef) -> Result<Value, ModelError> {
        let s = self.cam_setup_index(setup)?;
        let st = &self.state().cam.setups[s];
        if st.lathe.is_some() {
            return Err(invalid(
                "Sort by Tool sorts a mill setup's operations: a lathe setup keeps its order.",
            ));
        }
        if st.operations.len() < 2 {
            return Ok(
                json!({"changed": false, "tool_changes": 0, "tool_changes_before": 0, "kept": []}),
            );
        }
        let run: SetupRun<'_> = self.compute_cam_setup(s, None)?;
        let (program, places) = self
            .cam_program_placed(st, &run)
            .map_err(|e| invalid(format!("Sort by Tool needs the setup's toolpaths: {e}")))?;
        // The units: an operation, or a pattern's operations together.
        let mut units: Vec<Vec<usize>> = Vec::new();
        let mut i = 0;
        while i < st.operations.len() {
            match st.pattern_of(st.operations[i].id) {
                Some(p) => {
                    let members = &st.patterns[p].operations;
                    let mut unit = Vec::new();
                    while i < st.operations.len() && members.contains(&st.operations[i].id) {
                        unit.push(i);
                        i += 1;
                    }
                    units.push(unit);
                }
                None => {
                    units.push(vec![i]);
                    i += 1;
                }
            }
        }
        // Where each unit cuts: every copy of its operations as the
        // program writes them; not known when one is suppressed.
        let cuts: Vec<sort::Cuts<'_>> = units
            .iter()
            .map(|u| {
                let mut found: Vec<(&Toolpath, f64)> = Vec::new();
                for &o in u {
                    let op = &st.operations[o];
                    if op.suppressed {
                        return None;
                    }
                    for (k, place) in places.iter().enumerate() {
                        if place.id == op.id {
                            let written = &program.operations[k];
                            found.push((&written.toolpath, written.tool.diameter / 2.0));
                        }
                    }
                }
                Some(found)
            })
            .collect();
        let units = sort_units(st, units, &cuts);
        let sorted = sort::by_tool(&units.items);
        let identity: Vec<usize> = (0..units.items.len()).collect();
        let before = sort::tool_changes(&units.items, &identity);
        let after = sort::tool_changes(&units.items, &sorted.order);
        let first_id = |u: usize| st.operations[units.ops[u][0]].id;
        let kept: Vec<Value> = sorted
            .kept
            .iter()
            .map(|&(item, why)| {
                let (after, why) = match why {
                    Kept::After(a) => {
                        let why = if units.rest[item].contains(&a) {
                            "rest"
                        } else {
                            "cuts_there"
                        };
                        (a, why)
                    }
                    Kept::Fixed(f) => {
                        let why = units.ops[f]
                            .iter()
                            .find_map(|&o| fixed_why(st, &st.operations[o]))
                            .unwrap_or("manual_code");
                        (f, why)
                    }
                };
                json!({"operation": first_id(item), "after": first_id(after), "why": why})
            })
            .collect();
        let changed = sorted.order != identity;
        let result = json!({
            "changed": changed,
            "tool_changes": after,
            "tool_changes_before": before,
            "kept": kept,
        });
        if !changed {
            return Ok(result);
        }
        let mut cam = self.state().cam.clone();
        let old = std::mem::take(&mut cam.setups[s].operations);
        let mut slots: Vec<Option<CamOperation>> = old.into_iter().map(Some).collect();
        for u in &sorted.order {
            for &o in &units.ops[*u] {
                if let Some(op) = slots[o].take() {
                    cam.setups[s].operations.push(op);
                }
            }
        }
        // The time it saves (idea A4): the program's run time before, and
        // after as the sorted setup's timeline gives it (tool changes count
        // 0 s until a machine gives their time; every pattern copy counted).
        let seconds_before = run.machine.as_ref().map(|machine| {
            timeline(
                &program,
                &TimelineSettings {
                    machine: Some(&machine.machine),
                    work_origin: st.placement,
                },
            )
            .total
        });
        let id = st.id;
        let mut result = self.commit_cam(cam, "Sort CAM Operations by Tool", result)?;
        if let Some(before) = seconds_before
            && let Ok(after) = self.cam_timeline_json(&SetupRef::Id(id), None)
            && let Some(after) = after["total"].as_f64()
        {
            let round = |v: f64| (v * 1000.0).round() / 1000.0;
            result["seconds_before"] = json!(round(before));
            result["seconds_after"] = json!(round(after));
        }
        Ok(result)
    }
}
