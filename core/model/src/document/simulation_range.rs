// SPDX-License-Identifier: MIT
//! A parameter's range solved for a flow study (mitcad#6123) or a static one
//! (mitcad#8144, also over the angle and the speed of its Aircraft Loads,
//! [`FlightValue`]): one or two of
//! the study's parameters from a first to a last value, each step's design
//! made on a copy of the document ([`Document::fork`]) and solved there as
//! `solve_simulation_study` solves it, one step at a time. The design, its
//! undo history and the study's own results are left as they were. A step
//! whose design is the one an airflow is already solved for takes that
//! result: an airflow takes minutes, and would come out the same.
//!
//! The job holds the copy, so it runs on any thread while the document is
//! worked on. Each finished step is put into the session's range of the
//! study at once: a cancelled range keeps them.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use mitcad_flow::Ended;

use super::simulation_kept::PresentResult;
use super::{
    AirflowResults, Document, ModelError, PreparedAerodynamics, PreparedAirflow, PreparedFan,
    PreparedMesh, PreparedPropeller, PreparedPump, PreparedSimulation, PreparedWindTurbine,
    SimulationMeshJob, invalid,
};
use crate::expr::{DEFAULT_DECIMALS, format_value};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::monitor::RecomputeMonitor;
use crate::simulation::StudyKind;
use crate::simulation::aircraft_load::FlightValue;
use crate::simulation::cache::ResultsFolder;
use crate::simulation::kept::{KeptParameter, Snapshot};
use crate::simulation::light_results::SessionResults;
use crate::simulation::study_identity::StudyId;

/// The most values of one parameter, and the most steps in all.
const MOST_VALUES: usize = 50;
const MOST_STEPS: usize = 200;

/// A parameter of a range, or a value of an Aircraft Load's flight by its name
/// ([`FlightValue::of_load`]): `steps` values from `first` to `last`, evenly
/// spaced (millimeters, radians or plain numbers; degrees and m/s).
#[derive(Debug, Clone, PartialEq)]
pub struct RangeParameter {
    pub name: String,
    pub first: f64,
    pub last: f64,
    pub steps: usize,
}

impl RangeParameter {
    /// The value of a step, from 0; the last one is `last` itself.
    fn value(&self, step: usize) -> f64 {
        let last = self.steps.saturating_sub(1);
        if step >= last {
            return self.last;
        }
        self.first + (self.last - self.first) * step as f64 / last as f64
    }
}

/// A finished step.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeRow {
    /// The range's parameters with the step's values.
    pub parameters: Vec<KeptParameter>,
    /// The result with every parameter the study lists, or why there is
    /// none, in words.
    pub outcome: Result<Snapshot, String>,
    /// The key of the study's results with the step's design.
    key: Option<String>,
    /// How long the step took.
    pub seconds: f64,
}

/// How far a range came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeEnd {
    Running,
    /// Every step is finished.
    Done,
    /// Stopped; the finished steps are there.
    Cancelled,
}

impl RangeEnd {
    /// The name the answers give.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }
}

/// A study's range: its finished steps in their order, the first parameter
/// the slower one.
#[derive(Debug, Clone, PartialEq)]
pub struct StudyRange {
    pub parameters: Vec<RangeParameter>,
    pub rows: Vec<Arc<RangeRow>>,
    /// The steps asked for.
    pub steps: usize,
    pub end: RangeEnd,
    /// The key of the study's results with the design the range started
    /// from.
    key: String,
}

impl StudyRange {
    /// Whether a design whose study has this key is the one the range
    /// started from, or the one of a step.
    pub fn is_of(&self, key: &str) -> bool {
        self.key == key || self.rows.iter().any(|r| r.key.as_deref() == Some(key))
    }

    /// The step (from 1) with the highest or the lowest value of a number,
    /// the first of equal ones; None when no step has the number.
    pub fn best(&self, number: &str, highest: bool) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        for (i, row) in self.rows.iter().enumerate() {
            let Some(value) = row.outcome.as_ref().ok().and_then(|s| s.number(number)) else {
                continue;
            };
            let better = best.is_none_or(
                |(_, kept)| {
                    if highest { value > kept } else { value < kept }
                },
            );
            if better {
                best = Some((i + 1, value));
            }
        }
        best
    }
}

