// SPDX-License-Identifier: MIT
//! The threads on the document's bodies for the `interference` query, the
//! cosmetic ones (mitcad#6575) and the modelled ones that may mate with
//! them (mitcad#6703): the `threads` query's ([`Document::threads_listed`],
//! `document/threads.rs`), and those of the designs linked and inserted
//! with options, which that query does not list since the bodies here are
//! the result of a timeline elsewhere:
//!
//! - a linked design's bodies record their threads when the design is read
//!   ([`LinkedThreads`] in `LinkedSource::threads`, beside the names of
//!   their faces), so that they are known without its file and are those of
//!   the bodies it gave. A design that links others records theirs with its
//!   own;
//! - the design of a derived part (a library part, a linked design with
//!   options) is kept in the document: it is evaluated as the part
//!   evaluates it, in the part's row and values, and its threads are read.
//!   Once per design, row and values while the document is open.
//!
//! A modelled thread is measured as its feature made it, copies of it moved
//! from there, and followed to where it is now; `document/thread_ends.rs`
//! then tells how far each thread reaches at its ends.
//!
//! A thread of a design elsewhere is also on the copies of its faces that a
//! pattern, a mirror, a Derive or a copying Move here made (mitcad#6615,
//! [`CopiedFaces`]): it goes with each copy from the body it was copied
//! from, and is followed from there as the original is, modelled and
//! tapering ones alike.
//!
//! A thread that cannot be found again on its body, or on a copy of it, is
//! told as a [`ThreadProblem`] of that body, never left out in silence.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::thread_ends::{cut_short, is_piece_of, names_on, pieces_on, settle};
use super::threads::{Listing, UNSCALED, carries, groove_names, taper_cone, unsplit};
use super::{DocState, Document};
use crate::FeatureStatus;
use crate::copied_faces::{self, copied, same_face};
use crate::features::base::BaseBody;
use crate::features::derived_part::DerivedPartDef;
use crate::features::gear::Bore;
use crate::features::pattern::repeated;
use crate::features::{
    BaseDef, FeatureDef, FeatureEntry, PatternObjects, ThreadStandard, thread_table,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{ConeFace, Cylinder, Kernel};
use crate::recompute::{ChangeHead, Recomputed};
use crate::thread_mates::{ModeledProfile, ResolvedThread, ThreadProblem};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, distance, dot, sub, unit};

/// The threads a linked design's body records (mitcad#6575), in the
/// coordinates of the body as it came in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedThreads {
    /// What the record tells: [`LinkedThreads::REVISION`] when it was made;
    /// 0 for one of the cosmetic threads alone, before the modelled ones
    /// and the cones at the ends were read (mitcad#6703); 1 for one without
    /// the threads on that design's copies of bodies it links
    /// (mitcad#6615).
    #[serde(default, skip_serializing_if = "is_first")]
    pub revision: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cosmetic: Vec<ResolvedThread>,
    /// Why others of its threads are not known.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub problems: BTreeSet<ThreadProblem>,
    /// The modelled threads, which mate with cosmetic ones only
    /// (mitcad#6703).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modeled: Vec<ResolvedThread>,
    /// Why others of the modelled threads are not known.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub modeled_problems: BTreeSet<ThreadProblem>,
}

fn is_first(revision: &u32) -> bool {
    *revision == 0
}

impl LinkedThreads {
    pub const REVISION: u32 = 2;

    /// Whether the record tells all that is asked of it now; an older one
    /// is made again when the design is next read.
    pub fn is_current(&self) -> bool {
        self.revision >= Self::REVISION
    }

    fn thread(&mut self, thread: ResolvedThread) {
        if thread.modeled.is_some() {
            self.modeled.push(thread);
        } else {
            self.cosmetic.push(thread);
        }
    }

    fn problem(&mut self, problem: ThreadProblem, modeled: bool) {
        if modeled {
            self.modeled_problems.insert(problem);
        } else {
            self.problems.insert(problem);
        }
    }

    fn threads(&self) -> impl Iterator<Item = &ResolvedThread> {
        self.cosmetic.iter().chain(&self.modeled)
    }

    /// The problems, each with whether it is of a modelled thread.
    fn all_problems(&self) -> impl Iterator<Item = (ThreadProblem, bool)> + '_ {
        let of = |modeled: bool| move |problem: &ThreadProblem| (*problem, modeled);
        self.problems
            .iter()
            .map(of(false))
            .chain(self.modeled_problems.iter().map(of(true)))
    }
}

/// The threads of a document's bodies.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BodyThreads(BTreeMap<BodyUid, LinkedThreads>);

impl BodyThreads {
    /// The threads of a body, cosmetic and modelled, each in the body's
    /// coordinates.
    pub fn of(&self, body: BodyUid) -> impl Iterator<Item = &ResolvedThread> {
        self.0
            .get(&body)
            .into_iter()
            .flat_map(LinkedThreads::threads)
    }

    /// Why others of the body's cosmetic threads are not known.
    pub fn problems(&self, body: BodyUid) -> impl Iterator<Item = ThreadProblem> + '_ {
        self.0
            .get(&body)
            .into_iter()
            .flat_map(|known| known.problems.iter().copied())
    }

    /// Why others of the body's modelled threads are not known
    /// (mitcad#6703): it matters only beside a cosmetic thread.
    pub fn modeled_problems(&self, body: BodyUid) -> impl Iterator<Item = ThreadProblem> + '_ {
        self.0
            .get(&body)
            .into_iter()
            .flat_map(|known| known.modeled_problems.iter().copied())
    }

    fn thread(&mut self, body: BodyUid, thread: ResolvedThread) {
        self.0.entry(body).or_default().thread(thread);
    }

    fn problem(&mut self, body: BodyUid, problem: ThreadProblem, modeled: bool) {
        self.0.entry(body).or_default().problem(problem, modeled);
    }

    /// What the body `body` records of its threads where a design links it:
    /// each moved by the placement it comes in at, its faces by their
    /// places in the face order `names` (the names of each face).
    pub(super) fn recorded(
        &self,
        body: BodyUid,
        transform: &Transform,
        names: &[Vec<String>],
    ) -> LinkedThreads {
        let mut recorded = LinkedThreads {
            revision: LinkedThreads::REVISION,
            ..LinkedThreads::default()
        };
        let Some(known) = self.0.get(&body) else {
            return recorded;
        };
        recorded.problems.clone_from(&known.problems);
        recorded
            .modeled_problems
            .clone_from(&known.modeled_problems);
        if known.threads().next().is_none() {
            return recorded;
        }
        // Each face's names.
        let faces: Vec<(u32, FaceName)> = names
            .iter()
            .zip(0u32..)
            .flat_map(|(of_face, place)| of_face.iter().map(move |name| (place, name)))
            .filter_map(|(place, name)| Some((place, name.parse::<FaceName>().ok()?)))
            .collect();
        for thread in known.threads() {
            let Some(mut placed) = thread.placed(transform) else {
                recorded.problem(ThreadProblem::Scaled, thread.modeled.is_some());
                continue;
            };
            let places = |on: &[FaceName]| {
                let mut places: Vec<u32> = faces
                    .iter()
                    .filter(|(_, name)| on.iter().any(|on| is_piece_of(name, on)))
                    .map(|(place, _)| *place)
                    .collect();
                places.dedup();
                places
            };
            placed.faces = places(&thread.on);
            placed.grooves = places(&thread.on_grooves);
            placed.on = Vec::new();
            placed.on_grooves = Vec::new();
            recorded.thread(placed);
        }
        recorded
    }
}

/// The threads of derived parts' designs, by the design, its row and its
/// values: a side cache of the document.
#[derive(Default)]
struct PartThreads(Mutex<HashMap<String, Arc<PartRead>>>);

