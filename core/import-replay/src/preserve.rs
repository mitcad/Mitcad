// SPDX-License-Identifier: MIT
//! Preserve Parametric History (`Options::preserve_history`, mitcad#7372):
//! an item whose definition does not build stays with that definition, at
//! its place in the timeline and with its error, and so do the items that
//! depend on it, so that repairing the first one brings the chain back.
//!
//! No stored body takes the place of a result. The file's states are used
//! for two things only:
//!
//! - to check an item while the replay's bodies are the file's: then it is
//!   replayed as always ([`Importer::try_state`]);
//! - to tell what an item is and what its picks are once they are not (an
//!   item before it does not build, or gives something else). The stored
//!   bodies before the item come in as a base feature, the item is tried on
//!   them, and all of it is taken back again ([`Importer::trial`]). What is
//!   kept of it is the definition, its picks written in the names the
//!   design has for the same geometry ([`Found`]): the face of the design
//!   the stored face lies on, the face a failed rounding or bevel would
//!   have made ([`Dressed`]), or the face a failed item made in its own
//!   trial ([`Known`]). A pick that is none of them gets a name no geometry
//!   has (`FaceName::unresolved`): the feature says that it is missing and
//!   waits for another pick; it never takes geometry that merely lies near.
//!
//! The definition is then added to the design for good, whether it builds
//! there or not ([`Importer::keep`]). An item no definition is translated
//! for gets a placeholder with the reason ([`Importer::unsupported`]), and
//! so does one the import had no time or memory for or was stopped before.

pub mod names;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};

use mitcad_dump::{Detail, TimelineItem};
pub use mitcad_import_base::notes::{KEPT_DIFFERENT, KEPT_FAILED, KEPT_UNCOMPARED};
use mitcad_model::features::FeatureDef;
use mitcad_model::{
    BaseInput, BodyUid, ComponentUid, EdgeName, FaceName, FeatureUid, ImportBody, Kernel,
    Transform, ValueInput,
};
use serde_json::Value;

use crate::history::{self, Sig};
use crate::report::{InputProvenance, Outcome};
use crate::{
    Adding, Alternatives, Candidate, CleanedBase, FAILED_IN_FILE, FAILED_IN_FILE_SHARED, Guesses,
    HUNG, ImportKernel, Importer, LEFT_OUT, LOW_MEMORY, STOPPED, SketchInfo, TIME_LIMIT_REACHED,
    Target, components, derive, deviations, features, geom, geometric, halts, refs, report,
    unchanged,
};
use names::Rename;

/// A trace line with the time (`MITCAD_IMPORT_TRACE`).
macro_rules! trace {
    ($($arg:tt)*) => {
        if crate::tracing() {
            eprintln!("import: [{:.2}] {}", crate::trace_clock(), format!($($arg)*));
        }
    };
}

/// The note of an item kept suppressed, as its definition could not be
/// evaluated here (no time was left for it, or it was refused); why
/// follows.
pub const KEPT_UNBUILT: &str = "kept suppressed with its definition, which was not built here";

/// The note of an item suppressed in the file whose definition does not
/// build here.
pub const SUPPRESSED_KEPT: &str = "suppressed in the file; its definition does not build here; \
                                   not checked against the file's history";

/// Why an item has no definition compared with the file's result.
const PARTED: &str = "an item before it does not give the file's bodies";

/// The most points of a face, and the most faces of a body, looked up to
/// tell what they are in the design.
const POINTS: usize = 8;
const FACES: usize = 24;

/// What the replay keeps to preserve the parametric history.
pub struct State<S> {
    /// An item is being tried on stored bodies, or for its definition only.
    pub trial: Option<Trial>,
    /// The features where the replay parted from the file: those that do
    /// not build, deviate or are placeholders.
    pub(crate) gaps: Vec<FeatureUid>,
    /// A rounding's or bevel's edges the design lacks become picks of
    /// their own that name no edge ([`Importer::lost_pick`]).
    pub(crate) lost: Cell<bool>,
    /// The picks named [`FaceName::unresolved`] so far.
    unresolved: Cell<u32>,
    dressed: Vec<Dressed>,
    known: Vec<Known<S>>,
    /// Stored bodies that items not built here made: their measures now,
    /// and the bodies those items make once they build.
    bodies: Vec<(Sig, BodyUid)>,
    /// The sketches (true) and construction features kept although they do
    /// not build, by timeline index.
    references: Vec<(i64, bool)>,
    /// The report entry that got a placeholder last.
    placed: Option<usize>,
    /// Why [`Importer::definition`] read none for the item, by its first
    /// try.
    unread: Option<String>,
}

impl<S> Default for State<S> {
    fn default() -> Self {
        Self {
            trial: None,
            gaps: Vec::new(),
            lost: Cell::new(false),
            unresolved: Cell::new(0),
            dressed: Vec::new(),
            known: Vec::new(),
            bodies: Vec::new(),
            references: Vec::new(),
            placed: None,
            unread: None,
        }
    }
}

/// What a trial noted while it ran.
#[derive(Debug, Default)]
pub struct Trial {
    made: Vec<Made>,
    /// The definition accepted, and its features.
    pub(crate) accepted: Option<(Candidate, Vec<FeatureUid>)>,
    /// The design was edited in a way its definitions do not hold (a sketch
    /// lifted off its plane, a parameter made): nothing of it is used.
    edited: bool,
}

/// A feature added while an item was translated (a sketch on a face, a
/// plane), before its own definition.
#[derive(Debug, Clone)]
struct Made {
    uid: FeatureUid,
    def: Value,
    name: Option<String>,
    target: Option<ComponentUid>,
}

/// A rounding or bevel that does not build: the faces it would make are
/// known by its edges.
struct Dressed {
    uid: FeatureUid,
    chamfer: bool,
    edges: Vec<EdgeName>,
    /// It goes on along the edges tangent to its own.
    chain: bool,
}

/// The faces a failed item made when it was tried on the stored bodies:
/// each as its name was there and as it is once the item builds.
struct Known<S> {
    shape: S,
    faces: Vec<(FaceName, FaceName)>,
}

/// The definition a trial gave, in the names of the design, but for the
/// features it made itself (their uids in the trial).
struct Kept<S> {
    made: Vec<Made>,
    candidate: Option<Candidate>,
    /// The features of `candidate` in the trial, where it was built.
    uids: Vec<FeatureUid>,
    known: Vec<Known<S>>,
    /// It names geometry of the stored bodies.
    mapped: bool,
}

/// The features added for what a trial kept, and what each feature of the
/// trial became.
type AddedKept = (Vec<FeatureUid>, BTreeMap<FeatureUid, FeatureUid>);

/// What a trial leaves as it was.
struct Mark {
    item: report::ItemReport,
    sketches: HashMap<i64, SketchInfo>,
    features: HashMap<i64, FeatureUid>,
    sketch_copies: HashMap<(i64, ComponentUid), (Transform, SketchInfo)>,
    part_sketches: HashMap<i64, features::PartFaceSketch>,
    alternatives: HashMap<FeatureUid, Alternatives>,
    dressups: HashMap<i64, Vec<FeatureUid>>,
    start_bases: HashMap<i64, FeatureUid>,
    sliver_profiles: HashMap<i64, Vec<String>>,
    cleaned_bases: Vec<CleanedBase>,
    unchanged: unchanged::Unchanged,
    deviated: HashMap<BodyUid, deviations::Offset>,
    deviations: Vec<deviations::Recorded>,
    deviation_points: usize,
    missing_fonts: Vec<String>,
    history: report::HistoryReport,
    light_bulbs: report::LightBulbReport,
    warnings: usize,
    warned: usize,
    cursor: Option<usize>,
    limit: Option<usize>,
    untranslated: Option<String>,
    kernel_failed: bool,
    unbuilt_dressups: Option<BTreeSet<String>>,
    component: ComponentUid,
}

