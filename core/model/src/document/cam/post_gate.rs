// SPDX-License-Identifier: MIT
//! The post gate (hole-making plan H8): before Post Process writes a
//! milling program (`cam_post` with `check`; without it, written as
//! before) it is checked as Simulate checks it (simulation S5, on
//! the program as posted: some operations start from what the earlier ones
//! leave). Every problem Simulate finds holds the post: a rapid move into
//! the stock, a cut into the part, the shank, holder or spindle into the
//! stock, the tool into a fixture, a move past the machine's travel or
//! into a keep-out zone, a spindle speed or feed beyond the machine, and a
//! rapid that cuts when its operation runs on its own (LK0). Nothing is
//! written then (`cam_post` answers the problems, no text); written
//! anyway, at the user's word, the program lists them at its start
//! ([`mitcad_cam::post::checks_notice`]). A program without problems is
//! written as before, to the byte.

use serde_json::{Value, json};

use super::super::{Document, ModelError};
use crate::cam::SetupRef;
use crate::cam::simulate::{PlaybackQuery, PlaybackStart, PostGate};
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// The problems Simulate finds in the milling program `cam_post` writes
    /// for the setup (or its `operations`), on the gate's grid; none when
    /// it may be written.
    pub(super) fn cam_post_checks(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
        gate: &PostGate,
    ) -> Result<Vec<Value>, ModelError> {
        let query = PlaybackQuery {
            setup: setup.clone(),
            resolution: gate.resolution,
            max_nodes: gate.max_nodes,
            tolerance: None,
            session: None,
            at: None,
            operations: operations.map(<[u32]>::to_vec),
            start: PlaybackStart::Earlier,
            compare: None,
        };
        self.cam_playback_problems(&query)
    }
}

/// `cam_post`'s answer when the gate holds the program: the problems (as
/// `cam_playback` gives them) and in words what to do.
pub(super) fn blocked_json(checks: Vec<Value>) -> Value {
    json!({
        "blocked": true,
        "message": format!(
            "Not written: Simulate finds {} in this program. Fix {}, or write it anyway.",
            if checks.len() == 1 { "a problem".to_owned() } else { format!("{} problems", checks.len()) },
            if checks.len() == 1 { "it" } else { "them" },
        ),
        "checks": checks,
    })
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