/// The threads of a design read for a derived part, by the body they are on
/// as the part records it (`Instance::source_key`); None where it could not
/// be read.
type PartRead = Option<BTreeMap<String, LinkedThreads>>;

/// The features whose copies took a face to a copy of it, the outermost
/// first, each with the copy's role (`inst<k>`, `copy<cell>`): the wrappers
/// in the copy's name.
type CopyPath = Vec<Copier>;

/// A feature that copied a face and the copy's role.
type Copier = (FeatureUid, String);

/// A copy of a face on a body.
struct CopiedFace {
    body: BodyUid,
    path: CopyPath,
    /// It is on the body now; else its copier left it there and a feature
    /// after that took it away.
    there: bool,
}

/// What features here copied onto the bodies asked for (mitcad#6615), read
/// once for all the threads of a call.
#[derive(Default)]
struct CopiedFaces {
    /// The copies on them, by the face they are copies of.
    faces: HashMap<FaceName, Vec<CopiedFace>>,
    /// The bodies each is a copy of: a copy of a copy its source's too.
    sources: BTreeMap<BodyUid, Vec<BodyUid>>,
    /// The faces Thread features here thread themselves, each with the
    /// feature: a copy among them has that thread, not its original's too,
    /// and so have the copies of that copy that carry it (mitcad#6635).
    threaded: Vec<(BodyUid, FaceName, FeatureUid)>,
}

impl CopiedFaces {
    /// The bodies of `wanted` that a problem of the body `body` counts for:
    /// the body, its copies, and those with a copy of a face `of` takes.
    fn bodies_with(
        &self,
        body: BodyUid,
        wanted: &BTreeSet<BodyUid>,
        of: &dyn Fn(&FaceName) -> bool,
    ) -> BTreeSet<BodyUid> {
        let copies = self
            .sources
            .iter()
            .filter(|(_, sources)| sources.contains(&body))
            .map(|(copy, _)| *copy);
        let joined = self
            .faces
            .iter()
            .filter(|(face, _)| of(face))
            .flat_map(|(_, copies)| copies.iter().filter(|copy| copy.there))
            .map(|copy| copy.body);
        let itself = wanted.get(&body).copied();
        copies.chain(joined).chain(itself).collect()
    }
}

/// Where a pattern or a mirror took what it copied from.
enum TakenFrom {
    /// As the pattern in it made it (a pattern of patterns).
    Copier,
    /// One of these bodies as it was before the feature.
    Before(FeatureUid, Vec<BodyUid>),
}

impl<K: Kernel> Document<K> {
    /// The threads of the bodies `wanted`, cosmetic and modelled, those of
    /// linked designs and of parts made with options with them. A machined
    /// occurrence's piece has the threads of the body it stands for.
    pub fn mating_threads_on(&self, wanted: &BTreeSet<BodyUid>) -> BodyThreads {
        self.machined_threads(wanted, |bodies| self.threads_of_bodies(bodies))
    }

    /// [`Document::mating_threads_on`] of the designs linked and the parts
    /// made with options alone, without the document's own (mitcad#6716).
    pub(super) fn linked_threads_on(&self, wanted: &BTreeSet<BodyUid>) -> BodyThreads {
        self.machined_threads(wanted, |bodies| {
            let mut found = BodyThreads::default();
            self.threads_made_elsewhere(bodies, &mut found);
            found
        })
    }

    /// The threads `read` finds on the bodies the `wanted` ones stand for.
    fn machined_threads(
        &self,
        wanted: &BTreeSet<BodyUid>,
        read: impl Fn(&BTreeSet<BodyUid>) -> BodyThreads,
    ) -> BodyThreads {
        if wanted.is_empty() {
            return BodyThreads::default();
        }
        let machined = self.machined_occurrences();
        let source = |body: BodyUid| machined.replaced_by(body).unwrap_or(body);
        let mut found = read(&wanted.iter().map(|b| source(*b)).collect());
        for piece in wanted {
            let of = source(*piece);
            if of != *piece
                && let Some(known) = found.0.get(&of).cloned()
            {
                found.0.insert(*piece, known);
            }
        }
        found
    }

    fn threads_of_bodies(&self, wanted: &BTreeSet<BodyUid>) -> BodyThreads {
        let mut found = BodyThreads::default();
        if !self.state.features.iter().any(|entry| may_thread(entry)) {
            return found;
        }
        // The document's own.
        let listing = Listing {
            cosmetic: false,
            reach: true,
        };
        let mut missed = Vec::new();
        for thread in self.threads_listed(listing, &mut missed) {
            let Some(body) = thread["body"]
                .as_str()
                .and_then(|text| text.parse::<BodyUid>().ok())
                .filter(|body| wanted.contains(body))
            else {
                continue;
            };
            let modeled = thread["modeled"] == true;
            let Some(mut read) = resolved(&thread) else {
                found.problem(body, lost(modeled), modeled);
                continue;
            };
            let placed_by = thread["placed_by"]
                .as_str()
                .and_then(|text| text.parse::<FeatureUid>().ok());
            if let Some(by) = placed_by {
                // A modelled one: from where it was made to where it is.
                self.found_again(by, body, read, &mut found);
            } else if let Some(shape) = self.body_shape(body) {
                settle(&self.kernel, shape, &mut read);
                found.thread(body, read);
            }
        }
        for miss in missed.iter().filter(|miss| wanted.contains(&miss.body)) {
            let problem = if miss.resized {
                ThreadProblem::Resized
            } else {
                lost(miss.modeled)
            };
            found.problem(miss.body, problem, miss.modeled);
        }
        for entry in self.features() {
            // A thread that failed: its body stands without it.
            if let (FeatureDef::Thread(def), Some(FeatureStatus::Failed(_))) =
                (&entry.def, self.status(entry.uid))
            {
                for face in def.faces.iter().filter(|face| wanted.contains(&face.body)) {
                    found.problem(face.body, ThreadProblem::Failed, def.modeled);
                }
            }
        }
        self.threads_made_elsewhere(wanted, &mut found);
        found
    }

    /// The threads of the designs linked and of the parts made with options,
    /// on their bodies and on the copies of them.
    fn threads_made_elsewhere(&self, wanted: &BTreeSet<BodyUid>, found: &mut BodyThreads) {
        let elsewhere = |entry: &FeatureEntry| match &entry.def {
            FeatureDef::Base(def) => def.bodies.iter().any(|body| body.source.is_some()),
            FeatureDef::DerivedPart(_) => true,
            _ => false,
        };
        if !self.features().any(elsewhere) {
            return;
        }
        let copied = self.copied_faces_on(wanted);
        for entry in self.features() {
            match (&entry.def, self.status(entry.uid)) {
                (FeatureDef::Base(def), Some(FeatureStatus::Ok)) => {
                    self.linked_threads(entry, def, wanted, &copied, found);
                }
                (FeatureDef::DerivedPart(def), Some(FeatureStatus::Ok)) => {
                    self.part_threads(entry, def, wanted, &copied, found);
                }
                _ => {}
            }
        }
    }

