// SPDX-License-Identifier: MIT
//! Aerodynamics studies of the document (mitcad#6073; the data in
//! `crate::simulation::aerodynamics`): the aircraft read off the study's
//! bodies where the design places them, its mass and center of gravity from
//! their materials, the study's calculation as a job of its own, and its
//! results in the session and in the results folder.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitcad_aero::reader::{Frame, Solid};
use mitcad_aero::{Control, Live, Model, Stage};
use mitcad_airfoil::cut::refine;
use mitcad_vec3::{self as v3, Vec3};

use super::{Document, MaterialSource, ModelError, invalid};
use crate::kernel::Kernel;
use crate::simulation::aerodynamics::{
    AerodynamicsResults, AircraftBody, Balance, KeyedBody, ReadAircraft, aerodynamics_key,
    aircraft_model, balance, live_aircraft, read_aircraft, solve_aerodynamics, surfaces_key,
};
use crate::simulation::blades::{ANGLE, DEVIATION_SHARE};
use crate::simulation::cache::ResultsFolder;
use crate::simulation::light_results::SessionResults;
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
    /// Without their outsides when the aircraft is read already.
    bodies: Vec<AircraftBody>,
    known: Option<Arc<ReadAircraft>>,
    /// Of the aircraft read.
    key: String,
    aircraft: Arc<AircraftSession>,
}

