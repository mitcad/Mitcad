// SPDX-License-Identifier: MIT
//! Auto Fix (mitcad#1223): a feature whose stored references are no longer
//! found exactly is computed with what the model found instead, and keeps
//! a warning naming both (a region `found as` another or as the sum of
//! several, mitcad#407; a face, edge or vertex a sketch change renamed,
//! mitcad#272). Auto Fix writes what was found into the definitions, so
//! that the result stays as it is and the warnings go, as one undo step.
//!
//! - What was found is read from the warnings themselves
//!   ([`Repair::parse`]): they name the stored reference and exactly what
//!   the computation used in its place, so the fix uses nothing else.
//! - A face, edge or vertex name is replaced wherever the definition holds
//!   it. A region reference in a list of profiles takes every region it was
//!   found as, at its place, each once (the profiles the computation
//!   used); a region reference elsewhere (a loft section, a sheet's panel
//!   slot) takes the main region, the one the computation used there.
//! - A fixed feature's faces made from a region take the region's new key
//!   (`F2:end(r{…})`): a later feature that named them finds them again,
//!   with a warning of its own, which the same Auto Fix fixes too ("also
//!   updated").
//! - Each feature's fix is computed before it is taken: one that would make
//!   a feature that built fail, or that leaves its warning, is not taken,
//!   and the warning stays with the reason. A reference that is gone or is
//!   ambiguous (the feature fails) cannot be fixed: it is reported with
//!   what to do ("pick it again").
//! - A name of a coil's face that may have been saved for another
//!   (mitcad#7056): what the computation used is kept, and the feature is
//!   taken off the coil's list of unsure names
//!   ([`crate::features::FeatureDef::Coil`]'s `unsure_names`).
//! - The whole Auto Fix is one undo step, `Auto Fix <feature>`, `Auto Fix
//!   <group>` for a timeline group's features, or `Auto Fix <n> Features`.
//! - A thread whose face does not fit it (mitcad#1632) has that face fitted
//!   by a change of the value or dimension that sets its diameter
//!   ([`super::thread_fit`]), checked the same way, after the references.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use serde_json::Value;

use super::thread_fit::{AutoFixFit, NoFit, SharedChoice, misses_in, plan_fit};
use super::{DocState, Document, ModelError};
use crate::def_json::{edit_def, walk_references};
use crate::features::coil::is_unsure_name;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::notice::{AMBIGUOUS_AFTER, FoundAfter, found_after};
use crate::recompute::{FeatureResult, FeatureStatus, Recomputed};
use crate::topo::{RegionKey, TopoName};

/// What a warning says the model found in place of a stored reference.
#[derive(Debug, Clone, PartialEq, Eq)]
// A few repairs per Auto Fix, never stored: the topological names stay
// inline.
#[allow(clippy::large_enum_variant)]
pub enum Repair {
    /// A face, edge or vertex found under another name (mitcad#272):
    /// `edge E{…} found as E{…} after a change in Sketch1`, or for another
    /// reason (`notice::found_after`, mitcad#7261).
    Name { stored: TopoName, found: TopoName },
    /// A region of the sketch named `sketch` found as other regions, the
    /// main one first (mitcad#407): `region r{…} found as r{…} + r{…} after
    /// a change in Sketch1`.
    Region {
        sketch: String,
        stored: RegionKey,
        found: Vec<RegionKey>,
    },
}

const FOUND_AS: &str = " found as ";

impl Repair {
    /// The repair a warning names; None for any other warning. A prefix
    /// before the reference (`section 2: `) is allowed.
    pub fn parse(warning: &str) -> Option<Self> {
        let (head, rest) = warning.split_once(FOUND_AS)?;
        let (found, after) = found_after(rest)?;
        let mut words = head.rsplitn(3, ' ');
        let stored = words.next()?;
        match words.next()? {
            "region" => {
                let FoundAfter::Change(sketch) = after else {
                    return None;
                };
                let stored: RegionKey = stored.parse().ok()?;
                let found = found
                    .split(" + ")
                    .map(str::parse)
                    .collect::<Result<Vec<RegionKey>, _>>()
                    .ok()?;
                (!found.is_empty() && !found.contains(&stored)).then(|| Self::Region {
                    sketch: sketch.to_owned(),
                    stored,
                    found,
                })
            }
            "face" | "edge" | "vertex" => {
                let stored: TopoName = stored.parse().ok()?;
                let found: TopoName = found.parse().ok()?;
                (stored != found).then_some(Self::Name { stored, found })
            }
            _ => None,
        }
    }

    /// Writes the repair into a definition's JSON; false when the
    /// definition does not hold the stored reference.
    fn apply(&self, state: &DocState, def: &mut Value) -> bool {
        match self {
            Self::Name { stored, found } => rename(def, stored, &found.to_string()),
            Self::Region {
                sketch,
                stored,
                found,
            } => {
                let sketches: Vec<Value> = state
                    .features
                    .iter()
                    .filter(|f| f.name == *sketch && matches!(f.def, FeatureDef::Sketch(_)))
                    .filter_map(|f| serde_json::to_value(f.uid).ok())
                    .collect();
                let is_reference = |item: &Value| -> bool {
                    item.get("sketch").is_some_and(|s| sketches.contains(s))
                        && item
                            .get("region")
                            .and_then(Value::as_str)
                            .and_then(|r| r.parse::<RegionKey>().ok())
                            .is_some_and(|r| r == *stored)
                };
                regions(def, &is_reference, found)
            }
        }
    }
}

