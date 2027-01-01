// SPDX-License-Identifier: MIT
//! The `cam_playback` query (docs/cam.md "Simulation playback"): the stock
//! of a setup's program at any place, forwards and backwards, for
//! Simulate's player: a milling setup's height map, a lathe setup's turned
//! section (two axes for now, `turning: true`). The model keeps one **session** per document (a side
//! cache): the program cut once to its end with keyframes
//! (`mitcad_cam::playback`), and the stock it last gave. A session stands
//! for the document's revision, the setup and the grid asked; anything
//! else makes a new one.
//!
//! - A new session's answer (`full: true`) has the grid, the stock before
//!   the cut (`initial`), the part, the material left at the end, the
//!   rapids into the stock, the operations' first moves and the heights at
//!   the place asked (`heights`).
//!   The pieces the program leaves loose (`loose_pieces`, mitcad#7308) are
//!   told beside the `problems`, not among them: they hold no post.
//! - Within the session (`session` given) only the nodes changed since
//!   the stock it last gave (`runs`, as `cam_simulate`'s frames).
//!
//! A lathe setup's answers carry the section's nodes along Z (`section`)
//! once, and its radii (`inner`, `outer`) as runs the same way.
//!
//! Building it reports its progress to the document's job and stops when
//! the job is cancelled.

#[allow(unused_imports)]
use crate::ops::*;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::post_gate::GateChecks;
use super::post_selection::PostSelection;
use super::simulate::{loose_piece_json, part_deviation};
use super::{table, tool_changes};
use crate::cam::CamSetup;
use crate::cam::engine::TriMesh;
use crate::cam::engine::machine::{Bounds, FindingKind, PlacedFinding};
use crate::cam::engine::playback::{self, DEFAULT_BUDGET, GougeCheck, GougeMove, Meant, Playback};
use crate::cam::engine::stock::compare::{self, Following, PartDistance};
use crate::cam::engine::stock::loose::{CutAway, MIN_LOOSE_AREA, loose_pieces};
use crate::cam::engine::stock::tiles::Tiles;
use crate::cam::engine::stock::{self as sim, HeightMap, MAX_NODES, RapidCut, finest_step};
use crate::cam::engine::stop;
use crate::cam::engine::tool::{Tool, ToolShape};
use crate::cam::engine::turning::{self as turn, playback::TurnPlayback, stock::TurnStock};
use crate::cam::engine::{
    Collision, CollisionOptions, Obstacle, ObstacleKind, PartKind, SpindleModel,
    check_collisions_per_operation,
};
use crate::cam::outline::WorkFrame;
use crate::cam::simulate::{
    PlaybackAt, PlaybackCompare, PlaybackQuery, PlaybackStart, REMAINING_TOLERANCE,
};
use crate::kernel::Kernel;

/// What a session stands for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SessionKey {
    revision: u64,
    setup: u32,
    resolution: Option<u64>,
    max_nodes: usize,
    tolerance: Option<u64>,
    /// The selection's operations (none: the whole setup) and its start.
    operations: Option<Vec<u32>>,
    cut_first: Vec<u32>,
    start: PlaybackStart,
}

/// Some of a setup's operations to play and the operations cut quietly
/// before them (`start: earlier`).
pub(crate) struct Chosen {
    ids: Vec<u32>,
    /// The setup's operations left out before the last one chosen (not
    /// suppressed), or those asked as `after`: what Post takes as cut.
    earlier: Vec<u32>,
    start: PlaybackStart,
}

impl Chosen {
    fn of(selection: Option<&PostSelection>, start: PlaybackStart) -> Option<Chosen> {
        let selection = selection?;
        Some(Chosen {
            ids: selection.ids.clone(),
            earlier: selection.cut_first.clone(),
            start,
        })
    }

    /// The operations to cut quietly first: none from the raw stock.
    fn cut_first(&self) -> &[u32] {
        match self.start {
            PlaybackStart::Earlier => &self.earlier,
            PlaybackStart::Raw => &[],
        }
    }

    /// What the answer says of the start.
    fn json(&self) -> Value {
        json!({
            "operations": self.ids,
            "start": match self.start { PlaybackStart::Earlier => "earlier", PlaybackStart::Raw => "raw" },
            "earlier": self.earlier,
            "earlier_cut": self.cut_first().len(),
        })
    }
}

/// A session's program and the stock it last gave: a milling setup's or
/// a lathe setup's (a mill-turn's to come).
enum Playing {
    Mill {
        playback: Box<Playback>,
        /// The stock last given.
        shown: Option<HeightMap>,
        /// The tiles that changed with the last answer, and those that did
        /// since the comparison last looked.
        changed: Tiles,
        compared: Box<Compared>,
    },
    Turn {
        playback: Box<TurnPlayback>,
        shown: Option<Box<TurnStock>>,
    },
}

impl Playing {
    fn moves(&self) -> usize {
        match self {
            Playing::Mill { playback, .. } => playback.moves(),
            Playing::Turn { playback, .. } => playback.moves(),
        }
    }

    /// The stock at the place: the changes since the stock last given
    /// (`continued`), else whole (`heights`, or a lathe's radii); and the
    /// tip.
    fn answer(
        &mut self,
        at: PlaybackAt,
        continued: bool,
        per_mm: f64,
        answer: &mut Value,
    ) -> [f64; 3] {
        match self {
            Playing::Mill {
                playback,
                shown,
                changed,
                compared,
            } => {
                changed.clear();
                let (map, tip) = playback.show(at.done, at.fraction, changed);
                match shown.as_ref().filter(|_| continued) {
                    Some(before) => {
                        answer["runs"] = json!(map.runs_since_within(before, changed, per_mm));
                    }
                    None => answer["heights"] = json!(map.runs_in(per_mm)),
                }
                match shown {
                    Some(shown) => shown.take_tiles(map, changed),
                    None => *shown = Some(map.clone()),
                }
                compared.since.mark(changed);
                tip
            }
            Playing::Turn { playback, shown } => {
                let (stock, tip) = playback.seek_partial(at.done, at.fraction);
                match shown.as_ref().filter(|_| continued) {
                    Some(before) => {
                        answer["runs"] = json!({
                            "inner": sim::value_runs_since(&stock.inner, &before.inner),
                            "outer": sim::value_runs_since(&stock.outer, &before.outer),
                        });
                    }
                    None => {
                        answer["heights"] = json!({
                            "inner": sim::value_runs(&stock.inner),
                            "outer": sim::value_runs(&stock.outer),
                        });
                    }
                }
                *shown = Some(Box::new(stock));
                tip
            }
        }
    }

