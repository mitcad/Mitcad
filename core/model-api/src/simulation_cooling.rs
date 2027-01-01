// SPDX-License-Identifier: MIT
//! Cooling studies in the API (mitcad#6431): what a solve will take
//! (`simulation_cooling_estimate`), the temperatures and the heat of the bodies
//! and their faces (the `cooling` part of `simulation_results`), the temperature
//! and the air as `simulation_field` and `simulation_flow_lines` draw them, the
//! VTK files, the coefficients given to a thermal study
//! (`use_simulation_cooling`), and the report's part.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation::{FieldQuery, ResultsQuery, extremes, field_probes};
use super::simulation_airflow::{FlowMoment, LinesQuery, body_names, filled, plane_of, write_vtk};
use super::simulation_report::{ReportSetup, Units, escape, number, table};
use mitcad_flow::cooling_results::{LIMITS, NARROW, NOT_CHECKED};
use mitcad_flow::{At, BodyHeat, CoolingResults, Ended, When};
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::cooling::{M3_H, StudyCooling};
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::{
    CoolingReport, CoolingSolveJob, Document, PreparedCooling, StudyCoolingResults,
};

/// The most points of the temperatures' history an answer has.
const HISTORY: usize = 400;

/// Whether a study of the design is a cooling study.
pub(super) fn is_cooling<K: Kernel>(doc: &Document<K>, study: &str) -> bool {
    doc.simulation_study(study)
        .is_ok_and(|study| study.kind == StudyKind::Cooling)
}

/// The study's values from a command: their file form, where a body may also be
/// given by its name and an occurrence by its names.
pub(super) fn parsed<K: Kernel>(
    doc: &Document<K>,
    mut value: Value,
) -> Result<StudyCooling, ApiError> {
    for list in ["heat", "emissivities", "fans", "vents"] {
        for item in value
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(text) = item.get("body").and_then(Value::as_str) {
                item["body"] = json!(super::simulation::body_ref(doc, text)?);
            }
            if let Some(text) = item.get("occurrence").and_then(Value::as_str) {
                let path = doc
                    .assembly()
                    .find_path(text)
                    .ok_or_else(|| ApiError(format!("there is no occurrence {}", text.trim())))?;
                item["occurrence"] = json!(mitcad_model::features::OccurrencePath(path));
            }
        }
    }
    serde_json::from_value(value)
        .map_err(|e| ApiError(format!("the cooling values cannot be read: {e}")))
}

/// The `simulation_cooling_estimate` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EstimateQuery {
    study: String,
    /// Whether the solver may use the GPU (the user's preference; true when
    /// left out).
    #[serde(default)]
    gpu: Option<bool>,
    /// Values in place of the study's, as the study takes them: what a panel
    /// tells before the study takes them.
    #[serde(default)]
    cooling: Option<Value>,
}

/// The `simulation_cooling_estimate` query: the cells a solve will take
/// (`cells`, `cell_size` in mm, `cells_across`), its `memory` (bytes), the
/// `device`, the longest solve's `seconds` from the last cooling on the same
/// device in this session (null before one), the `power` (W) made in the bodies,
/// their `area` (mm²), about how much warmer than the air they get
/// (`expected_warmth`, K: a hand's rule, not a result) and in `warnings` what
/// the cells do not show.
pub(super) fn estimate_json<K: Kernel>(
    doc: &Document<K>,
    query: &EstimateQuery,
) -> Result<Value, ApiError> {
    let cooling = match &query.cooling {
        Some(value) => Some(parsed(doc, value.clone())?),
        None => None,
    };
    let (numbers, estimate) =
        doc.cooling_estimate(&query.study, cooling.as_ref(), query.gpu.unwrap_or(true))?;
    let study = doc.simulation_study(&query.study)?;
    let mut warnings = Vec::new();
    if let Some(body) = numbers.thin {
        let bodies = body_names(doc, study);
        let name = bodies.get(body as usize).map_or("a body", String::as_str);
        warnings.push(mitcad_flow::cooling_results::thin_words(name));
    }
    if numbers.narrow {
        warnings.push(NARROW.to_owned());
    }
    warnings.push(NOT_CHECKED.to_owned());
    Ok(json!({
        "study": query.study,
        "cells": estimate.cells,
        "cell_size": numbers.cell_size,
        "cells_across": numbers.cells_across,
        "memory": estimate.memory,
        "seconds": estimate.seconds,
        "device": estimate.device,
        "power": numbers.power,
        "area": numbers.area,
        "height": numbers.height,
        "expected_warmth": numbers.expected,
        "warnings": warnings,
        "limits": LIMITS,
    }))
}