impl Taken {
    /// The aircraft, read unless this session has it.
    fn read(&self, control: &Control) -> Result<StudyAircraft, String> {
        let read = match &self.known {
            Some(read) => Arc::clone(read),
            None => {
                let read = Arc::new(read_aircraft(&self.study, &self.bodies, control)?);
                let keyed = KeyedAircraft {
                    key: self.key.clone(),
                    read: Arc::clone(&read),
                };
                self.aircraft.put(&self.study.name, Arc::new(keyed));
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

    /// Asks the job to stop: it ends with "the analysis was cancelled"
    /// soon after.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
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
        let name = &self.taken.study.name;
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
        let aircraft = self.taken.read(&control).map_err(in_words)?;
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
        if let Ok(live) = live_aircraft(model, &results) {
            let keyed = KeyedLive {
                key: self.key.clone(),
                live: Arc::new(live),
            };
            self.live.put(name, Arc::new(keyed));
        }
        let results = Arc::new(results);
        self.results.put(name, Arc::clone(&results));
        *self.lock_progress() = Some(1.0);
        Ok(AerodynamicsReport {
            results,
            from_cache: false,
            file,
        })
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
    /// An aerodynamics study by name; one of another kind is refused.
    fn aerodynamics_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind != StudyKind::Aerodynamics {
            return Err(invalid(format!("{name} is not an aerodynamics study")));
        }
        Ok(study)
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
                let (density, has_material) = self.aerodynamics_density(study, body);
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
        aerodynamics_key(&study.aerodynamics, &self.aerodynamics_bodies(study))
    }

    /// A study body triangulated where the design places it, to within a
    /// share of its box's diagonal.
    fn aerodynamics_solid(
        &self,
        study: &SimulationStudy,
        body: &StudyBody,
        share: f64,
    ) -> Result<Solid, ModelError> {
        let label = self.simulation_body_label(study, body);
        let kernel = self.kernel();
        let shape = self.aerodynamics_shape(study, body)?;
        let bounds = kernel
            .bounding_box(&shape)
            .map_err(|e| invalid(format!("body {label}: its size could not be measured: {e}")))?
            .ok_or_else(|| invalid(format!("body {label} is empty")))?;
        let deviation = share * v3::distance(bounds.min, bounds.max);
        let mesh = mesher::triangulation(kernel, &shape, deviation, ANGLE)
            .map_err(|e| invalid(format!("body {label}: {e}")))?;
        Ok(Solid {
            points: mesh.points,
            triangles: mesh.triangles,
        })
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
    /// thread: its bodies' outsides (none when this session has read the
    /// aircraft already) and their masses.
    fn take_aircraft(&self, study: &SimulationStudy) -> Result<Taken, ModelError> {
        let values = &study.aerodynamics;
        let keyed = self.aerodynamics_bodies(study);
        let key = surfaces_key(values, &keyed);
        let aircraft = self.side_cache::<AircraftSession>();
        let known = aircraft
            .get(&study.name)
            .filter(|kept| kept.key == key)
            .map(|kept| Arc::clone(&kept.read));
        let surfaces = values.surface_of_bodies(study);
        let fuselage = values.is_fuselage(study);
        let mut bodies = Vec::with_capacity(study.bodies.len());
        for (i, body) in study.bodies.iter().enumerate() {
            let solid = if known.is_some() {
                Solid::default()
            } else if surfaces[i].is_some() {
                self.aerodynamics_solid(study, body, DEVIATION_SHARE)?
            } else if fuselage[i] {
                self.aerodynamics_solid(study, body, COARSE)?
            } else {
                Solid::default()
            };
            let shape = self.aerodynamics_shape(study, body)?;
            bodies.push(AircraftBody {
                name: self.simulation_body_label(study, body),
                solid,
                // A body without a volume weighs nothing here, which the
                // balance tells.
                properties: self
                    .kernel()
                    .physical_properties(&shape, keyed[i].density)
                    .ok(),
                has_material: keyed[i].has_material,
            });
        }
        Ok(Taken {
            study: study.clone(),
            bodies,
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
        self.refuse_aerodynamics(study)?;
        self.take_aircraft(study)?
            .read(&Control::none())
            .map_err(|e| invalid(format!("{name}: {e}")))
    }

    /// The aircraft's model, from which the test flight takes its forces
    /// (mitcad#6077).
    pub fn simulation_aircraft_model(&self, name: &str) -> Result<Model, ModelError> {
        let aircraft = self.simulation_surfaces(name)?;
        let values = &self.aerodynamics_study(name)?.aerodynamics;
        aircraft_model(
            values,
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
        for (body, surface) in study.bodies.iter().zip(values.surface_of_bodies(study)) {
            let mut solid = self.aerodynamics_solid(study, body, COARSE)?;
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
        let mut problems = self.gone_simulation_bodies(study);
        problems.extend(study.aerodynamics.problems());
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
        self.side_cache::<AerodynamicsSession>().get(name)
    }

    /// An aerodynamics study's current results: from this session, else
    /// from `folder` (then kept in the session); None when neither has
    /// them.
    pub fn current_aerodynamics_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<AerodynamicsResults>>, ModelError> {
        let key = self.aerodynamics_study_key(self.aerodynamics_study(name)?);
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
                .put(name, Arc::clone(&results));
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
        if let Some(kept) = session.get(name).filter(|kept| kept.key == results.key) {
            return Ok((results, Arc::clone(&kept.live)));
        }
        let model = self.simulation_aircraft_model(name)?;
        let live = live_aircraft(model, &results).map_err(|e| invalid(format!("{name}: {e}")))?;
        let live = Arc::new(live);
        let keyed = KeyedLive {
            key: results.key.clone(),
            live: Arc::clone(&live),
        };
        session.put(name, Arc::new(keyed));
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
        self.refuse_aerodynamics(study)?;
        if let Some(results) = self.current_aerodynamics_results(name, folder)? {
            return Ok(PreparedAerodynamics::Current(AerodynamicsReport {
                results,
                from_cache: true,
                file: None,
            }));
        }
        Ok(PreparedAerodynamics::Job(Box::new(AerodynamicsSolveJob {
            taken: self
                .take_aircraft(study)
                .map_err(|e| invalid(format!("{name}: {e}")))?,
            key: self.aerodynamics_study_key(study),
            folder: folder.cloned(),
            results: self.side_cache::<AerodynamicsSession>(),
            live: self.side_cache::<LiveSession>(),
            cancel: AtomicBool::new(false),
            progress: Mutex::new(None),
        })))
    }
}
