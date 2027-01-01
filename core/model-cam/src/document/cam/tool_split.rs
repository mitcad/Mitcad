// SPDX-License-Identifier: MIT
//! Split output by tool (mitcad#8006, `cam_post_split`): a milling setup's
//! operations as one program per tool, for a machine whose tool is changed
//! and its Z zero set between programs. This is the plan alone: which
//! operations go into which file and which files run before it. Each file is
//! then posted by `cam_post` with those `operations` and that `after`, so
//! it is a program like any other, with the post's own start and end.
//!
//! A file holds every operation of its tool, in the setup's order. The files
//! run in the order of each tool's first use, except where one has to wait
//! for a later one: no operation runs before one it depends on, by the rules
//! of Sort by Tool ([`super::sort`]). Where two files wait for each other
//! there is no such order, and the plan is refused with the operations named.
//! A suppressed operation is in no file and holds none back, as nothing is
//! cut by it.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::sort::{fixed_why, sort_units};
use crate::cam::engine::Toolpath;
use crate::cam::engine::sort::Cuts;
use crate::cam::{CamOperation, SetupRef};
use crate::kernel::Kernel;

/// Two operations of different tools, by their places in the list: the
/// second has to run after the first.
type Wait = (usize, usize);

/// The files' tools in the order they run, `tools` the operations' and
/// `needs` the earlier operations each has to run after: the tool used
/// first whose file waits for none that is left. Else the waits that go
/// round in a circle.
fn file_order(tools: &[u32], needs: &[Vec<usize>]) -> Result<Vec<u32>, Vec<Wait>> {
    let mut left: Vec<u32> = Vec::new();
    for tool in tools {
        if !left.contains(tool) {
            left.push(*tool);
        }
    }
    let wait_of = |file: u32, left: &[u32]| -> Option<Wait> {
        (0..tools.len())
            .filter(|&op| tools[op] == file)
            .find_map(|op| {
                let other =
                    |&&before: &&usize| tools[before] != file && left.contains(&tools[before]);
                needs[op]
                    .iter()
                    .rev()
                    .find(other)
                    .map(|&before| (before, op))
            })
    };
    let mut order = Vec::new();
    while !left.is_empty() {
        if let Some(at) = left.iter().position(|&f| wait_of(f, &left).is_none()) {
            order.push(left.remove(at));
            continue;
        }
        // Every file left waits for another one: from file to file until
        // one comes back.
        let mut met: Vec<u32> = Vec::new();
        let mut waits: Vec<Wait> = Vec::new();
        let mut file = left[0];
        while let Some(wait) = wait_of(file, &left) {
            met.push(file);
            waits.push(wait);
            file = tools[wait.0];
            if let Some(from) = met.iter().position(|&f| f == file) {
                waits.drain(..from);
                break;
            }
        }
        waits.sort_by_key(|&(_, op)| op);
        return Err(waits);
    }
    Ok(order)
}

/// Commands and queries of this file, on a document.
pub trait CamToolSplitCommands<K: Kernel> {
    /// The `cam_post_split` query: the programs of a milling setup, one per
    /// tool, in the order they run: `{setup, files: [{number, tool,
    /// operations, names, after}]}`, `operations` and `after` as `cam_post`
    /// takes them. Of `copies` of its patterns only, as `cam_post`. One
    /// tool: every operation of the setup, so the whole program. Refused
    /// for a lathe setup, while an operation fails, and when no order of the
    /// files keeps every operation after those it depends on.
    fn cam_post_split_json(
        &self,
        setup: &SetupRef,
        copies: Option<&[u32]>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamToolSplitCommands<K> for Document<K> {
    fn cam_post_split_json(
        &self,
        setup: &SetupRef,
        copies: Option<&[u32]>,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let whole = &self.state().cam.setups[index];
        if self.cam_on_lathe(whole) {
            return Err(invalid(
                "Split output by tool is for a milling setup: post a lathe setup whole.",
            ));
        }
        let placed = match copies {
            Some(copies) => Some(
                whole
                    .with_only_copies(copies, |pattern| self.cam_pattern_count(whole, pattern))
                    .map_err(invalid)?,
            ),
            None => None,
        };
        let setup = placed.as_ref().unwrap_or(whole);
        let run = self.compute_cam_setup(index, None)?;
        let (program, places) = self.cam_program_placed(setup, &run).map_err(invalid)?;
        let active: Vec<usize> = (0..setup.operations.len())
            .filter(|&i| !setup.operations[i].suppressed)
            .collect();
        let op = |at: usize| -> &CamOperation { &setup.operations[active[at]] };
        let tools: Vec<u32> = (0..active.len()).map(|at| op(at).tool).collect();
        // Where each operation cuts, on every copy.
        let cuts: Vec<Cuts<'_>> = (0..active.len())
            .map(|at| {
                let written = places.iter().zip(&program.operations);
                let own = written.filter(|(place, _)| place.id == op(at).id);
                let paths: Vec<(&Toolpath, f64)> = own
                    .map(|(_, w)| (&w.toolpath, w.tool.diameter / 2.0))
                    .collect();
                Some(paths)
            })
            .collect();
        let units = sort_units(setup, active.iter().map(|&i| vec![i]).collect(), &cuts);
        let items = &units.items;
        // Nothing moves past a fixed one: it comes after all before it, and
        // all after it wait for it.
        let needs: Vec<Vec<usize>> = (0..items.len())
            .map(|j| {
                (0..j)
                    .filter(|i| items[j].needs.contains(i) || items[j].fixed || items[*i].fixed)
                    .collect()
            })
            .collect();
        let order = file_order(&tools, &needs).map_err(|waits| {
            let said: Vec<String> = waits
                .iter()
                .map(|&(before, after)| {
                    let why = if units.rest[after].contains(&before) {
                        "it machines what that one leaves"
                    } else if items[after].needs.contains(&before) {
                        "both cut in the same place"
                    } else if [before, after]
                        .iter()
                        .any(|&at| fixed_why(setup, op(at)) == Some("manual_code"))
                    {
                        "nothing moves past manual G-code"
                    } else {
                        "nothing moves past a rest machining of the previous operations"
                    };
                    format!(
                        "{} (T{}) has to run after {} (T{}), as {why}",
                        op(after).name,
                        tools[after],
                        op(before).name,
                        tools[before],
                    )
                })
                .collect();
            invalid(format!(
                "One program per tool has no order that works: {}. Post the setup whole, or change \
                 the order or the tools of these operations.",
                said.join("; ")
            ))
        })?;
        let mut before: Vec<u32> = Vec::new();
        let mut files: Vec<Value> = Vec::new();
        for (k, tool) in order.iter().enumerate() {
            let own: Vec<&CamOperation> = (0..active.len())
                .map(op)
                .filter(|o| o.tool == *tool)
                .collect();
            // One tool: the setup's whole program, whatever is suppressed.
            let ids: Vec<u32> = if order.len() == 1 {
                setup.operations.iter().map(|o| o.id).collect()
            } else {
                own.iter().map(|o| o.id).collect()
            };
            let names: Vec<&str> = own.iter().map(|o| o.name.as_str()).collect();
            files.push(json!({
                "number": k + 1,
                "tool": tool,
                "operations": ids,
                "names": names,
                "after": before,
            }));
            before.extend(ids);
        }
        Ok(json!({"setup": setup.id, "files": files}))
    }
}