/// The names a study's results are told with.
#[derive(Debug, Clone, Default)]
struct Names {
    bodies: Vec<String>,
    /// The fans' and vents', in the solver's order.
    openings: Vec<String>,
    /// By body and face; empty for results of another design.
    faces: Vec<Vec<Vec<String>>>,
}

impl Names {
    fn of<K: Kernel>(doc: &Document<K>, study: &SimulationStudy, current: bool) -> Self {
        Self {
            bodies: body_names(doc, study),
            openings: study
                .cooling
                .openings()
                .iter()
                .map(|opening| opening.name.to_owned())
                .collect(),
            faces: if current {
                doc.cooling_face_names(study)
            } else {
                Vec::new()
            },
        }
    }

    fn body(&self, body: usize) -> &str {
        self.bodies.get(body).map_or("–", String::as_str)
    }

    fn face(&self, body: u32, face: u32) -> Option<&str> {
        self.faces
            .get(body as usize)?
            .get(face as usize)?
            .first()
            .map(String::as_str)
    }
}

/// A cooling study's results in brief: the summary's shape (`key`, `bodies`,
/// `units`, `analysis`) with the `cooling` part.
fn brief(key: &str, results: &CoolingResults, names: &Names) -> Value {
    json!({
        "key": key,
        "bodies": names.bodies,
        "analysis": "cooling",
        "units": {"length": "mm", "temperature": "°C", "heat": "W", "speed": "m/s",
                  "pressure": "Pa", "flow": "m³/h", "coefficient": "W/(m²·K)",
                  "thermal_resistance": "K/W"},
        "cases": [],
        "cooling": cooling_json(results, names),
        "warnings": results.warnings(&names.bodies),
        "limits": LIMITS,
    })
}

