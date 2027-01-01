// SPDX-License-Identifier: MIT
//! Aerodynamics studies in the API (mitcad#6073): the `simulation_surfaces`
//! query (the aircraft found on the study's bodies, with its mass and
//! center of gravity), the `simulation_air_forces` query (a solved aircraft
//! at any angle, speed and deflection, mitcad#6077), what
//! `simulation_results`, `simulation_field` and `solve_simulation_study`
//! answer for a study of this kind, and its part of the report. See
//! `reference/simulation.md`, "Simulation: aerodynamics of an
//! aircraft".
//!
//! Forces and speeds are in SI units, places and lengths on the aircraft in
//! the design's coordinates and millimeters, angles in degrees.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation::CheckQuery;
use super::simulation_report::{Units, escape, number, table};
use super::wing_comparison::feature_ref;
use mitcad_aero::results::StripStates;
use mitcad_aero::{Condition, Control, Live};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::aerodynamics::{
    AerodynamicsResults, AlongSpan, Balance, SectionsBy, StudyAerodynamics, StudySurface,
    StudyWing, balance_advice,
};
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::{AerodynamicsReport, Document, PreparedAerodynamics, StudyAircraft};

/// Millimeters in a meter.
const MM: f64 = 1000.0;
/// Square millimeters in a square meter.
const MM2: f64 = 1e6;

/// Whether a study is calculated here.
pub(super) fn is_aerodynamics<K: Kernel>(doc: &Document<K>, name: &str) -> Result<bool, ApiError> {
    Ok(doc.simulation_study(name)?.kind == StudyKind::Aerodynamics)
}

/// The wing a surface of a command is linked to in its file form: given by
/// its uid or name alone, or in an object's `feature`.
fn name_wing<K: Kernel>(doc: &Document<K>, wing: &mut Value) -> Result<(), ApiError> {
    let text = wing.as_str().or_else(|| wing.get("feature")?.as_str());
    let Some(text) = text.map(str::to_owned) else {
        return Ok(());
    };
    // One that is gone stays as it is: whether the study had it is asked
    // of the whole link.
    let feature = match text.parse::<FeatureUid>() {
        Ok(uid) => uid,
        Err(_) => feature_ref(doc, &text)?,
    };
    if wing.is_string() {
        *wing = json!({"feature": feature});
    } else {
        wing["feature"] = json!(feature);
    }
    Ok(())
}

/// The study's values from a command: their file form, where a body may
/// also be given by its uid or its name alone. A body they name that the
/// study does not have joins it.
pub(super) fn apply<K: Kernel>(
    doc: &Document<K>,
    study: &mut SimulationStudy,
    mut value: Value,
) -> Result<(), ApiError> {
    let resolve = |bodies: &mut Value| -> Result<(), ApiError> {
        for body in bodies.as_array_mut().into_iter().flatten() {
            let text = match &*body {
                Value::String(text) => Some(text.clone()),
                Value::Object(own) => own.get("body").and_then(Value::as_str).map(str::to_owned),
                _ => None,
            };
            let Some(text) = text else { continue };
            let uid = super::simulation::body_ref(doc, &text)?;
            if body.is_string() {
                *body = json!({"body": uid});
            } else {
                body["body"] = json!(uid);
            }
        }
        Ok(())
    };
    if let Some(bodies) = value.get_mut("fuselage") {
        resolve(bodies)?;
    }
    for list in ["surfaces", "controls"] {
        for item in value
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(bodies) = item.get_mut("bodies") {
                resolve(bodies)?;
            }
            // The Wing or the Wing Structure it is linked to (mitcad#7785).
            if let Some(wing) = item.get_mut("wing") {
                name_wing(doc, wing)?;
            }
        }
    }
    let values: StudyAerodynamics = serde_json::from_value(value)
        .map_err(|e| ApiError(format!("the aerodynamics values cannot be read: {e}")))?;
    // A link the study had stays also when its wing is gone, so that the
    // rest can still be edited.
    let had = |wing: &StudyWing| {
        let surfaces = &study.aerodynamics.surfaces;
        surfaces.iter().any(|s| s.wing.as_ref() == Some(wing))
    };
    for surface in &values.surfaces {
        if let Some(wing) = surface.wing.as_ref().filter(|wing| !had(wing)) {
            doc.check_linked_wing(wing)
                .map_err(|e| ApiError(format!("{}: {e}", surface.name)))?;
        }
    }
    let named = values
        .surfaces
        .iter()
        .flat_map(|s| &s.bodies)
        .chain(values.controls.iter().flat_map(|c| &c.bodies))
        .chain(&values.fuselage);
    for body in named {
        if study.placements_of(body.body) == 0 {
            study.bodies.push(body.clone());
        }
    }
    study.aerodynamics = values;
    Ok(())
}

