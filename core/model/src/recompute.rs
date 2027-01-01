// SPDX-License-Identifier: MIT
//! Recompute: evaluates the timeline up to the marker, feature by feature,
//! each against the body state the previous features left.
//!
//! Results are cached by what the evaluation read: the definition, the
//! values of the parameters it used and the identities (versions) of the
//! sketch outputs and body shapes it took as inputs. A cache hit hands out
//! the stored versions, so a whole chain of hits follows when inputs come
//! back. Undo, redo and restoring a value therefore do not recompute work
//! already done. A few results are kept per feature.
//!
//! A version is a fingerprint of what made the result (P7d): the feature's
//! uid, its definition and what it read, which holds the versions of its
//! inputs. The same definition with the same inputs therefore has the same
//! version in every document and every process, so results kept on disk
//! fit in again after cheap features before them were evaluated anew.
//!
//! A recompute given a [`RecomputeMonitor`] reports its progress to it and
//! stops between features when asked (P7), and the kernel's long
//! operations stop inside an evaluation (P7e, [`Kernel::interruptible`]).
//! An evaluation that returns after the request is not cached: it may be
//! one the request cut short.
//!
//! With workers (`Cache::workers` above one), the features of
//! independent components are evaluated ahead on threads of their own and
//! their results taken in timeline order (mitcad#842, `recompute/ahead.rs`,
//! which describes the scheduling and its barriers); the result is the
//! one without workers.
//!
//! A result read from the result store keeps the shapes of the bodies it
//! sets packed (mitcad#858, [`Changes`]): the body states hold a stand-in
//! ([`Kernel::shape_unpacker`]) under the stored version, and the shapes are
//! unpacked once something reads them: an evaluation unpacks the results
//! that set the bodies it reads as it reads them (mitcad#886: a sketch on a
//! face the result that set the face's body, a join its participants'),
//! and the walk's states hold those shapes after it; the others stay
//! packed. A joint unpacks every body first, and the bodies left at the end
//! are unpacked. A state a later restored result replaces before that is
//! never unpacked; its result unpacks it if something reads it later (the
//! timeline's history). Unpacking an evaluation does is not part of its
//! time. Not where workers evaluate ahead, nor for a preview.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::datum::Datum;
use crate::document::DocState;
use crate::features::{
    BodyChange, Brep, Env, EvalContext, Extras, FeatureDef, FeatureEntry, PlacementChange,
    SketchOutput,
};
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::{Kernel, KernelError, ShapeUnpacker};
use crate::model_table::ModelTable;
use crate::monitor::{Cancelled, RecomputeMonitor};
use crate::notice::FeatureError;
use crate::parameters::{Formula, ParamId, Parameters};
use crate::store::ResultStore;
use crate::transform::Transform;

// Features of independent components evaluated in parallel (mitcad#842).
mod ahead;
// Bodies handed out as soon as no later feature changes them (mitcad#881).
pub(crate) mod final_bodies;
pub use final_bodies::{FinalBodies, FinalBody};
// The saved assembly Positions the features see geometry in (mitcad#3395).
mod positions;
pub(crate) use positions::{
    PositionState, PositionStates, checked as position_checked, uses_positions,
};
// Constraint rows a later Move or captured position moves off (mitcad#3727).
mod moved_off;
// Where a recompute with joints can go on from (mitcad#7018).
mod stops;
// A copied design's results taken for its copy (mitcad#6081).
mod copied;
pub(crate) use copied::{Copied, CopyMaps, CopySources, WithinDesign};

/// Identity of a computed result, sketch output or body shape: a
/// fingerprint of what made it (see the module comment).
#[doc(hidden)]
pub type Version = u128;

#[derive(Debug, Clone)]
pub struct Versioned<T> {
    pub version: Version,
    pub value: T,
}

/// The bodies at a point of the timeline.
#[doc(hidden)]
pub type BodyState<S> = BTreeMap<BodyUid, Versioned<S>>;

/// The outcome of a feature in the last recompute.
#[derive(Debug, Clone, PartialEq)]
pub enum FeatureStatus {
    Ok,
    /// Evaluation failed with this error (mitcad#1612: the user's message,
    /// its places and the agent's detail); the state passed it by.
    Failed(FeatureError),
    Suppressed,
    /// After the timeline marker, not evaluated.
    RolledBack,
}

impl FeatureStatus {
    /// Failed with the error of `text` ([`FeatureError::from_text`]: its
    /// places and detail where it carries them).
    pub fn failed(text: impl AsRef<str>) -> Self {
        Self::Failed(FeatureError::from_text(text.as_ref()))
    }

    pub fn is_ok(&self) -> bool {
        *self == Self::Ok
    }

    /// `ok`, `error`, `suppressed` or `rolled_back`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed(_) => "error",
            Self::Suppressed => "suppressed",
            Self::RolledBack => "rolled_back",
        }
    }

    /// A failure's text for agents and the log: its detail with names and
    /// coordinates, or its message ([`FeatureError::agent_text`]).
    pub fn error(&self) -> Option<&str> {
        self.failure().map(FeatureError::agent_text)
    }

    /// A failure's error: what a person reads, its places, the detail.
    pub fn failure(&self) -> Option<&FeatureError> {
        match self {
            Self::Failed(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum Change<S> {
    Set(BodyUid, Versioned<S>),
    Remove(BodyUid),
}

impl<S> Change<S> {
    pub fn head(&self) -> ChangeHead {
        match self {
            Self::Set(uid, shape) => ChangeHead::Set(*uid, shape.version),
            Self::Remove(uid) => ChangeHead::Remove(*uid),
        }
    }
}

/// A body change without its shape (mitcad#858): the body a result sets,
/// with the version of the shape it gives it, or removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeHead {
    Set(BodyUid, Version),
    Remove(BodyUid),
}

/// The body changes of a result ([`Output::changes`]). A result read from
/// the result store keeps its shapes packed (mitcad#858) until something
/// reads them: [`Changes::heads`], [`Changes::len`] and
/// [`Changes::is_empty`] tell what it changes without unpacking them;
/// the changes themselves (a slice, [`Changes::unpacked`]) unpack them
/// first, once, on whatever thread reads them first.
pub struct Changes<S> {
    heads: Vec<ChangeHead>,
    unpacked: OnceLock<Vec<Change<S>>>,
    packed: Mutex<Option<crate::store::Packed<S>>>,
}

impl<S> Changes<S> {
    pub fn new(changes: Vec<Change<S>>) -> Self {
        Self {
            heads: changes.iter().map(Change::head).collect(),
            unpacked: OnceLock::from(changes),
            packed: Mutex::new(None),
        }
    }

    /// Changes whose shapes `packed` makes when they are first read.
    pub(crate) fn packed(heads: Vec<ChangeHead>, packed: crate::store::Packed<S>) -> Self {
        Self {
            heads,
            unpacked: OnceLock::new(),
            packed: Mutex::new(Some(packed)),
        }
    }

    /// The bodies set, with their versions, and removed, in order.
    pub fn heads(&self) -> &[ChangeHead] {
        &self.heads
    }

    pub fn len(&self) -> usize {
        self.heads.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heads.is_empty()
    }

    /// Whether the shapes are there (made by an evaluation, or unpacked).
    pub fn is_unpacked(&self) -> bool {
        self.unpacked.get().is_some()
    }

    /// The changes with their shapes, in the order of [`Changes::heads`];
    /// packed ones are unpacked first.
    pub fn unpacked(&self) -> &[Change<S>] {
        self.unpacked.get_or_init(|| {
            let packed = self
                .packed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            packed.map_or_else(Vec::new, |packed| packed.unpack(&self.heads))
        })
    }

    /// Unpacks the shapes as [`Changes::unpacked`] does, each on a thread
    /// of its own (mitcad#887).
    pub(crate) fn unpack_in_parallel(&self)
    where
        S: Send,
    {
        self.unpacked.get_or_init(|| {
            let packed = self
                .packed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            packed.map_or_else(Vec::new, |packed| packed.unpack_in_parallel(&self.heads))
        });
    }

    /// The bytes of the packed shapes; 0 once they are unpacked.
    pub(crate) fn packed_bytes(&self) -> u64 {
        self.packed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map_or(0, crate::store::Packed::bytes)
    }
}

impl<S> Default for Changes<S> {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl<S> std::ops::Deref for Changes<S> {
    type Target = [Change<S>];

    fn deref(&self) -> &[Change<S>] {
        self.unpacked()
    }
}

impl<'a, S> IntoIterator for &'a Changes<S> {
    type Item = &'a Change<S>;
    type IntoIter = std::slice::Iter<'a, Change<S>>;

    fn into_iter(self) -> Self::IntoIter {
        self.unpacked().iter()
    }
}

impl<S> FromIterator<Change<S>> for Changes<S> {
    fn from_iter<I: IntoIterator<Item = Change<S>>>(changes: I) -> Self {
        Self::new(changes.into_iter().collect())
    }
}

impl<S: std::fmt::Debug> std::fmt::Debug for Changes<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.unpacked.get() {
            Some(changes) => std::fmt::Debug::fmt(changes, f),
            None => f.debug_tuple("Packed").field(&self.heads).finish(),
        }
    }
}

/// A mark a shared result can take later (atomic, so that results stay
/// `Sync` like the rest of the document).
#[derive(Debug, Default)]
pub struct Flag(AtomicBool);

impl Flag {
    pub fn new(value: bool) -> Self {
        Self(AtomicBool::new(value))
    }

    pub fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, value: bool) {
        self.0.store(value, Ordering::Relaxed);
    }
}

/// What a feature evaluation produced, as stored in the cache.
#[derive(Debug)]
pub struct Output<S> {
    pub sheet_rules: Option<Versioned<crate::features::SheetRulesDef<f64>>>,
    pub sheets: BTreeMap<BodyUid, crate::sheet::SheetChange>,
    pub sheet_footprint: Vec<BodyUid>,
    /// Identity of this result, for features that read another's output.
    pub version: Version,
    /// The fingerprint of the definition the version was made with.
    pub def_fp: u128,
    /// What the evaluation read: with the definition, the cache's key.
    pub reads: Vec<Read>,
    /// How long the evaluation took (for a result from the store, the
    /// evaluation that stored it).
    pub time: Duration,
    /// In the result store: read from it, or written to it (P7d).
    pub persisted: Flag,
    /// Its failure (mitcad#1612): the user's message, places and detail.
    pub result: Result<(), FeatureError>,
    /// What an evaluation that succeeded built with caveats (P9).
    pub warnings: Vec<String>,
    /// What is worth knowing of how it was built (mitcad#1106).
    pub infos: Vec<String>,
    /// Where its warnings are about, by message (mitcad#1327): faces,
    /// edges and vertices of its body, points.
    pub warning_places: crate::notice::WarningPlaces,
    /// What its panel points out while it is open but the user accepts
    /// with the result, with their places of its body (mitcad#1914): no
    /// warning, nothing marks the feature for them.
    pub remarks: crate::notice::WarningPlaces,
    /// A pattern's elements by number, suppressed ones too (P9).
    pub elements: Vec<Transform>,
    pub pattern_anchor: Option<crate::features::point_pattern::PatternAnchor>,
    /// Where a sweep's profile lies on its path (mitcad#795).
    pub sweep_place: Option<crate::features::sweep::SweepPlace>,
    /// What a move's motion was worked out from (mitcad#838).
    pub move_basis: Option<crate::features::moves::MotionBasis>,
    pub sketch: Option<Versioned<Arc<SketchOutput>>>,
    /// The bodies it sets and removes; packed when read from the result
    /// store (mitcad#858).
    pub changes: Changes<S>,
    pub owners: BTreeMap<BodyUid, ComponentUid>,
    pub cut_targets: Option<crate::features::extrude_scope::CutTargets>,
    pub tool: Option<S>,
    pub datum: Option<Versioned<Datum>>,
    /// Occurrences the feature moves (F6).
    pub placements: Vec<PlacementChange>,
    /// What it remembers of the pieces it split bodies into, when it used
    /// that memory, and the bodies that are other pieces than before, with
    /// their warnings (mitcad#408).
    pub split_pieces: Option<Arc<Vec<crate::features::PieceGroup>>>,
    pub changed_pieces: Vec<(BodyUid, String)>,
    /// A tapped hole's walls whose modelled thread has its crest off them,
    /// or with a thread undercut's recess (mitcad#3137), as they were
    /// (mitcad#436, mitcad#628).
    pub threaded_walls: Vec<crate::features::hole::ThreadedWall>,
    /// The faces a pattern or mirror put a cosmetic Thread feature on by
    /// their places (mitcad#6742).
    pub placed_threads: Vec<crate::features::thread::PlacedThread>,
    /// A thread's faces that do not fit it, with what sets each
    /// (mitcad#1632).
    pub thread_fits: Vec<crate::features::thread::ThreadFitMiss>,
    /// What the feature picked, where it was (a Fillet's or a Chamfer's
    /// edges as polylines, mitcad#957): the `feature_inputs` query.
    pub inputs: Option<crate::features::FeatureInputs>,
    /// The occurrences an assembly cut machined (mitcad#2131).
    pub machined: Vec<crate::assembly_cut::MachinedChange>,
    /// The pieces a Split Body made before it kept some, also when it
    /// failed (mitcad#2504): the panel's dots.
    pub piece_choices: Vec<crate::features::split_body::PieceChoice>,
    /// A Midsurface's patches with their walls' thicknesses (mitcad#2643).
    pub midsurface: Vec<crate::kernel::MidsurfacePatch>,
    /// Where a pattern's elements are, by number as `elements`
    /// (mitcad#3050): its panel's dots.
    pub element_points: Vec<Option<[f64; 3]>>,
    /// What a pattern with a Boundary or increments made of its elements
    /// (mitcad#5454): the copies a pattern or mirror of it repeats, with
    /// their values.
    pub copy_steps: Option<crate::features::pattern_steps::CopySteps>,
    /// Where a path pattern's copies run along its path (mitcad#3419),
    /// also when the pattern failed: its panel's Start Point markers.
    pub path_run: Option<crate::features::pattern::PathRun>,
    /// Where a flange's sizes are drawn while its panel is open
    /// (mitcad#3717), also when it failed after its bend was placed.
    pub flange_sizes: Option<crate::features::sheet_folded::FlangeSizes>,
    /// The corners a Fillet or Chamfer sets back with their worked-out
    /// setbacks (mitcad#3952), also when it failed: its panel's Setback
    /// Corners start at them.
    pub setback_corners: Option<Vec<crate::kernel::CornerSetback>>,
    /// The body each new body was made from (mitcad#3103,
    /// [`crate::features::FeatureOutput::made_from`]).
    pub made_from: BTreeMap<BodyUid, BodyUid>,
    /// The motion a Move/Copy or an Align made, or a Scale's scale
    /// ([`crate::features::FeatureOutput::moved`]).
    pub moved: Option<Transform>,
    /// The edges of bodies the evaluation found by their names, each as
    /// the definition names it, also when it failed later (mitcad#3673):
    /// the cache keeps them per feature ([`Cache::found_edges`]).
    pub found_edges: Vec<crate::topo::EdgeName>,
    /// Edges whose earlier observation explains why this evaluation failed.
    pub(crate) gone_edges: Vec<crate::topo::EdgeName>,
    /// The middles of the edges the evaluation found by their names, each
    /// as the definition names it (mitcad#4547): the cache keeps them per
    /// feature ([`Cache::edge_places`]).
    pub(crate) edge_places: Vec<(crate::topo::EdgeName, [f64; 3])>,
    /// The faces of its result bodies that keep the appearance of the
    /// bodies they came from (mitcad#5759,
    /// [`crate::features::FeatureOutput::kept_faces`]).
    pub kept_faces: BTreeMap<BodyUid, Vec<crate::features::KeptFace>>,
    /// The board on both sides of each bend in effect after a Bend Board, a
    /// Flatten Board or a Bend Again, flat and bent. Not kept in the result
    /// store. (Here and not in `extras`: it holds shapes.)
    pub(crate) board_pairs: Option<Arc<crate::features::bend_board::pairs::BoardPairs<S>>>,
    /// What only its type gives (mitcad#6462): a new value of a single
    /// type goes there, not here.
    pub extras: Extras,
}

impl<S> Output<S> {
    /// Where the evaluation saw an occurrence in the component it is placed
    /// in: inside a flexible occurrence as that places it, in a saved
    /// Position as the Position does. None: it did not read it.
    #[doc(hidden)]
    pub fn placement_read(&self, occurrence: OccurrenceUid) -> Option<Transform> {
        let mut own = None;
        for read in &self.reads {
            let read = match read {
                Read::InPosition(_, read) => &**read,
                read => read,
            };
            match read {
                Read::Flexed((_, uid), Some(bits)) if *uid == occurrence => {
                    return Some(placement_from_bits(bits));
                }
                Read::Placement(uid, Some(bits)) if *uid == occurrence => {
                    own = own.or_else(|| Some(placement_from_bits(bits)));
                }
                _ => {}
            }
        }
        own
    }

    /// Whether the feature moved an occurrence.
    #[doc(hidden)]
    pub fn moves(&self, occurrence: OccurrenceUid) -> bool {
        self.placements.iter().any(|change| match change {
            PlacementChange::Move(uid, _) | PlacementChange::Set(uid, _) => *uid == occurrence,
        })
    }

    /// A result of an evaluation that succeeded and gave nothing: those who
    /// make a result name what they set.
    pub(crate) fn empty(version: Version, def_fp: u128, reads: Vec<Read>, time: Duration) -> Self {
        Self {
            sheet_rules: None,
            sheets: BTreeMap::new(),
            sheet_footprint: Vec::new(),
            version,
            def_fp,
            reads,
            time,
            persisted: Flag::new(false),
            result: Ok(()),
            warnings: Vec::new(),
            infos: Vec::new(),
            warning_places: Vec::new(),
            remarks: Vec::new(),
            elements: Vec::new(),
            pattern_anchor: None,
            sweep_place: None,
            move_basis: None,
            sketch: None,
            changes: Changes::default(),
            owners: BTreeMap::new(),
            cut_targets: None,
            tool: None,
            datum: None,
            placements: Vec::new(),
            split_pieces: None,
            changed_pieces: Vec::new(),
            threaded_walls: Vec::new(),
            placed_threads: Vec::new(),
            thread_fits: Vec::new(),
            inputs: None,
            machined: Vec::new(),
            piece_choices: Vec::new(),
            midsurface: Vec::new(),
            element_points: Vec::new(),
            copy_steps: None,
            path_run: None,
            flange_sizes: None,
            setback_corners: None,
            made_from: BTreeMap::new(),
            found_edges: Vec::new(),
            gone_edges: Vec::new(),
            edge_places: Vec::new(),
            kept_faces: BTreeMap::new(),
            moved: None,
            board_pairs: None,
            extras: Extras::default(),
        }
    }
}

/// The edges each feature has found by their names ([`Cache::found_edges`],
/// mitcad#3673), in deterministic order for design files.
#[doc(hidden)]
pub type FoundEdges = BTreeMap<FeatureUid, BTreeSet<crate::topo::EdgeName>>;