/// The `cooling` part of the results.
fn cooling_json(results: &CoolingResults, names: &Names) -> Value {
    let numbers = &results.numbers;
    let sum = |value: fn(&mitcad_flow::cooling_results::BodyResult) -> f64| -> f64 {
        results.bodies.iter().map(value).sum()
    };
    let bodies: Vec<Value> = results
        .bodies
        .iter()
        .enumerate()
        .map(|(index, body)| {
            json!({
                "body": names.body(index),
                "heated": match body.heat {
                    BodyHeat::None => "no",
                    BodyHeat::Power(_) => "power",
                    BodyHeat::Held(_) => "temperature",
                },
                "highest": body.highest,
                "mean": body.mean,
                "power": body.power,
                "to_air": body.air,
                "radiated": body.radiated,
                "to_bodies": body.touching,
                "thermal_resistance": results.resistance_of(index),
            })
        })
        .collect();
    let faces: Vec<Value> = results
        .faces
        .iter()
        .map(|face| {
            json!({
                "body": names.body(face.body as usize),
                "face": names.face(face.body, face.face),
                "area": face.area,
                "mean": face.mean,
                "to_air": face.air,
                "radiated": face.radiated,
                "coefficient": face.coefficient(results.ambient, false),
                "coefficient_with_radiation": face.coefficient(results.ambient, true),
            })
        })
        .collect();
    let openings = |fans: bool| -> Vec<Value> {
        results
            .openings
            .iter()
            .enumerate()
            .filter(|(_, opening)| opening.fan == fans)
            .map(|(index, opening)| {
                json!({
                    "name": names.openings.get(index),
                    "flow": opening.flow * M3_H,
                    "pressure": opening.pressure,
                })
            })
            .collect()
    };
    let every = results.history.len().div_ceil(HISTORY).max(1);
    let history: Vec<_> = results
        .history
        .iter()
        .skip(every - 1)
        .step_by(every)
        .collect();
    json!({
        "ambient": results.ambient,
        "highest": results.highest(),
        "thermal_resistance": results.resistance(),
        "power": sum(|b| b.power),
        "to_air": sum(|b| b.air),
        "radiated": sum(|b| b.radiated),
        "balance": results.balance,
        "change": results.change,
        "bodies": bodies,
        "faces": faces,
        "fans": openings(true),
        "vents": openings(false),
        "wind": results.windy,
        "rayleigh": results.rayleigh,
        "height": numbers.height,
        "reference_speed": numbers.speed,
        "cells": results.flow.field.cells(),
        "cell_size": numbers.cell_size,
        "cells_across": numbers.cells_across,
        "checked": results.checked(),
        "settled": results.flow.ended == Ended::Settled,
        "ended": results.flow.ended.as_str(),
        "travel": results.flow.travel,
        "device": results.flow.device,
        "seconds": results.flow.seconds,
        "history": {
            "travel": history.iter().map(|r| r.travel).collect::<Vec<f64>>(),
            "highest": history.iter().map(|r| r.highest).collect::<Vec<f64>>(),
            "to_air": history.iter().map(|r| r.air).collect::<Vec<f64>>(),
            "radiated": history.iter().map(|r| r.radiated).collect::<Vec<f64>>(),
        },
    })
}

fn no_load_case(study: &str, load_case: Option<&str>) -> Result<(), ApiError> {
    if load_case.is_some() {
        return Err(ApiError(format!("{study}: a cooling has no load cases")));
    }
    Ok(())
}

/// A study's cooling and whether it is current; none without results.
fn found_of<K: Kernel>(
    doc: &Document<K>,
    study: &str,
) -> Result<Option<(StudyCoolingResults, bool)>, ApiError> {
    let key = doc.simulation_key(study)?;
    Ok(doc.cooling_results(study).map(|found| {
        let current = found.key == key;
        (found, current)
    }))
}

/// The `simulation_results` query of a cooling study: `solved`, `current`, the
/// results in brief and, with `at`, the `probe` there: the `temperature` (°C)
/// and in the air its `velocity` (m/s), `air_speed` and `pressure` (Pa over the
/// still air's), or `outside` beyond the air solved.
pub(super) fn results_json<K: Kernel>(
    doc: &Document<K>,
    query: &ResultsQuery,
) -> Result<Value, ApiError> {
    let name = query.study();
    no_load_case(name, query.load_case())?;
    if let Some(cache) = query.cache() {
        doc.current_cooling_results(name, Some(&ResultsFolder::new(cache)))?;
    }
    let Some((found, current)) = found_of(doc, name)? else {
        return Ok(json!({"study": name, "solved": false}));
    };
    let names = Names::of(doc, doc.simulation_study(name)?, current);
    let mut answer = brief(&found.key, &found.results, &names);
    answer["study"] = json!(name);
    answer["solved"] = json!(true);
    answer["current"] = json!(current);
    if let Some(point) = query.at() {
        answer["probe"] = probe_json(&found.results, point);
    }
    Ok(answer)
}

/// The temperature at a point and in the air its mean flow.
pub(super) fn probe_json(results: &CoolingResults, point: [f64; 3]) -> Value {
    let Some(temperature) = results.temperature_at(point) else {
        return json!({"at": point, "outside": true});
    };
    let mut probe = json!({"at": point, "temperature": temperature});
    if let Some(at) = results.flow.at(point, When::Mean) {
        probe["velocity"] = json!(at.velocity.map(|v| v * results.flow.speed));
        probe["air_speed"] = json!(at.speed() * results.flow.speed);
        probe["pressure"] = json!(at.pressure * results.flow.dynamic_pressure());
    }
    probe
}

