// SPDX-License-Identifier: MIT
//! A copied design's results taken for its copy (mitcad#6081).
//!
//! [`crate::Document::fill_component_copy`] copies another design's
//! features under uids of their own. A result is named by the uid of its
//! feature (its bodies, the names of their faces, its version), so the
//! copy's recompute found none in the cache and evaluated every feature
//! again, although the other design has just evaluated the same features
//! on the same bodies. While the copy's recompute runs, the cache holds the
//! other design's results ([`Copied`]) and hands them out under the copy's
//! names, under the condition under which the cache hands out a result of
//! its own: every read the evaluation recorded holds where the recompute is.
//!
//! The reads are first told in the copy's terms: a feature, a body, a
//! component, an occurrence and a parameter are the copy's, and a version
//! of the other design's result is the version of the copy's result that
//! stands for it. Those pairs are gathered as the recompute goes on
//! ([`Copied::note_alike`]): a feature all of whose reads hold gives the
//! same result, whether it was taken here, evaluated (sketches and
//! construction features, which are not taken) or found in the cache. A
//! feature with a read that does not hold, or one that cannot be told in the
//! copy's terms (the whole assembly around it), is evaluated as before, and
//! so are the features that read what it made; [`Copied::apart`] keeps why.
//!
//! **The same sketch of a body that differs** (mitcad#5920). A copy that
//! shares a neighbour comes after everything in the timeline, so a sketch of
//! it that projects the neighbour's edge reads the neighbour's finished body
//! where the copied sketch read it before the neighbour's later roundings
//! and cuts. The versions of the two bodies differ, and everything made of
//! the sketch was evaluated again. The sketch itself is evaluated in either
//! case, so its result is compared with the other's
//! ([`Copied::note_same`]): where a feature takes the same from both
//! ([`crate::features::SketchOutput::difference`]), the sketch's version
//! stands for the other's, and what is made of it is taken. The same is
//! within 1e-8 mm ([`crate::sketch::gives_same::SAME`]), a tenth of what the
//! geometry kernel tells apart: an edge the later features left where it was
//! comes back with rounding in its numbers. Where they did change what the
//! sketch projects, its result differs, what reads the sketch is evaluated,
//! and [`Copied::apart`] says what of the sketch differs and by how much.
//!
//! What is taken is what the result store keeps of a result
//! (`store::storable`), its shapes the same B-reps with their faces named
//! by the copy's features ([`Kernel::copied_shape`]). Uids, names, versions
//! and the definition's fingerprint are those an evaluation gives.
//!
//! **Copies within a design** (mitcad#5920). A copy of a component of the
//! same design that shares the components below it
//! ([`crate::Document::fill_component_sharing`],
//! [`crate::Document::make_unique_sharing`]) takes the results of the
//! features it copies by the same rule ([`WithinDesign`]). What it shares is
//! its own copy, with the versions it has; the placements above the copied
//! component that cancel out of a feature's links are those above the copy
//! (a sketch that projects a sibling's edges is the same wherever their
//! parent is placed, mitcad#5053). A feature that reads anything else outside
//! the copied component is evaluated, as the copy may see it from elsewhere.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

use super::{
    Cache, Change, ChangeHead, Changes, Output, Part, Read, Version, Versioned, output_version,
    part_version,
};
use crate::document::CopyNames;
use crate::features::wing_values::DensityOf;
use crate::features::{Env, Extras, FeatureEntry, PieceGroup, PieceMark, ProfileRead, pieces};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::parameters::{Formula, ParamId, Parameters};

/// A design's evaluated results by feature, for the copies of it.
pub(crate) type CopySources<S> = HashMap<FeatureUid, Arc<Output<S>>>;

/// What a copy made of the design it copies: each of its features,
/// parameters, components and occurrences with its copy.
#[derive(Debug, Default)]
pub(crate) struct CopyMaps {
    pub(crate) features: BTreeMap<FeatureUid, FeatureUid>,
    pub(crate) parameters: HashMap<ParamId, ParamId>,
    pub(crate) components: BTreeMap<ComponentUid, ComponentUid>,
    pub(crate) occurrences: HashMap<OccurrenceUid, OccurrenceUid>,
    /// For a copy of a component of the design itself (mitcad#5920).
    pub(crate) within: Option<WithinDesign>,
}

