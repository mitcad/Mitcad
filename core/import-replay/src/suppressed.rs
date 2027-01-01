// SPDX-License-Identifier: MIT
//! Items suppressed in the file (mitcad#180): they come in as suppressed
//! features with their definitions, so that unsuppressing them in Mitcad
//! builds them.
//!
//! - A modelling item suppressed in the file (`isSuppressed`, which the
//!   stream decoder reads from the state bytes of the item's tail,
//!   [`mitcad_dump::item_state`]) is translated as any other
//!   item, and its first definition that builds is taken (the candidates a
//!   proven rule decoded first, no guesses: nothing could check one). The
//!   file keeps no result for it, so no history state checks the
//!   definition; its note says so ([`SUPPRESSED_UNCHECKED`]).
//! - Items suppressed in a row (a suppressed extrusion and the suppressed
//!   fillets of its edges, the suppressed sketch of a suppressed
//!   extrusion) stay built until the next item that is not suppressed, so
//!   that each is translated on the bodies the ones before it make, as
//!   they were made in the file; then they are suppressed together, and
//!   the bodies are as before them. An item whose
//!   definitions do not build on those bodies is tried again on the bodies
//!   without them (it may have been made while they were suppressed).
//! - An item suppressed through an item it depends on, or one whose
//!   definitions built nothing on the bodies (a cut that cuts into no
//!   body), whose definitions do not build on the bodies as they are, is
//!   tried again with the features of the runs closed before it built
//!   (mitcad#4177): the file made it while they were, and a sketch or
//!   another item that is not suppressed between them closed their run (a
//!   suppressed cut into the material of suppressed revolutions after their
//!   sketch; the suppressed fillets of that cut's edges after an extrusion
//!   that is not). When it builds there, those features join its run. The
//!   features of a run are suppressed and unsuppressed all at once, in one
//!   recompute (mitcad#4532). That rebuild gives up at the first feature
//!   that fails among them and the features that built before, and when
//!   the item's time is over (mitcad#4795); the placeholder's note then
//!   says so. Only the features of those runs in a component the item
//!   reads (its own, those of the features its definitions name) or that
//!   cut across components are built again; where there are none, the
//!   retry is not tried. An item whose edges found by their names did not
//!   build reads the components of their bodies (mitcad#4929). Each
//!   feature that built before is given a time of its own there, from how
//!   long it took then; one that runs longer ends the retry inside its
//!   evaluation (mitcad#4929).
//! - Where no definition builds (no translation, only guesses, the
//!   definitions fail, or the import gave up on the item), the suppressed
//!   placeholder of mitcad#170 stays, its note giving the reason.
//! - An item that failed in the file (its timeline health an error: the
//!   part reader's fillets and holes that changed nothing in the stored
//!   bodies, mitcad#2929) and whose definitions do not build here either
//!   comes in suppressed with its first definition a proven rule decoded,
//!   unbuilt ([`SUPPRESSED_FAILED`]).
//! - Suppressed sketches and construction geometry come in as usual and
//!   are suppressed with their run.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use mitcad_dump::Suppression;
use mitcad_dump::TimelineItem;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::monitor::{EVALUATION_TOO_LONG, MUST_BUILD_FAILED};
use mitcad_model::{BodyUid, ComponentUid, FeatureUid, ParamId, RecomputeMonitor};
use serde::Serialize;

use crate::history::{self, Sig};
use crate::report::Outcome;
use crate::{Candidate, Importer, halts, trace_clock, tracing};

/// A trace line with the time (`MITCAD_IMPORT_TRACE`).
macro_rules! trace {
    ($($arg:tt)*) => {
        if tracing() {
            eprintln!("import: [{:.2}] {}", trace_clock(), format!($($arg)*));
        }
    };
}

/// The note of an item suppressed in the file.
pub(crate) const SUPPRESSED: &str = "suppressed in the file";

/// The note of an item suppressed in the file that came in as a
/// suppressed feature.
pub const SUPPRESSED_UNCHECKED: &str =
    "suppressed in the file; not checked against the file's history";

/// The note of a removal suppressed in the file that came in suppressed
/// with its definition, unbuilt (mitcad#1802).
pub const SUPPRESSED_REMOVAL: &str = "suppressed in the file; its body is one the item suppressed before it made; not built or checked against the file's history";

/// The note of a move or copy of bodies suppressed in the file that came
/// in suppressed with its definition, unbuilt, as bodies it takes are
/// ones items suppressed before it made (mitcad#1808).
pub const SUPPRESSED_UNBUILT: &str = "suppressed in the file; it takes bodies items suppressed before it made; not built or checked against the file's history";

/// The note of an item that failed in the file (the timeline's health an
/// error, it changed nothing there) whose definition does not build here
/// either: suppressed with its definition, unbuilt (mitcad#2929).
pub const SUPPRESSED_FAILED: &str = "failed in the file, suppressed; it does not build here either; not built or checked against the file's history";

/// The health the timeline gives an item that failed in the file.
const FAILED_HEALTH: &str = "ErrorFeatureHealthState";

/// The note of an item after the timeline marker in the file.
pub(crate) const ROLLED_BACK: &str = "rolled back in the file (after its timeline marker)";

/// The note of an item after the timeline marker in the file that came in
/// as a feature.
pub const ROLLED_BACK_UNCHECKED: &str =
    "rolled back in the file (after its timeline marker); not checked against the file's history";