/// The last range of each study in this session.
type RangeSession = SessionResults<StudyRange>;

/// How long solving a study took last in this session (seconds): the
/// study's solve, and a whole step of a range.
#[derive(Default)]
pub struct SolveTimes {
    solves: SessionResults<f64>,
    steps: SessionResults<f64>,
}

impl SolveTimes {
    /// Notes how long solving a study took.
    pub fn solved(&self, study: StudyId, seconds: f64) {
        self.solves.put(study, Arc::new(seconds));
    }
}

/// What a range will take.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeEstimate {
    pub steps: usize,
    /// For every step together; None before the study has been solved in
    /// this session.
    pub seconds: Option<f64>,
}

/// A flow study's solve on a step's copy of the design.
enum StepSolve {
    Propeller(PreparedPropeller),
    WindTurbine(PreparedWindTurbine),
    Fan(PreparedFan),
    Pump(PreparedPump),
    Airflow(PreparedAirflow),
    Aerodynamics(PreparedAerodynamics),
    /// A loudspeaker's Box Response, worked out while it is prepared; its
    /// longer solves are no part of a range (mitcad#7998).
    BoxResponse,
    /// A static study's mesh, made before its solve so that the next step can
    /// take it, and its solve (mitcad#8144).
    Mesh(Box<SimulationMeshJob>),
    Static(Box<PreparedSimulation>),
}

/// What a step's solve did.
struct Solved {
    from_cache: bool,
    /// An airflow that was stopped on its way.
    stopped: bool,
}

impl StepSolve {
    fn prepare<K: Kernel>(
        doc: &Document<K>,
        study: &str,
        folder: Option<&ResultsFolder>,
        gpu: bool,
    ) -> Result<Self, ModelError> {
        Ok(match doc.flow_study(study)?.kind {
            StudyKind::Propeller => Self::Propeller(doc.prepare_propeller_solve(study, folder)?),
            StudyKind::WindTurbine => {
                Self::WindTurbine(doc.prepare_wind_turbine_solve(study, folder)?)
            }
            StudyKind::Fan => Self::Fan(doc.prepare_fan_solve(study, folder)?),
            StudyKind::Pump => Self::Pump(doc.prepare_pump_solve(study, folder)?),
            StudyKind::Aerodynamics => {
                Self::Aerodynamics(doc.prepare_aerodynamics_solve(study, folder)?)
            }
            StudyKind::Loudspeaker => {
                doc.loudspeaker_box(study)
                    .map_err(|why| invalid(why.text))?;
                Self::BoxResponse
            }
            StudyKind::Static => {
                let mut solve = doc.prepare_simulation_solve(study, folder)?;
                if let PreparedSimulation::Job(job) = &mut solve {
                    job.set_gpu(gpu);
                }
                Self::Static(Box::new(solve))
            }
            _ => {
                let mut solve = doc.prepare_airflow_solve(study, folder)?;
                if let PreparedAirflow::Job(job) = &mut solve {
                    job.set_gpu(gpu);
                }
                Self::Airflow(solve)
            }
        })
    }

    fn run(&self) -> Result<Solved, String> {
        let whole = |from_cache: bool| Solved {
            from_cache,
            stopped: false,
        };
        Ok(match self {
            Self::Propeller(PreparedPropeller::Job(job)) => whole(job.run()?.from_cache),
            Self::WindTurbine(PreparedWindTurbine::Job(job)) => whole(job.run()?.from_cache),
            Self::Fan(PreparedFan::Job(job)) => whole(job.run()?.from_cache),
            Self::Pump(PreparedPump::Job(job)) => whole(job.run()?.from_cache),
            Self::Aerodynamics(PreparedAerodynamics::Job(job)) => whole(job.run()?.from_cache),
            Self::Airflow(PreparedAirflow::Job(job)) => {
                let report = job.run()?;
                Solved {
                    from_cache: report.from_cache,
                    stopped: report.results.ended == Ended::Stopped,
                }
            }
            Self::Propeller(PreparedPropeller::Current(_))
            | Self::WindTurbine(PreparedWindTurbine::Current(_))
            | Self::Fan(PreparedFan::Current(_))
            | Self::Pump(PreparedPump::Current(_))
            | Self::Aerodynamics(PreparedAerodynamics::Current(_))
            | Self::Airflow(PreparedAirflow::Current(_)) => whole(true),
            Self::BoxResponse => whole(false),
            Self::Mesh(job) => {
                job.run()?;
                whole(false)
            }
            Self::Static(solve) => match &**solve {
                PreparedSimulation::Job(job) => whole(job.run()?.from_cache),
                PreparedSimulation::Current(_) => whole(true),
            },
        })
    }

