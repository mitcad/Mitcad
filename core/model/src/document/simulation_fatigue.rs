// SPDX-License-Identifier: MIT
//! Fatigue studies of the document (mitcad#6150; the data in
//! `crate::simulation::fatigue`): the static study a study names and its
//! bodies' S-N curves, what keeps it from being solved, and its solve,
//! which solves the static study first when that is not current.
//!
//! The results are the session's. Those of a design opened again are worked
//! out from the static study's results in the results folder when asked
//! for, unless a long load history makes that take a while: then Solve
//! does, without solving the static study again.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_fea::Stage;
use mitcad_fea::fatigue::EventLoad;
use mitcad_fea::store::StoredResults;

use super::simulation::{PreparedSimulation, SimulationSolveJob};
use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;
use crate::material::Material;
use crate::simulation::bolts::needs_contact_analysis;
use crate::simulation::cache::ResultsFolder;
use crate::simulation::fatigue::{
    BodyCurve, EventCycle, FatigueResults, StudyFatigue, body_curve, fatigue_key, solve_fatigue,
};
use crate::simulation::light_results::SessionResults;
use crate::simulation::meshing::MeshingProgress;
use crate::simulation::study_identity::StudyId;
use crate::simulation::vibration::SWING_CASE;
use crate::simulation::{SimulationStudy, StudyKind};

/// The fatigue results of this session.
pub type FatigueSession = SessionResults<FatigueResults>;

/// The name the solver gives the case of a study without load cases.
const ONLY_CASE: &str = "Load case 1";
/// The most different cycles counted at once without a job.
const AT_ONCE: usize = 200;

/// What solving a fatigue study did.
#[derive(Debug, Clone)]
pub struct FatigueReport {
    pub results: Arc<FatigueResults>,
    /// Current already, nothing calculated.
    pub from_cache: bool,
}

/// A fatigue study prepared for solving.
pub enum PreparedFatigue {
    Current(FatigueReport),
    Job(Box<FatigueSolveJob>),
}

/// The static study's results, or what solves it.
enum Source {
    Solved(Arc<StoredResults>),
    Job(Box<SimulationSolveJob>),
}

/// Where a fatigue study's solve is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FatigueProgress {
    /// Solving the static study: its stage and that stage's fraction.
    StaticStudy(Option<Stage>, f64),
    /// Counting the damage.
    Fatigue,
    Done,
}

/// A fatigue study's solve with everything it needs from the document: run
/// on any thread, it stops soon after `cancel` and puts its results into
/// the document's session results.
pub struct FatigueSolveJob {
    study: String,
    /// The study its results are kept for (mitcad#7414).
    id: StudyId,
    values: StudyFatigue,
    key: String,
    curves: Vec<BodyCurve>,
    source: Source,
    results: Arc<FatigueSession>,
    cancel: AtomicBool,
    counting: AtomicBool,
    done: AtomicBool,
}

impl FatigueSolveJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.study
    }

    /// Asks the job to stop: it ends with "the analysis was canceled"
    /// soon after.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Source::Job(job) = &self.source {
            job.cancel();
        }
    }

    /// Whether the static study's solver may use the GPU.
    pub fn set_gpu(&mut self, allowed: bool) {
        if let Source::Job(job) = &mut self.source {
            job.set_gpu(allowed);
        }
    }

    pub fn progress(&self) -> FatigueProgress {
        if self.done.load(Ordering::Relaxed) {
            return FatigueProgress::Done;
        }
        match &self.source {
            Source::Job(job) if !self.counting.load(Ordering::Relaxed) => {
                let (stage, fraction) = job.progress();
                FatigueProgress::StaticStudy(stage, fraction)
            }
            _ => FatigueProgress::Fatigue,
        }
    }

    /// How far the static study's meshing is, while that is solved
    /// (mitcad#6747).
    pub fn meshing(&self) -> Option<MeshingProgress> {
        match &self.source {
            Source::Job(job) => Some(job.meshing()),
            Source::Solved(_) => None,
        }
    }

    /// Solves the static study if it has to be, then counts the damage;
    /// once.
    pub fn run(&self) -> Result<FatigueReport, String> {
        let source = match &self.source {
            Source::Solved(results) => Arc::clone(results),
            Source::Job(job) => job.run()?.results,
        };
        self.counting.store(true, Ordering::Relaxed);
        let results = solve_fatigue(
            &self.values,
            self.key.clone(),
            source,
            &self.curves,
            Some(&self.cancel),
        )
        .map_err(|e| format!("{}: {e}", self.study))?;
        let results = Arc::new(results);
        self.results.put(self.id, Arc::clone(&results));
        self.done.store(true, Ordering::Relaxed);
        Ok(FatigueReport {
            results,
            from_cache: false,
        })
    }
}