/// Every reference of the JSON that names `stored` names `found` instead.
fn rename(value: &mut Value, stored: &TopoName, found: &str) -> bool {
    walk_references(value, &mut |text| {
        let same = text.parse::<TopoName>().is_ok_and(|name| name == *stored);
        if same {
            found.clone_into(text);
        }
        same
    })
}

/// Every region reference of the JSON (`is_reference`) takes the regions
/// it was found as: in a list of profiles all of them, elsewhere the main
/// one.
fn regions(value: &mut Value, is_reference: &dyn Fn(&Value) -> bool, found: &[RegionKey]) -> bool {
    if is_reference(value) {
        value["region"] = Value::String(found[0].to_string());
        return true;
    }
    match value {
        Value::Object(map) => {
            let mut changed = false;
            for (key, item) in map.iter_mut() {
                changed |= if key == "profiles" {
                    profiles(item, is_reference, found)
                } else {
                    regions(item, is_reference, found)
                };
            }
            changed
        }
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= regions(item, is_reference, found);
            }
            changed
        }
        _ => false,
    }
}

/// A list of profiles: a reference's place takes every region it was found
/// as, in the order found, each once; a region the list already has before
/// that place stays there, and one it has after moves up (the order the
/// computation used them in, so the bodies keep their numbers).
fn profiles(list: &mut Value, is_reference: &dyn Fn(&Value) -> bool, found: &[RegionKey]) -> bool {
    if !list.is_array() {
        return regions(list, is_reference, found);
    }
    let Value::Array(items) = list else {
        return false;
    };
    let mut changed = false;
    while let Some(at) = items.iter().position(is_reference) {
        let reference = items.remove(at);
        let mut place = at;
        for key in found {
            let mut piece = reference.clone();
            piece["region"] = Value::String(key.to_string());
            if items[..place].contains(&piece) {
                continue;
            }
            items.retain(|item| *item != piece);
            items.insert(place, piece);
            place += 1;
        }
        changed = true;
    }
    changed
}

/// The definition with the repairs written into it, and which of them it
/// held; None when it held none (or has no references, a base feature).
fn rewrite(
    state: &DocState,
    entry: &FeatureEntry,
    repairs: &[Repair],
) -> Option<(FeatureDef, Vec<bool>)> {
    if matches!(entry.def, FeatureDef::Base(_)) {
        return None;
    }
    let mut applied = Vec::new();
    let def = edit_def(&entry.def, &mut |value| {
        applied = repairs
            .iter()
            .map(|repair| repair.apply(state, value))
            .collect();
        applied.contains(&true)
    })
    .ok()??;
    Some((def, applied))
}

/// Whether a sketch's warning tells Symmetries that a Mirror wrote before
/// mitcad#3491 and that hold some points twice.
fn is_repeats(warning: &str) -> bool {
    warning.starts_with(crate::sketch::mirror_holds::REPEATS_WARNING)
}

/// Why a sketch's mirror repeats were not rewritten.
const NOT_ONCE: &str =
    "holding each point once would change the sketch's shape or freedom, or leave the repeats";

/// The sketch with the Symmetries a Mirror wrote before mitcad#3491
/// rewritten so that each point is held once (mitcad#3491,
/// [`crate::sketch::mirror_holds::hold_once`]), when both solve with the
/// document's values to the same places with the same freedom and fewer
/// redundant constraints; None otherwise.
fn held_once(
    state: &DocState,
    sketch: &crate::sketch::def::SketchDef,
) -> Option<crate::sketch::def::SketchDef> {
    use crate::sketch::solve::Solved;
    let params = &state.parameters;
    let solve = |def: &crate::sketch::def::SketchDef| -> Option<Solved> {
        def.solve_with(
            &mut |id| {
                params
                    .value(id)
                    .ok_or_else(|| format!("no value of {}", params.name(id)))
            },
            &|id| params.name(id),
        )
        .ok()
    };
    let freedom = |def: &crate::sketch::def::SketchDef| {
        solve(def)
            .filter(|s| s.status.conflicts.is_empty())
            .map(|s| (s.status.dof, s.status.redundant.len()))
    };
    let fixed = crate::sketch::mirror_holds::hold_once(sketch, &freedom)?;
    let (before, after) = (solve(sketch)?, solve(&fixed)?);
    let size = before
        .points
        .values()
        .map(|p| p[0].abs().max(p[1].abs()))
        .fold(1.0, f64::max);
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * size;
    let same_places = before.points.iter().all(|(p, at)| {
        after
            .points
            .get(p)
            .is_some_and(|b| near(at[0], b[0]) && near(at[1], b[1]))
    }) && before
        .radii
        .iter()
        .all(|(c, r)| after.radii.get(c).is_some_and(|s| near(*r, *s)));
    (same_places
        && before.status.dof == after.status.dof
        && after.status.conflicts.is_empty()
        && after.status.redundant.len() < before.status.redundant.len())
    .then_some(fixed)
}