    /// What features here copied of faces onto the bodies `wanted`, and of
    /// which bodies those are copies.
    fn copied_faces_on(&self, wanted: &BTreeSet<BodyUid>) -> CopiedFaces {
        let mut copied = CopiedFaces::default();
        let ok = |entry: &&FeatureEntry| self.status(entry.uid) == Some(&FeatureStatus::Ok);
        let copiers: BTreeSet<FeatureUid> = self
            .features()
            .filter(ok)
            .filter(|entry| is_copier(&entry.def))
            .map(|entry| entry.uid)
            .collect();
        if copiers.is_empty() {
            return copied;
        }
        for entry in self.features().filter(ok) {
            if let FeatureDef::Thread(def) = &entry.def {
                let faces = def.faces.iter();
                copied
                    .threaded
                    .extend(faces.map(|face| (face.body, unsplit(&face.face), entry.uid)));
            }
        }
        for body in wanted {
            if let Some(shape) = self.body_shape(*body) {
                self.add_copies(*body, shape, true, &mut copied);
            }
        }
        // The copies as their copiers left them, where a later feature
        // changed the body.
        let last = self.body_last_features();
        for uid in &copiers {
            let Some(output) = self.feature_result(*uid).and_then(|r| r.output.as_ref()) else {
                continue;
            };
            for head in output.changes.heads() {
                if let ChangeHead::Set(body, _) = head
                    && wanted.contains(body)
                    && last.get(body).is_some_and(|last| last != uid)
                    && let Some(shape) = self.body_after(*uid, *body)
                {
                    self.add_copies(*body, shape, false, &mut copied);
                }
            }
        }
        for body in wanted {
            let mut sources = Vec::new();
            let mut at = *body;
            while let Some(source) = self
                .copied_body(at)
                .filter(|source| source != body && !sources.contains(source))
            {
                sources.push(source);
                at = source;
            }
            if !sources.is_empty() {
                copied.sources.insert(*body, sources);
            }
        }
        copied
    }

    /// Adds the copied faces on `shape`, the body `body` as it is `there`
    /// now or as a copier left it.
    fn add_copies(&self, body: BodyUid, shape: &K::Shape, there: bool, copied: &mut CopiedFaces) {
        for (original, path) in copies_on(&self.kernel, shape) {
            let copy = CopiedFace { body, path, there };
            copied.faces.entry(original).or_default().push(copy);
        }
    }

    /// The body `body` was made as a copy of; None for any other body (a
    /// piece of a split one too).
    fn copied_body(&self, body: BodyUid) -> Option<BodyUid> {
        match &self.feature(body.feature)?.def {
            FeatureDef::Derive(def) => def.bodies.get(body.index as usize).copied(),
            def if is_copier(def) => self.made_from(body),
            _ => None,
        }
    }

    /// The threads the bodies of the linked base feature `entry` record, on
    /// them and on their copies.
    fn linked_threads(
        &self,
        entry: &FeatureEntry,
        def: &BaseDef,
        wanted: &BTreeSet<BodyUid>,
        copied: &CopiedFaces,
        found: &mut BodyThreads,
    ) {
        if def.bodies.iter().all(|body| body.source.is_none()) {
            return;
        }
        let numbered = self.numbered_bodies(entry.uid, &def.bodies);
        for (body, i) in numbered.iter().zip(0u32..) {
            let uid = def.body_uid(entry.uid, i);
            let Some(source) = body.source.as_ref() else {
                continue;
            };
            // Its faces: from its first one to the next body's.
            let next = numbered
                .iter()
                .filter_map(|other| other.first_face)
                .filter(|first| Some(*first) > body.first_face)
                .min();
            let its_face = |face: &FaceName| {
                let Some(RoleKey::Index(number)) = face.key else {
                    return false;
                };
                face.feature == entry.uid
                    && body.first_face.is_some_and(|first| number >= first)
                    && next.is_none_or(|next| number < next)
            };
            let bodies = copied.bodies_with(uid, wanted, &its_face);
            if bodies.is_empty() && copied.faces.is_empty() {
                continue;
            }
            let known = source
                .threads
                .as_ref()
                .filter(|threads| threads.is_current());
            let Some(threads) = known else {
                for on in bodies {
                    found.problem(on, ThreadProblem::NotRead, false);
                }
                continue;
            };
            for on in bodies {
                for (problem, modeled) in threads.all_problems() {
                    found.problem(on, problem, modeled);
                }
            }
            for thread in threads.threads() {
                let faces = here(entry.uid, body, &thread.faces);
                let grooves = here(entry.uid, body, &thread.grooves);
                let thread = named(thread, faces, grooves);
                self.found_on_copies(entry.uid, uid, &thread, copied, found);
                if wanted.contains(&uid) {
                    self.found_again(entry.uid, uid, thread, found);
                }
            }
        }
    }

    /// The threads of the derived part `entry`, its design's, on its bodies
    /// and on their copies.
    fn part_threads(
        &self,
        entry: &FeatureEntry,
        def: &DerivedPartDef,
        wanted: &BTreeSet<BodyUid>,
        copied: &CopiedFaces,
        found: &mut BodyThreads,
    ) {
        let made: &[String] = self
            .feature_result(entry.uid)
            .and_then(|result| result.output.as_deref())
            .map_or(&[], |output| &output.extras.source_bodies);
        let bodies: BTreeSet<BodyUid> = made
            .iter()
            .zip(0u32..)
            .map(|(_, i)| BodyUid::new(entry.uid, i))
            .chain(wanted.iter().copied().filter(|b| b.feature == entry.uid))
            .collect();
        let its_face = |face: &FaceName| face.feature == entry.uid;
        let with_part: BTreeSet<BodyUid> = bodies
            .iter()
            .flat_map(|uid| copied.bodies_with(*uid, wanted, &its_face))
            .collect();
        if with_part.is_empty() {
            return;
        }
        let read = self.part_read(entry.uid, def);
        let Some(read) = read.as_ref() else {
            for on in with_part {
                found.problem(on, ThreadProblem::PartNotRead, false);
            }
            return;
        };
        let here = |on: &[FaceName]| -> Vec<FaceName> {
            on.iter()
                .map(|on| {
                    FaceName::new(entry.uid, "part", Some(RoleKey::Face(Box::new(on.clone()))))
                })
                .collect()
        };
        for uid in bodies {
            let Some(threads) = made
                .get(uid.index as usize)
                .and_then(|source| read.get(source))
            else {
                continue;
            };
            for on in copied.bodies_with(uid, wanted, &|_: &FaceName| false) {
                for (problem, modeled) in threads.all_problems() {
                    found.problem(on, problem, modeled);
                }
            }
            for thread in threads.threads() {
                let thread = named(thread, here(&thread.on), here(&thread.on_grooves));
                self.found_on_copies(entry.uid, uid, &thread, copied, found);
                if wanted.contains(&uid) {
                    self.found_again(entry.uid, uid, thread, found);
                }
            }
        }
    }