/// The quantities `simulation_field` shows of a cooling.
#[derive(Clone, Copy, PartialEq)]
enum Quantity {
    Temperature,
    Speed,
    Pressure,
}

impl Quantity {
    fn named(name: &str) -> Result<Self, ApiError> {
        match name {
            "temperature" => Ok(Self::Temperature),
            "air_speed" => Ok(Self::Speed),
            "pressure" => Ok(Self::Pressure),
            _ => Err(ApiError(format!(
                "a cooling has no quantity “{name}” (temperature, air_speed or pressure)"
            ))),
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Temperature => "°C",
            Self::Speed => "m/s",
            Self::Pressure => "Pa",
        }
    }

    /// Of the air; none for the temperature, which is not in the flow.
    fn of(self, results: &CoolingResults, at: &At) -> Option<f64> {
        match self {
            Self::Temperature => None,
            Self::Speed => Some(at.speed() * results.flow.speed),
            Self::Pressure => Some(at.pressure * results.flow.dynamic_pressure()),
        }
    }

    fn at(self, results: &CoolingResults, point: [f64; 3]) -> Option<f64> {
        match self {
            Self::Temperature => results.temperature_at(point),
            _ => results
                .flow
                .at(point, When::Mean)
                .and_then(|at| self.of(results, &at)),
        }
    }
}

/// What a picture draws: points, the values there, and triangles.
type Drawn = (Vec<[f64; 3]>, Vec<f64>, Vec<[u32; 3]>);

/// The plane through the air, and with the temperature through the bodies too.
fn cut_of(
    results: &CoolingResults,
    quantity: Quantity,
    origin: [f64; 3],
    normal: [f64; 3],
) -> Option<Drawn> {
    if quantity == Quantity::Temperature {
        let cut = results.slice(origin, normal)?;
        return Some((cut.points, cut.temperatures, cut.triangles));
    }
    let cut = results.flow.slice(When::Mean, origin, normal)?;
    let values = cut
        .at
        .iter()
        .map(|at| quantity.of(results, at).unwrap_or(0.0))
        .collect();
    Some((cut.points, values, cut.triangles))
}

/// `simulation_field` of a cooling study: the bodies' surface with its
/// temperature, or with the speed or the pressure of the air beside it, and with
/// a `section` the plane after it (`section.from_triangle`): through the air,
/// for the temperature through the bodies too.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    query: &FieldQuery,
) -> Result<Value, ApiError> {
    no_load_case(&query.study, query.load_case.as_deref())?;
    if !query.iso.is_empty() {
        return Err(ApiError("a cooling has no iso-surfaces".to_owned()));
    }
    only_mean(query.moment.unwrap_or_default())?;
    let name = query.quantity.as_deref().unwrap_or("temperature");
    let quantity = Quantity::named(name)?;
    let Some((found, current)) = found_of(doc, &query.study)? else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let results = &found.results;
    let (mut points, beside) = results.flow.surface_flow(When::Mean);
    let mut triangles = results.flow.surface.triangles.clone();
    let (mut values, unresolved) = if quantity == Quantity::Temperature {
        (results.surface_temperatures(), 0)
    } else {
        let known: Vec<Option<f64>> = beside
            .iter()
            .map(|at| at.as_ref().and_then(|at| quantity.of(results, at)))
            .collect();
        let unresolved = known.iter().filter(|v| v.is_none()).count();
        (filled(known, &triangles), unresolved)
    };
    let mut section = Value::Null;
    if let Some(input) = &query.section {
        let (origin, normal) = plane_of(input, &points)?;
        let from = triangles.len();
        let mut cut_triangles = 0;
        if let Some((cut_points, cut_values, cut)) = cut_of(results, quantity, origin, normal) {
            let first = points.len() as u32;
            cut_triangles = cut.len();
            values.extend(cut_values);
            points.extend(cut_points);
            triangles.extend(cut.iter().map(|t| t.map(|i| i + first)));
        }
        section = json!({
            "origin": origin,
            "normal": normal,
            "cut_triangles": cut_triangles,
            "from_triangle": from,
        });
    }
    let probes: Vec<Value> = field_probes(doc, query)
        .iter()
        .map(|probe| {
            json!({
                "name": probe.name,
                "at": probe.at,
                "body": Value::Null,
                "value": quantity.at(results, probe.at),
                "drawn": probe.at,
            })
        })
        .collect();
    let (min_at, max_at) = extremes(&points, &values);
    Ok(json!({
        "study": query.study,
        "solved": true,
        "current": current,
        "ended": results.flow.ended.as_str(),
        "load_case": Value::Null,
        "quantity": name,
        "unit": quantity.unit(),
        "scale": 0.0,
        "min": values.iter().copied().fold(f64::INFINITY, f64::min),
        "max": values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "min_at": min_at,
        "max_at": max_at,
        "points": points.as_flattened(),
        "values": values,
        "triangles": triangles.as_flattened(),
        "section": section,
        "unresolved": unresolved,
        "probes": probes,
        "iso": [],
        "outline": [],
    }))
}