/// Takes the names `uid` holds off the coils' lists of unsure names
/// (mitcad#7056); the positions of the coils that had some.
fn keep_names(state: &mut DocState, uid: FeatureUid) -> Vec<usize> {
    let mut coils = Vec::new();
    for (position, entry) in state.features.iter_mut().enumerate() {
        let listed = matches!(&entry.def, FeatureDef::Coil(coil)
            if coil.unsure_names.iter().any(|unsure| unsure.feature == uid));
        if listed
            && let FeatureDef::Coil(coil) = &mut Arc::make_mut(entry).def
            && coil.keep_names(uid)
        {
            coils.push(position);
        }
    }
    coils
}

/// What a warning or an error says about a reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// Found under another name: Auto Fix writes it.
    Renamed,
    /// Like several (`… is ambiguous after a sketch change: …`, or `after
    /// an earlier change`).
    Tie,
    /// Not there (`the body has no edge E{…}`, `… no longer exists …`,
    /// `Sketch1 has no profile r{…}`).
    Gone,
    /// A sketch's Symmetries that a Mirror wrote before mitcad#3491 and
    /// that hold some points twice: Auto Fix holds each once.
    Repeated,
    /// It may have been saved for another face or edge than it finds
    /// (mitcad#7056): Auto Fix keeps what it finds.
    Unsure,
}

fn problem(message: &str) -> Option<Problem> {
    if is_repeats(message) {
        return Some(Problem::Repeated);
    }
    if is_unsure_name(message) {
        return Some(Problem::Unsure);
    }
    const GONE: [&str; 7] = [
        "has no face ",
        "has no edge ",
        "has no vertex ",
        "has no profile ",
        " no longer exists",
        " does not exist because ",
        // An edge whose faces no longer meet (mitcad#3673).
        " is gone: its faces ",
    ];
    if Repair::parse(message).is_some() {
        Some(Problem::Renamed)
    } else if message.contains(AMBIGUOUS_AFTER) {
        Some(Problem::Tie)
    } else {
        GONE.iter()
            .any(|gone| message.contains(gone))
            .then_some(Problem::Gone)
    }
}

/// The warnings of a thread's faces that do not fit it (mitcad#1632).
fn fit_warnings<S>(result: &FeatureResult<S>) -> Vec<&str> {
    match &result.output {
        Some(output) if result.status.is_ok() => output
            .thread_fits
            .iter()
            .map(|m| m.warning.as_str())
            .collect(),
        _ => Vec::new(),
    }
}

/// The reference problems of a feature's result: its warnings about
/// references and about faces that do not fit a thread, and its error
/// when it is about a reference.
fn problems<S>(result: Option<&FeatureResult<S>>) -> Vec<String> {
    let Some(result) = result else {
        return Vec::new();
    };
    let fits = fit_warnings(result);
    let mut found: Vec<String> = result
        .warnings()
        .iter()
        .filter(|w| problem(w).is_some() || fits.contains(&w.as_str()))
        .cloned()
        .collect();
    if let FeatureStatus::Failed(error) = &result.status
        && problem(error).is_some()
    {
        found.push(error.agent_text().to_owned());
    }
    found
}

/// The result of the feature `uid` at `position` of a recompute.
fn result_at<S>(
    computed: &Recomputed<S>,
    position: usize,
    uid: FeatureUid,
) -> Option<&FeatureResult<S>> {
    computed
        .results
        .get(position)
        .filter(|r| r.uid == uid)
        .or_else(|| computed.result(uid))
}

/// A problem without its suggestions (mitcad#1187), as the summary names
/// it.
fn short(message: &str) -> String {
    message
        .split_once("; existing edges of body")
        .map_or(message, |(head, _)| head)
        .to_owned()
}

/// Why a warning was not fixed (a fix it refused), else what to do.
fn advice(message: &str, refused: Option<&String>) -> String {
    match problem(message) {
        Some(Problem::Tie) => "pick one of them again".to_owned(),
        Some(Problem::Gone) => "pick it again".to_owned(),
        _ => refused
            .cloned()
            .unwrap_or_else(|| "it was not written into the definition".to_owned()),
    }
}

/// Why a renamed reference was not written: the definition does not hold
/// it (it came from elsewhere, such as a sketch it refers to).
const NOT_HELD: &str = "the definition does not hold the reference";

/// A reference problem Auto Fix left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoFixLeft {
    pub feature: FeatureUid,
    /// The feature's name.
    pub name: String,
    /// The warning or the error (without suggestions of edges).
    pub message: String,
    /// What to do, or why it was not fixed.
    pub advice: String,
}

