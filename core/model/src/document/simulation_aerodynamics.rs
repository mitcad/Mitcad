// SPDX-License-Identifier: MIT
//! Aerodynamics studies of the document (mitcad#6073; the data in
//! `crate::simulation::aerodynamics`): the aircraft read off the study's
//! bodies where the design places them, its mass and center of gravity from
//! their materials, the study's calculation as a job of its own, and its
//! results in the session and in the results folder.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitcad_aero::reader::{Frame, Solid};
use mitcad_aero::{Control, Live, Model, Stage};
use mitcad_airfoil::cut::refine;
use mitcad_vec3::{self as v3, Vec3};

use super::simulation_job_reading::{JobReading, cancelled};
use super::{Document, MaterialSource, ModelError, invalid};
use crate::kernel::Kernel;
use crate::monitor::RecomputeMonitor;
use crate::simulation::aerodynamics::{
    AerodynamicsResults, AircraftBody, Balance, KeyedBody, ReadAircraft, aerodynamics_key,
    aircraft_model, balance, live_aircraft, read_linked_aircraft, solve_aerodynamics, surfaces_key,
};
use crate::simulation::blades::{ANGLE, DEVIATION_SHARE};
use crate::simulation::cache::ResultsFolder;
use crate::simulation::light_results::SessionResults;
use crate::simulation::linked_wing::LinkedWing;
use crate::simulation::study_identity::StudyId;
use crate::simulation::{SimulationStudy, StudyBody, StudyKind, mesher};

/// The fuselage's and the results view's triangulation follow the surface
/// to within this share of the body's box diagonal.
const COARSE: f64 = 1.0 / 2000.0;

/// The aerodynamics results of this session.
pub type AerodynamicsSession = SessionResults<AerodynamicsResults>;

/// The aircraft read in this session, with the key of what it was read
/// from.
#[derive(Debug)]
pub struct KeyedAircraft {
    key: String,
    read: Arc<ReadAircraft>,
}

/// See [`KeyedAircraft`]: the last of each study.
type AircraftSession = SessionResults<KeyedAircraft>;

/// A solved aircraft with its matrix, for any flight without a new solve,
/// with the key of its results.
pub struct KeyedLive {
    key: String,
    live: Arc<Live>,
}

/// See [`KeyedLive`]: the last of each study.
type LiveSession = SessionResults<KeyedLive>;

/// What solving an aerodynamics study did.
#[derive(Debug, Clone)]
pub struct AerodynamicsReport {
    pub results: Arc<AerodynamicsResults>,
    /// Taken from the results folder or the session without solving.
    pub from_cache: bool,
    /// The results file written, if a folder was given.
    pub file: Option<PathBuf>,
}

/// An aerodynamics study prepared for solving: its current results, or the
/// job that solves it.
pub enum PreparedAerodynamics {
    Current(AerodynamicsReport),
    Job(Box<AerodynamicsSolveJob>),
}

/// An aircraft with its balance.
#[derive(Debug, Clone)]
pub struct StudyAircraft {
    pub read: Arc<ReadAircraft>,
    pub balance: Balance,
}

/// What reading and calculating take from the document.
struct Taken {
    study: SimulationStudy,
    /// Without their outsides.
    bodies: Vec<AircraftBody>,
    /// Reads the outsides (mitcad#6426), each with its place in `bodies`;
    /// none when the aircraft is read already.
    outsides: Option<JobReading<Vec<(usize, Solid)>>>,
    /// The wings the surfaces are linked to (mitcad#7785); empty when the
    /// aircraft is read already.
    links: Vec<Option<LinkedWing>>,
    /// Said with a surface that cannot be read.
    hint: Option<String>,
    known: Option<Arc<ReadAircraft>>,
    /// Of the aircraft read.
    key: String,
    aircraft: Arc<AircraftSession>,
}