/// What a copy of a component of the same design has besides what it copied.
#[derive(Debug, Default)]
pub(crate) struct WithinDesign {
    /// The components it shares with the one it copies, their features and
    /// the occurrences placed in them: each its own copy.
    pub(crate) components: BTreeSet<ComponentUid>,
    pub(crate) features: BTreeSet<FeatureUid>,
    pub(crate) occurrences: BTreeSet<OccurrenceUid>,
    /// The occurrences above the copied component whose placements cancel
    /// out of a copied feature's links (mitcad#5053), by the feature.
    pub(crate) cancelling: HashMap<FeatureUid, BTreeSet<OccurrenceUid>>,
    /// The path to the copy: what stands for them.
    pub(crate) above: Vec<OccurrenceUid>,
}

impl CopyMaps {
    fn feature(&self, uid: FeatureUid) -> Option<FeatureUid> {
        let shared = || self.within.as_ref()?.features.get(&uid);
        self.features.get(&uid).or_else(shared).copied()
    }

    fn component(&self, uid: ComponentUid) -> Option<ComponentUid> {
        let shared = || self.within.as_ref()?.components.get(&uid);
        self.components.get(&uid).or_else(shared).copied()
    }

    fn occurrence(&self, uid: OccurrenceUid) -> Option<OccurrenceUid> {
        let shared = || self.within.as_ref()?.occurrences.get(&uid);
        self.occurrences.get(&uid).or_else(shared).copied()
    }

    /// (A parameter of the design that the copy did not copy is what both
    /// use.)
    fn parameter(&self, id: ParamId) -> Option<ParamId> {
        let copied = self.parameters.get(&id).copied();
        copied.or_else(|| self.within.as_ref().map(|_| id))
    }

    fn body(&self, body: BodyUid) -> Option<BodyUid> {
        Some(BodyUid::new(self.feature(body.feature)?, body.index))
    }

