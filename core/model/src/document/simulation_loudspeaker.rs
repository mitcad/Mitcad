// SPDX-License-Identifier: MIT
//! Loudspeaker studies of the document (mitcad#7998; the data in
//! `crate::simulation::loudspeaker`): the drivers among the study's bodies
//! with their components' driver data, the air found between the bodies and
//! kept in the session until they change, Box Response worked out at once,
//! and a port's length put into the design for a tuning. The longer solves
//! are in `simulation_loudspeaker_solve.rs`.

use std::borrow::Cow;
use std::sync::Arc;

use mitcad_vec3::Vec3;
use serde::Serialize;

use super::{Document, ModelError, invalid};
use crate::driver_data::{ConeFace, DriverKind};
use crate::expr::{DEFAULT_DECIMALS, format_value};
use crate::features::OccurrencePath;
use crate::kernel::Kernel;
use crate::simulation::kept::{self, Snapshot};
use crate::simulation::light_results::SessionResults;
use crate::simulation::loudspeaker::{Rim, StudyLoudspeaker, StudyPort, air_key, box_key};
use crate::simulation::loudspeaker_box::{
    AirBody, AirDriver, AirInput, AirPart, AirPort, AirProblem, AirRim, BoxAir, find_air,
};
use crate::simulation::loudspeaker_response::{
    BoxResponse, StudyDriver, SuggestedBox, box_response, port_change_for, suggested_boxes,
};
use crate::simulation::{SimulationStudy, StudyBody, StudyKind};
use crate::transform::Transform;

/// How often Tune To corrects a port's length: the inner end moves in its
/// chamber, whose volume then changes a little.
const TUNING_PASSES: usize = 6;
/// The tuning is met within this share of it.
const TUNED: f64 = 1e-3;

/// The air of a study found in this session, or why there is none, with the
/// key of what it was found in.
#[derive(Debug)]
pub struct KeyedAir {
    pub key: String,
    pub found: Result<Arc<BoxAir>, AirProblem>,
}

/// See [`KeyedAir`]: the last of each study.
type AirSession = SessionResults<KeyedAir>;

/// A study's box as it is now.
#[derive(Debug, Clone)]
pub struct StudyBox {
    pub drivers: Vec<StudyDriver>,
    pub air: Arc<BoxAir>,
    pub response: BoxResponse,
}

/// What each body of a study is, and its drivers in the order of their first
/// bodies.
#[derive(Debug, Clone, Default)]
pub struct StudyParts {
    pub drivers: Vec<StudyDriver>,
    /// By the study's bodies.
    pub parts: Vec<AirPart>,
}

/// The shapes of a study's bodies and rims where the design places them.
pub(super) struct PlacedShapes<S> {
    pub names: Vec<String>,
    pub bodies: Vec<S>,
    /// By port: its mouth's body and its inner rim's.
    pub rims: Vec<[Option<S>; 2]>,
}

/// What Tune To did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tuned {
    pub port: String,
    pub parameter: String,
    /// The parameter's value before and now, mm.
    pub before: f64,
    pub value: f64,
    /// The value as the design shows it.
    pub text: String,
    /// The tuning now, Hz.
    pub frequency: f64,
}

/// The resonance a port gives the box, Hz. Ports between the same two spaces
/// have one together, which goes by the name of one of them.
fn tuning_of(now: &StudyBox, ports: &[StudyPort], port: usize) -> Option<f64> {
    let named = |index: usize| {
        let by = &ports.get(index)?.name;
        let tuning = now.response.tunings.iter().find(|own| own.by == *by)?;
        Some(tuning.frequency)
    };
    let ends = |index: usize| now.air.ports.get(index).map(|own| (own.from, own.to));
    named(port).or_else(|| {
        (0..ports.len())
            .filter(|other| ends(*other) == ends(port))
            .find_map(named)
    })
}