/// Where a surface's section data come from, in the report.
fn sections_text(by: SectionsBy) -> &'static str {
    match by {
        SectionsBy::Table => "The table given",
        SectionsBy::Model => "Trained section model",
        SectionsBy::Estimate => "Estimate",
    }
}

/// The aircraft's mass in the design: `mass` (kg), `center_of_gravity`
/// (mm), `inertia` (kg·m² about it, along aft, right and up); null without
/// a mass.
fn mass_json(mass: Option<&mitcad_aero::Mass>, frame: &mitcad_aero::reader::Frame) -> Value {
    mass.map_or(Value::Null, |m| {
        json!({
            "mass": m.mass,
            "center_of_gravity": frame.design_point(m.center),
            "inertia": m.inertia,
        })
    })
}

fn frame_json(frame: &mitcad_aero::reader::Frame) -> Value {
    json!({
        "forward": frame.aft.map(|v| if v == 0.0 { 0.0 } else { -v }),
        "right": frame.right,
        "up": frame.up,
        "origin": frame.origin,
    })
}

/// The wing a surface is linked to (mitcad#7785): its `feature`, `name` and
/// `type`, whether its `controls` are the aircraft's, and the `bodies` that
/// weigh as the surface now, each once; null without one.
fn linked_json<K: Kernel>(doc: &Document<K>, surface: &StudySurface) -> Value {
    let Some(wing) = &surface.wing else {
        return Value::Null;
    };
    let entry = doc.feature(wing.feature);
    json!({
        "feature": wing.feature,
        "name": entry.map(|entry| &entry.name),
        "type": entry.map(|entry| entry.def.type_name()),
        "occurrence": wing.occurrence,
        "controls": wing.controls,
        "bodies": surface.bodies,
    })
}

/// The `simulation_surfaces` query: the aircraft MitCad finds on an
/// aerodynamics study's bodies, before any solve: `axes` (its `forward`,
/// `right` and `up` in the design and a point of its plane of symmetry),
/// `surfaces` (each `name`, `role`, `span`, `area`, `aspect_ratio`,
/// `mean_chord`, `sweep` of the quarter-chord line, `dihedral`,
/// `section_data`, where its sections' coefficients come from, and
/// `stations` from the root to the tip), `controls`, `fuselage`,
/// `mirrored_bodies` (those the aircraft has a second time, mirrored in its
/// plane of symmetry: a half that is modelled alone), `balance` and `notes`,
/// what the user should check, in words.
pub(super) fn surfaces_json<K: Kernel>(
    doc: &Document<K>,
    query: &CheckQuery,
) -> Result<Value, ApiError> {
    let StudyAircraft { read, balance } = doc.simulation_surfaces(&query.study)?;
    let frame = &read.frame;
    let study = doc.aerodynamics_study(&query.study)?;
    let given = &study.aerodynamics.surfaces;
    let surfaces: Vec<Value> = read
        .surfaces
        .iter()
        .zip(&read.typed)
        .zip(given)
        .map(|((found, typed), given)| {
            let surface = &found.surface;
            let first = surface.stations.first();
            let last = surface.stations.last();
            // From the root to the tip along the quarter-chord line.
            let (sweep, dihedral) = first.zip(last).map_or((0.0, 0.0), |(a, b)| {
                let quarter = |s: &mitcad_aero::Station| s.leading[0] + 0.25 * s.chord;
                let (y, z) = (b.leading[1] - a.leading[1], b.leading[2] - a.leading[2]);
                (
                    (quarter(b) - quarter(a)).atan2(y.hypot(z)),
                    if surface.role == mitcad_aero::Role::Fin {
                        0.0
                    } else {
                        z.atan2(y)
                    },
                )
            });
            let whole = surface.length();
            let mut way = 0.0;
            let mut before = first.map(|s| s.leading);
            let stations: Vec<Value> = surface
                .stations
                .iter()
                .zip(typed)
                .map(|(station, typed)| {
                    let own = station.leading;
                    if let Some(last) = before.replace(own) {
                        way += (own[1] - last[1]).hypot(own[2] - last[2]);
                    }
                    let outline = &found.outlines[station.section];
                    json!({
                        "at": if whole > 0.0 { way / whole } else { 0.0 },
                        "leading_edge": frame.design_point(own),
                        "chord": MM * station.chord,
                        "twist": station.twist.to_degrees(),
                        "thickness": outline.thickness(),
                        "camber": outline.camber(),
                        "outline": outline.points(),
                        "typed": {"chord": typed[0], "twist": typed[1]},
                    })
                })
                .collect();
            let (span, area) = (surface.span(), surface.area());
            json!({
                "name": surface.name,
                "role": surface.role,
                "span": MM * span,
                "area": MM2 * area,
                "aspect_ratio": span * span / area,
                "mean_chord": MM * surface.mean_chord(),
                "sweep": sweep.to_degrees(),
                "dihedral": dihedral.to_degrees(),
                "mirrored": surface.mirrored,
                "section_data": given.sections_by(),
                "stations": stations,
                "linked": linked_json(doc, given),
                "notes": found.notes,
            })
        })
        .collect();
    let controls: Vec<Value> = read
        .controls
        .iter()
        .map(|control| {
            json!({
                "name": control.name,
                "kind": control.kind,
                "surface": read.surfaces[control.surface].surface.name,
                "from": control.from,
                "to": control.to,
                "hinge": control.hinge,
            })
        })
        .collect();
    let fuselage = read.fuselage.as_ref().map(|fuselage| {
        json!({
            "length": MM * fuselage.length(),
            "volume": MM2 * MM * fuselage.volume(),
            "fineness": fuselage.fineness(),
        })
    });
    Ok(json!({
        "study": query.study,
        "axes": frame_json(frame),
        "surfaces": surfaces,
        "controls": controls,
        "fuselage": fuselage,
        "mirrored_bodies": study.aerodynamics.mirrored_bodies(&study),
        "balance": balance_json(&balance, frame),
        "notes": read.notes(),
    }))
}