impl Taken {
    /// The aircraft, read unless this session has it; `monitor` stops the
    /// kernel.
    fn read(
        &self,
        control: &Control,
        monitor: &Arc<RecomputeMonitor>,
    ) -> Result<StudyAircraft, String> {
        let read = match &self.known {
            Some(read) => Arc::clone(read),
            None => {
                let mut bodies = self.bodies.clone();
                if let Some(outsides) = &self.outsides {
                    for (place, solid) in outsides(monitor)? {
                        bodies[place].solid = solid;
                    }
                }
                let read = read_linked_aircraft(&self.study, &bodies, &self.links, control)
                    .map_err(|e| match &self.hint {
                        Some(hint) => format!("{e}. {hint}"),
                        None => e,
                    })?;
                let read = Arc::new(read);
                let keyed = KeyedAircraft {
                    key: self.key.clone(),
                    read: Arc::clone(&read),
                };
                self.aircraft.put(self.study.identity.id(), Arc::new(keyed));
                read
            }
        };
        let span = read
            .surfaces
            .iter()
            .map(|s| s.surface.span())
            .fold(0.0, f64::max);
        let balance = balance(&self.study, &self.bodies, &read.frame, span);
        Ok(StudyAircraft { read, balance })
    }
}

/// A body triangulated to within a share of its box's diagonal.
fn solid_of<K: Kernel>(
    kernel: &K,
    name: &str,
    shape: &K::Shape,
    share: f64,
) -> Result<Solid, String> {
    let bounds = kernel
        .bounding_box(shape)
        .map_err(|e| format!("body {name}: its size could not be measured: {e}"))?
        .ok_or_else(|| format!("body {name} is empty"))?;
    let deviation = share * v3::distance(bounds.min, bounds.max);
    let mesh = mesher::triangulation(kernel, shape, deviation, ANGLE)
        .map_err(|e| format!("body {name}: {e}"))?;
    Ok(Solid {
        points: mesh.points,
        triangles: mesh.triangles,
    })
}

/// An aerodynamics study's calculation with everything it needs from the
/// document: run on any thread, it reports its progress, stops soon after
/// `cancel`, and puts its results into the document's session results and
/// the results folder.
pub struct AerodynamicsSolveJob {
    taken: Taken,
    key: String,
    folder: Option<ResultsFolder>,
    results: Arc<AerodynamicsSession>,
    live: Arc<LiveSession>,
    cancel: AtomicBool,
    /// Stops the kernel's reading of the bodies (mitcad#6426).
    monitor: Arc<RecomputeMonitor>,
    progress: Mutex<Option<f64>>,
}

/// Where each stage begins in the whole calculation, and the share it
/// takes.
fn share(stage: Stage) -> (f64, f64) {
    match stage {
        Stage::Lattice => (0.2, 0.1),
        Stage::Stall => (0.3, 0.2),
        Stage::Speeds => (0.5, 0.3),
        Stage::Stability => (0.8, 0.1),
        Stage::Angles => (0.9, 0.1),
    }
}

impl AerodynamicsSolveJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.taken.study.name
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

    /// Reads the aircraft (unless this session has) and calculates.
    pub fn run(&self) -> Result<AerodynamicsReport, String> {
        Ok(self.solve()?.0)
    }

    /// The same with the solved aircraft for any flight, or why there is
    /// none.
    fn solve(&self) -> Result<(AerodynamicsReport, Result<Arc<Live>, String>), String> {
        let name = &self.taken.study.name;
        let id = self.taken.study.identity.id();
        let in_words = |e: String| format!("{name}: {e}");
        *self.lock_progress() = Some(0.0);
        // The stages do not run quite in one order: the bar only grows.
        let report = |stage: Stage, fraction: f64| {
            let (from, part) = share(stage);
            let mut shown = self.lock_progress();
            *shown = Some(shown.unwrap_or(0.0).max(from + part * fraction));
        };
        let control = Control::none()
            .with_cancel(&self.cancel)
            .with_progress(&report);
        let aircraft = self.taken.read(&control, &self.monitor).map_err(in_words)?;
        let (results, model) = solve_aerodynamics(
            &self.taken.study.aerodynamics,
            self.key.clone(),
            &aircraft.read,
            &aircraft.balance,
            &control,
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
        // Left out when it cannot be: the query for another flight says why.
        let live = live_aircraft(model, &results).map(Arc::new);
        if let Ok(live) = &live {
            let keyed = KeyedLive {
                key: self.key.clone(),
                live: Arc::clone(live),
            };
            self.live.put(id, Arc::new(keyed));
        }
        let results = Arc::new(results);
        self.results.put(id, Arc::clone(&results));
        *self.lock_progress() = Some(1.0);
        let report = AerodynamicsReport {
            results,
            from_cache: false,
            file,
        };
        Ok((report, live))
    }
}

