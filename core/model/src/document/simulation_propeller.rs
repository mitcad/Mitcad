// SPDX-License-Identifier: MIT
//! Propeller studies of the document (mitcad#6074; the data in
//! `crate::simulation::propeller`): the blades read off the study's bodies
//! where the design places them, the study's calculation as a job of its
//! own, its results in the session and in the results folder, and its load
//! on the bodies of a strength study that names it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitcad_airfoil::cut::refine;
use mitcad_propeller::{BladeReading, Control};
use mitcad_vec3::{self as v3, Vec3};

use super::simulation_job_reading::{JobReading, cancelled};
use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;
use crate::monitor::RecomputeMonitor;
use crate::simulation::blades::{ANGLE, BladeSurface, DEVIATION_SHARE};
use crate::simulation::cache::ResultsFolder;
use crate::simulation::light_results::SessionResults;
use crate::simulation::propeller::{
    AppliedPropeller, PropellerResults, StudyPropeller, blade_key, propeller_key,
    read_study_blades, solve_propeller,
};
use crate::simulation::study_identity::StudyId;
use crate::simulation::{LoadSpec, SimulationStudy, StudyKind, mesher};
use crate::transform::Transform;

/// The results view's triangulation follows the surface to within this
/// share of the bodies' box diagonal.
const VIEW_SHARE: f64 = 1.0 / 2000.0;

/// The propeller results of this session.
pub type PropellerSession = SessionResults<PropellerResults>;

/// The blades read in this session, with the key of what they were read
/// from.
#[derive(Debug)]
pub struct KeyedBlades {
    key: String,
    blades: Arc<BladeReading>,
}

/// See [`KeyedBlades`]: the last of each study.
type BladeSession = SessionResults<KeyedBlades>;

/// What solving a propeller study did.
#[derive(Debug, Clone)]
pub struct PropellerReport {
    pub results: Arc<PropellerResults>,
    /// Taken from the results folder or the session without solving.
    pub from_cache: bool,
    /// The results file written, if a folder was given.
    pub file: Option<PathBuf>,
}

/// A propeller study prepared for solving: its current results, or the job
/// that solves it.
pub enum PreparedPropeller {
    Current(PropellerReport),
    Job(Box<PropellerSolveJob>),
}

/// A load of a strength study that names a propeller study: whose load it
/// is and on which of the study's bodies.
pub struct PropellerLoadSource {
    load: String,
    bodies: Vec<usize>,
    source: PreparedPropeller,
}

/// A propeller study's calculation with everything it needs from the
/// document: run on any thread, it reports its progress, stops soon after
/// `cancel`, and puts its results into the document's session results and
/// the results folder.
pub struct PropellerSolveJob {
    study: String,
    /// The study its results are kept for (mitcad#7414).
    id: StudyId,
    values: StudyPropeller,
    key: String,
    blade_key: String,
    /// Reads the bodies' surface when the session has no blades of them.
    surface: JobReading<BladeSurface>,
    folder: Option<ResultsFolder>,
    results: Arc<PropellerSession>,
    readings: Arc<BladeSession>,
    cancel: AtomicBool,
    /// Stops the kernel's reading of the surface (mitcad#6426).
    monitor: Arc<RecomputeMonitor>,
    progress: Mutex<Option<f64>>,
}