/// A stored body in the document for a trial.
struct Stored<S> {
    uid: BodyUid,
    shape: S,
    /// Its faces with points inside each.
    faces: Vec<(FaceName, Vec<[f64; 3]>)>,
    edges: OnceCell<Vec<Edge>>,
}

/// A body of the design.
struct Real<S> {
    uid: BodyUid,
    shape: S,
    faces: OnceCell<Faces>,
    edges: OnceCell<Vec<Edge>>,
}

/// The names of a body's faces, and the box of each where the kernel gives
/// them.
type Faces = (Vec<FaceName>, Option<Vec<[[f64; 3]; 2]>>);

/// An edge's name, middle (mm) and length.
type Edge = (EdgeName, [f64; 3], f64);

fn edges_of<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<Edge> {
    refs::edge_middles(kernel, shape)
        .into_iter()
        .map(|(name, middle, _, length)| (name, middle, length))
        .collect()
}

/// At most `most` of `items`, spread over them.
fn spread<T>(items: &[T], most: usize) -> impl Iterator<Item = &T> {
    items.iter().step_by(items.len().div_ceil(most).max(1))
}

/// What the stored bodies of a trial are in the design.
struct Found<'k, K: Kernel> {
    kernel: &'k K,
    tolerance: f64,
    /// The base features that brought the stored bodies.
    bases: BTreeSet<FeatureUid>,
    stored: Vec<Stored<K::Shape>>,
    real: &'k [Real<K::Shape>],
    state: &'k State<K::Shape>,
    /// Sketches and construction features made again for the trial, with
    /// the ones of the design they stand for.
    aliases: &'k BTreeMap<FeatureUid, FeatureUid>,
    /// The feature unresolved picks are named by.
    gap: FeatureUid,
    faces: RefCell<HashMap<FaceName, FaceName>>,
    bodies: RefCell<HashMap<BodyUid, BodyUid>>,
    mapped: Cell<bool>,
}