/// What a placeholder's note adds for an item suppressed only through an
/// item it depends on: the faces its inputs name may be those of that
/// item's result, which no stored state holds.
const THROUGH_ANOTHER: &str = " (suppressed through an item it depends on)";

/// What a placeholder's note adds when its retry with the features of the
/// runs suppressed before it built again ([`Importer::with_closed_runs`],
/// mitcad#4795) gave up as a feature that builds without them failed.
pub const CLOSED_RUNS_BREAK: &str = "with the items suppressed in the file before it built again, a feature that builds without them fails, so it was not tried there";

/// The same where a feature that built without them took far longer than
/// it did then ([`retry_evaluation_time`], mitcad#4929).
pub const CLOSED_RUNS_TOO_LONG: &str = "with the items suppressed in the file before it built again, a feature that builds without them took far longer than it did then, so it was not tried there";

/// The time a feature that built in `time` may take in the retry with the
/// features of the closed runs built again ([`Importer::with_closed_runs`],
/// `RecomputeMonitor::limit_evaluations`, mitcad#4929): ten times that, at
/// least 5 s. A reported design's chamfer that had built went through over
/// a hundred tries in one evaluation there, for minutes, without failing,
/// and neither the stop at the first feature that fails nor the item's
/// time, which runs on the import's paced clock, ended it before the
/// check's limit.
pub fn retry_evaluation_time(time: Duration) -> Duration {
    time.saturating_mul(10).max(Duration::from_secs(5))
}

/// The same where the item's time was over while they were built again.
pub const CLOSED_RUNS_OUT_OF_TIME: &str =
    "the item's time was over while the items suppressed in the file before it were built again";

/// The same where building them again was refused for another reason
/// (a stop request, low memory).
const CLOSED_RUNS_REFUSED: &str =
    "the items suppressed in the file before it could not be built again";

/// What [`Importer::with_closed_runs`] gives: None where it was not
/// tried; the definition that came in; or why the retry gave up (None
/// where its definitions did not build there either).
type ClosedRunsRetry = Option<Result<(Vec<FeatureUid>, Candidate), Option<&'static str>>>;

/// Why a suppressed item after the fallback to the stored bodies is not
/// translated: those bodies are the end of the timeline.
const AFTER_STORED: &str = "after the fallback to the stored bodies (no history to continue from)";

/// The items suppressed in the file in a row, built until the next item
/// that is not.
#[derive(Debug, Default)]
pub struct Run {
    /// The bodies before the run's first item.
    before: Option<Vec<Sig>>,
    /// The features the run's items made, in order.
    features: Vec<FeatureUid>,
    /// Why a fillet's or chamfer's edges found by their names did not
    /// build, from its last translation (its other definitions are the
    /// history's guesses).
    pub(crate) named_error: Option<String>,
    /// The timeline position of the first item after the marker in the
    /// file, when the timeline ends with such items only ([`rolled_from`]).
    pub(crate) rolled_from: Option<usize>,
    /// The number of features before that item's.
    marker: Option<usize>,
    /// While a suppressed item is translated with the bodies suppressed
    /// features before it would make (mitcad#1808,
    /// [`Importer::unbuilt_body`]): how many of its body inputs are such
    /// bodies.
    pub(crate) unbuilt: Option<std::cell::Cell<usize>>,
    /// The names of the fillet and chamfer edges found so far that the
    /// decoder had no state to look for in, with the replay's faces they
    /// are (`unstated_names`, mitcad#4003).
    pub(crate) unstated: std::cell::RefCell<crate::unstated_names::Learned>,
    /// The features of the runs closed so far, suppressed again, in
    /// timeline order ([`Importer::with_closed_runs`], mitcad#4177).
    closed: Vec<FeatureUid>,
    /// What the definitions of the suppressed item tried now name
    /// ([`Importer::with_closed_runs`], mitcad#4795).
    named: Named,
    /// The components of the bodies whose edges, found by their names, the
    /// suppressed item tried now could not take ([`Run::named_edges_on`],
    /// mitcad#4929).
    edges_on: EdgesOn,
    /// The body inputs found by their records (`Importer::recorded_body`,
    /// mitcad#4207).
    pub(crate) recorded: std::cell::RefCell<Vec<Recorded>>,
}

/// The features the definitions of a suppressed item name (its sketches,
/// the makers of its bodies, the features of its topological names), from
/// every definition translated for it so far (mitcad#4795).
#[derive(Debug, Default)]
enum Named {
    /// No definition was translated.
    #[default]
    Nothing,
    /// Those the definitions name, every one of them read.
    Features(BTreeSet<FeatureUid>),
    /// A definition could not be read: what they name is not known.
    Unknown,
}

impl Named {
    /// Adds what `def`, a definition in its command form, names.
    fn add(&mut self, def: &serde_json::Value) {
        if matches!(self, Named::Unknown) {
            return;
        }
        let read = serde_json::from_value::<FeatureDef<ValueInput>>(def.clone())
            .ok()
            .and_then(|def| {
                def.map_params(&mut |_, _| Ok::<_, ()>(ParamId::from_raw(0)))
                    .ok()
            });
        match (read, &mut *self) {
            (Some(def), Named::Features(named)) => named.extend(def.references().features),
            (Some(def), _) => *self = Named::Features(def.references().features),
            (None, _) => *self = Named::Unknown,
        }
    }
}

