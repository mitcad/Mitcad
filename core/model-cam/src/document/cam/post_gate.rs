// SPDX-License-Identifier: MIT
//! The post gate (hole-making plan H8): before Post Process writes a
//! milling program (`cam_post` with `check`; without it, written as
//! before) it is checked as Simulate checks it (simulation S5, on
//! the program as posted: some operations start from what the earlier ones
//! leave). Every problem Simulate finds holds the post: a rapid move into
//! the stock, a cut into the part, the shank, holder or spindle into the
//! stock, the tool into a fixture, a Deburr from below into the machine's
//! table where its place is known, a move past the machine's travel or
//! into a keep-out zone, a spindle speed or feed beyond the machine, a
//! rapid that cuts when its operation runs on its own (LK0), and a rack
//! changer's own moves into a fixture, a zone or the stock
//! ([`super::tool_changes`], on the program as posted). Nothing is
//! written then (`cam_post` answers the problems, no text); written
//! anyway, at the user's word, the program lists them at its start
//! ([`mitcad_cam::post::checks_notice`]). A program without problems is
//! written as before, to the byte.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Map, Value, json};

use super::super::{Document, ModelError, invalid};
use super::SetupRun;
use super::tool_changes::{self, PostedAs};
use crate::cam::SetupRef;
use crate::cam::simulate::{PlaybackQuery, PlaybackStart, PostGate};
use crate::kernel::Kernel;

/// What the gate finds.
#[derive(Default)]
pub(crate) struct GateChecks {
    /// The problems that hold the program.
    pub problems: Vec<Value>,
    /// What the answer says of a rack changer's moves
    /// ([`tool_changes::ChangeCheck::said`]).
    pub said: Map<String, Value>,
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamPostGateOps<K: Kernel> {
    /// The problems Simulate finds in the milling program `cam_post` writes
    /// for the setup (or its `operations`), on the gate's grid; none when
    /// it may be written. `other`: the program is not posted as Simulate
    /// takes it (another dialect or units than the setup's, only some
    /// copies): its tool changes are checked in the program itself.
    fn cam_post_checks(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
        gate: &PostGate,
        other: Option<(&SetupRun<'_>, &PostedAs<'_>)>,
    ) -> Result<GateChecks, ModelError>;
}

impl<K: Kernel> CamPostGateOps<K> for Document<K> {
    fn cam_post_checks(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
        gate: &PostGate,
        other: Option<(&SetupRun<'_>, &PostedAs<'_>)>,
    ) -> Result<GateChecks, ModelError> {
        let query = PlaybackQuery {
            setup: setup.clone(),
            resolution: gate.resolution,
            max_nodes: gate.max_nodes,
            per_mm: None,
            tolerance: None,
            session: None,
            at: None,
            operations: operations.map(<[u32]>::to_vec),
            after: operations.and(gate.after.clone()),
            start: PlaybackStart::Earlier,
            compare: None,
        };
        let (checks, rows) = self.cam_playback_problems(&query)?;
        let Some((run, posted)) = other else {
            return Ok(checks);
        };
        let Some(machine) = run.machine else {
            return Ok(checks);
        };
        // Against the setup's whole stock, whatever copies are posted.
        let setup = &self.state().cam.setups[self.cam_setup_index(setup)?];
        let sf = run.frame.as_ref().map_err(|e| invalid(e.clone()))?;
        let changes = self
            .cam_tool_change_check(setup, machine, sf, posted, &rows)
            .map_err(invalid)?;
        Ok(GateChecks {
            problems: tool_changes::with_changes(checks.problems, changes.problems),
            said: changes.said,
        })
    }
}

/// `cam_post`'s answer when the gate holds the program: the problems (as
/// `cam_playback` gives them) and in words what to do, with what the check
/// says of a rack changer's moves.
pub(super) fn blocked_json(checks: Vec<Value>, said: &Map<String, Value>) -> Value {
    let mut answer = json!({
        "blocked": true,
        "message": format!(
            "Not written: Simulate finds {} in this program. Fix {}, or write it anyway.",
            if checks.len() == 1 { "a problem".to_owned() } else { format!("{} problems", checks.len()) },
            if checks.len() == 1 { "it" } else { "them" },
        ),
        "checks": checks,
    });
    tool_changes::say(said, &mut answer);
    answer
}

/// The lines a program written anyway lists at its start: each problem's
/// words.
pub(super) fn failed_checks(checks: &[Value]) -> Vec<String> {
    checks
        .iter()
        .filter_map(|c| c["message"].as_str())
        .map(str::to_owned)
        .collect()
}
