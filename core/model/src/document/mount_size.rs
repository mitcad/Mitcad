// SPDX-License-Identifier: MIT
//! A part's size chosen by the hole it is placed in (mitcad#6398,
//! mitcad#6920; `reference/linked-designs.md`, "The size by the hole"): a
//! placement's `size`, `by_diameter` or `by_hole`. What the hole asks for,
//! its thread or its diameter, is read in `hole_way.rs`; here the part's
//! sizes are looked through for it. Four kinds of part have sizes a hole
//! can choose ([`Kind`]):
//!
//! - a **pipe's end** (a mount frame on a threaded end, or whose diameter is
//!   a pipe thread's of the part's thread features): the size whose thread
//!   goes with the hole's as `thread_mates` pairs them; for a hole without a
//!   thread the size whose inside thread's bore or outside diameter it has,
//!   or anything between, the nearer bore of two;
//! - a **pin** (a `shaft` frame with a diameter): the largest size that goes
//!   into the hole with at most [`HOLE_CLEARANCE`] to spare, the clearance
//!   Mount Component lets a shaft have without a warning;
//! - a **bore** (a `hole` frame with a diameter, a press end): the smallest
//!   size that goes onto the round end with as little to spare
//!   (mitcad#7310);
//! - a **screw** (a `shaft` frame with an outside metric or inch thread on
//!   its axis): the screw of the thread it goes to, diameter and pitch, else
//!   the largest one that goes through.
//!
//! Only what sets the size is chosen: in a closed table the row with that
//! size whose other options (a length) are the ones asked for and whose other
//! ends, where they do not follow from the size, stay as they are, or, where
//! all its ends had one nominal bore (DN), have one again, in an open
//! one the value of the option that sets it. `by_diameter`, which a person
//! asks for, is refused in words when there is no such size; `by_hole`,
//! which follows the hole, then leaves the size and says why
//! ([`SizeChoice::problem`]). Nothing else is tried. The size is chosen when
//! the part is placed: it is then the component's row and options, which
//! Edit Options changes as any other's.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use serde::Deserialize;

use super::component_options::trial_values_in;
use super::design_parts::{chosen_parts, frame_parts};
use super::hole_way::{Goes, HoleFrom, HoleIs};
use super::library_parts::LibraryPart;
use super::mount_setup::{MOUNT_TOLERANCE, same_hole_diameter};
use super::mounts::{MountInput, MountOptions, MountSource, evaluated_mounts, listed_mounts};
use super::{DocState, Document, ModelError, invalid};
use crate::body_history::{BodyHistory, BodySteps, WallsBefore};
use crate::configurations::{ConfigurationRow, Configurations, Domain, constant_text_in};
use crate::features::joint::{MountKind, MountSpec, evaluated_mount_of};
use crate::features::{
    FeatureDef, MountThread, MountThreadSide, NominalThread, ThreadData, ThreadStandard,
    ValueInput, thread_table,
};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::library::LibraryRequest;
use crate::parameters::Parameters;
use crate::part_options::configure_state;
use crate::pipe_fit::{is_pipe_thread, nominal_bore};
use crate::simulation::bolt_finder::fastener_size;
use crate::thread_bore::{Line, NEAR, plain_fits, plain_range};
use crate::thread_mates::{SAME_SIZE, differing};
use mitcad_model_base::internal::configurations::apply_values;

/// How much smaller than its hole a shaft may be, mm: more is a warning in
/// Mount Component and no size of a placement's By Diameter.
pub const HOLE_CLEARANCE: f64 = 0.5;

/// How a placement chooses the part's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountSize {
    /// By the hole it goes into, its thread or its diameter; refused when
    /// no size fits it.
    ByDiameter,
    /// The same, following the hole: when no size fits, the part keeps the
    /// size its options give, and the placement says why (mitcad#6920).
    ByHole,
}

/// What of the hole chose a size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizedBy {
    Thread,
    Diameter,
}

impl SizedBy {
    /// Its name in the queries' answers.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Thread => "thread",
            Self::Diameter => "diameter",
        }
    }
}

/// The size a hole chose: by its thread or its diameter, the hole's
/// diameter (when known) and its thread's designation, the part's own
/// diameter, mm (a thread's outside one), the row and the options the part
/// is then inserted with, the options that set the size with their values as
/// texts (`Size`, `8`), and which hole it was.
#[derive(Debug, Clone, PartialEq)]
pub struct FittedSize {
    pub by: SizedBy,
    pub hole: Option<f64>,
    pub thread: Option<String>,
    pub diameter: f64,
    pub config: Option<String>,
    pub parameters: Option<BTreeMap<String, ValueInput>>,
    pub options: Vec<(String, String)>,
    pub from: Option<HoleFrom>,
}

/// What a placement's `size` chose: the size, or with `by_hole` why the
/// hole chose none; neither where it was not asked for or the part has no
/// size a hole can choose.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct SizeChoice {
    pub size: Option<FittedSize>,
    pub problem: Option<String>,
}

/// A mount frame of a part whose size a hole can choose
/// ([`Document::sized_frames`]): its name, whether by a hole's thread too or
/// by its diameter alone, and the options that set the size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizedFrame {
    pub frame: String,
    pub by: SizedBy,
    pub options: Vec<String>,
}

/// What a part's mount frame puts in a hole.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Kind {
    Pin,
    /// A bore, whose frame gives its diameter.
    Bore,
    /// A frame on a threaded end, whose size it gives.
    End(MountThreadSide),
    /// A pipe's end, whose frame gives the diameter of its thread; the
    /// standards of the part's thread features.
    Pipe(MountThreadSide, Vec<ThreadStandard>),
    /// A screw, with the thread feature on its shank.
    Screw(FeatureUid),
}

impl Kind {
    pub(super) fn goes(&self) -> Goes {
        match self {
            Self::Pin => Goes::Pin,
            Self::Bore => Goes::Bore,
            Self::End(side) | Self::Pipe(side, _) => Goes::Pipe(*side),
            Self::Screw(_) => Goes::Screw,
        }
    }

    fn by(&self) -> SizedBy {
        match self {
            Self::Pin | Self::Bore => SizedBy::Diameter,
            _ => SizedBy::Thread,
        }
    }
}