/// What the air is looked for between, of a study's parts and shapes.
pub(super) fn air_input<'a, S>(
    study: &'a SimulationStudy,
    parts: &StudyParts,
    shapes: &'a PlacedShapes<S>,
) -> Result<AirInput<'a, S>, String> {
    let bodies = shapes
        .names
        .iter()
        .zip(&shapes.bodies)
        .zip(&parts.parts)
        .map(|((name, shape), part)| AirBody {
            name: name.clone(),
            shape,
            part: *part,
        })
        .collect();
    let drivers = parts
        .drivers
        .iter()
        .map(|driver| AirDriver {
            name: driver.name.clone(),
            cone: placed_cone(&driver.given.cone, &driver.placement),
            closed_back: driver.given.closed_back,
        })
        .collect();
    fn rim<'a, S>(own: &'a Rim, shape: Option<&'a S>, name: &str) -> Result<AirRim<'a, S>, String> {
        Ok(AirRim {
            shape: shape.ok_or_else(|| format!("the body with the rim of {name} is gone"))?,
            edges: &own.edges,
        })
    }
    let ports = study
        .loudspeaker
        .ports
        .iter()
        .zip(&shapes.rims)
        .map(|(port, [mouth, inner])| {
            Ok(AirPort {
                name: port.name.clone(),
                mouth: rim(&port.mouth, mouth.as_ref(), &port.name)?,
                inner: port
                    .inner
                    .as_ref()
                    .map(|own| rim(own, inner.as_ref(), &port.name))
                    .transpose()?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(AirInput {
        bodies,
        drivers,
        ports,
    })
}

/// A cone's places in the design's coordinates.
fn placed_cone(cone: &[ConeFace], placement: &Transform) -> Vec<ConeFace> {
    cone.iter()
        .map(|place| {
            let normal: Vec3 = placement.apply_vector(place.normal);
            ConeFace {
                at: placement.apply_point(place.at),
                normal: mitcad_vec3::unit(normal).unwrap_or(normal),
            }
        })
        .collect()
}

impl<K: Kernel> Document<K> {
    /// A loudspeaker study by name; one of another kind is refused.
    pub(super) fn loudspeaker_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind != StudyKind::Loudspeaker {
            return Err(invalid(format!("{name} is not a loudspeaker study")));
        }
        Ok(study)
    }

    /// What each body of a loudspeaker study is: damping material as the
    /// study says, a driver's when it is in a component with driver data
    /// (the outermost one), else a wall. The drivers come in the order of the
    /// design's components.
    pub(super) fn loudspeaker_parts(&self, study: &SimulationStudy) -> Result<StudyParts, String> {
        let mut out = StudyParts::default();
        for body in &study.bodies {
            let damping = study.loudspeaker.damping.iter();
            if let Some(index) = damping.enumerate().find(|(_, d)| d.body == *body) {
                out.parts.push(AirPart::Damping(index.0));
                continue;
            }
            let path = self.simulation_body_path(body);
            let own = path.iter().enumerate().find_map(|(at, occurrence)| {
                let component = self.assembly().occurrence(*occurrence)?.component;
                Some((at, component, self.driver_data_of(component)?))
            });
            let Some((at, component, data)) = own else {
                out.parts.push(AirPart::Wall);
                continue;
            };
            let occurrence = OccurrencePath(path[..=at].to_vec());
            let known = out.drivers.iter().position(|d| d.occurrence == occurrence);
            let index = match known {
                Some(index) => index,
                None => {
                    let name = self.assembly().path_name(&occurrence.0);
                    let given = data.block.read().map_err(|why| format!("{name}: {why}"))?;
                    out.drivers.push(StudyDriver {
                        component,
                        placement: self.path_transform(&occurrence.0),
                        occurrence,
                        name,
                        given,
                    });
                    out.drivers.len() - 1
                }
            };
            out.parts.push(AirPart::Driver(index));
        }
        // In the design's order, whatever order the bodies were picked in.
        let place = |driver: &StudyDriver| -> Vec<Option<usize>> {
            let all = &self.assembly().occurrences;
            let path = driver.occurrence.0.iter();
            path.map(|uid| all.iter().position(|o| o.uid == *uid))
                .collect()
        };
        let places: Vec<_> = out.drivers.iter().map(place).collect();
        for part in &mut out.parts {
            if let AirPart::Driver(index) = part {
                let own = &places[*index];
                *index = places.iter().filter(|other| *other < own).count();
            }
        }
        out.drivers.sort_by_cached_key(place);
        Ok(out)
    }

    /// The drivers and passive radiators among a study's bodies.
    pub fn loudspeaker_drivers(&self, name: &str) -> Result<Vec<StudyDriver>, ModelError> {
        let study = self.loudspeaker_study(name)?;
        let parts = self
            .loudspeaker_parts(study)
            .map_err(|why| invalid(format!("{name}: {why}")))?;
        Ok(parts.drivers)
    }

    /// The drivers' whole data and whose each body is, for a key.
    fn loudspeaker_data(&self, study: &SimulationStudy) -> serde_json::Value {
        let Ok(parts) = self.loudspeaker_parts(study) else {
            return serde_json::Value::Null;
        };
        let drivers: Vec<_> = parts
            .drivers
            .iter()
            .map(|driver| {
                let block = self.driver_data_of(driver.component);
                serde_json::json!([
                    driver.occurrence,
                    driver.placement,
                    block.map(|data| data.block.value().clone())
                ])
            })
            .collect();
        serde_json::json!([drivers, numbered(&parts.parts)])
    }

    /// The key of a study's Box Response.
    pub(super) fn loudspeaker_box_key(&self, study: &SimulationStudy) -> String {
        let bodies = self.propeller_bodies(study);
        box_key(&study.loudspeaker, &self.loudspeaker_data(study), &bodies)
    }

    /// Everything the inside of the box follows from besides the study's own
    /// values: the drivers' data and the bodies' materials, whose density is
    /// not among their properties.
    pub(super) fn loudspeaker_inputs(&self, study: &SimulationStudy) -> serde_json::Value {
        let materials: Vec<_> = study
            .bodies
            .iter()
            .map(|body| {
                let material = self.simulation_material(study, body);
                (material.density, &material.properties)
            })
            .collect();
        serde_json::json!([self.loudspeaker_data(study), materials])
    }

    /// The shapes of a study's bodies and rims where the design places them.
    pub(super) fn loudspeaker_shapes(
        &self,
        study: &SimulationStudy,
    ) -> Result<PlacedShapes<K::Shape>, String> {
        let placed = |body: &StudyBody| -> Result<K::Shape, String> {
            let name = self.simulation_body_label(study, body);
            self.simulation_body_shape(body)
                .ok_or_else(|| format!("body {name} is gone"))?
                .map(Cow::into_owned)
                .map_err(|e| format!("body {name}: {e}"))
        };
        Ok(PlacedShapes {
            names: study
                .bodies
                .iter()
                .map(|body| self.simulation_body_label(study, body))
                .collect(),
            bodies: study
                .bodies
                .iter()
                .map(placed)
                .collect::<Result<_, String>>()?,
            rims: study
                .loudspeaker
                .ports
                .iter()
                .map(|port| {
                    Ok([
                        Some(placed(&port.mouth.body)?),
                        port.inner
                            .as_ref()
                            .map(|own| placed(&own.body))
                            .transpose()?,
                    ])
                })
                .collect::<Result<_, String>>()?,
        })
    }

    /// The key of a study's air.
    pub(super) fn loudspeaker_air_key(
        &self,
        study: &SimulationStudy,
        parts: &StudyParts,
    ) -> String {
        let cones: Vec<_> = parts
            .drivers
            .iter()
            .map(|driver| {
                (
                    driver.placement,
                    &driver.given.cone,
                    driver.given.closed_back,
                )
            })
            .collect();
        let mut bodies = self.propeller_bodies(study);
        // A rim may be on a body that is not in the study.
        for port in &study.loudspeaker.ports {
            for rim in [Some(&port.mouth), port.inner.as_ref()]
                .into_iter()
                .flatten()
            {
                bodies.push((
                    self.body_version(rim.body.body).unwrap_or(0),
                    self.simulation_body_placement(&rim.body),
                ));
            }
        }
        let own = (cones, numbered(&parts.parts));
        air_key(&study.loudspeaker, &own, &bodies)
    }

    /// The air between a study's bodies: found once and kept in the session
    /// until the bodies, the ports or the drivers' cones change.
    fn loudspeaker_air_of(
        &self,
        study: &SimulationStudy,
        parts: &StudyParts,
    ) -> Result<Arc<BoxAir>, AirProblem> {
        let key = self.loudspeaker_air_key(study, parts);
        let session = self.side_cache::<AirSession>();
        let id = study.identity.id();
        if let Some(known) = session.get(id).filter(|known| known.key == key) {
            return known.found.clone();
        }
        let find = || -> Result<_, AirProblem> {
            let shapes = self.loudspeaker_shapes(study)?;
            let input = air_input(study, parts, &shapes)?;
            let stopped = || self.monitor().is_some_and(|m| m.is_cancelled());
            find_air(self.kernel(), &input, &stopped)
        };
        let found = find().map(|(air, _)| Arc::new(air));
        // A search that was stopped found nothing out.
        if !self.monitor().is_some_and(|m| m.is_cancelled()) {
            session.put(
                id,
                Arc::new(KeyedAir {
                    key,
                    found: found.clone(),
                }),
            );
        }
        found
    }

    /// The air of a study's box, or why there is none, with the place of a
    /// leak.
    pub fn loudspeaker_air(&self, name: &str) -> Result<Arc<BoxAir>, AirProblem> {
        let study = self
            .loudspeaker_study(name)
            .map_err(|e| AirProblem::from(e.to_string()))?;
        self.loudspeaker_study_air(study)
    }

    fn loudspeaker_study_air(&self, study: &SimulationStudy) -> Result<Arc<BoxAir>, AirProblem> {
        let problems = self.loudspeaker_problems_before(study);
        if let Some(problem) = problems.into_iter().next() {
            return Err(problem.into());
        }
        let parts = self.loudspeaker_parts(study)?;
        self.loudspeaker_air_of(study, &parts)
    }

    /// A study's drivers, air and Box Response as the design is now.
    pub fn loudspeaker_box(&self, name: &str) -> Result<StudyBox, AirProblem> {
        let study = self
            .loudspeaker_study(name)
            .map_err(|e| AirProblem::from(e.to_string()))?;
        self.loudspeaker_study_box(study)
    }

    /// The same with other values, before the study keeps them.
    pub fn loudspeaker_box_with(
        &self,
        name: &str,
        values: &StudyLoudspeaker,
    ) -> Result<StudyBox, AirProblem> {
        let mut study = self
            .loudspeaker_study(name)
            .map_err(|e| AirProblem::from(e.to_string()))?
            .clone();
        study.loudspeaker = values.clone();
        self.loudspeaker_study_box(&study)
    }

    fn loudspeaker_study_box(&self, study: &SimulationStudy) -> Result<StudyBox, AirProblem> {
        let air = self.loudspeaker_study_air(study)?;
        let drivers = self.loudspeaker_parts(study)?.drivers;
        let response = box_response(&study.loudspeaker, &drivers, &air)?;
        Ok(StudyBox {
            drivers,
            air,
            response,
        })
    }

    /// The same while the air is the one found last: nothing is looked for.
    /// For lists that are read again and again.
    pub fn loudspeaker_known_box(&self, name: &str) -> Option<StudyBox> {
        let study = self.loudspeaker_study(name).ok()?;
        let parts = self.loudspeaker_parts(study).ok()?;
        let known = self.side_cache::<AirSession>().get(study.identity.id())?;
        if known.found.is_err() || known.key != self.loudspeaker_air_key(study, &parts) {
            return None;
        }
        self.loudspeaker_box(name).ok()
    }

    /// What keeps the air from being looked for, in words.
    fn loudspeaker_problems_before(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = self.gone_simulation_bodies(study);
        for port in &study.loudspeaker.ports {
            for rim in [Some(&port.mouth), port.inner.as_ref()]
                .into_iter()
                .flatten()
            {
                if self.body_shape(rim.body.body).is_none() {
                    problems.push(format!("the body with the rim of {} is gone", port.name));
                }
            }
        }
        for damping in &study.loudspeaker.damping {
            if !study.bodies.contains(&damping.body) {
                problems.push(format!(
                    "the damping material {} is not among the study's bodies",
                    self.body_name(damping.body.body)
                ));
            }
        }
        match self.loudspeaker_parts(study) {
            Err(why) => problems.push(why),
            Ok(parts) if parts.drivers.is_empty() => problems.push(
                "no driver is among the study's bodies: give a component its driver data"
                    .to_owned(),
            ),
            Ok(parts) => {
                let has_driver = parts
                    .drivers
                    .iter()
                    .any(|driver| driver.given.kind == DriverKind::Driver);
                if !has_driver {
                    problems.push(
                        "the study's bodies have a passive radiator but no driver".to_owned(),
                    );
                }
                let air = study.loudspeaker.air();
                for driver in &parts.drivers {
                    let read = match driver.given.kind {
                        DriverKind::Driver => driver.given.driver(&air).map(|_| ()),
                        DriverKind::PassiveRadiator => {
                            driver.given.passive_radiator(&air).map(|_| ())
                        }
                    };
                    if let Err(why) = read {
                        problems.push(format!("{}: {why}", driver.name));
                    }
                }
            }
        }
        problems
    }

    /// What keeps a loudspeaker study from being worked out, in words: its
    /// drivers, its rims, a leak of its box.
    pub(super) fn loudspeaker_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = self.loudspeaker_problems_before(study);
        if problems.is_empty()
            && let Err(why) = self.loudspeaker_box(&study.name)
        {
            problems.push(why.text);
        }
        if problems.is_empty() {
            problems.extend(self.loudspeaker_wall_problems(study));
        }
        problems
    }

    /// The usual boxes for one of the study's drivers.
    pub fn loudspeaker_suggestions(
        &self,
        name: &str,
    ) -> Result<Vec<(String, Vec<SuggestedBox>)>, ModelError> {
        let drivers = self.loudspeaker_drivers(name)?;
        let study = self.loudspeaker_study(name)?;
        drivers
            .iter()
            .filter(|driver| {
                // One closed at its back has its box.
                driver.given.kind == DriverKind::Driver && !driver.given.closed_back
            })
            .map(|driver| {
                suggested_boxes(&study.loudspeaker, &driver.given)
                    .map(|boxes| (driver.name.clone(), boxes))
                    .map_err(|why| invalid(format!("{}: {why}", driver.name)))
            })
            .collect()
    }

    /// Tune To: the length of a port so that the box resonates at
    /// `frequency`, put into the design's parameter the study names for it,
    /// in one undo step. The length is looked for on a copy of the design,
    /// rebuilt with each length, so that what else follows the parameter
    /// counts. Refused in words without a parameter, for a tuning no length
    /// gives, and where the design cannot be built with it.
    pub fn tune_loudspeaker(
        &mut self,
        name: &str,
        port: &str,
        frequency: f64,
    ) -> Result<Tuned, ModelError> {
        let refused = |why: String| invalid(format!("{name}: {why}"));
        let study = self.loudspeaker_study(name)?;
        if !(frequency.is_finite() && frequency > 0.0) {
            return Err(refused("the tuning must be above zero".to_owned()));
        }
        let index = study
            .loudspeaker
            .ports
            .iter()
            .position(|own| own.name == port)
            .ok_or_else(|| refused(format!("there is no port {port}")))?;
        let own = &study.loudspeaker.ports[index];
        if own.length.is_some() {
            return Err(refused(format!(
                "the length of {port} is typed in the study and does not follow the design: take it away first"
            )));
        }
        let parameter = own.parameter.clone().ok_or_else(|| {
            refused(format!(
                "{port} has no parameter for its length: choose the design's parameter first"
            ))
        })?;
        // The parameter moves these ports too.
        let together = study
            .loudspeaker
            .ports
            .iter()
            .filter(|own| own.length.is_none() && own.parameter.as_ref() == Some(&parameter))
            .count()
            > 1;
        let (_, found) = self.settable_parameter(&parameter)?;
        let (before, unit) = (found.value(), found.unit());
        let mut trial = self.fork().ok_or_else(|| {
            invalid("this design's geometry kernel cannot evaluate a copy of the design")
        })?;
        let mut value = before;
        let mut reached = None;
        // The value before the last, with the air it gave the ports to move
        // (1 over the tuning's square).
        let mut last: Option<(f64, f64)> = None;
        for pass in 0..TUNING_PASSES {
            let now = trial
                .loudspeaker_box(name)
                .map_err(|why| refused(why.text))?;
            let ports = &trial.loudspeaker_study(name)?.loudspeaker.ports;
            let tuned = tuning_of(&now, ports, index)
                .ok_or_else(|| refused(format!("{port} gives the box no resonance of its own")))?;
            if (tuned / frequency - 1.0).abs() <= TUNED {
                reached = Some(tuned);
                break;
            }
            if pass + 1 == TUNING_PASSES {
                break;
            }
            let change = if together {
                // The length of one alone, the others as they are, says
                // nothing here. The mass of the ports' air grows evenly with
                // the length of all.
                let mass = tuned.powi(-2);
                let change = match last {
                    None => 0.1 * now.air.ports[index].length,
                    Some((other, before)) => {
                        (frequency.powi(-2) - mass) * (value - other) / (mass - before)
                    }
                };
                last = Some((value, mass));
                if !change.is_finite() {
                    break;
                }
                if now.air.ports[index].length + change <= 0.0 {
                    return Err(refused(
                        "the ports would have no length left at that frequency: give them larger openings or tune lower"
                            .to_owned(),
                    ));
                }
                change
            } else {
                let study = trial.loudspeaker_study(name)?;
                port_change_for(&study.loudspeaker, &now.drivers, &now.air, index, frequency)
                    .map_err(refused)?
            };
            // To a thousandth of a millimeter: a length someone reads.
            value = ((value + change) * 1e3).round() * 1e-3;
            trial.put_parameter_values(
                format!("Tune {port}"),
                &[(parameter.clone(), value)],
                true,
            )?;
        }
        let Some(reached) = reached else {
            return Err(refused(format!(
                "the length of {port} does not follow {parameter} as it should: the tuning was not reached"
            )));
        };
        let wanted = [(parameter.clone(), value)];
        self.put_parameter_values(format!("Tune {port}"), &wanted, true)?;
        Ok(Tuned {
            port: port.to_owned(),
            parameter,
            before,
            value,
            text: format_value(value, unit, DEFAULT_DECIMALS),
            frequency: reached,
        })
    }

    /// A loudspeaker study's present result as it is kept and compared: Box
    /// Response, with what the solves found while that is current.
    pub(super) fn loudspeaker_snapshot(&self, study: &SimulationStudy) -> Option<Snapshot> {
        let now = self.loudspeaker_box(&study.name).ok()?;
        let whole = self.loudspeaker_whole(study, &now);
        Some(kept::of_loudspeaker(&whole))
    }
}

/// The parts as plain numbers, for a key.
fn numbered(parts: &[AirPart]) -> Vec<(u8, usize)> {
    parts
        .iter()
        .map(|part| match part {
            AirPart::Wall => (0, 0),
            AirPart::Driver(index) => (1, *index),
            AirPart::Damping(index) => (2, *index),
        })
        .collect()
}