fn balance_json(balance: &Balance, frame: &mitcad_aero::reader::Frame) -> Value {
    let mut value = mass_json(balance.mass.as_ref(), frame);
    if value.is_null() {
        value = json!({"mass": null, "center_of_gravity": null, "inertia": null});
    }
    value["notes"] = json!(balance.notes);
    value
}

/// Each strip in a state of the aircraft, its place in the design.
fn strips_json(results: &AerodynamicsResults, states: &StripStates) -> Vec<Value> {
    let aero = &results.aero;
    aero.strips
        .iter()
        .zip(&states.rows)
        .map(|(strip, row)| {
            json!({
                "surface": aero.surfaces[strip.surface].name,
                "place": strip.place,
                "at": results.frame.design_point(strip.middle()),
                "width": MM * strip.width,
                "chord": MM * strip.chord,
                "lift_per_span": row.lift_per_span,
                "lift": row.lift,
                "drag": row.drag,
                "moment": row.moment,
                "angle": row.angle,
                "reynolds": row.reynolds,
                "stall_margin": 1.0 - row.used,
                "trusted": row.trusted,
                "force": results.frame.design_direction(row.force),
                "turning": results.frame.design_direction(row.turning),
            })
        })
        .collect()
}

/// An aerodynamics study's results without the study's name; `values` are
/// the study's when the results are current, for the advice on its masses.
fn summary(results: &AerodynamicsResults, values: Option<&StudyAerodynamics>) -> Value {
    let aero = &results.aero;
    let frame = &results.frame;
    let strips = |states: &StripStates| {
        json!({
            "speed": states.speed,
            "angle": states.angle,
            "strips": strips_json(results, states),
        })
    };
    let place = |aft: f64| results.design_place(aft);
    let ahead = aero
        .neutral_point
        .zip(aero.mass)
        .map(|(neutral, mass)| MM * (neutral - mass.center[0]));
    let mut answer = json!({
        "analysis": "aerodynamics",
        "axes": frame_json(frame),
        "speed": aero.speed,
        "density": aero.density,
        "reference": {
            "area": MM2 * aero.reference.area,
            "span": MM * aero.reference.span,
            "chord": MM * aero.reference.chord,
        },
        "stall": aero.stall,
        "best_glide": aero.best_glide,
        "level": aero.level,
        "neutral_point": aero.neutral_point.map(place),
        "neutral_spread": results.neutral_spread.map(|s| json!({
            "front": place(s.front),
            "rear": place(s.rear),
            "by_model": place(s.by_model),
            "by_estimate": place(s.by_estimate),
            "apart": MM * (s.rear - s.front),
        })),
        "section_data": results.section_data,
        "ahead_of_neutral_point": ahead,
        "stability_margin": aero.stability_margin,
        "stable": aero.stability_margin.map(|margin| margin > 0.0),
        "fuselage_margin": aero.fuselage_margin,
        "usual_center": aero.usual_center.map(|ends| ends.map(place)),
        "balance_advice": values.and_then(|values| balance_advice(values, results)),
        "angles": aero.angles,
        "speeds": aero.speeds,
        "derivatives": aero.derivatives,
        "controls": aero.control_effects,
        "flight": strips(&aero.in_flight),
        "at_stall": aero.at_stall.as_ref().map(strips),
        "notes": results.notes,
        "warnings": aero.warnings,
        "limits": aero.limits,
    });
    let mass = mass_json(aero.mass.as_ref(), frame);
    for key in ["mass", "center_of_gravity", "inertia"] {
        answer[key] = mass[key].clone();
    }
    answer
}