/// A size of the part: its diameter, mm, and its thread, for a pipe's end by
/// its diameter alone each its standards have.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Measure {
    diameter: f64,
    threads: Vec<NominalThread>,
}

impl Measure {
    fn of_thread(thread: NominalThread) -> Self {
        Self {
            diameter: thread.major,
            threads: vec![thread],
        }
    }

    fn pitch(&self) -> f64 {
        self.threads.first().map_or(0.0, |thread| thread.pitch)
    }

    fn same(&self, other: &Self) -> bool {
        same_hole_diameter(self.diameter, other.diameter)
            && (self.pitch() - other.pitch()).abs() <= SAME_SIZE
    }
}

/// How a part's sizes are set: what its frame puts in a hole, and each row's
/// size (None where the row gives none).
#[derive(Debug)]
pub(super) struct Sizes {
    pub kind: Option<Kind>,
    rows: Vec<Option<Measure>>,
}

impl Sizes {
    /// Whether the rows have more than one size to choose from: screws of
    /// one thread in several lengths have not.
    fn differ(&self) -> bool {
        let mut known = self.rows.iter().flatten();
        let first = known.next();
        first.is_some_and(|first| known.any(|size| !first.same(size)))
    }
}

/// A part whose size is chosen: its design, its label for messages, its row,
/// what its sizes are kept by, and the frames of the one part asked for of a
/// design of several (None: all).
pub(super) struct SizedDesign {
    pub design: DocState,
    pub label: String,
    pub config: Option<String>,
    pub key: Option<u64>,
    pub frames: Option<BTreeSet<String>>,
}

/// Another end of the part that keeps its size: the one it has and each
/// row's.
struct OtherEnd {
    now: Measure,
    sizes: Arc<Sizes>,
}

impl OtherEnd {
    fn stays_in(&self, row: usize) -> bool {
        let there = self.sizes.rows.get(row).and_then(Option::as_ref);
        there.is_none_or(|size| size.same(&self.now))
    }
}

/// The [`Sizes`] of library parts, by their design and the frame: a side
/// cache, for a pointer that moves over holes.
#[derive(Default)]
struct PartSizes(Mutex<HashMap<(u64, FeatureUid), Arc<Sizes>>>);

/// The sizes that a row's pipe ends name, in the order of the frames.
type RowPorts = Vec<String>;

/// The [`RowPorts`] of library parts' rows, by their design: a side cache as
/// [`PartSizes`].
#[derive(Default)]
struct PartPorts(Mutex<HashMap<u64, Arc<Vec<RowPorts>>>>);

/// The sizes that the pipe ends of a design name with `parameters`.
fn ports_with(design: &DocState, parameters: &Parameters) -> RowPorts {
    listed_mounts(design)
        .into_iter()
        .filter(|(_, spec)| spec.port.is_some())
        .filter_map(|(uid, _)| {
            let port = spec_with(design, uid, parameters)?.port?;
            port.size_name().map(str::to_owned)
        })
        .collect()
}

/// Whether two pipe ends or more are all of one nominal bore.
fn of_one_bore(ports: &[String]) -> bool {
    let bores: Vec<Option<f64>> = ports.iter().map(|name| nominal_bore(name)).collect();
    bores.len() > 1 && bores[0].is_some() && bores.iter().all(|bore| *bore == bores[0])
}

/// A diameter for a message: to a hundredth of a millimetre.
fn mm(value: f64) -> String {
    format!("{}", (value * 100.0).round() / 100.0)
}

/// A design's mount frame with `parameters`, whether its features are
/// suppressed as in `design`.
fn spec_with(design: &DocState, frame: FeatureUid, parameters: &Parameters) -> Option<MountSpec> {
    let entry = design.entry(frame)?;
    let FeatureDef::JointOrigin(def) = &entry.def else {
        return None;
    };
    evaluated_mount_of(&entry.name, def, parameters, &design.features)?.ok()
}

/// The text of an option's value with `parameters`, as a row's is compared
/// with it ([`row_text`]).
fn option_now(table: &Configurations, parameters: &Parameters, option: &str) -> Option<String> {
    table.designation_values(parameters).remove(option)
}

/// The text of an option's value in a row; None when the row leaves it out.
fn row_text(row: &ConfigurationRow, parameters: &Parameters, option: &str) -> Option<String> {
    let unit = parameters
        .find(option)
        .and_then(|id| parameters.get(id))
        .map(|p| p.unit());
    constant_text_in(row.values.get(option)?, unit)
}

/// The options of a closed table's rows that set the size: each value of
/// the option has one size, and not every value the same.
fn size_options(table: &Configurations, rows: &[(&ConfigurationRow, &Measure)]) -> Vec<String> {
    let sets_it = |option: &String| {
        let mut seen: BTreeMap<&str, &Measure> = BTreeMap::new();
        for (row, size) in rows {
            let Some(value) = row.values.get(option) else {
                return false;
            };
            let first = *seen.entry(value.as_str()).or_insert(size);
            if !first.same(size) {
                return false;
            }
        }
        let mut sizes = seen.into_values();
        let first = sizes.next();
        first.is_some_and(|first| sizes.any(|size| !first.same(size)))
    };
    table.row_options().into_iter().filter(sets_it).collect()
}

fn nominal(data: &ThreadData) -> NominalThread {
    NominalThread {
        basis: data.family,
        major: data.major,
        pitch: data.pitch,
        starts: data.starts,
        right_handed: true,
    }
}

/// The pipe threads of an outside diameter in the standards given.
fn pipe_threads(standards: &[ThreadStandard], diameter: f64) -> Vec<NominalThread> {
    standards
        .iter()
        .filter_map(|standard| {
            thread_table::sizes(*standard)
                .iter()
                .filter(|size| same_hole_diameter(size.major, diameter))
                .flat_map(|size| &size.designations)
                .find(|name| is_pipe_thread(*standard, name))
                .and_then(|name| thread_table::lookup(*standard, name).ok())
        })
        .map(|data| nominal(&data))
        .collect()
}