/// Where each feature's edges were when their names last found them, by
/// the names as the definitions hold them: each edge's middle
/// ([`Cache::edge_places`], mitcad#4547), in deterministic order for
/// design files.
#[doc(hidden)]
pub type EdgePlaces = BTreeMap<FeatureUid, BTreeMap<crate::topo::EdgeName, [f64; 3]>>;

pub struct FeatureResult<S> {
    pub uid: FeatureUid,
    pub status: FeatureStatus,
    /// None for suppressed and rolled back features.
    pub output: Option<Arc<Output<S>>>,
    /// The output's warnings with those of applying it after the
    /// evaluation (a joint's geometry found under another name after a
    /// sketch change, mitcad#272), when there are such.
    pub applied_warnings: Option<Vec<String>>,
}

impl<S> FeatureResult<S> {
    /// The warnings of a feature that succeeded (P9); none otherwise.
    pub fn warnings(&self) -> &[String] {
        match &self.output {
            Some(output) if self.status.is_ok() => {
                self.applied_warnings.as_deref().unwrap_or(&output.warnings)
            }
            _ => &[],
        }
    }

    /// The infos of a feature that succeeded (mitcad#1106); none otherwise.
    pub fn infos(&self) -> &[String] {
        match &self.output {
            Some(output) if self.status.is_ok() => &output.infos,
            _ => &[],
        }
    }

    /// The places of the warnings of a feature that succeeded, by message
    /// (mitcad#1327); none otherwise.
    pub fn warning_places(&self) -> &[(String, Vec<crate::notice::NoticePlace>)] {
        match &self.output {
            Some(output) if self.status.is_ok() => &output.warning_places,
            _ => &[],
        }
    }

    /// The remarks of a feature that succeeded with their places
    /// (mitcad#1914); none otherwise.
    pub fn remarks(&self) -> &[(String, Vec<crate::notice::NoticePlace>)] {
        match &self.output {
            Some(output) if self.status.is_ok() => &output.remarks,
            _ => &[],
        }
    }

    /// The shape this feature gave the body, if it set one.
    pub fn shape_set(&self, body: BodyUid) -> Option<&S> {
        self.output
            .as_ref()?
            .changes
            .iter()
            .find_map(|change| match change {
                Change::Set(uid, shape) if *uid == body => Some(&shape.value),
                _ => None,
            })
    }
}

/// A recorded input of an evaluation.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    SheetRules(FeatureUid, Option<Version>),
    Sheet(BodyUid, Option<Version>),
    /// A parameter value (as bits; a text parameter's text as its hash,
    /// mitcad#664), None when missing.
    Param(ParamId, Option<u64>),
    Sketch(FeatureUid, Option<Version>),
    Body(BodyUid, Option<Version>),
    AllBodies(Vec<(BodyUid, Version)>),
    /// The output of an earlier feature (its tool), None without one.
    Output(FeatureUid, Option<Version>),
    Datum(FeatureUid, Option<Version>),
    /// A body of another component (linked geometry, mitcad#100), or one the
    /// feature changes with the component that owns it, which may be the
    /// feature's own (`sheet::footprint`).
    BodyIn(ComponentUid, BodyUid, Option<Version>),
    /// Every body of another component.
    BodiesIn(ComponentUid, Vec<(BodyUid, Version)>),
    /// An occurrence's placement at this point (its matrix as bits).
    Placement(OccurrenceUid, Option<[u64; 12]>),
    /// Assembly identities, availability, multiplicity and read-only state.
    Assembly(u128),
    /// The join tolerance of a component's features (as bits), None without
    /// one (mitcad#298): the document's, or the component's own
    /// (mitcad#7119, `DocState::join_tolerance_in`).
    JoinTolerance(ComponentUid, Option<u64>),
    /// A library source of the design (mitcad#375), None when missing.
    Source(crate::build::SourceId, Option<Version>),
    /// What the feature remembers of the pieces it split bodies into
    /// (mitcad#408): the fingerprints the result fits, the memory it was
    /// evaluated with and the memory it leaves (last; one when they are the
    /// same).
    Pieces(FeatureUid, Vec<u128>),
    /// A body's print orientation as it was assigned, None without one
    /// (print-shaped holes, mitcad#1515): its print bed face's name, or
    /// its direction's key (mitcad#2910).
    PrintBed(BodyUid, Option<String>),
    /// The layer height the design prints with (as bits), None without one
    /// (print-bridged holes, mitcad#1516).
    PrintLayer(Option<u64>),
    /// The flange a flange-wall plane (the first feature) lies on, by its
    /// uid and definition (`sheet::folded::wall_flange_key`), None without
    /// one (mitcad#1776): a definition later in the timeline.
    WallFlange(FeatureUid, Option<u128>),
    /// How the profile whose end the feature cuts to a face is placed
    /// (`features::end_trim::placing_key`), None without a profile
    /// (mitcad#8196): the joint's definition, later in the timeline.
    Placing(FeatureUid, Option<u128>),
    /// A placement inside flexible occurrences (mitcad#1805): its key in
    /// the joints' `flexed` placements and its matrix as bits, None when
    /// there is none (the occurrence's own placement then).
    Flexed(crate::joints::FlexKey, Option<[u64; 12]>),
    /// The design's direction of gravity (as bits), None without one
    /// (the hanging slack of Flex items, mitcad#1713).
    Gravity(Option<[u64; 3]>),
    /// The Corner Relief features that name a bend of a flange (the
    /// feature), by their uids and bends
    /// (`sheet::folded::corner_reliefs_key`), None without one
    /// (mitcad#2342): definitions later in the timeline, which take the
    /// flange's corners from the rules' automatic corner relief.
    CornerReliefs(FeatureUid, Option<u128>),
    /// The design's printer's bed and height (as bits), None without a
    /// bed size (Split for the print bed, mitcad#2691).
    PrintVolume(Option<[u64; 3]>),
    /// A table of the design by its name and its fingerprint
    /// (`tables::fingerprint`), None when there is none (a table pattern's
    /// rows, mitcad#2691).
    Table(String, Option<u128>),
    /// The condition under which a feature is suppressed
    /// (`Bindings::suppressed_when`) by the feature and the condition's
    /// fingerprint ([`condition_key`]), None without one (a table
    /// pattern's rows that leave the feature out, mitcad#2691).
    Condition(FeatureUid, Option<u128>),
    /// A read in a saved assembly Position (mitcad#3395): a placement, a
    /// placement inside flexible occurrences, or bodies of another
    /// component, as the Position has them (`recompute/positions.rs`).
    InPosition(u32, Box<Read>),
    /// Whether a saved Position can be used (mitcad#3395): None when it
    /// can, else the fingerprint of why not ([`position_problem_key`]).
    PositionProblem(u32, Option<u128>),
    /// What a saved explicit cut scope read of the assembly (mitcad#4588):
    /// its places and their key
    /// ([`crate::features::extrude_scope::scope_key`]). It holds in a
    /// recompute only, not in the open command's preview of the feature,
    /// which lists every component the cut reaches
    /// ([`crate::features::Env::lists_targets`]).
    CutScope(Box<crate::features::extrude_scope::ScopePlaces>, u128),
    /// That the open command's preview of the feature listed every
    /// component a saved explicit cut scope reaches
    /// ([`crate::features::Env::lists_targets`], mitcad#5464): it read the
    /// whole assembly for that list, where a recompute reads only what the
    /// scope names ([`Read::CutScope`]). It holds in that preview only, so
    /// a recompute (the OK of the command, a drag's release, an undo)
    /// never takes the preview's result, whose reads change with every
    /// placement, as its own: its own evaluation reads what the scope names.
    ListsTargets,
    /// The regions an extrusion's profiles found in a sketch, the sketch's
    /// frame and its linked projections that do not follow their sources
    /// (mitcad#6080): it holds while these are the same, so that a change
    /// elsewhere in the sketch (another text) leaves the extrusion's result
    /// as it is, and a projection that is lost does not.
    Profiles(Box<crate::features::ProfileRead>),
    /// The numbers of a derived part's bodies (mitcad#6305): the bodies of
    /// its design they are, and the number its component's link gave each
    /// (`Assembly::part_numbers`). It holds while they have these numbers:
    /// the link recording a body under the number it already has changes
    /// nothing.
    PartNumbers(FeatureUid, Vec<String>, Vec<u32>),
    /// That a Split Body did not list its pieces for the open command's
    /// panel (mitcad#5920): a point inside each took seconds on a body with
    /// a hollow middle, and only the command's preview of the feature shows
    /// them ([`crate::features::Env::lists_targets`]). It holds everywhere
    /// but in that preview, which evaluates the split with the list. The
    /// split is the same with the list and without, so a result's version
    /// does not tell them apart ([`output_version`]), and the preview's
    /// result stands for the feature's own.
    PiecesUnlisted,
    /// How a parameter follows the parameters (the list) that a pattern's
    /// copies give values of their own, a table pattern's rows or parameter
    /// steps (mitcad#6729, [`Parameters::formula_from`]): None when it does
    /// not. [`Read::Param`] tells only its value in the design, which can
    /// stay where a copy's changes.
    Formula(ParamId, Vec<ParamId>, Option<Formula>),
    /// Whether an occurrence is placed at this point, not where
    /// (mitcad#7018): one of those both paths of a link share, whose
    /// placements cancel out (`links.rs`).
    Available(OccurrenceUid, bool),
    /// The assembly's structure ([`structure_key`], mitcad#7018): which
    /// components and occurrences there are and what they place, without
    /// the names and what moves through joints that [`Read::Assembly`]
    /// tells too.
    ///
    /// [`structure_key`]: crate::features::extrude_scope::structure_key
    Structure(u128),
    /// The rigid groups of a component before this point
    /// ([`rigid_groups_key`], mitcad#7018): what a component Move takes
    /// along.
    RigidGroups(ComponentUid, u128),
    /// The density of the material a body is made of (as bits), found by
    /// the design's materials (mitcad#7785): a structure's mass.
    Density(Box<crate::features::wing_values::DensityOf>, u64),
}

/// The fingerprint of the rigid groups of `component` before this point,
/// each with whether it holds and its version, for [`Read::RigidGroups`].
pub(crate) fn rigid_groups_key<S>(env: &Env<'_, S>, component: ComponentUid) -> u128 {
    let mut key = Fingerprint::new("rigid-groups");
    for result in env.history {
        let Some(entry) = env.feature(result.uid) else {
            continue;
        };
        if entry.component != component || !matches!(entry.def, FeatureDef::RigidGroup(_)) {
            continue;
        }
        key.u64(result.uid.0).bool(result.status.is_ok()).option(
            result.output.as_ref().map(|o| o.version),
            |k, v| {
                k.u128(v);
            },
        );
    }
    key.finish()
}

/// The numbers `assembly` gives the bodies `sources` of the derived part
/// `part`, whose feature is `entry`, for [`Read::PartNumbers`].
fn part_numbers_of(
    assembly: &crate::assembly::Assembly,
    entry: Option<&FeatureEntry>,
    part: FeatureUid,
    sources: &[String],
) -> Vec<u32> {
    let component = entry.map_or(ComponentUid::ROOT, |f| f.component);
    assembly.part_numbers(component, part, sources)
}

/// What [`Read::PositionProblem`] records of a saved Position: None when it
/// is evaluated, else the fingerprint of its problem, or of its absence.
pub(crate) fn position_problem_key<S>(positions: &PositionStates<S>, id: u32) -> Option<u128> {
    match positions.get(&id) {
        Some(Ok(_)) => None,
        Some(Err(problem)) => Some(Fingerprint::new("position").str(problem).finish()),
        None => Some(Fingerprint::new("position").str("missing").finish()),
    }
}

/// The fingerprint of a feature's suppression condition, for
/// [`Read::Condition`]; None without one.
pub(crate) fn condition_key(text: Option<&str>) -> Option<u128> {
    text.map(|text| Fingerprint::new("condition").str(text).finish())
}

/// The design's printer's bed and height as bits, for
/// [`Read::PrintVolume`] (mitcad#2691).
pub(crate) fn print_volume_bits(state: &DocState) -> Option<[u64; 3]> {
    state.design_print_volume().map(|v| v.map(f64::to_bits))
}

/// The design's direction of gravity as bits, for [`Read::Gravity`].
pub(crate) fn gravity_bits(state: &DocState) -> Option<[u64; 3]> {
    state
        .gravity
        .as_ref()
        .map(|g| g.direction.map(f64::to_bits))
}

/// The density a body is made with as bits, for [`Read::Density`].
pub(crate) fn density_bits(state: &DocState, of: &crate::features::wing_values::DensityOf) -> u64 {
    crate::features::wing_values::Densities::of(state)
        .density(of)
        .to_bits()
}

/// Whether a density that a feature of `result` read is another one in
/// `state` (mitcad#7785): the edits of materials, which recompute nothing
/// else, then make that feature again.
pub(crate) fn densities_changed<S>(result: &Recomputed<S>, state: &DocState) -> bool {
    let outputs = result.results.iter().filter_map(|r| r.output.as_ref());
    outputs
        .flat_map(|output| &output.reads)
        .any(|read| matches!(read, Read::Density(of, bits) if density_bits(state, of) != *bits))
}

/// A body's print orientation as it was assigned, for [`Read::PrintBed`]:
/// its print bed face's name (mitcad#731), or its direction's key
/// (mitcad#2910, `PrintOrientation::key`) as it is kept, before what moves
/// the body, with a `*` where no move turns it (mitcad#7673).
pub(crate) fn print_bed_of(
    attributes: &BTreeMap<BodyUid, crate::document::BodyAttributes>,
    body: BodyUid,
) -> Option<String> {
    let attributes = attributes.get(&body)?;
    let mut key = crate::document::PrintOrientation::of(attributes)?.key();
    let lies = attributes.print_bed_face.is_none()
        && attributes.print_down.is_some_and(|d| d.is_as_it_lies());
    if lies {
        key.push('*');
    }
    Some(key)
}

/// A placement's matrix as bits, for [`Read::Placement`].
pub(crate) fn placement_bits(t: &Transform) -> [u64; 12] {
    std::array::from_fn(|i| {
        let (r, c) = (i / 4, i % 4);
        if c == 3 {
            t.translation[r].to_bits()
        } else {
            t.linear[r][c].to_bits()
        }
    })
}

/// The placement [`placement_bits`] wrote (mitcad#2131: where a feature's
/// evaluation saw an occurrence, from its [`Read::Placement`]).
pub(crate) fn placement_from_bits(bits: &[u64; 12]) -> Transform {
    let mut t = Transform::IDENTITY;
    for (i, value) in bits.iter().enumerate() {
        let (r, c) = (i / 4, i % 4);
        if c == 3 {
            t.translation[r] = f64::from_bits(*value);
        } else {
            t.linear[r][c] = f64::from_bits(*value);
        }
    }
    t
}

impl Read {
    pub(crate) fn matches<S>(&self, env: &Env<'_, S>) -> bool {
        match self {
            Self::SheetRules(uid, version) => {
                env.sheet_rules.get(uid).map(|s| s.version) == *version
            }
            Self::Sheet(uid, version) => env.sheets.get(uid).map(|s| s.version) == *version,
            // A number's bits, a text's hash (mitcad#664).
            Self::Param(id, bits) => env.params.read_bits(*id) == *bits,
            Self::Formula(id, set, formula) => env.params.formula_from(*id, set) == *formula,
            Self::Sketch(uid, version) => env.sketches.get(uid).map(|s| s.version) == *version,
            Self::Body(uid, version) => env.bodies.get(uid).map(|b| b.version) == *version,
            Self::AllBodies(bodies) => env
                .bodies
                .iter()
                .map(|(uid, b)| (*uid, b.version))
                .eq(bodies.iter().copied()),
            Self::Output(uid, version) => {
                env.result_of(*uid)
                    .and_then(|r| r.output.as_ref())
                    .map(|o| o.version)
                    == *version
            }
            Self::Datum(uid, version) => env.datums.get(uid).map(|d| d.version) == *version,
            Self::BodyIn(component, uid, version) => {
                env.components
                    .get(component)
                    .and_then(|bodies| bodies.get(uid))
                    .map(|b| b.version)
                    == *version
            }
            Self::BodiesIn(component, bodies) => env
                .components
                .get(component)
                .into_iter()
                .flat_map(|b| b.iter())
                .map(|(uid, b)| (*uid, b.version))
                .eq(bodies.iter().copied()),
            Self::Placement(uid, bits) => env.placements.get(uid).map(placement_bits) == *bits,
            Self::Assembly(key) => crate::features::extrude_scope::assembly_key(env) == *key,
            // (That of the feature evaluated, whose component it is.)
            Self::JoinTolerance(_, bits) => env.join_tolerance.map(f64::to_bits) == *bits,
            Self::Source(id, version) => env.sources.version(*id) == *version,
            Self::Pieces(uid, fits) => fits.contains(&crate::features::pieces::fingerprint(
                env.split_pieces.get(uid),
            )),
            Self::PrintBed(uid, face) => print_bed_of(env.body_attributes, *uid) == *face,
            Self::PrintLayer(bits) => env.layer_height.map(f64::to_bits) == *bits,
            Self::Gravity(bits) => env.gravity.map(|g| g.map(f64::to_bits)) == *bits,
            Self::PrintVolume(bits) => env.print_volume.map(|v| v.map(f64::to_bits)) == *bits,
            Self::WallFlange(plane, key) => {
                crate::sheet::folded::wall_flange_key(env.features, env.index, env.params, *plane)
                    == *key
            }
            Self::Placing(uid, key) => {
                crate::features::end_trim::placing_key(
                    env.assembly,
                    env.features,
                    env.index,
                    env.params,
                    *uid,
                ) == *key
            }
            Self::Flexed(key, bits) => env.flexed.get(key).map(placement_bits) == *bits,
            Self::CornerReliefs(flange, key) => {
                crate::sheet::folded::corner_reliefs_key(env.features, *flange) == *key
            }
            Self::Table(name, key) => crate::tables::fingerprint(env.tables.get(name)) == *key,
            Self::Condition(uid, key) => {
                condition_key(env.conditions.get(uid).map(String::as_str)) == *key
            }
            // In a saved Position (mitcad#3395): against its placements
            // and bodies.
            Self::InPosition(id, read) => match env.positions.get(id) {
                Some(Ok(state)) => read.matches(&Env {
                    placements: &state.placements,
                    flexed: &state.flexed,
                    components: &state.components,
                    ..*env
                }),
                _ => false,
            },
            Self::PositionProblem(id, key) => position_problem_key(env.positions, *id) == *key,
            Self::CutScope(places, key) => {
                !env.lists_targets && crate::features::extrude_scope::scope_key(env, places) == *key
            }
            // The open command's preview listing every target (mitcad#5464).
            Self::ListsTargets => env.lists_targets,
            Self::PiecesUnlisted => !env.lists_targets,
            Self::Profiles(read) => env
                .sketches
                .get(&read.sketch)
                .is_some_and(|s| read.holds(s.version, &s.value)),
            Self::PartNumbers(part, sources, numbers) => {
                let entry = env.feature(*part).map(|f| &**f);
                part_numbers_of(env.assembly, entry, *part, sources) == *numbers
            }
            Self::Available(uid, there) => env.placements.contains_key(uid) == *there,
            Self::Structure(key) => crate::features::extrude_scope::structure_key(env) == *key,
            Self::RigidGroups(component, key) => rigid_groups_key(env, *component) == *key,
            Self::Density(of, bits) => env.densities.density(of).to_bits() == *bits,
        }
    }