    fn cancel(&self) {
        match self {
            Self::Propeller(PreparedPropeller::Job(job)) => job.cancel(),
            Self::WindTurbine(PreparedWindTurbine::Job(job)) => job.cancel(),
            Self::Fan(PreparedFan::Job(job)) => job.cancel(),
            Self::Pump(PreparedPump::Job(job)) => job.cancel(),
            Self::Aerodynamics(PreparedAerodynamics::Job(job)) => job.cancel(),
            Self::Airflow(PreparedAirflow::Job(job)) => job.cancel(),
            Self::Mesh(job) => job.cancel(),
            Self::Static(solve) => {
                if let PreparedSimulation::Job(job) = &**solve {
                    job.cancel();
                }
            }
            _ => {}
        }
    }

    /// The step's mesh on its own, when the step has yet to be meshed: none
    /// for the other kinds of study, and none when its bodies are beams and
    /// shells only.
    fn mesh<K: Kernel>(&self, doc: &Document<K>, study: &str) -> Option<Self> {
        let Self::Static(solve) = self else {
            return None;
        };
        if matches!(&**solve, PreparedSimulation::Current(_)) {
            return None;
        }
        let own = doc.simulation_study(study).ok()?;
        if !own.idealisations.is_empty() {
            return None;
        }
        match doc.prepare_simulation_mesh(study) {
            Ok(PreparedMesh::Job(job)) => Some(Self::Mesh(job)),
            _ => None,
        }
    }

    /// The fraction done.
    fn fraction(&self) -> f64 {
        match self {
            Self::Mesh(_) => 0.0,
            Self::Static(solve) => match &**solve {
                PreparedSimulation::Job(job) => job.progress().1,
                PreparedSimulation::Current(_) => 1.0,
            },
            Self::Propeller(PreparedPropeller::Job(job)) => job.progress().unwrap_or(0.0),
            Self::WindTurbine(PreparedWindTurbine::Job(job)) => job.progress().unwrap_or(0.0),
            Self::Fan(PreparedFan::Job(job)) => job.progress().unwrap_or(0.0),
            Self::Pump(PreparedPump::Job(job)) => job.progress().unwrap_or(0.0),
            Self::Aerodynamics(PreparedAerodynamics::Job(job)) => job.progress().unwrap_or(0.0),
            Self::Airflow(PreparedAirflow::Job(job)) => job.progress().map_or(0.0, |p| p.fraction),
            _ => 1.0,
        }
    }
}

/// How far a range's job is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeProgress {
    /// The finished steps, and all of them.
    pub done: usize,
    pub steps: usize,
    /// The fraction done of the whole.
    pub fraction: f64,
    /// From the finished steps' time; None before the first.
    pub seconds_left: Option<f64>,
}

/// A range with everything it needs: run on any thread, stopped by
/// [`SimulationRangeJob::cancel`].
pub struct SimulationRangeJob<K: Kernel> {
    study: String,
    /// The study the range is kept for (mitcad#7414).
    id: StudyId,
    parameters: Vec<RangeParameter>,
    steps: Vec<Vec<f64>>,
    /// The copy of the design the steps' copies are made of.
    base: Mutex<Document<K>>,
    /// The features that fail in the design as it is.
    failing: Vec<FeatureUid>,
    key: String,
    /// The airflow results the study has in this session.
    solved: Option<AirflowResults>,
    folder: Option<ResultsFolder>,
    gpu: bool,
    session: Arc<RangeSession>,
    times: Arc<SolveTimes>,
    /// Stops the steps' recomputes, and the job between them.
    monitor: Arc<RecomputeMonitor>,
    cancel: AtomicBool,
    solving: Mutex<Option<Arc<StepSolve>>>,
    done: AtomicUsize,
    started: Mutex<Option<Instant>>,
}