impl<K: Kernel> Found<'_, K> {
    fn next_unresolved(&self) -> u32 {
        let n = self.state.unresolved.get();
        self.state.unresolved.set(n + 1);
        n
    }

    fn nothing(&self) -> FaceName {
        FaceName::unresolved(self.gap, self.next_unresolved())
    }

    /// The names of `real`'s faces.
    fn faces_of<'r>(&self, real: &'r Real<K::Shape>) -> &'r Faces {
        real.faces.get_or_init(|| {
            let listed: Vec<Option<FaceName>> = match self.kernel.faces(&real.shape) {
                Ok(faces) => faces
                    .iter()
                    .map(|f| f.names.first().and_then(|n| n.parse().ok()))
                    .collect(),
                Err(_) => self
                    .kernel
                    .face_points(&real.shape)
                    .unwrap_or_default()
                    .iter()
                    .map(|f| f.name.parse().ok())
                    .collect(),
            };
            let boxes = refs::face_boxes(self.kernel, &real.shape, listed.len());
            let named: Vec<bool> = listed.iter().map(Option::is_some).collect();
            // (The boxes of the named ones.)
            let boxes = boxes.map(|b| {
                b.into_iter()
                    .zip(&named)
                    .filter(|(_, named)| **named)
                    .map(|(b, _)| b)
                    .collect()
            });
            (listed.into_iter().flatten().collect(), boxes)
        })
    }

    /// How many of `points`, each with the outward normal of its face
    /// there, lie on the face `name` of `shape` facing the same way.
    fn on_face(
        &self,
        shape: &K::Shape,
        name: &FaceName,
        points: &[([f64; 3], Option<[f64; 3]>)],
    ) -> usize {
        points
            .iter()
            .filter(|(p, normal)| {
                self.kernel
                    .face_point_normal(shape, name, *p)
                    .is_ok_and(|near| {
                        geom::distance(near.point, *p) <= self.tolerance
                            && normal.is_none_or(|n| geom::dot(n, near.normal) >= 0.0)
                    })
            })
            .count()
    }

    fn with_normals(
        &self,
        body: &Stored<K::Shape>,
        name: &FaceName,
        points: &[[f64; 3]],
    ) -> Vec<([f64; 3], Option<[f64; 3]>)> {
        spread(points, POINTS)
            .map(|p| {
                let near = self.kernel.face_point_normal(&body.shape, name, *p);
                (*p, near.ok().map(|n| n.normal))
            })
            .collect()
    }

    /// The face of the design the stored face `name` lies on: the one that
    /// holds the most of its points; None where none does, or two hold as
    /// many.
    fn located(
        &self,
        body: &Stored<K::Shape>,
        name: &FaceName,
        points: &[[f64; 3]],
    ) -> Option<(BodyUid, FaceName)> {
        crate::tick();
        let points = self.with_normals(body, name, points);
        let mut best: Option<(usize, BodyUid, &FaceName)> = None;
        let mut tie = false;
        for real in self.real {
            let (faces, boxes) = self.faces_of(real);
            for (k, face) in faces.iter().enumerate() {
                if points
                    .iter()
                    .all(|(p, _)| refs::beyond(boxes, k, *p, self.tolerance))
                {
                    continue;
                }
                let on = self.on_face(&real.shape, face, &points);
                let most = best.as_ref().map_or(0, |(most, ..)| *most);
                if on > most {
                    best = Some((on, real.uid, face));
                    tie = false;
                } else if on > 0 && on == most {
                    tie = true;
                }
            }
        }
        best.filter(|_| !tie)
            .map(|(_, body, face)| (body, face.clone()))
    }

    /// The face a failed item made in its own trial that the stored face
    /// lies on, the latest item's first.
    fn known(
        &self,
        body: &Stored<K::Shape>,
        name: &FaceName,
        points: &[[f64; 3]],
    ) -> Option<FaceName> {
        let points = self.with_normals(body, name, points);
        if points.is_empty() {
            return None;
        }
        self.state.known.iter().rev().find_map(|known| {
            known
                .faces
                .iter()
                .find(|(there, _)| self.on_face(&known.shape, there, &points) == points.len())
                .map(|(_, here)| here.clone())
        })
    }

    /// The face of a failed rounding or bevel the stored face is: it lies
    /// between the two faces of one of its edges, or, where it runs on
    /// along tangent edges, in the place of the design's one edge between
    /// two of the faces it meets. None unless exactly one fits.
    fn dressed(&self, body: &Stored<K::Shape>, name: &FaceName) -> Option<FaceName> {
        if self.state.dressed.is_empty() {
            return None;
        }
        let edges = body
            .edges
            .get_or_init(|| edges_of(self.kernel, &body.shape));
        let mut beside: Vec<(FaceName, FaceName)> = Vec::new();
        for (edge, ..) in edges {
            let [a, b] = edge.faces();
            let other = match (a == name, b == name) {
                (true, false) => b,
                (false, true) => a,
                _ => continue,
            };
            if beside.iter().any(|(there, _)| there == other) {
                continue;
            }
            let here = body
                .faces
                .iter()
                .find(|(face, _)| face == other)
                .and_then(|(face, points)| self.located(body, face, points));
            if let Some((_, here)) = here {
                beside.push((other.clone(), here));
            }
        }
        let meets = |face: &FaceName| beside.iter().any(|(_, here)| here == face);
        let made = |d: &Dressed, edge: &EdgeName| {
            if d.chamfer {
                FaceName::chamfer(d.uid, edge.clone())
            } else {
                FaceName::fillet(d.uid, edge.clone())
            }
        };
        let own: Vec<FaceName> = self
            .state
            .dressed
            .iter()
            .flat_map(|d| d.edges.iter().map(move |e| (d, e)))
            .filter(|(_, e)| {
                let [a, b] = e.faces();
                a != b && meets(a) && meets(b)
            })
            .map(|(d, e)| made(d, e))
            .collect();
        match own.as_slice() {
            [one] => return Some(one.clone()),
            [] => {}
            _ => return None,
        }
        let mut chained: Vec<FaceName> = Vec::new();
        for d in self.state.dressed.iter().filter(|d| d.chain) {
            for (i, (there_a, a)) in beside.iter().enumerate() {
                for (there_b, b) in &beside[i + 1..] {
                    // (An edge the stored body still has is not rounded.)
                    let still = edges.iter().any(|(e, ..)| {
                        let [p, q] = e.faces();
                        (p == there_a && q == there_b) || (p == there_b && q == there_a)
                    });
                    if still {
                        continue;
                    }
                    chained.extend(self.edges_between(a, b).iter().map(|e| made(d, e)));
                }
            }
        }
        match chained.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        }
    }

    /// The design's edges between two faces.
    fn edges_between(&self, a: &FaceName, b: &FaceName) -> Vec<EdgeName> {
        self.real
            .iter()
            .flat_map(|real| {
                real.edges
                    .get_or_init(|| edges_of(self.kernel, &real.shape))
                    .iter()
            })
            .filter(|(e, ..)| {
                let [p, q] = e.faces();
                (p == a && q == b) || (p == b && q == a)
            })
            .map(|(e, ..)| e.clone())
            .collect()
    }

    /// A stored face in the design's names; None for a face of another
    /// feature.
    fn face(&self, name: &FaceName) -> Option<FaceName> {
        if !self.bases.contains(&name.feature) {
            return None;
        }
        self.mapped.set(true);
        let whole = FaceName {
            split: Vec::new(),
            ..name.clone()
        };
        let cached = self.faces.borrow().get(&whole).cloned();
        let mut here = cached.unwrap_or_else(|| {
            let here = self
                .stored
                .iter()
                .find_map(|body| {
                    let (_, points) = body.faces.iter().find(|(face, _)| *face == whole)?;
                    self.located(body, &whole, points)
                        .map(|(_, face)| face)
                        .or_else(|| self.known(body, &whole, points))
                        .or_else(|| self.dressed(body, &whole))
                })
                .unwrap_or_else(|| self.nothing());
            self.faces.borrow_mut().insert(whole.clone(), here.clone());
            here
        });
        here.split.extend(name.split.iter().copied());
        Some(here)
    }

    /// A stored edge in the design's names: the design's one edge with the
    /// same middle and length, else its one edge between the same two
    /// faces (shorter or longer, as an item before it is missing). None for
    /// an edge of other features' faces only.
    fn edge(&self, name: &EdgeName) -> Option<EdgeName> {
        let [a, b] = name.faces();
        if !self.bases.contains(&a.feature) && !self.bases.contains(&b.feature) {
            return None;
        }
        self.mapped.set(true);
        let stored = self.stored.iter().find_map(|body| {
            body.edges
                .get_or_init(|| edges_of(self.kernel, &body.shape))
                .iter()
                .find(|(e, ..)| e == name)
        });
        if let Some((_, middle, length)) = stored {
            let same: Vec<&EdgeName> = self
                .real
                .iter()
                .flat_map(|real| {
                    real.edges
                        .get_or_init(|| edges_of(self.kernel, &real.shape))
                        .iter()
                })
                .filter(|(_, m, l)| {
                    geom::distance(*m, *middle) <= self.tolerance
                        && (l - length).abs() <= self.tolerance.max(1e-3 * length)
                })
                .map(|(e, ..)| e)
                .collect();
            if let [one] = same[..] {
                return Some(one.clone());
            }
        }
        // (The faces, of other features too.)
        let (a, b) = self.renamed(|rename| (rename.face(a), rename.face(b)));
        Some(match self.edges_between(&a, &b).as_slice() {
            [one] => one.clone(),
            [] => EdgeName::new(a, b),
            // Which of several is not known.
            _ => EdgeName::new(self.nothing(), self.nothing()),
        })
    }

    /// A stored body in the design's names: the one an item that is not
    /// built here made, else the body of the design that holds the most of
    /// its faces. None for a body of another feature.
    fn body(&self, uid: BodyUid) -> Option<BodyUid> {
        let body = self.stored.iter().find(|b| b.uid == uid)?;
        self.mapped.set(true);
        if let Some(known) = self.bodies.borrow().get(&uid) {
            return Some(*known);
        }
        let made = Sig::of(self.kernel, &body.shape).and_then(|sig| {
            self.state
                .bodies
                .iter()
                .rev()
                .find(|(s, _)| s.matches(&sig))
                .map(|(_, uid)| *uid)
        });
        let here = made
            .or_else(|| {
                let mut votes: BTreeMap<BodyUid, usize> = BTreeMap::new();
                for (face, points) in spread(&body.faces, FACES) {
                    if let Some((uid, _)) = self.located(body, face, points) {
                        *votes.entry(uid).or_default() += 1;
                    }
                }
                votes
                    .into_iter()
                    .max_by_key(|(_, votes)| *votes)
                    .map(|(uid, _)| uid)
            })
            .unwrap_or_else(|| BodyUid::unresolved(self.gap, self.next_unresolved()));
        self.bodies.borrow_mut().insert(uid, here);
        Some(here)
    }

    /// `f` with the names of the design.
    fn renamed<T>(&self, f: impl FnOnce(&Rename<'_>) -> T) -> T {
        f(&Rename {
            feature: &|uid| self.aliases.get(&uid).copied().unwrap_or(uid),
            body: &|uid| self.body(uid),
            face: &|name| self.face(name),
            edge: &|name| self.edge(name),
        })
    }
}

/// `value` with features named by `aliases`.
fn with_features(value: &mut Value, aliases: &BTreeMap<FeatureUid, FeatureUid>) {
    if aliases.is_empty() {
        return;
    }
    Rename {
        feature: &|uid| aliases.get(&uid).copied().unwrap_or(uid),
        body: &|_| None,
        face: &|_| None,
        edge: &|_| None,
    }
    .value(value);
}

