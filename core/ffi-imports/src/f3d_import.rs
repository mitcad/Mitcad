// SPDX-License-Identifier: MIT
//! The .f3d import with the timeline (T1): the design dump IR decoded
//! from the file (or an external dump) replayed by `mitcad-import`, with the
//! file's bodies built with OCCT as the replay's reference:
//!
//! - the `.smbh` blobs' ASM history, rolled back state by state (A4b),
//!   gives the bodies after each operation. A timeline item's `result_no`
//!   is the number of the state its operation made, so the states of all
//!   blobs are merged in the timeline's order into one sequence of body
//!   sets, oldest first, the last being the stored design (in the order of
//!   the state numbers when no item names one);
//! - without a history, the `.smb` blobs' top-level bodies are the stored
//!   design.
//!
//! Which states hold the same bodies is told from the history when the
//! file is opened (`mitcad_asm::history_states`); a state's bodies are
//! converted to the neutral model when the importer first asks for them,
//! or for those of a state it asks for by the timeline when the file is
//! opened (mitcad#675), and built with OCCT only when the importer asks for
//! the state.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cxx::SharedPtr;
use mitcad_asm::asm::AsmFile;
use mitcad_asm::asm::history::History;
use mitcad_asm::convert::{self, BodyPrefix, ConvertedBody, Options as ConvertOptions};
use mitcad_asm::history_states::{self, DistinctBody};
use mitcad_dump::Dump;
use mitcad_f3d_file::F3dFile;
use mitcad_import::memory_guard::{MEMORY_TIGHT, MemoryReading};
use mitcad_import::{StoredBody, StoredGeometry, read_watch};
use mitcad_model::RecomputeMonitor;
use mitcad_model_api::ApiError;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Document;
use crate::brep_import::{Source, to_ffi};
use crate::f3d_references::References;
use crate::kernel::exchange::ffi::{
    F3dBuilt, brep_data, f3d_bases, f3d_bases_add, f3d_build_body, f3d_build_body_from,
    f3d_built_kept, f3d_built_note, f3d_built_reused, f3d_built_shape, f3d_read_body,
};
use crate::kernel::{OcctKernel, Shape};
// A build's progress, which the kernel's healing reports.
use mitcad_ffi_kernel::build_progress::{BUILD_PROGRESS, BUILD_TICKS};

// What tells a body of a blob from the others, which operations are an
// item's, the states asked for first and their bases, the bodies healed
// while the file is read and the mesh bodies: `mitcad_import::f3d_stored`,
// with their tests there (mitcad#4444).
use mitcad_import::f3d_links;
use mitcad_import::f3d_stored::{
    BodyKey, EARLY_MIN_FACES, REUSE_MIN_FACES, STATES_AHEAD, bases_of, body_key, first_asked,
    heal_while_reading, item_changed, read_meshes,
};

/// The largest distance (mm) from an edge's end to its vertex that a body
/// of a history state may have and still be built.
const MAX_VERTEX_GAP: f64 = 1e-2;

/// A body of a blob at some state, converted to the neutral model when it
/// is first asked for ([`StoredFile::body`], mitcad#675).
struct Variant {
    blob: usize,
    /// Its `body` record.
    record: usize,
    /// The operations of its blob's history undone to the state it is
    /// converted at (0 without a history).
    step: usize,
    /// Its body once converted. A body of a history blob goes again once
    /// the replay has gone past every state that has it, and is converted
    /// again from the history when it is asked for anew
    /// ([`StoredFile::release_converted`], mitcad#5976); a body of a blob
    /// without a history stays.
    body: Mutex<Option<Arc<ConvertedBody>>>,
    /// Whether it has the faces to reuse healed ones ([`REUSE_MIN_FACES`]),
    /// once told ([`StoredFile::large`]).
    large: OnceLock<bool>,
}

/// A history blob's ASM data, kept to convert its states' bodies when they
/// are asked for.
struct HistorySource {
    file: AsmFile,
    history: History,
}

struct Blob {
    entry: String,
    asm_version: String,
    /// The component (object id) the design streams link the blob to.
    component: Option<u64>,
    /// Distinct body sets, oldest first, with the number of the ASM state
    /// that made each (`i64::MIN` before the first).
    states: Vec<(i64, Vec<usize>)>,
    /// Every operation of the history by its state number: the index into
    /// `states` of the bodies after it (operations that changed nothing
    /// share the set before them).
    ops: HashMap<i64, usize>,
    /// The operations that changed the blob's bodies (the others share the
    /// set before them).
    changed: HashSet<i64>,
}

/// A timeline item's operation in the history.
struct ItemResult {
    index: i64,
    /// The number of the ASM state its operation made (`result_no`).
    result: i64,
    /// The component that owns the item (`_f3d.component`).
    owner: Option<u64>,
}

/// The bodies of one document of an .f3d or .f3z file, converted to the
/// neutral model: read once for all tries of an import (mitcad#80), each of
/// which builds them with OCCT as it needs them ([`F3dGeometry`]).
pub struct StoredFile {
    document: String,
    blobs: Vec<Blob>,
    variants: Vec<Variant>,
    /// Per blob, its history's data (None without a history).
    sources: Vec<Option<Arc<HistorySource>>>,
    options: ConvertOptions,
    /// Global states: per history blob, the index into its `states`.
    states: Vec<Vec<usize>>,
    /// Blobs with a history, in `states` order.
    history: Vec<usize>,
    /// Blobs without: their top-level bodies, for the stored design when
    /// there is no history.
    plain: Vec<usize>,
    /// The global state each timeline item's operation made, by item
    /// index (when the states follow the timeline).
    item_states: HashMap<i64, usize>,
    /// The components (object ids) whose blobs each item's operation
    /// changed, by item index (F6).
    item_components: HashMap<i64, Vec<u64>>,
    /// The items whose operation changed no body of the blobs that hold it
    /// (mitcad#156).
    unchanged_items: HashSet<i64>,
    /// The items that name the operation of an item before them, so that
    /// they have none of their own (mitcad#343).
    shared_items: HashSet<i64>,
    /// The global state before the operations no item names that came
    /// right before each item's own in its blob (mitcad#156), by item index.
    item_starts: HashMap<i64, usize>,
    /// Component names by object id, from the file's design streams.
    component_names: HashMap<u64, String>,
    /// The bodies a try is building, and those a try the watchdog gave up
    /// while it built them built after all, by variant (mitcad#82): another
    /// try waits for a build in progress and reads the body from its B-rep
    /// data rather than building it again. Healing one body of 23 000 faces
    /// took 84 s, 74 s of it in one call of OCCT's, longer than a hang
    /// limit of 60 s: the next try got the body when the call returned.
    /// (Shared with the bodies healed while the file is read, mitcad#245.)
    builds: Arc<Mutex<HashMap<usize, SharedBuild>>>,
    /// Notified whenever a build in `builds` ends.
    build_ended: Arc<Condvar>,
    /// The bodies to build ahead of the replay, oldest state first
    /// ([`F3dGeometry::build_ahead`], mitcad#103).
    ahead: Mutex<std::collections::VecDeque<usize>>,
    /// Per global state, whether the replay asks for it by the timeline
    /// (mitcad#642): the first and the last state, each item's state and
    /// the state its own operations start from. The states between them
    /// are those of the operations of one item (a pattern's copies, one
    /// operation each) or of operations no item names.
    anchors: Vec<bool>,
    /// Per variant, its base when it is large enough to reuse healed faces
    /// ([`StoredFile::base`]): the variant of the same body (record) in the
    /// blob's nearest state before the one it first appears in that the
    /// replay asks for ([`StoredFile::anchors`]), when that is large enough
    /// too (mitcad#181). Its build takes the faces it shares with the
    /// base's build as healed there. The base is fixed by the file, not by
    /// which builds happen to exist, so the bodies are the same with any
    /// number of threads (mitcad#243). (A base in the state right before,
    /// whatever the replay asks for, made a pattern of 372 copies, one
    /// operation each, build every copy's state in a chain: 40 minutes for
    /// the item's state alone, mitcad#642.) Whether the variant itself is
    /// large is told when needed ([`StoredFile::large`]): most variants of
    /// such a pattern are never converted (mitcad#675).
    bases: Vec<Option<usize>>,
    /// Per variant, the variants it would be the base of
    /// ([`StoredFile::bases`]); its heirs are those of them that are large
    /// ([`StoredFile::has_heirs`]).
    heirs: Vec<Vec<usize>>,
    /// What the builds of variants with heirs kept for their heirs' builds
    /// (None: their build kept nothing), until the heirs are built or
    /// released. Healing a body of 5 000 faces took 25–45 s, a state of
    /// the history each.
    healed: Arc<Mutex<HashMap<usize, Option<SharedPtr<F3dBuilt>>>>>,
    /// The design's mesh bodies, placed (mitcad#1366, [`read_meshes`]).
    meshes: Vec<mitcad_import::StoredMesh>,
    /// Variants of the bodies of blobs without a history that are below
    /// their top level and are one face each (mitcad#4225): a `.smb` blob
    /// saves each face the design refers to as a body of that face, which
    /// is in no state; an input whose face no history state holds takes
    /// one as its stored copy (`_f3d.stored_copy`). Converted while the
    /// blob is read, as the inputs are found at the same time (from the
    /// dump before they are), so which ones they name is not known yet.
    copies: Vec<usize>,
    /// The flat patterns the file keeps in assets of their own
    /// (mitcad#4318): their blobs are not read, as their bodies are no
    /// bodies of the design.
    flat_patterns: usize,
}

/// Which global states the replay asks for by the timeline
/// ([`StoredFile::anchors`]): all of them when no item has a state.
fn anchors_of(
    count: usize,
    item_states: &HashMap<i64, usize>,
    item_starts: &HashMap<i64, usize>,
) -> Vec<bool> {
    if item_states.is_empty() {
        return vec![true; count];
    }
    let mut anchors = vec![false; count];
    let named = item_states.values().chain(item_starts.values());
    for &s in named.chain([0, count.saturating_sub(1)].iter()) {
        if let Some(a) = anchors.get_mut(s) {
            *a = true;
        }
    }
    anchors
}

/// A body's build shared by the tries of an import ([`StoredFile::builds`]).
enum SharedBuild {
    /// A try is building it.
    InProgress,
    /// Built by a try the watchdog gave up meanwhile: its B-rep data (None:
    /// it did not build).
    Given(Option<Arc<Vec<u8>>>),
    /// Built ahead of the replay (mitcad#103), for the try that asks for it
    /// first (None: it did not build).
    Ready(Option<SharedPtr<Shape>>),
}

/// What a try does about a body ([`StoredFile::claim`]).
enum Claim {
    /// Builds it, as no other try does.
    Build,
    /// Reads the B-rep data a try the watchdog gave up built (None: it did
    /// not build).
    Given(Option<Arc<Vec<u8>>>),
    /// Takes the body built ahead (None: it did not build).
    Ready(Option<SharedPtr<Shape>>),
}

impl StoredFile {
    /// What this try does about the body of `variant`: waits while another
    /// try builds it; takes it from a try the watchdog gave up that built
    /// it; else builds it, marked in progress until [`StoredFile::end_build`].
    /// The wait shows no progress: a build that does not return still
    /// looks hung.
    fn claim(&self, variant: usize) -> Claim {
        let mut builds = self
            .builds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            match builds.get(&variant) {
                Some(SharedBuild::InProgress) => {
                    // A build ahead of the replay moves the watchdog's step
                    // as the try's own would (mitcad#103).
                    let ticks = BUILD_TICKS.load(Ordering::Relaxed);
                    builds = self
                        .build_ended
                        .wait_timeout(builds, Duration::from_millis(100))
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .0;
                    if BUILD_TICKS.load(Ordering::Relaxed) != ticks {
                        mitcad_import::tick();
                    }
                }
                Some(SharedBuild::Ready(_)) => {
                    if let Some(SharedBuild::Ready(shape)) = builds.remove(&variant) {
                        return Claim::Ready(shape);
                    }
                }
                Some(SharedBuild::Given(data)) => return Claim::Given(data.clone()),
                None => {
                    builds.insert(variant, SharedBuild::InProgress);
                    return Claim::Build;
                }
            }
        }
    }

    /// The end of this try's build of `variant` ([`Claim::Build`]): `given`
    /// for the other tries, or nothing (another try builds it again).
    fn end_build(&self, variant: usize, given: Option<SharedBuild>) {
        let mut builds = self
            .builds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match given {
            Some(build) => builds.insert(variant, build),
            None => builds.remove(&variant),
        };
        drop(builds);
        self.build_ended.notify_all();
    }
}

impl StoredFile {
    /// Reads the body blobs of a document. `dump` (the decoded design)
    /// links blobs to components. `threads`: how many threads convert the
    /// bodies of a blob's states at once.
    pub fn new(
        doc: &F3dFile,
        document: &str,
        dump: Option<&Dump>,
        threads: usize,
    ) -> Result<Self, String> {
        let components: HashMap<String, u64> = dump
            .and_then(|d| d.f3d.as_ref())
            .and_then(|f| f.brep_blobs.as_ref())
            .into_iter()
            .flatten()
            .filter_map(|b| Some((b.file.clone()?, b.component.flatten()?)))
            .collect();
        let component_names = dump
            .and_then(|d| d.components.as_ref())
            .into_iter()
            .flatten()
            .filter_map(|c| {
                Some((
                    c.f3d.as_ref()?.object_id?,
                    c.name.clone().flatten().filter(|n| !n.is_empty())?,
                ))
            })
            .collect();
        let options = ConvertOptions::default();
        let mut geometry = StoredFile {
            document: document.to_owned(),
            blobs: Vec::new(),
            variants: Vec::new(),
            sources: Vec::new(),
            options,
            states: Vec::new(),
            history: Vec::new(),
            plain: Vec::new(),
            item_states: HashMap::new(),
            item_components: HashMap::new(),
            unchanged_items: HashSet::new(),
            shared_items: HashSet::new(),
            item_starts: HashMap::new(),
            component_names,
            builds: Arc::new(Mutex::new(HashMap::new())),
            build_ended: Arc::new(Condvar::new()),
            ahead: Mutex::new(std::collections::VecDeque::new()),
            anchors: Vec::new(),
            bases: Vec::new(),
            heirs: Vec::new(),
            healed: Arc::new(Mutex::new(HashMap::new())),
            meshes: read_meshes(doc, dump),
            copies: Vec::new(),
            flat_patterns: doc.flat_pattern_assets().len(),
        };
        // The threads converting the bodies, shared with the large bodies
        // healed while the file is read (mitcad#245), which take at most
        // half of them.
        let share = mitcad_import::Share::new(threads);
        let mut early = Early {
            keep: threads.div_ceil(2),
            faces_left: EARLY_FACES,
            builds: Vec::new(),
        };
        // A flat pattern's blobs (mitcad#4318) hold the developed blank of
        // a sheet-metal component, with a history of its own: no body of
        // the design, in no state the replay passes through.
        for blob in doc
            .body_blobs()
            .into_iter()
            .filter(|b| !b.in_flat_pattern())
        {
            let data = doc
                .read_large(&blob.entry)
                .map_err(|e| format!("{}: {e}", blob.entry))?;
            let file = AsmFile::parse(&data).map_err(|e| format!("{}: {e}", blob.entry))?;
            let file_name = blob
                .entry
                .rsplit('/')
                .next()
                .unwrap_or(&blob.entry)
                .to_owned();
            let index = geometry.blobs.len();
            let mut b = Blob {
                entry: blob.entry.clone(),
                asm_version: file.header.asm_version.clone(),
                component: components.get(&file_name).copied(),
                states: Vec::new(),
                ops: HashMap::new(),
                changed: HashSet::new(),
            };
            let records: Vec<usize> = convert::body_records(&file)
                .into_iter()
                .filter(|(_, top)| *top)
                .map(|(r, _)| r)
                .collect();
            let history = if blob.history {
                History::parse(&file).ok().flatten()
            } else {
                None
            };
            let source = match history {
                Some(h) => {
                    let source = Arc::new(HistorySource { file, history: h });
                    let (file, h) = (&source.file, &source.history);
                    // From the current state back: k operations undone, so
                    // the bodies after operation k. A body as it is in the
                    // state after is that state's (one variant, built and
                    // measured once): each state keeps only the bodies that
                    // differ, so the converted bodies take the memory of the
                    // distinct ones, not of every body in every state
                    // (mitcad#80: gigabytes for a long history of many
                    // bodies). Which bodies are the same is told from the
                    // history (`history_states`), as converting them all
                    // and comparing them would tell; a distinct body is
                    // converted when it is asked for (mitcad#675: converting
                    // every state's bodies was most of the time of reading a
                    // design whose pattern made 372 states the replay never
                    // asks for).
                    let states = h.states.len() + 1;
                    // The oldest state with bodies is converted first, and
                    // its large bodies are healed while the rest is read
                    // (mitcad#245): the replay's first item asks for them.
                    let first = (threads > 1)
                        .then(|| {
                            (0..states).rev().find(|&k| {
                                let view = h.view(k);
                                records.iter().any(|r| view.get(r) != Some(&None))
                            })
                        })
                        .flatten();
                    let first_bodies = first.map(|k| {
                        let view = h.view(k);
                        let bodies: Vec<ConvertedBody> = records
                            .iter()
                            .filter(|r| view.get(r) != Some(&None))
                            .map(|&r| convert::convert_body_at(file, r, &options, Some(&view)))
                            .collect();
                        (k, bodies)
                    });
                    let healing: Vec<(usize, Arc<EarlyBuild>)> = match &first_bodies {
                        Some((_, bodies)) => {
                            let source = Source {
                                document: &geometry.document,
                                blob: &b.entry,
                                asm_version: &b.asm_version,
                                history: true,
                                history_step: 0,
                            };
                            early.start(&geometry.room(), &source, bodies, &share)
                        }
                        None => Vec::new(),
                    };
                    let sets = history_states::body_sets(file, h, &records, &options, first_bodies);
                    b.changed.extend(sets.changed);
                    // The distinct bodies of the oldest state with bodies,
                    // as converted.
                    let first_ids = sets.first;
                    let newest_first = sets.newest_first;
                    let count = newest_first.len();
                    b.ops = sets
                        .ops
                        .into_iter()
                        .map(|(id, j)| (id, count - 1 - j))
                        .collect();
                    // The variants in the order of the states, oldest first.
                    let mut distinct: Vec<Option<DistinctBody>> =
                        sets.bodies.into_iter().map(Some).collect();
                    let mut variants: Vec<Option<usize>> = vec![None; distinct.len()];
                    for (time, bodies) in newest_first.into_iter().rev() {
                        let ids: Vec<usize> = bodies
                            .into_iter()
                            .map(|d| {
                                *variants[d].get_or_insert_with(|| {
                                    let body = distinct[d].take().expect("taken once");
                                    geometry.history_variant(index, body)
                                })
                            })
                            .collect();
                        b.states.push((time, ids));
                    }
                    // The variants the bodies healed while reading are of.
                    for (i, build) in healing {
                        match first_ids.as_ref().and_then(|ids| variants[*ids.get(i)?]) {
                            Some(v) => early.builds.push((v, build)),
                            None => build.unwanted(),
                        }
                    }
                    geometry.history.push(index);
                    Some(source)
                }
                None => {
                    let ids = records
                        .iter()
                        .map(|&r| {
                            let body = convert::convert_body(&file, r, &options);
                            geometry.variant(index, body)
                        })
                        .collect();
                    b.states.push((i64::MIN, ids));
                    geometry.plain.push(index);
                    // The faces the design refers to, each a body below
                    // the top level (mitcad#4225): converted beside the
                    // blob's state, never part of it, for the inputs that
                    // take them as stored copies.
                    for (r, top) in convert::body_records(&file) {
                        if top {
                            continue;
                        }
                        let body = convert::convert_body(&file, r, &options);
                        if body.body.faces.len() == 1 {
                            let v = geometry.variant(index, body);
                            geometry.copies.push(v);
                        }
                    }
                    None
                }
            };
            geometry.sources.push(source);
            geometry.blobs.push(b);
        }
        // The operations the timeline items made (`result_no` is the number
        // of the ASM state of the item's result, counted per component),
        // with the components that own them.
        let results: Vec<ItemResult> = dump
            .and_then(|d| d.timeline.as_ref())
            .and_then(|t| t.items.as_ref())
            .into_iter()
            .flatten()
            .filter_map(|item| {
                let f3d = item.f3d.as_ref()?;
                // A component made from bodies: the operation that put its
                // bodies into the new component (mitcad#156).
                // A tapped hole with a modelled thread: the thread's
                // operation, after the bore's (mitcad#719), whose state
                // the hole's definition with its thread makes.
                let result = f3d
                    .last_result_no
                    .or(f3d.result_no.filter(|&n| n > 0))
                    .or(f3d.made_result_no)?;
                Some(ItemResult {
                    index: item.index?,
                    result: i64::from(result),
                    owner: f3d.component,
                })
            })
            .filter(|r| r.result > 0)
            .collect();
        geometry.link_histories(&results, threads, &share);
        if !geometry.merge_by_timeline(&results) {
            geometry.merge();
        }
        geometry.link_bases(threads, &share, &mut early);
        geometry.take_early(early);
        geometry.trace_histories();
        Ok(geometry)
    }