/// What keeps the stress of a vibration study from being counted, in words
/// (mitcad#6433): a random shaking, load cycles other than reversed ones, a
/// frequency it does not have.
fn swing_problems(values: &StudyFatigue, source: &SimulationStudy) -> Vec<String> {
    let name = &source.name;
    let vibration = &source.vibration;
    if source.kind != StudyKind::Vibration {
        return if values.frequency.is_some() {
            vec![format!(
                "{name} is a static study and has no frequency to choose"
            )]
        } else {
            Vec::new()
        };
    }
    let mut problems = Vec::new();
    if vibration.shaking.is_random() {
        problems.push(format!(
            "{name} shakes at random: only the stress of a shaking at one frequency at a time can be counted"
        ));
    }
    if values
        .events
        .iter()
        .any(|event| !matches!(event.load, EventCycle::Reversed { .. }))
    {
        problems.push(format!(
            "the stress of {name} swings both ways: its load cycles must be fully reversed"
        ));
    }
    let [from, to] = vibration.range();
    if values.frequency.is_some_and(|f| f < from || f > to) {
        problems.push(format!("the frequency is outside the range of {name}"));
    }
    problems
}

impl<K: Kernel> Document<K> {
    /// A fatigue study by name; one of another kind is refused.
    fn fatigue_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind != StudyKind::Fatigue {
            return Err(invalid(format!("{name} is not a fatigue study")));
        }
        Ok(study)
    }

    /// The static study fatigue values name; why it cannot be used, in
    /// words.
    pub fn fatigue_source(&self, values: &StudyFatigue) -> Result<&SimulationStudy, String> {
        let name = &values.study;
        if name.trim().is_empty() {
            return Err("choose the static study whose loads repeat".to_owned());
        }
        match self.simulation_study(name) {
            // A vibration study's stress swings (mitcad#6433).
            Ok(found) if matches!(found.kind, StudyKind::Static | StudyKind::Vibration) => {
                Ok(found)
            }
            Ok(_) => Err(format!("{name} is neither a static nor a vibration study")),
            Err(_) => Err(format!("there is no static study {name}")),
        }
    }

    /// The names of the load cases a static study solves.
    /// A vibration study has one, its stress at a frequency (mitcad#6433).
    pub fn static_load_cases(&self, study: &SimulationStudy) -> Vec<String> {
        if study.kind == StudyKind::Vibration {
            return vec![SWING_CASE.to_owned()];
        }
        if study.load_cases.is_empty() {
            return vec![ONLY_CASE.to_owned()];
        }
        study.load_cases.iter().map(|c| c.name.clone()).collect()
    }

    /// Each body of a static study with its curves under fatigue values, or
    /// why it has none, in words.
    pub fn fatigue_curves(
        &self,
        values: &StudyFatigue,
        source: &SimulationStudy,
    ) -> Vec<(String, Result<BodyCurve, String>)> {
        source
            .bodies
            .iter()
            .map(|body| {
                let material = self.simulation_material(source, body);
                (
                    self.simulation_body_label(source, body),
                    body_curve(values, material),
                )
            })
            .collect()
    }

    /// The key of a fatigue study's results.
    pub(super) fn fatigue_study_key(&self, study: &SimulationStudy) -> Result<String, ModelError> {
        let values = &study.fatigue;
        let source = self.fatigue_source(values).map_err(invalid)?;
        let materials: Vec<&Material> = source
            .bodies
            .iter()
            .map(|body| self.simulation_material(source, body))
            .collect();
        let base = self.simulation_key(&source.name)?;
        Ok(fatigue_key(&base, values, &materials))
    }

    /// What keeps a fatigue study from being solved, in words, the static
    /// study's own problems among them.
    pub(super) fn fatigue_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let values = &study.fatigue;
        let mut problems = Vec::new();
        if values.events.is_empty() {
            problems.push("the study has no load cycles".to_owned());
        }
        let source = match self.fatigue_source(values) {
            Ok(source) => source,
            Err(why) => {
                problems.push(why);
                return problems;
            }
        };
        let name = &source.name;
        problems.extend(swing_problems(values, source));
        if needs_contact_analysis(source) {
            problems.push(format!(
                "{name} has bolts or contacts that open and slide: its stresses do not follow the loads in proportion, so their cycles cannot be told from it"
            ));
        }
        if !source.idealisations.is_empty() {
            problems.push(format!(
                "{name} has beams or shells: the fatigue of solid bodies only is calculated"
            ));
        }
        if let Err(why) = values.events_of(&self.static_load_cases(source)) {
            problems.push(why);
        }
        for (body, curve) in self.fatigue_curves(values, source) {
            if let Err(why) = curve {
                problems.push(format!("body {body}: {why}"));
            }
        }
        match self.simulation_check(name) {
            Ok(own) => problems.extend(own.into_iter().map(|p| format!("{name}: {p}"))),
            Err(e) => problems.push(e.to_string()),
        }
        problems
    }

    /// The last results of a fatigue study in this session, current or not.
    pub fn fatigue_results(&self, name: &str) -> Option<Arc<FatigueResults>> {
        let study = self.simulation_study(name).ok()?;
        self.side_cache::<FatigueSession>().get(study.identity.id())
    }

    /// A fatigue study's current results: from this session, else worked
    /// out from its static study's in the session or `folder`; None when
    /// neither has them or it would take a while, and for a study added in
    /// this session before its first solve (mitcad#7414).
    pub fn current_fatigue_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<FatigueResults>>, ModelError> {
        let study = self.fatigue_study(name)?;
        if !self.fatigue_problems(study).is_empty() {
            return Ok(None);
        }
        let key = self.fatigue_study_key(study)?;
        if let Some(results) = self.fatigue_results(name).filter(|r| r.numbers.key == key) {
            return Ok(Some(results));
        }
        if study.identity.is_added() && self.fatigue_results(name).is_none() {
            return Ok(None);
        }
        let source = self.fatigue_source(&study.fatigue).map_err(invalid)?;
        let events = study
            .fatigue
            .events_of(&self.static_load_cases(source))
            .map_err(invalid)?;
        let counted: usize = events
            .iter()
            .map(|event| match &event.load {
                EventLoad::Case { parts, .. } => parts.len(),
                EventLoad::Between { .. } => 1,
            })
            .sum();
        if counted > AT_ONCE {
            return Ok(None);
        }
        let Some(solved) = self.current_simulation_results(&source.name, folder)? else {
            return Ok(None);
        };
        let job = self.fatigue_job(study, key, source, Source::Solved(solved))?;
        job.run()
            .map(|report| Some(report.results))
            .map_err(invalid)
    }

    fn fatigue_job(
        &self,
        study: &SimulationStudy,
        key: String,
        source: &SimulationStudy,
        solved: Source,
    ) -> Result<FatigueSolveJob, ModelError> {
        let curves = self
            .fatigue_curves(&study.fatigue, source)
            .into_iter()
            .map(|(_, curve)| curve)
            .collect::<Result<_, _>>()
            .map_err(invalid)?;
        Ok(FatigueSolveJob {
            study: study.name.clone(),
            id: study.identity.id(),
            values: study.fatigue.clone(),
            key,
            curves,
            source: solved,
            results: self.side_cache::<FatigueSession>(),
            cancel: AtomicBool::new(false),
            counting: AtomicBool::new(false),
            done: AtomicBool::new(false),
        })
    }

    /// What solving a fatigue study needs from the document, taken on its
    /// thread: its problems (refused in words), its current results when
    /// the session has them, else its static study's results, or that
    /// study's solve, in a job that counts the damage on any thread.
    pub fn prepare_fatigue_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedFatigue, ModelError> {
        let study = self.fatigue_study(name)?;
        let problems = self.fatigue_problems(study);
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        let key = self.fatigue_study_key(study)?;
        if let Some(results) = self.fatigue_results(name).filter(|r| r.numbers.key == key) {
            return Ok(PreparedFatigue::Current(FatigueReport {
                results,
                from_cache: true,
            }));
        }
        let source = self.fatigue_source(&study.fatigue).map_err(invalid)?;
        let solved = match self.prepare_simulation_solve(&source.name, folder)? {
            PreparedSimulation::Current(report) => Source::Solved(report.results),
            PreparedSimulation::Job(job) => Source::Job(job),
        };
        let job = self.fatigue_job(study, key, source, solved)?;
        Ok(PreparedFatigue::Job(Box::new(job)))
    }
}
