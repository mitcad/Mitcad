// SPDX-License-Identifier: MIT
//! The Aircraft Loads of a strength study in the document (mitcad#8144; the
//! data in `crate::simulation::aircraft_load`): the bodies a study shares
//! with an aircraft study's wings, tailplanes and fins, what keeps such a load
//! from being worked out, its part of the study's key, and the aircraft
//! solved first when it is not current.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_aero::Control;

use super::simulation_aerodynamics::PreparedLive;
use super::simulation_job_reading::cancelled;
use super::{Document, ModelError};
use crate::kernel::Kernel;
use crate::simulation::aircraft_load::{AirLoad, AppliedAircraft, SharedSurface, flight};
use crate::simulation::cache::ResultsFolder;
use crate::simulation::{LoadSpec, SimulationStudy, StudyLoad};

/// The Aircraft Loads of a strength study with what works them out. Loads
/// that name one aircraft study share its calculation.
#[derive(Default)]
pub struct AircraftLoadSources {
    studies: Vec<(String, PreparedLive)>,
    loads: Vec<LoadSource>,
}

struct LoadSource {
    load: String,
    /// The place of its aircraft study among the sources' studies.
    study: usize,
    shared: Vec<SharedSurface>,
}

impl AircraftLoadSources {
    pub(super) fn is_empty(&self) -> bool {
        self.loads.is_empty()
    }

    /// Asks the calculations of the aircraft studies to stop.
    pub(super) fn cancel(&self) {
        for (_, source) in &self.studies {
            source.cancel();
        }
    }

    /// `study` with its Aircraft Loads worked out, their studies solved first
    /// when they are not, and the loads as the results keep them.
    pub(super) fn apply(
        &self,
        study: &SimulationStudy,
        stopped: &AtomicBool,
    ) -> Result<(SimulationStudy, Vec<AirLoad>), String> {
        let mut study = study.clone();
        let mut solved = Vec::with_capacity(self.studies.len());
        for (_, source) in &self.studies {
            if stopped.load(Ordering::Relaxed) {
                return Err(cancelled());
            }
            solved.push(source.solved()?);
        }
        let mut air = Vec::with_capacity(self.loads.len());
        for source in &self.loads {
            let (results, live) = &solved[source.study];
            for load in study.loads.iter_mut().filter(|l| l.name == source.load) {
                let found =
                    AppliedAircraft::of(load, results, live, &source.shared).map_err(|e| {
                        format!("load {}: {}: {e}", load.name, self.studies[source.study].0)
                    })?;
                air.push(found.air.clone());
                if let LoadSpec::Aircraft { applied, .. } = &mut load.kind {
                    *applied = Some(found);
                }
            }
        }
        Ok((study, air))
    }
}

impl<K: Kernel> Document<K> {
    /// The bodies of `study` that are a wing, a tailplane or a fin of
    /// `aircraft` (with its linked wings' bodies) or a control surface on it,
    /// in the same place, surface by surface.
    fn shared_with_aircraft(
        &self,
        study: &SimulationStudy,
        aircraft: &SimulationStudy,
    ) -> Vec<SharedSurface> {
        let values = &aircraft.aerodynamics;
        let theirs: Vec<_> = aircraft
            .bodies
            .iter()
            .zip(values.surface_of_bodies(aircraft))
            .filter_map(|(b, surface)| Some((b.body, self.simulation_body_placement(b), surface?)))
            .collect();
        let mut shared: Vec<SharedSurface> = Vec::new();
        for (index, body) in study.bodies.iter().enumerate() {
            let place = self.simulation_body_placement(body);
            let Some((_, _, surface)) = theirs
                .iter()
                .find(|(own, there, _)| *own == body.body && *there == place)
            else {
                continue;
            };
            match shared.iter_mut().find(|s| s.surface == *surface) {
                Some(own) => own.bodies.push(index),
                None => shared.push(SharedSurface {
                    surface: *surface,
                    bodies: vec![index],
                    half: values.surfaces[*surface].mirror,
                    corners: Vec::new(),
                }),
            }
        }
        shared.sort_by_key(|s| s.surface);
        shared
    }

