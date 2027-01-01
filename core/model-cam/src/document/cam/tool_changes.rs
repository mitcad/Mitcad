// SPDX-License-Identifier: MIT
//! A rack changer's own moves checked (mitcad#6620, docs/cam.md "Tool
//! changers"): on a machine whose program drives its changer (a `macro`
//! one) the posted program is read back, and the tool, its holder and the
//! spindle are swept along the changer's lines and the travel after each
//! change, against the setup's fixtures, the machine's keep-out zones and
//! the stock ([`crate::cam::engine::check_tool_changes`]). The contacts are
//! problems of `kind` `tool_change` at the start of the operation the
//! change is for, in Simulate (`cam_playback`) and in the check before
//! Post Process ([`super::post_gate`]).
//!
//! What cannot be checked is said, never counted as checked: without the
//! setup's place on the machine `spatial_checks_skipped` is true, and
//! `tool_changes_not_checked` says why in words, as it does for a program
//! that cannot be written or read back, and for the changes with a move from
//! where the program does not say the spindle is (mitcad#6865: the first
//! change's way to the rack, a change after manual G-code, a T line where
//! the controller changes the tool on T alone, mitcad#6883), beside the
//! contacts of the moves that were checked. A manual or a controller's
//! changer moves by itself: nothing is checked and nothing said.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Map, Value, json};

use super::super::Document;
use super::patterns::{ProgramPlace, placed_box, placed_mesh};
use super::{SetupFrame, SetupRun};
use crate::cam::engine::machine::Bounds;
use crate::cam::engine::{
    self, CollisionOptions, Obstacle, Placement, PostSettings, Posted, Program, ToolChanger,
    UncheckedMove, UnknownPosition, check_tool_changes_per_operation,
};
use crate::cam::{CamMachine, CamSetup};
use crate::kernel::Kernel;

/// The `kind` of a tool change's problem.
pub(super) const TOOL_CHANGE: &str = "tool_change";

/// How closely a round bar is meshed for the check (mm).
const BAR_DEVIATION: f64 = 0.05;

/// Why the moves are not checked in a setup without a place on the machine.
const NO_PLACE: &str = "The tool changer's moves were not checked: set the work zero's machine \
                        position in the setup to check them.";

/// A milling program as it is posted.
pub(crate) struct PostedAs<'a> {
    pub program: &'a Program,
    /// Where each of its operations comes from.
    pub places: &'a [ProgramPlace],
    pub dialect: &'a str,
    pub settings: &'a PostSettings,
}

/// What the check of a program's tool changes gives.
#[derive(Default)]
pub(crate) struct ChangeCheck {
    /// The contacts, as `cam_playback`'s `problems`.
    pub problems: Vec<Value>,
    /// What the answer says of the check: `spatial_checks_skipped`, and
    /// `tool_changes_not_checked` when it, or a part of it, was not made;
    /// empty for a changer the program does not drive.
    pub said: Map<String, Value>,
}

impl ChangeCheck {
    fn new(skipped: bool, why: Option<String>) -> ChangeCheck {
        let mut said = Map::new();
        said.insert("spatial_checks_skipped".to_owned(), json!(skipped));
        if let Some(why) = why {
            said.insert("tool_changes_not_checked".to_owned(), json!(why));
        }
        ChangeCheck {
            problems: Vec::new(),
            said,
        }
    }

    fn not_read(why: &str) -> ChangeCheck {
        ChangeCheck::new(
            false,
            Some(format!("The tool changer's moves were not checked: {why}")),
        )
    }
}