    /// Writes the read to a version's fingerprint: a parameter by its name
    /// (ids are numbered anew when a project is read), the rest by ids and
    /// versions.
    pub(crate) fn fingerprint(&self, fingerprint: &mut Fingerprint, params: &Parameters) {
        fn version(fingerprint: &mut Fingerprint, version: Option<Version>) {
            fingerprint.option(version, |f, v| {
                f.u128(v);
            });
        }
        fn body(fingerprint: &mut Fingerprint, uid: BodyUid) {
            fingerprint.u64(uid.feature.0).u32(uid.index);
        }
        match self {
            Self::SheetRules(uid, v) => version(fingerprint.u8(10).u64(uid.0), *v),
            Self::Sheet(uid, v) => {
                body(fingerprint.u8(11), *uid);
                version(fingerprint, *v);
            }
            Self::Param(id, bits) => {
                fingerprint
                    .u8(0)
                    .str(&params.name(*id))
                    .option(*bits, |f, b| {
                        f.u64(b);
                    });
            }
            Self::Sketch(uid, v) => version(fingerprint.u8(1).u64(uid.0), *v),
            Self::Body(uid, v) => {
                body(fingerprint.u8(2), *uid);
                version(fingerprint, *v);
            }
            Self::AllBodies(bodies) => {
                fingerprint.u8(3).u64(bodies.len() as u64);
                for (uid, v) in bodies {
                    body(fingerprint, *uid);
                    fingerprint.u128(*v);
                }
            }
            Self::Output(uid, v) => version(fingerprint.u8(4).u64(uid.0), *v),
            Self::Datum(uid, v) => version(fingerprint.u8(5).u64(uid.0), *v),
            Self::BodyIn(component, uid, v) => {
                body(fingerprint.u8(6).u32(component.0), *uid);
                version(fingerprint, *v);
            }
            Self::BodiesIn(component, bodies) => {
                fingerprint.u8(7).u32(component.0).u64(bodies.len() as u64);
                for (uid, v) in bodies {
                    body(fingerprint, *uid);
                    fingerprint.u128(*v);
                }
            }
            Self::Placement(uid, bits) => {
                fingerprint.u8(8).u32(uid.0).option(*bits, |f, bits| {
                    for b in bits {
                        f.u64(b);
                    }
                });
            }
            Self::Assembly(key) => {
                fingerprint.u8(9).u128(*key);
            }
            // The value alone: whose it is changes no result.
            Self::JoinTolerance(_, bits) => {
                fingerprint.u8(12).option(*bits, |f, b| {
                    f.u64(b);
                });
            }
            Self::Source(id, v) => version(fingerprint.u8(13).u32(id.0), *v),
            // The memory it leaves alone: that tells which piece has which
            // id, and a design opened again, evaluated with it, has the
            // version of the session that first split the body
            // (mitcad#7382).
            Self::Pieces(uid, fits) => {
                fingerprint
                    .u8(14)
                    .u64(uid.0)
                    .option(fits.last().copied(), |f, fit| {
                        f.u128(fit);
                    });
            }
            Self::PrintBed(uid, face) => {
                body(fingerprint.u8(15), *uid);
                fingerprint.option(face.as_deref(), |f, face| {
                    f.str(face);
                });
            }
            Self::PrintLayer(bits) => {
                fingerprint.u8(16).option(*bits, |f, b| {
                    f.u64(b);
                });
            }
            Self::WallFlange(plane, key) => {
                fingerprint.u8(17).u64(plane.0).option(*key, |f, k| {
                    f.u128(k);
                });
            }
            Self::Flexed((within, o), bits) => {
                fingerprint.u8(18).u64(within.len() as u64);
                for f in within {
                    fingerprint.u32(f.0);
                }
                fingerprint.u32(o.0).option(*bits, |f, bits| {
                    for b in bits {
                        f.u64(b);
                    }
                });
            }
            Self::Gravity(bits) => {
                fingerprint.u8(19).option(*bits, |f, b| {
                    for v in b {
                        f.u64(v);
                    }
                });
            }
            Self::CornerReliefs(flange, key) => {
                fingerprint.u8(20).u64(flange.0).option(*key, |f, k| {
                    f.u128(k);
                });
            }
            Self::PrintVolume(bits) => {
                fingerprint.u8(21).option(*bits, |f, b| {
                    for v in b {
                        f.u64(v);
                    }
                });
            }
            Self::Table(name, key) => {
                fingerprint.u8(22).str(name).option(*key, |f, k| {
                    f.u128(k);
                });
            }
            Self::Condition(uid, key) => {
                fingerprint.u8(23).u64(uid.0).option(*key, |f, k| {
                    f.u128(k);
                });
            }
            Self::InPosition(id, read) => {
                fingerprint.u8(24).u32(*id);
                read.fingerprint(fingerprint, params);
            }
            Self::PositionProblem(id, key) => {
                fingerprint.u8(25).u32(*id).option(*key, |f, k| {
                    f.u128(k);
                });
            }
            Self::CutScope(places, key) => {
                fingerprint.u8(26);
                serde_json::to_writer(&mut *fingerprint, places).expect("places serialize");
                fingerprint.u128(*key);
            }
            Self::ListsTargets => {
                fingerprint.u8(27);
            }
            Self::Profiles(read) => read.fingerprint(fingerprint.u8(28)),
            // (Not told: `output_version` leaves it out.)
            Self::PiecesUnlisted => {}
            Self::PartNumbers(part, sources, numbers) => {
                fingerprint.u8(29).u64(part.0).u64(sources.len() as u64);
                for (source, number) in sources.iter().zip(numbers) {
                    fingerprint.str(source).u32(*number);
                }
            }
            Self::Formula(id, set, formula) => {
                let names = |f: &mut Fingerprint, ids: &[ParamId]| {
                    f.u64(ids.len() as u64);
                    for id in ids {
                        f.str(&params.name(*id));
                    }
                };
                fingerprint.u8(30).str(&params.name(*id));
                names(fingerprint, set);
                fingerprint.option(formula.as_ref(), |f, formula| {
                    names(f, &formula.named);
                    f.u128(formula.text);
                });
            }
            Self::Available(uid, there) => {
                fingerprint.u8(31).u32(uid.0).bool(*there);
            }
            Self::Structure(key) => {
                fingerprint.u8(32).u128(*key);
            }
            Self::RigidGroups(component, key) => {
                fingerprint.u8(33).u32(component.0).u128(*key);
            }
            // The value alone: which material has it changes no result.
            Self::Density(of, bits) => {
                body(fingerprint.u8(34), of.body);
                fingerprint.u64(*bits);
            }
            Self::Placing(uid, key) => {
                fingerprint.u8(35).u64(uid.0).option(*key, |f, k| {
                    f.u128(k);
                });
            }
        }
    }
}

/// The fingerprint of a feature's definition (P7d), with parameters by
/// their names. A base feature's B-rep data is taken by its own
/// fingerprint, which the data keeps, so it is not compressed for this.
pub(crate) fn def_fingerprint(def: &FeatureDef, params: &Parameters) -> u128 {
    let mut fingerprint = Fingerprint::new("def");
    fingerprint.u32(crate::sheet::ALGORITHM_VERSION);
    fingerprint.u64(crate::sheet::TOLERANCE.to_bits());
    fingerprint.str(def.type_name());
    if let FeatureDef::Base(base) = def {
        base.fingerprint(&mut fingerprint);
    } else {
        let mut named = def
            .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
            .expect("names never fail");
        // A sketch's work steps are no part of its result (mitcad#1750).
        if let FeatureDef::Sketch(sketch) = &mut named {
            sketch.steps = Default::default();
        }
        serde_json::to_writer(&mut fingerprint, &named).expect("definitions serialize");
    }
    fingerprint.finish()
}

/// The version of a feature's result: its uid, definition and reads.
pub(crate) fn output_version(
    uid: FeatureUid,
    def: u128,
    reads: &[Read],
    params: &Parameters,
) -> Version {
    let mut fingerprint = Fingerprint::new("output");
    // (What a result left out for a preview to list is no input of it.)
    let inputs = || reads.iter().filter(|r| !matches!(r, Read::PiecesUnlisted));
    fingerprint
        .u64(uid.0)
        .u128(def)
        .u64(inputs().count() as u64);
    for read in inputs() {
        read.fingerprint(&mut fingerprint, params);
    }
    fingerprint.finish()
}

/// The parts of a result with versions of their own.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    SheetRules,
    Sketch,
    /// The body of the i-th change.
    Body(usize),
    Datum,
}

/// The version of a part of the result `output`.
pub(crate) fn part_version(output: Version, part: Part) -> Version {
    let (block, index) = match part {
        Part::SheetRules => (4, 0),
        Part::Sketch => (1, 0),
        Part::Body(i) => (2, i as u64),
        Part::Datum => (3, 0),
    };
    Fingerprint::new("part")
        .u128(output)
        .u8(block)
        .u64(index)
        .finish()
}

struct CacheEntry<S> {
    def: FeatureDef,
    output: Arc<Output<S>>,
    /// What the result takes in memory, estimated ([`output_bytes`]).
    bytes: u64,
    /// When it was last used, by the cache's clock.
    used: u64,
}

/// What the cache did, for diagnostics (P7d).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Features looked up (neither suppressed nor rolled back), and how
    /// many were in the cache.
    pub lookups: u64,
    pub hits: u64,
    /// Results taken from the result store instead of evaluated.
    pub restored: u64,
    /// Results dropped: beyond the memory budget or the results kept per
    /// feature, or cleared; and their bytes.
    pub evicted: u64,
    pub evicted_bytes: u64,
}

impl CacheStats {
    /// Counts what a copy of the cache did too.
    pub(crate) fn add(&mut self, other: &Self) {
        self.lookups += other.lookups;
        self.hits += other.hits;
        self.restored += other.restored;
        self.evicted += other.evicted;
        self.evicted_bytes += other.evicted_bytes;
    }
}

/// What one feature's results take in the cache.
#[derive(Debug, Clone, PartialEq)]
pub struct CacheUsage {
    pub uid: FeatureUid,
    pub type_name: &'static str,
    pub results: usize,
    pub bytes: u64,
}

/// Where a sketch edit puts the solve it finished with, the sketch it is of
/// beside it, for the recompute of the same command (mitcad#6627).
pub(crate) type EditSolve = Arc<OnceLock<(FeatureUid, crate::sketch::known_solve::KnownSolve)>>;

/// Stored results, newest first per feature, and the result store on disk
/// behind them (P7d). With a budget, the results used longest ago go when
/// the cache takes more memory than it (estimated): not those a result of
/// the document holds, which take their memory anyway. They can still come
/// from the store.
pub struct Cache<S> {
    entries: HashMap<FeatureUid, VecDeque<CacheEntry<S>>>,
    pub store: Option<ResultStore>,
    budget: Option<u64>,
    bytes: u64,
    clock: u64,
    pub stats: CacheStats,
    /// B-rep data of base features being added and the shapes it was
    /// written from (mitcad#244): the evaluation adopts the shape
    /// ([`Kernel::adopt_shape`]) instead of reading the data. Set only
    /// while a command that adds such features computes; not forked.
    pub(crate) written_from: Vec<(Brep, S)>,
    /// The feature the open command previews (mitcad#712): the recompute
    /// makes its [`Recomputed::preview_tool`]. Set only while a preview
    /// computes; not forked, and not part of any cached result.
    pub preview: Option<FeatureUid>,
    /// Threads that evaluate the features of independent components ahead
    /// (mitcad#842, `recompute/ahead.rs`); 1: none, every feature is
    /// evaluated on the recompute's own thread. Not forked: a fork's
    /// recomputes use none.
    pub(crate) workers: usize,
    /// Whether the workers also share out the independent chains of one
    /// component's features (mitcad#6084, `recompute/ahead.rs`). Not
    /// forked.
    pub(crate) split_components: bool,
    /// Where the next recompute that goes through the timeline from its
    /// start puts the bodies no later feature changes (mitcad#881,
    /// `recompute/final_bodies.rs`); taken by the next recompute, which
    /// closes it. Not forked.
    pub(crate) final_bodies: Option<FinalBodies<S>>,
    /// The edges each feature found by their names, read from the design
    /// and gathered from the evaluations' [`Output::found_edges`]
    /// (mitcad#3673): an edge a feature found before whose two faces are
    /// still on the body but no longer meet is refused as gone because they
    /// no longer meet; one it never found (a name that was never an edge)
    /// keeps the general refusal. Not results: no budget drops them,
    /// forks and Recompute All keep them, and a recompute reads them as
    /// they were when it began.
    pub(crate) found_edges: Arc<FoundEdges>,
    /// The earlier observations needed to explain edges actually found
    /// gone. Suppressing a feature or passing it with the marker is not an
    /// observation; its next evaluation may find the edge again.
    pub(crate) gone_edges: Arc<FoundEdges>,
    /// Where each feature's edges were when their names last found them
    /// (mitcad#4547), read from the design and gathered from the
    /// evaluations' [`Output::edge_places`]: a name a sketch change left
    /// tied between edges takes the one nearest to its place
    /// (`renamed::find_edge_near`). Kept as the found edges are: no budget
    /// drops them, forks and Recompute All keep them, and a recompute reads
    /// them as they were when it began.
    pub(crate) edge_places: Arc<EdgePlaces>,
    /// The results of the design a command copies into this one
    /// (mitcad#6081, `recompute/copied.rs`): set only while the copy's
    /// recompute runs; not forked.
    pub copied: Option<Copied<S>>,
    /// What the kernel answered of the symmetry of mirrored components'
    /// contents (mitcad#6117): a mirror of components is evaluated anew by
    /// every recompute, and the OK after its preview, or a later edit, takes
    /// the answer known. Shared with forks; Recompute All asks again.
    pub(crate) symmetry: Arc<crate::features::component_pattern::SymmetryAnswers>,
    /// The thread conversions Recognize Threads tried on a body
    /// (mitcad#6806): the dialog opened again and the conversion itself
    /// take them as they were made. Shared with forks; Recompute All makes
    /// them again.
    pub tried_conversions: Arc<crate::features::thread_conversion::TriedConversions<S>>,
    /// The tools the open Extrude's preview made last (mitcad#6402): the
    /// evaluations of one preview, as a new body, as the command has it and
    /// with the operation its tool suggests, make their tool once. Let go
    /// when the preview is, and when a cancel may have cut one short. Not
    /// forked.
    pub(crate) previewed_tools: Arc<crate::features::extrude::PreviewedTools<S>>,
    /// The solve of the sketch edit whose recompute runs (mitcad#6627): the
    /// sketch's evaluation takes it where it is the one it would make
    /// ([`crate::sketch::known_solve::KnownSolve::is_of`]). Set only while a
    /// sketch edit is applied; not forked.
    pub(crate) edit_solve: Option<EditSolve>,
    /// The joint solver's answers (mitcad#7018): joints are applied by
    /// every recompute, and one with nothing changed around it takes the
    /// answer known. Shared with forks; Recompute All asks again.
    pub(crate) joint_work: Arc<crate::joints::JointWork>,
    /// Where the next evaluation of each saved Position in use can go on
    /// from (mitcad#7018, `recompute/stops.rs`), by the Position's id:
    /// every recompute evaluates them first. Shared with forks.
    position_stops: BTreeMap<u32, Arc<stops::Stops<S>>>,
}

/// Results kept per feature: enough for a few undo steps and value changes.
const ENTRIES_PER_FEATURE: usize = 8;

/// The memory a packed shape takes once unpacked, estimated as its packed
/// (compressed) bytes times this (mitcad#858).
const PACKED_MEMORY_FACTOR: u64 = 8;

impl<S> Default for Cache<S> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            store: None,
            budget: None,
            bytes: 0,
            clock: 0,
            stats: CacheStats::default(),
            written_from: Vec::new(),
            preview: None,
            workers: ahead::default_workers(),
            split_components: false,
            final_bodies: None,
            found_edges: Arc::default(),
            gone_edges: Arc::default(),
            edge_places: Arc::default(),
            copied: None,
            symmetry: Arc::default(),
            tried_conversions: Arc::default(),
            previewed_tools: Arc::default(),
            edit_solve: None,
            joint_work: Arc::default(),
            position_stops: BTreeMap::new(),
        }
    }
}

/// The memory a result takes, estimated: its shapes as the kernel
/// estimates them ([`Kernel::shape_memory`]; parts shared with other
/// results are counted with each), a sketch's regions and what it read.
fn output_bytes<K: Kernel>(kernel: &K, output: &Output<K::Shape>) -> u64 {
    let mut bytes = 256 + 48 * output.reads.len() as u64;
    bytes += serde_json::to_vec(&output.sheets).map_or(0, |v| v.len() as u64);
    bytes += 24 * output.sheet_footprint.len() as u64;
    if output.changes.is_unpacked() {
        for change in output.changes.unpacked() {
            if let Change::Set(_, shape) = change {
                bytes += kernel.shape_memory(&shape.value);
            }
        }
    } else {
        // Shapes still packed (mitcad#858): what they will take once
        // unpacked, by their packed bytes, without unpacking them.
        bytes += PACKED_MEMORY_FACTOR * output.changes.packed_bytes();
    }
    if let Some(tool) = &output.tool {
        bytes += kernel.shape_memory(tool);
    }
    if let Some(pairs) = &output.board_pairs {
        for shape in pairs.shapes() {
            bytes += kernel.shape_memory(shape);
        }
    }
    if let Some(sketch) = &output.sketch {
        let segments: usize = sketch
            .value
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .map(|l| l.segments.len())
            .sum();
        // The regions, and their outlines and areas again.
        bytes += 4096 + 2 * 160 * segments as u64;
    }
    bytes
}

// Definitions evaluated in parallel (the .f3d import, mitcad#95).
impl<S> Cache<S> {
    /// A copy for a document evaluated on another thread
    /// ([`crate::Document::fork`]): the same results (shared) and budget,
    /// without the result store.
    pub(crate) fn fork(&self) -> Self {
        let entries = self
            .entries
            .iter()
            .map(|(uid, list)| {
                let list = list
                    .iter()
                    .map(|e| CacheEntry {
                        def: e.def.clone(),
                        output: e.output.clone(),
                        bytes: e.bytes,
                        used: e.used,
                    })
                    .collect();
                (*uid, list)
            })
            .collect();
        Self {
            entries,
            store: None,
            budget: self.budget,
            bytes: self.bytes,
            clock: self.clock,
            stats: CacheStats::default(),
            written_from: Vec::new(),
            preview: None,
            workers: 1,
            split_components: false,
            final_bodies: None,
            found_edges: Arc::clone(&self.found_edges),
            gone_edges: Arc::clone(&self.gone_edges),
            edge_places: Arc::clone(&self.edge_places),
            copied: None,
            symmetry: Arc::clone(&self.symmetry),
            tried_conversions: Arc::clone(&self.tried_conversions),
            previewed_tools: Arc::default(),
            edit_solve: None,
            joint_work: Arc::clone(&self.joint_work),
            position_stops: self.position_stops.clone(),
        }
    }