    /// What a feature remembers of the pieces it split bodies into, as its
    /// copy remembers it; None when it names a body that was not copied.
    pub(crate) fn pieces(&self, groups: &[PieceGroup]) -> Option<Vec<PieceGroup>> {
        let mut copied = groups
            .iter()
            .map(|group| {
                Some(PieceGroup {
                    body: self.body(group.body)?,
                    pass: group.pass,
                    size: group.size,
                    pieces: group
                        .pieces
                        .iter()
                        .map(|piece| {
                            Some(PieceMark {
                                body: self.body(piece.body)?,
                                ..piece.clone()
                            })
                        })
                        .collect::<Option<_>>()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        copied.sort_by_key(|g| (g.body, g.pass));
        Some(copied)
    }
}

/// The results of the design being copied, while the copy's recompute runs
/// (the module documentation).
#[doc(hidden)]
pub struct Copied<S> {
    sources: CopySources<S>,
    /// Set by the edit that makes the copy, before its recompute.
    maps: Arc<OnceLock<CopyMaps>>,
    /// The other design's feature of each of the copy's (made from `maps`
    /// when first asked for).
    origins: OnceLock<HashMap<FeatureUid, FeatureUid>>,
    /// The versions of the other design's results, each with the version of
    /// the copy's result that stands for it.
    versions: HashMap<Version, Version>,
    /// The versions of the other design's sketches whose copies give the
    /// same but whose linked projections followed their sources otherwise
    /// ([`Copied::note_same`]).
    followed_apart: BTreeSet<Version>,
    /// The versions of the copy's sketches that give the same as their
    /// sources by comparison, so perhaps with rounding in their numbers
    /// ([`Copied::note_same`]).
    compared: BTreeSet<Version>,
    /// The copy's features whose results were taken.
    pub(crate) taken: BTreeSet<FeatureUid>,
    /// The first feature of each component whose source's result does not
    /// stand for it, with why; those after it that read what it made are not
    /// listed.
    pub(crate) apart: BTreeMap<ComponentUid, (FeatureUid, String)>,
}

impl<S> Copied<S> {
    pub(crate) fn new(sources: CopySources<S>, maps: Arc<OnceLock<CopyMaps>>) -> Self {
        Self {
            sources,
            maps,
            origins: OnceLock::new(),
            versions: HashMap::new(),
            followed_apart: BTreeSet::new(),
            compared: BTreeSet::new(),
            taken: BTreeSet::new(),
            apart: BTreeMap::new(),
        }
    }

    /// The other design's result of the feature that `uid` is the copy of,
    /// when it succeeded.
    fn source(&self, uid: FeatureUid) -> Option<&Arc<Output<S>>> {
        self.sources
            .get(&self.origin(uid)?)
            .filter(|output| output.result.is_ok())
    }

    /// The other design's feature that `uid` is the copy of.
    fn origin(&self, uid: FeatureUid) -> Option<FeatureUid> {
        let maps = self.maps.get()?;
        self.origins
            .get_or_init(|| maps.features.iter().map(|(of, to)| (*to, *of)).collect())
            .get(&uid)
            .copied()
    }

    /// Whether the other design's result likely stands for `entry`'s: no
    /// worker evaluates it ahead then.
    pub(super) fn serves(&self, entry: &FeatureEntry) -> bool {
        !self.apart.contains_key(&entry.component) && self.source(entry.uid).is_some()
    }

    fn version(&self, version: Option<Version>) -> Result<Option<Version>, String> {
        // (In a copy within the design, that of a result it shares is its
        // own; that of one evaluated apart then holds nowhere in the copy.)
        let within = self.maps.get().is_some_and(|m| m.within.is_some());
        match version {
            None => Ok(None),
            Some(v) => self
                .versions
                .get(&v)
                .copied()
                .or(within.then_some(v))
                .map(Some)
                .ok_or_else(|| "a result it reads was evaluated apart".to_owned()),
        }
    }

    /// A read of the other design in the copy's terms.
    fn read(&self, maps: &CopyMaps, source: &Output<S>, read: &Read) -> Result<Read, String> {
        const APART: &str = "it reads what the copy does not have";
        let feature = |uid: &FeatureUid| maps.feature(*uid).ok_or(APART);
        let body = |uid: &BodyUid| maps.body(*uid).ok_or(APART);
        let component = |uid: &ComponentUid| maps.component(*uid).ok_or(APART);
        let occurrence = |uid: &OccurrenceUid| maps.occurrence(*uid).ok_or(APART);
        let bodies = |list: &[(BodyUid, Version)]| -> Result<Vec<(BodyUid, Version)>, String> {
            let mut copied = Vec::with_capacity(list.len());
            for (uid, v) in list {
                let version = self.version(Some(*v))?.ok_or(APART)?;
                copied.push((body(uid)?, version));
            }
            // (In the order of the copy's ids, as an evaluation reads them.)
            copied.sort_by_key(|(uid, _)| *uid);
            Ok(copied)
        };
        Ok(match read {
            Read::Param(id, bits) => Read::Param(maps.parameter(*id).ok_or(APART)?, *bits),
            // (Without the names, so that it is the same with the copy's.)
            Read::Formula(id, set, formula) => {
                let copied = |ids: &[ParamId]| -> Result<Vec<ParamId>, String> {
                    let mut copied = Vec::with_capacity(ids.len());
                    for id in ids {
                        copied.push(maps.parameter(*id).ok_or(APART)?);
                    }
                    Ok(copied)
                };
                let formula = match formula {
                    Some(f) => Some(Formula {
                        named: copied(&f.named)?,
                        text: f.text,
                    }),
                    None => None,
                };
                Read::Formula(maps.parameter(*id).ok_or(APART)?, copied(set)?, formula)
            }
            Read::SheetRules(uid, v) => Read::SheetRules(feature(uid)?, self.version(*v)?),
            Read::Sheet(uid, v) => Read::Sheet(body(uid)?, self.version(*v)?),
            Read::Sketch(uid, v) => Read::Sketch(feature(uid)?, self.version(*v)?),
            // What the profiles found, by its own key: it holds also where the
            // sketch has changed elsewhere since, whose version then stands
            // for no result of the copy and the regions are looked up. So they
            // are where its projections followed otherwise, which the key tells
            // (mitcad#6080).
            Read::Profiles(p) => Read::Profiles(Box::new(ProfileRead {
                sketch: feature(&p.sketch)?,
                regions: p.regions.clone(),
                version: self
                    .versions
                    .get(&p.version)
                    .filter(|_| !self.followed_apart.contains(&p.version))
                    .copied()
                    .unwrap_or(p.version),
                key: p.key,
            })),
            Read::Body(uid, v) => Read::Body(body(uid)?, self.version(*v)?),
            Read::AllBodies(list) => Read::AllBodies(bodies(list)?),
            Read::Output(uid, v) => Read::Output(feature(uid)?, self.version(*v)?),
            Read::Datum(uid, v) => Read::Datum(feature(uid)?, self.version(*v)?),
            Read::BodyIn(c, uid, v) => Read::BodyIn(component(c)?, body(uid)?, self.version(*v)?),
            Read::BodiesIn(c, list) => Read::BodiesIn(component(c)?, bodies(list)?),
            Read::Placement(o, bits) => Read::Placement(occurrence(o)?, *bits),
            Read::Available(o, there) => Read::Available(occurrence(o)?, *there),
            // Where a link's paths, after the part both share, lead through
            // a placed component (mitcad#5920): the whole chain is among
            // what was copied, and the copy's link looks for the same one.
            Read::Flexed((chain, o), bits) => {
                let chain = chain.iter().map(occurrence).collect::<Result<_, _>>()?;
                Read::Flexed((chain, occurrence(o)?), *bits)
            }
            // The copy keeps the tolerance of its source (mitcad#7119). (A
            // result stored before that says the root's for any component.)
            Read::JoinTolerance(c, bits) => {
                Read::JoinTolerance(maps.component(*c).unwrap_or(*c), *bits)
            }
            // Values of the document as a whole: the copy's design has
            // them or not.
            Read::PrintLayer(_)
            | Read::Gravity(_)
            | Read::PrintVolume(_)
            | Read::PiecesUnlisted => read.clone(),
            // What it remembers of its splits: a result fits the memory it
            // leaves, which the copy took along, and none where it was
            // evaluated without one.
            Read::Pieces(uid, fits) => {
                let left = source.split_pieces.as_deref().ok_or(APART)?;
                let left = Arc::new(maps.pieces(left).ok_or(APART)?);
                let left = pieces::fingerprint(Some(&left));
                let none = pieces::fingerprint(None);
                // The memory it leaves last: the version is of that one.
                let mut copied = Vec::new();
                if fits.contains(&none) && left != none {
                    copied.push(none);
                }
                copied.push(left);
                Read::Pieces(feature(uid)?, copied)
            }
            // The copy's bodies have the materials of their sources; whether
            // its design's give the same density is asked of it.
            Read::Density(of, bits) => {
                let components = of.components.iter().map(component);
                Read::Density(
                    Box::new(DensityOf {
                        body: body(&of.body)?,
                        components: components.collect::<Result<_, _>>()?,
                        given: of.given.clone(),
                    }),
                    *bits,
                )
            }
            Read::PrintBed(uid, None) => Read::PrintBed(body(uid)?, None),
            Read::Condition(uid, None) => Read::Condition(feature(uid)?, None),
            Read::WallFlange(uid, None) => Read::WallFlange(feature(uid)?, None),
            Read::CornerReliefs(uid, None) => Read::CornerReliefs(feature(uid)?, None),
            Read::PrintBed(..)
            | Read::Condition(..)
            | Read::WallFlange(..)
            | Read::Placing(..)
            | Read::CornerReliefs(..) => {
                return Err("it reads a definition outside its own".to_owned());
            }
            Read::Assembly(_)
            | Read::Structure(_)
            | Read::RigidGroups(..)
            | Read::CutScope(..)
            | Read::InPosition(..)
            | Read::PositionProblem(..)
            | Read::ListsTargets => {
                return Err("it reads the assembly around it".to_owned());
            }
            Read::Source(..) | Read::PartNumbers(..) | Read::Table(..) => {
                return Err("it reads a table or a library of its design".to_owned());
            }
        })
    }

    /// The other design's result of `entry`'s feature with its reads in the
    /// copy's terms, when every one of them holds in `env`; why not,
    /// otherwise. None for a feature the other design has no result of.
    fn alike(&self, entry: &FeatureEntry, env: &Env<'_, S>) -> Option<Result<Alike<S>, String>> {
        let source = self.source(entry.uid)?;
        let maps = self.maps.get()?;
        // The placements above a component copied within the design that
        // cancel out of the feature's links.
        let within = maps.within.as_ref();
        let cancelling = within.and_then(|w| w.cancelling.get(&self.origin(entry.uid)?));
        let mut cancelled = false;
        let mut reads = Vec::with_capacity(source.reads.len());
        for read in &source.reads {
            if let Read::Placement(o, _) | Read::Available(o, _) = read
                && cancelling.is_some_and(|c| c.contains(o))
            {
                cancelled = true;
                continue;
            }
            match self.read(maps, source, read) {
                Ok(mut read) => {
                    let holds =
                        read.matches(env) && self.as_evaluated(maps, &mut read, env).is_some();
                    if !holds {
                        return Some(Err(format!("{} differs", kind(&read))));
                    }
                    reads.push(read);
                }
                Err(why) => return Some(Err(why)),
            }
        }
        // The copy's links lead through those above it instead.
        if cancelled {
            reads.extend(
                within
                    .into_iter()
                    .flat_map(|w| &w.above)
                    .map(|o| Read::Available(*o, env.placements.contains_key(o))),
            );
        }
        Some(Ok(Alike {
            source: Arc::clone(source),
            reads,
        }))
    }

    /// Makes a read that holds in the copy the one an evaluation of the copy
    /// records: the key of the regions found in a sketch that gives the same as
    /// its source by comparison is that sketch's own, whose numbers may be
    /// rounded otherwise. None when the regions are not found in it.
    fn as_evaluated(&self, maps: &CopyMaps, read: &mut Read, env: &Env<'_, S>) -> Option<()> {
        if let Read::Profiles(profiles) = read
            && self.compared.contains(&profiles.version)
        {
            // (A supporting face's edge in a region's key names a feature.)
            let names = CopyNames::new(&maps.features);
            for region in &mut profiles.regions {
                *region = names.text(&region.to_string()).parse().ok()?;
            }
            profiles.key = profiles.key_in(&env.sketches.get(&profiles.sketch)?.value)?;
        }
        Some(())
    }

    /// The versions of the other design's result `source`, paired with
    /// those of the copy's result `output` that stands for it.
    fn note_alike(&mut self, source: &Output<S>, output: &Output<S>) {
        let Some(maps) = self.maps.get() else {
            return;
        };
        let mut pairs = vec![(source.version, output.version)];
        if let (Some(a), Some(b)) = (&source.sketch, &output.sketch) {
            pairs.push((a.version, b.version));
        }
        if let (Some(a), Some(b)) = (&source.datum, &output.datum) {
            pairs.push((a.version, b.version));
        }
        if let (Some(a), Some(b)) = (&source.sheet_rules, &output.sheet_rules) {
            pairs.push((a.version, b.version));
        }
        for (a, b) in source.changes.heads().iter().zip(output.changes.heads()) {
            if let (ChangeHead::Set(of, a), ChangeHead::Set(to, b)) = (a, b)
                && maps.body(*of) == Some(*to)
            {
                pairs.push((*a, *b));
            }
        }
        self.versions.extend(pairs);
    }

    /// `output` is the result of `entry`, some read of whose source does not
    /// hold: a sketch a feature takes the same from as from the source's
    /// stands for that one all the same (the module documentation).
    fn note_same(&mut self, entry: &FeatureEntry, output: &Output<S>) {
        let Some(source) = self.source(entry.uid).cloned() else {
            return;
        };
        let (Some(a), Some(b)) = (&source.sketch, &output.sketch) else {
            return;
        };
        let Some(maps) = self.maps.get() else {
            return;
        };
        let names = CopyNames::new(&maps.features);
        if let Some(difference) = a.value.difference(&b.value, &|name| names.text(name)) {
            if let Some((uid, why)) = self.apart.get_mut(&entry.component)
                && *uid == entry.uid
            {
                why.push_str(&format!(" ({difference})"));
            }
            return;
        }
        if ProfileRead::follow_alike(&a.value, &b.value) {
            self.compared.insert(b.version);
        } else {
            self.followed_apart.insert(a.version);
        }
        self.versions.insert(a.version, b.version);
        if self
            .apart
            .get(&entry.component)
            .is_some_and(|(uid, _)| *uid == entry.uid)
        {
            self.apart.remove(&entry.component);
        }
    }
}

/// What a read is of, for [`Copied::apart`].
fn kind(read: &Read) -> &'static str {
    match read {
        Read::Param(..) | Read::Formula(..) => "a parameter's value",
        Read::Sketch(..) | Read::Profiles(_) => "a sketch",
        Read::Body(..) | Read::AllBodies(_) => "a body",
        Read::BodyIn(..) | Read::BodiesIn(..) => "a body of another component",
        Read::Datum(..) => "construction geometry",
        Read::Output(..) => "an earlier feature's result",
        Read::Placement(..) | Read::Available(..) | Read::Flexed(..) => "a placement",
        Read::JoinTolerance(..) => "the join tolerance",
        Read::Pieces(..) => "the memory of its split pieces",
        Read::Sheet(..) | Read::SheetRules(..) => "a sheet's state",
        _ => "a setting of the design",
    }
}

/// A result of the other design as it stands for `entry` in the recompute.
pub(super) struct Alike<S> {
    source: Arc<Output<S>>,
    reads: Vec<Read>,
}

impl<S> Cache<S> {
    /// The copied design's result of `entry`'s feature, when everything it
    /// read holds in `env`; None outside a copy's recompute.
    pub(super) fn alike(&mut self, entry: &FeatureEntry, env: &Env<'_, S>) -> Option<Alike<S>> {
        let copied = self.copied.as_mut()?;
        match copied.alike(entry, env)? {
            Ok(alike) => Some(alike),
            Err(why) => {
                copied
                    .apart
                    .entry(entry.component)
                    .or_insert((entry.uid, why));
                None
            }
        }
    }

    /// The result `alike` under the copy's names, for `entry`; None for a
    /// kind of feature whose results are not taken, or when its shapes
    /// cannot be named so.
    pub(super) fn taken<K: Kernel<Shape = S>>(
        &mut self,
        kernel: &K,
        entry: &FeatureEntry,
        def_fp: u128,
        alike: &Alike<S>,
        params: &Parameters,
    ) -> Option<Arc<Output<S>>> {
        if !crate::store::storable(&entry.def) {
            return None;
        }
        let copied = self.copied.as_mut()?;
        let maps = copied.maps.get()?;
        match renamed(
            kernel,
            maps,
            &alike.source,
            entry.uid,
            def_fp,
            alike.reads.clone(),
            params,
        ) {
            Ok(output) => {
                copied.taken.insert(entry.uid);
                Some(Arc::new(output))
            }
            Err(why) => {
                copied
                    .apart
                    .entry(entry.component)
                    .or_insert((entry.uid, why));
                None
            }
        }
    }

    /// `output` is the copy's result that stands for `alike`.
    pub(super) fn note_alike(&mut self, alike: &Alike<S>, output: &Output<S>) {
        if output.result.is_ok()
            && let Some(copied) = self.copied.as_mut()
        {
            copied.note_alike(&alike.source, output);
        }
    }

    /// `output` is `entry`'s result in the copy, and no result of the copied
    /// design stands for it by its reads ([`Cache::alike`]).
    pub(super) fn note_same(&mut self, entry: &FeatureEntry, output: &Output<S>) {
        if output.result.is_ok()
            && let Some(copied) = self.copied.as_mut()
        {
            copied.note_same(entry, output);
        }
    }
}

/// What single feature types gave besides a Derive's places, which are the
/// copy's too: numbers that name nothing.
fn beside_places(extras: &Extras) -> Extras {
    Extras {
        derived_places: Vec::new(),
        ..extras.clone()
    }
}

/// The result `source` of the other design as the result of its copy `uid`.
fn renamed<K: Kernel>(
    kernel: &K,
    maps: &CopyMaps,
    source: &Output<K::Shape>,
    uid: FeatureUid,
    def_fp: u128,
    reads: Vec<Read>,
    params: &Parameters,
) -> Result<Output<K::Shape>, String> {
    const OTHER: &str = "its result has more than its bodies";
    // What the result store does not keep either, and sheets, whose states
    // name their panels and bends in ways of their own.
    if source.sheet_rules.is_some()
        || !source.sheets.is_empty()
        || source.sketch.is_some()
        || source.datum.is_some()
        || !source.placements.is_empty()
        || !source.machined.is_empty()
        || source.cut_targets.is_some()
        || !source.thread_fits.is_empty()
        || !beside_places(&source.extras).is_empty()
        || source.board_pairs.is_some()
        || source.inputs.as_ref().is_some_and(|i| i.weld.is_some())
    {
        return Err(OTHER.to_owned());
    }
    let names = CopyNames::new(&maps.features);
    let body = |b: &BodyUid| maps.body(*b).ok_or("it names a body that was not copied");
    let shape = |shape: &K::Shape| {
        kernel
            .copied_shape(shape, &maps.features, &|name| names.carried(name))
            .map_err(|e| e.to_string())
    };
    let version = output_version(uid, def_fp, &reads, params);
    let mut changes = Vec::with_capacity(source.changes.len());
    for (i, change) in source.changes.unpacked().iter().enumerate() {
        changes.push(match change {
            Change::Set(b, value) => Change::Set(
                body(b)?,
                Versioned {
                    version: part_version(version, Part::Body(i)),
                    value: shape(&value.value)?,
                },
            ),
            Change::Remove(b) => Change::Remove(body(b)?),
        });
    }
    let mut owners = BTreeMap::new();
    for (b, component) in &source.owners {
        owners.insert(body(b)?, maps.component(*component).ok_or(OTHER)?);
    }
    let mut made_from = BTreeMap::new();
    for (made, from) in &source.made_from {
        made_from.insert(body(made)?, body(from)?);
    }
    let mut kept_faces = BTreeMap::new();
    for (b, faces) in &source.kept_faces {
        let mut faces: Vec<crate::features::KeptFace> = names.json(faces)?;
        for face in &mut faces {
            face.names.sort();
            for from in &mut face.from {
                from.names.sort();
            }
        }
        kept_faces.insert(body(b)?, faces);
    }
    let places = |list: &crate::notice::WarningPlaces| -> crate::notice::WarningPlaces {
        list.iter()
            .map(|(message, places)| {
                let places = places.iter().map(|p| names.place(p)).collect();
                (names.text(message), places)
            })
            .collect()
    };
    let texts = |list: &[String]| list.iter().map(|t| names.text(t)).collect();
    Ok(Output {
        sheet_footprint: {
            let mut bodies = source
                .sheet_footprint
                .iter()
                .map(body)
                .collect::<Result<Vec<_>, _>>()?;
            bodies.sort();
            bodies
        },
        warnings: texts(&source.warnings),
        infos: texts(&source.infos),
        warning_places: places(&source.warning_places),
        remarks: places(&source.remarks),
        elements: source.elements.clone(),
        pattern_anchor: source.pattern_anchor.clone(),
        sweep_place: source.sweep_place,
        move_basis: source.move_basis,
        moved: source.moved,
        changes: Changes::new(changes),
        owners,
        tool: source.tool.as_ref().map(shape).transpose()?,
        split_pieces: match source.split_pieces.as_deref() {
            Some(groups) => Some(Arc::new(maps.pieces(groups).ok_or(OTHER)?)),
            None => None,
        },
        changed_pieces: source
            .changed_pieces
            .iter()
            .map(|(b, text)| Ok::<_, String>((body(b)?, names.text(text))))
            .collect::<Result<_, _>>()?,
        threaded_walls: names.json(&source.threaded_walls)?,
        placed_threads: names.json(&source.placed_threads)?,
        inputs: source.inputs.clone(),
        piece_choices: names.json(&source.piece_choices)?,
        midsurface: names.json(&source.midsurface)?,
        element_points: source.element_points.clone(),
        copy_steps: source.copy_steps.clone(),
        path_run: source.path_run.clone(),
        flange_sizes: source.flange_sizes.clone(),
        setback_corners: names.json(&source.setback_corners)?,
        made_from,
        found_edges: source.found_edges.iter().map(|e| names.edge(e)).collect(),
        edge_places: source
            .edge_places
            .iter()
            .map(|(edge, at)| (names.edge(edge), *at))
            .collect(),
        kept_faces,
        extras: Extras {
            derived_places: source.extras.derived_places.clone(),
            ..Extras::default()
        },
        ..Output::empty(version, def_fp, reads, source.time)
    })
}