/// A cooling keeps the mean of its last window for pictures.
fn only_mean(moment: FlowMoment) -> Result<(), ApiError> {
    if moment == FlowMoment::Last {
        return Err(ApiError(
            "a cooling shows the mean of its last temperatures: only an external flow has its last moment"
                .to_owned(),
        ));
    }
    Ok(())
}

/// `simulation_flow_lines` of a cooling study: as an airflow's, with the air's
/// `temperatures` (°C) along each line; around the air that leaves the bodies
/// unless `from` says where.
pub(super) fn lines_json<K: Kernel>(
    doc: &Document<K>,
    query: &LinesQuery,
    count: usize,
) -> Result<Value, ApiError> {
    only_mean(query.moment)?;
    let Some((found, current)) = found_of(doc, &query.study)? else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let results = &found.results;
    let mut range = (f64::INFINITY, f64::NEG_INFINITY);
    let lines: Vec<Value> = results
        .lines(count, query.from)
        .into_iter()
        .map(|line| {
            let speeds: Vec<f64> = line
                .speeds
                .iter()
                .map(|speed| speed * results.flow.speed)
                .collect();
            for speed in &speeds {
                range = (range.0.min(*speed), range.1.max(*speed));
            }
            let temperatures: Vec<f64> = line
                .points
                .iter()
                .map(|p| results.temperature_at(*p).unwrap_or(results.ambient))
                .collect();
            json!({
                "points": line.points.as_flattened(),
                "speeds": speeds,
                "times": line.times,
                "temperatures": temperatures,
            })
        })
        .collect();
    let has = !lines.is_empty();
    Ok(json!({
        "study": query.study,
        "solved": true,
        "current": current,
        "unit": "m/s",
        "min": has.then_some(range.0),
        "max": has.then_some(range.1),
        "lines": lines,
    }))
}

/// A cooling study's solve prepared on the document's thread.
pub(super) struct CoolingSolve {
    solve: PreparedCooling,
    names: Names,
}