    /// The stock last given did not arrive: the next answer is whole.
    fn forget_shown(&mut self) {
        match self {
            Playing::Mill { shown, .. } => *shown = None,
            Playing::Turn { shown, .. } => *shown = None,
        }
    }

    fn shown(&self) -> bool {
        match self {
            Playing::Mill { shown, .. } => shown.is_some(),
            Playing::Turn { shown, .. } => shown.is_some(),
        }
    }
}

/// A milling session's comparison of the stock with the part (S6): the
/// part's mesh, measured against once asked, and the classes last given.
struct Compared {
    mesh: Option<TriMesh>,
    frame: WorkFrame,
    /// The simulated operations' stock to leave, when they all agree.
    leftover: Option<f64>,
    /// The tiles of the stock that changed since it was last compared.
    since: Tiles,
    state: Option<CompareState>,
}

struct CompareState {
    part: PartDistance,
    following: Following,
    /// The classes were given with the last answer.
    sent: bool,
}

impl Compared {
    fn forget_sent(&mut self) {
        if let Some(state) = &mut self.state {
            state.sent = false;
        }
    }

    /// The `compare` of an answer: the classes (whole, or the changes
    /// since those last given when `continued`), the report, and Stock to
    /// Model at the point asked. Canceled, nothing is kept of it: a half
    /// measured part would be said to be cut right.
    fn answer(
        &mut self,
        asked: &PlaybackCompare,
        stock: &HeightMap,
        continued: bool,
    ) -> Result<Value, ModelError> {
        let Some(mesh) = &self.mesh else {
            return Ok(json!({"part": false}));
        };
        if self.state.is_none() {
            let part = PartDistance::new(mesh, stock.grid);
            if stop::asked() {
                return Err(ModelError::Cancelled);
            }
            let following = Following::new(&part, compare::REACH);
            self.state = Some(CompareState {
                part,
                following,
                sent: false,
            });
        }
        let Some(state) = &mut self.state else {
            return Err(ModelError::Cancelled);
        };
        let leftover = asked
            .leftover
            .filter(|l| l.is_finite() && *l >= 0.0)
            .unwrap_or(self.leftover.unwrap_or(0.0));
        let tolerance = asked
            .tolerance
            .filter(|t| t.is_finite() && *t >= 0.0)
            .unwrap_or(compare::TOLERANCE);
        // Far enough to tell left from within whatever the leftover.
        let reach = compare::REACH.max(2.0 * leftover + tolerance + 1.0);
        let runs = state.following.follow(
            &state.part,
            stock,
            reach,
            (leftover, tolerance),
            &self.since,
        );
        if stop::asked() {
            self.state = None;
            return Err(ModelError::Cancelled);
        }
        self.since.clear();
        let mut out = json!({"part": true, "leftover": leftover, "tolerance": tolerance,
                             "accuracy": compare::accuracy(&stock.grid)});
        match runs.filter(|_| continued && state.sent) {
            Some(runs) => out["runs"] = json!(runs),
            None => {
                out["classes"] = json!(compare::class_runs(state.following.classes()));
            }
        }
        let report = state.following.report(&state.part);
        let frame = self.frame;
        let place = |t: &Option<sim::Thickness>| {
            t.as_ref()
                .map(|t| json!({"at": t.at, "model": frame.to_model(t.at), "value": t.thickness}))
        };
        out["report"] = json!({
            "worst_left": place(&report.worst_left),
            "worst_gouge": place(&report.worst_gouge),
            "worst_over": place(&report.worst_over),
            "left_beyond_reach": report.left_beyond_reach,
            "reach": report.reach,
            "area": {
                "left": report.area_left,
                "within": report.area_within,
                "over": report.area_over,
                "gouge": report.area_gouge,
                "not_judged": report.area_not_judged,
            },
        });
        if let Some(p) = asked.point.filter(|p| p.iter().all(|v| v.is_finite())) {
            let (reading, judged) = state.part.stock_to_model(p, stock.bottom, reach);
            out["stock_to_model"] = json!({
                "at": p,
                "distance": reading,
                "judged": judged,
                "beyond_reach": reading.is_some_and(|d| d >= reach - 1e-9),
            });
        }
        state.sent = true;
        Ok(out)
    }
}

/// What a milling setup's whole program does to its stock, for the Sanity
/// Check (mitcad#8011).
pub(crate) struct CheckedCut {
    /// The plunges into the stock as it was just before each.
    pub plunges: Vec<playback::PlungeCut>,
    /// The pieces cut free, as `cam_playback` tells them (mitcad#7308).
    pub loose: Vec<Value>,
    /// What is left over the part; none without bodies to compare with.
    pub left: Option<compare::PartLeft>,
    pub leftover: f64,
    /// The operations all leave that much.
    pub agreed: bool,
    pub tolerance: f64,
}

pub(crate) struct Session {
    key: SessionKey,
    id: u64,
    playing: Playing,
    /// The new session's answer without its stock.
    header: Value,
}

#[derive(Default)]
struct CamPlaybacks(Mutex<Option<Session>>);

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// The ids of the computed operations (in the program's order).
fn computed_ids(operations: impl Iterator<Item = (u32, bool)>) -> Vec<u32> {
    operations.filter(|(_, ok)| *ok).map(|(id, _)| id).collect()
}

/// How close a tool's shank may come to the stock as cut (mm, idea HA1):
/// none, a touch only. The shank is drawn as wide as the cutter, so every
/// cut near the flutes' full length would come "within" any clearance
/// (0.5 mm held 32 more of the 289 test designs, all Adaptive
/// benches); the user decides.
pub const SHANK_CLEARANCE: f64 = 0.0;
/// How far it may go into the side of a wall of the stock (mm): it follows
/// the cutter down one deeper than the flutes, and arcs, each within 0.01 mm
/// of its pass, leave one level that much wider than another at the most.
/// The fixtures are looked at apart, and this is not for them
/// ([`crate::cam::engine::collision::fixtures`]).
pub const SHANK_RUB: f64 = 0.02;
/// How close its holder (or the spindle nose) may come (mm, idea HA1).
pub const HOLDER_CLEARANCE: f64 = 1.0;