    /// The threads of a derived part's design in the part's row and values,
    /// read once.
    fn part_read(&self, part: FeatureUid, def: &DerivedPartDef) -> Arc<PartRead> {
        let (values, pinned) = crate::part_options::part_values(def, self.parameters(), part);
        let Some(source) = self.state.library_sources.get(def.source) else {
            return Arc::new(None);
        };
        let Some(version) = source.version() else {
            return Arc::new(None);
        };
        // (A bound value that breaks a rule fails the part, which has then
        // no bodies to ask for.)
        let modeled = def.modeled_threads;
        let key = format!(
            "{version:x} {:?} {values:?} {pinned:?} {modeled}",
            def.config
        );
        let cache = self.side_cache::<PartThreads>();
        let kept = |kept: &Mutex<HashMap<String, Arc<PartRead>>>| {
            kept.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&key)
                .cloned()
        };
        if let Some(read) = kept(&cache.0) {
            return read;
        }
        let read = crate::part_options::configure(source, def.config.as_deref(), &values, &pinned)
            .ok()
            .and_then(|configured| {
                let state = configured.state;
                if !state.features.iter().any(|entry| may_thread(entry)) {
                    return Some(BTreeMap::new());
                }
                let label = source.label();
                // With its threads modeled (mitcad#6716): those that stayed
                // cosmetic.
                let state = self
                    .with_modeled_threads(&state, modeled, &label, &mut Vec::new())
                    .ok()?
                    .unwrap_or(state);
                let result = self.recompute_linked(&state, &label).ok()?;
                self.placed_threads(&state, &result)
            });
        let read = Arc::new(read);
        // A read a cancel stopped is asked for again.
        if !self.monitor().is_some_and(|m| m.is_cancelled()) {
            cache
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(key, Arc::clone(&read));
        }
        read
    }

    /// The threads of the bodies of the design `state`, evaluated as
    /// `result`, each body where its root places it, by the body as a
    /// derived part records it.
    fn placed_threads(
        &self,
        state: &DocState,
        result: &Recomputed<K::Shape>,
    ) -> Option<BTreeMap<String, LinkedThreads>> {
        let design = self.design_read(state, result)?;
        let bodies = result.bodies.keys().copied().collect();
        let threads = design.threads_of_bodies(&bodies);
        let mut placed = BTreeMap::new();
        for instance in design.instances() {
            let mut key: Vec<String> = instance.path.iter().map(ToString::to_string).collect();
            key.push(instance.body.to_string());
            let mut there = LinkedThreads {
                problems: threads.problems(instance.body).collect(),
                modeled_problems: threads.modeled_problems(instance.body).collect(),
                ..LinkedThreads::default()
            };
            for thread in threads.of(instance.body) {
                match thread.placed(&instance.transform) {
                    Some(thread) => there.thread(thread),
                    None => there.problem(ThreadProblem::Scaled, thread.modeled.is_some()),
                }
            }
            placed.insert(key.join("/"), there);
        }
        Some(placed)
    }

    /// The threads of a linked design just read, by its bodies, for its
    /// bodies' records; none known where the kernel cannot take the design
    /// up beside this one.
    pub(super) fn design_threads(
        &self,
        state: &DocState,
        result: &Recomputed<K::Shape>,
    ) -> BodyThreads {
        if !state.features.iter().any(|entry| may_thread(entry)) {
            return BodyThreads::default();
        }
        let bodies: BTreeSet<BodyUid> = result.bodies.keys().copied().collect();
        match self.design_read(state, result) {
            Some(design) => design.threads_of_bodies(&bodies),
            None => {
                let mut unknown = BodyThreads::default();
                for body in bodies {
                    unknown.problem(body, ThreadProblem::NotRead, false);
                }
                unknown
            }
        }
    }

    /// Another design, evaluated as `result`, as a document of its own to
    /// ask.
    fn design_read(&self, state: &DocState, result: &Recomputed<K::Shape>) -> Option<Document<K>> {
        let mut design = Document::from_state(self.kernel.fork()?, state.clone());
        design.result = result.fork();
        design.cache.store = self.cache.store.clone();
        design.monitor = self.monitor.clone();
        Some(design)
    }

    /// Takes a thread the body `body` had as `feature` made it (a design
    /// elsewhere gave it, or a modelled thread's own feature), where its
    /// faces and the faces of its grooves are now: a feature after it may
    /// have moved the body, cut the thread short or taken it away.
    fn found_again(
        &self,
        feature: FeatureUid,
        body: BodyUid,
        mut thread: ResolvedThread,
        found: &mut BodyThreads,
    ) {
        let kernel = &self.kernel;
        let modeled = thread.modeled.is_some();
        let on = faces_of(&thread);
        let Some(shape) = self.body_shape(body) else {
            found.problem(body, lost(modeled), modeled);
            return;
        };
        if !on.is_empty() {
            let gone = !is_there(kernel, shape, &on)
                || self.as_made(feature, body, &on).is_some_and(|made| {
                    carried_over(kernel, (made, shape), &mut thread) == Some(false)
                });
            if gone {
                found.problem(body, lost(modeled), modeled);
                return;
            }
        }
        settle(kernel, shape, &mut thread);
        found.thread(body, thread);
    }

    /// The body `body` as `feature` left it, with one of the faces `on`; the
    /// one it was then, where it has been split or joined since.
    fn as_made(&self, feature: FeatureUid, body: BodyUid, on: &[FaceName]) -> Option<&K::Shape> {
        std::iter::once(body)
            .chain(self.bodies_set_by(feature))
            .filter_map(|uid| self.body_after(feature, uid))
            .find(|made| is_there(&self.kernel, made, on))
    }

    /// Takes a thread a design elsewhere gave the body `body` as `feature`
    /// made it onto each copy of its faces that features here made
    /// (mitcad#6615): on a body of its own, on one it was joined to, and a
    /// copy of a copy.
    fn found_on_copies(
        &self,
        feature: FeatureUid,
        body: BodyUid,
        thread: &ResolvedThread,
        copied: &CopiedFaces,
        found: &mut BodyThreads,
    ) {
        let modeled = thread.modeled.is_some();
        let faces: Vec<FaceName> = faces_of(thread).iter().map(unsplit).collect();
        // Each copy once, however many faces it has.
        let mut copies: BTreeMap<(BodyUid, &CopyPath), bool> = BTreeMap::new();
        for copy in faces.iter().filter_map(|f| copied.faces.get(f)).flatten() {
            *copies.entry((copy.body, &copy.path)).or_default() |= copy.there;
        }
        // A copy of the body without any of them.
        for (copy, sources) in &copied.sources {
            if sources.contains(&body) && !copies.keys().any(|(on, _)| on == copy) {
                found.problem(*copy, lost(modeled), modeled);
            }
        }
        for ((on, path), there) in copies {
            if self.threaded_here(on, &faces, path, copied) {
                continue;
            }
            let placed = if there {
                self.on_copy((feature, body), thread, on, path)
            } else {
                Err(lost(modeled))
            };
            match placed {
                Ok(thread) => found.thread(on, thread),
                Err(problem) => found.problem(on, problem, modeled),
            }
        }
    }

    /// Whether a Thread feature here threads the copy `path` of `faces` on
    /// the body `on`: the copy itself, or one on the way to it whose thread
    /// the copies of that carry.
    fn threaded_here(
        &self,
        on: BodyUid,
        faces: &[FaceName],
        path: &[Copier],
        copied: &CopiedFaces,
    ) -> bool {
        faces.iter().any(|face| {
            let copy = copy_at(face, path);
            copied
                .threaded
                .iter()
                .any(|(body, own, _)| *body == on && same_face(own, &copy))
                || copied_faces::between(&copy, face).iter().any(|(way, by)| {
                    copied.threaded.iter().any(|(_, own, thread)| {
                        same_face(own, way) && by.iter().all(|c| carries(self, *c, *thread))
                    })
                })
        })
    }

    /// A thread that `feature` gave a body here, on the copy `path` of its
    /// faces on the body `body`: from each body to the copy of it, and
    /// between the copiers and to where the copy is now followed as any
    /// thread is. A mirrored copy keeps the hand, as the design's own
    /// threads' do.
    fn on_copy(
        &self,
        (feature, original): (FeatureUid, BodyUid),
        thread: &ResolvedThread,
        body: BodyUid,
        path: &[Copier],
    ) -> Result<ResolvedThread, ThreadProblem> {
        let kernel = &self.kernel;
        let modeled = thread.modeled.is_some();
        let gone = lost(modeled);
        // Its size is then not the thread's any more, as a scaled body's.
        let scaled = path.iter().any(|(copier, role)| {
            self.copy_scale(*copier, role)
                .is_some_and(|factor| (factor - 1.0).abs() > UNSCALED)
        });
        if scaled {
            return Err(if modeled {
                ThreadProblem::Resized
            } else {
                ThreadProblem::Scaled
            });
        }
        let mut thread = thread.clone();
        let mut shape = self
            .as_made(feature, original, &faces_of(&thread))
            .ok_or(gone)?;
        let mut inner = None;
        for by in path.iter().rev() {
            let on = faces_of(&thread);
            // To the body the copier took, if that is known: its transform
            // is from there.
            let from = match self.taken_from(by.0, inner) {
                Some(TakenFrom::Copier) => Some(shape),
                Some(TakenFrom::Before(before, bodies)) => bodies
                    .iter()
                    .filter_map(|taken| self.body_before(before, *taken))
                    .find(|taken| is_there(kernel, taken, &on)),
                None => None,
            };
            if let Some(from) = from {
                if !std::ptr::eq(from, shape)
                    && carried_over(kernel, (shape, from), &mut thread) != Some(true)
                {
                    return Err(gone);
                }
                shape = from;
            }
            let copy = self.as_made(by.0, body, &copies_of(&on, by)).ok_or(gone)?;
            let image = from
                .and_then(|_| self.copy_element(by.0, &by.1))
                .map(|(_, transform, _)| transform);
            if !copied_over(kernel, (shape, copy), by, image, &mut thread) {
                return Err(gone);
            }
            shape = copy;
            inner = Some(by.0);
        }
        let now = self.body_shape(body).ok_or(gone)?;
        if !is_there(kernel, now, &faces_of(&thread))
            || carried_over(kernel, (shape, now), &mut thread) != Some(true)
        {
            return Err(gone);
        }
        settle(kernel, now, &mut thread);
        Ok(thread)
    }

    /// Where `copier` took what it copied from, which the feature `inner`
    /// made as a copy when given. None where it copied no body or face (a
    /// feature's tool, cut or joined again).
    fn taken_from(&self, copier: FeatureUid, inner: Option<FeatureUid>) -> Option<TakenFrom> {
        let def = &self.feature(copier)?.def;
        match def {
            FeatureDef::Derive(def) => {
                return Some(TakenFrom::Before(copier, def.bodies.clone()));
            }
            FeatureDef::Move(def) if def.copy => {
                return Some(TakenFrom::Before(copier, def.bodies.clone()));
            }
            _ => {}
        }
        match repeated(def)?.0 {
            PatternObjects::Bodies { bodies } => Some(TakenFrom::Before(copier, bodies.clone())),
            PatternObjects::Faces { body, .. } => Some(TakenFrom::Before(copier, vec![*body])),
            // A pattern of patterns copies the originals as the pattern in
            // it took them, and its copies as it made them.
            PatternObjects::Features { features } => features.iter().find_map(|feature| {
                if inner == Some(*feature) {
                    Some(TakenFrom::Copier)
                } else {
                    self.taken_from(*feature, inner)
                }
            }),
            PatternObjects::Components { .. } => None,
        }
    }
}