/// The changes with a move that was not checked, in words: a line for each
/// reason, with the operations its changes are for.
fn partly(unchecked: &[UncheckedMove], program: &Program) -> Option<String> {
    let mut lines = Vec::new();
    for why in [
        UnknownPosition::ProgramStart,
        UnknownPosition::ManualCode,
        UnknownPosition::Command,
    ] {
        let mut names: Vec<&str> = Vec::new();
        for op in unchecked
            .iter()
            .filter(|m| m.why == why)
            .filter_map(|m| program.operations.get(m.operation))
        {
            if !names.contains(&op.name.as_str()) {
                names.push(&op.name);
            }
        }
        if names.is_empty() {
            continue;
        }
        let names = names.join(", ");
        lines.push(match why {
            UnknownPosition::ProgramStart => format!(
                "Not all of the tool changer's moves before {names} were checked: where the \
                 spindle is at the start of the program is not known."
            ),
            UnknownPosition::ManualCode => format!(
                "Not all of the tool changer's moves before {names} were checked: where the \
                 spindle is after manual G-code is not known."
            ),
            UnknownPosition::Command => format!(
                "Not all of the tool changer's moves before {names} were checked: where the \
                 spindle goes in a home move, a probing move, a tool change command or a \
                 subprogram is not known."
            ),
        });
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// What an answer says of the check, taken out of a session's header.
pub(super) fn said_in(header: &Value) -> Map<String, Value> {
    ["spatial_checks_skipped", "tool_changes_not_checked"]
        .iter()
        .filter_map(|key| Some(((*key).to_owned(), header.get(*key)?.clone())))
        .collect()
}

/// Adds what the check says to an answer.
pub(super) fn say(said: &Map<String, Value>, answer: &mut Value) {
    if let Value::Object(map) = answer {
        for (key, value) in said {
            map.insert(key.clone(), value.clone());
        }
    }
}

/// The problems with these of the tool changes in place of any they have,
/// in the program's order: a change's before its operation's own.
pub(super) fn with_changes(problems: Vec<Value>, changes: Vec<Value>) -> Vec<Value> {
    let mut out = changes;
    out.extend(problems.into_iter().filter(|p| p["kind"] != TOOL_CHANGE));
    out.sort_by_key(|p| p["index"].as_u64());
    out
}

/// The dialect a setup is posted with unless another is asked: its own,
/// else its machine's controller.
pub(super) fn dialect_of(setup: &CamSetup, machine: &CamMachine) -> String {
    setup
        .dialect
        .clone()
        .unwrap_or_else(|| machine.machine.controller.clone())
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamToolChangesOps<K: Kernel> {
    /// The tool changes of the program Simulate plays, posted as the setup
    /// is; `rows` are the session's operations (`id`, `copy`, `first`,
    /// `moves`).
    fn cam_simulated_changes(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        sf: &SetupFrame,
        program: &Program,
        places: &[ProgramPlace],
        rows: &[Value],
    ) -> Result<ChangeCheck, String>;

    /// The tool changes of a posted program of the setup (the module's
    /// documentation), told at the operations' places in Simulate (`rows`).
    fn cam_tool_change_check(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        sf: &SetupFrame,
        posted: &PostedAs<'_>,
        rows: &[Value],
    ) -> Result<ChangeCheck, String>;

    /// The setup's stock whole, at each of its places, and its fixtures, in
    /// its work coordinates.
    fn cam_setup_obstacles(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
    ) -> Result<Vec<Obstacle>, String>;

    /// The program as `cam_post` writes it, with the lines of its tool
    /// changes; why it cannot be written, in words.
    fn cam_posted_lines(
        &self,
        machine: &CamMachine,
        posted: &PostedAs<'_>,
    ) -> Result<Posted, String>;
}

impl<K: Kernel> CamToolChangesOps<K> for Document<K> {
    fn cam_setup_obstacles(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
    ) -> Result<Vec<Obstacle>, String> {
        let mut obstacles: Vec<Obstacle> = self
            .cam_stock_places(setup, sf)?
            .iter()
            .map(|place| {
                if let Some(bar) = sf.round_bar() {
                    let mesh = placed_mesh(&bar.mesh(BAR_DEVIATION), &[*place]);
                    return Obstacle::stock_mesh(mesh);
                }
                if place.turns() {
                    return Obstacle::stock_mesh(placed_box(*place, sf.stock_min, sf.stock_max));
                }
                let s = place.shift;
                let at = |p: [f64; 3]| [p[0] + s[0], p[1] + s[1], p[2]];
                Obstacle::stock_box(Bounds {
                    min: at(sf.stock_min),
                    max: at(sf.stock_max),
                })
            })
            .collect();
        obstacles.extend(
            self.cam_fixture_meshes(setup, sf)?
                .into_iter()
                .map(|f| Obstacle::fixture(&format!("the fixture {}", f.name), f.mesh)),
        );
        Ok(obstacles)
    }

    fn cam_simulated_changes(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        sf: &SetupFrame,
        program: &Program,
        places: &[ProgramPlace],
        rows: &[Value],
    ) -> Result<ChangeCheck, String> {
        let Some(machine) = run.machine else {
            return Ok(ChangeCheck::default());
        };
        let dialect = dialect_of(setup, machine);
        let settings = Self::cam_post_settings(setup);
        let posted = PostedAs {
            program,
            places,
            dialect: &dialect,
            settings: &settings,
        };
        self.cam_tool_change_check(setup, machine, sf, &posted, rows)
    }

    fn cam_tool_change_check(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        sf: &SetupFrame,
        posted: &PostedAs<'_>,
        rows: &[Value],
    ) -> Result<ChangeCheck, String> {
        if !matches!(machine.machine.tool_changer, ToolChanger::Macro(_)) {
            return Ok(ChangeCheck::default());
        }
        let Some(work_origin) = setup.placement else {
            return Ok(ChangeCheck::new(true, Some(NO_PLACE.to_owned())));
        };
        let placement = Placement { work_origin };
        let written = match self.cam_posted_lines(machine, posted) {
            Ok(written) => written,
            Err(why) => return Ok(ChangeCheck::not_read(&why)),
        };
        // The stock whole, at each of its places: a change runs above it.
        let mut obstacles = self.cam_setup_obstacles(setup, sf)?;
        obstacles.extend(Obstacle::zones(&machine.machine, &placement));
        let models = self.cam_spindle_models(machine, posted.program);
        let report = match check_tool_changes_per_operation(
            posted.program,
            &machine.machine,
            &placement,
            &models,
            &obstacles,
            &written,
            &CollisionOptions::default(),
        ) {
            Ok(report) => report,
            Err(e) => return Ok(ChangeCheck::not_read(&e.message)),
        };
        let mut check = ChangeCheck::new(false, partly(&report.unchecked, posted.program));
        let number = |row: &Value, key: &str| row[key].as_u64().unwrap_or(0);
        let moves = rows
            .last()
            .map_or(0, |r| number(r, "first") + number(r, "moves"));
        let mut told: Vec<(usize, String)> = Vec::new();
        for c in report.collisions {
            // Two copies of the stock are one in words.
            if told
                .iter()
                .any(|(op, message)| *op == c.operation && *message == c.message)
            {
                continue;
            }
            let place = posted.places.get(c.operation);
            // Where the operation starts in Simulate; one without moves
            // where the next one does.
            let index = rows
                .iter()
                .find(|r| {
                    place.is_some_and(|p| {
                        r["id"].as_u64() == Some(u64::from(p.id))
                            && r["copy"].as_u64() == p.copy.map(u64::from)
                    })
                })
                .map_or(0, |r| number(r, "first"))
                .min(moves.saturating_sub(1));
            check.problems.push(json!({
                "kind": TOOL_CHANGE,
                "message": c.message,
                "operation": place.map(|p| p.id),
                "move": 0,
                "index": index,
                "last": index,
                "at": c.at,
                "depth": null,
                "change": c.change,
            }));
            told.push((c.operation, c.message));
        }
        Ok(check)
    }

    fn cam_posted_lines(
        &self,
        machine: &CamMachine,
        posted: &PostedAs<'_>,
    ) -> Result<Posted, String> {
        let machine = Some(&machine.machine);
        let mine = self
            .cam_my_post(posted.dialect, false)
            .map_err(|e| e.to_string())?;
        let written = match mine {
            Some((post, _)) => {
                let template = post
                    .milling
                    .as_ref()
                    .ok_or_else(|| "This post of your own is no milling post.".to_owned())?;
                engine::my_post::post_milling_with_lines(
                    posted.program,
                    template,
                    &post.base,
                    posted.settings,
                    machine,
                )
            }
            None => {
                let dialect = engine::dialect(posted.dialect).ok_or_else(|| {
                    "MitCad does not write G-code for that controller.".to_owned()
                })?;
                engine::post_with_lines(posted.program, dialect.as_ref(), posted.settings, machine)
            }
        };
        written.map_err(|e| e.message)
    }
}