    /// Takes the newest results of `uids` from `other` (a fork's), as if
    /// they had been evaluated here; returns how many.
    pub(crate) fn adopt(&mut self, other: &Cache<S>, uids: &[FeatureUid]) -> usize {
        let mut adopted = 0;
        for uid in uids {
            let Some(theirs) = other.entries.get(uid).and_then(|l| l.front()) else {
                continue;
            };
            let used = self.tick();
            let entries = self.entries.entry(*uid).or_default();
            if let Some(i) = entries
                .iter()
                .position(|e| Arc::ptr_eq(&e.output, &theirs.output))
            {
                let mut known = entries.remove(i).expect("index is in range");
                known.used = used;
                entries.push_front(known);
                continue;
            }
            entries.push_front(CacheEntry {
                def: theirs.def.clone(),
                output: theirs.output.clone(),
                bytes: theirs.bytes,
                used,
            });
            self.bytes += theirs.bytes;
            while entries.len() > ENTRIES_PER_FEATURE {
                let dropped = entries.pop_back().expect("more than the limit");
                self.bytes -= dropped.bytes;
                self.stats.evicted += 1;
                self.stats.evicted_bytes += dropped.bytes;
            }
            adopted += 1;
        }
        self.trim();
        adopted
    }
}

// The edges features found (mitcad#3673).
impl<S> Cache<S> {
    pub(crate) fn with_gone_edges(gone_edges: Arc<FoundEdges>) -> Self {
        Self {
            found_edges: Arc::clone(&gone_edges),
            gone_edges,
            ..Self::default()
        }
    }

    /// The empty cache to evaluate the design `state` of a file with, as
    /// opening the file makes the document's ([`crate::Document::from_state`]):
    /// the edges its features found and where they were, from the file, and
    /// `store` behind it (a linked design's, mitcad#6131).
    pub(crate) fn for_design(state: &DocState, store: Option<ResultStore>) -> Self {
        let mut cache = Self::with_gone_edges(Arc::clone(&state.found_edges));
        cache.edge_places = Arc::clone(&state.edge_places);
        cache.store = store;
        cache
    }

    /// Keeps the edges a result of feature `uid` found by their names
    /// with those it found before ([`Cache::found_edges`]): the map is
    /// copied (once per recompute, which holds the copy it began with)
    /// only when one of them is new.
    pub(crate) fn note_found_edges(&mut self, uid: FeatureUid, edges: &[crate::topo::EdgeName]) {
        let known = self.found_edges.get(&uid);
        if edges.iter().all(|e| known.is_some_and(|k| k.contains(e))) {
            return;
        }
        Arc::make_mut(&mut self.found_edges)
            .entry(uid)
            .or_default()
            .extend(edges.iter().cloned());
    }

    /// Keeps where the edges a result of feature `uid` found by their
    /// names were (mitcad#4547, [`Cache::edge_places`]), in place of the
    /// places it kept for them before: the map is copied only when a place
    /// is new or moved.
    pub(crate) fn note_edge_places(
        &mut self,
        uid: FeatureUid,
        places: &[(crate::topo::EdgeName, [f64; 3])],
    ) {
        let known = self.edge_places.get(&uid);
        if places
            .iter()
            .all(|(edge, at)| known.and_then(|k| k.get(edge)) == Some(at))
        {
            return;
        }
        Arc::make_mut(&mut self.edge_places)
            .entry(uid)
            .or_default()
            .extend(places.iter().cloned());
    }

    fn note_gone_edges(
        &mut self,
        uid: FeatureUid,
        found: &[crate::topo::EdgeName],
        gone: &[crate::topo::EdgeName],
    ) {
        let before = self.gone_edges.get(&uid);
        if gone.is_empty() && !before.is_some_and(|edges| found.iter().any(|e| edges.contains(e))) {
            return;
        }
        let mut edges = before.cloned().unwrap_or_default();
        for edge in found {
            edges.remove(edge);
        }
        edges.extend(gone.iter().cloned());
        if before == Some(&edges) {
            return;
        }
        let known = Arc::make_mut(&mut self.gone_edges);
        if edges.is_empty() {
            known.remove(&uid);
        } else {
            known.insert(uid, edges);
        }
    }
}

// Rolled-back features evaluated in the background (mitcad#1267,
// `document/rolled_back.rs`).
impl<S> Cache<S> {
    /// The memory the cached results that `held` hold take (each result
    /// once), estimated: what the cache cannot drop for its budget.
    #[doc(hidden)]
    pub fn held_bytes<'a>(&self, held: impl IntoIterator<Item = &'a FeatureResult<S>>) -> u64
    where
        S: 'a,
    {
        let mut seen = HashSet::new();
        held.into_iter()
            .filter_map(|r| {
                let output = r.output.as_ref()?;
                if !seen.insert(Arc::as_ptr(output)) {
                    return None;
                }
                self.entries
                    .get(&r.uid)?
                    .iter()
                    .find(|e| Arc::ptr_eq(&e.output, output))
                    .map(|e| e.bytes)
            })
            .sum()
    }

    /// Takes the newest result of each of `uids` from `other` (a fork's)
    /// that this cache does not have, in the order of `uids`, as if
    /// evaluated here; the results this cache has stay as they are. With
    /// `room`, it stops before the results taken would take more memory
    /// than that. Does not trim: the caller does once the fork is gone.
    /// Returns how many were taken.
    #[doc(hidden)]
    pub fn adopt_new(&mut self, other: &Cache<S>, uids: &[FeatureUid], room: Option<u64>) -> usize {
        let mut adopted = 0;
        let mut taken = 0u64;
        for uid in uids {
            let Some(theirs) = other.entries.get(uid).and_then(|l| l.front()) else {
                continue;
            };
            let known = self
                .entries
                .get(uid)
                .is_some_and(|l| l.iter().any(|e| Arc::ptr_eq(&e.output, &theirs.output)));
            if known {
                continue;
            }
            if room.is_some_and(|room| taken + theirs.bytes > room) {
                break;
            }
            taken += theirs.bytes;
            let used = self.tick();
            let entries = self.entries.entry(*uid).or_default();
            entries.push_front(CacheEntry {
                def: theirs.def.clone(),
                output: theirs.output.clone(),
                bytes: theirs.bytes,
                used,
            });
            self.bytes += theirs.bytes;
            while entries.len() > ENTRIES_PER_FEATURE {
                let dropped = entries.pop_back().expect("more than the limit");
                self.bytes -= dropped.bytes;
                self.stats.evicted += 1;
                self.stats.evicted_bytes += dropped.bytes;
            }
            adopted += 1;
        }
        adopted
    }
}

impl<S: Clone> Recomputed<S> {
    /// A copy for a forked document ([`crate::Document::fork`]); the
    /// results are shared.
    pub(crate) fn fork(&self) -> Self {
        Self {
            sheets: self.sheets.clone(),
            sheet_rules: self.sheet_rules.clone(),
            results: self
                .results
                .iter()
                .map(|r| FeatureResult {
                    uid: r.uid,
                    status: r.status.clone(),
                    output: r.output.clone(),
                    applied_warnings: r.applied_warnings.clone(),
                })
                .collect(),
            bodies: self.bodies.clone(),
            owners: self.owners.clone(),
            owned: self.owned.clone(),
            sketches: self.sketches.clone(),
            datums: self.datums.clone(),
            placements: self.placements.clone(),
            as_built: self.as_built.clone(),
            unposed: self.unposed.clone(),
            evaluated: Vec::new(),
            times: Vec::new(),
            restored: Vec::new(),
            restore_times: Vec::new(),
            joints: self.joints.clone(),
            measured: self.measured.clone(),
            split_pieces: self.split_pieces.clone(),
            changed_pieces: self.changed_pieces.clone(),
            gone_pieces: self.gone_pieces.clone(),
            machined: self.machined.clone(),
            preview_tool: self.preview_tool.clone(),
            preview_lines: self.preview_lines.clone(),
            resume: None,
            stops: self.stops.clone(),
            position_reads: self.position_reads.clone(),
        }
    }

    /// The start of a recompute that goes on after this one's features
    /// ([`recompute_after`]): its results so far, without what the
    /// recompute itself did (evaluated, restored, measured), what it makes
    /// at its end (the bodies, the joints' frames) and its preview's tool.
    fn continued(&self) -> Self {
        Self {
            sheets: self.sheets.clone(),
            sheet_rules: self.sheet_rules.clone(),
            results: self
                .results
                .iter()
                .map(|r| FeatureResult {
                    uid: r.uid,
                    status: r.status.clone(),
                    output: r.output.clone(),
                    applied_warnings: r.applied_warnings.clone(),
                })
                .collect(),
            owners: self.owners.clone(),
            owned: self.owned.clone(),
            sketches: self.sketches.clone(),
            datums: self.datums.clone(),
            placements: self.placements.clone(),
            // A timeline with joints does not go on (`not_resumable`): the
            // free parts of flexible occurrences, where they are kept and
            // moved by the Move features (mitcad#2016, mitcad#2025), are
            // all that the joints' results hold.
            joints: crate::joints::JointsState {
                flexed: self.joints.flexed.clone(),
                free_moves: self.joints.free_moves.clone(),
                ..crate::joints::JointsState::default()
            },
            split_pieces: self.split_pieces.clone(),
            changed_pieces: self.changed_pieces.clone(),
            gone_pieces: self.gone_pieces.clone(),
            machined: self.machined.clone(),
            // Where the posed occurrences are built (mitcad#4340).
            unposed: self.unposed.clone(),
            ..Self::default()
        }
    }
}

/// Whether a feature is evaluated anew by every recompute. These cheap
/// evaluations bind definition-state occurrence IDs. An edit can allocate
/// new IDs for an earlier definition, so geometry/placement reads alone
/// are not a sufficient cache key.
fn never_cached(def: &FeatureDef) -> bool {
    // Patterns and mirrors of components too (mitcad#3111).
    crate::features::component_pattern::places_components(def)
}

impl<S> Cache<S> {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn lookup(&mut self, entry: &FeatureEntry, env: &Env<'_, S>) -> Option<Arc<Output<S>>> {
        self.stats.lookups += 1;
        if never_cached(&entry.def) {
            return None;
        }
        let now = self.tick();
        let entries = self.entries.get_mut(&entry.uid)?;
        let index = entries
            .iter()
            .position(|e| e.def == entry.def && e.output.reads.iter().all(|r| r.matches(env)))?;
        let mut hit = entries.remove(index).expect("index is in range");
        hit.used = now;
        let output = hit.output.clone();
        entries.push_front(hit);
        self.stats.hits += 1;
        Some(output)
    }

    fn insert<K: Kernel<Shape = S>>(
        &mut self,
        kernel: &K,
        entry: &FeatureEntry,
        output: Arc<Output<S>>,
    ) {
        let bytes = output_bytes(kernel, &output);
        let used = self.tick();
        let entries = self.entries.entry(entry.uid).or_default();
        entries.push_front(CacheEntry {
            def: entry.def.clone(),
            output,
            bytes,
            used,
        });
        self.bytes += bytes;
        while entries.len() > ENTRIES_PER_FEATURE {
            let dropped = entries.pop_back().expect("more than the limit");
            self.bytes -= dropped.bytes;
            self.stats.evicted += 1;
            self.stats.evicted_bytes += dropped.bytes;
        }
        self.trim();
    }

    /// The result the store keeps for the inputs `env` gives, now in the
    /// cache too; `before_insert` sees it before it goes in. With an
    /// unpacker, the shapes of the bodies it sets stay packed (mitcad#858).
    fn restore<K: Kernel<Shape = S>>(
        &mut self,
        kernel: &K,
        entry: &FeatureEntry,
        def_fp: u128,
        env: &Env<'_, S>,
        unpacker: Option<&ShapeUnpacker<S>>,
        before_insert: impl FnOnce(&Self, &Output<S>),
    ) -> Option<Arc<Output<S>>> {
        let output = Arc::new(
            self.store
                .as_ref()?
                .find(kernel, entry, def_fp, env, unpacker)?,
        );
        before_insert(self, &output);
        self.insert(kernel, entry, output.clone());
        self.stats.restored += 1;
        Some(output)
    }

    /// The most memory the cache's results may take (estimated); None: no
    /// limit. Results go at once when they take more.
    pub fn set_budget(&mut self, budget: Option<u64>) {
        self.budget = budget;
        self.trim();
    }

    pub fn budget(&self) -> Option<u64> {
        self.budget
    }

    /// Whether a result of `bytes` going in would make the cache drop
    /// results for its budget ([`Cache::trim`]).
    fn would_trim(&self, bytes: u64) -> bool {
        self.budget
            .is_some_and(|budget| self.bytes + bytes > budget)
    }

    /// The memory the results take, estimated.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Drops the results used longest ago until they fit the budget,
    /// leaving those a result of the document holds.
    pub fn trim(&mut self) {
        let Some(budget) = self.budget else {
            return;
        };
        while self.bytes > budget && self.drop_oldest() {}
    }

    /// An empty cache with this one's budget, workers and counts, without
    /// its results or result store: a recompute with it evaluates every
    /// feature again (Recompute All, mitcad#1982). The edges features
    /// found stay (mitcad#3673): no result, they say why an edge is gone.
    pub(crate) fn emptied(&self) -> Self {
        Self {
            budget: self.budget,
            stats: self.stats,
            workers: self.workers,
            split_components: self.split_components,
            found_edges: Arc::clone(&self.found_edges),
            gone_edges: Arc::clone(&self.gone_edges),
            edge_places: Arc::clone(&self.edge_places),
            joint_work: Arc::new(self.joint_work.emptied()),
            ..Self::default()
        }
    }

    /// Drops every result no result of the document holds, and the thread
    /// conversions tried; returns the results' number and bytes.
    pub fn clear(&mut self) -> (u64, u64) {
        self.tried_conversions.clear();
        self.position_stops.clear();
        self.previewed_tools.clear();
        let before = (self.stats.evicted, self.stats.evicted_bytes);
        while self.drop_oldest() {}
        (
            self.stats.evicted - before.0,
            self.stats.evicted_bytes - before.1,
        )
    }

    /// Drops the result used longest ago that nothing else holds.
    fn drop_oldest(&mut self) -> bool {
        let oldest = self
            .entries
            .iter()
            .flat_map(|(uid, list)| list.iter().enumerate().map(move |(i, e)| (*uid, i, e)))
            .filter(|(_, _, e)| Arc::strong_count(&e.output) == 1)
            .min_by_key(|(_, _, e)| e.used)
            .map(|(uid, i, _)| (uid, i));
        let Some((uid, i)) = oldest else {
            return false;
        };
        let list = self.entries.get_mut(&uid).expect("found above");
        let dropped = list.remove(i).expect("found above");
        if list.is_empty() {
            self.entries.remove(&uid);
        }
        self.bytes -= dropped.bytes;
        self.stats.evicted += 1;
        self.stats.evicted_bytes += dropped.bytes;
        true
    }

    /// What each feature's results take, the largest first.
    pub fn usage(&self) -> Vec<CacheUsage> {
        let mut usage: Vec<CacheUsage> = self
            .entries
            .iter()
            .map(|(uid, list)| CacheUsage {
                uid: *uid,
                type_name: list.front().map_or("", |e| e.def.type_name()),
                results: list.len(),
                bytes: list.iter().map(|e| e.bytes).sum(),
            })
            .collect();
        usage.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.uid.cmp(&b.uid)));
        usage
    }

    /// What the feature `uid` gave when it was last evaluated or found
    /// here, while the cache keeps it (a failure is not kept).
    pub(crate) fn last_output(&self, uid: FeatureUid) -> Option<&Output<S>> {
        self.entries.get(&uid)?.front().map(|entry| &*entry.output)
    }

    /// The definition a feature's result was evaluated from, while the
    /// cache keeps it (mitcad#679: the `sketch` query shows a sketch's
    /// evaluated solve while its definition is the same).
    pub(crate) fn definition_of(
        &self,
        uid: FeatureUid,
        output: &Arc<Output<S>>,
    ) -> Option<&FeatureDef> {
        self.entries
            .get(&uid)?
            .iter()
            .find(|e| Arc::ptr_eq(&e.output, output))
            .map(|e| &e.def)
    }
}

/// The evaluated timeline.
pub struct Recomputed<S> {
    pub sheets: crate::sheet::SheetStates,
    pub sheet_rules: crate::sheet::SheetRules,
    /// One per timeline feature, in timeline order.
    pub results: Vec<FeatureResult<S>>,
    /// The bodies at the marker, of every component, each in its
    /// component's coordinates.
    pub bodies: Arc<BodyState<S>>,
    /// The component each body at the marker belongs to (F6). Changed
    /// only through [`Recomputed::own`] and [`Recomputed::disown`], which
    /// keep `owned` with it.
    pub owners: BTreeMap<BodyUid, ComponentUid>,
    /// `owners` by component (mitcad#3721): each component's bodies at
    /// the marker, for [`crate::Document::component_bodies`], which went
    /// through every body for each occurrence.
    pub owned: BTreeMap<ComponentUid, BTreeSet<BodyUid>>,
    pub sketches: BTreeMap<FeatureUid, Versioned<Arc<SketchOutput>>>,
    /// The datums of construction features before the marker.
    pub datums: BTreeMap<FeatureUid, Versioned<Datum>>,
    /// Every occurrence's placement at the marker: its own transform, moved
    /// by the timeline features before the marker.
    pub placements: BTreeMap<OccurrenceUid, Transform>,
    /// Where each occurrence a joint, constraint set or rigid group moved
    /// was before the first of them moved it (mitcad#3494: where it is
    /// built, shown while its Assembly Pose is off).
    pub as_built: BTreeMap<OccurrenceUid, Transform>,
    /// Where the posed occurrences are built (mitcad#4340): what the
    /// features that build geometry read in place of the poses, so that a
    /// pose changes no shape (`assembly_pose::Unposed`).
    pub(crate) unposed: crate::assembly_pose::Unposed,
    /// Features evaluated by this recompute (cache misses), in order.
    pub evaluated: Vec<FeatureUid>,
    /// How long each of `evaluated` took (P10: which features make a
    /// recompute slow).
    pub times: Vec<Duration>,
    /// Features whose results came from the result store (P7d), in order,
    /// and how long reading each took.
    pub restored: Vec<FeatureUid>,
    pub restore_times: Vec<Duration>,
    /// Joints and rigid groups before the marker (mitcad#55).
    pub joints: crate::joints::JointsState,
    /// The values driven dimensions measured where they differ from their
    /// reference parameters' (mitcad#231): later features used them, and
    /// the document takes them.
    pub measured: Vec<(ParamId, f64)>,
    /// What the features that used it remember of the pieces they split
    /// bodies into (mitcad#408): the document takes it.
    pub split_pieces: crate::features::SplitPieces,
    /// Bodies that are other pieces of a split than before, with the
    /// warning of the features that name them, and pieces no longer made,
    /// with the feature that made them, at the marker.
    pub changed_pieces: BTreeMap<BodyUid, String>,
    pub gone_pieces: BTreeMap<BodyUid, FeatureUid>,
    /// What the open command's preview shows of the previewed feature
    /// besides its result ([`crate::features::Evaluate::preview_tool`],
    /// mitcad#712): made by a recompute for [`Cache::preview`] only, never
    /// cached.
    pub preview_tool: Option<S>,
    /// What lines the open command's preview draws of the previewed feature
    /// ([`crate::features::Evaluate::preview_lines`], mitcad#4669: a loft's
    /// connection lines): made as `preview_tool` is, never cached.
    pub preview_lines: Vec<Vec<[f64; 3]>>,
    /// What a later recompute needs to go on after this one's features
    /// (mitcad#841, [`recompute_after`]); None when it cannot.
    pub(crate) resume: Option<ResumePoint<S>>,
    /// The same with joints before the marker, which leave no `resume`: the
    /// walk at a few places of the timeline (mitcad#7018,
    /// `recompute/stops.rs`).
    pub(crate) stops: Option<Arc<stops::Stops<S>>>,
    /// The occurrences assembly cuts machined before the marker
    /// (mitcad#2131): the document shows their pieces in place of the
    /// bodies they stand for.
    pub machined: crate::assembly_cut::Machined,
    /// What the features of each saved Position's evaluation read, by the
    /// Position's id (mitcad#5094, `recompute/positions.rs`): a parameter
    /// edit keeps these results without going through the timeline also
    /// where features see geometry in Positions, when none of those reads
    /// changed either, and recomputes when one did where the design's own
    /// values stay (mitcad#6732, `document/history_reuse.rs`).
    pub(crate) position_reads: Arc<positions::PositionReads>,
}

