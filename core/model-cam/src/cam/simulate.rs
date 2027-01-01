// SPDX-License-Identifier: MIT
//! What the `cam_simulate` query asks (mitcad#1013, phase 3;
//! `document/cam/simulate.rs`): a setup's program cut out of its stock on
//! a height map (`mitcad_cam::stock`), up to a move or to the end, with
//! snapshots along the way, and the material left over the setup's bodies.

use serde::{Deserialize, Serialize};

/// A move of a setup's program: the operation's id and the move's index in
/// its toolpath (a later index than its last move is its last move).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulatePlace {
    pub operation: u32,
    #[serde(rename = "move")]
    pub move_index: usize,
    /// In a toolpath pattern (PT1): which copy of the operation; none: its
    /// first in the program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<u32>,
}

/// What the simulation gives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulateResult {
    /// The height grid (compressed), its snapshots, the part's heights and
    /// the summary of the material left.
    #[default]
    Heights,
    /// The summary of the material left only.
    Remaining,
}

/// The `cam_simulate` query's options.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SimulateOptions {
    /// Up to and with this move; the whole program when left out.
    #[serde(default)]
    pub until: Option<SimulatePlace>,
    /// Snapshots of the stock after these moves (in the program's order),
    /// each as its changes from the one before.
    #[serde(default)]
    pub frames: Vec<SimulatePlace>,
    /// The grid's step (mm); an eighth of the smallest tool's diameter when
    /// left out.
    #[serde(default)]
    pub resolution: Option<f64>,
    /// The most nodes of the grid (`mitcad_cam::stock::MAX_NODES` when left
    /// out).
    #[serde(default)]
    pub max_nodes: Option<usize>,
    /// Thicknesses up to this count as none in the material left (mm;
    /// [`REMAINING_TOLERANCE`] when left out).
    #[serde(default)]
    pub tolerance: Option<f64>,
    #[serde(default)]
    pub result: SimulateResult,
    /// Also `rapid_cuts_alone`: the rapids that cut the stock when each
    /// operation is run on its own from the uncut stock (LK0).
    #[serde(default)]
    pub alone: bool,
}

/// The material left up to this thick counts as none (mm).
pub const REMAINING_TOLERANCE: f64 = 0.01;

/// The most snapshots one query gives.
pub const MAX_FRAMES: usize = 1000;

/// The `cam_playback` query (docs/cam.md "Simulation playback"): the
/// stock at a place of a setup's program (or of some of its operations),
/// from a session the
/// model keeps (`session`: the one the caller has, whose stock it last
/// gave; a new one when left out or no longer the model's).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaybackQuery {
    pub setup: crate::cam::SetupRef,
    /// The grid's step (mm); an eighth of the smallest tool's diameter
    /// when left out.
    #[serde(default)]
    pub resolution: Option<f64>,
    /// The most nodes of the grid.
    #[serde(default)]
    pub max_nodes: Option<usize>,
    /// Thicknesses up to this count as none in the material left (mm).
    #[serde(default)]
    pub tolerance: Option<f64>,
    #[serde(default)]
    pub session: Option<u64>,
    /// Where: the moves cut and the next one's share; the end when left
    /// out.
    #[serde(default)]
    pub at: Option<PlaybackAt>,
    /// Some of the setup's operations (ids), as Post Process writes them;
    /// the whole setup when left out.
    #[serde(default)]
    pub operations: Option<Vec<u32>>,
    /// The operations a selection's `earlier` stock is cut by, in place of
    /// those the setup has before it (a file of `cam_post_split`).
    #[serde(default)]
    pub after: Option<Vec<u32>>,
    /// The stock a selection starts from: as the setup's operations it
    /// leaves out before its last one leave it (the default), or the raw
    /// stock.
    #[serde(default)]
    pub start: PlaybackStart,
    /// The units of a millimetre a milling setup's `heights` and `runs`
    /// are given in: 1000 (micrometres) when left out, up to a million.
    #[serde(default)]
    pub per_mm: Option<f64>,
    /// Compare the stock with the part (simulation S6): the class of each
    /// node and the report, at the place asked.
    #[serde(default)]
    pub compare: Option<PlaybackCompare>,
}

/// What a playback compares the stock with the part against (S6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaybackCompare {
    /// The stock expected to be left (mm): the simulated operations' stock
    /// to leave when they all leave the same, else 0, when left out.
    #[serde(default)]
    pub leftover: Option<f64>,
    /// Readings this close to the leftover are within it (mm;
    /// `mitcad_cam::stock::compare::TOLERANCE` when left out).
    #[serde(default)]
    pub tolerance: Option<f64>,
    /// Stock to Model: the reading at this work point of the stock's top
    /// (the player's mouse), exactly.
    #[serde(default)]
    pub point: Option<[f64; 3]>,
}

/// The post gate's choices (hole-making plan H8): asked, a milling program
/// is written only when the problems Simulate finds in it (simulation S5)
/// are none, unless the user writes it anyway (which checks it too).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PostGate {
    /// Checked first (Post Process asks; scripts and tests may leave it
    /// out and post as before).
    pub check: bool,
    /// Written in spite of the problems, which the program then lists at
    /// its start.
    pub write_anyway: bool,
    /// The grid the program is checked on, as `cam_playback`'s: Simulate's
    /// Stock Detail, so that Post finds what Simulate shows.
    pub resolution: Option<f64>,
    pub max_nodes: Option<usize>,
    /// The operations that run before the ones posted, in place of those
    /// the setup has before them (a file of `cam_post_split`): what the
    /// check starts from and the program's name counts.
    pub after: Option<Vec<u32>>,
}

/// The stock a selection's playback starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStart {
    /// As the operations left out before the last one chosen leave it
    /// (what Post takes as cut).
    #[default]
    Earlier,
    /// The raw stock.
    Raw,
}

/// A place of the playback: `done` moves of the program cut, the next
/// one over `fraction` of its way.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaybackAt {
    pub done: usize,
    #[serde(default)]
    pub fraction: f64,
}