/// The metric or inch thread an option's text names (`M8`, `M8x1`, `M10 DIN
/// 933`, `M5x16`, `1/4-20 UNC`).
fn thread_named(text: &str) -> Option<NominalThread> {
    let lookup = |name: &str| {
        [ThreadStandard::IsoMetric, ThreadStandard::Unified]
            .into_iter()
            .find_map(|standard| thread_table::lookup(standard, name).ok())
            .map(|data| nominal(&data))
    };
    let first = text.split_whitespace().next()?;
    lookup(text.trim()).or_else(|| lookup(first)).or_else(|| {
        let (_, diameter, _, pitch) = fastener_size(text)?;
        lookup(&match pitch {
            Some(pitch) => format!("M{diameter}x{pitch}"),
            None => format!("M{diameter}"),
        })
    })
}

/// The size a design's mount frame has with `parameters`; the suppression of
/// its features as in `design`.
pub(super) fn measure(
    design: &DocState,
    kind: &Kind,
    frame: FeatureUid,
    parameters: &Parameters,
) -> Option<Measure> {
    match kind {
        Kind::Pin | Kind::Bore => Some(Measure {
            diameter: spec_with(design, frame, parameters)?.diameter_mm()?,
            threads: Vec::new(),
        }),
        Kind::End(_) => {
            let thread = spec_with(design, frame, parameters)?.thread?;
            thread.nominal().map(Measure::of_thread)
        }
        Kind::Pipe(_, standards) => {
            let diameter = spec_with(design, frame, parameters)?.diameter_mm()?;
            let threads = pipe_threads(standards, diameter);
            (!threads.is_empty()).then_some(Measure { diameter, threads })
        }
        Kind::Screw(feature) => {
            // The size as its table names it: a screw's cosmetic thread may
            // stand at one size in every row.
            let texts = design.configurations.designation_values(parameters);
            let named = design
                .configurations
                .options
                .iter()
                .find_map(|option| thread_named(texts.get(option)?));
            named
                .or_else(|| {
                    let mut thread = crate::thread_bore::unsized_thread(MountThreadSide::Outside);
                    thread.features = vec![*feature];
                    thread.read(&design.features, parameters);
                    thread.nominal()
                })
                .map(Measure::of_thread)
        }
    }
}

/// The best of the part's sizes for the hole; None when none fits.
fn best_for<'m>(
    kind: &Kind,
    hole: &HoleIs,
    now: Option<&'m Measure>,
    sizes: impl Iterator<Item = &'m Measure>,
) -> Option<&'m Measure> {
    // (The size it has first, so that it stays among equal ones.)
    let sizes = now.into_iter().chain(sizes);
    let goes_with = |size: &Measure, thread: &NominalThread, inside: bool| {
        size.threads.iter().any(|own| {
            if inside {
                differing(thread, own).is_empty()
            } else {
                differing(own, thread).is_empty()
            }
        })
    };
    // The nearest of those that fit, the first of equal ones.
    let nearest = |found: Vec<(&'m Measure, f64)>| {
        found
            .into_iter()
            .reduce(|best, one| if one.1 < best.1 - NEAR { one } else { best })
            .map(|(size, _)| size)
    };
    match (kind, hole) {
        (Kind::Pin, HoleIs::Plain(hole)) => nearest(
            sizes
                .filter(|size| {
                    size.diameter <= hole + MOUNT_TOLERANCE
                        && hole - size.diameter <= HOLE_CLEARANCE + MOUNT_TOLERANCE
                })
                .map(|size| (size, -size.diameter))
                .collect(),
        ),
        (Kind::Bore, HoleIs::Plain(round)) => nearest(
            sizes
                .filter(|size| {
                    size.diameter >= round - MOUNT_TOLERANCE
                        && size.diameter - round <= HOLE_CLEARANCE + MOUNT_TOLERANCE
                })
                .map(|size| (size, size.diameter))
                .collect(),
        ),
        // (A plain pin or bore asks for no thread.)
        (Kind::Pin | Kind::Bore, HoleIs::Threaded(..)) => None,
        (Kind::End(side) | Kind::Pipe(side, _), HoleIs::Threaded(thread, _)) => {
            let thread = thread.nominal()?;
            let mut sizes = sizes;
            sizes.find(|size| goes_with(size, &thread, *side == MountThreadSide::Inside))
        }
        (Kind::End(side) | Kind::Pipe(side, _), HoleIs::Plain(hole)) => {
            let into = *side == MountThreadSide::Outside;
            nearest(
                sizes
                    .filter_map(|size| {
                        let off = size
                            .threads
                            .iter()
                            .map(|own| plain_range(own.basis, own.major, own.pitch))
                            .filter(|range| plain_fits(*range, *hole, into))
                            .map(|(bore, outside)| (hole - if into { bore } else { outside }).abs())
                            .reduce(f64::min)?;
                        Some((size, off))
                    })
                    .collect(),
            )
        }
        (Kind::Screw(_), HoleIs::Threaded(thread, _)) => {
            let thread = thread.nominal()?;
            let mut sizes = sizes;
            sizes.find(|size| goes_with(size, &thread, false))
        }
        (Kind::Screw(_), HoleIs::Plain(hole)) => {
            // Of one diameter the size the part has now, else the coarse
            // pitch.
            sizes
                .filter(|size| size.diameter <= hole + MOUNT_TOLERANCE)
                .reduce(|best, one| {
                    let same = same_hole_diameter(one.diameter, best.diameter);
                    let coarser = same
                        && one.pitch() > best.pitch() + SAME_SIZE
                        && !now.is_some_and(|now| std::ptr::eq(now, best));
                    if coarser || (!same && one.diameter > best.diameter) {
                        one
                    } else {
                        best
                    }
                })
        }
    }
}

/// Whether the size `now` fits the hole; else whether one of `others`, asked
/// for only then, does; None where none does.
pub(super) fn fits(
    kind: &Kind,
    hole: &HoleIs,
    now: Option<&Measure>,
    others: impl FnOnce() -> Vec<Measure>,
) -> Option<SizeFits> {
    if best_for(kind, hole, now, std::iter::empty()).is_some() {
        return Some(SizeFits::Now);
    }
    let others = others();
    best_for(kind, hole, None, others.iter()).map(|_| SizeFits::Another)
}

/// Which size of a part fits a hole: the one it has, or another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SizeFits {
    Now,
    Another,
}