/// What an Auto Fix did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutoFix {
    /// The reference problems of the features asked for, before.
    pub warnings: usize,
    /// Those of them gone after.
    pub fixed: usize,
    /// The features whose definitions changed, in timeline order.
    pub changed: Vec<FeatureUid>,
    /// Those of them not asked for: later features that named the faces a
    /// fix renamed.
    pub followed: Vec<FeatureUid>,
    /// The problems left, in timeline order.
    pub left: Vec<AutoFixLeft>,
    /// The threads' faces fitted to them (mitcad#1632), in timeline order.
    pub fitted: Vec<AutoFixFit>,
    /// The named parameters a fit left for a choice (used elsewhere):
    /// the thread, the parameter, how many other places use it.
    pub choices: Vec<(FeatureUid, String, usize)>,
    /// The filament changes at faces whose faces an edit renamed, written
    /// with the names found (mitcad#1643; an Auto Fix of every feature).
    pub filament_faces: usize,
    /// The undo step's name; None when nothing changed.
    pub label: Option<String>,
    /// The summary: `Auto Fix: 2 of 3 warnings fixed; Hole1: the body has
    /// no edge, pick it again`, in plain words (mitcad#1612: `left` names
    /// the edge for agents).
    pub message: String,
}

fn summary(
    total: usize,
    fixed: usize,
    left: &[AutoFixLeft],
    followed: &[String],
    fitted: &[AutoFixFit],
) -> String {
    if total == 0 && left.is_empty() {
        return "Auto Fix: nothing to fix".to_owned();
    }
    let noun = if total == 1 { "warning" } else { "warnings" };
    let mut text = format!("Auto Fix: {fixed} of {total} {noun} fixed");
    // What the fits changed (mitcad#1632), in words.
    for fit in fitted {
        let _ = write!(text, "; {}: {}", fit.thread_name, fit.summary());
    }
    // In plain words (mitcad#1612): `left` keeps the agents' texts.
    for item in left {
        let _ = write!(
            text,
            "; {}: {}, {}",
            item.name,
            crate::notice::user_message(&item.message),
            item.advice
        );
    }
    if !followed.is_empty() {
        let _ = write!(text, "; also updated: {}", followed.join(", "));
    }
    text
}