impl CoolingSolve {
    pub(super) fn of<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        folder: Option<&ResultsFolder>,
        load_case: Option<&str>,
        gpu: bool,
    ) -> Result<Self, ApiError> {
        no_load_case(name, load_case)?;
        let mut solve = doc.prepare_cooling_solve(name, folder)?;
        if let PreparedCooling::Job(job) = &mut solve {
            job.set_gpu(gpu);
        }
        Ok(Self {
            solve,
            names: Names::of(doc, doc.simulation_study(name)?, true),
        })
    }

    fn job(&self) -> Option<&CoolingSolveJob> {
        match &self.solve {
            PreparedCooling::Job(job) => Some(job),
            PreparedCooling::Current(_) => None,
        }
    }

    pub(super) fn cancel(&self) {
        if let Some(job) = self.job() {
            job.cancel();
        }
    }

    /// `{"stage": "solve", "fraction", "cooling": {"travel", "seconds_left",
    /// "highest"}}`; no stage before the first step.
    pub(super) fn progress(&self) -> Value {
        let Some(job) = self.job() else {
            return json!({"stage": Value::Null, "fraction": 1.0});
        };
        match job.progress() {
            None => json!({"stage": Value::Null, "fraction": 0.0}),
            Some(p) => json!({
                "stage": "solve",
                "fraction": p.fraction,
                "cooling": {
                    "travel": p.travel,
                    "seconds_left": p.seconds_left,
                    "highest": p.hottest,
                },
            }),
        }
    }

    /// Solves, or takes the current results, and answers as
    /// `solve_simulation_study` does, with the results; `vtk` names the `.vtm`
    /// file.
    pub(super) fn run(&self, vtk: Option<&str>) -> Result<(Value, Arc<CoolingResults>), ApiError> {
        let report = match &self.solve {
            PreparedCooling::Current(report) => report.clone(),
            PreparedCooling::Job(job) => job.run().map_err(ApiError)?,
        };
        let CoolingReport {
            results,
            key,
            from_cache,
            file,
        } = &report;
        let mut answer = brief(key, results, &self.names);
        answer["from_cache"] = json!(from_cache);
        if let Some(file) = file {
            answer["file"] = json!(file.to_string_lossy());
        }
        if let Some(path) = vtk {
            let written = write_vtk(Path::new(path), |stem| {
                mitcad_flow::vtk::cooling_files(results, stem)
            })?;
            answer["vtk"] = json!(path);
            answer["vtk_files"] = json!(written);
        }
        Ok((answer, Arc::clone(results)))
    }
}

/// A cooling study's brief in `simulation_studies`, for the Browser: its highest
/// temperature, whether it is checked, and whether the design changed since.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &str) -> Option<Value> {
    let (found, current) = found_of(doc, study).ok()??;
    Some(json!({
        "highest": found.results.highest(),
        "thermal_resistance": found.results.resistance(),
        "checked": found.results.checked(),
        "ended": found.results.flow.ended.as_str(),
        "current": current,
    }))
}

/// The `use_simulation_cooling` command.
pub(super) fn use_json<K: Kernel>(
    doc: &mut Document<K>,
    name: &str,
    thermal: &str,
    radiation: bool,
) -> Result<Value, ApiError> {
    let used = doc.use_cooling_coefficients(name, thermal, radiation)?;
    Ok(json!({
        "study": thermal,
        "conditions": used.conditions,
        "replaced": used.replaced,
        "faces": used.faces,
        "left_out": used.left_out,
    }))
}

fn degrees(value: f64) -> String {
    format!("{} °C", number(value))
}

fn watts(value: Option<f64>) -> String {
    value.map_or("–".to_owned(), |v| format!("{} W", number(v)))
}

