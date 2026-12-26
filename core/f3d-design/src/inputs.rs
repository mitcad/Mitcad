// SPDX-License-Identifier: MIT
//! Feature inputs found in the ASM history.
//!
//! The streams name a feature's face, edge and body inputs by the names the
//! bodies carry ([`super::recipe`], [`mitcad_f3d_names`]). The entities exist in
//! the history state before the item: the `.smbh` blobs rolled back to just
//! before the item's own state (its `_f3d.result_no`; for an item
//! suppressed in the file, which has none, the state after the last item
//! of its component before it: [`starts`], mitcad#180). There they are found
//! by their names (some inputs name faces as they were a few states
//! earlier: those states are searched next, up to [`EARLIER`] back), and
//! their geometry goes into the fingerprints, as an
//! external dump gives it (cm): edges get `mid_point`, `length`,
//! `start_point` and `end_point` (and `_f3d.direction`, their own
//! direction at the middle); a thread's cylindrical faces their
//! `geometry` (`Cylinder`: origin, axis, radius) and `point_on_face`. A
//! fillet's or chamfer's face selections become the edges of the faces
//! (mitcad#96). `_f3d.found` says where the entity was found or why not.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

use mitcad_asm::asm::AsmFile;
use mitcad_asm::asm::history::History;
use mitcad_f3d_file::container::F3dFile;
use mitcad_f3d_names::{
    BODY_NOT_IN_STATE as NOT_IN_STATE, EdgeGeometry, NamedState, recipe_program, recipe_proofs,
    transition,
};

use serde_json::{Map, Value};

use super::build::{PARKED_MEMBERS, is_undecoded};
use super::f3d_links::{link_by_items, named_rows};
use super::ir::{
    Detail, Dump, EdgeSet, EntityName, Fingerprint, FingerprintF3d, Geometry, Mat4, Reference,
    TimelineItem,
};

/// A history blob of the document.
struct Blob {
    entry: String,
    file: AsmFile,
    history: History,
}

/// A `.smb` blob of the document (no history): its bodies as it stores
/// them, the design's and the features' tools and sketch faces alike.
struct PlainBlob {
    entry: String,
    file: AsmFile,
}

/// The history's blobs, read when an item first needs them (by one
/// thread; the others wait for them), and the `.smb` blobs, read when a
/// body is first looked for there ([`stored_copy`]).
#[derive(Default)]
struct Blobs(
    std::sync::OnceLock<Vec<Blob>>,
    std::sync::OnceLock<Vec<PlainBlob>>,
);

impl Blobs {
    fn get(&self, doc: &F3dFile) -> &[Blob] {
        self.0.get_or_init(|| history_blobs(doc))
    }

    fn plain(&self, doc: &F3dFile) -> &[PlainBlob] {
        self.1.get_or_init(|| plain_blobs(doc))
    }
}

// History states named once (mitcad#246).

/// The history's blobs with their named states, each (blob, state) named
/// once while it is kept and shared by every item (and thread) that looks
/// in it: the items before and after one look in the same states (an item's
/// earlier states are the states before the items before it), and an item
/// looks in its own state for its bodies, its faces and its edges. A state
/// is a function of the blob and the position alone, so what is found does
/// not depend on what is kept. The states last used are kept within
/// [`KEPT_STATES`] (naming every state at once ran a large design out of
/// memory, mitcad#132).
struct States<'a> {
    blobs: &'a Blobs,
    doc: &'a F3dFile,
    kept: Mutex<Kept<'a>>,
    /// [`KEPT_STATES`].
    budget: usize,
    /// The states whose whole circles [`circle_seams`] reads after the
    /// items ([`seam_states`]), and those circles, taken when the state is
    /// named (they are few; the state itself is not kept that long).
    circle_states: OnceLock<std::collections::HashSet<(usize, usize)>>,
    circles: Mutex<HashMap<(usize, usize), Circles>>,
}

/// A state's whole circles ([`closed_circles`]).
type Circles = Arc<Vec<ClosedCircle>>;

/// How large the named states [`States`] keeps may be in all
/// ([`NamedState::size`]; with the one just named): two or three states of
/// a design whose bodies have 38 000 faces (each counts about 160 000 to
/// 220 000, some 30 MB), for an item's own state and the next items'.
///
/// More is not worth its memory: an item that does not find an input looks
/// up to [`EARLIER`] states back, the states of the items before it, so
/// naming each state of that design once took keeping about twelve (155
/// namings of its 135 states instead of 184 with this budget, 234 before
/// mitcad#246), and with threads finding the inputs runs beside the
/// conversion of the bodies, where the import's memory peaks: twelve
/// states raised that peak from 3.6 to 4.1 GB. Keeping all took 5.7 GB.
const KEPT_STATES: usize = 500_000;

/// A named state, built once by the first who asks for it (the others
/// wait for it).
type Shared<'a> = Arc<OnceLock<Arc<NamedState<'a>>>>;

#[derive(Default)]
struct Kept<'a> {
    /// By (blob, `k` of `view(k)`): the state, when it was last asked for
    /// (by `clock`), and its size once it is named (0 before).
    states: HashMap<(usize, usize), (Shared<'a>, u64, usize)>,
    clock: u64,
    size: usize,
}

impl<'a> States<'a> {
    fn new(blobs: &'a Blobs, doc: &'a F3dFile) -> Self {
        States {
            blobs,
            doc,
            kept: Mutex::new(Kept::default()),
            budget: KEPT_STATES,
            circle_states: OnceLock::new(),
            circles: Mutex::new(HashMap::new()),
        }
    }

    /// The whole circles among the edges of blob `b` with `k` states rolled
    /// back ([`closed_circles`]).
    fn closed_circles(&self, b: usize, k: usize) -> Circles {
        let kept = || {
            self.circles
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&(b, k))
                .cloned()
        };
        if let Some(circles) = kept() {
            return circles;
        }
        let state = self.get(b, k);
        // (Kept when it was named just now.)
        kept().unwrap_or_else(|| Arc::new(closed_circles(&state)))
    }

    /// Keeps the whole circles of a state just named, when [`circle_seams`]
    /// will read them.
    fn keep_circles(&self, b: usize, k: usize, state: &NamedState) {
        if !self
            .circle_states
            .get()
            .is_some_and(|wanted| wanted.contains(&(b, k)))
        {
            return;
        }
        let circles = Arc::new(closed_circles(state));
        self.circles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert((b, k), circles);
    }

    fn blobs(&self) -> &'a [Blob] {
        self.blobs.get(self.doc)
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept<'a>> {
        self.kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Blob `b` with its newest `k` states rolled back (`view(k)`), named.
    fn get(&self, b: usize, k: usize) -> Arc<NamedState<'a>> {
        let shared = {
            let mut kept = self.kept();
            kept.clock += 1;
            let clock = kept.clock;
            let entry = kept
                .states
                .entry((b, k))
                .or_insert_with(|| (Shared::default(), 0, 0));
            entry.1 = clock;
            entry.0.clone()
        };
        let state = shared
            .get_or_init(|| {
                let blob = &self.blobs()[b];
                let state = NamedState::new(&blob.file, Some(blob.history.view(k)));
                self.keep_circles(b, k, &state);
                Arc::new(state)
            })
            .clone();
        let mut kept = self.kept();
        let size = state.size();
        let new = match kept.states.get_mut(&(b, k)) {
            Some(entry) if entry.2 == 0 && Arc::ptr_eq(&entry.0, &shared) => {
                entry.2 = size;
                true
            }
            _ => false,
        };
        if new {
            kept.size += size;
        }
        // The states used longest ago go first, until the rest fit.
        while kept.size > self.budget {
            let oldest = kept
                .states
                .iter()
                .filter(|(key, entry)| **key != (b, k) && entry.2 > 0)
                .min_by_key(|(_, entry)| entry.1)
                .map(|(key, _)| *key);
            let Some(key) = oldest else { break };
            if let Some((_, _, size)) = kept.states.remove(&key) {
                kept.size -= size;
            }
        }
        state
    }
}

// Inputs on other components' bodies (mitcad#161).

/// A timeline item's ASM state and owner, for finding inputs in other
/// components' histories.
#[derive(Clone, Copy, Debug, Default)]
struct Point {
    /// Its `_f3d.result_no`, when it has a state.
    result: Option<i64>,
    /// The component that owns it (`_f3d.component`).
    owner: Option<u64>,
    /// It is suppressed in the file and may change bodies (not a sketch or
    /// construction geometry): the states after it lack what it would make
    /// ([`Timeline::suppressed_since_state`], mitcad#4363).
    suppressed: bool,
}

/// The timeline's items as [`Point`]s, in order, and the history blobs'
/// components (worked out once a lookup needs them).
struct Timeline {
    points: Vec<Point>,
    links: std::sync::OnceLock<Vec<Option<u64>>>,
    /// The fillets and chamfers (positions) whose members carry each
    /// lineage key (mitcad#4386, [`lineage_blob`]).
    lineage: HashMap<Vec<String>, Vec<usize>>,
}

impl Timeline {
    fn new(items: &[TimelineItem]) -> Self {
        let mut lineage: HashMap<Vec<String>, Vec<usize>> = HashMap::new();
        for (position, item) in items.iter().enumerate() {
            for key in item.detail.as_ref().map(member_keys).unwrap_or_default() {
                lineage.entry(key).or_default().push(position);
            }
        }
        let points = items
            .iter()
            .map(|item| {
                let f = item.f3d.as_ref();
                Point {
                    result: f
                        .and_then(|f| f.result_no)
                        .filter(|&r| r > 0)
                        .map(i64::from),
                    owner: f.and_then(|f| f.component),
                    suppressed: item.file_state() == super::decode::ItemState::Suppressed
                        && !item
                            .object_type()
                            .is_some_and(|t| t == "Sketch" || t.starts_with("Construction")),
                }
            })
            .collect();
        Timeline {
            points,
            links: std::sync::OnceLock::new(),
            lineage,
        }
    }

    /// The component (object id) of each history blob: the one whose
    /// items name most of the blob's operations, where that blob is also
    /// the one whose operations its items name most (the numbers count
    /// per component, so components' items name other blobs' numbers too).
    /// By the import's own rule ([`link_by_items`]): the blobs are settled
    /// one after another, and a blob or component once settled is no rival
    /// of the others (mitcad#6465).
    fn links(&self, blobs: &[Blob]) -> &[Option<u64>] {
        self.links.get_or_init(|| {
            let operations: Vec<HashMap<i64, usize>> = blobs
                .iter()
                .map(|b| {
                    let states = b.history.states.iter().enumerate();
                    states.map(|(k, s)| (s.id, k)).collect()
                })
                .collect();
            let items = self
                .points
                .iter()
                .filter_map(|p| Some((p.result?, p.owner)));
            let rows = named_rows(operations.iter().enumerate(), items);
            let mut links = vec![None; blobs.len()];
            let taken = std::collections::HashSet::new();
            for (b, component) in link_by_items(&rows, &taken).links {
                links[b] = Some(component);
            }
            links
        })
    }

    /// Whether an item of the component of the item at `position`, after
    /// the last of the component's items with a state of its own and
    /// before it, is suppressed in the file and may change bodies
    /// (mitcad#4363): the state the item's inputs are looked for in then
    /// lacks what those items would make (a suppressed fillet of the edges
    /// between a suppressed cut's floor and the faces of an earlier cut).
    fn suppressed_since_state(&self, position: usize) -> bool {
        let Some(owner) = self.points.get(position).and_then(|p| p.owner) else {
            return false;
        };
        for p in self.points[..position]
            .iter()
            .rev()
            .filter(|p| p.owner == Some(owner))
        {
            if p.suppressed {
                return true;
            }
            if p.result.is_some() {
                return false;
            }
        }
        false
    }

    /// The state of blob `b` at the item at `position` of the timeline:
    /// its position in the blob's states (newest first; the state after
    /// it is `view(k)`) of the last item before it whose operation the
    /// blob holds, of the blob's component. Where none of the component's
    /// items with an operation comes before, the state before the first
    /// one at or after it (mitcad#4134: bodies moved into a new component
    /// by an item of the parent, which names no operation of the new
    /// component's history, are that history's first state, and a datum
    /// through their vertices comes before the component's first feature).
    /// None when the blob has no component or none of its items has an
    /// operation the blob holds.
    fn state_at(&self, blobs: &[Blob], b: usize, position: usize) -> Option<usize> {
        let component = self.links(blobs).get(b).copied().flatten()?;
        self.state_of(blobs, b, component, position)
    }

    /// [`Timeline::state_at`] for a component given (object id) rather
    /// than the one the blob is linked to (mitcad#5238: a relationship
    /// side's component, which its occurrence names, and a blob no
    /// component is linked to): the state of blob `b` after the last of
    /// `component`'s items before `position` whose operation the blob
    /// holds, else before the first one at or after it.
    fn state_of(&self, blobs: &[Blob], b: usize, component: u64, position: usize) -> Option<usize> {
        let blob = &blobs[b];
        let at = |p: &Point| {
            let r = p.result?;
            blob.history.states.iter().position(|s| s.id == r)
        };
        let split = position.min(self.points.len());
        let (before, after) = self.points.split_at(split);
        before
            .iter()
            .rev()
            .filter(|p| p.owner == Some(component))
            .find_map(at)
            .or_else(|| {
                after
                    .iter()
                    .filter(|p| p.owner == Some(component))
                    .find_map(at)
                    .map(|k| k + 1)
            })
    }
}

// Inputs of items suppressed in the file (mitcad#180).

/// Where an item's inputs are looked for in its own component's history:
/// per blob that holds its start, the blob's index and the position `k`
/// (states newest first) whose `view(k)` holds the bodies just before
/// the item. That is the state before the item's own (`result`); for an
/// item suppressed in the file, which the file keeps no result for, the
/// state after the last item of its component before it
/// ([`Timeline::state_at`]): the bodies it would change if unsuppressed.
fn starts(at: &At, blobs: &[Blob], result: Option<i32>) -> Vec<(usize, usize)> {
    match result.filter(|&r| r > 0) {
        Some(r) => blobs
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let pos = b.history.states.iter().position(|s| s.id == i64::from(r))?;
                Some((i, pos + 1))
            })
            .collect(),
        None if at.suppressed => {
            let Some(owner) = at.timeline.points.get(at.position).and_then(|p| p.owner) else {
                return Vec::new();
            };
            let links = at.timeline.links(blobs);
            (0..blobs.len())
                .filter(|&b| links.get(b).copied().flatten() == Some(owner))
                .filter_map(|b| Some((b, at.timeline.state_at(blobs, b, at.position)?)))
                .collect()
        }
        None => Vec::new(),
    }
}

/// What the found inputs' notes say the state is ([`starts`]): `state r`,
/// or for an item suppressed in the file `item n`.
fn start_label(at: &At, result: Option<i32>) -> String {
    match result.filter(|&r| r > 0) {
        Some(r) => format!("state {r}"),
        None => format!("item {} (suppressed in the file)", at.position),
    }
}

/// Why an item's inputs are not looked for when [`starts`] gives no
/// blob.
fn no_start(at: &At, result: Option<i32>) -> String {
    match result.filter(|&r| r > 0) {
        Some(r) => no_state_held(r),
        None if at.suppressed => NO_STATE_SUPPRESSED.to_owned(),
        None => NO_STATE_ITEM.to_owned(),
    }
}

/// [`no_start`]'s notes (`_f3d.found`): no ASM history holds the item's
/// state `r`, ...
fn no_state_held(r: i32) -> String {
    format!("no ASM history holds state {r}")
}
/// ... an item suppressed in the file (or rolled back) whose component's
/// history holds no state before it, ...
const NO_STATE_SUPPRESSED: &str =
    "suppressed in the file: no ASM history of its component holds a state before it";
/// ... an item without an ASM state.
const NO_STATE_ITEM: &str = "the item has no ASM state";

/// The note of an edge input of an item suppressed in the file that the
/// state before it does not hold a face of ([`unmade_face`], mitcad#4177).
pub const NO_STATE_UNMADE_FACE: &str = "suppressed in the file: a face of the edge is in no state \
     of its component's history (an item suppressed before it would make it)";

/// What an edge input not found is noted as: for an item suppressed in
/// the file (`suppressed`: it has no result of its own), an edge a face
/// of which is not in the state looked in is noted as in no state
/// ([`NO_STATE_UNMADE_FACE`]); else as it was. That state is the one after
/// the last item before it that the file keeps a result for ([`starts`]),
/// without what the items suppressed before it would make: a reported
/// design's suppressed fillets round the edges of a suppressed cut, whose
/// faces no state of the file holds (mitcad#4177). The import then looks
/// for the edge on its replay, by the curve the input stores and by its
/// names, where those items are built.
///
/// Where an item of its component suppressed before it may change bodies
/// (`after_suppressed`, [`Timeline::suppressed_since_state`]), an edge
/// both faces of which are in the state but meet in no edge there is noted
/// so too (mitcad#4363): a face of it as its names give it is the one that
/// item makes (a suppressed fillet of the edges between a suppressed cut's
/// floor, named after the face it was sunk into, and an earlier cut's
/// sides, which meet only once the cut is made).
fn unmade_face(found: Option<String>, suppressed: bool, after_suppressed: bool) -> Option<String> {
    match found {
        Some(f) if suppressed && f == mitcad_f3d_names::EDGE_FACE_NOT_IN_STATE => {
            Some(NO_STATE_UNMADE_FACE.to_owned())
        }
        Some(f) if suppressed && after_suppressed && f.starts_with(NO_EDGE_BETWEEN) => {
            Some(NO_STATE_UNMADE_FACE.to_owned())
        }
        found => found,
    }
}

/// How the names of an edge input whose two faces are in the state but meet
/// in no edge there fail (`mitcad_f3d_names`).
const NO_EDGE_BETWEEN: &str = "no edge between the faces named";

/// Whether what the names of an input gave (`found`) is an edge of a
/// suppressed item found only some states before the state the item would
/// work on (mitcad#6282): that state no longer has it.
pub fn found_before_suppressed(found: &str) -> bool {
    // (Word by word: these are no texts of the user's.)
    let words: Vec<&str> = found.split_whitespace().collect();
    words.windows(3).any(|w| w == ["states", "before", "item"])
        && words.ends_with(&["(suppressed", "in", "the", "file)"])
}

/// Whether an input's `_f3d.found` says that no state of the file's
/// history was there to look for it in ([`no_start`]): the input was never
/// looked for by its names, so the import may find it by what else the
/// input stores (an edge input's curve, mitcad#3987). Also an edge of an
/// item suppressed in the file a face of which an item suppressed before it
/// would make ([`NO_STATE_UNMADE_FACE`], mitcad#4177).
pub fn found_in_no_state(found: &str) -> bool {
    found == NO_STATE_SUPPRESSED
        || found == NO_STATE_ITEM
        || found == NO_STATE_UNMADE_FACE
        || found
            .rsplit_once(' ')
            .and_then(|(_, r)| r.parse::<i32>().ok())
            .is_some_and(|r| r > 0 && found == no_state_held(r))
}

/// An item's own result number.
fn input_result(item: &TimelineItem) -> Option<i32> {
    item.f3d.as_ref().and_then(|f| f.result_no)
}

/// The file keeps no result for the item: it is suppressed, or after the
/// timeline marker (rolled back; its result number is -1 or one
/// the history no longer holds). Its inputs are looked for in the state
/// after the last item before it.
fn no_result_state(item: &TimelineItem) -> bool {
    item.file_state() == super::decode::ItemState::Suppressed || item.is_rolled_back == Some(true)
}

/// [`input_result`], or -1 for an item the file keeps no result for.
fn result_of(item: &TimelineItem, at: &At) -> Option<i32> {
    input_result(item).map(|r| if at.suppressed { -1 } else { r })
}

/// How many inputs were found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    pub found: usize,
    pub not_found: usize,
}

/// The edge and face fingerprints of an item's detail that carry names and
/// no geometry yet: fillet and chamfer edges, a thread's faces, the face an
/// extrusion goes up to.
fn named_entities(detail: &mut Detail) -> Vec<&mut Fingerprint> {
    // (A fillet's or chamfer's faces left after [`expand_faces`] were not
    // found.) A thread's faces and an extrusion's object are faces.
    let faces = matches!(
        detail,
        Detail::Thread(_)
            | Detail::Extrude(_)
            | Detail::Shell(_)
            | Detail::OffsetFaces(_)
            | Detail::Hole(_)
            | Detail::Revolve(_)
            | Detail::Primitive(_)
            | Detail::Coil(_)
            | Detail::Emboss(_)
            | Detail::MoveFace(_)
            | Detail::Draft(_)
    );
    let refs: Vec<&mut Reference> = match detail {
        Detail::Fillet(f) => f
            .edge_sets
            .iter_mut()
            .flatten()
            .flat_map(|s| s.edges.iter_mut().flatten())
            .collect(),
        Detail::Chamfer(c) => c
            .edge_sets
            .iter_mut()
            .flatten()
            .flat_map(|s| s.edges.iter_mut().flatten())
            .collect(),
        Detail::Thread(t) => t.input_cylindrical_faces.iter_mut().flatten().collect(),
        // The face an extrusion's extent goes up to (mitcad#96), the face
        // it starts on (mitcad#641), and the faces its profile selects
        // (mitcad#169).
        Detail::Extrude(x) => [&mut x.extent_one, &mut x.extent_two, &mut x.start_extent]
            .into_iter()
            .flatten()
            .filter_map(|d| d.entity.as_mut())
            .chain(x.profile.iter_mut().flatten())
            .collect(),
        // A shell's removed faces and offset faces (mitcad#154).
        Detail::Shell(s) => s.input_entities.iter_mut().flatten().collect(),
        Detail::OffsetFaces(o) => o.input_faces.iter_mut().flatten().collect(),
        // A revolution's axis face or edge.
        Detail::Revolve(r) => r.axis.iter_mut().collect(),
        // The face a primitive or a coil stands on (mitcad#25).
        Detail::Primitive(p) => p.plane.iter_mut().collect(),
        Detail::Coil(c) => c.plane.iter_mut().collect(),
        // The face an emboss lies on (mitcad#458).
        Detail::Emboss(e) => e.input_faces.iter_mut().flatten().collect(),
        // The faces a move face moves (mitcad#343).
        Detail::MoveFace(m) => m.faces.iter_mut().flatten().collect(),
        // A draft's faces, its neutral face and a parting tool's faces
        // (mitcad#1363).
        Detail::Draft(d) => {
            let d = &mut **d;
            d.input_faces
                .iter_mut()
                .flatten()
                .chain(d.plane.iter_mut())
                .chain(d.neutral_faces.iter_mut().flatten())
                .chain(d.parting_tool.iter_mut().flatten())
                .collect()
        }
        // A hole's position: its face and the two edges it is measured
        // from.
        Detail::Hole(h) => h
            .hole_position_definition
            .iter_mut()
            .flat_map(|p| [&mut p.planar_entity, &mut p.edge_one, &mut p.edge_two])
            .flatten()
            .collect(),
        _ => Vec::new(),
    };
    refs.into_iter()
        .filter_map(|r| match r {
            // (A member whose recipe does not decode has no names to find
            // it by: mitcad#4386.)
            Reference::Edge(_) if is_undecoded(r) => None,
            Reference::Edge(fp) if fp.mid_point.is_none() && fp.f3d.is_some() => Some(&mut **fp),
            Reference::Face(fp) if faces && fp.point_on_face.is_none() && fp.f3d.is_some() => {
                Some(&mut **fp)
            }
            _ => None,
        })
        .collect()
}

/// Writes the geometry of face `i` of a history state into a face
/// fingerprint (cm).
pub(crate) fn fill_face(state: &NamedState, i: usize, fp: &mut Fingerprint) -> Result<(), String> {
    let cm = |p: [f64; 3]| p.map(|x| x / 10.0);
    // A planar face (a mirror plane, a split tool; mitcad#67).
    if let (Err(_), Ok(p)) = (state.cylinder(i), state.plane(i)) {
        fp.geometry = Some(Geometry {
            geometry_type: Some("Plane".to_owned()),
            origin: Some(cm(p.point)),
            normal: Some(p.normal),
            ..Geometry::default()
        });
        fp.point_on_face = Some(cm(p.point));
        fp.normal_at_point = Some(p.normal);
        return Ok(());
    }
    let g = match state.cylinder(i) {
        Ok(g) => g,
        // Any other surface (mitcad#161: a thread's flank, a spline).
        Err(_) => {
            let s = state.surface_point(i)?;
            fp.geometry = Some(Geometry {
                geometry_type: Some(s.kind.to_owned()),
                origin: s.origin.map(cm),
                axis: s.axis,
                radius: s.radius.map(|r| r / 10.0),
                major_radius: s.minor.and(s.radius).map(|r| r / 10.0),
                minor_radius: s.minor.map(|r| r / 10.0),
                half_angle: s.half_angle,
                ..Geometry::default()
            });
            if s.minor.is_some() {
                // A torus has major and minor radii only.
                if let Some(g) = fp.geometry.as_mut() {
                    g.radius = None;
                }
            }
            fp.point_on_face = Some(cm(s.point));
            fp.normal_at_point = Some(s.normal);
            if !s.spread.is_empty()
                && let Some(f) = fp.f3d.as_mut()
            {
                f.face_points = Some(s.spread.into_iter().map(cm).collect());
            }
            return Ok(());
        }
    };
    fp.geometry = Some(Geometry {
        geometry_type: Some("Cylinder".to_owned()),
        origin: Some(cm(g.origin)),
        axis: Some(g.axis),
        radius: Some(g.radius / 10.0),
        ..Geometry::default()
    });
    fp.point_on_face = Some(cm(g.point));
    fp.normal_at_point = Some(g.normal);
    // Where a thread's helix starts round a whole cylinder.
    if g.full
        && let Some(f) = fp.f3d.as_mut()
    {
        f.seam = Some(g.ref_dir);
    }
    Ok(())
}

/// Finds a named edge or face in a history state and writes its geometry
/// into its fingerprint (cm).
///
/// `twin` (k, n): the edge input is the k-th of n of the item with the
/// same names; where exactly n edges fit them, it is the k-th of those
/// (mitcad#96: a set of n edges between the same two faces, such as
/// the edges where a patterned boss meets a plate, names each the same
/// way). `pieces`: a fillet's or chamfer's input may be several edges
/// ([`pick_edge`]). Returns how an edge was picked and the edges found (the
/// input's first; none for a face or vertex).
fn locate(
    state: &NamedState,
    fp: &mut Fingerprint,
    entities: &[Vec<EntityName>],
    twin: (usize, usize),
    surface: bool,
    pieces: bool,
) -> Result<(&'static str, Vec<usize>), String> {
    let cm = |p: [f64; 3]| p.map(|x| x / 10.0);
    if fp.object_type.as_deref() == Some("BRepFace") {
        let i = if surface {
            state.find_face_surface(entities)?
        } else {
            state.find_face(entities)?
        };
        fill_face(state, i, fp)?;
        return Ok(("", Vec::new()));
    }
    // A vertex (a plane or point through vertices): where the faces named
    // meet.
    if fp.object_type.as_deref() == Some("BRepVertex") {
        let (vertex, body) = match state.find_vertex(entities) {
            Ok(v) => v,
            Err(e) => match on_plane(fp) {
                Some(plane) => {
                    vertex_on_plane(state, entities, plane).map_err(|why| format!("{e}; {why}"))?
                }
                None => return Err(e),
            },
        };
        fp.point = Some(cm(state.vertex(vertex, body)?));
        return Ok(("", Vec::new()));
    }
    // The faces round the edge's ends in the order the recipe lists them.
    let tail = fp
        .f3d
        .as_ref()
        .and_then(|f| f.end_faces.as_ref())
        .map(|fans| super::recipe::EdgeTail {
            faces: [0, 1],
            fans: fans
                .iter()
                .map(|fan| {
                    fan.iter()
                        .filter_map(|&i| usize::try_from(i).ok())
                        .collect()
                })
                .collect(),
        });
    let curves = stored_curves(fp);
    let picked = pick_edge(state, entities, tail.as_ref(), twin, &curves, pieces)?;
    let g = state.edge(picked.edge)?;
    // The other edges the input is ([`by_stored_pieces`]), kept in the
    // fingerprint until [`split_pieces`] makes each an input of its own.
    let mut more = Vec::new();
    for &e in &picked.pieces {
        let g = state.edge(e)?;
        let mut piece = Fingerprint {
            object_type: fp.object_type.clone(),
            f3d: fp.f3d.clone(),
            ..Fingerprint::default()
        };
        edge_geometry(&mut piece, &g, closed_loop(state, e, &g));
        note_curve_fit(&mut piece, &curves, &g);
        more.push(serde_json::to_value(&piece).map_err(|e| e.to_string())?);
    }
    edge_geometry(fp, &g, closed_loop(state, picked.edge, &g));
    note_curve_fit(fp, &curves, &g);
    if !more.is_empty()
        && let Some(f) = fp.f3d.as_mut()
    {
        f.other.insert(PIECES.to_owned(), Value::Array(more));
    }
    let mut edges = vec![picked.edge];
    edges.extend(picked.pieces);
    Ok((picked.how, edges))
}

/// The key under which [`locate`] keeps the other edges an input is until
/// [`split_pieces`] takes them out (never in a dump written).
const PIECES: &str = "_pieces";

/// The key under which a construction plane's vertex inputs carry the
/// plane the file stores for it while they are looked for
/// ([`resolve_plane_inputs`]): its origin (mm) and unit normal, six
/// numbers (never in a dump written).
const ON_PLANE: &str = "_on_plane";