/// Why no size fits a hole, or a round end that a part goes onto.
fn no_size(label: &str, hole: &HoleIs, goes: Goes) -> String {
    match (hole, goes.into_hole()) {
        (HoleIs::Plain(hole), true) => format!(
            "no size of {label} fits the hole, which is {} mm in diameter",
            mm(*hole)
        ),
        (HoleIs::Plain(round), false) => format!(
            "no size of {label} fits the round end, which is {} mm in diameter",
            mm(*round)
        ),
        (HoleIs::Threaded(thread, _), true) => format!(
            "no size of {label} fits the hole's thread {}",
            hole_thread(thread)
        ),
        (HoleIs::Threaded(thread, _), false) => format!(
            "no size of {label} fits the round end's thread {}",
            hole_thread(thread)
        ),
    }
}

/// Why the size a part keeps does not fit a hole or a round end
/// (mitcad#7310).
pub(super) fn kept_size(label: &str, hole: &HoleIs, goes: Goes) -> String {
    match (hole, goes.into_hole()) {
        (HoleIs::Plain(hole), true) => format!(
            "{label} in this size does not fit the hole, which is {} mm in diameter",
            mm(*hole)
        ),
        (HoleIs::Plain(round), false) => format!(
            "{label} in this size does not fit the round end, which is {} mm in diameter",
            mm(*round)
        ),
        (HoleIs::Threaded(thread, _), true) => format!(
            "{label} in this size does not fit the hole's thread {}",
            hole_thread(thread)
        ),
        (HoleIs::Threaded(thread, _), false) => format!(
            "{label} in this size does not fit the round end's thread {}",
            hole_thread(thread)
        ),
    }
}

/// The thread of a hole for a message and an answer; empty where its size is
/// not known.
pub(super) fn hole_thread(thread: &MountThread) -> String {
    thread
        .nominal()
        .as_ref()
        .map(thread_text)
        .unwrap_or_default()
}

/// The hole's thread for a message and an answer: `M8x1`, `G 1 LH`.
fn thread_text(thread: &NominalThread) -> String {
    let mut text = thread_table::size_name(thread.basis, thread.major, thread.pitch);
    if thread.starts > 1 {
        text.push_str(&format!(" {}-start", thread.starts));
    }
    if !thread.right_handed {
        text.push_str(" LH");
    }
    text
}

impl<K: Kernel> Document<K> {
    /// The size a placement's `size` chooses for the part `source` with
    /// the row and options asked for; none without `size` (or when the part
    /// has not the frame asked for: the placement says so). `by_diameter` is
    /// refused in words when the part has no size for the hole; `by_hole`
    /// gives the words.
    pub(super) fn size_by_hole(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        input: &MountInput,
    ) -> Result<SizeChoice, ModelError> {
        let follows = match input.size {
            None => return Ok(SizeChoice::default()),
            Some(MountSize::ByDiameter) => false,
            Some(MountSize::ByHole) => true,
        };
        match self.size_for_hole(source, options, input, follows) {
            Ok(size) => Ok(SizeChoice {
                size,
                problem: None,
            }),
            Err(why) if follows => Ok(SizeChoice {
                size: None,
                problem: Some(why.to_string()),
            }),
            Err(why) => Err(why),
        }
    }

    /// The design of a part whose size is chosen, its label for messages, its
    /// row and what its sizes are kept by.
    pub(super) fn sized_design(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
    ) -> Result<SizedDesign, ModelError> {
        Ok(match source {
            MountSource::Library(part) => {
                let request = LibraryRequest {
                    library: part.library.clone(),
                    url: part.url.clone(),
                    rev: part.rev.clone(),
                    component: part.component.clone(),
                };
                let (read, design) = self.library_options_design(&request)?;
                let mut hasher = DefaultHasher::new();
                read.text.hash(&mut hasher);
                // One part of a design of several has its own frames.
                let frames = part.part.as_deref().and_then(|id| {
                    let chosen = chosen_parts(&read, Some(id)).ok()?;
                    let own = frame_parts(&design, &chosen, &read.parts);
                    Some(own.into_keys().collect())
                });
                SizedDesign {
                    design,
                    label: read.name,
                    config: part.config.clone(),
                    key: Some(hasher.finish()),
                    frames,
                }
            }
            MountSource::File { path, base } => {
                let (design, name) = self.file_design(path, base)?;
                let config = options.and_then(|o| o.config).map(str::to_owned);
                SizedDesign {
                    design,
                    label: name,
                    config,
                    key: None,
                    frames: None,
                }
            }
        })
    }