/// Whether a feature makes copies of bodies or faces, named
/// `<feature>:inst<k>(<face>)`: a pattern, a mirror, a Derive (a mirrored
/// component's bodies) or a Move that copies.
fn is_copier(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::Derive(_) => true,
        FeatureDef::Move(def) => def.copy,
        def => repeated(def).is_some(),
    }
}

/// The copied faces on a shape, each once whatever pieces a split made of
/// it: the face it is a copy of and the copies that led to it.
fn copies_on<K: Kernel>(kernel: &K, shape: &K::Shape) -> HashSet<(FaceName, CopyPath)> {
    names_on(kernel, shape)
        .iter()
        .filter(|face| copied(face).is_some())
        .map(|face| path_of(&unsplit(face)))
        .collect()
}

/// The face `copy` is a copy of, through copies of copies, and the copies
/// that led to it.
fn path_of(copy: &FaceName) -> (FaceName, CopyPath) {
    let mut path = Vec::new();
    let mut face = copy;
    while let Some(inner) = copied(face) {
        path.push((face.feature, face.role.clone()));
        face = inner;
    }
    (face.clone(), path)
}

/// The name of the copy of `face` that `by` made.
fn copy_of(face: &FaceName, (feature, role): &Copier) -> FaceName {
    FaceName::new(*feature, role, Some(RoleKey::Face(Box::new(face.clone()))))
}

/// The names of the copies of `faces` that `by` made.
fn copies_of(faces: &[FaceName], by: &Copier) -> Vec<FaceName> {
    faces.iter().map(|face| copy_of(face, by)).collect()
}

/// The name of the copy `path` of `face`.
fn copy_at(face: &FaceName, path: &[Copier]) -> FaceName {
    path.iter()
        .rev()
        .fold(face.clone(), |face, by| copy_of(&face, by))
}

/// The thread of a design elsewhere with its faces and its grooves' as they
/// are named here.
fn named(thread: &ResolvedThread, on: Vec<FaceName>, on_grooves: Vec<FaceName>) -> ResolvedThread {
    ResolvedThread {
        faces: Vec::new(),
        grooves: Vec::new(),
        on,
        on_grooves,
        ..thread.clone()
    }
}

/// The names of a thread's faces, its grooves' with them.
fn faces_of(thread: &ResolvedThread) -> Vec<FaceName> {
    thread
        .on
        .iter()
        .chain(&thread.on_grooves)
        .cloned()
        .collect()
}

/// Whether one of the faces `on`, or a piece of one, is on the shape.
fn is_there<K: Kernel>(kernel: &K, shape: &K::Shape, on: &[FaceName]) -> bool {
    on.iter()
        .any(|face| kernel.count_faces(shape, face).is_ok_and(|n| n > 0))
        || !pieces_on(kernel, shape, on).is_empty()
}

/// Takes a thread with its face from a body `made` to what features made of
/// it, `now`, the faces of the same names: moved with it, or in its place
/// and cut short with it. False when the face is another one now; None
/// where its two places cannot be compared.
fn carried_over<K: Kernel>(
    kernel: &K,
    (made, now): (&K::Shape, &K::Shape),
    thread: &mut ResolvedThread,
) -> Option<bool> {
    let on = faces_of(thread);
    let walls = if thread.modeled.is_some() {
        same_cylinder(kernel, (made, now), &thread.on, &on)
            .map(|(was, is)| (Wall::Cylinder(was), Wall::Cylinder(is)))
    } else {
        let wall = |shape| wall_on(kernel, shape, &on).flatten();
        wall(made).zip(wall(now))
    };
    let (was, is) = walls?;
    if !followed(thread, &was, &is) {
        return Some(false);
    }
    if thread.modeled.is_none()
        && matches!((&was, &is), (Wall::Cylinder(was), Wall::Cylinder(is)) if is_still(was, is))
    {
        let faces = thread.on.clone();
        cut_short(kernel, (made, now), &faces, thread);
    }
    Some(true)
}

/// Takes a thread from a body to the copy of it `by` made, by the copier's
/// transform `image` where it is known, else with its face, which was then
/// copied whole (mitcad#6615). False when the copy's face is not where that
/// puts it, or cannot be measured.
fn copied_over<K: Kernel>(
    kernel: &K,
    (body, copy): (&K::Shape, &K::Shape),
    by: &Copier,
    image: Option<&Transform>,
    thread: &mut ResolvedThread,
) -> bool {
    let Some((was, is)) = copied_walls(kernel, (body, copy), &faces_of(thread), by) else {
        return false;
    };
    match image {
        Some(image) => {
            let Some(placed) = thread.placed(image) else {
                return false;
            };
            if !was.moved(image).is_in_line(&is) {
                return false;
            }
            *thread = placed;
        }
        None => {
            if !was.is_as_large(&is) || !followed(thread, &was, &is) {
                return false;
            }
        }
    }
    thread.on = copies_of(&thread.on, by);
    thread.on_grooves = copies_of(&thread.on_grooves, by);
    true
}