/// How far (mm) a vertex may be from the plane the file stores to be one
/// of the plane's points.
const ON_PLANE_TOLERANCE: f64 = 1e-3;

/// The plane a vertex input lies on ([`ON_PLANE`]): origin (mm) and unit
/// normal.
fn on_plane(fp: &Fingerprint) -> Option<([f64; 3], [f64; 3])> {
    let v = fp.f3d.as_ref()?.other.get(ON_PLANE)?.as_array()?;
    let n: Vec<f64> = v.iter().filter_map(Value::as_f64).collect();
    match n[..] {
        [a, b, c, d, e, f] => Some(([a, b, c], [d, e, f])),
        _ => None,
    }
}

/// Of the vertices that fit a vertex recipe's names equally well (a name
/// on several faces, mitcad#4134), the one on the plane the file stores
/// for the construction plane through it; `Err` when not exactly one is.
fn vertex_on_plane(
    state: &NamedState,
    entities: &[Vec<EntityName>],
    (origin, normal): ([f64; 3], [f64; 3]),
) -> Result<(usize, usize), String> {
    let fitting = state.vertices_fitting(entities)?;
    let on: Vec<(usize, usize)> = fitting
        .iter()
        .copied()
        .filter(|&(v, body)| {
            state.vertex(v, body).is_ok_and(|p| {
                let d: f64 = (0..3).map(|i| (p[i] - origin[i]) * normal[i]).sum();
                d.abs() <= ON_PLANE_TOLERANCE
            })
        })
        .collect();
    match on[..] {
        [v] => Ok(v),
        _ => Err(format!(
            "{} of the {} on the plane the file stores",
            on.len(),
            fitting.len()
        )),
    }
}

/// The edge inputs of a fillet or chamfer that are several edges
/// ([`by_stored_pieces`]) made one input per edge, each in the input's place
/// in its set and with its `found`: the import matches each edge on its own,
/// as it does the edges of a face selection ([`expand_faces`]).
fn split_pieces(detail: &mut Detail, out: &mut Resolved) {
    let sets = match detail {
        Detail::Fillet(f) => f.edge_sets.as_mut(),
        Detail::Chamfer(c) => c.edge_sets.as_mut(),
        _ => None,
    };
    // An edge by its place (the middle and length, cm).
    let key = |fp: &Fingerprint| {
        let r = |x: f64| (x * 1e6).round() as i64;
        Some((fp.mid_point?.map(r), r(fp.length?)))
    };
    for s in sets.into_iter().flatten() {
        let Some(refs) = s.edges.take() else { continue };
        // The edges the set has: a piece another input of the set found
        // (inputs whose stored curves overlap, the pieces of one ring) is
        // there once.
        let mut have: std::collections::HashSet<_> = refs
            .iter()
            .filter_map(|r| match r {
                Reference::Edge(fp) => key(fp),
                _ => None,
            })
            .collect();
        let mut edges = Vec::with_capacity(refs.len());
        for mut r in refs {
            let more = match &mut r {
                Reference::Edge(fp) => fp.f3d.as_mut().and_then(|f| f.other.remove(PIECES)),
                _ => None,
            };
            let found = match &r {
                Reference::Edge(fp) => fp.f3d.as_ref().and_then(|f| f.found.clone()),
                _ => None,
            };
            edges.push(r);
            let Some(Value::Array(more)) = more else {
                continue;
            };
            for v in more {
                let Value::Object(map) = v else { continue };
                let mut piece = Fingerprint::from_map(map);
                if key(&piece).is_some_and(|k| !have.insert(k)) {
                    continue;
                }
                if let Some(f) = piece.f3d.as_mut() {
                    f.found.clone_from(&found);
                }
                out.found += 1;
                edges.push(Reference::Edge(Box::new(piece)));
            }
        }
        s.edges = Some(edges);
    }
}

// The curves edge inputs store (mitcad#306).

/// How far (mm) an edge may lie from the curve its input stores and still
/// be on it: the import's default geometric tolerance (mitcad#224).
const CURVE_TOLERANCE: f64 = 0.01;

/// The curves an edge input stores ([`super::curve`]), in millimetres
/// (none when it stores none, or one that does not decode).
fn stored_curves(fp: &Fingerprint) -> Vec<super::curve::StoredCurve> {
    let Some(list) = fp.f3d.as_ref().and_then(|f| f.curves.as_ref()) else {
        return Vec::new();
    };
    list.iter()
        .map(|g| super::curve::StoredCurve::from_geometry(g).map(|c| c.scaled(10.0)))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// How an edge lies to the best fitting of an input's stored curves: its
/// fit and the curve's index. `None` without curves, or when no fit can be
/// told.
fn best_fit(
    curves: &[super::curve::StoredCurve],
    g: &EdgeGeometry,
) -> Option<(super::curve::CurveFit, usize)> {
    curves
        .iter()
        .enumerate()
        .filter_map(|(k, c)| Some((c.fit(g.start, g.mid, g.end, CURVE_TOLERANCE)?, k)))
        .min_by(|(a, _), (b, _)| {
            (a.rank(CURVE_TOLERANCE), a.off)
                .partial_cmp(&(b.rank(CURVE_TOLERANCE), b.off))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

/// How an edge of a state lies to an input's stored curves
/// ([`super::curve::CurveFit::rank`] of the best; 3 when it cannot be told).
fn curve_rank(state: &NamedState, edge: usize, curves: &[super::curve::StoredCurve]) -> u8 {
    state
        .edge(edge)
        .ok()
        .and_then(|g| best_fit(curves, &g))
        .map_or(3, |(f, _)| f.rank(CURVE_TOLERANCE))
}

/// Notes in an edge input's fingerprint how the edge found lies to the
/// curves the input stores (`_f3d.curve_fit`, mm; which curve, where it
/// stores several).
fn note_curve_fit(fp: &mut Fingerprint, curves: &[super::curve::StoredCurve], g: &EdgeGeometry) {
    let Some((fit, k)) = best_fit(curves, g) else {
        return;
    };
    let mut text = fit.describe(CURVE_TOLERANCE);
    if curves.len() > 1 {
        text += &format!(" (curve {} of {})", k + 1, curves.len());
    }
    if let Some(f) = fp.f3d.as_mut() {
        f.curve_fit = Some(text);
    }
}

/// Of the edges an input's names fit, the one its stored curves give: the
/// only one that is a stored edge itself, else the only one that is a
/// piece of one (on its curve, within its ends). `None` when the curves do
/// not single one out.
fn by_stored_curve(
    state: &NamedState,
    fits: &[usize],
    curves: &[super::curve::StoredCurve],
) -> Option<usize> {
    let ranks: Vec<u8> = fits.iter().map(|&i| curve_rank(state, i, curves)).collect();
    for rank in [0, 1] {
        let at: Vec<usize> = (0..fits.len()).filter(|&k| ranks[k] == rank).collect();
        match at[..] {
            [k] => return Some(fits[k]),
            [] => continue,
            _ => return None,
        }
    }
    None
}

/// Of the edges an input's names fit, those its stored curves give where it
/// stands for several (mitcad#106): the input stores a curve per edge it saw
/// ([`super::curve`]: an edge in pieces, the pieces of a ring between the
/// same two faces), and the state has an edge on several of them, or the
/// edge it saw as one curve is in pieces in the state (a later change of an
/// earlier item cut it). The edges that fit the names and lie on a stored
/// curve within its ends are the input's when they are at least two, all
/// are on one body, and the edges on one curve are pieces of it whose
/// lengths add up to its length at most (two copies of one edge, as where a
/// body is in the state twice, are not two pieces). A stored curve no edge
/// of these names lies on is left alone (an edge the names no longer give).
/// `None` otherwise, and where one edge alone lies on the curves
/// ([`by_stored_curve`] decides those).
fn by_stored_pieces(
    state: &NamedState,
    fits: &[usize],
    curves: &[super::curve::StoredCurve],
) -> Option<Vec<usize>> {
    // The edges on a curve within its ends, with that curve.
    let on: Vec<(usize, usize, u8, f64)> = fits
        .iter()
        .filter_map(|&i| {
            let g = state.edge(i).ok()?;
            let (fit, k) = best_fit(curves, &g)?;
            let rank = fit.rank(CURVE_TOLERANCE);
            (rank <= 1).then_some((i, k, rank, g.length))
        })
        .collect();
    if on.len() < 2 {
        return None;
    }
    let body = state.edges.get(on[0].0)?.body;
    if on
        .iter()
        .any(|&(i, ..)| state.edges.get(i).is_none_or(|e| e.body != body))
    {
        return None;
    }
    for (k, curve) in curves.iter().enumerate() {
        let here: Vec<&(usize, usize, u8, f64)> = on.iter().filter(|e| e.1 == k).collect();
        match here[..] {
            [] | [_] => {}
            _ => {
                let fits: Vec<(u8, f64)> = here.iter().map(|e| (e.2, e.3)).collect();
                if !are_pieces(curve, &fits) {
                    return None;
                }
            }
        }
    }
    Some(on.into_iter().map(|e| e.0).collect())
}

/// Whether edges that lie on a stored curve within its ends (each its rank
/// of fit and its length, mm) can be pieces of it: none is the whole stored
/// edge, and together they are no longer than it.
fn are_pieces(curve: &super::curve::StoredCurve, fits: &[(u8, f64)]) -> bool {
    let Some(length) = curve.length() else {
        return false;
    };
    let sum: f64 = fits.iter().map(|f| f.1).sum();
    fits.iter().all(|f| f.0 == 1) && sum <= length + CURVE_TOLERANCE
}

/// The edge a recipe names among those that fit its names: the one that
/// fits when only one does; one of several that coincide (the same
/// geometry, as when a body is in the state twice); else, for an edge of
/// its own names (`twin` (0, 1)), the one whose faces round its ends are in
/// the order the recipe's tail lists them (mitcad#106: mirror-image edges
/// between the same two faces); else the k-th of n for `twin` (k, n) as
/// [`locate`] says. The tail is not used for the n inputs of the same
/// names of an item (n > 1): each would choose among the edges that fit
/// alone, and two could choose the same one.
///
/// Before all that, where the names fit several edges, the curve the input
/// stores (mitcad#306) decides when it singles one of them out
/// ([`by_stored_curve`]): it is the edge as the input saw it, read from the
/// file, so it tells apart the edges the names (and the tail's order) cannot.
/// With `pieces` (a fillet's or chamfer's input, whose set can take more
/// edges than it has inputs) the curves can give several edges first
/// ([`by_stored_pieces`]): the first is the input's, the others go into
/// [`Picked::pieces`].
fn pick_edge(
    state: &NamedState,
    entities: &[Vec<EntityName>],
    tail: Option<&super::recipe::EdgeTail>,
    twin: (usize, usize),
    curves: &[super::curve::StoredCurve],
    pieces: bool,
) -> Result<Picked, String> {
    let (k, n) = twin;
    let one = |edge: usize, how: &'static str| Picked {
        edge,
        pieces: Vec::new(),
        how,
    };
    if let Some(i) = off_the_names_by_curve(state, entities, curves) {
        return Ok(one(
            i,
            " (by its stored curve, among the edges between its faces)",
        ));
    }
    if !curves.is_empty()
        && let Ok(all) = state.edges_fitting_ordered(entities, None)
        && all.len() > 1
    {
        if pieces && let Some(edges) = by_stored_pieces(state, &all, curves) {
            return Ok(Picked {
                edge: edges[0],
                pieces: edges[1..].to_vec(),
                how: " (one of the edges its stored curves give)",
            });
        }
        if let Some(i) = by_stored_curve(state, &all, curves) {
            return Ok(one(i, " (by its stored curve)"));
        }
    }
    let fits = state.edges_fitting_ordered(entities, tail.filter(|_| n == 1))?;
    if let [i] = fits[..] {
        // (By the order of the tail when the names alone leave several.)
        let by_tail = n == 1
            && tail.is_some()
            && state
                .edges_fitting_ordered(entities, None)
                .is_ok_and(|all| all.len() > 1);
        return Ok(one(
            i,
            if by_tail {
                " (by the recipe's tail)"
            } else {
                ""
            },
        ));
    }
    if let Some(first) = coincident(state, &fits) {
        return Ok(one(first, " (one of coincident copies)"));
    }
    if fits.len() == n {
        return Ok(one(fits[k], " (one of the edges of the same names)"));
    }
    Err(format!(
        "{} edges fit the names{}",
        fits.len(),
        describe_fits(state, &fits, curves)
    ))
}

/// The edge an input's stored curve gives among all the edges between the
/// two faces its names give, where no edge its names fit lies on that curve
/// (mitcad#1437). The faces at the edge's ends single out the edges that
/// start at the face the recipe lists first ([`NamedState::edges_fitting`]),
/// which tells mirror-image edges apart only where the state runs them the
/// way the file did: the file's pieces of an edge split at a cylinder's
/// seam, two at each end of a groove, named alike, each fitted the piece at
/// the other end, 22 mm off the curve the input stores, while the piece the
/// curve is (the stored edge itself) lay between the same two faces. The
/// curve is the edge as the input saw it, read from the file: the one edge
/// that is that curve's stored edge, else the one piece of it. `None` where
/// the names' own edges lie on the curve, the input stores no curve, or the
/// curve does not single one out.
fn off_the_names_by_curve(
    state: &NamedState,
    entities: &[Vec<EntityName>],
    curves: &[super::curve::StoredCurve],
) -> Option<usize> {
    if curves.is_empty() {
        return None;
    }
    let named = state.edges_fitting_ordered(entities, None).ok()?;
    if named.iter().any(|&i| curve_rank(state, i, curves) <= 1) {
        return None;
    }
    // The two faces (after the edge's own name, where the recipe gives one).
    let own = entities
        .first()
        .is_some_and(|e| e.iter().any(|n| n.tag.starts_with('-')));
    let faces = &entities[..entities.len().min(if own { 3 } else { 2 })];
    let between = state.edges_fitting_ordered(faces, None).ok()?;
    by_stored_curve(state, &between, curves)
}

/// The edge [`pick_edge`] found, how, and the other edges that are the
/// input's too ([`by_stored_pieces`]).
#[derive(Clone, Debug, PartialEq)]
struct Picked {
    edge: usize,
    pieces: Vec<usize>,
    how: &'static str,
}

/// How the edges an input's names fit lie to its stored curves, for the
/// reason it is not found: ` (to the stored curve: the stored edge, off the
/// stored curve by 3.2000, …)`, with the curve's number where it stores
/// several; empty without curves.
fn describe_fits(
    state: &NamedState,
    fits: &[usize],
    curves: &[super::curve::StoredCurve],
) -> String {
    if curves.is_empty() {
        return String::new();
    }
    let each: Vec<String> = fits
        .iter()
        .map(
            |&i| match state.edge(i).ok().and_then(|g| best_fit(curves, &g)) {
                Some((fit, k)) if curves.len() > 1 => {
                    format!("{} (curve {})", fit.describe(CURVE_TOLERANCE), k + 1)
                }
                Some((fit, _)) => fit.describe(CURVE_TOLERANCE),
                None => "not comparable".to_owned(),
            },
        )
        .collect();
    format!(" (to the stored curves: {})", each.join(", "))
}

/// The first of several edges with the same geometry (start, end and
/// middle points, length), if they have.
fn coincident(state: &NamedState, edges: &[usize]) -> Option<usize> {
    let (&first, rest) = edges.split_first()?;
    let a = state.edge(first).ok()?;
    let same = |x: [f64; 3], y: [f64; 3]| (0..3).all(|k| (x[k] - y[k]).abs() <= 1e-6);
    rest.iter()
        .all(|&i| {
            state.edge(i).is_ok_and(|b| {
                same(a.start, b.start)
                    && same(a.end, b.end)
                    && same(a.mid, b.mid)
                    && (a.length - b.length).abs() <= 1e-6
            })
        })
        .then_some(first)
}

/// The points round an edge of a state that is closed and no circle or
/// ellipse ([`NamedState::loop_points`], mitcad#6120); `None` for any other.
fn closed_loop(state: &NamedState, edge: usize, g: &EdgeGeometry) -> Option<Vec<[f64; 3]>> {
    let apart = (0..3)
        .map(|i| (g.start[i] - g.end[i]).powi(2))
        .sum::<f64>()
        .sqrt();
    (apart <= 1e-6 * g.length.max(1.0))
        .then(|| state.loop_points(edge))
        .flatten()
}

/// An edge's geometry into its fingerprint (cm), with the points round it
/// where it has them ([`closed_loop`]).
fn edge_geometry(fp: &mut Fingerprint, g: &EdgeGeometry, round: Option<Vec<[f64; 3]>>) {
    let cm = |p: [f64; 3]| p.map(|x| x / 10.0);
    fp.mid_point = Some(cm(g.mid));
    fp.length = Some(g.length / 10.0);
    fp.start_point = Some(Some(cm(g.start)));
    fp.end_point = Some(Some(cm(g.end)));
    if let Some(f) = fp.f3d.as_mut() {
        f.direction = Some(g.direction);
        f.loop_points = round.map(|points| points.into_iter().map(cm).collect());
    }
}

/// The edges of a face a fillet or chamfer selects (mitcad#96: a
/// `bounded_face` input: every edge between the face and another), found
/// as an edge input's are, each a fingerprint with the face's names.
fn face_edges(
    state: &NamedState,
    face: &Fingerprint,
    entities: &[Vec<EntityName>],
) -> Result<Vec<Fingerprint>, String> {
    let i = state.find_face(entities)?;
    let edges = state.edges_of_face(i);
    if edges.is_empty() {
        return Err("the face has no edges to other faces".to_owned());
    }
    edges
        .into_iter()
        .map(|e| {
            let g = state.edge(e)?;
            let mut fp = Fingerprint {
                object_type: Some("BRepEdge".to_owned()),
                f3d: face.f3d.clone(),
                ..Fingerprint::default()
            };
            edge_geometry(&mut fp, &g, closed_loop(state, e, &g));
            Ok(fp)
        })
        .collect()
}

/// A face selection of a fillet or chamfer ([`expand_faces`]): its edge set
/// and place in it, the face and its names.
type FaceSelection<'f> = ((usize, usize), &'f Fingerprint, Vec<Vec<EntityName>>);

/// A fillet's or chamfer's face selections (face references in its edge
/// sets, mitcad#96) replaced by the edges of the faces, found in the
/// state before the item, else up to [`EARLIER`] states before it, as
/// [`find_named`] finds edges. A face not found stays a face reference
/// with the reason.
fn expand_faces(
    at: &At,
    blobs: &[Blob],
    result: Option<i32>,
    detail: &mut Detail,
    out: &mut Resolved,
) {
    let sets = match detail {
        Detail::Fillet(f) => f.edge_sets.as_mut(),
        Detail::Chamfer(c) => c.edge_sets.as_mut(),
        _ => None,
    };
    let Some(sets) = sets else { return };
    let is_face = |r: &Reference| matches!(r, Reference::Face(fp) if fp.f3d.is_some());
    // (set, position) of each face selection. (A full round's face is the
    // face it takes away, not its edges: [`full_round_sides`].)
    let mut left: Vec<(usize, usize)> = Vec::new();
    for (k, s) in sets.iter().enumerate() {
        if s.edge_set_type.as_deref() == Some(FULL_ROUND) {
            continue;
        }
        for (j, r) in s.edges.iter().flatten().enumerate() {
            if is_face(r) {
                left.push((k, j));
            }
        }
    }
    if left.is_empty() {
        return;
    }
    let mut found: HashMap<(usize, usize), Vec<Fingerprint>> = HashMap::new();
    let mut why: HashMap<(usize, usize), String> = HashMap::new();
    let own = starts(at, blobs, result);
    if own.is_empty() {
        let none = no_start(at, result);
        for &key in &left {
            why.insert(key, none.clone());
        }
        left.clear();
    }
    let label = start_label(at, result);
    for earlier in [0..1, 1..EARLIER + 1] {
        if left.is_empty() {
            break;
        }
        // The face selections, each with its names.
        let open: Vec<FaceSelection> = left
            .iter()
            .filter_map(|&(k, j)| {
                let Some(Reference::Face(face)) = sets[k].edges.as_ref().and_then(|e| e.get(j))
                else {
                    return None;
                };
                let entities = face
                    .f3d
                    .as_ref()
                    .and_then(|f| f.entities.clone())
                    .unwrap_or_default();
                Some(((k, j), &**face, entities))
            })
            .collect();
        // Each takes the first state (in this order) it is found in, and the
        // first reason it is not; the states are named one at a time, and
        // none after all are found.
        let mut hits: HashMap<(usize, usize), (Vec<Fingerprint>, &str, usize)> = HashMap::new();
        let views = earlier
            .flat_map(|e| own.iter().map(move |&(b, k)| (b, e, k + e)))
            .filter(|&(b, _, k)| k <= blobs[b].history.states.len());
        for (b, e, k) in views {
            if open.iter().all(|(key, _, _)| hits.contains_key(key)) {
                break;
            }
            let state = at.states.get(b, k);
            for (key, face, entities) in &open {
                if hits.contains_key(key) {
                    continue;
                }
                match face_edges(&state, face, entities) {
                    Ok(edges) => {
                        hits.insert(*key, (edges, blobs[b].entry.as_str(), e));
                    }
                    Err(err) => {
                        why.entry(*key).or_insert(err);
                    }
                }
            }
        }
        let keys: Vec<(usize, usize)> = open.iter().map(|(key, _, _)| *key).collect();
        drop(open);
        let mut still = Vec::new();
        for (k, j) in keys {
            match hits.remove(&(k, j)) {
                Some((mut edges, entry, e)) => {
                    let text = match e {
                        0 => format!("{entry} before {label} (an edge of a face)"),
                        e => {
                            format!("{entry} {e} states before {label} (an edge of a face)")
                        }
                    };
                    for fp in &mut edges {
                        if let Some(f) = fp.f3d.as_mut() {
                            f.found = Some(text.clone());
                        }
                    }
                    found.insert((k, j), edges);
                }
                None => still.push((k, j)),
            }
        }
        left = still;
    }
    for (k, s) in sets.iter_mut().enumerate() {
        let Some(refs) = s.edges.take() else { continue };
        let mut edges = Vec::new();
        for (j, r) in refs.into_iter().enumerate() {
            if let Some(list) = found.remove(&(k, j)) {
                out.found += list.len();
                edges.extend(list.into_iter().map(|fp| Reference::Edge(Box::new(fp))));
                continue;
            }
            match r {
                Reference::Face(mut fp) if fp.f3d.is_some() => {
                    out.not_found += 1;
                    if let Some(f) = fp.f3d.as_mut() {
                        f.found = why.remove(&(k, j));
                    }
                    edges.push(Reference::Face(fp));
                }
                r => edges.push(r),
            }
        }
        s.edges = Some(edges);
    }
}

// Edges proven by the history step (mitcad#4375).

/// A full round fillet set's type ([`full_round_sides`]).
pub const FULL_ROUND: &str = "FullRoundFilletEdgeSet";

/// How an edge the history step proves starts its `_f3d.found`
/// ([`prove_dressup_edges`]).
pub const PROVEN_BY_STEP: &str = "proven by the item's history step";

/// Whether an input's `_f3d.found` says the history step proved it
/// ([`PROVEN_BY_STEP`]): an input the file states, as one found by its
/// names is.
pub fn proven_by_step(found: &str) -> bool {
    found.starts_with(PROVEN_BY_STEP)
}

/// How far a rounding's radius or a bevel's setback may be off a set's
/// size (mm) to be that set's.
const SIZE_TOLERANCE: f64 = 1e-6;

/// How far an edge found by its names may be off an edge the step proves
/// (mm: its middle and length) to be that edge.
const SAME_EDGE: f64 = 1e-3;

/// A set's sizes (mm) its treatments are matched with: a constant
/// radius, an equal distance twice, two distances. None for other sizes.
fn set_sizes(s: &EdgeSet, bevel: bool) -> Option<Vec<f64>> {
    let mm = |r: &Option<Reference>| {
        r.as_ref()
            .and_then(Reference::parameter)
            .and_then(|p| p.value)
            .map(|v| v * 10.0)
    };
    if bevel {
        if let (Some(a), Some(b)) = (mm(&s.distance_one), mm(&s.distance_two)) {
            return Some(vec![a, b]);
        }
        if s.angle.is_some() {
            return None;
        }
        return mm(&s.distance).map(|d| vec![d, d]);
    }
    match s.edge_set_type.as_deref() {
        None | Some("ConstantRadiusFilletEdgeSet") => mm(&s.radius).map(|r| vec![r]),
        _ => None,
    }
}

/// Whether a treatment is of a set of these sizes ([`set_sizes`]).
fn treatment_fits(t: &transition::Treatment, sizes: &[f64]) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= SIZE_TOLERANCE;
    match (sizes, t.carrier.blend_radius(), t.setbacks) {
        ([r], Some(radius), _) => near(*r, radius),
        ([a, b], _, Some([x, y])) => (near(*a, x) && near(*b, y)) || (near(*a, y) && near(*b, x)),
        _ => false,
    }
}

/// An edge input that the names found (it has its geometry).
fn is_found(r: &Reference) -> bool {
    matches!(r, Reference::Edge(fp) if fp.mid_point.is_some())
}

/// Two edges with the same middle and length (within [`SAME_EDGE`]).
fn same_edge(a: &EdgeGeometry, b: &EdgeGeometry) -> bool {
    brep_distance(a.mid, b.mid) <= SAME_EDGE && (a.length - b.length).abs() <= SAME_EDGE
}

/// Whether an edge input its names found (`fp`, of geometry `g`) counts
/// against the edges a history step proves (`stepped`,
/// [`prove_dressup_edges`]): it is not one of them, and the state before
/// the item has its edge (`in_state`). An input the names found in the
/// item's own state always has its edge there; one they found only some
/// states earlier ([`find_named`]) carries that state's geometry, and where
/// an item between made its edge again otherwise it says nothing of the
/// edges the step replaced (mitcad#4812). One of another component's
/// history (its geometry in that component's coordinates) always counts.
fn vetoes_step(
    fp: &Fingerprint,
    g: &EdgeGeometry,
    stepped: &[EdgeGeometry],
    in_state: &dyn Fn(&EdgeGeometry) -> bool,
) -> bool {
    let other_component = fp.f3d.as_ref().is_some_and(|f| f.component.is_some());
    !stepped.iter().any(|p| same_edge(p, g)) && (other_component || in_state(g))
}

/// A fillet's or chamfer's sets with an input not found (or none) take
/// the edges the item's history step proves (mitcad#4375,
/// [`transition::treatments`]): the treatment faces of the step, their
/// supports and the edges before the item that two supports shared and the
/// step deleted. A set of one fillet or chamfer takes them all; with
/// several, each treatment goes to the one set of its size (a rounding's
/// radius, a bevel's setbacks). Every edge a set's names found must be
/// one of its proven edges, else no set takes any (the names and the step
/// disagree), except one they found only in an earlier state that the
/// state before the item no longer has (mitcad#4812, [`vetoes_step`]: its
/// geometry is that earlier state's). The proven edges replace the set's inputs, in the order of
/// their entities, each an edge fingerprint whose `_f3d.found` starts with
/// [`PROVEN_BY_STEP`]; a set without one keeps its inputs, and the import
/// still guesses its edges (inferred). Not for an item suppressed in the
/// file, which has no step.
fn prove_dressup_edges(
    at: &At,
    blobs: &[Blob],
    result: Option<i32>,
    detail: &mut Detail,
    out: &mut Resolved,
) {
    let bevel = matches!(detail, Detail::Chamfer(_));
    // The history its members' lineage key binds (mitcad#4386).
    let bound = lineage_binding(at, blobs, result, detail);
    let sets = match detail {
        Detail::Fillet(f) => f.edge_sets.as_mut(),
        Detail::Chamfer(c) => c.edge_sets.as_mut(),
        _ => None,
    };
    let Some(sets) = sets else { return };
    let open: Vec<bool> = sets
        .iter()
        .map(|s| {
            s.edge_set_type.as_deref() != Some(FULL_ROUND)
                && s.edges
                    .as_ref()
                    .is_none_or(|e| e.is_empty() || !e.iter().all(is_found))
        })
        .collect();
    if !open.contains(&true) {
        return;
    }
    let label = start_label(at, result);
    let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
    let (b, before, proven) = match step_sets_or_why(at, blobs, result, &sets[..], bevel, bound) {
        Ok(p) => p,
        Err(why) => {
            if trace {
                eprintln!(
                    "inputs: item {}: its history step proves no set's edges{}: {why:?}",
                    at.position,
                    if bound.is_some() {
                        " (in the history its lineage key binds)"
                    } else {
                        ""
                    }
                );
            }
            return;
        }
    };
    // The edges the names found agree with the step.
    let geometry_of: Vec<Vec<EdgeGeometry>> = proven
        .iter()
        .map(|p| p.iter().filter_map(|&e| before.edge(e).ok()).collect())
        .collect();
    // (mitcad#4812) The edges of the state before the item, once one is
    // asked for: an input found only in an earlier state whose edge it no
    // longer has does not count against the step ([`vetoes_step`]).
    let before_edges: OnceLock<Vec<EdgeGeometry>> = OnceLock::new();
    let in_state = |g: &EdgeGeometry| {
        before_edges
            .get_or_init(|| {
                (0..before.edges.len())
                    .filter_map(|e| before.edge(e).ok())
                    .collect()
            })
            .iter()
            .any(|p| same_edge(p, g))
    };
    let agrees = sets.iter().zip(&geometry_of).all(|(s, stepped)| {
        s.edges.iter().flatten().all(|r| match r {
            Reference::Edge(fp) if fp.mid_point.is_some() => {
                fingerprint_edge(fp).is_some_and(|g| !vetoes_step(fp, &g, stepped, &in_state))
            }
            _ => true,
        })
    });
    if !agrees {
        if trace {
            eprintln!(
                "inputs: item {}: the edges its names found are not those its history step proves",
                at.position
            );
            trace_disagreement(at.position, sets, &proven, &before);
        }
        return;
    }
    let text = format!("{PROVEN_BY_STEP}: {} before {label}", blobs[b].entry);
    for ((s, open), edges) in sets.iter_mut().zip(&open).zip(&proven) {
        if !*open || edges.is_empty() {
            continue;
        }
        // The set's first input gives what the decoder knows of the body
        // (its producer) and the document.
        let template = s.edges.iter().flatten().find_map(|r| match r {
            Reference::Edge(fp) | Reference::Face(fp) => fp.f3d.clone(),
            _ => None,
        });
        let list: Option<Vec<Reference>> = edges
            .iter()
            .map(|&e| {
                let g = before.edge(e).ok()?;
                let round = closed_loop(&before, e, &g);
                Some(proven_edge(template.clone(), &text, &g, round))
            })
            .collect();
        let Some(list) = list else { continue };
        if trace {
            eprintln!(
                "inputs: item {}: {} edges of a set proven by its history step{}",
                at.position,
                list.len(),
                if bound.is_some() {
                    " (the history its lineage key binds)"
                } else {
                    ""
                }
            );
        }
        out.found += list.len();
        s.edges = Some(list);
    }
}

/// For the import's trace (mitcad#4812): where a fillet's or chamfer's
/// sets' edges that the names found differ from those its history step
/// proves (`proven`, edges of the state `before` the item): per set how
/// many the names found, how many of them the step does not prove and how
/// many it proves; each found edge not proven with its middle and length,
/// the edge of the state before the item nearest to it (by middle) and that
/// edge's faces with their surfaces' kinds; and each proven edge the names
/// did not find. (All text in the log macros: these lines are no model
/// messages.)
fn trace_disagreement(
    position: usize,
    sets: &[EdgeSet],
    proven: &[Vec<usize>],
    before: &NamedState,
) {
    let faces_of = |e: usize| -> Vec<(usize, &'static str)> {
        before.edges[e]
            .faces
            .iter()
            .map(|&f| (f, transition::carrier(before, f).kind()))
            .collect()
    };
    let nearest = |g: &EdgeGeometry| -> Option<(usize, f64)> {
        (0..before.edges.len())
            .filter_map(|e| {
                before
                    .edge(e)
                    .ok()
                    .map(|b| (e, brep_distance(b.mid, g.mid)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    };
    for (i, (s, p)) in sets.iter().zip(proven).enumerate() {
        let found: Vec<Option<EdgeGeometry>> = s
            .edges
            .iter()
            .flatten()
            .filter_map(|r| match r {
                Reference::Edge(fp) if fp.mid_point.is_some() => Some(fingerprint_edge(fp)),
                _ => None,
            })
            .collect();
        let stepped: Vec<(usize, EdgeGeometry)> = p
            .iter()
            .filter_map(|&e| before.edge(e).ok().map(|g| (e, g)))
            .collect();
        let is_proven = |g: &EdgeGeometry| stepped.iter().any(|(_, q)| same_edge(q, g));
        let missing = found
            .iter()
            .filter(|g| !g.as_ref().is_some_and(is_proven))
            .count();
        eprintln!(
            "inputs: item {position}: set {i}: {} edges found by their names, {missing} of them \
             not proven; {} proven",
            found.len(),
            stepped.len()
        );
        for g in &found {
            match g {
                None => eprintln!(
                    "inputs: item {position}: set {i}: found, not proven: an input without its ends"
                ),
                Some(g) if is_proven(g) => {}
                Some(g) => match nearest(g) {
                    Some((e, d)) => eprintln!(
                        "inputs: item {position}: set {i}: found, not proven: at {:.4?} of length \
                         {:.4}: edge {e} ({d:.4} mm off) of faces {:?}",
                        g.mid,
                        g.length,
                        faces_of(e)
                    ),
                    None => eprintln!(
                        "inputs: item {position}: set {i}: found, not proven: at {:.4?} of length \
                         {:.4}: no edge before the item",
                        g.mid, g.length
                    ),
                },
            }
        }
        for (e, q) in &stepped {
            if found.iter().flatten().any(|g| same_edge(q, g)) {
                continue;
            }
            eprintln!(
                "inputs: item {position}: set {i}: proven, not found: edge {e} at {:.4?} of length \
                 {:.4} of faces {:?}",
                q.mid,
                q.length,
                faces_of(*e)
            );
        }
    }
}

/// For the import's trace (mitcad#4812): a history step's treatment faces,
/// each with its surface's kind (and a rounding's radius) and the edges it
/// replaced, with their middles, lengths and faces before the item, with
/// their surfaces' kinds.
fn trace_treatments(
    position: usize,
    before: &NamedState,
    treatments: &[transition::Treatment],
    census: &transition::Census,
) {
    eprintln!(
        "inputs: item {position}: the step's {} treatments ({census:?})",
        treatments.len()
    );
    for t in treatments {
        eprintln!(
            "inputs: item {position}:   face {} {} (radius {:?})",
            t.face,
            t.carrier.kind(),
            t.carrier.blend_radius()
        );
        for &e in &t.edges {
            let faces: Vec<(usize, &'static str)> = before.edges[e]
                .faces
                .iter()
                .map(|&f| (f, transition::carrier(before, f).kind()))
                .collect();
            match before.edge(e) {
                Ok(g) => eprintln!(
                    "inputs: item {position}:     edge {e} at {:.3?} of length {:.4} of faces {faces:?}",
                    g.mid, g.length
                ),
                Err(_) => eprintln!("inputs: item {position}:     edge {e} of faces {faces:?}"),
            }
        }
    }
}

/// For the import's trace (mitcad#5287): each new face of a step that
/// replaced no edge although faces before the item support it
/// ([`transition::untreated`]): its names, each face beside it with its
/// names and the face before it maps to (or why none: its entity before,
/// how many faces before share its surface), and each edge before between
/// two supports with its middle and length, kept by the step or its faces
/// met again in a new edge. (All text in the log macros: these lines are no
/// model messages.)
fn trace_untreated(
    position: usize,
    before: &NamedState,
    after: &NamedState,
    untreated: &[transition::Untreated],
) {
    let names = |state: &NamedState, face: usize| -> Vec<String> {
        state.faces.get(face).map_or_else(Vec::new, |f| {
            f.names
                .iter()
                .map(|n| format!("{}{:?}", n.tag, n.ops))
                .collect()
        })
    };
    for u in untreated {
        eprintln!(
            "inputs: item {position}: new face {} (entity {}) {:?} replaced no edge: {} faces beside it, {} edges before between its supports",
            u.face,
            u.entity,
            names(after, u.face),
            u.beside.len(),
            u.between.len()
        );
        for b in &u.beside {
            eprintln!(
                "inputs: item {position}:   beside: face {} (entity {}, surface {:?}) {:?}, new surface {}, maps to {:?} {:?}; its entity before {:?}, faces before on its surface {}",
                b.face,
                b.entity,
                b.surface,
                names(after, b.face),
                b.new_surface,
                b.maps_to,
                b.maps_to.map(|m| names(before, m)),
                b.entity_before,
                b.surface_owners
            );
        }
        for e in &u.between {
            match before.edge(e.edge) {
                Ok(g) => eprintln!(
                    "inputs: item {position}:   between supports: edge {} (entity {}) of faces {:?} at {:.3?} of length {:.4}: kept {}, met again {}",
                    e.edge, e.entity, e.faces, g.mid, g.length, e.kept, e.met_again
                ),
                Err(_) => eprintln!(
                    "inputs: item {position}:   between supports: edge {} (entity {}) of faces {:?}: kept {}, met again {}",
                    e.edge, e.entity, e.faces, e.kept, e.met_again
                ),
            }
        }
    }
}

/// An edge the history step proves, as an edge input ([`PROVEN_BY_STEP`]):
/// its geometry, and from `template` (an input of its set) what the decoder
/// knows of its body and document; `round` the points round it where it is
/// closed ([`closed_loop`]).
fn proven_edge(
    template: Option<FingerprintF3d>,
    found: &str,
    g: &EdgeGeometry,
    round: Option<Vec<[f64; 3]>>,
) -> Reference {
    let base = template.unwrap_or_default();
    let mut fp = Fingerprint {
        object_type: Some("BRepEdge".to_owned()),
        f3d: Some(FingerprintF3d {
            object_id: base.object_id,
            recipe: Some("edge".to_owned()),
            producer: base.producer,
            body_index: base.body_index,
            document: base.document,
            context: base.context,
            found: Some(found.to_owned()),
            ..FingerprintF3d::default()
        }),
        ..Fingerprint::default()
    };
    edge_geometry(&mut fp, g, round);
    Reference::Edge(Box::new(fp))
}

/// The edges the item's history step proves for each of its sets
/// ([`prove_dressup_edges`], without the names' agreement): the blob, the
/// state before the item and per set its proven edges (indices into that
/// state's edges), in the order of their entities. `None` when no step of
/// the item's blobs shows a treatment, or one fits no set or several
/// ([`step_sets_or_why`] says which).
fn step_sets<'a>(
    at: &At<'a>,
    blobs: &[Blob],
    result: Option<i32>,
    sets: &[EdgeSet],
    bevel: bool,
    bound: Option<usize>,
) -> Option<StepSets<'a>> {
    step_sets_or_why(at, blobs, result, sets, bevel, bound).ok()
}

/// What [`step_sets`] gives: the blob, the state before the item and per
/// set its proven edges.
type StepSets<'a> = (usize, Arc<NamedState<'a>>, Vec<Vec<usize>>);

/// Why no history step proves a fillet's or chamfer's sets' edges
/// ([`step_sets_or_why`]; for the import's trace, mitcad#4596).
#[derive(Debug)]
#[allow(dead_code)] // (Read by the trace's Debug.)
enum NoStepProof {
    /// No history that holds the item's state has a step before it.
    NoStep,
    /// The step's new faces replaced no edge as a rounding or bevel; what
    /// became of them.
    NoTreatment(transition::Census),
    /// A treatment fits the sizes of several sets.
    SeveralSets(TreatmentSize, Vec<Option<Vec<f64>>>),
    /// Treatments of no set's size whose edges no set's own treatments
    /// have, of all the step's treatments, against the sets' sizes.
    Sizeless {
        left: Vec<TreatmentSize>,
        of: usize,
        sizes: Vec<Option<Vec<f64>>>,
    },
    /// The treatments give one edge to two sets.
    SharedEdge,
}

/// A treatment's size (mm): a rounding's radius, a bevel's setbacks.
#[derive(Debug)]
#[allow(dead_code)] // (Read by the trace's Debug.)
struct TreatmentSize {
    radius: Option<f64>,
    setbacks: Option<[f64; 2]>,
}

impl TreatmentSize {
    fn of(t: &transition::Treatment) -> TreatmentSize {
        TreatmentSize {
            radius: t.carrier.blend_radius(),
            setbacks: t.setbacks,
        }
    }
}

/// [`step_sets`], or why no step proves the sets' edges ([`NoStepProof`]).
fn step_sets_or_why<'a>(
    at: &At<'a>,
    blobs: &[Blob],
    result: Option<i32>,
    sets: &[EdgeSet],
    bevel: bool,
    bound: Option<usize>,
) -> Result<StepSets<'a>, NoStepProof> {
    let mut why = NoStepProof::NoStep;
    for (b, k) in starts(at, blobs, result) {
        // (Only the history a lineage key binds, where one does: mitcad#4386.)
        if k == 0 || bound.is_some_and(|x| x != b) {
            continue;
        }
        let before = at.states.get(b, k);
        let after = at.states.get(b, k - 1);
        let geometry = transition::NamedStep {
            before: &before,
            after: &after,
        };
        let (topology_before, topology_after) =
            (transition::topology(&before), transition::topology(&after));
        let (treatments, census) =
            transition::treatments_counted(&topology_before, &topology_after, &geometry, bevel);
        if treatments.is_empty() {
            if census.no_shared_deleted > 0 && std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                let untreated = transition::untreated(&topology_before, &topology_after);
                trace_untreated(at.position, &before, &after, &untreated);
            }
            why = NoStepProof::NoTreatment(census);
            continue;
        }
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            trace_treatments(at.position, &before, &treatments, &census);
        }
        let mut proven: Vec<Vec<usize>> = vec![Vec::new(); sets.len()];
        if sets.len() == 1 {
            proven[0] = treatments.iter().flat_map(|t| t.edges.clone()).collect();
        } else {
            let sizes: Vec<Option<Vec<f64>>> = sets.iter().map(|s| set_sizes(s, bevel)).collect();
            // Treatments of no set's size: a corner's face, whose edges a
            // set's own treatments must have.
            let mut sizeless = Vec::new();
            for t in &treatments {
                let mut of = sizes
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.as_deref().is_some_and(|s| treatment_fits(t, s)));
                match (of.next(), of.next()) {
                    (Some((i, _)), None) => proven[i].extend(t.edges.iter().copied()),
                    (None, _) => sizeless.push(t),
                    // A treatment of several sets: no set binds.
                    _ => return Err(NoStepProof::SeveralSets(TreatmentSize::of(t), sizes)),
                }
            }
            if !sizeless
                .iter()
                .all(|t| t.edges.iter().all(|e| proven.iter().any(|p| p.contains(e))))
            {
                return Err(NoStepProof::Sizeless {
                    left: sizeless.iter().map(|t| TreatmentSize::of(t)).collect(),
                    of: treatments.len(),
                    sizes,
                });
            }
            // No edge is two sets'.
            for (i, p) in proven.iter().enumerate() {
                if p.iter()
                    .any(|e| proven[i + 1..].iter().any(|q| q.contains(e)))
                {
                    return Err(NoStepProof::SharedEdge);
                }
            }
        }
        for p in &mut proven {
            p.sort_by_key(|&e| before.edges[e].entity);
            p.dedup();
        }
        return Ok((b, before, proven));
    }
    Err(why)
}