/// What a step came to.
enum Step {
    /// The range was cancelled before it finished.
    Stopped,
    Finished {
        outcome: Result<Snapshot, String>,
        key: Option<String>,
        from_cache: bool,
    },
}

impl Step {
    fn failed(why: String) -> Self {
        Self::Finished {
            outcome: Err(why),
            key: None,
            from_cache: true,
        }
    }
}

/// Whether two names are values of one load's flight.
fn same_load(a: &str, b: &str) -> bool {
    match (FlightValue::split(a), FlightValue::split(b)) {
        (Some((a, _)), Some((b, _))) => a == b,
        _ => false,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<K: Kernel> Document<K> {
    /// How long solves took in this session.
    pub fn solve_times(&self) -> Arc<SolveTimes> {
        self.side_cache::<SolveTimes>()
    }

    /// The last range of a study in this session, as far as it came.
    pub fn simulation_range(&self, study: &str) -> Option<Arc<StudyRange>> {
        let study = self.simulation_study(study).ok()?;
        self.side_cache::<RangeSession>().get(study.identity.id())
    }

    /// Gives another copy of the design what its next step need not work out
    /// again (mitcad#8144): a static study's mesh and the solved aircraft of
    /// its Aircraft Loads. Each is used there only while its key holds.
    fn hand_over(&self, to: &Document<K>, study: &str) {
        let Ok(study) = self.simulation_study(study) else {
            return;
        };
        if study.kind != StudyKind::Static {
            return;
        }
        self.hand_over_mesh(to, study.identity.id());
        for (_, source) in study.aircraft_studies() {
            if let Ok(aircraft) = self.simulation_study(source) {
                self.hand_over_aircraft(to, aircraft.identity.id());
            }
        }
    }

    /// The values of each step, refused in words when the range cannot be
    /// solved: its parameters are not the study's, cannot be set, or do not
    /// take the values.
    fn range_steps(
        &self,
        study: &str,
        parameters: &[RangeParameter],
    ) -> Result<Vec<Vec<f64>>, ModelError> {
        let own = self.flow_study(study)?;
        let listed = &own.parameters;
        if !(1..=2).contains(&parameters.len()) {
            return Err(invalid("a range has one or two parameters"));
        }
        for (i, range) in parameters.iter().enumerate() {
            let name = &range.name;
            // A flight's value belongs to its load: the design lists none.
            let flight = own.flight_value(name).map(|(_, value)| value);
            let parameter = match flight {
                Some(_) => None,
                None => {
                    let (_, parameter) = self.settable_parameter(name)?;
                    if !listed.contains(name) {
                        return Err(invalid(format!(
                            "{name} is not one of {study}'s parameters"
                        )));
                    }
                    Some(parameter)
                }
            };
            if parameters[..i].iter().any(|other| other.name == *name) {
                return Err(invalid(format!("{name} is in the range twice")));
            }
            if !(2..=MOST_VALUES).contains(&range.steps) {
                return Err(invalid(format!(
                    "the steps of {name} must be from 2 to {MOST_VALUES}"
                )));
            }
            if !(range.first.is_finite() && range.last.is_finite() && range.first != range.last) {
                return Err(invalid(format!(
                    "the first and the last value of {name} must be two different numbers"
                )));
            }
            // Beyond the angles its method holds for a step says so itself.
            if flight == Some(FlightValue::Speed) && range.first.min(range.last) <= 0.0 {
                return Err(invalid(format!("{name} must be above 0")));
            }
            let Some(parameter) = parameter else {
                continue;
            };
            let bounds = parameter.bounds();
            for value in [range.first, range.last] {
                let shown = |value| format_value(value, parameter.unit(), DEFAULT_DECIMALS);
                if let Some(min) = bounds.min.filter(|min| value < *min) {
                    return Err(invalid(format!(
                        "{name} cannot be {}: its least value is {}",
                        shown(value),
                        shown(min)
                    )));
                }
                if let Some(max) = bounds.max.filter(|max| value > *max) {
                    return Err(invalid(format!(
                        "{name} cannot be {}: its greatest value is {}",
                        shown(value),
                        shown(max)
                    )));
                }
            }
        }
        let count: usize = parameters.iter().map(|p| p.steps).product();
        if count > MOST_STEPS {
            return Err(invalid(format!(
                "the range has {count} steps: at most {MOST_STEPS} are solved at a time"
            )));
        }
        let mut steps: Vec<Vec<f64>> = vec![Vec::new()];
        for parameter in parameters {
            steps = steps
                .iter()
                .flat_map(|before| {
                    (0..parameter.steps).map(move |i| {
                        let mut values = before.clone();
                        values.push(parameter.value(i));
                        values
                    })
                })
                .collect();
        }
        Ok(steps)
    }

    /// What a range will take, before it starts: its steps, and the time
    /// they take together as the last solve of the study in this session
    /// and the design's features went (at most: a step evaluates only the
    /// features that follow its parameters, and an airflow may settle
    /// early). Refused in words as the range itself.
    pub fn simulation_range_estimate(
        &self,
        study: &str,
        parameters: &[RangeParameter],
        gpu: bool,
    ) -> Result<RangeEstimate, ModelError> {
        let steps = self.range_steps(study, parameters)?.len();
        self.refuse_unready_range(study)?;
        let times = self.solve_times();
        // Every feature evaluated once.
        let rebuild: f64 = self
            .result
            .results
            .iter()
            .filter_map(|result| result.output.as_ref())
            .map(|output| output.time.as_secs_f64())
            .sum();
        let airflow = self.flow_study(study)?.kind == StudyKind::Airflow;
        let known = if airflow {
            // By its cells, which its settings may have changed since.
            let (_, estimate) = self.airflow_estimate(study, gpu)?;
            estimate.seconds.map(|solve| solve + rebuild)
        } else {
            let id = self.flow_study(study)?.identity.id();
            let solve = times.solves.get(id).map(|solve| *solve + rebuild);
            times.steps.get(id).map(|step| *step).or(solve)
        };
        Ok(RangeEstimate {
            steps,
            seconds: known.map(|step| step * steps as f64),
        })
    }

    /// Refuses a range of a study its check finds problems in.
    fn refuse_unready_range(&self, study: &str) -> Result<(), ModelError> {
        let problems = self.simulation_check(study)?;
        if problems.is_empty() {
            return Ok(());
        }
        Err(invalid(format!(
            "{study} cannot be solved: {}",
            problems.join("; ")
        )))
    }

    /// A range of one or two of a flow study's parameters, prepared on the
    /// document's thread on a copy of the design. With `folder` each step's
    /// results are taken from it when it has them, and written to it.
    pub fn prepare_simulation_range(
        &self,
        study: &str,
        parameters: Vec<RangeParameter>,
        folder: Option<ResultsFolder>,
        gpu: bool,
    ) -> Result<SimulationRangeJob<K>, ModelError> {
        let steps = self.range_steps(study, &parameters)?;
        self.refuse_unready_range(study)?;
        let base = self.fork().ok_or_else(|| {
            invalid("this design's geometry kernel cannot evaluate a copy of the design")
        })?;
        self.hand_over(&base, study);
        let failing = self
            .timeline()
            .iter()
            .filter(|item| item.error().is_some())
            .map(|item| item.entry.uid)
            .collect();
        // The document's own job, while it runs: its cancel and memory guard
        // stop this one too.
        let parents: Vec<Arc<RecomputeMonitor>> = self
            .monitor()
            .filter(|monitor| !monitor.is_cancelled())
            .cloned()
            .into_iter()
            .collect();
        Ok(SimulationRangeJob {
            study: study.to_owned(),
            id: self.simulation_study(study)?.identity.id(),
            key: self.simulation_key(study)?,
            parameters,
            steps,
            base: Mutex::new(base),
            failing,
            solved: self.airflow_results(study),
            folder,
            gpu,
            session: self.side_cache::<RangeSession>(),
            times: self.solve_times(),
            monitor: Arc::new(RecomputeMonitor::within(parents, None)),
            cancel: AtomicBool::new(false),
            solving: Mutex::new(None),
            done: AtomicUsize::new(0),
            started: Mutex::new(None),
        })
    }
}

impl<K: Kernel> SimulationRangeJob<K> {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.study
    }

    /// Asks the job to stop: the step it is in ends soon after without a
    /// row, and the finished ones stay.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.monitor.cancel();
        if let Some(solve) = lock(&self.solving).as_ref() {
            solve.cancel();
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.monitor.is_cancelled()
    }

    /// How far it is.
    pub fn progress(&self) -> RangeProgress {
        let done = self.done.load(Ordering::Relaxed);
        let steps = self.steps.len();
        let within = lock(&self.solving)
            .as_ref()
            .map_or(0.0, |solve| solve.fraction());
        let started = *lock(&self.started);
        let seconds_left = started
            .filter(|_| done > 0)
            .map(|started| started.elapsed().as_secs_f64() / done as f64 * (steps - done) as f64);
        RangeProgress {
            done,
            steps,
            fraction: ((done as f64 + within) / steps as f64).min(1.0),
            seconds_left,
        }
    }

    /// Solves the steps in turn on this thread. Cancelled, it gives the
    /// finished ones; an error in words when there is none, and the study's
    /// range is then the one it had.
    pub fn run(&self) -> Result<Arc<StudyRange>, String> {
        let base = lock(&self.base);
        let study = &self.study;
        let before = self.session.get(self.id);
        *lock(&self.started) = Some(Instant::now());
        self.done.store(0, Ordering::Relaxed);
        let mut range = StudyRange {
            parameters: self.parameters.clone(),
            rows: Vec::with_capacity(self.steps.len()),
            steps: self.steps.len(),
            end: RangeEnd::Running,
            key: self.key.clone(),
        };
        self.session.put(self.id, Arc::new(range.clone()));
        for values in &self.steps {
            if self.cancelled() {
                break;
            }
            let started = Instant::now();
            let Step::Finished {
                outcome,
                key,
                from_cache,
            } = self.step(&base, values)
            else {
                break;
            };
            let seconds = started.elapsed().as_secs_f64();
            if !from_cache {
                self.times.steps.put(self.id, Arc::new(seconds));
            }
            range.rows.push(Arc::new(RangeRow {
                parameters: self.shown(&base, values),
                outcome,
                key,
                seconds,
            }));
            self.done.store(range.rows.len(), Ordering::Relaxed);
            self.session.put(self.id, Arc::new(range.clone()));
        }
        if range.rows.is_empty() {
            self.session.restore(self.id, before);
            let why = self
                .monitor
                .cancel_reason()
                .unwrap_or_else(|| "the analysis was canceled".to_owned());
            return Err(format!("{study}: {why}"));
        }
        range.end = if range.rows.len() == range.steps {
            RangeEnd::Done
        } else {
            RangeEnd::Cancelled
        };
        let range = Arc::new(range);
        self.session.put(self.id, Arc::clone(&range));
        Ok(range)
    }

    /// The range's parameters with a step's values, as their units show
    /// them.
    fn shown(&self, base: &Document<K>, values: &[f64]) -> Vec<KeptParameter> {
        let parameters = base.parameters();
        self.parameters
            .iter()
            .zip(values)
            .map(|(range, &value)| KeptParameter {
                name: range.name.clone(),
                value,
                text: match (
                    parameters.find(&range.name),
                    FlightValue::split(&range.name),
                ) {
                    (None, Some((_, flight))) => flight.text(value),
                    (id, _) => id
                        .and_then(|id| parameters.get(id))
                        .map(|p| format_value(value, p.unit(), DEFAULT_DECIMALS))
                        .unwrap_or_default(),
                },
            })
            .collect()
    }

    /// One step on a copy of its own, so that no step follows another's
    /// design. What fails in the design at the step's values but not as it
    /// is would give a result of a broken design: it is the step's failure.
    fn step(&self, base: &Document<K>, values: &[f64]) -> Step {
        let study = &self.study;
        let Some(mut doc) = base.fork() else {
            return Step::failed(
                "this design's geometry kernel cannot evaluate a copy of the design".to_owned(),
            );
        };
        doc.set_monitor(Some(Arc::clone(&self.monitor)));
        if let Some(solved) = &self.solved {
            doc.take_airflow_results(study, solved.clone());
        }
        base.hand_over(&doc, study);
        let wanted: Vec<(String, f64)> = self
            .parameters
            .iter()
            .zip(values)
            .map(|(range, value)| (range.name.clone(), *value))
            .collect();
        let label = format!("Range of {study}");
        let put = doc.put_study_values(label.clone(), study, &wanted);
        if self.cancelled() {
            return Step::Stopped;
        }
        if let Err(why) = put {
            return Step::failed(why.to_string());
        }
        let broken = doc.timeline().iter().find_map(|item| {
            let why = item.error()?;
            let new = !self.failing.contains(&item.entry.uid);
            new.then(|| format!("{} fails: {why}", item.entry.name))
        });
        if let Some(why) = broken {
            return Step::failed(why);
        }
        if self.cancelled() {
            return Step::Stopped;
        }
        // A static study's mesh first, for the steps after this one.
        let mesh = StepSolve::prepare(&doc, study, self.folder.as_ref(), self.gpu)
            .ok()
            .and_then(|solve| solve.mesh(&doc, study));
        if let Some(mesh) = mesh.map(Arc::new) {
            *lock(&self.solving) = Some(Arc::clone(&mesh));
            let made = if self.cancelled() {
                Ok(())
            } else {
                mesh.run().map(|_| ())
            };
            *lock(&self.solving) = None;
            if self.cancelled() {
                return Step::Stopped;
            }
            if let Err(why) = made {
                return Step::failed(why);
            }
        }
        // The fork's document carries the range's monitor, so reading the
        // bodies looks at the cancel between bodies; a cancel there is a
        // stop, not the step's failure.
        let solve = match StepSolve::prepare(&doc, study, self.folder.as_ref(), self.gpu) {
            _ if self.cancelled() => return Step::Stopped,
            Ok(solve) => Arc::new(solve),
            Err(why) => return Step::failed(why.to_string()),
        };
        *lock(&self.solving) = Some(Arc::clone(&solve));
        // A cancel just before the solve was known here.
        if self.cancelled() {
            *lock(&self.solving) = None;
            return Step::Stopped;
        }
        let ran = solve.run();
        *lock(&self.solving) = None;
        let solved = match ran {
            Ok(solved) if solved.stopped => return Step::Stopped,
            Ok(solved) => solved,
            Err(_) if self.cancelled() => return Step::Stopped,
            Err(why) => return Step::failed(why),
        };
        doc.hand_over(base, study);
        let outcome = match doc.present_simulation_result(study) {
            Ok(PresentResult::Current(snapshot)) => Ok(*snapshot),
            Ok(_) => Err(format!("{study} gave no result")),
            Err(why) => Err(why.to_string()),
        };
        // Use These Values gives a load both its angle and its speed: the key
        // is of that study.
        if let Ok(snapshot) = &outcome {
            let flown: Vec<(String, f64)> = snapshot
                .parameters
                .iter()
                .filter(|p| self.parameters.iter().any(|r| same_load(&r.name, &p.name)))
                .map(|p| (p.name.clone(), p.value))
                .collect();
            if let Err(why) = doc.put_study_values(label, study, &flown) {
                return Step::failed(why.to_string());
            }
        }
        Step::Finished {
            outcome,
            key: doc.simulation_key(study).ok(),
            from_cache: solved.from_cache,
        }
    }
}