/// Remembers why the fix of these warnings of `uid` was not taken.
fn refuse(
    refused: &mut BTreeMap<(FeatureUid, String), String>,
    uid: FeatureUid,
    warnings: &[&String],
    reason: &str,
) {
    for warning in warnings {
        refused.insert((uid, (*warning).clone()), reason.to_owned());
    }
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait AutoFixCommands<K: Kernel> {
    /// How many of the feature's warnings Auto Fix can write into its
    /// definition (the timeline offers Auto Fix when there are any).
    fn auto_fixable(&self, uid: FeatureUid) -> usize;

    /// The named parameters fitting thread `uid`'s faces would change that
    /// other places use too (mitcad#1632): each with how many; Auto Fix
    /// asks for a [`SharedChoice`] then.
    fn auto_fix_choices(&self, uid: FeatureUid) -> Vec<(String, usize)>;

    /// Auto Fix of the features (all when none are given; see the module
    /// docs): one undo step, or none when nothing could be fixed. A
    /// cancelled computation (P7) changes nothing.
    fn auto_fix(&mut self, features: &[FeatureUid]) -> Result<AutoFix, ModelError>;

    /// [`Document::auto_fix`] with what a thread's fit does with a named
    /// parameter that other places use (mitcad#1632): without `choice`
    /// such a fit is not taken and `choices` names the parameter.
    fn auto_fix_with(
        &mut self,
        features: &[FeatureUid],
        choice: Option<SharedChoice>,
    ) -> Result<AutoFix, ModelError>;
}

impl<K: Kernel> AutoFixCommands<K> for Document<K> {
    fn auto_fixable(&self, uid: FeatureUid) -> usize {
        let Some(entry) = self.state.entry(uid) else {
            return 0;
        };
        // A thread's faces whose diameter something Auto Fix can change
        // sets (mitcad#1632), also those that ask for a choice.
        let fits = if matches!(entry.def, FeatureDef::Thread(_)) {
            self.thread_fits(uid)
                .iter()
                .filter(|m| {
                    plan_fit(
                        &self.state,
                        uid,
                        &entry.name,
                        m,
                        Some(SharedChoice::Parameter),
                    )
                    .is_ok()
                })
                .count()
        } else {
            0
        };
        // A sketch's Symmetries a Mirror wrote before mitcad#3491 that hold
        // some points twice, when holding each once keeps the sketch.
        let fits = fits
            + match &entry.def {
                FeatureDef::Sketch(sketch)
                    if self.warnings(uid).iter().any(|w| is_repeats(w))
                        && self.state.editable(entry.component).is_ok()
                        && held_once(&self.state, sketch).is_some() =>
                {
                    1
                }
                _ => 0,
            };
        // Names that may have been saved for others, kept (mitcad#7056).
        let fits = fits
            + if self.state.editable(entry.component).is_ok() {
                let warnings = self.warnings(uid);
                warnings.iter().filter(|w| is_unsure_name(w)).count()
            } else {
                0
            };
        let repairs: Vec<Repair> = self
            .warnings(uid)
            .iter()
            .filter_map(|w| Repair::parse(w.as_str()))
            .collect();
        if repairs.is_empty() || self.state.editable(entry.component).is_err() {
            return fits;
        }
        fits + rewrite(&self.state, entry, &repairs)
            .map_or(0, |(_, applied)| applied.iter().filter(|a| **a).count())
    }

    fn auto_fix_choices(&self, uid: FeatureUid) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for miss in self.thread_fits(uid) {
            if let Some(NoFit::Choice { parameter, others }) = self.fit_question(&miss)
                && !out.iter().any(|(p, _)| *p == parameter)
            {
                out.push((parameter, others));
            }
        }
        out
    }

    fn auto_fix(&mut self, features: &[FeatureUid]) -> Result<AutoFix, ModelError> {
        self.auto_fix_with(features, None)
    }

    fn auto_fix_with(
        &mut self,
        features: &[FeatureUid],
        choice: Option<SharedChoice>,
    ) -> Result<AutoFix, ModelError> {
        let mut asked: Vec<usize> = if features.is_empty() {
            (0..self.state.features.len()).collect()
        } else {
            features
                .iter()
                .map(|uid| self.state.require(*uid))
                .collect::<Result<_, _>>()?
        };
        asked.sort_unstable();
        asked.dedup();
        // The filament changes at faces an edit renamed (mitcad#1643): the
        // design's references too, with an Auto Fix of every feature.
        let filament_faces = if features.is_empty() {
            self.renamed_change_faces()
        } else {
            Vec::new()
        };
        let asked_uids: Vec<FeatureUid> =
            asked.iter().map(|&p| self.state.features[p].uid).collect();
        let before: Vec<(FeatureUid, String)> = asked
            .iter()
            .zip(&asked_uids)
            .flat_map(|(&p, &uid)| {
                problems(result_at(&self.result, p, uid))
                    .into_iter()
                    .map(move |text| (uid, text))
            })
            .collect();
        // Nothing that built may fail because of a fix.
        let built: BTreeSet<FeatureUid> = self
            .result
            .results
            .iter()
            .filter(|r| r.status.is_ok())
            .map(|r| r.uid)
            .collect();

        // Each feature in timeline order, on the state the fixes before it
        // made: all its warnings (None), or those a fix before it made.
        let mut next = self.state.clone();
        let mut computed: Option<Recomputed<K::Shape>> = None;
        let mut work: BTreeMap<usize, Option<BTreeSet<String>>> =
            asked.iter().map(|&p| (p, None)).collect();
        let mut refused: BTreeMap<(FeatureUid, String), String> = BTreeMap::new();
        let mut changed: Vec<usize> = Vec::new();
        // The other features a fix changed: those a fit gave a parameter of
        // their own (mitcad#1632), the coils whose names one keeps
        // (mitcad#7056).
        let mut others: Vec<usize> = Vec::new();
        while let Some((position, only)) = work.pop_first() {
            let entry = next.features[position].clone();
            let uid = entry.uid;
            let last = computed.as_ref().unwrap_or(&self.result);
            let repairs: Vec<(String, Repair)> = result_at(last, position, uid)
                .map_or(&[][..], |r| r.warnings())
                .iter()
                .filter(|w| only.as_ref().is_none_or(|set| set.contains(*w)))
                .filter_map(|w| Repair::parse(w).map(|repair| (w.clone(), repair)))
                .collect();
            // A sketch's Symmetries a Mirror wrote before mitcad#3491 that
            // hold some points twice.
            let repeats: Vec<String> = match entry.def {
                FeatureDef::Sketch(_) => result_at(last, position, uid)
                    .map_or(&[][..], |r| r.warnings())
                    .iter()
                    .filter(|w| only.as_ref().is_none_or(|set| set.contains(*w)))
                    .filter(|w| is_repeats(w))
                    .cloned()
                    .collect(),
                _ => Vec::new(),
            };
            // Names that may have been saved for others (mitcad#7056).
            let unsure: Vec<String> = result_at(last, position, uid)
                .map_or(&[][..], |r| r.warnings())
                .iter()
                .filter(|w| only.as_ref().is_none_or(|set| set.contains(*w)))
                .filter(|w| is_unsure_name(w))
                .cloned()
                .collect();
            if repairs.is_empty() && repeats.is_empty() && unsure.is_empty() {
                continue;
            }
            let warnings: Vec<&String> = repairs.iter().map(|(w, _)| w).collect();
            if let Err(error) = next.editable(entry.component) {
                let all: Vec<&String> = warnings
                    .iter()
                    .copied()
                    .chain(&repeats)
                    .chain(&unsure)
                    .collect();
                refuse(&mut refused, uid, &all, &error.to_string());
                continue;
            }
            let mut def = entry.def.clone();
            let mut fixing: Vec<&String> = Vec::new();
            if !repairs.is_empty() {
                let list: Vec<Repair> = repairs.iter().map(|(_, r)| r.clone()).collect();
                match rewrite(&next, &entry, &list) {
                    Some((repaired, applied)) => {
                        def = repaired;
                        let held = |want: bool| -> Vec<&String> {
                            warnings
                                .iter()
                                .zip(&applied)
                                .filter(|(_, h)| **h == want)
                                .map(|(w, _)| *w)
                                .collect()
                        };
                        fixing = held(true);
                        refuse(&mut refused, uid, &held(false), NOT_HELD);
                    }
                    None => refuse(&mut refused, uid, &warnings, NOT_HELD),
                }
            }
            if !repeats.is_empty() {
                let once = match &def {
                    FeatureDef::Sketch(sketch) => held_once(&next, sketch),
                    _ => None,
                };
                let repeated: Vec<&String> = repeats.iter().collect();
                match once {
                    Some(sketch) => {
                        def = FeatureDef::Sketch(sketch);
                        fixing.extend(repeated);
                    }
                    None => refuse(&mut refused, uid, &repeated, NOT_ONCE),
                }
            }
            fixing.extend(&unsure);
            if fixing.is_empty() {
                continue;
            }
            let mut candidate = next.clone();
            Arc::make_mut(&mut candidate.features[position]).def = def;
            let coils = if unsure.is_empty() {
                Vec::new()
            } else {
                keep_names(&mut candidate, uid)
            };
            let fixed_entry = candidate.features[position].clone();
            if let Err(error) = candidate.check_feature(position, &fixed_entry) {
                refuse(&mut refused, uid, &fixing, &error);
                continue;
            }
            // The later features' warnings before this fix: those it makes
            // (a face it renamed) are its own to fix.
            let later_before: Vec<Vec<String>> = (position + 1..next.features.len())
                .map(|p| {
                    result_at(last, p, next.features[p].uid)
                        .map_or_else(Vec::new, |r| r.warnings().to_vec())
                })
                .collect();
            let result = self.compute_after(&candidate)?;
            if let Some(broken) = result
                .results
                .iter()
                .find(|r| built.contains(&r.uid) && matches!(r.status, FeatureStatus::Failed(_)))
            {
                let name = candidate
                    .entry(broken.uid)
                    .map_or_else(|| broken.uid.to_string(), |e| e.name.clone());
                refuse(
                    &mut refused,
                    uid,
                    &fixing,
                    &format!("fixing it would make {name} fail"),
                );
                continue;
            }
            let now: Vec<String> =
                result_at(&result, position, uid).map_or_else(Vec::new, |r| r.warnings().to_vec());
            if fixing.iter().all(|w| now.contains(*w)) {
                refuse(
                    &mut refused,
                    uid,
                    &fixing,
                    "the warning stays with the names found",
                );
                continue;
            }
            for (offset, old) in later_before.iter().enumerate() {
                let p = position + 1 + offset;
                let Some(later) = result_at(&result, p, candidate.features[p].uid) else {
                    continue;
                };
                let made: BTreeSet<String> = later
                    .warnings()
                    .iter()
                    .filter(|w| !old.contains(*w) && Repair::parse(w).is_some())
                    .cloned()
                    .collect();
                if made.is_empty() {
                    continue;
                }
                // (A feature that fixes all its warnings already keeps None.)
                if let Some(set) = work.entry(p).or_insert_with(|| Some(BTreeSet::new())) {
                    set.extend(made);
                }
            }
            next = candidate;
            computed = Some(result);
            changed.push(position);
            others.extend(coils);
        }

        // The threads' faces that do not fit them (mitcad#1632), each on
        // the state the fixes before it made.
        let mut fitted: Vec<AutoFixFit> = Vec::new();
        let mut fitted_positions: Vec<usize> = Vec::new();
        let mut choices: Vec<(FeatureUid, String, usize)> = Vec::new();
        for &position in &asked {
            let entry = next.features[position].clone();
            if !matches!(entry.def, FeatureDef::Thread(_)) {
                continue;
            }
            let uid = entry.uid;
            let mut tried: BTreeSet<String> = BTreeSet::new();
            loop {
                let misses = misses_in(computed.as_ref().unwrap_or(&self.result), uid);
                let Some(miss) = misses
                    .into_iter()
                    .find(|m| !tried.contains(&m.face.to_string()))
                else {
                    break;
                };
                let face = miss.face.to_string();
                tried.insert(face.clone());
                let plan = match plan_fit(&next, uid, &entry.name, &miss, choice) {
                    Ok(plan) => plan,
                    Err(why) => {
                        if let NoFit::Choice { parameter, others } = &why {
                            choices.push((uid, parameter.clone(), *others));
                        }
                        refused.insert((uid, miss.warning.clone()), why.advice(miss.internal));
                        continue;
                    }
                };
                match self.try_fit(&next, &plan, uid, &face, &built)? {
                    Ok((candidate, result)) => {
                        next = candidate;
                        computed = Some(result);
                        if let Some(own) = &plan.own
                            && let Some(p) = next.position(own.feature)
                            && !others.contains(&p)
                        {
                            others.push(p);
                        }
                        fitted.push(plan.fit);
                        if !fitted_positions.contains(&position) {
                            fitted_positions.push(position);
                        }
                    }
                    Err(why) => {
                        refused.insert((uid, miss.warning.clone()), why);
                    }
                }
            }
        }

        let changed_uids: Vec<FeatureUid> = changed
            .iter()
            .map(|&p| self.state.features[p].uid)
            .collect();
        // The fitted threads name the step too (`Auto Fix Thread2`).
        let mut named_uids = changed_uids.clone();
        for &p in &fitted_positions {
            let uid = self.state.features[p].uid;
            if !named_uids.contains(&uid) {
                named_uids.push(uid);
            }
        }
        let label = if !named_uids.is_empty() {
            Some(self.auto_fix_label(&asked_uids, &named_uids))
        } else if !filament_faces.is_empty() {
            Some("Auto Fix Filament Changes".to_owned())
        } else {
            None
        };
        if let Some(label) = &label {
            let entries: Vec<(usize, Arc<FeatureEntry>)> = changed
                .iter()
                .chain(&others)
                .map(|&p| (p, next.features[p].clone()))
                .collect();
            let label = label.clone();
            // The fits' parameters, as the last fit left them (only fits
            // change parameters).
            let parameters = (!fitted.is_empty()).then(|| next.parameters.clone());
            let faces = filament_faces.clone();
            self.apply(|state| {
                for (p, entry) in entries {
                    state.features[p] = entry;
                }
                // The filament changes' faces by the names found.
                for (s, e, found) in faces {
                    if let Some(change) = state
                        .filament_changes
                        .get_mut(s)
                        .and_then(|schedule| schedule.changes.get_mut(e))
                        && let Some(crate::features::geom_ref::GeomRef::Face { face, .. }) =
                            &mut change.at
                    {
                        *face = found;
                    }
                }
                if let Some(parameters) = parameters {
                    state.parameters = parameters;
                }
                Ok((label, ()))
            })?;
        }

        // What is left, in timeline order: the problems of the features
        // asked for and of those it followed to.
        let followed: Vec<FeatureUid> = changed_uids
            .iter()
            .copied()
            .filter(|u| !asked_uids.contains(u))
            .collect();
        let mut reported: Vec<(usize, FeatureUid)> = asked
            .iter()
            .copied()
            .zip(asked_uids.iter().copied())
            .chain(
                followed
                    .iter()
                    .filter_map(|&u| self.state.position(u).map(|p| (p, u))),
            )
            .collect();
        reported.sort_unstable();
        let name = |uid: FeatureUid| {
            self.state
                .entry(uid)
                .map_or_else(|| uid.to_string(), |e| e.name.clone())
        };
        let mut left = Vec::new();
        let mut now: BTreeMap<FeatureUid, Vec<String>> = BTreeMap::new();
        for &(position, uid) in &reported {
            let texts = problems(result_at(&self.result, position, uid));
            for text in &texts {
                left.push(AutoFixLeft {
                    feature: uid,
                    name: name(uid),
                    message: short(text),
                    advice: advice(text, refused.get(&(uid, text.clone()))),
                });
            }
            now.insert(uid, texts);
        }
        let fixed = before
            .iter()
            .filter(|(uid, text)| !now.get(uid).is_some_and(|texts| texts.contains(text)))
            .count();
        let followed_names: Vec<String> = followed.iter().map(|&u| name(u)).collect();
        let mut message = summary(before.len(), fixed, &left, &followed_names, &fitted);
        // The filament changes' faces found again (mitcad#1643).
        let alone = before.is_empty() && left.is_empty();
        match (filament_faces.len(), alone) {
            (0, _) => {}
            (1, true) => message = "Auto Fix: the face of a filament change found again".to_owned(),
            (1, false) => message.push_str("; the face of a filament change found again"),
            (n, true) => {
                message = format!("Auto Fix: the faces of {n} filament changes found again");
            }
            (n, false) => {
                let _ = write!(message, "; the faces of {n} filament changes found again");
            }
        }
        Ok(AutoFix {
            warnings: before.len(),
            fixed,
            changed: changed_uids,
            followed,
            left,
            fitted,
            choices,
            filament_faces: filament_faces.len(),
            label,
            message,
        })
    }
}