    /// Converts the bodies of `variants` not converted yet, on up to
    /// `threads` threads at once (shared with the bodies healed while the
    /// file is read).
    fn convert_variants(&self, variants: &[usize], threads: usize, share: &mitcad_import::Share) {
        let left: Vec<usize> = variants
            .iter()
            .copied()
            .filter(|&v| self.converted(v).is_none())
            .collect();
        mitcad_import::in_order_sharing(
            left.len(),
            threads,
            Some(share),
            |i| {
                self.body(left[i]);
            },
            |_, ()| {},
        );
    }

    /// A variant's body, converted when first asked for (mitcad#675), or
    /// again when it was released since ([`StoredFile::release_converted`]):
    /// the conversion of a state's body from the history gives the same
    /// body every time. Another thread asking for the same body meanwhile
    /// waits for this conversion.
    fn body(&self, v: usize) -> Arc<ConvertedBody> {
        let variant = &self.variants[v];
        let mut body = variant
            .body
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(converted) = body.as_ref() {
            return Arc::clone(converted);
        }
        // (Only the variants of history blobs are made without their body,
        // and only theirs are released.)
        let source = self.sources[variant.blob]
            .as_ref()
            .expect("a variant without its body is of a history");
        let view = source.history.view(variant.step);
        let converted = Arc::new(convert::convert_body_at(
            &source.file,
            variant.record,
            &self.options,
            Some(&view),
        ));
        *body = Some(Arc::clone(&converted));
        converted
    }

    /// A variant's body when it is converted (and not released since).
    fn converted(&self, v: usize) -> Option<Arc<ConvertedBody>> {
        self.variants[v]
            .body
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Drops the converted bodies of the history blobs' variants that
    /// `kept` leaves out (mitcad#5976); returns how many it dropped. The
    /// bodies of blobs without a history stay: they cannot be converted
    /// again, and the stored design's are asked for to the end. A try that
    /// still uses a body keeps its own reference to it.
    ///
    /// The bodies of every state the replay asks for were converted while
    /// the file was read and kept to the end of the import, through the
    /// imports of the documents it refers to and every try: a package's
    /// design of hundreds of MB with a long history held all of them
    /// beside those imports and its own replay.
    fn release_converted(&self, kept: &[bool]) -> usize {
        let mut released = 0;
        for (v, variant) in self.variants.iter().enumerate() {
            if kept.get(v) == Some(&true) || self.sources[variant.blob].is_none() {
                continue;
            }
            // (One being converted is in use: it stays.)
            let mut body = match variant.body.try_lock() {
                Ok(body) => body,
                Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => continue,
            };
            if body.take().is_some() {
                released += 1;
            }
        }
        released
    }

    /// Whether a variant has the faces to reuse healed ones
    /// ([`REUSE_MIN_FACES`]): from its body when converted, else from its
    /// first faces only.
    fn large(&self, v: usize) -> bool {
        let variant = &self.variants[v];
        *variant.large.get_or_init(|| {
            if let Some(body) = self.converted(v) {
                return body.body.faces.len() >= REUSE_MIN_FACES;
            }
            let Some(source) = self.sources[variant.blob].as_ref() else {
                return self.body(v).body.faces.len() >= REUSE_MIN_FACES;
            };
            let view = source.history.view(variant.step);
            let prefix = convert::convert_body_prefix(
                &source.file,
                variant.record,
                &self.options,
                Some(&view),
                None,
                convert::Limit {
                    faces: REUSE_MIN_FACES,
                    edges: usize::MAX,
                },
            );
            match prefix {
                BodyPrefix::Whole(body) => body.body.faces.len() >= REUSE_MIN_FACES,
                // (More faces than that.)
                BodyPrefix::Part(..) => true,
            }
        })
    }

    /// Whether a variant is large, when that is known without converting
    /// anything.
    fn known_large(&self, v: usize) -> Option<bool> {
        let variant = &self.variants[v];
        variant.large.get().copied().or_else(|| {
            self.converted(v)
                .map(|b| b.body.faces.len() >= REUSE_MIN_FACES)
        })
    }

    /// Whether any of `variants` is large, those known first.
    fn any_large(&self, variants: impl Iterator<Item = usize> + Clone) -> bool {
        variants.clone().any(|v| self.known_large(v) == Some(true))
            || variants
                .into_iter()
                .any(|v| self.known_large(v).is_none() && self.large(v))
    }

    /// A variant's base ([`StoredFile::bases`]).
    fn base(&self, v: usize) -> Option<usize> {
        self.bases[v].filter(|_| self.large(v))
    }

    /// Whether a variant is the base of any other ([`StoredFile::heirs`]).
    fn has_heirs(&self, v: usize) -> bool {
        self.any_large(self.heirs[v].iter().copied())
    }

    /// Gives each variant of a history blob its base ([`StoredFile::bases`]):
    /// the variant of the same record in the blob's nearest state before
    /// the one it first appears in that the replay asks for
    /// ([`StoredFile::anchors`]; a variant appears in consecutive states
    /// only). The bodies of the states the replay asks for first
    /// ([`first_asked`]) are converted here, on up to `threads` threads at
    /// once, and their large bodies without a base are healed while the
    /// rest is read ([`StoredFile::heal_first_asked`], mitcad#676); the
    /// others' when the replay asks for them (mitcad#5976).
    fn link_bases(&mut self, threads: usize, share: &Arc<mitcad_import::Share>, early: &mut Early) {
        self.anchors = anchors_of(self.states.len(), &self.item_states, &self.item_starts);
        let variants_of = |states: &[usize]| {
            let mut variants: Vec<usize> = states
                .iter()
                .flat_map(|&s| self.state_variants(s))
                .collect();
            variants.sort_unstable();
            variants.dedup();
            variants
        };
        let first = first_asked(&self.anchors, STATES_AHEAD + 1);
        let first_variants = variants_of(&first);
        self.convert_variants(&first_variants, threads, share);
        if let Some(&last) = first.last() {
            self.heal_first_asked(&first_variants, last, share, early);
        }
        // The other states' bodies are converted when the replay asks for
        // them (built ahead of it, mitcad#103) and go again once it has gone
        // past them ([`StoredFile::release_converted`], mitcad#5976): all
        // of them converted here stayed to the end of the import, through
        // the imports of the documents the design refers to and every try.
        // Whether one is large is told from its first faces
        // ([`StoredFile::large`]).
        let records: Vec<usize> = self.variants.iter().map(|v| v.record).collect();
        let histories = self.asked_histories(None);
        let (bases, heirs) = bases_of(&records, |b| self.large(b), &histories);
        (self.bases, self.heirs) = (bases, heirs);
    }

    /// Each history blob's states (their variants, oldest first, each with
    /// whether the replay asks for it, [`StoredFile::anchors`]), for
    /// [`bases_of`]; with `upto`, only those up to the blob's state in that
    /// global state.
    fn asked_histories(&self, upto: Option<usize>) -> Vec<Vec<(&[usize], bool)>> {
        self.history
            .iter()
            .enumerate()
            .map(|(i, &h)| {
                let mut asked = vec![false; self.blobs[h].states.len()];
                for (state, _) in self.states.iter().zip(&self.anchors).filter(|(_, a)| **a) {
                    if let Some(a) = asked.get_mut(state[i]) {
                        *a = true;
                    }
                }
                let count = upto.map_or(asked.len(), |s| self.states[s][i] + 1);
                self.blobs[h]
                    .states
                    .iter()
                    .zip(asked)
                    .take(count)
                    .map(|((_, s), a)| (&s[..], a))
                    .collect()
            })
            .collect()
    }

    /// Starts healing the large bodies of the states the replay asks for
    /// first (`variants`, converted; the states up to global state `last`)
    /// while the rest of the file is read, as those of a blob's oldest
    /// state are ([`Early`], mitcad#245): the replay's first item builds
    /// them ahead at once ([`F3dGeometry::build_ahead`]), and a large one
    /// took the first items longer than they took themselves (mitcad#676:
    /// a path pattern's own state, 8 191 faces healed in 6.7 s, waited for
    /// by its item 0.3 s into the replay). Only bodies without a base: the
    /// healing builds them as the replay would without one. Their bases
    /// come from the states up to `last` alone, as [`bases_of`] gives them
    /// from the whole history (a base is the same body in an earlier state
    /// the replay asks for).
    fn heal_first_asked(
        &self,
        variants: &[usize],
        last: usize,
        share: &Arc<mitcad_import::Share>,
        early: &mut Early,
    ) {
        let records: Vec<usize> = self.variants.iter().map(|v| v.record).collect();
        let histories = self.asked_histories(Some(last));
        let (bases, _) = bases_of(&records, |b| self.large(b), &histories);
        let healing: Vec<usize> = early.builds.iter().map(|&(v, _)| v).collect();
        let faces = |v: usize| self.body(v).body.faces.len();
        let room = self.room();
        for v in heal_while_reading(variants, faces, &bases, &healing) {
            let variant = &self.variants[v];
            let blob = &self.blobs[variant.blob];
            let source = Source {
                document: &self.document,
                blob: &blob.entry,
                asm_version: &blob.asm_version,
                history: true,
                history_step: 0,
            };
            match early.start_one(&room, &source, &self.body(v), share) {
                Started::Healing(build) => early.builds.push((v, build)),
                Started::Skipped => {}
                Started::NoThread => break,
            }
        }
    }

    /// Traces each history blob's component and operations, and the state
    /// each item made (`MITCAD_IMPORT_TRACE`).
    fn trace_histories(&self) {
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_none() {
            return;
        }
        for &h in &self.history {
            let blob = &self.blobs[h];
            let mut ops: Vec<i64> = blob.ops.keys().copied().collect();
            ops.sort_unstable();
            eprintln!(
                "import: history {}: component {:?}, {} body sets, operations {ops:?}",
                blob.entry,
                blob.component,
                blob.states.len()
            );
        }
        let mut items: Vec<(&i64, &usize)> = self.item_states.iter().collect();
        items.sort_unstable();
        let mut unchanged: Vec<i64> = self.unchanged_items.iter().copied().collect();
        unchanged.sort_unstable();
        let mut shared: Vec<i64> = self.shared_items.iter().copied().collect();
        shared.sort_unstable();
        eprintln!(
            "import: {} history states; item states {items:?}; items that changed no body {unchanged:?}; \
             items naming an earlier item's operation {shared:?}",
            self.states.len()
        );
        eprintln!(
            "import: {} of {} distinct bodies converted while reading",
            (0..self.variants.len())
                .filter(|&v| self.converted(v).is_some())
                .count(),
            self.variants.len()
        );
    }

    /// What tells a body of a blob from the others ([`body_key`]).
    fn body_key(&self, v: usize) -> BodyKey {
        body_key(&self.body(v).body)
    }

    /// The solids of components stored only in `.smb` blobs (no history
    /// blob is theirs), unless one of `present` is the same body.
    fn history_less_bodies(&self, present: &[usize]) -> Vec<usize> {
        let with_history: std::collections::HashSet<u64> = self
            .history
            .iter()
            .filter_map(|&h| self.blobs[h].component)
            .collect();
        let known: std::collections::HashSet<BodyKey> =
            present.iter().map(|&v| self.body_key(v)).collect();
        self.plain
            .iter()
            .filter(|&&b| {
                self.blobs[b]
                    .component
                    .is_some_and(|c| !with_history.contains(&c))
            })
            .flat_map(|&b| self.blobs[b].states[0].1.iter().copied())
            .filter(|&v| self.body(v).body.is_solid() && !known.contains(&self.body_key(v)))
            .collect()
    }

    /// The components of the history blobs (F6). The design streams link
    /// only the `.smb` blobs to components, but every component has its
    /// own `.smb`/`.smbh` pair.
    ///
    /// The items say it first (mitcad#156): an item's result number names
    /// an operation of its owner's history (`ItemResult::owner`), so a
    /// history blob belongs to the component whose items name most of its
    /// operations, where they name more of its operations than another
    /// component's items do and more than of another blob's (the numbers
    /// count per component: inserted parts' base features are all their
    /// component's operation 3). The bodies settle the other blobs
    /// ([`StoredFile::link_by_bodies`]). By the bodies alone, a body moved
    /// into another component (a new component from bodies), which is in
    /// that component's `.smb` too, linked the history of the root, where
    /// the body was made, to the component it went to; then neither history
    /// was its component's, and every item of the design went into one
    /// component.
    fn link_histories(
        &mut self,
        items: &[ItemResult],
        threads: usize,
        share: &mitcad_import::Share,
    ) {
        let clock = Instant::now();
        let unlinked = || {
            self.history
                .iter()
                .filter(|&&h| self.blobs[h].component.is_none())
        };
        let named = f3d_links::named_rows(
            unlinked().map(|&h| (h, &self.blobs[h].ops)),
            items.iter().map(|item| (item.result, item.owner)),
        );
        if mitcad_import::tracing() {
            eprintln!(
                "import: [{:.2}] linking {} histories to their components starts: {} rows of a \
                 history and a component whose items name its operations",
                mitcad_import::trace_clock(),
                unlinked().count(),
                named.len()
            );
        }
        // Only where the items tell one blob from the others: the numbers
        // count per component, so components whose items name the same
        // numbers (every inserted part's base feature is its operation 3)
        // name every blob that has them alike, and the bodies settle those.
        let by_items = f3d_links::link_by_items(&named, &self.linked_components());
        drop(named);
        let by_items = self.link(by_items);
        let by_bodies = self.link_by_bodies(threads, share);
        if mitcad_import::tracing() {
            eprintln!(
                "import: [{:.2}] linking the histories ended in {:.2} s: {by_items} linked by the \
                 items, {by_bodies} by the bodies",
                mitcad_import::trace_clock(),
                clock.elapsed().as_secs_f64()
            );
        }
    }

    /// The components that have their history blob.
    fn linked_components(&self) -> HashSet<u64> {
        self.history
            .iter()
            .filter_map(|&h| self.blobs[h].component)
            .collect()
    }

    /// Links history blobs to the components found for them; how many.
    fn link(&mut self, found: f3d_links::Links) -> usize {
        for &(h, component) in &found.links {
            self.blobs[h].component = Some(component);
        }
        found.links.len()
    }

    /// [`StoredFile::link_histories`] by the bodies, for the blobs no
    /// owned item names (external dumps give no owners): most `.smbh`
    /// bodies are also in the `.smb`, as they are or as they were earlier
    /// in the history (ASM_FORMAT.md), so a history blob belongs to the
    /// component of the `.smb` blob that holds most of its bodies of any
    /// state. The bodies of every state of those blobs are converted for it
    /// (on up to `threads` threads at once), each only until its key is
    /// known: kept to the end, those of a design whose items link next to
    /// none of its thousands of histories were all of its history's bodies
    /// at once (mitcad#6090). How many blobs it linked.
    fn link_by_bodies(&mut self, threads: usize, share: &mitcad_import::Share) -> usize {
        let plain: Vec<(u64, HashSet<BodyKey>)> = self
            .plain
            .iter()
            .filter_map(|&b| {
                let component = self.blobs[b].component?;
                let bodies = &self.blobs[b].states[0].1;
                Some((
                    component,
                    bodies.iter().map(|&v| self.body_key(v)).collect(),
                ))
            })
            .collect();
        if plain.is_empty() {
            // (Nothing to link a history to.)
            return 0;
        }
        // The distinct bodies of the blobs left, each blob's together.
        let left: Vec<(usize, usize)> = self
            .history
            .iter()
            .filter(|&&h| self.blobs[h].component.is_none())
            .flat_map(|&h| {
                let states = self.blobs[h].states.iter();
                let mut variants: Vec<usize> =
                    states.flat_map(|(_, s)| s.iter().copied()).collect();
                variants.sort_unstable();
                variants.dedup();
                variants.into_iter().map(move |v| (h, v))
            })
            .collect();
        let mut histories: Vec<(usize, Vec<BodyKey>)> = Vec::new();
        mitcad_import::in_order_sharing(
            left.len(),
            threads,
            Some(share),
            |i| self.key_of_unconverted(left[i].1),
            |i, key| {
                let h = left[i].0;
                match histories.last_mut().filter(|(last, _)| *last == h) {
                    Some((_, keys)) => keys.push(key),
                    None => histories.push((h, vec![key])),
                }
            },
        );
        for (_, keys) in &mut histories {
            keys.sort_unstable();
            keys.dedup();
        }
        let taken = self.linked_components();
        let found = f3d_links::link_by_shared_bodies(&plain, &histories, &taken);
        self.link(found)
    }

    /// [`StoredFile::body_key`] of a history blob's variant, which stays
    /// unconverted when it was: its body is converted for the key and
    /// dropped. Whether it is large is told while the body is there
    /// ([`StoredFile::large`]).
    fn key_of_unconverted(&self, v: usize) -> BodyKey {
        let was_converted = self.converted(v).is_some();
        let key = self.body_key(v);
        if !was_converted {
            self.large(v);
            self.variants[v]
                .body
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
        }
        key
    }

    fn variant(&mut self, blob: usize, body: ConvertedBody) -> usize {
        self.variants.push(Variant {
            blob,
            record: body.record,
            step: 0,
            body: Mutex::new(Some(Arc::new(body))),
            large: OnceLock::new(),
        });
        self.variants.len() - 1
    }

    /// A variant of a history blob, its body converted or not yet.
    fn history_variant(&mut self, blob: usize, distinct: DistinctBody) -> usize {
        self.variants.push(Variant {
            blob,
            record: distinct.record,
            step: distinct.step,
            body: Mutex::new(distinct.body.map(Arc::new)),
            large: OnceLock::new(),
        });
        self.variants.len() - 1
    }

    /// The history blobs' states in the order of the timeline: each item
    /// whose result is an operation of the history moves the blobs that
    /// have it to the state after it. Operations no item names come one
    /// state each, those of a blob before the next named one, the rest at
    /// the end (components inserted from other designs bring a history of
    /// their own). False when no item names an operation.
    ///
    /// The state numbers count per component (mitcad#37: two components'
    /// histories both have an operation 3), so an item's number names the
    /// operation of the blob of the component that owns the item
    /// (`_f3d.component`) when that blob has it; else (a feature that
    /// changes another component's bodies) of the blobs that have the
    /// number and no item of their component names it, those whose bodies
    /// the operation changed (all when it changed none).
    fn merge_by_timeline(&mut self, items: &[ItemResult]) -> bool {
        let mut at: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
        for (h, &blob) in self.history.iter().enumerate() {
            for (&id, &s) in &self.blobs[blob].ops {
                at.entry(id).or_default().push((h, s));
            }
        }
        if !items.iter().any(|i| at.contains_key(&i.result)) {
            return false;
        }
        let owned_by = |item: &ItemResult, h: usize| {
            item.owner.is_some() && self.blobs[self.history[h]].component == item.owner
        };
        // The operations items name in their owners' blobs: another item
        // whose owner's blob lacks its number (a feature that changes
        // another component's bodies) does not take them.
        let claimed: HashSet<(usize, i64)> = items
            .iter()
            .flat_map(|item| {
                at.get(&item.result)
                    .into_iter()
                    .flatten()
                    .filter(|&&(h, _)| owned_by(item, h))
                    .map(|&(h, _)| (h, item.result))
            })
            .collect();
        let mut current = vec![0usize; self.history.len()];
        self.states.push(current.clone());
        // The operations an earlier item took (blob, number).
        let mut named: HashSet<(usize, i64)> = HashSet::new();
        // Per blob, the last operation an earlier item named.
        let mut last_named: Vec<Option<i64>> = vec![None; self.history.len()];
        for item in items {
            mitcad_reading::step();
            let (index, result) = (item.index, item.result);
            let Some(all) = at.get(&result) else {
                continue;
            };
            let blob_of = |h: usize| &self.blobs[self.history[h]];
            let owned: Vec<(usize, usize)> = all
                .iter()
                .copied()
                .filter(|&(h, _)| owned_by(item, h))
                .collect();
            // (The other blobs are looked at only for an item whose owner's
            // blob lacks its number: a low number is in every blob, and
            // most items have their own, mitcad#6090.)
            let targets = if owned.is_empty() {
                let free: Vec<(usize, usize)> = all
                    .iter()
                    .copied()
                    .filter(|&(h, _)| !claimed.contains(&(h, result)))
                    .collect();
                let changed: Vec<(usize, usize)> = free
                    .iter()
                    .copied()
                    .filter(|&(h, _)| blob_of(h).changed.contains(&result))
                    .collect();
                if free.len() > 1 && !changed.is_empty() {
                    changed
                } else if !free.is_empty() {
                    free
                } else {
                    all.clone()
                }
            } else {
                owned
            };
            let mut components: Vec<u64> = targets
                .iter()
                .filter_map(|&(h, _)| blob_of(h).component)
                .collect();
            components.sort_unstable();
            components.dedup();
            self.item_components.insert(index, components);
            if !targets
                .iter()
                .any(|&(h, _)| item_changed(&blob_of(h).changed, last_named[h], result))
            {
                self.unchanged_items.insert(index);
            }
            for &(h, _) in &targets {
                last_named[h] = Some(last_named[h].map_or(result, |n| n.max(result)));
            }
            // An item that names the operation an earlier item took has none
            // of its own (mitcad#343: a chamfer after a rounding, both naming
            // the rounding's operation; the chamfer's edges the file lost).
            if targets.iter().all(|&(h, _)| named.contains(&(h, result))) {
                self.shared_items.insert(index);
            }
            named.extend(targets.iter().map(|&(h, _)| (h, result)));
            let mut moved = false;
            let mut back = false;
            let begun = self.states.len() - 1;
            for &(h, s) in &targets {
                while current[h] + 1 < s {
                    current[h] += 1;
                    self.states.push(current.clone());
                }
                if current[h] < s {
                    current[h] = s;
                    moved = true;
                }
                back |= s < current[h];
            }
            if moved {
                self.states.push(current.clone());
            }
            if !back {
                self.item_states.insert(index, self.states.len() - 1);
                // Operations of its blob no item names right before its
                // own: maybe its own (mitcad#156).
                if targets.len() == 1 && self.states.len() - 1 > begun + 1 {
                    self.item_starts.insert(index, begun);
                }
            }
        }
        for h in 0..self.history.len() {
            let last = self.blobs[self.history[h]].states.len() - 1;
            while current[h] < last {
                current[h] += 1;
                self.states.push(current.clone());
            }
        }
        true
    }

    /// The history blobs' states in the order of their state numbers.
    fn merge(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let mut current = vec![0usize; self.history.len()];
        self.states.push(current.clone());
        let mut events: Vec<(i64, usize, usize)> = Vec::new();
        for (h, &blob) in self.history.iter().enumerate() {
            // A blob's own order wins over numbers that go back (a newest
            // state numbered 0).
            let mut last = i64::MIN;
            for (s, (time, _)) in self.blobs[blob].states.iter().enumerate().skip(1) {
                last = last.max(*time);
                events.push((last, h, s));
            }
        }
        events.sort();
        let mut i = 0;
        while i < events.len() {
            let time = events[i].0;
            while i < events.len() && events[i].0 == time {
                current[events[i].1] = events[i].2;
                i += 1;
            }
            self.states.push(current.clone());
        }
    }

    /// Whether the conversion of a variant lost faces: faces left out,
    /// broken topology, or a sheet where the stored design has a solid (a
    /// roll-back the history decoder does not complete). A body that is so
    /// in the stored design too makes its states unknown as well: it is
    /// mostly a solid of the file's that the conversion does not close, so a
    /// state without it would mislead (T1b tried that: the main body of a
    /// corpus design).
    fn lost_faces(&self, v: usize) -> bool {
        let body = self.body(v);
        let check = &body.check;
        // Edge ends up to 0.01 mm off their vertices (rolled-back B-spline
        // edges of some intermediate states) only widen the tolerances.
        let gaps = check.vertex_mismatches > 0 && check.max_vertex_gap > MAX_VERTEX_GAP;
        // (Faces and edges kept on unknown geometry are lost to the
        // builder.)
        if body.skipped_faces > 0
            || body.unknown_edges > 0
            || check.unpaired_coedges > 0
            || check.open_loops > 0
            || gaps
        {
            return true;
        }
        if body.body.is_solid() {
            return false;
        }
        let blob = &self.blobs[self.variants[v].blob];
        blob.states.last().is_some_and(|(_, last)| {
            last.iter()
                .any(|&w| self.variants[w].record == body.record && self.body(w).body.is_solid())
        })
    }

    /// The variants of a global state.
    fn state_variants(&self, index: usize) -> Vec<usize> {
        self.history
            .iter()
            .zip(&self.states[index])
            .flat_map(|(&blob, &s)| self.blobs[blob].states[s].1.iter().copied())
            .collect()
    }
}

/// A build this try claimed ([`Claim::Build`]): it ends when this is
/// dropped (also on a panic), with `given` for the other tries.
struct Claimed<'f> {
    file: &'f StoredFile,
    variant: usize,
    given: Option<SharedBuild>,
}