/// The `simulation_air_forces` query: a solved aircraft in any flight; what
/// is left out is as in the solved one.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AirForcesQuery {
    study: String,
    /// m/s.
    #[serde(default)]
    speed: Option<f64>,
    /// Degrees.
    #[serde(default)]
    angle: Option<f64>,
    /// Degrees, the air from the right positive.
    #[serde(default)]
    sideslip: Option<f64>,
    /// Deflections (degrees) by the control surfaces' names.
    #[serde(default)]
    controls: BTreeMap<String, f64>,
}

/// A query's flight: the solved one with what the query gives in its place.
fn condition(live: &Live, query: &AirForcesQuery) -> Result<Condition, ApiError> {
    let mut at = live.solved().clone();
    at.speed = query.speed.unwrap_or(at.speed);
    at.angle = query.angle.unwrap_or(at.angle);
    at.sideslip = query.sideslip.unwrap_or(at.sideslip);
    let controls = &live.model().aircraft.controls;
    for (name, deflection) in &query.controls {
        let Some(k) = controls.iter().position(|c| c.name == *name) else {
            return Err(ApiError(format!(
                "{}: there is no control surface {name}",
                query.study
            )));
        };
        at.deflections[k] = *deflection;
    }
    Ok(at)
}

fn condition_json(live: &Live, at: &Condition) -> Value {
    let controls: serde_json::Map<String, Value> = live
        .model()
        .aircraft
        .controls
        .iter()
        .zip(&at.deflections)
        .map(|(control, deflection)| (control.name.clone(), json!(deflection)))
        .collect();
    json!({
        "speed": at.speed,
        "angle": at.angle,
        "sideslip": at.sideslip,
        "controls": controls,
    })
}

/// `simulation_air_forces`: the coefficients, forces and strips of the
/// solved aircraft in a flight, from the matrix its solve left.
pub(super) fn air_forces_json<K: Kernel>(
    doc: &Document<K>,
    query: &AirForcesQuery,
) -> Result<Value, ApiError> {
    let (results, live) = doc.live_aerodynamics(&query.study)?;
    let found = live
        .at(&condition(&live, query)?, &Control::none())
        .map_err(|e| ApiError(format!("{}: {e}", query.study)))?;
    let mut answer = condition_json(&live, &found.condition);
    answer["study"] = json!(query.study);
    answer["coefficients"] = json!(found.coefficients);
    answer["forces"] = json!(found.forces);
    answer["lift_to_drag"] = json!(found.lift_to_drag);
    answer["load_factor"] = json!(found.load_factor);
    answer["stall_margin"] = json!(found.stall_margin);
    answer["strips"] = json!(strips_json(&results, &found.strips));
    answer["solved"] = condition_json(&live, live.solved());
    answer["range"] = json!(live.range());
    answer["warnings"] = json!(found.warnings);
    Ok(answer)
}

/// A solved aerodynamics study's row in `simulation_studies`: its stall
/// speed, best lift-to-drag ratio and stability margin, `current` false
/// when the design or the study changed since.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Option<Value> {
    let results = doc.aerodynamics_results(&study.name)?;
    let aero = &results.aero;
    Some(json!({
        "stall_speed": aero.stall.as_ref().map(|s| s.speed),
        "lift_to_drag": aero.best_glide.or(aero.level).map(|row| row.lift_to_drag),
        "stability_margin": aero.stability_margin,
        "current": doc.simulation_key(&study.name).is_ok_and(|key| key == results.key),
    }))
}

/// `simulation_results` of an aerodynamics study. It has no load cases and
/// nothing to probe inside its bodies.
pub(super) fn results_json<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    load_case: Option<&str>,
    at: Option<[f64; 3]>,
    cache: Option<&str>,
) -> Result<Value, ApiError> {
    if load_case.is_some() {
        return Err(ApiError(format!("{study} has no load cases")));
    }
    if at.is_some() {
        return Err(ApiError(format!(
            "{study} has nothing to probe: an aircraft study does not solve its bodies' inside"
        )));
    }
    let folder = cache.map(ResultsFolder::new);
    let current = doc
        .current_aerodynamics_results(study, folder.as_ref())?
        .is_some();
    let Some(results) = doc.aerodynamics_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let values = &doc.simulation_study(study)?.aerodynamics;
    let mut answer = summary(&results, current.then_some(values));
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(current);
    Ok(answer)
}