/// Commands and queries of this file, on a document.
pub trait CamPlaybackCommands<K: Kernel> {
    /// The `cam_playback` query (the module's documentation).
    fn cam_playback_json(&self, query: &PlaybackQuery) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamPlaybackCommands<K> for Document<K> {
    fn cam_playback_json(&self, query: &PlaybackQuery) -> Result<Value, ModelError> {
        // The first comparison reads the whole part: Cancel stops it.
        let asking = self
            .monitor()
            .cloned()
            .map(|monitor| std::sync::Arc::new(move || monitor.is_cancelled()) as stop::Asking);
        self.with_playback_session(query, |session| {
            let moves = session.playing.moves();
            let at = query.at.unwrap_or(PlaybackAt {
                done: moves,
                fraction: 0.0,
            });
            let continued = query.session == Some(session.id) && session.playing.shown();
            let mut answer = if continued {
                json!({"session": session.id, "full": false})
            } else {
                let mut answer = session.header.clone();
                answer["session"] = json!(session.id);
                answer["full"] = json!(true);
                answer
            };
            let per_mm = query
                .per_mm
                .filter(|p| (1.0..=1e6).contains(p))
                .unwrap_or(sim::MICRONS);
            let tip = session.playing.answer(at, continued, per_mm, &mut answer);
            if let Playing::Mill {
                shown: Some(stock),
                compared,
                ..
            } = &mut session.playing
            {
                match &query.compare {
                    Some(asked) => {
                        let _stop = stop::stop_when(asking);
                        match compared.answer(asked, stock, continued) {
                            Ok(said) => answer["compare"] = said,
                            Err(e) => {
                                session.playing.forget_shown();
                                return Err(e);
                            }
                        }
                    }
                    None => compared.forget_sent(),
                }
            }
            answer["at"] =
                json!({"done": at.done.min(moves), "fraction": at.fraction.clamp(0.0, 1.0)});
            answer["tip"] = json!(tip);
            Ok(answer)
        })?
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamPlaybackOps<K: Kernel> {
    /// The problems the playback of `query` finds (simulation S5), as
    /// `cam_playback` gives them, without the stock: for the post gate,
    /// from the session Simulate keeps when it asks the same. With the
    /// session's operations (`id`, `copy`, `first`, `moves`).
    fn cam_playback_problems(
        &self,
        query: &PlaybackQuery,
    ) -> Result<(GateChecks, Vec<Value>), ModelError>;

    /// `f` on the model's playback session for `query`: the one it keeps,
    /// or a new one when that is for something else.
    fn with_playback_session<R>(
        &self,
        query: &PlaybackQuery,
        f: impl FnOnce(&mut Session) -> R,
    ) -> Result<R, ModelError>;

    /// What the whole program of `query`'s setup does to its stock, from the
    /// session Simulate and the post gate keep when they ask the same; none
    /// for a lathe setup. `leftover` and `tolerance` are Simulate's, as its
    /// comparison starts with when left out.
    fn cam_checked_cut(
        &self,
        query: &PlaybackQuery,
        leftover: Option<f64>,
        tolerance: Option<f64>,
    ) -> Result<Option<CheckedCut>, ModelError>;

    /// A new session: the setup's program cut to its end with keyframes.
    fn cam_playback_session(
        &self,
        index: usize,
        query: &PlaybackQuery,
        key: SessionKey,
        max_nodes: usize,
        chosen: Option<Chosen>,
    ) -> Result<Session, ModelError>;

    /// How each of the program's operations (`ids`) cuts into the part on
    /// purpose: a Trace its lines, a V-Carve and its clearances their areas,
    /// a 2D Chamfer and a Deburr the break of an edge that is sharp in the
    /// model. Deeper is a gouge, and so is the part above what they work on
    /// and, by more than the `tolerance`, a cut through the stock whose
    /// depth nobody typed.
    fn cam_meant_cuts(
        &self,
        setup: &CamSetup,
        sf: &super::SetupFrame,
        run: &super::SetupRun<'_>,
        program: &crate::cam::engine::Program,
        ids: &[u32],
        tolerance: f64,
    ) -> Vec<Vec<Meant>>;

    /// The break a 2D Chamfer cuts on purpose: at the edge as deep as its
    /// cone goes over the Chamfer Width, up to its highest edge.
    fn cam_chamfer_meant(
        &self,
        op: &crate::cam::CamOperation,
        sf: &super::SetupFrame,
        tool: &Tool,
    ) -> Vec<Meant>;

    /// The stock the simulated operations (`ids`) leave, when they all
    /// leave the same on walls and floors (S6's Leftover Stock); drilling
    /// and chamfering, which leave none, are not asked. Turning never
    /// comes here (a lathe setup has its own session).
    fn cam_leftover(&self, setup: &CamSetup, ids: &[u32]) -> Option<f64>;

    /// The collisions of the parts of each operation's tool that do not
    /// cut (its shank, its holder of the holder library or the user's own,
    /// else the machine's spindle nose, as the player draws them) with the
    /// stock as cut (simulation S5-2): the exact check
    /// (`check_collisions_per_operation`) on the tools' grid from the stock
    /// `earlier` leaves; the cutter's own contacts are the rapids into the
    /// stock, left out here.
    fn cam_holder_collisions(
        &self,
        setup: &CamSetup,
        machine: Option<&crate::cam::CamMachine>,
        sf: &super::SetupFrame,
        program: &crate::cam::engine::Program,
        earlier: Option<&crate::cam::engine::Program>,
    ) -> Result<Vec<Collision>, ModelError>;

    /// Each operation's holder (the user's own or the holder library's),
    /// else the machine's spindle nose, as the spindle models of the
    /// collision checks.
    fn cam_spindle_models(
        &self,
        machine: &crate::cam::CamMachine,
        program: &crate::cam::engine::Program,
    ) -> Vec<SpindleModel>;

    /// The spindle model of the tool `number` of the machine: its holder,
    /// else the machine's spindle nose, else none.
    fn cam_spindle_model(&self, machine: &crate::cam::CamMachine, number: u32) -> SpindleModel;

    /// A milling tool's holder as the spindle model of the collision
    /// check: the user's own holder its holder text names, else the
    /// holder library's; none without one (the spindle nose then).
    fn cam_holder_model(&self, tool: &crate::cam::CamTool) -> Option<SpindleModel>;

    /// A new session of a lathe setup (two axes for now): the program cut
    /// out of the turned section, on nodes `resolution` apart (0.05 mm) as
    /// `cam_simulate` cuts it, with keyframes; the end compared with the
    /// part as that simulation compares it.
    fn cam_turn_playback_session(
        &self,
        index: usize,
        query: &PlaybackQuery,
        key: SessionKey,
        chosen: Option<Chosen>,
    ) -> Result<Session, ModelError>;
}

impl<K: Kernel> CamPlaybackOps<K> for Document<K> {
    fn cam_playback_problems(
        &self,
        query: &PlaybackQuery,
    ) -> Result<(GateChecks, Vec<Value>), ModelError> {
        self.with_playback_session(query, |session| {
            let list = |key: &str| session.header[key].as_array().cloned().unwrap_or_default();
            let checks = GateChecks {
                problems: list("problems"),
                said: tool_changes::said_in(&session.header),
            };
            (checks, list("operations"))
        })
    }

    fn with_playback_session<R>(
        &self,
        query: &PlaybackQuery,
        f: impl FnOnce(&mut Session) -> R,
    ) -> Result<R, ModelError> {
        let index = self.cam_setup_index(&query.setup)?;
        let setup = &self.state().cam.setups[index];
        let lathe = self.cam_on_lathe(setup);
        let max_nodes = query.max_nodes.unwrap_or(MAX_NODES).max(4);
        // Refused in Simulate's words first; then as Post takes it.
        if let Some(asked) = query.operations.as_deref() {
            let chosen: Vec<_> = setup
                .operations
                .iter()
                .filter(|o| asked.contains(&o.id))
                .collect();
            if asked.is_empty() || chosen.len() < asked.len() {
                return Err(invalid(
                    "Choose operations of the setup to simulate: simulate the operations of each setup from that setup.",
                ));
            }
            if chosen.iter().all(|o| o.suppressed) {
                return Err(invalid(
                    "The chosen operations are suppressed: unsuppress one to simulate it, or simulate the setup.",
                ));
            }
        }
        let selection =
            PostSelection::of(setup, query.operations.as_deref(), query.after.as_deref())?;
        let key = SessionKey {
            revision: self.revision(),
            setup: setup.id,
            resolution: query.resolution.map(f64::to_bits),
            max_nodes,
            tolerance: query.tolerance.map(f64::to_bits),
            operations: selection.as_ref().map(|s| s.ids.clone()),
            cut_first: selection
                .as_ref()
                .map(|s| s.cut_first.clone())
                .unwrap_or_default(),
            start: query.start,
        };
        let cache = self.side_cache::<CamPlaybacks>();
        let mut slot = match cache.0.lock() {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
        if slot.as_ref().is_none_or(|s| s.key != key) {
            *slot = None;
            let chosen = Chosen::of(selection.as_ref(), query.start);
            *slot = Some(if lathe {
                self.cam_turn_playback_session(index, query, key, chosen)?
            } else {
                self.cam_playback_session(index, query, key, max_nodes, chosen)?
            });
        }
        let session = slot.as_mut().expect("a session was just made");
        Ok(f(session))
    }

    fn cam_checked_cut(
        &self,
        query: &PlaybackQuery,
        leftover: Option<f64>,
        tolerance: Option<f64>,
    ) -> Result<Option<CheckedCut>, ModelError> {
        let given = |v: Option<f64>| v.filter(|v| v.is_finite() && *v >= 0.0);
        let cut = self.with_playback_session(query, |session| {
            let Playing::Mill {
                playback, compared, ..
            } = &session.playing
            else {
                return None;
            };
            let agreed = given(leftover).or(compared.leftover);
            let leftover = agreed.unwrap_or(0.0);
            let tolerance = given(tolerance).unwrap_or(compare::TOLERANCE);
            let left = compared.mesh.as_ref().map(|mesh| {
                let part = PartDistance::new(mesh, playback.end.grid);
                compare::left_over_part(&part, &playback.end, leftover, tolerance)
            });
            Some(CheckedCut {
                plunges: playback.plunges.clone(),
                loose: session.header["loose_pieces"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
                left,
                leftover,
                agreed: agreed.is_some(),
                tolerance,
            })
        })?;
        // Canceled, the part is half measured: nothing is told of it.
        if self.monitor().is_some_and(|m| m.is_cancelled()) {
            return Err(ModelError::Cancelled);
        }
        Ok(cut)
    }

    fn cam_playback_session(
        &self,
        index: usize,
        query: &PlaybackQuery,
        key: SessionKey,
        max_nodes: usize,
        chosen: Option<Chosen>,
    ) -> Result<Session, ModelError> {
        let setup = &self.state().cam.setups[index];
        let only = chosen.as_ref().map(|c| c.ids.as_slice());
        let run = self.compute_cam_setup(index, only)?;
        let (program, placed) = self.cam_program_placed(setup, &run).map_err(invalid)?;
        let sf = run.frame.as_ref().map_err(|e| invalid(e.clone()))?;
        // Each program operation's id and, in a pattern, its copy (PT1).
        let ids: Vec<u32> = placed.iter().map(|p| p.id).collect();
        let copies: Vec<Option<u32>> = placed.iter().map(|p| p.copy).collect();
        // The operations cut quietly first (a selection from `earlier`),
        // computed in the whole setup as Post computes them.
        let first = chosen.as_ref().map_or(&[][..], Chosen::cut_first);
        let before = if first.is_empty() {
            None
        } else {
            let whole = self.compute_cam_setup(index, None)?;
            let (mut all, whole_placed) =
                self.cam_program_placed(setup, &whole).map_err(invalid)?;
            let whole_ids: Vec<u32> = whole_placed.iter().map(|p| p.id).collect();
            let grid_of = finest_step(&all);
            let mut k = 0;
            all.operations.retain(|_| {
                k += 1;
                first.contains(&whole_ids[k - 1])
            });
            Some((all, grid_of))
        };
        // The grid fine enough for every tool that cuts.
        let finest = query
            .resolution
            .filter(|r| r.is_finite() && *r > 0.0)
            .unwrap_or_else(|| {
                before
                    .as_ref()
                    .map_or(finest_step(&program), |(_, f)| f.min(finest_step(&program)))
            });
        let mut initial = self
            .cam_stock_map_placed(setup, sf, finest, max_nodes)
            .map_err(invalid)?;
        let grid = initial.grid;
        let monitor = self.monitor().cloned();
        if let Some(m) = &monitor {
            m.evaluating(&format!("Simulating {}", setup.name));
        }
        let going_on = |done: usize, total: usize| {
            !(done.is_multiple_of(256)
                && monitor
                    .as_ref()
                    .is_some_and(|m| m.enter(done, total).is_err()))
        };
        // The setup's whole stock, whose outline holds what reaches it
        // (mitcad#7308), when earlier operations cut it first.
        let whole = before.is_some().then(|| initial.clone());
        if let Some((earlier, _)) = &before {
            playback::cut_program(earlier, &mut initial, going_on)
                .map_err(|_| ModelError::Cancelled)?;
        }
        // The part on the stock's grid, before the cut: the moves that cut
        // into it are found as they are cut (simulation S5).
        let tolerance = query
            .tolerance
            .filter(|t| t.is_finite() && *t >= 0.0)
            .unwrap_or(REMAINING_TOLERANCE);
        let bodies = self.cam_part_bodies(setup, &ids).map_err(invalid)?;
        let part_mesh = if bodies.is_empty() {
            None
        } else {
            Some(
                self.cam_part_mesh(&bodies, sf, part_deviation(&grid))
                    .map_err(invalid)?,
            )
        };
        // The part at every copy of the stock (PT1).
        let places = self.cam_stock_places(setup, sf).map_err(invalid)?;
        let part_mesh = part_mesh.map(|mesh| super::patterns::placed_mesh(&mesh, &places));
        let part = part_mesh
            .as_ref()
            .map(|mesh| HeightMap::top_of_mesh(grid, initial.bottom, mesh));
        let check = part.as_ref().map(|part| GougeCheck {
            heights: sim::gouge_heights(part),
            tolerance,
            meant: self.cam_meant_cuts(setup, sf, &run, &program, &ids, tolerance),
            within: self.cam_meant_within(setup, sf, &placed, &program, &grid),
            floors: self.cam_meant_floors(setup, sf, &placed, &program, &grid),
        });
        let mut playback =
            Playback::build_checked(&program, initial.clone(), DEFAULT_BUDGET, check, going_on)
                .map_err(|_| ModelError::Cancelled)?;
        let names: Vec<String> = program.operations.iter().map(|o| o.name.clone()).collect();
        playback.name_rapid_cuts(&names);

        // The pieces with nothing holding them at the end; with some, the
        // stock after each operation tells which one freed them.
        let whole = whole.as_ref().unwrap_or(&initial);
        let mut loose = loose_pieces(whole, &playback.end, MIN_LOOSE_AREA);
        if !loose.is_empty() {
            let mut cut_away = CutAway::new(whole);
            cut_away.before(&initial);
            let mut done = 0;
            for (k, op) in program.operations.iter().enumerate() {
                if !op.toolpath.moves.is_empty() {
                    done += op.toolpath.moves.len();
                    cut_away.after(k, playback.seek(done));
                }
            }
            cut_away.name(whole, &program, &mut loose);
        }
        let loose: Vec<Value> = loose
            .iter()
            .map(|piece| {
                let mut value = loose_piece_json(piece);
                if let Some(k) = piece.operation {
                    value["operation"] = json!(ids[k]);
                    // The operation's last move in the program.
                    let moves = program.operations[k].toolpath.moves.len();
                    value["index"] = json!(playback.index_of(k, moves.saturating_sub(1)));
                    if let Some(copy) = copies[k] {
                        value["copy"] = json!(copy);
                    }
                }
                value
            })
            .collect();

        // The operations' first moves in the program.
        let mut operations = Vec::new();
        let mut first = 0usize;
        for (k, op) in program.operations.iter().enumerate() {
            let moves = op.toolpath.moves.len();
            let mut row =
                json!({"id": ids.get(k), "name": op.name, "first": first, "moves": moves});
            if let Some(copy) = copies[k] {
                row["copy"] = json!(copy);
            }
            operations.push(row);
            first += moves;
        }
        let rapid_cuts: Vec<Value> = playback
            .rapid_cuts
            .iter()
            .map(|c| {
                json!({
                    "message": c.message,
                    "operation": ids.get(c.operation),
                    "move": c.move_index,
                    "index": playback.index_of(c.operation, c.move_index),
                    "leg": c.leg,
                    "depth": c.depth,
                    "at": c.at,
                })
            })
            .collect();
        let findings = run.machine.map_or_else(Vec::new, |machine| {
            let placement = setup
                .placement
                .map(|work_origin| crate::cam::engine::Placement { work_origin });
            crate::cam::engine::machine::check_with_moves(
                &machine.machine,
                &program,
                placement.as_ref(),
            )
        });
        // The shank, the holder or the spindle against the stock as cut
        // (simulation S5-2), from where the earlier operations left it.
        let collisions = self.cam_holder_collisions(
            setup,
            run.machine,
            sf,
            &program,
            before.as_ref().map(|(earlier, _)| earlier),
        )?;
        // The whole tool against the setup's fixtures (FX2).
        let mut collisions = collisions;
        collisions.extend(
            self.cam_fixture_hits(setup, run.machine, sf, &program)
                .map_err(invalid)?,
        );
        // Each operation run on its own from the uncut stock (LK0).
        let alone = self
            .cam_rapid_cuts_alone(setup, sf, &program)
            .map_err(invalid)?;
        // A Deburr from below that goes into the machine's table: never read
        // from its fingerprint, as a table is moved without it.
        let stock_box = Bounds {
            min: sf.stock_min,
            max: sf.stock_max,
        };
        let dives = run.machine.map_or_else(Vec::new, |machine| {
            table::dives(machine, setup, &stock_box, &program)
        });
        let problems = problems_json(
            &playback,
            &program,
            &ids,
            &findings,
            (&collisions, &dives),
            &alone,
        );
        // A rack changer's own moves, from the posted program (mitcad#6620).
        let changes = self
            .cam_simulated_changes(setup, &run, sf, &program, &placed, &operations)
            .map_err(invalid)?;
        let problems = tool_changes::with_changes(problems, changes.problems);
        let (keyframes, interval) = playback.keyframes();
        let mut header = json!({
            "setup": setup.id,
            "work": Self::cam_frame_json(&run.frame),
            "grid": {
                "origin": grid.origin,
                "step": grid.step,
                "nx": grid.nx,
                "ny": grid.ny,
                "bottom": initial.bottom,
                "top": initial.top(),
            },
            "moves": playback.moves(),
            "operations": operations,
            "initial": initial.runs(),
            "rapid_cuts": rapid_cuts,
            "problems": problems,
            "loose_pieces": loose,
            "removed": playback.removed,
            "keyframes": {"count": keyframes, "interval": interval, "bytes": playback.keyframe_bytes()},
        });
        tool_changes::say(&changes.said, &mut header);
        if let Some(chosen) = &chosen {
            header["selection"] = chosen.json();
        }
        // The leftover the comparison expects unless told (S6).
        let leftover = self.cam_leftover(setup, &ids);
        header["leftover"] =
            json!({"value": leftover.unwrap_or(0.0), "agreed": leftover.is_some()});
        // The setup's Stock Material, for the stock's look (S6-4): the
        // material's own appearance (mitcad#7215); null without one.
        header["material"] = self.cam_stock_look(setup);
        if let Some(part) = &part {
            header["part"] = json!(part.runs());
            let spacing = program
                .operations
                .iter()
                .map(|op| op.tool.diameter)
                .fold(f64::INFINITY, f64::min);
            let spacing = if spacing.is_finite() { spacing } else { 1.0 };
            let left = sim::remaining(&playback.end, part, tolerance, spacing);
            header["remaining"] = Self::cam_remaining_json(&left, sf);
        }
        Ok(Session {
            key,
            id: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            playing: Playing::Mill {
                playback: Box::new(playback),
                shown: None,
                changed: Tiles::none(&grid),
                compared: Box::new(Compared {
                    mesh: part_mesh,
                    frame: sf.frame,
                    leftover,
                    since: Tiles::none(&grid),
                    state: None,
                }),
            },
            header,
        })
    }

    fn cam_meant_cuts(
        &self,
        setup: &CamSetup,
        sf: &super::SetupFrame,
        run: &super::SetupRun<'_>,
        program: &crate::cam::engine::Program,
        ids: &[u32],
        tolerance: f64,
    ) -> Vec<Vec<Meant>> {
        use crate::cam::OperationKind;
        ids.iter()
            .zip(&program.operations)
            .map(|(id, made)| {
                let op = setup.operations.iter().find(|o| o.id == *id);
                match op.map(|o| (o, &o.kind)) {
                    Some((op, OperationKind::Trace { .. })) => {
                        self.cam_trace_meant(op, sf, &made.tool, tolerance)
                    }
                    Some((op, OperationKind::Deburr { .. })) => {
                        self.cam_deburr_meant(op, &made.tool)
                    }
                    Some((op, OperationKind::Texture { .. })) => self.cam_texture_meant(op, sf),
                    Some((
                        op,
                        OperationKind::VCarve { .. }
                        | OperationKind::VCarveClearance { .. }
                        | OperationKind::Inlay { .. },
                    )) => {
                        // Its path where its areas are, not at a copy's.
                        let own = run.operations.iter().find(|c| c.id == *id);
                        match own.and_then(|c| c.result.as_ref()) {
                            Some(Ok(own)) => self.cam_v_carve_meant(
                                setup,
                                sf,
                                op,
                                &own.program.toolpath,
                                tolerance,
                            ),
                            _ => Vec::new(),
                        }
                    }
                    Some((op, OperationKind::Chamfer2d { .. })) => {
                        self.cam_chamfer_meant(op, sf, &made.tool)
                    }
                    _ => Vec::new(),
                }
            })
            .collect()
    }

    fn cam_chamfer_meant(
        &self,
        op: &crate::cam::CamOperation,
        sf: &super::SetupFrame,
        tool: &Tool,
    ) -> Vec<Meant> {
        let ToolShape::VBit { angle, .. } = tool.shape else {
            return Vec::new();
        };
        let (Ok((width, ..)), Ok(outlines)) =
            (self.cam_chamfer_values(op, tool), self.cam_outlines(op, sf))
        else {
            return Vec::new();
        };
        let level = outlines.all.iter().map(|(_, z)| *z);
        let sloped = outlines.sloped.iter().flat_map(|(_, z)| z.iter().copied());
        vec![Meant {
            depth: width / (angle / 2.0).to_radians().tan(),
            top: level.chain(sloped).fold(f64::NEG_INFINITY, f64::max),
        }]
    }

    fn cam_leftover(&self, setup: &CamSetup, ids: &[u32]) -> Option<f64> {
        use crate::cam::OperationKind;
        use crate::cam::ValueKind::Length;
        let mut agreed: Option<f64> = None;
        for op in setup.operations.iter().filter(|o| ids.contains(&o.id)) {
            if matches!(
                op.kind,
                OperationKind::Drill { .. }
                    | OperationKind::Chamfer2d { .. }
                    | OperationKind::VCarve { .. }
                    | OperationKind::Inlay { .. }
                    | OperationKind::Trace { .. }
                    | OperationKind::Texture { .. }
                    | OperationKind::ThreadMill { .. }
                    | OperationKind::Deburr { .. }
            ) {
                continue;
            }
            let radial = self
                .cam_value(&op.stock_to_leave, Length)
                .ok()?
                .unwrap_or(0.0);
            // Contours, pockets, Adaptive, Rest, Horizontal Finishing and
            // helical bores have their own floor stock (0 when left out), 3D Roughing one
            // that is the walls' when left out; the others leave theirs
            // all round.
            let axial = if matches!(op.kind, OperationKind::Roughing3d { .. }) {
                self.cam_value(&op.axial_stock_to_leave, Length)
                    .ok()?
                    .unwrap_or(radial)
            } else if matches!(
                op.kind,
                OperationKind::Contour { .. }
                    | OperationKind::Pocket
                    | OperationKind::Adaptive { .. }
                    | OperationKind::Rest { .. }
                    | OperationKind::HorizontalFinish
                    | OperationKind::HelicalBore { .. }
            ) {
                self.cam_value(&op.axial_stock_to_leave, Length)
                    .ok()?
                    .unwrap_or(0.0)
            } else {
                radial
            };
            if (radial - axial).abs() > 1e-9 || agreed.is_some_and(|a| (a - radial).abs() > 1e-9) {
                return None;
            }
            agreed = Some(radial);
        }
        agreed
    }

    fn cam_holder_collisions(
        &self,
        setup: &CamSetup,
        machine: Option<&crate::cam::CamMachine>,
        sf: &super::SetupFrame,
        program: &crate::cam::engine::Program,
        earlier: Option<&crate::cam::engine::Program>,
    ) -> Result<Vec<Collision>, ModelError> {
        let Some(machine) = machine else {
            return Ok(Vec::new());
        };
        let models = self.cam_spindle_models(machine, program);
        let finest = earlier.map_or(finest_step(program), |e| {
            finest_step(e).min(finest_step(program))
        });
        let mut start = self
            .cam_stock_map_placed(setup, sf, finest, MAX_NODES)
            .map_err(invalid)?;
        if let Some(earlier) = earlier {
            playback::cut_program(earlier, &mut start, |_, _| true)
                .map_err(|_| ModelError::Cancelled)?;
        }
        let g = start.grid;
        let stock = Obstacle::stock_box(Bounds {
            min: [g.origin[0], g.origin[1], start.bottom],
            max: [
                g.x(g.nx.saturating_sub(1)),
                g.y(g.ny.saturating_sub(1)),
                start.top(),
            ],
        });
        // The shank and the holder must stay a little clear of the stock,
        // not just not touch it (idea HA1, the user's numbers).
        let options = CollisionOptions {
            shank_clearance: SHANK_CLEARANCE,
            holder_clearance: HOLDER_CLEARANCE,
            shank_rub: SHANK_RUB,
            ..CollisionOptions::default()
        };
        // Cancel stops it: a check left half done finds nothing wrong.
        let _stop =
            stop::stop_when(self.monitor().cloned().map(|monitor| {
                std::sync::Arc::new(move || monitor.is_cancelled()) as stop::Asking
            }));
        let report =
            check_collisions_per_operation(program, &models, &[stock], &options, Some(start));
        if stop::asked() {
            return Err(ModelError::Cancelled);
        }
        Ok(report
            .collisions
            .into_iter()
            .filter(|c| c.part != PartKind::Cutter && c.change.is_none())
            .collect())
    }

    fn cam_spindle_models(
        &self,
        machine: &crate::cam::CamMachine,
        program: &crate::cam::engine::Program,
    ) -> Vec<SpindleModel> {
        program
            .operations
            .iter()
            .map(|op| self.cam_spindle_model(machine, op.tool.number))
            .collect()
    }

    fn cam_spindle_model(&self, machine: &crate::cam::CamMachine, number: u32) -> SpindleModel {
        let nose = &machine.machine.spindle;
        machine
            .tools
            .tools
            .iter()
            .find(|t| t.number == number)
            .and_then(|t| self.cam_holder_model(t))
            .unwrap_or_else(|| {
                if nose.nose_diameter > 0.0 && nose.nose_length > 0.0 {
                    SpindleModel::from_nose(nose)
                } else {
                    SpindleModel::default()
                }
            })
    }

    fn cam_holder_model(&self, tool: &crate::cam::CamTool) -> Option<SpindleModel> {
        if tool.shape.is_turning() {
            return None;
        }
        if let Some(own) = tool
            .holder
            .as_deref()
            .and_then(|n| self.cam_own_holder(n, None))
        {
            return SpindleModel::from_holder(&own.name, &own.outline);
        }
        let holder = tool.library_holder()?.ok()?;
        SpindleModel::from_holder(&holder.name, &holder.profile)
    }

    fn cam_turn_playback_session(
        &self,
        index: usize,
        query: &PlaybackQuery,
        key: SessionKey,
        chosen: Option<Chosen>,
    ) -> Result<Session, ModelError> {
        let setup = &self.state().cam.setups[index];
        let only = chosen.as_ref().map(|c| c.ids.as_slice());
        let run = self.compute_turning(index, only)?;
        let program = Self::turn_program(setup, &run).map_err(invalid)?;
        turn::playback::two_axis(&program).map_err(invalid)?;
        // The operations cut quietly first (a selection from `earlier`),
        // computed in the whole setup as Post computes them.
        let first = chosen.as_ref().map_or(&[][..], Chosen::cut_first);
        let before = if first.is_empty() {
            None
        } else {
            let whole = self.compute_turning(index, None)?;
            let mut all = Self::turn_program(setup, &whole).map_err(invalid)?;
            turn::playback::two_axis(&all).map_err(invalid)?;
            let whole_ids = computed_ids(
                whole
                    .operations
                    .iter()
                    .map(|c| (c.id, matches!(c.result, Some(Ok(_))))),
            );
            let mut k = 0;
            all.operations.retain(|_| {
                k += 1;
                first.contains(&whole_ids[k - 1])
            });
            Some(all)
        };
        let tf = run.frame.as_ref().map_err(|e| invalid(e.clone()))?;
        // What the turned stock is cut from and compared with
        // (mitcad#2766), as `cam_simulate`.
        let part = self.turn_target_part(setup, tf);
        let step = query
            .resolution
            .filter(|r| r.is_finite() && *r > 0.0)
            .unwrap_or(0.05);
        let tolerance = query
            .tolerance
            .filter(|t| t.is_finite() && *t >= 0.0)
            .unwrap_or(REMAINING_TOLERANCE);
        let z_min = tf.stock_back.min(part.back_z()) - 10.0;
        let ids = computed_ids(
            run.operations
                .iter()
                .map(|c| (c.id, matches!(c.result, Some(Ok(_))))),
        );
        let monitor = self.monitor().cloned();
        if let Some(m) = &monitor {
            m.evaluating(&format!("Simulating {}", setup.name));
        }
        let going_on = |done: usize, total: usize| {
            !(done.is_multiple_of(256)
                && monitor
                    .as_ref()
                    .is_some_and(|m| m.enter(done, total).is_err()))
        };
        let step = step.max(0.005);
        let mut stock = TurnStock::new(&part, z_min, step);
        if let Some(earlier) = &before {
            turn::playback::cut_program(earlier, &mut stock, step, going_on)
                .map_err(|_| ModelError::Cancelled)?;
        }
        let playback = TurnPlayback::build_from(stock, &program, step, DEFAULT_BUDGET, going_on)
            .map_err(|_| ModelError::Cancelled)?;
        let (left, left_at, gouges) = turn::stock::compare_turned(&part, playback.end(), tolerance);
        let mut operations = Vec::new();
        let mut first = 0usize;
        for (k, op) in program.operations.iter().enumerate() {
            let moves = op.path.moves.len();
            operations
                .push(json!({"id": ids.get(k), "name": op.name, "first": first, "moves": moves}));
            first += moves;
        }
        let rapid_cuts: Vec<Value> = playback
            .rapid_cuts
            .iter()
            .map(|c| json!({"message": c.message, "operation": ids.get(c.operation), "at": c.at}))
            .collect();
        let (zones, turret) = Self::turn_drawn_json(setup, &run.machine.machine, &program, &ids);
        let initial = playback.initial();
        let (keyframes, interval) = playback.keyframes();
        let header = json!({
            "setup": setup.id,
            "turning": true,
            "work": Self::turn_frame_json(&run.frame),
            "moves": playback.moves(),
            "operations": operations,
            "section": initial.z,
            "initial": {"inner": sim::value_runs(&initial.inner), "outer": sim::value_runs(&initial.outer)},
            "rapid_cuts": rapid_cuts,
            "left": left,
            "left_at": left_at,
            "gouges": gouges,
            "zones": zones,
            "turret": turret,
            "keyframes": {"count": keyframes, "interval": interval, "bytes": playback.keyframe_bytes()},
        });
        let mut header = header;
        if let Some(chosen) = &chosen {
            header["selection"] = chosen.json();
        }
        Ok(Session {
            key,
            id: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            playing: Playing::Turn {
                playback: Box::new(playback),
                shown: None,
            },
            header,
        })
    }
}

/// Gouging moves of an operation this many moves apart or nearer are one
/// problem (the links between the passes that gouge).
const GOUGE_GAP: usize = 10;

/// A milling session's problems on the timeline (simulation S5), in the
/// program's order: the rapids into the stock, the moves that cut into
/// the part (runs of them in an operation as one, at the deepest), the
/// machine check's findings at their moves (the spindle speed at the
/// operation's first), the shank, holder or spindle running into the
/// stock as cut (S5-2), a rapid that cuts the uncut stock when its
/// operation runs on its own (LK0). Each: `kind` (rapid, gouge,
/// spindle, feed, travel, zone, holder, fixture (FX2), table, alone; a rack changer's
/// `tool_change` is added after, `tool_changes`), `message` in words, `operation` (id), `move` (in its
/// operation), `index` and `last` (the program's moves it spans), `at`
/// (work coordinates, when known) and `depth` (mm, rapids and gouges).
fn problems_json(
    playback: &Playback,
    program: &crate::cam::engine::Program,
    ids: &[u32],
    findings: &[PlacedFinding],
    (collisions, dives): (&[Collision], &[table::Dive]),
    alone: &[RapidCut],
) -> Vec<Value> {
    let name = |op: usize| program.operations.get(op).map_or("", |o| o.name.as_str());
    let mut out: Vec<(usize, usize, Value)> = Vec::new();
    let mut add = |order: usize,
                   kind: &str,
                   message: String,
                   op: usize,
                   move_index: usize,
                   (index, last): (usize, usize),
                   at: Option<[f64; 3]>,
                   depth: Option<f64>| {
        out.push((
            index,
            order,
            json!({
                "kind": kind,
                "message": message,
                "operation": ids.get(op),
                "move": move_index,
                "index": index,
                "last": last,
                "at": at,
                "depth": depth,
            }),
        ));
    };
    for cut in &playback.rapid_cuts {
        let index = playback
            .index_of(cut.operation, cut.move_index)
            .unwrap_or(0);
        add(
            0,
            "rapid",
            cut.message.clone(),
            cut.operation,
            cut.move_index,
            (index, index),
            Some(cut.at),
            Some(cut.depth),
        );
    }
    // Run on its own (LK0): a rapid that already cuts in this program is
    // its rapid problem.
    for cut in alone {
        if playback
            .rapid_cuts
            .iter()
            .any(|c| (c.operation, c.move_index) == (cut.operation, cut.move_index))
        {
            continue;
        }
        let Some(index) = playback.index_of(cut.operation, cut.move_index) else {
            continue;
        };
        add(
            0,
            "alone",
            cut.message.clone(),
            cut.operation,
            cut.move_index,
            (index, index),
            Some(cut.at),
            Some(cut.depth),
        );
    }
    // Runs of gouging moves: the deepest stands for the run.
    let mut runs: Vec<(GougeMove, GougeMove, usize)> = Vec::new();
    for g in &playback.gouges {
        match runs.last_mut() {
            Some((first, deepest, last))
                if first.operation == g.operation && g.index <= *last + GOUGE_GAP =>
            {
                *last = g.index;
                if g.depth > deepest.depth {
                    *deepest = *g;
                }
            }
            _ => runs.push((*g, *g, g.index)),
        }
    }
    for (first, deepest, last) in runs {
        let moves = if last > first.index {
            format!(
                ", moves {} to {}",
                first.move_index + 1,
                first.move_index + 1 + last - first.index
            )
        } else {
            String::new()
        };
        add(
            1,
            "gouge",
            format!(
                "{}: the tool cuts into the part, {:.2} mm deep{moves}.",
                name(first.operation),
                deepest.depth
            ),
            first.operation,
            first.move_index,
            (first.index, last),
            Some(deepest.at),
            Some(deepest.depth),
        );
    }
    for f in findings {
        let op = f.finding.operation;
        let move_index = f.move_index.unwrap_or(0);
        let Some(index) = playback.index_of(op, move_index) else {
            continue;
        };
        let kind = match f.kind {
            FindingKind::Spindle => "spindle",
            FindingKind::Feed => "feed",
            FindingKind::Travel => "travel",
            FindingKind::Zone => "zone",
        };
        add(
            2,
            kind,
            f.finding.message.clone(),
            op,
            move_index,
            (index, index),
            f.finding.at,
            None,
        );
    }
    for c in collisions {
        let Some(index) = playback.index_of(c.operation, c.move_index) else {
            continue;
        };
        add(
            3,
            if c.obstacle == ObstacleKind::Fixture {
                "fixture"
            } else {
                "holder"
            },
            c.message.clone(),
            c.operation,
            c.move_index,
            (index, index),
            Some(c.at),
            None,
        );
    }
    for &(op, move_index, at) in dives {
        let Some(index) = playback.index_of(op, move_index) else {
            continue;
        };
        add(
            3,
            "table",
            format!(
                "{}: the tool goes into the machine's table as it is placed: raise the part.",
                name(op)
            ),
            op,
            move_index,
            (index, index),
            Some(at),
            None,
        );
    }
    out.sort_by_key(|(index, order, _)| (*index, *order));
    out.into_iter().map(|(_, _, v)| v).collect()
}