    /// The same with the corners of the bodies' boxes.
    fn measured_with_aircraft(
        &self,
        study: &SimulationStudy,
        aircraft: &SimulationStudy,
    ) -> Vec<SharedSurface> {
        let mut shared = self.shared_with_aircraft(study, aircraft);
        for own in &mut shared {
            for &index in &own.bodies {
                let Some(Ok(shape)) = self.simulation_body_shape(&study.bodies[index]) else {
                    continue;
                };
                if let Ok(Some(found)) = self.kernel().bounding_box(&shape) {
                    own.corners.extend(found.corners());
                }
            }
        }
        shared
    }

    /// What keeps the loads that name aircraft studies from being worked out,
    /// in words. A flight the method does not hold for is told as soon as the
    /// aircraft study is solved.
    pub(super) fn aircraft_load_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = Vec::new();
        for (load, source) in study.aircraft_studies() {
            let owner = format!("load {}", load.name);
            let Ok(aircraft) = self.aerodynamics_study(source) else {
                problems.push(format!("{owner}: there is no aircraft study {source}"));
                continue;
            };
            let own = self.aerodynamics_problems(&aircraft);
            if !own.is_empty() {
                for problem in own {
                    problems.push(format!("{owner}: {source} cannot be solved: {problem}"));
                }
                continue;
            }
            if self.shared_with_aircraft(study, &aircraft).is_empty() {
                problems.push(format!(
                    "{owner}: the study has no body of {source}'s wings, tailplanes or fins"
                ));
            }
            if let Some((_, live)) = self.known_live_aerodynamics(source)
                && let Err(why) = live.at(&flight(&live, load), &Control::none())
            {
                problems.push(format!("{owner}: {source}: {why}"));
            }
        }
        problems
    }

    /// The keys of the aircraft studies a study's loads name, in the loads'
    /// order, each with the surfaces the study shares.
    pub(super) fn aircraft_load_keys(&self, study: &SimulationStudy) -> Vec<String> {
        study
            .aircraft_studies()
            .map(|(_, source)| match self.aerodynamics_study(source) {
                Ok(aircraft) => {
                    let shared: Vec<_> = self
                        .shared_with_aircraft(study, &aircraft)
                        .into_iter()
                        .map(|own| (own.surface, own.bodies, own.half))
                        .collect();
                    format!("{} {shared:?}", self.aerodynamics_study_key(&aircraft))
                }
                Err(_) => String::new(),
            })
            .collect()
    }

    /// The aircraft studies a study's loads name, each with its solved
    /// aircraft or the job that gives it.
    pub(super) fn aircraft_load_sources(
        &self,
        study: &SimulationStudy,
        folder: Option<&ResultsFolder>,
    ) -> Result<AircraftLoadSources, ModelError> {
        let mut sources = AircraftLoadSources::default();
        for (load, name) in study.aircraft_studies() {
            let known = sources.studies.iter().position(|(own, _)| own == name);
            let place = match known {
                Some(place) => place,
                None => {
                    let prepared = self.prepare_live_aerodynamics(name, folder)?;
                    sources.studies.push((name.to_owned(), prepared));
                    sources.studies.len() - 1
                }
            };
            sources.loads.push(LoadSource {
                load: load.name.clone(),
                study: place,
                shared: self.measured_with_aircraft(study, &*self.aerodynamics_study(name)?),
            });
        }
        Ok(sources)
    }

    /// An Aircraft Load worked out from the solved aircraft this session has;
    /// None while its study is not solved or does not hold for the flight.
    fn known_aircraft_load(
        &self,
        study: &SimulationStudy,
        load: &StudyLoad,
        source: &str,
    ) -> Option<Arc<AppliedAircraft>> {
        let aircraft = self.aerodynamics_study(source).ok()?;
        let (results, live) = self.live_aerodynamics(source).ok()?;
        let shared = self.measured_with_aircraft(study, &aircraft);
        AppliedAircraft::of(load, &results, &live, &shared).ok()
    }

    /// The study with the Aircraft Loads this session can work out, for the
    /// view.
    pub(super) fn with_known_aircraft_loads(&self, study: &mut SimulationStudy) {
        let known: Vec<(String, Arc<AppliedAircraft>)> = study
            .aircraft_studies()
            .filter_map(|(load, source)| {
                let found = self.known_aircraft_load(study, load, source)?;
                Some((load.name.clone(), found))
            })
            .collect();
        for (name, found) in known {
            for load in study.loads.iter_mut().filter(|l| l.name == name) {
                if let LoadSpec::Aircraft { applied, .. } = &mut load.kind {
                    *applied = Some(Arc::clone(&found));
                }
            }
        }
    }
}
