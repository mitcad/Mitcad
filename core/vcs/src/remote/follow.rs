// SPDX-License-Identifier: MIT
//! A project following its remote by itself (mitcad#2348): the
//! application's background sync of the listed projects that are not open.
//! A fetch, then only what changes nothing of the user's: the remote's newer
//! versions taken when the project has none of its own (a fast-forward), or
//! the project's versions that wait sent when the remote has none newer.
//! Changes no version holds, versions on both sides and a state a sync does
//! not handle leave the project as it is, with the reason.

use serde::Serialize;

use super::sync::SyncCase;
use super::{Attempted, Control, FetchOutcome, PushOutcome};
use crate::{ProjectRepo, VcsError};

/// What a background sync did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowOutcome {
    /// The project and the remote have the same versions.
    #[default]
    UpToDate,
    /// The remote's newer versions were taken (a fast-forward).
    Took,
    /// The project's versions that waited were sent.
    Sent,
    /// Nothing changed: [`Followed::left`] says why.
    Left,
}

/// Why a background sync left the project as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftReason {
    /// Files of the folder have changes no version holds.
    LocalChanges,
    /// Both sides have versions, and files changed on both: a sync asks
    /// what to keep.
    Conflict,
    /// Both sides have versions (a sync replays the project's after the
    /// remote's).
    Diverged,
    /// A state a sync does not handle (a merge in progress, another
    /// history): [`Followed::reason`].
    Unsupported,
    /// Taking or sending is turned off (`take`, `send`).
    Off,
}

/// The answer of [`ProjectRepo::follow_remote`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Followed {
    pub outcome: FollowOutcome,
    pub left: Option<LeftReason>,
    /// The reason in words, for people and the log.
    pub reason: Option<String>,
    /// Versions taken and sent.
    pub taken: usize,
    pub sent: usize,
    /// The paths the versions taken changed in the folder.
    pub changed_paths: Vec<String>,
    /// Paths with changes no version holds (the B-rep store left out).
    pub uncommitted: Vec<String>,
    pub fetch: Option<FetchOutcome>,
    pub push: Option<PushOutcome>,
    /// Afterwards, by the remote-tracking reference.
    pub ahead: Option<usize>,
    pub behind: Option<usize>,
}

impl ProjectRepo {
    /// Fetches, then takes the remote's newer versions when the project has
    /// none of its own and no changes no version holds (`take`), or sends
    /// the project's versions when the remote has none newer (`send`);
    /// anything else leaves the project as it was, with the reason. A
    /// failure of the fetch or the push (the network, signing in) is the
    /// error, nothing changed by it.
    pub fn follow_remote(
        &self,
        take: bool,
        send: bool,
        control: Option<&Control>,
    ) -> Result<Followed, VcsError> {
        let plan = self.sync_plan(true, control)?;
        let mut followed = Followed {
            uncommitted: plan.uncommitted.clone(),
            fetch: plan.fetch.clone(),
            ..Followed::default()
        };
        let left = |followed: &mut Followed, why: LeftReason, words: String| {
            followed.outcome = FollowOutcome::Left;
            followed.left = Some(why);
            followed.reason = Some(words);
        };
        match plan.case {
            SyncCase::UpToDate => {}
            _ if !plan.uncommitted.is_empty() => left(
                &mut followed,
                LeftReason::LocalChanges,
                format!(
                    "local changes: {} {} changes no version holds",
                    plan.uncommitted.join(", "),
                    if plan.uncommitted.len() == 1 {
                        "has"
                    } else {
                        "have"
                    }
                ),
            ),
            SyncCase::FastForward if take => {
                if let Some(forward) = self.fast_forward(control)? {
                    followed.outcome = FollowOutcome::Took;
                    followed.taken = plan.behind;
                    followed.changed_paths = forward.changed_paths;
                    self.record(Attempted::Sync, None);
                }
            }
            SyncCase::Push if send => {
                let pushed = self.push(control)?;
                if pushed.pushed {
                    followed.outcome = FollowOutcome::Sent;
                    followed.sent = pushed.versions.unwrap_or(plan.ahead);
                }
                followed.push = Some(pushed);
            }
            SyncCase::FastForward | SyncCase::Push => left(
                &mut followed,
                LeftReason::Off,
                "turned off in the project's settings".to_owned(),
            ),
            SyncCase::Replay if !plan.conflicts.is_empty() => left(
                &mut followed,
                LeftReason::Conflict,
                format!(
                    "conflict: {} changed here and on the remote, Sync asks what to keep",
                    plan.conflicts
                        .iter()
                        .map(|conflict| conflict.path.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ),
            SyncCase::Replay => left(
                &mut followed,
                LeftReason::Diverged,
                "the remote diverged: versions here and on the remote, Sync combines them"
                    .to_owned(),
            ),
            SyncCase::Unsupported => left(
                &mut followed,
                LeftReason::Unsupported,
                plan.reason
                    .clone()
                    .unwrap_or_else(|| "a state a sync does not handle".to_owned()),
            ),
        }
        let (_, upstream) = self.current_upstream(&self.fresh()?)?;
        (followed.ahead, followed.behind) =
            super::ahead_behind(&self.fresh()?, &upstream.tracking())?;
        Ok(followed)
    }
}