/// The edges the history step proves for each fillet's and chamfer's sets
/// ([`step_sets`], mitcad#4375), whatever their names find, for tests on
/// designs with their reference dumps: per item (its position on the
/// timeline) the middle points (cm) of each set's proven edges. Items
/// suppressed in the file and those no step proves are left out.
pub fn step_proofs(dump: &Dump, doc: &F3dFile) -> Vec<(usize, Vec<Vec<[f64; 3]>>)> {
    let Some(items) = dump.timeline.as_ref().and_then(|t| t.items.as_ref()) else {
        return Vec::new();
    };
    let blobs = Blobs::default();
    let states = States::new(&blobs, doc);
    let timeline = Timeline::new(items);
    let mut out = Vec::new();
    for (position, item) in items.iter().enumerate() {
        let (sets, bevel) = match item.detail.as_ref() {
            Some(Detail::Fillet(f)) => (f.edge_sets.as_deref(), false),
            Some(Detail::Chamfer(c)) => (c.edge_sets.as_deref(), true),
            _ => continue,
        };
        let Some(sets) = sets.filter(|s| !s.is_empty()) else {
            continue;
        };
        let at = At {
            blobs: &blobs,
            states: &states,
            doc,
            timeline: &timeline,
            position,
            suppressed: no_result_state(item),
        };
        if at.suppressed {
            continue;
        }
        let result = result_of(item, &at);
        let Some((_, before, proven)) = step_sets(&at, blobs.get(doc), result, sets, bevel, None)
        else {
            continue;
        };
        let mids = proven
            .iter()
            .map(|p| {
                p.iter()
                    .filter_map(|&e| before.edge(e).ok())
                    .map(|g| g.mid.map(|x| x / 10.0))
                    .collect()
            })
            .collect();
        out.push((position, mids));
    }
    out
}

/// The distance of two points.
fn brep_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// A full round set's face (the face it takes away, [`FULL_ROUND`]) as the
/// two side edges the history step rounded ([`transition::full_round_edges`]):
/// the face is found by its names in the state before the item, and its
/// edges the step deleted between it and a rounding's supports, along the
/// rounding, are the set's edges, each noted [`PROVEN_BY_STEP`]. Not found,
/// the face stays with why.
fn full_round_sides(
    at: &At,
    blobs: &[Blob],
    result: Option<i32>,
    detail: &mut Detail,
    out: &mut Resolved,
) {
    let Detail::Fillet(f) = detail else { return };
    let Some(sets) = f.edge_sets.as_mut() else {
        return;
    };
    let label = start_label(at, result);
    for s in sets
        .iter_mut()
        .filter(|s| s.edge_set_type.as_deref() == Some(FULL_ROUND))
    {
        let face = match s.edges.as_deref() {
            Some([Reference::Face(fp)]) => (**fp).clone(),
            _ => continue,
        };
        let entities = face
            .f3d
            .as_ref()
            .and_then(|f| f.entities.clone())
            .unwrap_or_default();
        let mut why = if at.suppressed {
            NO_STATE_SUPPRESSED.to_owned()
        } else {
            no_start(at, result)
        };
        let mut hit = None;
        if !at.suppressed {
            for (b, k) in starts(at, blobs, result) {
                if k == 0 {
                    continue;
                }
                let before = at.states.get(b, k);
                let center = match before.find_face(&entities) {
                    Ok(c) => c,
                    Err(e) => {
                        why = e;
                        continue;
                    }
                };
                let after = at.states.get(b, k - 1);
                let geometry = transition::NamedStep {
                    before: &before,
                    after: &after,
                };
                let Some(edges) = transition::full_round_edges(
                    &transition::topology(&before),
                    &transition::topology(&after),
                    &geometry,
                    center,
                ) else {
                    why = "the item's history step rounds no two edges of the face".to_owned();
                    continue;
                };
                let text = format!("{PROVEN_BY_STEP}: {} before {label}", blobs[b].entry);
                let list: Result<Vec<Reference>, String> = edges
                    .iter()
                    .map(|&e| {
                        let g = before.edge(e)?;
                        let round = closed_loop(&before, e, &g);
                        Ok(proven_edge(face.f3d.clone(), &text, &g, round))
                    })
                    .collect();
                match list {
                    Ok(list) => {
                        hit = Some(list);
                        break;
                    }
                    Err(e) => why = e,
                }
            }
        }
        match hit {
            Some(list) => {
                out.found += list.len();
                s.edges = Some(list);
            }
            None => {
                out.not_found += 1;
                if let Some(Reference::Face(fp)) = s.edges.as_mut().and_then(|e| e.first_mut())
                    && let Some(f) = fp.f3d.as_mut()
                {
                    f.found = Some(why);
                }
            }
        }
    }
}

// The fallback proofs of edge recipes and the lineage-key binding
// (mitcad#4386).

/// A fillet's or chamfer's sets.
fn dressup_sets(detail: &mut Detail) -> Option<&mut Vec<EdgeSet>> {
    match detail {
        Detail::Fillet(f) => f.edge_sets.as_mut(),
        Detail::Chamfer(c) => c.edge_sets.as_mut(),
        _ => None,
    }
}

/// A set's members: its edges, or those the decoder put aside
/// ([`crate::build`]'s `park_undecoded`).
fn set_members(s: &EdgeSet) -> Vec<Reference> {
    match (&s.edges, s.other.get(PARKED_MEMBERS)) {
        (Some(e), _) => e.clone(),
        (None, Some(v)) => serde_json::from_value(v.clone()).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The lineage keys of a fillet's or chamfer's members (`_f3d.lineage`).
fn member_keys(detail: &Detail) -> BTreeSet<Vec<String>> {
    let sets = match detail {
        Detail::Fillet(f) => f.edge_sets.as_deref(),
        Detail::Chamfer(c) => c.edge_sets.as_deref(),
        _ => None,
    };
    sets.into_iter()
        .flatten()
        .flat_map(set_members)
        .filter_map(|r| match r {
            Reference::Edge(fp) | Reference::Face(fp) => fp.f3d.and_then(|f| f.lineage),
            _ => None,
        })
        .filter(|k| k.len() == 2)
        .collect()
}

/// The members a set put aside (one does not decode) back as its edges
/// ([`PARKED_MEMBERS`]): the inputs' pass proves the undecoded ones or
/// takes the set's edges away again ([`drop_undecoded`]).
fn unpark_members(detail: &mut Detail) {
    for s in dressup_sets(detail).into_iter().flatten() {
        if let Some(v) = s.other.remove(PARKED_MEMBERS)
            && s.edges.is_none()
            && let Ok(members) = serde_json::from_value::<Vec<Reference>>(v)
        {
            s.edges = Some(members);
        }
    }
}

/// A set with a member that does not decode and that nothing proved has no
/// edges, as before (mitcad#4386): the import guesses them.
fn drop_undecoded(detail: &mut Detail) {
    for s in dressup_sets(detail).into_iter().flatten() {
        if s.edges.iter().flatten().any(is_undecoded) {
            s.edges = None;
        }
    }
}

/// The history a fillet's or chamfer's lineage key binds (mitcad#4386, the
/// rule as the cadmpeg format description gives it, CC BY 4.0, attributed
/// to the cadmpeg project): where several blobs hold the item's state (its
/// candidates), each other fillet or chamfer whose members carry the same
/// key (asset and context GUID) and whose state one blob alone holds
/// contributes that blob when it is a candidate; every contribution must
/// name the same blob, and at least one must. One candidate binds itself.
/// `None`: the members carry no key or several, or the key binds none.
fn lineage_binding(at: &At, blobs: &[Blob], result: Option<i32>, detail: &Detail) -> Option<usize> {
    let keys = member_keys(detail);
    let [key] = keys.iter().collect::<Vec<_>>()[..] else {
        return None;
    };
    let candidates: BTreeSet<usize> = starts(at, blobs, result)
        .into_iter()
        .map(|(b, _)| b)
        .collect();
    if candidates.len() == 1 {
        return candidates.first().copied();
    }
    lineage_blob(at, blobs, key, &candidates)
}

/// [`lineage_binding`]'s contributions of the other items with `key`.
fn lineage_blob(
    at: &At,
    blobs: &[Blob],
    key: &[String],
    candidates: &BTreeSet<usize>,
) -> Option<usize> {
    let mut bound = None;
    for &q in at.timeline.lineage.get(key).into_iter().flatten() {
        if q == at.position {
            continue;
        }
        let Some(r) = at.timeline.points.get(q).and_then(|p| p.result) else {
            continue;
        };
        let holding: Vec<usize> = (0..blobs.len())
            .filter(|&b| blobs[b].history.states.iter().any(|s| s.id == r))
            .collect();
        let [b] = holding[..] else { continue };
        if !candidates.contains(&b) {
            continue;
        }
        match bound {
            None => bound = Some(b),
            Some(x) if x == b => {}
            Some(_) => return None,
        }
    }
    bound
}

/// One step of an item (the state before it and its own) as the fallback
/// proofs read it, worked out once for all its inputs.
struct ProofStep<'a> {
    blob: usize,
    before: Arc<NamedState<'a>>,
    after: Arc<NamedState<'a>>,
    topology: OnceLock<(recipe_proofs::StepTopology, Vec<Option<usize>>)>,
}

impl ProofStep<'_> {
    /// The step's topology and its faces' mapping.
    fn topology(&self) -> &(recipe_proofs::StepTopology, Vec<Option<usize>>) {
        self.topology.get_or_init(|| {
            let mapped = transition::mapped_faces(
                &transition::topology(&self.before),
                &transition::topology(&self.after),
            );
            (
                recipe_proofs::step_topology(&self.before, &self.after),
                mapped,
            )
        })
    }
}

/// A fillet's or chamfer's edge inputs that neither their names nor the
/// history step's set proof found ([`prove_dressup_edges`]) take the edge
/// the fallback proofs of their recipe program prove (mitcad#4386,
/// [`recipe_proofs::prove`]): an input whose program is not the standard
/// structured tail (`_f3d.program`), found by no name, in the item's step
/// of the history its lineage key binds ([`lineage_binding`]), else of the
/// one history among those that hold its state where the proofs name one
/// edge. A member that does not decode at all, the only member of the
/// item's only set, takes the one edge its bound step treats (a rounding
/// or a bevel replaced), the full deleted set not. Each proven input is
/// an edge input whose `_f3d.found` starts with [`PROVEN_BY_STEP`] and
/// names the proofs; the others keep what they had (the import guesses
/// their edges, inferred).
fn prove_recipe_edges(
    at: &At,
    blobs: &[Blob],
    result: Option<i32>,
    detail: &mut Detail,
    out: &mut Resolved,
) {
    let bevel = matches!(detail, Detail::Chamfer(_));
    // Only where an input not found has a program or does not decode.
    let wanted = |r: &Reference| match r {
        Reference::Edge(fp) if fp.mid_point.is_none() => fp
            .f3d
            .as_ref()
            .is_some_and(|f| f.program.is_some() || f.undecoded == Some(true)),
        _ => false,
    };
    if !dressup_sets(detail).is_some_and(|sets| {
        sets.iter()
            .filter(|s| s.edge_set_type.as_deref() != Some(FULL_ROUND))
            .any(|s| s.edges.iter().flatten().any(wanted))
    }) {
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            // Inputs not found whose recipe is the standard tail: no
            // fallback proof reads them (mitcad#4596).
            let standard = dressup_sets(detail).map_or(0, |sets| {
                sets.iter()
                    .flat_map(|s| s.edges.iter().flatten())
                    .filter(|r| matches!(r, Reference::Edge(fp) if fp.mid_point.is_none()))
                    .count()
            });
            if standard > 0 {
                eprintln!(
                    "inputs: item {}: {standard} edge inputs not found, each a standard recipe \
                     (no fallback proof applies)",
                    at.position
                );
            }
        }
        return;
    }
    let bound = lineage_binding(at, blobs, result, detail);
    let label = start_label(at, result);
    let Some(sets) = dressup_sets(detail) else {
        return;
    };
    let only_member = sets.len() == 1 && sets[0].edges.as_ref().is_some_and(|e| e.len() == 1);
    let steps: Vec<ProofStep> = starts(at, blobs, result)
        .into_iter()
        .filter(|&(b, k)| k > 0 && bound.is_none_or(|x| x == b))
        .map(|(b, k)| ProofStep {
            blob: b,
            before: at.states.get(b, k),
            after: at.states.get(b, k - 1),
            topology: OnceLock::new(),
        })
        .collect();
    if steps.is_empty() {
        return;
    }
    let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
    for s in sets
        .iter_mut()
        .filter(|s| s.edge_set_type.as_deref() != Some(FULL_ROUND))
    {
        for r in s.edges.iter_mut().flatten() {
            let Reference::Edge(fp) = r else { continue };
            let Some(f) = fp.f3d.as_ref().filter(|_| fp.mid_point.is_none()) else {
                continue;
            };
            let undecoded = f.undecoded == Some(true);
            let program: Option<Vec<i32>> = f
                .program
                .as_ref()
                .map(|w| w.iter().filter_map(|&x| i32::try_from(x).ok()).collect());
            // (Edge, step, how) of every step that proves it.
            let mut hits: Vec<(usize, &ProofStep, String)> = Vec::new();
            let mut why = None;
            if let Some(words) = &program {
                let decoded = recipe_program::decode(words);
                let entities = f.entities.clone().unwrap_or_default();
                for step in &steps {
                    let (topology, mapped) = step.topology();
                    let references = recipe_proofs::reference_faces(
                        &step.before,
                        &step.after,
                        mapped,
                        &entities,
                    );
                    match recipe_proofs::prove(topology, &references, decoded.as_ref()) {
                        Ok(p) => {
                            let names: Vec<&str> = p.proofs.iter().map(|p| p.name()).collect();
                            let how =
                                format!("the topology of its edge recipe ({})", names.join(", "));
                            hits.push((p.edge, step, how));
                        }
                        Err(e) => why = Some(e),
                    }
                }
            } else if undecoded && only_member && bound.is_some() {
                // The lineage-bound single member: the one edge treated.
                let step = &steps[0];
                let geometry = transition::NamedStep {
                    before: &step.before,
                    after: &step.after,
                };
                let treatments = transition::treatments(
                    &transition::topology(&step.before),
                    &transition::topology(&step.after),
                    &geometry,
                    bevel,
                );
                let chain: BTreeSet<usize> = treatments
                    .iter()
                    .flat_map(|t| t.edges.iter().copied())
                    .collect();
                match chain.first() {
                    Some(&e) if chain.len() == 1 => {
                        hits.push((e, step, "the lineage key of its reference".to_owned()));
                    }
                    _ => {
                        why = Some(
                            "the bound history step does not treat exactly one edge".to_owned(),
                        );
                    }
                }
            } else {
                continue;
            }
            let proven = match hits.as_slice() {
                [(e, step, how)] => step.before.edge(*e).map(|g| {
                    let round = closed_loop(&step.before, *e, &g);
                    (g, round, step.blob, how.clone())
                }),
                [] => Err(why.unwrap_or_else(|| recipe_proofs::NO_PROOF.to_owned())),
                _ => Err("the proofs name an edge in several histories".to_owned()),
            };
            match proven {
                Ok((g, round, b, how)) => {
                    if trace {
                        eprintln!(
                            "inputs: item {}: an edge proven by its history step and {how}",
                            at.position
                        );
                    }
                    let text = format!(
                        "{PROVEN_BY_STEP} and {how}: {} before {label}",
                        blobs[b].entry
                    );
                    let template = fp.f3d.clone();
                    *r = proven_edge(template, &text, &g, round);
                    out.found += 1;
                    if !undecoded {
                        // (Its names were counted not found.)
                        out.not_found = out.not_found.saturating_sub(1);
                    }
                }
                Err(e) => {
                    if trace {
                        eprintln!(
                            "inputs: item {}: an edge recipe's fallback proofs: {e}",
                            at.position
                        );
                    }
                }
            }
        }
    }
}

