// SPDX-License-Identifier: MIT
//! Copy and Paste of operations and setups (ideas C2 and C2b, docs/cam.md):
//! `cam_operations_paste` and `cam_setup_paste` put copies of operations,
//! or of a whole setup, into the design as one undo step, from this design
//! or from another one. Copies made together keep following each other
//! ([`NewIds`]); one whose followed operation did not come along follows
//! none, and the answer names it. `cam_operation_duplicate` makes its copy
//! here too.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::{duplicate_name, setup_tool, templates};
use crate::cam::copied::{CopiedOperations, CopiedSetup, LeftOfSetup, NewIds};
use crate::cam::{
    CamMachine, CamOperation, CamState, MAX_OPERATIONS, MAX_SETUPS, SetupRef, check_dialect,
};
use crate::kernel::Kernel;

/// The copies a paste made, and what the user has to do for them.
#[derive(Default)]
pub(crate) struct Pasted {
    ids: NewIds,
    /// The copies' ids, in their order.
    pub(super) made: Vec<u32>,
    /// By name: the operation to follow is to be chosen.
    follows_none: Vec<String>,
    /// By name: picks stayed in the other design (a setup's toolpath
    /// patterns after its operations), or the points profile followed in
    /// the other setup.
    needs_picks: Vec<String>,
    /// By name: holding tabs at picked positions stayed there.
    needs_tabs: Vec<String>,
    /// By name: not pasted, as they cut a Router Edge of the other design.
    left_out: Vec<String>,
    /// By name: a setup's toolpath patterns not pasted, as the axis they go
    /// round was not found in the other design.
    patterns_left_out: Vec<String>,
}

impl Pasted {
    fn json(self, setup: u32) -> Value {
        json!({
            "setup": setup,
            "operations": self.made,
            "follows_none": self.follows_none,
            "needs_picks": self.needs_picks,
            "needs_tabs": self.needs_tabs,
            "left_out": self.left_out,
            "patterns_left_out": self.patterns_left_out,
        })
    }

    /// Points the copies in the setup `target` at each other. A copy
    /// `beside` its original keeps following an operation of that setup.
    fn follow(&mut self, cam: &mut CamState, target: usize, beside: bool) {
        let operations = &mut cam.setups[target].operations;
        let there: Vec<u32> = operations.iter().map(|o| o.id).collect();
        for op in operations.iter_mut().filter(|o| self.made.contains(&o.id)) {
            if self.ids.follow(op, |own| beside && there.contains(&own)) {
                self.follows_none.push(op.name.clone());
            }
        }
    }
}

/// Refuses one operation more in a full setup.
fn check_room(cam: &CamState, target: usize) -> Result<(), ModelError> {
    if cam.setups[target].operations.len() >= MAX_OPERATIONS {
        return Err(invalid(format!(
            "A setup has at most {MAX_OPERATIONS} operations."
        )));
    }
    Ok(())
}

/// Commands and queries of this file, on a document.
pub trait CamPasteCommands<K: Kernel> {
    /// Puts copies of operations into `setup` from `index` on, last when
    /// left out (`cam_operations_paste`): this design's, in the order their
    /// setups have them, or another design's in the order given; `machine`
    /// is put into the design first (`cam_machine_put`), with the tools
    /// they cut with. One undo step. Returns the setup's id, the copies'
    /// ids, and by name what is left to do.
    fn paste_cam_operations(
        &mut self,
        copied: CopiedOperations,
        setup: &SetupRef,
        index: Option<usize>,
        machine: Option<CamMachine>,
    ) -> Result<Value, ModelError>;