impl Drop for Claimed<'_> {
    fn drop(&mut self) {
        self.file.end_build(self.variant, self.given.take());
    }
}

/// The bodies of a document of an .f3d or .f3z file for one try of its
/// import: the file's bodies ([`StoredFile`], shared by the tries) built
/// with OCCT as the try asks for them.
pub struct F3dGeometry {
    file: Arc<StoredFile>,
    /// Per variant, its shape once built (None inside: it did not build).
    built: Vec<Option<Option<SharedPtr<Shape>>>>,
    /// Per mesh body of the file, whether the replay took it
    /// ([`StoredGeometry::take_meshes`], mitcad#1366).
    meshes_taken: Vec<bool>,
}

impl F3dGeometry {
    pub fn new(file: Arc<StoredFile>) -> Self {
        let built = vec![None; file.variants.len()];
        let meshes_taken = vec![false; file.meshes.len()];
        Self {
            file,
            built,
            meshes_taken,
        }
    }

    /// The shape of a variant: built once by this try, or by another one
    /// ([`StoredFile::claim`], mitcad#82); None when it does not build.
    fn build(&mut self, variant: usize) -> Option<SharedPtr<Shape>> {
        if let Some(built) = &self.built[variant] {
            return built.clone();
        }
        let file = Arc::clone(&self.file);
        // (Not built ahead again once this try has taken it.)
        file.ahead
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|&v| v != variant);
        let shape = match file.claim(variant) {
            Claim::Build => {
                let mut claimed = Claimed {
                    file: &file,
                    variant,
                    given: None,
                };
                let shape = self.heal(variant);
                // Given up meanwhile: the next try waits for this build
                // rather than making its own (what it made is the same).
                if mitcad_import::abandoned() {
                    claimed.given = match &shape {
                        Some(s) => brep_data(s)
                            .ok()
                            .map(|data| SharedBuild::Given(Some(Arc::new(data)))),
                        None => Some(SharedBuild::Given(None)),
                    };
                }
                shape
            }
            Claim::Given(Some(data)) => {
                let shape = f3d_read_body(&data);
                self.trace_body(variant, "read from the build of a try given up");
                if shape.is_null() {
                    self.heal(variant)
                } else {
                    Some(shape)
                }
            }
            Claim::Given(None) => None,
            Claim::Ready(shape) => {
                self.trace_body(variant, "built ahead");
                shape
            }
        };
        self.built[variant] = Some(shape.clone());
        shape
    }

    /// Builds the shape of a variant from the file's data with OCCT.
    fn heal(&self, variant: usize) -> Option<SharedPtr<Shape>> {
        self.file.heal(variant)
    }

    /// Traces what happened to a variant's body (`MITCAD_IMPORT_TRACE`).
    fn trace_body(&self, variant: usize, what: &str) {
        trace_body(&self.file, variant, what);
    }

    /// The bodies of variants that build, with the number of those that do
    /// not (or lost faces in the conversion).
    fn bodies(&mut self, variants: &[usize]) -> (Vec<StoredBody<SharedPtr<Shape>>>, usize) {
        let mut broken = 0;
        let mut bodies = Vec::new();
        for &v in variants {
            // Building a large state's hundreds of bodies takes minutes, a
            // kernel call each: the watchdog sees them (mitcad#82). A try it
            // gave up builds no more (what it makes is dropped).
            mitcad_import::tick();
            if mitcad_import::abandoned() {
                broken += 1;
                continue;
            }
            let Some(shape) = self.build(v) else {
                broken += 1;
                continue;
            };
            let file = &self.file;
            let variant = &file.variants[v];
            if file.lost_faces(v) {
                broken += 1;
                trace_lost_faces(file, v);
            }
            let blob = &file.blobs[variant.blob];
            let name = blob.entry.rsplit('/').next().unwrap_or(&blob.entry);
            bodies.push(StoredBody {
                shape,
                name: None,
                source: format!("{name}#{}", variant.record),
                component: blob.component,
                id: Some(v as u64),
                // (A body keeps its record through the rolled-back states
                // of its blob, also where an operation changed it.)
                lineage: Some(((variant.blob as u64) << 32) | variant.record as u64),
            });
        }
        (bodies, broken)
    }
}

/// Traces what happened to a variant's body (`MITCAD_IMPORT_TRACE`).
fn trace_body(file: &StoredFile, variant: usize, what: &str) {
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_none() {
        return;
    }
    let v = &file.variants[variant];
    let entry = &file.blobs[v.blob].entry;
    eprintln!(
        "import: body {}#{} ({} faces) {what}",
        entry.rsplit('/').next().unwrap_or(entry),
        v.record,
        file.body(variant).body.faces.len()
    );
}

/// Traces why a variant's body counts as having lost faces in the
/// conversion (`MITCAD_IMPORT_TRACE`; mitcad#3992).
fn trace_lost_faces(file: &StoredFile, variant: usize) {
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_none() {
        return;
    }
    let v = &file.variants[variant];
    let entry = &file.blobs[v.blob].entry;
    let body = file.body(variant);
    let c = &body.check;
    eprintln!(
        "import: body {}#{} ({} faces) lost faces in the conversion: {} skipped faces, {} \
         unknown edges, {} unpaired coedges, {} open loops, {} vertex gaps (largest {:.2e} mm), \
         solid {}, {} free edges; issues {:?}; check {:?}",
        entry.rsplit('/').next().unwrap_or(entry),
        v.record,
        body.body.faces.len(),
        body.skipped_faces,
        body.unknown_edges,
        c.unpaired_coedges,
        c.open_loops,
        c.vertex_mismatches,
        c.max_vertex_gap,
        body.body.is_solid(),
        c.free_edges,
        body.issues.iter().take(6).collect::<Vec<_>>(),
        c.messages.iter().take(6).collect::<Vec<_>>(),
    );
}

impl StoredFile {
    /// Builds the shape of a variant from the file's data with OCCT.
    fn heal(&self, variant: usize) -> Option<SharedPtr<Shape>> {
        let file = self;
        let v = &file.variants[variant];
        let blob = &file.blobs[v.blob];
        let source = Source {
            document: &file.document,
            blob: &blob.entry,
            asm_version: &blob.asm_version,
            history: !file.plain.contains(&v.blob),
            history_step: 0,
        };
        let data = to_ffi(&source, &self.body(variant));
        // (Before the clock: waiting for the base is not this build's.)
        let base = self.base_build(variant);
        let clock = Instant::now();
        BUILD_PROGRESS.with(|p| p.set(Some((clock, 0.0))));
        // A build longer than the hang limit that returns, for the tests
        // (mitcad#82): the file's first body takes 1.5 s, without progress.
        if variant == 0 && std::env::var_os("MITCAD_IMPORT_STALL").is_some_and(|s| s == "slow") {
            std::thread::sleep(Duration::from_millis(1500));
        }
        let (shape, how) = self.build_reusing(variant, &data, base.as_ref());
        let seconds = clock.elapsed().as_secs_f64();
        let still = BUILD_PROGRESS
            .with(Cell::take)
            .map_or(seconds, |(last, longest)| {
                longest.max(last.elapsed().as_secs_f64())
            });
        if seconds >= 1.0 || !how.is_empty() {
            trace_body(
                self,
                variant,
                &format!("built in {seconds:.2} s, at most {still:.2} s without progress{how}"),
            );
        }
        shape
    }

    /// What the build of the base of `variant` ([`StoredFile::bases`])
    /// kept for it (None: it has no base, or its base's build kept
    /// nothing). Waits while another thread builds the base (ticking as
    /// [`StoredFile::claim`] does), and builds the base itself when no
    /// build of it kept anything for its heirs yet or any more (a state
    /// the replay skipped, or one released): the base is the same whatever
    /// the order of the builds, so the body is too (mitcad#243).
    fn base_build(&self, variant: usize) -> Option<SharedPtr<F3dBuilt>> {
        let base = self.base(variant)?;
        let mut builds = self
            .builds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            // (Under `builds`: a build records what it kept before it
            // ends there.)
            if let Some(kept) = self
                .healed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&base)
            {
                return kept.clone();
            }
            match builds.get(&base) {
                Some(SharedBuild::InProgress) => {
                    let ticks = BUILD_TICKS.load(Ordering::Relaxed);
                    builds = self
                        .build_ended
                        .wait_timeout(builds, Duration::from_millis(100))
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .0;
                    if BUILD_TICKS.load(Ordering::Relaxed) != ticks {
                        mitcad_import::tick();
                    }
                }
                Some(_) => {
                    // Built and handed on, but what it kept went with its
                    // heirs' builds: built again for what it keeps.
                    drop(builds);
                    trace_body(self, base, "built again as the base of the next state");
                    let _ = self.heal(base);
                    builds = self
                        .builds
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
                None => {
                    // Not built yet: built here, and handed on as a body
                    // built ahead in case the replay asks for it.
                    builds.insert(base, SharedBuild::InProgress);
                    drop(builds);
                    trace_body(self, base, "built as the base of the next state");
                    let mut claimed = Claimed {
                        file: self,
                        variant: base,
                        given: None,
                    };
                    claimed.given = Some(SharedBuild::Ready(self.heal(base)));
                    drop(claimed);
                    builds = self
                        .builds
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }
        }
    }

    /// Builds a body (`variant`) from its B-rep data with the faces it
    /// shares with its base's build (`base`) as healed there (mitcad#181),
    /// keeping what its heirs' builds take from it
    /// ([`StoredFile::healed`]); the shape and, for the trace, how many
    /// faces were taken (or why none) and whether it was kept. As
    /// [`build_stored_body`] when an allocation failed.
    fn build_reusing(
        &self,
        variant: usize,
        data: &crate::brep_import::ffi::BrepBodyData,
        base: Option<&SharedPtr<F3dBuilt>>,
    ) -> (Option<SharedPtr<Shape>>, String) {
        let mut bases = f3d_bases();
        if let Some(base) = base {
            f3d_bases_add(bases.pin_mut(), base);
        }
        let keep = self.has_heirs(variant);
        let built = match f3d_build_body_from(data, &bases, keep) {
            Ok(built) => Some(built),
            Err(e) => {
                if let Some(progress) = mitcad_import::current_progress() {
                    progress.low_memory(&format!(
                        "{} ({})",
                        e.what(),
                        crate::memory::memory_use().describe()
                    ));
                }
                None
            }
        };
        let built = built.filter(|b| b.as_ref().is_some_and(|b| !f3d_built_shape(b).is_null()));
        let kept = built
            .as_ref()
            .filter(|b| b.as_ref().is_some_and(f3d_built_kept))
            .cloned();
        self.record_build(variant, keep.then_some(kept.clone()));
        let Some(b) = built.as_ref().and_then(|b| b.as_ref()) else {
            return (None, String::new());
        };
        let shape = f3d_built_shape(b);
        let reused = f3d_built_reused(b);
        let note = f3d_built_note(b);
        let mut how = String::new();
        if reused > 0 {
            how.push_str(&format!(", {reused} faces as healed in another state"));
        }
        if !note.is_empty() {
            how.push_str(&format!(", {note}"));
        }
        if kept.is_some() {
            how.push_str(", kept for the next state");
        }
        (Some(shape), how)
    }