/// Finds the named inputs of the dump's items in the document's ASM
/// history and writes their geometry into the dump.
pub fn resolve(dump: &mut Dump, doc: &F3dFile) -> Resolved {
    let mut out = Resolved::default();
    let Some(items) = dump.timeline.as_mut().and_then(|t| t.items.as_mut()) else {
        return out;
    };
    let blobs = Blobs::default();
    let states = States::new(&blobs, doc);
    let timeline = Timeline::new(items);
    let _ = states
        .circle_states
        .set(seam_states(items, &states, &timeline));
    for (position, item) in items.iter_mut().enumerate() {
        let at = At {
            blobs: &blobs,
            states: &states,
            doc,
            timeline: &timeline,
            position,
            suppressed: no_result_state(item),
        };
        resolve_item(item, &at, &mut out);
    }
    circle_seams(items, &states, &timeline, 1);
    out
}

/// Where an item's inputs are looked for: the history's blobs (read once
/// one needs them), the timeline and the item's position in it.
struct At<'a> {
    blobs: &'a Blobs,
    /// The blobs' states, named once ([`States`]).
    states: &'a States<'a>,
    doc: &'a F3dFile,
    timeline: &'a Timeline,
    position: usize,
    /// The item is suppressed in the file or rolled back ([`starts`],
    /// [`no_result_state`], mitcad#180).
    suppressed: bool,
}

impl At<'_> {
    /// The component (object id) that owns the item (`_f3d.component`).
    fn owner(&self) -> Option<u64> {
        self.timeline
            .points
            .get(self.position)
            .and_then(|p| p.owner)
    }
}

/// [`resolve`] for one item.
fn resolve_item(item: &mut TimelineItem, at: &At, out: &mut Resolved) {
    mitcad_reading::step();
    let (blobs, doc) = (at.blobs, at.doc);
    let result = result_of(item, at);
    resolve_bodies(item, at, result, out);
    resolve_path_edges(item, at, out);
    let replace_face = item.object_type() == Some("ReplaceFaceFeature");
    let relationship = item.object_type() == Some("GeometricRelationship");
    let Some(detail) = item.detail.as_mut() else {
        return;
    };
    if replace_face && let Detail::Other(map) = detail {
        resolve_replace_faces(map, at, result, out);
        return;
    }
    if relationship && let Detail::Other(map) = detail {
        resolve_relationship_sides(map, at, out);
        return;
    }
    if let Detail::ConstructionPlane(p) = detail {
        // Where the file stores the plane (cm): its origin in mm and unit
        // normal.
        let plane = p.geometry.as_ref().and_then(|g| {
            let (o, n) = (g.origin?, g.normal?);
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            (len > 1e-12).then(|| (o.map(|x| x * 10.0), n.map(|x| x / len)))
        });
        resolve_plane_inputs(p.definition.as_mut(), plane, at, out);
        // An angle about a face (a line is an edge or axis) is a tangent plane (mitcad#186:
        // the API lists those as `ConstructionPlaneTangentDefinition`, with
        // the face as `tangentFace`; 11 planes of the real designs).
        if let Some(def) = p.definition.as_mut()
            && def.definition_type.as_deref() == Some("ConstructionPlaneAtAngleDefinition")
            && let Some(Value::Object(face)) = def.other.get("linearEntity")
            && matches!(Reference::from_map(face.clone()), Reference::Face(_))
        {
            let face = def.other.remove("linearEntity").expect("present");
            def.other.insert("tangentFace".to_owned(), face);
            def.definition_type = Some("ConstructionPlaneTangentDefinition".to_owned());
        }
        return;
    }
    if let Detail::ConstructionPoint(p) = detail {
        resolve_plane_inputs(p.definition.as_mut(), None, at, out);
        return;
    }
    // The face a sketch is drawn on (mitcad#4081): a sketch has no state of
    // its own, so the face is looked for at its point of the timeline in
    // every component's history, as a construction plane's face is. Its
    // point (in its component's coordinates) picks the face among several
    // in the sketch's plane.
    if let Detail::Sketch(s) = detail {
        if let Some(Reference::Face(fp)) = s.reference_plane.as_mut()
            && fp.point_on_face.is_none()
            && fp.f3d.is_some()
        {
            find_named(at, None, vec![&mut **fp], None, true, true, out);
        }
        return;
    }
    if let Detail::ConstructionAxis(a) = detail {
        resolve_plane_inputs(a.definition.as_mut(), None, at, out);
        // A face that is no cylinder, cone or torus alone is the face of
        // an axis perpendicular to it at a point (mitcad#186): the file
        // stores the face and the axis' own origin, which the API gives
        // as `point`.
        let origin = a.geometry.as_ref().and_then(|g| g.origin);
        if let Some(def) = a.definition.as_mut()
            && def.definition_type.as_deref() == Some("ConstructionAxisCircularFaceDefinition")
            && let Some(Value::Object(face)) = def.other.get("circularFace")
            && let Reference::Face(fp) = Reference::from_map(face.clone())
            && fp
                .geometry
                .as_ref()
                .and_then(|g| g.geometry_type.as_deref())
                == Some("Plane")
            && let Some(origin) = origin
        {
            let face = def.other.remove("circularFace").expect("present");
            def.other.insert("face".to_owned(), face);
            def.other
                .insert("point".to_owned(), serde_json::json!(origin));
            def.definition_type = Some("ConstructionAxisPerpendicularAtPointDefinition".to_owned());
        }
        return;
    }
    if matches!(detail, Detail::Fillet(_) | Detail::Chamfer(_)) {
        let blobs = blobs.get(doc);
        // (Sets with a member that does not decode, mitcad#4386.)
        unpark_members(detail);
        full_round_sides(at, blobs, result, detail, out);
        expand_faces(at, blobs, result, detail, out);
    }
    // Faces of other components only where an item may take them (an
    // extrusion's extent or profile): a fillet's, chamfer's, thread's or
    // shell's inputs are on the bodies it changes.
    let others = matches!(detail, Detail::Extrude(_));
    let sets = named_edge_sets(detail);
    let dressup = matches!(detail, Detail::Fillet(_) | Detail::Chamfer(_));
    let edges = named_entities(detail);
    if !edges.is_empty() {
        find_named(at, result, edges, Some(&sets), others, false, out);
        split_pieces(detail, out);
        // (An item suppressed in the file is looked for in the state after
        // the item before it, which the file never had: there pieces of one
        // edge its inputs saw can be one edge, and each input takes it.)
        if dressup && !at.suppressed {
            drop_conflicting(detail, out);
        }
    }
    // The edges its history step proves (mitcad#4375), also for sets whose
    // inputs did not decode.
    if dressup && !at.suppressed {
        prove_dressup_edges(at, blobs.get(doc), result, detail, out);
        // Then each input by its recipe's topology or its lineage key
        // (mitcad#4386), before the import's guess.
        prove_recipe_edges(at, blobs.get(doc), result, detail, out);
    }
    if dressup {
        drop_undecoded(detail);
    }
}

/// A replace face's faces (mitcad#4376): the faces it replaces
/// (`sourceFaces`, on the bodies it changes) and the faces it replaces them
/// by (`targetFaces`, which may be another component's), lists of its
/// detail's map, looked for as other items' faces are. A list with an entry
/// that is no reference stays as it is.
fn resolve_replace_faces(
    map: &mut Map<String, Value>,
    at: &At,
    result: Option<i32>,
    out: &mut Resolved,
) {
    for (key, others) in [("sourceFaces", false), ("targetFaces", true)] {
        let Some(Value::Array(list)) = map.get(key) else {
            continue;
        };
        let Some(mut refs) = list
            .iter()
            .map(|v| match v {
                Value::Object(m) => Some(Reference::from_map(m.clone())),
                _ => None,
            })
            .collect::<Option<Vec<Reference>>>()
        else {
            continue;
        };
        let named: Vec<&mut Fingerprint> = refs
            .iter_mut()
            .filter_map(|r| match r {
                Reference::Face(fp) if fp.point_on_face.is_none() && fp.f3d.is_some() => {
                    Some(&mut **fp)
                }
                _ => None,
            })
            .collect();
        if named.is_empty() {
            continue;
        }
        find_named(at, result, named, None, others, false, out);
        map.insert(
            key.to_owned(),
            serde_json::to_value(&refs).expect("serializes"),
        );
    }
}

// Relationship sides (mitcad#4985).

/// One list of a relationship row's side references: the row's place in
/// `rows`, its key (`entitiesOne`, `entitiesTwo`) and its faces and edges.
type SideList = (usize, &'static str, Vec<Reference>);

/// A relationship item's side references (mitcad#4985): the faces and
/// edges each row names on its two sides (`entitiesOne`, `entitiesTwo`,
/// by their names), looked for in the components' histories at the item's
/// point of the timeline, as a sketch's face is (an assembly item has no
/// state of its own), so that each gets the geometry the file gives it (a
/// face's `geometry` and `point_on_face`, an edge's `mid_point`, `length`
/// and ends) and `_f3d.component`, the component whose history has it (in
/// whose coordinates the geometry is), or `_f3d.found` why not. The import
/// then takes a side as the file's own reference where the face or edge it
/// finds by the row's frame is that one. A list with an entry that is no
/// reference stays as it is.
fn resolve_relationship_sides(map: &mut Map<String, Value>, at: &At, out: &mut Resolved) {
    let mut lists = relationship_side_lists(map);
    // Each list's component, as its side's occurrence names it (mitcad#5238).
    let components: Vec<Option<u64>> = lists
        .iter()
        .map(|(row, key, _)| side_component(map, *row, key, at.owner()))
        .collect();
    let named: Vec<&mut Fingerprint> = lists
        .iter_mut()
        .flat_map(|(_, _, refs)| refs.iter_mut())
        .filter_map(named_side)
        .collect();
    if named.is_empty() {
        return;
    }
    find_named(at, None, named, None, true, true, out);
    find_in_side_components(at, &mut lists, &components, out);
    trace_sides_left(at, &mut lists, &components);
    write_relationship_sides(map, lists);
}

/// The component (object id) of the side whose references row `row` lists
/// under `key` (mitcad#5238): the one its occurrence's path ends in
/// (`occurrenceOne` for `entitiesOne`, `occurrenceTwo` for `entitiesTwo`;
/// the decoder's `_f3d.component_object`, a component of this design), or
/// `owner`, the item's own component, where the path is empty (the item's
/// component's own geometry). None where the path ends in a component of
/// another document or its occurrence is not decoded.
fn side_component(
    map: &Map<String, Value>,
    row: usize,
    key: &str,
    owner: Option<u64>,
) -> Option<u64> {
    let occurrence = match key {
        "entitiesOne" => "occurrenceOne",
        _ => "occurrenceTwo",
    };
    let f3d = map.get("rows")?.get(row)?.get(occurrence)?.get("_f3d")?;
    let empty = f3d
        .get("path")
        .and_then(Value::as_array)
        .is_some_and(|p| p.is_empty());
    if empty {
        return owner;
    }
    f3d.get("component_object")?.as_u64()
}

/// [`resolve_relationship_sides`]'s look into each side's own component
/// (mitcad#5238): a side the histories linked to components do not have
/// at the item's point is looked for in the history of the component its
/// occurrence names (`components`, [`side_component`]) at that point,
/// among the blobs no component is linked to. [`Timeline::links`] leaves a
/// blob unlinked where another blob, itself without a component, holds as
/// many of its component's operations (the numbers count per component:
/// two components of the same few items name both blobs alike), so
/// [`find_named`] never looks into it. The state is the one after
/// that component's last item before the relationship whose operation the
/// blob holds ([`Timeline::state_of`]), else up to [`EARLIER`] states
/// before it, as for the other components' histories. Then (what is still
/// not found) the states after the item in the component's histories, the
/// linked ones too ([`later_views`]): a relationship keeps its sides'
/// names as the component's geometry had them when the relationship was
/// last solved, which may be after later items of that component renamed
/// the face (the bundle run of mitcad#5238: a side found in no state at or
/// before the item, its names in the newest state of its component's own
/// history, two states after the item). What is found there gets the
/// component (`_f3d.component`), in whose coordinates its geometry is; the
/// import still takes it only where it is on the side's bodies at the
/// item and gives the row's frame, so a face that a later item moved or
/// reshaped is not taken.
fn find_in_side_components(
    at: &At,
    lists: &mut [SideList],
    components: &[Option<u64>],
    out: &mut Resolved,
) {
    let blobs = at.blobs.get(at.doc);
    let links = at.timeline.links(blobs);
    let position = at.position;
    for ((_, _, refs), component) in lists.iter_mut().zip(components) {
        let Some(component) = *component else {
            continue;
        };
        let mut left: Left = refs
            .iter_mut()
            .filter_map(named_side)
            .map(|fp| (fp, (0, 1), None))
            .collect();
        if left.is_empty() {
            continue;
        }
        let state = |b: usize| at.timeline.state_of(blobs, b, component, position);
        let unlinked = side_blobs(links, None, state);
        let mut found = Vec::new();
        if !unlinked.is_empty() {
            let views = (0..=EARLIER)
                .flat_map(|e| unlinked.iter().map(move |&(b, k)| (b, e, k + e)))
                .filter(|&(b, _, k)| k <= blobs[b].history.states.len());
            left = search_marked(at.states, left, views, &mut found, true, &|b, e| {
                let entry = &blobs[b].entry;
                match e {
                    0 => format!("{entry} (the side's component's history) at item {position}"),
                    e => format!(
                        "{entry} (the side's component's history) {e} states before item \
                         {position}"
                    ),
                }
            });
        }
        let held = side_blobs(links, Some(component), state);
        if !left.is_empty() && !held.is_empty() {
            let views = later_views(&held).into_iter();
            left = search_marked(at.states, left, views, &mut found, true, &|b, l| {
                let entry = &blobs[b].entry;
                format!("{entry} (the side's component's history) {l} states after item {position}")
            });
        }
        // Names that fit several faces equally (mitcad#5238).
        for (fp, _, _) in left {
            side_candidates(at, blobs, &held, component, fp);
        }
        for (fp, _) in found {
            if let Some(f) = fp.f3d.as_mut() {
                f.component = Some(component);
            }
            out.found += 1;
            out.not_found = out.not_found.saturating_sub(1);
        }
    }
}

/// A face side whose names fit several faces of its component's history
/// equally (mitcad#5238: a side named by its face's own name alone, which
/// two faces of the component carry at the item, not on one surface): the
/// geometry of each of those faces (`_f3d.candidates`, in the component's
/// coordinates, `_f3d.component`), from the first state that has two or
/// more: the item's state in each of the component's histories
/// (`held`, [`side_blobs`]), then the states after it ([`later_views`]).
/// The faces are those that carry every name of the recipe's first entity
/// ([`fitting_faces`]). The import takes the one face among them that
/// lies on the side's bodies and gives the row's frame, as of the faces
/// that fit a vertex's names the decoder takes the one on the plane the
/// file stores (mitcad#4134); with none or several the side stays
/// unread.
fn side_candidates(
    at: &At,
    blobs: &[Blob],
    held: &[(usize, usize)],
    component: u64,
    fp: &mut Fingerprint,
) {
    if fp.object_type.as_deref() != Some("BRepFace") {
        return;
    }
    let Some(entities) = fp.f3d.as_ref().and_then(|f| f.entities.clone()) else {
        return;
    };
    let position = at.position;
    let views = held
        .iter()
        .map(|&(b, k)| (b, 0, k))
        .chain(later_views(held));
    for (b, l, k) in views {
        let state = at.states.get(b, k);
        let fitting = fitting_faces(&state, &entities);
        if fitting.len() < 2 {
            continue;
        }
        let mut candidates = Vec::new();
        for i in &fitting {
            let mut one = Fingerprint {
                object_type: fp.object_type.clone(),
                ..Fingerprint::default()
            };
            if fill_face(&state, *i, &mut one).is_ok() {
                candidates.push(one);
            }
        }
        if candidates.len() < 2 {
            continue;
        }
        let n = candidates.len();
        let entry = &blobs[b].entry;
        if let Some(f) = fp.f3d.as_mut() {
            f.candidates = Some(candidates);
            f.component = Some(component);
            f.found = Some(match l {
                0 => format!(
                    "{entry} (the side's component's history) at item {position}: {n} faces fit \
                     the names, kept for the row's frame"
                ),
                l => format!(
                    "{entry} (the side's component's history) {l} states after item {position}: \
                     {n} faces fit the names, kept for the row's frame"
                ),
            });
        }
        return;
    }
}

/// The faces of a state that carry every name of a face recipe's first
/// entity (the face itself), of those the ones next to the most faces the
/// recipe lists around it ([`NamedState::faces_around`]); in the order of
/// the state's faces.
fn fitting_faces(state: &NamedState, entities: &[Vec<EntityName>]) -> Vec<usize> {
    let Some(first) = entities.first().filter(|f| !f.is_empty()) else {
        return Vec::new();
    };
    let full: Vec<usize> = (0..state.faces.len())
        .filter(|&i| {
            first
                .iter()
                .all(|n| state.faces[i].names.iter().any(|m| m.is(n)))
        })
        .collect();
    let around = |i: usize| state.faces_around(i, entities);
    let best = full.iter().map(|&i| around(i)).max().unwrap_or(0);
    full.into_iter().filter(|&i| around(i) == best).collect()
}

/// The blobs [`find_in_side_components`] looks into for a side: those no
/// component is linked to (`links`, by blob), and those linked to `linked`
/// where it is given (the side's component), for which `state` gives the
/// side's component's state at the item, with that state.
fn side_blobs(
    links: &[Option<u64>],
    linked: Option<u64>,
    state: impl Fn(usize) -> Option<usize>,
) -> Vec<(usize, usize)> {
    (0..links.len())
        .filter(|&b| links[b].is_none() || (linked.is_some() && links[b] == linked))
        .filter_map(|b| Some((b, state(b)?)))
        .collect()
}

/// The states after the item that [`find_in_side_components`] looks into
/// (mitcad#5238), as `(blob, l, state)` views: for each blob and its state
/// `k` at the item (newest first, [`side_blobs`]), the state `l` after it
/// (`k - l`), the nearest first, up to [`EARLIER`] states after it and the
/// newest state (0) where that is further.
fn later_views(held: &[(usize, usize)]) -> Vec<(usize, usize, usize)> {
    let mut views = Vec::new();
    let longest = held.iter().map(|&(_, k)| k).max().unwrap_or(0);
    for l in 1..=longest.min(EARLIER) {
        views.extend(
            held.iter()
                .filter(|&&(_, k)| l <= k)
                .map(|&(b, k)| (b, l, k - l)),
        );
    }
    views.extend(
        held.iter()
            .filter(|&&(_, k)| k > EARLIER)
            .map(|&(b, k)| (b, k, 0)),
    );
    views
}

/// For `MITCAD_TRACE_RELATIONSHIP_SIDES` (mitcad#4985): each relationship
/// side the histories at the item's point do not have, with the blobs whose
/// newest states have its names (any blob, also one of no component the
/// timeline links), and (mitcad#5238) the side's component as its
/// occurrence names it, the blobs linked to it and its state at the item in
/// each blob that holds its operations.
fn trace_sides_left(at: &At, lists: &mut [SideList], components: &[Option<u64>]) {
    if std::env::var_os("MITCAD_TRACE_RELATIONSHIP_SIDES").is_none() {
        return;
    }
    let blobs = at.blobs.get(at.doc);
    let links = at.timeline.links(blobs);
    for ((row, key, refs), component) in lists.iter_mut().zip(components) {
        if let Some(c) = *component
            && refs.iter_mut().any(|r| named_side(r).is_some())
        {
            let states: Vec<String> = (0..blobs.len())
                .filter_map(|b| {
                    let k = at.timeline.state_of(blobs, b, c, at.position)?;
                    let link = links.get(b).copied().flatten();
                    Some(format!(
                        "{} (component {link:?}): {k} of {}",
                        blobs[b].entry,
                        blobs[b].history.states.len()
                    ))
                })
                .collect();
            eprintln!(
                "decode: relationship side at item {} row {} {key}: its component {c}, \
                 its states at the item: {states:?}",
                at.position,
                *row + 1,
            );
        }
        for r in refs.iter_mut() {
            let edge = matches!(r, Reference::Edge(_));
            let Some(f) = named_side(r).and_then(|fp| fp.f3d.as_ref()) else {
                continue;
            };
            let entities = f.entities.clone().unwrap_or_default();
            let held: Vec<String> = (0..blobs.len())
                .filter_map(|b| {
                    let state = at.states.get(b, 0);
                    let n = if edge {
                        usize::from(state.find_edge(&entities).is_ok())
                    } else {
                        entities
                            .iter()
                            .map(|e| state.faces_named(e).len())
                            .min()
                            .unwrap_or(0)
                    };
                    (n > 0).then(|| {
                        let link = links.get(b).copied().flatten();
                        format!("{} (component {link:?}): {n}", blobs[b].entry)
                    })
                })
                .collect();
            eprintln!(
                "decode: relationship side at item {} row {} {key} not found ({:?}), \
                 document {:?}; newest states with its names: {held:?}",
                at.position,
                *row + 1,
                f.found,
                f.document,
            );
            if let Some(c) = *component
                && !edge
            {
                trace_side_states(at, blobs, links, c, &entities);
            }
        }
    }
}

/// [`trace_sides_left`]'s look at a face side not found (mitcad#5238): its
/// names (`tag[operations]` per entity, the face's own first), and in each
/// history of its component (linked to it or to none) every state from the
/// item's to the newest (at most [`EARLIER`] + 1 of them, the newest among
/// them): how many faces each entity's names give, what the face lookup
/// says, and the names of the faces the first entity gives.
fn trace_side_states(
    at: &At,
    blobs: &[Blob],
    links: &[Option<u64>],
    component: u64,
    entities: &[Vec<EntityName>],
) {
    let names = |e: &[EntityName]| {
        e.iter()
            .map(|n| format!("{}{:?}", n.tag, n.ops))
            .collect::<Vec<_>>()
    };
    let wanted: Vec<Vec<String>> = entities.iter().map(|e| names(e)).collect();
    eprintln!("decode: relationship side names: {wanted:?}");
    let first = entities.first().map(Vec::as_slice).unwrap_or_default();
    let held = side_blobs(links, Some(component), |b| {
        at.timeline.state_of(blobs, b, component, at.position)
    });
    for (b, k) in held {
        let mut states: Vec<usize> = (0..=k).rev().take(EARLIER + 1).collect();
        if k > EARLIER {
            states.push(0);
        }
        for s in states {
            let state = at.states.get(b, s);
            let counts: Vec<usize> = entities
                .iter()
                .map(|e| state.faces_named(e).len())
                .collect();
            let lookup = match state.find_face_surface(entities) {
                Ok(i) => format!("face {i}"),
                Err(e) => e,
            };
            let faces: Vec<Vec<String>> = state
                .faces_named(first)
                .into_iter()
                .take(4)
                .map(|i| {
                    state.faces[i]
                        .names
                        .iter()
                        .map(|n| format!("{}{:?}", n.tag, n.ops))
                        .collect()
                })
                .collect();
            eprintln!(
                "decode: relationship side state: {} state {s} ({} after the item): faces per entity {counts:?}, \
                 lookup: {lookup}; the faces of the first entity's names: {faces:?}",
                blobs[b].entry,
                k - s,
            );
        }
    }
}

/// The side references of each row of a relationship's detail
/// ([`resolve_relationship_sides`]); a list with an entry that is no
/// reference (a side the decoder could not name) is not among them.
fn relationship_side_lists(map: &Map<String, Value>) -> Vec<SideList> {
    let Some(Value::Array(rows)) = map.get("rows") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        for key in ["entitiesOne", "entitiesTwo"] {
            let Some(Value::Array(list)) = row.get(key) else {
                continue;
            };
            let refs = list
                .iter()
                .map(|v| match v {
                    Value::Object(m) => Some(Reference::from_map(m.clone())),
                    _ => None,
                })
                .collect::<Option<Vec<Reference>>>();
            if let Some(refs) = refs {
                out.push((i, key, refs));
            }
        }
    }
    out
}

/// A relationship side's face or edge that carries names and no geometry
/// yet ([`resolve_relationship_sides`]).
fn named_side(r: &mut Reference) -> Option<&mut Fingerprint> {
    if is_undecoded(r) {
        return None;
    }
    match r {
        Reference::Edge(fp) if fp.mid_point.is_none() && fp.f3d.is_some() => Some(&mut **fp),
        Reference::Face(fp) if fp.point_on_face.is_none() && fp.f3d.is_some() => Some(&mut **fp),
        _ => None,
    }
}

/// Writes the side lists back into their rows ([`resolve_relationship_sides`]).
fn write_relationship_sides(map: &mut Map<String, Value>, lists: Vec<SideList>) {
    let Some(Value::Array(rows)) = map.get_mut("rows") else {
        return;
    };
    for (i, key, refs) in lists {
        if let Some(Value::Object(row)) = rows.get_mut(i) {
            row.insert(
                key.to_owned(),
                serde_json::to_value(&refs).expect("serializes"),
            );
        }
    }
}

/// The edge inputs of a fillet's or chamfer's sets that were found.
fn found_dressup_edges(detail: &mut Detail) -> Vec<&mut Fingerprint> {
    let sets = match detail {
        Detail::Fillet(f) => f.edge_sets.as_mut(),
        Detail::Chamfer(c) => c.edge_sets.as_mut(),
        _ => None,
    };
    sets.into_iter()
        .flatten()
        .flat_map(|s| s.edges.iter_mut().flatten())
        .filter_map(|r| match r {
            Reference::Edge(fp) if fp.mid_point.is_some() && fp.f3d.is_some() => Some(&mut **fp),
            _ => None,
        })
        .collect()
}

/// An edge fingerprint's geometry in millimetres, as [`NamedState::edge`]
/// gives it.
fn fingerprint_edge(fp: &Fingerprint) -> Option<EdgeGeometry> {
    let mm = |p: [f64; 3]| p.map(|x| x * 10.0);
    Some(EdgeGeometry {
        mid: mm(fp.mid_point?),
        length: fp.length? * 10.0,
        start: mm(fp.start_point.flatten()?),
        end: mm(fp.end_point.flatten()?),
        direction: fp.f3d.as_ref()?.direction.unwrap_or([0.0; 3]),
    })
}

/// Inputs of one fillet or chamfer that found the same edge although their
/// names and their stored curves differ (mitcad#306): two stored curves are
/// two edges as the inputs saw them, so the names cannot have found both in
/// that edge. Those of them whose stored curves the edge does not lie
/// within (it runs beyond their ends, or off them: an edge their names fit
/// in a state that does not have theirs) are left not found, with why; the
/// others keep it (an input whose stored edge was longer than the edge now
/// is, mitcad#305, keeps it as one that is the stored edge does). Not for
/// an item suppressed in the file ([`resolve_item`]).
fn drop_conflicting(detail: &mut Detail, out: &mut Resolved) {
    let mut edges = found_dressup_edges(detail);
    // The inputs by the edge they found (its place, in its component).
    let key = |fp: &Fingerprint| {
        let r = |p: [f64; 3]| p.map(|x| (x * 1e6).round() as i64);
        (
            fp.mid_point.map(r),
            fp.length.map(|l| (l * 1e6).round() as i64),
            fp.f3d.as_ref().and_then(|f| f.component),
        )
    };
    let mut groups: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, fp) in edges.iter().enumerate() {
        groups.entry(key(fp)).or_default().push(i);
    }
    for members in groups.values() {
        if members.len() < 2 {
            continue;
        }
        let f3d = |i: usize| edges[i].f3d.as_ref().expect("named");
        let distinct = |of: &dyn Fn(usize) -> String| {
            let mut v: Vec<String> = members.iter().map(|&i| of(i)).collect();
            v.sort();
            v.dedup();
            v.len()
        };
        let names = |i: usize| serde_json::to_string(&f3d(i).entities).unwrap_or_default();
        let curves = |i: usize| serde_json::to_string(&f3d(i).curves).unwrap_or_default();
        let with_curves = members.iter().filter(|&&i| f3d(i).curves.is_some()).count();
        if with_curves < 2 || distinct(&names) < 2 || distinct(&curves) < 2 {
            continue;
        }
        for &i in members {
            let curves = stored_curves(edges[i]);
            let Some((fit, _)) = fingerprint_edge(edges[i]).and_then(|g| best_fit(&curves, &g))
            else {
                continue;
            };
            let why = match fit.rank(CURVE_TOLERANCE) {
                2 => format!(
                    "the edge its names fit, which another input of the item with another \
                     stored curve found too, runs {:.4} mm beyond the ends of its stored curve",
                    fit.beyond
                ),
                3 => format!(
                    "the edge its names fit, which another input of the item with another \
                     stored curve found too, lies {:.4} mm off its stored curve",
                    fit.off
                ),
                _ => continue,
            };
            let fp = &mut *edges[i];
            fp.mid_point = None;
            fp.length = None;
            fp.start_point = None;
            fp.end_point = None;
            if let Some(f) = fp.f3d.as_mut() {
                f.direction = None;
                f.loop_points = None;
                f.component = None;
                f.found = Some(why);
            }
            out.found = out.found.saturating_sub(1);
            out.not_found += 1;
        }
    }
}