impl PropellerSolveJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.study
    }

    /// Asks the job to stop: it ends with "the analysis was canceled"
    /// soon after.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.monitor.cancel();
    }

    /// The fraction done; none before it starts.
    pub fn progress(&self) -> Option<f64> {
        *self.lock_progress()
    }

    fn lock_progress(&self) -> MutexGuard<'_, Option<f64>> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the blades (unless this session has) and calculates.
    pub fn run(&self) -> Result<PropellerReport, String> {
        self.run_until(&self.cancel)
    }

    /// The same for the solve of another study, which stops it by its own
    /// `cancel` and, while the kernel reads, by [`Self::cancel`].
    pub(super) fn run_until(&self, cancel: &AtomicBool) -> Result<PropellerReport, String> {
        let name = &self.study;
        let in_words = |e: String| format!("{name}: {e}");
        let report = |fraction: f64| *self.lock_progress() = Some(fraction);
        report(0.0);
        let first_half = |fraction: f64| report(0.5 * fraction);
        let second_half = |fraction: f64| report(0.5 + 0.5 * fraction);
        let control = Control::none().with_cancel(cancel);
        let blades = match self
            .readings
            .get(self.id)
            .filter(|r| r.key == self.blade_key)
        {
            Some(known) => Arc::clone(&known.blades),
            None => {
                let surface = (self.surface)(&self.monitor).map_err(in_words)?;
                let read =
                    read_study_blades(&self.values, &surface, &control.with_progress(&first_half))
                        .map_err(in_words)?;
                keep_blades(&self.readings, self.id, &self.blade_key, read)
            }
        };
        let results = solve_propeller(
            &self.values,
            self.key.clone(),
            &blades,
            &control.with_progress(&second_half),
        )
        .map_err(in_words)?;
        let file = match &self.folder {
            Some(folder) => Some(
                folder
                    .write_light(&results)
                    .map_err(|e| in_words(format!("the results cannot be cached: {e}")))?,
            ),
            None => None,
        };
        let results = Arc::new(results);
        self.results.put(self.id, Arc::clone(&results));
        report(1.0);
        Ok(PropellerReport {
            results,
            from_cache: false,
            file,
        })
    }
}

fn keep_blades(
    session: &BladeSession,
    study: StudyId,
    key: &str,
    read: BladeReading,
) -> Arc<BladeReading> {
    let blades = Arc::new(read);
    let keyed = KeyedBlades {
        key: key.to_owned(),
        blades: Arc::clone(&blades),
    };
    session.put(study, Arc::new(keyed));
    blades
}