/// The components of the bodies a suppressed item's edges found by their
/// names are on, where those edges did not build (mitcad#4929).
#[derive(Debug, Default)]
enum EdgesOn {
    /// No such edges.
    #[default]
    Nothing,
    /// Those components.
    Components(BTreeSet<ComponentUid>),
    /// An edge names a component the import does not know.
    Unknown,
}

impl Run {
    /// A fillet's or chamfer's edges found by their names did not build, or
    /// the faces of an extrusion's profile were not found (W-167):
    /// the components of their bodies, each edge's (None for a component
    /// the import does not know), for the retry of the suppressed item
    /// with the closed runs built again ([`Importer::closed_runs_read`],
    /// mitcad#4929). The decoder looks for them in their component's
    /// history: the item's own, or the one an input names (mitcad#161).
    pub(crate) fn named_edges_on(
        &mut self,
        components: impl IntoIterator<Item = Option<ComponentUid>>,
    ) {
        for component in components {
            match (component, &mut self.edges_on) {
                (_, EdgesOn::Unknown) => return,
                (None, _) => self.edges_on = EdgesOn::Unknown,
                (Some(c), EdgesOn::Components(on)) => {
                    on.insert(c);
                }
                (Some(c), EdgesOn::Nothing) => {
                    self.edges_on = EdgesOn::Components(BTreeSet::from([c]));
                }
            }
        }
    }
}

/// A body input found by its record: the record's source, the history
/// state the replay stood for, the replay's body and the stored body's id.
pub(crate) type Recorded = (String, Option<usize>, BodyUid, u64);

impl Run {
    /// Whether features of items suppressed in the file are built now: the
    /// run's own, before the run is suppressed as one, or those of the runs
    /// closed before, unsuppressed to try an item with them
    /// ([`Importer::with_closed_runs`]). A body input's record then names
    /// the body as it was before them (mitcad#4207, `Importer::recorded_body`).
    pub(crate) fn any_built<K: mitcad_model::Kernel>(
        &self,
        doc: &mitcad_model::Document<K>,
    ) -> bool {
        self.features
            .iter()
            .chain(&self.closed)
            .any(|uid| doc.feature(*uid).is_some_and(|f| !f.suppressed))
    }
}

/// The timeline position of the first item after the timeline marker in
/// the file (rolled back), when every item from there on is rolled back
/// too or makes no feature; else none, and the items come in as they would
/// without the marker (an item of a component inserted from another design
/// comes after the root's last item and is not rolled back).
pub(crate) fn rolled_from(items: &[TimelineItem]) -> Option<usize> {
    let first = items.iter().position(|i| i.is_rolled_back == Some(true))?;
    items[first..]
        .iter()
        .all(|i| {
            i.is_rolled_back == Some(true)
                || matches!(crate::classify(i.object_type()), crate::Class::NoGeometry)
        })
        .then_some(first)
}