impl<'a, K: ImportKernel> Importer<'a, K> {
    /// The timeline item with index `index`.
    fn design_item(&self, index: i64) -> Option<&'a TimelineItem> {
        let dump = self.dump;
        dump.timeline_items()
            .iter()
            .enumerate()
            .find(|(p, it)| it.index.unwrap_or(*p as i64) == index)
            .map(|(_, it)| it)
    }

    /// A feature the item's translation added, noted while a trial runs.
    pub(crate) fn made_in_trial(
        &mut self,
        uid: FeatureUid,
        def: &Value,
        name: Option<&str>,
        target: Option<ComponentUid>,
    ) {
        if let Some(trial) = &mut self.preserve.trial {
            trial.made.push(Made {
                uid,
                def: def.clone(),
                name: name.map(str::to_owned),
                target,
            });
        }
    }

    /// The item's translation edits the design in a way the definitions a
    /// trial takes along do not hold.
    pub(crate) fn edited_in_trial(&mut self) {
        if let Some(trial) = &mut self.preserve.trial {
            trial.edited = true;
        }
    }

    /// The feature unresolved picks are named by: where the replay parted
    /// from the file last, else the last feature of the design.
    fn gap(&self) -> Option<FeatureUid> {
        let doc = &*self.doc;
        self.preserve
            .gaps
            .iter()
            .rev()
            .copied()
            .find(|uid| doc.feature(*uid).is_some())
            .or_else(|| doc.features().last().map(|f| f.uid))
    }

    /// An edge of a rounding or bevel that the design lacks, as a pick that
    /// names none: on the component's one body, else on one that is not
    /// known either.
    pub(crate) fn lost_pick(&self) -> Result<Vec<refs::FoundEdge>, String> {
        let gap = self.gap().ok_or("an edge was not found in the replay")?;
        let next = || {
            let n = self.preserve.unresolved.get();
            self.preserve.unresolved.set(n + 1);
            n
        };
        let mut bodies = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.uid)
            .filter(|uid| self.doc.body_component(*uid) == Some(self.component))
            .collect::<Vec<_>>();
        let body = match (bodies.pop(), bodies.is_empty()) {
            (Some(one), true) => one,
            _ => BodyUid::unresolved(gap, next()),
        };
        Ok(vec![refs::FoundEdge {
            body,
            name: EdgeName::new(
                FaceName::unresolved(gap, next()),
                FaceName::unresolved(gap, next()),
            ),
            mid: [0.0; 3],
            direction: None,
            chosen_from_multiple: false,
            sliver_twin: false,
        }])
    }

    /// Why the item is not looked at at all: the import is over, or the
    /// geometry kernel hung on it.
    fn not_tried(&self, index: i64) -> Option<&'static str> {
        if self.options.hung_items.contains(&index) {
            Some(HUNG)
        } else if self.abandoned() || self.stopped(index) {
            Some(STOPPED)
        } else if self.left_out(index) {
            Some(LEFT_OUT)
        } else if self.memory_low() {
            Some(LOW_MEMORY)
        } else if self.out_of_time() {
            Some(TIME_LIMIT_REACHED)
        } else {
            None
        }
    }

    /// The item of report entry `at` has no definition here: a placeholder
    /// keeps its place, its name and `reason`.
    pub(crate) fn unsupported(&mut self, at: usize, reason: impl Into<String>) {
        self.note(at, Outcome::Skipped, reason);
        if let Some(uid) = self.placeholder(at) {
            self.preserve.gaps.push(uid);
        }
    }

    /// Report entry `at` got a placeholder.
    pub(crate) fn placed(&mut self, at: usize) {
        self.preserve.placed = Some(at);
    }

    /// A placeholder for the item of report entry `at` where it was left
    /// out without one.
    pub(crate) fn keep_place(&mut self, at: usize) {
        let item = &self.report.items[at];
        if self.options.preserve_history
            && item.outcome == Outcome::Skipped
            && item.features.is_empty()
            && self.preserve.placed != Some(at)
        {
            self.placeholder(at);
        }
    }

    /// Whether the replay's bodies are those of history state `start`
    /// (None: before the first). Where the state cannot be rebuilt: whether
    /// nothing parted the replay from the file.
    fn in_step(&mut self, start: Option<usize>) -> bool {
        let expected = match start {
            Some(s) => {
                let kernel = self.doc.kernel();
                self.oracle.try_sigs(kernel, s)
            }
            None => Some(Vec::new()),
        };
        match expected {
            Some(e) => history::bodies_distance(&e, &self.current_sigs()).is_some(),
            None => self.preserve.gaps.is_empty(),
        }
    }

    // Trials: an item on the stored bodies, taken back again.

    fn mark(&self, at: usize) -> Mark {
        Mark {
            item: self.report.items[at].clone(),
            sketches: self.sketches.clone(),
            features: self.features.clone(),
            sketch_copies: self.sketch_copies.clone(),
            part_sketches: self.part_sketches.clone(),
            alternatives: self.alternatives.clone(),
            dressups: self.dressups.clone(),
            start_bases: self.start_bases.clone(),
            sliver_profiles: self.sliver_profiles.clone(),
            cleaned_bases: self.cleaned_bases.clone(),
            unchanged: self.unchanged.clone(),
            deviated: self.deviated.clone(),
            deviations: self.deviations.clone(),
            deviation_points: self.deviation_points.len(),
            missing_fonts: self.missing_fonts.clone(),
            history: self.report.history.clone(),
            light_bulbs: self.report.light_bulbs.clone(),
            warnings: self.report.warnings.len(),
            warned: self.notes.warned(),
            cursor: self.oracle.cursor,
            limit: self.oracle.limit,
            untranslated: self.untranslated.clone(),
            kernel_failed: self.kernel_failed,
            unbuilt_dressups: self.unbuilt_dressups.clone(),
            component: self.component,
        }
    }

    fn back_to(&mut self, at: usize, mark: Mark) {
        self.report.items[at] = mark.item;
        self.sketches = mark.sketches;
        self.features = mark.features;
        self.sketch_copies = mark.sketch_copies;
        self.part_sketches = mark.part_sketches;
        self.alternatives = mark.alternatives;
        self.dressups = mark.dressups;
        self.start_bases = mark.start_bases;
        self.sliver_profiles = mark.sliver_profiles;
        self.cleaned_bases = mark.cleaned_bases;
        self.unchanged = mark.unchanged;
        self.deviated = mark.deviated;
        self.deviations = mark.deviations;
        self.deviation_points.truncate(mark.deviation_points);
        self.missing_fonts = mark.missing_fonts;
        self.report.history = mark.history;
        self.report.light_bulbs = mark.light_bulbs;
        self.report.warnings.truncate(mark.warnings);
        self.notes.warned_only(mark.warned);
        self.oracle.cursor = mark.cursor;
        self.oracle.limit = mark.limit;
        self.untranslated = mark.untranslated;
        self.kernel_failed = mark.kernel_failed;
        self.unbuilt_dressups = mark.unbuilt_dressups;
        self.component = mark.component;
    }

    /// Runs `run` for the item of report entry `at` and takes everything it
    /// did back again; the definition it accepted (`Trial::accepted`) and
    /// the features it made for it come out in the names of the design. On
    /// the bodies of history state `on` (the design's own where None):
    /// None where they are the design's already, or do not come in.
    fn trial<R>(
        &mut self,
        at: usize,
        item: &TimelineItem,
        on: Option<usize>,
        run: &mut dyn FnMut(&mut Self) -> Option<R>,
    ) -> Option<(Kept<K::Shape>, R)> {
        if self.preserve.trial.is_some() {
            return None;
        }
        let depth = self.doc.undo_depth();
        let mark = self.mark(at);
        let had: BTreeSet<FeatureUid> = self.doc.features().map(|f| f.uid).collect();
        // (A design without a feature has no stored geometry to name.)
        let gap = self.gap().unwrap_or(FeatureUid::MISSING);
        let real: Vec<Real<K::Shape>> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| Real {
                uid: b.uid,
                shape: b.shape.clone(),
                faces: OnceCell::new(),
                edges: OnceCell::new(),
            })
            .collect();
        self.preserve.trial = Some(Trial::default());
        let mut aliases = BTreeMap::new();
        let mut bases = BTreeSet::new();
        let mut stored = Vec::new();
        let mut ready = true;
        if let Some(q) = on {
            // (The stored bodies come in for deviating ones too.)
            self.deviated.clear();
            ready = match self.fallback_to(q, None) {
                Ok(base) => {
                    if base.is_some() {
                        bases = self
                            .doc
                            .features()
                            .filter(|f| {
                                matches!(f.def, FeatureDef::Base(_)) && !had.contains(&f.uid)
                            })
                            .map(|f| f.uid)
                            .collect();
                        stored = self.stored_bodies(&bases);
                    }
                    self.oracle.cursor = Some(q);
                    self.references_again(at, item, &mut aliases)
                        && !(bases.is_empty() && aliases.is_empty())
                }
                Err(e) => {
                    trace!("{}: state {q} for its picks: {e}", crate::item_name(item));
                    false
                }
            };
            // (What was made so far is not the item's.)
            self.preserve.trial = Some(Trial::default());
        }
        let ran = if ready { run(self) } else { None };
        let trial = self.preserve.trial.take().unwrap_or_default();
        let kept = match ran {
            Some(ran) if !trial.edited => {
                let found = Found {
                    kernel: self.doc.kernel(),
                    tolerance: self.options.geometric_tolerance.max(refs::EXACT),
                    bases,
                    stored,
                    real: &real,
                    state: &self.preserve,
                    aliases: &aliases,
                    gap,
                    faces: RefCell::default(),
                    bodies: RefCell::default(),
                    mapped: Cell::new(false),
                };
                Some((self.taken_along(trial, &found), ran))
            }
            _ => None,
        };
        self.undo_to(depth);
        self.back_to(at, mark);
        kept
    }

    /// What a trial takes along, in the names of the design.
    fn taken_along(&self, trial: Trial, found: &Found<'_, K>) -> Kept<K::Shape> {
        let (mut candidate, uids) = trial
            .accepted
            .map_or((None, Vec::new()), |(c, u)| (Some(c), u));
        // The features still there (those taken back again are not the
        // item's; a uid given twice is the later one's), but its own.
        let mut made: Vec<Made> = Vec::new();
        for m in trial.made.into_iter().rev() {
            if self.doc.feature(m.uid).is_some()
                && !uids.contains(&m.uid)
                && !made.iter().any(|other| other.uid == m.uid)
            {
                made.push(m);
            }
        }
        made.reverse();
        found.renamed(|rename| {
            for m in &mut made {
                rename.value(&mut m.def);
            }
            for def in candidate.iter_mut().flat_map(|c| &mut c.defs) {
                rename.value(def);
            }
        });
        // The faces its features made there, for later picks of them should
        // it not build in the design.
        let mut known = Vec::new();
        if !uids.is_empty() && !found.bases.is_empty() {
            for body in crate::body_scope::bodies(self.doc) {
                let faces: Vec<(FaceName, FaceName)> = self
                    .doc
                    .kernel()
                    .face_points(body.shape)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|f| f.name.parse::<FaceName>().ok())
                    .filter(|f| uids.contains(&f.feature))
                    .map(|there| {
                        let here = found.renamed(|rename| rename.face(&there));
                        (there, here)
                    })
                    .collect();
                if !faces.is_empty() {
                    known.push(Known {
                        shape: body.shape.clone(),
                        faces,
                    });
                }
            }
        }
        Kept {
            made,
            candidate,
            uids,
            known,
            mapped: found.mapped.get(),
        }
    }

    /// The bodies of the document that `bases` brought.
    fn stored_bodies(&self, bases: &BTreeSet<FeatureUid>) -> Vec<Stored<K::Shape>> {
        let kernel = self.doc.kernel();
        crate::body_scope::bodies(self.doc)
            .iter()
            .filter_map(|b| {
                let faces: Vec<(FaceName, Vec<[f64; 3]>)> = kernel
                    .face_points(b.shape)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|f| Some((f.name.parse().ok()?, f.points)))
                    .collect();
                let base = |(face, _): &(FaceName, Vec<[f64; 3]>)| bases.contains(&face.feature);
                faces.iter().any(base).then(|| Stored {
                    uid: b.uid,
                    shape: b.shape.clone(),
                    faces,
                    edges: OnceCell::new(),
                })
            })
            .collect()
    }

    /// The sketches and construction features before the item that do not
    /// build in the design, made again on the trial's stored bodies, where
    /// they do: `aliases` gets each with the one of the design. False where
    /// a sketch comes out with other curves than the design's.
    fn references_again(
        &mut self,
        at: usize,
        item: &TimelineItem,
        aliases: &mut BTreeMap<FeatureUid, FeatureUid>,
    ) -> bool {
        if self.preserve.references.is_empty() {
            return true;
        }
        let mut wanted = Vec::new();
        if let Ok(value) = serde_json::to_value(item) {
            components::references(&value, &mut wanted);
        }
        for (index, sketch) in self.preserve.references.clone() {
            if sketch && !wanted.is_empty() && !wanted.contains(&index) {
                continue;
            }
            let Some(other) = self.design_item(index) else {
                continue;
            };
            let outer = self.component;
            self.component = self.components.of_item(index);
            if sketch {
                if let Some(of) = self.sketches.get(&index).cloned()
                    && let Ok((uid, ..)) = self.import_sketch(index, other, None)
                {
                    if self.sketches.get(&index).is_none_or(|s| s.ids != of.ids) {
                        self.component = outer;
                        return false;
                    }
                    aliases.insert(uid, of.uid);
                }
            } else if let Some(of) = self.features.get(&index).copied() {
                self.datum_item(at, index, other);
                let made = self.preserve.trial.as_mut().and_then(|t| t.accepted.take());
                if let Some(uid) = made.and_then(|(_, uids)| uids.last().copied()) {
                    self.features.insert(index, uid);
                    aliases.insert(uid, of);
                }
            }
            self.component = outer;
        }
        true
    }

    // The item's definition.

    /// The first definition a rule reads from the item, not evaluated.
    fn decoded_definition(&mut self, index: i64, item: &TimelineItem) -> Option<Candidate> {
        // (No guess of edges the next states lost, `suppressed.rs`.)
        let lazy = self.guesses.replace(Guesses {
            states: usize::MAX,
            ..Guesses::default()
        });
        let translated = self.translate(index, item);
        self.guesses = lazy;
        let translated = match translated {
            Ok(translated) => translated,
            Err(e) => {
                self.preserve.unread.get_or_insert(e);
                return None;
            }
        };
        let mut candidates: Vec<Candidate> = translated
            .into_iter()
            .filter(|c| !c.guess && !c.defs.is_empty())
            .collect();
        candidates.sort_by_key(|c| !c.first);
        candidates.into_iter().next()
    }

    /// The item's definition as read, its picks found in the design where
    /// it is in step with the file (`in_step`), else on the stored bodies
    /// of state `start`; a rounding or bevel with picks nobody has is kept
    /// with them lost. Where none is read, `State::unread` says why.
    fn definition(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        start: Option<usize>,
        in_step: bool,
    ) -> Option<Kept<K::Shape>> {
        let mut read = |this: &mut Self| -> Option<()> {
            let c = this.decoded_definition(index, item)?;
            this.preserve.trial.as_mut()?.accepted = Some((c, Vec::new()));
            Some(())
        };
        self.preserve.unread = None;
        let mut kept = None;
        if in_step {
            kept = self.trial(at, item, None, &mut read);
        }
        if kept.is_none() && start.is_some() {
            kept = self.trial(at, item, start, &mut read);
        }
        if kept.is_none() && !in_step {
            kept = self.trial(at, item, None, &mut read);
        }
        if kept.is_none() && matches!(item.detail, Some(Detail::Fillet(_) | Detail::Chamfer(_))) {
            self.preserve.lost.set(true);
            kept = self.trial(at, item, None, &mut read);
            self.preserve.lost.set(false);
        }
        kept.map(|(kept, ())| kept)
    }

    /// Adds what a trial kept to the design, built or failing: the item's
    /// features in order, and what each feature of the trial became.
    fn add_kept(&mut self, kept: &Kept<K::Shape>, name: Option<&str>) -> Result<AddedKept, String> {
        let depth = self.doc.undo_depth();
        let budget = self.options.item_time();
        let outer = std::mem::replace(&mut self.trying, true);
        let added = self.within(budget, |this: &mut Self| -> Result<AddedKept, String> {
            let options = this.options;
            let adding = Adding {
                component: this.component,
                monitor: this.try_monitor(),
                progress: options.progress.as_deref(),
                memory: true,
                keep_failed: true,
            };
            let mut uids = Vec::new();
            let mut aliases = BTreeMap::new();
            for m in &kept.made {
                let mut def = m.def.clone();
                with_features(&mut def, &aliases);
                let name = m.name.as_deref();
                let uid = match m.target {
                    Some(target) => crate::add_in(this.doc, &def, name, target, &adding)?,
                    None => crate::add(this.doc, &def, name, &adding)?,
                };
                aliases.insert(m.uid, uid);
                uids.push(uid);
            }
            if let Some(c) = &kept.candidate {
                let mut c = c.clone();
                for def in &mut c.defs {
                    with_features(def, &aliases);
                }
                let own = crate::add_all(this.doc, &c, name, &adding)?;
                aliases.extend(kept.uids.iter().copied().zip(own.iter().copied()));
                uids.extend(own);
            }
            Ok((uids, aliases))
        });
        self.trying = outer;
        if added.is_err() {
            self.undo_to(depth);
        }
        added
    }

    /// The first error of `uids`.
    fn error_of(&self, uids: &[FeatureUid]) -> Option<String> {
        uids.iter()
            .find_map(|uid| self.doc.status(*uid).and_then(|s| s.error()))
            .map(str::to_owned)
    }

    /// The item of report entry `at` stays with the definition `kept`:
    /// failing with its error, or built. `why`: why its result is not the
    /// file's, None where it was not compared. Err: it is not one the design
    /// takes.
    fn keep(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        kept: Kept<K::Shape>,
        why: Option<&str>,
    ) -> Result<Vec<FeatureUid>, String> {
        let Some(mut c) = kept.candidate.clone() else {
            return Err("no definition was read".to_owned());
        };
        let (uids, aliases) = match self.add_kept(&kept, item.name()) {
            Ok(added) => added,
            Err(e) => return self.keep_unbuilt(at, index, item, &kept, &c, e),
        };
        let error = self.error_of(&uids);
        let own = c.note.take().filter(|n| !n.is_empty());
        let built = kept.uids.len();
        let first = uids.len() - c.defs.len().min(uids.len());
        self.accepted(at, index, &uids[first..], &c, None);
        // (Features made for it before it come first.)
        let made: Vec<String> = uids[..first].iter().map(ToString::to_string).collect();
        self.report.items[at].features.splice(0..0, made);
        let note = match (&error, why) {
            (Some(e), _) => format!("{KEPT_FAILED}: {e}"),
            (None, Some(why)) => format!("{KEPT_DIFFERENT}: {why}"),
            (None, None) => KEPT_UNCOMPARED.to_owned(),
        };
        let note = match own {
            Some(own) => format!("{note}; {own}"),
            None => note,
        };
        trace!(
            "{}: kept as {} ({note}; {built} features built in its trial)",
            crate::item_name(item),
            crate::summary(&c)
        );
        let outcome = if error.is_some() {
            Outcome::Failed
        } else {
            Outcome::Parametric
        };
        self.note(at, outcome, note);
        self.note_suppressed(at);
        if error.is_some() || why.is_some() {
            self.preserve.gaps.extend(uids.last());
        }
        if error.is_some() {
            self.failed_faces(&c, &uids[first..]);
            for mut known in kept.known {
                for (_, here) in &mut known.faces {
                    *here = Rename {
                        feature: &|uid| aliases.get(&uid).copied().unwrap_or(uid),
                        body: &|_| None,
                        face: &|_| None,
                        edge: &|_| None,
                    }
                    .face(here);
                }
                self.preserve.known.push(known);
            }
        }
        Ok(uids)
    }

    /// The design did not take the evaluation of a definition (`refused`:
    /// no time or memory was left for it): it stays suppressed, unbuilt.
    fn keep_unbuilt(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        kept: &Kept<K::Shape>,
        c: &Candidate,
        refused: String,
    ) -> Result<Vec<FeatureUid>, String> {
        let ([def], true) = (c.defs.as_slice(), kept.made.is_empty()) else {
            return Err(refused);
        };
        let component = self.def_component(def);
        let def: FeatureDef<ValueInput> = match serde_json::from_value(def.clone()) {
            Ok(def) => def,
            Err(_) => return Err(refused),
        };
        let note = format!("{KEPT_UNBUILT}: {refused}");
        let mut added = Err(());
        for name in [item.name(), None] {
            added = self
                .doc
                .add_import_suppressed(&def, name, "", Some(component))
                .map_err(|_| ());
            if added.is_ok() {
                break;
            }
        }
        let Ok(added) = added else {
            return Err(refused);
        };
        let uids = vec![added.uid];
        self.accepted(at, index, &uids, c, None);
        self.note(at, Outcome::Failed, note);
        self.note_suppressed(at);
        self.preserve.gaps.push(added.uid);
        self.failed_faces(c, &uids);
        Ok(uids)
    }

    /// The faces the failed roundings and bevels among `uids` would make.
    fn failed_faces(&mut self, c: &Candidate, uids: &[FeatureUid]) {
        for (def, uid) in c.defs.iter().zip(uids) {
            let chamfer = def["type"] == "chamfer";
            if !chamfer && def["type"] != "fillet" {
                continue;
            }
            for set in def["sets"].as_array().into_iter().flatten() {
                let edges = set["edges"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.as_str()?.parse().ok())
                    .collect();
                self.preserve.dressed.push(Dressed {
                    uid: *uid,
                    chamfer,
                    edges,
                    chain: set["tangent_chain"] != false,
                });
            }
        }
    }

    /// The bodies the file's item made between the states `before` and
    /// `after`, for later picks of them: the item's features `uids` make
    /// them in the design once they build.
    fn follow_bodies(&mut self, before: Option<usize>, after: usize, uids: &[FeatureUid]) {
        let kernel = self.doc.kernel();
        let was = before.map_or_else(Vec::new, |s| self.oracle.sigs(kernel, s));
        let is = self.oracle.sigs(kernel, after);
        let new: Vec<Sig> = is
            .iter()
            .filter(|s| !was.iter().any(|w| w.same(s)))
            .copied()
            .collect();
        let gone =
            |sig: &Sig| was.iter().any(|w| w.matches(sig)) && !is.iter().any(|s| s.matches(sig));
        let [new] = new[..] else {
            return;
        };
        let mut changed = false;
        for (sig, _) in &mut self.preserve.bodies {
            if gone(sig) {
                *sig = new;
                changed = true;
            }
        }
        if !changed
            && is.len() > was.len()
            && let Some(uid) = uids.last()
        {
            self.preserve.bodies.push((new, BodyUid::new(*uid, 0)));
        }
    }

    // The items of the timeline.

    /// [`Importer::failed`]: the item of report entry `at` has no result
    /// here, for `reason`; it stays with its definition, else as a
    /// placeholder.
    pub(crate) fn keep_failed(&mut self, at: usize, reason: String) {
        let index = self.report.items[at].index;
        if let Some(why) = self.not_tried(index) {
            self.unsupported(at, why);
            return;
        }
        let Some(item) = self.design_item(index) else {
            self.unsupported(at, reason);
            return;
        };
        let start = self.oracle.cursor.filter(|_| self.oracle.enabled);
        let in_step = !self.oracle.enabled || self.in_step(start);
        let kept = self.definition(at, index, item, start, in_step);
        self.keep_or_place(at, index, item, kept, &reason, in_step);
    }

    /// Keeps the definition found, else a placeholder with `reason`, or
    /// with why no definition was read where the item was not tried on the
    /// file's bodies ([`PARTED`] tells nothing of the item itself); the
    /// features kept.
    fn keep_or_place(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        kept: Option<Kept<K::Shape>>,
        reason: &str,
        in_step: bool,
    ) -> Vec<FeatureUid> {
        let Some(kept) = kept else {
            let unread = self.preserve.unread.take();
            let reason = unread
                .filter(|_| reason == PARTED)
                .unwrap_or_else(|| reason.to_owned());
            self.unsupported(at, reason);
            return Vec::new();
        };
        match self.keep(at, index, item, kept, in_step.then_some(reason)) {
            Ok(uids) => uids,
            Err(e) => {
                let reason = if in_step && e != reason {
                    format!("{reason}; {e}")
                } else {
                    e
                };
                self.unsupported(at, reason);
                Vec::new()
            }
        }
    }

    /// A modelling item with the file's history at hand
    /// ([`Importer::verified`]).
    pub(crate) fn preserved(&mut self, at: usize, index: i64, item: &TimelineItem) {
        let state = self.oracle.item_state(index);
        if let Some(why) = self.not_tried(index) {
            self.unsupported(at, why);
            self.oracle.cursor = state.or(self.oracle.cursor);
            return;
        }
        let Some(state) = state else {
            // Without a state of its own: found among those before the next
            // item's while the replay is in step.
            let start = self.oracle.cursor;
            if self.in_step(start) {
                let limit = self.next_named_state(index);
                self.oracle.limit = limit;
                self.verified_without_state(at, index, item, limit);
                self.oracle.limit = None;
            } else {
                self.keep_failed(at, PARTED.to_owned());
            }
            return;
        };
        self.own_state = Some(state);
        self.preserved_at(at, index, item, state);
        self.own_state = None;
        // (The file's timeline goes on, whatever the design holds.)
        self.oracle.cursor = Some(state);
    }

    /// The item on the bodies as they are, which are history state
    /// `start`'s: Ok where a definition gave `target`'s.
    fn in_step_with(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        start: Option<usize>,
        target: &Target,
    ) -> Result<(), String> {
        let reference = match start {
            Some(s) => {
                let kernel = self.doc.kernel();
                self.oracle.try_sigs(kernel, s)
            }
            None => Some(Vec::new()),
        };
        let carried = start.map_or(0.0, |s| self.carried(s));
        self.oracle.cursor = start;
        let states = geometric::States {
            before: start,
            after: target.state,
        };
        let budget = self.options.item_time();
        self.try_state(
            at,
            index,
            item,
            states,
            target,
            reference.as_deref(),
            carried,
            budget,
        )
    }

    fn preserved_at(&mut self, at: usize, index: i64, item: &TimelineItem, state: usize) {
        let name = crate::item_name(item);
        self.deviations.clear();
        self.untranslated = None;
        self.kernel_failed = false;
        self.unbuilt_dressups = None;
        let target = Target::new(state);
        let before = if self.oracle.cursor == Some(state) {
            Some(state)
        } else {
            state.checked_sub(1)
        };
        // From the start of its own operations, else right before its state.
        let own = self.oracle.item_start(index).filter(|&b| b + 1 < state);
        let mut starts: Vec<Option<usize>> = own.into_iter().map(Some).collect();
        starts.push(before);
        let mut last = PARTED.to_owned();
        let mut compared = None;
        for &start in &starts {
            if !self.in_step(start) {
                continue;
            }
            match self.in_step_with(at, index, item, start, &target) {
                Ok(()) => return,
                Err(e) => last = e,
            }
            if target.not_rebuilt() {
                self.unchecked(at, index, item, state);
                return;
            }
            compared = Some(start);
            break;
        }
        trace!("{name}: {last}; in step: {}", compared.is_some());
        if halts(&last) {
            self.unsupported(at, last);
            return;
        }
        // On the stored bodies before it exactly: which of its definitions
        // gives the file's result.
        let mut on = compared.unwrap_or(before);
        let mut taken = |this: &mut Self| -> Option<()> {
            let target = Target::new(state);
            this.in_step_with(at, index, item, this.oracle.cursor, &target)
                .ok()
        };
        let mut checked = None;
        for start in compared.map_or(starts, |start| vec![start]) {
            if checked.is_none() && start.is_some() {
                checked = self.trial(at, item, start, &mut taken);
                on = start;
            }
        }
        let in_step = compared.is_some();
        if let Some((kept, ())) = checked {
            let uids = self.keep_or_place(at, index, item, Some(kept), &last, in_step);
            self.follow_bodies(on, state, &uids);
            return;
        }
        if self.unchanged_in_file(at, index, item, before, state) {
            return;
        }
        // Built, but not to the file's result: the deviation is kept and
        // carried, so that the items after it are still compared.
        if let Some(start) = compared
            && self.recorded_deviation().is_some()
        {
            self.oracle.cursor = start;
            let states = geometric::States {
                before: start,
                after: state,
            };
            if self.accept_deviation(at, index, item.name(), states, &last) {
                return;
            }
        }
        // Bodies the file has without a history of them.
        if let Some(note) = self.stored_in_file(index, item)
            && self.bring_stored(at, before, state, note)
        {
            return;
        }
        self.oracle.cursor = on;
        let kept = self.definition(at, index, item, on, in_step);
        // (Derived bodies of a version that is not at hand, where nothing
        // else is read.)
        if kept.is_none()
            && derive::source_of_other_version(item)
            && self.bring_stored(at, before, state, derive::FILE_DERIVED_IN_OTHER_VERSION)
        {
            return;
        }
        let uids = self.keep_or_place(at, index, item, kept, &last, in_step);
        self.follow_bodies(on, state, &uids);
    }

    /// An item that changed nothing in the file (it failed there, or its
    /// change is below the geometric tolerance), which its definition does
    /// not reproduce: suppressed with that definition, else a placeholder,
    /// so that the design's bodies stay as the file's do.
    fn unchanged_in_file(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        before: Option<usize>,
        state: usize,
    ) -> bool {
        let shares = self.oracle.item_shares_operation(index);
        let note = if shares {
            FAILED_IN_FILE_SHARED.to_owned()
        } else if self.oracle.item_unchanged(index) {
            FAILED_IN_FILE.to_owned()
        } else if let Some(d) = before
            .filter(|&b| b < state)
            .and_then(|b| self.change_within_tolerance(b, state))
        {
            format!(
                "the file's history shows no change by it beyond the geometric tolerance \
                 ({d:.1e} mm), which its definition does not reproduce"
            )
        } else {
            return false;
        };
        let in_step = self.in_step(before);
        let kept = self.definition(at, index, item, before, in_step);
        // An extrusion whose tool an earlier one's holds (mitcad#2711).
        if !shares {
            let _ = self.unchanged.failed(index);
        }
        if !self.keep_suppressed(at, index, item, kept, &note) {
            self.note(at, Outcome::Skipped, note);
            self.placeholder(at);
        }
        true
    }

    /// The definition `kept` as a suppressed feature, unbuilt, with `note`;
    /// false where it is not one feature.
    fn keep_suppressed(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        kept: Option<Kept<K::Shape>>,
        note: &str,
    ) -> bool {
        let Some(c) = kept.filter(|k| k.made.is_empty()).and_then(|k| k.candidate) else {
            return false;
        };
        let [def] = c.defs.as_slice() else {
            return false;
        };
        let component = self.def_component(def);
        let Ok(def) = serde_json::from_value::<FeatureDef<ValueInput>>(def.clone()) else {
            return false;
        };
        let Ok(added) = self
            .doc
            .add_import_suppressed(&def, item.name(), note, Some(component))
        else {
            return false;
        };
        self.accept_unchecked(at, index, &[added.uid], &c, note);
        true
    }

    /// The definition of an item suppressed in the file that does not build
    /// here, as a suppressed feature (`suppressed.rs`).
    pub(crate) fn suppressed_kept(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        reason: &str,
    ) -> bool {
        if !self.options.preserve_history || halts(reason) || self.not_tried(index).is_some() {
            return false;
        }
        let start = self.oracle.cursor.filter(|_| self.oracle.enabled);
        let in_step = !self.oracle.enabled || self.in_step(start);
        let kept = self.definition(at, index, item, start, in_step);
        self.keep_suppressed(at, index, item, kept, SUPPRESSED_KEPT)
    }

    /// Why the bodies the file stores for the item are its translation: its
    /// own base feature, or bodies of a design that is not at hand.
    fn stored_in_file(&self, index: i64, item: &TimelineItem) -> Option<&'static str> {
        item.object_type()
            .and_then(crate::stored_as_base)
            .or_else(|| {
                self.pasted_from_elsewhere
                    .contains(&index)
                    .then_some(crate::FILE_PASTED_BODIES)
            })
            .or_else(|| {
                (item.object_type() == Some("DerivedContext")
                    && self.derive_documents_missing(item))
                .then_some(crate::FILE_DERIVED_NOT_FOUND)
            })
    }

    /// The bodies the item added between the states `before` and `after`,
    /// as base features: the file's own data, not a stand-in for a result.
    /// Only those, whatever else differs. False where there are none.
    fn bring_stored(&mut self, at: usize, before: Option<usize>, after: usize, note: &str) -> bool {
        let kernel = self.doc.kernel();
        let Ok(solids) = self.oracle.state(kernel, after).map(<[_]>::to_vec) else {
            return false;
        };
        let sheets = self
            .oracle
            .sheets(kernel, after)
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        let before = before.filter(|&b| b < after);
        let (was, were) = match before {
            Some(b) => (
                self.oracle.sigs(kernel, b),
                self.oracle
                    .sheets(kernel, b)
                    .map(<[_]>::to_vec)
                    .unwrap_or_default(),
            ),
            None => (Vec::new(), Vec::new()),
        };
        let sheets = self.design_sheets(sheets);
        let new = solids
            .iter()
            .filter(|(_, sig)| !was.iter().any(|w| w.same(sig)))
            .map(|(b, _)| b)
            .chain(
                sheets
                    .iter()
                    .filter(|(_, sig)| !were.iter().any(|(_, w)| w.same(sig)))
                    .map(|(b, _)| b),
            );
        let mut by_component: BTreeMap<ComponentUid, Vec<ImportBody<K::Shape>>> = BTreeMap::new();
        for body in new {
            by_component
                .entry(self.components.of_body(body.component))
                .or_default()
                .push(ImportBody {
                    name: body.name.clone(),
                    color: None,
                    shape: body.shape.clone(),
                    face_colors: Vec::new(),
                });
        }
        if by_component.is_empty() {
            return false;
        }
        let label = self.report.items[at].name.clone();
        let mut inputs: Vec<BaseInput<K::Shape>> = by_component
            .into_iter()
            .map(|(component, bodies)| BaseInput {
                source: Some(self.report.label.clone()),
                component: Some(component),
                ..BaseInput::new(bodies)
            })
            .collect();
        self.attach_cages(&mut inputs);
        inputs[0].name = Some(label.clone()).filter(|n| !n.trim().is_empty());
        let what = format!("Add {label}");
        let mut added = self.doc.add_base_features(&what, inputs.clone());
        if added.is_err() {
            // (The name is taken.)
            inputs[0].name = None;
            added = self.doc.add_base_features(&what, inputs);
        }
        let Ok(added) = added else {
            return false;
        };
        let uids: Vec<FeatureUid> = added.iter().map(|i| i.feature.uid).collect();
        self.report.items[at]
            .features
            .extend(uids.iter().map(ToString::to_string));
        self.note(at, Outcome::Parametric, note);
        self.report.items[at].input_provenance = Some(InputProvenance::Read);
        true
    }

    /// A sketch (`sketch`) or construction feature: its picks found on the
    /// stored bodies where the replay parted from the file.
    pub(crate) fn preserved_reference(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        sketch: bool,
    ) {
        let start = self.oracle.cursor.filter(|_| self.oracle.enabled);
        let parted = start.is_some()
            && !self.preserve.gaps.is_empty()
            && self.not_tried(index).is_none()
            && (!self.preserve.references.is_empty() || !self.in_step(start));
        if parted && self.reference_on_state(at, index, item, sketch, start) {
            return;
        }
        if sketch {
            self.sketch_item(at, index, item);
        } else {
            self.datum_item(at, index, item);
        }
        self.keep_place(at);
    }

    /// [`Importer::preserved_reference`] on the bodies of state `start`;
    /// false where it names none of them (it then comes in as always).
    fn reference_on_state(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        sketch: bool,
        start: Option<usize>,
    ) -> bool {
        type Reference = (FeatureUid, Option<SketchInfo>, Outcome, String);
        let mut run = |this: &mut Self| -> Option<Reference> {
            if sketch {
                let (uid, outcome, note) = this.import_sketch(index, item, None).ok()?;
                let info = this.sketches.get(&index).cloned()?;
                return Some((uid, Some(info), outcome, note));
            }
            this.datum_item(at, index, item);
            let (c, uids) = this.preserve.trial.as_ref()?.accepted.as_ref()?;
            let note = c.note.clone().unwrap_or_default();
            Some((*uids.last()?, None, Outcome::Parametric, note))
        };
        let Some((kept, (made, info, outcome, note))) = self.trial(at, item, start, &mut run)
        else {
            return false;
        };
        if !kept.mapped {
            return false;
        }
        let depth = self.doc.undo_depth();
        let Ok((uids, aliases)) = self.add_kept(&kept, item.name()) else {
            return false;
        };
        let Some(uid) = aliases.get(&made).copied() else {
            self.undo_to(depth);
            return false;
        };
        if let Some(c) = &kept.candidate {
            self.report.items[at].input_provenance = Some(c.input_provenance);
        }
        match info {
            Some(info) => {
                self.sketches.insert(index, SketchInfo { uid, ..info });
            }
            None => {
                self.features.insert(index, uid);
            }
        }
        self.adopt(index, uid);
        self.report.items[at]
            .features
            .extend(uids.iter().map(ToString::to_string));
        match self.error_of(&uids) {
            Some(e) => {
                let note = if note.is_empty() {
                    format!("{KEPT_FAILED}: {e}")
                } else {
                    format!("{KEPT_FAILED}: {e}; {note}")
                };
                self.note(at, Outcome::Failed, note);
                self.note_suppressed(at);
                self.preserve.gaps.push(uid);
                self.preserve.references.push((index, sketch));
            }
            None => self.note(at, outcome, note),
        }
        true
    }
}