/// What one of the faces `on` of a body lies on, and what its copy by `by`
/// lies on.
fn copied_walls<K: Kernel>(
    kernel: &K,
    (body, copy): (&K::Shape, &K::Shape),
    on: &[FaceName],
    by: &Copier,
) -> Option<(Wall, Wall)> {
    let copies = pieces_on(kernel, copy, &copies_of(on, by));
    pieces_on(kernel, body, on).iter().find_map(|face| {
        let named = copy_of(face, by);
        let is = copies
            .iter()
            .filter(|copy| is_piece_of(copy, &named))
            .find_map(|face| wall_of(kernel, copy, face))?;
        Some((wall_of(kernel, body, face)?, is))
    })
}

/// What to say of a thread whose face is not found.
fn lost(modeled: bool) -> ThreadProblem {
    if modeled {
        ThreadProblem::ModeledGone
    } else {
        ThreadProblem::FaceGone
    }
}

/// The cylinder of one face on two shapes of a body, by one name and as
/// wide on both: one of `faces` (a modelled thread's own face), else a piece
/// of one of `on` (its grooves' roots, of which a later feature may have
/// taken some).
fn same_cylinder<K: Kernel>(
    kernel: &K,
    (made, now): (&K::Shape, &K::Shape),
    faces: &[FaceName],
    on: &[FaceName],
) -> Option<(Cylinder, Cylinder)> {
    let both = |face: &FaceName| {
        let made = kernel.face_cylinder(made, face).ok()?;
        let now = kernel.face_cylinder(now, face).ok()?;
        ((made.radius - now.radius).abs() <= SAME).then_some((made, now))
    };
    faces
        .iter()
        .find_map(both)
        .or_else(|| pieces_on(kernel, now, on).iter().find_map(both))
}

/// Whether a feature may give a body a thread: a design without one is not
/// read for threads.
fn may_thread(entry: &FeatureEntry) -> bool {
    match &entry.def {
        FeatureDef::Thread(_) => true,
        FeatureDef::Hole(def) => def.thread.is_some(),
        FeatureDef::Gear(def) => matches!(&def.bore, Some(Bore::Thread { .. })),
        FeatureDef::Pulley(def) => {
            def.set_screws.is_some() || matches!(&def.bore, Some(Bore::Thread { .. }))
        }
        FeatureDef::Base(def) => def.bodies.iter().any(|body| body.source.is_some()),
        FeatureDef::DerivedPart(_) => true,
        _ => false,
    }
}

/// A thread of the `threads` query's list ([`Listing::reach`]); None
/// without a cylinder to measure it on.
fn resolved(thread: &Value) -> Option<ResolvedThread> {
    let text = |key: &str| thread[key].as_str().unwrap_or_default().to_owned();
    let point = |key: &str| serde_json::from_value::<[f64; 3]>(thread[key].clone()).ok();
    // A tapering thread's `start` is the end it starts at (mitcad#6716).
    let turned = thread["taper_from_end"].as_bool() == Some(true);
    let (start, end, reach_start, reach_end) = if turned {
        ("end", "start", "reach_end", "reach_start")
    } else {
        ("start", "end", "reach_start", "reach_end")
    };
    let basis = serde_json::from_value::<ThreadStandard>(thread["basis"].clone()).ok()?;
    let major = thread["major_diameter"].as_f64()?;
    let pitch = thread["pitch"].as_f64()?;
    // A custom thread's name says its size where it is a standard one
    // (mitcad#6716).
    let designation = if thread["standard"] == "custom" {
        thread_table::custom_name(basis, major, pitch, &text("designation"))
    } else {
        text("designation")
    };
    let face = |key: &str| serde_json::from_value::<FaceName>(thread[key].clone()).ok();
    let modeled = if thread["modeled"] == true {
        Some(ModeledProfile {
            crest: thread["crest_diameter"].as_f64()?,
            root: thread["root_diameter"].as_f64()?,
            adds_material: thread["adds_material"].as_bool()?,
        })
    } else {
        None
    };
    let feature = thread["feature"].as_str()?.parse::<FeatureUid>().ok()?;
    let on_grooves = match (face("face"), &modeled) {
        (Some(on), Some(_)) => groove_names(feature, &on),
        _ => Vec::new(),
    };
    Some(ResolvedThread {
        name: text("name"),
        designation,
        class: text("class"),
        basis,
        major,
        minor: thread["minor_diameter"].as_f64()?,
        pitch,
        starts: u32::try_from(thread["starts"].as_u64()?).ok()?,
        right_handed: thread["right_handed"].as_bool()?,
        tapers: thread["tapers"].as_bool()?,
        internal: thread["internal"].as_bool()?,
        start: point(start)?,
        end: point(end)?,
        reach_start: point(reach_start)?,
        reach_end: point(reach_end)?,
        face_diameter: 2.0 * thread["radius"].as_f64()?,
        modeled,
        end_unknown: false,
        faces: Vec::new(),
        grooves: Vec::new(),
        on: ["cone", "face"].into_iter().filter_map(face).collect(),
        on_grooves,
    })
}

/// The faces here of a linked body at the places `places` its record names.
fn here(feature: FeatureUid, body: &BaseBody, places: &[u32]) -> Vec<FaceName> {
    let Some(first) = body.first_face else {
        return Vec::new();
    };
    places
        .iter()
        .filter_map(|place| first.checked_add(*place))
        .map(|number| FaceName::new(feature, "import", Some(RoleKey::Index(number))))
        .collect()
}

/// What a thread's face lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wall {
    Cylinder(Cylinder),
    /// A cosmetic tapering thread's cone (mitcad#6756), with the area of
    /// its faces on the body.
    Cone(ConeFace, f64),
}

impl Wall {
    /// Moved or mirrored.
    fn moved(mut self, image: &Transform) -> Self {
        match &mut self {
            Self::Cylinder(cylinder) => {
                cylinder.axis.origin = image.apply_point(cylinder.axis.origin);
                cylinder.axis.direction = image.apply_vector(cylinder.axis.direction);
            }
            Self::Cone(cone, _) => {
                cone.apex = image.apply_point(cone.apex);
                cone.axis = image.apply_vector(cone.axis);
            }
        }
        self
    }

    /// Whether the two lie on one cylinder or one cone, however much of it
    /// each covers.
    fn is_in_line(&self, other: &Self) -> bool {
        let parallel = |a: [f64; 3], b: [f64; 3]| {
            unit(a)
                .zip(unit(b))
                .map(|(a, b)| dot(a, b))
                .filter(|along| along.abs() > 1.0 - SAME * SAME)
        };
        match (self, other) {
            (Self::Cylinder(a), Self::Cylinder(b)) => {
                let Some(direction) = unit(a.axis.direction) else {
                    return false;
                };
                let along = dot(sub(b.axis.origin, a.axis.origin), direction);
                let foot = add_scaled(a.axis.origin, direction, along);
                (a.radius - b.radius).abs() <= SAME
                    && parallel(a.axis.direction, b.axis.direction).is_some()
                    && distance(b.axis.origin, foot) <= SAME
            }
            (Self::Cone(a, _), Self::Cone(b, _)) => {
                (a.half_angle - b.half_angle).abs() <= SAME
                    && parallel(a.axis, b.axis).is_some_and(|along| along > 0.0)
                    && distance(a.apex, b.apex) <= SAME
            }
            _ => false,
        }
    }