/// Where a recompute ended, for one that goes on after its features
/// ([`recompute_after`]): the timeline it evaluated, which every feature
/// before the marker was, the assembly its features were placed in, each
/// component's bodies at its end, and the parameters its driven dimensions
/// and bound lengths measure, with their values (bits) at its end.
pub(crate) struct ResumePoint<S> {
    features: Vec<Arc<FeatureEntry>>,
    assembly: crate::assembly::Assembly,
    components: BTreeMap<ComponentUid, Arc<BodyState<S>>>,
    measured: Vec<(ParamId, Option<u64>)>,
}

impl<S> Default for Recomputed<S> {
    fn default() -> Self {
        Self {
            sheets: BTreeMap::new(),
            sheet_rules: BTreeMap::new(),
            results: Vec::new(),
            bodies: Arc::new(BTreeMap::new()),
            owners: BTreeMap::new(),
            owned: BTreeMap::new(),
            sketches: BTreeMap::new(),
            datums: BTreeMap::new(),
            placements: BTreeMap::new(),
            as_built: BTreeMap::new(),
            unposed: crate::assembly_pose::Unposed::default(),
            evaluated: Vec::new(),
            times: Vec::new(),
            restored: Vec::new(),
            restore_times: Vec::new(),
            joints: crate::joints::JointsState::default(),
            measured: Vec::new(),
            split_pieces: BTreeMap::new(),
            changed_pieces: BTreeMap::new(),
            gone_pieces: BTreeMap::new(),
            preview_tool: None,
            preview_lines: Vec::new(),
            resume: None,
            stops: None,
            machined: crate::assembly_cut::Machined::default(),
            position_reads: Arc::default(),
        }
    }
}

impl<S> Recomputed<S> {
    /// A body as it was before the feature at `position` of the timeline;
    /// none when the body was not there then.
    pub(crate) fn body_before(&self, position: usize, body: BodyUid) -> Option<&S> {
        self.results
            .iter()
            .take(position)
            .rev()
            .filter_map(|result| result.output.as_deref())
            .find_map(|output| {
                output.changes.iter().rev().find_map(|change| match change {
                    Change::Set(uid, shape) if *uid == body => Some(Some(&shape.value)),
                    Change::Remove(uid) if *uid == body => Some(None),
                    _ => None,
                })
            })
            .flatten()
    }

    /// The parameters this recompute's driven dimensions and bound lengths
    /// measured (mitcad#5094, `document/history_reuse.rs`): those that
    /// differ from their reference parameters, and with a resume point
    /// every one of them.
    pub(crate) fn measured_params(&self) -> impl Iterator<Item = ParamId> + '_ {
        self.measured.iter().map(|(id, _)| *id).chain(
            self.resume
                .iter()
                .flat_map(|point| point.measured.iter().map(|(id, _)| *id)),
        )
    }

    pub fn result(&self, uid: FeatureUid) -> Option<&FeatureResult<S>> {
        self.results.iter().find(|r| r.uid == uid)
    }

    /// The bodies of a component at the marker, in the order of their uids
    /// (mitcad#3721: through `owned`, not through every body).
    pub fn bodies_of(&self, component: ComponentUid) -> Vec<BodyUid> {
        self.owned
            .get(&component)
            .map(|bodies| bodies.iter().copied().collect())
            .unwrap_or_default()
    }

    /// The component a body at the marker belongs to.
    pub(crate) fn component_of(&self, body: BodyUid) -> Option<ComponentUid> {
        match self.owners.get(&body).copied() {
            // A machined piece: the component it machines (mitcad#2131).
            Some(crate::assembly_cut::MACHINED_HOLDER) => self
                .machined
                .component_of(body)
                .map(|(_, component)| component),
            owner => owner,
        }
    }

    /// Gives `body` to `component`; the component it belonged to before,
    /// if any.
    fn own(&mut self, body: BodyUid, component: ComponentUid) -> Option<ComponentUid> {
        let old = self.owners.insert(body, component);
        if let Some(old) = old
            && old != component
            && let Some(bodies) = self.owned.get_mut(&old)
        {
            bodies.remove(&body);
            if bodies.is_empty() {
                self.owned.remove(&old);
            }
        }
        self.owned.entry(component).or_default().insert(body);
        old
    }

    /// Takes `body` from its component; that component, if any.
    fn disown(&mut self, body: BodyUid) -> Option<ComponentUid> {
        let old = self.owners.remove(&body)?;
        if let Some(bodies) = self.owned.get_mut(&old) {
            bodies.remove(&body);
            if bodies.is_empty() {
                self.owned.remove(&old);
            }
        }
        Some(old)
    }

    /// Makes these results, those of a state with the assembly `before`,
    /// the results of `assembly`, which evaluates as `before` does
    /// (mitcad#3631: other names, another active component, empty
    /// components made or deleted; the document checks it): the
    /// occurrences no longer there lose their placements, the new ones are
    /// where they are placed, as a recompute from the start would have
    /// them, and when these results were made in `before` itself, a later
    /// recompute goes on after their features ([`recompute_after`]) in the
    /// new assembly.
    pub(crate) fn take_alike_assembly(
        &mut self,
        before: &crate::assembly::Assembly,
        assembly: &crate::assembly::Assembly,
    ) {
        self.placements
            .retain(|uid, _| assembly.occurrence(*uid).is_some());
        for occurrence in assembly.occurrences.iter().filter(|o| o.pattern.is_none()) {
            self.placements
                .entry(occurrence.uid)
                .or_insert(occurrence.transform);
        }
        self.unposed.rebuild(&self.placements);
        // (Results of an older assembly, which a command changed without a
        // recompute in another way, keep it: a later recompute then goes
        // through the timeline and checks each feature's reads.)
        if let Some(point) = &mut self.resume
            && point.assembly.same_but_counters(before)
        {
            point.assembly = assembly.clone();
        }
    }

    /// The number of features a recompute of `state` takes from these
    /// results instead of going through them ([`recompute_after`]); None
    /// when it goes through the timeline from the start (tests).
    #[cfg(test)]
    pub(crate) fn resumes_after(&self, state: &DocState) -> Option<usize> {
        resume_point(self, state, None).map(|point| point.features.len())
    }
}

/// Evaluates `state`'s timeline up to the marker. With a monitor, it
/// reports each feature and stops with [`Cancelled`] when asked, also
/// inside an evaluation where the kernel can ([`Kernel::interruptible`]);
/// what was evaluated before the request stays in the cache.
pub(crate) fn recompute<K: Kernel>(
    kernel: &K,
    state: &DocState,
    cache: &mut Cache<K::Shape>,
    monitor: Option<&Arc<RecomputeMonitor>>,
) -> Result<Recomputed<K::Shape>, Cancelled> {
    recompute_after(kernel, state, cache, monitor, None)
}

/// Like [`recompute`]; `before` is the result of an earlier state. When
/// `state` begins with the features `before` evaluated, the same entries
/// (an import's batches appended at the end, mitcad#841), and nothing they
/// read of the state changed ([`resume_point`]), their results are taken
/// from `before` and only the features after them are looked up and
/// evaluated: the result is the one a recompute from the start makes,
/// which would find each of them in the cache, without going through
/// them. A timeline with joints goes on from the last place its walk was
/// kept at that nothing changed before (mitcad#7018, `recompute/stops.rs`),
/// also for a preview. Otherwise the timeline is evaluated from the start.
///
/// With workers (`Cache::workers` above one) the features of
/// independent components are evaluated ahead on threads of their own and
/// taken in timeline order (`recompute/ahead.rs`, mitcad#842): the result,
/// the cache and what the monitor is told are those without workers.
pub(crate) fn recompute_after<K: Kernel>(
    kernel: &K,
    state: &DocState,
    cache: &mut Cache<K::Shape>,
    monitor: Option<&Arc<RecomputeMonitor>>,
    before: Option<&Recomputed<K::Shape>>,
) -> Result<Recomputed<K::Shape>, Cancelled> {
    (ModelTable::<K>::of().recompute)(kernel, state, cache, monitor, before)
}

/// [`recompute_after`] itself, for the table.
pub(crate) fn recompute_here<K: Kernel>(
    kernel: &K,
    state: &DocState,
    cache: &mut Cache<K::Shape>,
    monitor: Option<&Arc<RecomputeMonitor>>,
    before: Option<&Recomputed<K::Shape>>,
) -> Result<Recomputed<K::Shape>, Cancelled> {
    let total = state.marker.min(state.features.len());
    cache.symmetry.next_round();
    cache.joint_work.next_round();
    // The saved Positions the features see geometry in, each evaluated as
    // the design with its values (mitcad#3395); none and no work without
    // such features.
    let (positions, position_reads) = positions::evaluate(kernel, state, cache, monitor)?;
    let positions = Arc::new(positions);
    // (A copy: the evaluations below borrow it while the cache changes.)
    let written_from = cache.written_from.clone();
    let resumed = match before {
        Some(before) if cache.preview.is_none() => {
            resume_point(before, state, Some(positions.as_ref())).map(|point| (before, point))
        }
        _ => None,
    };
    // With joints: the walk itself, as it was kept before the change.
    let kept = before.and_then(|before| before.stops.as_deref());
    let stop = match resumed {
        Some(_) => None,
        None => kept.and_then(|kept| kept.last_for(state, &positions, cache.preview)),
    };
    let params = Cow::Borrowed(&state.parameters);
    // Where the features to go through begin.
    let first;
    let mut walk = match (resumed, stop) {
        (Some((before, point)), _) => {
            first = point.features.len();
            Walk {
                done: before.continued(),
                components: point.components.clone(),
                params,
                measured_ids: point.measured.iter().map(|(id, _)| *id).collect(),
                touched: Vec::new(),
                not_resumable: false,
                evaluates_anew: false,
                joint_values: stops::JointValues::default(),
                unpacker: None,
                pending: BTreeMap::new(),
                planner: None,
                found_edges: Arc::clone(&cache.found_edges),
                edge_places: Arc::clone(&cache.edge_places),
                symmetry: Arc::clone(&cache.symmetry),
                tried_conversions: Arc::clone(&cache.tried_conversions),
                previewed_tools: Arc::clone(&cache.previewed_tools),
                source_evaluations: Arc::default(),
                edit_solve: cache.edit_solve.clone(),
                positions: Arc::clone(&positions),
            }
        }
        (None, Some(stop)) => {
            first = stop.at();
            Walk {
                done: stop.done(),
                components: stop.components(),
                params,
                measured_ids: stop.measured_ids(),
                touched: Vec::new(),
                // (There are joints, as when the walk was kept.)
                not_resumable: true,
                evaluates_anew: false,
                joint_values: stop.joint_values(),
                unpacker: None,
                pending: stop.pending(),
                planner: None,
                found_edges: Arc::clone(&cache.found_edges),
                edge_places: Arc::clone(&cache.edge_places),
                symmetry: Arc::clone(&cache.symmetry),
                tried_conversions: Arc::clone(&cache.tried_conversions),
                previewed_tools: Arc::clone(&cache.previewed_tools),
                source_evaluations: Arc::default(),
                edit_solve: cache.edit_solve.clone(),
                positions: Arc::clone(&positions),
            }
        }
        (None, None) => {
            first = 0;
            let placements = state
                .assembly
                .occurrences
                .iter()
                .filter(|o| o.pattern.is_none())
                // A posed occurrence starts where it is posed
                // (mitcad#3494): the timeline's features and joints move
                // it from there.
                .map(|o| {
                    let start = state.assembly.poses.start(o.uid);
                    (o.uid, start.unwrap_or(o.transform))
                })
                .collect();
            // Where the posed ones are built, which the features that
            // build geometry read (mitcad#4340): a pose changes no shape.
            let unposed = crate::assembly_pose::Unposed::start(&state.assembly, &placements);
            // The free parts of flexible occurrences where drags left
            // them (mitcad#2016).
            let joints = crate::joints::JointsState {
                flexed: crate::joints::kept_flexed(&state.assembly),
                ..crate::joints::JointsState::default()
            };
            Walk {
                done: Recomputed {
                    placements,
                    unposed,
                    joints,
                    ..Recomputed::default()
                },
                components: BTreeMap::new(),
                params,
                measured_ids: Vec::new(),
                touched: Vec::new(),
                not_resumable: false,
                evaluates_anew: false,
                joint_values: stops::JointValues::default(),
                unpacker: None,
                pending: BTreeMap::new(),
                planner: None,
                found_edges: Arc::clone(&cache.found_edges),
                edge_places: Arc::clone(&cache.edge_places),
                symmetry: Arc::clone(&cache.symmetry),
                tried_conversions: Arc::clone(&cache.tried_conversions),
                previewed_tools: Arc::clone(&cache.previewed_tools),
                source_evaluations: Arc::default(),
                edit_solve: cache.edit_solve.clone(),
                positions: Arc::clone(&positions),
            }
        }
    };
    walk.done.joints.index.work = Arc::clone(&cache.joint_work);
    let run = Run {
        kernel,
        state,
        monitor,
        written_from: &written_from,
        total,
    };
    // Workers evaluate ahead in a plain recompute only: not for a preview
    // (its tool is made beside the result), not while base features adopt
    // the shapes they were written from (those are the recompute's
    // kernel's), and not on another recompute's worker.
    let workers = cache.workers > 1
        && cache.preview.is_none()
        && written_from.is_empty()
        && !ahead::on_worker();
    // Results restored from the store keep the shapes of the bodies they
    // set packed until something may read them (mitcad#858; the module
    // comment): not with workers, which read the body states on their own
    // threads, nor for a preview.
    if cache.workers <= 1
        && cache.preview.is_none()
        && cache.store.is_some()
        && crate::store::lazy_restore()
    {
        walk.unpacker = kernel.shape_unpacker().ok();
    }
    // The bodies no later feature changes, into the feed the cache was
    // given (mitcad#881): only a recompute through the whole timeline
    // from its start, not a preview's. Closed when the walk goes, however
    // the recompute ends.
    if let Some(feed) = cache.final_bodies.take() {
        if first == 0 && resumed.is_none() && cache.preview.is_none() {
            walk.planner = Some(final_bodies::Planner::new(state, total, feed));
        } else {
            feed.close();
        }
    }
    let count = state.features.len();
    // The places a later recompute can go on from with joints; none after
    // a preview's, nor after a recompute that took the results themselves
    // of an earlier one, which its command may have added notes to.
    let mut keeper = stops::Keeper::new(
        state,
        kept,
        stop,
        cache.preview.is_none() && (resumed.is_none() || first == 0),
    );
    let mut position = first;
    while position < count {
        keeper.before(&mut walk, position);
        if workers && position < total {
            let window = ahead::plan(state, cache, &walk, position, total);
            if window.parallel() && ahead::run_window(&run, cache, &mut walk, position, &window)? {
                position = window.end;
                continue;
            }
            // Nothing to evaluate side by side: the window's features, or
            // the barrier that ends it, one after another.
            let end = window.end.max(position + 1);
            for at in position..end {
                step(&run, cache, &mut walk, at, None)?;
            }
            position = end;
            continue;
        }
        step(&run, cache, &mut walk, position, None)?;
        position += 1;
    }
    // The bodies left are the result's: their shapes unpacked.
    walk.unpack_pending();
    keeper.before(&mut walk, count);
    let Walk {
        mut done,
        components,
        params,
        mut measured_ids,
        touched,
        not_resumable,
        evaluates_anew: _,
        joint_values: _,
        unpacker: _,
        pending: _,
        planner: _,
        found_edges: _,
        edge_places: _,
        symmetry: _,
        tried_conversions: _,
        previewed_tools: _,
        source_evaluations: _,
        edit_solve: _,
        positions: _,
    } = walk;
    let all = match resumed {
        // The earlier result's bodies with those the features after it
        // set or removed: a body is in the component that owns it.
        Some((before, _)) => {
            let mut all = (*before.bodies).clone();
            for uid in touched {
                let body = done
                    .owners
                    .get(&uid)
                    .and_then(|owner| components.get(owner))
                    .and_then(|bodies| bodies.get(&uid));
                match body {
                    Some(body) => {
                        all.insert(uid, body.clone());
                    }
                    None => {
                        all.remove(&uid);
                    }
                }
            }
            all
        }
        None => {
            let mut all = BTreeMap::new();
            for bodies in components.values() {
                all.extend(bodies.iter().map(|(uid, b)| (*uid, b.clone())));
            }
            all
        }
    };
    done.bodies = Arc::new(all);
    // What the Positions' evaluations read (mitcad#5094).
    done.position_reads = Arc::new(position_reads);
    // The joints' frames and values where the occurrences are at the
    // marker.
    crate::joints::finish(&mut done.joints, &done.placements);
    // The rows a later feature moved off warn on their sets (mitcad#3727).
    moved_off::warn(state, &mut done);
    // The features that hold linked designs' bodies, of what failed in the
    // designs (mitcad#7658).
    crate::source_failures::warn(state, &mut done);
    // Names of a coil's faces outside the features that may have been saved
    // for others (mitcad#7056).
    crate::features::tell_elsewhere(kernel, state, &mut done);
    if let Some(monitor) = monitor {
        monitor.finish(total);
    }
    // (Not after a preview's recompute, nor with features after the
    // marker: a later recompute could not take this one's results as
    // those of its first features.)
    if !not_resumable && cache.preview.is_none() && state.marker >= state.features.len() {
        measured_ids.sort_unstable();
        measured_ids.dedup();
        done.resume = Some(ResumePoint {
            features: state.features.clone(),
            assembly: state.assembly.clone(),
            components,
            measured: measured_ids
                .into_iter()
                .map(|id| (id, params.read_bits(id)))
                .collect(),
        });
    }
    done.stops = keeper.finish(state);
    Ok(done)
}