    /// Records the build of `variant`: what it kept for its heirs (`kept`;
    /// None when it has none), and that its base's build is no longer
    /// needed when this was the base's only heir.
    fn record_build(&self, variant: usize, kept: Option<Option<SharedPtr<F3dBuilt>>>) {
        // (Told before the lock: telling whether another heir is large may
        // convert its first faces.)
        let only_heir_of = self.base(variant).filter(|&base| {
            !self.any_large(self.heirs[base].iter().copied().filter(|&h| h != variant))
        });
        let mut healed = self
            .healed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(kept) = kept {
            healed.insert(variant, kept);
        }
        if let Some(base) = only_heir_of {
            healed.remove(&base);
        }
    }
}

/// Builds a body of the file from its B-rep data with OCCT
/// (`f3d_build_body`); None when it does not build. When an allocation
/// failed meanwhile (mitcad#132, also one OCCT's healing or checker caught
/// inside), the import running on this thread is low on memory.
pub(crate) fn build_stored_body(
    data: &crate::brep_import::ffi::BrepBodyData,
) -> Option<SharedPtr<Shape>> {
    match f3d_build_body(data) {
        Ok(shape) => (!shape.is_null()).then_some(shape),
        Err(e) => {
            if let Some(progress) = mitcad_import::current_progress() {
                progress.low_memory(&format!(
                    "{} ({})",
                    e.what(),
                    crate::memory::memory_use().describe()
                ));
            }
            None
        }
    }
}

// Large bodies healed while the file is read (mitcad#245).

/// The faces of all bodies healed while the file is read: the shapes wait
/// for the replay in memory.
const EARLY_FACES: usize = 100_000;

/// The builds of a file's bodies ([`StoredFile::builds`],
/// [`StoredFile::build_ended`], [`StoredFile::healed`]), shared with the
/// threads healing bodies while the file is read.
#[derive(Clone)]
struct Room {
    builds: Arc<Mutex<HashMap<usize, SharedBuild>>>,
    build_ended: Arc<Condvar>,
    healed: Arc<Mutex<HashMap<usize, Option<SharedPtr<F3dBuilt>>>>>,
}

impl Room {
    /// Hands a body healed while the file was read to the replay as the
    /// build of `variant` (as a build ahead's, with what it kept for its
    /// heirs when `keep`); one that did not build is left to the replay.
    fn hand_over(&self, variant: usize, keep: bool, built: Option<SharedPtr<F3dBuilt>>) {
        let shape = built
            .as_ref()
            .and_then(|b| b.as_ref())
            .map(f3d_built_shape)
            .filter(|s| !s.is_null());
        // (What it kept first, as a build records it before it ends.)
        if keep && shape.is_some() {
            let kept = built.filter(|b| b.as_ref().is_some_and(f3d_built_kept));
            self.healed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(variant, kept);
        }
        let mut builds = self
            .builds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match shape {
            Some(shape) => builds.insert(variant, SharedBuild::Ready(Some(shape))),
            None => builds.remove(&variant),
        };
        drop(builds);
        self.build_ended.notify_all();
    }
}

/// Where a body healed while the file is read stands ([`EarlyBuild`]).
enum EarlyState {
    /// Being healed; its variant not known yet.
    Healing,
    /// Being healed for the variant (marked in progress in the builds).
    Wanted { variant: usize, keep: bool },
    /// Healed (None: it did not build); its variant not known yet.
    Healed(Option<SharedPtr<F3dBuilt>>),
    /// Not wanted (or handed over).
    Unwanted,
}

/// A large body of a blob's oldest state with bodies, healed on a thread of
/// its own while the rest of the file is read and handed to the replay as a
/// body built ahead: the replay's first item asks for it, and healing the
/// large bodies of a design took the first item as long as reading the
/// whole file. It is built from the same data as the replay would build it
/// (no base: no older state has the body), so the body is the same. So is a
/// large body without a base of the states the replay asks for first
/// ([`StoredFile::heal_first_asked`], mitcad#676).
struct EarlyBuild {
    record: usize,
    top_level: bool,
    issues: Vec<String>,
    skipped_faces: usize,
    state: Mutex<EarlyState>,
}

impl EarlyBuild {
    fn lock(&self) -> std::sync::MutexGuard<'_, EarlyState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether `body` (the variant's) is the body this healed: the
    /// conversion of the same state gives the same body; the rest of the
    /// data built from must be the same too.
    fn matches(&self, body: &ConvertedBody) -> bool {
        body.record == self.record
            && body.top_level == self.top_level
            && body.issues == self.issues
            && body.skipped_faces == self.skipped_faces
    }

    /// The healing ended (`built`).
    fn healed(&self, built: Option<SharedPtr<F3dBuilt>>, room: &Room) {
        let mut state = self.lock();
        match std::mem::replace(&mut *state, EarlyState::Unwanted) {
            EarlyState::Healing => *state = EarlyState::Healed(built),
            EarlyState::Wanted { variant, keep } => {
                drop(state);
                room.hand_over(variant, keep, built);
            }
            EarlyState::Healed(_) | EarlyState::Unwanted => {}
        }
    }

    /// The body is the build of `variant`: handed over when healed, and
    /// marked in progress until then (a try asking for it waits).
    fn want(&self, variant: usize, keep: bool, room: &Room) {
        let mut state = self.lock();
        match std::mem::replace(&mut *state, EarlyState::Unwanted) {
            EarlyState::Healing => {
                room.builds
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(variant, SharedBuild::InProgress);
                *state = EarlyState::Wanted { variant, keep };
            }
            EarlyState::Healed(built) => {
                drop(state);
                room.hand_over(variant, keep, built);
            }
            EarlyState::Wanted { .. } | EarlyState::Unwanted => {}
        }
    }

    /// The body is no build's: dropped once healed.
    fn unwanted(&self) {
        *self.lock() = EarlyState::Unwanted;
    }
}

/// The bodies healed while a file is read ([`StoredFile::new`]).
struct Early {
    /// The converting threads the healing leaves ([`mitcad_import::Share::take`]).
    keep: usize,
    /// The faces that may still be healed ([`EARLY_FACES`]).
    faces_left: usize,
    /// Those healing, by variant.
    builds: Vec<(usize, Arc<EarlyBuild>)>,
}

impl Early {
    /// Starts healing the large `bodies` of a blob's oldest state with
    /// bodies, largest first, each on a thread taken from the converting
    /// ones (`share`) while enough are left; the healings, by the index of
    /// their body.
    fn start(
        &mut self,
        room: &Room,
        source: &Source,
        bodies: &[ConvertedBody],
        share: &Arc<mitcad_import::Share>,
    ) -> Vec<(usize, Arc<EarlyBuild>)> {
        let mut large: Vec<usize> = (0..bodies.len())
            .filter(|&i| bodies[i].body.faces.len() >= EARLY_MIN_FACES)
            .collect();
        large.sort_by_key(|&i| std::cmp::Reverse(bodies[i].body.faces.len()));
        let mut started = Vec::new();
        for i in large {
            match self.start_one(room, source, &bodies[i], share) {
                Started::Healing(build) => started.push((i, build)),
                Started::Skipped => {}
                Started::NoThread => break,
            }
        }
        started
    }

    /// Starts healing `body` on a thread taken from the converting ones
    /// (`share`) when its faces fit in what is left of [`EARLY_FACES`] and
    /// a thread is left.
    fn start_one(
        &mut self,
        room: &Room,
        source: &Source,
        body: &ConvertedBody,
        share: &Arc<mitcad_import::Share>,
    ) -> Started {
        let faces = body.body.faces.len();
        if faces > self.faces_left {
            return Started::Skipped;
        }
        let Some(taken) = share.take(self.keep) else {
            return Started::NoThread;
        };
        let build = Arc::new(EarlyBuild {
            record: body.record,
            top_level: body.top_level,
            issues: body.issues.clone(),
            skipped_faces: body.skipped_faces,
            state: Mutex::new(EarlyState::Healing),
        });
        let data = to_ffi(source, body);
        let name = format!(
            "{}#{} ({faces} faces)",
            source.blob.rsplit('/').next().unwrap_or(source.blob),
            body.record
        );
        let (healing, room) = (Arc::clone(&build), room.clone());
        let counted = BuildingAhead::new();
        // (Its healing ends when the file's reading is stopped, which waits
        // for it, mitcad#6090.)
        let reading = mitcad_reading::current();
        let thread = std::thread::Builder::new()
            .name("mitcad-import-bodies".to_owned())
            .stack_size(mitcad_import::WORKER_STACK)
            .spawn(move || {
                let _reading = mitcad_reading::enter(reading);
                let _counted = counted;
                crate::kernel::exchange::ffi::catch_occt_crashes();
                let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    heal_early(&data, &name)
                }))
                .ok()
                .flatten();
                drop(taken);
                healing.healed(built, &room);
            });
        if thread.is_err() {
            return Started::Skipped;
        }
        self.faces_left -= faces;
        Started::Healing(build)
    }
}

/// Whether [`Early::start_one`] started healing a body.
enum Started {
    Healing(Arc<EarlyBuild>),
    /// Not started: its faces do not fit in what is left of
    /// [`EARLY_FACES`], or its thread did not start.
    Skipped,
    /// No thread is left.
    NoThread,
}

/// Heals a body from its data as the replay's build of it would (no base;
/// keeping what its heirs take, which leaves the body the same), measured
/// as a body built ahead; None when it does not build or an allocation
/// failed (the replay then builds it).
fn heal_early(
    data: &crate::brep_import::ffi::BrepBodyData,
    name: &str,
) -> Option<SharedPtr<F3dBuilt>> {
    let clock = Instant::now();
    BUILD_PROGRESS.with(|p| p.set(Some((clock, 0.0))));
    let built = f3d_build_body_from(data, &f3d_bases(), true).ok()?;
    let shape = built
        .as_ref()
        .map(f3d_built_shape)
        .filter(|s| !s.is_null())?;
    if let Some(s) = shape.as_ref() {
        // (The shape keeps its measures for the replay.)
        let _ = crate::kernel::query::ffi::mass_properties(s);
    }
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
        let seconds = clock.elapsed().as_secs_f64();
        let still = BUILD_PROGRESS
            .with(Cell::take)
            .map_or(seconds, |(last, longest)| {
                longest.max(last.elapsed().as_secs_f64())
            });
        let note = built.as_ref().map(f3d_built_note).unwrap_or_default();
        eprintln!(
            "import: body {name} healed while the file was read in {seconds:.2} s, \
             at most {still:.2} s without progress{}{note}",
            if note.is_empty() { "" } else { ", " }
        );
    }
    Some(built)
}

impl StoredFile {
    /// What the threads healing bodies share with the replay's builds.
    fn room(&self) -> Room {
        Room {
            builds: Arc::clone(&self.builds),
            build_ended: Arc::clone(&self.build_ended),
            healed: Arc::clone(&self.healed),
        }
    }

    /// Gives the bodies healed while the file was read to their variants
    /// (once the bases and heirs are known): the body of a variant without
    /// a base built from the same data; any other is dropped.
    fn take_early(&self, early: Early) {
        let room = self.room();
        for (variant, build) in early.builds {
            if self.base(variant).is_none() && build.matches(&self.body(variant)) {
                build.want(variant, self.has_heirs(variant), &room);
            } else {
                build.unwanted();
            }
        }
    }
}

// The history's bodies built ahead of the replay (mitcad#103), STATES_AHEAD
// (`mitcad_import::f3d_stored`) after the one the replay asks for.

/// Threads building bodies ahead that still run (counted in
/// [`abandoned_imports`]: the process must not run its static destructors
/// under them).
static BUILDING_AHEAD: AtomicUsize = AtomicUsize::new(0);

/// Counts a thread in [`BUILDING_AHEAD`] until dropped.
struct BuildingAhead;

impl BuildingAhead {
    fn new() -> Self {
        BUILDING_AHEAD.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for BuildingAhead {
    fn drop(&mut self) {
        BUILDING_AHEAD.fetch_sub(1, Ordering::SeqCst);
    }
}

impl StoredFile {
    /// Claims `variant` for a build ahead: false when it is built or being
    /// built already.
    fn claim_ahead(&self, variant: usize) -> bool {
        let mut builds = self
            .builds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if builds.contains_key(&variant) {
            return false;
        }
        builds.insert(variant, SharedBuild::InProgress);
        true
    }

    /// Builds the bodies queued in [`StoredFile::ahead`] while the import
    /// has a thread for it ([`mitcad_import::Progress::helper`]), each
    /// measured as the replay measures it (the shape keeps what it
    /// measured): what the replay then asks for is there.
    fn build_queued(self: &Arc<Self>, progress: &Arc<mitcad_import::Progress>) {
        // (A thread per body queued at most; those running take some.)
        let queued = self
            .ahead
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len();
        for _ in 0..queued {
            let Some(helper) = progress.helper() else {
                return;
            };
            let (file, progress_owned) = (Arc::clone(self), Arc::clone(progress));
            let counted = BuildingAhead::new();
            let started = std::thread::Builder::new()
                .name("mitcad-import-bodies".to_owned())
                .stack_size(mitcad_import::WORKER_STACK)
                .spawn(move || {
                    let _counted = counted;
                    let _helper = helper;
                    crate::kernel::exchange::ffi::catch_occt_crashes();
                    // Its builds' progress is the import's (the watchdog's).
                    let _ticking = mitcad_import::Ticking::new(Some(Arc::clone(&progress_owned)));
                    file.build_ahead_loop(&progress_owned);
                });
            if started.is_err() {
                return;
            }
        }
    }

    /// A thread's builds ahead, until the queue is empty or the import
    /// needs the memory or was given up.
    fn build_ahead_loop(&self, progress: &mitcad_import::Progress) {
        loop {
            if progress.abandoned()
                || progress.is_memory_low()
                || progress.memory_share() >= AHEAD_BODIES_MEMORY
            {
                return;
            }
            let next = self
                .ahead
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front();
            let Some(variant) = next else {
                return;
            };
            if !self.claim_ahead(variant) {
                continue;
            }
            let mut claimed = Claimed {
                file: self,
                variant,
                given: None,
            };
            let shape = self.heal(variant);
            if let Some(s) = shape.as_ref().and_then(|s| s.as_ref()) {
                // (The shape keeps its measures for the replay.)
                let _ = crate::kernel::query::ffi::mass_properties(s);
            }
            claimed.given = Some(SharedBuild::Ready(shape));
        }
    }

    /// Drops the bodies built ahead that no try took, except `kept`.
    fn release_ahead(&self, kept: &[bool]) {
        let mut builds = self
            .builds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        builds.retain(|&v, b| !matches!(b, SharedBuild::Ready(_)) || kept.get(v) == Some(&true));
    }
}

/// The share of the tightest memory limit above which no bodies are built
/// ahead, as for definitions evaluated ahead (`mitcad_import`'s helpers).
const AHEAD_BODIES_MEMORY: f64 = 0.5;

impl F3dGeometry {
    /// Builds the bodies of the states after `state` that this try has not
    /// built yet on threads of the import's budget (mitcad#103): the
    /// replay asks for them next, and building a large body takes seconds
    /// to minutes. The bodies are the same as when the replay builds them.
    fn build_ahead(&self, state: usize) {
        let Some(progress) = mitcad_import::current_progress() else {
            return;
        };
        let file = &self.file;
        let last = file.states.len();
        {
            let mut queue = file
                .ahead
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // (The states the replay asks for by the timeline: those
            // between, such as a pattern's copies, it mostly skips.)
            let next = (state + 1..last).filter(|&s| file.anchors.get(s) != Some(&false));
            for s in next.take(STATES_AHEAD) {
                for v in file.state_variants(s) {
                    if self.built[v].is_none() && !queue.contains(&v) {
                        queue.push_back(v);
                    }
                }
            }
        }
        file.build_queued(&progress);
    }

    /// Builds the bodies of `variants`, which the replay waits for now, on
    /// threads of the import's budget beside this one, before those of
    /// [`F3dGeometry::build_ahead`] (mitcad#6827): once the time limit is
    /// over, the rest of a large assembly comes in as its last state's
    /// thousands of bodies, and healing them one after another took
    /// minutes. The bodies are the same as when this thread builds them.
    fn build_beside(&self, variants: &[usize]) {
        let Some(progress) = mitcad_import::current_progress() else {
            return;
        };
        let unbuilt: Vec<usize> = variants
            .iter()
            .copied()
            .filter(|&v| self.built[v].is_none())
            .collect();
        // (This thread starts with the first.)
        let Some(others) = unbuilt.get(1..).filter(|o| !o.is_empty()) else {
            return;
        };
        {
            let wanted: HashSet<usize> = unbuilt.iter().copied().collect();
            let mut queue = self
                .file
                .ahead
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            queue.retain(|v| !wanted.contains(v));
            for &v in others.iter().rev() {
                queue.push_front(v);
            }
        }
        self.file.build_queued(&progress);
    }
}

impl StoredGeometry<SharedPtr<Shape>> for F3dGeometry {
    fn state_count(&mut self) -> usize {
        self.file.states.len()
    }

    fn item_state(&mut self, index: i64) -> Option<usize> {
        self.file.item_states.get(&index).copied()
    }

    fn item_components(&mut self, index: i64) -> Option<Vec<u64>> {
        self.file
            .item_components
            .get(&index)
            .filter(|c| !c.is_empty())
            .cloned()
    }

    fn component_names(&mut self) -> HashMap<u64, String> {
        self.file.component_names.clone()
    }

    fn item_unchanged(&mut self, index: i64) -> bool {
        self.file.unchanged_items.contains(&index)
    }

    fn item_start(&mut self, index: i64) -> Option<usize> {
        self.file.item_starts.get(&index).copied()
    }

    fn item_shares_operation(&mut self, index: i64) -> bool {
        self.file.shared_items.contains(&index)
    }

    fn history_components(&mut self) -> Option<HashSet<u64>> {
        // (Without a history the stored design's blobs name theirs.)
        let file = &self.file;
        (!file.history.is_empty()).then(|| {
            file.history
                .iter()
                .filter_map(|&h| file.blobs[h].component)
                .collect()
        })
    }

    /// The shapes built for bodies only the states before `state` have,
    /// and those bodies' conversions to the neutral model (mitcad#5976,
    /// [`StoredFile::release_converted`]); the bodies of the stored design
    /// stay.
    fn release_before(&mut self, state: usize) {
        let file = &self.file;
        let mut kept = vec![false; file.variants.len()];
        for s in state..file.states.len() {
            for v in file.state_variants(s) {
                kept[v] = true;
            }
        }
        for &b in &file.plain {
            for &v in &file.blobs[b].states[0].1 {
                kept[v] = true;
            }
        }
        file.release_ahead(&kept);
        // What builds kept for heirs no later state has goes too (an heir
        // asked for again builds its base again, mitcad#243).
        // (Told before the lock: telling whether an heir is large may
        // convert its first faces.)
        let held: Vec<usize> = file
            .healed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .keys()
            .copied()
            .collect();
        let gone: HashSet<usize> = held
            .into_iter()
            .filter(|&b| !file.any_large(file.heirs[b].iter().copied().filter(|&h| kept[h])))
            .collect();
        file.healed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|b, _| !gone.contains(b));
        // Their conversions go too: converted again from the history if a
        // state before is asked for again (a retry from the state before an
        // item, another try).
        let converted = file.release_converted(&kept);
        if converted > 0 && std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            eprintln!(
                "import: {converted} converted bodies of the history states before state {state} \
                 released"
            );
        }
        // (A body that did not build is not tried again.)
        for (built, kept) in self.built.iter_mut().zip(kept) {
            if !kept && matches!(built, Some(Some(_))) {
                *built = None;
            }
        }
    }

    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<SharedPtr<Shape>>>, String> {
        if index >= self.file.states.len() {
            return Err(format!("there is no history state {index}"));
        }
        let variants = self.file.state_variants(index);
        self.build_beside(&variants);
        self.build_ahead(index);
        match self.bodies(&variants) {
            (bodies, 0) => Ok(bodies),
            (_, broken) => Err(format!(
                "{broken} of the bodies of history state {index} could not be rebuilt"
            )),
        }
    }