/// The edge set of each input [`named_entities`] gives of a fillet or
/// chamfer (none for another item's).
fn named_edge_sets(detail: &Detail) -> Vec<usize> {
    let sets: Vec<&Option<Vec<Reference>>> = match detail {
        Detail::Fillet(d) => d.edge_sets.iter().flatten().map(|s| &s.edges).collect(),
        Detail::Chamfer(d) => d.edge_sets.iter().flatten().map(|s| &s.edges).collect(),
        _ => return Vec::new(),
    };
    sets.iter()
        .enumerate()
        .flat_map(|(i, edges)| {
            edges
                .iter()
                .flatten()
                .filter(|r| {
                    !is_undecoded(r)
                        && matches!(r, Reference::Edge(fp) if fp.mid_point.is_none() && fp.f3d.is_some())
                })
                .map(move |_| i)
        })
        .collect()
}

/// The keys of a construction plane's definition that hold the entities
/// it is measured from (mitcad#178; `planarEntity` is a field of its own).
const PLANE_INPUT_KEYS: [&str; 18] = [
    "linearEntity",
    "planarEntityOne",
    "planarEntityTwo",
    "linearEntityOne",
    "linearEntityTwo",
    "pointEntity",
    "pointEntityOne",
    "pointEntityTwo",
    "pointEntityThree",
    "tangentFace",
    "point",
    // Points and axes (mitcad#186).
    "edgeEntity",
    "circularFace",
    "face",
    "circularEntity",
    "planeOne",
    "planeTwo",
    "planeThree",
];

/// A construction plane's or point's named faces, edges and vertices
/// (mitcad#178). A datum has no ASM state of its own: they are looked for
/// in each history at its point of the timeline (the state after the last
/// item of the history's component before it), as other components'
/// inputs are. `plane`: where the file stores the construction plane (its
/// origin in mm and unit normal), by which a vertex input whose names fit
/// several vertices is the one on it (mitcad#4134).
fn resolve_plane_inputs(
    def: Option<&mut super::ir::Definition>,
    plane: Option<([f64; 3], [f64; 3])>,
    at: &At,
    out: &mut Resolved,
) {
    let Some(def) = def else {
        return;
    };
    let mut refs: Vec<(Option<&str>, Reference)> = Vec::new();
    if let Some(r) = def.planar_entity.take() {
        refs.push((None, r));
    }
    for k in PLANE_INPUT_KEYS {
        if let Some(Value::Object(m)) = def.other.remove(k) {
            refs.push((Some(k), Reference::from_map(m)));
        }
    }
    let mut paths: Vec<Reference> = match def.other.remove("pathEntities") {
        Some(Value::Array(v)) => v
            .into_iter()
            .filter_map(|v| match v {
                Value::Object(m) => Some(Reference::from_map(m)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    // The plane the file stores, for the vertex inputs while they are
    // looked for.
    let hint = |fp: &mut Fingerprint, on: bool| {
        if let Some(f) = fp.f3d.as_mut() {
            match plane.filter(|_| on) {
                Some((o, n)) => {
                    f.other.insert(
                        ON_PLANE.to_owned(),
                        serde_json::json!([o[0], o[1], o[2], n[0], n[1], n[2]]),
                    );
                }
                None => {
                    f.other.remove(ON_PLANE);
                }
            }
        }
    };
    for (_, r) in &mut refs {
        if let Reference::Vertex(fp) = r {
            hint(fp, true);
        }
    }
    let named: Vec<&mut Fingerprint> = refs
        .iter_mut()
        .map(|(_, r)| r)
        .chain(paths.iter_mut())
        .filter_map(|r| match r {
            Reference::Edge(fp) if fp.mid_point.is_none() && fp.f3d.is_some() => Some(&mut **fp),
            Reference::Face(fp) if fp.point_on_face.is_none() && fp.f3d.is_some() => {
                Some(&mut **fp)
            }
            Reference::Vertex(fp) if fp.point.is_none() && fp.f3d.is_some() => Some(&mut **fp),
            _ => None,
        })
        .collect();
    if !named.is_empty() {
        find_named(at, None, named, None, true, true, out);
    }
    for (_, r) in &mut refs {
        if let Reference::Vertex(fp) = r {
            hint(fp, false);
        }
    }
    for (k, r) in refs {
        match k {
            None => def.planar_entity = Some(r),
            Some(k) => {
                def.other
                    .insert(k.to_owned(), serde_json::to_value(&r).expect("serializes"));
            }
        }
    }
    if !paths.is_empty() {
        def.other.insert(
            "pathEntities".to_owned(),
            serde_json::to_value(&paths).expect("serializes"),
        );
    }
}

// Inputs found on several threads (mitcad#103).

/// [`resolve`] on up to `threads` threads: the items are independent of
/// each other (each reads the history's blobs, read once for all), so the
/// dump comes out the same; on large designs finding the inputs took over
/// a minute on one thread.
pub fn resolve_on(dump: &mut Dump, doc: &F3dFile, threads: usize) -> Resolved {
    if threads <= 1 {
        return resolve(dump, doc);
    }
    let Some(items) = dump.timeline.as_mut().and_then(|t| t.items.as_mut()) else {
        return Resolved::default();
    };
    let blobs = Blobs::default();
    let states = States::new(&blobs, doc);
    let timeline = Timeline::new(items);
    let _ = states
        .circle_states
        .set(seam_states(items, &states, &timeline));
    let queue = std::sync::Mutex::new(items.iter_mut().enumerate());
    let found = std::sync::Mutex::new(Resolved::default());
    let work = || {
        let mut out = Resolved::default();
        loop {
            let next = queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .next();
            let Some((position, item)) = next else {
                break;
            };
            let at = At {
                blobs: &blobs,
                states: &states,
                doc,
                timeline: &timeline,
                position,
                suppressed: no_result_state(item),
            };
            resolve_item(item, &at, &mut out);
        }
        let mut found = found
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        found.found += out.found;
        found.not_found += out.not_found;
    };
    // (A stopped read ends its threads, then here, mitcad#6090.)
    let reading = mitcad_reading::current();
    std::thread::scope(|scope| {
        for _ in 1..threads {
            let reading = reading.clone();
            // (One that does not start leaves its items to the others.)
            let _ = std::thread::Builder::new()
                .name("mitcad-import-inputs".to_owned())
                .stack_size(64 << 20)
                .spawn_scoped(scope, move || mitcad_reading::share(reading, work));
        }
        work();
    });
    mitcad_reading::step();
    circle_seams(items, &states, &timeline, threads);
    found
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An input [`find_named`] looks for: the first state it was found in
/// (blob index, states before the state the pass starts from), else why
/// not.
struct Input<'f> {
    fp: &'f mut Fingerprint,
    twin: (usize, usize),
    /// The edge set of the fillet or chamfer the input belongs to (none for the inputs of other items).
    set: Option<usize>,
    entities: Vec<Vec<EntityName>>,
    why: String,
    hit: Option<(usize, usize)>,
    /// The edge found, in the state of `hit`.
    edge: Option<usize>,
    /// The other edges the input is ([`by_stored_pieces`]).
    pieces: Vec<usize>,
    /// How an edge was picked where several fit ([`pick_edge`]).
    how: &'static str,
}

/// An input not found yet, with its place among the item's inputs of the
/// same names ([`locate`]) and its edge set.
type Left<'f> = Vec<(&'f mut Fingerprint, (usize, usize), Option<usize>)>;

/// Finds named edges and faces in the history state before the item
/// whose state is `result`, else up to [`EARLIER`] states before it; what
/// is in none of them, in the other components' histories at the item's
/// point of the timeline (mitcad#161: a sweep along an edge of another
/// component's body), else up to [`EARLIER`] states before that.
///
/// With `twins` (the edge set of each input; fillets and chamfers), inputs
/// of the same names take the edges that fit them one each ([`locate`]), and
/// inputs of one set that fit the same edges alike too ([`resolve_alike`]).
fn find_named(
    at: &At,
    result: Option<i32>,
    edges: Vec<&mut Fingerprint>,
    twins: Option<&[usize]>,
    others: bool,
    surface: bool,
    out: &mut Resolved,
) {
    let blobs = at.blobs.get(at.doc);
    // The blobs that hold the item's start, with the position of the
    // state just before it (newest first; [`starts`]).
    let own = starts(at, blobs, result);
    // Inputs with the same names: each the k-th of n.
    let keys: Vec<String> = edges
        .iter()
        .map(|fp| {
            let f = fp.f3d.as_ref();
            serde_json::to_string(&(
                fp.object_type.as_deref(),
                f.and_then(|f| f.entities.as_ref()),
            ))
            .unwrap_or_default()
        })
        .collect();
    let nth: Vec<(usize, usize)> = (0..keys.len())
        .map(|i| {
            if twins.is_none() {
                return (0, 1);
            }
            let k = keys[..i].iter().filter(|x| **x == keys[i]).count();
            (k, keys.iter().filter(|x| **x == keys[i]).count())
        })
        .collect();
    let mut left: Left = edges
        .into_iter()
        .zip(nth)
        .enumerate()
        .map(|(i, (fp, twin))| (fp, twin, twins.and_then(|s| s.get(i).copied())))
        .collect();
    if own.is_empty() {
        note_left(&mut left, &no_start(at, result));
    } else {
        // The state just before the item; for what is not there, the
        // earlier ones (some inputs name faces as an earlier state had
        // them).
        let label = start_label(at, result);
        for earlier in [0..1, 1..EARLIER + 1] {
            if left.is_empty() {
                break;
            }
            let views = earlier
                .flat_map(|e| own.iter().map(move |&(b, k)| (b, e, k + e)))
                .filter(|&(b, _, k)| k <= blobs[b].history.states.len());
            left = search(at.states, left, views, out, surface, &|b, e| {
                let entry = &blobs[b].entry;
                match e {
                    0 => format!("{entry} before {label}"),
                    e => format!("{entry} {e} states before {label}"),
                }
            });
        }
        // (mitcad#4177) An edge of a face an item suppressed before it
        // would make.
        // (mitcad#4363) Or an edge such an item would make between faces
        // that are there.
        let suppressed = at.suppressed && result.filter(|&r| r > 0).is_none();
        let after_suppressed = suppressed && at.timeline.suppressed_since_state(at.position);
        for (fp, _, _) in left.iter_mut() {
            if let Some(f) = fp.f3d.as_mut() {
                f.found = unmade_face(f.found.take(), suppressed, after_suppressed);
            }
        }
    }
    if left.is_empty() || !others {
        note_stored_faces(at, &mut left);
        out.not_found += left.len();
        return;
    }
    // Other components' histories at the item's point of the timeline:
    // the state after the last item of the blob's component before it.
    let links = at.timeline.links(blobs);
    let other_blobs: Vec<(usize, usize)> = (0..blobs.len())
        .filter(|b| !own.iter().any(|(o, _)| o == b))
        .filter_map(|b| Some((b, at.timeline.state_at(blobs, b, at.position)?)))
        .collect();
    let views = (0..=EARLIER)
        .flat_map(|e| other_blobs.iter().map(move |&(b, k)| (b, e, k + e)))
        .filter(|&(b, _, k)| k <= blobs[b].history.states.len());
    let position = at.position;
    let mut found = Vec::new();
    left = search_marked(at.states, left, views, &mut found, surface, &|b, e| {
        let entry = &blobs[b].entry;
        match e {
            0 => format!("{entry} (another component's history) at item {position}"),
            e => format!("{entry} (another component's history) {e} states before item {position}"),
        }
    });
    for (fp, b) in found {
        if let Some(f) = fp.f3d.as_mut() {
            f.component = links[b];
        }
        out.found += 1;
    }
    trace_vertices_left(at, blobs, &left);
    trace_faces_left(at, blobs, &left);
    note_stored_faces(at, &mut left);
    out.not_found += left.len();
}

/// For the import's trace (`MITCAD_IMPORT_TRACE`): for a face input not
/// found, the faces of the history states around the item that carry its
/// first name's tag and first operation, with the operations they have
/// there (mitcad#4176: a profile face whose names are in no state).
fn trace_faces_left(at: &At, blobs: &[Blob], left: &Left<'_>) {
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_none() {
        return;
    }
    for (fp, _, _) in left {
        if fp.object_type.as_deref() != Some("BRepFace") {
            continue;
        }
        let Some(entities) = fp.f3d.as_ref().and_then(|f| f.entities.as_ref()) else {
            continue;
        };
        let Some(first) = entities.first() else {
            continue;
        };
        eprintln!(
            "decode: face input at item {} not found ({:?}); its first entity {:?}",
            at.position,
            fp.f3d.as_ref().and_then(|f| f.found.as_deref()),
            first
                .iter()
                .map(|n| format!("{}{:?}", n.tag, n.ops))
                .collect::<Vec<_>>()
        );
        for (b, blob) in blobs.iter().enumerate() {
            let Some(start) = at.timeline.state_at(blobs, b, at.position) else {
                continue;
            };
            let end = (start + 2).min(blob.history.states.len() + 1);
            for k in start.saturating_sub(2)..end {
                let state = at.states.get(b, k);
                let named: Vec<usize> = entities
                    .iter()
                    .map(|e| state.faces_named(e).len())
                    .collect();
                let alike: Vec<String> = state
                    .faces
                    .iter()
                    .flat_map(|f| &f.names)
                    .filter(|m| {
                        first.iter().any(|n| {
                            m.tag == n.tag
                                && m.ops.first().map(|o| o.abs()) == n.ops.first().map(|o| o.abs())
                        })
                    })
                    .map(|m| format!("{}{:?}", m.tag, m.ops))
                    .collect();
                // The names without their negative operations, and the
                // faces next to the most of the faces the other entities
                // name.
                let positive: Vec<Vec<EntityName>> = entities
                    .iter()
                    .map(|names| {
                        names
                            .iter()
                            .map(|n| EntityName {
                                ops: n.ops.iter().copied().filter(|&o| o >= 0).collect(),
                                ..n.clone()
                            })
                            .collect()
                    })
                    .collect();
                let named_positive: Vec<usize> = positive
                    .iter()
                    .map(|e| state.faces_named(e).len())
                    .collect();
                let around: Vec<(usize, usize)> = (0..state.faces.len())
                    .map(|f| (state.faces_around(f, &positive), f))
                    .filter(|(n, _)| *n > 0)
                    .collect();
                let most = around.iter().map(|(n, _)| *n).max().unwrap_or(0);
                let best: Vec<String> = around
                    .iter()
                    .filter(|(n, _)| *n == most)
                    .map(|&(_, f)| {
                        let names: Vec<String> = state.faces[f]
                            .names
                            .iter()
                            .map(|m| format!("{}{:?}", m.tag, m.ops))
                            .collect();
                        format!("face {f} {names:?}")
                    })
                    .collect();
                eprintln!(
                    "decode:   {} state {k}: {} faces; faces per name {named:?}, without negative operations {named_positive:?}; alike {alike:?}; next to {most} of the {} others: {best:?}",
                    blob.entry,
                    state.faces.len(),
                    entities.len().saturating_sub(1)
                );
            }
        }
    }
}

/// For the import's trace (`MITCAD_IMPORT_TRACE`): the history states of
/// every blob that hold a face named by an operation of a vertex input not
/// found, with the names of those faces.
fn trace_vertices_left(at: &At, blobs: &[Blob], left: &Left<'_>) {
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_none() {
        return;
    }
    for (fp, _, _) in left {
        if fp.object_type.as_deref() != Some("BRepVertex") {
            continue;
        }
        let Some(entities) = fp.f3d.as_ref().and_then(|f| f.entities.as_ref()) else {
            continue;
        };
        let ops: std::collections::HashSet<i64> = entities
            .iter()
            .flatten()
            .flat_map(|n| n.ops.iter().copied())
            .collect();
        eprintln!(
            "decode: vertex input at item {} not found ({:?}); operations {ops:?}",
            at.position,
            fp.f3d.as_ref().and_then(|f| f.found.as_deref())
        );
        let links = at.timeline.links(blobs);
        for (b, blob) in blobs.iter().enumerate() {
            let start = at.timeline.state_at(blobs, b, at.position);
            eprintln!(
                "decode:   {}: component {:?}, state at the item {start:?} of {}",
                blob.entry,
                links.get(b),
                blob.history.states.len()
            );
            let Some(start) = start else { continue };
            for k in start..(start + 4).min(blob.history.states.len() + 1) {
                let state = at.states.get(b, k);
                let named: Vec<usize> = entities
                    .iter()
                    .map(|e| state.faces_named(e).len())
                    .collect();
                let vertex = state
                    .find_vertex(entities)
                    .and_then(|(v, body)| state.vertex(v, body).map(|p| (v, body, p)));
                eprintln!(
                    "decode:     state {k}: {} faces; faces per name {named:?}; vertex {vertex:?}",
                    state.faces.len()
                );
            }
        }
    }
}

/// One pass of [`find_named`]: each input looks for its entity in the
/// states `views` give (blob, states before the pass's first state,
/// steps back from the blob's last state), in that order, and takes the
/// first it is in; `found` says where. Returns the inputs not found,
/// with the first reason.
fn search<'f>(
    states: &States,
    left: Left<'f>,
    views: impl Iterator<Item = (usize, usize, usize)>,
    out: &mut Resolved,
    surface: bool,
    found: &dyn Fn(usize, usize) -> String,
) -> Left<'f> {
    let mut hits = Vec::new();
    let left = search_marked(states, left, views, &mut hits, surface, found);
    out.found += hits.len();
    left
}

/// [`search`], giving each input found with its blob.
fn search_marked<'f>(
    states: &States,
    left: Left<'f>,
    views: impl Iterator<Item = (usize, usize, usize)>,
    hits: &mut Vec<(&'f mut Fingerprint, usize)>,
    surface: bool,
    found: &dyn Fn(usize, usize) -> String,
) -> Left<'f> {
    // Each input takes the first state (in this order) it is found in, and
    // the first reason it is not. The states are named one at a time: all
    // of them at once (up to EARLIER per blob, on each of the threads of
    // `resolve_on`) took gigabytes on large designs and ran the process out
    // of memory (mitcad#132).
    let mut inputs: Vec<Input> = left
        .into_iter()
        .filter_map(|(fp, twin, set)| {
            let f = fp.f3d.as_mut()?;
            let entities = f.entities.clone().unwrap_or_default();
            let why = f.found.take().unwrap_or_default();
            Some(Input {
                fp,
                twin,
                set,
                entities,
                why,
                hit: None,
                edge: None,
                pieces: Vec::new(),
                how: "",
            })
        })
        .collect();
    for (b, e, k) in views {
        if inputs.iter().all(|i| i.hit.is_some()) {
            break;
        }
        let state = states.get(b, k);
        for input in inputs.iter_mut().filter(|i| i.hit.is_none()) {
            match locate(
                &state,
                input.fp,
                &input.entities,
                input.twin,
                surface,
                input.set.is_some(),
            ) {
                Ok((how, edges)) => {
                    input.hit = Some((b, e));
                    input.edge = edges.first().copied();
                    input.pieces = edges.get(1..).unwrap_or_default().to_vec();
                    input.how = how;
                }
                Err(err) if input.why.is_empty() => input.why = err,
                Err(_) => {}
            }
        }
        resolve_alike(&state, &mut inputs, (b, e));
    }
    let mut still = Vec::new();
    for Input {
        fp,
        twin,
        set,
        why,
        hit,
        how,
        ..
    } in inputs
    {
        let f = fp.f3d.as_mut().expect("named");
        match hit {
            Some((b, e)) => {
                f.found = Some(format!("{}{how}", found(b, e)));
                hits.push((fp, b));
            }
            None => {
                f.found = Some(why);
                still.push((fp, twin, set));
            }
        }
    }
    still
}

/// The edge inputs of one edge set of a fillet or chamfer that the names fit
/// alike: several edges of the state fit the names of each, the same edges
/// for every one of them, and the inputs are as many as the edges (the
/// edges of a ring between the same two faces, whose recipes differ in the
/// faces at the ends only: [`locate`] cannot tell them apart), so the set
/// is those edges, and each input takes one. Edges other inputs of the set
/// found take are left out of the others' candidates first, so that the rest
/// may be as many as what is left (mitcad#186: on the API reference dumps
/// the edges agree).
fn resolve_alike(state: &NamedState, inputs: &mut [Input], view: (usize, usize)) {
    use std::collections::{BTreeMap, HashSet};
    // The edges taken, by edge set.
    let mut taken: HashSet<(usize, usize)> = inputs
        .iter()
        .filter(|i| i.hit == Some(view))
        .filter_map(|i| Some((i.set?, i.edge.into_iter().chain(i.pieces.iter().copied()))))
        .flat_map(|(set, edges)| edges.map(move |e| (set, e)))
        .collect();
    // The inputs still open, with the edges that fit their names.
    let mut open: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    for (k, input) in inputs.iter().enumerate() {
        let Some(set) = input.set else { continue };
        if input.hit.is_some()
            || matches!(
                input.fp.object_type.as_deref(),
                Some("BRepFace" | "BRepVertex")
            )
        {
            continue;
        }
        if let Ok(fits) = state.edges_fitting_ordered(&input.entities, None)
            && fits.len() > 1
        {
            open.push((k, set, fits));
        }
    }
    if open.is_empty() {
        return;
    }
    loop {
        let mut groups: BTreeMap<(usize, Vec<usize>), Vec<usize>> = BTreeMap::new();
        for (k, set, fits) in &open {
            let mut left: Vec<usize> = fits
                .iter()
                .copied()
                .filter(|&e| !taken.contains(&(*set, e)))
                .collect();
            left.sort_unstable();
            groups.entry((*set, left)).or_default().push(*k);
        }
        let mut progress = false;
        for ((set, edges), members) in groups {
            if edges.is_empty() || members.len() != edges.len() {
                continue;
            }
            for (&k, &edge) in members.iter().zip(&edges) {
                let Ok(g) = state.edge(edge) else { continue };
                let input = &mut inputs[k];
                edge_geometry(input.fp, &g, closed_loop(state, edge, &g));
                let curves = stored_curves(input.fp);
                note_curve_fit(input.fp, &curves, &g);
                input.hit = Some(view);
                input.edge = Some(edge);
                input.how = " (one of the edges the inputs of the set name alike)";
                taken.insert((set, edge));
                progress = true;
            }
            open.retain(|(k, _, _)| inputs[*k].hit.is_none());
        }
        if !progress || open.is_empty() {
            break;
        }
    }
}

/// Notes why the inputs left were not found (the first reason each
/// keeps).
fn note_left(left: &mut Left, why: &str) {
    for (fp, _, _) in left.iter_mut() {
        if let Some(f) = fp.f3d.as_mut()
            && f.found.is_none()
        {
            f.found = Some(why.to_owned());
        }
    }
}

/// JSON pointers to the edge references with names and no geometry yet in
/// a value.
fn named_edges(v: &Value, at: &str, out: &mut Vec<String>) {
    named_refs(v, at, "edge", out);
}

/// JSON pointers to the references of a kind (`edge`, `face`) with names
/// and no geometry yet in a value.
fn named_refs(v: &Value, at: &str, kind: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            let named = m.get("kind").and_then(Value::as_str) == Some(kind)
                && m.contains_key("_f3d")
                && !m.contains_key("mid_point")
                && !m.contains_key("point_on_face");
            if named {
                out.push(at.to_owned());
                return;
            }
            for (k, x) in m {
                let k = k.replace('~', "~0").replace('/', "~1");
                named_refs(x, &format!("{at}/{k}"), kind, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                named_refs(x, &format!("{at}/{i}"), kind, out);
            }
        }
        _ => {}
    }
}

/// The edges of sweeps' and pipes' paths and guide rails and of lofts'
/// sections, centre lines and rails (mitcad#34), and of patterns' axes and
/// directions (mitcad#67), found as fillet edges are.
fn resolve_path_edges(item: &mut TimelineItem, at: &At, out: &mut Resolved) {
    let object_type = item.object_type().map(str::to_owned);
    if !matches!(
        object_type.as_deref(),
        Some(
            "SweepFeature"
                | "PipeFeature"
                | "LoftFeature"
                | "CircularPatternFeature"
                | "RectangularPatternFeature"
                | "PathPatternFeature"
                | "MirrorFeature"
                | "SplitBodyFeature"
                | "DeleteFaceFeature"
                // A flange's edge (mitcad#211).
                | "FlangeFeature"
                // An Unfold's stationary face and its bends' faces
                // (mitcad#2117).
                | "UnfoldFeature"
        )
    ) {
        return;
    }
    let Some(detail) = item.detail.as_ref() else {
        return;
    };
    let mut v = serde_json::to_value(detail).expect("serializes");
    let mut pointers = Vec::new();
    named_edges(&v, "", &mut pointers);
    // Faces of patterns, mirrors and splits: objects, axes, planes and
    // tools (mitcad#67).
    if !matches!(
        object_type.as_deref(),
        Some("SweepFeature" | "PipeFeature" | "LoftFeature")
    ) {
        named_refs(&v, "", "face", &mut pointers);
    }
    // A sweep's guide surfaces (mitcad#161).
    if object_type.as_deref() == Some("SweepFeature")
        && let Some(faces) = v.get("guideSurfaces")
    {
        named_refs(faces, "/guideSurfaces", "face", &mut pointers);
    }
    if pointers.is_empty() {
        return;
    }
    let mut fps: Vec<Fingerprint> = pointers
        .iter()
        .map(|p| {
            let map = v.pointer(p).and_then(Value::as_object).cloned();
            Fingerprint::from_map(map.unwrap_or_default())
        })
        .collect();
    let result = result_of(item, at);
    find_named(at, result, fps.iter_mut().collect(), None, true, false, out);
    for (p, fp) in pointers.iter().zip(&fps) {
        if let Some(slot) = v.pointer_mut(p) {
            *slot = serde_json::to_value(fp).expect("serializes");
        }
    }
    if let Value::Object(map) = v {
        item.detail = Some(Detail::typed(object_type.as_deref(), map));
    }
}

/// How many states before an item's own the names of its inputs are
/// looked for when the state just before it lacks them.
const EARLIER: usize = 24;

/// Calls `f` on every body reference with names and no points yet in a
/// JSON value (a body named only by the item that made it, whose recipe
/// does not decode, has no names: mitcad#96).
fn named_bodies(v: &mut Value, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    match v {
        Value::Object(m) => {
            let named = m.get("kind").and_then(Value::as_str) == Some("body")
                && m.get("_f3d")
                    .is_some_and(|x| x.get("edge_points").is_none() && x.get("entities").is_some());
            if named {
                f(m);
            } else {
                for x in m.values_mut() {
                    named_bodies(x, f);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                named_bodies(x, f);
            }
        }
        _ => {}
    }
}

/// The bodies an item's detail names (moved, split, patterned, mirrored
/// bodies), found in the state just before the item: some of their edges'
/// middle points go into `_f3d.edge_points`.
fn resolve_bodies(item: &mut TimelineItem, at: &At, result: Option<i32>, out: &mut Resolved) {
    let Some(detail) = item.detail.as_ref() else {
        return;
    };
    let mut v = serde_json::to_value(detail).expect("serializes");
    let mut count = 0;
    named_bodies(&mut v, &mut |_| count += 1);
    if count == 0 {
        return;
    }
    let blobs = at.blobs.get(at.doc);
    let named: Vec<(&Blob, Arc<NamedState>)> = starts(at, blobs, result)
        .into_iter()
        .filter(|&(b, k)| k <= blobs[b].history.states.len())
        .map(|(b, k)| (&blobs[b], at.states.get(b, k)))
        .collect();
    let none = no_start(at, result);
    let label = start_label(at, result);
    named_bodies(&mut v, &mut |m| {
        let mut fp = Fingerprint::from_map(std::mem::take(m));
        let f = fp.f3d.get_or_insert_with(Default::default);
        let entities = f.entities.clone().unwrap_or_default();
        let mut why = if named.is_empty() {
            none.clone()
        } else {
            String::new()
        };
        let mut hit = None;
        for (b, state) in &named {
            match state.find_body(&entities) {
                Ok(i) => {
                    let points = state.body_points(i, 8);
                    if !points.is_empty() {
                        hit = Some((b.entry.as_str(), points));
                        break;
                    }
                    why = "no edge of the body has a middle point".to_owned();
                }
                Err(e) => why = e,
            }
        }
        match hit {
            Some((entry, points)) => {
                f.found = Some(format!("{entry} before {label}"));
                f.edge_points = Some(points.iter().map(|p| p.map(|x| x / 10.0)).collect());
                out.found += 1;
            }
            None => {
                // The tool a combine cut with whose making items the
                // design no longer has: the file keeps it in a `.smb`
                // blob under the recipe's names (mitcad#4069).
                if why == NOT_IN_STATE {
                    f.stored_copy = stored_copy(at.blobs.plain(at.doc), &entities);
                }
                f.found = Some(why);
                out.not_found += 1;
            }
        }
        if let Value::Object(map) = serde_json::to_value(&fp).expect("serializes") {
            *m = map;
        }
    });
    if let Value::Object(map) = v {
        let object_type = item.object_type().map(str::to_owned);
        item.detail = Some(Detail::typed(object_type.as_deref(), map));
    }
}

// Entities of other documents (mitcad#196).

/// A document the design refers to, opened: the GUID its inputs name their
/// entities with (lower case; several documents can share one), the
/// design's key for it and its file.
pub struct ExternalFile<'a> {
    pub guid: String,
    pub key: String,
    pub file: &'a F3dFile,
}