/// The bodies whose states hold a stand-in, with the restored results
/// that set them (mitcad#858).
#[doc(hidden)]
pub type Pending<S> = BTreeMap<BodyUid, Arc<Output<S>>>;

/// The version the result gives the body `uid` (its last change of it),
/// read without unpacking it.
fn set_version<S>(output: &Output<S>, uid: BodyUid) -> Option<Version> {
    output
        .changes
        .heads()
        .iter()
        .rev()
        .find_map(|head| match *head {
            ChangeHead::Set(set, version) if set == uid => Some(version),
            _ => None,
        })
}

/// Unpacks the shapes of the bodies `read` (each with the version its
/// state holds) whose states hold a stand-in: the restored results that
/// set them, each once, on the machine's threads (mitcad#886; a result's
/// several shapes too, mitcad#887). Whether any result was unpacked.
pub(crate) fn unpack_read<S: Send + Sync>(
    pending: &Pending<S>,
    read: impl IntoIterator<Item = (BodyUid, Version)>,
) -> bool {
    let mut packed: Vec<&Changes<S>> = Vec::new();
    let mut seen = HashSet::new();
    for (uid, version) in read {
        if let Some(output) = pending.get(&uid)
            && !output.changes.is_unpacked()
            && set_version(output, uid) == Some(version)
            && seen.insert(Arc::as_ptr(output))
        {
            packed.push(&output.changes);
        }
    }
    if packed.is_empty() {
        return false;
    }
    crate::store::in_parallel(&packed, |changes| changes.unpack_in_parallel());
    true
}

/// The shape of the body `uid` whose state holds `held`: where that is a
/// restored result's stand-in, the shape unpacked from the result
/// (mitcad#886; unpacked here if it was not yet).
pub(crate) fn held_shape<'a, S>(
    pending: &'a Pending<S>,
    uid: BodyUid,
    held: &'a Versioned<S>,
) -> &'a Versioned<S> {
    pending
        .get(&uid)
        .filter(|output| set_version(output, uid) == Some(held.version))
        .and_then(|output| {
            output
                .changes
                .unpacked()
                .iter()
                .rev()
                .find_map(|change| match change {
                    Change::Set(set, shape) if *set == uid => Some(shape),
                    _ => None,
                })
        })
        .unwrap_or(held)
}

/// What every feature of one recompute is evaluated with.
struct Run<'a, K: Kernel> {
    kernel: &'a K,
    state: &'a DocState,
    monitor: Option<&'a Arc<RecomputeMonitor>>,
    /// B-rep data of base features being added and the shapes it was
    /// written from (`Cache::written_from`).
    written_from: &'a [(Brep, K::Shape)],
    /// The features before the marker.
    total: usize,
}

/// What a recompute has made so far as it goes through the timeline. A
/// worker that evaluates features ahead goes on from a copy of its own
/// (`recompute/ahead.rs`).
struct Walk<'s, S> {
    done: Recomputed<S>,
    /// Each component's bodies; a feature sees only its own component's.
    components: BTreeMap<ComponentUid, Arc<BodyState<S>>>,
    /// The parameters with the values driven dimensions measured so far
    /// (mitcad#231). (Where a recompute goes on after an earlier one, the
    /// state holds what the earlier one measured: `resume_point`.)
    params: Cow<'s, Parameters>,
    /// The parameters driven dimensions and bound lengths measure.
    measured_ids: Vec<ParamId>,
    /// The bodies the features gone through set or removed, when the
    /// bodies at the end are the earlier result's with these changed.
    touched: Vec<BodyUid>,
    /// Whether a feature gone through keeps a later recompute from going
    /// on after this one's results: a joint (applied after its evaluation,
    /// on what the whole state holds; `recompute/stops.rs` keeps the walk
    /// for those) or a feature evaluated anew every time.
    not_resumable: bool,
    /// Whether one of them is a feature evaluated anew every time: the walk
    /// is not kept past it either (`recompute/stops.rs`).
    evaluates_anew: bool,
    /// The values the joints gone through read of parameters
    /// (`recompute/stops.rs`).
    joint_values: stops::JointValues,
    /// Results from the result store keep their bodies' shapes packed
    /// (mitcad#858): how they are unpacked, and what stands in the body
    /// states meanwhile; None: they are read whole.
    unpacker: Option<ShapeUnpacker<S>>,
    /// The bodies whose states hold a stand-in, with the result that sets
    /// them.
    pending: BTreeMap<BodyUid, Arc<Output<S>>>,
    /// Puts the bodies no later feature changes into the feed the cache
    /// was given (mitcad#881); None without one, and on a worker's copy.
    planner: Option<final_bodies::Planner<S>>,
    /// The edges each feature found in the recomputes before, as the
    /// cache held them when this one began (mitcad#3673): what the
    /// features read ([`Env::found_edges`]).
    found_edges: Arc<FoundEdges>,
    /// Where each feature's edges were when their names last found them, as
    /// the cache held them when this one began (mitcad#4547): what the
    /// features read ([`Env::edge_places`]).
    edge_places: Arc<EdgePlaces>,
    /// The cache's symmetry answers (mitcad#6117, [`Env::symmetry`]).
    symmetry: Arc<crate::features::component_pattern::SymmetryAnswers>,
    /// The cache's tried thread conversions (mitcad#6806,
    /// [`Env::tried_conversions`]).
    tried_conversions: Arc<crate::features::thread_conversion::TriedConversions<S>>,
    /// The cache's tools of the open command's preview (mitcad#6402,
    /// [`Env::previewed_tools`]).
    previewed_tools: Arc<crate::features::extrude::PreviewedTools<S>>,
    /// The library sources evaluated for derived parts so far, shared with
    /// the workers' copies (mitcad#6088, [`Env::source_evaluations`]).
    source_evaluations: Arc<crate::features::derived_part::SourceEvaluations<S>>,
    /// The solve of the sketch edit being applied (mitcad#6627,
    /// [`Env::edit_solve`]).
    edit_solve: Option<EditSolve>,
    /// The saved Positions the features see geometry in (mitcad#3395),
    /// evaluated before the walk ([`Env::positions`]).
    positions: Arc<PositionStates<S>>,
}

/// Where a feature's result came from, for the recompute's lists.
enum Came {
    Cache,
    /// The design it was copied from (mitcad#6081).
    Copied,
    /// The result store, read in this long.
    Store(Duration),
    /// An evaluation that took this long.
    Evaluated(Duration),
}

/// Goes through the feature at `position`: takes its result from the
/// cache, from the result store or from a worker that evaluated it ahead
/// (`ahead`, mitcad#842), or evaluates it, and applies the result.
fn step<K: Kernel>(
    run: &Run<'_, K>,
    cache: &mut Cache<K::Shape>,
    walk: &mut Walk<'_, K::Shape>,
    position: usize,
    mut ahead: Option<&mut ahead::Ahead<'_, '_, K::Shape>>,
) -> Result<(), Cancelled> {
    let (kernel, state, monitor) = (run.kernel, run.state, run.monitor);
    let entry = &state.features[position];
    if position < run.total
        && let Some(monitor) = monitor
    {
        monitor.enter(position, run.total)?;
    }
    let status = if position >= state.marker {
        Some(FeatureStatus::RolledBack)
    } else if entry.suppressed {
        Some(FeatureStatus::Suppressed)
    } else {
        None
    };
    if let Some(status) = status {
        walk.done.results.push(FeatureResult {
            uid: entry.uid,
            status,
            output: None,
            applied_warnings: None,
        });
        return Ok(());
    }
    if crate::joints::applies(&entry.def) || never_cached(&entry.def) {
        walk.not_resumable = true;
    }
    walk.note_for_stops(state, entry);
    if let FeatureDef::Sketch(def) = &entry.def {
        walk.measured_ids
            .extend(def.dimensions.iter().filter_map(|d| d.reference));
    }
    // A 3D sketch's driven dimensions (mitcad#1661).
    if let FeatureDef::SpatialSketch(def) = &entry.def {
        walk.measured_ids
            .extend(def.dimensions.iter().filter_map(|d| d.reference));
    }

    // (The component's bodies are let go once the output is there: a
    // second holder of them would make each body the feature sets copy
    // every body of the component, quadratic in its bodies, mitcad#413.)
    let own = walk
        .components
        .get(&entry.component)
        .cloned()
        .unwrap_or_default();
    // The result from the cache or the result store; else the definition's
    // fingerprint, to evaluate it with.
    // The open command's preview of the feature lists every component a
    // saved explicit cut reaches (mitcad#4588).
    let lists_targets = cache.preview == Some(entry.uid);
    let found = {
        let mut env = walk.env(state, entry, &own, run.written_from);
        env.lists_targets = lists_targets;
        match cache.lookup(entry, &env) {
            Some(output) => Ok((output, Came::Cache)),
            None => {
                let def_fp = def_fingerprint(&entry.def, env.params);
                let start = Instant::now();
                // (Workers let go of the results they hold before the cache
                // drops any for its budget, mitcad#842.)
                let restored = cache.restore(
                    kernel,
                    entry,
                    def_fp,
                    &env,
                    walk.unpacker.as_ref(),
                    |cache, output| {
                        if let Some(ahead) = ahead.as_deref_mut()
                            && cache.would_trim(output_bytes(kernel, output))
                        {
                            ahead.release();
                        }
                    },
                );
                match restored {
                    Some(output) => {
                        // A test's delay holds a restored result too, so a
                        // design whose results all come from the store still
                        // shows its progress (mitcad#887).
                        if let Some(monitor) = monitor {
                            monitor.test_pause();
                        }
                        Ok((output, Came::Store(start.elapsed())))
                    }
                    None => Err(def_fp),
                }
            }
        }
    };
    // (An evaluation unpacks what it reads of bodies whose restored shapes
    // are still packed as it reads them, mitcad#886: `EvalContext::body`.)
    let mut env = walk.env(state, entry, &own, run.written_from);
    env.lists_targets = lists_targets;
    // In a copy of another design: that design's result of the feature,
    // where all it read holds here, under the copy's names (mitcad#6081).
    let alike = cache.alike(entry, &env);
    let taken = match (&found, &alike) {
        (Err(def_fp), Some(alike)) => cache.taken(kernel, entry, *def_fp, alike, env.params),
        _ => None,
    };
    let (output, came) = match (found, taken) {
        (Ok(found), _) => found,
        (Err(_), Some(output)) => {
            if let Some(ahead) = &mut ahead
                && cache.would_trim(output_bytes(kernel, &output))
            {
                ahead.release();
            }
            cache.insert(kernel, entry, output.clone());
            (output, Came::Copied)
        }
        (Err(def_fp), None) => {
            if let Some(monitor) = monitor {
                monitor.evaluating(&entry.name);
                // Its time, where the monitor gives it one (mitcad#4929,
                // `RecomputeMonitor::limit_evaluations`).
                monitor.evaluating_feature(entry.uid);
            }
            // A worker's result where one evaluated the feature ahead
            // and what it read holds here (mitcad#842).
            let from_worker = match ahead.as_deref_mut() {
                Some(ahead) => ahead.take(position, def_fp, &env, monitor)?,
                None => None,
            };
            let output = match (from_worker, monitor) {
                (Some(output), _) => output,
                (None, Some(monitor)) => {
                    kernel.interruptible(monitor, || evaluate(kernel, entry, env, def_fp))
                }
                (None, None) => evaluate(kernel, entry, env, def_fp),
            };
            // A result that came back after a cancel request is not
            // kept: the request may have cut it short (P7), or the
            // kernel stopped inside and failed (P7e). One that ran
            // out of memory says so all the same: the request may
            // have come for that very failure (the .f3d import's
            // memory guard counts failed allocations, mitcad#132).
            let out_of_memory =
                matches!(&output.result, Err(m) if KernelError::is_out_of_memory(m));
            // Not under a command's memory guard, which refuses the whole
            // command for it, also at the last feature (mitcad#8181).
            if out_of_memory && monitor.is_some_and(|m| m.refused_for_allocation()) {
                cache.previewed_tools.clear();
                return Err(Cancelled);
            }
            if let Some(monitor) = monitor
                && !out_of_memory
                && let Err(cancelled) = monitor.evaluation_done()
            {
                // Nor a preview's tool it made meanwhile (mitcad#6402).
                cache.previewed_tools.clear();
                return Err(cancelled);
            }
            if let Some(monitor) = monitor {
                monitor.evaluated_feature(entry.uid);
            }
            // Nor is a failure for lack of memory: the feature may
            // build once memory is free again (mitcad#80).
            if !out_of_memory {
                if let Some(ahead) = &mut ahead
                    && cache.would_trim(output_bytes(kernel, &output))
                {
                    ahead.release();
                }
                cache.insert(kernel, entry, output.clone());
            }
            if let Some(monitor) = monitor {
                monitor.kept();
            }
            let time = output.time;
            (output, Came::Evaluated(time))
        }
    };
    match &alike {
        Some(alike) => cache.note_alike(alike, &output),
        // (A sketch may be the same all the same, mitcad#5920.)
        None => cache.note_same(entry, &output),
    }
    // What the open command's preview shows of its feature besides the
    // result (mitcad#712): made for the preview only, against what the
    // feature saw, whether its result was cached or not, and kept out
    // of the cache.
    // So the lines it draws (mitcad#4669: a loft's connection lines).
    let preview = (cache.preview == Some(entry.uid) && output.result.is_ok()).then(|| {
        let mut ctx = EvalContext::new(kernel, entry.uid, env);
        let evaluator = entry.def.evaluator::<K>();
        let tool = evaluator.preview_tool(&mut ctx);
        let lines = match output.tool.as_ref() {
            Some(built) => evaluator.preview_lines(&mut ctx, built),
            None => Vec::new(),
        };
        (tool, lines)
    });
    drop(own);
    if let Some((tool, lines)) = preview {
        walk.done.preview_tool = tool;
        walk.done.preview_lines = lines;
    }
    // The edges it found, for a later recompute's refusal of one of them
    // that is gone (mitcad#3673).
    if !output.found_edges.is_empty() {
        cache.note_found_edges(entry.uid, &output.found_edges);
    }
    cache.note_gone_edges(entry.uid, &output.found_edges, &output.gone_edges);
    // Where they were, for a later evaluation whose name ties (mitcad#4547).
    if !output.edge_places.is_empty() {
        cache.note_edge_places(entry.uid, &output.edge_places);
    }
    // The bodies whose shapes the evaluation unpacked hold them from here
    // on (mitcad#886); the others stay packed.
    if matches!(came, Came::Evaluated(_)) && !walk.pending.is_empty() {
        walk.settle_unpacked();
    }
    match came {
        Came::Cache | Came::Copied => {}
        Came::Store(time) => {
            walk.done.restore_times.push(time);
            walk.done.restored.push(entry.uid);
        }
        Came::Evaluated(time) => {
            walk.done.times.push(time);
            walk.done.evaluated.push(entry.uid);
        }
    }
    let applied = walk.planner.is_some().then(|| output.clone());
    walk.apply(kernel, state, entry, output);
    // The bodies final from here on (mitcad#881).
    if let (Some(planner), Some(output)) = (walk.planner.as_mut(), applied) {
        planner.after(
            position,
            &output,
            &walk.components,
            &walk.done.owners,
            &walk.pending,
        );
    }
    // A failure where the monitor wants the feature built stops the
    // recompute (mitcad#4795, `RecomputeMonitor::stop_at_failure_of`).
    if let Some(monitor) = monitor
        && walk
            .done
            .results
            .last()
            .is_some_and(|r| r.uid == entry.uid && matches!(r.status, FeatureStatus::Failed(_)))
    {
        monitor.feature_failed(entry.uid)?;
    }
    Ok(())
}

impl<'s, S> Walk<'s, S> {
    /// What the feature evaluated next reads: `own`, its component's
    /// bodies, and what the timeline before it made.
    /// What the feature `entry` evaluates in: the occurrences where they
    /// are built, or where they are posed for a feature that places
    /// occurrences (mitcad#4340, `assembly_pose::reads_pose`).
    fn env<'a>(
        &'a self,
        state: &'a DocState,
        entry: &FeatureEntry,
        own: &'a BodyState<S>,
        written_from: &'a [(Brep, S)],
    ) -> Env<'a, S> {
        Env {
            sheets: &self.done.sheets,
            sheet_rules: &self.done.sheet_rules,
            params: &self.params,
            bodies: own,
            pending: &self.pending,
            owners: &self.done.owners,
            assembly: &state.assembly,
            sketches: &self.done.sketches,
            datums: &self.done.datums,
            features: &state.features,
            index: &state.feature_index,
            history: &self.done.results,
            components: &self.components,
            placements: self
                .done
                .unposed
                .placements(&entry.def, &self.done.placements),
            flexed: &self.done.joints.flexed,
            written_from,
            join_tolerance: state.join_tolerance_in(entry.component),
            sources: &state.library_sources,
            split_pieces: &state.split_pieces,
            changed_pieces: &self.done.changed_pieces,
            gone_pieces: &self.done.gone_pieces,
            body_attributes: &state.body_attributes,
            layer_height: state.design_layer_height(),
            gravity: state.gravity.as_ref().map(|g| g.direction),
            densities: crate::features::wing_values::Densities::of(state),
            print_volume: state.design_print_volume(),
            machined: &self.done.machined,
            tables: &state.tables,
            conditions: &state.bindings.suppressed_when,
            found_edges: &self.found_edges,
            edge_places: &self.edge_places,
            symmetry: &self.symmetry,
            tried_conversions: &self.tried_conversions,
            previewed_tools: &self.previewed_tools,
            source_evaluations: &self.source_evaluations,
            edit_solve: self.edit_solve.as_deref().and_then(OnceLock::get),
            positions: &self.positions,
            body_names: &state.body_names,
            lists_targets: false,
        }
    }
}