    /// The last history state's bodies (those that build) and the bodies
    /// of components stored only in `.smb` blobs; without a history, the
    /// `.smb` blobs' top-level bodies. (With a history the `.smb` blobs of
    /// components with a history also hold bodies that are not the
    /// design's, such as feature tools and sketch faces; a component
    /// without one has no features, so its `.smb` holds its bodies.)
    fn final_bodies(&mut self) -> Result<Vec<StoredBody<SharedPtr<Shape>>>, String> {
        let file = &self.file;
        let variants = match file.states.len().checked_sub(1) {
            Some(last) => {
                let mut variants = file.state_variants(last);
                variants.extend(file.history_less_bodies(&variants));
                variants
            }
            None => file
                .plain
                .iter()
                .flat_map(|&b| file.blobs[b].states[0].1.iter().copied())
                .collect(),
        };
        self.build_beside(&variants);
        Ok(self.bodies(&variants).0)
    }

    // Mesh bodies (mitcad#1366).
    fn take_meshes(&mut self, feature: Option<u64>) -> Vec<mitcad_import::StoredMesh> {
        let meshes = &self.file.meshes;
        self.meshes_taken.resize(meshes.len(), false);
        let mut out = Vec::new();
        for (mesh, taken) in meshes.iter().zip(self.meshes_taken.iter_mut()) {
            if !*taken && (feature.is_none() || mesh.feature == feature) {
                *taken = true;
                out.push(mesh.clone());
            }
        }
        out
    }

    // Stored copies of bodies (mitcad#4069) and of faces (mitcad#4225, the
    // bodies below a blob's top level that inputs name).
    fn stored_copy(&mut self, source: &str) -> Option<StoredBody<SharedPtr<Shape>>> {
        let (entry, record) = source.rsplit_once('#')?;
        let record: usize = record.parse().ok()?;
        let file = &self.file;
        let in_blob = |v: &usize| {
            let e = &file.blobs[file.variants[*v].blob].entry;
            e.rsplit('/').next().unwrap_or(e) == entry
        };
        let variant = file
            .plain
            .iter()
            .flat_map(|&b| file.blobs[b].states[0].1.iter().copied())
            .chain(file.copies.iter().copied())
            .filter(in_blob)
            .find(|&v| file.variants[v].record == record)?;
        let (mut bodies, _) = self.bodies(&[variant]);
        bodies.pop()
    }

    // Flat patterns (mitcad#4318).
    fn flat_patterns(&mut self) -> usize {
        self.file.flat_patterns
    }
}

/// The mesh bodies of one document, for the import of the stored bodies
/// without the timeline (`import_f3d`, mitcad#1376).
pub(crate) struct DocumentMeshes {
    /// The document's name in an `.f3z` package; empty for an `.f3d` file.
    pub document: String,
    /// Its mesh bodies, placed as the timeline import's ([`read_meshes`]).
    pub meshes: Vec<mitcad_import::StoredMesh>,
    /// The materials and appearances its design names
    /// (`_f3d.appearance`, the mesh bodies' in `meshes`).
    pub appearance: Option<mitcad_dump::AppearanceData>,
}

/// The mesh bodies of an `.f3d` file, or of each document of an `.f3z`
/// package, with the materials and appearances their designs name
/// (mitcad#1376): the design streams are decoded only for a document that
/// has mesh containers.
pub(crate) fn file_meshes(path: &str) -> Result<Vec<DocumentMeshes>, String> {
    let file = F3dFile::open(std::path::Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    let nested = file.documents();
    if nested.is_empty() {
        return Ok(document_meshes(String::new(), &file).into_iter().collect());
    }
    let mut out = Vec::new();
    for name in nested {
        let doc = file
            .open_document(&name)
            .map_err(|e| format!("{name}: {e}"))?;
        out.extend(document_meshes(name, &doc));
    }
    Ok(out)
}

/// A document's mesh bodies; none when it has no mesh containers. A
/// design that does not decode places none of them (each is then a
/// reason, as in the timeline import).
fn document_meshes(document: String, doc: &F3dFile) -> Option<DocumentMeshes> {
    if doc.mesh_entries().is_empty() {
        return None;
    }
    let label = if document.is_empty() {
        "design"
    } else {
        document.as_str()
    };
    let mut dump = mitcad_f3d_design::decode_streams(doc, label)
        .ok()
        .and_then(|d| d.dump);
    let meshes = read_meshes(doc, dump.as_ref());
    let appearance = dump
        .as_mut()
        .and_then(|d| d.f3d.as_mut())
        .and_then(|f| f.appearance.take());
    Some(DocumentMeshes {
        document,
        meshes,
        appearance,
    })
}

/// The JSON of the `import_f3d` command with the timeline.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineOptions {
    /// The document of an .f3z package to import (its label or a prefix of
    /// it); when left out, the root design its `Manifest.json` names, else
    /// the one with the longest timeline.
    #[serde(default)]
    pub design: Option<String>,
    /// A dump (JSON, SCHEMA.md) to replay instead of the file's own streams;
    /// the file still gives the bodies.
    #[serde(default)]
    pub dump: Option<String>,
    /// Do not use the file's ASM history (`mitcad_import::Options::verify`
    /// off; mitcad#5206). This turns off more than the checks of the replay
    /// against the history's states: the history is also what chooses the
    /// profiles, edges and bodies the decoded definitions leave open
    /// (core/import/docs/f3d-history.md), and what gives a failing item its
    /// own state's bodies as a fallback (without it, the file's final
    /// bodies stand in from that item on). Without it, every item takes
    /// its definition as decoded (an extrude the profiles as decoded; a
    /// chamfer or fillet whose edges the decoder cannot find in the replay
    /// fails), so the replay may differ from the file; the report says the
    /// history was not used. The final comparison of the bodies still runs
    /// (that is `no_compare`).
    #[serde(default)]
    pub no_verify: bool,
    /// Leave out items that fail (skipped, with the reason) instead of
    /// putting base features of the file's bodies in their place
    /// (`mitcad_import::Options::fallback` off): the timeline continues
    /// without them, so the result need not have the file's geometry.
    #[serde(default)]
    pub no_fallback: bool,
    /// Preserve parametric history (`mitcad_import::Options::preserve_history`,
    /// mitcad#7372): an item that does not build stays with its definition
    /// and its error, and so do those that depend on it; one no definition
    /// is read for is a placeholder. No stored body takes the place of a
    /// result, not when the import is stopped or run again either. Passed
    /// on to the documents the design refers to. Not with `no_fallback`.
    #[serde(default)]
    pub preserve_history: bool,
    /// Skip the geometric comparison of the final bodies (volumes only).
    #[serde(default)]
    pub no_compare: bool,
    /// Seconds after which the remaining items take the file's bodies without
    /// trying definitions: one limit from the start of the import, for the
    /// design, the documents it refers to and every try the watchdog runs
    /// again ([`TimelineOptions::deadline`], mitcad#5892). The documents
    /// take at most half of what is left of it when their imports start
    /// ([`DOCUMENTS_SHARE`]), the item being tried ends with it, and what
    /// comes after it takes a short time (mitcad#6827,
    /// core/import/docs/f3d-performance.md).
    #[serde(default)]
    pub time_limit: Option<f64>,
    /// The last timeline item replayed (mitcad#4951): the modelling items
    /// after it take the file's bodies without trying definitions, as after
    /// a stop (`mitcad_import::Options::stop_at`, [`first_unreplayed`]), and
    /// the final bodies are compared by volume only. For a test that checks
    /// items before the end of a long timeline. Not passed on to the
    /// documents the design refers to.
    #[serde(default)]
    pub last_item: Option<i64>,
    /// The timeline items replayed, as ranges `[first, last]` of indices
    /// (mitcad#5992, `mitcad_import::Options::replay_only`): the modelling
    /// items outside them take the file's bodies without trying
    /// definitions, those in a row as one base feature before the next item
    /// replayed. For a test that checks some items of a long timeline. It
    /// goes with the file's history (not with `no_verify`), and is not
    /// passed on to the documents the design refers to.
    #[serde(default)]
    pub replay_items: Option<Vec<(i64, i64)>>,
    /// A factor on the time an item is tried from its own start first
    /// (`mitcad_import::Options::own_start_scale`, half of the item's time,
    /// [`TimelineOptions::item_seconds`]; mitcad#847), and on a thread's
    /// sizing offset's 2 s (mitcad#874): a debug build's checks give it
    /// their slowdown, so that an item's outcome does not hang on the build
    /// or the load. None, or not a number above 0: 1. Passed on to the
    /// documents the design refers to.
    #[serde(default)]
    pub own_start_time_scale: Option<f64>,
    /// Seconds one timeline item's definitions are tried
    /// (`mitcad_import::Options::item_seconds`, mitcad#7056): a long item
    /// of a large design, which fails at the usual time, gets more. None,
    /// or not a number above 0: `mitcad_import::DEFAULT_ITEM_SECONDS`,
    /// 60 s. Passed on to the documents the design refers to.
    #[serde(default)]
    pub item_seconds: Option<f64>,
    /// How far (mm) the replay's geometry may be from the file's where no
    /// exact result is (`mitcad_import::Options::geometric_tolerance`,
    /// mitcad#224); 0.01 mm when left out.
    #[serde(default)]
    pub geometric_tolerance: Option<f64>,
    /// A readable report instead of JSON.
    #[serde(default)]
    pub text: bool,
    /// Also write the JSON report to this file.
    #[serde(default)]
    pub report_path: Option<String>,
    /// Only list the file's designs (`label`, timeline `items`), importing
    /// nothing.
    #[serde(default)]
    pub list: bool,
    /// Seconds without progress after which the import is taken to hang in
    /// the geometry kernel: it runs on a thread of its own, and is run
    /// again with the item it hung on taking the file's bodies (a new
    /// document only).
    #[serde(default)]
    pub hang_limit: Option<f64>,
    /// The memory (MiB) the import may take, beside the process's own
    /// limits (mitcad#80): the import's memory guard measures the process
    /// against the tightest of them.
    #[serde(default)]
    pub memory_limit: Option<f64>,
    /// The threads that evaluate an item's definitions
    /// (`mitcad_import::Options::threads`, mitcad#95); none or 0: one.
    #[serde(default)]
    pub threads: Option<usize>,
    /// The directory of the learning dump (mitcad#96,
    /// `mitcad_import::learn`); `MITCAD_IMPORT_LEARN` when left out.
    #[serde(default)]
    pub learn: Option<String>,
    /// Folders searched for the documents the design refers to (its
    /// components of other documents, mitcad#196), beside the reference
    /// folder next to it (`<design> vN.refs`).
    #[serde(default)]
    pub references: Vec<String>,
    /// Files of documents the design refers to, by their URNs (the
    /// application's file dialog); their folders are searched too.
    #[serde(default)]
    pub reference_files: HashMap<String, String>,
    /// Documents the user chose not to give (by URN): reported as
    /// skipped rather than missing.
    #[serde(default)]
    pub skipped_references: Vec<String>,
    /// The components of other documents stay empty (as before
    /// mitcad#196).
    #[serde(default)]
    pub no_references: bool,
    /// Only list the documents the design refers to and where their files
    /// are, importing nothing (`f3d_references::list`).
    #[serde(default)]
    pub list_references: bool,
    /// The files being imported, outermost first: a document that refers
    /// to one of them is not imported again (a cycle).
    #[serde(skip)]
    pub(crate) stack: Vec<String>,
    /// The documents the import has imported for references so far, shared
    /// by the imports of the documents it refers to (mitcad#229): each is
    /// imported once and reused for every occurrence and level.
    #[serde(skip)]
    pub(crate) reference_cache: Option<crate::f3d_references::ReferenceCache>,
    /// What a retry of an item on the file's exact state does with the
    /// replay's bodies that match the state (mitcad#283,
    /// `mitcad_import::RetryBodies`): `keep` (the default) or `replace`;
    /// `ask`: the user is asked through the document's job the first time a
    /// retry would replace a body that matches (the application's import
    /// process, `JobControl::question`), kept without a job.
    #[serde(default)]
    pub retry_bodies: Option<RetryBodiesOption>,
    /// The choice made of it, shared by the import's tries and the imports
    /// of the documents it refers to.
    #[serde(skip)]
    pub(crate) retry_choice: Option<Arc<mitcad_import::RetryChoice>>,
    /// Which items whose decoded definition builds a result that deviates
    /// from the file's stay parametric with it (mitcad#379,
    /// `mitcad_import::AcceptDeviations`): `true` or `"all"` every one,
    /// timeline indices (`[88, 93]`) those; left out, `false` or `"none"`:
    /// none, they take the file's bodies. The report lists them all.
    /// Not passed on to the documents the design refers to.
    #[serde(default)]
    pub accept_deviations: Option<AcceptDeviationsOption>,
    /// Only count the timeline items the import replays (mitcad#2635,
    /// `f3d_references::replayed_items`), importing nothing: the design's
    /// and those of each document it refers to that the import imports,
    /// once however often it is referred to. `{"items", "designs": [{"file",
    /// "design", "items"}]}`. Takes the import's own options (`design`,
    /// `dump`, `references`, `reference_files`, `no_references`).
    #[serde(default)]
    pub count_items: bool,
    /// The name of the document this import is for, when it is a document
    /// the design opened refers to (`f3d_references`): its items' traces
    /// name it for the progress dialog (mitcad#2635).
    #[serde(skip)]
    pub(crate) document_name: Option<String>,
    /// The one deadline of `time_limit` (mitcad#5892): set where the import
    /// of the design opened starts, and shared by its tries and by the
    /// imports of the documents it refers to, so that neither a try run
    /// again nor a document imported later starts the limit again
    /// (`mitcad_import::ImportDeadline`).
    #[serde(skip)]
    pub(crate) deadline: Option<mitcad_import::ImportDeadline>,
}

/// The import's `own_start_scale` of
/// [`TimelineOptions::own_start_time_scale`] (mitcad#847): 1 without a
/// factor above 0 (`mitcad_import::Options::own_start_scale_of`, with its
/// test there, mitcad#4444).
fn own_start_scale(options: &TimelineOptions) -> f64 {
    mitcad_import::Options::own_start_scale_of(options.own_start_time_scale)
}
/// The first timeline item a try does not replay, from
/// [`TimelineOptions::last_item`] (mitcad#4951): the one after it, the
/// import's `stop_at`.
fn first_unreplayed(options: &TimelineOptions) -> Option<i64> {
    options.last_item.map(|last| last.saturating_add(1))
}

/// `preserve_history` keeps the items that fail, `no_fallback` leaves them
/// out: an import takes one of them (mitcad#7372).
pub(crate) fn one_answer_to_failures(preserve: bool, no_fallback: bool) -> Result<(), ApiError> {
    if preserve && no_fallback {
        return Err(ApiError(
            "preserve_history keeps the features that do not build and no_fallback leaves them \
             out: give one of them"
                .to_owned(),
        ));
    }
    Ok(())
}

/// The error of an import with Preserve parametric history whose geometry
/// kernel did not return outside the timeline's items: what is left is the
/// stored bodies, which that mode never takes in their place (mitcad#7372).
pub(crate) fn history_not_preserved(limit: f64) -> ApiError {
    ApiError(format!(
        "the parametric history could not be preserved: the geometry kernel did not return for \
         {limit} s outside the timeline's items. Preserve geometry brings the design's stored \
         bodies"
    ))
}

/// [`TimelineOptions::accept_deviations`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum AcceptDeviationsOption {
    Flag(bool),
    Word(String),
    Items(Vec<i64>),
}

impl AcceptDeviationsOption {
    /// The import's setting; Err for a word other than `all` or `none`.
    pub fn to_import(&self) -> Result<mitcad_import::AcceptDeviations, String> {
        use mitcad_import::AcceptDeviations;
        match self {
            Self::Flag(true) => Ok(AcceptDeviations::All),
            Self::Flag(false) => Ok(AcceptDeviations::None),
            Self::Word(w) => AcceptDeviations::parse(w)
                .ok_or_else(|| format!("accept_deviations: {w:?} is not all, none or indices")),
            Self::Items(items) => Ok(AcceptDeviations::Items(items.iter().copied().collect())),
        }
    }
}

/// [`TimelineOptions::retry_bodies`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetryBodiesOption {
    #[default]
    Keep,
    Replace,
    Ask,
}

/// The import's choice for retries on the file's exact state (mitcad#283):
/// asked through `job` where the option says so and there is one.
fn retry_choice(
    option: RetryBodiesOption,
    job: Option<&Arc<RecomputeMonitor>>,
) -> mitcad_import::RetryChoice {
    use mitcad_import::{RetryBodies, RetryChoice};
    match (option, job) {
        (RetryBodiesOption::Replace, _) => RetryChoice::new(RetryBodies::Replace),
        (RetryBodiesOption::Ask, Some(job)) => RetryChoice::ask(Box::new(JobQuestion(job.clone()))),
        _ => RetryChoice::new(RetryBodies::Keep),
    }
}

/// A question of the import to the user through the document's job: the
/// application's import process prints it and passes the answer back
/// (`app/files/F3dImport.cpp`).
struct JobQuestion(Arc<RecomputeMonitor>);

impl mitcad_import::AskUser for JobQuestion {
    fn ask(&self, question: &str) {
        self.0.ask(question);
    }

    fn answer(&self) -> Option<String> {
        self.0.take_answer()
    }
}

/// What a try of the import is told by the watchdog.
#[derive(Debug, Clone, Default)]
struct Try {
    /// Which try it is (0: the first).
    number: usize,
    /// Items the kernel hung on before.
    hung: Vec<i64>,
    /// The final bodies by volume only (the kernel hung comparing them).
    no_compare: bool,
    /// Seconds left of the time limit ([`TimelineOptions::deadline`]).
    time_limit: Option<f64>,
    /// Run again with the time limit over after the kernel did not return
    /// before the first item (mitcad#5892): the timeline's structure is
    /// replayed with every modelling item taking the file's bodies, before
    /// the stored bodies are taken without it.
    past_deadline: bool,
    /// No timeline: the stored bodies as they are.
    bodies_only: bool,
    progress: Option<Arc<mitcad_import::Progress>>,
    /// The request to stop early: the document's job (T1e).
    stop: Option<Arc<RecomputeMonitor>>,
    /// Where a stopped try stopped (`mitcad_import::Options::stop_at`), or
    /// the item after the last one asked for ([`first_unreplayed`]).
    stop_at: Option<i64>,
    /// Items whose definitions gave no state in earlier tries
    /// (`mitcad_import::Options::failed_items`).
    failed: Vec<(i64, String)>,
}