/// Where the design's own occurrences of other documents' components are:
/// each one's document key and its placement (cm).
fn external_placements(dump: &Dump) -> Vec<(Mat4, String)> {
    dump.occurrences
        .iter()
        .flatten()
        .filter(|o| o.is_referenced_component == Some(true))
        .filter_map(|o| Some((o.transform?, o.f3d.as_ref()?.external_key.clone()?)))
        .collect()
}

/// Whether two placements (cm) are the same within the files' rounding.
fn same_placement(a: &Mat4, b: &Mat4) -> bool {
    (0..3).all(|r| {
        (0..3).all(|c| (a[r][c] - b[r][c]).abs() <= 1e-5) && (a[r][3] - b[r][3]).abs() <= 5e-4
    })
}

/// The document an entity is in, among those with its GUID: where several
/// documents share one (copies of one document keep its GUID), the one whose
/// occurrence is at the placement the entity's slot carries (`_f3d.context`);
/// else the first.
fn pick_document<'a, 'b>(
    candidates: &'b [&'b ExternalFile<'a>],
    context: Option<&Mat4>,
    placements: &[(Mat4, String)],
) -> Option<&'b ExternalFile<'a>> {
    let keys: Vec<&str> = candidates.iter().map(|c| c.key.as_str()).collect();
    pick_by_placement(&keys, context, placements).and_then(|i| candidates.get(i).copied())
}

/// The index of the key whose occurrence is at `context` (the first key
/// without a placement that tells).
fn pick_by_placement(
    keys: &[&str],
    context: Option<&Mat4>,
    placements: &[(Mat4, String)],
) -> Option<usize> {
    if let (Some(context), [_, _, ..]) = (context, keys) {
        let key = placements
            .iter()
            .find(|(placed, _)| same_placement(placed, context))
            .map(|(_, key)| key);
        if let Some(found) = key.and_then(|k| keys.iter().position(|c| c == k)) {
            return Some(found);
        }
    }
    (!keys.is_empty()).then_some(0)
}

/// The entities of other documents the design's items name (`_f3d.
/// document`, [`super::recipe::owner_guid`]), found in those documents' own
/// histories: their names are those of the other document's operations, so
/// they are looked for in the last state of its history blobs (the version
/// the design refers to), by the GUID of the document (`documents`, the
/// files of the design's `_f3d.external_documents`). The geometry goes into
/// their fingerprints as for the design's own entities (cm, in the other
/// document's coordinates: the components that stand for it have them);
/// `_f3d.found` says where, or why not. Documents that share a GUID (copies
/// of one document) are told apart by the placement the entity's slot
/// carries (`_f3d.context`): the document whose occurrence is there.
pub fn resolve_external(dump: &mut Dump, documents: &[ExternalFile<'_>]) -> Resolved {
    let mut out = Resolved::default();
    if documents.is_empty() {
        return out;
    }
    let placements = external_placements(dump);
    let Some(items) = dump.timeline.as_mut().and_then(|t| t.items.as_mut()) else {
        return out;
    };
    let mut by_guid: HashMap<&str, Vec<&ExternalFile<'_>>> = HashMap::new();
    for d in documents {
        by_guid.entry(d.guid.as_str()).or_default().push(d);
    }
    let blobs: HashMap<&str, Blobs> = documents
        .iter()
        .map(|d| (d.key.as_str(), Blobs::default()))
        .collect();
    // Each document's states, named once for all the references into it
    // (within one design's room for all the documents together).
    let states: HashMap<&str, States<'_>> = documents
        .iter()
        .filter_map(|d| {
            let states = States {
                budget: KEPT_STATES / documents.len(),
                ..States::new(blobs.get(d.key.as_str())?, d.file)
            };
            Some((d.key.as_str(), states))
        })
        .collect();
    for item in items.iter_mut() {
        let Some(detail) = item.detail.as_ref() else {
            continue;
        };
        let mut v = serde_json::to_value(detail).expect("serializes");
        let mut changed = false;
        external_entities(&mut v, &by_guid, &mut |guid, m| {
            let context = m
                .get("_f3d")
                .and_then(|x| x.get("context"))
                .and_then(|c| serde_json::from_value::<Mat4>(c.clone()).ok());
            let Some(doc) = by_guid
                .get(guid)
                .and_then(|c| pick_document(c, context.as_ref(), &placements))
            else {
                return;
            };
            let Some(states) = states.get(doc.key.as_str()) else {
                return;
            };
            if find_external(m, states, &mut out) {
                changed = true;
            }
        });
        if changed && let Value::Object(map) = v {
            let object_type = item.object_type().map(str::to_owned);
            item.detail = Some(Detail::typed(object_type.as_deref(), map));
        }
    }
    out
}

/// The references of a value that name an entity of one of `documents` and
/// are not found yet.
fn external_entities(
    v: &mut Value,
    documents: &HashMap<&str, Vec<&ExternalFile<'_>>>,
    f: &mut dyn FnMut(&str, &mut Map<String, Value>),
) {
    match v {
        Value::Object(m) => {
            let named = m.get("_f3d").and_then(|x| {
                let guid = x.get("document")?.as_str()?;
                (documents.contains_key(guid) && x.get("entities").is_some())
                    .then(|| guid.to_owned())
            });
            match named {
                Some(guid) => f(&guid, m),
                None => {
                    for x in m.values_mut() {
                        external_entities(x, documents, f);
                    }
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                external_entities(x, documents, f);
            }
        }
        _ => {}
    }
}

/// Finds one entity in the last state of the document's history blobs that
/// has it (`states`, the document's) and writes what is found into the
/// reference; whether it was found.
fn find_external(m: &mut Map<String, Value>, states: &States<'_>, out: &mut Resolved) -> bool {
    let blobs = states.blobs();
    let is_body = m.get("kind").and_then(Value::as_str) == Some("body");
    let mut reference = if is_body {
        Reference::Body(Box::new(Fingerprint::from_map(std::mem::take(m))))
    } else {
        Reference::from_map(std::mem::take(m))
    };
    let (Reference::Edge(fp) | Reference::Face(fp) | Reference::Vertex(fp) | Reference::Body(fp)) =
        &mut reference
    else {
        if let Ok(Value::Object(map)) = serde_json::to_value(&reference) {
            *m = map;
        }
        return false;
    };
    // What the design's own history gave for the names (they are the other
    // document's operations' numbers: a match there is a coincidence).
    fp.geometry = None;
    fp.point = None;
    fp.point_on_face = None;
    fp.normal_at_point = None;
    fp.start_point = None;
    fp.end_point = None;
    fp.mid_point = None;
    fp.length = None;
    if let Some(f) = fp.f3d.as_mut() {
        f.edge_points = None;
        f.direction = None;
        f.loop_points = None;
        f.found = None;
        f.component = None;
        f.face_points = None;
        f.seam = None;
        f.curve_fit = None;
    }
    let entities = fp
        .f3d
        .as_ref()
        .and_then(|f| f.entities.clone())
        .unwrap_or_default();
    let mut why = String::new();
    let mut hit = None;
    'blobs: for (b, blob) in blobs.iter().enumerate() {
        // The last state first (`view(0)`), then earlier ones: the entity may
        // be one the document's later operations consumed.
        for back in 0..=blob.history.states.len() {
            let state = states.get(b, back);
            let back_note = if back == 0 {
                String::new()
            } else {
                format!(", {back} states before the last")
            };
            if is_body {
                match state.find_body(&entities) {
                    Ok(i) => {
                        // The body as the document's last state has it: the
                        // same entity (the later operations changed its
                        // names, not which body it is).
                        let record = state.bodies[i].record;
                        let last = states.get(b, 0);
                        let points = match last.bodies.iter().position(|b| b.record == record) {
                            Some(j) => last.body_points(j, 8),
                            None => state.body_points(i, 8),
                        };
                        if points.is_empty() {
                            why = "no edge of the body has a middle point".to_owned();
                            continue;
                        }
                        if let Some(f) = fp.f3d.as_mut() {
                            f.edge_points =
                                Some(points.iter().map(|p| p.map(|x| x / 10.0)).collect());
                            f.stored = Some(format!("{}#{record}", blob.entry));
                        }
                        hit = Some((blob.entry.as_str(), back_note));
                        break 'blobs;
                    }
                    Err(e) if why.is_empty() => why = e,
                    Err(_) => {}
                }
                continue;
            }
            match locate(&state, fp, &entities, (0, 1), false, false)
                .or_else(|_| locate(&state, fp, &entities, (0, 1), true, false))
            {
                Ok((how, _)) => {
                    // A face as the last state has it, when it is still
                    // there (the same entity, its geometry changed).
                    if back > 0
                        && fp.object_type.as_deref() == Some("BRepFace")
                        && let Ok(i) = state
                            .find_face(&entities)
                            .or_else(|_| state.find_face_surface(&entities))
                    {
                        let entity = state.faces[i].entity;
                        let last = states.get(b, 0);
                        if let Some(j) = last.faces.iter().position(|f| f.entity == entity) {
                            let mut later = fp.clone();
                            if fill_face(&last, j, &mut later).is_ok() {
                                *fp = later;
                            }
                        }
                    }
                    hit = Some((blob.entry.as_str(), format!("{how}{back_note}")));
                    break 'blobs;
                }
                Err(e) if why.is_empty() => why = e,
                Err(_) => {}
            }
        }
    }
    // A document without history (its bodies stored only): the entity in
    // the stored bodies, where they name it.
    let mut stored_note = None;
    if hit.is_none() && blobs.is_empty() && !is_body {
        match find_in_stored(states.doc, fp, &entities) {
            Ok(entry) => {
                stored_note = Some(format!("{entry} (another document's stored bodies)"));
            }
            Err(e) => why = e,
        }
    }
    let found = hit.is_some() || stored_note.is_some();
    // Candidates kept for the occurrence the reference is in (mitcad#4212)
    // go into the reference too.
    let candidates = fp
        .f3d
        .as_ref()
        .is_some_and(|f| f.candidates.as_ref().is_some_and(|c| !c.is_empty()));
    if let Some(f) = fp.f3d.as_mut() {
        f.found = Some(match (hit, stored_note) {
            (Some((entry, how)), _) => format!("{entry} (another document's last state){how}"),
            (None, Some(note)) => note,
            (None, None) if blobs.is_empty() && why.is_empty() => {
                "the other document has no history".to_owned()
            }
            (None, None) => why,
        });
    }
    if found {
        out.found += 1;
    } else {
        out.not_found += 1;
    }
    if let Ok(Value::Object(map)) = serde_json::to_value(&reference) {
        *m = map;
    }
    found || candidates
}
/// Finds a face, edge or vertex of a document without history in its stored
/// bodies (`.smb` blobs) by its names and writes its geometry into the
/// fingerprint; the blob's entry name.
fn find_in_stored(
    doc: &F3dFile,
    fp: &mut Fingerprint,
    entities: &[Vec<EntityName>],
) -> Result<String, String> {
    let is_face = fp.object_type.as_deref() == Some("BRepFace");
    // (entry, the entity's geometry, for a face how many of the faces the
    // recipe lists around it are next to it there).
    let mut hits: Vec<(String, Fingerprint, usize)> = Vec::new();
    let mut why = String::new();
    for b in doc.body_blobs().into_iter().filter(|b| !b.history) {
        let Ok(data) = doc.read_large(&b.entry) else {
            continue;
        };
        let Ok(file) = AsmFile::parse(&data) else {
            continue;
        };
        let state = NamedState::new(&file, None);
        let mut found = fp.clone();
        match locate(&state, &mut found, entities, (0, 1), false, false) {
            Ok(_) => {
                let entry = b.entry.rsplit('/').next().unwrap_or(&b.entry).to_owned();
                let around = if is_face {
                    state
                        .find_face(entities)
                        .map(|i| state.faces_around(i, entities))
                        .unwrap_or(0)
                } else {
                    0
                };
                hits.push((entry, found, around));
            }
            Err(e) if why.is_empty() => why = e,
            Err(_) => {}
        }
    }
    // The stored bodies of one document name their entities each from its
    // own start (the operation that imported it): the same names fit faces
    // of several bodies. A face is the one with the most of the faces its
    // recipe lists around it.
    let most = hits.iter().map(|h| h.2).max().unwrap_or(0);
    hits.retain(|h| h.2 == most);
    match hits.len() {
        0 if why.is_empty() => Err("the other document has no history or stored body".to_owned()),
        0 => Err(why),
        1 => {
            let (entry, found, _) = hits.pop().expect("one");
            *fp = found;
            Ok(entry)
        }
        n => {
            // Where the reference says which occurrence the entity is in
            // (`_f3d.context`), the geometry each body gives it is kept
            // (mitcad#4212: a switch's top face in a board document, whose
            // names fit faces of three of its parts): the import takes the
            // one that lies on the bodies of that occurrence's component.
            let placed = fp.f3d.as_ref().is_some_and(|f| f.context.is_some());
            if placed && let Some(f) = fp.f3d.as_mut() {
                f.candidates = Some(
                    hits.into_iter()
                        .map(|(_, mut found, _)| {
                            found.f3d = None;
                            found
                        })
                        .collect(),
                );
                return Err(format!(
                    "the other document has no history, and {n} of its stored bodies have \
                     an entity of these names: their {n} places kept for the occurrence"
                ));
            }
            Err(format!(
                "the other document has no history, and {n} of its stored bodies have \
                 an entity of these names"
            ))
        }
    }
}

// Where the file's circles start.

/// A whole circle of a sketch, looked for among the stored bodies' closed
/// edges (mm, in the sketch's component space).
struct SeamCircle {
    curve: usize,
    center: [f64; 3],
    radius: f64,
}

/// A sketch's circles and its frame.
struct SeamSketch {
    circles: Vec<SeamCircle>,
    x: [f64; 3],
    y: [f64; 3],
}

/// Where each whole sketch circle starts in the file: the start vertex of
/// the closed edge the first extrusion that uses the circle made in the
/// stored bodies, as an angle about the sketch normal from the sketch x
/// axis (`_f3d_seam`). The file's sketch circle record always has the x
/// axis as its reference direction; the stored edge's start is elsewhere
/// (the file puts it at the x axis, the opposite side or at another angle,
/// by how the circle was drawn), and the replay needs it to make its
/// cylinders' seams, vertices and edges where the file has them.
fn circle_seams<'a>(
    items: &mut [TimelineItem],
    states: &'a States<'a>,
    timeline: &'a Timeline,
    threads: usize,
) {
    let (blobs, doc) = (states.blobs, states.doc);
    let sketches = seam_sketches(items);
    if sketches.is_empty() {
        return;
    }
    let jobs = seam_jobs(items, &sketches, states, timeline);
    let wanted = |used: &[i64], found: &HashMap<(i64, usize), f64>| {
        used.iter()
            .flat_map(|s| sketches[s].circles.iter().map(move |c| (*s, c.curve)))
            .any(|k| !found.contains_key(&k))
    };
    // What one extrusion's states settle for the circles not found yet:
    // the closed edges on each circle's axis and in its plane (the distance
    // along the axis from the sketch's plane and the angle), the one in the
    // sketch's plane, else the circles at the other end if they agree.
    let settle = |(position, result, used): &(usize, i32, Vec<i64>),
                  found: &HashMap<(i64, usize), f64>|
     -> Vec<((i64, usize), f64)> {
        mitcad_reading::step();
        let item = &items[*position];
        let at = At {
            blobs,
            states,
            doc,
            timeline,
            position: *position,
            suppressed: no_result_state(item),
        };
        let blobs = blobs.get(doc);
        let mut cands: HashMap<(i64, usize), Vec<(f64, f64)>> = HashMap::new();
        for (b, k) in starts(&at, blobs, Some(*result)) {
            if k == 0 || k > blobs[b].history.states.len() {
                continue;
            }
            // The bodies the extrusion made.
            let closed = states.closed_circles(b, k - 1);
            for s in used {
                for (curve, along, angle) in seam_candidates(&closed, &sketches[s]) {
                    if !found.contains_key(&(*s, curve)) {
                        cands.entry((*s, curve)).or_default().push((along, angle));
                    }
                }
            }
        }
        let mut settled = Vec::new();
        for (key, list) in cands {
            let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
            if let Some(&(_, angle)) = list.iter().find(|(t, _)| *t < 0.01) {
                settled.push((key, angle));
            } else if list.iter().all(|&(_, a)| same(a, list[0].1)) {
                settled.push((key, list[0].1));
            }
        }
        settled
    };
    // In the timeline's order, a circle taking what the first extrusion
    // that settles it gives. With threads, `threads` extrusions at a time
    // (mitcad#119: naming each extrusion's states one after another took
    // seconds of a large design's reading): one may then also work out a
    // circle an earlier one of its group settles, which is not taken.
    let mut found: HashMap<(i64, usize), f64> = HashMap::new();
    for group in jobs.chunks(threads.max(1)) {
        let group: Vec<&(usize, i32, Vec<i64>)> =
            group.iter().filter(|j| wanted(&j.2, &found)).collect();
        let settled: Vec<Vec<((i64, usize), f64)>> = if group.len() > 1 {
            let reading = mitcad_reading::current();
            std::thread::scope(|scope| {
                let found = &found;
                let running: Vec<_> = group
                    .iter()
                    .map(|job| {
                        let reading = reading.clone();
                        std::thread::Builder::new()
                            .name("mitcad-import-inputs".to_owned())
                            .stack_size(64 << 20)
                            .spawn_scoped(scope, move || {
                                let _reading = mitcad_reading::enter(reading);
                                settle(job, found)
                            })
                    })
                    .collect();
                running
                    .into_iter()
                    .zip(&group)
                    .map(|(thread, job)| match thread {
                        Ok(t) => t
                            .join()
                            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                        // (Not started: here.)
                        Err(_) => settle(job, found),
                    })
                    .collect()
            })
        } else {
            group.iter().map(|job| settle(job, &found)).collect()
        };
        for (key, angle) in settled.into_iter().flatten() {
            found.entry(key).or_insert(angle);
        }
    }
    for item in items.iter_mut() {
        let index = item.index.unwrap_or(-1);
        if let Some(Detail::Sketch(sk)) = &mut item.detail
            && let Some(curves) = sk.curves.as_mut()
        {
            for (i, c) in curves.iter_mut().enumerate() {
                if let Some(&angle) = found.get(&(index, i)) {
                    c.f3d_seam = Some(angle);
                }
            }
        }
    }
}

/// The states [`circle_seams`] looks in (each extrusion's of a sketch's
/// whole circles: the state after it), so that their closed circles are
/// taken while the items' inputs name them ([`States::closed_circles`]).
fn seam_states<'a>(
    items: &[TimelineItem],
    states: &'a States<'a>,
    timeline: &'a Timeline,
) -> std::collections::HashSet<(usize, usize)> {
    let mut out = std::collections::HashSet::new();
    let sketches = seam_sketches(items);
    if sketches.is_empty() {
        return out;
    }
    let blobs = states.blobs();
    for (position, result, _) in seam_jobs(items, &sketches, states, timeline) {
        let at = At {
            blobs: states.blobs,
            states,
            doc: states.doc,
            timeline,
            position,
            suppressed: no_result_state(&items[position]),
        };
        for (b, k) in starts(&at, blobs, Some(result)) {
            if k > 0 && k <= blobs[b].history.states.len() {
                out.insert((b, k - 1));
            }
        }
    }
    out
}

/// The sketches with whole circles, by their timeline index.
fn seam_sketches(items: &[TimelineItem]) -> HashMap<i64, SeamSketch> {
    let cm = |p: [f64; 3]| p.map(|v| v * 10.0);
    let mut sketches: HashMap<i64, SeamSketch> = HashMap::new();
    for item in items.iter() {
        let Some(Detail::Sketch(sk)) = &item.detail else {
            continue;
        };
        let (Some(frame), Some(curves)) = (sk.model_frame.as_ref(), sk.curves.as_ref()) else {
            continue;
        };
        let (Some(origin), Some(x), Some(y)) = (frame.origin, frame.x_axis, frame.y_axis) else {
            continue;
        };
        let circles: Vec<SeamCircle> = curves
            .iter()
            .enumerate()
            .filter(|(_, c)| c.curve_type.as_deref() == Some("SketchCircle"))
            .filter_map(|(i, c)| {
                let g = c.geometry.as_ref()?;
                let (centre, radius) = (g.center?, g.radius?);
                let at = [
                    origin[0] + centre[0] * x[0] + centre[1] * y[0],
                    origin[1] + centre[0] * x[1] + centre[1] * y[1],
                    origin[2] + centre[0] * x[2] + centre[1] * y[2],
                ];
                Some(SeamCircle {
                    curve: i,
                    center: cm(at),
                    radius: radius * 10.0,
                })
            })
            .collect();
        if !circles.is_empty() {
            sketches.insert(item.index.unwrap_or(-1), SeamSketch { circles, x, y });
        }
    }
    sketches
}

/// The extrusions of the sketches' profiles: (position, result, the
/// sketches).
fn seam_jobs<'a>(
    items: &[TimelineItem],
    sketches: &HashMap<i64, SeamSketch>,
    states: &'a States<'a>,
    timeline: &'a Timeline,
) -> Vec<(usize, i32, Vec<i64>)> {
    let (blobs, doc) = (states.blobs, states.doc);
    let mut jobs: Vec<(usize, i32, Vec<i64>)> = Vec::new();
    for (position, item) in items.iter().enumerate() {
        let Some(Detail::Extrude(d)) = &item.detail else {
            continue;
        };
        let at = At {
            blobs,
            states,
            doc,
            timeline,
            position,
            suppressed: no_result_state(item),
        };
        let Some(result) = result_of(item, &at).filter(|&r| r > 0) else {
            continue;
        };
        // The sketches the extrusion's profiles lie in.
        let mut used: Vec<i64> = Vec::new();
        for r in d.profile.iter().flatten() {
            if let Reference::Profile(p) = r
                && let Some(Some(s)) = p.sketch_timeline_index
                && sketches.contains_key(&s)
                && !used.contains(&s)
            {
                used.push(s);
            }
        }
        if !used.is_empty() {
            jobs.push((position, result, used));
        }
    }
    jobs
}

/// A closed edge that is a whole circle (mm): its start, its centre, its
/// radius and its direction at the middle.
struct ClosedCircle {
    start: [f64; 3],
    centre: [f64; 3],
    radius: f64,
    direction: [f64; 3],
}

/// The whole circles among a state's edges: those that start and end at
/// one vertex with the length of a circle.
fn closed_circles(state: &NamedState) -> Vec<ClosedCircle> {
    let mut out = Vec::new();
    for (i, e) in state.edges.iter().enumerate() {
        if e.vertices[0].is_none() || e.vertices[0] != e.vertices[1] {
            continue;
        }
        let Ok(g) = state.edge(i) else {
            continue;
        };
        // The middle is half way along the parameter: opposite the start.
        let radius = mitcad_asm::brep::dist(g.start, g.mid) / 2.0;
        if radius <= 0.0
            || mitcad_asm::brep::dist(g.start, g.end) > 1e-6
            || (g.length - std::f64::consts::TAU * radius).abs() > 1e-3 * radius
        {
            continue;
        }
        out.push(ClosedCircle {
            start: g.start,
            centre: mitcad_asm::brep::scale(mitcad_asm::brep::add(g.start, g.mid), 0.5),
            radius,
            direction: g.direction,
        });
    }
    out
}

/// The circles of a sketch (by their curve index) that whole circles of
/// a state lie on the axis of and in a plane across the sketch's normal
/// with: the distance of each along the axis from the sketch's plane and
/// its start as an angle ([`seam_angle`]).
fn seam_candidates(closed: &[ClosedCircle], sk: &SeamSketch) -> Vec<(usize, f64, f64)> {
    let normal = mitcad_asm::brep::normalize(mitcad_asm::brep::cross(sk.x, sk.y));
    let mut out = Vec::new();
    for g in closed {
        let d = mitcad_asm::brep::sub(g.start, g.centre);
        // In a plane across the sketch's normal.
        if mitcad_asm::brep::dot(d, normal).abs() > 0.01
            || mitcad_asm::brep::dot(g.direction, normal).abs() > 1e-3
        {
            continue;
        }
        for c in &sk.circles {
            if (c.radius - g.radius).abs() > 0.01 {
                continue;
            }
            // On the circle's axis (the extrusion's other end too).
            let apart = mitcad_asm::brep::sub(g.centre, c.center);
            let along = mitcad_asm::brep::dot(apart, normal);
            let off = mitcad_asm::brep::sub(apart, mitcad_asm::brep::scale(normal, along));
            if mitcad_asm::brep::norm(off) > 0.01 {
                continue;
            }
            out.push((c.curve, along.abs(), seam_angle(d, sk.x, sk.y)));
        }
    }
    out
}

/// The angle of `d` about the normal of a sketch with axes `x` and `y`,
/// counter-clockwise from `x`, in (-pi, pi]: a start on the x axis is 0
/// (not a rounding error from it), one on the opposite side pi.
fn seam_angle(d: [f64; 3], x: [f64; 3], y: [f64; 3]) -> f64 {
    let angle = mitcad_asm::brep::dot(d, y).atan2(mitcad_asm::brep::dot(d, x));
    if angle.abs() < 1e-9 {
        0.0
    } else if angle.abs() > std::f64::consts::PI - 1e-9 {
        std::f64::consts::PI
    } else {
        angle
    }
}

/// The `.smbh` blobs of a document that parse and have a history.
fn history_blobs(doc: &F3dFile) -> Vec<Blob> {
    doc.body_blobs()
        .into_iter()
        .filter(|b| b.history)
        .filter_map(|b| {
            let data = doc.read_large(&b.entry).ok()?;
            let file = AsmFile::parse(&data).ok()?;
            let history = History::parse(&file).ok().flatten()?;
            let entry = b.entry.rsplit('/').next().unwrap_or(&b.entry).to_owned();
            Some(Blob {
                entry,
                file,
                history,
            })
        })
        .collect()
}

/// The document's `.smb` blobs ([`PlainBlob`]).
fn plain_blobs(doc: &F3dFile) -> Vec<PlainBlob> {
    doc.body_blobs()
        .into_iter()
        .filter(|b| !b.history)
        .filter_map(|b| {
            let data = doc.read_large(&b.entry).ok()?;
            let file = AsmFile::parse(&data).ok()?;
            let entry = b.entry.rsplit('/').next().unwrap_or(&b.entry).to_owned();
            Some(PlainBlob { entry, file })
        })
        .collect()
}

/// The stored copy of a body that the history state before the item does
/// not hold (mitcad#4069): the one body of the `.smb` blobs that carries
/// every name the recipe gives its body as a body name (type 3, the same
/// tag and operations), as `<blob>#<record>` (the import's
/// `StoredBody::source`). None where no body or more than one does. A
/// combine whose tool's making items the design no longer has (its recipe
/// points at an object the file deleted) still cut with the tool, as the
/// file's history shows; the `.smb` keeps that tool under its names.
fn stored_copy(plain: &[PlainBlob], entities: &[Vec<EntityName>]) -> Option<String> {
    let names = entities.first().filter(|n| !n.is_empty())?;
    let mut found = None;
    for blob in plain {
        let state = NamedState::new(&blob.file, None);
        for body in &state.bodies {
            let all = names
                .iter()
                .all(|n| body.names.iter().any(|m| m.kind_type == 3 && m.is(n)));
            if all {
                if found.is_some() {
                    return None;
                }
                found = Some(format!("{}#{}", blob.entry, body.record));
            }
        }
    }
    found
}

/// Why [`NamedState::find_face`] finds no face of the names in a state.
const FACE_NOT_IN_STATE: &str = "the face is not in the history state";

/// The face inputs left that no history state holds (`found` says the face
/// is not in the state) take their stored copies ([`stored_face_copy`],
/// mitcad#4225), where the `.smb` blobs have one.
fn note_stored_faces(at: &At, left: &mut Left) {
    for (fp, _, _) in left.iter_mut() {
        if fp.object_type.as_deref() != Some("BRepFace") {
            continue;
        }
        let Some(f) = fp.f3d.as_mut() else { continue };
        if f.found.as_deref() != Some(FACE_NOT_IN_STATE) || f.stored_copy.is_some() {
            continue;
        }
        let entities = f.entities.clone().unwrap_or_default();
        f.stored_copy = stored_face_copy(at.blobs.plain(at.doc), &entities);
    }
}

/// The stored copy of a face that no state of the history holds
/// (mitcad#4225): a selection made on a face that later edits took away
/// (a profile face picked when an earlier extrusion still joined other
/// bodies, and so had other faces), which the file goes on using from its
/// cache. A `.smb` blob saves each face the design refers to as a body of
/// that one face, under the face's names; the copy is the one such body
/// whose face carries every name of the recipe's first entity (the face
/// itself), as `<blob>#<record>` (the import's `StoredBody::source`). None
/// where no body or more than one does.
fn stored_face_copy(plain: &[PlainBlob], entities: &[Vec<EntityName>]) -> Option<String> {
    let names = entities.first().filter(|n| !n.is_empty())?;
    let mut found = None;
    for blob in plain {
        let state = NamedState::new(&blob.file, None);
        match face_alone_named(&state.bodies, &state.faces, names) {
            Err(()) => return None,
            Ok(None) => {}
            Ok(Some(_)) if found.is_some() => return None,
            Ok(Some(record)) => found = Some(format!("{}#{record}", blob.entry)),
        }
    }
    found
}