impl<'s, S: Clone + Send + Sync> Walk<'s, S> {
    /// A copy to go on from on another thread (`recompute/ahead.rs`): what
    /// was made so far, shared, without what this walk did itself.
    fn snapshot(&self) -> Walk<'s, S> {
        Walk {
            done: self.done.fork(),
            components: self.components.clone(),
            params: self.params.clone(),
            measured_ids: Vec::new(),
            touched: Vec::new(),
            not_resumable: false,
            evaluates_anew: false,
            joint_values: stops::JointValues::default(),
            unpacker: None,
            pending: BTreeMap::new(),
            planner: None,
            found_edges: Arc::clone(&self.found_edges),
            edge_places: Arc::clone(&self.edge_places),
            symmetry: Arc::clone(&self.symmetry),
            tried_conversions: Arc::clone(&self.tried_conversions),
            previewed_tools: Arc::clone(&self.previewed_tools),
            source_evaluations: Arc::clone(&self.source_evaluations),
            edit_solve: self.edit_solve.clone(),
            positions: Arc::clone(&self.positions),
        }
    }

    /// Gives the bodies whose states hold a stand-in their shapes, unpacked
    /// from the results that set them (mitcad#858).
    fn unpack_pending(&mut self) {
        // The results' shapes first, on the machine's threads (mitcad#887).
        let read: Vec<(BodyUid, Version)> = self
            .pending
            .iter()
            .filter_map(|(uid, output)| Some((*uid, set_version(output, *uid)?)))
            .collect();
        unpack_read(&self.pending, read);
        self.settle(|_| true);
    }

    /// Gives the bodies whose results' shapes were unpacked meanwhile (an
    /// evaluation read them, mitcad#886) their shapes; the others keep
    /// their stand-ins.
    fn settle_unpacked(&mut self) {
        self.settle(|output| output.changes.is_unpacked());
    }

    /// Gives the bodies of the results `which` picks their shapes (those
    /// still packed unpacked here), and no longer pending.
    fn settle(&mut self, which: impl Fn(&Output<S>) -> bool) {
        let settled: Vec<BodyUid> = self
            .pending
            .iter()
            .filter(|(_, output)| which(output))
            .map(|(uid, _)| *uid)
            .collect();
        for uid in settled {
            let Some(output) = self.pending.remove(&uid) else {
                continue;
            };
            let shape = output
                .changes
                .unpacked()
                .iter()
                .rev()
                .find_map(|change| match change {
                    Change::Set(set, shape) if *set == uid => Some(shape),
                    _ => None,
                });
            let (Some(shape), Some(owner)) = (shape, self.done.owners.get(&uid).copied()) else {
                continue;
            };
            if let Some(bodies) = self.components.get_mut(&owner)
                && bodies
                    .get(&uid)
                    .is_some_and(|body| body.version == shape.version)
            {
                Arc::make_mut(bodies).insert(uid, shape.clone());
            }
        }
    }

    /// Applies the result of the feature `entry` where the timeline is:
    /// its placements, joints, sketch, datum, measured values and body
    /// changes, and its status.
    fn apply<K: Kernel<Shape = S>>(
        &mut self,
        kernel: &K,
        state: &DocState,
        entry: &FeatureEntry,
        output: Arc<Output<S>>,
    ) {
        // Joints read the bodies of every component (mitcad#858).
        if crate::joints::applies(&entry.def) {
            self.unpack_pending();
        }
        let assembly = &state.assembly;
        let done = &mut self.done;
        let mut status = match &output.result {
            Ok(()) => FeatureStatus::Ok,
            Err(message) => FeatureStatus::Failed(message.clone()),
        };
        // Placements depend on the assembly's flags, which the cache does
        // not key on: they are applied here.
        // A move takes the occurrences rigid groups join to the moved one
        // along (mitcad#55).
        let placements = if done.joints.groups.is_empty() && done.joints.level_groups.is_empty() {
            output.placements.clone()
        } else {
            crate::joints::with_groups(
                &done.joints.groups,
                &done.joints.level_groups,
                entry.component,
                &output.placements,
            )
        };
        // Where the members of rigid groups across levels are before a
        // Move: it carries those it leaves along (mitcad#4036).
        let levels_before = (matches!(entry.def, FeatureDef::MoveOccurrence(_))
            && !done.joints.level_groups.is_empty())
        .then(|| crate::joints::level_members_at(&done.joints, &done.placements));
        // Where the occurrences are before a joint, a constraint set or a
        // rigid group places them (mitcad#3494): the first such placement
        // of each is where it is built.
        let joint_family = crate::joints::applies(&entry.def);
        let before_joints = joint_family.then(|| done.placements.clone());
        // Where the occurrences are before the feature, while one is posed:
        // where the posed ones are built follows its Moves (mitcad#4340).
        let before_unposed = (!done.unposed.is_empty()).then(|| done.placements.clone());
        // What it places is no solve's: the joints that held units where
        // they were are looked at again (mitcad#7018).
        if !placements.is_empty() {
            done.joints.index.forget_held();
        }
        if status.is_ok()
            && let Err(message) = place(state, entry, &placements, &mut done.placements)
        {
            status = FeatureStatus::failed(message);
        }
        // A Move moves the free parts of flexible occurrences from where
        // those keep them too (mitcad#2025).
        if status.is_ok() && matches!(entry.def, FeatureDef::MoveOccurrence(_)) {
            crate::joints::move_free_parts(assembly, &mut done.joints, &placements);
        }
        if status.is_ok()
            && let Some(before) = &levels_before
            && let Err(message) = crate::joints::carry_levels(
                assembly,
                &mut done.joints,
                &mut done.placements,
                before,
            )
        {
            status = FeatureStatus::failed(message);
        }
        // The constraint rows it moves a side of are checked where it
        // leaves the occurrences (mitcad#3727); joints and constraint sets
        // solve the rows in effect with their own.
        if status.is_ok() && !joint_family && !placements.is_empty() {
            moved_off::check(entry.uid, &placements, done);
        }
        // Joints and rigid groups (mitcad#55) read the placements and the
        // other components' bodies at this point: applied here too.
        let mut applied_warnings = None;
        if status.is_ok() && crate::joints::applies(&entry.def) {
            // (Its names of a coil's faces that may have been saved for
            // others: mitcad#7056.)
            let unsure = || {
                let components = self.components.values().map(|bodies| &**bodies);
                crate::features::unsure_joined(kernel, &state.features, entry, components)
            };
            let applied = crate::joints::apply(
                kernel,
                state,
                &self.params,
                entry,
                &self.components,
                output.extras.pocket_joint,
                done,
            )
            .map(|warnings| [warnings, unsure()].concat());
            match applied {
                Ok(warnings) if !warnings.is_empty() => {
                    let mut all = output.warnings.clone();
                    for warning in warnings {
                        if !all.contains(&warning) {
                            all.push(warning);
                        }
                    }
                    applied_warnings = Some(all);
                }
                Ok(_) => {}
                Err(message) => status = FeatureStatus::failed(message),
            }
        }
        if let Some(before) = before_joints {
            for (uid, at) in &done.placements {
                if let Some(was) = before.get(uid)
                    && was != at
                    && !done.as_built.contains_key(uid)
                {
                    done.as_built.insert(*uid, *was);
                }
            }
        }
        if let Some(before) = before_unposed {
            done.unposed.follow(&before, &placements, &done.placements);
        }
        let mut left_sheet_list: Vec<String> = Vec::new();
        if status.is_ok() || (output.placements.is_empty() && output.extras.pocket_joint.is_none())
        {
            if status.is_ok()
                && let Some(rules) = &output.sheet_rules
            {
                done.sheet_rules.insert(entry.uid, rules.clone());
            }
            if let Some(sketch) = &output.sketch {
                done.sketches.insert(entry.uid, sketch.clone());
                measure_references(entry, &sketch.value, &mut self.params, &mut done.measured);
            }
            if let Some(datum) = &output.datum {
                done.datums.insert(entry.uid, datum.clone());
            }
            // A bound length's measured value (mitcad#375) sizes what follows.
            self.measured_ids
                .extend(output.extras.measured.iter().map(|(id, _)| *id));
            if status.is_ok() {
                for (id, value) in &output.extras.measured {
                    if self.params.value(*id).map(f64::to_bits) != Some(value.to_bits())
                        && self.params.to_mut().set_measured(*id, *value).is_ok()
                    {
                        done.measured.push((*id, *value));
                    }
                }
            }
            // Bodies the feature sets go to the component it made, if any.
            // A result restored with its shapes packed gives them a
            // stand-in until something may read them (mitcad#858).
            let target = assembly.created_by(entry.uid).unwrap_or(entry.component);
            let stand_in = match &self.unpacker {
                Some(unpacker) if !output.changes.is_unpacked() => Some(unpacker.stand_in),
                _ => None,
            };
            for (i, head) in output.changes.heads().iter().enumerate() {
                match *head {
                    ChangeHead::Set(uid, version) => {
                        self.touched.push(uid);
                        // (Each area's of New Components, mitcad#7513.)
                        let target = match output.owners.get(&uid) {
                            Some(owner) => *owner,
                            None => assembly.created_for_body(entry.uid, uid).unwrap_or(target),
                        };
                        // A Panelize's sheet part this feature takes out
                        // of the sheet list says so (mitcad#3337).
                        let was_part = done.sheets.get(&uid).is_some_and(|s| {
                            crate::features::panelize::is_panel_sheet(&s.value, &|f| {
                                matches!(
                                    state.entry(f).map(|e| &e.def),
                                    Some(crate::features::FeatureDef::Panelize(_))
                                )
                            })
                        });
                        crate::sheet::publish(
                            &mut done.sheets,
                            uid,
                            target,
                            version,
                            entry.uid,
                            output.sheets.get(&uid),
                        );
                        if was_part
                            && let Some(warning) = crate::features::panelize::left_sheet_list(
                                uid,
                                done.sheets.get(&uid).map(|s| &s.value),
                            )
                        {
                            left_sheet_list.push(warning);
                        }
                        if let Some(old) = done.own(uid, target)
                            && old != target
                            && let Some(bodies) = self.components.get_mut(&old)
                        {
                            Arc::make_mut(bodies).remove(&uid);
                        }
                        let shape = match stand_in {
                            Some(stand_in) => {
                                self.pending.insert(uid, output.clone());
                                Versioned {
                                    version,
                                    value: stand_in(),
                                }
                            }
                            None => {
                                self.pending.remove(&uid);
                                match output.changes.unpacked().get(i) {
                                    Some(Change::Set(_, shape)) => shape.clone(),
                                    _ => continue,
                                }
                            }
                        };
                        Arc::make_mut(self.components.entry(target).or_default())
                            .insert(uid, shape);
                    }
                    ChangeHead::Remove(uid) => {
                        self.touched.push(uid);
                        self.pending.remove(&uid);
                        done.sheets.remove(&uid);
                        if let Some(old) = done.disown(uid)
                            && let Some(bodies) = self.components.get_mut(&old)
                        {
                            Arc::make_mut(bodies).remove(&uid);
                        }
                    }
                }
            }
            if status.is_ok() {
                follow_pieces(done, entry.uid, &output);
                // The occurrences an assembly cut machined (mitcad#2131).
                if !output.machined.is_empty() {
                    done.machined.apply(entry.uid, &output.machined);
                }
            }
        }
        if let FeatureStatus::Failed(error) = &status {
            // (What a person reads: the blocker is shown, mitcad#1612.)
            crate::sheet::block(
                &mut done.sheets,
                &output.sheet_footprint,
                entry.uid,
                &error.message,
            );
        }
        if status.is_ok() && !left_sheet_list.is_empty() {
            let mut all = applied_warnings.unwrap_or_else(|| output.warnings.clone());
            for warning in left_sheet_list {
                if !all.contains(&warning) {
                    all.push(warning);
                }
            }
            applied_warnings = Some(all);
        }
        done.results.push(FeatureResult {
            uid: entry.uid,
            status,
            output: Some(output),
            applied_warnings,
        });
    }
}

/// The point after which a recompute of `state` can go on from `before`
/// ([`recompute_after`]), if it can: `state` begins with the features
/// `before` evaluated (the same entries), in the same assembly, and
/// nothing those features read of the state besides the timeline before
/// them changed: the values of the parameters they read or measure, the
/// join tolerance, the library sources and what they remember of the
/// pieces of their splits. A recompute from the start then finds each of
/// their results in the cache (their reads match, by induction over the
/// timeline) and does with them what the earlier recompute did.
///
/// `positions` are the saved Positions as this recompute evaluated them
/// (mitcad#5094): a read in a Position holds when the Position still
/// places and builds what the read saw there, so that a design with
/// Positions goes on after its features too. None: such a read does not
/// hold.
fn resume_point<'b, S>(
    before: &'b Recomputed<S>,
    state: &DocState,
    positions: Option<&PositionStates<S>>,
) -> Option<&'b ResumePoint<S>> {
    let point = before.resume.as_ref()?;
    let count = point.features.len();
    if before.results.len() != count || state.features.len() < count || state.marker < count {
        return None;
    }
    let same_features = point
        .features
        .iter()
        .zip(&state.features)
        .all(|(a, b)| Arc::ptr_eq(a, b));
    if !same_features || !point.assembly.same_but_counters(&state.assembly) {
        return None;
    }
    if state.features.len() > count
        && reads_joint_motion(before)
        && !moves_alike(&point.features, &point.assembly, state)
    {
        return None;
    }
    let params = &state.parameters;
    if point
        .measured
        .iter()
        .any(|(id, bits)| params.read_bits(*id) != *bits)
    {
        return None;
    }
    reads_hold(before, state, positions).then_some(point)
}

/// Whether a feature `before` evaluated read what moves against what
/// through joints ([`Read::Assembly`]: an automatic cut scope). It reads
/// every joint of the design, also those after it in the timeline, so that
/// a change of a later joint can change it (mitcad#7018).
fn reads_joint_motion<S>(before: &Recomputed<S>) -> bool {
    before
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| &output.reads)
        .any(|read| matches!(read, Read::Assembly(_)))
}

/// Whether the joints of the timeline and the assembly of an earlier
/// recompute let the same occurrences move against each other as those of
/// `state` do.
fn moves_alike(
    features: &[Arc<FeatureEntry>],
    assembly: &crate::assembly::Assembly,
    state: &DocState,
) -> bool {
    use crate::features::extrude_scope::JointMotion;
    JointMotion::of(features, assembly) == JointMotion::of(&state.features, &state.assembly)
}

/// Whether every read of the features `before` evaluated still holds in
/// `state`, judged from the state alone (see [`resume_point`]): the
/// parameters they read and how these follow the ones a pattern's copies
/// set, the join tolerance, the library sources, the
/// pieces of their splits, the print settings, the gravity, the flange
/// walls and corner reliefs that later features may name, the tables and
/// the suppression conditions. What earlier features made, the assembly
/// and what moves through joints ([`moves_alike`]) are taken as the same:
/// the caller compares them. A read in a
/// saved Position holds against `positions` (mitcad#5094), never without
/// them.
pub(crate) fn reads_hold<S>(
    before: &Recomputed<S>,
    state: &DocState,
    positions: Option<&PositionStates<S>>,
) -> bool {
    before
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| &output.reads)
        .all(|read| read_holds(read, state, positions))
}

/// Whether one read holds in `state` as [`reads_hold`] judges it.
pub(crate) fn read_holds<S>(
    read: &Read,
    state: &DocState,
    positions: Option<&PositionStates<S>>,
) -> bool {
    let params = &state.parameters;
    match read {
        Read::Param(id, bits) => params.read_bits(*id) == *bits,
        Read::Formula(id, set, formula) => params.formula_from(*id, set) == *formula,
        Read::JoinTolerance(component, bits) => {
            state.join_tolerance_in(*component).map(f64::to_bits) == *bits
        }
        Read::Source(id, version) => state.library_sources.version(*id) == *version,
        Read::Pieces(uid, fits) => fits.contains(&crate::features::pieces::fingerprint(
            state.split_pieces.get(uid),
        )),
        Read::PrintBed(uid, face) => print_bed_of(&state.body_attributes, *uid) == *face,
        Read::PrintLayer(bits) => state.design_layer_height().map(f64::to_bits) == *bits,
        Read::Gravity(bits) => gravity_bits(state) == *bits,
        Read::Density(of, bits) => density_bits(state, of) == *bits,
        Read::PrintVolume(bits) => print_volume_bits(state) == *bits,
        // A flange appended after the features may name a profile on a
        // flange-wall plane among them (mitcad#1776).
        Read::WallFlange(plane, key) => {
            crate::sheet::folded::wall_flange_key(
                &state.features,
                &state.feature_index,
                params,
                *plane,
            ) == *key
        }
        Read::Placing(uid, key) => {
            crate::features::end_trim::placing_key(
                &state.assembly,
                &state.features,
                &state.feature_index,
                params,
                *uid,
            ) == *key
        }
        // A Corner Relief appended after the features may name a
        // flange's corner among them (mitcad#2342).
        Read::CornerReliefs(flange, key) => {
            crate::sheet::folded::corner_reliefs_key(&state.features, *flange) == *key
        }
        // A table's cells (a table pattern's rows, mitcad#2691).
        Read::Table(name, key) => crate::tables::fingerprint(state.tables.get(name)) == *key,
        // A feature's suppression condition (a table pattern's rows,
        // mitcad#2691).
        Read::Condition(uid, key) => {
            condition_key(state.bindings.suppressed_when.get(uid).map(String::as_str)) == *key
        }
        // A saved Position (mitcad#3395), evaluated with the state
        // before the features are gone through: what the read saw
        // there, where it is now (mitcad#5094).
        Read::InPosition(id, read) => match positions.and_then(|p| p.get(id)) {
            Some(Ok(position)) => holds_in_position(read, position),
            _ => false,
        },
        Read::PositionProblem(id, key) => {
            positions.is_some_and(|p| position_problem_key(p, *id) == *key)
        }
        // The numbers of a derived part's bodies (mitcad#6305).
        Read::PartNumbers(part, sources, numbers) => {
            part_numbers_of(&state.assembly, state.entry(*part), *part, sources) == *numbers
        }
        // What earlier features made and the assembly: the same.
        _ => true,
    }
}

/// Whether a read a feature made in a saved Position (the placements,
/// placements inside flexible occurrences and bodies of other components
/// that `EvalContext::linked` reads there) holds in the Position as it is
/// evaluated now. Any other read does not.
fn holds_in_position<S>(read: &Read, position: &PositionState<S>) -> bool {
    match read {
        Read::Placement(uid, bits) => position.placements.get(uid).map(placement_bits) == *bits,
        Read::Available(uid, there) => position.placements.contains_key(uid) == *there,
        Read::Flexed(key, bits) => position.flexed.get(key).map(placement_bits) == *bits,
        Read::BodyIn(component, uid, version) => {
            position
                .components
                .get(component)
                .and_then(|bodies| bodies.get(uid))
                .map(|b| b.version)
                == *version
        }
        Read::BodiesIn(component, bodies) => position
            .components
            .get(component)
            .into_iter()
            .flat_map(|b| b.iter())
            .map(|(uid, b)| (*uid, b.version))
            .eq(bodies.iter().copied()),
        _ => false,
    }
}