/// A solved aircraft for any flight, or the job that solves it: what a
/// strength study's Aircraft Load takes (mitcad#8144).
pub(super) enum PreparedLive {
    Current(Arc<AerodynamicsResults>, Arc<Live>),
    Job(Box<AerodynamicsSolveJob>),
}

impl PreparedLive {
    pub(super) fn cancel(&self) {
        if let Self::Job(job) = self {
            job.cancel();
        }
    }

    pub(super) fn solved(&self) -> Result<(Arc<AerodynamicsResults>, Arc<Live>), String> {
        match self {
            Self::Current(results, live) => Ok((Arc::clone(results), Arc::clone(live))),
            Self::Job(job) => {
                let (report, live) = job.solve()?;
                let live = live.map_err(|e| format!("{}: {e}", job.study()))?;
                Ok((report.results, live))
            }
        }
    }
}

/// A body's outside for the results view.
#[derive(Debug, Clone, PartialEq)]
pub struct AircraftSkin {
    /// The name of its surface; none for the fuselage and the bodies
    /// inside.
    pub surface: Option<String>,
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl AircraftSkin {
    /// Its mirror image across the aircraft's plane of symmetry: the other
    /// half of a surface modelled by one, its triangles turned so that their
    /// outside stays outside.
    pub fn mirrored(&self, frame: &Frame) -> Self {
        Self {
            surface: self.surface.clone(),
            points: self.points.iter().map(|&p| frame.mirrored(p)).collect(),
            triangles: self.triangles.iter().map(|&[a, b, c]| [a, c, b]).collect(),
        }
    }
}

impl<K: Kernel> Document<K> {
    /// An aerodynamics study by name, with the bodies its linked wings are
    /// now ([`Document::with_linked_wings`]); one of another kind is
    /// refused.
    pub fn aerodynamics_study(&self, name: &str) -> Result<Cow<'_, SimulationStudy>, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind != StudyKind::Aerodynamics {
            return Err(invalid(format!("{name} is not an aircraft study")));
        }
        Ok(self.with_linked_wings(study))
    }

    /// The material a study's body has, and whether anything sets it.
    fn aerodynamics_density(&self, study: &SimulationStudy, body: &StudyBody) -> (f64, bool) {
        let path = (!body.occurrence.is_empty()).then_some(body.occurrence.0.as_slice());
        let own = self.body_material(body.body, path).1 != MaterialSource::Default;
        let given = study
            .material_of(body.body)
            .is_some_and(|id| self.material(id).is_some());
        (self.simulation_material(study, body).density, own || given)
    }

    /// What the study's keys follow of its bodies.
    fn aerodynamics_bodies(&self, study: &SimulationStudy) -> Vec<KeyedBody> {
        study
            .bodies
            .iter()
            .map(|body| {
                // A structure's reference weighs nothing, whatever its
                // material (mitcad#7785).
                let (density, has_material) = if self.is_reference_body(body.body) {
                    (0.0, false)
                } else {
                    self.aerodynamics_density(study, body)
                };
                KeyedBody {
                    version: self.body_version(body.body).unwrap_or(0),
                    placement: self.simulation_body_placement(body),
                    density,
                    has_material,
                }
            })
            .collect()
    }

    /// The key of an aerodynamics study's results.
    pub(super) fn aerodynamics_study_key(&self, study: &SimulationStudy) -> String {
        let study = self.with_linked_wings(study);
        let key = aerodynamics_key(&study.aerodynamics, &self.aerodynamics_bodies(&study));
        self.key_with_links(&study, key)
    }

    /// A study body triangulated where the design places it, to within a
    /// share of its box's diagonal.
    fn aerodynamics_solid(
        &self,
        study: &SimulationStudy,
        body: &StudyBody,
        share: f64,
    ) -> Result<Solid, ModelError> {
        let name = self.simulation_body_label(study, body);
        let shape = self.aerodynamics_shape(study, body)?;
        solid_of(self.kernel(), &name, &shape, share).map_err(invalid)
    }

    fn aerodynamics_shape(
        &self,
        study: &SimulationStudy,
        body: &StudyBody,
    ) -> Result<std::borrow::Cow<'_, K::Shape>, ModelError> {
        let label = self.simulation_body_label(study, body);
        self.simulation_body_shape(body)
            .ok_or_else(|| invalid(format!("body {label} is gone")))?
            .map_err(|e| {
                invalid(format!(
                    "body {label} cannot be placed where its component is: {e}"
                ))
            })
    }

    /// What reading and calculating a study take, on the document's
    /// thread: copies of its bodies, whose outsides are read later (not
    /// when this session has read the aircraft already), and their masses.
    fn take_aircraft(&self, study: &SimulationStudy) -> Result<Taken, ModelError> {
        let values = &study.aerodynamics;
        let keyed = self.aerodynamics_bodies(study);
        let key = self.key_with_links(study, surfaces_key(values, &keyed));
        let aircraft = self.side_cache::<AircraftSession>();
        let known = aircraft
            .get(study.identity.id())
            .filter(|kept| kept.key == key)
            .map(|kept| Arc::clone(&kept.read));
        let links = match known {
            Some(_) => Vec::new(),
            None => self.linked_wings(self.simulation_study(&study.name)?)?,
        };
        let surfaces = values.surface_of_bodies(study);
        // A linked surface has the wing's shape: its bodies only weigh.
        let is_read = |k: usize| values.surfaces[k].wing.is_none();
        let fuselage = values.is_fuselage(study);
        let mut bodies = Vec::with_capacity(study.bodies.len());
        // Those with an outside: each one's place, name and share.
        let (mut shapes, mut outsides) = (Vec::new(), Vec::new());
        for (i, body) in study.bodies.iter().enumerate() {
            let name = self.simulation_body_label(study, body);
            let shape = self.aerodynamics_shape(study, body)?;
            let share = if surfaces[i].is_some_and(is_read) {
                Some(DEVIATION_SHARE)
            } else if fuselage[i] {
                Some(COARSE)
            } else {
                None
            };
            if let Some(share) = share.filter(|_| known.is_none()) {
                shapes.push(
                    self.copied_for_estimate(&shape)
                        .map_err(|e| invalid(format!("body {name}: {e}")))?,
                );
                outsides.push((i, name.clone(), share));
            }
            bodies.push(AircraftBody {
                name,
                solid: Solid::default(),
                // A body without a volume weighs nothing here, which the
                // balance tells.
                properties: self
                    .kernel()
                    .physical_properties(&shape, keyed[i].density)
                    .ok(),
                has_material: keyed[i].has_material,
                reference: self.is_reference_body(body.body),
            });
        }
        let outsides = known.is_none().then(|| {
            self.job_reading(shapes, move |kernel, shapes, stopped| {
                let mut solids = Vec::with_capacity(shapes.len());
                for ((place, name, share), shape) in outsides.iter().zip(shapes) {
                    if stopped() {
                        return Err(cancelled());
                    }
                    solids.push((*place, solid_of(kernel, name, shape, *share)?));
                }
                Ok(solids)
            })
        });
        Ok(Taken {
            study: study.clone(),
            bodies,
            outsides,
            links,
            hint: self.structure_hint(study),
            known,
            key,
            aircraft,
        })
    }

    /// The aircraft of an aerodynamics study as MitCad reads it off the
    /// bodies, before any solve, with its mass and center of gravity. The
    /// surfaces are read once and kept in the session until the bodies or
    /// what the user typed about them change. Refused in words when they
    /// are no aircraft.
    pub fn simulation_surfaces(&self, name: &str) -> Result<StudyAircraft, ModelError> {
        let study = self.aerodynamics_study(name)?;
        self.refuse_aerodynamics(&study)?;
        self.take_aircraft(&study)?
            .read(&Control::none(), &Arc::new(RecomputeMonitor::new()))
            .map_err(|e| invalid(format!("{name}: {e}")))
    }

    /// The aircraft's model, from which the test flight takes its forces
    /// (mitcad#6077).
    pub fn simulation_aircraft_model(&self, name: &str) -> Result<Model, ModelError> {
        let aircraft = self.simulation_surfaces(name)?;
        let study = self.aerodynamics_study(name)?;
        aircraft_model(
            &study.aerodynamics,
            &aircraft.read,
            aircraft.balance.mass,
            &Control::none(),
        )
        .map_err(|e| invalid(format!("{name}: {e}")))
    }

    /// The study's bodies as the results view draws them, their triangles
    /// short enough to be colored along the span. A surface modelled by one
    /// half has the other one too, mirrored in the aircraft's `frame`.
    pub fn aerodynamics_view(
        &self,
        name: &str,
        frame: &Frame,
    ) -> Result<Vec<AircraftSkin>, ModelError> {
        let study = self.aerodynamics_study(name)?;
        let values = &study.aerodynamics;
        let mut skins = Vec::with_capacity(study.bodies.len());
        for (body, surface) in study.bodies.iter().zip(values.surface_of_bodies(&study)) {
            let mut solid = self.aerodynamics_solid(&study, body, COARSE)?;
            let mut triangles = solid.triangles;
            if surface.is_some() {
                let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                for p in &solid.points {
                    for k in 0..3 {
                        low[k] = low[k].min(p[k]);
                        high[k] = high[k].max(p[k]);
                    }
                }
                let longest = v3::distance(low, high) / 60.0;
                triangles = refine(&mut solid.points, triangles, longest);
            }
            let skin = AircraftSkin {
                surface: surface.map(|k| values.surfaces[k].name.clone()),
                points: solid.points,
                triangles,
            };
            let other = surface
                .is_some_and(|k| values.surfaces[k].mirror)
                .then(|| skin.mirrored(frame));
            skins.push(skin);
            skins.extend(other);
        }
        Ok(skins)
    }

    /// What keeps an aerodynamics study from being solved, in words. What
    /// is wrong with the shapes themselves is told when they are read
    /// ([`Document::simulation_surfaces`], the solve).
    pub(super) fn aerodynamics_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let study = self.with_linked_wings(study);
        let mut problems = self.gone_simulation_bodies(&study);
        problems.extend(study.aerodynamics.problems());
        problems.extend(self.link_problems(&study));
        problems
    }

    fn refuse_aerodynamics(&self, study: &SimulationStudy) -> Result<(), ModelError> {
        let problems = self.aerodynamics_problems(study);
        if problems.is_empty() {
            return Ok(());
        }
        Err(invalid(format!(
            "{} cannot be solved: {}",
            study.name,
            problems.join("; ")
        )))
    }

    /// The last results of an aerodynamics study in this session, current
    /// or not.
    pub fn aerodynamics_results(&self, name: &str) -> Option<Arc<AerodynamicsResults>> {
        let study = self.simulation_study(name).ok()?;
        self.side_cache::<AerodynamicsSession>()
            .get(study.identity.id())
    }

    /// An aerodynamics study's current results: from this session, else
    /// from `folder` (then kept in the session); None when neither has
    /// them, and for a study added in this session before its first solve
    /// (mitcad#7414).
    pub fn current_aerodynamics_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<AerodynamicsResults>>, ModelError> {
        let study = self.aerodynamics_study(name)?;
        let had = self.aerodynamics_results(name).is_some();
        self.solved_aerodynamics_results(name, Self::readable_results(&study, had, folder))
    }

    /// The same for the study's solve, which reads `folder` for any study.
    fn solved_aerodynamics_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<AerodynamicsResults>>, ModelError> {
        let study = self.aerodynamics_study(name)?;
        let key = self.aerodynamics_study_key(&study);
        if let Some(results) = self.aerodynamics_results(name).filter(|r| r.key == key) {
            return Ok(Some(results));
        }
        let Some(folder) = folder else {
            return Ok(None);
        };
        let read = folder
            .read_light::<AerodynamicsResults>(&key)
            .map_err(|e| invalid(format!("{name}: the results cache cannot be read: {e}")))?;
        Ok(read.map(|results| {
            let results = Arc::new(results);
            self.side_cache::<AerodynamicsSession>()
                .put(study.identity.id(), Arc::clone(&results));
            results
        }))
    }

    /// The solved aircraft of an aerodynamics study for any flight, with
    /// the results it belongs to: the matrix its solve left in this session,
    /// or, when the results came from the results folder, one worked out
    /// again now and kept. Refused in words before the solve and when the
    /// design or the study changed since.
    pub fn live_aerodynamics(
        &self,
        name: &str,
    ) -> Result<(Arc<AerodynamicsResults>, Arc<Live>), ModelError> {
        let Some(results) = self.current_aerodynamics_results(name, None)? else {
            let why = if self.aerodynamics_results(name).is_some() {
                "it changed since it was solved: solve it again first"
            } else {
                "solve it first"
            };
            return Err(invalid(format!("{name}: {why}")));
        };
        let session = self.side_cache::<LiveSession>();
        let id = self.simulation_study(name)?.identity.id();
        if let Some(kept) = session.get(id).filter(|kept| kept.key == results.key) {
            return Ok((results, Arc::clone(&kept.live)));
        }
        let model = self.simulation_aircraft_model(name)?;
        let live = live_aircraft(model, &results).map_err(|e| invalid(format!("{name}: {e}")))?;
        let live = Arc::new(live);
        let keyed = KeyedLive {
            key: results.key.clone(),
            live: Arc::clone(&live),
        };
        session.put(id, Arc::new(keyed));
        Ok((results, live))
    }

    /// What solving an aerodynamics study needs from the document, taken on
    /// its thread: its problems (refused in words), its current results
    /// when the session or `folder` has them, else its bodies in a job that
    /// reads the aircraft and calculates on any thread.
    pub fn prepare_aerodynamics_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedAerodynamics, ModelError> {
        let study = self.aerodynamics_study(name)?;
        self.refuse_aerodynamics(&study)?;
        if let Some(results) = self.solved_aerodynamics_results(name, folder)? {
            return Ok(PreparedAerodynamics::Current(AerodynamicsReport {
                results,
                from_cache: true,
                file: None,
            }));
        }
        Ok(PreparedAerodynamics::Job(
            self.aerodynamics_job(&study, folder)?,
        ))
    }

    /// Gives a copy of the design ([`Document::fork`]) the aircraft read and
    /// solved for a study (mitcad#8144).
    pub(super) fn hand_over_aircraft(&self, to: &Document<K>, study: StudyId) {
        if let Some(read) = self.side_cache::<AircraftSession>().get(study) {
            to.side_cache::<AircraftSession>().put(study, read);
        }
        if let Some(results) = self.side_cache::<AerodynamicsSession>().get(study) {
            to.side_cache::<AerodynamicsSession>().put(study, results);
        }
        if let Some(live) = self.side_cache::<LiveSession>().get(study) {
            to.side_cache::<LiveSession>().put(study, live);
        }
    }

    /// [`Document::live_aerodynamics`] when this session has both already:
    /// nothing is calculated.
    pub(super) fn known_live_aerodynamics(
        &self,
        name: &str,
    ) -> Option<(Arc<AerodynamicsResults>, Arc<Live>)> {
        let study = self.aerodynamics_study(name).ok()?;
        let key = self.aerodynamics_study_key(&study);
        let results = self.aerodynamics_results(name).filter(|r| r.key == key)?;
        let kept = self
            .side_cache::<LiveSession>()
            .get(study.identity.id())
            .filter(|kept| kept.key == key)?;
        Some((results, Arc::clone(&kept.live)))
    }

    /// The solved aircraft for any flight, or the job that solves it: also
    /// when only the results are known, whose matrix no file keeps.
    pub(super) fn prepare_live_aerodynamics(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedLive, ModelError> {
        if let Some((results, live)) = self.known_live_aerodynamics(name) {
            return Ok(PreparedLive::Current(results, live));
        }
        let study = self.aerodynamics_study(name)?;
        self.refuse_aerodynamics(&study)?;
        Ok(PreparedLive::Job(self.aerodynamics_job(&study, folder)?))
    }

    fn aerodynamics_job(
        &self,
        study: &SimulationStudy,
        folder: Option<&ResultsFolder>,
    ) -> Result<Box<AerodynamicsSolveJob>, ModelError> {
        Ok(Box::new(AerodynamicsSolveJob {
            taken: self
                .take_aircraft(study)
                .map_err(|e| invalid(format!("{}: {e}", study.name)))?,
            key: self.aerodynamics_study_key(study),
            folder: folder.cloned(),
            results: self.side_cache::<AerodynamicsSession>(),
            live: self.side_cache::<LiveSession>(),
            cancel: AtomicBool::new(false),
            monitor: Arc::new(RecomputeMonitor::new()),
            progress: Mutex::new(None),
        }))
    }
}