/// The record of the one body of `bodies` that is a single face carrying
/// every name of `names` as a face name (not a body's); `Err` when several
/// are ([`stored_face_copy`]).
fn face_alone_named(
    bodies: &[mitcad_f3d_names::NamedBody],
    faces: &[mitcad_f3d_names::NamedFace],
    names: &[EntityName],
) -> Result<Option<usize>, ()> {
    let mut found = None;
    for face in faces {
        let all = names
            .iter()
            .all(|n| face.names.iter().any(|m| m.kind_type != 3 && m.is(n)));
        let alone = faces.iter().filter(|g| g.body == face.body).count() == 1;
        if !all || !alone {
            continue;
        }
        let Some(body) = bodies.get(face.body) else {
            continue;
        };
        if found.is_some() {
            return Err(());
        }
        found = Some(body.record);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_asm::brep;
    use mitcad_asm::testdata;

    /// The entities of a named state, to compare namings.
    fn entities(state: &NamedState) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
        (
            state.bodies.iter().map(|b| b.record).collect(),
            state.faces.iter().map(|f| f.entity).collect(),
            state.edges.iter().map(|e| e.entity).collect(),
        )
    }

    #[test]
    fn a_state_is_named_once_while_it_is_kept() {
        let blob = testdata::cube_with_history_blob();
        let zip = mitcad_zip::stored_zip(&[(
            "FusionAssetName[Active]/Breps.BlobParts/BREP.1.smbh",
            &blob,
        )]);
        let doc = F3dFile::from_bytes(zip).unwrap();
        let blobs = Blobs::default();
        let mut states = States::new(&blobs, &doc);
        let file = &states.blobs()[0];
        let alone = |k: usize| NamedState::new(&file.file, Some(file.history.view(k)));
        // Asked for twice: one naming, the same as the state named alone.
        let one = states.get(0, 1);
        assert!(Arc::ptr_eq(&one, &states.get(0, 1)));
        assert_eq!(entities(&one), entities(&alone(1)));
        assert_eq!(one.faces.len(), 6);
        // Three states back there is no body.
        assert!(states.get(0, 3).bodies.is_empty());
        assert!(Arc::ptr_eq(&one, &states.get(0, 1)));
        // Room for one state: the one used longest ago is named again,
        // the same.
        states = States {
            budget: one.size(),
            ..States::new(&blobs, &doc)
        };
        let first = states.get(0, 1);
        let other = states.get(0, 2);
        assert!(Arc::ptr_eq(&other, &states.get(0, 2)));
        let again = states.get(0, 1);
        assert!(!Arc::ptr_eq(&first, &again));
        assert_eq!(entities(&first), entities(&again));
    }

    /// A component's history at an item before the component's first
    /// feature (mitcad#4134): bodies moved into a new component by an item
    /// of the parent, which names no operation of its own, and a plane
    /// through their vertices before the component's first feature. The
    /// history at the plane is the state before that feature, not none.
    #[test]
    fn a_component_history_before_its_first_feature_is_the_state_before_it() {
        let blob = testdata::cube_with_history_blob();
        let zip = mitcad_zip::stored_zip(&[(
            "FusionAssetName[Active]/Breps.BlobParts/BREP.1.smbh",
            &blob,
        )]);
        let doc = F3dFile::from_bytes(zip).unwrap();
        let blobs = history_blobs(&doc);
        // The blob's states, newest first: operations 3, 2 and 1.
        let ids: Vec<i64> = blobs[0].history.states.iter().map(|s| s.id).collect();
        assert_eq!(ids, [3, 2, 1]);
        let (parent, component) = (Some(3), Some(7));
        let point = |owner: Option<u64>, result: Option<i64>| Point {
            result,
            owner,
            suppressed: false,
        };
        let timeline = Timeline {
            points: vec![
                // The parent's move of bodies into the component: no
                // operation named.
                point(parent, None),
                // The plane through their vertices.
                point(parent, None),
                // The component's features.
                point(component, Some(2)),
                point(component, Some(3)),
            ],
            links: OnceLock::new(),
            lineage: HashMap::new(),
        };
        assert_eq!(timeline.links(&blobs), [Some(7)]);
        // At the move and at the plane: the state before operation 2 (the
        // state after it is view(1), before it view(2)).
        assert_eq!(timeline.state_at(&blobs, 0, 0), Some(2));
        assert_eq!(timeline.state_at(&blobs, 0, 1), Some(2));
        assert_eq!(timeline.state_at(&blobs, 0, 2), Some(2));
        // After a feature of the component: the state after it, as before.
        assert_eq!(timeline.state_at(&blobs, 0, 3), Some(1));
        assert_eq!(timeline.state_at(&blobs, 0, 4), Some(0));
        // A blob whose component has no feature with an operation it holds:
        // none.
        let unowned = Timeline {
            points: vec![point(parent, None), point(component, Some(9))],
            links: OnceLock::new(),
            lineage: HashMap::new(),
        };
        assert_eq!(unowned.state_at(&blobs, 0, 0), None);
    }

    /// Two histories whose operations two components' items name
    /// (mitcad#6465): the one of operations 1 to 3 is the component's whose
    /// items name all three, and with that settled the one of operations 1
    /// and 2 is the other component's, as the import links them. Before, the
    /// first component's items naming 1 and 2 as well left it without a
    /// component, and the inputs of the other component's suppressed item
    /// had no state to be looked for in.
    #[test]
    fn a_history_is_linked_once_the_one_before_it_is_settled() {
        let (long, short) = (
            testdata::cube_with_history_blob(),
            testdata::bevelled_cube_history_blob(0.2),
        );
        let zip = mitcad_zip::stored_zip(&[
            ("FusionAssetName[Active]/Breps.BlobParts/BREP.1.smbh", &long),
            (
                "FusionAssetName[Active]/Breps.BlobParts/BREP.2.smbh",
                &short,
            ),
        ]);
        let doc = F3dFile::from_bytes(zip).unwrap();
        let blobs = Blobs::default();
        let states = States::new(&blobs, &doc);
        let ids = |b: usize| -> Vec<i64> {
            let states = &states.blobs()[b].history.states;
            states.iter().map(|s| s.id).collect()
        };
        assert_eq!((ids(0), ids(1)), (vec![3, 2, 1], vec![2, 1]));
        let point = |owner: u64, result: Option<i64>| Point {
            result,
            owner: Some(owner),
            suppressed: result.is_none(),
        };
        let timeline = Timeline {
            points: vec![
                point(10, Some(1)),
                point(10, Some(2)),
                point(10, Some(3)),
                point(20, Some(1)),
                point(20, Some(2)),
                // Suppressed: no state of its own.
                point(20, None),
            ],
            links: OnceLock::new(),
            lineage: HashMap::new(),
        };
        assert_eq!(timeline.links(states.blobs()), [Some(10), Some(20)]);
        let at = At {
            blobs: &blobs,
            states: &states,
            doc: &doc,
            timeline: &timeline,
            position: 5,
            suppressed: true,
        };
        // Its inputs are looked for in its component's history, in the
        // state after operation 2 (the last).
        assert_eq!(starts(&at, states.blobs(), None), [(1, 0)]);
    }

    fn n(tag: &str) -> EntityName {
        EntityName {
            tag: tag.to_owned(),
            kind: 0,
            ops: vec![301],
        }
    }

    /// A face of a document without history (mitcad#332): found in its
    /// stored bodies by its names, the one body that has it; where several
    /// bodies have it just as well, not found, and the note says so.
    #[test]
    fn finds_a_face_of_a_document_without_history_in_its_stored_bodies() {
        let cube = testdata::named_cube_blob();
        let entry = |i: usize| format!("FusionAssetName[Active]/Breps.BlobParts/BREP.{i}.smb");
        let face = || Fingerprint {
            object_type: Some("BRepFace".to_owned()),
            ..Fingerprint::default()
        };
        // The top face, bounded by the front face.
        let entities = vec![vec![n("2")], vec![n("3")]];
        let one =
            F3dFile::from_bytes(mitcad_zip::stored_zip(&[(entry(1).as_str(), &cube)])).unwrap();
        assert!(history_blobs(&one).is_empty());
        let mut fp = face();
        assert_eq!(
            find_in_stored(&one, &mut fp, &entities).as_deref(),
            Ok("BREP.1.smb")
        );
        let point = fp.point_on_face.unwrap();
        assert!((point[2] - 1.0).abs() < 1e-9, "{point:?}");
        assert_eq!(fp.normal_at_point, Some([0.0, 0.0, 1.0]));
        assert_eq!(
            fp.geometry.and_then(|g| g.geometry_type).as_deref(),
            Some("Plane")
        );
        // Two bodies whose faces have the same names and neighbours: either.
        let two = F3dFile::from_bytes(mitcad_zip::stored_zip(&[
            (entry(1).as_str(), &cube),
            (entry(2).as_str(), &cube),
        ]))
        .unwrap();
        let mut fp = face();
        assert_eq!(
            find_in_stored(&two, &mut fp, &entities),
            Err(
                "the other document has no history, and 2 of its stored bodies have an \
                 entity of these names"
                    .to_owned()
            )
        );
        assert!(fp.point_on_face.is_none());
        // Names no stored body has.
        let mut fp = face();
        assert!(find_in_stored(&one, &mut fp, &[vec![n("9")]]).is_err());
    }

    /// A face of a document without history whose names fit faces of
    /// several of its stored bodies (mitcad#4212: a switch's top face in a
    /// board document, the profile of a suppressed cut in the design that
    /// places the board; each part of the board numbers its faces from its
    /// own start): where the reference says which occurrence it is in, the
    /// place each body gives it is kept for the import, which takes the one
    /// on that occurrence's bodies; without it, nothing is kept.
    #[test]
    fn a_face_whose_names_fit_several_stored_bodies_keeps_their_places_for_its_occurrence() {
        use super::super::ir::FingerprintF3d;
        let cube = testdata::named_cube_blob();
        let entry = |i: usize| format!("FusionAssetName[Active]/Breps.BlobParts/BREP.{i}.smb");
        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let face = |context: Option<Mat4>| Fingerprint {
            object_type: Some("BRepFace".to_owned()),
            f3d: Some(FingerprintF3d {
                context,
                ..FingerprintF3d::default()
            }),
            ..Fingerprint::default()
        };
        // The top face, bounded by the front face, in three bodies.
        let entities = vec![vec![n("2")], vec![n("3")]];
        let three = F3dFile::from_bytes(mitcad_zip::stored_zip(&[
            (entry(1).as_str(), &cube),
            (entry(2).as_str(), &cube),
            (entry(3).as_str(), &cube),
        ]))
        .unwrap();
        let mut placed = face(Some(identity));
        assert_eq!(
            find_in_stored(&three, &mut placed, &entities),
            Err(
                "the other document has no history, and 3 of its stored bodies have an \
                 entity of these names: their 3 places kept for the occurrence"
                    .to_owned()
            )
        );
        assert!(placed.point_on_face.is_none());
        let kept = placed.f3d.and_then(|f| f.candidates).unwrap();
        assert_eq!(kept.len(), 3);
        for c in &kept {
            let point = c.point_on_face.unwrap();
            assert!((point[2] - 1.0).abs() < 1e-9, "{point:?}");
            assert_eq!(c.normal_at_point, Some([0.0, 0.0, 1.0]));
            assert!(c.f3d.is_none());
        }
        // Without the occurrence: not found, nothing kept.
        let mut free = face(None);
        assert!(find_in_stored(&three, &mut free, &entities).is_err());
        assert!(free.f3d.and_then(|f| f.candidates).is_none());
    }

    /// References into another document whose last operation moved the faces
    /// they name take the document's last state (mitcad#6465: the states
    /// were looked in from the oldest on, so each got the place the entity
    /// was made at). A face whose name only an earlier state has is that
    /// face as the last state has it.
    #[test]
    fn references_into_another_document_take_its_last_state() {
        const GUID: &str = "0a1b2c3d-0000-4000-8000-000000000001";
        let zip = mitcad_zip::stored_zip(&[(
            "FusionAssetName[Active]/Breps.BlobParts/BREP.1.smbh",
            &testdata::named_cube_with_moved_faces_blob(),
        )]);
        let file = F3dFile::from_bytes(zip).unwrap();
        let name = |tag: &str| serde_json::json!([{"tag": tag, "kind": 0, "ops": [301]}]);
        let reference = |kind: &str, object: &str, entities: Value| {
            serde_json::json!({"kind": kind, "objectType": object,
                               "_f3d": {"document": GUID, "entities": entities}})
        };
        let top = reference("face", "BRepFace", Value::Array(vec![name("2")]));
        let detail = serde_json::json!({
            "top": top,
            // The face x = 1, by the name it had before the last operation.
            "renamed": reference("face", "BRepFace", Value::Array(vec![name("9")])),
            // Between the top and the front.
            "edge": reference("edge", "BRepEdge", Value::Array(vec![name("2"), name("3")])),
            "body": reference("body", "BRepBody",
                serde_json::json!([[{"tag": "301", "kind": 7, "ops": []}]])),
        });
        let mut dump = Dump::from_json(
            &serde_json::json!({
                "schema": "mitcad-f3d-dump", "schema_version": 2,
                "source": {"mode": "f3d_stream", "file": "test.f3d"},
                "timeline": {"items": [{"index": 0, "name": "Item1",
                                        "objectType": "SplitBodyFeature", "detail": detail}]}
            })
            .to_string(),
        )
        .unwrap();
        let documents = [ExternalFile {
            guid: GUID.to_owned(),
            key: "other".to_owned(),
            file: &file,
        }];
        let out = resolve_external(&mut dump, &documents);
        let items = dump.timeline.as_ref().and_then(|t| t.items.as_ref());
        let v = serde_json::to_value(items.unwrap()[0].detail.as_ref().unwrap()).unwrap();
        assert_eq!((out.found, out.not_found), (4, 0), "{v:#}");
        let number = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let found = |key: &str| v[key]["_f3d"]["found"].as_str().unwrap_or_default();
        const LAST: &str = "BREP.1.smbh (another document's last state)";
        // The top as the last operation left it, at 1 cm (made at 0.5 cm).
        assert!((number(&v["top"]["point_on_face"][2]) - 1.0).abs() < 1e-9);
        assert_eq!(found("top"), LAST);
        // So is the edge along it.
        assert!((number(&v["edge"]["mid_point"][2]) - 1.0).abs() < 1e-9);
        assert!(found("edge").starts_with(LAST), "{v:#}");
        assert!(!found("edge").contains("before the last"), "{v:#}");
        // The body's points: those of the top's edges at 1 cm.
        let points = v["body"]["_f3d"]["edge_points"].as_array().unwrap();
        let highest = points.iter().map(|p| number(&p[2])).fold(0.0, f64::max);
        assert!((highest - 1.0).abs() < 1e-9, "{v:#}");
        assert_eq!(found("body"), LAST);
        // The face named anew: found one state before the last, and at the
        // place it has now, x = 1 cm (0.5 cm before).
        assert!((number(&v["renamed"]["point_on_face"][0]) - 1.0).abs() < 1e-9);
        assert_eq!(
            found("renamed"),
            format!("{LAST}, 1 states before the last")
        );

        // Two references to what the last state has: that state named once,
        // no other.
        let blobs = Blobs::default();
        let states = States::new(&blobs, &file);
        let mut out = Resolved::default();
        let mut named = Vec::new();
        for _ in 0..2 {
            let mut m = top.as_object().unwrap().clone();
            assert!(find_external(&mut m, &states, &mut out));
            named.push(states.get(0, 0));
        }
        assert!(Arc::ptr_eq(&named[0], &named[1]));
        assert_eq!(states.kept().states.len(), 1);
    }

    /// A vertex input whose names fit several vertices (mitcad#4134: the
    /// faces of bodies moved into another component, split where the bodies
    /// meet, keep one name each): the one on the plane the file stores for
    /// the construction plane through it. The cube's top and front faces
    /// meet at both ends of the top front edge, (0, 0, 10) and (10, 0, 10)
    /// mm.
    #[test]
    fn a_vertex_whose_names_fit_several_is_the_one_on_the_stored_plane() {
        let data = testdata::named_cube_blob();
        let file = AsmFile::parse(&data).unwrap();
        let state = NamedState::new(&file, None);
        let entities = vec![vec![n("2")], vec![n("3")]];
        assert_eq!(
            state.find_vertex(&entities),
            Err("2 vertices fit the names".to_owned())
        );
        assert_eq!(state.vertices_fitting(&entities).unwrap().len(), 2);
        // The plane x = 10 mm, the plane x = 0: one end each.
        let at = |plane| {
            let (v, body) = vertex_on_plane(&state, &entities, plane).unwrap();
            state.vertex(v, body).unwrap()
        };
        let right = at(([10.0, 5.0, 0.0], [1.0, 0.0, 0.0]));
        assert!(
            (right[0] - 10.0).abs() < 1e-9 && right[1].abs() < 1e-9,
            "{right:?}"
        );
        assert!((right[2] - 10.0).abs() < 1e-9, "{right:?}");
        let left = at(([0.0, 5.0, 3.0], [-1.0, 0.0, 0.0]));
        assert!(
            left[0].abs() < 1e-9 && (left[2] - 10.0).abs() < 1e-9,
            "{left:?}"
        );
        // The top's plane holds both: none is taken.
        assert_eq!(
            vertex_on_plane(&state, &entities, ([3.0, 3.0, 10.0], [0.0, 0.0, 1.0])),
            Err("2 of the 2 on the plane the file stores".to_owned())
        );
        // An input carrying the plane (`_on_plane`) gets that vertex's
        // place (cm); without it, none.
        let vertex = |plane: Option<[f64; 6]>| {
            let mut f3d = super::super::ir::FingerprintF3d::default();
            if let Some(p) = plane {
                f3d.other.insert(ON_PLANE.to_owned(), serde_json::json!(p));
            }
            Fingerprint {
                object_type: Some("BRepVertex".to_owned()),
                f3d: Some(f3d),
                ..Fingerprint::default()
            }
        };
        let mut fp = vertex(Some([10.0, 5.0, 0.0, 1.0, 0.0, 0.0]));
        locate(&state, &mut fp, &entities, (0, 1), false, false).unwrap();
        let p = fp.point.unwrap();
        assert!((p[0] - 1.0).abs() < 1e-9 && p[1].abs() < 1e-9 && (p[2] - 1.0).abs() < 1e-9);
        let mut fp = vertex(None);
        assert!(locate(&state, &mut fp, &entities, (0, 1), false, false).is_err());
        assert_eq!(fp.point, None);
    }

    /// The cube's edges along x at the bottom front and at the top front
    /// fit the names of "1" or "2" and "3" equally; their ends tell which
    /// (mitcad#106). Edges at the same place are one edge for a
    /// fingerprint.
    #[test]
    fn picks_the_edge_the_recipe_names() {
        let data = testdata::named_cube_blob();
        let file = AsmFile::parse(&data).unwrap();
        let state = NamedState::new(&file, None);
        // The bottom or top face, the front face, the left and right ones.
        let entities = vec![
            vec![n("1"), n("2")],
            vec![n("3")],
            vec![n("6")],
            vec![n("4")],
        ];
        let tail = |fans: [[usize; 3]; 2]| super::super::recipe::EdgeTail {
            faces: [0, 1],
            fans: fans.iter().map(|f| f.to_vec()).collect(),
        };
        let mut found = Vec::new();
        for fans in [[[0, 1, 2], [1, 0, 3]], [[1, 0, 2], [0, 1, 3]]] {
            let p = pick_edge(&state, &entities, Some(&tail(fans)), (0, 1), &[], true).unwrap();
            let (i, how) = (p.edge, p.how);
            assert_eq!(how, " (by the recipe's tail)");
            found.push(state.edge(i).unwrap().mid[2]);
        }
        // The bottom front edge and the top front edge.
        assert!(
            found[0].abs() < 1e-9 && (found[1] - 10.0).abs() < 1e-9,
            "{found:?}"
        );
        // Without the tail, two fit: one of two inputs of the item each.
        assert_eq!(
            pick_edge(&state, &entities, None, (0, 1), &[], true),
            Err("2 edges fit the names".to_owned())
        );
        assert!(pick_edge(&state, &entities, None, (1, 2), &[], true).is_ok());
        // Edges at the same place are the same for a fingerprint; others
        // are not.
        let all = state.edges_fitting(&entities).unwrap();
        assert_eq!(coincident(&state, &[all[0], all[0]]), Some(all[0]));
        assert_eq!(coincident(&state, &all), None);
        assert_eq!(coincident(&state, &[]), None);
    }

    /// Inputs of other names and other stored curves that found one edge
    /// (mitcad#306): those whose curve the edge does not lie within are
    /// left not found; one whose stored edge is longer keeps it, and inputs
    /// that store the same curve (two names of one edge) keep theirs.
    #[test]
    fn leaves_out_inputs_whose_stored_curve_another_edge_has() {
        use super::super::curve::StoredCurve;
        use super::super::ir::{EdgeSet, FilletDetail, FingerprintF3d};
        // The edge found: from (0,0,0) to (1,0,0) cm.
        let input = |id: u64, tag: &str, curve: Option<StoredCurve>| {
            Reference::Edge(Box::new(Fingerprint {
                object_type: Some("BRepEdge".to_owned()),
                mid_point: Some([0.5, 0.0, 0.0]),
                length: Some(1.0),
                start_point: Some(Some([0.0, 0.0, 0.0])),
                end_point: Some(Some([1.0, 0.0, 0.0])),
                f3d: Some(FingerprintF3d {
                    object_id: Some(id),
                    entities: Some(vec![vec![n(tag)]]),
                    curves: curve.map(|c| vec![c.to_geometry()]),
                    found: Some("state 3".to_owned()),
                    ..FingerprintF3d::default()
                }),
                ..Fingerprint::default()
            }))
        };
        let line = |x0: f64, x1: f64, y: f64| StoredCurve::Line {
            start: [x0, y, 0.0],
            vector: [x1 - x0, 0.0, 0.0],
        };
        let set = |edges: Vec<Reference>| EdgeSet {
            edges: Some(edges),
            ..EdgeSet::default()
        };
        let mut detail = Detail::Fillet(Box::new(FilletDetail {
            edge_sets: Some(vec![
                set(vec![
                    // The edge itself, a longer stored edge (mitcad#305),
                    // a piece of the edge (the edge runs beyond it) and an
                    // edge elsewhere.
                    input(1, "1", Some(line(0.0, 1.0, 0.0))),
                    input(2, "2", Some(line(-1.0, 1.0, 0.0))),
                    input(3, "3", Some(line(0.0, 0.5, 0.0))),
                ]),
                set(vec![
                    input(4, "4", Some(line(0.0, 1.0, 2.0))),
                    // Without a curve (a face's edge): not judged.
                    input(5, "5", None),
                ]),
            ]),
            ..FilletDetail::default()
        }));
        let mut out = Resolved {
            found: 5,
            not_found: 0,
        };
        drop_conflicting(&mut detail, &mut out);
        assert_eq!(
            out,
            Resolved {
                found: 3,
                not_found: 2
            }
        );
        let Detail::Fillet(f) = &detail else {
            unreachable!()
        };
        let found: Vec<(u64, bool)> = f
            .edge_sets
            .iter()
            .flatten()
            .flat_map(|s| s.edges.iter().flatten())
            .map(|r| match r {
                Reference::Edge(fp) => (
                    fp.f3d.as_ref().unwrap().object_id.unwrap(),
                    fp.mid_point.is_some(),
                ),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            found,
            vec![(1, true), (2, true), (3, false), (4, false), (5, true)]
        );
        // Two names of one stored edge: both keep it.
        let mut detail = Detail::Fillet(Box::new(FilletDetail {
            edge_sets: Some(vec![set(vec![
                input(1, "1", Some(line(0.0, 0.5, 2.0))),
                input(2, "2", Some(line(0.0, 0.5, 2.0))),
            ])]),
            ..FilletDetail::default()
        }));
        let mut out = Resolved {
            found: 2,
            not_found: 0,
        };
        drop_conflicting(&mut detail, &mut out);
        assert_eq!(out.found, 2);
    }

    /// Where the names fit two edges, the curve the input stores decides
    /// (mitcad#306): the stored edge itself, or the only piece of it; a
    /// curve that fits none of them or both leaves the choice as before.
    #[test]
    fn picks_the_edge_its_stored_curve_gives() {
        use super::super::curve::StoredCurve;
        let data = testdata::named_cube_blob();
        let file = AsmFile::parse(&data).unwrap();
        let state = NamedState::new(&file, None);
        let entities = vec![
            vec![n("1"), n("2")],
            vec![n("3")],
            vec![n("6")],
            vec![n("4")],
        ];
        let all = state.edges_fitting(&entities).unwrap();
        assert_eq!(all.len(), 2);
        for &e in &all {
            let g = state.edge(e).unwrap();
            // The whole edge, either way round.
            for (a, b) in [(g.start, g.end), (g.end, g.start)] {
                let line = StoredCurve::Line {
                    start: a,
                    vector: brep::sub(b, a),
                };
                let picked = pick_edge(
                    &state,
                    &entities,
                    None,
                    (0, 1),
                    std::slice::from_ref(&line),
                    true,
                );
                assert_eq!(
                    picked.map(|p| (p.edge, p.pieces, p.how)),
                    Ok((e, vec![], " (by its stored curve)"))
                );
            }
            // A longer edge on the same line (a later item shortened it).
            let d = brep::sub(g.end, g.start);
            let longer = StoredCurve::Line {
                start: brep::sub(g.start, d),
                vector: brep::scale(d, 3.0),
            };
            let picked = pick_edge(
                &state,
                &entities,
                None,
                (0, 1),
                std::slice::from_ref(&longer),
                true,
            );
            assert_eq!(picked.map(|p| p.edge), Ok(e));
            // Its fit is noted in the fingerprint.
            let mut fp = Fingerprint {
                f3d: Some(super::super::ir::FingerprintF3d::default()),
                ..Fingerprint::default()
            };
            note_curve_fit(&mut fp, std::slice::from_ref(&longer), &g);
            assert_eq!(
                fp.f3d.unwrap().curve_fit.as_deref(),
                Some("a piece of the stored edge")
            );
        }
        // A curve neither edge lies on: the names alone, as before.
        let elsewhere = StoredCurve::Line {
            start: [100.0, 100.0, 100.0],
            vector: [1.0, 0.0, 0.0],
        };
        let why = pick_edge(
            &state,
            &entities,
            None,
            (0, 1),
            std::slice::from_ref(&elsewhere),
            true,
        )
        .unwrap_err();
        assert!(
            why.starts_with(
                "2 edges fit the names (to the stored curves: off the stored curve by "
            ),
            "{why}"
        );
        assert_eq!(why.matches("off the stored curve").count(), 2, "{why}");
    }

    /// mitcad#1437: where the faces at its ends leave an input's names one
    /// edge, off the curve the input stores, the edge between the same two
    /// faces that is that curve's is the input's. Where the names' edge lies
    /// on the curve, or no edge does, the names decide as before.
    #[test]
    fn an_edge_its_end_faces_miss_is_found_by_its_stored_curve() {
        use super::super::curve::StoredCurve;
        let data = testdata::named_cube_blob();
        let file = AsmFile::parse(&data).unwrap();
        let state = NamedState::new(&file, None);
        let faces = vec![vec![n("1"), n("2")], vec![n("3")]];
        let between = state.edges_fitting(&faces).unwrap();
        assert!(between.len() > 1, "{between:?}");
        // A face at an end that singles one of them out.
        let (entities, named) = (1..=9)
            .map(|k| {
                let mut e = faces.clone();
                e.push(vec![n(&k.to_string())]);
                e
            })
            .find_map(|e| match state.edges_fitting(&e).ok()?[..] {
                [i] => Some((e, i)),
                _ => None,
            })
            .expect("an end face singles out one edge");
        let other = *between.iter().find(|&&i| i != named).unwrap();
        let line = |e: usize| {
            let g = state.edge(e).unwrap();
            StoredCurve::Line {
                start: g.start,
                vector: brep::sub(g.end, g.start),
            }
        };
        for twin in [(0, 1), (1, 2)] {
            let picked = pick_edge(&state, &entities, None, twin, &[line(other)], true).unwrap();
            assert_eq!(
                (picked.edge, picked.how),
                (
                    other,
                    " (by its stored curve, among the edges between its faces)"
                )
            );
        }
        let picked = pick_edge(&state, &entities, None, (0, 1), &[line(named)], true).unwrap();
        assert_eq!(picked.edge, named);
        let elsewhere = StoredCurve::Line {
            start: [100.0, 100.0, 100.0],
            vector: [1.0, 0.0, 0.0],
        };
        let picked = pick_edge(&state, &entities, None, (0, 1), &[elsewhere], true).unwrap();
        assert_eq!((picked.edge, picked.how), (named, ""));
    }

    /// An input that stores a curve per piece of the edge it saw is every
    /// edge on them (mitcad#106): the two edges its names fit, each the
    /// stored edge of one of its two curves, are both a fillet's input; the
    /// first is the input's own. A curve no edge lies on, an input of
    /// another item, or edges on one curve longer together than it leave
    /// the choice as before.
    #[test]
    fn an_input_stored_in_pieces_is_every_edge_on_them() {
        use super::super::curve::StoredCurve;
        let data = testdata::named_cube_blob();
        let file = AsmFile::parse(&data).unwrap();
        let state = NamedState::new(&file, None);
        let entities = vec![
            vec![n("1"), n("2")],
            vec![n("3")],
            vec![n("6")],
            vec![n("4")],
        ];
        let all = state.edges_fitting(&entities).unwrap();
        assert_eq!(all.len(), 2);
        let line = |e: usize| {
            let g = state.edge(e).unwrap();
            StoredCurve::Line {
                start: g.start,
                vector: brep::sub(g.end, g.start),
            }
        };
        let curves = [line(all[1]), line(all[0])];
        let picked = pick_edge(&state, &entities, None, (0, 1), &curves, true).unwrap();
        assert_eq!(picked.edge, all[0]);
        assert_eq!(picked.pieces, vec![all[1]]);
        assert_eq!(picked.how, " (one of the edges its stored curves give)");
        // Not for another item's input: two edges are each a stored edge,
        // which the curves alone cannot choose between.
        let why = pick_edge(&state, &entities, None, (0, 1), &curves, false).unwrap_err();
        assert!(
            why.contains("the stored edge (curve 2), the stored edge (curve 1)"),
            "{why}"
        );
        // A stored curve no edge lies on: not the input's pieces; the one
        // edge on a curve is the input's.
        let elsewhere = StoredCurve::Line {
            start: [100.0, 100.0, 100.0],
            vector: [1.0, 0.0, 0.0],
        };
        let curves = [line(all[1]), elsewhere];
        assert_eq!(by_stored_pieces(&state, &all, &curves), None);
        let picked = pick_edge(&state, &entities, None, (0, 1), &curves, true).unwrap();
        assert_eq!((picked.edge, picked.pieces.len()), (all[1], 0));
        // One stored edge and only one edge on it: not pieces.
        let one = line(all[0]);
        assert_eq!(
            by_stored_pieces(&state, &all, std::slice::from_ref(&one)),
            None
        );
        // Pieces of one curve (10 mm): none the whole edge, together no
        // longer than it (two copies of one edge are).
        let g = state.edge(all[0]).unwrap();
        assert!((one.length().unwrap() - g.length).abs() < 1e-9);
        let ten = StoredCurve::Line {
            start: [0.0; 3],
            vector: [10.0, 0.0, 0.0],
        };
        assert!(are_pieces(&ten, &[(1, 4.0), (1, 6.0)]));
        assert!(are_pieces(&ten, &[(1, 4.0), (1, 3.0)]));
        assert!(!are_pieces(&ten, &[(1, 6.0), (1, 6.0)]));
        assert!(!are_pieces(&ten, &[(0, 10.0), (0, 10.0)]));
        // An arc of a quarter turn of radius 2: π mm.
        let arc = StoredCurve::Arc {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            radius: 2.0,
            range: [0.0, std::f64::consts::FRAC_PI_2],
        };
        assert!((arc.length().unwrap() - std::f64::consts::PI).abs() < 1e-12);
        // A whole circle as an ellipse of equal radii 3: 6π mm, the
        // polyline within 1e-4.
        let circle = StoredCurve::Ellipse {
            center: [0.0; 3],
            major_dir: [1.0, 0.0, 0.0],
            minor_dir: [0.0, 1.0, 0.0],
            major: 3.0,
            minor: 3.0,
            range: [0.0, std::f64::consts::TAU],
        };
        let l = circle.length().unwrap();
        assert!((l - 6.0 * std::f64::consts::PI).abs() < 1e-4, "{l}");
    }

    /// The edges a fillet's input is besides its own ([`locate`] keeps them
    /// in the fingerprint) become inputs of their own after it in its set,
    /// with its `found`; one the set has already is not added again.
    #[test]
    fn the_pieces_of_an_input_become_inputs_of_their_own() {
        use super::super::ir::{EdgeSet, FilletDetail, FingerprintF3d};
        let edge = |x: f64| Fingerprint {
            object_type: Some("BRepEdge".to_owned()),
            mid_point: Some([x, 0.0, 0.0]),
            length: Some(1.0),
            f3d: Some(FingerprintF3d {
                object_id: Some(7),
                ..FingerprintF3d::default()
            }),
            ..Fingerprint::default()
        };
        let mut own = edge(0.5);
        let f = own.f3d.as_mut().unwrap();
        f.found = Some("state 3 (one of the edges its stored curves give)".to_owned());
        f.other.insert(
            PIECES.to_owned(),
            Value::Array(vec![
                serde_json::to_value(edge(2.5)).unwrap(),
                serde_json::to_value(edge(4.5)).unwrap(),
                // An edge another input of the set has: there once.
                serde_json::to_value(edge(9.0)).unwrap(),
            ]),
        );
        let mut detail = Detail::Fillet(Box::new(FilletDetail {
            edge_sets: Some(vec![EdgeSet {
                edges: Some(vec![
                    Reference::Edge(Box::new(own)),
                    Reference::Edge(Box::new(edge(9.0))),
                ]),
                ..EdgeSet::default()
            }]),
            ..FilletDetail::default()
        }));
        let mut out = Resolved {
            found: 2,
            not_found: 0,
        };
        split_pieces(&mut detail, &mut out);
        assert_eq!(out.found, 4);
        let Detail::Fillet(f) = &detail else {
            unreachable!()
        };
        let edges: Vec<(f64, Option<String>, bool)> = f.edge_sets.as_ref().unwrap()[0]
            .edges
            .iter()
            .flatten()
            .map(|r| match r {
                Reference::Edge(fp) => {
                    let f = fp.f3d.as_ref().unwrap();
                    (
                        fp.mid_point.unwrap()[0],
                        f.found.clone(),
                        f.other.contains_key(PIECES),
                    )
                }
                _ => unreachable!(),
            })
            .collect();
        let found = Some("state 3 (one of the edges its stored curves give)".to_owned());
        assert_eq!(
            edges,
            vec![
                (0.5, found.clone(), false),
                (2.5, found.clone(), false),
                (4.5, found, false),
                (9.0, None, false),
            ]
        );
    }

    fn open_input<'f>(
        fp: &'f mut Fingerprint,
        entities: Vec<Vec<EntityName>>,
        set: usize,
    ) -> Input<'f> {
        Input {
            fp,
            twin: (0, 1),
            set: Some(set),
            entities,
            why: String::new(),
            hit: None,
            edge: None,
            pieces: Vec::new(),
            how: "",
        }
    }

    /// Inputs whose names differ (in the faces at the ends, which tell
    /// nothing here) but fit the same two edges, as many as the edges, take
    /// one each; edges other inputs took are left out first; inputs of
    /// other edge sets share nothing (mitcad#186).
    #[test]
    fn inputs_that_fit_the_same_edges_take_one_each() {
        let data = testdata::named_cube_blob();
        let file = AsmFile::parse(&data).unwrap();
        let state = NamedState::new(&file, None);
        // The bottom front and the top front edge fit; an end face that
        // is no face of the state stands for any.
        let front = |end: &str| {
            vec![
                vec![n("1"), n("2")],
                vec![n("3")],
                vec![n(end)],
                vec![n(end)],
            ]
        };
        let view = (0, 0);
        let (mut a, mut b) = (Fingerprint::default(), Fingerprint::default());
        let mut inputs = [
            open_input(&mut a, front("98"), 0),
            open_input(&mut b, front("99"), 0),
        ];
        resolve_alike(&state, &mut inputs, view);
        assert!(inputs.iter().all(|i| i.hit == Some(view)));
        let (x, y) = (inputs[0].edge.unwrap(), inputs[1].edge.unwrap());
        assert_ne!(x, y);
        let heights: Vec<f64> = [x, y]
            .iter()
            .map(|&e| state.edge(e).unwrap().mid[2])
            .collect();
        assert!(heights.iter().any(|z| z.abs() < 1e-9));
        assert!(heights.iter().any(|z| (z - 10.0).abs() < 1e-9));
        assert!(a.mid_point.is_some());
        // More inputs than the edges that fit, or inputs of two sets:
        // nothing is decided.
        let (mut a, mut b, mut c) = (
            Fingerprint::default(),
            Fingerprint::default(),
            Fingerprint::default(),
        );
        let mut inputs = [
            open_input(&mut a, front("97"), 0),
            open_input(&mut b, front("98"), 0),
            open_input(&mut c, front("99"), 0),
        ];
        resolve_alike(&state, &mut inputs, view);
        assert!(inputs.iter().all(|i| i.hit.is_none()));
        let (mut a, mut b) = (Fingerprint::default(), Fingerprint::default());
        let mut inputs = [
            open_input(&mut a, front("98"), 0),
            open_input(&mut b, front("99"), 1),
        ];
        resolve_alike(&state, &mut inputs, view);
        assert!(inputs.iter().all(|i| i.hit.is_none()));
        // An input that found its edge already leaves the other no choice.
        let (mut a, mut b) = (Fingerprint::default(), Fingerprint::default());
        let all = state.edges_fitting(&front("98")).unwrap();
        let mut inputs = [
            open_input(&mut a, front("98"), 0),
            open_input(&mut b, front("99"), 0),
        ];
        inputs[0].hit = Some(view);
        inputs[0].edge = Some(all[0]);
        resolve_alike(&state, &mut inputs, view);
        assert_eq!(inputs[1].edge, Some(all[1]));
    }

    /// A circle's start is read from the closed edge round the cylinder
    /// (radius 10 mm, from z = 0 to 20), as an angle in the sketch's own
    /// axes, at either end of the extrusion.
    #[test]
    fn a_circle_starts_where_the_closed_edge_does() {
        let data = testdata::cylinder_blob();
        let file = AsmFile::parse(&data).unwrap();
        let state = NamedState::new(&file, None);
        let closed = closed_circles(&state);
        assert_eq!(closed.len(), 2, "the bottom and the top circle");
        let sketch = |x: [f64; 3], y: [f64; 3]| SeamSketch {
            circles: vec![SeamCircle {
                curve: 7,
                center: [0.0, 0.0, 0.0],
                radius: 10.0,
            }],
            x,
            y,
        };
        let angle_of = |sk: &SeamSketch| {
            let hits = seam_candidates(&closed, sk);
            assert_eq!(hits.len(), 2, "{hits:?}");
            // The one in the sketch's plane (z = 0) and the other end.
            let near = hits.iter().find(|h| h.1 < 1e-9).unwrap();
            let far = hits.iter().find(|h| (h.1 - 20.0).abs() < 1e-9).unwrap();
            assert_eq!((near.0, far.0), (7, 7));
            assert!((near.2 - far.2).abs() < 1e-9, "one seam for both ends");
            near.2
        };
        let start = state.edge(0).unwrap().start;
        // The start vertex's direction from the axis, in the world axes.
        let (sx, sy) = (start[0], start[1]);
        assert!((sx.hypot(sy) - 10.0).abs() < 1e-9);
        let expected = sy.atan2(sx);
        let a = angle_of(&sketch([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        assert!((a - expected).abs() < 1e-9 || (a.abs() - std::f64::consts::PI).abs() < 1e-9);
        // The sketch's axes turned a quarter turn: the angle follows.
        let turned = angle_of(&sketch([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]));
        let wrapped = (expected - std::f64::consts::FRAC_PI_2 + std::f64::consts::PI)
            .rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        assert!(
            (turned - wrapped).abs() < 1e-9 || (turned.abs() - std::f64::consts::PI).abs() < 1e-9
        );
        // A sketch in another plane (across x), or a circle of another
        // radius, finds none.
        assert!(seam_candidates(&closed, &sketch([0.0, 1.0, 0.0], [0.0, 0.0, 1.0])).is_empty());
        let mut other = sketch([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        other.circles[0].radius = 5.0;
        assert!(seam_candidates(&closed, &other).is_empty());
    }

    #[test]
    fn a_seam_angle_is_zero_on_the_axis_and_pi_opposite() {
        let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert_eq!(seam_angle([5.0, 1e-12, 0.0], x, y), 0.0);
        assert_eq!(seam_angle([-5.0, -1e-12, 0.0], x, y), std::f64::consts::PI);
        assert_eq!(seam_angle([-5.0, 1e-12, 0.0], x, y), std::f64::consts::PI);
        assert!((seam_angle([0.0, 5.0, 0.0], x, y) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((seam_angle([0.0, -5.0, 0.0], x, y) + std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }

    /// Documents that share a GUID are told apart by the placement the
    /// entity's slot carries: the document whose occurrence is there.
    #[test]
    fn documents_sharing_a_guid_are_told_apart_by_their_placement() {
        let at = |x: f64| -> Mat4 {
            [
                [1.0, 0.0, 0.0, x],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]
        };
        let placements = vec![(at(0.0), "aa".to_owned()), (at(10.0), "bb".to_owned())];
        let keys = ["aa", "bb"];
        // Within the files' rounding.
        let near = at(10.0 + 1e-4);
        assert_eq!(pick_by_placement(&keys, Some(&near), &placements), Some(1));
        assert_eq!(
            pick_by_placement(&keys, Some(&at(0.0)), &placements),
            Some(0)
        );
        // Nothing is there, or no placement is given: the first.
        assert_eq!(
            pick_by_placement(&keys, Some(&at(5.0)), &placements),
            Some(0)
        );
        assert_eq!(pick_by_placement(&keys, None, &placements), Some(0));
        // A document alone, or none.
        assert_eq!(
            pick_by_placement(&["bb"], Some(&at(0.0)), &placements),
            Some(0)
        );
        assert_eq!(pick_by_placement(&[], None, &placements), None);
    }

    /// The stored copy of a face no history state holds (mitcad#4225): the
    /// body of a `.smb` blob that is that one face, under every name of the
    /// recipe's face; not a face of a solid with the name, not a body's
    /// name, and none where two such bodies carry it.
    #[test]
    fn a_lost_face_is_the_one_stored_face_of_its_names() {
        use mitcad_f3d_names::{AsmName, NamedBody, NamedFace};
        let name = |kind_type: i64, tag: &str, ops: &[i64]| AsmName {
            kind_type,
            tag: tag.to_owned(),
            kind: 0,
            ops: ops.to_vec(),
        };
        let body = |record: usize| NamedBody {
            record,
            names: Vec::new(),
        };
        let face = |entity: usize, body: usize, names: Vec<AsmName>| NamedFace {
            entity,
            body,
            names,
        };
        let wanted = vec![EntityName {
            tag: "12".to_owned(),
            kind: 0,
            ops: vec![357],
        }];
        // A solid of six faces, one of them named as the recipe's face; a
        // stored face of another name; the stored face of the recipe's.
        let bodies = vec![body(14), body(465), body(475)];
        let mut faces: Vec<NamedFace> = (0..5)
            .map(|k| face(k, 0, vec![name(2, &(13 + k).to_string(), &[357])]))
            .collect();
        faces.push(face(5, 0, vec![name(2, "12", &[357])]));
        faces.push(face(6, 1, vec![name(1, "10", &[327])]));
        faces.push(face(7, 2, vec![name(2, "12", &[357])]));
        assert_eq!(face_alone_named(&bodies, &faces, &wanted), Ok(Some(475)));
        // The same name as a body's name only: no face of it.
        let as_body = vec![face(0, 2, vec![name(3, "12", &[357])])];
        assert_eq!(face_alone_named(&bodies, &as_body, &wanted), Ok(None));
        // The face's name with other operations: not its name.
        let other_ops = vec![face(0, 2, vec![name(2, "12", &[357, 364])])];
        assert_eq!(face_alone_named(&bodies, &other_ops, &wanted), Ok(None));
        // Two stored faces of the name: none can be told.
        faces.push(face(8, 1, vec![name(2, "12", &[357])]));
        faces.retain(|f| f.entity != 6);
        assert_eq!(face_alone_named(&bodies, &faces, &wanted), Err(()));
    }

    /// An edge input of an item suppressed in the file a face of which the
    /// state before it does not hold (mitcad#4177: the suppressed fillets
    /// of a suppressed cut's edges) is noted as in no state, so that the
    /// import looks for it on its replay; other reasons, and the edges of
    /// items the file keeps a result for, keep theirs.
    #[test]
    fn an_edge_of_a_face_a_suppressed_item_would_make_is_in_no_state() {
        let face = mitcad_f3d_names::EDGE_FACE_NOT_IN_STATE.to_owned();
        let noted = unmade_face(Some(face.clone()), true, false);
        assert_eq!(noted.as_deref(), Some(NO_STATE_UNMADE_FACE));
        assert!(found_in_no_state(NO_STATE_UNMADE_FACE));
        assert_eq!(
            unmade_face(Some(face.clone()), false, false),
            Some(face.clone())
        );
        assert!(!found_in_no_state(&face));
        let between = "no edge between the faces named".to_owned();
        assert_eq!(
            unmade_face(Some(between.clone()), true, false),
            Some(between.clone())
        );
        assert_eq!(unmade_face(None, true, false), None);
        // (mitcad#4363) After an item suppressed before it, an edge between
        // faces that are there but do not meet is one that item would make;
        // not for an item the file keeps a result for.
        let noted = unmade_face(Some(between.clone()), true, true);
        assert_eq!(noted.as_deref(), Some(NO_STATE_UNMADE_FACE));
        assert_eq!(
            unmade_face(Some(between.clone()), false, true),
            Some(between)
        );
        assert_eq!(
            unmade_face(Some(face.clone()), true, true).as_deref(),
            Some(NO_STATE_UNMADE_FACE)
        );
    }

    /// mitcad#4363: a suppressed fillet after a suppressed cut, the last
    /// item of its component with a state before both. Items of other
    /// components, sketches and construction geometry between them do not
    /// count; an item with a state of its own after the suppressed one
    /// does.
    #[test]
    fn an_item_after_a_suppressed_one_since_its_components_last_state() {
        let (base, other) = (Some(1), Some(2));
        let point = |owner: Option<u64>, result: Option<i64>, suppressed: bool| Point {
            result,
            owner,
            suppressed,
        };
        let timeline = |points: Vec<Point>| Timeline {
            points,
            links: std::sync::OnceLock::new(),
            lineage: HashMap::new(),
        };
        // A fillet with a state, a suppressed cut, another component's
        // item, the suppressed fillet.
        let t = timeline(vec![
            point(base, Some(7), false),
            point(base, None, true),
            point(other, Some(3), false),
            point(base, None, true),
        ]);
        assert!(t.suppressed_since_state(3));
        // The cut itself: nothing suppressed before it since the state.
        assert!(!t.suppressed_since_state(1));
        // An item with a state between them.
        let t = timeline(vec![
            point(base, None, true),
            point(base, Some(8), false),
            point(base, None, true),
        ]);
        assert!(!t.suppressed_since_state(2));
        // Another component's suppressed item.
        let t = timeline(vec![
            point(base, Some(7), false),
            point(other, None, true),
            point(base, None, true),
        ]);
        assert!(!t.suppressed_since_state(2));
        // No owner known.
        let t = timeline(vec![point(None, None, true), point(None, None, true)]);
        assert!(!t.suppressed_since_state(1));
    }

    #[test]
    fn a_set_with_a_member_that_does_not_decode_is_taken_back_then_left_without_edges() {
        // mitcad#4386: the decoder parks a set whose member does not decode;
        // the inputs' pass takes its members back, and with the member not
        // proven the set has no edges, as before.
        use super::super::ir::{EdgeSet, FilletDetail, FingerprintF3d};
        let edge = |id: u64, undecoded: bool| {
            Reference::Edge(Box::new(Fingerprint {
                f3d: Some(FingerprintF3d {
                    object_id: Some(id),
                    undecoded: undecoded.then_some(true),
                    lineage: Some(vec!["a".to_owned(), "b".to_owned()]),
                    ..FingerprintF3d::default()
                }),
                ..Fingerprint::default()
            }))
        };
        let mut set = EdgeSet::default();
        set.other.insert(
            PARKED_MEMBERS.to_owned(),
            serde_json::to_value(vec![edge(712, false), edge(711, true)]).unwrap(),
        );
        let mut detail = Detail::Fillet(Box::new(FilletDetail {
            edge_sets: Some(vec![set]),
            ..FilletDetail::default()
        }));
        // Its members' lineage key, parked or not.
        assert_eq!(
            member_keys(&detail),
            BTreeSet::from([vec!["a".to_owned(), "b".to_owned()]])
        );
        unpark_members(&mut detail);
        let first = |d: &Detail| match d {
            Detail::Fillet(f) => f.edge_sets.as_ref().unwrap()[0].clone(),
            _ => unreachable!(),
        };
        let s = first(&detail);
        assert_eq!(s.edges.as_ref().map(Vec::len), Some(2));
        assert!(is_undecoded(&s.edges.as_ref().unwrap()[1]));
        assert!(!s.other.contains_key(PARKED_MEMBERS));
        // Not found by names: the decoded one is looked for, the other not.
        assert_eq!(named_edge_sets(&detail), [0]);
        drop_undecoded(&mut detail);
        assert!(first(&detail).edges.is_none());
    }

    #[test]
    fn an_input_found_only_in_an_earlier_state_does_not_veto_the_step() {
        // (mitcad#4812) Two pieces of one chain proven by a rounding's
        // history step (2.857 and 2.873 mm, as a free-form rounding between
        // two earlier roundings replaced them), and the inputs its names
        // found.
        let edge = |x: f64, length: f64| EdgeGeometry {
            mid: [x, 49.0, -5.0],
            length,
            start: [0.0; 3],
            end: [0.0; 3],
            direction: [1.0, 0.0, 0.0],
        };
        let stepped = [edge(-101.104, 2.8574), edge(-103.153, 2.8730)];
        let state = [
            edge(-101.104, 2.8574),
            edge(-103.153, 2.8730),
            edge(-90.0, 12.0),
        ];
        let in_state = |g: &EdgeGeometry| state.iter().any(|p| same_edge(p, g));
        let input = |component: Option<u64>| Fingerprint {
            f3d: Some(super::super::ir::FingerprintF3d {
                component,
                ..Default::default()
            }),
            ..Fingerprint::default()
        };
        let own = input(None);
        // One of the proven edges (within 1 µm): it agrees.
        assert!(!vetoes_step(
            &own,
            &edge(-101.1044, 2.8570),
            &stepped,
            &in_state
        ));
        // An edge of the state before the item that the step did not
        // replace: the names and the step disagree.
        assert!(vetoes_step(&own, &edge(-90.0, 12.0), &stepped, &in_state));
        // A quarter arc of 4.712 mm found some states earlier, which the
        // state before the item no longer has: it says nothing of the step.
        assert!(!vetoes_step(
            &own,
            &edge(-102.365, 4.7124),
            &stepped,
            &in_state
        ));
        // The same of another component's history (its coordinates):
        // it counts.
        assert!(vetoes_step(
            &input(Some(7)),
            &edge(-102.365, 4.7124),
            &stepped,
            &in_state
        ));
        // The same edge by middle and length, within 1 µm only.
        assert!(same_edge(
            &edge(-102.3654, 4.7124),
            &edge(-102.3658, 4.7120)
        ));
        assert!(!same_edge(
            &edge(-102.3654, 4.7124),
            &edge(-103.1527, 4.7124)
        ));
        assert!(!same_edge(
            &edge(-102.3654, 4.7124),
            &edge(-102.3654, 2.8730)
        ));
    }

    /// A relationship's side references (mitcad#4985): its rows' faces and
    /// edges with names and no geometry are looked for; what is found goes
    /// back into their rows, each reference's other fields (the placement
    /// it was picked in) kept. A face that already has its geometry is not
    /// looked for again, and a list with an entry that is no reference
    /// stays as it is.
    #[test]
    fn a_relationships_side_references_are_looked_for_and_written_back() {
        use serde_json::json;
        let context = json!([
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0]
        ]);
        let named = |kind: &str, object: &str, tag: &str| {
            json!({"kind": kind, "objectType": object,
                "_f3d": {"recipe": kind, "object_id": 7, "context": context,
                         "entities": [[{"tag": tag, "kind": 0, "ops": [5]}]]}})
        };
        let mut with_geometry = named("face", "BRepFace", "3");
        with_geometry["point_on_face"] = json!([1.0, 2.0, 3.0]);
        let mut map = Map::new();
        map.insert(
            "rows".to_owned(),
            json!([
                {"type": "align",
                 "entitiesOne": [named("edge", "BRepEdge", "6")],
                 "entitiesTwo": [named("face", "BRepFace", "2")]},
                {"type": "align", "entitiesOne": [with_geometry], "entitiesTwo": [null]}
            ]),
        );
        let mut lists = relationship_side_lists(&map);
        let shape: Vec<(usize, &str, usize)> =
            lists.iter().map(|(i, k, r)| (*i, *k, r.len())).collect();
        assert_eq!(
            shape,
            vec![
                (0, "entitiesOne", 1),
                (0, "entitiesTwo", 1),
                (1, "entitiesOne", 1)
            ]
        );
        let mut looked_for: Vec<&mut Fingerprint> = lists
            .iter_mut()
            .flat_map(|(_, _, refs)| refs.iter_mut())
            .filter_map(named_side)
            .collect();
        assert_eq!(looked_for.len(), 2);
        // What the history gives them.
        looked_for[0].mid_point = Some([0.5, 0.0, 0.0]);
        looked_for[1].point_on_face = Some([0.0, 0.5, 0.0]);
        if let Some(f) = looked_for[1].f3d.as_mut() {
            f.found = Some("state 4".to_owned());
            f.component = Some(20);
        }
        write_relationship_sides(&mut map, lists);
        let rows = &map["rows"];
        let edge = &rows[0]["entitiesOne"][0];
        assert_eq!(edge["kind"], json!("edge"));
        assert_eq!(edge["mid_point"], json!([0.5, 0.0, 0.0]));
        let face = &rows[0]["entitiesTwo"][0];
        assert_eq!(face["kind"], json!("face"));
        assert_eq!(face["point_on_face"], json!([0.0, 0.5, 0.0]));
        assert_eq!(face["_f3d"]["found"], json!("state 4"));
        assert_eq!(face["_f3d"]["component"], json!(20));
        assert_eq!(face["_f3d"]["context"], context);
        assert_eq!(
            rows[1]["entitiesOne"][0]["point_on_face"],
            json!([1.0, 2.0, 3.0])
        );
        assert_eq!(rows[1]["entitiesTwo"], json!([null]));
    }

    /// Where a relationship side's faces are looked for besides the
    /// histories linked to components (mitcad#5238): the component the
    /// side's occurrence path ends in (`occurrenceOne` for `entitiesOne`,
    /// `occurrenceTwo` for `entitiesTwo`), the item's own where the path is
    /// empty, none for a path into another document (no component of this
    /// design); and, of the history blobs, only those no component is
    /// linked to that hold an operation of that component, with its state
    /// there; for the states after the item, the component's linked
    /// histories too, the nearest state first.
    #[test]
    fn a_relationship_sides_component_history_is_looked_into() {
        use serde_json::json;
        let occurrence = |path: Value, component: Option<u64>| {
            let mut v = json!({"kind": "occurrence", "_f3d": {"path": path}});
            if let Some(c) = component {
                v["_f3d"]["component_object"] = json!(c);
            }
            v
        };
        let mut map = Map::new();
        map.insert(
            "rows".to_owned(),
            json!([
                {"type": "angle",
                 "occurrenceOne": occurrence(json!([]), None),
                 "occurrenceTwo": occurrence(json!([31]), Some(40))},
                {"type": "align",
                 "occurrenceOne": occurrence(json!([null]), None)}
            ]),
        );
        // The item's own component (7) for the empty path, the occurrence's
        // component for the other side.
        assert_eq!(side_component(&map, 0, "entitiesOne", Some(7)), Some(7));
        assert_eq!(side_component(&map, 0, "entitiesTwo", Some(7)), Some(40));
        // A level in another document: no component of this design.
        assert_eq!(side_component(&map, 1, "entitiesOne", Some(7)), None);
        // No occurrence decoded for the side.
        assert_eq!(side_component(&map, 1, "entitiesTwo", Some(7)), None);
        assert_eq!(side_component(&map, 2, "entitiesOne", Some(7)), None);
        // Blobs 0 and 2 are linked to components (the main body's history
        // among them, which holds the side's component's few operation
        // numbers too); blob 1 to none, blob 3 to none but without an
        // operation of the side's component.
        let links = [Some(7), None, Some(9), None];
        let state = |b: usize| match b {
            0 => Some(120),
            1 => Some(2),
            2 => Some(5),
            _ => None,
        };
        assert_eq!(side_blobs(&links, None, state), vec![(1, 2)]);
        assert_eq!(side_blobs(&[], None, state), Vec::new());
        // For the states after the item, the side's component's own linked
        // history too (component 9 here).
        assert_eq!(side_blobs(&links, Some(9), state), vec![(1, 2), (2, 5)]);
        // The states after the item, the nearest first: blob 1 is at its
        // state 2 (two states before its newest), blob 2 at 5.
        assert_eq!(
            later_views(&[(1, 2), (2, 5)]),
            vec![
                (1, 1, 1),
                (2, 1, 4),
                (1, 2, 0),
                (2, 2, 3),
                (2, 3, 2),
                (2, 4, 1),
                (2, 5, 0)
            ]
        );
        // At the newest state already: none after it.
        assert!(later_views(&[(1, 0)]).is_empty());
        // Further than EARLIER states: the nearest EARLIER ones and the
        // newest.
        let far = later_views(&[(3, EARLIER + 10)]);
        assert_eq!(far.len(), EARLIER + 1);
        assert_eq!(far.first(), Some(&(3, 1, EARLIER + 9)));
        assert_eq!(far.last(), Some(&(3, EARLIER + 10, 0)));
    }
}