    /// What the mount frame `frame` of the part's design puts in a hole;
    /// None for one no hole gives a size (a wood screw, a nail, a rivet nut,
    /// a nut, a washer).
    fn kind_of(
        &self,
        design: &DocState,
        label: &str,
        frame: FeatureUid,
        spec: &MountSpec,
    ) -> Option<Kind> {
        if let Some(thread) = &spec.thread {
            return Some(Kind::End(thread.side));
        }
        let side = match spec.kind {
            MountKind::Shaft => MountThreadSide::Outside,
            MountKind::Hole => MountThreadSide::Inside,
            _ => return None,
        };
        let threads = || {
            design.features.iter().filter_map(|entry| match &entry.def {
                FeatureDef::Thread(def) => Some((entry, def)),
                _ => None,
            })
        };
        // (Every row's feature, suppressed in the others.)
        if let Some(diameter) = spec.diameter_mm() {
            let mut standards: Vec<ThreadStandard> = Vec::new();
            for (_, def) in threads() {
                let standard = def.thread.standard;
                if is_pipe_thread(standard, &def.thread.designation)
                    && !standards.contains(&standard)
                {
                    standards.push(standard);
                }
            }
            if !pipe_threads(&standards, diameter).is_empty() {
                return Some(Kind::Pipe(side, standards));
            }
            return Some(match side {
                MountThreadSide::Outside => Kind::Pin,
                MountThreadSide::Inside => Kind::Bore,
            });
        }
        if side == MountThreadSide::Inside || threads().next().is_none() {
            return None;
        }
        // An outside metric or inch thread on the frame's axis; nothing on
        // it past the frame wider than the thread, which would be what goes
        // into the hole (a shoulder screw's).
        let result = self.recompute_linked(design, label).ok()?;
        let at = evaluated_mounts(design, &result)
            .into_iter()
            .find(|mount| mount.feature == frame)?
            .frame;
        let line = Line::new(at.translation, at.apply_vector([0.0, 0.0, 1.0]))?;
        let kernel = self.kernel();
        let steps = BodySteps::of(&design.features, &result.results);
        let history = BodyHistory {
            kernel,
            features: &design.features,
            results: &result.results,
            steps: &steps,
        };
        let read = WallsBefore::default();
        threads()
            .filter(|(entry, _)| !entry.suppressed)
            .find_map(|(entry, def)| {
                let mut size = crate::thread_bore::unsized_thread(MountThreadSide::Outside);
                size.features = vec![entry.uid];
                size.read(&design.features, &design.parameters);
                let size = size.nominal()?;
                if !matches!(
                    size.basis,
                    ThreadStandard::IsoMetric | ThreadStandard::Unified
                ) {
                    return None;
                }
                // (A shank threaded before it was joined to its head is on
                // the head's body, mitcad#7252.)
                let mut on_bodies = def.faces.iter().flat_map(|threaded| {
                    let (on, face) = (threaded.body, &threaded.face);
                    let joined = history.wall_joined_to(entry.uid, on, face, &read);
                    std::iter::once(on)
                        .chain(joined)
                        .map(move |body| (threaded, body))
                });
                on_bodies.find_map(|(threaded, body)| {
                    let shape = &result.bodies.get(&body)?.value;
                    let round = crate::thread_bore::round_faces(kernel, shape, false);
                    let walls =
                        crate::thread_bore::walls_among(kernel, shape, &round, &line, false);
                    let own = kernel.face_cylinder(shape, &threaded.face).ok();
                    let on_axis = match &own {
                        Some(cylinder) => {
                            !cylinder.internal
                                && line.has(cylinder.axis.direction, &[cylinder.axis.origin])
                        }
                        // (A modelled thread took its face.)
                        None => walls
                            .iter()
                            .any(|wall| wall.radius <= size.major / 2.0 + NEAR),
                    };
                    let wider = walls.iter().any(|wall| {
                        wall.from >= -NEAR
                            && wall.to > size.pitch
                            && wall.radius > size.major / 2.0 + size.pitch / 2.0
                    });
                    (on_axis && !wider).then_some(Kind::Screw(entry.uid))
                })
            })
    }