/// A value moved to the thread that waits for it.
///
/// SAFETY: only the document of an import thread and its result cross,
/// once the thread is done with them (they are sent as its last act). The
/// document's shapes are C++ objects behind `shared_ptr`s and OCCT handles,
/// whose reference counts are atomic; nothing else refers to them. A
/// design a try keeps ([`KeptDesign`]) is a fork of its document, made for
/// another thread (`mitcad_model::Document::fork`): the try goes on beside it
/// and shares only results that no operation changes.
pub(crate) struct Handover<T>(pub(crate) T);

unsafe impl<T> Send for Handover<T> {}

/// The share of the time left of an import's limit that the documents its
/// design refers to may take (mitcad#6827): the rest is the design's own.
const DOCUMENTS_SHARE: f64 = 0.5;

/// The design a watched try has finished but for its last steps
/// ([`mitcad_import::KeepDesign`], mitcad#6827), for the watchdog, when one
/// of those does not return.
#[derive(Default)]
struct KeptDesign(Mutex<Option<Handover<Kept>>>);

/// The document and its design's report.
type Kept = (
    mitcad_model::Document<OcctKernel>,
    mitcad_import::DesignReport,
);

impl mitcad_import::KeepDesign<OcctKernel> for KeptDesign {
    fn keep(&self, doc: mitcad_model::Document<OcctKernel>, report: mitcad_import::DesignReport) {
        let mut kept = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *kept = Some(Handover((doc, report)));
    }
}

impl KeptDesign {
    fn take(&self) -> Option<Kept> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .map(|Handover(kept)| kept)
    }
}

/// Whether an import brought nothing in: no feature and no occurrence.
fn holds_nothing(document: &mitcad_model::Document<OcctKernel>) -> bool {
    document.features().next().is_none() && document.assembly().occurrences.is_empty()
}

/// What the import's report says of a design taken as it was before the
/// step `item` ([`mitcad_import::Progress::item`]) of its last steps, which
/// made no progress for `limit` seconds; None for the timeline and the
/// comparison of the bodies, after which there is no design to take yet.
fn given_up_after(item: i64, limit: f64) -> Option<String> {
    match item {
        mitcad_import::Progress::DRESSING => Some(format!(
            "the geometry kernel did not return for {limit} s on the import's last steps; the \
             design comes in without them: names, appearances, light bulbs and folders of its \
             bodies and sketches, and positions inside other documents, may be missing"
        )),
        mitcad_import::Progress::TURNING => Some(format!(
            "the geometry kernel did not return for {limit} s on the turn of the design to stand \
             on Z up; the design comes in as it was modeled"
        )),
        _ => None,
    }
}

/// The report of the import of `path` whose design came in as `design` in
/// `document`: with what became of the documents it refers to and the
/// package's other designs.
fn import_report(
    path: &str,
    prepared: &Prepared,
    references: &References,
    document: &mitcad_model::Document<OcctKernel>,
    mut design: mitcad_import::DesignReport,
) -> mitcad_import::ImportReport {
    references.finish(path, document, &mut design);
    if !prepared.others.is_empty() {
        design.warnings.push(format!(
            "other designs in the package: {}",
            prepared.others.join(", ")
        ));
    }
    mitcad_import::ImportReport {
        file: file_name(path).to_owned(),
        designs: vec![design],
    }
}

/// Import threads the hang watchdog gave up that still run (mitcad#82):
/// see [`abandoned_imports`].
static ABANDONED_RUNNING: AtomicUsize = AtomicUsize::new(0);

/// How many import threads the hang watchdog gave up still run: their
/// geometry kernel call has not returned yet; and the workers that
/// evaluated an item's definitions ahead and still run, whose result is no
/// longer wanted (mitcad#95). A process that ends while
/// one runs must end without its static destructors (C++ `std::_Exit`
/// once its output is written; `mitcad-cli`, the application's import
/// worker): the shared libraries' finalizers tear down OCCT's state under
/// the thread, which then crashes (mitcad#82: a segmentation fault at exit
/// on Linux after an import that hung, the thread healing a body). With
/// them the kernel calls a Cancel or the kernel's time limit gave up that
/// still run (mitcad#1917, `kernel/abandon.rs`), in every process.
pub fn abandoned_imports() -> usize {
    // (Workers that evaluate definitions ahead and still run, mitcad#95:
    // their results are no longer wanted once the import has ended.)
    ABANDONED_RUNNING.load(Ordering::SeqCst)
        + mitcad_import::running_workers()
        + BUILDING_AHEAD.load(Ordering::SeqCst)
        + crate::kernel::abandon::abandoned_kernel_calls()
}

/// The model's JSON commands for the import (mitcad#778): the features a
/// cut and paste carries run through the api's `command`, which
/// `mitcad-import` does not depend on (also the `.ipt` import's).
pub(crate) fn import_commands() -> mitcad_import::Commands {
    mitcad_import::Commands::new::<OcctKernel>(|doc, json| {
        mitcad_ffi_commands::command(doc, json).map_err(|e| e.to_string())
    })
}

/// Starts the threads that evaluate an item's definitions ahead
/// (mitcad#95): an import thread's stack, with OCCT's crash handlers as on
/// the import's thread. None start when the stack cannot be reserved (the
/// import's thread then evaluates the definition).
fn worker_spawner() -> mitcad_import::Spawner {
    mitcad_import::Spawner(Arc::new(|job: mitcad_import::WorkerJob| {
        std::thread::Builder::new()
            .name("mitcad-import-worker".to_owned())
            .stack_size(mitcad_import::WORKER_STACK)
            .spawn(move || {
                crate::kernel::exchange::ffi::catch_occt_crashes();
                job();
            })
            .is_ok()
    }))
}

/// A try's thread runs, has finished, or was given up while it ran.
const TRY_RUNNING: u8 = 0;
const TRY_FINISHED: u8 = 1;
const TRY_ABANDONED: u8 = 2;

/// Whether a try's thread runs, counted in [`ABANDONED_RUNNING`] once the
/// watchdog gave it up ([`TryThread::abandon`]) until it ends.
#[derive(Clone)]
pub(crate) struct TryThread(Arc<AtomicU8>);

impl TryThread {
    pub(crate) fn new() -> Self {
        Self(Arc::new(AtomicU8::new(TRY_RUNNING)))
    }