/// The report's set-up of a cooling study.
pub(super) fn setup_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let cooling = &setup.study.cooling;
    let vector = |v: &[f64; 3]| {
        let parts: Vec<String> = v.iter().map(|v| number(*v)).collect();
        format!("({})", parts.join(", "))
    };
    let row = |name: &str, value: String| vec![escape(name), escape(&value)];
    let mut rows = vec![
        row(
            "Surrounding air",
            format!(
                "{}, {} m above the sea",
                degrees(cooling.ambient),
                number(cooling.height)
            ),
        ),
        row(
            "Wind",
            cooling.wind.map_or("None: still air".to_owned(), |wind| {
                format!(
                    "{} m/s along {}",
                    number(wind.speed),
                    vector(&wind.direction)
                )
            }),
        ),
        row("Down", vector(&cooling.down)),
    ];
    if let Some(size) = cooling.cell_size {
        rows.push(row("Cell size", units.length.text(size)));
    }
    table(out, &["Setting", "Value"], &rows);
    let rows: Vec<Vec<String>> = setup
        .study
        .bodies
        .iter()
        .zip(&setup.bodies)
        .map(|(body, told)| {
            let heat = match cooling.heat_of(body) {
                BodyHeat::None => "None".to_owned(),
                BodyHeat::Power(power) => watts(Some(power)),
                BodyHeat::Held(held) => format!("Held at {}", degrees(held)),
            };
            let own = cooling
                .emissivities
                .iter()
                .find(|own| own.body == body.body)
                .map_or("By its material".to_owned(), |own| number(own.emissivity));
            let conductivity = told
                .properties
                .thermal_conductivity
                .map_or("not given".to_owned(), |v| format!("{} W/(m·K)", number(v)));
            vec![
                escape(&told.name),
                escape(&told.material),
                escape(&conductivity),
                escape(&own),
                escape(&heat),
            ]
        })
        .collect();
    out.push_str("<h3>Bodies</h3>\n");
    table(
        out,
        &[
            "Body",
            "Material",
            "Thermal conductivity",
            "Emissivity",
            "Heat",
        ],
        &rows,
    );
    if !cooling.fans.is_empty() || !cooling.vents.is_empty() {
        out.push_str("<h3>Fans and vents</h3>\n");
        let fans = cooling.fans.iter().map(|fan| {
            let curve: Vec<String> = fan
                .curve
                .iter()
                .map(|[flow, pressure]| {
                    format!("{} Pa at {}", number(*pressure), units.air_flow(*flow))
                })
                .collect();
            let way = if fan.inward {
                "Blows into its face"
            } else {
                "Blows out of its face"
            };
            let told = match &fan.study {
                Some(study) => format!("the curve of {study}"),
                None => curve.join(", "),
            };
            row(&fan.name, format!("{way}: {told}"))
        });
        let vents = cooling
            .vents
            .iter()
            .map(|vent| row(&vent.name, format!("{} % open", number(100.0 * vent.open))));
        let rows: Vec<Vec<String>> = fans.chain(vents).collect();
        table(out, &["Fan or vent", "What it does"], &rows);
    }
}