/// The surface of the bodies `shapes`, each with its name, triangulated to
/// within `share` of their box's diagonal, with the lines they may turn
/// about; ended between two bodies once `stopped`.
fn read_surface<K: Kernel>(
    kernel: &K,
    names: &[String],
    shapes: &[K::Shape],
    share: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<BladeSurface, String> {
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (name, shape) in names.iter().zip(shapes) {
        let bounds = kernel
            .bounding_box(shape)
            .map_err(|e| format!("body {name}: its size could not be measured: {e}"))?
            .ok_or_else(|| format!("body {name} is empty"))?;
        for k in 0..3 {
            low[k] = low[k].min(bounds.min[k]);
            high[k] = high[k].max(bounds.max[k]);
        }
    }
    let deviation = share * v3::distance(low, high);
    let mut bodies = Vec::with_capacity(shapes.len());
    let mut faces = Vec::new();
    for (name, shape) in names.iter().zip(shapes) {
        if stopped() {
            return Err(cancelled());
        }
        bodies.push(
            mesher::triangulation(kernel, shape, deviation, ANGLE)
                .map_err(|e| format!("body {name}: {e}"))?,
        );
        // A kernel that cannot tell them, or a mesh body, has none.
        if let Ok(found) = kernel.face_geometries(shape) {
            faces.extend(found.into_iter().map(|(_, geometry)| geometry));
        }
    }
    Ok(BladeSurface::of(&bodies, &faces))
}

impl PropellerLoadSource {
    /// Asks the calculation of its propeller study to stop, if it runs.
    pub(super) fn cancel(&self) {
        if let PreparedPropeller::Job(job) = &self.source {
            job.cancel();
        }
    }

    /// The load worked out, its propeller study solved first when it is not.
    pub(super) fn applied(&self, cancel: &AtomicBool) -> Result<Arc<AppliedPropeller>, String> {
        let results = match &self.source {
            PreparedPropeller::Current(report) => Arc::clone(&report.results),
            PreparedPropeller::Job(job) => job.run_until(cancel)?.results,
        };
        Ok(AppliedPropeller::of(&results, self.bodies.clone()))
    }

    /// `study` with the loads that `sources` give.
    pub(super) fn apply(
        study: &SimulationStudy,
        sources: &[PropellerLoadSource],
        cancel: &AtomicBool,
    ) -> Result<SimulationStudy, String> {
        let mut study = study.clone();
        for source in sources {
            let found = source.applied(cancel)?;
            for load in study.loads.iter_mut().filter(|l| l.name == source.load) {
                if let LoadSpec::Propeller { applied, .. } = &mut load.kind {
                    *applied = Some(Arc::clone(&found));
                }
            }
        }
        Ok(study)
    }
}

impl<K: Kernel> Document<K> {
    /// A propeller study by name; one of another kind is refused.
    fn propeller_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind != StudyKind::Propeller {
            return Err(invalid(format!("{name} is not a propeller study")));
        }
        Ok(study)
    }

    /// Each body's shape version and placement: what a propeller
    /// study's keys follow, and a pump study's (mitcad#6075).
    pub(super) fn propeller_bodies(&self, study: &SimulationStudy) -> Vec<(u128, Transform)> {
        study
            .bodies
            .iter()
            .map(|body| {
                (
                    self.body_version(body.body).unwrap_or(0),
                    self.simulation_body_placement(body),
                )
            })
            .collect()
    }

    /// The key of a propeller study's results.
    pub(super) fn propeller_study_key(&self, study: &SimulationStudy) -> String {
        propeller_key(&study.propeller, &self.propeller_bodies(study))
    }

    /// The names and the shapes of the study's bodies where the design
    /// places them.
    fn blade_shapes(
        &self,
        study: &SimulationStudy,
    ) -> Result<(Vec<String>, Vec<K::Shape>), ModelError> {
        let mut names = Vec::with_capacity(study.bodies.len());
        let mut shapes = Vec::with_capacity(study.bodies.len());
        for body in &study.bodies {
            let name = self.simulation_body_label(study, body);
            let shape = self
                .simulation_body_shape(body)
                .ok_or_else(|| invalid(format!("body {name} is gone")))?
                .map_err(|e| {
                    invalid(format!(
                        "body {name} cannot be placed where its component is: {e}"
                    ))
                })?;
            shapes.push(shape.into_owned());
            names.push(name);
        }
        Ok((names, shapes))
    }

    /// The study's bodies triangulated where the design places them to
    /// within `share` of their box's diagonal, with the lines they may turn
    /// about.
    pub(super) fn blade_surface(
        &self,
        study: &SimulationStudy,
        share: f64,
    ) -> Result<BladeSurface, ModelError> {
        let (names, shapes) = self.blade_shapes(study)?;
        read_surface(self.kernel(), &names, &shapes, share, &|| false).map_err(invalid)
    }

    /// The same read by a solve's job (mitcad#6426), to within
    /// [`DEVIATION_SHARE`].
    pub(super) fn blade_reading(
        &self,
        study: &SimulationStudy,
    ) -> Result<JobReading<BladeSurface>, ModelError> {
        let (names, shapes) = self.blade_shapes(study)?;
        let copies = names
            .iter()
            .zip(&shapes)
            .map(|(name, shape)| {
                self.copied_for_estimate(shape)
                    .map_err(|e| invalid(format!("body {name}: {e}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(self.job_reading(copies, move |kernel, shapes, stopped| {
            read_surface(kernel, &names, shapes, DEVIATION_SHARE, stopped)
        }))
    }

    /// The blades of a propeller study as MitCad finds them on its bodies:
    /// read once and kept in the session until the bodies or what the user
    /// set about them change. Refused in words when no propeller is found.
    pub fn simulation_blade(&self, name: &str) -> Result<Arc<BladeReading>, ModelError> {
        let study = self.propeller_study(name)?;
        let key = blade_key(&study.propeller, &self.propeller_bodies(study));
        let session = self.side_cache::<BladeSession>();
        let id = study.identity.id();
        if let Some(known) = session.get(id).filter(|r| r.key == key) {
            return Ok(Arc::clone(&known.blades));
        }
        let surface = self.blade_surface(study, DEVIATION_SHARE)?;
        let read = read_study_blades(&study.propeller, &surface, &Control::none())
            .map_err(|e| invalid(format!("{name}: {e}")))?;
        Ok(keep_blades(&session, id, &key, read))
    }

    /// The study's bodies' surface for the results view: its points and
    /// triangles, cut short along the blades so that a color per point
    /// follows the radius.
    pub fn propeller_view(&self, name: &str) -> Result<(Vec<Vec3>, Vec<[u32; 3]>), ModelError> {
        let study = self.propeller_study(name)?;
        let surface = self.blade_surface(study, VIEW_SHARE)?;
        let mut points = surface.points;
        let size = points
            .iter()
            .fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(l, h), p| {
                (
                    [0, 1, 2].map(|k| l[k].min(p[k])),
                    [0, 1, 2].map(|k| h[k].max(p[k])),
                )
            });
        let longest = v3::distance(size.0, size.1) / 60.0;
        let triangles = refine(&mut points, surface.triangles, longest);
        Ok((points, triangles))
    }

    /// What keeps a propeller study from being solved, in words. What is
    /// wrong with the blades themselves is told when they are read
    /// ([`Document::simulation_blade`], the solve).
    pub(super) fn propeller_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = self.gone_simulation_bodies(study);
        problems.extend(study.propeller.problems());
        problems
    }

    /// The last results of a propeller study in this session, current or
    /// not.
    pub fn propeller_results(&self, name: &str) -> Option<Arc<PropellerResults>> {
        let study = self.simulation_study(name).ok()?;
        self.side_cache::<PropellerSession>()
            .get(study.identity.id())
    }

    /// A propeller study's current results: from this session, else from
    /// `folder` (then kept in the session); None when neither has them,
    /// and for a study added in this session before its first solve
    /// (mitcad#7414).
    pub fn current_propeller_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<PropellerResults>>, ModelError> {
        let study = self.propeller_study(name)?;
        let had = self.propeller_results(name).is_some();
        self.solved_propeller_results(name, Self::readable_results(study, had, folder))
    }

    /// The same for the study's solve, which reads `folder` for any study.
    fn solved_propeller_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<PropellerResults>>, ModelError> {
        let study = self.propeller_study(name)?;
        let key = self.propeller_study_key(study);
        if let Some(results) = self.propeller_results(name).filter(|r| r.key == key) {
            return Ok(Some(results));
        }
        let Some(folder) = folder else {
            return Ok(None);
        };
        let read = folder
            .read_light::<PropellerResults>(&key)
            .map_err(|e| invalid(format!("{name}: the results cache cannot be read: {e}")))?;
        Ok(read.map(|results| {
            let results = Arc::new(results);
            self.side_cache::<PropellerSession>()
                .put(study.identity.id(), Arc::clone(&results));
            results
        }))
    }

    /// What solving a propeller study needs from the document, taken on its
    /// thread: its problems (refused in words), its current results when
    /// the session or `folder` has them, else copies of its bodies in a job
    /// that reads the blades and calculates on any thread.
    pub fn prepare_propeller_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedPropeller, ModelError> {
        let study = self.propeller_study(name)?;
        let problems = self.propeller_problems(study);
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        if let Some(results) = self.solved_propeller_results(name, folder)? {
            return Ok(PreparedPropeller::Current(PropellerReport {
                results,
                from_cache: true,
                file: None,
            }));
        }
        Ok(PreparedPropeller::Job(Box::new(PropellerSolveJob {
            study: name.to_owned(),
            id: study.identity.id(),
            values: study.propeller.clone(),
            key: self.propeller_study_key(study),
            blade_key: blade_key(&study.propeller, &self.propeller_bodies(study)),
            surface: self
                .blade_reading(study)
                .map_err(|e| invalid(format!("{name}: {e}")))?,
            folder: folder.cloned(),
            results: self.side_cache::<PropellerSession>(),
            readings: self.side_cache::<BladeSession>(),
            cancel: AtomicBool::new(false),
            monitor: Arc::new(RecomputeMonitor::new()),
            progress: Mutex::new(None),
        })))
    }

    /// The study's bodies that a propeller study has in the same place.
    fn shared_with_propeller(
        &self,
        study: &SimulationStudy,
        propeller: &SimulationStudy,
    ) -> Vec<usize> {
        let theirs: Vec<_> = propeller
            .bodies
            .iter()
            .map(|b| (b.body, self.simulation_body_placement(b)))
            .collect();
        (0..study.bodies.len())
            .filter(|&i| {
                let body = &study.bodies[i];
                theirs.contains(&(body.body, self.simulation_body_placement(body)))
            })
            .collect()
    }

    /// What keeps the loads that name propeller studies from being worked
    /// out, in words.
    pub(super) fn propeller_load_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = Vec::new();
        for (load, source) in study.propeller_studies() {
            let owner = format!("load {}", load.name);
            let propeller = match self.propeller_study(source) {
                Ok(found) => found,
                Err(_) => {
                    problems.push(format!("{owner}: there is no propeller study {source}"));
                    continue;
                }
            };
            for problem in self.propeller_problems(propeller) {
                problems.push(format!("{owner}: {source} cannot be solved: {problem}"));
            }
            if self.shared_with_propeller(study, propeller).is_empty() {
                problems.push(format!("{owner}: the study has none of {source}'s bodies"));
            }
        }
        problems
    }

    /// The keys of the propeller studies a study's loads name, in the
    /// loads' order, each with the study's bodies that carry its load: a
    /// propeller study's own key does not tell which bodies it has.
    pub(super) fn propeller_load_keys(&self, study: &SimulationStudy) -> Vec<String> {
        study
            .propeller_studies()
            .map(|(_, source)| match self.propeller_study(source) {
                Ok(propeller) => format!(
                    "{} {:?}",
                    self.propeller_study_key(propeller),
                    self.shared_with_propeller(study, propeller)
                ),
                Err(_) => String::new(),
            })
            .collect()
    }

    /// The propeller studies a study's loads name, each with its current
    /// results or the job that gives them.
    pub(super) fn propeller_load_sources(
        &self,
        study: &SimulationStudy,
        folder: Option<&ResultsFolder>,
    ) -> Result<Vec<PropellerLoadSource>, ModelError> {
        study
            .propeller_studies()
            .map(|(load, source)| {
                Ok(PropellerLoadSource {
                    load: load.name.clone(),
                    bodies: self.shared_with_propeller(study, self.propeller_study(source)?),
                    source: self.prepare_propeller_solve(source, folder)?,
                })
            })
            .collect()
    }

    /// The study with the loads of the propeller studies this session has
    /// current results of, for the view.
    pub(super) fn with_known_propeller_loads(&self, study: &mut SimulationStudy) {
        let known: Vec<(String, Arc<AppliedPropeller>)> = study
            .propeller_studies()
            .filter_map(|(load, source)| {
                let propeller = self.propeller_study(source).ok()?;
                let results = self.current_propeller_results(source, None).ok()??;
                let bodies = self.shared_with_propeller(study, propeller);
                Some((load.name.clone(), AppliedPropeller::of(&results, bodies)))
            })
            .collect();
        for (name, found) in known {
            for load in study.loads.iter_mut().filter(|l| l.name == name) {
                if let LoadSpec::Propeller { applied, .. } = &mut load.kind {
                    *applied = Some(Arc::clone(&found));
                }
            }
        }
    }
}