    /// The watchdog gave the try up: counted until its thread ends.
    pub(crate) fn abandon(&self) {
        ABANDONED_RUNNING.fetch_add(1, Ordering::SeqCst);
        if self
            .0
            .compare_exchange(
                TRY_RUNNING,
                TRY_ABANDONED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_err()
        {
            // (It has just ended.)
            ABANDONED_RUNNING.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Waits up to `limit` for the try's thread to end (its document and
    /// shapes dropped), true when it did (mitcad#2085): a try given up
    /// stops at its next check once its kernel call returns, and the next
    /// try starts only then, so that two imports do not hold their memory
    /// at once. A call that does not return in that time is taken to hang
    /// for good and the next try starts beside it, as before.
    pub(crate) fn wait_ended(&self, limit: Duration) -> bool {
        let start = Instant::now();
        loop {
            if self.ended() {
                return true;
            }
            if start.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Whether the try's thread has ended (its document and shapes dropped).
    pub(crate) fn ended(&self) -> bool {
        self.0.load(Ordering::SeqCst) == TRY_FINISHED
    }
}

/// Waits, after the watchdog gave a try up and it did not end within the
/// hang limit, until there is room for the next try beside it
/// (mitcad#5892): the try that still runs holds its document, and a new one
/// brings a replay of its own. The next try starts once the abandoned one
/// has ended or the memory is below the tight share
/// (`mitcad_import::memory_guard::room_for_another_import`); after another
/// `limit` seconds it starts all the same while the memory is below the low
/// share (its own guard gives its items up as memory runs low). At or above
/// the low share the import ends with an error instead: a try started then
/// would take the process past its limit, and the document opened is left
/// as it was.
fn room_beside_abandoned(
    thread: &TryThread,
    options: &TimelineOptions,
    limit: f64,
    name: &str,
) -> Result<(), ApiError> {
    let waited = Instant::now();
    let mut said = false;
    loop {
        if thread.ended() {
            return Ok(());
        }
        let share = memory_beside_abandoned(options);
        if mitcad_import::memory_guard::room_for_another_import(share, 1) {
            return Ok(());
        }
        if !said {
            said = true;
            trace_phase(
                name,
                "the try given up still runs and memory is tight: the next try waits for room",
                options,
            );
        }
        if waited.elapsed().as_secs_f64() >= limit {
            if share >= mitcad_import::memory_guard::MEMORY_LOW {
                trace_phase(
                    name,
                    "no room for another try beside the one given up",
                    options,
                );
                return Err(ApiError(
                    "the import stopped: the geometry kernel did not return, and the memory it \
                     still holds leaves too little to run the import again"
                        .to_owned(),
                ));
            }
            return Ok(());
        }
        std::thread::sleep(MEMORY_POLL);
    }
}

/// The share of memory [`room_beside_abandoned`] waits on: the import's
/// memory as its guard measures it, but under a limit that refuses memory
/// rather than ending the process (an address-space or data limit,
/// [`crate::memory::MemoryUse::refuses_beyond_limit`]) the resident memory
/// against the import's own limit and the memory the system has left
/// without swap. The address space an abandoned try reserves (its stack)
/// is no memory it holds, and under such a limit the next try starts on a
/// smaller stack (`spawn_import`, mitcad#58); what ends a process is the
/// memory it holds.
fn memory_beside_abandoned(options: &TimelineOptions) -> f64 {
    let memory = import_memory(options);
    if !memory.refuses_beyond_limit() {
        return memory.share();
    }
    crate::memory::MemoryUse {
        used: memory.resident,
        limit: 0,
        resident: memory.resident,
        limit_kind: String::new(),
        ..memory
    }
    .within(memory_limit_bytes(options.memory_limit))
    .within_physical_memory()
    .share()
}

/// How often the watchdog traces where a try is (`MITCAD_IMPORT_TRACE`).
const TRACE_EVERY: Duration = Duration::from_secs(30);

/// The design an import's traces name: the document's name when it is
/// one the design opened refers to, else the file's name.
pub(crate) fn traced_name(path: &str, options: &TimelineOptions) -> String {
    options
        .document_name
        .clone()
        .unwrap_or_else(|| file_name(path).to_owned())
}

/// Where a try is ([`mitcad_import::Progress::item`]), for the traces.
fn traced_item(item: i64) -> String {
    match item {
        mitcad_import::Progress::STARTING => "its start".to_owned(),
        mitcad_import::Progress::FINISHING => "the comparison of the final bodies".to_owned(),
        mitcad_import::Progress::DRESSING => {
            "the bodies' names, appearances and positions".to_owned()
        }
        mitcad_import::Progress::TURNING => "the turn to stand on Z up".to_owned(),
        i => format!("timeline item {i}"),
    }
}

/// Traces a phase of the import of `design` (`MITCAD_IMPORT_TRACE`,
/// mitcad#5892): the memory as its guard measures it, the tries and kernel
/// calls given up that still run ([`abandoned_imports`]) and the time left
/// of its time limit, so that a run under a memory limit shows which phase
/// holds the memory (reading the file, the documents it refers to, a try,
/// the stored bodies, the save).
pub(crate) fn trace_phase(design: &str, phase: &str, options: &TimelineOptions) {
    if !mitcad_import::tracing() {
        return;
    }
    let memory = import_memory(options);
    // The phase the guard's next measurements are in (mitcad#5976).
    peak_memory().enter(format!("{design}: {phase}"));
    note_peak(&memory);
    let left = options
        .deadline
        .map(|d| format!(", {:.1} s of the time limit left", d.left()))
        .unwrap_or_default();
    eprintln!(
        "import: [{:.2}] {design}: {phase}; memory {} ({:.0} %), {} given up still running{left}",
        mitcad_import::trace_clock(),
        memory.describe(),
        memory.share() * 100.0,
        abandoned_imports()
    );
}

/// The highest memory the `.f3d` import's guard measured while tracing,
/// with the phase it was in (mitcad#5976): the import of the design opened
/// starts it again ([`start_peak_memory`]) and traces it at its end
/// ([`trace_peak_memory`]), so that a run under a memory limit says which
/// phase held the most, measured every `MEMORY_POLL` between the phase
/// lines too.
static PEAK_MEMORY: Mutex<mitcad_import::memory_guard::PeakMemory> =
    Mutex::new(mitcad_import::memory_guard::PeakMemory::new());

fn peak_memory() -> std::sync::MutexGuard<'static, mitcad_import::memory_guard::PeakMemory> {
    PEAK_MEMORY.lock().unwrap_or_else(|e| e.into_inner())
}

/// A measurement of the memory for the peak, while tracing.
fn note_peak(memory: &crate::memory::MemoryUse) {
    if mitcad_import::tracing() {
        peak_memory().note(
            memory.resident,
            &memory.describe(),
            memory.share(),
            mitcad_import::trace_clock(),
        );
    }
}

/// The import of the design opened starts: no peak yet.
fn start_peak_memory() {
    if mitcad_import::tracing() {
        *peak_memory() = mitcad_import::memory_guard::PeakMemory::new();
    }
}

/// Traces the import's peak memory and the phase it was in, with the
/// process's own peak resident memory where the system tells it (`VmHWM`;
/// it counts every moment, the guard every `MEMORY_POLL`, so the two can
/// differ a little): "import: [812.40] peak memory 9.5 GiB resident at
/// [640.12] in Package.f3z: try 1 at timeline item 120 (9.5 GiB of
/// 20.0 GiB (…), 47 %); the process's own peak: 9.8 GiB".
fn trace_peak_memory(options: &TimelineOptions) {
    use mitcad_import::memory_guard::memory_size;
    if !mitcad_import::tracing() {
        return;
    }
    note_peak(&import_memory(options));
    let peak = peak_memory().clone();
    let clock = mitcad_import::trace_clock();
    let own = process_peak_resident().map(memory_size).unwrap_or_default();
    let size = memory_size(peak.resident);
    let share = peak.share * 100.0;
    if peak.resident == 0 {
        eprintln!("import: [{clock:.2}] peak memory not measured; the process's own peak: {own}");
    } else if peak.during.is_empty() {
        eprintln!(
            "import: [{clock:.2}] peak memory {size} resident at [{:.2}] before the first phase \
             ({}, {share:.0} %); the process's own peak: {own}",
            peak.at, peak.text
        );
    } else {
        eprintln!(
            "import: [{clock:.2}] peak memory {size} resident at [{:.2}] in {} ({}, {share:.0} %); \
             the process's own peak: {own}",
            peak.at, peak.during, peak.text
        );
    }
}

/// The process's peak resident memory (`VmHWM`), Linux only.
#[cfg(target_os = "linux")]
fn process_peak_resident() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    mitcad_import::memory_guard::peak_resident_from_status(&status)
}

#[cfg(not(target_os = "linux"))]
fn process_peak_resident() -> Option<u64> {
    None
}

/// Held by a try's thread to its very end (dropped last): no longer counted.
pub(crate) struct TryEnd(pub(crate) TryThread);

impl Drop for TryEnd {
    fn drop(&mut self) {
        if self.0.0.swap(TRY_FINISHED, Ordering::SeqCst) == TRY_ABANDONED {
            ABANDONED_RUNNING.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// How many times an import that hung is run again.
pub(crate) const HANG_RETRIES: usize = 8;

/// The stack of an import thread (the main thread's is 8 MiB on Linux).
pub(crate) const IMPORT_STACK: usize = 256 << 20;

/// Smaller stacks an import thread is started on when the full one does
/// not fit: an abandoned try keeps its stack and memory, and under an
/// address-space limit (`ulimit -v`) the next try's reservation can fail
/// (mitcad#58). A smaller stack can overflow in OCCT's deepest recursions,
/// which fails that feature (the item then takes the file's bodies), but
/// the import goes on.
const SMALLER_STACKS: [usize; 3] = [64 << 20, 16 << 20, 8 << 20];

/// Starts `run` on a new import thread, on the full stack or, when that
/// cannot be reserved, on the largest smaller one that can; the stack size
/// it got, or the error of the last attempt.
pub(crate) fn spawn_import<F>(run: F) -> std::io::Result<usize>
where
    F: FnOnce() + Send + 'static,
{
    start_import(run).map(|(_, stack)| stack)
}

/// [`spawn_import`] with the thread to join.
fn start_import<F>(run: F) -> std::io::Result<(std::thread::JoinHandle<()>, usize)>
where
    F: FnOnce() + Send + 'static,
{
    // The closure is handed from attempt to attempt until one starts.
    let run = Arc::new(Mutex::new(Some(run)));
    let mut error = None;
    for stack in std::iter::once(IMPORT_STACK).chain(SMALLER_STACKS) {
        let run = run.clone();
        let started = std::thread::Builder::new()
            .name("mitcad-import".to_owned())
            // OCCT recurses deeply (booleans, fillets); the default
            // thread stack of 2 MiB overflows where the main thread's
            // does not, and the overflow is a failed feature.
            .stack_size(stack)
            .spawn(move || {
                let run = run.lock().map(|mut r| r.take()).unwrap_or(None);
                if let Some(run) = run {
                    run();
                }
            });
        match started {
            Ok(thread) => return Ok((thread, stack)),
            Err(e) => error = Some(e),
        }
    }
    Err(error.expect("at least one stack size is tried"))
}

// How often the memory guard measures the process: as often as the guard
// of model commands (`mitcad_model::monitor::memory_guard`, mitcad#1493,
// mitcad#1505); also the watchdog's loop.
pub(crate) use mitcad_import::memory_guard::MEMORY_POLL;

/// How the import's memory guard measures the process ([`measurer`]).
type Measure = Box<dyn FnMut() -> MemoryReading + Send>;

/// What the memory guard measures: the process against its limits and
/// the import's own `limit` (bytes), the allocator's free memory given
/// back first when it is due (mitcad#885: what is resident beyond what the
/// process uses counts against its limits).
fn measurer(limit: Option<u64>, physical: bool) -> Measure {
    let mut release: Option<mitcad_import::FreeMemoryRelease> = None;
    Box::new(move || {
        let mut memory = measure_memory(limit, physical);
        let release =
            release.get_or_insert_with(|| mitcad_import::FreeMemoryRelease::new(memory.resident));
        let now = Instant::now();
        if release.due(memory.resident, memory.share() >= MEMORY_TIGHT, now) {
            crate::memory::release_free_memory();
            memory = measure_memory(limit, physical);
            release.done(memory.resident, now);
        }
        // (The `.f3d` import's guard: the others are not traced so.)
        if physical {
            note_peak(&memory);
        }
        memory.reading()
    })
}

/// The import's memory guard (mitcad#80): measures the process against
/// its limits (`memory::memory_use`, and the import's own
/// `memory_limit`) and tells a try when memory gets tight or low, or grows
/// so fast that it would be low within 0.1 s (`mitcad_import::memory_guard`,
/// mitcad#1505); also the `.ipt`, IFC and `.rvt` imports' (`ipt_import.rs`,
/// `ifc_import.rs`, `rvt_import.rs`).
pub(crate) struct MemoryGuard(mitcad_import::ImportMemoryGuard<Measure>);

/// The import's own memory limit in bytes, from MiB (none or 0: none).
fn memory_limit_bytes(memory_limit: Option<f64>) -> Option<u64> {
    memory_limit
        .filter(|m| *m > 0.0)
        .map(|m| (m * f64::from(1u32 << 20)) as u64)
}

/// The process's memory against its limits and the import's own `limit`
/// (bytes); with `physical`, also against the memory the system has left
/// without swap (`MemoryUse::within_physical_memory`, mitcad#5892).
fn measure_memory(limit: Option<u64>, physical: bool) -> crate::memory::MemoryUse {
    let memory = crate::memory::memory_use().within(limit);
    if physical {
        memory.within_physical_memory()
    } else {
        memory
    }
}

/// The memory of the process as the `.f3d` import's memory guard measures
/// it ([`MemoryGuard::new`]): for the import's traces and for whether
/// another import may start beside a running one (mitcad#5892).
pub(crate) fn import_memory(options: &TimelineOptions) -> crate::memory::MemoryUse {
    measure_memory(memory_limit_bytes(options.memory_limit), true)
}

impl MemoryGuard {
    /// The `.f3d` import's guard: also against the memory the system has
    /// left without swap (mitcad#5892), so that a large package gives its
    /// definitions up before the system swaps rather than after.
    fn new(options: &TimelineOptions) -> Self {
        Self(mitcad_import::ImportMemoryGuard::new(measurer(
            memory_limit_bytes(options.memory_limit),
            true,
        )))
    }

    /// A guard with the import's own limit in MiB (none or 0: the
    /// process's limits only).
    pub(crate) fn with_limit(memory_limit: Option<f64>) -> Self {
        Self(mitcad_import::ImportMemoryGuard::new(measurer(
            memory_limit_bytes(memory_limit),
            false,
        )))
    }

    pub(crate) fn check(&mut self, progress: &mitcad_import::Progress) {
        self.0.check(progress);
    }

    /// Runs `f` with the guard measuring the process on a thread of its
    /// own (an import without the watchdog, whose loop measures it).
    pub(crate) fn around<T>(
        self,
        progress: &Arc<mitcad_import::Progress>,
        f: impl FnOnce() -> T,
    ) -> T {
        self.0.around(progress, f)
    }
}

/// A file's design and bodies, read once for all tries of its import
/// (mitcad#80: a try run again after a hang read and converted the file
/// again while the abandoned one still held its memory).
struct Prepared {
    /// The design's label.
    label: String,
    /// The design to replay: the file's (None without a design segment) or
    /// an external dump.
    dump: Option<Dump>,
    /// The file's bodies.
    file: Arc<StoredFile>,
    /// The package's other designs.
    others: Vec<String>,
}

/// The design of a file's `package` that its import replays, opened and
/// decoded, with its index in `labels` (the package's labels): the one
/// `options.design` names, else a package's root design where its manifest
/// names it (mitcad#229), else the one with the most timeline items.
fn chosen_design<'p>(
    package: &'p mitcad_f3d_design::Package,
    labels: &[String],
    options: &TimelineOptions,
) -> Result<
    (
        usize,
        mitcad_f3d_design::PackageDocument<'p>,
        mitcad_f3d_design::FileDesign,
    ),
    ApiError,
> {
    let fail = |e: String| ApiError(e);
    // The design asked for, else a package's root design where its
    // manifest names it (mitcad#229).
    let named = match &options.design {
        Some(wanted) => Some(
            labels
                .iter()
                .position(|label| label == wanted || label.ends_with(&format!("!{wanted}")))
                .ok_or_else(|| {
                    ApiError(format!(
                        "no design {wanted}; the file has {}",
                        labels.join(", ")
                    ))
                })?,
        ),
        None => labels
            .iter()
            .position(|label| Some(label) == package.root.as_ref()),
    };
    // The design's streams; without one named, each design's, to choose
    // the one with the most timeline items (the last of equals). Only the
    // chosen one's inputs are found in the bodies' history (mitcad#103).
    // A package's designs are inflated one at a time, the best so far kept
    // (mitcad#923).
    Ok(match named {
        Some(index) => {
            let doc = package.open(index).map_err(fail)?;
            let design = mitcad_f3d_design::decode_streams(&doc, &labels[index]).map_err(fail)?;
            (index, doc, design)
        }
        None => {
            let mut best: Option<(usize, usize, mitcad_f3d_design::PackageDocument<'_>, _)> = None;
            for (index, label) in labels.iter().enumerate() {
                let doc = package.open(index).map_err(fail)?;
                let design = mitcad_f3d_design::decode_streams(&doc, label).map_err(fail)?;
                let items = design.dump.as_ref().map_or(0, |d| d.timeline_items().len());
                if best.as_ref().is_none_or(|b| items >= b.1) {
                    best = Some((index, items, doc, design));
                }
            }
            let (index, _, doc, design) = best.expect("the package holds a design");
            (index, doc, design)
        }
    })
}

/// The external dump an import replays instead of the file's design
/// (`options.dump`), if it is given.
fn external_dump(options: &TimelineOptions) -> Result<Option<Dump>, ApiError> {
    match &options.dump {
        Some(dump_path) => {
            let text = std::fs::read_to_string(dump_path)
                .map_err(|e| ApiError(format!("{dump_path}: {e}")))?;
            Ok(Some(
                Dump::from_json(&text).map_err(|e| ApiError(format!("{dump_path}: {e}")))?,
            ))
        }
        None => Ok(None),
    }
}

/// The design an import of `path` replays, its label and timeline as
/// [`prepare`] reads them, without the bodies or the items' inputs: for
/// counting the items the import replays (mitcad#2635,
/// [`crate::f3d_references::replayed_items`]). None: the file has no
/// design segment, and its stored bodies come in as they are.
pub(crate) fn design_to_replay(
    path: &str,
    options: &TimelineOptions,
) -> Result<(String, Option<Dump>), ApiError> {
    let package = mitcad_f3d_design::package(std::path::Path::new(path)).map_err(ApiError)?;
    if package.is_empty() {
        return Err(ApiError(format!("{path} holds no design")));
    }
    let labels: Vec<String> = package.labels().map(str::to_owned).collect();
    let (chosen, opened, decoded) = chosen_design(&package, &labels, options)?;
    drop(opened);
    let dump = match external_dump(options)? {
        Some(external) => Some(external),
        None => decoded.dump,
    };
    Ok((labels[chosen].clone(), dump))
}

/// Reads the design to import and its bodies.
fn prepare(path: &str, options: &TimelineOptions) -> Result<Prepared, ApiError> {
    let fail = |e: String| ApiError(e);
    let clock = Instant::now();
    let package = mitcad_f3d_design::package(std::path::Path::new(path)).map_err(fail)?;
    if package.is_empty() {
        return Err(ApiError(format!("{path} holds no design")));
    }
    let labels: Vec<String> = package.labels().map(str::to_owned).collect();
    let (chosen, opened, mut decoded) = chosen_design(&package, &labels, options)?;
    let doc: &F3dFile = &opened;
    let label = labels[chosen].clone();
    let others: Vec<String> = labels
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != chosen)
        .map(|(_, l)| l.clone())
        .collect();
    trace_reading("design streams decoded", clock);
    // (An external dump stands in for the file's design.)
    let resolve = options.dump.is_none();
    let external = external_dump(options)?;
    // Its items name the history's operations where they carry the file's
    // result numbers (`_f3d.result_no`, as the decoder's own dump does; a
    // synthetic design of the tests, mitcad#379); else the file's design
    // does.
    let numbered = external.as_ref().filter(|d| {
        d.timeline_items().iter().any(|i| {
            i.f3d
                .as_ref()
                .and_then(|f| f.result_no)
                .is_some_and(|n| n > 0)
        })
    });
    let threads = options.threads.unwrap_or(1).max(1);
    let file = if resolve && threads > 1 {
        // The inputs are found while the bodies are converted: they read
        // the same history, and neither needs the other (the bodies need
        // the blobs' links, components and the items' states, which finding
        // the inputs leaves as they are).
        let links = decoded.dump.clone();
        // The threads shared between the two.
        let (converting, finding) = (threads / 2, threads - threads / 2);
        let resolved = Mutex::new((decoded, false));
        let resolve = || {
            let mut design = resolved
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !design.1 {
                let clock = Instant::now();
                mitcad_f3d_design::resolve_inputs(&mut design.0, doc, finding);
                design.1 = true;
                trace_reading("inputs found", clock);
            }
        };
        let reading = mitcad_reading::current();
        let file = std::thread::scope(|scope| {
            let resolving = std::thread::Builder::new()
                .name("mitcad-import-inputs".to_owned())
                .stack_size(IMPORT_STACK)
                .spawn_scoped(scope, move || {
                    let _reading = mitcad_reading::enter(reading);
                    resolve();
                });
            let clock = Instant::now();
            let file = StoredFile::new(doc, &label, links.as_ref(), converting);
            trace_reading("bodies converted", clock);
            match resolving {
                Ok(thread) => {
                    if let Err(panic) = thread.join() {
                        std::panic::resume_unwind(panic);
                    }
                }
                // (Not started: here.)
                Err(_) => resolve(),
            }
            file
        });
        decoded = resolved
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
        file
    } else {
        if resolve {
            let clock = Instant::now();
            mitcad_f3d_design::resolve_inputs(&mut decoded, doc, threads);
            trace_reading("inputs found", clock);
        }
        let clock = Instant::now();
        let file = StoredFile::new(doc, &label, numbered.or(decoded.dump.as_ref()), threads);
        trace_reading("bodies converted", clock);
        file
    }
    .map_err(fail)?;
    // The entities the design names in other documents (mitcad#196) are
    // found in those documents' own histories, when the files are at hand.
    if resolve
        && !options.no_references
        && let Some(dump) = decoded.dump.as_ref()
    {
        let (files, other_versions) =
            crate::f3d_references::external_files(path, &label, options, dump);
        // The derives made in a version of their source design that is not
        // at hand (mitcad#4185).
        if let Some(dump) = decoded.dump.as_mut() {
            mitcad_import::derive::mark_sources_of_other_versions(dump, &other_versions);
        }
        if !files.is_empty() {
            let clock = Instant::now();
            let documents: Vec<mitcad_f3d_design::inputs::ExternalFile<'_>> = files
                .iter()
                .map(
                    |(guid, key, file)| mitcad_f3d_design::inputs::ExternalFile {
                        guid: guid.clone(),
                        key: key.clone(),
                        file,
                    },
                )
                .collect();
            mitcad_f3d_design::resolve_external_inputs(&mut decoded, &documents);
            // Derives' placements kept as occurrence paths of their source
            // designs (mitcad#324).
            mitcad_f3d_design::resolve_derive_placements(&mut decoded, &documents);
            trace_reading("inputs in other documents found", clock);
        }
    }
    let dump = match external {
        Some(external) => Some(external),
        None => decoded.dump,
    };
    // For tests, a reading of the design opened that never gets done by
    // itself, with all it read held (mitcad#6090).
    if options.stack.is_empty()
        && reading_stalls()
        && let Some(reading) = mitcad_reading::current()
    {
        while !reading.stopped() {
            std::thread::sleep(MEMORY_POLL);
        }
        mitcad_reading::step();
    }
    Ok(Prepared {
        label,
        dump,
        file: Arc::new(file),
        others,
    })
}

/// Traces how long a part of reading the file took (`MITCAD_IMPORT_TRACE`).
fn trace_reading(what: &str, clock: Instant) {
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
        eprintln!(
            "import: file read: {what} in {:.2} s",
            clock.elapsed().as_secs_f64()
        );
    }
}

/// Whether a test asks for a reading that does not end by itself
/// (`MITCAD_IMPORT_STALL=reading`).
fn reading_stalls() -> bool {
    std::env::var_os("MITCAD_IMPORT_STALL").is_some_and(|v| v == "reading")
}

/// [`prepare`] on a thread with an import thread's stack (as a try's, for
/// deep recursions), joined, so that its stack is gone before the first
/// try's is reserved. The import's time limit, a `stop` and, for the
/// watched import, its `hang` limit end it with an error
/// (`mitcad_import::read_watch`, mitcad#6090): what it read is dropped, its
/// threads have ended, and no document was touched.
///
/// The documents the design refers to keep [`read_watch::READING_ROOM`]
/// after a stop, as every file does after the time limit: what the import
/// keeps then has their bodies too, where they read in that time; one that
/// does not is reported as not read.
fn prepare_within(
    path: &str,
    options: &TimelineOptions,
    stop: Option<&Arc<RecomputeMonitor>>,
    hang: Option<f64>,
) -> Result<Prepared, ApiError> {
    let opened = options.stack.is_empty();
    let limits = read_watch::ReadingLimits {
        deadline: options.deadline,
        // (A test's stalled reading is over when its limit is.)
        deadline_room: if opened && reading_stalls() {
            Duration::ZERO
        } else {
            read_watch::READING_ROOM
        },
        stop: stop.cloned(),
        stop_room: if opened {
            Duration::ZERO
        } else {
            read_watch::READING_ROOM
        },
        hang,
        end_wait: read_watch::END_WAIT,
    };
    let name = traced_name(path, options);
    let thread = TryThread::new();
    let ended = TryEnd(thread.clone());
    let (path_owned, options_owned) = (path.to_owned(), options.clone());
    let mut traced = Instant::now();
    let read = read_watch::watched(
        &limits,
        |work| {
            start_import(move || {
                let _ended = ended;
                work();
            })
            .map(|(thread, _)| thread)
        },
        move || prepare(&path_owned, &options_owned),
        |steps| {
            if traced.elapsed() >= TRACE_EVERY && mitcad_import::tracing() {
                traced = Instant::now();
                eprintln!(
                    "import: [{:.2}] {name}: {steps} steps of the reading",
                    mitcad_import::trace_clock()
                );
                trace_phase(&name, "reading the file", options);
            }
        },
    );
    match read {
        Ok(prepared) => prepared,
        Err(read_watch::ReadingFailure::NotStarted(e)) => {
            Err(ApiError(format!("cannot start the import: {e}")))
        }
        Err(read_watch::ReadingFailure::Ended { end, running }) => {
            if running {
                // (Counted until it ends, as a try given up is.)
                thread.abandon();
            }
            if mitcad_import::tracing() {
                eprintln!(
                    "import: [{:.2}] {name}: the reading was ended{}",
                    mitcad_import::trace_clock(),
                    if running { ", and still runs" } else { "" }
                );
            }
            Err(ApiError(end.to_string()))
        }
        // (The watched import's error; else the panic goes on, as when the
        // file was read on the caller's thread.)
        Err(read_watch::ReadingFailure::Panicked(_)) if hang.is_some() => {
            Err(ApiError("the import stopped without a result".to_owned()))
        }
        Err(read_watch::ReadingFailure::Panicked(panic)) => std::panic::resume_unwind(panic),
    }
}

/// The designs of a file as JSON: `{"designs": [{"label", "items"}]}`.
fn list_designs(path: &str) -> Result<String, ApiError> {
    let documents = mitcad_f3d_design::documents(std::path::Path::new(path)).map_err(ApiError)?;
    let mut designs = Vec::new();
    for (label, doc) in &documents {
        let design = mitcad_f3d_design::decode_streams(doc, label).map_err(ApiError)?;
        let items = design.dump.as_ref().map_or(0, |d| d.timeline_items().len());
        designs.push(json!({"label": label, "items": items}));
    }
    Ok(serde_json::to_string_pretty(&json!({"designs": designs})).expect("serializes"))
}

fn file_name(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
}

impl Document {
    /// Imports an .f3d design with its timeline (see the module docs);
    /// returns the import report as JSON (or text).
    pub fn import_f3d_timeline(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        let json = if json.trim().is_empty() { "{}" } else { json };
        let options: TimelineOptions = serde_json::from_str(json)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        if options.list {
            return list_designs(path);
        }
        if options.count_items {
            let counted = crate::f3d_references::replayed_items(path, &options)?;
            return Ok(serde_json::to_string_pretty(&counted).expect("serializes"));
        }
        if options.list_references {
            // The application runs the listing in the import process
            // (mitcad#922: `--import-worker --list-references`), watched by
            // the memory guard like an import; a fault of the readers ends
            // that process, not the application. Not caught here: the
            // application reports the process's end.
            let progress = Arc::new(mitcad_import::Progress::new());
            let listed = MemoryGuard::new(&options)
                .around(&progress, || {
                    // (For tests: a panic as a stream parser's bug would.)
                    mitcad_model::reader_guard::test_panic(path);
                    mitcad_import::reference_folder::list(
                        path,
                        &options.references,
                        &options.reference_files,
                    )
                })
                .map_err(ApiError)?;
            return Ok(serde_json::to_string_pretty(&listed).expect("serializes"));
        }
        let report = self.import_timeline(path, &options)?;
        let json = serde_json::to_string_pretty(&report).expect("the report serializes");
        if let Some(file) = &options.report_path {
            std::fs::write(file, format!("{json}\n"))
                .map_err(|e| ApiError(format!("{file}: {e}")))?;
        }
        Ok(if options.text { report.text() } else { json })
    }

    /// The import of the design; the documents it refers to are imported
    /// first and fill its components of other documents when it is replayed
    /// (mitcad#196), all one undo step.
    pub(crate) fn import_timeline(
        &mut self,
        path: &str,
        options: &TimelineOptions,
    ) -> Result<mitcad_import::ImportReport, ApiError> {
        self.import_design_timeline(path, options)
    }

    /// The import of the design itself.
    fn import_design_timeline(
        &mut self,
        path: &str,
        options: &TimelineOptions,
    ) -> Result<mitcad_import::ImportReport, ApiError> {
        // A job's cancel stops it early (T1e): the modelling items from the
        // one being replayed on take the file's bodies, and the document is
        // the import's all the same. The job's monitor is the import's stop
        // request, not the document's (Document::without_job).
        let stop = self.0.monitor().cloned();
        if let Some(accept) = &options.accept_deviations {
            accept.to_import().map_err(ApiError)?;
        }
        one_answer_to_failures(options.preserve_history, options.no_fallback)?;
        // The choice for retries on the file's exact state (mitcad#283), one
        // for the import, its tries and the documents it refers to.
        let mut options = options.clone();
        if options.retry_choice.is_none() {
            options.retry_choice = Some(Arc::new(retry_choice(
                options.retry_bodies.unwrap_or_default(),
                stop.as_ref(),
            )));
        }
        // One deadline for the import, its tries and the documents it
        // refers to (mitcad#5892), from the start of the design opened.
        if options.deadline.is_none() {
            options.deadline = mitcad_import::ImportDeadline::from_now(options.time_limit);
        }
        let options = &options;
        // The design opened (not a document it refers to) traces its peak
        // memory and the phase it was in at its end (mitcad#5976).
        let opened = options.stack.is_empty();
        if opened {
            start_peak_memory();
        }
        // For the application's UI test: the question asked at the start,
        // as the first retry that would replace a matching body asks it.
        if std::env::var_os("MITCAD_TEST_IMPORT_QUESTION").is_some()
            && let Some(choice) = &options.retry_choice
        {
            choice.decide(
                "the test question",
                "The import's test question (MITCAD_TEST_IMPORT_QUESTION): keep the imported \
                 bodies or replace them with the stored bodies?",
                || !stop.as_ref().is_some_and(|s| s.is_cancelled()),
            );
        }
        let imported = self.without_job(|document| {
            let fresh = document.0.features().next().is_none() && document.0.undo_depth() == 0;
            match options.hang_limit.filter(|s| *s > 0.0) {
                Some(limit) if fresh => document.import_watched(path, options, limit, stop),
                _ => {
                    let progress = Arc::new(mitcad_import::Progress::new());
                    let name = traced_name(path, options);
                    MemoryGuard::new(options).around(&progress, || {
                        trace_phase(&name, "reading the file", options);
                        let prepared = prepare_within(path, options, stop.as_ref(), None)?;
                        trace_phase(&name, "the file read", options);
                        let references = document.references_of(path, options, &prepared);
                        // The time left once the file is read and the
                        // documents it refers to are imported (mitcad#5892).
                        let attempt = Try {
                            time_limit: options.deadline.map(|d| d.left()),
                            no_compare: options.no_compare,
                            progress: Some(progress.clone()),
                            stop,
                            stop_at: first_unreplayed(options),
                            ..Try::default()
                        };
                        trace_phase(&name, "the replay starts", options);
                        let report = document.import_try(
                            &prepared,
                            &references,
                            path,
                            options,
                            &attempt,
                            None,
                        );
                        trace_phase(&name, "the replay ended", options);
                        report
                    })
                }
            }
        });
        if opened {
            trace_peak_memory(options);
        }
        imported
    }

    /// The import on a thread of its own, watched: when it makes no
    /// progress for `limit` seconds (a kernel call that does not return),
    /// the try is given up (`Progress::abandon`: it stops at its next check
    /// and its result is dropped) and the import runs again on a new
    /// document with the item it hung on taking the file's bodies (and the
    /// items before it whose definitions gave no state taking them at once,
    /// without trying their definitions again); hung while
    /// comparing the final bodies, again comparing volumes only; hung
    /// elsewhere, with the stored bodies as they are. Hung after its bodies
    /// are in (their names and appearances, the turn to stand on Z up), it
    /// is not run again: the design comes in as the try kept it before that
    /// step ([`KeptDesign`], mitcad#6827). A given-up thread
    /// keeps its processor until its kernel call returns (mitcad#71). A
    /// try that hung after a stop runs again stopped where it stopped
    /// (where it hung, when it had not seen the stop yet).
    fn import_watched(
        &mut self,
        path: &str,
        options: &TimelineOptions,
        limit: f64,
        stop: Option<Arc<RecomputeMonitor>>,
    ) -> Result<mitcad_import::ImportReport, ApiError> {
        let mut attempt = Try {
            no_compare: options.no_compare,
            stop,
            stop_at: first_unreplayed(options),
            ..Try::default()
        };
        let name = traced_name(path, options);
        trace_phase(&name, "reading the file", options);
        // The file is read once: the tries share its design and bodies.
        let read = prepare_within(path, options, attempt.stop.as_ref(), Some(limit))?;
        let prepared = Arc::new(read);
        trace_phase(&name, "the file read", options);
        // The documents it refers to are imported before the tries (each
        // with a watchdog of its own), and fill its components in each.
        let references = Arc::new(self.references_of(path, options, &prepared));
        let mut warnings = Vec::new();
        // Whether the report says that a try ran again after the time
        // limit was over (once).
        let mut said_over = false;
        for number in 0..=HANG_RETRIES {
            attempt.number = number;
            // The time left of the import's one deadline (mitcad#5892): a
            // try run again does not start the limit again, and once it is
            // over its modelling items take the file's bodies at once.
            attempt.time_limit = options.deadline.map(|d| d.left());
            if number > 0
                && !said_over
                && let Some(deadline) = options.deadline.filter(|d| d.over())
            {
                said_over = true;
                let seconds = deadline.seconds();
                // (A whole message each, to be translated.)
                warnings.push(if options.preserve_history {
                    format!(
                        "the import's time limit of {seconds} s was over when it ran again: its \
                         modeling items kept their places without being tried"
                    )
                } else {
                    format!(
                        "the import's time limit of {seconds} s was over when it ran again: its \
                         modeling items took the file's bodies without being tried"
                    )
                });
            }
            trace_phase(&name, &format!("try {} starts", number + 1), options);
            let progress = Arc::new(mitcad_import::Progress::new());
            attempt.progress = Some(progress.clone());
            let mut guard = MemoryGuard::new(options);
            guard.check(&progress);
            let (sender, receiver) = std::sync::mpsc::channel();
            let kept = Arc::new(KeptDesign::default());
            let keeping = Arc::clone(&kept);
            let (path_owned, options_owned, try_owned, prepared_shared, references_shared) = (
                path.to_owned(),
                options.clone(),
                attempt.clone(),
                prepared.clone(),
                references.clone(),
            );
            let watched = progress.clone();
            let thread = TryThread::new();
            let ended = TryEnd(thread.clone());
            let stack = spawn_import(move || {
                // Dropped last, once the try's document and shapes are gone.
                let _ended = ended;
                // For tests, stall the top-level replay before its first item
                // so the watchdog retries: `start` every try with a timeline
                // (the stored bodies alone come in in the end), `first` the
                // first try only (mitcad#5892: a try run again with the time
                // limit over keeps the timeline's structure).
                if !try_owned.bodies_only
                    && options_owned.stack.is_empty()
                    && std::env::var_os("MITCAD_IMPORT_STALL")
                        .is_some_and(|v| v == "start" || (v == "first" && try_owned.number == 0))
                {
                    while !watched.abandoned() {
                        std::thread::sleep(MEMORY_POLL);
                    }
                    return;
                }
                let mut document = Document(mitcad_model::Document::new(OcctKernel));
                let result = document.import_try(
                    &prepared_shared,
                    &references_shared,
                    &path_owned,
                    &options_owned,
                    &try_owned,
                    Some(&*keeping),
                );
                drop(keeping);
                drop(prepared_shared);
                drop(references_shared);
                drop(try_owned);
                // A try given up (mitcad#71) stopped early: what it made is
                // dropped here, never reported.
                if !watched.abandoned() {
                    let _ = sender.send(Handover((document, result)));
                }
            })
            .map_err(|e| {
                ApiError(if warnings.is_empty() {
                    format!("cannot start the import: {e}")
                } else {
                    // The abandoned tries still hold their stacks and memory.
                    format!(
                        "cannot start the import again after the geometry kernel hung ({}): \
                         no memory is left for a new import thread while the abandoned one \
                         holds its own ({e})",
                        warnings.join("; ")
                    )
                })
            })?;
            if stack < IMPORT_STACK {
                warnings.push(format!(
                    "the import ran on a {} MiB stack instead of {} MiB (the memory left{})",
                    stack >> 20,
                    IMPORT_STACK >> 20,
                    if warnings.is_empty() {
                        String::new()
                    } else {
                        " beside the abandoned try".to_owned()
                    }
                ));
            }
            let mut step = u64::MAX;
            let mut moved = Instant::now();
            let mut traced = Instant::now();
            let hung = loop {
                match receiver.recv_timeout(MEMORY_POLL) {
                    Ok(Handover((document, result))) => {
                        trace_phase(&name, &format!("try {} ended", number + 1), options);
                        let mut report = result?;
                        // An assembly can keep all its bodies in other
                        // documents. Retrying without its structure can then
                        // produce an empty design instead of a recovery.
                        if attempt.bodies_only && holds_nothing(&document.0) {
                            return Err(ApiError(
                                "the import stopped before it could recover the design".to_owned(),
                            ));
                        }
                        if let Some(design) = report.designs.first_mut() {
                            design.warnings.extend(warnings);
                        }
                        *self = document;
                        return Ok(report);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        guard.check(&progress);
                        let now = progress.steps();
                        if traced.elapsed() >= TRACE_EVERY && mitcad_import::tracing() {
                            traced = Instant::now();
                            trace_phase(
                                &name,
                                &format!(
                                    "try {} at {}, {now} steps, memory low {} times",
                                    number + 1,
                                    traced_item(progress.item.load(Ordering::Relaxed)),
                                    progress.memory_lows()
                                ),
                                options,
                            );
                        }
                        if now != step {
                            step = now;
                            moved = Instant::now();
                        } else if moved.elapsed().as_secs_f64() > limit {
                            let item = progress.item.load(Ordering::Relaxed);
                            trace_phase(
                                &name,
                                &format!(
                                    "try {} made no progress for {limit} s at {}: given up",
                                    number + 1,
                                    traced_item(item)
                                ),
                                options,
                            );
                            // The try stops once its kernel call returns
                            // (or at once, where the call stops on request),
                            // so it does not compete with the next one.
                            progress.abandon();
                            thread.abandon();
                            // (The design is there but for that step: no
                            // other try, mitcad#6827.)
                            if let Some(warning) = given_up_after(item, limit)
                                && let Some((document, design)) = kept.take()
                                && !(attempt.bodies_only && holds_nothing(&document))
                            {
                                trace_phase(&name, "the design kept before that taken", options);
                                let mut report =
                                    import_report(path, &prepared, &references, &document, design);
                                if let Some(design) = report.designs.first_mut() {
                                    design.warnings.extend(warnings);
                                    design.warnings.push(warning);
                                }
                                *self = Document(document);
                                return Ok(report);
                            }
                            // (Its memory freed before the next try, where
                            // its kernel call returns within the limit; a
                            // try that still runs then holds its memory, and
                            // the next one starts beside it only with room
                            // for it, mitcad#5892.)
                            if !thread.wait_ended(Duration::from_secs_f64(limit)) {
                                room_beside_abandoned(&thread, options, limit, &name)?;
                            }
                            break item;
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(ApiError("the import stopped without a result".to_owned()));
                    }
                }
            };
            // The items before the one it hung on replay as before: those
            // whose definitions gave no state take the file's bodies at once.
            for (item, reason) in progress.failed_items() {
                if !attempt.failed.iter().any(|(i, _)| *i == item) {
                    attempt.failed.push((item, reason));
                }
            }
            if attempt.stop.as_ref().is_some_and(|s| s.is_cancelled()) {
                attempt.stop_at = Some(progress.stopped_at().unwrap_or(match hung {
                    i if i >= 0 => i,
                    mitcad_import::Progress::STARTING => i64::MIN,
                    _ => i64::MAX,
                }));
                attempt.stop = None;
            }
            let what = match hung {
                mitcad_import::Progress::FINISHING if !attempt.no_compare => {
                    attempt.no_compare = true;
                    "comparing the final bodies; they are compared by volume only".to_owned()
                }
                i if i >= 0 && !attempt.hung.contains(&i) && !attempt.bodies_only => {
                    attempt.hung.push(i);
                    if options.preserve_history {
                        format!("timeline item {i}; it keeps its place without a result")
                    } else {
                        format!("timeline item {i}; it takes the file's bodies")
                    }
                }
                // Before the first item with the time limit over
                // (mitcad#5892): once more with the timeline, all its
                // modelling items taking the file's bodies, so that an
                // assembly whose bodies are in other documents keeps its
                // components and occurrences; the stored bodies alone only
                // after that.
                mitcad_import::Progress::STARTING
                    if !attempt.bodies_only
                        && !attempt.past_deadline
                        && options.deadline.is_some_and(|d| d.over()) =>
                {
                    attempt.past_deadline = true;
                    if options.preserve_history {
                        "the import before its first item; it runs again with the time limit \
                         over, every modeling item keeping its place without a result"
                            .to_owned()
                    } else {
                        "the import before its first item; it runs again with the time limit \
                         over, every modeling item taking the file's bodies"
                            .to_owned()
                    }
                }
                // Never the stored bodies in place of the history
                // (mitcad#7372).
                _ if options.preserve_history => return Err(history_not_preserved(limit)),
                _ if !attempt.bodies_only => {
                    attempt.bodies_only = true;
                    "the import; the stored bodies come in without the timeline".to_owned()
                }
                _ => break,
            };
            warnings.push(format!(
                "the geometry kernel did not return for {limit} s on {what}"
            ));
        }
        Err(ApiError(format!(
            "the import of {path} hung in the geometry kernel"
        )))
    }

    /// The documents the prepared design refers to, imported from their
    /// files (mitcad#196); none for an import without references.
    fn references_of(
        &mut self,
        path: &str,
        options: &TimelineOptions,
        prepared: &Prepared,
    ) -> References {
        match &prepared.dump {
            Some(dump) if !options.no_references => {
                // (The design's own timeline keeps its share of the time.)
                let options = TimelineOptions {
                    deadline: options.deadline.map(|d| d.share(DOCUMENTS_SHARE)),
                    ..options.clone()
                };
                self.load_references(path, &prepared.label, &options, dump)
            }
            _ => References::default(),
        }
    }

    /// One try of the import of a prepared file into this document; `keep`
    /// is given the design before its last steps
    /// ([`mitcad_import::KeepDesign`]).
    fn import_try(
        &mut self,
        prepared: &Prepared,
        references: &References,
        path: &str,
        options: &TimelineOptions,
        attempt: &Try,
        keep: Option<&KeptDesign>,
    ) -> Result<mitcad_import::ImportReport, ApiError> {
        // The import tries many definitions on imported geometry; an OCCT
        // crash in one of them is then an error of that attempt.
        crate::kernel::exchange::ffi::catch_occt_crashes();
        // A kernel call that never returns, for the tests (mitcad#82; the
        // importer has another, `compare`): every try builds the file's
        // bodies over and over without progress, so the import ends hung
        // while the threads the watchdog gave up still run in the kernel.
        if std::env::var_os("MITCAD_IMPORT_STALL").is_some_and(|v| v == "busy") {
            let geometry = F3dGeometry::new(prepared.file.clone());
            loop {
                for v in 0..geometry.built.len() {
                    let _ = geometry.heal(v);
                }
                if geometry.built.is_empty() {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        // Without a design segment, the stored bodies come in as they are
        // (the importer compares and replaces the empty replay).
        let bodies_only = Dump {
            source: Some(mitcad_dump::Source {
                mode: Some("f3d_stream".to_owned()),
                file: Some(prepared.label.clone()),
                ..Default::default()
            }),
            // The stored bodies keep the file's appearances (mitcad#228).
            f3d: prepared
                .dump
                .as_ref()
                .and_then(|d| d.f3d.as_ref())
                .and_then(|f| f.appearance.clone())
                .map(|a| mitcad_dump::DumpF3d {
                    appearance: Some(a),
                    ..Default::default()
                }),
            // The design's length unit and its named views (its up
            // direction, mitcad#1937).
            document: prepared
                .dump
                .as_ref()
                .and_then(|d| d.document.as_ref())
                .map(|d| mitcad_dump::Document {
                    default_length_units: d.default_length_units.clone(),
                    named_views: d.named_views.clone(),
                    ..Default::default()
                }),
            ..Dump::default()
        };
        let dump = match &prepared.dump {
            Some(dump) if !attempt.bodies_only => dump,
            _ => &bodies_only,
        };
        let mut geometry = F3dGeometry::new(prepared.file.clone());
        let import_options = mitcad_import::Options {
            verify: !options.no_verify,
            fallback: !options.no_fallback,
            preserve_history: options.preserve_history,
            compare: !attempt.no_compare,
            undo_label: Some(format!("Import {}", file_name(path))),
            // (What is left of the deadline: 0 once it is over, mitcad#5892.)
            time_limit: attempt.time_limit,
            hung_items: attempt.hung.clone(),
            progress: attempt.progress.clone(),
            stop: attempt.stop.clone(),
            stop_at: attempt.stop_at,
            replay_only: options.replay_items.clone(),
            failed_items: attempt.failed.clone(),
            threads: options.threads.unwrap_or(1).max(1),
            item_seconds: mitcad_import::Options::item_seconds_of(options.item_seconds),
            own_start_scale: own_start_scale(options),
            // A slower machine's tests (MITCAD_TEST_TIME_SCALE, mitcad#2683):
            // every time of an item that many times as long; 1 for users.
            time_scale: f64::from(mitcad_model::abandon::test_time_scale()),
            spawn: Some(worker_spawner()),
            commands: Some(import_commands()),
            geometric_tolerance: options
                .geometric_tolerance
                .filter(|t| t.is_finite() && *t > 0.0)
                .unwrap_or(mitcad_import::DEFAULT_GEOMETRIC_TOLERANCE),
            retry_bodies: options.retry_choice.clone(),
            accept_deviations: options
                .accept_deviations
                .as_ref()
                .and_then(|a| a.to_import().ok())
                .unwrap_or_default(),
            // The design opened stands on Z up; the documents it refers to
            // keep their coordinates, which its placements of them assume
            // (mitcad#1937).
            upright: options.stack.is_empty(),
            document_name: options.document_name.clone(),
            // Derives made in a design being imported around this one
            // (mitcad#2966).
            context_derives: prepared
                .dump
                .as_ref()
                .map(|d| crate::f3d_references::context_derives(path, &prepared.label, options, d))
                .unwrap_or_default(),
            // Documents found only at another version (mitcad#4035).
            other_versions: references.other_versions().to_vec(),
            learn: options
                .learn
                .clone()
                .or_else(|| std::env::var("MITCAD_IMPORT_LEARN").ok())
                .filter(|d| !d.is_empty())
                .map(|dir| mitcad_import::learn::LearnOptions {
                    dir: dir.into(),
                    path: Some(path.into()),
                }),
            ..mitcad_import::Options::default()
        };
        // The documents the design refers to fill its components of other
        // documents before its items are replayed (mitcad#196).
        let sources = references.sources();
        let design = mitcad_import::import_design_kept(
            &mut self.0,
            dump,
            &mut geometry,
            &import_options,
            references.has_documents().then_some(&sources),
            keep.map(|k| k as &dyn mitcad_import::KeepDesign<OcctKernel>),
        );
        if mitcad_import::tracing() {
            eprintln!(
                "import: [{:.2}] the design's replay ended",
                mitcad_import::trace_clock()
            );
        }
        let report = import_report(path, prepared, references, &self.0, design);
        if mitcad_import::tracing() {
            eprintln!(
                "import: [{:.2}] the documents' entries finished",
                mitcad_import::trace_clock()
            );
        }
        Ok(report)
    }

    /// `{"cmd": "import_f3d", "path": ..., ...}`: the timeline import as a
    /// document command (the model's commands cannot reach the file's
    /// bodies).
    pub fn import_f3d_command(&mut self, mut command: Value) -> Result<Value, ApiError> {
        let path = command
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError("import_f3d needs a \"path\"".to_owned()))?
            .to_owned();
        if let Some(map) = command.as_object_mut() {
            map.remove("cmd");
            map.remove("path");
        }
        let options: TimelineOptions = serde_json::from_value(command)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let report = self.import_timeline(&path, &options)?;
        let design = &report.designs[0];
        let counts: HashMap<&str, usize> = design
            .counts()
            .into_iter()
            .map(|(o, n)| (o.as_str(), n))
            .collect();
        Ok(json!({
            "file": report.file,
            "design": design.label,
            "items": design.items.len(),
            "counts": counts,
            // What the outcomes left out and the warnings (mitcad#1040).
            "notices": mitcad_model::notice::to_json(&design.notices()),
            "report": serde_json::to_value(&report).expect("the report serializes"),
        }))
    }
}