    /// Makes a copy of a setup with its operations, toolpath patterns and
    /// manual G-code, last among the setups (`cam_setup_paste`): one of
    /// this design whole, one of another design without what it names there
    /// ([`crate::cam::CamSetup::leave_design`]), `machine` put into the
    /// design first. `name`: the copy's; the next free one when left out.
    /// One undo step; the answer as [`Self::paste_cam_operations`]'s.
    fn paste_cam_setup(
        &mut self,
        copied: CopiedSetup,
        name: Option<&str>,
        machine: Option<CamMachine>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamPasteCommands<K> for Document<K> {
    fn paste_cam_operations(
        &mut self,
        copied: CopiedOperations,
        setup: &SetupRef,
        index: Option<usize>,
        machine: Option<CamMachine>,
    ) -> Result<Value, ModelError> {
        let target = self.cam_setup_index(setup)?;
        let mut cam = self.state().cam.clone();
        if let Some(mut machine) = machine {
            if matches!(copied, CopiedOperations::Elsewhere(_)) {
                machine.leave_design();
            }
            self.keep_cam_machine(&mut cam, machine)?;
        }
        let index = index.unwrap_or(usize::MAX);
        let pasted = match copied {
            CopiedOperations::Here(mut ids) => {
                // In their setups' order: a rest machining after the
                // operation it follows, whichever was chosen first.
                ids.sort_by_key(|id| cam.find_operation(*id));
                self.copy_cam_operations(&mut cam, &ids, target, Some(index), false)?
            }
            CopiedOperations::Elsewhere(operations) => {
                self.bring_cam_operations(&mut cam, operations, target, index, false)?
            }
        };
        if pasted.made.is_empty() {
            return Err(invalid(if pasted.left_out.is_empty() {
                "Choose the operations to paste."
            } else {
                "The operations cut Router Edges of the design they were copied in: there is nothing to paste here."
            }));
        }
        let answer = pasted.json(cam.setups[target].id);
        self.commit_cam(cam, "Paste CAM Operations", answer)
    }

    fn paste_cam_setup(
        &mut self,
        copied: CopiedSetup,
        name: Option<&str>,
        machine: Option<CamMachine>,
    ) -> Result<Value, ModelError> {
        let (mut own, here) = match copied {
            CopiedSetup::Here(setup) => {
                let index = self.cam_setup_index(&setup)?;
                (self.state().cam.setups[index].clone(), true)
            }
            CopiedSetup::Elsewhere(setup) => (*setup, false),
        };
        let mut cam = self.state().cam.clone();
        if let Some(mut machine) = machine {
            if !here {
                machine.leave_design();
            }
            self.keep_cam_machine(&mut cam, machine)?;
        }
        if cam.setups.len() >= MAX_SETUPS {
            return Err(invalid(format!(
                "A design has at most {MAX_SETUPS} setups."
            )));
        }
        let mut left = LeftOfSetup::default();
        if !here {
            check_dialect(own.dialect.as_deref()).map_err(invalid)?;
            left = own.leave_design();
        }
        // A copy of a nest's sheet is a setup of its own.
        own.nest = None;
        let mut copy = own.clone();
        copy.id = cam.take_id();
        copy.name = match name {
            Some(name) => name.trim().to_owned(),
            None => templates::free_setup_name(&cam, &own.name),
        };
        copy.operations.clear();
        copy.patterns.clear();
        copy.manual_code.clear();
        let id = copy.id;
        cam.setups.push(copy);
        let target = cam.setups.len() - 1;
        let mut pasted = if here {
            let ids: Vec<u32> = own.operations.iter().map(|o| o.id).collect();
            self.copy_cam_operations(&mut cam, &ids, target, Some(usize::MAX), true)?
        } else {
            let operations = std::mem::take(&mut own.operations);
            self.bring_cam_operations(&mut cam, operations, target, usize::MAX, true)?
        };
        pasted.left_out = left.operations;
        pasted.needs_picks.extend(left.patterns.directions);
        pasted.patterns_left_out = left.patterns.gone;
        pasted
            .ids
            .bring_patterns_and_code(&own, &mut cam.setups[target]);
        self.check_cam_setup(&cam, &cam.setups[target])?;
        self.commit_cam(cam, "Paste CAM Setup", pasted.json(id))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamPasteOps<K: Kernel> {
    /// Copies of this design's `operations` in the setup `target` of `cam`,
    /// one after the other from `index` on (past the end: last; none: each
    /// right after its operation). Into another setup each is checked as a
    /// move into it is (its tool on that setup's machine, the flips), is in
    /// no pattern and leaves its points profile behind, unless its whole
    /// setup is copied with its profiles (`whole`); a copy right after its
    /// operation in a pattern is in the pattern too (PT1).
    fn copy_cam_operations(
        &self,
        cam: &mut CamState,
        operations: &[u32],
        target: usize,
        index: Option<usize>,
        whole: bool,
    ) -> Result<Pasted, ModelError>;

    /// Another design's `operations` in the setup `target` of `cam`, one
    /// after the other from `index` on (past the end: last). What names
    /// something of their own design stays there: picks, operations that
    /// did not come along, a points profile unless its setup came too
    /// (`whole`); an operation that cuts a Router Edge is left out.
    fn bring_cam_operations(
        &self,
        cam: &mut CamState,
        operations: Vec<CamOperation>,
        target: usize,
        index: usize,
        whole: bool,
    ) -> Result<Pasted, ModelError>;
}

impl<K: Kernel> CamPasteOps<K> for Document<K> {
    fn copy_cam_operations(
        &self,
        cam: &mut CamState,
        operations: &[u32],
        target: usize,
        index: Option<usize>,
        whole: bool,
    ) -> Result<Pasted, ModelError> {
        let mut pasted = Pasted::default();
        let mut at = index;
        for &operation in operations {
            let (s, o) = cam
                .find_operation(operation)
                .ok_or_else(|| invalid("There is no such CAM operation."))?;
            check_room(cam, target)?;
            let mut copy = cam.setups[s].operations[o].clone();
            copy.name = duplicate_name(cam, &copy.name);
            copy.id = cam.take_id();
            copy.generated = None;
            copy.threads_told = copy.kind.selects_by_thread();
            let id = copy.id;
            if target != s {
                if !whole && copy.leave_profile() {
                    pasted.needs_picks.push(copy.name.clone());
                }
                self.check_cam_operation(cam, &cam.setups[target], &copy)?;
                self.cam_check_flips(&cam.setups[target], &copy)?;
            }
            let right_after = target == s && at.is_none_or(|i| i == o + 1);
            if right_after && let Some(p) = cam.setups[s].pattern_of(operation) {
                cam.setups[s].patterns[p].operations.push(id);
            }
            let list = &mut cam.setups[target].operations;
            let to = at.unwrap_or(o + 1).min(list.len());
            list.insert(to, copy);
            at = at.map(|i| i.saturating_add(1));
            pasted.ids.add(operation, id);
            pasted.made.push(id);
        }
        pasted.follow(cam, target, true);
        cam.setups[target].check_patterns_together().map_err(|e| {
            invalid(format!(
                "{e} Paste it before or after the pattern's operations."
            ))
        })?;
        Ok(pasted)
    }

    fn bring_cam_operations(
        &self,
        cam: &mut CamState,
        operations: Vec<CamOperation>,
        target: usize,
        index: usize,
        whole: bool,
    ) -> Result<Pasted, ModelError> {
        let mut pasted = Pasted::default();
        let mut at = index;
        for mut op in operations {
            if op.cuts_router_edge() {
                pasted.left_out.push(op.name);
                continue;
            }
            check_room(cam, target)?;
            let mut left = op.leave_picks();
            if !whole {
                left.picks |= op.leave_profile();
            }
            let own = op.id;
            op.id = cam.take_id();
            op.generated = None;
            op.threads_told = op.kind.selects_by_thread();
            let taken = cam
                .setups
                .iter()
                .flat_map(|s| &s.operations)
                .any(|o| o.name.trim().eq_ignore_ascii_case(op.name.trim()));
            if taken {
                op.name = duplicate_name(cam, &op.name);
            }
            op.kind
                .settle_turn_cycle(setup_tool(cam, &cam.setups[target], op.tool));
            self.check_cam_operation(cam, &cam.setups[target], &op)?;
            if left.picks {
                pasted.needs_picks.push(op.name.clone());
            }
            if left.tabs {
                pasted.needs_tabs.push(op.name.clone());
            }
            pasted.ids.add(own, op.id);
            pasted.made.push(op.id);
            let list = &mut cam.setups[target].operations;
            let to = at.min(list.len());
            list.insert(to, op);
            at = to + 1;
        }
        pasted.follow(cam, target, false);
        cam.setups[target].check_patterns_together().map_err(|e| {
            invalid(format!(
                "{e} Paste it before or after the pattern's operations."
            ))
        })?;
        Ok(pasted)
    }
}