    /// The sizes of the part's design at its mount frame `frame`, kept by
    /// `key`.
    pub(super) fn sizes_of(
        &self,
        design: &DocState,
        label: &str,
        key: Option<u64>,
        frame: FeatureUid,
        spec: &MountSpec,
    ) -> Arc<Sizes> {
        let cache = self.side_cache::<PartSizes>();
        let kept = || {
            cache
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some(known) = key.and_then(|key| kept().get(&(key, frame)).cloned()) {
            return known;
        }
        let table = &design.configurations;
        let kind = self.kind_of(design, label, frame, spec);
        let rows = match &kind {
            Some(kind) if table.closed || table.options.is_empty() => {
                // A row's own thread feature follows its conditions.
                let settles =
                    matches!(kind, Kind::End(_)) && !design.bindings.suppressed_when.is_empty();
                table
                    .rows
                    .iter()
                    .map(|row| {
                        let mut parameters = design.parameters.clone();
                        apply_values(&mut parameters, row).ok()?;
                        if !settles {
                            return measure(design, kind, frame, &parameters);
                        }
                        let mut state = design.clone();
                        state.parameters = parameters;
                        state.settle_bindings();
                        measure(&state, kind, frame, &state.parameters)
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        let sizes = Arc::new(Sizes { kind, rows });
        // (Not what a cancel stopped.)
        if let Some(key) = key.filter(|_| !self.monitor().is_some_and(|m| m.is_cancelled())) {
            kept().insert((key, frame), Arc::clone(&sizes));
        }
        sizes
    }

    /// The mount frames of the part `source` whose size a hole can choose
    /// (mitcad#6920), with the options that set it; empty for a part without
    /// one.
    pub fn sized_frames(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
    ) -> Result<Vec<SizedFrame>, ModelError> {
        let SizedDesign {
            design, label, key, ..
        } = self.sized_design(source, options)?;
        let mut found = Vec::new();
        for (frame, spec) in listed_mounts(&design) {
            if !matches!(spec.kind, MountKind::Shaft | MountKind::Hole) {
                continue;
            }
            let sizes = self.sizes_of(&design, &label, key, frame, &spec);
            let Some(kind) = &sizes.kind else {
                continue;
            };
            let table = &design.configurations;
            let by_rows = table.closed || table.options.is_empty();
            if by_rows && !sizes.differ() {
                continue;
            }
            let options = if !by_rows {
                let listed = self.listed_sizes(&design, kind, frame, &design.parameters)?;
                listed
                    .first()
                    .map(|(name, _, _)| name.clone())
                    .into_iter()
                    .collect()
            } else {
                let rows: Vec<(&ConfigurationRow, &Measure)> = table
                    .rows
                    .iter()
                    .zip(&sizes.rows)
                    .filter_map(|(row, size)| Some((row, size.as_ref()?)))
                    .collect();
                size_options(table, &rows)
            };
            // (Rows alone set it where the table has no option that does.)
            if !by_rows && options.is_empty() {
                continue;
            }
            found.push(SizedFrame {
                frame: spec.name,
                by: kind.by(),
                options,
            });
        }
        Ok(found)
    }

    /// The listed values of an open table's option that sets the size, each
    /// with its size: the option's name, the value's expression.
    fn listed_sizes(
        &self,
        design: &DocState,
        kind: &Kind,
        frame: FeatureUid,
        base: &Parameters,
    ) -> Result<Vec<(String, String, Measure)>, ModelError> {
        let reports = design
            .configurations
            .option_reports(base)
            .map_err(invalid)?;
        for report in reports.iter().filter(|r| !r.driven) {
            let (Domain::List(domain), Some(id)) = (&report.domain, base.find(&report.name)) else {
                continue;
            };
            let mut sizes: Vec<(String, String, Measure)> = Vec::with_capacity(domain.len());
            for value in domain {
                let mut parameters = base.clone();
                if parameters.set_expression(id, &value.expression).is_err() {
                    continue;
                }
                let size = if matches!(kind, Kind::End(_)) {
                    let mut state = design.clone();
                    state.parameters = parameters;
                    state.settle_bindings();
                    measure(&state, kind, frame, &state.parameters)
                } else {
                    measure(design, kind, frame, &parameters)
                };
                if let Some(size) = size {
                    sizes.push((report.name.clone(), value.expression.clone(), size));
                }
            }
            if sizes.iter().any(|(_, _, size)| !size.same(&sizes[0].2)) {
                return Ok(sizes);
            }
        }
        Ok(Vec::new())
    }

    /// [`Document::size_by_hole`], refused in words. `follows`: the size
    /// follows the hole, asked for of every part, so that one without sizes
    /// a hole can choose is no failure.
    fn size_for_hole(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        input: &MountInput,
        follows: bool,
    ) -> Result<Option<FittedSize>, ModelError> {
        let SizedDesign {
            design,
            label,
            config,
            key,
            ..
        } = self.sized_design(source, options)?;
        // In a shaft groove the part takes the groove's size (mitcad#6397).
        if self.sized_by_groove(&design, input) {
            return Ok(None);
        }
        let listed = listed_mounts(&design);
        let own = match &input.frame {
            Some(name) => listed.iter().find(|(_, spec)| spec.name == *name),
            None => listed.first(),
        };
        let Some((frame, spec)) = own else {
            return Ok(None);
        };
        let sizes = self.sizes_of(&design, &label, key, *frame, spec);
        let kind = match &sizes.kind {
            Some(kind) => kind,
            None if follows => return Ok(None),
            None if spec.kind != MountKind::Shaft => {
                return Err(invalid(format!(
                    "By Diameter sizes a component that goes into a hole, and {label} does not go \
                     into one by this mount frame"
                )));
            }
            None => {
                return Err(invalid(format!(
                    "{label} does not give its diameter, so By Diameter cannot choose its size: \
                     choose the size"
                )));
            }
        };
        let table = &design.configurations;
        let by_rows = table.closed || table.options.is_empty();
        if follows && by_rows && !sizes.differ() {
            return Ok(None);
        }
        // (A pick that takes no frame at all is the placement's to refuse.)
        let found = match self.hole_for(input, &label, kind.goes()) {
            Ok(found) => found,
            Err(_) if follows => return Ok(None),
            Err(e) => return Err(e),
        };
        let found = found.ok_or_else(|| {
            invalid(if follows {
                "The hole's diameter is not known, so the size stays: click the hole's rim or \
                 choose the size."
            } else {
                "the hole's diameter is not known, so By Diameter cannot choose a size: click \
                 the hole's rim or choose the size"
            })
        })?;
        let given = options.map(|o| o.parameters);
        let none = BTreeMap::new();
        let base = self.in_options(&design, &label, config.as_deref(), given)?;
        let now = measure(&base, kind, *frame, &base.parameters);
        if now.is_none() && !follows {
            return Err(invalid(format!(
                "{label} does not give its diameter, so By Diameter cannot choose its size: \
                 choose the size"
            )));
        }
        // The sizes there are: a table's rows, or the listed values of an
        // open table's option that sets the size.
        let rows: Vec<(&ConfigurationRow, &Measure)> = table
            .rows
            .iter()
            .zip(&sizes.rows)
            .filter_map(|(row, size)| Some((row, size.as_ref()?)))
            .collect();
        let listed_values = if by_rows {
            Vec::new()
        } else {
            self.listed_sizes(&design, kind, *frame, &base.parameters)?
        };
        if follows && !by_rows && listed_values.is_empty() {
            return Ok(None);
        }
        let best = best_for(
            kind,
            &found.hole,
            now.as_ref(),
            rows.iter()
                .map(|(_, size)| *size)
                .chain(listed_values.iter().map(|(_, _, size)| size)),
        )
        .cloned()
        .ok_or_else(|| invalid(no_size(&label, &found.hole, kind.goes())))?;
        let mut sizing = if by_rows {
            size_options(table, &rows)
        } else {
            listed_values
                .first()
                .map(|(name, _, _)| name.clone())
                .into_iter()
                .collect()
        };
        let (by, hole, thread) = match &found.hole {
            HoleIs::Plain(diameter) => (SizedBy::Diameter, Some(*diameter), None),
            HoleIs::Threaded(thread, diameter) => (
                SizedBy::Thread,
                *diameter,
                thread.nominal().as_ref().map(thread_text),
            ),
        };
        let mut chosen = FittedSize {
            by,
            hole,
            thread,
            diameter: best.diameter,
            config,
            parameters: given.cloned(),
            options: Vec::new(),
            from: found.from,
        };
        let into_hole = kind.goes().into_hole();
        let others = || {
            invalid(if into_hole {
                format!(
                    "{label} has a size for this hole, but not with the other options chosen: \
                     change them or choose the size"
                )
            } else {
                format!(
                    "{label} has a size for this round end, but not with the other options \
                     chosen: change them or choose the size"
                )
            })
        };
        if !now.is_some_and(|now| now.same(&best)) {
            if by_rows {
                let kept: Vec<String> = table
                    .row_options()
                    .into_iter()
                    .filter(|o| !sizing.contains(o))
                    .collect();
                let ends = self.other_ends(&design, &label, key, *frame, &sizes, &base);
                let keeps_ends = |row: &ConfigurationRow| {
                    let at = table.rows.iter().position(|r| std::ptr::eq(r, row));
                    at.is_none_or(|i| ends.iter().all(|end| end.stays_in(i)))
                };
                // (A pipe chosen by hand stays.)
                let together = if input.size_kept.is_empty() {
                    self.row_of_one_bore(&design, key, &base, &best, &sizes)
                } else {
                    None
                };
                let mut fitting = rows.iter().filter(|(row, size)| {
                    size.same(&best)
                        && keeps_ends(row)
                        && kept.iter().all(|option| {
                            row_text(row, &design.parameters, option).is_none_or(|text| {
                                option_now(table, &base.parameters, option) == Some(text)
                            })
                        })
                });
                let row = match &together {
                    Some((row, changed)) => {
                        let more = changed.iter().filter(|o| !sizing.contains(o));
                        let more: Vec<String> = more.cloned().collect();
                        sizing.extend(more);
                        *row
                    }
                    None => fitting.next().ok_or_else(others)?.0,
                };
                // (Screws of one thread by another name, `M10 DIN 933`: the
                // table's first.)
                if together.is_none() && fitting.next().is_some() && !matches!(kind, Kind::Screw(_))
                {
                    return Err(invalid(if into_hole {
                        format!("more than one size of {label} fits this hole: choose the size")
                    } else {
                        format!(
                            "more than one size of {label} fits this round end: choose the size"
                        )
                    }));
                }
                chosen.config = Some(row.name.clone());
                if let Some(parameters) = &mut chosen.parameters {
                    for option in &sizing {
                        if let (Some(value), Some(expression)) =
                            (parameters.get_mut(option), row.values.get(option))
                        {
                            *value = ValueInput::Name(expression.clone());
                        }
                    }
                }
            } else if let Some((name, expression, _)) =
                listed_values.iter().find(|(_, _, size)| size.same(&best))
            {
                chosen
                    .parameters
                    .get_or_insert_with(BTreeMap::new)
                    .insert(name.clone(), ValueInput::Name(expression.clone()));
            }
        }
        // The part in that size, as the insert makes it: the size found and
        // no rule broken.
        let (values, pinned) = trial_values_in(
            &self.state.parameters,
            &design,
            &label,
            chosen.parameters.as_ref().unwrap_or(&none),
        )?;
        let made = configure_state(&design, &label, chosen.config.as_deref(), &values, &pinned)
            .map_err(invalid)?;
        let sized = measure(&made.state, kind, *frame, &made.state.parameters);
        if made.broken.is_some() || !sized.is_some_and(|size| size.same(&best)) {
            return Err(others());
        }
        chosen.options = sizing
            .into_iter()
            .filter_map(|option| {
                let text = option_now(table, &made.state.parameters, &option)?;
                Some((option, text))
            })
            .collect();
        Ok(Some(chosen))
    }

    /// The row of the size `best` whose pipe ends are all of one nominal
    /// bore, for a part whose ends are so in `base`: an adapter 22 x 3/4,
    /// both DN 20, taken for a 1 in thread is the 28 x 1, both DN 25. The
    /// options that the ends' sizes set go with them and are given by name
    /// where they change; the others stay as they are. None where the part
    /// or the table has no such ends.
    fn row_of_one_bore<'d>(
        &self,
        design: &'d DocState,
        key: Option<u64>,
        base: &DocState,
        best: &Measure,
        sizes: &Sizes,
    ) -> Option<(&'d ConfigurationRow, Vec<String>)> {
        if !of_one_bore(&ports_with(base, &base.parameters)) {
            return None;
        }
        let table = &design.configurations;
        let ports = self.ports_of_rows(design, key);
        let text = |row: &ConfigurationRow, option: &str| row_text(row, &design.parameters, option);
        // Whether the ends' sizes say what the option is.
        let follows = |option: &String| {
            let mut known: BTreeMap<&RowPorts, Option<String>> = BTreeMap::new();
            table.rows.iter().zip(ports.iter()).all(|(row, ends)| {
                let value = text(row, option);
                *known.entry(ends).or_insert_with(|| value.clone()) == value
            })
        };
        let (with_ends, kept): (Vec<String>, Vec<String>) =
            table.row_options().into_iter().partition(follows);
        let stays = |row: &ConfigurationRow, option: &String| {
            text(row, option)
                .is_none_or(|text| option_now(table, &base.parameters, option) == Some(text))
        };
        let row = table
            .rows
            .iter()
            .zip(&sizes.rows)
            .zip(ports.iter())
            .find(|((row, size), ends)| {
                matches!(size, Some(size) if size.same(best))
                    && of_one_bore(ends)
                    && kept.iter().all(|option| stays(row, option))
            })
            .map(|((row, _), _)| row)?;
        let changed = with_ends.into_iter().filter(|option| !stays(row, option));
        Some((row, changed.collect()))
    }

    /// The [`RowPorts`] of the rows of a part's table, kept by `key`.
    fn ports_of_rows(&self, design: &DocState, key: Option<u64>) -> Arc<Vec<RowPorts>> {
        let cache = self.side_cache::<PartPorts>();
        let kept = || {
            cache
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some(known) = key.and_then(|key| kept().get(&key).cloned()) {
            return known;
        }
        let of_row = |row| {
            let mut parameters = design.parameters.clone();
            match apply_values(&mut parameters, row) {
                Ok(_) => ports_with(design, &parameters),
                Err(_) => RowPorts::new(),
            }
        };
        let ports: Arc<Vec<RowPorts>> =
            Arc::new(design.configurations.rows.iter().map(of_row).collect());
        if let Some(key) = key {
            kept().insert(key, Arc::clone(&ports));
        }
        ports
    }

    /// The part's design in the row and the options asked for.
    pub(super) fn in_options(
        &self,
        design: &DocState,
        label: &str,
        config: Option<&str>,
        given: Option<&BTreeMap<String, ValueInput>>,
    ) -> Result<DocState, ModelError> {
        let none = BTreeMap::new();
        let (values, pinned) = trial_values_in(
            &self.state.parameters,
            design,
            label,
            given.unwrap_or(&none),
        )?;
        Ok(configure_state(design, label, config, &values, &pinned)
            .map_err(invalid)?
            .state)
    }

    /// The sizes a part's end at `frame` can take besides the one it has:
    /// its rows', else the listed values' of the option that sets it.
    pub(super) fn other_sizes(
        &self,
        design: &DocState,
        sizes: &Sizes,
        frame: FeatureUid,
        base: &DocState,
    ) -> Vec<Measure> {
        let table = &design.configurations;
        if table.closed || table.options.is_empty() {
            return sizes.rows.iter().flatten().cloned().collect();
        }
        let Some(kind) = &sizes.kind else {
            return Vec::new();
        };
        self.listed_sizes(design, kind, frame, &base.parameters)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, _, size)| size)
            .collect()
    }

    /// The part's other round ends whose size does not follow from that of
    /// `frame`, so that a new size there leaves them as they are
    /// (mitcad#7310): the press end of an adapter that has the same pipe
    /// size with several threads. The two ends of a nipple follow each
    /// other.
    fn other_ends(
        &self,
        design: &DocState,
        label: &str,
        key: Option<u64>,
        frame: FeatureUid,
        own: &Sizes,
        base: &DocState,
    ) -> Vec<OtherEnd> {
        let mut found = Vec::new();
        for (uid, spec) in listed_mounts(design) {
            let round = matches!(spec.kind, MountKind::Shaft | MountKind::Hole)
                && (spec.thread.is_some() || spec.diameter_mm().is_some());
            if uid == frame || !round {
                continue;
            }
            let sizes = self.sizes_of(design, label, key, uid, &spec);
            let Some(now) = sizes
                .kind
                .as_ref()
                .and_then(|kind| measure(base, kind, uid, &base.parameters))
            else {
                continue;
            };
            let pairs: Vec<(&Measure, &Measure)> = own
                .rows
                .iter()
                .zip(&sizes.rows)
                .filter_map(|(a, b)| Some((a.as_ref()?, b.as_ref()?)))
                .collect();
            let follows = pairs
                .iter()
                .enumerate()
                .all(|(i, (a, b))| pairs[..i].iter().all(|(c, d)| !a.same(c) || b.same(d)));
            if !follows {
                found.push(OtherEnd { now, sizes });
            }
        }
        found
    }

    /// [`Document::mount_source`] in the size a hole chose, when one did;
    /// else in the size of the shaft groove `input` places it in, if any.
    pub(super) fn sized_source(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        size: Option<&FittedSize>,
        input: Option<&MountInput>,
    ) -> Result<(DocState, String), ModelError> {
        let Some(size) = size else {
            return self.mount_source(source, options, input);
        };
        match source {
            MountSource::Library(part) => {
                let part = LibraryPart {
                    config: size.config.clone(),
                    ..part.clone()
                };
                let options = size.parameters.as_ref().map(|parameters| MountOptions {
                    parameters,
                    config: None,
                });
                self.mount_source(MountSource::Library(&part), options, None)
            }
            MountSource::File { .. } => {
                let none = BTreeMap::new();
                let options = MountOptions {
                    parameters: size.parameters.as_ref().unwrap_or(&none),
                    config: size.config.as_deref(),
                };
                self.mount_source(source, Some(options), None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(standard: ThreadStandard, name: &str) -> Measure {
        Measure::of_thread(nominal(&thread_table::lookup(standard, name).unwrap()))
    }

    fn best(kind: &Kind, hole: f64, sizes: &[Measure], now: usize) -> Option<usize> {
        let found = best_for(kind, &HoleIs::Plain(hole), Some(&sizes[now]), sizes.iter())?;
        sizes.iter().position(|size| std::ptr::eq(size, found))
    }

    #[test]
    fn an_options_text_names_a_screws_thread() {
        let named = |text| thread_named(text).map(|t| (t.major, t.pitch));
        assert_eq!(named("M8"), Some((8.0, 1.25)));
        assert_eq!(named("M8x1"), Some((8.0, 1.0)));
        assert_eq!(named("M10 DIN 933"), Some((10.0, 1.5)));
        assert_eq!(named("M5x16"), Some((5.0, 0.8)));
        let (major, pitch) = named("1/4-20 UNC").unwrap();
        assert!((major - 6.35).abs() < 1e-9 && (pitch - 1.27).abs() < 1e-9);
        for text in ["ST3.5", "3.5x40", "8", "", "Zinc"] {
            assert_eq!(named(text), None, "{text}");
        }
    }

    #[test]
    fn a_plain_hole_takes_the_largest_screw_that_goes_through() {
        let kind = Kind::Screw("F1".parse().unwrap());
        let metric = |name| size(ThreadStandard::IsoMetric, name);
        let sizes = [metric("M6"), metric("M8x1"), metric("M8"), metric("M10")];
        assert_eq!(best(&kind, 9.0, &sizes, 0), Some(2));
        // The fine one stays when it is the one chosen.
        assert_eq!(best(&kind, 9.0, &sizes, 1), Some(1));
        assert_eq!(best(&kind, 30.0, &sizes, 0), Some(3));
        assert_eq!(best(&kind, 5.0, &sizes, 0), None);
    }

    #[test]
    fn a_plain_hole_takes_the_pipe_whose_bore_is_nearest() {
        let kind = Kind::End(MountThreadSide::Outside);
        let pipe = |name| size(ThreadStandard::Whitworth, name);
        let sizes = [pipe("G 1/2"), pipe("G 3/4"), pipe("G 1"), pipe("G 1 1/4")];
        for (hole, found) in [(30.3, Some(2)), (33.25, Some(2)), (28.0, None)] {
            assert_eq!(best(&kind, hole, &sizes, 0), found, "{hole}");
        }
        // Onto a pipe before its thread is cut.
        let socket = Kind::End(MountThreadSide::Inside);
        assert_eq!(best(&socket, 33.7, &sizes, 0), Some(2));
    }

    #[test]
    fn a_bore_takes_the_smallest_size_that_goes_onto_the_round_end() {
        let bore = |diameter| Measure {
            diameter,
            threads: Vec::new(),
        };
        let sizes = [bore(18.0), bore(22.0), bore(28.0)];
        assert_eq!(best(&Kind::Bore, 22.0, &sizes, 0), Some(1));
        assert_eq!(best(&Kind::Bore, 21.7, &sizes, 0), Some(1));
        assert_eq!(best(&Kind::Bore, 22.3, &sizes, 1), None);
        assert_eq!(best(&Kind::Bore, 40.0, &sizes, 1), None);
    }

    #[test]
    fn the_size_it_has_goes_before_another() {
        let pipe = |name| size(ThreadStandard::Whitworth, name);
        let kind = Kind::End(MountThreadSide::Outside);
        let hole = HoleIs::Plain(30.3);
        let all = || vec![pipe("G 3/4"), pipe("G 1")];
        let of = |now: &Measure| fits(&kind, &hole, Some(now), all);
        assert_eq!(of(&pipe("G 1")), Some(SizeFits::Now));
        assert_eq!(of(&pipe("G 3/4")), Some(SizeFits::Another));
        assert_eq!(fits(&kind, &hole, Some(&pipe("G 3/4")), Vec::new), None);
    }
}