/// `simulation_field` of an aerodynamics study: the wing, tail and fin as
/// they are, colored along their spans by `stall_margin` (the default: the
/// part of its highest lift each section has left, 0 at its stall),
/// `section_lift` (its lift coefficient) or `lift_per_span` (N/m), in
/// `flight` (the default) or at the wing's `stall` (`load_case`). `along`
/// says for each point between which two of the results' `strips` it lies
/// and at what share of the way, three numbers each: the values of another
/// flight's strips (`simulation_air_forces`) on the same points. The
/// bodies without a value, the fuselage's and those inside, are apart in
/// `plain`. A surface modelled by one half has both here, each colored by
/// its own strips.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    quantity: Option<&str>,
    state: Option<&str>,
) -> Result<Value, ApiError> {
    let name = quantity.unwrap_or("stall_margin");
    let Some(shown) = AlongSpan::named(name) else {
        return Err(ApiError(format!(
            "unknown quantity “{name}” (stall_margin, section_lift or lift_per_span)"
        )));
    };
    let unit = if shown == AlongSpan::LiftPerSpan {
        "N/m"
    } else {
        ""
    };
    let Some(results) = doc.aerodynamics_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let state = state.unwrap_or("flight");
    let states = match state {
        "flight" => &results.aero.in_flight,
        "stall" => results
            .aero
            .at_stall
            .as_ref()
            .ok_or_else(|| ApiError(format!("{study} has no stall to show")))?,
        _ => {
            return Err(ApiError(format!(
                "unknown state “{state}” of the aircraft (flight or stall)"
            )));
        }
    };
    let current = results.key == doc.simulation_key(study)?;
    let mut places: Vec<[f64; 3]> = Vec::new();
    let mut values: Vec<f64> = Vec::new();
    let mut along: Vec<Value> = Vec::new();
    let mut triangles: Vec<u32> = Vec::new();
    let mut plain_points: Vec<f64> = Vec::new();
    let mut plain_triangles: Vec<u32> = Vec::new();
    for skin in doc.aerodynamics_view(study, &results.frame)? {
        let between = skin
            .surface
            .as_deref()
            .and_then(|surface| results.between_strips(surface, &skin.points));
        let (count, list) = match between {
            Some(own) => {
                let first = places.len() as u32;
                values.extend(results.along_span(states, shown, &own));
                along.extend(
                    own.iter()
                        .flat_map(|&(one, other, t)| [json!(one), json!(other), json!(t)]),
                );
                places.extend(&skin.points);
                (first, &mut triangles)
            }
            None => {
                let first = (plain_points.len() / 3) as u32;
                plain_points.extend(skin.points.iter().flatten());
                (first, &mut plain_triangles)
            }
        };
        list.extend(skin.triangles.iter().flatten().map(|i| i + count));
    }
    let (min_at, max_at) = super::simulation::extremes(&places, &values);
    let points: Vec<f64> = places.iter().flatten().copied().collect();
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Ok(json!({
        "study": study,
        "solved": true,
        "current": current,
        "load_case": state,
        "quantity": name,
        "unit": unit,
        "scale": 0.0,
        "min": least,
        "max": most,
        "min_at": min_at,
        "max_at": max_at,
        "points": points,
        "values": values,
        "along": along,
        "triangles": triangles,
        "plain": {"points": plain_points, "triangles": plain_triangles},
        "section": Value::Null,
        "probes": [],
        "iso": [],
        "outline": [],
    }))
}

/// An aerodynamics study's solve prepared on the document's thread.
pub(super) struct AerodynamicsSolve {
    prepared: PreparedAerodynamics,
    /// The study's own values, for the advice on its masses.
    values: StudyAerodynamics,
}

impl AerodynamicsSolve {
    pub(super) fn prepare<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        folder: Option<&ResultsFolder>,
        vtk: bool,
    ) -> Result<Self, ApiError> {
        if vtk {
            return Err(ApiError(format!(
                "{name} has no mesh to write to a VTK file: an aircraft study is calculated without one"
            )));
        }
        Ok(Self {
            prepared: doc.prepare_aerodynamics_solve(name, folder)?,
            values: doc.simulation_study(name)?.aerodynamics.clone(),
        })
    }

    /// The answer of `solve_simulation_study` without the study's name.
    pub(super) fn run(&self) -> Result<Value, ApiError> {
        let report: AerodynamicsReport = match &self.prepared {
            PreparedAerodynamics::Current(report) => report.clone(),
            PreparedAerodynamics::Job(job) => job.run().map_err(ApiError)?,
        };
        let mut answer = summary(&report.results, Some(&self.values));
        answer["from_cache"] = json!(report.from_cache);
        if let Some(file) = &report.file {
            answer["file"] = json!(file.to_string_lossy());
        }
        Ok(answer)
    }

    pub(super) fn cancel(&self) {
        if let PreparedAerodynamics::Job(job) = &self.prepared {
            job.cancel();
        }
    }

    /// The stage is `solve` from the start to the end.
    pub(super) fn progress(&self) -> Value {
        match &self.prepared {
            PreparedAerodynamics::Current(_) => json!({"stage": Value::Null, "fraction": 1.0}),
            PreparedAerodynamics::Job(job) => {
                let fraction = job.progress();
                json!({"stage": fraction.map(|_| "solve"), "fraction": fraction.unwrap_or(0.0)})
            }
        }
    }
}

fn row(name: &str, value: String) -> Vec<String> {
    vec![name.to_owned(), value]
}