/// The report's results of a cooling study: `results` is the
/// `simulation_results` answer.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let cooling = &results["cooling"];
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let of = |value: &Value| value.as_f64().unwrap_or(f64::NAN);
    let text = |value: &Value| value.as_str().unwrap_or("–").to_owned();
    let or_dash = |value: &Value, unit: &str| {
        value
            .as_f64()
            .map_or("–".to_owned(), |v| format!("{} {unit}", number(v)))
    };
    for warning in list(&results["warnings"]) {
        if let Some(warning) = warning.as_str() {
            let _ = writeln!(out, "<p class=\"warning\">{}</p>", escape(warning));
        }
    }
    match cooling["ended"].as_str() {
        Some(ended) if ended == Ended::Stopped.as_str() => out.push_str(
            "<p class=\"warning\">The analysis was stopped before the temperatures settled.</p>\n",
        ),
        Some(ended) if ended == Ended::Longest.as_str() => out.push_str(
            "<p class=\"note\">The temperatures had not settled when the analysis ended.</p>\n",
        ),
        _ => {}
    }
    let row = |name: &str, value: String| vec![escape(name), escape(&value)];
    let share = |value: &Value| {
        value
            .as_f64()
            .map_or("–".to_owned(), |v| format!("{} %", number(100.0 * v)))
    };
    let rows = vec![
        row("Highest temperature", degrees(of(&cooling["highest"]))),
        row(
            "Thermal resistance",
            or_dash(&cooling["thermal_resistance"], "K/W"),
        ),
        row("Heat to the air", watts(cooling["to_air"].as_f64())),
        row("Heat radiated", watts(cooling["radiated"].as_f64())),
        row("Heat given less heat made", share(&cooling["balance"])),
        row("Change between the last windows", share(&cooling["change"])),
        row("Rayleigh number", number(of(&cooling["rayleigh"]))),
        row(
            "Cells across the bodies",
            format!(
                "{} of {}",
                number(of(&cooling["cells_across"])),
                units.length.text(of(&cooling["cell_size"]))
            ),
        ),
        row("Solved on", text(&cooling["device"])),
    ];
    table(out, &["Result", "Value"], &rows);

    out.push_str("<h3>Bodies</h3>\n");
    let rows: Vec<Vec<String>> = list(&cooling["bodies"])
        .iter()
        .map(|body| {
            vec![
                escape(&text(&body["body"])),
                escape(&degrees(of(&body["highest"]))),
                escape(&degrees(of(&body["mean"]))),
                escape(&watts(body["power"].as_f64())),
                escape(&watts(body["to_air"].as_f64())),
                escape(&watts(body["radiated"].as_f64())),
                escape(&watts(body["to_bodies"].as_f64())),
                escape(&or_dash(&body["thermal_resistance"], "K/W")),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Body",
            "Highest",
            "Mean",
            "Heat made",
            "To the air",
            "Radiated",
            "To other bodies",
            "Thermal resistance",
        ],
        &rows,
    );

    let openings: Vec<Vec<String>> = ["fans", "vents"]
        .iter()
        .flat_map(|kind| list(&cooling[*kind]))
        .map(|opening| {
            vec![
                escape(&text(&opening["name"])),
                escape(&units.air_flow(of(&opening["flow"]))),
                escape(&or_dash(&opening["pressure"], "Pa")),
            ]
        })
        .collect();
    if !openings.is_empty() {
        out.push_str("<h3>Fans and vents</h3>\n");
        table(out, &["Fan or vent", "Air", "Pressure"], &openings);
    }

    out.push_str("<h3>Faces</h3>\n");
    let rows: Vec<Vec<String>> = list(&cooling["faces"])
        .iter()
        .enumerate()
        .map(|(index, face)| {
            vec![
                (index + 1).to_string(),
                escape(&text(&face["body"])),
                escape(&units.length.area(of(&face["area"]))),
                escape(&degrees(of(&face["mean"]))),
                escape(&watts(face["to_air"].as_f64())),
                escape(&watts(face["radiated"].as_f64())),
                escape(&or_dash(&face["coefficient"], "W/(m²·K)")),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Face",
            "Body",
            "Area",
            "Mean",
            "To the air",
            "Radiated",
            "Heat transfer coefficient",
        ],
        &rows,
    );
    out.push_str("<h3>Limits</h3>\n<ul>\n");
    for limit in LIMITS {
        let _ = writeln!(out, "<li>{}</li>", escape(limit));
    }
    out.push_str("</ul>\n");
}

/// The report's probes of a cooling study.
pub(super) fn probes_html(out: &mut String, probes: &[Value]) {
    if probes.is_empty() {
        return;
    }
    out.push_str("<h3>Probes</h3>\n");
    let rows: Vec<Vec<String>> = probes
        .iter()
        .enumerate()
        .map(|(index, probe)| {
            let name = probe["name"]
                .as_str()
                .map_or_else(|| (index + 1).to_string(), str::to_owned);
            let cell = |key: &str, unit: &str| {
                probe[key]
                    .as_f64()
                    .map_or("–".to_owned(), |v| format!("{} {unit}", number(v)))
            };
            vec![
                escape(&name),
                cell("temperature", "°C"),
                cell("air_speed", "m/s"),
            ]
        })
        .collect();
    table(out, &["Probe", "Temperature", "Air speed"], &rows);
}