    /// Whether as much of the cylinder or the cone is there.
    fn is_as_large(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Cylinder(a), Self::Cylinder(b)) => (a.length - b.length).abs() <= SAME,
            (Self::Cone(_, a), Self::Cone(_, b)) => (a - b).abs() <= SAME * a.max(1.0),
            _ => false,
        }
    }
}

/// What the face `face` of the shape lies on: a cylinder or a tapering
/// thread's cone.
fn wall_of<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> Option<Wall> {
    kernel
        .face_cylinder(shape, face)
        .ok()
        .map(Wall::Cylinder)
        .or_else(|| {
            let cone = taper_cone(kernel, shape, face)?;
            Some(Wall::Cone(cone, cone_area(kernel, shape, face)?))
        })
}

/// Whether one of `faces`, or a piece of one, is on the shape, with the
/// cylinder or the cone it lies on where it lies on one.
fn wall_on<K: Kernel>(kernel: &K, shape: &K::Shape, faces: &[FaceName]) -> Option<Option<Wall>> {
    let named = |face: &FaceName| kernel.count_faces(shape, face).is_ok_and(|n| n > 0);
    let mut found: Vec<FaceName> = faces.iter().filter(|face| named(face)).cloned().collect();
    // A piece a split made inside a name (`F5:part(F2:side(c1)#1)`).
    if found.is_empty() {
        let wanted: Vec<FaceName> = faces.iter().map(unsplit).collect();
        found = kernel
            .faces(shape)
            .ok()?
            .iter()
            .flat_map(|info| info.names.iter())
            .filter_map(|name| name.parse::<FaceName>().ok())
            .filter(|name| wanted.contains(&unsplit(name)))
            .collect();
    }
    if found.is_empty() {
        return None;
    }
    Some(found.iter().find_map(|name| wall_of(kernel, shape, name)))
}

/// The cylinder one of `faces` lies on, as [`wall_on`] finds it; a cone is
/// none (mitcad#6716: the radius the view draws a linked thread at).
pub(super) fn cylinder_on<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    faces: &[FaceName],
) -> Option<Option<Cylinder>> {
    let wall = wall_on(kernel, shape, faces)?;
    Some(match wall {
        Some(Wall::Cylinder(cylinder)) => Some(cylinder),
        _ => None,
    })
}

/// The area of the conical faces of the name `face`, its pieces with it.
fn cone_area<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> Option<f64> {
    let whole = unsplit(face);
    let is_piece = |name: &String| {
        name.parse::<FaceName>()
            .is_ok_and(|name| unsplit(&name) == whole)
    };
    Some(
        kernel
            .faces(shape)
            .ok()?
            .iter()
            .filter(|info| info.surface == "cone" && info.names.iter().any(is_piece))
            .map(|info| info.area)
            .sum(),
    )
}

/// The same place and size, mm or of a unit vector.
const SAME: f64 = 1e-6;

/// Whether a face did not move from `made` to `now`: on the same line, at
/// its place, or cut shorter, which keeps its place too.
fn is_still(made: &Cylinder, now: &Cylinder) -> bool {
    let (Some(from), Some(to)) = (unit(made.axis.direction), unit(now.axis.direction)) else {
        return false;
    };
    let along = dot(sub(now.axis.origin, made.axis.origin), from);
    let off = distance(now.axis.origin, add_scaled(made.axis.origin, from, along));
    let same_length = (made.length - now.length).abs() <= SAME;
    dot(from, to) > 1.0 - SAME * SAME && off <= SAME && (!same_length || along.abs() <= SAME)
}

/// Moves a thread as its face went from `made` to `now`; false when the
/// face is another one now (another radius, cut elsewhere and moved).
fn followed(thread: &mut ResolvedThread, made: &Wall, now: &Wall) -> bool {
    match (made, now) {
        (Wall::Cylinder(made), Wall::Cylinder(now)) => followed_cylinder(thread, made, now),
        (Wall::Cone(made, made_area), Wall::Cone(now, now_area)) => {
            followed_cone(thread, (made, *made_area), (now, *now_area))
        }
        _ => false,
    }
}

/// [`followed`] of a tapering thread's cone and its area: the apex and the
/// axis tell where it went, the area that it was not scaled.
fn followed_cone(
    thread: &mut ResolvedThread,
    (made, made_area): (&ConeFace, f64),
    (now, now_area): (&ConeFace, f64),
) -> bool {
    let (Some(from), Some(to)) = (unit(made.axis), unit(now.axis)) else {
        return false;
    };
    if (made.half_angle - now.half_angle).abs() > SAME || made.internal != now.internal {
        return false;
    }
    // Not moved; one cut shorter keeps its place too.
    if dot(from, to) > 1.0 - SAME * SAME && distance(made.apex, now.apex) <= SAME {
        return true;
    }
    if (made_area - now_area).abs() > SAME * made_area.max(1.0) {
        return false;
    }
    for point in thread.points_mut() {
        *point = add_scaled(now.apex, to, dot(sub(*point, made.apex), from));
    }
    true
}