fn point_text(value: &[f64; 3], units: &Units) -> String {
    let [x, y, z] = value.map(|v| units.length.text(v));
    format!("({x}, {y}, {z})")
}

/// The report's set-up of an aerodynamics study: its surfaces, controls,
/// flight and masses. `names` are the study's bodies'.
pub(super) fn setup_html(
    out: &mut String,
    study: &SimulationStudy,
    names: &[String],
    units: &Units,
) {
    let values = &study.aerodynamics;
    let bodies = |list: &[mitcad_model::simulation::StudyBody]| {
        let found: Vec<String> = list
            .iter()
            .filter_map(|b| study.body_index(b.body, &b.occurrence).ok())
            .filter_map(|i| names.get(i))
            .map(|name| escape(name))
            .collect();
        if found.is_empty() {
            "–".to_owned()
        } else {
            found.join(", ")
        }
    };
    let role = |role: mitcad_aero::Role| match role {
        mitcad_aero::Role::Wing => "Wing",
        mitcad_aero::Role::Tailplane => "Tailplane",
        mitcad_aero::Role::Fin => "Fin",
    };
    let mut parts: Vec<Vec<String>> = values
        .surfaces
        .iter()
        .map(|s| {
            let mut own = bodies(&s.bodies);
            if s.mirror {
                own.push_str(" and its mirror image");
            }
            if s.wing.is_some() {
                own.push_str("; the shape is that of the wing it is linked to");
            }
            vec![
                escape(&s.name),
                role(s.role).to_owned(),
                own,
                sections_text(s.sections_by()).to_owned(),
            ]
        })
        .collect();
    if !values.fuselage.is_empty() {
        parts.push(vec![
            "Fuselage".to_owned(),
            "Fuselage".to_owned(),
            bodies(&values.fuselage),
            "–".to_owned(),
        ]);
    }
    out.push_str("<h3>Aircraft</h3>\n");
    table(out, &["Name", "Part", "Bodies", "Section data"], &parts);
    if !values.controls.is_empty() {
        let kind = |kind: mitcad_aero::ControlKind| match kind {
            mitcad_aero::ControlKind::Elevator => "Elevator",
            mitcad_aero::ControlKind::Aileron => "Aileron",
            mitcad_aero::ControlKind::Rudder => "Rudder",
            mitcad_aero::ControlKind::Flap => "Flap",
        };
        let rows: Vec<Vec<String>> = values
            .controls
            .iter()
            .map(|c| {
                vec![
                    escape(&c.name),
                    kind(c.kind).to_owned(),
                    escape(&c.surface),
                    bodies(&c.bodies),
                ]
            })
            .collect();
        out.push_str("<h3>Control surfaces</h3>\n");
        table(out, &["Name", "Kind", "On", "Bodies"], &rows);
    }
    let mut flight = vec![
        row(
            "Speed",
            values.speed.map_or_else(
                || "the flight with the highest lift-to-drag ratio".to_owned(),
                |v| format!("{} m/s", number(v)),
            ),
        ),
        row(
            "Height above the sea",
            format!("{} m", number(values.height)),
        ),
        row(
            "Air temperature",
            format!("{} °C", number(values.temperature)),
        ),
        row(
            "Surface",
            if values.rough_surface {
                "rough"
            } else {
                "smooth"
            }
            .to_owned(),
        ),
    ];
    if let Some(mass) = values.mass {
        flight.push(row("Mass", format!("{} kg", number(mass))));
    }
    if let Some(center) = &values.center_of_gravity {
        flight.push(row("Center of gravity", point_text(center, units)));
    }
    for added in &values.added_masses {
        flight.push(vec![
            escape(&added.name),
            format!(
                "{} kg at {}",
                number(added.mass),
                point_text(&added.at, units)
            ),
        ]);
    }
    out.push_str("<h3>Flight and mass</h3>\n");
    table(out, &["Setting", "Value"], &flight);
}