/// This crate's own part of the methods above.
pub(crate) trait AutoFixOps<K: Kernel> {
    /// The undo step's name: the one feature fixed, the timeline group
    /// asked for, or how many features were fixed.
    fn auto_fix_label(&self, asked: &[FeatureUid], changed: &[FeatureUid]) -> String;
}

impl<K: Kernel> AutoFixOps<K> for Document<K> {
    fn auto_fix_label(&self, asked: &[FeatureUid], changed: &[FeatureUid]) -> String {
        if asked.len() > 1
            && let Some(group) = self.state.groups.iter().find(|g| {
                g.features.len() == asked.len() && g.features.iter().all(|u| asked.contains(u))
            })
        {
            return format!("Auto Fix {}", group.name);
        }
        let own: Vec<FeatureUid> = changed
            .iter()
            .copied()
            .filter(|u| asked.contains(u))
            .collect();
        match own.as_slice() {
            [one] => format!(
                "Auto Fix {}",
                self.state
                    .entry(*one)
                    .map_or_else(|| one.to_string(), |e| e.name.clone())
            ),
            _ => format!("Auto Fix {} Features", own.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_parse_as_repairs() {
        let region = Repair::parse(
            "region r{c1[c4,c2],c2[c1,c3]} found as r{c1[c4,c5]} + r{c5[c1,c3]} \
             after a change in Sketch 1",
        );
        assert_eq!(
            region,
            Some(Repair::Region {
                sketch: "Sketch 1".to_owned(),
                stored: "r{c1[c4,c2],c2[c1,c3]}".parse().unwrap(),
                found: vec![
                    "r{c1[c4,c5]}".parse().unwrap(),
                    "r{c5[c1,c3]}".parse().unwrap()
                ],
            })
        );
        let edge = Repair::parse(
            "section 2: edge E{F2:a|F2:b} found as E{F2:a|F2:c} after a change in Sketch1",
        );
        assert_eq!(
            edge,
            Some(Repair::Name {
                stored: "E{F2:a|F2:b}".parse().unwrap(),
                found: "E{F2:a|F2:c}".parse().unwrap(),
            })
        );
        // The reasons that name no sketch (mitcad#7261).
        for (warning, stored, found) in [
            (
                "face F2:side(c1)#0 found as F2:side(c1) after an earlier change joined its pieces",
                "F2:side(c1)#0",
                "F2:side(c1)",
            ),
            (
                "edge E{F2:a|F2:b#0} found as E{F2:a|F2:b#1} after an earlier change renumbered \
                 the pieces of its face",
                "E{F2:a|F2:b#0}",
                "E{F2:a|F2:b#1}",
            ),
        ] {
            assert_eq!(
                Repair::parse(warning),
                Some(Repair::Name {
                    stored: stored.parse().unwrap(),
                    found: found.parse().unwrap(),
                }),
                "{warning}"
            );
            assert_eq!(problem(warning), Some(Problem::Renamed), "{warning}");
        }
        for other in [
            "a loft section is one region; of the pieces of r{c1} the first is used",
            "fillet built as rings",
            "face F2:a found as nothing after a change in Sketch1",
        ] {
            assert_eq!(Repair::parse(other), None, "{other}");
        }
    }

    #[test]
    fn problems_are_told_apart() {
        assert_eq!(
            problem("face F2:a found as F2:b after a change in Sketch1"),
            Some(Problem::Renamed)
        );
        assert_eq!(
            problem("F2:side(c1[c4,c2]) is ambiguous after a sketch change: F2:x, F2:y"),
            Some(Problem::Tie)
        );
        assert_eq!(
            problem("F5:chamfer(F3:a#2) is ambiguous after an earlier change: F2:x, F2:y"),
            Some(Problem::Tie)
        );
        assert_eq!(
            problem("the body has no edge E{F2:a|F2:b}"),
            Some(Problem::Gone)
        );
        assert_eq!(problem("Sketch1 has no profile r{c1}"), Some(Problem::Gone));
        assert_eq!(
            problem(
                "edge E{F2:a|F3:b} is gone: its faces F2:a and F3:b are on the body but no longer meet"
            ),
            Some(Problem::Gone)
        );
        assert_eq!(problem("fillet built as rings"), None);
        assert_eq!(
            problem(
                "edge E{F1:a|F2:side0_whole}#1 may be another than the one picked, as the coil's \
                 faces are built in pieces now: keep it with Auto Fix, or pick the right one"
            ),
            Some(Problem::Unsure)
        );
        assert_eq!(
            short("the body has no edge E{x}; existing edges of body F2.b0 that share …"),
            "the body has no edge E{x}"
        );
    }

    #[test]
    fn a_split_region_takes_its_place_in_a_list_once() {
        let found: Vec<RegionKey> = vec!["r{c2}".parse().unwrap(), "r{c3}".parse().unwrap()];
        let is_reference = |item: &Value| -> bool {
            item.get("sketch") == Some(&Value::from("F1"))
                && item.get("region").and_then(Value::as_str) == Some("r{c1}")
        };
        let profile = |region: &str| serde_json::json!({"sketch": "F1", "region": region});
        // Another sketch's region of the same key is not the reference.
        let mut def = serde_json::json!({
            "profiles": [profile("r{c4}"), profile("r{c1}"), profile("r{c9}"), profile("r{c3}"),
                         {"sketch": "F7", "region": "r{c1}"}],
            "section": profile("r{c1}"),
        });
        assert!(regions(&mut def, &is_reference, &found));
        assert_eq!(
            def["profiles"],
            serde_json::json!([profile("r{c4}"), profile("r{c2}"), profile("r{c3}"),
                               profile("r{c9}"), {"sketch": "F7", "region": "r{c1}"}])
        );
        // Elsewhere the main region.
        assert_eq!(def["section"], profile("r{c2}"));
        assert!(!regions(&mut def, &is_reference, &found));
    }

    #[test]
    fn a_name_is_replaced_wherever_the_definition_holds_it() {
        let stored: TopoName = "F2:side(c1[c4,c2])".parse().unwrap();
        let mut def = serde_json::json!({
            "faces": ["F2:side(c1[c4,c2])", "F2:side(c3[c2,c4])"],
            "plane": {"body": "F2.b0", "face": "F2:side(c1[c4,c2])"},
            "distance": "\u{1}0",
        });
        assert!(rename(&mut def, &stored, "F2:side(c1[c4,c9])"));
        assert_eq!(
            def,
            serde_json::json!({
                "faces": ["F2:side(c1[c4,c9])", "F2:side(c3[c2,c4])"],
                "plane": {"body": "F2.b0", "face": "F2:side(c1[c4,c9])"},
                "distance": "\u{1}0",
            })
        );
        assert!(!rename(&mut def, &stored, "F2:side(c1[c4,c9])"));
    }
}