/// Keeps the pieces of splits up to date after a feature that succeeded
/// (mitcad#408): what it remembers, the bodies that are other pieces than
/// before (a body keeps that warning while it lasts, until a split gives it
/// a piece that matches) and the pieces no longer made.
fn follow_pieces<S>(done: &mut Recomputed<S>, feature: FeatureUid, output: &Output<S>) {
    let groups = output.split_pieces.as_deref().map_or(&[][..], |g| &g[..]);
    let matched = |body: &BodyUid| {
        groups
            .iter()
            .flat_map(|g| &g.pieces)
            .any(|p| p.body == *body && !p.gone)
    };
    let mut set = Vec::new();
    for change in output.changes.heads() {
        match change {
            ChangeHead::Set(uid, _) => {
                set.push(*uid);
                done.gone_pieces.remove(uid);
                match output.changed_pieces.iter().find(|(b, _)| b == uid) {
                    Some((_, message)) => {
                        done.changed_pieces.insert(*uid, message.clone());
                    }
                    None if matched(uid) => {
                        done.changed_pieces.remove(uid);
                    }
                    None => {}
                }
            }
            ChangeHead::Remove(uid) => {
                done.changed_pieces.remove(uid);
            }
        }
    }
    // A piece remembered as gone, or one of the feature's own the feature
    // did not make this time, is no longer made.
    for piece in groups.iter().flat_map(|g| &g.pieces) {
        if !set.contains(&piece.body) && (piece.gone || piece.body.feature == feature) {
            done.gone_pieces.insert(piece.body, feature);
        }
    }
    if let Some(groups) = &output.split_pieces {
        done.split_pieces.insert(feature, groups.clone());
    }
}

/// Sets the reference parameters of a sketch's driven dimensions to the
/// values the evaluated sketch measures (mitcad#231), so the features
/// after it use them; `measured` collects those that changed.
fn measure_references(
    entry: &FeatureEntry,
    sketch: &SketchOutput,
    params: &mut std::borrow::Cow<'_, Parameters>,
    measured: &mut Vec<(ParamId, f64)>,
) {
    for (id, value) in driven_values(entry, sketch) {
        if params.value(id).map(f64::to_bits) != Some(value.to_bits())
            && params.to_mut().set_measured(id, value).is_ok()
        {
            measured.push((id, value));
        }
    }
}

/// The reference parameters of a sketch's driven dimensions, with the
/// values the dimensions measure in `sketch`.
fn driven_values<'a>(
    entry: &'a FeatureEntry,
    sketch: &'a SketchOutput,
) -> impl Iterator<Item = (ParamId, f64)> + 'a {
    let dimensions = match &entry.def {
        FeatureDef::Sketch(def) => Some(&def.dimensions),
        _ => None,
    };
    dimensions
        .into_iter()
        .flatten()
        .filter_map(move |d| Some((d.reference?, *sketch.status().driven.get(&d.id)?)))
}

/// Applies a feature's placement changes: each occurrence must be placed
/// in the feature's component and not be grounded, except one that a
/// `move_occurrence` lists itself (mitcad#1196): it moves there and stays
/// grounded at the new place (a grounded member a rigid group would take
/// along still refuses).
pub(crate) fn place(
    state: &DocState,
    entry: &FeatureEntry,
    changes: &[PlacementChange],
    placements: &mut BTreeMap<OccurrenceUid, Transform>,
) -> Result<(), String> {
    // (Most features move nothing: no copy of the placements for them.)
    if changes.is_empty() {
        return Ok(());
    }
    let assembly = &state.assembly;
    let mut next = placements.clone();
    for change in changes {
        let (PlacementChange::Move(uid, _) | PlacementChange::Set(uid, _)) = change;
        let Some(occurrence) = assembly.occurrence(*uid) else {
            return Err(format!("occurrence {uid} does not exist"));
        };
        let name = assembly.occurrence_name(*uid);
        if let Some(pattern) = &occurrence.pattern
            && pattern.feature != entry.uid
            && !next.contains_key(uid)
        {
            return Err(format!(
                "{name} is unavailable: its Pattern at Points feature has no active result"
            ));
        }
        if occurrence.parent != entry.component {
            return Err(format!(
                "{name} is placed in {}, not in {}, the component of this feature",
                assembly.name(occurrence.parent),
                assembly.name(entry.component)
            ));
        }
        let listed = match &entry.def {
            FeatureDef::MoveOccurrence(m) => m.occurrences.contains(uid),
            _ => false,
        };
        let moved_itself = listed && matches!(change, PlacementChange::Move(..));
        if occurrence.grounded && !moved_itself {
            return Err(format!("{name} is grounded"));
        }
        let current = next.get(uid).copied().unwrap_or(occurrence.transform);
        let placed = match change {
            PlacementChange::Move(_, by) => by.after(&current),
            PlacementChange::Set(_, at) => *at,
        };
        next.insert(*uid, placed);
    }
    *placements = next;
    Ok(())
}

/// Whether `MITCAD_LOG_TIMING` (not `0`) asks for a line on standard error
/// per evaluated feature (mitcad#2444), as the application's timing lines.
pub(crate) fn log_timing() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("MITCAD_LOG_TIMING").is_some_and(|v| v != "0" && !v.is_empty())
    })
}

/// One whole line on standard error, written at once (mitcad#2673).
/// `eprintln!` writes its pieces one by one (standard error is not
/// buffered), so a line the application wrote from another thread at the
/// same time (a drag proxy's, while a preview evaluated here) landed in the
/// middle of this one, and both lines were broken in the log. (A log, as
/// `eprintln!`: the translations' message scan passes its text by.)
macro_rules! stderr_line {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let mut text = format!($($arg)*);
        text.push('\n');
        let _ = std::io::stderr().lock().write_all(text.as_bytes());
    }};
}

/// Whether `text` holds the name of a component or of the design's root. (A
/// name that is a part of another word counts too: the text is then only
/// made again without need.)
fn names_a_component(text: &str, assembly: &crate::assembly::Assembly) -> bool {
    std::iter::once(&assembly.root_name)
        .chain(assembly.components.iter().map(|c| &c.name))
        .any(|name| !name.is_empty() && text.contains(name.as_str()))
}

fn evaluate<K: Kernel>(
    kernel: &K,
    entry: &FeatureEntry,
    env: Env<'_, K::Shape>,
    def_fp: u128,
) -> Arc<Output<K::Shape>> {
    let params = env.params;
    let start = Instant::now();
    if log_timing() {
        stderr_line!("Timing evaluate {} {}: started", entry.uid, entry.name);
    }
    let mut ctx = EvalContext::new(kernel, entry.uid, env);
    crate::sheet::footprint(&entry.def, &mut ctx);
    let mut result = entry.def.evaluator::<K>().evaluate(&mut ctx);
    if let Ok(produced) = &mut result {
        // Keep Appearances of a join of several bodies (mitcad#5765): the
        // faces of the bodies merged into the first keep their looks. A
        // feature that records its own (an extrusion, mitcad#5763) keeps
        // its record.
        if entry.def.info().keeps_merged_appearances() && produced.kept_faces.is_empty() {
            produced.kept_faces =
                crate::features::kept_faces::kept_merged(&mut ctx, &produced.changes);
        }
        crate::sheet::adapt(&mut ctx, &entry.def, produced);
        crate::sheet::complete_changes(&mut ctx, produced);
    }
    // Names of a coil's faces that may have been saved for others
    // (mitcad#7056).
    crate::features::tell_unsure(&mut ctx, &entry.def);
    // (Not the restored shapes it unpacked as it read them, mitcad#886.)
    // What it took as made before counts as if made here (mitcad#6806).
    let time = start.elapsed().saturating_sub(ctx.unpack_time) + ctx.kept_time;
    // Where a recompute's or a preview's time goes, by feature
    // (mitcad#2444), with MITCAD_LOG_TIMING.
    if log_timing() {
        stderr_line!(
            "Timing evaluate {} {}: {:.2} ms",
            entry.uid,
            entry.name,
            time.as_secs_f64() * 1e3
        );
    }
    // (Records the memory of pieces as read, mitcad#408.)
    let (split_pieces, changed_pieces) = ctx.finish_pieces();
    // The bodies its pieces of bodies were made from (mitcad#3103).
    let piece_sources = std::mem::take(&mut ctx.pieces.made_from);
    // What a feature that read the assembly's structure says may name its
    // components: a rename then says it again (mitcad#7018). Information
    // counts only where it does name one: an Envelope always tells its
    // detail size.
    let says = result.is_err()
        || !ctx.warnings.is_empty()
        || !ctx.remarks.is_empty()
        || ctx
            .infos
            .iter()
            .any(|info| names_a_component(info, ctx.env.assembly));
    if says && ctx.reads.iter().any(|r| matches!(r, Read::Structure(_))) {
        let key = crate::features::extrude_scope::assembly_key(&ctx.env);
        ctx.reads.push(Read::Assembly(key));
    }
    let reads = std::mem::take(&mut ctx.reads);
    let warnings = std::mem::take(&mut ctx.warnings);
    let infos = std::mem::take(&mut ctx.infos);
    let warning_places = std::mem::take(&mut ctx.warning_places);
    let remarks = std::mem::take(&mut ctx.remarks);
    // Angles of more than one turn where one is the most (mitcad#714).
    let turns = turn_warnings(entry, params);
    let elements = std::mem::take(&mut ctx.elements);
    // A 3D sketch's output, also of one that failed (mitcad#1521).
    let spatial = ctx.spatial.take().map(Arc::new);
    // A Flex item's nodes and route, also of one whose solid failed
    // (mitcad#1713).
    let flex = ctx.flex.take().map(Arc::new);
    // A Split Body's pieces before it kept some, also of one that kept
    // none (mitcad#2504).
    let piece_choices = std::mem::take(&mut ctx.piece_choices);
    // A Midsurface's patches (mitcad#2643).
    let midsurface = std::mem::take(&mut ctx.midsurface);
    let element_points = std::mem::take(&mut ctx.element_points);
    // What a pattern with a Boundary or increments made (mitcad#5454).
    let copy_steps = ctx.copy_steps.take();
    // The faces a pattern repeated a tapering thread on (mitcad#6736).
    let copied_walls = std::mem::take(&mut ctx.threaded_walls);
    // The faces it put a cosmetic thread on by their places (mitcad#6742).
    let placed_threads = std::mem::take(&mut ctx.placed_threads);
    // A path pattern's run, also of one whose copies failed (mitcad#3419).
    let path_run = ctx.path_run.take();
    // A flange's sizes, also of one that failed (mitcad#3717).
    let flange_sizes = ctx.flange_sizes.take();
    // The corners a fillet or chamfer sets back, also of one that failed
    // (mitcad#3952).
    let setback_corners = ctx.setback_corners.take();
    // A Kerf Cuts feature's layout, also of one whose cut failed
    // (mitcad/Mitcad#964).
    let kerf_cuts = ctx.kerf_cuts.take().map(Arc::new);
    // The edges it found by their names, also of one that failed later
    // (mitcad#3673).
    let found_edges = std::mem::take(&mut ctx.found_edges);
    // Where they were (mitcad#4547).
    let edge_places = std::mem::take(&mut ctx.edge_places);
    // A Bend Board's hinges and transforms.
    let bend_board = ctx.bend_board.take().map(Arc::new);
    let board_pairs = ctx.board_pairs.take().map(Arc::new);
    let version = output_version(entry.uid, def_fp, &reads, params);
    let output = match result {
        Ok(produced) => Output {
            warning_places: placed_warnings(warning_places, &warnings, &produced.changes),
            remarks: placed_remarks(remarks, &produced.changes),
            sheet_rules: produced.sheet_rules.map(|value| Versioned {
                version: part_version(version, Part::SheetRules),
                value,
            }),
            sheets: produced.sheets,
            sheet_footprint: ctx.sheet_footprint.into_iter().collect(),
            warnings: with_turns(warnings, &turns),
            infos,
            elements,
            pattern_anchor: ctx.pattern_anchor,
            sweep_place: ctx.sweep_place,
            move_basis: ctx.move_basis,
            owners: produced.owners,
            cut_targets: ctx.cut_targets,
            sketch: produced.sketch.map(|sketch| Versioned {
                version: part_version(version, Part::Sketch),
                value: Arc::new(sketch),
            }),
            changes: produced
                .changes
                .into_iter()
                .enumerate()
                .map(|(i, change)| match change {
                    BodyChange::Set(uid, shape) => Change::Set(
                        uid,
                        Versioned {
                            version: part_version(version, Part::Body(i)),
                            value: shape,
                        },
                    ),
                    BodyChange::Remove(uid) => Change::Remove(uid),
                })
                .collect(),
            tool: produced.tool,
            datum: produced.datum.map(|datum| Versioned {
                version: part_version(version, Part::Datum),
                value: datum,
            }),
            placements: produced.placements,
            split_pieces,
            changed_pieces,
            threaded_walls: [produced.threaded_walls, copied_walls].concat(),
            placed_threads,
            thread_fits: produced.thread_fits,
            inputs: produced.inputs,
            machined: produced.machined,
            piece_choices,
            midsurface,
            element_points,
            copy_steps,
            path_run,
            flange_sizes,
            setback_corners,
            made_from: {
                let mut made_from = piece_sources;
                made_from.extend(produced.made_from);
                made_from
            },
            moved: produced.moved,
            found_edges,
            edge_places,
            kept_faces: produced.kept_faces,
            board_pairs,
            // With what a feature keeps also when it fails.
            extras: Extras {
                spatial,
                flex,
                kerf_cuts,
                bend_board,
                ..produced.extras
            },
            ..Output::empty(version, def_fp, reads, time)
        },
        Err(message) => Output {
            sheet_footprint: ctx.sheet_footprint.into_iter().collect(),
            result: Err(failed_with_turns(message, &turns)),
            // Known also when the sweep failed (mitcad#795): the panel
            // shows its distances for a path the extent does not fit.
            sweep_place: ctx.sweep_place,
            // Known also when the move failed (mitcad#854): a Move Face
            // whose faces cannot follow the angle (or one that moves
            // nothing) still turns its ring about the model's axis.
            move_basis: ctx.move_basis,
            cut_targets: ctx.cut_targets,
            // The pieces it found, none of which it could keep (mitcad#2504).
            piece_choices,
            // Where the run was (mitcad#3419).
            path_run,
            // Where its bend was placed (mitcad#3717).
            flange_sizes,
            // The corners it sets back (mitcad#3952).
            setback_corners,
            // Those before the edge or the step that failed (mitcad#3673).
            found_edges,
            gone_edges: ctx.gone_edges,
            edge_places,
            board_pairs,
            extras: Extras {
                // Its frame and failure, without geometry (mitcad#1521).
                spatial,
                flex,
                kerf_cuts,
                bend_board,
                ..Extras::default()
            },
            ..Output::empty(version, def_fp, reads, time)
        },
    };
    Arc::new(output)
}

/// What a feature's angles of more than one turn say, in slots where more
/// than one turn means nothing (mitcad#714, `parameters::one_turn_slot`):
/// a JSON number in a slot is radians, so `"angle": 90` meant as degrees
/// turns by 5156.6°. A value that is a short number in radians but not in
/// degrees came as such a number and says how to write degrees:
/// `Move3 angle: 90 is read as radians (5156.6°); write "90 deg" for
/// degrees`; any other says it is more than one turn. Only a number typed
/// into the slot can be such a slip (mitcad#1092, [`typed_number`]): an
/// angle computed from parameters or functions, such as construction
/// planes stepping round an axis (`d660 + step`), may well pass a turn and
/// never warns.
fn turn_warnings(entry: &FeatureEntry, params: &Parameters) -> Vec<String> {
    let feature = entry.def.type_name();
    let mut found = Vec::new();
    let _ = entry.def.map_params(&mut |slot, id: &ParamId| {
        if mitcad_model_base::internal::parameters::one_turn_slot(feature, slot)
            && typed_number(params, *id, entry.uid)
            && let Some(value) = params.value(*id)
            && value.abs() > std::f64::consts::TAU * (1.0 + 1e-9)
        {
            found.push(turn_warning(&entry.name, slot, value));
        }
        Ok::<_, ()>(())
    });
    found
}

/// Whether a slot's value is a number typed into it (mitcad#1092): the
/// slot's own parameter (owned by the feature `owner`) whose expression is
/// one number with or without a sign and a unit (`90`, `-7`, `450 deg`;
/// `Expr::is_plain_number`). A slot that names a parameter (`d1`) uses
/// that parameter itself, whatever its expression, and an expression with
/// a name, a function or an operator (`d1 + 30 deg`) is computed.
fn typed_number(params: &Parameters, id: ParamId, owner: FeatureUid) -> bool {
    params.owner(id) == Some(owner)
        && params
            .get(id)
            .is_some_and(|param| param.expr().is_plain_number())
}

fn turn_warning(feature: &str, slot: &str, radians: f64) -> String {
    let label = crate::features::slot_label(slot);
    let degrees = radians.to_degrees();
    let shown = format!("{degrees:.1}");
    let shown = shown.strip_suffix(".0").unwrap_or(&shown);
    if short_number(radians) && !short_number(degrees) {
        format!(
            "{feature} {label}: {radians} is read as radians ({shown}°); write \"{radians} deg\" for degrees"
        )
    } else {
        format!("{feature} {label}: {shown}° is more than one turn")
    }
}

/// At most six significant digits (`90`, `1.5`, `720`), as typed.
fn short_number(value: f64) -> bool {
    let text = value.abs().to_string();
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.trim_start_matches('0').trim_end_matches('0').len() <= 6
}

/// The places of the warnings an evaluation kept (mitcad#1327; a pattern
/// drops the warnings of copies it does not keep), in the body it sets
/// where it sets one.
fn placed_warnings<S>(
    places: crate::notice::WarningPlaces,
    warnings: &[String],
    changes: &[BodyChange<S>],
) -> crate::notice::WarningPlaces {
    let mut set = changes.iter().filter_map(|change| match change {
        BodyChange::Set(uid, _) => Some(uid),
        BodyChange::Remove(_) => None,
    });
    let body = match (set.next(), set.next()) {
        (Some(uid), None) => Some(uid.to_string()),
        _ => None,
    };
    places
        .into_iter()
        .filter(|(message, _)| warnings.contains(message))
        .map(|(message, places)| {
            let places = match &body {
                Some(body) => places.into_iter().map(|p| p.in_body(body)).collect(),
                None => places,
            };
            (message, places)
        })
        .collect()
}

/// A feature's remarks with their places in the body it sets, as
/// [`placed_warnings`] gives its warnings' (mitcad#1914).
fn placed_remarks<S>(
    remarks: crate::notice::WarningPlaces,
    changes: &[BodyChange<S>],
) -> crate::notice::WarningPlaces {
    let messages: Vec<String> = remarks.iter().map(|(message, _)| message.clone()).collect();
    placed_warnings(remarks, &messages, changes)
}

fn with_turns(mut warnings: Vec<String>, turns: &[String]) -> Vec<String> {
    for turn in turns {
        if !warnings.contains(turn) {
            warnings.push(turn.clone());
        }
    }
    warnings
}

/// A failed feature's error from its evaluation's text (mitcad#1612: with
/// the places and detail it carries, [`FeatureError::from_text`]), with
/// what its angles say (the warnings of a feature that failed are not
/// shown).
fn failed_with_turns(message: String, turns: &[String]) -> FeatureError {
    let error = FeatureError::from_text(&message);
    if turns.is_empty() {
        return error;
    }
    error.suffixed(&format!("; {}", turns.join("; ")))
}