/// The report's results of an aerodynamics study, from its
/// `simulation_results`.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let shown = |value: &Value, unit: &str| {
        value.as_f64().map_or_else(
            || "–".to_owned(),
            |v| format!("{} {unit}", number(v)).trim_end().to_owned(),
        )
    };
    let percent = |value: &Value| {
        value
            .as_f64()
            .map_or_else(|| "–".to_owned(), |v| format!("{} %", number(100.0 * v)))
    };
    let place = |value: &Value| {
        serde_json::from_value::<[f64; 3]>(value.clone())
            .map_or_else(|_| "–".to_owned(), |p| point_text(&p, units))
    };
    let length = |value: &Value| {
        value
            .as_f64()
            .map_or_else(|| "–".to_owned(), |v| units.length.text(v))
    };
    let force = |value: &Value| {
        value
            .as_f64()
            .map_or_else(|| "–".to_owned(), |v| units.force.text(v))
    };
    let texts = |key: &str| -> Vec<String> {
        results[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(escape)
            .collect()
    };
    let (stall, best, level) = (&results["stall"], &results["best_glide"], &results["level"]);
    let mut rows = vec![
        row("Mass", shown(&results["mass"], "kg")),
        row("Center of gravity", place(&results["center_of_gravity"])),
        row("Neutral point", place(&results["neutral_point"])),
        row(
            "Center of gravity ahead of the neutral point",
            length(&results["ahead_of_neutral_point"]),
        ),
        row(
            "Stability margin by the mean chord",
            percent(&results["stability_margin"]),
        ),
        row("Stall speed", shown(&stall["speed"], "m/s")),
        row("Highest lift coefficient", shown(&stall["lift"], "")),
        row(
            "Highest lift-to-drag ratio",
            shown(&best["lift_to_drag"], ""),
        ),
        row("Speed of the best glide", shown(&best["speed"], "m/s")),
        row("Speed of the results", shown(&results["speed"], "m/s")),
        row("Angle of attack", shown(&level["angle"], "°")),
        row("Elevator", shown(&level["elevator"], "°")),
        row("Drag", force(&level["drag"])),
        row(
            "Sink rate without thrust",
            shown(&level["sink_rate"], "m/s"),
        ),
    ];
    let spread = &results["neutral_spread"];
    if spread.is_object() {
        rows.push(row("Neutral point, foremost", place(&spread["front"])));
        rows.push(row("Neutral point, rearmost", place(&spread["rear"])));
    }
    for used in results["section_data"].as_array().into_iter().flatten() {
        if let Ok(by) = serde_json::from_value::<SectionsBy>(used["source"].clone()) {
            let name = escape(used["surface"].as_str().unwrap_or_default());
            rows.push(row(
                &format!("Section data, {name}"),
                sections_text(by).to_owned(),
            ));
        }
    }
    if let Some(ends) = results["usual_center"].as_array() {
        for (name, end) in ["foremost", "rearmost"].iter().zip(ends) {
            rows.push(row(&format!("Usual center of gravity, {name}"), place(end)));
        }
    }
    out.push_str("<h3>Flight and balance</h3>\n");
    table(out, &["Value", "Result"], &rows);
    if let Some(first) = stall["first"].as_str() {
        let _ = writeln!(out, "<p>{}.</p>", escape(first));
    }
    if let Some(advice) = results["balance_advice"]["text"].as_str() {
        let _ = writeln!(out, "<p>{}</p>", escape(advice));
    }
    if let Some(note) = results["balance_advice"]["note"].as_str() {
        let _ = writeln!(out, "<p>{}</p>", escape(note));
    }
    for warning in texts("warnings") {
        let _ = writeln!(out, "<p class=\"warning\">{warning}</p>");
    }
    for note in texts("notes") {
        let _ = writeln!(out, "<p class=\"note\">{note}</p>");
    }
    let listed = |key: &str, cells: &dyn Fn(&Value) -> Vec<String>| -> Vec<Vec<String>> {
        results[key]
            .as_array()
            .into_iter()
            .flatten()
            .map(cells)
            .collect()
    };
    let speeds = listed("speeds", &|r| {
        vec![
            shown(&r["speed"], "m/s"),
            shown(&r["angle"], "°"),
            shown(&r["elevator"], "°"),
            force(&r["drag"]),
            shown(&r["lift_to_drag"], ""),
            shown(&r["sink_rate"], "m/s"),
        ]
    });
    if !speeds.is_empty() {
        out.push_str("<h3>By speed</h3>\n");
        table(
            out,
            &[
                "Speed",
                "Angle of attack",
                "Elevator",
                "Drag",
                "Lift-to-drag ratio",
                "Sink rate",
            ],
            &speeds,
        );
    }
    let angles = listed("angles", &|r| {
        vec![
            shown(&r["angle"], "°"),
            shown(&r["lift"], ""),
            shown(&r["induced_drag"], ""),
            shown(&r["profile_drag"], ""),
            shown(&r["drag"], ""),
            shown(&r["moment"], ""),
            shown(&r["lift_to_drag"], ""),
        ]
    });
    out.push_str("<h3>By angle of attack</h3>\n");
    table(
        out,
        &[
            "Angle of attack",
            "Lift coefficient",
            "Induced drag",
            "Profile drag",
            "Whole drag",
            "Moment",
            "Lift-to-drag ratio",
        ],
        &angles,
    );
    let controls = listed("controls", &|r| {
        vec![
            escape(r["name"].as_str().unwrap_or_default()),
            shown(&r["lift"], ""),
            shown(&r["roll"], ""),
            shown(&r["pitch"], ""),
            shown(&r["yaw"], ""),
        ]
    });
    if !controls.is_empty() {
        out.push_str("<h3>Control surfaces, by degree</h3>\n");
        table(out, &["Name", "Lift", "Roll", "Pitch", "Yaw"], &controls);
    }
    out.push_str("<h3>Limits</h3>\n");
    for limit in texts("limits") {
        let _ = writeln!(out, "<p class=\"note\">{limit}</p>");
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulation_report::ReportUnits;
    use super::*;
    use mitcad_aero::results::{AeroResults, SpeedRow, Stall};
    use mitcad_model::simulation::aerodynamics::{NeutralSpread, SurfaceSections};

    fn results() -> AerodynamicsResults {
        let frame =
            mitcad_aero::reader::Frame::new([0.0, 50.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
                .expect("axes");
        AerodynamicsResults {
            key: "0a1b".to_owned(),
            frame,
            aero: AeroResults {
                mass: Some(mitcad_aero::Mass {
                    mass: 0.6,
                    center: [0.075, 0.0, 0.01],
                    inertia: [[0.0; 3]; 3],
                }),
                speed: 8.0,
                stall: Some(Stall {
                    speed: 5.2,
                    first: "Wing stalls first near the middle".to_owned(),
                    ..Stall::default()
                }),
                level: Some(SpeedRow {
                    speed: 8.0,
                    elevator: 0.73,
                    ..SpeedRow::default()
                }),
                neutral_point: Some(0.112),
                stability_margin: Some(0.2),
                warnings: vec!["Rigid <wings>.".to_owned()],
                ..AeroResults::default()
            },
            section_data: vec![SurfaceSections {
                surface: "Wing".to_owned(),
                source: SectionsBy::Model,
            }],
            neutral_spread: None,
            notes: Vec::new(),
        }
    }

    /// Places come out in the design's millimeters, at the height of the
    /// center of gravity.
    #[test]
    fn the_summary_is_in_the_design() {
        let answer = summary(&results(), Some(&StudyAerodynamics::default()));
        let near = |value: &Value, wanted: [f64; 3]| {
            let found: [f64; 3] = serde_json::from_value(value.clone()).expect("a point");
            assert!(
                (0..3).all(|k| (found[k] - wanted[k]).abs() < 1e-9),
                "{found:?}"
            );
        };
        near(&answer["center_of_gravity"], [75.0, 50.0, 10.0]);
        near(&answer["neutral_point"], [112.0, 50.0, 10.0]);
        near(&answer["axes"]["forward"], [-1.0, 0.0, 0.0]);
        let ahead = answer["ahead_of_neutral_point"].as_f64().expect("a length");
        assert!((ahead - 37.0).abs() < 1e-9);
        assert_eq!(answer["stable"], true);
        assert_eq!(answer["best_glide"], Value::Null);
        // The mean chord is not set here, so the neutral point itself is
        // wanted: 37 mm toward the tail, in the design along x.
        let advice = &answer["balance_advice"];
        near(&advice["center_of_gravity"], [112.0, 50.0, 10.0]);
        assert_eq!(advice["target_margin"], 0.1);
        assert!(advice["move_mass"].is_null() && advice["enough"].is_null());
        let text = advice["text"].as_str().expect("words");
        assert!(text.contains("must move 37 mm toward the tail"), "{text}");
        // Not for results that are out of date.
        assert!(summary(&results(), None)["balance_advice"].is_null());
    }

    /// A neutral point the sources disagree on: its ends in the design, and
    /// the advice from the foremost one, with a sentence.
    #[test]
    fn a_spread_neutral_point_is_told() {
        let mut spread = results();
        spread.neutral_spread = Some(NeutralSpread {
            by_model: 0.08,
            by_estimate: 0.112,
            front: 0.08,
            rear: 0.112,
        });
        let answer = summary(&spread, Some(&StudyAerodynamics::default()));
        let told = &answer["neutral_spread"];
        let x = |value: &Value| value[0].as_f64().expect("a place");
        assert!((x(&told["front"]) - 80.0).abs() < 1e-9);
        assert!((x(&told["by_estimate"]) - 112.0).abs() < 1e-9);
        assert!((told["apart"].as_f64().expect("a length") - 32.0).abs() < 1e-9);
        assert_eq!(answer["section_data"][0]["source"], "model");
        // The mean chord is not set here: the foremost point itself.
        let advice = &answer["balance_advice"];
        assert!((x(&advice["center_of_gravity"]) - 80.0).abs() < 1e-9);
        let note = advice["note"].as_str().expect("a sentence");
        assert!(note.contains("put it 32 mm apart"), "{note}");
        assert!(summary(&results(), None)["neutral_spread"].is_null());
        let mut out = String::new();
        results_html(&mut out, &answer, &Units::of(ReportUnits::Metric));
        for wanted in [
            "Neutral point, foremost</td>",
            "Section data, Wing</td><td>Trained section model",
            "put it 32 mm apart",
        ] {
            assert!(out.contains(wanted), "{wanted}: {out}");
        }
    }
}
