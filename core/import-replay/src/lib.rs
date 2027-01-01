// SPDX-License-Identifier: MIT
//! The .f3d design import (T1): a design dump IR ([`mitcad_dump`],
//! from an `.f3d` file's streams or an external dump) replayed as
//! Mitcad document commands.
//!
//! - Parameters first, with the file's names and expressions ([`params`]).
//! - Then the timeline in order: sketches ([`sketch`]), construction
//!   geometry and features with their references resolved: sketch curves
//!   and points by the file's ids, profiles by area and centroid, bodies,
//!   faces and edges by their fingerprints against the replayed bodies.
//! - The bodies stored in the file ([`history`]) check the replay: after each
//!   feature the bodies must equal a state of the ASM history (the item's
//!   own state when the history names it). That also chooses what the
//!   stream decoder cannot tell (which profiles, which edges, which
//!   direction).
//! - A feature that cannot be translated or replayed is replaced by a base
//!   feature holding the file's bodies after it (the fallback), and the
//!   timeline continues on those bodies.
//! - The report ([`report`]) tells per item how it came in and how the
//!   final bodies agree with the stored design.
//!
//! The importer is generic over the [`Kernel`]; `mitcad-ffi` runs it with
//! OCCT and the bodies of the `.f3d` file.
//!
//! Components (F6, [`components`]): the file's components and occurrences
//! become Mitcad's before the replay, and every item goes into its
//! component, whose bodies are in its own coordinates as the ASM blobs
//! store them; the occurrences place them in the design.
//!
//! This crate is the replay's core (mitcad#785): the families that it
//! reaches only through a few entry points are crates above it (the
//! joints, sheet metal, primitives and appearances: `mitcad-import-joints`,
//! `mitcad-import-sheet`, `mitcad-import-primitives`,
//! `mitcad-import-appearances`), reached through [`Families`];
//! `mitcad-import` puts them together ([`replay_design`]) and re-exports
//! this crate's public paths. `Importer`, its fields and the modules are
//! public for those crates and for the replay's tests there.

// The report of the appearances and materials of bodies and faces
// (mitcad#228), held by the design's report; the appearances themselves
// come in in `mitcad-import-appearances` (mitcad#791).
pub mod appearance_report;
pub mod components;
// Vector helpers and the file's units (in `mitcad-import-base`).
pub use mitcad_import_base::geom;
pub mod history;
pub mod params;
// Components of other documents filled from their files (mitcad#196).
pub mod references;
// Where the files of the documents a design refers to are (mitcad#196).
pub mod reference_folder;
// Components of other documents filled before the replay (mitcad#196).
mod prefill;
// The occurrence an entity of another document is in (mitcad#196).
mod focus;
pub mod report;
pub mod sketch;

#[doc(hidden)]
pub mod features;
#[doc(hidden)]
pub mod ops;
#[doc(hidden)]
pub mod refs;
// Sweeps, pipes and lofts (F3).
mod sweeps;
// The faces and edges that can give a joint's side its frame, kept per
// body for the joints family (mitcad#87, mitcad#785).
pub mod frames;
// Captured positions (mitcad#75).
#[doc(hidden)]
pub mod captures;
pub use captures::InsidePosition;
// The material a history state removed (mitcad#85).
mod removed;
// The learning dump of settled items (mitcad#96).
pub mod learn;
// Profile regions from the decoded loops (mitcad#96).
mod profiles;
// Bodies by the item that made them, consumed combine tools (mitcad#96).
mod producers;
// Pre-existing bodies of a receiving document are outside this replay.
use mitcad_import_base::body_scope;
// Linked sketch curves on the edges they project.
mod snap;
// Bodies the file removed from the design.
mod removal;
// Bodies by their records (mitcad#1808).
mod records;
// Bodies the file cut and pasted into other components.
mod pasting;
pub use pasting::{Commands, RunCommand};
// Sketches on other components' faces, linked curves as projections
// (mitcad#225).
mod linked;
// The control cages of Form bodies kept with their bodies (mitcad#1365).
mod cages;
// Failed definitions and what depends on them kept editable (mitcad#7372).
#[doc(hidden)]
pub mod preserve;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
// The import's clock (mitcad#874): every time limit of the replay is on it.
pub(crate) use mitcad_model::monitor::{now, pace, since};
use std::sync::atomic::{AtomicU64, Ordering};

use mitcad_dump::ItemState;
use mitcad_dump::{CoilDetail, Detail, Dump, PrimitiveDetail, TimelineItem};
use mitcad_model::assembly::inverse;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::{
    BaseInput, BodyUid, ComponentUid, Document, FeatureUid, ImportBody, Kernel, KernelError,
    OccurrenceUid, RecomputeMonitor, SketchFrame, Transform,
};
use serde_json::{Map, Value};

pub use history::{NoGeometry, Oracle, SheetSig, Sig, StoredBody, StoredGeometry};
// Mesh bodies the file stores (mitcad#1366).
pub use history::{MeshData, StoredMesh};
pub use refs::DEFAULT_GEOMETRIC_TOLERANCE;
// The progress of an import and the one running on this thread, shared with
// the other imports (`mitcad-import-base`).
pub use mitcad_import_base::{Helper, Progress, Ticking, abandoned, current_progress, tick};
// When the memory guard gives the allocator's free memory back (mitcad#885).
pub use mitcad_import_base::FreeMemoryRelease;
// The memory guard's judgement of its measurements (mitcad#1505).
pub use mitcad_import_base::{ImportMemoryGuard, memory_guard};
// The one replay deadline of an import with a time limit (mitcad#5892).
pub use mitcad_import_base::{ImportDeadline, deadline};
// The outcomes of the .ipt, .iam and .dwg imports (mitcad#1051).
pub use mitcad_import_base::outcomes;
// The search for the files an assembly refers to (mitcad#6464).
pub use mitcad_import_base::file_search;
// The memory guard of an import as a whole (mitcad#6464).
pub use mitcad_import_base::whole_import;
// The status of every row of an import's report and its verdict
// (mitcad#1893).
pub use mitcad_import_base::report_status;
pub use report::{
    BodyReport, ComponentReport, DesignReport, DeviationPart, ImportReport, InputProvenance,
    ItemReport, JointReport, LightBulbReport, LowMemoryReport, Outcome, ReferenceItemReport,
    ReferenceReport, ReplacedReport, ReplayResult, RetryQuestionReport, RetryReport, StepSeconds,
    StopReport,
};

use params::ParamMap;

/// Import settings.
#[derive(Debug, Clone)]
pub struct Options {
    /// Check the replay against the ASM history and let it choose what the
    /// dump leaves open: the profiles, edges and bodies of the items
    /// (core/import/docs/f3d-history.md). Off (`--no-verify`), the history
    /// is not used at all: the items take their definitions as decoded, an
    /// item that fails has no state of its own to fall back to (with
    /// `fallback`, the file's final bodies stand in from it on,
    /// `Importer::failed`), the replay may differ from the file, and the
    /// report says the history was not used (`HistoryReport::not_used`,
    /// mitcad#5206). On by default.
    pub verify: bool,
    /// Replace items that cannot be replayed with the file's bodies (a base
    /// feature at the item's place). Off (`--no-fallback`), such items are
    /// left out (skipped, with the reason) and the timeline continues
    /// without them. On by default.
    pub fallback: bool,
    /// Preserve Parametric History (`--preserve-history`, mitcad#7372): an
    /// item whose definition does not build, or builds something else than
    /// the file's, stays with that definition, and so do the items that
    /// depend on it; a placeholder stands for an item no definition is
    /// translated for. No stored body takes the place of a result, whatever
    /// `fallback` says ([`Options::falls_back`]): the file's states only
    /// check the items and tell what their picks are (`preserve.rs`). Off
    /// by default (Preserve Geometry).
    pub preserve_history: bool,
    /// The most definitions tried for one item, after one set of bodies.
    pub max_candidates: usize,
    /// The most definitions evaluated for one item in all.
    pub max_attempts: usize,
    /// Seconds after which no more definitions are tried for an item:
    /// [`DEFAULT_ITEM_SECONDS`] unless the caller asks for others
    /// (`mitcad-cli import-f3d --item-time`, the import's `item_seconds`;
    /// mitcad#7056, [`Options::item_seconds_of`]).
    pub item_seconds: f64,
    /// A factor on the time an item is tried from its own start first
    /// (half of `item_seconds`, [`Options::own_start_seconds`];
    /// mitcad#847): a debug build's checks give their slowdown, so that an
    /// item that gives its state that way (a path pattern of 372 copies,
    /// 18 s in a debug build) does not run out of its time on a busy
    /// machine. It scales the other short time of a route tried first too,
    /// a thread's sizing offset's ([`Options::sizing_offset_seconds`],
    /// mitcad#874). The item's other routes keep their times: an item that
    /// falls back spends each of them in full, and scaled they made it
    /// several times as slow. 1 by default.
    pub own_start_scale: f64,
    /// The time scale of a slower machine's tests (`MITCAD_TEST_TIME_SCALE`,
    /// mitcad#2683; the bridges give
    /// `mitcad_model::abandon::test_time_scale`): a factor on every time of
    /// an item, its whole time ([`Options::item_time`]), its own start's
    /// (half of it) and a thread's sizing offset's, so that an item that
    /// takes 70 s on a machine three times slower is not cut short at the
    /// 60 s it is given on the usual machines. 1 by default and in a user's
    /// import.
    pub time_scale: f64,
    /// How many history states a fallback may skip at once.
    pub fallback_states: usize,
    /// Compare the final bodies geometrically (surface deviation), not only
    /// by volume.
    pub compare: bool,
    /// Also measure, by their points only, the final bodies of more faces
    /// than are measured otherwise (300) whose volume is not the file's
    /// within 1e-6 (with `compare`, mitcad#6526): for an import that keeps a
    /// replay only where its bodies agree with the stored ones, which such a
    /// body's volume alone cannot tell. Off by default.
    pub compare_many_faces: bool,
    /// Merge the import into one undo step with this label.
    pub undo_label: Option<String>,
    /// Seconds after which the remaining items take the file's bodies without
    /// trying definitions (the history's states where they are known).
    pub time_limit: Option<f64>,
    /// Timeline items (indices) the geometry kernel hung on in an earlier
    /// try: they take the file's bodies without trying definitions.
    pub hung_items: Vec<i64>,
    /// Where the import is, for a watchdog on another thread.
    pub progress: Option<Arc<Progress>>,
    /// A request to stop early (T1e, the user's Stop; `mitcad-ffi` gives
    /// the document's job): once it is cancelled, the modelling items from
    /// the one being replayed on take the file's bodies without trying (more)
    /// definitions, as after the time limit, and the final bodies are
    /// compared by volume only; the report says where it stopped
    /// ([`DesignReport::stopped`]). While definitions are tried it is the
    /// document's monitor, so that the kernel cuts a long operation short
    /// (P7e); its test delay slows them down.
    pub stop: Option<Arc<RecomputeMonitor>>,
    /// The item an earlier try stopped at (run again after the kernel hung
    /// in it, `mitcad-ffi`): it and the modelling items after it take
    /// the file's bodies as after a stop.
    pub stop_at: Option<i64>,
    /// The timeline items replayed, as ranges of indices (first and last,
    /// both included), for a test that checks some items of a long timeline
    /// (mitcad#5992); None: every item. The modelling items outside the
    /// ranges take the file's bodies without trying definitions
    /// ([`LEFT_OUT`]), those in a row as one base feature right before the
    /// next item in a range, so that it starts from the file's state before
    /// it. Sketches, planes and the assembly's items outside the ranges are
    /// still made, on the bodies as they are then. It goes with the file's
    /// history: without one the stored design stands in from the first item
    /// left out on.
    pub replay_only: Option<Vec<(i64, i64)>>,
    /// Modelling items whose definitions an earlier try found no state for,
    /// with why ([`Progress::failed_items`]; run again after the kernel
    /// hung on a later item, `mitcad-ffi`): the items before the hung one
    /// replay as before, so these take the file's bodies again at once,
    /// with the same reason, without trying their definitions a second time
    /// (a pattern of a thousand copies can take minutes a try).
    pub failed_items: Vec<(i64, String)>,
    /// The threads that evaluate an item's definitions (mitcad#95): with
    /// more than one, workers evaluate the definitions ranked after the
    /// one being evaluated, each on its own copy of the document, and the
    /// import takes their results in rank order (the same import as with
    /// one, faster). 1 (the default): one after another on the import's
    /// thread.
    pub threads: usize,
    /// Starts the workers' threads (None: plain threads with
    /// [`WORKER_STACK`]).
    pub spawn: Option<Spawner>,
    /// Write the learning dump of the items the history settled
    /// (mitcad#96, [`learn`]).
    pub learn: Option<learn::LearnOptions>,
    /// Check the bodies a definition that gives an item's history state
    /// made or changed with the geometry kernel's checker
    /// ([`Kernel::is_valid`]): one that makes an invalid body is not taken,
    /// and the item takes the file's bodies (the `.ipt` import, mitcad#60:
    /// a boolean checked only near its change), whichever way it is taken
    /// for the state (`judging.rs`, mitcad#6465).
    ///
    /// [`Kernel::is_valid`]: mitcad_model::Kernel::is_valid
    pub validate: bool,
    /// How far (mm) the replay's geometry may be from the file's where no
    /// exact result is (mitcad#224; default 0.01 mm,
    /// [`DEFAULT_GEOMETRIC_TOLERANCE`]): the second pass of the lookups of
    /// decoded edges, faces and vertices in the replay (within 1e-3 mm
    /// first; `refs::geometric_tolerance` on the import's thread, for the
    /// crate's own matchers) and the face distance of the
    /// geometric check of an item's new faces, and how far a sketch's
    /// solved points may move where its regions stay (mitcad#396). Volume
    /// and area checks keep their relative tolerances. The report gives it
    /// ([`DesignReport::geometric_tolerance`]) and each item's largest
    /// deviation beyond the exact tolerance.
    pub geometric_tolerance: f64,
    /// What a retry of an item on the file's exact state does with the
    /// replay's bodies that match the state (mitcad#283, [`retry`]): None
    /// keeps them, as [`RetryBodies::Keep`].
    pub retry_bodies: Option<Arc<RetryChoice>>,
    /// Which items whose decoded definition builds a result that deviates
    /// from the file's stay parametric with it (mitcad#379,
    /// [`deviations`]); the others take the file's bodies (the default).
    /// The report lists every such result with its numbers either way.
    pub accept_deviations: AcceptDeviations,
    /// The model's JSON commands (mitcad#778, [`Commands`]): a cut and
    /// paste whose translation is a command (Move to Component) runs it
    /// through them, without design policy checks. The import does not
    /// depend on the api crate: its callers (`mitcad-ffi`, the tests) pass
    /// the api's `command`. None: such a paste is not moved by a command
    /// and takes the usual route.
    pub commands: Option<Commands>,
    /// Turn a design modelled with another up direction (its Front view
    /// not MitCad's) so that it stands on Z up after the replay, as Reorient
    /// Design does (mitcad#1937, [`upright`]). Off by default: the designs
    /// of other documents a design refers to keep their own coordinates,
    /// which the design's placements of them assume.
    pub upright: bool,
    /// The name of the document replayed, when it is one the design opened
    /// refers to (mitcad#2635): each item's trace names it (`item document:
    /// <name>`), so that the application's progress dialog says whose items
    /// it counts. None for the design opened.
    pub document_name: Option<String>,
    /// The history's states may end before the timeline does (the `.sldprt`
    /// import, mitcad#2930: the imported body a part's history starts from
    /// is its only state). A modelling item after the last state, once the
    /// replay has reached it with nothing pending and no later item has a
    /// state, has nothing to be checked against: it replays as in a design
    /// without a history (its first definition that builds; the final
    /// bodies are compared with the stored ones at the end). Off by
    /// default: such an item is matched against the states.
    pub states_may_end: bool,
    /// The derives (timeline indices) made in a design being imported
    /// around this one, which places this document itself (mitcad#2966,
    /// [`derive::item_sources`]): their bodies are copies of that design's
    /// own parts and are hidden after the replay. Empty for the design
    /// opened.
    pub context_derives: Vec<i64>,
    /// The documents (URNs) the design refers to whose files were found
    /// only at another version than the one the design uses (mitcad#4035):
    /// a derive of their bodies whose result is not the file's comes in as
    /// the bodies the file stores for it.
    pub other_versions: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            verify: true,
            fallback: true,
            preserve_history: false,
            max_candidates: 20,
            max_attempts: 40,
            item_seconds: DEFAULT_ITEM_SECONDS,
            own_start_scale: 1.0,
            time_scale: 1.0,
            fallback_states: 6,
            compare: true,
            compare_many_faces: false,
            undo_label: None,
            time_limit: None,
            hung_items: Vec::new(),
            progress: None,
            stop: None,
            stop_at: None,
            replay_only: None,
            failed_items: Vec::new(),
            threads: 1,
            spawn: None,
            learn: None,
            validate: false,
            geometric_tolerance: DEFAULT_GEOMETRIC_TOLERANCE,
            retry_bodies: None,
            accept_deviations: AcceptDeviations::None,
            commands: None,
            upright: false,
            document_name: None,
            states_may_end: false,
            context_derives: Vec::new(),
            other_versions: Vec::new(),
        }
    }
}

impl Options {
    /// Whether stored bodies may take the place of results:
    /// [`Options::fallback`], and never with [`Options::preserve_history`].
    pub fn falls_back(&self) -> bool {
        self.fallback && !self.preserve_history
    }

    /// The seconds an item is tried from its own start
    /// ([`Options::own_start_scale`]): half of `item_seconds`, scaled by a
    /// factor above 0 (else 1).
    pub fn own_start_seconds(&self) -> f64 {
        self.item_time() / 2.0 * self.first_route_scale()
    }

    /// The time a thread on faces sized by offsets is given
    /// ([`SIZING_OFFSET_SECONDS`], [`Options::own_start_scale`],
    /// [`Options::time_scale`]).
    pub fn sizing_offset_seconds(&self) -> f64 {
        SIZING_OFFSET_SECONDS * self.first_route_scale() * self.scale_of_time()
    }

    /// The seconds after which no more definitions are tried for an item:
    /// `item_seconds` times [`Options::time_scale`] (mitcad#2683).
    pub fn item_time(&self) -> f64 {
        self.item_seconds * self.scale_of_time()
    }

    /// [`Options::time_scale`] when a number of at least 1, else 1: a
    /// slower machine's tests only lengthen the times.
    pub(crate) fn scale_of_time(&self) -> f64 {
        let scale = self.time_scale;
        if scale.is_finite() && scale >= 1.0 {
            scale
        } else {
            1.0
        }
    }

    /// The [`Options::item_seconds`] of the seconds a caller gives
    /// (mitcad#7056): those when they are a number above 0, else
    /// [`DEFAULT_ITEM_SECONDS`].
    pub fn item_seconds_of(seconds: Option<f64>) -> f64 {
        seconds
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(DEFAULT_ITEM_SECONDS)
    }

    /// The [`Options::own_start_scale`] of a factor a caller gives
    /// (`mitcad-cli import-f3d --own-start-time-scale`, the import's
    /// `own_start_time_scale`, mitcad#847): the factor when it is a number
    /// above 0, else 1.
    pub fn own_start_scale_of(factor: Option<f64>) -> f64 {
        factor.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0)
    }

    /// [`Options::own_start_scale`] when above 0, else 1.
    fn first_route_scale(&self) -> f64 {
        let scale = self.own_start_scale;
        if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        }
    }
}

/// A sketch that was imported.
#[derive(Debug, Clone)]
pub struct SketchInfo {
    pub uid: FeatureUid,
    /// Entity id in the file → Mitcad id.
    pub ids: HashMap<String, String>,
    /// The sketch's frame in model space (mm).
    #[allow(dead_code)]
    pub frame: SketchFrame,
}

/// Definitions to try for an item: usually one feature, several when
/// Mitcad needs one per body (a fillet of edges on two bodies).
#[derive(Debug, Clone)]
pub struct Candidate {
    /// The definitions, shared with the other imports' candidates; reached
    /// as `candidate.defs`.
    pub core: CandidateCore,
    /// What it assumes, for the report.
    pub note: Option<String>,
    /// A guess only the history can confirm: not used without one.
    pub guess: bool,
    /// Design-input provenance for reporting only. `guess` controls
    /// replay policy and may also describe a geometry representation.
    pub input_provenance: InputProvenance,
    /// The volume it should add (negative: remove), mm³, when it can be
    /// estimated without the kernel; guesses closest to the history's next
    /// states are tried first.
    pub predicted: Option<f64>,
    /// What a rule the learning dump proved reads from the item (the
    /// decoded profile regions, axis and operation of an extrusion or
    /// revolution, mitcad#96), or what the file's history shows (a
    /// mirror's held object, mitcad#2711; the inner element a pattern of
    /// a pattern copies alone, mitcad#3029): tried before the candidates
    /// ranked by their volume, in its own order.
    pub first: bool,
    /// A pattern along the file's stored vectors, where the entities that
    /// the same pattern before it names run along those vectors in the
    /// replay too (W-782): the same copies, so it is evaluated only once
    /// that one has ended without being taken, neither ahead beside it nor
    /// while it is merely slow. Not left out: the entity can be refused (one
    /// on a body of another component) or its copies can miss the bodies
    /// where the vector's do not.
    pub along_vectors: bool,
}

impl std::ops::Deref for Candidate {
    type Target = CandidateCore;

    fn deref(&self) -> &CandidateCore {
        &self.core
    }
}

impl std::ops::DerefMut for Candidate {
    fn deref_mut(&mut self) -> &mut CandidateCore {
        &mut self.core
    }
}

impl Candidate {
    pub fn new(def: Value) -> Self {
        Self {
            core: CandidateCore::new(def),
            note: None,
            guess: false,
            input_provenance: InputProvenance::Unknown,
            predicted: None,
            first: false,
            along_vectors: false,
        }
    }

    /// Where the inputs came from, for items whose translation knows it
    /// (the assembly items: `joints.rs`, `relationships.rs`).
    pub fn with_provenance(mut self, provenance: InputProvenance) -> Self {
        self.input_provenance = provenance;
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// How closely its result must match the history (relative): lofts
    /// with end conditions or rails follow Mitcad's own rules for them
    /// (reference/sweeps-surfaces.md, `loft`), which do not give every stored surface
    /// exactly (round sections stored as polynomial circles, rails with end
    /// conditions), so they get the looser [`history::CONVENTIONS`]; so do
    /// replace faces (P5: continued B-splines, which side of a target).
    /// So do the fillet and chamfer options P6 builds itself: curvature
    /// continuous fillets of MitCad's quintic (not those of the file's two
    /// quartic spans, mitcad#3878), asymmetric and mid radius fillets,
    /// setback corners, and miter and blend chamfer corners.
    pub fn tolerance(&self) -> f64 {
        let conventions = |def: &Value| {
            let imposes = |key: &str| {
                def.get(key)
                    .and_then(|c| c["type"].as_str())
                    .is_some_and(|t| t != "free" && t != "point_sharp")
            };
            let loft = def["type"] == "loft"
                && (def["rails"].as_array().is_some_and(|r| !r.is_empty())
                    || imposes("start_condition")
                    || imposes("end_condition"));
            let own_set = |set: &Value| {
                // (A G2 set of two quartic spans follows the file's own
                // cross-section, mitcad#3878.)
                (set["continuity"] == "curvature" && set["section"] != "two_span")
                    || set["size"]["type"] == "asymmetric"
                    // (Mid radii by the natural law follow the file's own
                    // law, mitcad#3687.)
                    || (set["size"]["mid"].as_array().is_some_and(|m| !m.is_empty())
                        && set["size"]["law"] != "natural")
            };
            let fillet = def["type"] == "fillet"
                && (def["rolling_ball_corners"] == false
                    || def["sets"]
                        .as_array()
                        .is_some_and(|s| s.iter().any(own_set)));
            let chamfer = def["type"] == "chamfer"
                && def["corner"]
                    .as_str()
                    .is_some_and(|c| c == "miter" || c == "blend");
            loft || fillet || chamfer || def["type"] == "replace_face"
        };
        if self.defs.iter().any(conventions) {
            history::CONVENTIONS
        } else {
            history::RELATIVE
        }
    }
}

/// An item that failed and waits for the history to tell what it did.
#[derive(Debug, Clone)]
pub struct Pending {
    /// Its entry in the report.
    report: usize,
    reason: String,
}

/// Where the replay's bodies come from before a candidate is tried.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Before {
    /// As they are (the pending items changed nothing).
    Keep,
    /// Replaced by a history state (the pending items' fallback).
    State(usize),
    /// Brought to a history state for a retry on it exactly, the bodies
    /// that match it treated as [`Retry`] says (mitcad#283).
    Exact(usize, Retry),
}

/// The first history state a candidate's result is matched against when
/// its bodies come from `before`, the replay being at `cursor`: the one
/// after the state the bodies stand for (as the definition loop of
/// [`Importer::verified_without_state_in`] takes it).
fn before_start(before: Before, cursor: Option<usize>) -> usize {
    match before {
        Before::Keep => cursor.map_or(0, |c| c + 1),
        Before::State(q) | Before::Exact(q, _) => q + 1,
    }
}

/// A base feature whose stored bodies came in with their faces narrower
/// than the geometric tolerance taken out (mitcad#4822,
/// [`Importer::cleaned_bases`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CleanedBase {
    pub uid: FeatureUid,
    /// Each cleaned body's key ([`StoredKey`]) and how many faces it lost.
    pub bodies: Vec<(StoredKey, usize)>,
    /// The report entry of the item replayed when it was made.
    pub made_at: usize,
}

/// A stored body as the cleaning of its narrow faces knows it (mitcad#4822,
/// [`Importer::cleaned_bodies`]): by its id (`StoredBody::id`), else by
/// where it comes from (`StoredBody::source`, one state's body), so that a
/// body without an id is cleaned once and its faces count once too.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StoredKey {
    Id(u64),
    Source(String),
}

impl StoredKey {
    pub fn of<S>(body: &StoredBody<S>) -> Self {
        body.id
            .map_or_else(|| Self::Source(body.source.clone()), Self::Id)
    }
}

pub struct Importer<'a, K: Kernel> {
    pub doc: &'a mut Document<K>,
    pub body_scope: body_scope::Guard,
    pub dump: &'a Dump,
    pub options: &'a Options,
    pub oracle: Oracle<'a, K::Shape>,
    pub params: ParamMap,
    pub sketches: HashMap<i64, SketchInfo>,
    /// Timeline index → the feature made for it (construction geometry,
    /// features that later items refer to).
    pub features: HashMap<i64, FeatureUid>,
    pub report: DesignReport,
    pub pending: Vec<Pending>,
    /// Items whose definitions were tried against their state (a
    /// translation gave some), for the items that failed in the file
    /// (mitcad#156).
    pub defined: std::collections::HashSet<i64>,
    /// Without a history: the bodies were replaced by the stored design.
    pub at_final: bool,
    /// The item being replayed comes after the history's last state
    /// ([`Options::states_may_end`]): it replays as in a design without a
    /// history, its choices made against the final bodies as there.
    pub past_states: bool,
    /// The last cut whose regions [`Importer::filled_set`] chose by the
    /// stored bodies emptied them as much on both sides of its sketch: a
    /// cut both ways (mitcad#2930).
    pub cut_both_sides: bool,
    /// How far (mm, along its sketch's normal) from its sketch the
    /// extrusion being replayed starts: its regions are told by the stored
    /// bodies' material from there on (mitcad#6526).
    pub region_start: f64,
    /// How the body the extrusion being replayed works on is moved by the
    /// history's later moves ([`Importer::moved_after`]): its regions are
    /// told by the stored body taken back (mitcad#6526).
    pub region_moved: Option<mitcad_model::Transform>,
    /// The unit direction (on its sketch's normal's side) the extrusion
    /// being replayed runs along where that is not its sketch's normal: its
    /// regions are told by the material along it (mitcad#6526).
    pub region_along: Option<[f64; 3]>,
    /// When the import started (for `Options::time_limit`; on the
    /// import's clock, [`now`]).
    pub started: std::time::Instant,
    /// The file's components as Mitcad's, and the items in them.
    pub components: components::Components,
    /// The component of the item being replayed.
    pub component: ComponentUid,
    /// Sketches imported again into another component than the first
    /// (the file's new-component features use their parent's sketches), by
    /// sketch index and component, with the transform that moved them.
    pub sketch_copies: HashMap<(i64, ComponentUid), (Transform, SketchInfo)>,
    /// The profile sketches of parts of items in other components made
    /// before the items' own operations, by the part's index
    /// (`Importer::part_face_sketch`, mitcad#1347).
    pub part_sketches: HashMap<i64, features::PartFaceSketch>,
    /// The modelling item the import stopped at ([`Options::stop`]).
    pub stopped_at: Cell<Option<i64>>,
    /// A modelling item's definitions are being tried: the stop request
    /// is the document's monitor ([`Importer::try_candidate`]).
    pub trying: bool,
    /// Other definitions of extrusions that gave their states exactly, by
    /// feature, for later patterns and mirrors of them.
    pub alternatives: HashMap<FeatureUid, Alternatives>,
    /// Set while [`Importer::try_state`] translates a fillet or chamfer:
    /// its edge guesses come one history state at a time.
    pub guesses: Option<Guesses>,
    /// Set while a combine is tried on bodies that carry an earlier item's
    /// approximation (mitcad#181): only its decoded definitions there, its
    /// guesses on the state before it exactly ([`Importer::verified_at`]).
    pub defer_guesses: bool,
    /// The history state of the item being verified, where the history
    /// names it ([`Importer::verified`]): the states after it are later
    /// items', so the look ahead for its definitions ends there
    /// ([`Importer::lookahead`], mitcad#658).
    pub own_state: Option<usize>,
    /// Why the item's last try ([`Importer::try_state`]) had no definitions
    /// at all (its translation failed); None when it had some.
    pub untranslated: Option<String>,
    /// Set by the change check when a result whose change the volumes
    /// settle was refused by its faces (`geometric::loosely_by_volume`,
    /// mitcad#4830), cleared where the try was cut short by its time
    /// ([`Turns::note`]); read after an item's try from its own start
    /// ([`own_operations_shown`], mitcad#5075).
    pub faces_refused: bool,
    /// Set once the first item whose bodies depart from its history state
    /// had its faces traced against the state's (`departure`,
    /// `MITCAD_IMPORT_TRACE_DEVIATION`, mitcad#5353).
    pub departure_traced: bool,
    /// How many more faces the replay's bodies had than the history state
    /// of the item traced last (fewer where negative), and how many items
    /// had their extra faces traced (`departure::trace_extra_faces`,
    /// `MITCAD_IMPORT_TRACE_DEVIATION`, mitcad#5658).
    pub face_surplus: i64,
    pub surplus_traced: usize,
    /// The fonts the texts of the item's extrusion ask for that are not
    /// installed ([`Importer::fonts_not_installed`]), set by its translation:
    /// the cause its note names first when no definition gives the file's
    /// result (mitcad#4196).
    pub missing_fonts: Vec<String>,
    /// Set by [`Importer::try_state`] when a definition of the item failed
    /// in the geometry kernel ([`kernel_failure`]): the item is then tried
    /// again on the file's state before it exactly ([`Importer::verified_at`]).
    pub kernel_failed: bool,
    /// Set by [`Importer::try_state`] where every definition of the item
    /// is a fillet or chamfer naming its body and none of them built a
    /// result (each failed or was cut short by its time): the bodies they
    /// round or bevel, by uid. A retry on the file's state before it that
    /// keeps all of these bodies would evaluate the same definitions on
    /// the same bodies again, and is not made (mitcad#5498). None
    /// otherwise.
    pub unbuilt_dressups: Option<BTreeSet<String>>,
    /// The base features that brought the bodies to the state before an
    /// item from its start (`StoredGeometry::item_start`): the operations
    /// no item names right before its own, made by it (a split's first
    /// piece), by item index ([`Importer::made_by`]).
    pub start_bases: HashMap<i64, FeatureUid>,
    /// The slivers of an extrusion's decoded set of regions (their region
    /// keys, `RegionSet::variants` in `features.rs`, mitcad#4069), by item
    /// index: only the definition without exactly these is the set without
    /// its slivers ([`sliver_free_after`], mitcad#5206).
    pub sliver_profiles: HashMap<i64, Vec<String>>,
    /// When the time of the item being replayed (or of the part of it
    /// being tried) is over: the definitions being tried stop there, also
    /// inside the kernel's long operations ([`Importer::interruptible`],
    /// mitcad#69).
    pub deadline: Option<std::time::Instant>,
    /// The file's captured positions, and where they leave the
    /// occurrences (mitcad#75).
    pub captures: captures::Captures,
    /// The times the process had run low on memory when the import last
    /// released what it could ([`Importer::release_memory`]).
    pub memory_released: u64,
    /// The circular edges and faces of each body that can give a joint's
    /// side its frame, with the body's version (mitcad#87).
    pub frame_entities: std::cell::RefCell<frames::FrameEntities>,
    /// The edges fillets round only where the body has them
    /// ([`lost_edges`], mitcad#3375), by their names: points (mm) along
    /// each where its two faces' surfaces meet, beside the curve the file
    /// stores for it, on the original.
    pub lost_edges: std::cell::RefCell<std::collections::BTreeMap<String, Vec<mitcad_dump::Vec3>>>,
    /// The workers of this import that still run ([`ahead`], mitcad#95).
    pub workers: Arc<std::sync::atomic::AtomicUsize>,
    /// What the learning dump keeps ([`Options::learn`]).
    pub learn: Option<learn::Store>,
    /// Timeline index → the fillets and chamfers made for it (a tapped
    /// hole's thread, mitcad#719), which patterns and mirrors of the item
    /// repeat on their copies (mitcad#105).
    pub dressups: HashMap<i64, Vec<FeatureUid>>,
    /// What the timeline's notes of the import are made of (mitcad#170).
    pub notes: timeline_notes::Notes,
    /// The items suppressed in the file in a row, built until the next
    /// item that is not (mitcad#180).
    pub suppressed: suppressed::Run,
    /// Items that made components together with an item before them: the
    /// feature the first made for each of them, and its note
    /// ([`Importer::component_from_bodies`]).
    pub made_ahead: HashMap<i64, (FeatureUid, String)>,
    /// The documents the components of other documents are filled from
    /// before the replay ([`replay_design`]).
    pub sources: Option<&'a HashMap<String, references::Referenced<'a, K>>>,
    /// What filled them, for the end of the import ([`prefill`]).
    pub linker: Option<references::Linker>,
    /// The occurrence path each reference to an entity of another document
    /// is in, by the reference's object id ([`focus`]).
    pub focus_paths: HashMap<u64, Vec<focus::Hit>>,
    /// The occurrence path each body found for such a reference is in, for
    /// the links of the features that use it ([`focus`]).
    pub link_paths: std::sync::Mutex<HashMap<BodyUid, Vec<OccurrenceUid>>>,
    /// The replay's bodies that match the history state of the item's retry
    /// on it exactly, which stay ([`retry`], mitcad#283); None before they
    /// are found.
    pub exact_pairs: Option<Vec<retry::Pair>>,
    /// Nanoseconds the import waited for the user's answer ([`retry`]),
    /// left out of the items' and the import's time (`learn::Clock`).
    pub waited: Arc<AtomicU64>,
    /// The deviating results recorded for the item being replayed
    /// ([`deviations`], mitcad#379).
    pub deviations: Vec<deviations::Recorded>,
    /// The bodies that carry an accepted deviation, with what they differ
    /// by from the file's bodies they stand for.
    pub deviated: HashMap<BodyUid, deviations::Offset>,
    /// The earlier `deviated`, each with the undo depth it was replaced at.
    pub deviated_log: Vec<(usize, HashMap<BodyUid, deviations::Offset>)>,
    /// The points of each deviation (report entry, points, component), for
    /// the faces to select at the end.
    pub deviation_points: Vec<(usize, Vec<[f64; 3]>, ComponentUid)>,
    /// The replay's families in the crates above this one ([`Families`],
    /// mitcad#785).
    pub families: &'a dyn Families<K>,
    /// The mesh bodies brought in, by their mesh body records
    /// ([`StoredMesh::id`]), for their materials and appearances
    /// (`meshes.rs`, mitcad#1376).
    pub mesh_bodies: Vec<(u64, BodyUid)>,
    /// The mesh body records brought in where they stood before the moves
    /// the replay makes of them (`meshes.rs`, mitcad#2899).
    pub meshes_before_moves: Vec<u64>,
    /// The timeline index of the item being translated (mitcad#1808: a
    /// body's record is where a later cut and paste puts it, `records.rs`).
    pub translating: Option<i64>,
    /// The body objects cut and pasted into other components, with the
    /// last item that does so (`records.rs`), worked out once.
    pub cut_sources: std::cell::OnceCell<HashMap<u64, i64>>,
    /// The extrusions' definitions, and the items that failed in the file
    /// with the feature whose tool holds theirs, for later mirrors of them
    /// (`unchanged.rs`, mitcad#2711).
    pub unchanged: unchanged::Unchanged,
    /// The cuts and pastes whose bodies were cut from another design
    /// (timeline indices, mitcad#4045): the base feature of the bodies
    /// pasted is their translation (`Importer::retire_cut_from_elsewhere`
    /// in `ops.rs`).
    pub pasted_from_elsewhere: std::collections::HashSet<i64>,
    /// Stored bodies with their faces narrower than the geometric
    /// tolerance taken out, and how many, by body ([`StoredKey`]; None: the
    /// body has none, or they could not be taken out), worked out once
    /// (mitcad#4822).
    pub cleaned_bodies: HashMap<StoredKey, Option<(K::Shape, usize)>>,
    /// The base features whose stored bodies had faces taken out so, with
    /// how many of each body (by its id, when it has one) and the report
    /// entry of the item replayed when they were made, until an item has
    /// run on them (`Importer::note_cleaned`).
    pub cleaned_bases: Vec<CleanedBase>,
    /// Set while a history state's bodies are brought in for the items to
    /// run on ([`Importer::fallback_to_as`]): their faces narrower than the
    /// geometric tolerance are taken out first.
    pub cleaning: bool,
    /// The replay is at its end ([`Importer::finish`]): the stored bodies
    /// brought in now, which no item runs on, stay as the file stores them.
    pub finishing: bool,
    /// The document's undo depth before the import: the steps after it
    /// become the import's one as the replay goes ([`Options::undo_label`],
    /// mitcad#5976).
    pub undo_floor: usize,
    /// Where the file has the design's own occurrences at the end of its
    /// timeline, each in its parent: they start there
    /// ([`Importer::set_up`]), and an import that ends its walk early puts
    /// them back there ([`Importer::place_at_file_ends`], mitcad#6475).
    pub file_ends: Vec<(OccurrenceUid, Transform)>,
    /// How many items in a row the replay has walked with the process low
    /// on memory ([`ITEMS_LOW_ON_MEMORY`], mitcad#6475).
    pub items_low: usize,
    /// The item being replayed has less than its own time, as the import's
    /// time limit comes before the end of that (mitcad#6827).
    pub item_short: bool,
    /// A definition of the item being replayed was cut short in a try that
    /// gave no state ([`Turns::note`]), whatever the item's reason says:
    /// it may be that of another one evaluated after it (mitcad#6827).
    pub definition_cut: bool,
    /// The item from which on the timeline was not walked, as the memory
    /// stayed low (its name), for the report's warning.
    pub low_from: Option<String>,
    /// What Preserve Parametric History keeps while it replays
    /// ([`Options::preserve_history`], `preserve.rs`, mitcad#7372).
    pub preserve: preserve::State<K::Shape>,
}

/// The families of the replay in the crates above this one (mitcad#785):
/// the timeline walk reaches them only through this trait, which
/// `mitcad-import` fills with them, so that this crate does not depend on
/// them and an edit in one of them does not rebuild the replay's core.
pub trait Families<K: Kernel> {
    /// An assembly item: a joint, an as-built joint, a joint origin, a
    /// captured position, a rigid group, a ground item or an assembly
    /// relationship (`mitcad-import-joints`, mitcad#55).
    fn assembly_item(
        &self,
        importer: &mut Importer<'_, K>,
        at: usize,
        index: i64,
        item: &TimelineItem,
    );

    /// The candidates of a sheet-metal item (`mitcad-import-sheet`,
    /// mitcad#211).
    fn sheet_item(
        &self,
        importer: &mut Importer<'_, K>,
        index: i64,
        item: &TimelineItem,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;

    /// An ordinary rounding's or chamfer's candidates, each tried first as
    /// the sheet corners it rounds or bevels (`mitcad-import-sheet`,
    /// mitcad#211).
    fn dressups_on_sheets(
        &self,
        importer: &Importer<'_, K>,
        candidates: Vec<Candidate>,
        round: bool,
    ) -> Vec<Candidate>;

    /// A box, cylinder, sphere or torus of its decoded fields
    /// (`mitcad-import-primitives`, mitcad#25).
    fn primitive(
        &self,
        importer: &mut Importer<'_, K>,
        index: i64,
        object_type: &str,
        d: &PrimitiveDetail,
    ) -> Result<Vec<Candidate>, String>;

    /// A coil placed on a plane (`mitcad-import-primitives`, mitcad#25).
    fn coil_primitive(
        &self,
        importer: &mut Importer<'_, K>,
        index: i64,
        d: &CoilDetail,
    ) -> Result<Vec<Candidate>, String>;

    /// The file's appearances and materials on the replay's bodies and
    /// faces, after the replay (`mitcad-import-appearances`, mitcad#228,
    /// mitcad#791).
    fn appearances(&self, importer: &mut Importer<'_, K>);
}

impl<'a, K: Kernel> Importer<'a, K> {
    /// An importer with nothing replayed yet.
    fn start(
        doc: &'a mut Document<K>,
        dump: &'a Dump,
        options: &'a Options,
        oracle: Oracle<'a, K::Shape>,
        report: DesignReport,
        families: &'a dyn Families<K>,
    ) -> Self {
        let undo_floor = doc.undo_depth();
        let body_scope = body_scope::Scope::capture(doc).enter(doc);
        Importer {
            families,
            body_scope,
            oracle,
            doc,
            dump,
            options,
            params: ParamMap::default(),
            sketches: HashMap::new(),
            features: HashMap::new(),
            report,
            pending: Vec::new(),
            defined: std::collections::HashSet::new(),
            at_final: false,
            past_states: false,
            cut_both_sides: false,
            region_start: 0.0,
            region_moved: None,
            region_along: None,
            started: now(),
            components: components::Components::default(),
            component: ComponentUid::ROOT,
            sketch_copies: HashMap::new(),
            part_sketches: HashMap::new(),
            stopped_at: Cell::new(None),
            trying: false,
            alternatives: HashMap::new(),
            guesses: None,
            defer_guesses: false,
            own_state: None,
            untranslated: None,
            faces_refused: false,
            departure_traced: false,
            face_surplus: 0,
            surplus_traced: 0,
            missing_fonts: Vec::new(),
            kernel_failed: false,
            unbuilt_dressups: None,
            start_bases: HashMap::new(),
            sliver_profiles: HashMap::new(),
            deadline: None,
            captures: captures::Captures::default(),
            memory_released: 0,
            frame_entities: Default::default(),
            lost_edges: Default::default(),
            workers: Default::default(),
            learn: learn::store(options),
            dressups: HashMap::new(),
            notes: Default::default(),
            suppressed: Default::default(),
            sources: None,
            linker: None,
            focus_paths: HashMap::new(),
            link_paths: Default::default(),
            made_ahead: HashMap::new(),
            exact_pairs: None,
            waited: Arc::default(),
            deviations: Vec::new(),
            deviated: HashMap::new(),
            deviated_log: Vec::new(),
            deviation_points: Vec::new(),
            mesh_bodies: Vec::new(),
            meshes_before_moves: Vec::new(),
            translating: None,
            cut_sources: std::cell::OnceCell::new(),
            unchanged: Default::default(),
            pasted_from_elsewhere: std::collections::HashSet::new(),
            cleaned_bodies: HashMap::new(),
            cleaned_bases: Vec::new(),
            cleaning: false,
            finishing: false,
            undo_floor,
            file_ends: Vec::new(),
            items_low: 0,
            item_short: false,
            definition_cut: false,
            low_from: None,
            preserve: preserve::State::default(),
        }
    }
}

/// Where the edge guesses of a fillet or chamfer go on from, when they come
/// one history state at a time ([`Importer::try_state`]): finding the edges
/// a state lost takes seconds on large bodies, and the item's own state (or
/// the edges found by their names) usually gives it, so the next states'
/// are found only when the definitions before gave no state. The
/// definitions come in the same order as all at once.
///
/// An extrusion's definitions come the same way (mitcad#181): those of the
/// profiles as decoded first, the others (the sets of regions the history
/// suggests, which probing the next states finds, seconds on large bodies)
/// only when those gave no state.
#[derive(Debug, Default)]
pub struct Guesses {
    /// The edges found by their names were tried (they come first); for
    /// an extrusion, the definitions of its decoded profiles.
    pub named: bool,
    /// How many of the next history states were looked at.
    pub states: usize,
    /// No more states to look at.
    pub done: bool,
    /// Definitions given already (so that none comes twice).
    pub seen: BTreeSet<Vec<String>>,
    /// Definitions were given already.
    pub given: bool,
    /// The item's own history state (mitcad#181): once the edges it lost
    /// were found, the later states' guesses are not looked for (an edge
    /// the item's state did not lose is no edge of the item's).
    pub own: Option<usize>,
    /// The item's own state lost edges of the replay.
    pub own_gone: bool,
}

// A trace line with the time (`MITCAD_IMPORT_TRACE`), for the code below.
macro_rules! trace {
    ($($arg:tt)*) => {
        if tracing() {
            eprintln!("import: [{:.2}] {}", trace_clock(), format!($($arg)*));
        }
    };
}

/// Imports a design into the document (normally a new one), with the
/// documents the design's components of other documents come from,
/// imported already (by their URNs): the components are filled from them
/// before the items are replayed ([`prefill`], mitcad#196). The report
/// tells how each timeline item came in. `families` are the replay's
/// families above this crate ([`Families`]); `mitcad-import`'s
/// `import_design` and `import_design_with` give them (mitcad#785).
///
/// `keep` is given the design as it is once its timeline is replayed and
/// its last bodies are in, and again once its bodies have their names and
/// appearances (mitcad#6827, [`KeepDesign`]).
pub fn replay_design<K: ImportKernel>(
    doc: &mut Document<K>,
    dump: &Dump,
    geometry: &mut dyn StoredGeometry<K::Shape>,
    options: &Options,
    sources: Option<&HashMap<String, references::Referenced<'_, K>>>,
    families: &dyn Families<K>,
    keep: Option<&dyn KeepDesign<K>>,
) -> DesignReport {
    let depth = doc.undo_depth();
    // Loops deep in the import tick the watchdog (mitcad#82).
    let _ticking = Ticking::new(options.progress.clone());
    // Planar faces found once per body shape (mitcad#103).
    let _planes = refs::KeptPlanes::new();
    // The lookups' and the geometric check's tolerance (mitcad#224).
    let _tolerance = refs::GeometricTolerance::set(options.geometric_tolerance);
    // The joins fuse within the same tolerance where they fail exactly
    // (mitcad#298): a body kept within it (mitcad#285) is the file's, and a
    // tool the file joins to it joins it here too. The design keeps it.
    if options.geometric_tolerance > 0.0 && options.geometric_tolerance.is_finite() {
        let _ = doc.set_join_tolerance(Some(options.geometric_tolerance));
    }
    // The threads beside the import's own share `threads` (mitcad#103).
    if let Some(p) = &options.progress {
        p.set_threads(options.threads);
    }
    // Running low on memory limits the result cache for the rest of the
    // import (Importer::release_memory); the document's own budget after.
    let budget = doc.memory_budget();
    let report = DesignReport {
        label: dump
            .source
            .as_ref()
            .and_then(|s| s.file.clone())
            .or_else(|| dump.document.as_ref().and_then(|d| d.name.clone()))
            .unwrap_or_default(),
        source: dump
            .source
            .as_ref()
            .and_then(|s| s.mode.clone())
            .unwrap_or_default(),
        geometric_tolerance: refs::geometric_tolerance(),
        history_preserved: options.preserve_history,
        ..DesignReport::default()
    };
    let mut importer = Importer::start(doc, dump, options, Oracle::new(geometry), report, families);
    importer.sources = sources;
    if !options.verify {
        // Without the history the replay takes the decoded definitions as
        // they are: no checks, and no choices of the profiles, edges and
        // bodies they leave open (core/import/docs/f3d-history.md); the
        // report says so (mitcad#5206).
        importer.oracle.enabled = false;
        importer.report.history.not_used = true;
    }
    importer.trace_states();
    importer.run();
    importer.at_stage(Progress::DRESSING);
    if !importer.abandoned() {
        importer.keep_design(keep, depth, budget);
    }
    // A step after the bodies are in that never returns, to test the
    // watchdog with (mitcad#6827).
    if keep.is_some()
        && !importer.abandoned()
        && std::env::var_os("MITCAD_IMPORT_STALL").is_some_and(|v| v == "dressing")
    {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    // The commands after the timeline (a light bulb, a body's name, folder,
    // material and appearance, a position inside a copy, each a command of
    // its own) are one undo step as they are made too, not a copy of the
    // whole definition for each of thousands of bodies (mitcad#6475).
    if let Some(label) = options.undo_label.as_deref() {
        let floor = importer.undo_floor;
        importer.doc.merge_undo_as_made(Some((floor, label)));
    }
    importer.light_bulbs();
    // Mesh bodies converted where the file's bodies stood in (mitcad#2899).
    importer.hide_converted_meshes();
    trace!("the light bulbs set");
    families.appearances(&mut importer);
    trace!("the bodies' names and appearances set");
    // Derived copies of the parts of the design around it (mitcad#2966).
    importer.hide_context_derives();
    let dump = importer.dump;
    importer.report.set_body_entities(dump);
    importer.timeline_notes();
    importer.learn_write();
    importer.finish_references();
    trace!("the positions inside the other documents finished");
    // The Bodies, Sketches and Construction folders the file hides
    // (mitcad#2966).
    importer.folders();
    importer.held_undo_steps();
    if options.upright && importer.report.stopped.is_none() {
        importer.at_stage(Progress::TURNING);
        if !importer.abandoned() && upright::to_turn(dump) {
            importer.keep_design(keep, depth, budget);
        }
    }
    let Importer {
        doc, mut report, ..
    } = importer;
    // (Asked in this import or an earlier try of it, mitcad#283.)
    report.retry_question = options.retry_bodies.as_ref().and_then(|c| c.asked());
    // A design modelled with Y up turned to stand on Z up, in the import's
    // undo step (mitcad#1937).
    if options.upright && report.stopped.is_none() {
        // (It recomputes every feature: under the watchdog's eye, each
        // feature a step, and cancelled when the try is given up,
        // mitcad#2085.)
        let monitor = options
            .progress
            .as_ref()
            .map(|p| p.recompute_monitor(doc.monitor().cloned()));
        interruptible(doc, monitor.as_ref(), |doc| {
            upright::stand_upright(doc, dump, &mut report);
        });
    } else if options.upright {
        // Stopped: not turned, and the report says so where the design
        // needed the turn (mitcad#2898).
        upright::report_stopped(dump, &mut report);
    }
    if let Some(label) = &options.undo_label {
        doc.merge_undo_as_made(None);
        doc.merge_undo(depth, label);
    }
    doc.set_memory_budget(budget);
    // Matching, replaced, differing or not replayed (mitcad#3318).
    report.settle_replay();
    report
}

/// Who keeps the design while its import goes on (mitcad#6827): the hang
/// watchdog of an import on a thread of its own. Once the timeline is
/// replayed and the file's last bodies are in, what is left (names,
/// appearances, light bulbs, positions inside other documents, the turn to
/// stand on Z up) adds to a design that is complete in its features and
/// bodies. A step of it that does not return costs that step only: the
/// watchdog takes the design kept last instead of importing it again.
pub trait KeepDesign<K: Kernel> {
    /// `doc` as it is now, one undo step where the import is one, and its
    /// report, settled; each takes the place of the one before.
    fn keep(&self, doc: Document<K>, report: DesignReport);
}

impl<K: Kernel> Importer<'_, K> {
    /// The import comes to a stage after its timeline
    /// ([`Progress::DRESSING`], [`Progress::TURNING`]); a try the watchdog
    /// gave up comes to none: its progress stays where it was given up.
    fn at_stage(&self, stage: i64) {
        if let Some(p) = &self.options.progress
            && !p.abandoned()
        {
            p.at(stage);
        }
    }

    /// Whether the import's time limit is over ([`Options::time_limit`]).
    pub fn past_time_limit(&self) -> bool {
        self.options
            .time_limit
            .is_some_and(|t| since(self.started).as_secs_f64() > t)
    }

    /// Gives `keep` a copy of the design as it is, its import one undo step
    /// after the first `depth` and `budget` the document's own memory
    /// budget; nothing where the kernel gives no copy.
    fn keep_design(&self, keep: Option<&dyn KeepDesign<K>>, depth: usize, budget: Option<u64>) {
        let Some(keep) = keep else {
            return;
        };
        let Some(mut doc) = self.doc.fork_with_undo() else {
            return;
        };
        let mut report = self.report.clone();
        if let Some(linker) = &self.linker {
            report.components.link = linker.outcome();
        }
        // The whole body view again, as at the end (`finish_references`).
        doc.set_import_scopes(Vec::new());
        doc.set_import_focus(HashMap::new());
        report.components.object_guids = Arc::new(references::object_guids(
            &doc,
            &report.components,
            self.sources,
        ));
        if let Some(label) = &self.options.undo_label {
            doc.merge_undo(depth, label);
        }
        doc.set_memory_budget(budget);
        if self.options.upright && report.stopped.is_none() {
            upright::report_left_unturned(self.dump, &mut report);
        }
        report.retry_question = self.options.retry_bodies.as_ref().and_then(|c| c.asked());
        report.settle_replay();
        keep.keep(doc, report);
        trace!("the design kept as it is so far");
    }
}

/// The note of a fillet or chamfer an earlier rounding already made
/// ([`Importer::already_made`], mitcad#2930).
const ALREADY_MADE: &str =
    "already made by an earlier item: its edges are gone, their material too";

/// The note of an item the geometry kernel hung on.
const HUNG: &str =
    "the geometry kernel did not finish a definition of it (given up by the import's watchdog)";

/// The note of an item the import's time limit left untried
/// ([`Importer::give_up`], [`Importer::end_walk`]).
pub const TIME_LIMIT_REACHED: &str = "the import's time limit was reached";

/// A stored body's `blob#record` (`StoredBody::source`, which a lump of
/// a body of several solids follows with `#k`).
fn stored_record(source: &str) -> &str {
    match source.match_indices('#').nth(1) {
        Some((at, _)) => &source[..at],
        None => source,
    }
}

/// The note of a modelling item not replayed because the import was
/// stopped ([`Options::stop`]); also why a try the watchdog gave up stops
/// trying definitions ([`Progress::abandon`]: its report is not used).
pub const STOPPED: &str = "the import was stopped";

/// The note of a modelling item the import was asked not to replay
/// ([`Options::replay_only`], mitcad#5992).
pub const LEFT_OUT: &str = "not replayed: the import was asked for other timeline items";

/// The note of a modelling item not replayed because the process ran low on
/// memory ([`Progress::low_memory`], mitcad#80).
pub const LOW_MEMORY: &str = "the import ran low on memory";

/// How many items in a row the replay walks with the process low on memory
/// before it ends the walk ([`Importer::end_walk`], mitcad#6475). Memory
/// that is low because of one definition recovers within an item or two,
/// once that definition is cut short. Memory that stays low over this many
/// items is held by the design itself: walking on evaluates nothing (every
/// modeling item takes the file's bodies) and only adds to it, until the
/// system ends the process and nothing is saved.
pub const ITEMS_LOW_ON_MEMORY: usize = 100;

/// The note of a modelling item whose result the file does not keep
/// (mitcad#96).
const NO_RESULT: &str = "the file keeps no result for it (suppressed or failed in the file)";

/// The note of a modelling item whose tail says its change is all in parts
/// in other components when none of its parts was found (mitcad#180).
const IN_PARTS: &str = "the file keeps no result for it in its own component (its change is in \
                        other components), and none of its parts there was found";

/// The note of an item whose definitions built, none to the file's result.
pub const NOT_IN_HISTORY: &str = "its result is not in the file's history";

/// The note of an item past the history's last state after an earlier item
/// fell back: no state is left to check a definition's result against, so
/// none is tried (mitcad#4919).
pub const NO_STATE_LEFT: &str = "not tried: an item before it fell back, and the file's history \
                                 keeps no later state to check its result against";

/// Why [`Importer::try_state`] tried nothing: the item's own state could
/// not be rebuilt ([`Target`]); the item is then taken unchecked.
const TARGET_NOT_REBUILT: &str = "its state in the file's history could not be rebuilt";

/// The solids of the history state an item made, asked for from the
/// history only when the item first needs them (mitcad#701): when a
/// candidate's result is compared against them, or before that where its
/// translation, the bounds of its extrusions' prisms or its ranking reads
/// the state. A large state without a base takes seconds to heal (a path
/// pattern's own state of 8 191 faces, 6.7 s); asked for before the item's
/// first definition was evaluated, the item waited for the healing on its
/// ahead thread before evaluating anything. Asked for after it, the two
/// overlap. The time building the state still takes is left out of the
/// item's time ([`history::Oracle::watch`]), as when it was asked for
/// before the item's time began.
struct Target {
    /// The state.
    state: usize,
    /// Its solids once asked for; None inside when it cannot be rebuilt.
    sigs: std::cell::OnceCell<Option<Vec<Sig>>>,
}

impl Target {
    fn new(state: usize) -> Self {
        Self {
            state,
            sigs: std::cell::OnceCell::new(),
        }
    }

    /// Whether the state was asked for and could not be rebuilt.
    fn not_rebuilt(&self) -> bool {
        matches!(self.sigs.get(), Some(None))
    }
}

/// What the model says of a join whose tool reaches no body.
const TOUCHES_NO_BODY: &str = "does not touch any participant body";

/// The join `c` of an item as a new body, where the file makes a body of
/// its own of an addition that touches none (`_join_or_new_body`, the
/// `.sldprt` import's extrusions and revolutions, mitcad#2930: a ball
/// turned above a plate, which the next extrusion joins to it). None where
/// the item does not say so.
fn body_of_its_own(item: &TimelineItem, c: &Candidate) -> Option<Candidate> {
    let other = match &item.detail {
        Some(Detail::Extrude(d)) => &d.other,
        Some(Detail::Revolve(d)) => &d.other,
        _ => return None,
    };
    if other.get("_join_or_new_body") != Some(&Value::Bool(true)) {
        return None;
    }
    joined_to_none(c)
}

/// The join `c` as the body of its own it makes where its tool touches no
/// body: every other input as in `c`. None where `c` joins nothing.
pub(crate) fn joined_to_none(c: &Candidate) -> Option<Candidate> {
    let mut own = c.clone();
    let def = own.defs.iter_mut().find(|d| d["operation"] == "join")?;
    def["operation"] = Value::from("new_body");
    if let Some(def) = def.as_object_mut() {
        def.remove("participants");
    }
    let new_body = "a join that touches no body: a new body";
    own.note = Some(match own.note.take() {
        Some(note) => format!("{note}; {new_body}"),
        None => new_body.to_owned(),
    });
    Some(own)
}

/// Whether a definition's error says only that its result is not the
/// file's (it built another, or nothing of it reached a body), not why.
pub fn symptom(error: &str) -> bool {
    error.starts_with(NOT_IN_HISTORY)
        || error.contains("does not cut into any participant body")
        || error.contains(TOUCHES_NO_BODY)
        || error.contains("no bodies in the extrude direction")
}

/// Whether an item's translation failed because inputs of it were not
/// decoded ("its path was not decoded"), and not after looking for them in
/// the history's next states ("... and no next history state lost faces"):
/// it fails so on any bodies.
pub fn undecoded(error: &str) -> bool {
    (error.contains(" was not decoded") || error.contains(" were not decoded"))
        && !error.contains("history")
}

/// Whether a try ended with `error` because time ran out before every
/// definition was evaluated: the item's time, a definition's own or its
/// share of the item's. (A definition cut short that another's error
/// followed in the try's note, [`Turns::note`], clears `faces_refused`
/// where the note is added.)
pub fn cut_short(error: &str) -> bool {
    error.contains(OUT_OF_TIME) || error.contains(CANDIDATE_OUT_OF_TIME) || error.contains(GAVE_WAY)
}

/// Whether an item's try from its own start (the state before the
/// operations no item names that come right before its own) that failed
/// with `error` showed those operations to be the item's own: a result of
/// it changed the bodies as the file's operations did together, by volume,
/// and was refused by its faces alone (`faces_refused`, mitcad#4830). The
/// item is then not tried again from the state right before its last
/// operation ([`Importer::verified_at`], mitcad#5075): that state already
/// holds what its definitions make (a pattern's copies but the last), which
/// they would make again over it, the faces where they were. On a design's
/// pattern of 48 copies, whose copies the file turns otherwise than its
/// original row, each definition built so on the file's body of 323 faces
/// took 14 to 53 s, 140 s in all, before the item fell back as it does
/// without them.
pub fn own_operations_shown(faces_refused: bool, error: &str) -> bool {
    faces_refused && !halts(error) && !cut_short(error)
}

/// How an item's try from its own start ended
/// ([`Importer::tried_from_own_start`]).
enum OwnStart {
    /// A definition gave its state and was taken.
    Taken,
    /// None did; the item is tried as one whose state comes right after
    /// the one before.
    Failed,
    /// None did, and the try showed the operations before its own to be
    /// its own ([`own_operations_shown`]), with why it failed.
    Refused(String),
}

/// Whether a definition's error is the geometry kernel's: an operation that
/// failed or built an invalid shape on the bodies it was given.
pub fn kernel_failure(error: &str) -> bool {
    error.contains("produced an invalid shape")
        || error.starts_with("the boolean operation failed")
        || error.starts_with("fillet failed")
        || error.starts_with("chamfer failed")
        || error.starts_with("fillet: ")
        || error.starts_with("chamfer: ")
        || error.starts_with("the taper failed")
        // (A taper that closes the whole profile, which the kernel said as
        // "the taper failed: …" before mitcad#1851.)
        || error.starts_with(KernelError::TAPER_CLOSES_PROFILE)
        // The kernel's offset of a body with faces moved that leaves it
        // open, and a delete of faces whose neighbours do not close the gap
        // (`geometry/src/faceops.cpp`): an offset and a delete of the
        // reported package (mitcad#2557) failed so on bodies whose measures
        // are the file's state's, where no retry ran; tried again on the
        // state's own bodies (`--retry-bodies replace`), they tell the
        // kernel's failure from what the bodies carry.
        || error.contains("moved gave no shape")
        || error.contains("the body rebuilt around them does not close up")
        || error.contains("the neighboring faces do not close the gap")
}

/// The note of a modelling item whose operation in the file's history left
/// every body as it was, which none of its definitions does (mitcad#156:
/// an extrusion that found no body to cut in the file).
const FAILED_IN_FILE: &str = "failed in the file: its operation in the file's history \
                              left every body as it was, which none of its definitions does";

/// The note of a modelling item that names the operation of an item before
/// it, so that the file's history holds none of its own (mitcad#343).
const FAILED_IN_FILE_SHARED: &str = "failed in the file: it names the operation of an item \
                                     before it, so the file's history holds none of its own \
                                     (its state is the state before it), which none of its \
                                     definitions reproduces";

/// The note of the file's own base feature, which comes in as a base
/// feature of the bodies the file stores for it.
const FILE_BASE_FEATURE: &str = "the file's base feature: its bodies as the file stores them \
                                 (it has no history in the file)";

/// The note of a derive of another design (`ExternalDerived`, mitcad#3993),
/// which comes in as a base feature of the bodies the file stores for it.
const FILE_DERIVED_BODIES: &str = "bodies derived from another design, which the file does not hold: its bodies as the file \
     stores them (none of this design's parameters drives them)";

/// The note of a cut and paste whose bodies were cut from another design
/// (mitcad#4045), which comes in as a base feature of the bodies it pasted.
const FILE_PASTED_BODIES: &str = "bodies cut from another design, which the file does not hold, \
     and pasted here: the pasted bodies as the file stores them (none of this design's \
     parameters drives them)";

/// The note of a derive (`DerivedContext`) whose bodies come from a
/// document that is not at hand (mitcad#4016), which comes in as a base
/// feature of the bodies the file stores for it.
const FILE_DERIVED_NOT_FOUND: &str = "bodies derived from another design, whose file was not \
                                      found among the references: its bodies as the file stores \
                                      them (none of this design's parameters drives them)";

/// The note of a derive (`DerivedContext`) whose bodies come from a
/// document found only at another version than the one the design used,
/// where its bodies are not the file's (mitcad#4035): it comes in as a base
/// feature of the bodies the file stores for it.
const FILE_DERIVED_OTHER_VERSION: &str = "bodies derived from another design, whose file found is \
                                          of another version than the one the design used: its \
                                          bodies as the file stores them (none of this design's \
                                          parameters drives them)";

/// The note of an item whose translation is a base feature of the bodies
/// the file stores for it (the file keeps no history that makes them):
/// the file's own base feature, and a derive of another design, whose
/// bodies the file keeps in the derive's base feature (mitcad#3993: the
/// design it follows is not in the file, and nothing of this design
/// changes them).
fn stored_as_base(object_type: &str) -> Option<&'static str> {
    match object_type {
        "BaseFeature" => Some(FILE_BASE_FEATURE),
        "ExternalDerived" => Some(FILE_DERIVED_BODIES),
        _ => None,
    }
}

/// The most memory (estimated) the document's cached results may take for
/// the rest of an import once the process ran low on memory (mitcad#80).
const CACHE_AFTER_LOW_MEMORY: u64 = 256 << 20;

/// How long the import waits, once each time the process ran low on memory,
/// for the memory guard to see it recover before the next item
/// ([`Importer::release_memory`]).
const MEMORY_SETTLE: std::time::Duration = std::time::Duration::from_secs(2);

/// Whether two placements are the same within rounding.
fn same_placement(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|r| {
        (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= 1e-12)
            && (a.translation[r] - b.translation[r]).abs() <= 1e-9
    })
}

/// Whether a definition's error ends the item's tries: the import was
/// stopped (or given up), or ran low on memory.
fn halts(error: &str) -> bool {
    error == STOPPED || error == LOW_MEMORY
}

/// Why a definition failed that was cut short when the item's time was
/// over ([`Importer::deadline`]).
pub const OUT_OF_TIME: &str = "the item's time was over before its definition was evaluated";

/// Why a definition failed that was cut short at the end of the time it
/// is given ([`candidate_seconds`]).
const CANDIDATE_OUT_OF_TIME: &str = "its definition was not evaluated in the time it is given";

/// Why a definition failed that was cut short at the end of its share of
/// the item's time ([`Turns`]): it gives way to the next ones.
const GAVE_WAY: &str = "its definition was not evaluated in its share of the item's time";

thread_local! {
    /// The time on the import's clock the item being replayed spent so far
    /// evaluating its definitions on this thread
    /// ([`Importer::try_candidate_for`]) or waiting for a worker's result
    /// for one evaluated ahead ([`ahead`]), for its report's
    /// `evaluated_seconds` (mitcad#5048): the rest of its `seconds` is its
    /// translation and its checks.
    static EVALUATING: std::cell::Cell<std::time::Duration> =
        const { std::cell::Cell::new(std::time::Duration::ZERO) };
    /// The named steps of the item being replayed on this thread
    /// ([`timed_step`]) and their times on the import's clock, in the order
    /// they first ran, for its report's `step_seconds` (mitcad#2930).
    static STEPS: std::cell::RefCell<Vec<(&'static str, std::time::Duration)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `f` as the step `name` of the translation of the item being
/// replayed: its time on the import's clock is added to the step's in the
/// item's report (`step_seconds`, mitcad#2930), so that a slow item shows
/// which step took its time in every run, a check's too, without a trace.
pub(crate) fn timed_step<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    let clock = now();
    let out = f();
    let spent = since(clock);
    STEPS.with(|s| {
        let mut s = s.borrow_mut();
        match s.iter_mut().find(|(n, _)| *n == name) {
            Some((_, total)) => *total += spent,
            None => s.push((name, spent)),
        }
    });
    out
}

/// The steps timed so far ([`timed_step`]) of 0.01 s or more, to the
/// hundredth, as the item's report keeps them.
fn step_report(steps: &[(&'static str, std::time::Duration)]) -> Vec<StepSeconds> {
    steps
        .iter()
        .map(|(name, spent)| StepSeconds {
            step: (*name).to_owned(),
            seconds: (spent.as_secs_f64() * 100.0).round() / 100.0,
        })
        .filter(|s| s.seconds > 0.0)
        .collect()
}

/// A time in seconds (negative as none, huge as a day).
pub fn seconds(s: f64) -> std::time::Duration {
    std::time::Duration::from_secs_f64(s.clamp(0.0, 86_400.0))
}

/// Whether `MITCAD_IMPORT_TRACE` asks for the replay's attempts on
/// standard error.
pub fn tracing() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("MITCAD_IMPORT_TRACE").is_some())
}

/// Seconds since the first trace, for traces.
pub fn trace_clock() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
}

// An item's definitions evaluated ahead, in parallel (mitcad#95).
#[doc(hidden)]
pub mod ahead;
use ahead::Adding;
pub use ahead::{ImportKernel, Spawner, WORKER_STACK, WorkerJob, in_order, running_workers};
// Threads shared between reading and healing the first bodies (mitcad#245).
pub use ahead::{Share, Taken, in_order_sharing};

// The geometric check of an item's change (mitcad#138).
mod geometric;

// The import's outcomes on the timeline (mitcad#170).
#[doc(hidden)]
pub mod timeline_notes;

// Items suppressed in the file as suppressed features (mitcad#180).
#[doc(hidden)]
pub mod suppressed;
pub use suppressed::SuppressedReport;

// Retries on the file's exact state keep the bodies the replay already
// imported correctly (mitcad#283).
#[doc(hidden)]
pub mod retry;

/// Items other Mitcad crates use; not part of this crate's API.
///
/// The replay's families (`mitcad-import-joints`, `-sheet`, `-primitives`,
/// `-appearances`) and its tests in `mitcad-import` work with its
/// features, operations, references, captured positions, parallel
/// evaluation, timeline notes, suppressed items and retries; they are
/// re-exported here (mitcad#811).
pub mod internal {
    pub use crate::add;
    pub use crate::{ahead, captures, features, ops, refs, retry, suppressed, timeline_notes};
}
pub use retry::{AskUser, RetryBodies, RetryChoice};
use retry::{Retry, Stay};
// Derived designs: bodies of other documents (mitcad#324).
pub mod derive;
// The dressup failure dump (mitcad#107, mitcad#322).
mod dressups;
// Results that deviate from the file's, kept at the user's choice
// (mitcad#379).
mod deviations;
pub use deviations::{AcceptDeviations, DeviatingFace, DeviationReport};
// Mesh bodies the file stores, as base features (mitcad#1366).
mod meshes;
// What the imports share: the `$k` placeholders, the core of a candidate and
// the end of an import (mitcad#583).
use mitcad_import_base::scaffold;
use scaffold::{CandidateCore, substitute};
// Drafts about a neutral plane (mitcad#1363).
mod drafts;
// A design modelled with another up direction stood on Z up (mitcad#1937).
pub mod upright;
// Items that changed nothing in the file, named by a later mirror
// (mitcad#2711).
#[doc(hidden)]
pub mod unchanged;
// Ribs and boundary patches of the `.ipt` import (mitcad#2790).
mod patches;
mod ribs;
// Generated spur gears' teeth of the `.ipt` import (mitcad#6220).
mod gears;
// Patterns at points of the `.sldprt` import (mitcad#2930).
mod point_patterns;
// Knits of surfaces of the `.sldprt` import (mitcad#2930).
mod stitches;
// Component mirrors: derived, mirrored and the copies taken out (mitcad#3002).
pub mod mirror_component;
// Holes where their body has no material (mitcad#2966).
pub mod empty_holes;
// Sketch dimensions between a line and a planar face (mitcad#3697).
mod face_dimensions;
// Fillet and chamfer edges of a design without history found by their
// names on the replay (mitcad#4003).
mod unstated_names;
// Dressup edges between side faces by the faces' names, without history (mitcad#3998).
mod side_faces;
// The faces an offset of faces moved, proven by the history (mitcad#4376).
mod offset_history;
// The bridges' logic of the .f3d import with unit tests, below them where
// the tests run (mitcad#4444): the documents imported for references,
// shared by threads (mitcad#2449), and the file's stored bodies and mesh
// bodies as the timeline import reads them.
pub mod f3d_stored;
pub mod reference_cache;
// Which component each history blob is of (the decoder's module, which
// links them by the same rule, mitcad#6465), and the file's reading under
// the import's limits (mitcad#6090).
pub use mitcad_f3d_design::f3d_links;
pub mod read_watch;
// The note of an extrusion or revolution whose profile names curves its
// sketch no longer has, where no region rebuilds the stored result
// (mitcad#4649), and of one whose profile no longer closes (mitcad#5112).
mod stale_profiles;
// The file's splits and slivers in the final body comparison (mitcad#4832).
mod file_splits;
// Whether the copies inside a filled component place the occurrences in a
// component below alike (mitcad#5174).
mod inside_plans;
// A rounding or bevel that failed in the file, not evaluated (mitcad#5288).
pub mod failed_dressups;
// Surface cuts, trimmed and extended surfaces and scales about a body's
// centre of the `.sldprt` import (mitcad#6547).
mod surface_items;
// The faces where an item first leaves its history state (mitcad#5353).
mod departure;
// The edges a fillet names that only a pattern's copies have (mitcad#3375).
mod lost_edges;
// Whether a definition that was built is taken for its state (mitcad#6465).
mod judging;
// Which fillet and chamfer definitions fail as one before them (mitcad#6219).
mod failed_edges;

fn item_name(item: &TimelineItem) -> String {
    item.name().unwrap_or("?").to_owned()
}

/// The name a timeline item's report entry gives it: the file's, or
/// `Item<index>` where it has none.
fn entry_name(index: i64, item: &TimelineItem) -> String {
    item.name()
        .filter(|n| !n.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Item{index}"))
}

/// A timeline item's report entry before anything is done with it:
/// skipped until the replay says otherwise.
fn item_entry(index: i64, name: String, item: &TimelineItem) -> ItemReport {
    ItemReport {
        index,
        name,
        object_type: item.object_type().map(str::to_owned).unwrap_or_else(|| {
            item.f3d
                .as_ref()
                .and_then(|f| f.base_name.clone())
                .map_or("?".to_owned(), |b| format!("?{b}"))
        }),
        outcome: Outcome::Skipped,
        features: Vec::new(),
        verified: None,
        input_provenance: None,
        change_difference: None,
        geometric_check: None,
        geometric_deviation: None,
        note: None,
        component: None,
        exact_retry: None,
        deviation: None,
        accepted_deviation: None,
        seconds: None,
        evaluated_seconds: None,
        step_seconds: Vec::new(),
        cleaned_faces: None,
    }
}

/// Whether a candidate's predicted volume change is the most it can
/// change the volume by: an extrusion by distances without taper, thin
/// walls or a start object adds or removes at most its prism (overlaps
/// only take from it).
pub fn bounded(c: &Candidate) -> bool {
    fn by_distance(e: &Value) -> bool {
        match e["type"].as_str() {
            Some("distance" | "symmetric") => e.get("taper").is_none(),
            Some("two_sides") => by_distance(&e["side1"]) && by_distance(&e["side2"]),
            _ => false,
        }
    }
    c.predicted.is_some()
        && c.defs.last().is_some_and(|d| {
            d["type"] == "extrude"
                && d.get("thin").is_none()
                && d.get("start").is_none()
                && by_distance(&d["extent"])
        })
}

/// Whether a feature that adds (or removes) at most `bound` mm³ can make a
/// change of `change` mm³. A change the other way is left to the history
/// check: a state may also change another component's bodies. The
/// regions' areas come from sampled outlines: 5 % of slack.
pub fn can_change(bound: f64, change: f64) -> bool {
    bound * change <= 0.0 || bound.abs() >= 0.95 * change.abs()
}

/// The candidates that can make a volume change of `change` mm³: without
/// the extrusions whose prism holds less ([`bounded`], [`can_change`]). A
/// join also takes in the bodies it touches, which the history's state
/// still holds as they were (the ASM history keeps a body a join merged
/// into another): `mergeable` mm³ of the bodies that state has unchanged
/// may add to its prism.
pub fn feasible(name: &str, c: Vec<Candidate>, change: f64, mergeable: f64) -> Vec<Candidate> {
    feasible_any(name, c, &[(change, mergeable)])
}

/// [`feasible`] for several changes the state may ask for, each with its
/// mergeable volume: a candidate whose prism can make any of them stays.
/// The file's own change, from its state before the item (mitcad#3108),
/// and the change from the replay's bodies before it each fail where the
/// other holds: the replay's bodies may carry an earlier item's difference
/// within the tolerance (mitcad#3108: 47 mm³ on a large body against a cut
/// of 938 mm³), and the file's state before the item may hold material
/// that the replay's earlier items already took away, which the file's
/// change then counts beside the extrusion's own (mitcad#2966: a blade
/// assembly's cut of 44.2 mm³ asked for 49.3 mm³, 5.2 mm³ more than its
/// prism holds, so its definition was not tried).
pub fn feasible_any(name: &str, mut c: Vec<Candidate>, changes: &[(f64, f64)]) -> Vec<Candidate> {
    let before = c.len();
    let joins = |c: &Candidate| c.defs.last().is_some_and(|d| d["operation"] == "join");
    c.retain(|c| {
        !bounded(c)
            || c.predicted.is_some_and(|p| {
                changes.iter().any(|&(change, mergeable)| {
                    can_change(if joins(c) { p + mergeable } else { p }, change)
                })
            })
    });
    if c.len() < before {
        let changes: Vec<String> = changes.iter().map(|(c, _)| format!("{c:.3}")).collect();
        trace!(
            "{name}: {} of {before} extrusions cannot change the volume by {}",
            before - c.len(),
            changes.join(" or ")
        );
    }
    c
}

/// The volume change from the solids `now` to an item's state `target`, and
/// the volume a join may take in besides its prism ([`feasible_any`]): the
/// bodies the state keeps unchanged, which a join may have merged (the
/// state still holds them as they were). A join of several bodies whose
/// step the history keeps beside its result (mitcad#3766,
/// `history::without_merged`) counts the bodies the step holds twice as
/// well: where the state has two new bodies or more, the bodies it no
/// longer has may add to the prism too.
pub fn state_change(target: &[Sig], now: &[Sig]) -> (f64, f64) {
    let change =
        target.iter().map(|s| s.volume).sum::<f64>() - now.iter().map(|s| s.volume).sum::<f64>();
    let kept: f64 = now
        .iter()
        .filter(|s| target.iter().any(|t| t.same(s)))
        .map(|s| s.volume)
        .sum();
    let new = target
        .iter()
        .filter(|t| !now.iter().any(|s| s.same(t)))
        .count();
    let taken: f64 = if new >= 2 {
        now.iter()
            .filter(|s| !target.iter().any(|t| t.same(s)))
            .map(|s| s.volume)
            .sum()
    } else {
        0.0
    };
    (change, kept + taken)
}

/// How many more definitions are tried for an extrusion whose result
/// matched its state only approximately (see [`Importer::verified_at`]).
const LOOSE_RETRIES: usize = 8;

/// The time a definition that matched its state approximately is taken in
/// when the item's time went to the closer ones tried after it (mitcad#3765):
/// this many times the seconds it evaluated in when it matched, and
/// [`LOOSE_RETAKE_SECONDS`] more.
const LOOSE_RETAKE_ROOM: f64 = 2.0;

/// See [`LOOSE_RETAKE_ROOM`].
const LOOSE_RETAKE_SECONDS: f64 = 5.0;

/// The seconds a definition that matched approximately, and evaluated in
/// `ran` seconds then, is taken in once the item's time is over.
fn loose_retake_seconds(ran: f64) -> f64 {
    LOOSE_RETAKE_ROOM * ran.max(0.0) + LOOSE_RETAKE_SECONDS
}

/// Whether a candidate's feature (its last definition) is an extrusion.
fn is_extrusion(c: &Candidate) -> bool {
    c.defs.last().is_some_and(|d| d["type"] == "extrude")
}

/// Whether a candidate whose result matched its state only approximately
/// looks for a closer definition: an extrusion (a set of regions next to
/// the right one), a fillet or chamfer (which face takes which distance
/// or offset is not decoded, and the history's edge guesses differ: the
/// wrong reading can come within the tolerance too), or a pattern or mirror
/// whose objects are inferred ([`inferred_copies`]).
fn seeks_closer(c: &Candidate) -> bool {
    is_extrusion(c) || is_dressup(c) || inferred_copies(c)
}

/// Whether a candidate is a pattern or mirror whose objects are not the
/// file's selection as it is but inferred from it (mitcad#4080): above all
/// the objects without the fillets and chamfers the file selected with
/// them, tried before the definition that repeats them (`ops.rs`,
/// `object_variants`). Where the copies' roundings are small, their result
/// comes within the tolerance of the file's state (six copies of an
/// extrusion whose 0.5 mm rounding the file repeated at each copy: 5.6e-4
/// off, the copies' main faces on the file's, the roundings missing), so
/// the file's own selection after it is tried too and taken where it comes
/// closer.
pub fn inferred_copies(c: &Candidate) -> bool {
    !c.guess
        && c.input_provenance == InputProvenance::Inferred
        && c.defs.last().is_some_and(|d| {
            matches!(
                d["type"].as_str(),
                Some("circular_pattern" | "rectangular_pattern" | "path_pattern" | "mirror")
            )
        })
}

/// [`seeks_closer`] for the candidate `k` of `candidates`: also a pattern
/// or mirror without its objects' fillets and chamfers on the copies where
/// the one that repeats them comes after it ([`ops::dressed_after`],
/// mitcad#4274).
fn seeks_closer_at(candidates: &[Candidate], k: usize) -> bool {
    seeks_closer(&candidates[k]) || ops::dressed_after(&candidates[k], &candidates[k + 1..])
}

/// Whether the bodies `current` have other face counts than the state's
/// bodies `target` (each list's counts sorted, as the face count trace
/// compares them).
fn face_counts_differ(current: &[Sig], target: &[Sig]) -> bool {
    let counts = |sigs: &[Sig]| {
        let mut faces: Vec<usize> = sigs.iter().map(|s| s.faces).collect();
        faces.sort_unstable();
        faces
    };
    counts(current) != counts(target)
}

/// Whether an extrusion, the candidate `k` of `candidates`, is followed by
/// the same definitions without exactly the regions `slivers` among its
/// profiles: its set of regions without the slivers narrower than the
/// tolerance that the decoded loops chose among wider regions (the item's
/// `Importer::sliver_profiles`, `RegionSet::variants` in `features.rs`,
/// mitcad#4069). A sliver can come within the tolerance either way (a
/// triangle of 3e-6 mm², 1e-4 mm wide, between a circle, the line tangent
/// to it and a line across both, mitcad#5206); where the set with it gives
/// other face counts than the state's, the set without it is tried before
/// it is taken. Any other set with fewer regions is no such variant: one
/// of them with the state's face counts took the place of a decoded set
/// whose bodies before it already carried other faces (three designs and
/// a pattern's rounding failed so in a bundle check).
fn sliver_free_after(candidates: &[Candidate], k: usize, slivers: &[String]) -> bool {
    let c = &candidates[k];
    if !is_extrusion(c) || slivers.is_empty() {
        return false;
    }
    let Some(profiles) = c.defs.last().and_then(|d| d["profiles"].as_array()) else {
        return false;
    };
    let region = |p: &Value| p["region"].as_str().map(str::to_owned);
    // The set itself has every sliver.
    if !slivers.iter().all(|s| {
        profiles
            .iter()
            .any(|p| region(p).as_deref() == Some(s.as_str()))
    }) {
        return false;
    }
    let without_profiles = |d: &Value| -> Value {
        let mut d = d.clone();
        if let Some(map) = d.as_object_mut() {
            map.remove("profiles");
        }
        d
    };
    candidates[k + 1..].iter().any(|later| {
        let (Some(last), Some(own)) = (later.defs.last(), c.defs.last()) else {
            return false;
        };
        let Some(fewer) = last["profiles"].as_array() else {
            return false;
        };
        // Its profiles but the slivers, each once, in any order.
        let left: Vec<&Value> = profiles
            .iter()
            .filter(|p| !region(p).is_some_and(|r| slivers.contains(&r)))
            .collect();
        later.defs.len() == c.defs.len()
            && later.defs[..later.defs.len() - 1] == c.defs[..c.defs.len() - 1]
            && without_profiles(last) == without_profiles(own)
            && !fewer.is_empty()
            && fewer.len() == left.len()
            && fewer.iter().all(|p| left.contains(&p))
    })
}

/// How long a thread on faces sized by offsets may take (`ops.rs`,
/// threads), s: offsetting a face of a large or stored body can take long
/// or not build, where the tube tried next takes a second (mitcad#68).
/// Seconds of the import's clock ([`now`], mitcad#874), in a release
/// build (a debug build's checks scale it,
/// [`Options::sizing_offset_seconds`]): in a debug build such a thread
/// takes 0.9 s, and beside other imports on a busy machine it ran past
/// 2 s of the wall clock; the thread then took the tube's route, whose
/// faces a rounding along the thread later failed on.
pub const SIZING_OFFSET_SECONDS: f64 = 2.0;

/// Seconds an item's definitions are tried unless the caller gives others
/// ([`Options::item_seconds`], [`Options::item_seconds_of`]; mitcad#7056).
pub const DEFAULT_ITEM_SECONDS: f64 = 60.0;

/// A time on the import's clock for the trace, with the wall clock's
/// where the load made it notably longer (mitcad#874).
fn paced(paced: std::time::Duration, wall: std::time::Duration) -> String {
    let (paced, wall) = (paced.as_secs_f64(), wall.as_secs_f64());
    if wall > paced * 1.1 + 0.05 {
        format!("{paced:.2} s ({wall:.2} s of the wall clock)")
    } else {
        format!("{paced:.2} s")
    }
}

/// The seconds a candidate is given of its own, when fewer than its
/// item's.
fn candidate_seconds(c: &Candidate, options: &Options) -> Option<f64> {
    let sizing = c.defs.last().is_some_and(|d| d["type"] == "thread")
        && c.defs.iter().any(|d| d["type"] == "offset_face");
    sizing.then(|| options.sizing_offset_seconds())
}

/// The part of an item's time a definition is given in the first round
/// ([`Turns`], mitcad#78). Definitions that give a state take a second or
/// two (up to about 15 s on bodies of thousands of faces); one still
/// running after a third of the item's time is mostly a wrong guess whose
/// boolean is slow (a minute or more), which would keep the definitions
/// ranked after it from being tried. Each one cut short at its share and
/// tried again costs that share, so it is not smaller.
pub const SHARE: f64 = 1.0 / 3.0;

/// The order in which an item's definitions are tried against the
/// history, so that one slow definition does not use up the item's time
/// (mitcad#78): in the first round each is given a share of the time
/// ([`SHARE`]; the last the rest), and one cut short at its share gives
/// way to those after it (the same definition limited to participants
/// waits behind it untried). Those that gave way are tried again, by rank,
/// with the rest of the item's time, each only while more time is left
/// than it ran (it cannot finish in less). A definition that would have
/// given the state within the item's time still does when those after it
/// are quick.
///
/// A definition read from the item ([`read_definition`]) that gave way is
/// not overtaken by one inferred after it (mitcad#3853): an inferred one
/// that gives the state while a read one ranked before it waits is held,
/// the first round ends there, and the read ones that wait are tried
/// again first; the one held is taken only when none of them gives the
/// state in the item's time. Which definition is taken then depends on
/// whether the read one ends within the item's time, not on how fast it
/// ran against its share (the load of the machine).
#[derive(Debug, Default)]
pub struct Turns {
    /// Definitions that gave way, by rank, with the seconds they ran.
    waiting: std::collections::VecDeque<(usize, f64)>,
    /// The definitions cut short (at their share or at the end of the
    /// item's time), with the seconds they ran.
    cut: Vec<(usize, f64)>,
}

impl Turns {
    /// The seconds the next definition is given: a share of `budget` in
    /// the first round, unless it is the last one (`last`) and none waits;
    /// None in the second round (`again`).
    pub fn share(&self, budget: f64, last: bool, again: bool) -> Option<f64> {
        let rest = again || (last && self.waiting.is_empty());
        (!rest).then_some(SHARE * budget)
    }

    /// Definition `k` was cut short after `seconds`; it waits for a second
    /// round when it gave way at its share.
    pub fn cut_short(&mut self, k: usize, seconds: f64, gave_way: bool) {
        if gave_way {
            self.waiting.push_back((k, seconds));
        }
        self.cut.push((k, seconds));
    }

    /// Whether definition `k` of `candidates` waits without being tried:
    /// the same definition without participants gave way (the boolean on
    /// fewer bodies takes as long), or a join or intersection of the same
    /// bodies with another of them as the target (the same boolean), or the
    /// same pattern along entities ([`Candidate::along_vectors`]), so it
    /// waits behind that one, as if it had run as long.
    pub fn waits_behind(&mut self, candidates: &[Candidate], k: usize) -> bool {
        let same: Box<dyn Fn(&Candidate) -> bool> =
            if let Some((free, _)) = participants_of(&candidates[k]) {
                Box::new(move |c| matches!(c.defs.as_slice(), [d] if *d == free))
            } else if let Some(bodies) = symmetric_combine(&candidates[k]) {
                Box::new(move |c| symmetric_combine(c).as_ref() == Some(&bodies))
            } else if candidates[k].along_vectors {
                let pattern = without_axes(&candidates[k]);
                Box::new(move |c| !c.along_vectors && without_axes(c) == pattern)
            } else {
                return false;
            };
        let ran = self
            .waiting
            .iter()
            .find(|(j, _)| same(&candidates[*j]))
            .map(|(_, ran)| *ran);
        if let Some(ran) = ran {
            self.waiting.push_back((k, ran));
        }
        ran.is_some()
    }

    /// The next definition to try again with `remaining` seconds: those
    /// that ran as long already are passed over.
    pub fn again(&mut self, remaining: f64) -> Option<usize> {
        self.again_or_going_on(remaining, |_| false)
    }

    /// [`Turns::again`], where a definition that goes on on its worker
    /// since it gave way (`going_on`, mitcad#874) is not passed over: it
    /// does not start again, so what it ran already is not to be run
    /// again in the time left.
    pub fn again_or_going_on(
        &mut self,
        remaining: f64,
        mut going_on: impl FnMut(usize) -> bool,
    ) -> Option<usize> {
        while let Some((k, ran)) = self.waiting.pop_front() {
            if remaining > ran || going_on(k) {
                return Some(k);
            }
        }
        None
    }

    /// The definition the second round would try first (mitcad#6081).
    pub fn first_waiting(&self) -> Option<usize> {
        self.waiting.front().map(|(k, _)| *k)
    }

    /// The first definition that waits, taken out of the wait before the
    /// second round when it has `ended` with a result on its worker
    /// (mitcad#6081): nothing ranked before it waits, and it costs no time
    /// to look at.
    pub fn take_ended(&mut self, ended: impl FnOnce(usize) -> bool) -> Option<usize> {
        let k = self.first_waiting().filter(|k| ended(*k))?;
        self.waiting.pop_front();
        Some(k)
    }

    /// Whether a definition read from the item ([`read_definition`]) and
    /// ranked before definition `k` of `candidates` gave way and waits for
    /// the second round (mitcad#3853): one that matches the history after
    /// it, but is not read itself, is then held until that one is done.
    pub fn read_waits(&self, candidates: &[Candidate], k: usize) -> bool {
        self.waiting
            .iter()
            .any(|(j, _)| *j < k && read_definition(&candidates[*j]))
    }

    /// No definition waits for the second round any more: the item's time
    /// or its attempts are over (they stay among those cut short).
    pub fn end_waiting(&mut self) {
        self.waiting.clear();
    }

    /// What an item that gave no state says about the definitions cut
    /// short: the one that ran longest, of `candidates` (with its seconds).
    pub fn note(&self, candidates: &[Candidate]) -> Option<(f64, String)> {
        let (k, seconds) = self
            .cut
            .iter()
            .copied()
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let others = match self.cut.iter().filter(|(j, _)| *j != k).count() {
            0 => String::new(),
            1 => " (and 1 other)".to_owned(),
            n => format!(" (and {n} others)"),
        };
        let note = format!(
            "cut short after {seconds:.1} s: definition {} of {} ({}){others}",
            k + 1,
            candidates.len(),
            brief(&candidates[k])
        );
        Some((seconds, note))
    }

    /// Definition `k` ended on its own ([`ended_on_its_own`]): one that
    /// gave way at its share and ended in the second round (or on its
    /// worker) with a result or an error of its own was not cut short, and
    /// the item's note does not say its time went to it (mitcad#4880: a
    /// rounding that fails in 13 s alone ran 22 s beside a check's load,
    /// gave way at its share of 20 s, failed then, and the item's note said
    /// it was cut short).
    pub fn ended(&mut self, k: usize) {
        self.cut.retain(|(j, _)| *j != k);
    }
}

/// Whether a definition's evaluation ended on its own: with a result or an
/// error of its own, not cut short at the end of a time it was given (its
/// share, its own, the item's) nor stopped or out of memory (mitcad#4880).
pub fn ended_on_its_own<T>(result: &Result<T, String>) -> bool {
    match result {
        Ok(_) => true,
        Err(e) => {
            !halts(e)
                && e != GAVE_WAY
                && e != OUT_OF_TIME
                && e != CANDIDATE_OUT_OF_TIME
                && e != mitcad_model::Cancelled::MESSAGE
        }
    }
}

/// The item's error as the definitions tried in rank order give it, however
/// many gave way at their share (mitcad#4880). The importer keeps the error
/// of the definition evaluated last; in the second round ([`Turns`]) that is
/// a definition ranked before those whose errors came in the first. So
/// whether a definition gave way, which hangs on the load beside the import,
/// decided the item's note: a rounding that fails in 13 s alone ran 22 s
/// beside a check's load, gave way at its share of 20 s and failed after the
/// definition ranked after it had missed the file's state, and the item said
/// the rounding failed instead of that its result is not in the file's
/// history. Here a definition that ended on its own ([`ended_on_its_own`])
/// sets the item's error only where no definition ranked after it set one
/// before; an error that is the item's time (cut short) still is the item's,
/// as it is in rank order (the definition would have taken the rest of the
/// time).
#[derive(Debug, Default)]
pub struct RankedError {
    /// The definition (its rank) whose error of its own is the item's, and
    /// that error.
    kept: Option<(usize, String)>,
    /// The definition just evaluated that ended on its own, and the item's
    /// error before it (the error is empty while it is evaluated: what it
    /// sets is told from what it leaves).
    pending: Option<(usize, String)>,
}

impl RankedError {
    /// Definition `k` was evaluated with `result`: where it ended on its
    /// own, what it sets as the item's error (`last_error`) is settled by
    /// its rank once it is done ([`RankedError::settle`]).
    pub fn evaluated<T>(&mut self, k: usize, result: &Result<T, String>, last_error: &mut String) {
        self.settle(last_error);
        if ended_on_its_own(result) {
            self.pending = Some((k, std::mem::take(last_error)));
        }
    }

    /// The definition evaluated last is done: the error it set
    /// (`last_error`) is the item's unless a definition ranked after it set
    /// one of its own before; where it set none, the error before it stays.
    pub fn settle(&mut self, last_error: &mut String) {
        let Some((k, before)) = self.pending.take() else {
            return;
        };
        if last_error.is_empty() {
            *last_error = before;
            return;
        }
        if halts(last_error) {
            return;
        }
        match &self.kept {
            Some((r, kept)) if k < *r => *last_error = kept.clone(),
            _ => self.kept = Some((k, last_error.clone())),
        }
    }
}

/// A candidate's feature in a few words, for the report: its type,
/// operation and how many profiles.
fn brief(c: &Candidate) -> String {
    let Some(def) = c.defs.last() else {
        return String::new();
    };
    let mut words = vec![def["type"].as_str().unwrap_or("?").to_owned()];
    if let Some(operation) = def["operation"].as_str() {
        words.push(operation.to_owned());
    }
    if let Some(profiles) = def["profiles"].as_array() {
        let n = profiles.len();
        // The count after a colon: no English plural ending (mitcad#3077).
        words.push(format!("profiles: {n}"));
    }
    words.join(", ")
}

/// Whether a candidate's inputs are all read from the item (decoded), as
/// the report gives them ([`InputProvenance::Read`]), none inferred or left
/// open (mitcad#3853).
pub fn read_definition(c: &Candidate) -> bool {
    c.input_provenance == InputProvenance::Read
}

/// Whether the geometry kernel refused the result of an extrusion's
/// definition `c`, with `error`, whose every input is read from the file
/// (mitcad#6053). The regions, the extent, the direction and the bodies are
/// then the file's own, so other regions or the other direction are not its
/// item: they are guesses for an input the file leaves open. Such a cut on a
/// body with outlines that cross themselves had nine guesses after it, each
/// 6 to 56 s in the kernel, twice (on the replay's body and on the file's
/// state), and none could give the item. An extrusion that misses the bodies
/// ("does not cut into any participant body") is no refusal: its direction
/// or bodies may be read wrong, and the guesses follow as before.
pub fn read_extrusion_refused(c: &Candidate, error: &str) -> bool {
    // ("the boolean operation produced an invalid shape: ...",
    // `geometry/src/util.cpp`; a taper's or a rounding's refusal is not one.)
    read_definition(c) && error.contains("boolean") && error.contains("produced an invalid shape")
}

/// Whether a candidate's feature (its last definition) is a fillet or
/// chamfer.
fn is_dressup(c: &Candidate) -> bool {
    c.defs
        .last()
        .is_some_and(|d| d["type"] == "fillet" || d["type"] == "chamfer")
}

/// Whether a result `d` from its state is closer than an approximate match
/// `loose` before it, so that `c` takes its place: for a fillet or chamfer
/// by a quarter at least. The right edges' rounding can differ from a
/// stored one (a spline) by about as much as another edge set's, which then
/// comes a little closer by chance (4.0e-4 against 4.4e-4) and whose edges
/// keep later items from building; a closer definition that is right comes
/// closer by half or more (the other reading of a chamfer, the edges a
/// rounding really took).
pub fn closer(c: &Candidate, d: f64, loose: f64) -> bool {
    if is_dressup(c) {
        d < 0.75 * loose
    } else {
        d < loose
    }
}

/// Whether a candidate whose result matched its state only approximately,
/// the first of its item to, is taken without looking for a closer
/// definition, its faces on its state (`on_state`: every new face of the
/// result and of the file's operation lies on the other within the
/// geometric tolerance, not even a corner patch off, `geometric.rs`'s
/// `lies_on`): a fillet or chamfer. The other reading of a chamfer, or
/// another edge set, that comes closer by a quarter differs only where the
/// file's own faces and the result's already agree within that tolerance,
/// the difference left to the micrometres the bodies before it carry
/// (mitcad#224). Looking on cost a design's chamfer 30 s, a definition
/// after it failing past narrow faces for 28 s, and a rounding 7 s, the
/// first one taken in the end in both (mitcad#4841). A rounding whose
/// corner patches lie off its state still looks on (the edges a rounding
/// really took come closer there), as does an extrusion, whose faces are
/// asked only once it comes close (mitcad#658, `extrusion_on_state`).
pub fn settled_by_faces(c: &Candidate, on_state: bool) -> bool {
    on_state && is_dressup(c)
}

/// Whether a result that came within the tolerance of its state and was
/// evaluated ahead, on a worker (`ahead`), is taken into the document
/// before its change is checked: wherever the check asks its faces
/// (`geometric::faces_asked`: its change `off` the file's beyond
/// `history::UNSETTLED`, or a result the item made only loosely, `loose`,
/// [`loose_distance`]). The faces are measured on the document's bodies; a
/// result still on its worker left them as they were before the item, so
/// its own side had no new faces and the file's were measured against the
/// bodies before it (mitcad#4965: a rounding 9.9e-5 off its state, its
/// faces on the file's but at its corners, was judged by "0 new faces":
/// in one check that refused it for a face of the file's 0.41 mm from the
/// bodies before it, and the item fell back; since the faces on bodies the
/// other side left alone are not judged there, mitcad#4830, nothing was
/// judged, and no loose result evaluated ahead could count as lying on its
/// state, mitcad#4841).
/// The same rule as [`faces_asked_ahead`] (mitcad#4959), for a result
/// evaluated ahead or in the document.
pub fn taken_in_before_its_check(ahead: bool, off: Option<f64>, loose: Option<f64>) -> bool {
    ahead && faces_asked_ahead(off, loose)
}

/// Whether a result evaluated ahead (on a worker, not yet in the document)
/// goes into the document before its change is checked: wherever the change
/// check asks its faces (`geometric::faces_asked`: its change `off` the
/// file's beyond `UNSETTLED`, or a match `loose`, an approximation the item
/// made itself, [`loose_distance`]). The faces are measured on the
/// document's bodies; without the result there, a fillet's faces were not
/// found on its state ("its new faces: 0 faces"), so a first definition
/// that lies on its state within 0.006 mm was not [`settled_by_faces`] and
/// the import waited 60 s for a second definition before taking the first
/// (mitcad#4959).
pub fn faces_asked_ahead(off: Option<f64>, loose: Option<f64>) -> bool {
    off.is_some_and(|o| geometric::faces_asked(o, loose))
}

/// Whether an approximate match of a candidate is suspect: an extrusion
/// (a set of regions next to the right one can come within the
/// tolerance), or copies the history guessed (copies of another feature,
/// or about another plane, than the file's). Other approximations are the
/// file's (fillets stored as splines) and stay.
fn suspect(c: &Candidate) -> bool {
    is_extrusion(c)
        || (c.guess
            && c.defs.last().is_some_and(|d| {
                matches!(
                    d["type"].as_str(),
                    Some("circular_pattern" | "rectangular_pattern" | "mirror")
                )
            }))
}

/// Whether a result `d` from its state (relative, [`Sig::distance`]) is an
/// approximation the item made itself, not one the bodies before it
/// carried (`carried`, from the state before it): an item on bodies that
/// differ from the file's by `carried` comes about as close and no closer.
pub fn introduced(d: f64, carried: f64) -> bool {
    d > history::EXACT && d > 1.5 * carried
}

/// The distance `d` of a result from its state (relative, [`Sig::distance`])
/// where it is an approximation the item made itself ([`introduced`]): its
/// faces are then asked as well as its volume
/// (`geometric::faces_asked`, mitcad#4830). None for a result that is
/// its state, or as close as the bodies before it (`carried`) were, and
/// for an item matched within a looser `tolerance` than
/// [`history::RELATIVE`] ([`Candidate::tolerance`]): it follows MitCad's
/// own rule for its surfaces, which by design are not the file's (a loft
/// along rails between circles, parametric with its volume 0.24 % off the
/// file's and its faces off by its own rule, was refused by its faces).
pub fn loose_distance(d: Option<f64>, carried: f64, tolerance: f64) -> Option<f64> {
    d.filter(|&d| tolerance <= history::RELATIVE && introduced(d, carried))
}

/// Why a result (the bodies `after`) that came within the tolerance of the
/// file's state is not taken: the volume the item adds or removes itself is
/// not the file's change ([`history::Change`]).
fn changes_otherwise(own: &history::Change, after: &[Sig]) -> String {
    let (ours, theirs) = own.volumes(after);
    format!(
        "its result comes close to the file's, but the volume it adds or removes is {:.1} % off \
         the file's ({ours:.4} mm³ against {theirs:.4})",
        own.difference(after) * 100.0
    )
}

/// Whether a candidate's feature cannot turn the bodies `before` into
/// `after` (its result, or a history state it matched): a join (or new
/// body) that leaves less solid volume on as many bodies, or a cut that
/// leaves more. For an item without a state of its own, which may match
/// any of the next states within the tolerance, a join came that close
/// to a later fillet's state by chance; the geometry kernel's booleans
/// also give such results on some inputs.
pub fn implausible(c: &Candidate, before: &[Sig], after: &[Sig]) -> bool {
    if before.len() != after.len() || before.is_empty() {
        return false;
    }
    let volume = |sigs: &[Sig]| sigs.iter().map(|s| s.volume).sum::<f64>();
    let (b, a) = (volume(before), volume(after));
    let slack = 1e-7 * b.abs().max(a.abs());
    match c.defs.last().and_then(|d| d["operation"].as_str()) {
        Some("join" | "new_body") => a < b - slack,
        Some("cut") => a > b + slack,
        _ => false,
    }
}

/// How many other definitions of an extrusion are kept for a later
/// pattern or mirror of it ([`Alternatives`]).
const ALTERNATIVES: usize = 4;

/// The most extrusions given another definition for one pattern or mirror
/// ([`Importer::with_other_profiles`]).
const ALTERNATIVE_EDITS: usize = 8;

/// Definitions of an extrusion ranked after the one that gave its state
/// exactly, not tried: other sets of regions can give the same bodies
/// (regions in material a cut already removed, or a join adds to), but
/// not the same copies, so a later pattern or mirror of the extrusion
/// that gives no state tries them ([`Importer::with_other_profiles`]).
#[derive(Debug, Clone)]
pub struct Alternatives {
    /// The extrusion's entry in the report.
    report: usize,
    /// Single definitions, with their notes.
    defs: Vec<(Value, Option<String>)>,
    /// The bodies the accepted definition acts on (its `participants`),
    /// where it names them: the alternatives are first tried on those
    /// alone ([`limited_to`]).
    participants: Option<Value>,
}

/// The extrusion definitions after `accepted` in `later` that differ from
/// it and from each other by more than their participants, without them
/// (a copy of the definition limited to some bodies acts on those only:
/// copies of one without them act on the bodies the original changed),
/// at most [`ALTERNATIVES`].
pub(crate) fn other_definitions(
    accepted: &Candidate,
    later: &[Candidate],
) -> Vec<(Value, Option<String>)> {
    let free = |d: &Value| {
        let mut d = d.clone();
        if let Some(m) = d.as_object_mut() {
            m.remove("participants");
        }
        d
    };
    let [def] = accepted.defs.as_slice() else {
        return Vec::new();
    };
    if def["type"] != "extrude" {
        return Vec::new();
    }
    let mut seen = vec![free(def)];
    let mut out = Vec::new();
    for c in later {
        let [d] = c.defs.as_slice() else {
            continue;
        };
        if d["type"] != "extrude" || seen.contains(&free(d)) {
            continue;
        }
        seen.push(free(d));
        out.push((free(d), c.note.clone()));
        if out.len() >= ALTERNATIVES {
            break;
        }
    }
    out
}

/// An other definition of a cut (`def`, kept without participants by
/// [`other_definitions`]) limited to the bodies the accepted definition
/// acted on (`participants`), for a cheap first check of whether it changes
/// the extrusion's own bodies (mitcad#4920). A cut acts on each body apart,
/// and the accepted definition left every other body as it was: where the
/// limited cut evaluates and leaves those bodies otherwise than the
/// accepted one, the cut on every body leaves them so too. None for a join
/// or a new body (a join may make one body of several), a definition with
/// participants of its own, or an accepted one that named none.
fn limited_to(def: &Value, participants: Option<&Value>) -> Option<Value> {
    let participants = participants.filter(|p| p.as_array().is_some_and(|a| !a.is_empty()))?;
    if def["type"] != "extrude" || def["operation"] != "cut" || def.get("participants").is_some() {
        return None;
    }
    let mut limited = def.clone();
    limited
        .as_object_mut()?
        .insert("participants".to_owned(), participants.clone());
    Some(limited)
}

/// The features a pattern or mirror candidate copies (`objects` of type
/// `features`).
fn copied_features(c: &Candidate) -> Vec<FeatureUid> {
    let Some(def) = c.defs.last() else {
        return Vec::new();
    };
    if def["objects"]["type"] != "features" {
        return Vec::new();
    }
    def["objects"]["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f.as_str()?.parse().ok())
        .collect()
}

/// A fillet or chamfer candidate of one definition: the definition
/// without its edges, and its edges (by body).
fn dressup_edges(c: &Candidate) -> Option<(Value, BTreeSet<String>)> {
    let [def] = c.defs.as_slice() else {
        return None;
    };
    if def["type"] != "fillet" && def["type"] != "chamfer" {
        return None;
    }
    let body = def["body"].as_str()?;
    let mut shape = def.clone();
    let mut edges = BTreeSet::new();
    for set in shape["sets"].as_array_mut()? {
        for e in set["edges"].as_array()?.iter().filter_map(Value::as_str) {
            edges.insert(format!("{body}|{e}"));
        }
        set.as_object_mut()?.remove("edges");
    }
    Some((shape, edges))
}

/// The bodies (by uid) a list of candidates rounds or bevels, where each of
/// its definitions is a fillet or chamfer naming its body; None for an
/// empty list or one with any other definition (mitcad#5498).
pub fn dressed_bodies(candidates: &[Candidate]) -> Option<BTreeSet<String>> {
    let mut bodies = BTreeSet::new();
    for def in candidates.iter().flat_map(|c| c.defs.iter()) {
        if def["type"] != "fillet" && def["type"] != "chamfer" {
            return None;
        }
        bodies.insert(def["body"].as_str()?.to_owned());
    }
    (!bodies.is_empty()).then_some(bodies)
}

/// The edges a fillet or chamfer candidate of one definition or several
/// (one per edge or chain, the same rounding each) takes, with that
/// rounding ([`dressup_edges`] of each).
pub fn dressup_edge_set(c: &Candidate) -> Option<(Value, BTreeSet<String>)> {
    let mut out: Option<(Value, BTreeSet<String>)> = None;
    for def in &c.defs {
        let (shape, edges) = dressup_edges(&Candidate::new(def.clone()))?;
        match &mut out {
            Some((s, all)) if *s == shape => all.extend(edges),
            Some(_) => return None,
            None => out = Some((shape, edges)),
        }
    }
    out
}

/// The note of an item whose definitions gave no state (`last_error`, the
/// last one's error): where the first decoded definition failed
/// (`failure`) and the guesses after it only missed the state, or where it
/// built a result whose own change is not the file's (`deviation`, why it
/// was not taken), that is the item's cause, before what the other
/// definitions said.
pub fn decoded_cause(
    last_error: String,
    failure: Option<String>,
    deviation: Option<String>,
) -> String {
    if halts(&last_error) {
        return last_error;
    }
    match (failure, deviation) {
        (Some(decoded), _) if symptom(&last_error) && !symptom(&decoded) => {
            format!("{decoded}; the other definitions: {last_error}")
        }
        // The kernel failed on the file's own definition: that says why the
        // item is not parametric, whatever the guesses after it (the same
        // edges split into several roundings) said (mitcad#4090: a rounding
        // whose corners meet was noted only by a guess's "There are no
        // suitable edges for chamfer or fillet").
        (Some(decoded), _) if kernel_failure(&decoded) && !last_error.starts_with(&decoded) => {
            format!("{decoded}; the other definitions: {last_error}")
        }
        // (A decoded definition that built a result whose own change is
        // not the file's, whatever the definitions after it said: Fillet1
        // of mitcad#1926 built in 14 s, 8 % off the file's change, and the
        // note said only that the item's time ran out on the guesses after
        // it.)
        (_, Some(deviated)) if !last_error.starts_with(&deviated) => {
            format!("{deviated}; the other definitions: {last_error}")
        }
        _ => last_error,
    }
}

/// Keeps `why` as the cause of the first decoded definition (`c` not a
/// guess) that built a result off the file's, for [`decoded_cause`]: one
/// whose change the check refused and one whose bodies are in no state of
/// the history alike (mitcad#5112).
pub fn decoded_deviation_seen(first: &mut Option<String>, c: &Candidate, why: &str) {
    if !c.guess && first.is_none() {
        *first = Some(why.to_owned());
    }
}

/// The note of an item whose texts ask for fonts that are not installed
/// (`fonts`, by their names): that is its cause, before the first result a
/// substitute font's letters built off the file's (`deviation`, a guess's
/// too) and what the definitions said (`last_error`). (mitcad#4196: an
/// extrusion of text in a font not installed here cut 21.5 % less than the
/// file's, and its note said only a later guess's "the extrusion does not
/// cut into any participant body".)
pub fn missing_font_cause(
    fonts: &[String],
    deviation: Option<String>,
    last_error: String,
) -> String {
    if fonts.is_empty() || halts(&last_error) {
        return last_error;
    }
    let names = match fonts {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => String::new(),
    };
    let cause = if fonts.len() == 1 {
        format!(
            "the font {names} its text asks for is not installed, and a substitute font's \
             letters stand in for its own"
        )
    } else {
        format!(
            "the fonts {names} its texts ask for are not installed, and a substitute font's \
             letters stand in for their own"
        )
    };
    match deviation {
        Some(d) if last_error.starts_with(&d) => format!("{cause}: {last_error}"),
        Some(d) => format!("{cause}: {d}; the other definitions: {last_error}"),
        None => format!("{cause}; {last_error}"),
    }
}

/// The edges of a decoded fillet or chamfer (`decoded`) that candidate `c`
/// leaves out, where it takes only some of them with the same rounding
/// (mitcad#379: a rounding the kernel fails on some edges or corners,
/// offered without them); empty otherwise.
pub fn edges_left_out(decoded: Option<&(Value, BTreeSet<String>)>, c: &Candidate) -> Vec<String> {
    let (Some((shape, all)), Some((s, some))) = (decoded, dressup_edge_set(c)) else {
        return Vec::new();
    };
    if s != *shape || some.is_empty() || !some.is_subset(all) || some.len() == all.len() {
        return Vec::new();
    }
    all.difference(&some)
        .map(|e| {
            e.split_once('|')
                .map_or(e.as_str(), |(_, edge)| edge)
                .to_owned()
        })
        .collect()
}

/// A candidate of one definition with participants: the definition
/// without them, and them.
fn participants_of(c: &Candidate) -> Option<(Value, BTreeSet<String>)> {
    let [def] = c.defs.as_slice() else {
        return None;
    };
    let limited: BTreeSet<String> = def
        .get("participants")?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let mut free = def.clone();
    free.as_object_mut()?.remove("participants");
    Some((free, limited))
}

/// A rectangular pattern's definitions without the axes and distances of
/// their directions: what a pattern along entities has in common with the
/// one along the file's stored vectors ([`Candidate::along_vectors`]; the
/// distance is turned round where an entity runs against its vector).
fn without_axes(c: &Candidate) -> Vec<Value> {
    let mut defs = c.defs.clone();
    for def in &mut defs {
        for key in ["direction1", "direction2"] {
            if let Some(direction) = def.get_mut(key).and_then(Value::as_object_mut) {
                direction.remove("axis");
                direction.remove("distance");
            }
        }
    }
    defs
}

/// A combine whose boolean does not depend on which body is the target (a
/// join or an intersection of bodies of its own component): its operation
/// and bodies.
fn symmetric_combine(c: &Candidate) -> Option<(String, BTreeSet<String>)> {
    let [def] = c.defs.as_slice() else {
        return None;
    };
    let operation = def["operation"].as_str()?;
    if def["type"] != "combine"
        || !matches!(operation, "join" | "intersect")
        || def.get("tool_links").is_some()
    {
        return None;
    }
    let mut bodies: BTreeSet<String> = def["tools"]
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    bodies.insert(def["target"].as_str()?.to_owned());
    Some((operation.to_owned(), bodies))
}

/// Whether a candidate cannot change the volume of the bodies: splits of
/// bodies and faces and moves that do not copy. The file's change for
/// such an item is rounding noise of its states, no measure of the item.
fn preserves_volume(c: &Candidate) -> bool {
    !c.defs.is_empty()
        && c.defs.iter().all(|d| match d["type"].as_str() {
            // (One that keeps some of its pieces takes the others away.)
            Some("split_body") => d.get("keep").is_none(),
            Some("split_face") => true,
            Some("move") => d["copy"] != true,
            _ => false,
        })
}

/// The file's change for an item, for the candidate's check: none for one that
/// cannot change the volume (a split or a move: the file's change for it is
/// rounding noise of its states, no measure of the item).
fn own_of(own: Option<history::Change>, c: &Candidate) -> Option<history::Change> {
    own.filter(|_| !preserves_volume(c))
}

/// Whether a candidate joins its result to the bodies it touches.
fn joins(c: &Candidate) -> bool {
    c.defs
        .iter()
        .any(|d| d.get("operation").and_then(Value::as_str) == Some("join"))
}

/// A [`symmetric_combine`] that consumes its tools: whichever of its bodies
/// is the target, the result is the same solid (mitcad#181), so once one
/// such combine gave bodies the history rejects, the others are not built
/// (each took 15 s on large bodies carrying an earlier approximation).
pub fn same_result_combine(c: &Candidate) -> Option<(String, BTreeSet<String>)> {
    let [def] = c.defs.as_slice() else {
        return None;
    };
    if def["keep_tools"] == true {
        return None;
    }
    symmetric_combine(c)
}

/// Every string in a JSON value.
fn strings<'v>(value: &'v Value, out: &mut Vec<&'v str>) {
    match value {
        Value::String(s) => out.push(s),
        Value::Array(items) => items.iter().for_each(|v| strings(v, out)),
        Value::Object(map) => map.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

/// A candidate in one line, for traces: each definition up to 600
/// characters (a fillet of four named edges with its rounding's options
/// and its set's tangency weight is about 360, mitcad#5777).
/// (The keys come in alphabetical order: the import's `narrow_face_ride`,
/// mitcad#5622, comes before the sets.)
fn summary(c: &Candidate) -> String {
    let defs: Vec<String> = c
        .defs
        .iter()
        .map(|d| {
            let mut d = d.clone();
            if let Some(m) = d.as_object_mut() {
                m.remove("entities");
            }
            let text = d.to_string();
            if text.chars().count() > 600 {
                format!("{}…", text.chars().take(600).collect::<String>())
            } else {
                text
            }
        })
        .collect();
    defs.join(" + ")
}

/// Volumes of signatures (and areas and faces), for traces.
fn short(sigs: &[Sig]) -> Vec<String> {
    sigs.iter()
        .map(|s| {
            format!(
                "{:.3}/{:.3}/{}@{:.2},{:.2},{:.2}",
                s.volume, s.area, s.faces, s.center[0], s.center[1], s.center[2]
            )
        })
        .collect()
}

/// What a timeline item is, for the replay.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    Sketch,
    /// Construction plane, axis or point: no bodies.
    Datum,
    /// Changes no body in its component (occurrences, relationships, ...).
    NoGeometry,
    /// A joint, an as-built joint, a joint origin or a ground item
    /// (`joints.rs`).
    Assembly,
    /// A modelling feature (or an unknown item, which may be one).
    Geometry,
}

fn classify(object_type: Option<&str>) -> Class {
    match object_type {
        Some("Sketch") => Class::Sketch,
        Some("ConstructionPlane" | "ConstructionAxis" | "ConstructionPoint") => Class::Datum,
        Some(
            "Joint"
            | "AsBuiltJoint"
            | "JointOrigin"
            | "GroundOccurrence"
            | "Snapshot"
            | "RigidGroup"
            | "GeometricRelationship"
            | "TangentRelationship",
        ) => Class::Assembly,
        Some(t) if no_geometry(t).is_some() => Class::NoGeometry,
        _ => Class::Geometry,
    }
}

/// Whether an item's detail is a sheet-metal corner, whose edges are found
/// as a fillet's (the sheet family's items,
/// `mitcad-import-sheet`; here for the core's edge guesses, mitcad#785).
pub(crate) fn is_corner(detail: &Map<String, Value>) -> bool {
    matches!(
        detail
            .get("sheet")
            .and_then(|s| s.get("kind"))
            .and_then(Value::as_str),
        Some("corner_round" | "corner_chamfer")
    )
}

/// Why an item of this type changes no body in its component, for the
/// report; `None` for the types that may.
fn no_geometry(object_type: &str) -> Option<&'static str> {
    Some(match object_type {
        "MotionLink" | "ContactSet" => {
            "no geometry: an assembly relationship (occurrences are placed by the occurrence tree)"
        }
        "Occurrence"
        | "ComponentInsert"
        | "Fastener"
        | "CopyPasteOccurrence"
        | "DerivedInstance"
        | "RectangularOccurrencePattern"
        | "CircularOccurrencePattern" => {
            "no geometry: places occurrences of a component (they come from the occurrence tree, \
             the component's bodies with the component)"
        }
        "Context" => "no geometry: the assembly context of a component of another design",
        "Canvas" | "Decal" => "no geometry: a display item",
        "Group" => "no geometry: a timeline group (its items follow it)",
        _ => return None,
    })
}

impl<'a, K: ImportKernel> Importer<'a, K> {
    pub fn run(&mut self) {
        trace!("the design's replay starts");
        // The commands before the timeline (the components and occurrences
        // of a large assembly, its placements and filled copies) are never
        // taken back one by one: one undo step as they are made, not a copy
        // of the whole definition per command (mitcad#5976).
        if let Some(label) = self.options.undo_label.as_deref() {
            self.doc.merge_undo_as_made(Some((self.undo_floor, label)));
        }
        self.set_up();
        self.held_undo_steps();
        self.doc.merge_undo_as_made(None);
        if self.abandoned() {
            trace!("given up by the watchdog before the timeline");
            return;
        }
        trace!("the components of other documents filled");
        self.report.history.states = self.oracle.count();
        self.report.history.flat_patterns = self.oracle.flat_patterns();
        if self.oracle.enabled {
            // The replay starts with no bodies: the first state without
            // solids, if the history starts that way.
            self.oracle.cursor = self.oracle.find(self.doc.kernel(), 0, &[]);
            trace!("the history's first state found");
        }
        // Only the stored bodies of the items a diagnosis names
        // (mitcad#6053): nothing is replayed.
        if self.dump_states_alone() {
            return;
        }
        let dump = self.dump;
        // The items after the file's timeline marker.
        self.suppressed.rolled_from = suppressed::rolled_from(dump.timeline_items());
        for (position, item) in dump.timeline_items().iter().enumerate() {
            // A try the watchdog gave up does nothing more (mitcad#71).
            if self.abandoned() {
                trace!("given up by the watchdog before item {}", position + 1);
                return;
            }
            // Once the import's time limit is over, or the memory has stayed
            // low for many items, the items left are not walked one by one:
            // they take the file's bodies at the end, in one step
            // (mitcad#5976, mitcad#6475).
            if self.oracle.enabled {
                let items = &dump.timeline_items()[position..];
                if self.out_of_time() {
                    self.end_walk(position, items, TIME_LIMIT_REACHED);
                    break;
                }
                if self.items_low >= ITEMS_LOW_ON_MEMORY && self.memory_stays_low() {
                    let index = item.index.unwrap_or(position as i64);
                    self.low_from = Some(entry_name(index, item));
                    self.end_walk(position, items, LOW_MEMORY);
                    break;
                }
            }
            self.item(position, item);
            self.items_low = if self.memory_low() {
                self.items_low + 1
            } else {
                0
            };
            // What the item's commands kept to be taken back, merged into
            // the import's step (mitcad#5976).
            self.merge_steps_behind();
        }
        if self.abandoned() {
            trace!("given up by the watchdog before the final bodies");
            return;
        }
        // Items suppressed in the file at the end (mitcad#180), then the
        // marker before the items rolled back in it.
        self.close_suppressed_run();
        self.close_rolled_back();
        self.finish();
        self.held_undo_steps();
    }

    /// Whether the memory is still low after [`ITEMS_LOW_ON_MEMORY`] items
    /// in a row (mitcad#6827). A hundred sketches, or items that take their
    /// states at once, can go by between two measurements of the memory
    /// guard: so what the import can do without goes once more, and the
    /// guard is given its time to see the memory recover, before the rest
    /// of the timeline is left out. Recovered, the count starts again.
    fn memory_stays_low(&mut self) -> bool {
        self.memory_released = self.memory_released.wrapping_sub(1);
        self.release_memory();
        let low = self.memory_low();
        if !low {
            self.items_low = 0;
            trace!("the memory recovered after {ITEMS_LOW_ON_MEMORY} items low on it");
        }
        low
    }

    /// What the replay does before the timeline: the design's units,
    /// parameters, components and occurrences, their placements and the
    /// components of other documents filled ([`Importer::run`]).
    fn set_up(&mut self) {
        self.set_units();
        self.params = params::import_parameters(self.doc, self.dump, &mut self.report.parameters);
        if let Some(warning) = self.report.parameters.undecoded_warning() {
            self.report.warnings.push(warning);
        }
        let names = self.oracle.component_names();
        self.components = components::import_components(
            self.doc,
            self.dump,
            &names,
            &mut self.report.components,
            &mut self.report.warnings,
        );
        // The components' part numbers and descriptions (mitcad#496).
        components::import_properties(self.doc, self.dump, &self.components);
        trace!(
            "components and occurrences made: {} occurrences",
            self.doc.assembly().occurrences.len()
        );
        // Occurrences of components of other documents placed only along
        // paths inside them, by the documents' files (mitcad#1892).
        let mut outer = self
            .sources
            .map(|s| references::outer_placements(self.dump, s))
            .unwrap_or_default();
        self.captures = captures::read(self.dump, &self.components, self.doc.assembly(), &outer);
        // Those that only relationships move, where the contexts of the
        // faces and edges picked inside them put them (mitcad#3994).
        if let Some(s) = self.sources {
            let seen = references::context_placements(
                self.dump,
                &self.components,
                s,
                &outer,
                &self.captures.inside,
            );
            if !seen.is_empty() {
                outer.extend(seen);
                self.captures =
                    captures::read(self.dump, &self.components, self.doc.assembly(), &outer);
            }
        }
        self.report.components.positions_inside = self.captures.inside.clone();
        // The levels inside those components where the paths the file
        // stores through them put them, after the captured positions
        // (mitcad#2492).
        if let Some(s) = self.sources {
            let more = references::inside_positions(
                self.dump,
                &self.components,
                s,
                &outer,
                &self.captures.inside,
            );
            self.report.components.positions_inside.extend(more);
            // What it hides inside them (mitcad#2966).
            let mut left_out = 0;
            self.report.components.hidden_inside =
                references::hidden_inside(self.dump, &self.components, s, &mut left_out);
            self.report.components.hidden_inside_left_out += left_out;
        }
        let captures = &self.captures;
        components::assign_items(
            self.dump,
            self.doc.assembly(),
            &|o, index| captures.placement_at(o.uid, index).unwrap_or(o.transform),
            &mut self.oracle,
            &mut self.components,
            &mut self.report.components,
        );
        trace!("captured positions read and items assigned");
        // The documents of derived bodies, placed where the derives put
        // them, to be filled with the others (mitcad#324).
        self.place_derive_sources();
        // The occurrences start where the file places them at the end of
        // its timeline: their last captured positions (mitcad#75).
        let last = self.captures.last();
        trace!(
            "placing {} occurrences at their last captured positions",
            last.len()
        );
        // The moves between the grounded ones below in one step each
        // (mitcad#4857), in their order.
        let mut run: Vec<(OccurrenceUid, Transform)> = Vec::new();
        for (occurrence, placement) in last {
            // A grounded occurrence placed along the paths inside it is
            // freed for the move and grounded again (mitcad#2449).
            let grounded = self.captures.worked_out(occurrence)
                && self
                    .doc
                    .assembly()
                    .occurrence(occurrence)
                    .is_some_and(|o| o.grounded);
            if !grounded {
                run.push((occurrence, placement));
                continue;
            }
            self.place_at_last_positions(&mut run);
            let _ = self.doc.set_occurrence_grounded(occurrence, false);
            let moved = self
                .doc
                .set_occurrence_transform(occurrence, placement, false);
            let _ = self.doc.set_occurrence_grounded(occurrence, true);
            if let Err(e) = moved {
                self.refused_last_position(occurrence, &e);
            }
        }
        self.place_at_last_positions(&mut run);
        trace!("the occurrences placed at their last captured positions");
        self.file_ends = self
            .doc
            .assembly()
            .occurrences
            .iter()
            .map(|o| (o.uid, o.transform))
            .collect();
        // The components of other documents, filled from those documents
        // where the caller has imported them (mitcad#196).
        self.fill_references();
    }

    /// The most undo steps the replay has kept since it started, noted in
    /// the report ([`DesignReport::undo_steps_held`], mitcad#5976).
    fn held_undo_steps(&mut self) {
        let held = self.doc.undo_depth().saturating_sub(self.undo_floor);
        self.report.undo_steps_held = self.report.undo_steps_held.max(held);
    }

    /// The undo steps the replay made since it started, merged into the
    /// import's one step (named `Options::undo_label`, which merges them at
    /// the end anyway; without it they stay as they are), between the
    /// timeline's items (mitcad#5976). Each step keeps a copy of the whole
    /// definition, so a large assembly's thousands of items each held one
    /// more copy of its occurrences until the import ended. Nothing takes a
    /// step of an earlier item back: the items go back only to the depths
    /// they record themselves. What the replay recorded at a depth merged
    /// now stands at the merged step: the bodies' accepted deviations
    /// (`deviated_log`) are taken back only with the whole import, and the
    /// deviating definitions recorded on states that are gone are dropped.
    fn merge_steps_behind(&mut self) {
        self.held_undo_steps();
        let Some(label) = self.options.undo_label.as_deref() else {
            return;
        };
        let floor = self.undo_floor;
        if self.doc.undo_depth() <= floor + 1 {
            return;
        }
        self.doc.merge_undo_with(floor, label, false);
        let merged = floor + 1;
        for (depth, _) in &mut self.deviated_log {
            *depth = (*depth).min(merged);
        }
        self.deviations.retain(|r| r.depth <= floor);
    }

    /// Runs `f`, whose commands are never taken back one by one but for the
    /// newest, with them one undo step as they are made
    /// ([`Document::merge_undo_as_made`]), when the import is one step
    /// ([`Options::undo_label`]): an item that places the occurrences of
    /// hundreds of components, a command each, held as many copies of the
    /// whole definition until its end (mitcad#6475).
    pub fn in_one_step<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let Some(label) = self.options.undo_label.as_deref() else {
            return f(self);
        };
        let depth = self.doc.undo_depth();
        self.doc.merge_undo_as_made(Some((depth, label)));
        let result = f(self);
        self.held_undo_steps();
        self.doc.merge_undo_as_made(None);
        result
    }

    /// The walk over the timeline ends before the item at `position`, for
    /// `reason`: the import's time limit is over ([`TIME_LIMIT_REACHED`],
    /// mitcad#5976), or the memory stayed low ([`LOW_MEMORY`],
    /// [`ITEMS_LOW_ON_MEMORY`], mitcad#6475). `items` (it and those after
    /// it) get their report entries without being walked. The modeling
    /// items wait for the file's bodies, which [`Importer::finish`] brings
    /// in for them all as one base feature (the file's last history state);
    /// the others come in skipped. Each says why, as an item given up
    /// while it is walked says it. The occurrences are put where the file
    /// has them at its end ([`Importer::place_at_file_ends`]).
    fn end_walk(&mut self, position: usize, items: &[TimelineItem], reason: &str) {
        trace!(
            "{reason}, before item {}: {} items left take the file's bodies at the end",
            position + 1,
            items.len()
        );
        self.close_suppressed_run();
        for (k, item) in items.iter().enumerate() {
            let index = item.index.unwrap_or((position + k) as i64);
            let at = self.report.items.len();
            self.report
                .items
                .push(item_entry(index, entry_name(index, item), item));
            self.component = self.components.of_item(index);
            if !self.component.is_root() {
                let component = self.doc.assembly().name(self.component);
                self.report.items[at].component = Some(component);
            }
            let reason = self.give_up(index).unwrap_or_else(|| reason.to_owned());
            let modeling = classify(item.object_type()) == Class::Geometry
                && item.file_state() != ItemState::Suppressed
                && item.is_rolled_back != Some(true);
            if modeling && self.options.falls_back() {
                self.pending.push(Pending { report: at, reason });
                self.note(at, Outcome::Fallback, "");
            } else if self.options.preserve_history
                && matches!(
                    classify(item.object_type()),
                    Class::Geometry | Class::Sketch | Class::Datum
                )
            {
                // Its place in the timeline, with the reason (mitcad#7372).
                self.unsupported(at, reason);
            } else {
                self.note(at, Outcome::Skipped, reason);
            }
        }
        // (Named as the last captured position left out.)
        let name = items
            .iter()
            .rev()
            .find(|i| i.object_type() == Some("Snapshot"))
            .and_then(TimelineItem::name);
        self.place_at_file_ends(name);
    }

    /// The design's own occurrences that do not stand where the file has
    /// them at the end of its timeline ([`Importer::file_ends`]), each with
    /// its parent and its placement there; a grounded one (true) is moved
    /// by no captured position.
    fn away_from_file_ends(&self) -> Vec<(ComponentUid, OccurrenceUid, Transform, bool)> {
        self.file_ends
            .iter()
            .filter_map(|(uid, end)| {
                let o = self.doc.assembly().occurrence(*uid)?;
                let now = self.doc.placement(*uid)?;
                (!captures::agrees(&now, end)).then_some((o.parent, *uid, *end, o.grounded))
            })
            .collect()
    }

    /// Puts the design's own occurrences where the file has them at the end
    /// of its timeline, when the walk over it ended early (mitcad#6475). A
    /// captured position or a joint before that point can have moved them,
    /// and the later one that moved them on was left out: they would stand
    /// where the file had them in the middle of its timeline. One captured
    /// position (named `name`) in each component whose occurrences are
    /// away, with the file's own placements; none where they stand right.
    /// Those that cannot be put there are told in a warning.
    fn place_at_file_ends(&mut self, name: Option<&str>) {
        if self.abandoned() {
            return;
        }
        let mut placed: BTreeMap<ComponentUid, Vec<(OccurrenceUid, Transform)>> = BTreeMap::new();
        for (parent, occurrence, end, grounded) in self.away_from_file_ends() {
            if !grounded {
                placed.entry(parent).or_default().push((occurrence, end));
            }
        }
        if !placed.is_empty() {
            let count: usize = placed.values().map(Vec::len).sum();
            trace!("{count} occurrences put where the file has them at its end");
            self.in_one_step(|importer| {
                references::capture_inside(
                    importer.doc,
                    &placed,
                    name,
                    &mut references::LinkOutcome::default(),
                )
            });
        }
        match self.away_from_file_ends().len() {
            0 => {}
            1 => self.report.warnings.push(
                "the import ended before the end of the timeline, and an occurrence does not \
                 stand where the file has it"
                    .to_owned(),
            ),
            n => self.report.warnings.push(format!(
                "the import ended before the end of the timeline, and {n} occurrences do not \
                 stand where the file has them"
            )),
        }
    }

    /// Places the occurrences of `run` at their last captured positions,
    /// in one step (mitcad#4857); the run is emptied.
    fn place_at_last_positions(&mut self, run: &mut Vec<(OccurrenceUid, Transform)>) {
        if run.is_empty() {
            return;
        }
        for (occurrence, e) in self.doc.set_occurrence_transforms(run) {
            self.refused_last_position(occurrence, &e);
        }
        run.clear();
    }

    /// The warning of an occurrence whose last captured position is refused.
    fn refused_last_position(&mut self, occurrence: OccurrenceUid, e: &mitcad_model::ModelError) {
        let name = self.doc.assembly().occurrence_name(occurrence);
        self.report
            .warnings
            .push(format!("{name}: its captured position: {e}"));
    }

    /// Whether the watchdog gave this try up ([`Progress::abandon`]).
    fn abandoned(&self) -> bool {
        self.options
            .progress
            .as_ref()
            .is_some_and(|p| p.abandoned())
    }

    /// Whether the process is low on memory ([`Progress::low_memory`]): no
    /// definitions are tried until it has recovered.
    fn memory_low(&self) -> bool {
        self.options
            .progress
            .as_ref()
            .is_some_and(|p| p.is_memory_low())
    }

    /// How many times the process ran low on memory.
    fn memory_lows(&self) -> u64 {
        self.options
            .progress
            .as_ref()
            .map_or(0, |p| p.memory_lows())
    }

    /// Drops the bodies of the history states behind the replay before each
    /// item (mitcad#885), and the cached results of the definitions tried
    /// (mitcad#80): when memory gets tight ([`Progress::tight_on_memory`]),
    /// and after each time it ran low ([`Progress::low_memory`]; from the
    /// first on, the cached results take at most
    /// [`CACHE_AFTER_LOW_MEMORY`]).
    fn release_memory(&mut self) {
        // The states the replay has gone past are asked for again seldom
        // (built again then, from the file); their bodies of thousands of
        // faces, and what their comparisons kept with them, took a third
        // of a large design's memory to the import's end (mitcad#885).
        let behind = self.oracle.release_passed();
        if behind > 0 {
            trace!("{behind} history states behind the replay dropped");
        }
        let Some(p) = self.options.progress.clone() else {
            return;
        };
        // Once each time it ran low (also when it has recovered since).
        let lows = p.memory_lows();
        let low = lows != self.memory_released;
        if !p.take_tight() && !low {
            return;
        }
        if low {
            if self.memory_released == 0 {
                self.doc.set_memory_budget(Some(CACHE_AFTER_LOW_MEMORY));
            }
            self.memory_released = lows;
        }
        let (results, bytes) = self.doc.clear_memory_cache();
        let states = self.oracle.release_behind();
        refs::release_kept_edges();
        trace!(
            "memory {} ({}): {results} cached results ({} MiB) and {states} history states dropped",
            if low { "low" } else { "tight" },
            p.memory(),
            bytes >> 20
        );
        if low {
            // The definition cut short has freed its memory, and so has
            // this; the memory guard measures the process every so often
            // (`mitcad-ffi`, 100 ms): the next items wait a little for it to
            // see the memory recover rather than take the file's bodies at
            // once (all the items after a combine cut short came in so,
            // within the same millisecond). The wait is the import's own and
            // ends by itself: it ticks the progress, so that a watchdog with
            // a hang limit below the wait does not take it for a kernel call
            // that does not return (an import started near its memory limit
            // was given up as hung, again on every try).
            let until = std::time::Instant::now() + MEMORY_SETTLE;
            while p.is_memory_low() && !p.abandoned() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(20));
                p.tick();
            }
            trace!(
                "memory {} after the wait ({})",
                if p.is_memory_low() {
                    "still low"
                } else {
                    "recovered"
                },
                p.memory()
            );
        }
    }

    fn set_units(&mut self) {
        let unit = self
            .dump
            .document
            .as_ref()
            .and_then(|d| d.default_length_units.as_deref())
            .and_then(|u| mitcad_model::expr::Unit::parse(u).ok())
            .and_then(|u| u.length());
        if let Some((length, 1)) = unit
            && let Err(e) = self.doc.set_units(length)
        {
            self.report.warnings.push(format!("document units: {e}"));
        }
    }

    /// The light bulbs of the imported sketches and construction features
    /// (mitcad#6), after the replay: one is kept only where the file's
    /// differs from Mitcad's default (a sketch hidden while a feature uses
    /// it, construction geometry shown), so a sketch that follows the
    /// default still shows when its last consumer is deleted. Where the
    /// file does not tell, the default decides. A sketch's copies in other
    /// components take its light bulb alike (mitcad#1802). Part of the
    /// import's undo step.
    ///
    /// One command sets them all (mitcad#6827: one command each, which looks
    /// at what every feature uses, took minutes on a large assembly).
    fn light_bulbs(&mut self) {
        let dump = self.dump;
        // What each shows, with the light bulbs set here.
        let mut shows = self.doc.features_shown();
        let mut bulbs: Vec<(FeatureUid, bool)> = Vec::new();
        for (position, item) in dump.timeline_items().iter().enumerate() {
            let index = item.index.unwrap_or(position as i64);
            let (uid, sketch) = match item.object_type() {
                Some("Sketch") => (self.sketches.get(&index).map(|s| s.uid), true),
                Some("ConstructionPlane" | "ConstructionAxis" | "ConstructionPoint") => {
                    (self.features.get(&index).copied(), false)
                }
                _ => continue,
            };
            // Imported as what it is (not as a fallback's base feature).
            let Some(uid) = uid else {
                continue;
            };
            let Some(shown) = shows.get(&uid).copied() else {
                continue;
            };
            let bulb = item.light_bulb();
            let report = &mut self.report.light_bulbs;
            if sketch {
                report.sketch_bulbs += 1;
                report.sketch_bulbs_unknown += usize::from(bulb.is_none());
            } else {
                report.construction_bulbs += 1;
                report.construction_bulbs_unknown += usize::from(bulb.is_none());
            }
            let Some(on) = bulb else {
                report.hidden_by_default += usize::from(!shown);
                continue;
            };
            report.hidden_by_file += usize::from(!on && !shown);
            // Its copies in other components too (mitcad#1802: a copy whose
            // feature fell back to the file's bodies uses it no more, and
            // the default showed it where the file hides the sketch).
            let mut uids = vec![uid];
            if sketch {
                let mut copies: Vec<FeatureUid> = self
                    .sketch_copies
                    .iter()
                    .filter(|((i, _), _)| *i == index)
                    .map(|(_, (_, info))| info.uid)
                    .filter(|copy| *copy != uid && shows.contains_key(copy))
                    .collect();
                copies.sort();
                uids.extend(copies);
            }
            let report = &mut self.report.light_bulbs;
            for target in uids {
                if shows.insert(target, on) == Some(on) {
                    continue;
                }
                bulbs.push((target, on));
                report.bulbs_set += 1;
                report.hidden_by_file += usize::from(!on && target == uid);
            }
            // Shown after the import against shown in the file
            // (mitcad#2709), the item itself (not its copies).
            let shown = shows.get(&uid) == Some(&true);
            if sketch {
                report.sketches_shown += usize::from(shown);
                report.sketches_shown_in_file += usize::from(on);
            } else {
                report.construction_shown += usize::from(shown);
                report.construction_shown_in_file += usize::from(on);
            }
            report.differ_from_file += usize::from(shown != on);
        }
        // (Only sketches and construction features are in `shows`, so none
        // is refused.)
        if let Err(e) = self.doc.set_features_visible("Set Light Bulbs", &bulbs) {
            self.report.warnings.push(format!("light bulbs: {e}"));
        }
    }

    /// The Bodies, Sketches and Construction folders the file hides
    /// (mitcad#2966): a component whose folder's light bulb is off has that
    /// folder's eye closed, so nothing in it shows whatever the items' own
    /// light bulbs say, which stay as the file has them
    /// ([`Importer::light_bulbs`], the bodies' in `appearance.rs`). Where
    /// the file does not tell, the folder stays shown. Done last (display
    /// state only, read by nothing the import does after it), part of the
    /// import's undo step; the copies of the component take the folders'
    /// eyes with them.
    fn folders(&mut self) {
        use mitcad_model::Folder;
        let dump = self.dump;
        for folder in [Folder::Sketches, Folder::Bodies, Folder::Construction] {
            let mut hidden: Vec<ComponentUid> = dump
                .components
                .iter()
                .flatten()
                .filter(|c| {
                    let on = match folder {
                        Folder::Bodies => c.is_bodies_folder_light_bulb_on,
                        Folder::Construction => c.is_construction_folder_light_bulb_on,
                        _ => c.is_sketch_folder_light_bulb_on,
                    };
                    on == Some(false)
                })
                .filter_map(|c| c.f3d.as_ref()?.object_id)
                .filter_map(|object| self.components.of_object(object))
                .collect();
            hidden.sort();
            hidden.dedup();
            for component in hidden {
                if !self.doc.folder_shown(component, folder) {
                    continue;
                }
                match self.doc.set_folder_visible(component, folder, false) {
                    Ok(()) => {
                        let report = &mut self.report.light_bulbs;
                        match folder {
                            Folder::Bodies => report.body_folders_hidden += 1,
                            Folder::Construction => report.construction_folders_hidden += 1,
                            _ => report.sketch_folders_hidden += 1,
                        }
                    }
                    Err(_) => self
                        .report
                        .warnings
                        .push("a folder the file hides could not be hidden".to_owned()),
                }
            }
        }
    }

    fn item(&mut self, position: usize, item: &TimelineItem) {
        // The largest deviation beyond the exact tolerance its inputs'
        // lookups took (mitcad#224).
        let at = self.report.items.len();
        refs::take_deviation();
        // (The dump's file names carry the trace's item number, mitcad#4933.)
        geometric::set_dump_item(Some(position + 1));
        self.replay_item(position, item);
        self.dump_taken(&item_name(item));
        geometric::set_dump_item(None);
        if let Some(deviation) = refs::take_deviation()
            && let Some(report) = self.report.items.get_mut(at)
        {
            report.geometric_deviation = Some(deviation);
        }
        self.note_cleaned(at, item.object_type());
    }

    fn replay_item(&mut self, position: usize, item: &TimelineItem) {
        let index = item.index.unwrap_or(position as i64);
        // The bodies other documents' entities were found on are this item's.
        if let Ok(mut paths) = self.link_paths.lock() {
            paths.clear();
        }
        let object_type = item.object_type().map(str::to_owned);
        let name = entry_name(index, item);
        let report = item_entry(index, name.clone(), item);
        self.report.items.push(report);
        let at = self.report.items.len() - 1;
        // (The application's progress dialog shows it.)
        trace!("item {}: {name}", position + 1);
        // A document the design opened refers to (mitcad#2635): the dialog
        // names it.
        if let Some(document) = &self.options.document_name {
            trace!("item document: {document}");
        }
        self.release_memory();
        if let Some(memory) = self.options.progress.as_ref().map(|p| p.memory())
            && !memory.is_empty()
        {
            trace!(
                "memory: {memory}; cached results {} MiB, history states kept {}",
                self.doc.memory_cache_bytes() >> 20,
                self.oracle.kept()
            );
        }
        self.component = self.components.of_item(index);
        if !self.component.is_root() {
            let component = self.doc.assembly().name(self.component);
            // (The application's progress dialog names it, mitcad#2331.)
            trace!("item component: {component}");
            self.report.items[at].component = Some(component);
        }
        if let Some(p) = &self.options.progress {
            p.at(index);
        }
        // Items suppressed in the file (mitcad#180): those in a row stay
        // built until the next item that is not.
        let state = item.file_state();
        let suppressed = state == ItemState::Suppressed;
        self.begin_rolled_back(position);
        if suppressed {
            self.begin_suppressed_run();
        } else if object_type.as_deref() != Some("Group") {
            // (A timeline group, which changes nothing, does not end the
            // run, mitcad#1802: a reported design groups the removals of a
            // suppressed pattern's copies after the pattern, and those
            // removals found no copies to remove where the group had
            // suppressed the pattern before them.)
            self.close_suppressed_run();
        }
        // The file's mesh bodies (mitcad#1366, `meshes.rs`).
        if object_type.as_deref() == Some(meshes::MESH_FEATURE) {
            self.mesh_item(at, item, suppressed);
            return;
        }
        // A step that moved a mesh body, which no history state can check
        // (mitcad#2899, `meshes.rs`).
        if object_type.is_none() && self.mesh_move_item(at, index, item) {
            return;
        }
        if suppressed
            && matches!(
                classify(object_type.as_deref()),
                Class::NoGeometry | Class::Assembly
            )
        {
            self.note(at, Outcome::Skipped, suppressed::SUPPRESSED);
            // A placeholder shows it on the timeline (mitcad#170).
            if classify(object_type.as_deref()) != Class::NoGeometry {
                self.placeholder(at);
            }
            return;
        }
        let started = now();
        let wall = std::time::Instant::now();
        EVALUATING.with(|e| e.set(std::time::Duration::ZERO));
        STEPS.with(|s| s.borrow_mut().clear());
        let lows = self.memory_lows();
        // The item's time; the parts of it that are given their own set
        // theirs (`Importer::within`). It ends with the import's time limit
        // (mitcad#6827; an item walked after it, as all are without the
        // history, tries no definitions, and a sketch keeps its time).
        let own = self.options.item_time();
        let left = if self.out_of_time() {
            own
        } else {
            self.time_to_try(own)
        };
        self.item_short = left < own;
        self.definition_cut = false;
        self.deadline = Some(started + seconds(left));
        let class = classify(object_type.as_deref());
        // (A component made from bodies is made also where it is left out:
        // the items after it are in it.)
        if !self.left_out(index) || object_type.as_deref() == Some("ComponentFromBodies") {
            self.bring_left_out();
        }
        // A derive that brings nothing (mitcad#324).
        if class == Class::Geometry && derive::brings_nothing(item) {
            self.note(at, Outcome::Skipped, derive::BRINGS_NOTHING);
            self.deadline = None;
            return;
        }
        if suppressed && class == Class::Geometry {
            self.suppressed_item(at, index, item);
            self.deadline = None;
            return;
        }
        // A modelling item after the file's timeline marker:
        // the file keeps no state for it, so its definition is taken
        // unchecked, as a suppressed item's, and the marker goes before it
        // at the end.
        if class == Class::Geometry
            && item.is_rolled_back == Some(true)
            && self.suppressed.rolled_from.is_some()
            && state != ItemState::InParts
        {
            self.rolled_back_item(at, index, item);
            self.deadline = None;
            return;
        }
        // A modelling item the file keeps no result for in its component
        // (mitcad#96): its result number is -1 and its tail's third state
        // byte is set. It changed nothing there, and no state checks a
        // definition of it. So with a state the history names but does
        // not hold (an `.ipt` part's suppressed feature).
        let in_parts = state == ItemState::InParts;
        if class == Class::Geometry && (in_parts || self.oracle.item_without_result(index)) {
            // An item whose change is all in other components' bodies has
            // no result of its own; its parts there have (mitcad#169).
            let parts = self.captures.parts_of(index);
            let note = if parts.is_empty() && in_parts {
                IN_PARTS.to_owned()
            } else if parts.is_empty() {
                NO_RESULT.to_owned()
            } else {
                format!(
                    "it changed no body of its own component; its change in another component is \
                     {}",
                    parts
                        .iter()
                        .map(|p| format!("item {p}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            self.note(at, Outcome::Skipped, note);
            self.placeholder(at);
            self.deadline = None;
            return;
        }
        if class != Class::Geometry && self.options.hung_items.contains(&index) {
            self.note(at, Outcome::Skipped, HUNG);
            return;
        }
        match class {
            // (Suppressed in the file: suppressed with its run, mitcad#180.)
            Class::Sketch | Class::Datum if suppressed => {
                if class == Class::Sketch {
                    self.sketch_item(at, index, item);
                } else {
                    self.datum_item(at, index, item);
                }
                self.suppressed_in_run(at);
            }
            Class::Sketch | Class::Datum if self.options.preserve_history => {
                self.preserved_reference(at, index, item, class == Class::Sketch);
            }
            Class::Sketch => self.sketch_item(at, index, item),
            Class::Datum => self.datum_item(at, index, item),
            Class::Assembly => {
                let families = self.families;
                families.assembly_item(self, at, index, item);
                // One left out keeps its place and the reason (mitcad#7372);
                // a position and a ground are no features of the timeline.
                if !matches!(
                    object_type.as_deref(),
                    Some("Snapshot" | "GroundOccurrence")
                ) {
                    self.keep_place(at);
                }
            }
            Class::NoGeometry => self.note(
                at,
                Outcome::Skipped,
                object_type
                    .as_deref()
                    .and_then(no_geometry)
                    .unwrap_or("no geometry"),
            ),
            Class::Geometry => {
                // (A component made from bodies, a copy or cut of bodies
                // and a removal use no sketch.)
                let originals = if matches!(
                    object_type.as_deref(),
                    Some(
                        "ComponentFromBodies"
                            | "CopyPasteBodies"
                            | "RemoveFeature"
                            | "DerivedContext"
                    )
                ) {
                    Vec::new()
                } else {
                    self.sketches_into_component(at, index, item)
                };
                self.geometry_item(at, index, item);
                self.sketches.extend(originals);
                // (One the replay left out by itself, mitcad#7372.)
                self.keep_place(at);
                // A part of an item in another component (mitcad#169).
                if let Some(of) = item.f3d.as_ref().and_then(|f| f.part_of) {
                    let report = &mut self.report.items[at];
                    let part = format!("part of item {of}: its change in this component");
                    report.note = Some(match report.note.take() {
                        Some(n) if !n.is_empty() => format!("{part}; {n}"),
                        _ => part,
                    });
                }
            }
        }
        self.deadline = None;
        // A modelling item that took the file's bodies while the process
        // ran low on memory says so, also when it gave up for another
        // reason after (mitcad#80).
        let ran_low = self.memory_lows() != lows;
        let report = &mut self.report.items[at];
        if class == Class::Geometry
            && ran_low
            && matches!(report.outcome, Outcome::Fallback | Outcome::Skipped)
            && !report
                .note
                .as_deref()
                .is_some_and(|n| n.contains(LOW_MEMORY))
        {
            report.note = Some(match report.note.take() {
                Some(n) if !n.is_empty() => format!("{n}; {LOW_MEMORY}"),
                _ => LOW_MEMORY.to_owned(),
            });
        }
        // (Its time in the report too, mitcad#4796.)
        let spent = since(started).as_secs_f64();
        self.report.items[at].seconds = Some((spent * 100.0).round() / 100.0);
        // (And the part of it its definitions took to evaluate, mitcad#5048.)
        let evaluating = (EVALUATING.with(|e| e.get()).as_secs_f64() * 100.0).round() / 100.0;
        self.report.items[at].evaluated_seconds = (evaluating > 0.0).then_some(evaluating);
        // (And its translation's steps, mitcad#2930.)
        self.report.items[at].step_seconds = STEPS.with(|s| step_report(&s.borrow()));
        trace!(
            "{name}: {} in {}",
            self.report.items[at].outcome.as_str(),
            paced(since(started), wall.elapsed())
        );
        // How much of the stored bodies' material the replay no longer has
        // after the item: where a history of cuts first leaves it short,
        // its first deviation (`MITCAD_IMPORT_TRACE_LACK`).
        if class == Class::Geometry
            && std::env::var_os("MITCAD_IMPORT_TRACE_LACK").is_some()
            && let Some(lack) = self.lacking_volume()
        {
            eprintln!(
                "import: {name}: the stored bodies' material the replay lacks: {lack:.3} mm3"
            );
        }
        // (And the replay's bodies after it, measured: where a cut leaves
        // material the stored bodies have not, the lack above stays nil;
        // mitcad#5499.)
        if class == Class::Geometry && std::env::var_os("MITCAD_IMPORT_TRACE_LACK").is_some() {
            eprintln!(
                "import: {name}: the replay's bodies measure {:?}",
                self.current_sigs()
            );
        }
        // How far the replay's bodies lie from the item's history state
        // after it, both ways, with the farthest points: the first item
        // whose result departs from its state where the final bodies
        // differ, when no item's geometric check flags a face there
        // (`MITCAD_IMPORT_TRACE_DEVIATION`, mitcad#4868).
        if class == Class::Geometry && std::env::var_os("MITCAD_IMPORT_TRACE_DEVIATION").is_some() {
            self.trace_state_deviation(&name, index);
        }
    }

    /// Traces the replay's bodies now against the history state the item
    /// `index` made ([`Self::replay_item`]): each side's largest distance
    /// from the other and where.
    fn trace_state_deviation(&mut self, name: &str, index: i64) {
        let Some(state) = self.oracle.state_of_item(index) else {
            eprintln!("import: {name}: against its history state: none");
            return;
        };
        let kernel = self.doc.kernel();
        let stored: Vec<K::Shape> = match self.oracle.state(kernel, state) {
            Ok(bodies) => bodies.iter().map(|(b, _)| b.shape.clone()).collect(),
            Err(e) => {
                eprintln!("import: {name}: against its history state {state}: not built: {e}");
                return;
            }
        };
        let current: Vec<&K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape)
            .collect();
        let stored: Vec<&K::Shape> = stored.iter().collect();
        // The points only, no boolean differences, and some seconds at
        // most: the trace runs in the designs test beside the item's own
        // work (a row's `deviation trace: yes`).
        let options = mitcad_model::analysis::CompareOptions {
            samples: 1000,
            seconds: Some(10.0),
            booleans_above: f64::INFINITY,
            ..Default::default()
        };
        match kernel.compare_shapes(&current, &stored, &options) {
            Ok(c) => {
                // The first item off its state also names the faces only
                // one side has there, before its line (mitcad#5353).
                let tolerance = refs::geometric_tolerance();
                if !self.departure_traced && departure::departs(&c, tolerance) {
                    self.departure_traced = true;
                    departure::trace_departing_faces(
                        kernel, name, state, &current, &stored, &c, tolerance,
                    );
                }
                // Each item after which the replay has more faces than its
                // state, by another number than after the item before,
                // names the faces only one side has too (mitcad#5658): an
                // item within the tolerance that leaves a face in pieces
                // the file keeps whole, or a face the file has not.
                let counts = departure::FaceCounts {
                    state,
                    replay: departure::face_total(kernel, &current),
                    stored: departure::face_total(kernel, &stored),
                    before: self.face_surplus,
                };
                let surplus = counts.replay as i64 - counts.stored as i64;
                if self.surplus_traced < departure::SURPLUS_ITEMS
                    && departure::surplus_changes(self.face_surplus, surplus)
                {
                    self.surplus_traced += 1;
                    departure::trace_extra_faces(
                        kernel, name, &current, &stored, &c, tolerance, counts,
                    );
                }
                self.face_surplus = surplus;
                eprintln!(
                    "import: {name}: against its history state {state}: the replay's samples \
                     {:.4} mm off at most (at {:?}), the state's {:.4} mm (at {:?}); volumes \
                     {:.3} / {:.3}",
                    c.a_to_b.max, c.a_to_b.at, c.b_to_a.max, c.b_to_a.at, c.volume_a, c.volume_b
                )
            }
            Err(e) => {
                eprintln!("import: {name}: against its history state {state}: not compared: {e}")
            }
        }
    }

    /// The volume (mm³) of the stored final bodies' material that the
    /// replay's bodies do not hold now.
    fn lacking_volume(&mut self) -> Option<f64> {
        let finals: Vec<K::Shape> = self
            .oracle
            .final_bodies()
            .ok()?
            .into_iter()
            .map(|b| b.shape)
            .collect();
        let kernel = self.doc.kernel();
        let current: Vec<&K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape)
            .collect();
        let mut lack = 0.0;
        for f in &finals {
            let mut pieces = vec![f.clone()];
            for c in &current {
                if pieces.is_empty() {
                    break;
                }
                let refs: Vec<&K::Shape> = pieces.iter().collect();
                let out = kernel
                    .boolean(mitcad_model::BooleanOp::Cut, &refs, c)
                    .ok()?;
                // An untouched target has no piece: it stays as it is.
                let mut next: Vec<K::Shape> = pieces
                    .iter()
                    .zip(&out.touched)
                    .filter(|(_, t)| !**t)
                    .map(|(s, _)| s.clone())
                    .collect();
                next.extend(out.pieces.into_iter().map(|p| p.shape));
                pieces = next;
            }
            for p in &pieces {
                lack += kernel.mass_properties(p).ok()?.volume;
            }
        }
        Some(lack)
    }

    pub fn note(&mut self, at: usize, outcome: Outcome, note: impl Into<String>) {
        let item = &mut self.report.items[at];
        item.outcome = outcome;
        if matches!(outcome, Outcome::Fallback | Outcome::Skipped) {
            item.input_provenance = None;
        }
        let note = note.into();
        if !note.is_empty() {
            item.note = Some(note);
        }
    }

    /// Adds a feature from its JSON definition; Ok with its uid when it
    /// evaluated, Err with the reason (the feature is then removed again).
    pub(crate) fn add(&mut self, def: &Value, name: Option<&str>) -> Result<FeatureUid, String> {
        let options = self.options;
        let adding = Adding {
            component: self.component,
            monitor: self.try_monitor(),
            progress: options.progress.as_deref(),
            memory: true,
            keep_failed: false,
        };
        let added = add(self.doc, def, name, &adding);
        if let Ok(uid) = &added {
            self.made_in_trial(*uid, def, name, None);
        }
        added
    }

    /// Adds a feature from its JSON definition to `target` (see
    /// [`Importer::add`]): a joint names geometry of other components than
    /// its own.
    pub fn add_in(
        &mut self,
        def: &Value,
        name: Option<&str>,
        target: ComponentUid,
    ) -> Result<FeatureUid, String> {
        let options = self.options;
        let adding = Adding {
            component: self.component,
            monitor: self.try_monitor(),
            progress: options.progress.as_deref(),
            memory: true,
            keep_failed: false,
        };
        let added = add_in(self.doc, def, name, target, &adding);
        if let Ok(uid) = &added {
            self.made_in_trial(*uid, def, name, Some(target));
        }
        added
    }

    /// The component a definition goes into ([`def_component`]).
    fn def_component(&self, def: &Value) -> ComponentUid {
        def_component(self.doc, def, self.component)
    }

    /// Adds a candidate's features (all or none). A string `"$k"` in a
    /// definition stands for the feature made from definition k before it
    /// (a sketch made for the item); such sketches keep their default
    /// names.
    pub(crate) fn add_all(
        &mut self,
        candidate: &Candidate,
        name: Option<&str>,
    ) -> Result<Vec<FeatureUid>, String> {
        let options = self.options;
        let adding = Adding {
            component: self.component,
            monitor: self.try_monitor(),
            progress: options.progress.as_deref(),
            memory: true,
            keep_failed: false,
        };
        add_all(self.doc, candidate, name, &adding)
    }

    /// What cancels a modelling item's definition while it is tried: a
    /// stop request, the watchdog giving the try up
    /// ([`Progress::abandon`]), the process running low on memory
    /// ([`Progress::low_memory`], mitcad#80).
    fn try_parents(&self) -> Vec<Arc<RecomputeMonitor>> {
        let mut parents = Vec::new();
        if let Some(m) = self.options.stop.as_ref().filter(|m| !m.is_cancelled()) {
            parents.push(Arc::clone(m));
        }
        if let Some(p) = &self.options.progress {
            parents.push(p.abandoned_monitor());
            parents.extend(p.memory_monitor());
        }
        parents
    }

    /// What stops the trace's cuts of the final bodies besides their time
    /// (`refs::TraceCuts`, mitcad#4793): those of [`Importer::try_parents`]
    /// and the memory share at which the definitions evaluated ahead are
    /// cut short, each with the words a cut it stops gives (mitcad#5394).
    fn trace_cut_stops(&self) -> Vec<refs::CutStop> {
        let mut stops = Vec::new();
        if let Some(m) = self.options.stop.as_ref().filter(|m| !m.is_cancelled()) {
            stops.push(refs::CutStop::new(Arc::clone(m), || {
                "the import was stopped".to_owned()
            }));
        }
        if let Some(p) = &self.options.progress {
            stops.push(refs::CutStop::new(p.abandoned_monitor(), || {
                "the watchdog gave the import up".to_owned()
            }));
            if let Some(m) = p.memory_monitor() {
                let progress = Arc::clone(p);
                stops.push(refs::CutStop::new(m, move || {
                    format!(
                        "the import ran low on memory ({} when last measured)",
                        progress.memory()
                    )
                }));
            }
            if let Some(m) = p.ahead_monitor() {
                let progress = Arc::clone(p);
                stops.push(refs::CutStop::new(m, move || {
                    format!(
                        "the memory in use reached {:.0} % of the import's limit, where the work done ahead stops too ({} when last measured)",
                        mitcad_import_base::progress::AHEAD_STOP * 100.0,
                        progress.memory()
                    )
                }));
            }
        }
        stops
    }

    /// The monitor the document evaluates under while a modelling item's
    /// definitions are tried ([`Importer::interruptible`]); None otherwise
    /// (the document's own).
    fn try_monitor(&self) -> Option<Arc<RecomputeMonitor>> {
        if !self.trying {
            return None;
        }
        let parents = self.try_parents();
        if parents.is_empty() && self.deadline.is_none() {
            return None;
        }
        Some(Arc::new(RecomputeMonitor::within(parents, self.deadline)))
    }

    /// Runs `f` on the document with a monitor while a modelling item's
    /// definitions are tried, so that the evaluation stops (P7e: inside
    /// the kernel's long operations too) on a stop request, when the
    /// watchdog gives the try up ([`Progress::abandon`]), when the process
    /// runs low on memory ([`Progress::low_memory`], mitcad#80), or when the
    /// item's time is over ([`Importer::deadline`], mitcad#69): the
    /// command then fails and changes nothing. Undo never runs so: a
    /// cancelled monitor would refuse it.
    fn interruptible<T>(&mut self, f: impl FnOnce(&mut Document<K>) -> T) -> T {
        interruptible(self.doc, self.try_monitor().as_ref(), f)
    }

    /// Runs `f` with the item's time ([`Importer::deadline`]) set to
    /// `budget` seconds from now, for a part of an item that has a time of
    /// its own.
    fn within<T>(&mut self, budget: f64, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.deadline.replace(now() + seconds(budget));
        let result = f(self);
        self.deadline = outer;
        result
    }

    /// Whether the item's time is over ([`Importer::deadline`]).
    fn past_deadline(&self) -> bool {
        self.deadline.is_some_and(|d| now() >= d)
    }

    /// Adds a candidate of the modelling item `index` (see
    /// [`Importer::add_all`]): none once the import was stopped, and a stop
    /// while it is evaluated fails it ([`Options::stop`]).
    fn try_candidate(
        &mut self,
        index: i64,
        candidate: &Candidate,
        name: Option<&str>,
    ) -> Result<Vec<FeatureUid>, String> {
        self.try_candidate_for(index, candidate, name, None)
    }

    /// [`Importer::try_candidate`] for at most `share` seconds of the
    /// item's time ([`Turns`]): cut short then, it fails with [`GAVE_WAY`].
    fn try_candidate_for(
        &mut self,
        index: i64,
        candidate: &Candidate,
        name: Option<&str>,
        share: Option<f64>,
    ) -> Result<Vec<FeatureUid>, String> {
        if self.abandoned() || self.stopped(index) {
            return Err(STOPPED.to_owned());
        }
        if self.memory_low() {
            return Err(LOW_MEMORY.to_owned());
        }
        let lows = self.memory_lows();
        self.trying = true;
        let clock = now();
        let wall = std::time::Instant::now();
        // A candidate given fewer seconds than its item has left: its own
        // (a sizing offset's), or its share.
        let item_deadline = self.deadline;
        let own = candidate_seconds(candidate, self.options).map(|s| clock + seconds(s));
        let shared = share.map(|s| clock + seconds(s));
        self.deadline = [item_deadline, own, shared].into_iter().flatten().min();
        trace!(
            "{}: evaluating {}",
            name.unwrap_or("?"),
            serde_json::Value::Array(candidate.defs.clone())
        );
        let recording = dressups::recording();
        let added = self.add_all(candidate, name);
        dressups::evaluated(recording.map(|r| r.take()).unwrap_or_default());
        self.deadline = item_deadline;
        self.trying = false;
        let spent = since(clock);
        EVALUATING.with(|e| e.set(e.get() + spent));
        trace!(
            "{}: evaluated in {}",
            name.unwrap_or("?"),
            paced(since(clock), wall.elapsed())
        );
        let past = |d: Option<std::time::Instant>| d.is_some_and(|d| now() >= d);
        match added {
            Err(_) if self.abandoned() || self.stopped(index) => Err(STOPPED.to_owned()),
            // Cut short (or failed) as the memory ran low: also when it has
            // recovered since, as the definition's own memory was freed.
            Err(_) if self.memory_low() || self.memory_lows() != lows => Err(LOW_MEMORY.to_owned()),
            Err(e) if e == mitcad_model::Cancelled::MESSAGE && self.past_deadline() => {
                Err(OUT_OF_TIME.to_owned())
            }
            Err(e) if e == mitcad_model::Cancelled::MESSAGE && past(own) => {
                Err(CANDIDATE_OUT_OF_TIME.to_owned())
            }
            Err(e) if e == mitcad_model::Cancelled::MESSAGE && past(shared) => {
                Err(GAVE_WAY.to_owned())
            }
            added => added,
        }
    }

    /// Whether a stop was asked for (or an earlier try stopped).
    fn stop_requested(&self) -> bool {
        self.options.stop_at.is_some()
            || self.options.stop.as_ref().is_some_and(|m| m.is_cancelled())
    }

    /// Whether the modelling item `index` is not replayed because the
    /// import was stopped: once a stop is asked for, the first item asked
    /// about is where it stopped, and the items after it are not replayed
    /// either (in a try run again, the items from [`Options::stop_at`]).
    fn stopped(&self, index: i64) -> bool {
        // (A part of an item in another component is at its item's point
        // of the timeline, mitcad#169.)
        let index = self.captures.timeline_at(index);
        let stopped = match self.options.stop_at {
            Some(at) => index >= at,
            None => self.stop_requested(),
        };
        if stopped && self.stopped_at.get().is_none() {
            self.stopped_at.set(Some(index));
            if let Some(p) = &self.options.progress {
                p.stopped.store(index, Ordering::Relaxed);
            }
        }
        stopped
    }

    /// Whether the import was asked not to replay the item `index`
    /// ([`Options::replay_only`]).
    fn left_out(&self, index: i64) -> bool {
        // (A part of an item in another component goes with its item.)
        let index = self.captures.timeline_at(index);
        self.options
            .replay_only
            .as_ref()
            .is_some_and(|ranges| !ranges.iter().any(|&(a, b)| (a..=b).contains(&index)))
    }

    /// Before an item that is replayed: the file's bodies after the items
    /// left out that wait before it ([`Options::replay_only`]), as one base
    /// feature, so that the item, a sketch on their faces too, starts from
    /// the file's state before it.
    fn bring_left_out(&mut self) {
        if self.at_final || !self.oracle.enabled || self.options.preserve_history {
            return;
        }
        let waiting: Vec<i64> = self
            .pending
            .iter()
            .map(|p| self.report.items[p.report].index)
            .collect();
        if !waiting.last().is_some_and(|&i| self.left_out(i)) {
            return;
        }
        let state = waiting
            .iter()
            .rev()
            .find_map(|&i| self.oracle.item_state(i));
        let Some(state) = state else {
            return;
        };
        let depth = self.doc.undo_depth();
        match self.fallback_to(state, None) {
            Ok(base) => self.commit(Before::State(state), Some(state), base),
            Err(e) => {
                trace!("the state of the items left out did not come in: {e}");
                self.undo_to(depth);
            }
        }
    }

    /// The report's warning when only some items were asked for.
    fn report_left_out(&mut self) {
        if self.options.replay_only.is_some() {
            self.report.warnings.push(
                "only the timeline items asked for were replayed: the other modeling items took \
                 the file's bodies without being replayed"
                    .to_owned(),
            );
        }
    }

    /// The report's stop and its warning, when the import was stopped.
    fn report_stop(&mut self) {
        if !self.stop_requested() {
            return;
        }
        let item = self.stopped_at.get();
        let name = item
            .and_then(|i| self.report.items.iter().find(|r| r.index == i))
            .map(|r| r.name.clone());
        self.report.warnings.push(match &name {
            Some(name) => format!(
                "the import was stopped at {name}: it and the modeling items after it took \
                 the file's bodies without being replayed, and the final bodies were compared by \
                 volume only"
            ),
            None => "the import was stopped after its last item: the final bodies were compared \
                     by volume only"
                .to_owned(),
        });
        self.report.stopped = Some(StopReport { item, name });
    }

    /// The report's warning when the process ran low on memory (mitcad#80).
    fn report_low_memory(&mut self) {
        let Some((memory, at)) = self
            .options
            .progress
            .as_ref()
            .and_then(|p| p.first_low_memory())
        else {
            return;
        };
        let item = (at >= 0).then_some(at);
        let name = item
            .and_then(|i| self.report.items.iter().find(|r| r.index == i))
            .map(|r| r.name.clone());
        let given_up = self
            .report
            .items
            .iter()
            .filter(|i| i.note.as_deref().is_some_and(|n| n.contains(LOW_MEMORY)))
            // (Not the sketches, planes and joints left out with them,
            // mitcad#6475.)
            .filter(|i| classify(Some(&i.object_type)) == Class::Geometry)
            .count();
        let place = match (&name, at) {
            (Some(name), _) => format!("at {name}"),
            (None, Progress::STARTING) => "before its first item".to_owned(),
            (None, _) => "after its last item".to_owned(),
        };
        let mut warning = format!(
            "the import ran low on memory {place} ({memory}): definitions were cut short or not \
             tried and {given_up} modeling items took the file's bodies"
        );
        if let Some(from) = &self.low_from {
            warning.push_str(&format!(
                "; the memory stayed low, so the timeline was not replayed from {from} on: the \
                 sketches, planes and joints there are left out"
            ));
        }
        if self.memory_low() {
            warning.push_str("; the final bodies were compared by volume only");
        }
        self.report.warnings.push(warning);
        self.report.low_memory = Some(LowMemoryReport {
            item,
            name,
            memory,
            items: given_up,
        });
    }
    /// Takes back commands down to an undo depth.
    pub fn undo_to(&mut self, depth: usize) {
        self.doc.take_back_to(depth);
        self.undo_deviated(self.doc.undo_depth());
    }

    /// The model parameters the item made become the feature's own.
    fn adopt(&mut self, index: i64, uid: FeatureUid) {
        let names = self.params.owned_by(index).to_vec();
        if !names.is_empty() {
            let _ = self.doc.adopt_parameters(uid, &names);
        }
    }

    /// Signatures of the solids at the marker.
    fn current_sigs(&self) -> Vec<Sig> {
        self.current_bodies()
            .into_iter()
            .map(|(_, sig)| sig)
            .collect()
    }

    /// The solids at the marker with their signatures; a body that carries
    /// an accepted deviation measures as the file's body it stands for
    /// ([`deviations::Offset`], mitcad#379).
    fn current_bodies(&self) -> Vec<(BodyUid, Sig)> {
        // (Timed, mitcad#2930: a body's volume integral over many faces
        // takes seconds, mitcad#4970.)
        timed_step("the bodies measured", || {
            let mut bodies = bodies_of(self.doc);
            self.corrected(&mut bodies);
            bodies
        })
    }

    /// Traces the face counts of a result (`current`) that matched its
    /// state (`target`, state `state`) where they differ from the state's
    /// (`MITCAD_IMPORT_TRACE`; mitcad#4125, mitcad#4363: a body whose final
    /// face count is not the file's although every item matched on the
    /// way): the first item whose result has other counts, with the faces
    /// of each body of a count the state lacks and of the state's body
    /// nearest it, by surface and area.
    fn trace_face_counts(&mut self, name: &str, current: &[Sig], target: &[Sig], state: usize) {
        if !tracing() {
            return;
        }
        let counts = |sigs: &[Sig]| {
            let mut faces: Vec<usize> = sigs.iter().map(|s| s.faces).collect();
            faces.sort_unstable();
            faces
        };
        let (ours, theirs) = (counts(current), counts(target));
        // The measures where they are not the state's exactly (mitcad#4545:
        // a rounding whose volume is 5e-6 off, its faces on the file's
        // within the tolerance).
        if let Some((d, _)) = history::bodies_distance(target, current)
            && d > 1e-9
        {
            let precise = |sigs: &[Sig]| -> Vec<String> {
                sigs.iter()
                    .map(|s| {
                        format!(
                            "{:.4} mm³ {:.4} mm² at {:.5}, {:.5}, {:.5}",
                            s.volume, s.area, s.center[0], s.center[1], s.center[2]
                        )
                    })
                    .collect()
            };
            trace!(
                "{name}: measures {:?} against its state's {:?}",
                precise(current),
                precise(target)
            );
        }
        if ours == theirs {
            return;
        }
        trace!("{name}: face counts {ours:?} against its state's {theirs:?}");
        let kernel = self.doc.kernel();
        let listed = |shape: &K::Shape| -> String {
            let Ok(mut faces) = kernel.faces(shape) else {
                return "-".to_owned();
            };
            faces.sort_by(|a, b| a.surface.cmp(&b.surface).then(a.area.total_cmp(&b.area)));
            faces
                .iter()
                .map(|f| format!("{} {:.3}", f.surface, f.area))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let replay: Vec<(K::Shape, Sig)> = crate::body_scope::bodies(self.doc)
            .iter()
            .filter_map(|b| Some((b.shape.clone(), Sig::of(kernel, b.shape)?)))
            .collect();
        let Ok(stored) = self.oracle.state(kernel, state).map(<[_]>::to_vec) else {
            return;
        };
        for (shape, sig) in &replay {
            if theirs.contains(&sig.faces) {
                continue;
            }
            let Some((body, _)) = stored
                .iter()
                .min_by(|(_, a), (_, b)| sig.distance(a).total_cmp(&sig.distance(b)))
            else {
                continue;
            };
            trace!("{name}:   faces of the replay's body: {}", listed(shape));
            trace!(
                "{name}:   faces of the state's body: {}",
                listed(&body.shape)
            );
        }
    }

    /// The sketches a modelling item can use (those it names, else the last
    /// one before it) in the item's component: one imported into another
    /// component is imported again into this one (a new-component feature
    /// of the file's uses its parent's sketch; its bodies, and so the copy,
    /// are in the new component's coordinates, which are the parent's when
    /// it is made). Only for items whose component the dump or the history
    /// gives. Returns the sketches to put back after the item.
    fn sketches_into_component(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
    ) -> Vec<(i64, SketchInfo)> {
        if !self.components.is_known(index) {
            return Vec::new();
        }
        let mut wanted = Vec::new();
        if let Ok(value) = serde_json::to_value(item) {
            components::references(&value, &mut wanted);
        }
        // The sketches replayed before it: those of earlier items, and a
        // loose sketch given right before it with a larger index
        // (mitcad#2493).
        wanted.retain(|i| {
            (*i < index || self.captures.is_loose_sketch(*i)) && self.sketches.contains_key(i)
        });
        if wanted.is_empty()
            && let Some(last) = self.sketches.keys().filter(|k| **k < index).max()
        {
            wanted.push(*last);
        }
        wanted.sort_unstable();
        wanted.dedup();
        let mut originals = Vec::new();
        for i in wanted {
            let info = self.sketches[&i].clone();
            if self.doc.feature(info.uid).map(|f| f.component) == Some(self.component) {
                continue;
            }
            // Moved by the placements at this item (mitcad#86): a copy made
            // for an item before a captured position does not do after it.
            let moved = self.doc.feature(info.uid).and_then(|f| {
                let from = self.original_placement_at(f.component, index)?;
                Some(inverse(&self.original_placement_at(self.component, index)?).after(&from))
            });
            let Some(moved) = moved else {
                trace!(
                    "sketch {i} not imported again into {}: where its component or this one is placed is not known",
                    self.component
                );
                continue;
            };
            let made = self
                .sketch_copies
                .get(&(i, self.component))
                .filter(|(t, _)| same_placement(t, &moved))
                .map(|(_, copy)| copy.clone());
            let copy = made.or_else(|| self.copy_sketch(i, &info, &moved));
            if copy.is_none() {
                trace!("sketch {i} not imported again into {}", self.component);
            }
            if let Some(copy) = copy {
                self.report.items[at].features.push(copy.uid.to_string());
                self.sketches.insert(i, copy);
                originals.push((i, info));
            }
        }
        originals
    }

    /// Imports sketch `i` again into the current component, moved from the
    /// coordinates of its own component into this one's by `moved` (the
    /// file's assembly context: a feature of one component may use
    /// another's sketch); None when it does not import or lands elsewhere.
    fn copy_sketch(
        &mut self,
        i: i64,
        original: &SketchInfo,
        moved: &Transform,
    ) -> Option<SketchInfo> {
        let dump = self.dump;
        let item = dump
            .timeline_items()
            .iter()
            .enumerate()
            .find(|(p, it)| it.index.unwrap_or(*p as i64) == i)?
            .1;
        let depth = self.doc.undo_depth();
        let result = self.import_sketch(i, item, Some(moved));
        let copy = self.sketches.insert(i, original.clone());
        match (result, copy) {
            (Ok(_), Some(copy))
                if self.doc.feature(copy.uid).map(|f| f.component) == Some(self.component) =>
            {
                trace!(
                    "sketch {i} imported again into {}, moved by {:?}",
                    self.component, moved.translation
                );
                self.sketch_copies
                    .insert((i, self.component), (*moved, copy.clone()));
                Some(copy)
            }
            (result, copy) => {
                match (&result, &copy) {
                    (Err(e), _) => trace!("sketch {i}: imported again, it failed: {e}"),
                    (Ok(_), Some(c)) => trace!(
                        "sketch {i}: imported again into {:?}, not into {}",
                        self.doc.feature(c.uid).map(|f| f.component),
                        self.component
                    ),
                    _ => {}
                }
                self.undo_to(depth);
                None
            }
        }
    }

    /// Where a component is placed in the design at the item `index` of
    /// the timeline, when it is placed once (the root: as it is): captured
    /// occurrences where the file has them there, not where they start
    /// (`captures.rs`, mitcad#86).
    pub(crate) fn placement_at(&self, component: ComponentUid, index: i64) -> Option<Transform> {
        components::placement(self.doc.assembly(), component, |o| {
            self.captures
                .placement_at(o.uid, index)
                .unwrap_or(o.transform)
        })
    }

    /// [`Importer::placement_at`]; a component placed several times (an
    /// occurrence pattern) at its first occurrence.
    pub(crate) fn original_placement_at(
        &self,
        component: ComponentUid,
        index: i64,
    ) -> Option<Transform> {
        components::original_placement(self.doc.assembly(), component, |o| {
            self.captures
                .placement_at(o.uid, index)
                .unwrap_or(o.transform)
        })
    }

    fn sketch_item(&mut self, at: usize, index: i64, item: &TimelineItem) {
        match self.import_sketch(index, item, None) {
            Ok((uid, outcome, note)) => {
                self.report.items[at].features.push(uid.to_string());
                self.note(at, outcome, note);
            }
            Err(reason) => self.note(at, Outcome::Skipped, reason),
        }
    }

    fn datum_item(&mut self, at: usize, index: i64, item: &TimelineItem) {
        match self.translate_datum(item) {
            Ok(candidates) => {
                trace!(
                    "{}: {} datum definitions to try",
                    item_name(item),
                    candidates.len()
                );
                let mut last = String::new();
                // A plane of any definition but a fixed one (tried in
                // several ways; mitcad#178: also from the inputs the
                // stream decoder reads) lies where the dump has it.
                let place = match &item.detail {
                    Some(Detail::ConstructionPlane(d)) => d
                        .geometry
                        .as_ref()
                        .and_then(|g| Some((geom::mm3(g.origin?), geom::unit(g.normal?)?))),
                    _ => None,
                };
                // A point lies where the dump has it, an axis on its line
                // in its direction (mitcad#186).
                let spot = match &item.detail {
                    Some(Detail::ConstructionPoint(d)) => d.geometry.map(geom::mm3),
                    _ => None,
                };
                let line = match &item.detail {
                    Some(Detail::ConstructionAxis(d)) => d
                        .geometry
                        .as_ref()
                        .and_then(|g| Some((geom::mm3(g.origin?), geom::unit(g.direction?)?))),
                    _ => None,
                };
                // Faces of other components' bodies: where the design places
                // them (mitcad#196); a component placed more than once, in
                // each of its placements, the one where the plane lies where
                // the file has it kept below (mitcad#3988).
                let mut placed = Vec::new();
                for c in candidates {
                    let options: Vec<Vec<serde_json::Map<String, Value>>> = c
                        .defs
                        .iter()
                        .map(|def| {
                            if def["type"] == "construction_plane" {
                                self.plane_link_options(self.component, def)
                            } else {
                                Vec::new()
                            }
                        })
                        .collect();
                    let n = options.iter().map(Vec::len).max().unwrap_or(0).max(1);
                    for k in 0..n {
                        let mut c = c.clone();
                        for (def, links) in c.defs.iter_mut().zip(&options) {
                            if let Some(links) = links.get(k).or(links.first()) {
                                def["links"] = Value::Object(links.clone());
                            }
                        }
                        placed.push(c);
                    }
                }
                for c in placed {
                    let depth = self.doc.undo_depth();
                    match self.add_all(&c, item.name()) {
                        Ok(uids)
                            if line.is_some_and(|(o, v)| {
                                c.defs[0]["definition"]["type"].as_str() != Some("fixed")
                                    && uids.last().and_then(|u| self.doc.datum(*u)).is_some_and(
                                        |d| match d {
                                            mitcad_model::datum::Datum::Axis(a) => {
                                                let off = geom::sub(o, a.origin);
                                                let along = geom::dot(off, a.direction);
                                                geom::dot(a.direction, v) < 1.0 - 1e-6
                                                    || geom::norm(geom::sub(
                                                        off,
                                                        geom::scale(a.direction, along),
                                                    )) > 1e-3
                                            }
                                            _ => false,
                                        },
                                    )
                            }) =>
                        {
                            self.undo_to(depth);
                            last = "it does not lie where the file has it".to_owned();
                        }
                        Ok(uids)
                            if spot.is_some_and(|at| {
                                c.defs[0]["definition"]["type"].as_str() != Some("fixed")
                                    && uids.last().and_then(|u| self.doc.datum(*u)).is_some_and(
                                        |d| match d {
                                            mitcad_model::datum::Datum::Point(p) => {
                                                geom::distance(p.point, at) > 1e-3
                                            }
                                            _ => false,
                                        },
                                    )
                            }) =>
                        {
                            self.undo_to(depth);
                            last = "it does not lie where the file has it".to_owned();
                        }
                        Ok(uids)
                            if place.is_some_and(|(o, n)| {
                                c.defs[0]["definition"]["type"].as_str() != Some("fixed")
                                    && uids.last().and_then(|u| self.doc.datum(*u)).is_some_and(
                                        |d| match d {
                                            mitcad_model::datum::Datum::Plane(p) => {
                                                geom::norm(geom::cross(p.normal(), n)) > 1e-6
                                                    || p.distance_to(o).abs() > 1e-3
                                            }
                                            _ => false,
                                        },
                                    )
                            }) =>
                        {
                            if tracing()
                                && let Some(mitcad_model::datum::Datum::Plane(p)) =
                                    uids.last().and_then(|u| self.doc.datum(*u))
                            {
                                trace!(
                                    "{}: plane at {:?} normal {:?}, the file's at {:?} normal {:?}",
                                    item_name(item),
                                    p.frame().origin,
                                    p.normal(),
                                    place.map(|(o, _)| o),
                                    place.map(|(_, n)| n)
                                );
                                // Where the occurrences are for it (faces of
                                // other components move by them).
                                if c.defs[0].get("links").is_some() {
                                    let moved: Vec<String> = self
                                        .doc
                                        .assembly()
                                        .occurrences
                                        .iter()
                                        .filter_map(|o| {
                                            let t = self.doc.placement(o.uid)?;
                                            Some(format!("{} at {:?}", o.uid, t.translation))
                                        })
                                        .collect();
                                    trace!(
                                        "{}: the occurrences at its point: {}",
                                        item_name(item),
                                        moved.join(", ")
                                    );
                                    // (In its component: where the link's target leads.)
                                    if let Some(f) = uids.last().and_then(|u| self.doc.feature(*u))
                                    {
                                        trace!("{}: made in {}", item_name(item), f.component);
                                    }
                                }
                            }
                            self.undo_to(depth);
                            trace!(
                                "{}: {} does not lie where the file has it",
                                item_name(item),
                                summary(&c)
                            );
                            last = "it does not lie where the file has it".to_owned();
                        }
                        Ok(uids) => {
                            self.accepted(at, index, &uids, &c, None);
                            if c.note.as_deref().is_some_and(|n| n.starts_with("a fixed")) {
                                self.report.items[at].outcome = Outcome::Partial;
                            }
                            return;
                        }
                        Err(e) => {
                            trace!("{}: {} failed: {e}", item_name(item), summary(&c));
                            last = e;
                        }
                    }
                }
                self.note(at, Outcome::Skipped, last);
            }
            Err(reason) => self.note(at, Outcome::Skipped, reason),
        }
    }

    /// A modelling feature: its candidates, checked against the history
    /// when there is one.
    fn geometry_item(&mut self, at: usize, index: i64, item: &TimelineItem) {
        if self.at_final {
            // The stored design is the base body: the item continues on it
            // when it leaves it as the file stored it.
            if let Some(reason) = self.halted(index) {
                self.note(
                    at,
                    Outcome::Skipped,
                    format!("{reason}; the stored bodies stand in for it"),
                );
            } else if !self.on_base(at, index, item, false) {
                self.note(
                    at,
                    Outcome::Skipped,
                    "after the fallback to the stored bodies (no history to continue from)",
                );
            }
            return;
        }
        // A cut pasted into its own component whose bodies cut the file's
        // design no longer holds (mitcad#3318): they leave the history's
        // states from the item's on, before it is translated.
        if item.object_type() == Some("CopyPasteBodies") && self.halted(index).is_none() {
            self.retire_cut_source(index, item);
            // Bodies cut from another design (mitcad#4045): the history's
            // copy of each body cut leaves the states from the item's on.
            self.retire_cut_from_elsewhere(index, item);
        }
        // A cut and paste into another component moves bodies and the
        // features that made them: no state of the history checks it.
        if item.object_type() == Some("CopyPasteBodies")
            && self.halted(index).is_none()
            && self.cut_paste_item(at, index, item)
        {
            return;
        }
        // A component mirror (mitcad#3002): the file keeps no state of its
        // own for it; its new component's bodies are checked with the
        // final bodies.
        if item.object_type() == Some("MirrorComponent")
            && self.halted(index).is_none()
            && self.mirror_component(at, index, item)
        {
            return;
        }
        self.past_states = self.oracle.enabled && self.past_the_states(index);
        if self.oracle.enabled && !self.past_states {
            if item.object_type() == Some("ComponentFromBodies")
                && self.component_from_bodies(at, index, item)
            {
                return;
            }
            if item.object_type() == Some("RemoveFeature") && self.remove_body_item(at, index, item)
            {
                return;
            }
            self.retire_consumed_tools(index, item);
            self.verified(at, index, item);
            return;
        }
        if self.options.hung_items.contains(&index) {
            self.failed(at, HUNG.to_owned());
            return;
        }
        if let Some(reason) = self.halted(index) {
            self.failed(at, reason.to_owned());
            return;
        }
        match self.translate(index, item) {
            Ok(c) if c.is_empty() => self.failed(at, "nothing to try".to_owned()),
            Ok(mut c) => {
                c.truncate(self.options.max_candidates);
                self.unverified(at, index, item, &c);
            }
            Err(reason) => self.failed_unless_made(at, item, reason),
        }
    }

    /// Whether the modelling item `index` comes after the history's last
    /// state with nothing to check it against ([`Options::states_may_end`]):
    /// the replay is at that state, nothing is pending, and neither it nor
    /// a later item has a state of its own.
    fn past_the_states(&mut self, index: i64) -> bool {
        let count = self.oracle.count();
        let past = self.options.states_may_end
            && self.pending.is_empty()
            && count > 0
            && self.oracle.cursor == Some(count - 1)
            && self.oracle.item_state(index).is_none()
            && self.next_named_state(index).is_none();
        if past {
            trace!("item {index}: after the history's last state, replayed without one");
        }
        past
    }

    /// Whether a history state from `from` on, before `limit`, is there for
    /// a candidate's result to match: the states [`history::Oracle`]'s
    /// `find_within` and `find_superset` look at (none from the end on).
    fn state_in_reach(&self, from: usize, limit: Option<usize>) -> bool {
        let end = self
            .oracle
            .count()
            .min(from.saturating_add(self.oracle.window))
            .min(limit.unwrap_or(usize::MAX));
        from < end
    }

    /// Why no (more) definitions are tried for the modelling item `index`
    /// whatever its state: the import was stopped, was not asked for it, or
    /// ran low on memory.
    fn halted(&self, index: i64) -> Option<&'static str> {
        if self.stopped(index) {
            Some(STOPPED)
        } else if self.left_out(index) {
            Some(LEFT_OUT)
        } else if self.memory_low() {
            Some(LOW_MEMORY)
        } else {
            None
        }
    }

    pub(crate) fn unverified(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        candidates: &[Candidate],
    ) {
        let mut last = "only guesses, which need the file's history to check".to_owned();
        let mut apart = None;
        for (k, c) in candidates.iter().filter(|c| !c.guess).enumerate() {
            match self.try_candidate(index, c, item.name()) {
                Ok(uids) => {
                    self.accepted(at, index, &uids, c, None);
                    return;
                }
                Err(e) => {
                    trace!("{}: {} failed: {e}", item_name(item), summary(c));
                    if k == 0 && e.contains(TOUCHES_NO_BODY) {
                        apart = body_of_its_own(item, c);
                    }
                    let halt = halts(&e);
                    last = e;
                    if halt {
                        apart = None;
                        break;
                    }
                }
            }
        }
        // The definition as read joins nothing: the body of its own the
        // file makes then.
        if let Some(c) = apart {
            match self.try_candidate(index, &c, item.name()) {
                Ok(uids) => {
                    self.accepted(at, index, &uids, &c, None);
                    return;
                }
                Err(e) => {
                    trace!("{}: {} failed: {e}", item_name(item), summary(&c));
                    last = e;
                }
            }
        }
        self.failed_unless_made(at, item, last);
    }

    /// [`Importer::failed`], but a fillet or chamfer whose edges the replay
    /// lacks because an earlier rounding already made it (mitcad#2930: a
    /// rounding carried through a chamfer's mitre, port 3686, leaves the
    /// cone the file's later chamfer of the rounding's end makes) is
    /// skipped, the replay going on.
    fn failed_unless_made(&mut self, at: usize, item: &TimelineItem, reason: String) {
        if reason.contains("missing_in_replay") && self.already_made(item) {
            self.note(at, Outcome::Skipped, ALREADY_MADE.to_owned());
            self.placeholder(at);
            return;
        }
        self.failed(at, reason);
    }

    /// Whether a fillet's or chamfer's material is already gone where its
    /// edges were: every point the file keeps of each edge (its middle and
    /// ends) lies outside both the replay's bodies and the final stored
    /// bodies (a blend on a convex edge leaves its edge outside the solid;
    /// one on a concave edge, which adds material, never passes). Without a
    /// step-by-step history only.
    fn already_made(&mut self, item: &TimelineItem) -> bool {
        if self.oracle.enabled && !self.past_states {
            return false;
        }
        let sets: Vec<&mitcad_dump::EdgeSet> = match &item.detail {
            Some(Detail::Fillet(d)) => d.edge_sets.iter().flatten().collect(),
            Some(Detail::Chamfer(d)) => d.edge_sets.iter().flatten().collect(),
            _ => return false,
        };
        let mut points: Vec<[f64; 3]> = Vec::new();
        for edge in sets.iter().flat_map(|s| s.edges.iter().flatten()) {
            let mitcad_dump::Reference::Edge(fp) = edge else {
                return false;
            };
            let Some(m) = fp.mid_point else {
                return false;
            };
            points.push(geom::mm3(m));
            points.extend(fp.start_point.flatten().map(geom::mm3));
            points.extend(fp.end_point.flatten().map(geom::mm3));
        }
        if points.is_empty() {
            return false;
        }
        let Ok(finals) = self.oracle.final_bodies() else {
            return false;
        };
        if finals.is_empty() {
            return false;
        }
        let kernel = self.doc.kernel();
        let replay: Vec<&K::Shape> = body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape)
            .collect();
        let outside = |shapes: &[&K::Shape]| {
            shapes.iter().all(|shape| {
                kernel
                    .points_inside(shape, &points)
                    .is_ok_and(|inside| inside.iter().all(|i| !i))
            })
        };
        let stored: Vec<&K::Shape> = finals.iter().map(|b| &b.shape).collect();
        let made = outside(&replay) && outside(&stored);
        trace!(
            "{}: its edges' points outside the replay and the stored bodies: {made}",
            crate::item_name(item)
        );
        made
    }

    /// All of an item's fillet features (one per tangent chain), a tapped
    /// hole's thread (mitcad#719) and all of a draft's features (one per
    /// body of its faces, mitcad#3069), for patterns and mirrors of it
    /// (mitcad#105). Also for an item rolled back in the file
    /// (mitcad#4026): a rolled-back pattern of a rolled-back fillet repeats
    /// the fillet on its copies.
    pub(crate) fn record_dressups(&mut self, index: i64, uids: &[FeatureUid]) {
        let dressups: Vec<FeatureUid> = uids
            .iter()
            .copied()
            .filter(|u| {
                matches!(
                    self.doc.feature(*u).map(|f| &f.def),
                    Some(
                        FeatureDef::Fillet(_)
                            | FeatureDef::Chamfer(_)
                            | FeatureDef::Thread(_)
                            | FeatureDef::Draft(_)
                    )
                )
            })
            .collect();
        if !dressups.is_empty() {
            self.dressups.insert(index, dressups);
        }
    }

    pub fn accepted(
        &mut self,
        at: usize,
        index: i64,
        uids: &[FeatureUid],
        c: &Candidate,
        verified: Option<bool>,
    ) {
        // On the file's stored bodies: only which definition it is
        // (`preserve.rs`, mitcad#7372).
        if let Some(trial) = &mut self.preserve.trial {
            trial.accepted = Some((c.clone(), uids.to_vec()));
            return;
        }
        // The item's own feature, not a sketch made for it, nor a base
        // feature that brings its tools (mitcad#4069).
        let def_of = |u: &FeatureUid| self.doc.feature(*u).map(|f| &f.def);
        let own = uids
            .iter()
            .copied()
            .find(|u| !matches!(def_of(u), Some(FeatureDef::Sketch(_) | FeatureDef::Base(_))))
            .or_else(|| {
                uids.iter()
                    .copied()
                    .find(|u| !matches!(def_of(u), Some(FeatureDef::Sketch(_))))
            })
            .or(uids.first().copied());
        if let Some(first) = own {
            self.features.insert(index, first);
            self.adopt(index, first);
            // An extrusion's definition, for a later item whose tool its
            // tool holds (mitcad#2711).
            if let (Some(def), Some(FeatureDef::Extrude(_))) =
                (c.defs.last(), self.doc.feature(first).map(|f| &f.def))
            {
                self.unchanged.keep_tool(first, index, def);
            }
        }
        self.record_dressups(index, uids);
        self.learn_accepted(index, c, verified);
        // What its fillets tell of how they were built, in the trace: a
        // rounding kept where its edges end off their vertices, as the
        // file's bodies have them (mitcad#5974, `Kernel::fillet_as_imported`).
        for uid in uids {
            if matches!(
                self.doc.feature(*uid).map(|f| &f.def),
                Some(FeatureDef::Fillet(_))
            ) {
                for info in self.doc.infos(*uid) {
                    trace!("{}: {uid}: {info}", self.report.items[at].name);
                }
            }
        }
        let item = &mut self.report.items[at];
        item.features.extend(uids.iter().map(ToString::to_string));
        item.verified = verified;
        item.input_provenance = Some(c.input_provenance);
        self.note(at, Outcome::Parametric, c.note.clone().unwrap_or_default());
    }

    /// A warning when a result was kept beyond the usual tolerance (see
    /// [`Candidate::tolerance`]).
    fn loosely_matched(&mut self, name: &str, distance: f64) {
        if distance > history::RELATIVE {
            self.report.warnings.push(format!(
                "{name} differs from the file's history by {:.2} % (Mitcad's own end conditions \
                 and rails of lofts)",
                distance * 100.0
            ));
        }
    }

    /// How far the replay's bodies are from history state `q`'s
    /// ([`history::bodies_distance`]; 0 when they do not pair within the
    /// tolerance or the state does not rebuild).
    fn carried(&mut self, q: usize) -> f64 {
        let kernel = self.doc.kernel();
        let state = self.oracle.sigs(kernel, q);
        history::bodies_distance(&state, &self.current_sigs()).map_or(0.0, |d| d.0)
    }

    /// The warning for a base feature that brought the bodies to the state
    /// before item `name`.
    fn exact_before(&mut self, uid: FeatureUid, name: &str) {
        let base = self.doc.feature(uid).map(|f| f.name.clone());
        self.base_warning(
            uid,
            format!(
                "{} brings the bodies to the file's state before {name}",
                base.unwrap_or_default()
            ),
        );
    }

    /// After candidate `c` of the item gave history state `state` within
    /// `d` (the bodies before it `carried` from theirs; `later`: the
    /// candidates ranked after it, not tried): an extrusion that gave it
    /// exactly keeps its other definitions for a later pattern or mirror
    /// ([`Alternatives`]); a suspect approximation it made itself
    /// ([`suspect`]) does not reach later items: a base feature brings
    /// the bodies that differ from the state by more than the geometric
    /// tolerance to it (the item stays, checked within the matching
    /// tolerance). Left alone, such a difference grows in later items or
    /// keeps a later state (a split, a mirror, the stored design) from
    /// matching. The bodies within the geometric tolerance, the item's own
    /// among them, stay as they are: they were imported correctly
    /// (mitcad#285).
    #[allow(clippy::too_many_arguments)]
    /// Whether an extrusion's result, which came within the tolerance of
    /// its state only approximately, lies on the state by its faces
    /// ([`Importer::faces_on_state`]; `change`: the file's change for the
    /// item and the bodies' measures now). A result evaluated ahead is
    /// taken into the document first, and `evaluated` then names it there.
    /// (`candidate`: the item's timeline index, the candidate and the
    /// item's name.)
    fn extrusion_on_state(
        &mut self,
        candidate: (i64, &Candidate, Option<&str>),
        evaluated: &mut ahead::Evaluated,
        before: &[(BodyUid, K::Shape)],
        states: geometric::States,
        change: (Option<&history::Change>, &[Sig]),
    ) -> bool {
        let (index, c, item_name) = candidate;
        if evaluated.ahead() {
            match self.take_over(index, c, item_name, evaluated) {
                Ok(uids) => {
                    *evaluated = ahead::Evaluated {
                        result: Ok(uids),
                        bodies: None,
                        ran: evaluated.ran,
                    };
                }
                Err(_) => return false,
            }
        }
        self.faces_on_state(item_name.unwrap_or("?"), before, states, change.0, change.1)
    }

    #[allow(clippy::too_many_arguments)]
    fn after_match(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        c: &Candidate,
        later: &[Candidate],
        state: usize,
        d: f64,
        carried: f64,
    ) {
        if d <= history::EXACT {
            let defs = other_definitions(c, later);
            if let (false, Some(uid)) = (defs.is_empty(), self.features.get(&index)) {
                trace!("{}: {} other definitions kept", item_name(item), defs.len());
                let participants = c.defs.first().and_then(|d| d.get("participants")).cloned();
                self.alternatives.insert(
                    *uid,
                    Alternatives {
                        report: at,
                        defs,
                        participants,
                    },
                );
            }
            return;
        }
        // (Preserve Parametric History takes no stored body, mitcad#7372.)
        if !suspect(c) || !introduced(d, carried) || self.options.preserve_history {
            return;
        }
        let name = item_name(item);
        if tracing() {
            let kernel = self.doc.kernel();
            let target = self.oracle.sigs(kernel, state);
            trace!(
                "{name}: {:?} for state {state}: {:?}",
                short(&self.current_sigs()),
                short(&target)
            );
        }
        let depth = self.doc.undo_depth();
        match self.fallback_to(state, None) {
            Ok(Some(uid)) => {
                let base = self.doc.feature(uid).map(|f| f.name.clone());
                trace!("{name}: {uid} brings the bodies that differ to state {state}");
                self.base_warning(
                    uid,
                    format!(
                        "{} brings the bodies that differ to the file's state after {name}, \
                         whose result differs from it by {:.1e}",
                        base.unwrap_or_default(),
                        d
                    ),
                );
            }
            Ok(None) => {}
            Err(e) => {
                trace!("{name}: its state did not come in exactly: {e}");
                self.undo_to(depth);
            }
        }
    }

    /// A pattern or mirror of features that gave no state (`candidates`
    /// tried against `target`, the item's state `state`): the extrusions
    /// its candidates copy are given their other definitions
    /// ([`Alternatives`]), each one kept only when the bodies stay as they
    /// are, and the candidates that copy it are tried again. True when one
    /// gave the state; the extrusion then keeps that definition.
    /// (`own`: the file's change for the item, [`history::Change`];
    /// `states`: the state before it and `state`, for its faces.)
    #[allow(clippy::too_many_arguments)]
    fn with_other_profiles(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        candidates: &[Candidate],
        target: &[Sig],
        own: Option<history::Change>,
        states: geometric::States,
    ) -> bool {
        let budget = self.time_to_try(self.options.item_time());
        self.within(budget, |s| {
            s.with_other_profiles_in(at, index, item, candidates, target, own, states)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn with_other_profiles_in(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        candidates: &[Candidate],
        target: &[Sig],
        own: Option<history::Change>,
        states: geometric::States,
    ) -> bool {
        let state = states.after;
        let mut copied: Vec<FeatureUid> = Vec::new();
        for c in candidates {
            for f in copied_features(c) {
                if self.alternatives.contains_key(&f) && !copied.contains(&f) {
                    copied.push(f);
                }
            }
        }
        let name = item_name(item);
        trace!(
            "{name}: other definitions of {copied:?} for {} candidates",
            candidates.len()
        );
        if copied.is_empty() {
            return false;
        }
        let started = self.clock();
        let budget = self.time_to_try(self.options.item_time());
        let before = self.current_sigs();
        let mut edits = 0;
        for f in copied {
            let Some(alternatives) = self.alternatives.get(&f).cloned() else {
                continue;
            };
            for (def, note) in &alternatives.defs {
                if edits >= ALTERNATIVE_EDITS
                    || started.elapsed().as_secs_f64() > budget
                    || self.give_up(index).is_some()
                {
                    return false;
                }
                edits += 1;
                let depth = self.doc.undo_depth();
                let Ok(parsed) = serde_json::from_value::<FeatureDef<ValueInput>>(def.clone())
                else {
                    continue;
                };
                self.tick();
                // Its own bodies first, with the features after it rolled
                // back (mitcad#2966: each edit evaluated every feature
                // after the extrusion again, 2.3 to 4.3 s each on a
                // reported base, for alternatives that changed the
                // extrusion's own bodies). Limited to the bodies the
                // accepted definition acts on first (mitcad#4920: without
                // its participants each alternative of a ring pattern's
                // cut was evaluated on every body of the design, two of
                // them of 1239 faces, 6.5 s each where the cut on its own
                // body took 0.03 s): where that changes them, so does the
                // alternative itself ([`limited_to`]).
                let limited = limited_to(def, alternatives.participants.as_ref())
                    .and_then(|d| serde_json::from_value::<FeatureDef<ValueInput>>(d).ok());
                let by_limited =
                    limited.is_some_and(|l| self.own_bodies_with(f, &l) == Some((true, false)));
                if by_limited || self.changes_own_bodies(f, &parsed) == Some(true) {
                    trace!(
                        "{name}: {f} as {} changes its own bodies{}",
                        summary(&Candidate::new(def.clone())),
                        if by_limited {
                            " (on the bodies it acted on)"
                        } else {
                            ""
                        }
                    );
                    continue;
                }
                self.trying = true;
                let edited = self.interruptible(|doc| doc.edit_feature(f, &parsed));
                self.trying = false;
                // The bodies must stay as they are: the extrusion gives its
                // state, and the features after it theirs.
                let unchanged = edited.is_ok()
                    && self.doc.status(f).and_then(|s| s.error()).is_none()
                    && history::bodies_distance(&before, &self.current_sigs())
                        .is_some_and(|(_, exact)| exact);
                if !unchanged {
                    trace!(
                        "{name}: {f} as {} changes the bodies",
                        summary(&Candidate::new(def.clone()))
                    );
                    self.undo_to(depth);
                    continue;
                }
                let shapes = self.body_shapes();
                let bodies: BTreeMap<BodyUid, Sig> = self.current_bodies().into_iter().collect();
                let reference = states
                    .before
                    .and_then(|q| self.oracle.try_sigs(self.doc.kernel(), q));
                let start = judging::Start {
                    bodies: &bodies,
                    shapes: &shapes,
                    reference: reference.as_deref(),
                };
                for c in candidates
                    .iter()
                    .filter(|c| copied_features(c).contains(&f))
                {
                    let inner = self.doc.undo_depth();
                    let uids = match self.try_candidate(index, c, item.name()) {
                        Ok(uids) => uids,
                        Err(e) if halts(&e) => {
                            self.undo_to(depth);
                            return false;
                        }
                        Err(_) => continue,
                    };
                    // (Copies of extrusions, other profiles: not asked how
                    // far the bodies before them were, mitcad#4830.)
                    let judged = self
                        .judge_built(&name, c, states, target, own, &start, None)
                        .map_err(|e| trace!("{name}: {} -> its state {state}: {e}", summary(c)));
                    if let Ok(judging::Judged { distance: d, taken }) = judged {
                        trace!(
                            "{name}: {} -> its state {state} ({d:.1e}) with {f} as {}",
                            summary(c),
                            summary(&Candidate::new(def.clone()))
                        );
                        self.oracle.cursor = Some(state);
                        self.report.history.matched += 1;
                        self.accepted(at, index, &uids, c, Some(true));
                        self.record_taken(at, taken);
                        self.loosely_matched(&name, d);
                        let entry = &mut self.report.items[alternatives.report];
                        let chosen = format!(
                            "chosen for {name}: the first definition gave its state too, but \
                             not the copies"
                        );
                        entry.note = Some(match note {
                            Some(n) if !n.is_empty() => format!("{n}; {chosen}"),
                            _ => chosen,
                        });
                        // The later copies selected this input, even if
                        // the original extrusion needed no inference.
                        entry.input_provenance = Some(InputProvenance::Inferred);
                        let revised_index = entry.index;
                        let revised_note = entry.note.clone();
                        self.learn_revised_definition(revised_index, def, revised_note.as_deref());
                        self.unchanged.edited(f, def);
                        self.alternatives.remove(&f);
                        self.after_match(at, index, item, c, &[], state, d, 0.0);
                        return true;
                    }
                    trace!(
                        "{name}: {} -> {:?} with {f} as {}",
                        summary(c),
                        short(&self.current_sigs()),
                        summary(&Candidate::new(def.clone()))
                    );
                    self.undo_to(inner);
                }
                self.undo_to(depth);
            }
        }
        false
    }

    /// Whether `def` as the definition of the feature `f` changes the
    /// bodies right after `f` (mitcad#2966): the timeline marker goes to
    /// just after it, so that only `f` is evaluated again (the features
    /// before it come from the cached results), the edit's solids there are
    /// compared with the current definition's, and the document is left as
    /// it was (its steps undone, the features after it again from the
    /// cache). Some(true) where it changes them or fails; None where it was
    /// not checked (`f` the last feature before the marker, a marker that
    /// did not move). An alternative that changes them changes the bodies
    /// at the end too unless a later feature takes the difference away,
    /// which an extrusion's other set of regions does not count on (its
    /// regions lie in material already removed or added).
    fn changes_own_bodies(&mut self, f: FeatureUid, def: &FeatureDef<ValueInput>) -> Option<bool> {
        self.own_bodies_with(f, def)
            .map(|(evaluated, same)| !(evaluated && same))
    }

    /// The same check as [`Importer::changes_own_bodies`], telling apart
    /// how it went: Some((whether `def` evaluated without an error, whether
    /// the bodies right after `f` are the same)); None where it was not
    /// checked.
    fn own_bodies_with(
        &mut self,
        f: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Option<(bool, bool)> {
        let end = self.doc.marker();
        let position = self.doc.features().position(|e| e.uid == f)?;
        if position + 1 >= end {
            return None;
        }
        let depth = self.doc.undo_depth();
        let moved = self.interruptible(|doc| doc.set_marker(position + 1));
        if moved.is_err() || self.doc.marker() != position + 1 {
            self.undo_to(depth);
            return None;
        }
        let own = self.current_sigs();
        self.trying = true;
        let edited = self.interruptible(|doc| doc.edit_feature(f, def));
        self.trying = false;
        let evaluated = edited.is_ok() && self.doc.status(f).and_then(|s| s.error()).is_none();
        let same = evaluated
            && history::bodies_distance(&own, &self.current_sigs()).is_some_and(|(_, exact)| exact);
        self.undo_to(depth);
        (self.doc.marker() == end).then_some((evaluated, same))
    }

    /// With `MITCAD_IMPORT_TRACE_STATES` too, every history state's solids
    /// and the items' states, for traces.
    fn trace_states(&mut self) {
        if !tracing() || std::env::var_os("MITCAD_IMPORT_TRACE_STATES").is_none() {
            return;
        }
        let kernel = self.doc.kernel();
        for i in 0..self.oracle.count() {
            match self.oracle.try_sigs(kernel, i) {
                Some(s) => trace!("history state {i}: {:?}", short(&s)),
                None => trace!("history state {i}: not rebuilt"),
            }
        }
        let items = self.dump.timeline_items();
        for (p, it) in items.iter().enumerate() {
            if let Some(s) = self.oracle.state_of_item(it.index.unwrap_or(p as i64)) {
                trace!("{}: state {s}", item_name(it));
            }
        }
    }

    /// The item's candidates against the history, also after the pending
    /// items' possible fallbacks. The candidates are made for the bodies
    /// they start from (edges found against a fallback's bodies).
    fn verified(&mut self, at: usize, index: i64, item: &TimelineItem) {
        // Left out: it waits for the next item replayed, which brings the
        // state before it once for all that wait (`bring_left_out`).
        if self.left_out(index) {
            self.failed(at, LEFT_OUT.to_owned());
            return;
        }
        if self.options.preserve_history {
            self.preserved(at, index, item);
            return;
        }
        if let Some(state) = self.oracle.item_state(index) {
            self.own_state = Some(state);
            self.verified_at(at, index, item, state);
            self.own_state = None;
            return;
        }
        // The state of the next item that has one is that item's: this one
        // matches (and its fallbacks take) only states before it.
        let limit = self.next_named_state(index);
        self.oracle.limit = limit;
        self.verified_without_state(at, index, item, limit);
        self.oracle.limit = None;
    }

    /// The state the next item after `index` in the timeline that has a
    /// state of its own made, when it lies ahead of the replay.
    fn next_named_state(&mut self, index: i64) -> Option<usize> {
        let dump = self.dump;
        let from = self.oracle.next_index();
        let items = dump.timeline_items();
        let position = items
            .iter()
            .enumerate()
            .position(|(p, it)| it.index.unwrap_or(p as i64) == index)?;
        items
            .iter()
            .enumerate()
            .skip(position + 1)
            .filter_map(|(p, it)| self.oracle.state_of_item(it.index.unwrap_or(p as i64)))
            .filter(|&s| s >= from)
            .min()
    }

    /// [`Importer::verified`] of an item without a state of its own, with
    /// the history's states before `limit`.
    fn verified_without_state(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        limit: Option<usize>,
    ) {
        let budget = self.time_to_try(self.options.item_time());
        self.within(budget, |s| {
            s.verified_without_state_in(at, index, item, limit);
        });
    }

    fn verified_without_state_in(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        limit: Option<usize>,
    ) {
        let named = self.oracle.state_of_item(index);
        trace!(
            "{}: no state of its own (named {named:?}), the replay at {:?}, {} pending",
            item_name(item),
            self.oracle.cursor,
            self.pending.len()
        );
        // Its state is behind the replay: a fallback before it took the
        // bodies past it, so they hold its change already. It continues on
        // them when it leaves them so (references resolved against them).
        if named.zip(self.oracle.cursor).is_some_and(|(s, c)| s <= c)
            && self.pending.is_empty()
            && self.give_up(index).is_none()
            && self.on_base(at, index, item, true)
        {
            return;
        }
        if let Some(reason) = self.give_up(index) {
            self.failed(at, reason);
            return;
        }
        let mut befores = vec![Before::Keep];
        let pending = !self.pending.is_empty();
        if pending {
            let next = self.oracle.next_index();
            let last = self.oracle.count();
            let last = last.min(limit.unwrap_or(usize::MAX));
            befores.extend(
                (next..last)
                    .take(self.options.fallback_states)
                    .map(Before::State),
            );
        } else if let Some(q) = self.oracle.cursor
            && !self.options.preserve_history
            && self.carried(q) > history::EXACT
        {
            // The bodies carry an earlier item's approximation, which may
            // keep it from matching: also tried on the state's bodies, the
            // bodies that match it kept unless the user chose otherwise
            // (mitcad#283).
            befores.extend(
                self.exact_retries(false)
                    .into_iter()
                    .map(|r| Before::Exact(q, r)),
            );
        }
        // Past the history's last state with items pending (where the
        // states may end, as after a `.sldprt` part's imported body): no
        // state is left that a definition's result could be checked
        // against, from the bodies as they are or from any fallback, so
        // none is tried. Before, each such item evaluated definitions until
        // its whole time was over and then fell back the same (mitcad#4919:
        // three to five items of a minute each, the corpus's parts over
        // their time limit).
        if pending
            && self.options.states_may_end
            && !befores
                .iter()
                .any(|b| self.state_in_reach(before_start(*b, self.oracle.cursor), limit))
        {
            trace!(
                "{}: not tried, no history state left to check it against ({} pending)",
                item_name(item),
                self.pending.len()
            );
            self.tried_in_vain(index, NO_STATE_LEFT);
            self.failed(at, NO_STATE_LEFT.to_owned());
            return;
        }
        let mut last_error = String::from("no definition gave the file's result");
        // The definition cut short after the longest time ([`Turns::note`]).
        let mut slowest: Option<(f64, String)> = None;
        let mut attempts = 0;
        let started = self.clock();
        let budget = self.time_to_try(self.options.item_time());
        let out_of_time = || started.elapsed().as_secs_f64() > budget;
        for before in befores {
            if let Some(reason) = self.halted(index) {
                last_error = reason.to_owned();
                break;
            }
            if attempts >= self.options.max_attempts || out_of_time() {
                break;
            }
            let depth = self.doc.undo_depth();
            let mut fallback = None;
            let base = match before {
                Before::Keep => self.oracle.cursor,
                Before::State(q) => match self.fallback_to(q, None) {
                    Ok(uid) => {
                        fallback = uid;
                        Some(q)
                    }
                    Err(e) => {
                        trace!("{}: {before:?} fallback failed: {e}", item_name(item));
                        last_error = e;
                        self.undo_to(depth);
                        continue;
                    }
                },
                Before::Exact(q, retry) => {
                    match self.bring_for_retry(at, q, &item_name(item), retry) {
                        Ok(Some(uid)) => {
                            fallback = Some(uid);
                            Some(q)
                        }
                        // (Nothing to bring: the bodies are the state's.)
                        Ok(None) => {
                            self.undo_to(depth);
                            continue;
                        }
                        Err(e) => {
                            trace!("{}: {before:?} fallback failed: {e}", item_name(item));
                            last_error = e;
                            self.undo_to(depth);
                            continue;
                        }
                    }
                }
            };
            let from = base.map_or(0, |b| b + 1);
            // How far the bodies are from the state they stand for.
            let carried = match base {
                // (The bodies kept on a retry or a fallback, within the
                // geometric tolerance, carry what they carried, mitcad#285.)
                Some(q)
                    if matches!(
                        before,
                        Before::Keep | Before::State(_) | Before::Exact(_, Retry::Keeping)
                    ) =>
                {
                    self.carried(q)
                }
                _ => 0.0,
            };
            let candidates = match self.translate(index, item) {
                Ok(c) if !c.is_empty() => self.rank(c, from),
                Ok(_) => {
                    trace!("{}: {before:?} nothing to try", item_name(item));
                    last_error = "nothing to try".to_owned();
                    self.undo_to(depth);
                    continue;
                }
                Err(e) => {
                    trace!("{}: {before:?} {e}", item_name(item));
                    last_error = e;
                    self.undo_to(depth);
                    // Only edges and faces found against the bodies can
                    // change with a fallback before the item.
                    if before == Before::Keep && !features::depends_on_bodies(item) {
                        break;
                    }
                    continue;
                }
            };
            // After a fallback only the likeliest few.
            let limit = match before {
                Before::Keep => candidates.len(),
                Before::State(_) | Before::Exact(..) => candidates.len().min(4),
            };
            let start_bodies = self.current_bodies();
            let start: Vec<Sig> = start_bodies.iter().map(|(_, s)| *s).collect();
            let start_bodies: BTreeMap<BodyUid, Sig> = start_bodies.into_iter().collect();
            let start_shapes = self.body_shapes();
            // The state the bodies stand for, for the volume the item
            // changes itself ([`history::Change`]).
            let reference = match base {
                Some(q) => self.oracle.try_sigs(self.doc.kernel(), q),
                None => Some(Vec::new()),
            };
            // Definitions cut short at their share of the time are tried
            // again after the others ([`Turns`]).
            let mut turns = Turns::default();
            let mut position = 0;
            // A definition not read from the item that gave a state while a
            // read one ranked before it gave way and runs on: held until the
            // read ones are done, taken then (`releasing`) only if none of
            // them gave a state (mitcad#3853, as in `try_state_in`).
            let mut held: Option<usize> = None;
            let mut releasing: Option<usize> = None;
            // The error as in rank order, however many gave way
            // (mitcad#4880).
            let mut ranked = RankedError::default();
            // The definitions after the one evaluated, evaluated ahead by
            // workers on these bodies (mitcad#95).
            let mut ahead = self.ahead();
            loop {
                ranked.settle(&mut last_error);
                let again = if position < limit {
                    None
                } else {
                    let k = match turns
                        .again_or_going_on(budget - started.elapsed().as_secs_f64(), |k| {
                            ahead.as_mut().is_some_and(|a| a.continuing(k))
                        }) {
                        Some(k) => k,
                        None => match held.take() {
                            Some(h) => {
                                trace!(
                                    "{}: {before:?} {} taken, as no read definition before it \
                                     gave a state",
                                    item_name(item),
                                    summary(&candidates[h])
                                );
                                releasing = Some(h);
                                h
                            }
                            None => break,
                        },
                    };
                    Some(k)
                };
                let k = again.unwrap_or_else(|| {
                    position += 1;
                    position - 1
                });
                let c = &candidates[k];
                let release = releasing == Some(k);
                if held.is_some() && !read_definition(c) {
                    if let Some(a) = &mut ahead {
                        a.forget(k);
                    }
                    continue;
                }
                if again.is_none() && turns.waits_behind(&candidates, k) {
                    trace!(
                        "{}: {before:?} {} waits behind the same boolean, which gave way",
                        item_name(item),
                        summary(c)
                    );
                    if let Some(a) = &mut ahead {
                        a.forget(k);
                    }
                    continue;
                }
                if !release && (attempts >= self.options.max_attempts || out_of_time()) {
                    if held.is_some() {
                        // (The one held is taken next.)
                        turns.end_waiting();
                        if let Some(a) = &mut ahead {
                            a.forget(k);
                        }
                        continue;
                    }
                    last_error = format!("{last_error} (gave up after {attempts} attempts)");
                    break;
                }
                attempts += 1;
                let inner = self.doc.undo_depth();
                let share = turns.share(budget, position == limit, again.is_some());
                let tried = now();
                let until = limit.min(k + 1 + self.options.max_attempts.saturating_sub(attempts));
                // (The one held gave a state in the item's time already.)
                let item_deadline = if release {
                    self.deadline.take()
                } else {
                    self.deadline
                };
                let evaluated = self.evaluate(
                    ahead.as_mut(),
                    &candidates,
                    k,
                    until,
                    index,
                    item.name(),
                    share,
                    again.is_some(),
                );
                self.deadline = item_deadline;
                // (One that gave way and ended now was not cut short, and
                // its error counts by its rank, mitcad#4880.)
                if ended_on_its_own(&evaluated.result) {
                    turns.ended(k);
                }
                ranked.evaluated(k, &evaluated.result, &mut last_error);
                let ran = evaluated.ran.unwrap_or_else(|| since(tried).as_secs_f64());
                match evaluated.result.clone() {
                    Ok(uids) => {
                        // (The seconds the result is judged in, for the
                        // trace below: the slow parts' candidates took 5-10 s
                        // each after evaluating, mitcad#2929.)
                        let judging = now();
                        let bodies = match &evaluated.bodies {
                            Some(bodies) => {
                                let mut bodies = bodies.clone();
                                self.corrected(&mut bodies);
                                bodies
                            }
                            None => self.current_bodies(),
                        };
                        let current: Vec<Sig> = bodies.iter().map(|(_, s)| *s).collect();
                        let measured = since(judging);
                        if implausible(c, &start, &current) {
                            trace!(
                                "{}: {before:?} {} -> {:?} from {:?}: not what it makes",
                                item_name(item),
                                summary(c),
                                short(&current),
                                short(&start)
                            );
                            self.undo_to(inner);
                            last_error = NOT_IN_HISTORY.to_owned();
                            continue;
                        }
                        let kernel = self.doc.kernel();
                        // With items pending and nothing in their place, an
                        // approximate match could hide what they changed.
                        let exact = before == Before::Keep && !self.pending.is_empty();
                        let looking = now();
                        let found =
                            self.oracle
                                .find_within(kernel, from, &current, exact, c.tolerance());
                        // (Nor can the feature make a state that has less
                        // volume than the bodies it started from, for a join,
                        // or more, for a cut: it came close by chance.)
                        let found = found.filter(|(r, _)| {
                            let kernel = self.doc.kernel();
                            !implausible(c, &start, &self.oracle.sigs(kernel, *r))
                        });
                        let looked = since(looking);
                        // (Evaluated ahead: now into the document.)
                        let uids = if found.is_some() || exact {
                            match self.take_over(index, c, item.name(), &evaluated) {
                                Ok(uids) => uids,
                                Err(e) => {
                                    last_error = e;
                                    if halts(&last_error) {
                                        break;
                                    }
                                    continue;
                                }
                            }
                        } else {
                            uids
                        };
                        // (Nor one whose own change is not the file's: where
                        // the volumes do not settle it, its faces decide.)
                        let mut taken = geometric::Taken::default();
                        if let Some((r, _)) = found {
                            let kernel = self.doc.kernel();
                            let target = self.oracle.sigs(kernel, r);
                            let own = reference
                                .as_deref()
                                .and_then(|re| history::Change::new(re, &start, &target));
                            let states = geometric::States {
                                before: base,
                                after: r,
                            };
                            let name = item_name(item);
                            match self
                                .change_check(
                                    &name,
                                    own_of(own, c),
                                    &target,
                                    &current,
                                    &start_shapes,
                                    Some(states),
                                    loose_distance(found.map(|(_, d)| d), carried, c.tolerance()),
                                )
                                .and_then(|t| {
                                    self.copies_check(&name, c, &start_shapes, states)
                                        .map(|()| t)
                                }) {
                                Ok(t) => taken = t,
                                Err(e) => {
                                    last_error = e;
                                    trace!(
                                        "{name}: {before:?} {} -> state {r}: {last_error}: {:?} for {:?}",
                                        summary(c),
                                        short(&current),
                                        short(&target)
                                    );
                                    self.undo_to(inner);
                                    continue;
                                }
                            }
                            // (Nor one that makes an invalid body, as for an
                            // item whose state is known, mitcad#6465.)
                            if let Some(why) = self.invalid_result(&start_bodies, &bodies) {
                                trace!("{name}: {before:?} {} -> state {r}: {why}", summary(c));
                                self.undo_to(inner);
                                last_error = why;
                                continue;
                            }
                        }
                        if let Some((r, _)) = found
                            && !release
                            && !read_definition(c)
                            && turns.read_waits(&candidates, k)
                        {
                            trace!(
                                "{}: {before:?} {} -> state {r}; held while a read definition \
                                 before it is still evaluated",
                                item_name(item),
                                summary(c)
                            );
                            held = Some(k);
                            if let Some(a) = &mut ahead {
                                for j in position..limit {
                                    a.forget(j);
                                }
                            }
                            position = limit;
                            self.undo_to(inner);
                            continue;
                        }
                        if let Some((r, d)) = found {
                            trace!(
                                "{}: {before:?} {} -> state {r}",
                                item_name(item),
                                summary(c)
                            );
                            self.commit(before, base, fallback);
                            if !pending && let Some(uid) = fallback {
                                self.exact_before(uid, &item_name(item));
                            }
                            if let Before::Exact(..) = before {
                                self.retry_matched(at);
                            }
                            self.oracle.cursor = Some(r);
                            self.report.history.matched += 1;
                            self.accepted(at, index, &uids, c, Some(true));
                            self.record_taken(at, taken);
                            self.loosely_matched(&item_name(item), d);
                            self.after_match(
                                at,
                                index,
                                item,
                                c,
                                &candidates[k + 1..],
                                r,
                                d,
                                carried,
                            );
                            return;
                        }
                        let pending_from = now();
                        let mut why = NOT_IN_HISTORY.to_owned();
                        if exact {
                            match self.with_pending_bodies(
                                at,
                                index,
                                from,
                                &uids,
                                c,
                                &start_bodies,
                                &bodies,
                            ) {
                                Ok(()) => return,
                                Err(e) => why = e,
                            }
                        }
                        let with_pending = since(pending_from);
                        let judged = since(judging);
                        let kernel = self.doc.kernel();
                        if tracing() {
                            let next = self.oracle.sigs(kernel, from);
                            trace!(
                                "{}: {before:?} {} -> {:?}, next state {from}: {:?}",
                                item_name(item),
                                summary(c),
                                short(&current),
                                short(&next)
                            );
                            // Where the time after evaluating went: measuring
                            // the result, finding a state for it, the pending
                            // items' bodies, the rest (taking over a
                            // definition evaluated ahead, its change).
                            trace!(
                                "{}: judged in {:.2} s: measured {:.2} s, states {:.2} s, \
                                 pending {:.2} s",
                                item_name(item),
                                judged.as_secs_f64(),
                                measured.as_secs_f64(),
                                looked.as_secs_f64(),
                                with_pending.as_secs_f64()
                            );
                            for u in &uids {
                                if let Some(e) = self.doc.status(*u).and_then(|s| s.error()) {
                                    trace!("{}: {u} failed: {e}", item_name(item));
                                }
                            }
                        }
                        self.undo_to(inner);
                        last_error = why;
                    }
                    Err(e) if e == GAVE_WAY => {
                        trace!(
                            "{}: {before:?} {} gives way after {ran:.2} s, its share",
                            item_name(item),
                            summary(c)
                        );
                        turns.cut_short(k, ran, true);
                    }
                    Err(e) => {
                        trace!("{}: {before:?} {} failed: {e}", item_name(item), summary(c));
                        self.dump_dressup_failure(index, item, c, &e, None);
                        if e == OUT_OF_TIME {
                            turns.cut_short(k, ran, false);
                        }
                        let halt = halts(&e);
                        last_error = e;
                        if halt {
                            break;
                        }
                    }
                }
            }
            ranked.settle(&mut last_error);
            drop(ahead);
            if let Some(note) = turns.note(&candidates[..limit])
                && slowest.as_ref().is_none_or(|(s, _)| note.0 > *s)
            {
                slowest = Some(note);
            }
            self.undo_to(depth);
        }
        // Which definition the time went to.
        if !halts(&last_error)
            && let Some((_, note)) = slowest
        {
            last_error = format!("{last_error}; {note}");
            self.definition_cut = true;
        }
        let last_error = self.cut_by_time_limit(index, last_error);
        self.tried_in_vain(index, &last_error);
        self.failed(at, last_error);
    }

    /// [`Importer::verified_at`] from state `own`, where the replay is,
    /// before the operations no item names that come right before the
    /// item's own (`state`): whether one of its candidates gave `state`, in
    /// half the item's time ([`Options::own_start_seconds`]). Else nothing
    /// is left of the try, and the item is tried as one whose state comes
    /// right after the one before, unless the try showed the operations
    /// before its own to be its own ([`OwnStart::Refused`]).
    /// (`target`: the solids of `state`, asked for when first needed.)
    fn tried_from_own_start(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        own: usize,
        target: &Target,
    ) -> OwnStart {
        let name = item_name(item);
        let state = target.state;
        let kernel = self.doc.kernel();
        let Some(expected) = self.oracle.try_sigs(kernel, own) else {
            return OwnStart::Failed;
        };
        let Some((carried, _)) = history::bodies_distance(&expected, &self.current_sigs()) else {
            return OwnStart::Failed;
        };
        trace!("{name}: its state {state} from state {own}, before the operations it made");
        let states = geometric::States {
            before: Some(own),
            after: state,
        };
        let depth = self.doc.undo_depth();
        let budget = self.time_to_try(self.options.own_start_seconds());
        self.faces_refused = false;
        let tried = self.try_state(
            at,
            index,
            item,
            states,
            target,
            Some(&expected),
            carried,
            budget,
        );
        let refused = self.faces_refused;
        self.faces_refused = false;
        match tried {
            Ok(()) => OwnStart::Taken,
            Err(e) => {
                trace!("{name}: not from state {own}: {e}");
                self.undo_to(depth);
                self.oracle.cursor = Some(own);
                if own_operations_shown(refused, &e) {
                    OwnStart::Refused(e)
                } else {
                    OwnStart::Failed
                }
            }
        }
    }

    /// Traces the faces (surface, area, names) of the replay's bodies that
    /// the file's history state `s` has not, and those it has that the
    /// replay has not (mitcad#4168: where a replay has more faces than the
    /// file); faces of 1e-3 mm² or less with their names.
    fn trace_face_difference(&mut self, name: &str, s: usize) {
        type Listed = (String, f64, Vec<String>, Option<[[f64; 3]; 2]>);
        let kernel = self.doc.kernel();
        let listed = |shape: &K::Shape| -> Vec<Listed> {
            let boxes = kernel.face_boxes(shape).unwrap_or_default();
            kernel
                .faces(shape)
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, f)| (f.surface, f.area, f.names, boxes.get(i).copied()))
                .collect()
        };
        let mut replay: Vec<Listed> = crate::body_scope::bodies(self.doc)
            .iter()
            .flat_map(|b| listed(b.shape))
            .collect();
        let Ok(stored) = self.oracle.state(kernel, s) else {
            return;
        };
        let all_file: Vec<Listed> = stored.iter().flat_map(|(b, _)| listed(&b.shape)).collect();
        let mut file = all_file.clone();
        // Each face matched once by its surface and area (1e-3 of it), then
        // each face left with the file's face left that is the same face
        // within the geometric tolerance, the nearest in area (mitcad#4912):
        // a rounding whose boundary lies a micrometre off the file's is not
        // a face only in the replay (shared with the departure's faces,
        // mitcad#5353).
        let within = departure::match_faces(
            &mut replay,
            &mut file,
            |(kind, area, _, bx): &Listed| (kind.as_str(), *area, bx.as_ref()),
            refs::geometric_tolerance(),
        );
        trace!(
            "{name}: faces only in the replay: {replay:?}; only in the file's state {s}: {:?}; \
             the same within the geometric tolerance (surface, the replay's area, the file's): \
             {within:?}",
            file.iter()
                .map(|(k, a, _, b)| (k, a, b))
                .collect::<Vec<_>>()
        );
        // The file's faces about each of the replay's own (their boxes
        // within 0.01 mm of its box).
        let near = |a: &[[f64; 3]; 2], b: &[[f64; 3]; 2]| {
            (0..3).all(|i| a[0][i] <= b[1][i] + 0.01 && b[0][i] <= a[1][i] + 0.01)
        };
        for (kind, area, _, bx) in &replay {
            let Some(bx) = bx else { continue };
            let around: Vec<_> = all_file
                .iter()
                .filter(|(_, _, _, b)| b.as_ref().is_some_and(|b| near(bx, b)))
                .map(|(k, a, _, b)| (k, a, b))
                .collect();
            trace!(
                "{name}:   the file's faces about the replay's {kind} of {area:.3e}: {around:?}"
            );
        }
    }

    /// An item whose state the history names: the replay is brought to the
    /// state before it (a base feature for what the items before changed
    /// without being replayed), then its candidates must give `state`, else
    /// the state comes in as its fallback.
    fn verified_at(&mut self, at: usize, index: i64, item: &TimelineItem, state: usize) {
        let name = item_name(item);
        self.deviations.clear();
        // Operations no item names right before the item's own, from the
        // state the replay is at: tried first as the item's own (each copy
        // of a pattern is an operation of its own, mitcad#156), so that no
        // base feature takes the place of the copies before the last.
        // An item whose inputs the file does not decode fails from any
        // state: it is not tried again from the state right before its own
        // as below, where that state is one of its own operations' (each copy
        // of a pattern of 372 copies, mitcad#658: building that state's body
        // of 8 000 faces took 6.6 s for nothing).
        let mut undecoded_from = None;
        // Nor is an item one of whose results from its own start changed the
        // bodies as the operations before its own did with it, refused by
        // its faces alone: those operations are its own, and it goes on from
        // its own start without trying its definitions there again
        // (`own_operations_shown`, mitcad#5075).
        let mut refused_from = None;
        self.untranslated = None;
        // Its own state's solids, asked for when first needed (mitcad#701).
        let target = Target::new(state);
        if let Some(own) = self
            .oracle
            .item_start(index)
            .filter(|&b| self.pending.is_empty() && self.oracle.cursor == Some(b) && b + 1 < state)
        {
            match self.tried_from_own_start(at, index, item, own, &target) {
                OwnStart::Taken => return,
                OwnStart::Refused(e) => refused_from = Some((own, e)),
                OwnStart::Failed => {}
            }
            if refused_from.is_none() && self.untranslated.as_deref().is_some_and(undecoded) {
                undecoded_from = Some(own);
            }
        }
        let start = if undecoded_from.is_some() {
            undecoded_from
        } else if let Some((own, _)) = &refused_from {
            Some(*own)
        } else if self.oracle.cursor == Some(state) {
            Some(state)
        } else {
            state.checked_sub(1)
        };
        trace!(
            "{name}: its state {state}, the replay at {:?}, {} pending",
            self.oracle.cursor,
            self.pending.len()
        );
        let kernel = self.doc.kernel();
        let expected = match start {
            Some(s) => self.oracle.try_sigs(kernel, s),
            None => Some(Vec::new()),
        };
        let current = self.current_sigs();
        // The faces of the bodies before it, the replay's and the file's
        // (mitcad#4168: the per-item check compares measures; a body with
        // more faces than the file's is found here first).
        trace!(
            "{name}: faces before it: the replay's {:?}, the file's {:?}",
            current.iter().map(|s| s.faces).collect::<Vec<_>>(),
            expected
                .as_ref()
                .map(|e| e.iter().map(|s| s.faces).collect::<Vec<_>>())
        );
        if tracing()
            && let (Some(s), Some(e)) = (start, expected.as_ref())
            && e.len() == current.len()
            && e.iter().zip(&current).any(|(a, b)| a.faces != b.faces)
        {
            self.trace_face_difference(&name, s);
        }
        // How far the bodies are from the state before it (approximations
        // of earlier items they carry).
        let mut carried = 0.0;
        let within = expected
            .as_ref()
            .and_then(|e| history::bodies_distance(e, &current));
        // Bodies the state keeps in another component than the replay (an
        // item that moved bodies into a new component, not replayed) are
        // moved there by the state's base feature, so that the item finds
        // them in its component.
        let elsewhere = within.is_some() && start.is_some_and(|s| self.bodies_elsewhere(s));
        if expected.is_none() {
            // Not rebuilt: the replay goes on as it is.
            trace!("{name}: the state before it could not be rebuilt");
        } else if let Some((d, _)) = within.filter(|_| !elsewhere) {
            // The pending items changed nothing (or are in the state).
            carried = d;
            self.commit(Before::Keep, start, None);
        } else if let Some(s) = start {
            let depth = self.doc.undo_depth();
            let pending = !self.pending.is_empty();
            // From the item's start: the operations brought in are its own.
            let own_start = self
                .oracle
                .item_start(index)
                .is_some_and(|b| self.oracle.cursor == Some(b) && b < s);
            match self.fallback_to(s, None) {
                Ok(fallback) => {
                    if !pending && let Some(uid) = fallback {
                        self.exact_before(uid, &name);
                        if own_start {
                            self.start_bases.insert(index, uid);
                        }
                    }
                    self.commit(Before::State(s), Some(s), fallback);
                    // The bodies kept within the geometric tolerance carry
                    // what they carried (mitcad#285).
                    carried = self.carried(s);
                }
                Err(e) => {
                    trace!("{name}: the state before it did not come in: {e}");
                    self.undo_to(depth);
                }
            }
        }
        if start.is_some() {
            self.oracle.cursor = start;
        }
        // A hole where its bodies have no material, at the file's state
        // before it, whose state the file's history shows unchanged within
        // the geometric tolerance: it cuts nothing, and is skipped as after
        // its definitions failed, without evaluating them (mitcad#2966,
        // `empty_holes.rs`: 1.2 s a hole on a board of 2 626 faces, with the
        // search for the material it removes after it).
        if let Some(before) = start.filter(|&s| s < state)
            && expected.is_some()
            && carried <= history::RELATIVE
            && self.pending.is_empty()
            && self.learn.is_none()
            && self.oracle.enabled
            && self.give_up(index).is_none()
            && self.hole_without_material(item)
            && let Some(d) = self.change_within_tolerance(before, state)
        {
            trace!(
                "{name}: no material where it goes; states {before} and {state} agree within {d:.1e} mm"
            );
            self.oracle.cursor = Some(state);
            self.commit(Before::Keep, Some(state), None);
            self.note(
                at,
                Outcome::Skipped,
                format!(
                    "the hole does not cut into any participant body: its bodies have no \
                     material where it goes; the file's history shows no change by it beyond \
                     the geometric tolerance ({d:.1e} mm)"
                ),
            );
            return;
        }
        let budget = self.time_to_try(self.options.item_time());
        let fresh = self.give_up(index).is_none();
        // The state before it, for the volume it changes itself (and its
        // faces, mitcad#138).
        let reference = expected.as_deref();
        let states = geometric::States {
            before: start,
            after: state,
        };
        // A combine on bodies that carry an earlier item's approximation:
        // only its decoded definition on them, its guesses (other targets,
        // tools and operations) on the state before it exactly below, where
        // they are as good (mitcad#181: on the near-coincident faces of
        // such bodies each boolean took 10–15 s, on the state's 0.2 s).
        let defer = carried > history::EXACT
            && start.is_some()
            && item.object_type() == Some("CombineFeature");
        self.defer_guesses = defer;
        self.kernel_failed = false;
        self.unbuilt_dressups = None;
        let mut tried = match refused_from {
            // Tried from there just now, on these bodies (its deviating
            // result, if one, is recorded on them).
            Some((own, e)) => {
                trace!(
                    "{name}: not tried from the state right before its last operation: the \
                     operations from state {own} are its own"
                );
                Err(e)
            }
            None => self.try_state(at, index, item, states, &target, reference, carried, budget),
        };
        self.defer_guesses = false;
        // Its state could not be rebuilt: nothing of the try is left
        // ([`Importer::try_state`]), and its definition is taken unchecked.
        if target.not_rebuilt() {
            self.unchecked(at, index, item, state);
            return;
        }
        // The bodies before it carry an earlier item's approximation, which
        // may keep it from matching: brought to the state before it exactly,
        // it is tried again (in half the time). So is a fillet or chamfer
        // the geometry kernel failed on the replay's bodies: the stored
        // state's edges are split otherwise, and a rounding that fails (or
        // crashes) on one builds on the other.
        // (So is any item one of whose definitions the kernel failed on
        // them, where none gave the state: an extrusion whose decoded cut
        // came out invalid, mitcad#325.)
        let kernel_failed = (matches!(&item.detail, Some(Detail::Fillet(_) | Detail::Chamfer(_)))
            && matches!(&tried, Err(e) if !e.starts_with(NOT_IN_HISTORY) && e != "nothing to try"))
            || (self.kernel_failed && tried.is_err());
        // (Not a rounding or bevel that failed in the file, whose
        // definitions were not evaluated: on the state exactly none gives
        // its state either, mitcad#5288.)
        let again = matches!(&tried, Err(e) if !halts(e) && e != failed_dressups::NOT_EVALUATED)
            && (carried > history::EXACT || kernel_failed)
            && self.give_up(index).is_none();
        // (Roundings or bevels none of which built a result: a retry that
        // keeps the bodies they act on is not made, mitcad#5498.)
        let unbuilt = self.unbuilt_dressups.take();
        if let (true, Some(s)) = (again, start) {
            // The bodies that match the state stay unless the user chose
            // otherwise (mitcad#283, `retry`); where every body is the
            // state's (a fillet or chamfer the kernel failed on them), the
            // choice is whether to replace them all.
            let retried = self.retry_on_state(
                at,
                s,
                &name,
                carried <= history::EXACT,
                unbuilt.as_ref(),
                &mut |this: &mut Self| {
                    this.try_state(
                        at,
                        index,
                        item,
                        states,
                        &target,
                        reference,
                        0.0,
                        this.time_to_try(this.options.item_time() / 2.0),
                    )
                },
            );
            match retried {
                Some(Ok(())) => tried = Ok(()),
                Some(Err(_)) => {}
                // (Not brought to the state: the guesses deferred are
                // tried on the bodies as they are after all.)
                None => {
                    if defer {
                        let budget = self.time_to_try(budget);
                        tried = self.try_state(
                            at, index, item, states, &target, reference, carried, budget,
                        );
                    }
                }
            }
        }
        let last_error = match tried {
            Ok(()) => return,
            Err(e) => e,
        };
        // A fillet or chamfer whose edge references the file itself loses:
        // the item keeps the geometry it had cached, so no definition of
        // its inputs rebuilds it.
        let last_error = match item
            .detail
            .as_ref()
            .and_then(features::lost_edge_references)
        {
            Some((lost, all)) if !halts(&last_error) => format!(
                "{lost} of its {all} edge references are lost in the file (the faces they name \
                 are not in the model where the item was made; it keeps the geometry it had \
                 before, so its inputs do not rebuild it); {last_error}"
            ),
            _ => last_error,
        };
        // An extrusion or revolution whose profile names curves its sketch
        // no longer has (mitcad#379): where no region of the sketch gives
        // the result the file stores, no profile in the file rebuilds it,
        // and the note says so and what is missing (mitcad#4649,
        // `stale_profiles`).
        let last_error = match item.detail.as_ref().and_then(features::profile_curves_gone) {
            Some((gone, all)) => stale_profiles::cause(gone, all, last_error),
            None => last_error,
        };
        // One whose profile no longer closes though its sketch has every
        // curve of it is broken in the design itself (mitcad#5112).
        let last_error = match &item.detail {
            Some(detail)
                if last_error.starts_with(NOT_IN_HISTORY) && self.profile_opened(index, detail) =>
            {
                trace!("{name}: {last_error}; {}", stale_profiles::OPENED);
                stale_profiles::OPENED.to_owned()
            }
            _ => last_error,
        };
        // A decoded definition that built a result off the file's: kept
        // parametric where the user chose so, else listed with the
        // fallback (mitcad#379).
        let deviation = if halts(&last_error) || self.recorded_deviation().is_none() {
            None
        } else if self.accept_deviation(at, index, item.name(), states, &last_error) {
            return;
        } else {
            self.deviation_now(index, item.name(), states, &last_error)
        };
        let last_error = self.cut_by_time_limit(index, last_error);
        if fresh {
            self.tried_in_vain(index, &last_error);
        }
        if !self.options.fallback {
            self.note(at, Outcome::Skipped, last_error);
            return;
        }
        // An operation that changed nothing in the file, which no definition
        // reproduces (each one changes the bodies or fails): the item
        // failed in the file and is skipped as a suppressed one is. Its
        // state is the items' before it; where a body of the replay differs
        // from it by more than the geometric tolerance, a base feature
        // brings that body to it (as after an approximate extrusion), so
        // that it does not reach the items after (sketches on its faces,
        // extents up to them); the bodies within the tolerance stay
        // (mitcad#285).
        // (Only an item whose definitions were tried: one not translated,
        // such as a base feature that brings no body, is skipped as before
        // where its state is the bodies'.)
        // An item that names an earlier item's operation has none of its
        // own: its state is that item's, whether or not a translation gave
        // definitions (mitcad#343: a chamfer whose edges the file kept only
        // in an older state).
        let shares = self.oracle.item_shares_operation(index);
        if shares || (self.oracle.item_unchanged(index) && self.defined.contains(&index)) {
            let failed = if shares {
                FAILED_IN_FILE_SHARED
            } else {
                FAILED_IN_FILE
            };
            trace!("{name}: {last_error}; {failed}");
            self.oracle.cursor = Some(state);
            self.commit(Before::Keep, Some(state), None);
            self.note(at, Outcome::Skipped, failed);
            self.placeholder(at);
            // An extrusion whose tool an earlier one's holds: a later
            // mirror of it mirrors that one's tool (mitcad#2711).
            if !shares && let Some(uid) = self.unchanged.failed(index) {
                trace!("{name}: its tool lies in {uid}'s");
            }
            let depth = self.doc.undo_depth();
            match self.fallback_to(state, None) {
                Ok(Some(uid)) => {
                    let base = self.doc.feature(uid).map(|f| f.name.clone());
                    self.base_warning(
                        uid,
                        format!(
                            "{} brings the bodies that differ to the file's state at {name}, \
                             which failed in the file",
                            base.unwrap_or_default()
                        ),
                    );
                }
                Ok(None) => {}
                Err(e) => {
                    trace!("{name}: its state did not come in exactly: {e}");
                    self.undo_to(depth);
                }
            }
            return;
        }
        // An item whose change in the file stays within the geometric
        // tolerance (a cut that shaves micrometres off a face its tool
        // grazes, which no definition reaches): the bodies as they are, at
        // the state before it, are its state too, carrying what the items
        // before them carried. Skipped, as where the bodies are its state
        // within the tolerance, so that no base feature takes an earlier
        // item's accepted deviation away (mitcad#343: corner faces of a
        // rounding 0.063 mm off reached a cut across components that cuts
        // nothing more in this one).
        if let Some(before) = states.before.filter(|&b| b < state)
            && self.pending.is_empty()
            && self.oracle.cursor == Some(before)
            && let Some(d) = self.change_within_tolerance(before, state)
        {
            trace!("{name}: {last_error}; states {before} and {state} agree within {d:.1e} mm");
            self.oracle.cursor = Some(state);
            self.commit(Before::Keep, Some(state), None);
            self.note(
                at,
                Outcome::Skipped,
                format!(
                    "{last_error}; the file's history shows no change by it beyond the geometric \
                     tolerance ({d:.1e} mm)"
                ),
            );
            return;
        }
        let label = self.report.items[at].name.clone();
        let depth = self.doc.undo_depth();
        // A derive of documents not at hand (mitcad#4016) has nothing to
        // derive from: the bodies the file stores for it are what it
        // brings, as for a derive of a design the file does not hold.
        let as_base = item
            .object_type()
            .and_then(stored_as_base)
            .or_else(|| {
                self.pasted_from_elsewhere
                    .contains(&index)
                    .then_some(FILE_PASTED_BODIES)
            })
            .or_else(|| {
                (item.object_type() == Some("DerivedContext")
                    && self.derive_documents_missing(item))
                .then_some(FILE_DERIVED_NOT_FOUND)
            });
        // A derive made in a version of its source design that is not at
        // hand, whose derive of the bodies at hand is not the file's state
        // (mitcad#4185): the bodies the file stores for it are what it
        // brought.
        let as_base = as_base.or_else(|| {
            derive::source_of_other_version(item).then_some(derive::FILE_DERIVED_IN_OTHER_VERSION)
        });
        // A derive whose documents are at hand only at another version than
        // the one the design used (mitcad#4035), whose bodies there are not
        // the file's: the version it derived is not at hand either, and the
        // bodies the file stores for it are what it brought.
        let as_base = as_base.or_else(|| {
            (item.object_type() == Some("DerivedContext") && self.derive_other_version(item))
                .then_some(FILE_DERIVED_OTHER_VERSION)
        });
        match self.fallback_to(state, Some(&label)) {
            Ok(Some(uid))
                if as_base.is_some()
                    && self.pending.is_empty()
                    && self.bases_made_with(uid) == 1 =>
            {
                let note = as_base.unwrap_or(FILE_BASE_FEATURE);
                // The file's own base feature (bodies without a history in
                // the file), or a derive of a design the file does not hold
                // (whose bodies the file keeps in the derive's base feature,
                // mitcad#3993): its stored bodies, in its component alone,
                // are its translation, not a stand-in.
                self.oracle.cursor = Some(state);
                self.report.items[at].features.push(uid.to_string());
                self.note(at, Outcome::Parametric, note);
                self.report.items[at].input_provenance = Some(InputProvenance::Read);
            }
            Ok(Some(uid)) => {
                self.oracle.cursor = Some(state);
                self.report.items[at].features.push(uid.to_string());
                self.note(at, Outcome::Fallback, last_error);
                if let Some(measured) = deviation {
                    self.list_deviation(at, measured);
                }
                // Items waiting since a state that was not rebuilt.
                let base = self.doc.feature(uid).map_or(label, |f| f.name.clone());
                for p in std::mem::take(&mut self.pending) {
                    let note = format!("{}; {}", p.reason, timeline_notes::in_fallback_of(&base));
                    self.note(p.report, Outcome::Fallback, note);
                    self.stands_in(uid, p.report);
                }
                self.stands_in(uid, at);
            }
            Ok(None) => {
                self.oracle.cursor = Some(state);
                self.commit(Before::Keep, Some(state), None);
                self.note(
                    at,
                    Outcome::Skipped,
                    format!("{last_error}; the file's history shows no change by it"),
                );
            }
            Err(e) => {
                self.undo_to(depth);
                self.note(at, Outcome::Skipped, format!("{last_error}; fallback: {e}"));
            }
        }
    }

    /// The candidates of an item with a known state (`states.after`, whose
    /// bodies are `target`, asked for when first needed) on the bodies as
    /// they are (`reference`: the state's before it, `states.before`, when
    /// rebuilt; `carried`: how far they are from it), for at most `budget`
    /// seconds: Ok when one gave the state (and was accepted), else why none
    /// did. Where the state turns out not to rebuild, nothing of the try is
    /// left (the document and what the try noted are as before it), and it
    /// fails with [`TARGET_NOT_REBUILT`]: the item is then taken unchecked,
    /// as when its state was asked for before its definitions (mitcad#701).
    #[allow(clippy::too_many_arguments)]
    fn try_state(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        states: geometric::States,
        target: &Target,
        reference: Option<&[Sig]>,
        carried: f64,
        budget: f64,
    ) -> Result<(), String> {
        if target.not_rebuilt() {
            return Err(TARGET_NOT_REBUILT.to_owned());
        }
        let depth = self.doc.undo_depth();
        let defined = self.defined.contains(&index);
        let untranslated = self.untranslated.clone();
        let kernel_failed = self.kernel_failed;
        let deviations = self.deviations.len();
        self.oracle.watch(Some(target.state));
        let tried = self.within(budget, |s| {
            s.try_state_in(at, index, item, states, target, reference, carried, budget)
        });
        // (Nothing was compared against it: whether it rebuilds.)
        self.target_sigs(target);
        self.oracle.watch(None);
        if target.not_rebuilt() {
            trace!(
                "{}: its state {} could not be rebuilt; nothing of the try is kept",
                item_name(item),
                target.state
            );
            self.undo_to(depth);
            if !defined {
                self.defined.remove(&index);
            }
            self.untranslated = untranslated;
            self.kernel_failed = kernel_failed;
            self.deviations.truncate(deviations);
            return Err(TARGET_NOT_REBUILT.to_owned());
        }
        tried
    }

    /// The solids of an item's own state ([`Target`]), asked for from the
    /// history now where they were not yet; None when the state cannot be
    /// rebuilt.
    fn target_sigs<'t>(&mut self, target: &'t Target) -> Option<&'t [Sig]> {
        target
            .sigs
            .get_or_init(|| {
                let kernel = self.doc.kernel();
                self.oracle.try_sigs(kernel, target.state)
            })
            .as_deref()
    }

    /// Leaves the time `spent` on a trace of the item out of its time (out
    /// of `clock` and the item's deadline) and out of the import's: a
    /// diagnosed item gets the time it has without the trace (mitcad#6282:
    /// the traces of its first misses took 57 of an extrusion's 60 seconds,
    /// and it fell back for want of time).
    fn leave_out_trace(&mut self, clock: &mut learn::Clock, spent: std::time::Duration) {
        clock.leave_out(spent);
        if let Some(deadline) = self.deadline.as_mut() {
            *deadline += spent;
        }
        self.started += spent;
    }

    /// Leaves the time building the item's own state took since the last
    /// call ([`history::Oracle::watch`]) out of the item's time: out of
    /// `clock` and the item's deadline (mitcad#701).
    fn leave_out_target_build(&mut self, clock: &mut learn::Clock) {
        let spent = self.oracle.take_watched();
        if spent.is_zero() {
            return;
        }
        trace!(
            "its state built in {:.2} s, left out of the item's time",
            spent.as_secs_f64()
        );
        clock.leave_out(spent);
        if let Some(deadline) = self.deadline.as_mut() {
            *deadline += spent;
        }
    }

    /// [`feasible`] against the item's own state ([`Target`]), which is
    /// asked for only where a candidate's prism bounds its change; None when
    /// the state cannot be rebuilt. (`nows`: the solids before the item the
    /// change is measured from, the file's state before it and the bodies
    /// before it, [`feasible_any`]; `volumes`: the changes the state asks
    /// for and the volumes of the bodies it keeps unchanged, once known.)
    fn feasible_for(
        &mut self,
        name: &str,
        candidates: Vec<Candidate>,
        target: &Target,
        nows: &[Vec<Sig>],
        volumes: &mut Option<Vec<(f64, f64)>>,
    ) -> Option<Vec<Candidate>> {
        if !candidates.iter().any(bounded) {
            return Some(candidates);
        }
        if volumes.is_none() {
            let target = self.target_sigs(target)?;
            let pairs = nows.iter().map(|now| state_change(target, now)).collect();
            *volumes = Some(pairs);
        }
        let changes = volumes.as_deref().unwrap_or_default();
        Some(feasible_any(name, candidates, changes))
    }

    #[allow(clippy::too_many_arguments)]
    fn try_state_in(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        states: geometric::States,
        target_state: &Target,
        reference: Option<&[Sig]>,
        carried: f64,
        budget: f64,
    ) -> Result<(), String> {
        let state = states.after;
        let name = item_name(item);
        let mut last_error = String::from("no definition gave the file's result");
        self.untranslated = None;
        self.missing_fonts.clear();
        self.unbuilt_dressups = None;
        // The volume the item adds or removes must be the file's too, not
        // only the bodies' measures (mitcad#121): from the bodies before it
        // to its state, once that is asked for.
        let start_sigs = self.current_sigs();
        let mut own_change: Option<Option<history::Change>> = None;
        let mut own_of_target = |target: &[Sig]| {
            *own_change.get_or_insert_with(|| {
                reference.and_then(|r| history::Change::new(r, &start_sigs, target))
            })
        };
        let mut started = self.clock();
        // A fillet's or chamfer's edge guesses one history state at a time;
        // an extrusion's decoded profiles before the other sets of regions
        // (mitcad#181; all at once for the learning dump, which keeps every
        // definition offered).
        let extrusion = matches!(&item.detail, Some(Detail::Extrude(_)));
        // A later pattern or mirror may need another profile definition
        // even when this extrusion gives its own state exactly. Keep those
        // alternatives available; body selections can also fall back to
        // feature copies when their decoded inputs do not give the state.
        let later_copies = extrusion
            && self
                .dump
                .timeline_items()
                .iter()
                .enumerate()
                .any(|(p, it)| {
                    it.index.unwrap_or(p as i64) > index
                        && matches!(
                            it.object_type(),
                            Some(
                                "CircularPatternFeature"
                                    | "RectangularPatternFeature"
                                    | "PathPatternFeature"
                                    | "MirrorFeature"
                            )
                        )
                });
        let mut guesses = match &item.detail {
            Some(Detail::Fillet(_) | Detail::Chamfer(_)) => Some(Guesses {
                own: Some(state),
                ..Guesses::default()
            }),
            // Sheet-metal corners, whose edges are found as a fillet's
            // (mitcad#211).
            Some(Detail::Other(m)) if is_corner(m) => Some(Guesses {
                own: Some(state),
                ..Guesses::default()
            }),
            Some(Detail::Extrude(_)) if self.learn.is_none() && !later_copies => {
                Some(Guesses::default())
            }
            // A hole's guesses after its decoded definitions (mitcad#719).
            Some(Detail::Hole(_)) if self.learn.is_none() && self.oracle.enabled => {
                Some(Guesses::default())
            }
            _ => None,
        };
        let clock = std::time::Instant::now();
        let translated = match self.give_up(index) {
            Some(reason) => Err(reason),
            None => self.translate_part(index, item, &mut guesses),
        };
        trace!(
            "{name}: translated in {:.2} s",
            clock.elapsed().as_secs_f64()
        );
        // Extrusions whose prism holds less than the state adds or
        // removes (or that change the volume the other way) are not tried;
        // they are left out before the likeliest are chosen. (The state is
        // asked for here only where such an extrusion is among them.) The
        // change is the file's own, from the state before the item where it
        // was rebuilt (mitcad#3108): the bodies before it may carry an
        // earlier item's difference within the tolerance, which on a large
        // body is several percent of a small item's change (47 mm³ of 1e-6
        // on a body of 47 000 cm³, against a cut of 938 mm³). The change
        // from the bodies before it counts too (mitcad#2966): the file's
        // state may hold material the replay's earlier items already took
        // away, which the file's change counts beside the item's own
        // ([`feasible_any`]).
        let mut now = vec![self.current_sigs()];
        if let Some(reference) = reference {
            now.insert(0, reference.to_vec());
        }
        let mut volumes = None;
        let mut translated = match translated {
            Ok(c) => match self.feasible_for(&name, c, target_state, &now, &mut volumes) {
                Some(c) => Ok(c),
                None => return Err(TARGET_NOT_REBUILT.to_owned()),
            },
            Err(e) => Err(e),
        };
        // (Decoded profiles that cannot make the change: the other sets.)
        while extrusion
            && matches!(&translated, Ok(c) if c.is_empty())
            && guesses.as_ref().is_some_and(|g| !g.done)
        {
            translated = match self.translate_part(index, item, &mut guesses) {
                Ok(c) => match self.feasible_for(&name, c, target_state, &now, &mut volumes) {
                    Some(c) => Ok(c),
                    None => return Err(TARGET_NOT_REBUILT.to_owned()),
                },
                Err(e) => Err(e),
            };
        }
        let translated = translated.map(|c| self.rank(c, state));
        let translated = translated.map(|mut c| {
            if self.defer_guesses {
                c.retain(|c| !c.guess);
            }
            c
        });
        // Where the translation, the prisms' bounds or the ranking built the
        // item's state, not in the item's time.
        self.leave_out_target_build(&mut started);
        match translated {
            Ok(c) if c.is_empty() => last_error = "nothing to try".to_owned(),
            Ok(mut candidates) => {
                self.defined.insert(index);
                // A rounding or bevel that failed in the file: none of its
                // definitions can give its state, so none is evaluated
                // (mitcad#5288, `failed_dressups`).
                if self.dressup_failed_in_file(index, item) {
                    trace!(
                        "{name}: {} definitions translated; {}",
                        candidates.len(),
                        failed_dressups::NOT_EVALUATED
                    );
                    return Err(failed_dressups::NOT_EVALUATED.to_owned());
                }
                // Its extrusion definitions, should it fail in the file
                // (mitcad#2711).
                self.unchanged
                    .keep_tried(index, candidates.iter().filter_map(|c| c.defs.last()));
                // The bodies a definition without participants changed:
                // limited to participants that include them it gives the
                // same result, which is not built again (on large bodies
                // each try takes seconds).
                // Ordered by body (mitcad#4939): the state's bodies below go
                // to a greedy pairing in this order, which a hash map's
                // per-process order would make differ from run to run where
                // two bodies are equally near.
                let before: BTreeMap<BodyUid, Sig> = self.current_bodies().into_iter().collect();
                // (Their shapes, for the faces of a change the volumes do not
                // settle.)
                let before_shapes = self.body_shapes();
                let mut changed_by: Vec<(Value, BTreeSet<String>)> = Vec::new();
                // The geometry kernel fails a fillet or chamfer of more
                // edges too (contour by contour, unless at a vertex): such
                // guesses are left out (`failed_edges`).
                let mut failed_dressups = failed_edges::FailedEdges::default();
                // Combines of the same bodies that gave bodies already (the
                // same solid whichever is the target).
                let mut combined: Vec<(String, BTreeSet<String>)> = Vec::new();
                let mut attempt = 0;
                // An extrusion that gives the state only approximately (a
                // set of regions next to the right one can come within the
                // tolerance, and the difference grows in later items), a
                // rounding, or a pattern without its fillets on the copies
                // where the one with them comes later ([`seeks_closer_at`]):
                // a few more definitions are tried for a closer one first.
                // (The candidate, its distance and the seconds it evaluated in.)
                let mut loose: Option<(usize, f64, f64)> = None;
                let mut closer_tries = 0;
                // The approximate one is held for its face counts only: a
                // later one that gives the state's face counts takes its
                // place (mitcad#5206, [`sliver_free_after`]).
                let mut faces_held = false;
                // The approximate one is a pattern or mirror without its
                // objects' fillets and chamfers on the copies: only the
                // definitions that repeat them are tried for a closer one
                // (mitcad#4274; the guesses between them do not use up
                // the tries).
                let mut dressed_only = false;
                // Misses traced (`MITCAD_IMPORT_TRACE_MISS`).
                let mut misses = 0;
                // Why the first of the decoded definitions failed, if it did:
                // the note's cause when the guesses after it only missed.
                let mut decoded_failure: Option<String> = None;
                // Whether the geometry kernel refused an extrusion's
                // definition read whole from the file
                // ([`read_extrusion_refused`], mitcad#6053).
                let mut read_refused = false;
                // Why the first decoded definition that built a result off
                // the file's was not taken (mitcad#1926).
                let mut decoded_deviation: Option<String> = None;
                // Why the first definition, a guess too, that built a result
                // off the file's was not taken: what a substitute font's
                // letters gave where a text's font is not installed
                // (mitcad#4196).
                let mut first_deviation: Option<String> = None;
                // The edges of a decoded rounding the kernel failed on: a
                // definition that builds on some of them is a deviating
                // result without the others (mitcad#379).
                let mut decoded_edges: Option<(Value, BTreeSet<String>)> = None;
                // Definitions cut short at their share of the time wait for
                // the second round.
                let mut turns = Turns::default();
                let mut second_round = false;
                let mut next = 0;
                // A definition not read from the item that gave the state
                // while a read one ranked before it had given way and was
                // still running (mitcad#3853): held, not taken, until the
                // read ones are done; taken then (`releasing`) only if none
                // of them gave the state. So which one is taken does not
                // depend on how fast the read one runs (the load of the
                // machine), as long as it ends within the item's time.
                let mut held: Option<usize> = None;
                let mut releasing: Option<usize> = None;
                // The item's error as in rank order, however many gave way
                // (mitcad#4880).
                let mut ranked = RankedError::default();
                // Whether a definition built a result, whatever came of it
                // (`unbuilt_dressups`, mitcad#5498).
                let mut built = false;
                // The definitions after the one evaluated, evaluated ahead
                // by workers (mitcad#95).
                let mut ahead = self.ahead();
                // A fillet's or chamfer's next edge guesses can be found
                // while a definition runs on a worker, for the workers with
                // nothing else to evaluate (mitcad#6804). They are among
                // `candidates` past the `listed` ones then (`early`), and
                // the item comes to them only where it would have looked for
                // them. (Not for the learning dump, which keeps every
                // definition offered.)
                let mut listed = candidates.len();
                let mut early = false;
                let dressup = matches!(&item.detail, Some(Detail::Fillet(_) | Detail::Chamfer(_)));
                if dressup
                    && self.report.items[at].exact_retry.is_some()
                    && let Some(a) = &mut ahead
                {
                    a.tried_before();
                }
                loop {
                    ranked.settle(&mut last_error);
                    // One that gave way and has ended with a result since
                    // goes before the next one (mitcad#6081).
                    let mut again = if second_round {
                        None
                    } else {
                        turns.take_ended(|k| ahead.as_mut().is_some_and(|a| a.ended_with_result(k)))
                    };
                    if again.is_none() && next == listed {
                        // A fillet's or chamfer's next edge guesses (the
                        // next history state's), as long as definitions are
                        // still tried.
                        let room = self.options.max_candidates.saturating_sub(listed);
                        // (An extrusion the file gives whole, which the
                        // kernel refused: no other regions or direction.)
                        if read_refused && let Some(g) = guesses.as_mut().filter(|g| !g.done) {
                            trace!(
                                "{name}: no other profiles tried: the definition read from the \
                                 file is the one the geometry kernel refused"
                            );
                            g.done = true;
                        }
                        let more = (early || guesses.as_ref().is_some_and(|g| !g.done))
                            && room > 0
                            && (loose.is_none() || closer_tries < LOOSE_RETRIES)
                            && !second_round;
                        if more {
                            if attempt >= self.options.max_attempts
                                || started.elapsed().as_secs_f64() > budget
                            {
                                last_error =
                                    format!("{last_error} (gave up after {attempt} attempts)");
                                break;
                            }
                            // (Found already, beside the definition before
                            // them: `early`.)
                            if !early {
                                let mut part = self
                                    .translate_part(index, item, &mut guesses)
                                    .unwrap_or_default();
                                // (An extrusion's other definitions: ranked as
                                // they would be among all, after the decoded.)
                                if extrusion {
                                    part = match self.feasible_for(
                                        &name,
                                        part,
                                        target_state,
                                        &now,
                                        &mut volumes,
                                    ) {
                                        Some(part) => part,
                                        None => return Err(TARGET_NOT_REBUILT.to_owned()),
                                    };
                                    part = self.rank(part, state);
                                }
                                part.truncate(room);
                                candidates.extend(part);
                                self.leave_out_target_build(&mut started);
                            }
                            early = false;
                            listed = candidates.len();
                        }
                        if next == listed {
                            // The first round is over: those that gave way.
                            second_round = true;
                            let remaining = budget - started.elapsed().as_secs_f64();
                            let k = match turns.again_or_going_on(remaining, |k| {
                                ahead.as_mut().is_some_and(|a| a.continuing(k))
                            }) {
                                Some(k) => k,
                                // The read definitions are done, none gave
                                // the state: the one held is taken now.
                                None => match held.take() {
                                    Some(h) => {
                                        trace!(
                                            "{name}: {} taken, as no read definition before it \
                                             gave the state",
                                            summary(&candidates[h])
                                        );
                                        releasing = Some(h);
                                        h
                                    }
                                    None => break,
                                },
                            };
                            again = Some(k);
                        }
                    }
                    let k = again.unwrap_or_else(|| {
                        next += 1;
                        next - 1
                    });
                    let c = &candidates[k];
                    let release = releasing == Some(k);
                    // While one is held, only the read definitions that wait
                    // are tried again: a definition not read ranked before
                    // the one held would not have been taken before it had
                    // they run in time (it gave way, the held one matched).
                    if held.is_some() && !read_definition(c) {
                        trace!(
                            "{name}: {} not tried again: one after it is held",
                            summary(c)
                        );
                        if let Some(a) = &mut ahead {
                            a.forget(k);
                        }
                        continue;
                    }
                    if loose.is_some() && !release {
                        if dressed_only && !ops::repeats_dressups(c) {
                            trace!(
                                "{name}: {} not tried: the closer definition looked for \
                                 repeats the fillets and chamfers on the copies",
                                summary(c)
                            );
                            if let Some(a) = &mut ahead {
                                a.forget(k);
                            }
                            continue;
                        }
                        if closer_tries >= LOOSE_RETRIES {
                            if held.is_some() {
                                // (The one held is taken next.)
                                turns.end_waiting();
                                if let Some(a) = &mut ahead {
                                    a.forget(k);
                                }
                                continue;
                            }
                            break;
                        }
                        closer_tries += 1;
                    }
                    // (Participants in another component take the feature
                    // there: not the same.)
                    if !release
                        && let Some((free, limited)) = participants_of(c)
                        && self.def_component(&free) == self.def_component(&c.defs[0])
                        && changed_by
                            .iter()
                            .any(|(d, changed)| *d == free && changed.is_subset(&limited))
                    {
                        trace!(
                            "{name}: {} gives what it gave without participants",
                            summary(c)
                        );
                        if let Some(a) = &mut ahead {
                            a.forget(k);
                        }
                        continue;
                    }
                    if again.is_none() && turns.waits_behind(&candidates, k) {
                        trace!(
                            "{name}: {} waits behind the same boolean, which gave way",
                            summary(c)
                        );
                        if let Some(a) = &mut ahead {
                            a.forget(k);
                        }
                        continue;
                    }
                    if !release && failed_dressups.fails_too(c) {
                        trace!("{name}: {} has the edges of one that failed", summary(c));
                        if let Some(a) = &mut ahead {
                            a.forget(k);
                        }
                        continue;
                    }
                    // (The one held gave its bodies itself.)
                    if !release
                        && let Some(bodies) = same_result_combine(c)
                        && combined.contains(&bodies)
                    {
                        trace!(
                            "{name}: {} gives what the same combine with another target gave",
                            summary(c)
                        );
                        if let Some(a) = &mut ahead {
                            a.forget(k);
                        }
                        continue;
                    }
                    // (The one held gave the state within the item's time
                    // already.)
                    if !release
                        && (attempt >= self.options.max_attempts
                            || started.elapsed().as_secs_f64() > budget)
                    {
                        if held.is_some() {
                            // The read definitions are out of time: the one
                            // held is taken next.
                            turns.end_waiting();
                            if let Some(a) = &mut ahead {
                                a.forget(k);
                            }
                            continue;
                        }
                        last_error = format!("{last_error} (gave up after {attempt} attempts)");
                        break;
                    }
                    attempt += 1;
                    let inner = self.doc.undo_depth();
                    let last = next == listed && !early && guesses.as_ref().is_none_or(|g| g.done);
                    let share = turns.share(budget, last, again.is_some());
                    let tried = crate::now();
                    // Those a later one may still need: within the
                    // attempts, and the closer definitions after a loose
                    // match.
                    let mut until = k + 1 + self.options.max_attempts.saturating_sub(attempt);
                    if loose.is_some() {
                        until = until.min(k + 1 + LOOSE_RETRIES.saturating_sub(closer_tries));
                    }
                    // The next edge guesses, found while this definition
                    // runs on its worker and another has nothing to evaluate.
                    let room = self.options.max_candidates.saturating_sub(listed);
                    if dressup
                        && !early
                        && again.is_none()
                        && !second_round
                        && loose.is_none()
                        && share.is_some()
                        && until > listed
                        && room > 0
                        && self.learn.is_none()
                        && guesses.as_ref().is_some_and(|g| !g.done)
                        && let Some(a) = &mut ahead
                        && self.start_guess(a, &candidates, k, item.name())
                        && self.spare_worker(a, listed, k)
                    {
                        let mut part = self
                            .translate_part(index, item, &mut guesses)
                            .unwrap_or_default();
                        part.truncate(room);
                        trace!(
                            "{name}: {} more definitions found while definition {} is evaluated",
                            part.len(),
                            k + 1
                        );
                        candidates.extend(part);
                        early = true;
                        self.leave_out_target_build(&mut started);
                    }
                    let c = &candidates[k];
                    // The one held is added again past the read ones' time:
                    // it gave the state within the item's time, and its
                    // results are in the document's cache.
                    let item_deadline = if release {
                        self.deadline.take()
                    } else {
                        self.deadline
                    };
                    if let Some(a) = &mut ahead {
                        a.earlier = if again.is_none() {
                            turns.first_waiting()
                        } else {
                            None
                        };
                    }
                    let mut evaluated = self.evaluate(
                        ahead.as_mut(),
                        &candidates,
                        k,
                        until,
                        index,
                        item.name(),
                        share,
                        again.is_some(),
                    );
                    self.deadline = item_deadline;
                    // One ranked before it that had given way has its
                    // result: that one now, then this one's wait again
                    // (it runs on on its worker, mitcad#6081).
                    if matches!(&evaluated.result, Err(e) if e == ahead::EARLIER_ENDED) {
                        trace!(
                            "{name}: {} waits: one ranked before it has ended",
                            summary(c)
                        );
                        attempt -= 1;
                        if loose.is_some() {
                            closer_tries -= 1;
                        }
                        next = k;
                        continue;
                    }
                    // (One that gave way and ended now was not cut short,
                    // and its error counts by its rank, mitcad#4880.)
                    if ended_on_its_own(&evaluated.result) {
                        turns.ended(k);
                    }
                    ranked.evaluated(k, &evaluated.result, &mut last_error);
                    let ran = evaluated.ran.unwrap_or_else(|| since(tried).as_secs_f64());
                    // The item's state, asked for once its first definition
                    // was evaluated, whatever came of it (mitcad#701): its
                    // building (or healing ahead) overlaps the evaluation,
                    // and the definitions after it, with the workers that
                    // evaluate them ahead, start as when it was asked for
                    // first.
                    let Some(target) = self.target_sigs(target_state) else {
                        return Err(TARGET_NOT_REBUILT.to_owned());
                    };
                    self.leave_out_target_build(&mut started);
                    let own = own_of_target(target);
                    match evaluated.result.clone() {
                        Ok(_) => {
                            built = true;
                            combined.extend(same_result_combine(c));
                            let clock = std::time::Instant::now();
                            let bodies = match &evaluated.bodies {
                                Some(bodies) => {
                                    let mut bodies = bodies.clone();
                                    self.corrected(&mut bodies);
                                    bodies
                                }
                                None => self.current_bodies(),
                            };
                            trace!("{name}: measured in {:.2} s", clock.elapsed().as_secs_f64());
                            if let [def] = c.defs.as_slice()
                                && def.get("participants").is_none()
                            {
                                let after: HashMap<BodyUid, Sig> = bodies.iter().copied().collect();
                                let changed = before
                                    .iter()
                                    .filter(|(uid, sig)| {
                                        !after.get(uid).is_some_and(|s| s.same(sig))
                                    })
                                    .map(|(uid, _)| uid.to_string())
                                    .collect();
                                changed_by.push((def.clone(), changed));
                            }
                            let current: Vec<Sig> = bodies.iter().map(|(_, s)| *s).collect();
                            // (Also without the bodies its join merged, or
                            // but for what the bodies before it carried,
                            // `judging.rs`.)
                            let matched =
                                self.match_state(&name, c, states, target, &bodies, carried);
                            let distance = matched.as_ref().map(|m| m.distance);
                            let own = match &matched {
                                Some(m) => m.own(own, reference, &before),
                                None => own,
                            };
                            let target: &[Sig] = match &matched {
                                Some(m) => m.target(target),
                                None => target,
                            };
                            // Its own change must be the file's; where the
                            // volumes do not settle that, its faces do, with
                            // the result in the document (mitcad#138).
                            let mut taken = geometric::Taken::default();
                            if matched.is_some() {
                                let off = history::own_difference(own, target, &current);
                                let loosely = loose_distance(distance, carried, c.tolerance());
                                // (Its faces are measured on the document's
                                // bodies: a result evaluated ahead whose
                                // faces are asked goes in first, mitcad#4959,
                                // mitcad#4965.)
                                // (So does a pattern's or mirror's, whose
                                // copies' places are checked on the
                                // document's bodies, mitcad#6249.)
                                if taken_in_before_its_check(evaluated.ahead(), off, loosely)
                                    || (evaluated.ahead() && ops::makes_copies(c))
                                {
                                    match self.take_over(index, c, item.name(), &evaluated) {
                                        Ok(uids) => {
                                            evaluated = ahead::Evaluated {
                                                result: Ok(uids),
                                                bodies: None,
                                                ran: evaluated.ran,
                                            };
                                        }
                                        Err(e) => {
                                            trace!("{name}: {} not taken over: {e}", summary(c));
                                            last_error = e;
                                            if halts(&last_error) {
                                                break;
                                            }
                                            continue;
                                        }
                                    }
                                }
                                let checked = self.change_check(
                                    &name,
                                    own_of(own, c),
                                    target,
                                    &current,
                                    &before_shapes,
                                    Some(states),
                                    loosely,
                                );
                                let checked = checked.and_then(|t| {
                                    self.copies_check(&name, c, &before_shapes, states)
                                        .map(|()| t)
                                });
                                match checked {
                                    Ok(t) => taken = t,
                                    Err(e) => {
                                        last_error = e;
                                        trace!(
                                            "{name}: {} -> its state {state}: {last_error}: {:?} \
                                             for {:?}",
                                            summary(c),
                                            short(&current),
                                            short(target)
                                        );
                                        // (For the user's choice to keep it,
                                        // mitcad#379.)
                                        let left = edges_left_out(decoded_edges.as_ref(), c);
                                        self.record_deviation(c, inner, left);
                                        decoded_deviation_seen(
                                            &mut decoded_deviation,
                                            c,
                                            &last_error,
                                        );
                                        if first_deviation.is_none() {
                                            first_deviation = Some(last_error.clone());
                                        }
                                        self.undo_to(inner);
                                        continue;
                                    }
                                }
                            }
                            // (Not for a difference the bodies before it
                            // carried: no definition comes closer. Nor for
                            // an extrusion, the first to come close, whose
                            // faces lie on its state within the geometric
                            // tolerance: no other set of regions comes
                            // closer than that, mitcad#658. Nor for a
                            // fillet or chamfer, the first to come close,
                            // whose faces were found on its state,
                            // [`settled_by_faces`], mitcad#4841; e.g. a
                            // fillet whose corners are the file's within
                            // 0.006 mm, off the state only by the file's
                            // own approximation of them, mitcad#4702.)
                            let settled = loose.is_none() && settled_by_faces(c, taken.on_state);
                            if settled
                                && let Some(d) = distance
                                && seeks_closer_at(&candidates[..listed], k)
                                && introduced(d, carried)
                            {
                                trace!(
                                    "{name}: {} -> its state {state} only within {d:.1e}, its faces \
                                     on it within the geometric tolerance: no closer definition \
                                     looked for",
                                    summary(c)
                                );
                            }
                            if let Some(d) = distance
                                && seeks_closer_at(&candidates[..listed], k)
                                && introduced(d, carried)
                                && loose.is_none_or(|(_, l, _)| closer(c, d, l))
                                && closer_tries < LOOSE_RETRIES
                                && !settled
                                && !(is_extrusion(c)
                                    && loose.is_none()
                                    && self.extrusion_on_state(
                                        (index, c, item.name()),
                                        &mut evaluated,
                                        &before_shapes,
                                        states,
                                        (own.as_ref(), &current),
                                    ))
                            {
                                trace!(
                                    "{name}: {} -> its state {state} only within {d:.1e}; \
                                     looking for a closer definition",
                                    summary(c)
                                );
                                loose = Some((k, d, ran));
                                dressed_only = !seeks_closer(c);
                                self.undo_to(inner);
                                continue;
                            }
                            // A set of regions with slivers that matches its
                            // state but not its face counts, the set without
                            // the slivers still to come (mitcad#5206: an
                            // extrusion whose profile took a triangle 1e-4 mm
                            // wide, 3e-6 mm², came within 5.6e-8 of its state
                            // with 18 faces against the file's 17, its plane
                            // split 0.095 mm from its end, so that the edge a
                            // chamfer after it named was not there): held,
                            // as an approximate match is, while the set
                            // without them is tried; that one is taken where
                            // it gives the state's face counts, else this
                            // one is.
                            if let Some(d) = distance
                                && loose.is_none()
                                && closer_tries < LOOSE_RETRIES
                                && face_counts_differ(&current, target)
                                && sliver_free_after(
                                    &candidates[..listed],
                                    k,
                                    self.sliver_profiles
                                        .get(&index)
                                        .map(Vec::as_slice)
                                        .unwrap_or_default(),
                                )
                            {
                                trace!(
                                    "{name}: {} -> its state {state} ({d:.1e}) with other face \
                                     counts: the set without its slivers is tried first",
                                    summary(c)
                                );
                                loose = Some((k, d, ran));
                                faces_held = true;
                                self.undo_to(inner);
                                continue;
                            }
                            if let Some(matched) = &matched
                                && loose.is_none_or(|(_, l, _)| {
                                    closer(c, matched.distance, l)
                                        || (faces_held && !face_counts_differ(&current, target))
                                })
                            {
                                let d = matched.distance;
                                // Not read from the item, while a read one
                                // ranked before it gave way and runs on: held
                                // for the second round, in which the read
                                // ones go first (mitcad#3853).
                                if !release
                                    && !read_definition(c)
                                    && turns.read_waits(&candidates, k)
                                {
                                    trace!(
                                        "{name}: {} -> its state {state} ({d:.1e}); held while a \
                                         read definition before it is still evaluated",
                                        summary(c)
                                    );
                                    held = Some(k);
                                    // (No more definitions in the first
                                    // round: none would be taken before it.)
                                    if let Some(a) = &mut ahead {
                                        for j in next..candidates.len() {
                                            a.forget(j);
                                        }
                                    }
                                    next = listed;
                                    second_round = true;
                                    self.undo_to(inner);
                                    continue;
                                }
                                // (Evaluated ahead: now into the document.)
                                let uids = match self.take_over(index, c, item.name(), &evaluated) {
                                    Ok(uids) => uids,
                                    Err(e) => {
                                        trace!("{name}: {} not taken over: {e}", summary(c));
                                        last_error = e;
                                        if halts(&last_error) {
                                            break;
                                        }
                                        continue;
                                    }
                                };
                                if let Err(e) = self.admit(&name, matched, state, &before, &bodies)
                                {
                                    trace!("{name}: {} -> {e}", summary(c));
                                    self.undo_to(inner);
                                    last_error = e;
                                    continue;
                                }
                                trace!("{name}: {} -> its state {state} ({d:.1e})", summary(c));
                                self.trace_face_counts(&name, &current, target, state);
                                self.dump_dressup_taken(index, item, c, Some(states));
                                self.oracle.cursor = Some(state);
                                self.report.history.matched += 1;
                                self.accepted(at, index, &uids, c, Some(true));
                                self.record_taken(at, taken);
                                self.loosely_matched(&name, d);
                                let later = &candidates[k + 1..listed];
                                self.after_match(at, index, item, c, later, state, d, carried);
                                return Ok(());
                            }
                            trace!(
                                "{name}: {} -> {:?}, its state {state}: {:?}",
                                summary(c),
                                short(&current),
                                short(target)
                            );
                            // (For the user's choice to keep it, mitcad#379.)
                            let left = edges_left_out(decoded_edges.as_ref(), c);
                            self.record_deviation(c, inner, left);
                            // (The note's cause: a decoded definition that
                            // built a result off the file's, not the failure
                            // of a guess tried after it; mitcad#5112: a
                            // revolve's note said only a guessed axis' "the
                            // axis is perpendicular to the sketch plane".)
                            decoded_deviation_seen(&mut decoded_deviation, c, NOT_IN_HISTORY);
                            // (Where it differs, in numbers: the traces of
                            // the first few misses.)
                            if tracing()
                                && misses < 3
                                && std::env::var_os("MITCAD_IMPORT_TRACE_MISS").is_some()
                                && self.take_over(index, c, item.name(), &evaluated).is_ok()
                            {
                                misses += 1;
                                let clock = crate::now();
                                self.trace_miss(&name, &before_shapes, states);
                                self.leave_out_trace(&mut started, since(clock));
                            }
                            self.undo_to(inner);
                            last_error = NOT_IN_HISTORY.to_owned();
                        }
                        Err(e) if halts(&e) => {
                            last_error = e;
                            break;
                        }
                        Err(e) if e == GAVE_WAY => {
                            trace!(
                                "{name}: {} gives way after {ran:.2} s, its share",
                                summary(c)
                            );
                            turns.cut_short(k, ran, true);
                        }
                        Err(e) => {
                            trace!("{name}: {} failed: {e}", summary(c));
                            self.dump_dressup_failure(index, item, c, &e, Some(states));
                            if e == OUT_OF_TIME {
                                turns.cut_short(k, ran, false);
                            }
                            failed_dressups.add(c, &e);
                            self.kernel_failed |= kernel_failure(&e);
                            read_refused |= extrusion && read_extrusion_refused(c, &e);
                            if (c.first || !c.guess) && decoded_edges.is_none() {
                                decoded_edges = dressup_edge_set(c);
                            }
                            if (c.first || !c.guess) && decoded_failure.is_none() {
                                decoded_failure = Some(e.clone());
                            }
                            last_error = e;
                        }
                    }
                }
                ranked.settle(&mut last_error);
                // The workers still evaluating are not needed.
                drop(ahead);
                // Roundings or bevels none of which built a result: the
                // bodies they act on, which a retry on the state exactly
                // must change for its definitions to give anything else
                // (mitcad#5498).
                if !built {
                    self.unbuilt_dressups = dressed_bodies(&candidates[..listed]);
                }
                // None closer: the approximate one.
                if let Some((k, _, ran)) = loose
                    && !halts(&last_error)
                {
                    // (Asked for already: the match was loose.)
                    let Some(target) = self.target_sigs(target_state) else {
                        return Err(TARGET_NOT_REBUILT.to_owned());
                    };
                    let own = own_of_target(target);
                    let c = &candidates[k];
                    let inner = self.doc.undo_depth();
                    // (Where the item's time went to the closer definitions
                    // tried after it, within a time of its own, from the
                    // seconds it took when it matched: under the item's
                    // time it was cut short at once, and the item fell back
                    // with its match in hand, mitcad#3765.)
                    let retaken = if self.past_deadline() {
                        let budget = loose_retake_seconds(ran);
                        trace!(
                            "{name}: {} taken within {budget:.1} s of its own",
                            summary(c)
                        );
                        self.within(budget, |s| s.try_candidate(index, c, item.name()))
                    } else {
                        self.try_candidate(index, c, item.name())
                    };
                    if let Ok(uids) = retaken {
                        // (Judged as when it matched, `judging.rs`: without
                        // the bodies its join merged, or by its bodies' faces
                        // where they carry an earlier difference beyond the
                        // tolerance, mitcad#6465.)
                        let start = judging::Start {
                            bodies: &before,
                            shapes: &before_shapes,
                            reference,
                        };
                        match self.judge_built(&name, c, states, target, own, &start, Some(carried))
                        {
                            Ok(judging::Judged { distance: d, taken }) => {
                                trace!("{name}: {} -> its state {state} ({d:.1e})", summary(c));
                                self.dump_dressup_taken(index, item, c, Some(states));
                                self.oracle.cursor = Some(state);
                                self.report.history.matched += 1;
                                self.accepted(at, index, &uids, c, Some(true));
                                self.record_taken(at, taken);
                                self.loosely_matched(&name, d);
                                self.after_match(at, index, item, c, &[], state, d, carried);
                                return Ok(());
                            }
                            Err(e) => {
                                trace!(
                                    "{name}: {} built again is not taken for its state {state}: {e}",
                                    summary(c)
                                );
                                last_error = e;
                            }
                        }
                        self.undo_to(inner);
                    }
                }
                // A pattern or mirror of extrusions that gave other
                // definitions' bodies too: with those definitions (not when
                // the item's time went to its definitions: each edit would
                // evaluate the same long definition again, mitcad#181).
                // (The state is asked for here where no definition was
                // evaluated.)
                if !halts(&last_error) && !self.past_deadline() {
                    let Some(target) = self.target_sigs(target_state) else {
                        return Err(TARGET_NOT_REBUILT.to_owned());
                    };
                    self.leave_out_target_build(&mut started);
                    let own = own_of_target(target);
                    let listed = &candidates[..listed];
                    if self.with_other_profiles(at, index, item, listed, target, own, states) {
                        return Ok(());
                    }
                }
                // A decoded definition that failed is the item's cause where
                // the definitions guessed after it only missed the state
                // (the census counted a cut the kernel built invalid as one
                // "not in the file's history", mitcad#325); so is one that
                // built a result off the file's (mitcad#1926).
                last_error = decoded_cause(last_error, decoded_failure, decoded_deviation);
                // Texts in fonts that are not installed: that is the cause,
                // with what the substitute's letters gave (mitcad#4196).
                last_error = missing_font_cause(&self.missing_fonts, first_deviation, last_error);
                // Which definition the time went to.
                if !halts(&last_error)
                    && let Some((_, note)) = turns.note(&candidates[..listed])
                {
                    last_error = format!("{last_error}; {note}");
                    self.definition_cut = true;
                    // (Cut short, the try shows nothing of the definitions
                    // it left: `own_operations_shown`, mitcad#5075.)
                    self.faces_refused = false;
                }
            }
            Err(e) => {
                trace!("{name}: {e}");
                self.untranslated = Some(e.clone());
                last_error = e;
            }
        }
        Err(last_error)
    }

    /// An item whose change the bodies hold already (a base feature before
    /// it brought them past it, or the stored design without a history):
    /// its first definition (`guesses` too) that builds and leaves the
    /// bodies as they are, accepted parametric. False when none does (the
    /// bodies unchanged).
    fn on_base(&mut self, at: usize, index: i64, item: &TimelineItem, guesses: bool) -> bool {
        let Ok(candidates) = self.translate(index, item) else {
            return false;
        };
        let before = self.current_sigs();
        let volume: f64 = before.iter().map(|s| s.volume.abs()).sum();
        let started = self.clock();
        let budget = self.time_to_try(self.options.item_time());
        let usable = candidates.iter().filter(|c| guesses || !c.guess);
        for c in usable.take(self.options.max_candidates) {
            if started.elapsed().as_secs_f64() > budget {
                break;
            }
            // A cut that clearly takes material from the bodies does not
            // leave them as they are: settled without evaluating it
            // (mitcad#4970, [`Importer::cut_takes_material`]).
            if timed_step("cuts' material on the bodies", || {
                self.cut_takes_material(c, volume)
            }) {
                trace!(
                    "{}: {} takes material from the bodies, not evaluated",
                    item_name(item),
                    summary(c)
                );
                continue;
            }
            let depth = self.doc.undo_depth();
            let uids = match self.try_candidate(index, c, item.name()) {
                Ok(uids) => uids,
                Err(e) if halts(&e) => break,
                Err(_) => continue,
            };
            let after = self.current_sigs();
            if history::bodies_distance(&before, &after).is_some_and(|(_, exact)| exact) {
                trace!(
                    "{}: {} leaves the bodies as they are",
                    item_name(item),
                    summary(c)
                );
                self.accepted(at, index, &uids, c, Some(true));
                let report = &mut self.report.items[at];
                let base = concat!(
                    "its change is in the bodies before it already ",
                    "(a base feature took them past it); it leaves them as they are"
                );
                report.note = Some(match report.note.take() {
                    Some(n) if !n.is_empty() => format!("{n}; {base}"),
                    _ => base.to_owned(),
                });
                return true;
            }
            self.undo_to(depth);
        }
        false
    }

    /// An item whose state could not be rebuilt: its first definition that
    /// builds is taken unchecked (a guess when there is nothing else); when
    /// none does, it waits for the next fallback.
    fn unchecked(&mut self, at: usize, index: i64, item: &TimelineItem, state: usize) {
        let name = item_name(item);
        trace!("{name}: its state {state} could not be rebuilt");
        self.oracle.cursor = Some(state);
        let unchecked = "not checked: its state in the file's history could not be rebuilt";
        let candidates = match self.give_up(index) {
            Some(reason) => Err(reason),
            None => self.translate(index, item),
        };
        let had_bodies = !crate::body_scope::bodies(self.doc).is_empty();
        let body_count = crate::body_scope::bodies(self.doc).len();
        let mut last = match candidates {
            Ok(candidates) => {
                let ordered = candidates
                    .iter()
                    .filter(|c| !c.guess)
                    .chain(candidates.iter().filter(|c| c.guess));
                let mut last = "nothing to try".to_owned();
                for c in ordered.take(self.options.max_candidates) {
                    let depth = self.doc.undo_depth();
                    match self.try_candidate(index, c, item.name()) {
                        // Unchecked, a definition that takes every body
                        // away is not kept: the file's part has bodies
                        // after it.
                        Ok(_) if had_bodies && crate::body_scope::bodies(self.doc).is_empty() => {
                            self.undo_to(depth);
                            last = "it would leave no bodies".to_owned();
                        }
                        // Nor a helix cut that splits a body: its hand and
                        // direction are guesses (the `.ipt` import's coils).
                        Ok(_)
                            if c.defs.last().is_some_and(|d| {
                                d["type"] == "helix" && d["operation"] == "cut"
                            }) && crate::body_scope::bodies(self.doc).len() > body_count =>
                        {
                            self.undo_to(depth);
                            last = "its cut would split a body".to_owned();
                        }
                        Ok(uids) => {
                            self.accepted(at, index, &uids, c, None);
                            let report = &mut self.report.items[at];
                            report.note = Some(match report.note.take() {
                                Some(n) if !n.is_empty() => format!("{n}; {unchecked}"),
                                _ => unchecked.to_owned(),
                            });
                            return;
                        }
                        Err(e) => {
                            let halt = halts(&e);
                            last = e;
                            if halt {
                                break;
                            }
                        }
                    }
                }
                last
            }
            Err(e) => e,
        };
        last = format!("{last}; {unchecked}");
        if self.options.preserve_history {
            self.failed(at, last);
        } else if self.options.fallback {
            self.pending.push(Pending {
                report: at,
                reason: last,
            });
            self.note(at, Outcome::Fallback, "");
        } else {
            self.note(at, Outcome::Skipped, last);
        }
    }

    /// The design's time limit is over: the remaining items take the file's
    /// bodies without trying definitions.
    fn out_of_time(&self) -> bool {
        self.past_time_limit()
    }

    /// The seconds a route of an item that starts now is tried for: its own
    /// (`own`: [`Options::item_time`] or a part of it), or what is left of
    /// the import's time limit (mitcad#6827: an item started just before the
    /// limit went on after it for its whole time, and for half of it again
    /// on the state before it).
    fn time_to_try(&self, own: f64) -> f64 {
        let left = self
            .options
            .time_limit
            .map_or(own, |t| t - since(self.started).as_secs_f64());
        own.min(left).max(0.0)
    }

    /// Why no definitions are tried for the item: the geometry kernel hung
    /// on it in an earlier try, the import was stopped or not asked for the
    /// item, its definitions gave no state in an earlier try, the process
    /// ran low on memory, or the time limit is over.
    fn give_up(&self, index: i64) -> Option<String> {
        let failed = || {
            self.options
                .failed_items
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, reason)| reason.clone())
        };
        if self.options.hung_items.contains(&index) {
            Some(HUNG.to_owned())
        } else if self.abandoned() || self.stopped(index) {
            Some(STOPPED.to_owned())
        } else if self.left_out(index) {
            Some(LEFT_OUT.to_owned())
        } else if let Some(reason) = failed() {
            Some(reason)
        } else if self.memory_low() {
            Some(LOW_MEMORY.to_owned())
        } else if self.out_of_time() {
            Some(TIME_LIMIT_REACHED.to_owned())
        } else {
            None
        }
    }

    /// [`Importer::translate`]; with `guesses` set, the next part of a
    /// fillet's or chamfer's candidates ([`Guesses`]).
    fn translate_part(
        &mut self,
        index: i64,
        item: &TimelineItem,
        guesses: &mut Option<Guesses>,
    ) -> Result<Vec<Candidate>, String> {
        self.guesses = guesses.take();
        let translated = self.translate(index, item);
        *guesses = self.guesses.take();
        translated
    }

    /// Why the item `index` failed whose definitions ended with `reason`:
    /// the import's time limit where that cut one of them short
    /// ([`Importer::time_to_try`]), not the item's own time. (Also where
    /// the reason is another definition's, [`Importer::definition_cut`]; a
    /// reason of an earlier try of the import, [`Options::failed_items`],
    /// stays.)
    fn cut_by_time_limit(&self, index: i64, reason: String) -> String {
        let cut = cut_short(&reason) || (self.definition_cut && !halts(&reason));
        let earlier = self.options.failed_items.iter().any(|(i, _)| *i == index);
        if cut && !earlier && (self.item_short || self.out_of_time()) {
            TIME_LIMIT_REACHED.to_owned()
        } else {
            reason
        }
    }

    /// The item's definitions were tried and gave no state, for `reason`
    /// (for a try run again, [`Options::failed_items`]; one the import's
    /// time limit cut short has not failed).
    fn tried_in_vain(&self, index: i64, reason: &str) {
        if !halts(reason)
            && reason != TIME_LIMIT_REACHED
            && let Some(p) = &self.options.progress
        {
            p.failed(index, reason);
        }
    }

    /// The history states the guesses for an item look at: the next `n`.
    pub(crate) fn lookahead(&self, n: usize) -> std::ops::Range<usize> {
        let from = self.oracle.next_index();
        from..self.lookahead_end(from + n)
    }

    /// Where a look ahead of the history's states that would end at `end`
    /// (exclusive) ends: at the last state, and at the state of the item
    /// being verified where the history names it. The states after an
    /// item's own are the later items' and tell nothing of its definitions,
    /// while building them costs seconds a state on large bodies (mitcad#658:
    /// an extrusion right before a pattern of 372 copies built two of the
    /// copies' states of 5 000 faces to probe its regions and rank its
    /// definitions, 7.6 s of its 7.7 s).
    fn lookahead_end(&self, end: usize) -> usize {
        let end = self.oracle.count().min(end);
        match self.own_state {
            Some(own) => end.min(own + 1),
            None => end,
        }
    }

    /// The import moves on (for the watchdog).
    pub(crate) fn tick(&self) {
        if let Some(p) = &self.options.progress {
            p.tick();
        }
    }

    /// The item's result (`bodies`, just added to those `start`) is part of
    /// a next state whose other bodies the pending items made in the same
    /// step: those come in by a base feature for them, and the item is
    /// accepted. Err: why not (its bodies are in no such state, or one it
    /// made is invalid, [`Options::validate`]).
    #[allow(clippy::too_many_arguments)]
    fn with_pending_bodies(
        &mut self,
        at: usize,
        index: i64,
        from: usize,
        uids: &[FeatureUid],
        c: &Candidate,
        start: &BTreeMap<BodyUid, Sig>,
        bodies: &[(BodyUid, Sig)],
    ) -> Result<(), String> {
        let missed = || Err(NOT_IN_HISTORY.to_owned());
        let current: Vec<Sig> = bodies.iter().map(|(_, s)| *s).collect();
        let kernel = self.doc.kernel();
        let before = match self.oracle.cursor {
            Some(q) => self.oracle.sigs(kernel, q),
            None => Vec::new(),
        };
        // The item must have changed something itself.
        if current.is_empty() || history::bodies_distance(&before, &current).is_some_and(|d| d.1) {
            return missed();
        }
        let span = self.pending.len() + 1;
        let Some(q) = self.oracle.find_superset(kernel, from, span, &current) else {
            return missed();
        };
        if let Some(why) = self.invalid_result(start, bodies) {
            return Err(why);
        }
        let depth = self.doc.undo_depth();
        let fallback = match self.fallback_to(q, None) {
            Ok(f) => f,
            Err(e) => {
                trace!(
                    "{}: pending bodies of state {q}: {e}",
                    self.report.items[at].name
                );
                self.undo_to(depth);
                return missed();
            }
        };
        // (The bodies that matched the state within the geometric tolerance
        // stayed, mitcad#285: the state within the matching tolerance.)
        let kernel = self.doc.kernel();
        let state = self.oracle.sigs(kernel, q);
        if history::bodies_distance(&state, &self.current_sigs()).is_none() {
            self.undo_to(depth);
            return missed();
        }
        trace!(
            "{}: {} -> state {q} with the pending items' bodies",
            self.report.items[at].name,
            summary(c)
        );
        let pending = std::mem::take(&mut self.pending);
        self.settle_fallback(pending, fallback);
        self.oracle.cursor = Some(q);
        self.report.history.matched += 1;
        self.accepted(at, index, uids, c, Some(true));
        Ok(())
    }

    /// Candidates in the order to try against the history: by how close
    /// their estimated volume change comes to a change of one of the next
    /// states, those without an estimate in their own order; those a
    /// proven rule decoded ([`Candidate::first`]) before all. At most
    /// `max_candidates`.
    fn rank(&mut self, mut candidates: Vec<Candidate>, from: usize) -> Vec<Candidate> {
        if candidates.iter().any(|c| c.predicted.is_some()) {
            let kernel = self.doc.kernel();
            let volume = |sigs: &[Sig]| sigs.iter().map(|s| s.volume).sum::<f64>();
            let now = volume(&self.current_sigs());
            let end = self.lookahead_end(from + 4);
            let changes: Vec<f64> = (from..end)
                .map(|q| volume(&self.oracle.sigs(kernel, q)) - now)
                .collect();
            let score = |c: &Candidate| match c.predicted {
                Some(p) => changes
                    .iter()
                    .map(|d| (p - d).abs() / d.abs().max(1e-6))
                    .fold(f64::INFINITY, f64::min),
                None => 0.5,
            };
            candidates.sort_by(|a, b| {
                b.first
                    .cmp(&a.first)
                    .then_with(|| score(a).total_cmp(&score(b)))
            });
        }
        candidates.truncate(self.options.max_candidates);
        self.learn_ranked(&candidates);
        candidates
    }

    /// The pending items are settled by `before`; `fallback` is the base
    /// feature it added.
    fn commit(&mut self, before: Before, base: Option<usize>, fallback: Option<FeatureUid>) {
        let pending = std::mem::take(&mut self.pending);
        match before {
            Before::Keep => {
                for p in pending {
                    let note = format!("{}; the file's history shows no change by it", p.reason);
                    self.note(p.report, Outcome::Skipped, note);
                }
            }
            Before::State(q) | Before::Exact(q, _) => {
                self.oracle.cursor = base.or(Some(q));
                self.settle_fallback(pending, fallback);
            }
        }
    }

    /// Reports pending items as replaced by a base feature.
    fn settle_fallback(&mut self, pending: Vec<Pending>, fallback: Option<FeatureUid>) {
        let base = fallback.and_then(|uid| {
            let name = self.doc.feature(uid)?.name.clone();
            Some((uid.to_string(), name))
        });
        let count = pending.len();
        for (i, p) in pending.into_iter().enumerate() {
            let note = if i + 1 == count {
                p.reason.clone()
            } else {
                format!(
                    "{}; {}",
                    p.reason,
                    timeline_notes::in_fallback_of(base.as_ref().map_or("", |b| b.1.as_str()))
                )
            };
            if i + 1 == count
                && let Some((uid, _)) = &base
            {
                self.report.items[p.report].features.push(uid.clone());
            }
            self.note(p.report, Outcome::Fallback, note);
            if let Some(uid) = fallback {
                self.stands_in(uid, p.report);
            }
        }
    }

    /// An item that could not be replayed.
    fn failed(&mut self, at: usize, reason: String) {
        // On the file's stored bodies: what is kept is decided after it.
        if self.preserve.trial.is_some() {
            return;
        }
        if self.options.preserve_history {
            self.keep_failed(at, reason);
            return;
        }
        if !self.options.fallback {
            self.note(at, Outcome::Skipped, reason);
            return;
        }
        if self.oracle.enabled {
            self.pending.push(Pending { report: at, reason });
            self.note(at, Outcome::Fallback, "");
            return;
        }
        // No history: the stored bodies stand in for the rest.
        let name = self.report.items[at].name.clone();
        match self.fallback_final(&name) {
            Ok(uid) => {
                self.at_final = true;
                self.report.items[at].features.push(uid.to_string());
                self.stands_in(uid, at);
                self.note(
                    at,
                    Outcome::Fallback,
                    format!("{reason}; replaced by the stored bodies"),
                );
            }
            Err(e) => self.note(at, Outcome::Skipped, format!("{reason}; fallback: {e}")),
        }
    }

    /// Replaces the replay's bodies that differ from history state `q` with
    /// that state's bodies, as one base feature named after the pending
    /// item. Ok(None) when nothing differs. The bodies that match the state
    /// within the geometric tolerance stay ([`Stay::Matching`], mitcad#285).
    pub(crate) fn fallback_to(
        &mut self,
        q: usize,
        name: Option<&str>,
    ) -> Result<Option<FeatureUid>, String> {
        self.fallback_to_as(q, name, Stay::Matching)
    }

    /// [`Importer::fallback_to`]; `stay`: which of the replay's solids stay
    /// ([`Stay`]; a retry on the state exactly keeps those that match it,
    /// mitcad#283).
    fn fallback_to_as(
        &mut self,
        q: usize,
        name: Option<&str>,
        stay: Stay<'_>,
    ) -> Result<Option<FeatureUid>, String> {
        if self.abandoned() {
            return Err(STOPPED.to_owned());
        }
        let kernel = self.doc.kernel();
        let state: Vec<(StoredBody<K::Shape>, Sig)> = self.oracle.state(kernel, q)?.to_vec();
        let sheets = self.oracle.sheets(kernel, q)?.to_vec();
        let sheets = self.design_sheets(sheets);
        let name = name.map(str::to_owned).or_else(|| {
            self.pending
                .last()
                .map(|p| self.report.items[p.report].name.clone())
        });
        // The items run on the state's bodies: their faces narrower than
        // the geometric tolerance are taken out first (mitcad#4822), unless
        // the replay is at its end.
        self.cleaning = !self.finishing;
        let replaced = self.replace_bodies_as(
            &state,
            &sheets,
            name.as_deref(),
            &format!("ASM history state {q}"),
            stay,
        );
        self.cleaning = false;
        replaced
    }

    /// Without a history: every body replaced by the stored design's.
    fn fallback_final(&mut self, name: &str) -> Result<FeatureUid, String> {
        let kernel = self.doc.kernel();
        let finals: Vec<(StoredBody<K::Shape>, Sig)> = self
            .oracle
            .final_bodies()?
            .into_iter()
            .filter_map(|b| {
                let s = Sig::of(kernel, &b.shape)?;
                Some((b, s))
            })
            .collect();
        if finals.is_empty() {
            return Err("the file stores no solid bodies".to_owned());
        }
        // Without a history the file's sheets are not told from the tools
        // and sketch faces its blobs also keep: solids only.
        self.replace_bodies(&finals, &[], Some(name), "stored design")?
            .ok_or_else(|| "the bodies are the stored ones already".to_owned())
    }

    /// The sheets of a history state that are bodies of the design
    /// (mitcad#1802): where the file's body records name the bodies of
    /// their blobs (the stream decoder's), a sheet no record names is a
    /// sketch's faces or a feature's tool the blob keeps beside the
    /// design's bodies (a reported design's fallbacks brought a sketch's
    /// profiles in as 11 flat surface bodies the light bulbs of its
    /// sketches could not hide); without body records every sheet counts.
    fn design_sheets(
        &self,
        sheets: Vec<(StoredBody<K::Shape>, SheetSig)>,
    ) -> Vec<(StoredBody<K::Shape>, SheetSig)> {
        let named: std::collections::HashSet<String> = self
            .dump
            .f3d
            .as_ref()
            .and_then(|f| f.appearance.as_ref())
            .and_then(|a| a.bodies.as_ref())
            .into_iter()
            .flatten()
            .filter_map(|b| Some(format!("{}#{}", b.blob.as_ref()?, b.record?)))
            .collect();
        if named.is_empty() {
            return sheets;
        }
        sheets
            .into_iter()
            .filter(|(b, _)| {
                // `blob#record`, or `blob#record#k` for a lump of it.
                let mut parts = b.source.splitn(3, '#');
                match (parts.next(), parts.next()) {
                    (Some(blob), Some(record)) => named.contains(&format!("{blob}#{record}")),
                    _ => true,
                }
            })
            .collect()
    }

    /// The stored bodies (`blob#record`) whose body records say the file
    /// took them out of the design (a removal; `removed`, mitcad#1802).
    pub(crate) fn out_of_design(&self) -> std::collections::HashSet<String> {
        self.dump
            .f3d
            .as_ref()
            .and_then(|f| f.appearance.as_ref())
            .and_then(|a| a.bodies.as_ref())
            .into_iter()
            .flatten()
            .filter(|b| b.removed == Some(true))
            .filter_map(|b| Some(format!("{}#{}", b.blob.as_ref()?, b.record?)))
            .collect()
    }

    /// The replay's sheets (surface bodies) with their signatures and
    /// components.
    fn current_sheets(&self) -> Vec<(BodyUid, SheetSig, ComponentUid)> {
        let kernel = self.doc.kernel();
        crate::body_scope::bodies(self.doc)
            .iter()
            .filter_map(|b| {
                let sig = SheetSig::of(kernel, b.shape)?;
                let c = self.doc.body_component(b.uid).unwrap_or(ComponentUid::ROOT);
                Some((b.uid, sig, c))
            })
            .collect()
    }

    /// Base features, one per component that changes: bodies of `target`
    /// not in the replay replace the replay's bodies not in `target` (a body
    /// that matches one of `target` within the geometric tolerance is in
    /// it, [`Stay::Matching`]: it was imported correctly, mitcad#285), in
    /// their components (a body in another component than the file's moves
    /// there). Returns the first. The state's `sheets` (surface bodies,
    /// which the history's matching leaves out) come in alike: those the
    /// replay lacks are added, the replay's the state lacks removed
    /// (mitcad#35).
    fn replace_bodies(
        &mut self,
        target: &[(StoredBody<K::Shape>, Sig)],
        sheets: &[(StoredBody<K::Shape>, SheetSig)],
        name: Option<&str>,
        source: &str,
    ) -> Result<Option<FeatureUid>, String> {
        self.replace_bodies_as(target, sheets, name, source, Stay::Matching)
    }

    /// [`Importer::replace_bodies`]; `stay`: which solids of the replay stay
    /// ([`Stay`]).
    fn replace_bodies_as(
        &mut self,
        target: &[(StoredBody<K::Shape>, Sig)],
        sheets: &[(StoredBody<K::Shape>, SheetSig)],
        name: Option<&str>,
        source: &str,
        stay: Stay<'_>,
    ) -> Result<Option<FeatureUid>, String> {
        Ok(self
            .replace_bodies_with(target, sheets, name, source, stay)?
            .map(|(uid, _)| uid))
    }

    /// [`Importer::replace_bodies_as`], with what it brought in and took
    /// out ([`report::ReplacedReport`]: the places of the `target` bodies
    /// brought in, the replay's bodies taken out, the sheets brought in),
    /// for the report of the last fallback (mitcad#3318).
    fn replace_bodies_with(
        &mut self,
        target: &[(StoredBody<K::Shape>, Sig)],
        sheets: &[(StoredBody<K::Shape>, SheetSig)],
        name: Option<&str>,
        source: &str,
        stay: Stay<'_>,
    ) -> Result<Option<(FeatureUid, report::ReplacedReport)>, String> {
        self.tick();
        let current: Vec<(BodyUid, Sig, ComponentUid)> = self
            .current_bodies()
            .into_iter()
            .map(|(uid, sig)| {
                let c = self.doc.body_component(uid).unwrap_or(ComponentUid::ROOT);
                (uid, sig, c)
            })
            .collect();
        let old_lineages = self.replay_lineages(&current);
        let matching;
        let stay = match stay {
            Stay::Matching => {
                matching = self.pair_within(target, &current, source);
                Stay::Paired(&matching)
            }
            other => other,
        };
        let mut used = vec![false; current.len()];
        type Bodies<'b, S> = Vec<(&'b StoredBody<S>, &'b Sig)>;
        let mut new: BTreeMap<ComponentUid, Bodies<'_, K::Shape>> = BTreeMap::new();
        // The places (from 1) of the target's bodies brought in.
        let mut brought: Vec<usize> = Vec::new();
        for (j, (body, sig)) in target.iter().enumerate() {
            let component = self.components.of_body(body.component);
            let staying = match stay {
                Stay::Same => (0..current.len()).find(|&i| {
                    !used[i]
                        && current[i].2 == component
                        && (current[i].1.same(sig) || self.same_as_cleaned(body, &current[i].1))
                }),
                // (Paired above.)
                Stay::Matching | Stay::Nothing => None,
                Stay::Paired(pairs) => pairs
                    .iter()
                    .find(|p| p.target == j)
                    .and_then(|p| current.iter().position(|c| c.0 == p.body))
                    .filter(|&i| !used[i]),
            };
            match staying {
                Some(i) => used[i] = true,
                None => {
                    brought.push(j + 1);
                    new.entry(component).or_default().push((body, sig));
                }
            }
        }
        let mut old: BTreeMap<ComponentUid, Vec<(BodyUid, Sig)>> = BTreeMap::new();
        for ((uid, sig, component), used) in current.iter().zip(&used) {
            if !used {
                old.entry(*component).or_default().push((*uid, *sig));
            }
        }
        // Sheets: added and removed, not paired with solids.
        let current_sheets = self.current_sheets();
        let mut kept = vec![false; current_sheets.len()];
        let mut new_sheets: BTreeMap<ComponentUid, Vec<&StoredBody<K::Shape>>> = BTreeMap::new();
        for (body, sig) in sheets {
            let component = self.components.of_body(body.component);
            match (0..current_sheets.len()).find(|&i| {
                !kept[i] && current_sheets[i].2 == component && current_sheets[i].1.same(sig)
            }) {
                Some(i) => kept[i] = true,
                None => new_sheets.entry(component).or_default().push(body),
            }
        }
        let mut old_sheets: BTreeMap<ComponentUid, Vec<BodyUid>> = BTreeMap::new();
        for ((uid, _, component), kept) in current_sheets.iter().zip(&kept) {
            if !kept {
                old_sheets.entry(*component).or_default().push(*uid);
            }
        }
        if new.is_empty() && old.is_empty() && new_sheets.is_empty() && old_sheets.is_empty() {
            return Ok(None);
        }
        if tracing() {
            // The sheets that did not pair, by area and centre (mitcad#3912).
            for (body, sig) in sheets {
                if new_sheets
                    .values()
                    .flatten()
                    .any(|b| std::ptr::eq(*b, body))
                {
                    trace!(
                        "{source}: the file's sheet {:.6} mm² at {:?} has no match",
                        sig.area, sig.center
                    );
                }
            }
            for ((_, sig, _), kept) in current_sheets.iter().zip(&kept) {
                if !kept {
                    trace!(
                        "{source}: the replay's sheet {:.6} mm² at {:?} has no match",
                        sig.area, sig.center
                    );
                }
            }
        }
        let swapped = report::ReplacedReport {
            bodies: brought,
            taken_out: old.values().map(Vec::len).sum::<usize>()
                + old_sheets.values().map(Vec::len).sum::<usize>(),
            sheets: new_sheets.values().map(Vec::len).sum(),
            ..report::ReplacedReport::default()
        };
        if tracing() {
            for (component, bodies) in &new {
                let sigs: Vec<Sig> = bodies.iter().map(|(_, s)| **s).collect();
                trace!("{source}: into {component}: {:?}", short(&sigs));
            }
            for (component, bodies) in &old {
                let sigs: Vec<Sig> = bodies.iter().map(|(_, s)| *s).collect();
                trace!("{source}: out of {component}: {:?}", short(&sigs));
            }
            for (component, sheets) in &new_sheets {
                trace!("{source}: {} sheets into {component}", sheets.len());
            }
            for (component, sheets) in &old_sheets {
                trace!("{source}: {} sheets out of {component}", sheets.len());
            }
        }
        let components: BTreeSet<ComponentUid> = new
            .keys()
            .chain(old.keys())
            .chain(new_sheets.keys())
            .chain(old_sheets.keys())
            .copied()
            .collect();
        let mut inputs = Vec::new();
        let mut cleaned: Vec<(StoredKey, usize)> = Vec::new();
        for component in components {
            let new = new.remove(&component).unwrap_or_default();
            let mut old = old.remove(&component).unwrap_or_default();
            let added_sheets = new_sheets.remove(&component).unwrap_or_default();
            let mut removed_sheets = old_sheets.remove(&component).unwrap_or_default();
            // Pair each new body with the old one the file keeps as the same
            // body (`StoredBody::lineage`: a split's original continues as
            // one of its pieces, and the file counts the others as the
            // split's new bodies), else with the nearest old one, so bodies
            // keep their identity where they can; sheets in order with
            // sheets.
            let mut replaces = Vec::new();
            let mut paired = Vec::new();
            let mut unpaired = Vec::new();
            let mut rest = Vec::new();
            for (body, sig) in &new {
                let same = body.lineage.and_then(|l| {
                    old.iter()
                        .position(|(uid, _)| old_lineages.get(uid) == Some(&l))
                });
                match same {
                    Some(i) => {
                        replaces.push(old.remove(i).0);
                        paired.push(*body);
                    }
                    None => rest.push((*body, *sig)),
                }
            }
            for (body, sig) in &rest {
                let nearest = old
                    .iter()
                    .enumerate()
                    .min_by(|a, b| {
                        let d = |s: &Sig| geom::distance(s.center, sig.center);
                        d(&a.1.1).total_cmp(&d(&b.1.1))
                    })
                    .map(|(i, _)| i);
                match nearest {
                    Some(i) => {
                        replaces.push(old.remove(i).0);
                        paired.push(*body);
                    }
                    None => unpaired.push(*body),
                }
            }
            for body in added_sheets {
                if removed_sheets.is_empty() {
                    unpaired.push(body);
                } else {
                    replaces.push(removed_sheets.remove(0));
                    paired.push(body);
                }
            }
            // Bodies are listed replacing ones first; while the items are to
            // run on them, with their faces narrower than the geometric
            // tolerance taken out (mitcad#4822).
            let mut ordered: Vec<ImportBody<K::Shape>> = Vec::new();
            for body in paired.iter().chain(&unpaired) {
                let shape = match self.cleaned_stored(body) {
                    Some((shape, faces)) => {
                        cleaned.push((StoredKey::of(body), faces));
                        shape
                    }
                    None => body.shape.clone(),
                };
                ordered.push(ImportBody {
                    name: body.name.clone(),
                    color: None,
                    shape,
                    face_colors: Vec::new(),
                });
            }
            // Removed bodies come after the replacing ones, when there are
            // no others (a base feature without bodies removes the bodies it
            // replaces); else by a base feature of their own.
            let removed: Vec<BodyUid> = old
                .iter()
                .map(|(uid, _)| *uid)
                .chain(removed_sheets)
                .collect();
            let alone = !unpaired.is_empty() && !removed.is_empty();
            if !alone {
                replaces.extend(removed.iter().copied());
            }
            let input_name = |inputs: &Vec<BaseInput<K::Shape>>| {
                if inputs.is_empty() {
                    name.filter(|n| !n.trim().is_empty()).map(str::to_owned)
                } else {
                    None
                }
            };
            inputs.push(BaseInput {
                name: input_name(&inputs),
                source: Some(format!("{} ({source})", self.report.label)),
                replaces,
                component: Some(component),
                ..BaseInput::new(ordered)
            });
            if alone {
                inputs.push(BaseInput {
                    name: None,
                    source: Some(format!("{} ({source})", self.report.label)),
                    replaces: removed,
                    component: Some(component),
                    ..BaseInput::new(Vec::new())
                });
            }
        }
        // The new Form bodies keep their control cages (mitcad#1365).
        self.attach_cages(&mut inputs);
        let label = name.map_or_else(|| "Add Base Feature".to_owned(), |n| format!("Add {n}"));
        let replaced: Vec<BodyUid> = inputs.iter().flat_map(|i| i.replaces.clone()).collect();
        let imported = match self.doc.add_base_features(&label, inputs.clone()) {
            Ok(i) => i,
            // The name is taken (the item was tried already): default name.
            Err(e) if e.to_string().contains("already named") => {
                inputs[0].name = None;
                self.doc
                    .add_base_features(&label, inputs)
                    .map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        };
        let uids: Vec<FeatureUid> = imported.iter().map(|i| i.feature.uid).collect();
        if let Some(e) = uids
            .iter()
            .find_map(|uid| self.doc.status(*uid).and_then(|s| s.error()))
        {
            let e = e.to_owned();
            self.doc.undo();
            return Err(e);
        }
        self.note_bases(&uids);
        // A body the file's replaced carries no accepted deviation any more
        // (mitcad#379).
        self.not_deviated(&replaced);
        // (A uid an undone base feature had may come again.)
        self.cleaned_bases.retain(|b| !uids.contains(&b.uid));
        if !cleaned.is_empty()
            && let Some(uid) = uids.first()
        {
            self.cleaned_bases.push(CleanedBase {
                uid: *uid,
                bodies: cleaned,
                // (The item being replayed is the report's last.)
                made_at: self.report.items.len().saturating_sub(1),
            });
        }
        Ok(uids.first().map(|uid| (*uid, swapped)))
    }

    /// `body`'s shape with its faces narrower than the geometric tolerance
    /// taken out, and how many, while a history state's bodies are brought
    /// in for the items to run on ([`Importer::cleaning`], mitcad#4822;
    /// `Kernel::clean_sliver_faces`). None when it has no such face, or
    /// they could not be taken out (it then comes in as the file stores
    /// it).
    fn cleaned_stored(&mut self, body: &StoredBody<K::Shape>) -> Option<(K::Shape, usize)> {
        let tolerance = self.options.geometric_tolerance;
        if !self.cleaning || tolerance <= 0.0 || !tolerance.is_finite() {
            return None;
        }
        let key = StoredKey::of(body);
        if let Some(known) = self.cleaned_bodies.get(&key) {
            return known.clone();
        }
        let cleaned = match self.doc.kernel().clean_sliver_faces(&body.shape, tolerance) {
            Ok(Some(cleaned)) => {
                trace!(
                    "{}: {} faces narrower than {tolerance} mm taken out\n{}",
                    body.source,
                    cleaned.faces,
                    cleaned.details.trim_end()
                );
                Some((cleaned.body, cleaned.faces))
            }
            Ok(None) | Err(KernelError::Unsupported(_)) => None,
            Err(e) => {
                trace!(
                    "{}: its faces narrower than {tolerance} mm stay: {e}",
                    body.source
                );
                None
            }
        };
        self.cleaned_bodies.insert(key, cleaned.clone());
        cleaned
    }

    /// Whether a replay body of measures `sig` is `body` as an earlier
    /// fallback brought it in, with its faces narrower than the geometric
    /// tolerance taken out (mitcad#4822): it then stays as the state's body
    /// when the bodies are brought to that state again, where the stored
    /// body, with those faces, would never be the same solid and would come
    /// in once more by another base feature.
    fn same_as_cleaned(&self, body: &StoredBody<K::Shape>, sig: &Sig) -> bool {
        if !self.cleaning {
            return false;
        }
        let Some(Some((shape, _))) = self.cleaned_bodies.get(&StoredKey::of(body)) else {
            return false;
        };
        Sig::of(self.doc.kernel(), shape).is_some_and(|cleaned| cleaned.same(sig))
    }

    /// The modelling item at `at` ran on bodies of a history state whose
    /// faces narrower than the geometric tolerance were taken out (base
    /// features still in the document that no item before it ran on,
    /// [`Importer::cleaned_bases`], mitcad#4822): its report says so. A
    /// base feature made while the item was replayed counts only where a
    /// feature the item made comes after it (its definition ran on the
    /// bodies it brought, as after a fallback for the items pending before
    /// it); its own fallback's, or one that brings the bodies to its state
    /// after its result, is the next item's.
    fn note_cleaned(&mut self, at: usize, object_type: Option<&str>) {
        // (Those undone stand for nothing.)
        let doc = &*self.doc;
        self.cleaned_bases.retain(|b| {
            doc.feature(b.uid)
                .is_some_and(|f| matches!(f.def, FeatureDef::Base(_)))
        });
        if !matches!(classify(object_type), Class::Geometry) || self.cleaned_bases.is_empty() {
            return;
        }
        let Some(report) = self.report.items.get(at) else {
            return;
        };
        if report.outcome == Outcome::Skipped {
            return;
        }
        // The timeline's order of the features (the report names them by
        // their uids).
        let order: HashMap<String, usize> = doc
            .features()
            .enumerate()
            .map(|(i, f)| (f.uid.to_string(), i))
            .collect();
        let last_own = report
            .features
            .iter()
            .filter_map(|uid| order.get(uid).copied())
            .max();
        let (ran_on, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.cleaned_bases)
            .into_iter()
            .partition(|b| {
                b.made_at < at
                    || last_own
                        .zip(order.get(&b.uid.to_string()))
                        .is_some_and(|(own, base)| own > *base)
            });
        self.cleaned_bases = later;
        // Each stored body's faces once: a second base feature that brings
        // the same state again (the bodies before the item, after a fallback
        // for an earlier one) holds the same cleaned bodies.
        let mut seen = std::collections::HashSet::new();
        let faces: usize = ran_on
            .iter()
            .flat_map(|b| &b.bodies)
            .filter(|(key, _)| seen.insert(key))
            .map(|(_, faces)| faces)
            .sum();
        let Some(report) = self.report.items.get_mut(at) else {
            return;
        };
        if faces == 0 {
            return;
        }
        report.cleaned_faces = Some(faces);
        let words = timeline_notes::stored_state_cleaned(faces);
        report.note = Some(match report.note.take() {
            Some(note) if !note.is_empty() => format!("{note}; {words}"),
            _ => words,
        });
    }

    /// The lineages (`StoredBody::lineage`) of the replay's bodies that are
    /// a body of the history state the replay is at (the cursor's): each
    /// that has one body of the state of its measures in its component.
    fn replay_lineages(
        &mut self,
        current: &[(BodyUid, Sig, ComponentUid)],
    ) -> HashMap<BodyUid, u64> {
        let mut out = HashMap::new();
        let Some(q) = self.oracle.cursor else {
            return out;
        };
        let kernel = self.doc.kernel();
        let Ok(state) = self.oracle.state(kernel, q) else {
            return out;
        };
        let state: Vec<(Sig, Option<u64>, Option<u64>)> = state
            .iter()
            .map(|(b, s)| (*s, b.component, b.lineage))
            .collect();
        for (uid, sig, component) in current {
            let fits: Vec<&(Sig, Option<u64>, Option<u64>)> = state
                .iter()
                .filter(|(s, c, _)| s.same(sig) && self.components.of_body(*c) == *component)
                .collect();
            if let [(_, _, Some(lineage))] = fits[..] {
                out.insert(*uid, *lineage);
            }
        }
        out
    }

    /// The end of the timeline: pending items take the last history state,
    /// and the bodies are compared with the stored design.
    fn finish(&mut self) {
        self.finishing = true;
        if !self.pending.is_empty() {
            trace!(
                "the file's last bodies for the {} items left",
                self.pending.len()
            );
            let pending = std::mem::take(&mut self.pending);
            let name = pending
                .last()
                .map(|p| self.report.items[p.report].name.clone());
            let result = match self.oracle.last() {
                Some(q) => self.fallback_to(q, name.as_deref()),
                None => Err("no history state".to_owned()),
            };
            match result {
                Ok(Some(uid)) => {
                    self.oracle.cursor = self.oracle.last();
                    self.settle_fallback(pending, Some(uid));
                }
                Ok(None) => {
                    for p in pending {
                        let note = format!("{}; the bodies are the file's without it", p.reason);
                        self.note(p.report, Outcome::Skipped, note);
                    }
                }
                Err(e) => {
                    for p in pending {
                        let note = format!("{}; fallback: {e}", p.reason);
                        self.note(p.report, Outcome::Skipped, note);
                    }
                }
            }
        }
        let history = &mut self.report.history;
        history.built = self.oracle.built;
        history.unbuilt = self.oracle.unbuilt();
        history.reached_end = self.oracle.enabled
            && self.oracle.cursor.is_some()
            && self.oracle.cursor == self.oracle.last();
        if let Some(p) = &self.options.progress {
            p.at(Progress::FINISHING);
        }
        // A stop from now on has nothing left to cut short.
        self.report_stop();
        self.report_left_out();
        self.release_memory();
        self.report_low_memory();
        // A kernel call that never returns, to test the watchdog with
        // (`mitcad-ffi` has another, `busy`).
        if self.options.compare
            && std::env::var_os("MITCAD_IMPORT_STALL").is_some_and(|v| v == "compare")
        {
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
        trace!("the final bodies to compare with the file's");
        self.compare_final();
        if self.abandoned() {
            return;
        }
        trace!("the final bodies compared");
        // The mesh bodies no item brought in (mitcad#1366): no comparison
        // takes a mesh.
        self.remaining_meshes();
        // The faces at each deviating result, to select (mitcad#379).
        self.deviation_faces();
        trace!("the faces at the deviations found");
        // Low on memory first while the file's bodies were built for the
        // comparison (an allocation failed in their healing, mitcad#132).
        if self.report.low_memory.is_none() {
            self.report_low_memory();
        }
    }

    /// Whether history state `q` keeps a body in another component than
    /// the replay does: the replay has the same body, but not in the
    /// component the state's blob belongs to (bodies of blobs whose
    /// component is not known are left out).
    fn bodies_elsewhere(&mut self, q: usize) -> bool {
        let kernel = self.doc.kernel();
        let Ok(state) = self.oracle.state(kernel, q).map(<[_]>::to_vec) else {
            return false;
        };
        let current: Vec<(Sig, ComponentUid)> = self
            .current_bodies()
            .into_iter()
            .map(|(uid, sig)| {
                let c = self.doc.body_component(uid).unwrap_or(ComponentUid::ROOT);
                (sig, c)
            })
            .collect();
        state.iter().any(|(body, sig)| {
            let Some(component) = self.components.known_body(body.component) else {
                return false;
            };
            let same: Vec<ComponentUid> = current
                .iter()
                .filter(|(s, _)| s.same(sig))
                .map(|(_, c)| *c)
                .collect();
            !same.is_empty() && !same.contains(&component)
        })
    }

    /// Whether a stored body has no body like it in its component in the
    /// replay (the replay put it into another one).
    fn components_differ(&self, finals: &[(StoredBody<K::Shape>, Sig)]) -> bool {
        let current: Vec<(Sig, ComponentUid)> = self
            .current_bodies()
            .into_iter()
            .map(|(uid, sig)| {
                let c = self.doc.body_component(uid).unwrap_or(ComponentUid::ROOT);
                (sig, c)
            })
            .collect();
        finals.iter().any(|(body, sig)| {
            let component = self.components.of_body(body.component);
            !current
                .iter()
                .any(|(s, c)| *c == component && s.matches(sig))
        })
    }

    /// The bodies stored in the file against the replay, and a last fallback
    /// where they differ.
    fn compare_final(&mut self) {
        let finals = match self.oracle.final_bodies() {
            Ok(f) => f,
            Err(e) => {
                self.report.warnings.push(format!("stored bodies: {e}"));
                return;
            }
        };
        trace!("the file's final bodies built: {}", finals.len());
        // Given up by the watchdog while they were built (mitcad#71).
        if self.abandoned() {
            return;
        }
        // The bodies the file took out of the design, which their blobs
        // still hold, are not the design's (mitcad#1802).
        let out = self.out_of_design();
        let kernel = self.doc.kernel();
        let finals: Vec<(StoredBody<K::Shape>, Sig)> = finals
            .into_iter()
            .filter(|b| !out.contains(stored_record(&b.source)))
            .filter_map(|b| {
                let s = Sig::of(kernel, &b.shape)?;
                Some((b, s))
            })
            .collect();
        // The last history state's sheets (without a history the file's
        // sheets are not told from the tools its blobs keep).
        let sheets: Vec<(StoredBody<K::Shape>, SheetSig)> = match self.oracle.last() {
            Some(q) => self
                .oracle
                .sheets(kernel, q)
                .map(<[_]>::to_vec)
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let sheets = self.design_sheets(sheets);
        if finals.is_empty() && sheets.is_empty() {
            return;
        }
        let solids_differ = !history::same_bodies(
            &finals.iter().map(|(_, s)| *s).collect::<Vec<_>>(),
            &self.current_sigs(),
        ) || self.components_differ(&finals);
        // (Both sides' measures where they differ, before the stored bodies
        // replace the replay's, mitcad#5499.)
        if solids_differ {
            trace!(
                "comparing the final bodies: stored {:?}, replayed {:?}",
                finals.iter().map(|(_, s)| *s).collect::<Vec<_>>(),
                self.current_sigs()
            );
        }
        let sheets_differ = self.sheets_differ(&sheets);
        // What the last fallback brought in, for the replay's result
        // (mitcad#3318): the bodies compared below are then the file's own.
        let mut swapped: Option<report::ReplacedReport> = None;
        if (solids_differ || sheets_differ) && self.options.falls_back() && !self.at_final {
            let replayed = crate::body_scope::bodies(self.doc).len();
            let replaced = self.replace_bodies_with(
                &finals,
                &sheets,
                Some("Stored bodies"),
                "stored design",
                Stay::Matching,
            );
            let replaced = match replaced {
                Ok(Some((uid, mut what))) => {
                    what.nothing_replayed = replayed == 0;
                    swapped = Some(what);
                    Ok(Some(uid))
                }
                Ok(None) => Ok(None),
                Err(e) => Err(e),
            };
            match replaced {
                Ok(Some(uid)) if replayed == 0 => self.base_warning(
                    uid,
                    format!("nothing replayed: the file's bodies come in as they are ({uid})"),
                ),
                Ok(Some(uid)) if !solids_differ => self.base_warning(
                    uid,
                    format!("{uid} brings in the file's surface bodies as they are stored"),
                ),
                Ok(Some(uid)) => self.base_warning(
                    uid,
                    format!(
                        "the replay differs from the stored design; {uid} replaces the bodies \
                         that differ"
                    ),
                ),
                Ok(None) => {}
                Err(e) => self
                    .report
                    .warnings
                    .push(format!("the replay differs from the stored design: {e}")),
            }
        }
        // Given up by the watchdog while the stored bodies came in: what
        // it made is dropped, its memory freed before the next try starts
        // (mitcad#2085).
        if self.abandoned() {
            return;
        }
        // Over the time limit, stopped or low on memory: volumes only.
        let compare = self.options.compare
            && !self.out_of_time()
            && self.report.stopped.is_none()
            && !self.memory_low();
        let progress = self.options.progress.clone();
        let tick = move || {
            if let Some(p) = &progress {
                p.tick();
            }
        };
        let components: Vec<ComponentUid> = finals
            .iter()
            .map(|(b, _)| self.components.of_body(b.component))
            .collect();
        // The trace's cuts of bodies that differ stop as a tried definition
        // does, and also when memory gets tight (mitcad#4793): each stop
        // with its words (mitcad#5394).
        let mut cuts = refs::TraceCuts::new(self.trace_cut_stops());
        trace!("comparing the final bodies (solids differ: {solids_differ})");
        // (The comparison's times take the time scale of a slower
        // machine's tests as the item times do, mitcad#2683.)
        self.report.bodies = refs::compare_bodies(
            self.doc,
            &finals,
            &components,
            refs::CompareBodies {
                surfaces: compare,
                many_faces: self.options.compare_many_faces,
            },
            &tick,
            &mut cuts,
            self.options.scale_of_time(),
        );
        trace!("the final bodies' rows made");
        // The rows of the stored bodies the last fallback brought in say so:
        // they match the file's because they are its own (mitcad#3318).
        if let Some(what) = swapped {
            for &place in &what.bodies {
                if let Some(body) = self.report.bodies.get_mut(place - 1) {
                    body.stored = true;
                }
            }
            self.report.replaced = Some(what);
        }
        let matched: Vec<String> = self
            .report
            .bodies
            .iter()
            .filter_map(|b| b.mitcad.clone())
            .collect();
        // Sheets are not compared: they are the file's stored ones.
        let kernel = self.doc.kernel();
        self.report.extra_bodies = crate::body_scope::bodies(self.doc)
            .iter()
            .filter(|b| !matched.iter().any(|m| m.starts_with(&b.uid.to_string())))
            .filter(|b| SheetSig::of(kernel, b.shape).is_none())
            // (Mesh bodies are the file's own, mitcad#1366.)
            .filter(|b| !matches!(kernel.body_kind(b.shape), Ok(mitcad_model::BodyKind::Mesh)))
            .map(|b| format!("{} {}", b.uid, b.name))
            .collect();
        // Never silently (mitcad#1175): final bodies that are not those
        // stored in the file, also within the replay's matching tolerance.
        if let Some(warning) = self.report.body_differences() {
            self.report.warnings.push(warning);
        }
    }

    /// Whether the replay's sheets are not the state's `sheets` (each the
    /// same in the same component).
    fn sheets_differ(&self, sheets: &[(StoredBody<K::Shape>, SheetSig)]) -> bool {
        let current = self.current_sheets();
        if current.len() != sheets.len() {
            return true;
        }
        let mut used = vec![false; current.len()];
        !sheets.iter().all(|(body, sig)| {
            let component = self.components.of_body(body.component);
            match (0..current.len())
                .find(|&i| !used[i] && current[i].2 == component && current[i].1.same(sig))
            {
                Some(i) => {
                    used[i] = true;
                    true
                }
                None => false,
            }
        })
    }
}

/// Runs `f` on the document under `monitor` (None: its own).
fn interruptible<K: Kernel, T>(
    doc: &mut Document<K>,
    monitor: Option<&Arc<RecomputeMonitor>>,
    f: impl FnOnce(&mut Document<K>) -> T,
) -> T {
    let Some(monitor) = monitor else {
        return f(doc);
    };
    let before = doc.monitor().cloned();
    doc.set_monitor(Some(Arc::clone(monitor)));
    let result = f(doc);
    doc.set_monitor(before);
    result
}

/// A kernel operation that ran out of memory (`error`, mitcad#80): the
/// process is low on memory (`tells`), or, for a worker's operation, which
/// is evaluated again on the import's thread, the failed allocation the
/// memory guard counts is named by it ([`Progress::name_failed_allocation`]).
fn out_of_memory(progress: Option<&Progress>, tells: bool, error: &str) {
    if KernelError::is_out_of_memory(error)
        && let Some(p) = progress
    {
        let memory = format!("a geometry kernel operation ran out of memory ({error})");
        if tells {
            p.low_memory(&memory);
        } else {
            p.name_failed_allocation(&memory);
        }
    }
}

/// Adds a feature from its JSON definition to the document (see
/// [`Importer::add`]), in the component its references give.
#[doc(hidden)]
pub fn add<K: Kernel>(
    doc: &mut Document<K>,
    def: &Value,
    name: Option<&str>,
    adding: &Adding<'_>,
) -> Result<FeatureUid, String> {
    let target = def_component(doc, def, adding.component);
    let mut def = def.clone();
    solid_participants(doc, &mut def, target)?;
    add_in(doc, &def, name, target, adding)
}

/// Adds a feature from its JSON definition to `target` (see
/// [`Importer::add_in`]).
fn add_in<K: Kernel>(
    doc: &mut Document<K>,
    def: &Value,
    name: Option<&str>,
    target: ComponentUid,
    adding: &Adding<'_>,
) -> Result<FeatureUid, String> {
    if let Some(p) = adding.progress {
        p.tick();
    }
    // Items may have no name (the decoder's unknown ones).
    let name = name.filter(|n| !n.trim().is_empty());
    let component = Some(target);
    let def = def.clone();
    let def: FeatureDef<ValueInput> =
        serde_json::from_value(def).map_err(|e| format!("definition: {e}"))?;
    let monitor = adding.monitor.as_ref();
    // (A worker's definition that ran out of memory is evaluated again on
    // the import's thread: the import is told by that one; a worker's only
    // names a failed allocation the memory guard saw, out_of_memory.)
    let (progress, tells) = (adding.progress, adding.memory);
    let added = match interruptible(doc, monitor, |doc| {
        doc.add_feature_to(&def, name, component)
    }) {
        Ok(added) => added,
        // A name Mitcad already uses: take the default one.
        Err(e) if name.is_some() && e.to_string().contains("already named") => {
            interruptible(doc, monitor, |doc| {
                doc.add_feature_to(&def, None, component)
            })
            .map_err(|e| e.to_string())
            .inspect_err(|e| out_of_memory(progress, tells, e))?
        }
        Err(e) => {
            let e = e.to_string();
            out_of_memory(progress, tells, &e);
            return Err(e);
        }
    };
    if let Err(error) = body_scope::unchanged(doc) {
        doc.undo();
        return Err(error);
    }
    match doc.status(added.uid).and_then(|s| s.error()) {
        None => Ok(added.uid),
        // (Kept to be repaired, mitcad#7372.)
        Some(_) if adding.keep_failed => Ok(added.uid),
        Some(error) => {
            let error = error.to_owned();
            doc.undo();
            out_of_memory(progress, tells, &error);
            Err(error)
        }
    }
}

/// A join, cut or intersection without participants works on every
/// body of its component, the file's sheets brought in as stored bodies
/// too ([`Importer::replace_bodies`]), while the file's solid operations
/// leave sheets alone: where the component holds sheets or pre-existing
/// bodies outside this import, its imported solids become the participants
/// (mitcad#35, #624).
fn solid_participants<K: Kernel>(
    doc: &Document<K>,
    def: &mut Value,
    component: ComponentUid,
) -> Result<(), String> {
    let kind = def["type"].as_str().unwrap_or_default();
    let combines = match kind {
        "hole" | "rib" | "web" => true,
        "extrude" | "revolve" | "sweep" | "loft" | "pipe" | "helix" | "coil" | "box"
        | "cylinder" | "sphere" | "torus" => {
            matches!(
                def["operation"].as_str(),
                Some("join" | "cut" | "intersect")
            )
        }
        _ => false,
    };
    if !combines || def.get("participants").is_some() {
        return Ok(());
    }
    let kernel = doc.kernel();
    let mut solids = Vec::new();
    let mut sheets = false;
    for b in crate::body_scope::bodies(doc) {
        if doc.body_component(b.uid).unwrap_or(ComponentUid::ROOT) != component {
            continue;
        }
        if SheetSig::of(kernel, b.shape).is_some() {
            sheets = true;
        } else {
            solids.push(b.uid.to_string());
        }
    }
    let protected = body_scope::protected_in(doc, component);
    if protected && solids.is_empty() {
        // An initial Join with no imported target is a new body. An empty
        // participants array would mean every body, including the receiver's.
        if def["operation"] == "join" {
            def["operation"] = serde_json::json!("new_body");
        } else {
            return Err("the operation has no solid body in this import".to_owned());
        }
    } else if (sheets || protected) && !solids.is_empty() {
        def["participants"] = serde_json::json!(solids);
    }
    Ok(())
}

/// The component a definition goes into: that of the bodies, sketches
/// and construction geometry it names when they agree, else the item's
/// (`component`: a feature works on its component's bodies, and the
/// history may tell another component than the one the item was given).
pub fn def_component<K: Kernel>(
    doc: &Document<K>,
    def: &Value,
    component: ComponentUid,
) -> ComponentUid {
    // A combine with tools of other components (mitcad#104) goes where its
    // target is.
    if def["type"] == "combine"
        && def
            .get("tool_links")
            .is_some_and(|l| l.as_object().is_some_and(|m| !m.is_empty()))
        && let Some(c) = def["target"]
            .as_str()
            .and_then(|t| t.parse::<BodyUid>().ok())
            .and_then(|b| doc.body_component(b))
    {
        return c;
    }
    // A derive (mitcad#324) copies the bodies of other components into the
    // item's.
    if def["type"] == "derive" {
        return component;
    }
    // A sketch on another component's face or with projections of other
    // components' geometry (mitcad#225): the linked bodies are not its
    // component's.
    if def["type"] == "sketch"
        && (def.get("plane_link").is_some()
            || def["projections"]
                .as_array()
                .is_some_and(|p| p.iter().any(|p| p.get("link").is_some())))
    {
        return component;
    }
    // So does a split with tools of other components: where the split
    // bodies are.
    if def["type"] == "split_body"
        && def
            .get("tool_links")
            .is_some_and(|l| l.as_object().is_some_and(|m| !m.is_empty()))
        && let Some(c) = def["bodies"]
            .as_array()
            .and_then(|b| b.first())
            .and_then(Value::as_str)
            .and_then(|t| t.parse::<BodyUid>().ok())
            .and_then(|b| doc.body_component(b))
    {
        return c;
    }
    // A pattern or a mirror of features that are in the item's component
    // stays with them (W-927): an axis or a plane on another component's
    // body took it into that component, where the copies reach no body of
    // the features' own or make bodies in the wrong component. Here the
    // model refuses that reference, and the import tries its next definition
    // (a rectangular pattern's along the file's vectors).
    if def["objects"]["type"] == "features"
        && let Some(features) = def["objects"]["features"].as_array()
        && !features.is_empty()
        && features.iter().all(|f| {
            f.as_str()
                .and_then(|t| t.parse::<FeatureUid>().ok())
                .and_then(|uid| doc.feature(uid))
                .is_some_and(|f| f.component == component)
        })
    {
        return component;
    }
    // A sweep along another component's body (mitcad#161) goes where its
    // profile is: the linked bodies do not count; nor do those an
    // extrusion's objects are on, nor the bodies of other components' faces
    // a construction plane is made from (mitcad#389: it went into that
    // component, where its link's target does not lead).
    let linked: BTreeSet<String> = match (def.get("body_links"), def.get("object_links")) {
        (Some(Value::Object(links)), _) if def["type"] == "sweep" => {
            links.keys().cloned().collect()
        }
        (_, Some(Value::Object(links))) if def["type"] == "extrude" => {
            links.keys().cloned().collect()
        }
        _ => match def.get("links") {
            // Nor the bodies of other components' faces a primitive stands
            // on (mitcad#4306).
            Some(Value::Object(links))
                if matches!(
                    def["type"].as_str(),
                    Some("construction_plane" | "box" | "cylinder" | "cone" | "sphere" | "torus")
                ) =>
            {
                links.keys().cloned().collect()
            }
            _ => BTreeSet::new(),
        },
    };
    let mut found = BTreeSet::new();
    let mut texts = Vec::new();
    strings(def, &mut texts);
    for text in texts {
        if linked.contains(text) {
            continue;
        }
        if let Ok(body) = text.parse::<BodyUid>() {
            found.extend(doc.body_component(body));
        } else if let Ok(uid) = text.parse::<FeatureUid>()
            && let Some(f) = doc.feature(uid)
            && matches!(
                f.def,
                FeatureDef::Sketch(_)
                    | FeatureDef::ConstructionPlane(_)
                    | FeatureDef::ConstructionAxis(_)
                    | FeatureDef::ConstructionPoint(_)
            )
        {
            found.insert(f.component);
        }
    }
    match (found.len(), found.first()) {
        (1, Some(c)) => *c,
        _ => component,
    }
}

/// Adds a candidate's features (all or none; see [`Importer::add_all`]).
fn add_all<K: Kernel>(
    doc: &mut Document<K>,
    candidate: &Candidate,
    name: Option<&str>,
    adding: &Adding<'_>,
) -> Result<Vec<FeatureUid>, String> {
    let depth = doc.undo_depth();
    let mut uids: Vec<FeatureUid> = Vec::new();
    let mut named = 0;
    for def in &candidate.defs {
        let mut def = def.clone();
        if !uids.is_empty() {
            substitute(&mut def, &uids);
        }
        // A sheet face's rules take the file's rule's name, not the item's
        // (mitcad#211).
        if let Some(rules) = def
            .as_object_mut()
            .and_then(|m| m.remove("_import_name"))
            .and_then(|v| v.as_str().map(str::to_owned))
        {
            match add(doc, &def, Some(&rules), adding) {
                Ok(uid) => {
                    uids.push(uid);
                    continue;
                }
                Err(e) => {
                    doc.take_back_to(depth);
                    return Err(e);
                }
            }
        }
        // A thread's faces sized before it (`ops.rs`, threads) leave
        // the item's name to the thread.
        let sizing = matches!(
            def["type"].as_str(),
            Some("offset_face" | "cylinder" | "combine")
        ) && candidate.defs.last().is_some_and(|d| d["type"] == "thread");
        let own = match name {
            _ if def["type"] == "sketch" && candidate.defs.len() > 1 => None,
            _ if sizing => None,
            Some(n) if named == 0 => Some(n.to_owned()),
            Some(n) => Some(format!("{n}.{}", named + 1)),
            None => None,
        };
        if own.is_some() {
            named += 1;
        }
        match add(doc, &def, own.as_deref(), adding) {
            Ok(uid) => uids.push(uid),
            Err(e) => {
                doc.take_back_to(depth);
                return Err(e);
            }
        }
    }
    Ok(uids)
}

/// The solids of the document at the marker, with their signatures.
pub fn bodies_of<K: Kernel>(doc: &Document<K>) -> Vec<(BodyUid, Sig)> {
    let kernel = doc.kernel();
    crate::body_scope::bodies(doc)
        .iter()
        .filter_map(|b| Some((b.uid, Sig::of(kernel, b.shape)?)))
        .collect()
}

/// Whether a face of the replay and one of the file's state, each given by
/// its surface kind, area and box, that the match by area (1e-3 of it) left
/// apart are one face whose boundary lies within `tolerance` of the other's
/// (mitcad#4912): surfaces of one kind, boxes meeting within `tolerance`,
/// and areas apart by no more than a strip `tolerance` wide along the
/// face's outline, taken as its box's three extents twice. On the plate of
/// mitcad#4843 a rounding's torus of 1.3978 mm² ended 1 µm short of the
/// file's (1.4001 mm²), and the trace listed it as a face only in the
/// replay, with the file's as one only in the file.
fn one_face_within(
    replay: (&str, f64, Option<&[[f64; 3]; 2]>),
    file: (&str, f64, Option<&[[f64; 3]; 2]>),
    tolerance: f64,
) -> bool {
    let (Some(a), Some(b)) = (replay.2, file.2) else {
        return false;
    };
    if replay.0 != file.0 || tolerance.is_nan() || tolerance <= 0.0 {
        return false;
    }
    let meet = (0..3).all(|i| a[0][i] <= b[1][i] + tolerance && b[0][i] <= a[1][i] + tolerance);
    let outline = 2.0 * (0..3).map(|i| a[1][i] - a[0][i]).sum::<f64>();
    meet && (replay.1 - file.1).abs() <= tolerance * outline
}

#[cfg(test)]
mod one_face_within_tests {
    use super::one_face_within;

    /// The torus of mitcad#4912: the replay's rounding (tight box) and the
    /// file's (its stored box looser, up to z 7.41) are one face within
    /// 0.01 mm; a face of another kind, a face elsewhere or one of twice
    /// the area is not, and without boxes nothing is.
    #[test]
    fn a_rounding_ending_a_micrometre_short_is_the_file_s_face() {
        let replay = [[115.757, 41.0, 4.0], [116.485, 43.090, 6.0]];
        let file = [[115.757, 39.537, 3.9999], [117.326, 43.090, 7.414]];
        let torus = "torus";
        assert!(one_face_within(
            (torus, 1.39783, Some(&replay)),
            (torus, 1.40013, Some(&file)),
            0.01
        ));
        assert!(!one_face_within(
            (torus, 1.39783, Some(&replay)),
            ("bspline", 1.40013, Some(&file)),
            0.01
        ));
        let elsewhere = [[137.5, 41.0, 4.0], [138.2, 43.1, 6.0]];
        assert!(!one_face_within(
            (torus, 1.39783, Some(&replay)),
            (torus, 1.40013, Some(&elsewhere)),
            0.01
        ));
        assert!(!one_face_within(
            (torus, 1.39783, Some(&replay)),
            (torus, 2.8, Some(&file)),
            0.01
        ));
        assert!(!one_face_within(
            (torus, 1.39783, None),
            (torus, 1.40013, Some(&file)),
            0.01
        ));
        // A tolerance of none matches nothing.
        assert!(!one_face_within(
            (torus, 1.39783, Some(&replay)),
            (torus, 1.40013, Some(&file)),
            0.0
        ));
    }
}

#[cfg(test)]
mod loose_retake_tests {
    use super::loose_retake_seconds;

    /// A definition that matched approximately is built again in twice the
    /// seconds it took and 5 s more once the item's time is over
    /// (mitcad#3765): a rounding that matched in 0.67 s gets 6.34 s.
    #[test]
    fn an_approximate_match_is_taken_in_a_time_of_its_own() {
        assert!((loose_retake_seconds(0.67) - 6.34).abs() < 1e-9);
        assert!((loose_retake_seconds(0.0) - 5.0).abs() < 1e-9);
        assert!((loose_retake_seconds(-1.0) - 5.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod own_start_scale_tests {
    use super::Options;

    /// The item time a caller gives (`mitcad-cli import-f3d --item-time`,
    /// the import's `item_seconds`; mitcad#7056) is the whole time of an
    /// item, the first route has half of it, times the own-start factor,
    /// and a slower machine's scale lengthens both; left out or not above 0,
    /// 60 s as before.
    #[test]
    fn the_item_time_given_is_an_item_s_whole_time() {
        let import = |seconds: Option<f64>, own_start: Option<f64>| Options {
            item_seconds: Options::item_seconds_of(seconds),
            own_start_scale: Options::own_start_scale_of(own_start),
            ..Options::default()
        };
        let long = import(Some(300.0), None);
        assert_eq!(long.item_time(), 300.0);
        assert_eq!(long.own_start_seconds(), 150.0);
        // (A thread's sizing offset has a time of its own.)
        assert_eq!(long.sizing_offset_seconds(), crate::SIZING_OFFSET_SECONDS);
        let scaled = import(Some(300.0), Some(1.5));
        assert_eq!(scaled.item_time(), 300.0);
        assert_eq!(scaled.own_start_seconds(), 225.0);
        let slower = Options {
            time_scale: 2.0,
            ..import(Some(300.0), None)
        };
        assert_eq!(slower.item_time(), 600.0);
        let short = import(Some(5.0), None);
        assert_eq!(short.item_time(), 5.0);
        for seconds in [
            None,
            Some(0.0),
            Some(-1.0),
            Some(f64::NAN),
            Some(f64::INFINITY),
        ] {
            let usual = import(seconds, None);
            assert_eq!(usual.item_time(), 60.0, "{seconds:?}");
            assert_eq!(usual.own_start_seconds(), 30.0, "{seconds:?}");
        }
    }

    /// A slower machine's test time scale (mitcad#2683) lengthens every
    /// time of an item: its whole 60 s, its own start (half of it, times
    /// the own-start factor too) and a thread's sizing offset; 1, below 1
    /// or not a number leaves them as they are.
    #[test]
    fn the_test_time_scale_lengthens_every_time_of_an_item() {
        let import = |time_scale: f64, own_start: f64| Options {
            time_scale,
            own_start_scale: own_start,
            ..Options::default()
        };
        let scaled = import(3.0, 1.0);
        assert_eq!(scaled.item_time(), 180.0);
        assert_eq!(scaled.item_seconds, 60.0);
        assert_eq!(scaled.own_start_seconds(), 90.0);
        assert_eq!(scaled.sizing_offset_seconds(), 6.0);
        let both = import(3.0, 2.0);
        assert_eq!(both.own_start_seconds(), 180.0);
        assert_eq!(both.sizing_offset_seconds(), 12.0);
        for time_scale in [1.0, 0.5, 0.0, -3.0, f64::NAN, f64::INFINITY] {
            let plain = import(time_scale, 1.0);
            assert_eq!(plain.item_time(), 60.0, "{time_scale}");
            assert_eq!(plain.own_start_seconds(), 30.0, "{time_scale}");
            assert_eq!(
                plain.sizing_offset_seconds(),
                crate::SIZING_OFFSET_SECONDS,
                "{time_scale}"
            );
        }
        assert_eq!(Options::default().time_scale, 1.0);
    }
}

#[cfg(test)]
mod ranked_error_tests {
    use super::{GAVE_WAY, NOT_IN_HISTORY, OUT_OF_TIME, RankedError, STOPPED};

    const FAILED: &str = "fillet failed; the rounding cannot join the roundings at a vertex";

    /// Runs the definitions `(rank, result, error it sets)` in that order
    /// through [`RankedError`] as the importer's loop does: the item's
    /// error at the end.
    fn run(evaluations: &[(usize, Result<(), &str>, Option<&str>)]) -> String {
        let mut ranked = RankedError::default();
        let mut last_error = String::from("no definition gave the file's result");
        for (k, result, sets) in evaluations {
            ranked.settle(&mut last_error);
            let result = result.map_err(str::to_owned);
            ranked.evaluated(*k, &result, &mut last_error);
            if let Some(error) = sets {
                last_error = (*error).to_owned();
            }
        }
        ranked.settle(&mut last_error);
        last_error
    }

    /// The reported case (mitcad#4880): the first definition misses the
    /// file's state, the second gives way at its share beside a load, the
    /// third misses the state, and the second fails in the second round.
    /// The item's error is the third's, as in rank order (alone, the second
    /// fails within its share before the third is tried).
    #[test]
    fn a_definition_that_gave_way_does_not_override_the_errors_ranked_after_it() {
        let loaded = run(&[
            (0, Ok(()), Some(NOT_IN_HISTORY)),
            (1, Err(GAVE_WAY), None),
            (2, Ok(()), Some(NOT_IN_HISTORY)),
            (1, Err(FAILED), Some(FAILED)),
        ]);
        let alone = run(&[
            (0, Ok(()), Some(NOT_IN_HISTORY)),
            (1, Err(FAILED), Some(FAILED)),
            (2, Ok(()), Some(NOT_IN_HISTORY)),
        ]);
        assert_eq!(loaded, NOT_IN_HISTORY);
        assert_eq!(loaded, alone);
        // Ranked last, its error is the item's either way.
        let last = run(&[
            (0, Err(GAVE_WAY), None),
            (1, Ok(()), Some(NOT_IN_HISTORY)),
            (0, Err(FAILED), Some(FAILED)),
        ]);
        assert_eq!(last, NOT_IN_HISTORY);
        let first_alone = run(&[
            (0, Err(FAILED), Some(FAILED)),
            (1, Ok(()), Some(NOT_IN_HISTORY)),
        ]);
        assert_eq!(last, first_alone);
    }

    /// A definition that sets no error of its own (it was held, or matched
    /// only approximately) leaves the error before it; one cut short by
    /// the item's time in the second round says so, as it would in rank
    /// order (it would have taken the rest of the time); a stop ends it.
    #[test]
    fn the_item_s_time_and_a_stop_stay_the_item_s_error() {
        assert_eq!(
            run(&[
                (0, Ok(()), Some(NOT_IN_HISTORY)),
                (1, Ok(()), None),
                (2, Err(FAILED), Some(FAILED)),
            ]),
            FAILED
        );
        assert_eq!(
            run(&[
                (0, Err(GAVE_WAY), None),
                (1, Ok(()), Some(NOT_IN_HISTORY)),
                (0, Err(OUT_OF_TIME), Some(OUT_OF_TIME)),
            ]),
            OUT_OF_TIME
        );
        assert_eq!(
            run(&[
                (0, Err(GAVE_WAY), None),
                (1, Ok(()), Some(NOT_IN_HISTORY)),
                (0, Err(STOPPED), Some(STOPPED)),
            ]),
            STOPPED
        );
    }
}

#[cfg(test)]
mod own_start_tests {
    use super::{NOT_IN_HISTORY, OUT_OF_TIME, STOPPED, cut_short, own_operations_shown};

    /// A pattern's try from its own start (mitcad#5075): its first
    /// definition removed the file's volume but its copies' faces lay up to
    /// 0.404 mm off the file's, the others were not in the history. Its
    /// operations before the last are its own: it is not tried again from
    /// the state right before its last one.
    #[test]
    fn a_result_refused_by_its_faces_shows_the_operations_to_be_the_item_s() {
        let refused = "its result comes close to the file's by volume only (0.0236 % off), and \
                       its faces are not the file's beyond 0.01 mm: 8 of its new faces (2.8 % of \
                       their area) up to 0.404 mm off; the other definitions: its result is not \
                       in the file's history";
        assert!(!cut_short(refused));
        assert!(own_operations_shown(true, refused));
        // No result refused by its faces: the operations before its own
        // may be another's, and the state right before its own is tried.
        assert!(!own_operations_shown(false, refused));
        assert!(!own_operations_shown(false, NOT_IN_HISTORY));
        // Nor does a try cut short or stopped show anything of the rest.
        assert!(!own_operations_shown(true, OUT_OF_TIME));
        assert!(!own_operations_shown(true, STOPPED));
    }
}

#[cfg(test)]
mod sliver_face_count_tests {
    use super::{Candidate, sliver_free_after};
    use serde_json::{Value, json};

    fn extrude(profiles: &[&str]) -> Candidate {
        let profiles: Vec<Value> = profiles
            .iter()
            .map(|r| json!({"region": r, "sketch": "F1"}))
            .collect();
        Candidate::new(json!({
            "type": "extrude",
            "operation": "join",
            "extent": {"type": "distance", "distance": "d833"},
            "flip": false,
            "profiles": profiles,
        }))
    }

    /// A set with fewer regions after it is no variant without its slivers
    /// where the set has no slivers (a bundle check: an extrusion of two
    /// regions of 188 mm² and 9.9 mm² whose result matched with other face
    /// counts than its state's, the bodies before it carrying them, gave
    /// way to the set of one of them, and the design fell back later), nor
    /// where it leaves out a wider region than its slivers or keeps one.
    #[test]
    fn a_set_without_its_slivers_is_the_only_variant() {
        let wide = vec![extrude(&["r{c4}", "r{c5}"]), extrude(&["r{c4}"])];
        assert!(!sliver_free_after(&wide, 0, &[]));
        let slivers = ["r{sliver}".to_owned()];
        // A set that does not have the item's slivers.
        assert!(!sliver_free_after(&wide, 0, &slivers));
        let fewer = vec![
            extrude(&["r{a}", "r{b}", "r{sliver}"]),
            extrude(&["r{a}"]),
            extrude(&["r{a}", "r{b}", "r{sliver}", "r{c}"]),
        ];
        assert!(!sliver_free_after(&fewer, 0, &slivers));
        let two = ["r{s1}".to_owned(), "r{s2}".to_owned()];
        let one_of_two = vec![
            extrude(&["r{a}", "r{s1}", "r{s2}"]),
            extrude(&["r{a}", "r{s2}"]),
        ];
        assert!(!sliver_free_after(&one_of_two, 0, &two));
        let both = vec![extrude(&["r{a}", "r{s1}", "r{s2}"]), extrude(&["r{a}"])];
        assert!(sliver_free_after(&both, 0, &two));
    }
}

#[cfg(test)]
mod limited_alternative_tests {
    use super::limited_to;
    use serde_json::json;

    /// Not limited: a join (it may make one body of several, so the
    /// bodies it leaves limited say nothing of the others), a definition
    /// naming its own bodies, or an accepted definition that named none.
    #[test]
    fn a_join_own_participants_or_none_accepted_are_not_limited() {
        let participants = json!(["F143.b0"]);
        let join = json!({"type": "extrude", "operation": "join",
                          "profiles": [{"sketch": "F156", "region": "r{c47}"}]});
        assert!(limited_to(&join, Some(&participants)).is_none());
        let own = json!({"type": "extrude", "operation": "cut", "participants": ["F2.b0"],
                         "profiles": [{"sketch": "F156", "region": "r{c47}"}]});
        assert!(limited_to(&own, Some(&participants)).is_none());
        let cut = json!({"type": "extrude", "operation": "cut",
                         "profiles": [{"sketch": "F156", "region": "r{c47}"}]});
        assert!(limited_to(&cut, None).is_none());
        assert!(limited_to(&cut, Some(&json!([]))).is_none());
        assert!(limited_to(&cut, Some(&participants)).is_some());
    }
}