/// [`followed`] of a straight thread's cylinder.
fn followed_cylinder(thread: &mut ResolvedThread, made: &Cylinder, now: &Cylinder) -> bool {
    let (Some(from), Some(to)) = (unit(made.axis.direction), unit(now.axis.direction)) else {
        return false;
    };
    if (made.radius - now.radius).abs() > SAME {
        return false;
    }
    if is_still(made, now) {
        return true;
    }
    if (made.length - now.length).abs() > SAME {
        return false;
    }
    // Moved, turned or mirrored: each point keeps its place along the axis.
    for point in thread.points_mut() {
        *point = add_scaled(
            now.axis.origin,
            to,
            dot(sub(*point, made.axis.origin), from),
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::Axis;

    fn rod() -> ResolvedThread {
        ResolvedThread {
            name: "Thread1".to_owned(),
            designation: "M10x1.5".to_owned(),
            class: "6g".to_owned(),
            basis: ThreadStandard::IsoMetric,
            major: 10.0,
            minor: 8.376,
            pitch: 1.5,
            starts: 1,
            right_handed: true,
            tapers: false,
            internal: false,
            start: [0.0, 0.0, 2.0],
            end: [0.0, 0.0, 18.0],
            reach_start: [0.0, 0.0, 0.0],
            reach_end: [0.0, 0.0, 20.0],
            face_diameter: 10.0,
            modeled: None,
            end_unknown: false,
            faces: Vec::new(),
            grooves: Vec::new(),
            on: vec!["F2:side(c1)".parse().unwrap()],
            on_grooves: Vec::new(),
        }
    }

    fn side(origin: [f64; 3], direction: [f64; 3], length: f64) -> Cylinder {
        Cylinder {
            axis: Axis { origin, direction },
            radius: 5.0,
            length,
            internal: false,
        }
    }

    #[test]
    fn a_thread_follows_its_moved_face_and_stays_on_a_cut_one() {
        let made = side([0.0; 3], [0.0, 0.0, 1.0], 20.0);
        let mut thread = rod();
        let turned = side([3.0, 0.0, 0.0], [1.0, 0.0, 0.0], 20.0);
        assert!(followed_cylinder(&mut thread, &made, &turned));
        assert_eq!(thread.start, [5.0, 0.0, 0.0]);
        assert_eq!(thread.reach_end, [23.0, 0.0, 0.0]);
        // Slid along its own axis.
        let mut thread = rod();
        let slid = side([0.0, 0.0, 7.0], [0.0, 0.0, 1.0], 20.0);
        assert!(followed_cylinder(&mut thread, &made, &slid));
        assert_eq!(thread.start, [0.0, 0.0, 9.0]);
        // Cut to its upper half: where it was.
        let mut thread = rod();
        let cut = side([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 10.0);
        assert!(followed_cylinder(&mut thread, &made, &cut));
        assert_eq!(thread, rod());
        // Another face.
        let mut wider = side([0.0; 3], [0.0, 0.0, 1.0], 20.0);
        wider.radius = 6.0;
        assert!(!followed_cylinder(&mut thread, &made, &wider));
    }

    #[test]
    fn a_tapering_thread_follows_its_moved_cone() {
        let cone = |apex: [f64; 3], axis: [f64; 3]| ConeFace {
            apex,
            axis,
            half_angle: (1.0f64 / 32.0).atan(),
            internal: false,
        };
        let made = Wall::Cone(cone([0.0, 0.0, -160.0], [0.0, 0.0, 1.0]), 600.0);
        let mut thread = rod();
        let turned = cone([-157.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(followed(&mut thread, &made, &Wall::Cone(turned, 600.0)));
        assert!(distance(thread.start, [5.0, 0.0, 0.0]) < 1e-9);
        assert!(distance(thread.reach_end, [23.0, 0.0, 0.0]) < 1e-9);
        // Cut shorter where it was: it stays. Moved and of another size, or
        // no cone any more: another face.
        let mut thread = rod();
        let there = cone([0.0, 0.0, -160.0], [0.0, 0.0, 1.0]);
        assert!(followed(&mut thread, &made, &Wall::Cone(there, 300.0)));
        assert_eq!(thread, rod());
        assert!(!followed(&mut thread, &made, &Wall::Cone(turned, 2400.0)));
        let straight = Wall::Cylinder(side([0.0; 3], [0.0, 0.0, 1.0], 20.0));
        assert!(!followed(&mut thread, &made, &straight));
        assert_eq!(thread, rod());
    }

    #[test]
    fn a_copys_name_gives_the_face_and_the_copies_that_led_to_it() {
        let copy: FaceName = "F8:copy2.1(F6:inst1(F3:import(5)))".parse().unwrap();
        let (face, path) = path_of(&copy);
        assert_eq!(face.to_string(), "F3:import(5)");
        assert_eq!(
            path,
            [
                (FeatureUid(8), "copy2.1".to_owned()),
                (FeatureUid(6), "inst1".to_owned())
            ]
        );
        assert_eq!(copy_at(&face, &path), copy);
        assert_eq!(path_of(&face), (face.clone(), Vec::new()));
    }

    #[test]
    fn a_copys_wall_is_in_line_with_the_moved_one() {
        let moved = Transform::translation([30.0, 0.0, 4.0]);
        let made = Wall::Cylinder(side([0.0; 3], [0.0, 0.0, 1.0], 20.0));
        // Of another length, and counted from its other end.
        let copy = Wall::Cylinder(side([30.0, 0.0, 9.0], [0.0, 0.0, -1.0], 5.0));
        assert!(made.moved(&moved).is_in_line(&copy));
        assert!(!made.is_in_line(&copy) && !made.is_as_large(&copy));
        let mut wider = side([30.0, 0.0, 4.0], [0.0, 0.0, 1.0], 20.0);
        wider.radius = 6.0;
        assert!(!made.moved(&moved).is_in_line(&Wall::Cylinder(wider)));
        let cone = |apex: [f64; 3], axis: [f64; 3]| {
            let half_angle = (1.0f64 / 32.0).atan();
            Wall::Cone(
                ConeFace {
                    apex,
                    axis,
                    half_angle,
                    internal: false,
                },
                600.0,
            )
        };
        let taper = cone([0.0, 0.0, -160.0], [0.0, 0.0, 1.0]);
        let there = cone([30.0, 0.0, -156.0], [0.0, 0.0, 1.0]);
        assert!(taper.moved(&moved).is_in_line(&there) && taper.is_as_large(&there));
        // Widening the other way.
        let turned = cone([30.0, 0.0, -156.0], [0.0, 0.0, -1.0]);
        assert!(!taper.moved(&moved).is_in_line(&turned));
        assert!(!taper.moved(&moved).is_in_line(&copy));
    }

    #[test]
    fn a_linked_body_records_a_tapering_thread_by_its_cone() {
        let body: BodyUid = "F2.b0".parse().unwrap();
        let mut thread = rod();
        thread.tapers = true;
        thread
            .on
            .insert(0, "F3:thread_taper(F2:side(c1))".parse().unwrap());
        let mut threads = BodyThreads::default();
        threads.thread(body, thread);
        let names = vec![
            vec!["F2:start".to_owned()],
            vec!["F3:thread_taper(F2:side(c1))".to_owned()],
        ];
        let recorded = threads.recorded(body, &Transform::IDENTITY, &names);
        assert_eq!(recorded.cosmetic[0].faces, [1]);
    }

    #[test]
    fn a_linked_body_records_its_threads_as_placed_with_their_faces() {
        let body: BodyUid = "F2.b0".parse().unwrap();
        let mut threads = BodyThreads::default();
        threads.thread(body, rod());
        threads.problem(body, ThreadProblem::Failed, false);
        let names = vec![
            vec!["F2:start".to_owned()],
            vec!["F2:side(c1)#1".to_owned()],
            vec!["F2:side(c1)#2".to_owned()],
        ];
        let moved = Transform::translation([0.0, 0.0, 1.0]);
        let recorded = threads.recorded(body, &moved, &names);
        assert_eq!(recorded.cosmetic[0].faces, [1, 2]);
        assert_eq!(recorded.cosmetic[0].start, [0.0, 0.0, 3.0]);
        assert!(recorded.problems.contains(&ThreadProblem::Failed));
        // As a design file holds it.
        let text = serde_json::to_string(&recorded).unwrap();
        assert_eq!(
            serde_json::from_str::<LinkedThreads>(&text).unwrap(),
            recorded
        );
        assert_eq!(
            serde_json::to_string(&LinkedThreads::default()).unwrap(),
            "{}"
        );
        assert!(recorded.is_current() && !LinkedThreads::default().is_current());
        // Of another body nothing is known.
        assert_eq!(
            threads.recorded("F9.b0".parse().unwrap(), &moved, &names),
            LinkedThreads {
                revision: LinkedThreads::REVISION,
                ..LinkedThreads::default()
            }
        );
    }

    #[test]
    fn a_modelled_thread_is_recorded_apart_with_the_faces_of_its_grooves() {
        let body: BodyUid = "F2.b0".parse().unwrap();
        let mut thread = rod();
        thread.modeled = Some(ModeledProfile {
            crest: 10.0,
            root: 8.376,
            adds_material: false,
        });
        thread.on_grooves = groove_names(FeatureUid(3), &thread.on[0]);
        let mut threads = BodyThreads::default();
        threads.thread(body, thread);
        threads.problem(body, ThreadProblem::Resized, true);
        assert_eq!(threads.problems(body).count(), 0);
        let names = vec![
            vec!["F2:start".to_owned()],
            vec!["F2:side(c1)#0".to_owned()],
            vec![
                "F3:low_thread(F2:side(c1))#0".to_owned(),
                "F3:thread(F2:side(c1))#4".to_owned(),
            ],
            vec!["F9:thread(F2:side(c1))#0".to_owned()],
        ];
        let recorded = threads.recorded(body, &Transform::IDENTITY, &names);
        assert!(recorded.cosmetic.is_empty() && recorded.problems.is_empty());
        assert_eq!(recorded.modeled[0].faces, [1]);
        assert_eq!(recorded.modeled[0].grooves, [2]);
        assert!(recorded.modeled_problems.contains(&ThreadProblem::Resized));
        let text = serde_json::to_string(&recorded).unwrap();
        assert_eq!(
            serde_json::from_str::<LinkedThreads>(&text).unwrap(),
            recorded
        );
    }
}