/// How the modelling items suppressed in the file came in (mitcad#180).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SuppressedReport {
    /// As suppressed features with their definitions.
    pub suppressed_as_features: usize,
    /// As suppressed placeholders (their definitions did not come in).
    pub suppressed_as_placeholders: usize,
    /// Of those two counts, the items suppressed only through an item they
    /// depend on (the state bytes `010000`); the others are
    /// suppressed themselves.
    #[serde(skip_serializing_if = "is_zero")]
    pub suppressed_indirectly: usize,
    /// Modelling items after the timeline marker in the file (rolled back),
    /// as features after the marker with their definitions.
    #[serde(skip_serializing_if = "is_zero")]
    pub rolled_back_as_features: usize,
    /// Those whose definitions did not come in (placeholders).
    #[serde(skip_serializing_if = "is_zero")]
    pub rolled_back_as_placeholders: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl SuppressedReport {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// An item suppressed in the file is next: a run starts unless one is
    /// open.
    pub(crate) fn begin_suppressed_run(&mut self) {
        if self.suppressed.before.is_none() {
            self.suppressed.before = Some(self.current_sigs());
        }
    }

    /// An item that is not suppressed in the file is next (or the timeline
    /// ends): the open run's features are suppressed, all at once.
    pub(crate) fn close_suppressed_run(&mut self) {
        let Some(before) = self.suppressed.before.take() else {
            return;
        };
        let features = std::mem::take(&mut self.suppressed.features);
        if features.is_empty() {
            return;
        }
        // All at once, in one recompute (mitcad#4532); where that is
        // refused, one at a time, the last first, to name the one refused.
        let one_by_one = self.doc.set_suppressed_many(&features, true).is_err();
        for uid in features.iter().rev().filter(|_| one_by_one) {
            if let Err(e) = self.doc.set_suppressed(*uid, true) {
                let name = self.doc.feature(*uid).map(|f| f.name.clone());
                self.report.warnings.push(format!(
                    "{}, suppressed in the file, could not be suppressed: {e}",
                    name.as_deref().unwrap_or("?")
                ));
            }
        }
        let after = self.current_sigs();
        if !history::bodies_distance(&before, &after).is_some_and(|(_, exact)| exact) {
            self.report.warnings.push(format!(
                "the bodies after {} features suppressed in the file differ from the bodies \
                 before them",
                features.len()
            ));
        }
        self.suppressed.closed.extend(features);
    }

    /// A sketch or construction feature suppressed in the file came in
    /// (report entry `at`): its features join the run.
    pub(crate) fn suppressed_in_run(&mut self, at: usize) {
        let item = &mut self.report.items[at];
        if item.features.is_empty() {
            return;
        }
        let uids: Vec<FeatureUid> = item
            .features
            .iter()
            .filter_map(|f| f.parse().ok())
            .collect();
        item.note = Some(match item.note.take() {
            Some(n) if !n.is_empty() => format!("{n}; {SUPPRESSED}"),
            _ => SUPPRESSED.to_owned(),
        });
        self.suppressed.features.extend(uids);
        self.note_suppressed(at);
    }

    /// A modelling item suppressed in the file (report entry `at`): a
    /// suppressed feature with its definition, else a placeholder.
    pub(crate) fn suppressed_item(&mut self, at: usize, index: i64, item: &TimelineItem) {
        // (A component made from bodies uses no sketch.)
        let originals = if item.object_type() == Some("ComponentFromBodies") {
            Vec::new()
        } else {
            self.sketches_into_component(at, index, item)
        };
        self.suppressed.named = Named::Nothing;
        self.suppressed.edges_on = EdgesOn::Nothing;
        let mut tried = self.suppressed_definition(index, item);
        if let Err(e) = &tried
            && !halts(e)
            && !self.suppressed.features.is_empty()
        {
            // Perhaps made while the items before it were suppressed: on
            // the bodies without them; when it builds there, they are
            // suppressed and a run starts with it, else they stay built.
            trace!(
                "{}: on the bodies without the suppressed items before it",
                crate::item_name(item)
            );
            let depth = self.doc.undo_depth();
            let run = self.suppressed.features.clone();
            let all = self.doc.set_suppressed_many(&run, true).is_ok();
            match all.then(|| self.suppressed_definition(index, item)) {
                Some(Ok(added)) => {
                    // (Its run's features before it, suppressed now, are a
                    // closed run.)
                    let run = std::mem::take(&mut self.suppressed.features);
                    self.suppressed.closed.extend(run);
                    tried = Ok(added);
                }
                _ => self.undo_to(depth),
            }
        }
        // Suppressed only through an item it depends on: the
        // item suppressed itself is before it, in this run or an earlier
        // one.
        let indirect = item.suppression() == Some(Suppression::Indirect);
        // Why the retry with the closed runs built again gave up, in words
        // (mitcad#4795).
        let mut retried = None;
        if let Err(e) = &tried
            && !halts(e)
            && (indirect || crate::symptom(e))
        {
            match self.with_closed_runs(index, item) {
                Some(Ok(added)) => tried = Ok(added),
                Some(Err(why)) => retried = why,
                None => {}
            }
        }
        self.sketches.extend(originals);
        if indirect {
            self.report.suppressed.suppressed_indirectly += 1;
        }
        match tried {
            Ok((uids, c)) => {
                trace!(
                    "{}: suppressed in the file, came in as {}",
                    crate::item_name(item),
                    crate::summary(&c)
                );
                self.accept_unchecked(at, index, &uids, &c, SUPPRESSED_UNCHECKED);
                self.suppressed.features.extend(uids.iter().copied());
                self.note_suppressed(at);
                self.report.suppressed.suppressed_as_features += 1;
            }
            Err(reason) => {
                // A removal, move or copy of bodies a feature suppressed
                // before it made (mitcad#1802, mitcad#1808): suppressed with
                // its definition, unbuilt.
                if let Some((uid, c)) = self.suppressed_unbuilt(index, item) {
                    let note = if item.object_type() == Some("RemoveFeature") {
                        SUPPRESSED_REMOVAL
                    } else {
                        SUPPRESSED_UNBUILT
                    };
                    self.accept_unchecked(at, index, &[uid], &c, note);
                    self.report.suppressed.suppressed_as_features += 1;
                    return;
                }
                // One that failed in the file and does not build here
                // either: suppressed with its definition, unbuilt.
                if let Some((uid, c)) = self.failed_unbuilt(index, item, &reason) {
                    self.accept_unchecked(at, index, &[uid], &c, SUPPRESSED_FAILED);
                    self.report.suppressed.suppressed_as_features += 1;
                    return;
                }
                // Any other the same way where the parametric history is
                // preserved (mitcad#7372).
                if self.suppressed_kept(at, index, item, &reason) {
                    self.report.suppressed.suppressed_as_features += 1;
                    return;
                }
                let through = if indirect { THROUGH_ANOTHER } else { "" };
                let retried = retried.map(|why| format!("; {why}")).unwrap_or_default();
                self.note(
                    at,
                    Outcome::Skipped,
                    format!(
                        "{SUPPRESSED}; its definition did not come in: {reason}{through}{retried}"
                    ),
                );
                self.placeholder(at);
                self.report.suppressed.suppressed_as_placeholders += 1;
            }
        }
    }

    /// A suppressed item whose definitions did not build on the bodies as
    /// they are, tried again with the features of the runs of items
    /// suppressed in the file that were closed before it built
    /// (mitcad#4177): the file made it while they were. A reported design
    /// suppresses two revolutions, a cut into the material they add and the
    /// fillets of that cut's edges; the cut's sketch, which is not
    /// suppressed, closed the revolutions' run, and an extrusion that is not
    /// closed the cut's before the fillets, so the cut cut into no body and
    /// the fillets' edges were on no body. Those features are unsuppressed
    /// in timeline order; they, and every feature that built before, must
    /// build. When a definition of the item builds there, they join its run
    /// (suppressed again with it), else they are suppressed
    /// again as they were. None where there are none to build again; else
    /// the definition, or why the retry gave up, in words (None where its
    /// definitions did not build there either).
    ///
    /// The rebuild gives up at the first of those features, or of the
    /// features that built before, that fails (mitcad#4795: a reported
    /// design's suppressed join, 120 items after a suppressed fillet,
    /// rebuilt every feature after the fillet, its modelled threads and a
    /// long rounding, for 114 to 190 s before it found that they did not
    /// all build), and when the item's time is over (mitcad#69): the
    /// command is refused and nothing changed. Only the features that can
    /// change what the item reads are built again
    /// ([`Importer::closed_runs_read`]: that design's
    /// fillet was in another component, and a chamfer after it that built
    /// on another way and a chamfer whose evaluation alone took a minute
    /// kept that rebuild going); where there are none, it is not tried.
    /// A feature of the open run, suppressed in the file itself, that fails
    /// there does not end it: it is left suppressed and the rebuild goes
    /// again without it ([`Importer::left_out_for_retry`], mitcad#5883).
    fn with_closed_runs(&mut self, index: i64, item: &TimelineItem) -> ClosedRunsRetry {
        if self.suppressed.closed.is_empty() {
            return None;
        }
        let earlier = self.closed_runs_read();
        if earlier.is_empty() {
            trace!(
                "{}: the features of the runs suppressed in the file before it are all in \
                 components it does not read",
                crate::item_name(item)
            );
            return None;
        }
        trace!(
            "{}: with the {} features of the runs suppressed in the file before it built",
            crate::item_name(item),
            earlier.len()
        );
        let depth = self.doc.undo_depth();
        let ok = |doc: &mitcad_model::Document<K>, uid: &FeatureUid| {
            doc.status(*uid)
                .is_some_and(mitcad_model::FeatureStatus::is_ok)
        };
        let built: Vec<FeatureUid> = {
            let doc = &*self.doc;
            doc.features()
                .map(|f| f.uid)
                .filter(|uid| ok(doc, uid))
                .collect()
        };
        // A feature that built takes no more than a time of its own on
        // them, from how long it took then (mitcad#4929).
        let limits: Vec<(FeatureUid, Duration)> = self
            .doc
            .last_result()
            .results
            .iter()
            .filter(|r| r.status.is_ok())
            .filter_map(|r| Some((r.uid, retry_evaluation_time(r.output.as_ref()?.time))))
            .collect();
        // The features of the open run that do not build with them, left
        // suppressed for the retry ([`Importer::left_out_for_retry`],
        // mitcad#5883).
        let mut left_out: Vec<FeatureUid> = Vec::new();
        let (monitor, unsuppressed) = loop {
            // All at once: one rebuild of the features after the first of
            // them (mitcad#4532: one at a time, each rebuilt every feature
            // after it again; a reported design spent 112 s of its 220 s
            // here), which stops at the first of them that fails
            // (mitcad#4795).
            let monitor = Arc::new(RecomputeMonitor::within(self.try_parents(), self.deadline));
            monitor.stop_at_failure_of(
                earlier
                    .iter()
                    .chain(built.iter().filter(|uid| !left_out.contains(uid)))
                    .copied(),
            );
            monitor.limit_evaluations(limits.iter().copied());
            let unsuppressed = crate::interruptible(self.doc, Some(&monitor), |doc| {
                if !left_out.is_empty() {
                    doc.set_suppressed_many(&left_out, true)?;
                }
                doc.set_suppressed_many(&earlier, false)
            });
            let failed = monitor
                .failed_must_build()
                .filter(|_| monitor.cancel_reason().as_deref() == Some(MUST_BUILD_FAILED))
                .filter(|uid| unsuppressed.is_err() && !left_out.contains(uid))
                .filter(|uid| self.left_out_for_retry(*uid));
            let Some(failed) = failed else {
                break (monitor, unsuppressed);
            };
            let name = self
                .doc
                .feature(failed)
                .map(|f| f.name.clone())
                .unwrap_or_default();
            trace!(
                "{}: with them, {failed} ({name}, suppressed in the file in the run it is in) \
                 failed: tried again with it left suppressed",
                crate::item_name(item)
            );
            self.undo_to(depth);
            left_out.push(failed);
        };
        let refused = match unsuppressed {
            Ok(()) => None,
            Err(_) if monitor.cancel_reason().as_deref() == Some(MUST_BUILD_FAILED) => {
                // Which one (mitcad#5777: a design's suppressed fillet came
                // in no longer once a suppressed rounding before it did, and
                // the trace did not say which feature broke the rebuild).
                if let Some(failed) = monitor.failed_must_build() {
                    let name = self
                        .doc
                        .feature(failed)
                        .map(|f| f.name.clone())
                        .unwrap_or_default();
                    if earlier.contains(&failed) {
                        trace!(
                            "{}: with them, {failed} ({name}, of those runs) failed",
                            crate::item_name(item)
                        );
                    } else {
                        trace!(
                            "{}: with them, {failed} ({name}, which built without them) failed",
                            crate::item_name(item)
                        );
                    }
                }
                Some(CLOSED_RUNS_BREAK)
            }
            Err(_) if monitor.cancel_reason().as_deref() == Some(EVALUATION_TOO_LONG) => {
                Some(CLOSED_RUNS_TOO_LONG)
            }
            Err(_) if monitor.past_deadline() => Some(CLOSED_RUNS_OUT_OF_TIME),
            Err(_) => Some(CLOSED_RUNS_REFUSED),
        };
        let builds = refused.is_none() && {
            let doc = &*self.doc;
            earlier
                .iter()
                .chain(built.iter().filter(|uid| !left_out.contains(uid)))
                .all(|uid| ok(doc, uid))
        };
        match builds.then(|| self.suppressed_definition(index, item)) {
            Some(Ok(added)) => {
                if !left_out.is_empty() {
                    trace!(
                        "{}: came in with them, {} of the run it is in left suppressed",
                        crate::item_name(item),
                        left_out.len()
                    );
                }
                // (The features left out are of the open run, suppressed
                // with it as they are now.)
                let own = std::mem::take(&mut self.suppressed.features);
                self.suppressed.closed.retain(|uid| !earlier.contains(uid));
                self.suppressed.features = earlier;
                self.suppressed.features.extend(own);
                Some(Ok(added))
            }
            tried => {
                // (Where its definitions did not build there either, the
                // reason it did not build first is the one to give.)
                let (why, detail) = match tried {
                    Some(Err(e)) => (None, e),
                    _ => {
                        let why = refused.unwrap_or(CLOSED_RUNS_BREAK);
                        (Some(why), why.to_owned())
                    }
                };
                trace!("{}: not with them either: {detail}", crate::item_name(item));
                self.undo_to(depth);
                Some(Err(why))
            }
        }
    }

    /// Whether `failed`, a feature that built before the retry of the
    /// suppressed item with the closed runs built again and failed there
    /// ([`Importer::with_closed_runs`]), is left suppressed for the retry
    /// instead of ending it (mitcad#5883): a feature of the open run,
    /// suppressed in the file itself, that no definition translated for the
    /// item names. Such a feature is not part of the design the item was
    /// made on as the file stores it: a reported design's suppressed fillet
    /// of the plate's edges at a tube node, which came in on the bodies
    /// without the suppressed revolutions and rounding before it, has edges
    /// that a rounding of that node takes away, and its failure there ended
    /// the retries of every later suppressed item of its run, the fillet of
    /// a hole's edge on a revolution's face among them. Every feature that
    /// is built must still build. An item that would read such a feature
    /// finds no input of it there, and its definitions fail as they would
    /// have (they are tried, and the reason is theirs).
    fn left_out_for_retry(&self, failed: FeatureUid) -> bool {
        self.suppressed.features.contains(&failed)
            && !matches!(&self.suppressed.named, Named::Features(named) if named.contains(&failed))
    }

    /// The features of the closed runs that can change what the suppressed
    /// item reads (mitcad#4795): those in its component or in the component
    /// of a feature its definitions name, and those that cut across
    /// components, in timeline order. A feature elsewhere changes no body
    /// the item works on or names; building it again only rebuilt every
    /// feature after it (a reported design's suppressed join into a lid was
    /// retried with a fillet of the box suppressed 120 items before it,
    /// which rebuilt the box's modelled threads and its long rounding for
    /// minutes). All of them where what it reads is not known (no
    /// definition was translated and no edge found by its names, or one
    /// could not be read).
    ///
    /// Where no definition was translated because its edges found by their
    /// names did not build (the replay lacks them where an item suppressed
    /// before it would make them, `missing_in_replay`), those in the item's
    /// component and in the components of those edges' bodies, and those
    /// that cut across components (mitcad#4929: the reported
    /// design's suppressed fillet in the lid, whose edges an item
    /// suppressed before it would make, rebuilt the box's features from
    /// its fillet suppressed 120 items before it on, and a chamfer of the
    /// box went through over a hundred tries until the check's limit).
    fn closed_runs_read(&self) -> Vec<FeatureUid> {
        let doc = &*self.doc;
        let edges: Vec<ComponentUid> = match &self.suppressed.edges_on {
            EdgesOn::Unknown => return self.suppressed.closed.clone(),
            EdgesOn::Components(on) => on.iter().copied().collect(),
            EdgesOn::Nothing => Vec::new(),
        };
        let named: Vec<ComponentUid> = match &self.suppressed.named {
            Named::Unknown => return self.suppressed.closed.clone(),
            Named::Nothing if edges.is_empty() => return self.suppressed.closed.clone(),
            Named::Nothing => Vec::new(),
            Named::Features(named) => named
                .iter()
                .filter_map(|uid| doc.feature(*uid).map(|f| f.component))
                .collect(),
        };
        let components: BTreeSet<ComponentUid> = std::iter::once(self.component)
            .chain(named)
            .chain(edges)
            .collect();
        self.suppressed
            .closed
            .iter()
            .copied()
            .filter(|uid| {
                doc.feature(*uid).is_some_and(|f| {
                    components.contains(&f.component) || f.def.active_cut_scope().is_some()
                })
            })
            .collect()
    }

    /// A removal suppressed in the file whose body a feature suppressed
    /// before it made (mitcad#1802: a reported design's removals of the
    /// copies of patterns suppressed hundreds of items earlier): no state of
    /// the import holds the body, so the removal comes in suppressed and
    /// unbuilt, its body the producer's body of the file's index
    /// (`_f3d.producer`, `_f3d.body_index`) among the bodies of the
    /// producer's suppressed feature. None where the producer did not come
    /// in as one suppressed feature.
    ///
    /// A move or a copy of bodies the same way (mitcad#1808: a copy of a
    /// suppressed extrusion's body and the moves of its copies): its body
    /// inputs found among the replay's bodies, else as the bodies of
    /// suppressed features ([`Importer::unbuilt_body`]); at least one of
    /// them is such a body (else its definition failed for another
    /// reason). A cut and paste is not: it moves bodies into another
    /// component, which bodies not built have none of.
    fn suppressed_unbuilt(
        &mut self,
        index: i64,
        item: &TimelineItem,
    ) -> Option<(FeatureUid, Candidate)> {
        if !matches!(
            item.object_type(),
            Some("RemoveFeature" | "MoveFeature" | "CopyPasteBodies")
        ) || item
            .f3d
            .as_ref()
            .and_then(|f| f.base_name.as_deref())
            .is_some_and(|n| n.starts_with("Cut"))
        {
            return None;
        }
        self.suppressed.unbuilt = Some(std::cell::Cell::new(0));
        let translated = self.translate(index, item);
        let unbuilt = self.suppressed.unbuilt.take().map_or(0, |c| c.get());
        if unbuilt == 0 {
            return None;
        }
        let c = translated
            .ok()?
            .into_iter()
            .find(|c| !c.guess && c.defs.len() == 1)?;
        let def: FeatureDef<mitcad_model::features::ValueInput> =
            serde_json::from_value(c.defs[0].clone()).ok()?;
        // In the component of the feature that made its first body.
        let component = c.defs[0]["bodies"]
            .as_array()
            .and_then(|b| b.first())
            .and_then(serde_json::Value::as_str)
            .and_then(|b| b.parse::<mitcad_model::BodyUid>().ok())
            .and_then(|b| self.doc.feature(b.feature))
            .map(|f| f.component);
        let note = if item.object_type() == Some("RemoveFeature") {
            SUPPRESSED_REMOVAL
        } else {
            SUPPRESSED_UNBUILT
        };
        let name = item.name().map(str::to_owned);
        let added = self
            .doc
            .add_import_suppressed(&def, name.as_deref(), note, component)
            .ok()?;
        trace!(
            "{}: suppressed in the file, came in suppressed as {} on {unbuilt} bodies of suppressed features (not built)",
            crate::item_name(item),
            crate::summary(&c)
        );
        Some((added.uid, c))
    }

    /// An item that failed in the file (its timeline health an error) whose
    /// definitions did not build (`reason`): its first definition a proven
    /// rule decoded, added suppressed and unbuilt, as the file keeps it
    /// (mitcad#2929: a fillet whose edges the file names, which changed
    /// nothing there). None for another item, a definition that is only a
    /// guess, or a reason that stops the import.
    fn failed_unbuilt(
        &mut self,
        index: i64,
        item: &TimelineItem,
        reason: &str,
    ) -> Option<(FeatureUid, Candidate)> {
        if item.health_state.as_deref() != Some(FAILED_HEALTH) || halts(reason) || self.at_final {
            return None;
        }
        let lazy = self.guesses.replace(crate::Guesses {
            states: usize::MAX,
            ..crate::Guesses::default()
        });
        let translated = self.translate(index, item);
        self.guesses = lazy;
        let mut candidates: Vec<Candidate> = translated
            .ok()?
            .into_iter()
            .filter(|c| !c.guess && c.defs.len() == 1)
            .collect();
        candidates.sort_by_key(|c| !c.first);
        let c = candidates.into_iter().next()?;
        let def: FeatureDef<mitcad_model::features::ValueInput> =
            serde_json::from_value(c.defs[0].clone()).ok()?;
        let component = c.defs[0]["body"]
            .as_str()
            .and_then(|b| b.parse::<mitcad_model::BodyUid>().ok())
            .and_then(|b| self.doc.feature(b.feature))
            .map(|f| f.component);
        let name = item.name().map(str::to_owned);
        let added = self
            .doc
            .add_import_suppressed(&def, name.as_deref(), SUPPRESSED_FAILED, component)
            .ok()?;
        trace!(
            "{}: failed in the file, came in suppressed as {} (not built: {reason})",
            crate::item_name(item),
            crate::summary(&c)
        );
        Some((added.uid, c))
    }

    /// An item whose definition `c` was taken without the file's history
    /// to check it (suppressed or rolled back in the file): its features
    /// `uids`, the report entry `at` with `note`.
    pub(crate) fn accept_unchecked(
        &mut self,
        at: usize,
        index: i64,
        uids: &[FeatureUid],
        c: &Candidate,
        note: &str,
    ) {
        let own = uids
            .iter()
            .copied()
            .find(|u| {
                !matches!(
                    self.doc.feature(*u).map(|f| &f.def),
                    Some(FeatureDef::Sketch(_))
                )
            })
            .or(uids.first().copied());
        if let Some(own) = own {
            // (Later items suppressed with it may refer to it.)
            self.features.insert(index, own);
            self.adopt(index, own);
        }
        self.learn_accepted(index, c, None);
        let report = &mut self.report.items[at];
        report.features.extend(uids.iter().map(ToString::to_string));
        report.verified = None;
        report.input_provenance = Some(c.input_provenance);
        let note = match c.note.as_deref().filter(|n| !n.is_empty()) {
            Some(n) => format!("{note}; {n}"),
            None => note.to_owned(),
        };
        self.note(at, Outcome::Parametric, note);
    }

    /// A modelling item after the timeline marker in the file (rolled
    /// back), report entry `at`: a feature with its definition
    /// built on the bodies as they are, which the marker is moved before
    /// at the end ([`Self::close_rolled_back`]); else a placeholder. No
    /// state of the file's history checks the definition (the file keeps
    /// none for it).
    pub(crate) fn rolled_back_item(&mut self, at: usize, index: i64, item: &TimelineItem) {
        let originals = if item.object_type() == Some("ComponentFromBodies") {
            Vec::new()
        } else {
            self.sketches_into_component(at, index, item)
        };
        let tried = self.suppressed_definition(index, item);
        self.sketches.extend(originals);
        match tried {
            Ok((uids, c)) => {
                trace!(
                    "{}: rolled back in the file, came in as {}",
                    crate::item_name(item),
                    crate::summary(&c)
                );
                self.accept_unchecked(at, index, &uids, &c, ROLLED_BACK_UNCHECKED);
                // Every later item is rolled back too: a pattern or mirror of
                // this one repeats its fillets, chamfers, threads and drafts
                // on its copies, as of an item the replay built (mitcad#4026:
                // a rolled-back circular pattern of a hole and its rounding
                // came in without the rounding on its copies).
                self.record_dressups(index, &uids);
                self.report.suppressed.rolled_back_as_features += 1;
            }
            // Behind the marker with its definition where the parametric
            // history is preserved (mitcad#7372).
            Err(reason) if self.options.preserve_history => {
                self.keep_failed(
                    at,
                    format!("{ROLLED_BACK}; its definition did not come in: {reason}"),
                );
                if self.report.items[at].outcome == Outcome::Skipped {
                    self.report.suppressed.rolled_back_as_placeholders += 1;
                } else {
                    self.report.suppressed.rolled_back_as_features += 1;
                }
            }
            Err(reason) => {
                self.note(
                    at,
                    Outcome::Skipped,
                    format!("{ROLLED_BACK}; its definition did not come in: {reason}"),
                );
                self.placeholder(at);
                self.report.suppressed.rolled_back_as_placeholders += 1;
            }
        }
    }

    /// The first item of the timeline's rolled-back end is next: the
    /// marker goes before the features it makes.
    pub(crate) fn begin_rolled_back(&mut self, position: usize) {
        if self.suppressed.rolled_from == Some(position) {
            self.suppressed.marker = Some(self.doc.marker());
        }
    }

    /// The timeline ends: the marker goes before the features of the items
    /// that were after it in the file, which are rolled back. Done before
    /// the final bodies are compared with the file's.
    pub(crate) fn close_rolled_back(&mut self) {
        let Some(marker) = self.suppressed.marker.take() else {
            return;
        };
        if let Err(e) = self.doc.set_marker(marker) {
            self.report
                .warnings
                .push(format!("the timeline marker could not be moved: {e}"));
        }
    }

    /// The first definition of a suppressed item that builds on the bodies
    /// as they are, added; Err with why there is none.
    fn suppressed_definition(
        &mut self,
        index: i64,
        item: &TimelineItem,
    ) -> Result<(Vec<FeatureUid>, Candidate), String> {
        if self.at_final {
            return Err(AFTER_STORED.to_owned());
        }
        if let Some(reason) = self.give_up(index) {
            return Err(reason);
        }
        // A fillet's or chamfer's edges found by their names only: the
        // history's guesses (edges the next states lost) are not worked
        // out, as none of them could be taken (the states past every
        // state already looked at).
        self.suppressed.named_error = None;
        let lazy = self.guesses.replace(crate::Guesses {
            states: usize::MAX,
            ..crate::Guesses::default()
        });
        let translated = match self.translate(index, item) {
            Err(_) if self.suppressed.named_error.is_some() => Err(format!(
                "its edges found by their names: {}",
                self.suppressed.named_error.take().unwrap_or_default()
            )),
            translated => translated,
        };
        self.guesses = lazy;
        let mut candidates: Vec<Candidate> = translated?.into_iter().filter(|c| !c.guess).collect();
        // What they name, for the retry with the closed runs (mitcad#4795).
        for def in candidates.iter().flat_map(|c| &c.defs) {
            self.suppressed.named.add(def);
        }
        if candidates.is_empty() {
            return Err(match self.suppressed.named_error.take() {
                Some(e) => {
                    format!("its edges found by their names: {e}; no history to check a guess")
                }
                None => "only guesses, which need the file's history to check".to_owned(),
            });
        }
        // Those a proven rule decoded first, the others in their order.
        candidates.sort_by_key(|c| !c.first);
        candidates.truncate(self.options.max_candidates);
        let mut last = "nothing to try".to_owned();
        for c in candidates {
            match self.try_candidate(index, &c, item.name()) {
                Ok(uids) => return Ok((uids, c)),
                Err(e) => {
                    let halt = halts(&e);
                    last = e;
                    if halt {
                        break;
                    }
                }
            }
        }
        Err(last)
    }
}
