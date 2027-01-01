// SPDX-License-Identifier: MIT
//! Airflow studies in the API (mitcad#6076): what a solve will take
//! (`simulation_airflow_estimate`), the drag, the lift and what they are
//! worth (the `airflow` part of `simulation_results`), the pressure and the
//! speed as `simulation_field` draws them, the streamlines
//! (`simulation_flow_lines`), the vortices (`simulation_vortices`), the VTK
//! files, and the report's part.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation::{FieldQuery, ResultsQuery, SectionInput, extremes, field_probes};
use super::simulation_report::{escape, number, table};
use mitcad_flow::results::{LIMITS, SWINGS};
use mitcad_flow::{Ended, Results, When};
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::airflow::{NamedFluid, StudyAirflow, StudyFluid};
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::{AirflowReport, AirflowResults, AirflowSolveJob, Document, PreparedAirflow};

/// The most points of the drag's history an answer has.
const HISTORY: usize = 400;
/// The streamlines drawn unless the caller says how many, and the most.
const LINES: usize = 60;
const MOST_LINES: usize = 2000;

/// Which flow a picture shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FlowMoment {
    /// The mean over the windows.
    #[default]
    Mean,
    /// The solve's last moment.
    Last,
}

impl FlowMoment {
    pub(super) fn when(self) -> When {
        match self {
            Self::Mean => When::Mean,
            Self::Last => When::Last,
        }
    }
}

/// The `simulation_airflow_estimate` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EstimateQuery {
    study: String,
    /// Whether the solver may use the GPU (the user's preference; true when
    /// left out).
    #[serde(default)]
    gpu: Option<bool>,
    /// A wind in place of the study's, in its file form: what a panel tells
    /// before the study takes it.
    #[serde(default)]
    airflow: Option<StudyAirflow>,
}

/// The `simulation_flow_lines` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LinesQuery {
    pub(super) study: String,
    /// How many (1 to 2000).
    #[serde(default)]
    count: Option<usize>,
    /// A point (mm) the lines pass around, up and down the wind; spread
    /// ahead of the bodies when left out.
    #[serde(default)]
    pub(super) from: Option<[f64; 3]>,
    #[serde(default)]
    pub(super) moment: FlowMoment,
}

/// The `simulation_vortices` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct VorticesQuery {
    study: String,
    /// How strongly the air turns at the surfaces drawn (above 0): the Q
    /// criterion over the wind's speed squared by the bodies' size
    /// squared.
    #[serde(default)]
    strength: Option<f64>,
    /// The solve's last moment unless `mean`.
    #[serde(default)]
    moment: Option<FlowMoment>,
}

/// The `simulation_airflow_estimate` query: the cells a solve will take
/// (`cells`, `cell_size` in mm, `cells_across`), its `memory` (bytes), the
/// flow's `reynolds` and `mach` numbers, the `frontal_area` (mm²) and
/// `reference_length` (mm), whether the drag will be `checked`
/// against published values, else the `warning` in words, the
/// `device` it will run on, and the longest solve's `seconds` from the last
/// one on the same device in this session (null before one).
pub(super) fn estimate_json<K: Kernel>(
    doc: &Document<K>,
    query: &EstimateQuery,
) -> Result<Value, ApiError> {
    let (numbers, estimate) = doc.airflow_estimate_with(
        &query.study,
        query.airflow.as_ref(),
        query.gpu.unwrap_or(true),
    )?;
    let study = doc.simulation_study(&query.study)?;
    let bodies = body_names(doc, study);
    Ok(json!({
        "study": query.study,
        "cells": estimate.cells,
        "cell_size": numbers.cell_size,
        "cells_across": numbers.cells_across,
        "memory": estimate.memory,
        "reynolds": numbers.reynolds,
        "mach": numbers.mach,
        "frontal_area": numbers.frontal_area,
        "reference_length": numbers.length,
        "checked": numbers.checked,
        "warning": numbers.warning(&bodies),
        "seconds": estimate.seconds,
        "device": estimate.device,
        "limits": LIMITS,
    }))
}

/// The names of a study's bodies, in the solver's order.
pub(super) fn body_names<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Vec<String> {
    study
        .bodies
        .iter()
        .map(|body| doc.simulation_body_label(study, body))
        .collect()
}

/// An airflow study's results in brief: the summary's shape
/// (`key`, `bodies`, `units`, `analysis`) with the `airflow` part.
pub(super) fn summary<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    found: &AirflowResults,
) -> Result<Value, ApiError> {
    let study = doc.simulation_study(study)?;
    let bodies = body_names(doc, study);
    Ok(brief(&found.key, &found.results, &bodies))
}

fn brief(key: &str, results: &Results, bodies: &[String]) -> Value {
    let mut warnings: Vec<String> = results.numbers.warning(bodies).into_iter().collect();
    if results.summary.swings {
        warnings.push(SWINGS.to_owned());
    }
    json!({
        "key": key,
        "bodies": bodies,
        "analysis": "airflow",
        "units": {"length": "mm", "force": "N", "moment": "N·mm", "speed": "m/s",
                  "pressure": "Pa", "frequency": "Hz"},
        "cases": [],
        "airflow": airflow_json(results, bodies),
        "warnings": warnings,
        "limits": LIMITS,
    })
}

/// The `airflow` part of the results.
fn airflow_json(results: &Results, bodies: &[String]) -> Value {
    let [drag, side, lift] = results.force();
    let [cd, cs, cl] = results.summary.force;
    let numbers = &results.numbers;
    let one = results.force_of_one();
    let second = results.numbers.length * 1e-3 / results.speed;
    let readings = &results.track.readings;
    let every = readings.len().div_ceil(HISTORY).max(1);
    let history: Vec<_> = readings.iter().skip(every - 1).step_by(every).collect();
    let part = |d: usize| -> Vec<f64> { history.iter().map(|r| r.force[d] * one).collect() };
    json!({
        "drag": drag,
        "lift": lift,
        "side": side,
        "largest_across": results.largest_across(),
        "force": results.force_in_design(),
        "moment": results.moment().map(|m| m * 1e3),
        "moment_at": results.frame.origin,
        "drag_coefficient": cd,
        "lift_coefficient": cl,
        "side_coefficient": cs,
        "frontal_area": numbers.frontal_area,
        "reference_length": numbers.length,
        "axes": results.frame.axes,
        "speed": results.speed,
        "density": results.fluid.density,
        "viscosity": results.fluid.viscosity,
        "reynolds": numbers.reynolds,
        "mach": numbers.mach,
        "cells": results.field.cells(),
        "cell_size": numbers.cell_size,
        "cells_across": numbers.cells_across,
        "checked": numbers.checked,
        "warning": numbers.warning(bodies),
        "spread": results.summary.spread,
        "settled": results.summary.settled,
        "ended": results.ended.as_str(),
        "travel": results.travel,
        "shedding_frequency": results.shedding_frequency(),
        "strouhal": results.summary.shedding,
        "swings": results.summary.swings,
        "device": results.device,
        "seconds": results.seconds,
        "limits": results.limits(bodies),
        "history": {
            "time": history.iter().map(|r| r.travel * second).collect::<Vec<f64>>(),
            "drag": part(0),
            "side": part(1),
            "lift": part(2),
        },
    })
}

/// The `simulation_results` query of an airflow study: `solved`,
/// `current`, the results in brief and, with `at`, the `probe` there: the
/// air's `velocity` (m/s), `air_speed`, `pressure` (Pa over the still
/// air's) and `pressure_coefficient`, or `outside` in a body and beyond the
/// air solved.
pub(super) fn results_json<K: Kernel>(
    doc: &Document<K>,
    query: &ResultsQuery,
) -> Result<Value, ApiError> {
    let study = query.study();
    no_load_case(study, query.load_case())?;
    if let Some(cache) = query.cache() {
        doc.current_airflow_results(study, Some(&ResultsFolder::new(cache)))?;
    }
    let Some(found) = doc.airflow_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mut answer = summary(doc, study, &found)?;
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(doc.simulation_key(study)? == found.key);
    if let Some(point) = query.at() {
        answer["probe"] = probe_json(&found.results, point);
    }
    Ok(answer)
}

/// The mean flow at a point.
pub(super) fn probe_json(results: &Results, point: [f64; 3]) -> Value {
    match results.at(point, When::Mean) {
        Some(at) => json!({
            "at": point,
            "velocity": at.velocity.map(|v| v * results.speed),
            "air_speed": at.speed() * results.speed,
            "pressure": at.pressure * results.dynamic_pressure(),
            "pressure_coefficient": at.pressure,
        }),
        None => json!({"at": point, "outside": true}),
    }
}

pub(super) fn no_load_case(study: &str, load_case: Option<&str>) -> Result<(), ApiError> {
    if load_case.is_some() {
        return Err(ApiError(format!(
            "{study}: an external flow has no load cases"
        )));
    }
    Ok(())
}

/// The quantities `simulation_field` shows of an airflow.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Quantity {
    Pressure,
    Coefficient,
    Speed,
}

impl Quantity {
    pub(super) fn named(name: &str) -> Result<Self, ApiError> {
        match name {
            "pressure" => Ok(Self::Pressure),
            "pressure_coefficient" => Ok(Self::Coefficient),
            "air_speed" => Ok(Self::Speed),
            _ => Err(ApiError(format!(
                "an external flow has no quantity “{name}” (pressure, pressure_coefficient or air_speed)"
            ))),
        }
    }

    pub(super) fn unit(self) -> &'static str {
        match self {
            Self::Pressure => "Pa",
            Self::Coefficient => "",
            Self::Speed => "m/s",
        }
    }

    pub(super) fn of(self, results: &Results, at: &mitcad_flow::At) -> f64 {
        match self {
            Self::Pressure => at.pressure * results.dynamic_pressure(),
            Self::Coefficient => at.pressure,
            Self::Speed => at.speed() * results.speed,
        }
    }
}

/// `simulation_field` of an airflow study: the bodies' surface valued by
/// the air beside it, and with a `section` the plane through the air after
/// it (`section.from_triangle`). `unresolved` counts the surface's points
/// beside which the cells hold no air (a gap narrower than they are),
/// valued as the surface around them.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    query: &FieldQuery,
) -> Result<Value, ApiError> {
    no_load_case(&query.study, query.load_case.as_deref())?;
    if !query.iso.is_empty() {
        return Err(ApiError(
            "an external flow has no iso-surfaces: simulation_vortices draws its vortices"
                .to_owned(),
        ));
    }
    let name = query.quantity.as_deref().unwrap_or("pressure");
    let quantity = Quantity::named(name)?;
    let Some(found) = doc.airflow_results(&query.study) else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let results = &found.results;
    let when = query.moment.unwrap_or_default().when();
    let (mut points, beside) = results.surface_flow(when);
    let mut triangles = results.surface.triangles.clone();
    let known: Vec<Option<f64>> = beside
        .iter()
        .map(|at| at.as_ref().map(|at| quantity.of(results, at)))
        .collect();
    let unresolved = known.iter().filter(|v| v.is_none()).count();
    let mut values = filled(known, &triangles);
    let mut section = Value::Null;
    if let Some(input) = &query.section {
        let (origin, normal) = plane_of(input, &points)?;
        let from = triangles.len();
        let mut cut = 0;
        if let Some(slice) = results.slice(when, origin, normal) {
            let first = points.len() as u32;
            cut = slice.triangles.len();
            values.extend(slice.at.iter().map(|at| quantity.of(results, at)));
            points.extend(slice.points);
            triangles.extend(slice.triangles.iter().map(|t| t.map(|i| i + first)));
        }
        section = json!({
            "origin": origin,
            "normal": normal,
            "cut_triangles": cut,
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
                "value": results.at(probe.at, when).map(|at| quantity.of(results, &at)),
                "drawn": probe.at,
            })
        })
        .collect();
    let (min_at, max_at) = extremes(&points, &values);
    Ok(json!({
        "study": query.study,
        "solved": true,
        "current": doc.simulation_key(&query.study)? == found.key,
        "ended": results.ended.as_str(),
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

/// Values with the unknown ones taken from the points around them, over and
/// over; 0 where a whole body has none.
pub(super) fn filled(mut values: Vec<Option<f64>>, triangles: &[[u32; 3]]) -> Vec<f64> {
    while values.iter().any(Option::is_none) {
        let mut sums = vec![(0.0, 0u32); values.len()];
        for t in triangles {
            for k in 0..3 {
                let (at, from) = (t[k] as usize, t[(k + 1) % 3] as usize);
                for (to, from) in [(at, from), (from, at)] {
                    if let (None, Some(value)) = (values[to], values[from]) {
                        sums[to].0 += value;
                        sums[to].1 += 1;
                    }
                }
            }
        }
        let mut any = false;
        for (value, (sum, count)) in values.iter_mut().zip(sums) {
            if count > 0 {
                *value = Some(sum / f64::from(count));
                any = true;
            }
        }
        if !any {
            break;
        }
    }
    values.into_iter().map(|v| v.unwrap_or(0.0)).collect()
}

/// A section's point and unit normal; its `share` runs across the bodies.
pub(super) fn plane_of(
    input: &SectionInput,
    points: &[[f64; 3]],
) -> Result<([f64; 3], [f64; 3]), ApiError> {
    let length = input.normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !(length.is_finite() && length > 1e-12) {
        return Err(ApiError(
            "the section needs a direction across it (its normal)".to_owned(),
        ));
    }
    let normal = input.normal.map(|v| v / length);
    let origin = match (input.origin, input.share) {
        (Some(_), Some(_)) => {
            return Err(ApiError(
                "the section takes either its origin or its share, not both".to_owned(),
            ));
        }
        (Some(origin), None) if origin.iter().all(|v| v.is_finite()) => origin,
        (Some(_), None) => return Err(ApiError("the section's origin must be finite".to_owned())),
        (None, share) => {
            let share = share.unwrap_or(0.5);
            if !(0.0..=1.0).contains(&share) {
                return Err(ApiError(
                    "the section's share must be from 0 to 1".to_owned(),
                ));
            }
            let mut low = [f64::INFINITY; 3];
            let mut high = [f64::NEG_INFINITY; 3];
            let mut along = (f64::INFINITY, f64::NEG_INFINITY);
            for p in points {
                let d = p[0] * normal[0] + p[1] * normal[1] + p[2] * normal[2];
                along = (along.0.min(d), along.1.max(d));
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
            if points.is_empty() {
                return Err(ApiError("the results have no surface".to_owned()));
            }
            // Through the bodies' middle, moved along the normal.
            let middle = [0, 1, 2].map(|k| 0.5 * (low[k] + high[k]));
            let at = along.0 + share * (along.1 - along.0);
            let off = at - (0..3).map(|k| middle[k] * normal[k]).sum::<f64>();
            [0, 1, 2].map(|k| middle[k] + off * normal[k])
        }
    };
    Ok((origin, normal))
}

/// The `simulation_flow_lines` query: `lines`, each with its `points`
/// (three numbers each, mm), the air's `speeds` there (m/s) and the
/// `times` (s) it passes them, from its first point; `min` and `max` over
/// every speed.
pub(super) fn lines_json<K: Kernel>(
    doc: &Document<K>,
    query: &LinesQuery,
) -> Result<Value, ApiError> {
    let count = query.count.unwrap_or(LINES);
    if !(1..=MOST_LINES).contains(&count) {
        return Err(ApiError(format!(
            "the streamlines' count must be from 1 to {MOST_LINES}"
        )));
    }
    if query.from.is_some_and(|p| !p.iter().all(|v| v.is_finite())) {
        return Err(ApiError(
            "the point the streamlines pass must be finite".to_owned(),
        ));
    }
    if doc.simulation_study(&query.study)?.kind == StudyKind::Cooling {
        return super::simulation_cooling::lines_json(doc, query, count);
    }
    let Some((found, current)) = flow_of(doc, &query.study)? else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let results = &found.results;
    let mut range = (f64::INFINITY, f64::NEG_INFINITY);
    let lines: Vec<Value> = results
        .lines(query.moment.when(), count, query.from)
        .into_iter()
        .map(|line| {
            let speeds: Vec<f64> = line.speeds.iter().map(|s| s * results.speed).collect();
            for speed in &speeds {
                range = (range.0.min(*speed), range.1.max(*speed));
            }
            json!({
                "points": line.points.as_flattened(),
                "speeds": speeds,
                "times": line.times,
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

/// The `simulation_vortices` query: the surfaces around the vortices of
/// this `strength` or stronger, `points`, `triangles`, and the air's speed
/// at each point as `values` (m/s).
pub(super) fn vortices_json<K: Kernel>(
    doc: &Document<K>,
    query: &VorticesQuery,
) -> Result<Value, ApiError> {
    let strength = query.strength.unwrap_or(mitcad_flow::vortices::STRENGTH);
    if !(strength.is_finite() && strength > 0.0) {
        return Err(ApiError(
            "the vortices' strength must be above 0".to_owned(),
        ));
    }
    let Some((found, current)) = flow_of(doc, &query.study)? else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let results = &found.results;
    let moment = query.moment.unwrap_or(FlowMoment::Last);
    let (surface, speeds) = results.vortices(moment.when(), strength);
    let values: Vec<f64> = speeds.iter().map(|s| s * results.speed).collect();
    let has = !values.is_empty();
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Ok(json!({
        "study": query.study,
        "solved": true,
        "current": current,
        "strength": strength,
        "unit": "m/s",
        "min": has.then_some(low),
        "max": has.then_some(high),
        "points": surface.points.as_flattened(),
        "triangles": surface.triangles.as_flattened(),
        "values": values,
    }))
}

/// A study's airflow and whether it is current; none without results.
pub(super) fn flow_of<K: Kernel>(
    doc: &Document<K>,
    study: &str,
) -> Result<Option<(AirflowResults, bool)>, ApiError> {
    let kind = doc.simulation_study(study)?.kind;
    if kind != StudyKind::Airflow {
        return Err(ApiError(format!("{study} is not an external flow study")));
    }
    let key = doc.simulation_key(study)?;
    Ok(doc.airflow_results(study).map(|found| {
        let current = found.key == key;
        (found, current)
    }))
}

/// An airflow study's solve prepared on the document's thread.
pub(super) struct PreparedFlow {
    solve: PreparedAirflow,
    bodies: Vec<String>,
}

impl PreparedFlow {
    pub(super) fn of<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        folder: Option<&ResultsFolder>,
        load_case: Option<&str>,
        gpu: bool,
    ) -> Result<Self, ApiError> {
        no_load_case(name, load_case)?;
        let study = doc.simulation_study(name)?;
        let bodies = body_names(doc, study);
        let mut solve = doc.prepare_airflow_solve(name, folder)?;
        if let PreparedAirflow::Job(job) = &mut solve {
            job.set_gpu(gpu);
        }
        Ok(Self { solve, bodies })
    }

    /// Shows the flow in the session's results while it develops.
    pub(super) fn show_live(&mut self) {
        if let PreparedAirflow::Job(job) = &mut self.solve {
            job.set_live(true);
        }
    }

    fn job(&self) -> Option<&AirflowSolveJob> {
        match &self.solve {
            PreparedAirflow::Job(job) => Some(job),
            PreparedAirflow::Current(_) => None,
        }
    }

    pub(super) fn cancel(&self) {
        if let Some(job) = self.job() {
            job.cancel();
        }
    }

    /// `{"stage": "solve", "fraction", "airflow": {"travel",
    /// "seconds_left", "drag"}}`; no stage before the first step.
    pub(super) fn progress(&self) -> Value {
        let Some(job) = self.job() else {
            return json!({"stage": Value::Null, "fraction": 1.0});
        };
        match job.progress() {
            None => json!({"stage": Value::Null, "fraction": 0.0}),
            Some(p) => json!({
                "stage": "solve",
                "fraction": p.fraction,
                "airflow": {
                    "travel": p.travel,
                    "seconds_left": p.seconds_left,
                    "drag": p.drag,
                },
            }),
        }
    }

    /// Solves, or takes the current results, and answers as
    /// `solve_simulation_study` does, with the results; `vtk` names the
    /// `.vtm` file, its boxes beside it.
    pub(super) fn run(&self, vtk: Option<&str>) -> Result<(Value, Arc<Results>), ApiError> {
        let report = match &self.solve {
            PreparedAirflow::Current(report) => report.clone(),
            PreparedAirflow::Job(job) => job.run().map_err(ApiError)?,
        };
        let AirflowReport {
            results,
            key,
            from_cache,
            file,
        } = &report;
        let mut answer = brief(key, results, &self.bodies);
        answer["from_cache"] = json!(from_cache);
        if let Some(file) = file {
            answer["file"] = json!(file.to_string_lossy());
        }
        if let Some(path) = vtk {
            let written = write_vtk(Path::new(path), |stem| {
                mitcad_flow::vtk::files(results, When::Mean, stem)
            })?;
            answer["vtk"] = json!(path);
            answer["vtk_files"] = json!(written);
        }
        Ok((answer, Arc::clone(results)))
    }
}

/// Writes the files of a `.vtm` file's stem beside it.
pub(super) fn write_vtk(
    path: &Path,
    files: impl FnOnce(&str) -> Vec<(String, Vec<u8>)>,
) -> Result<Vec<String>, ApiError> {
    let failed = |path: &Path, e: std::io::Error| ApiError(format!("{}: {e}", path.display()));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| ApiError(format!("{} names no file", path.display())))?;
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut written = Vec::new();
    for (index, (name, bytes)) in files(&stem).into_iter().enumerate() {
        // The first is the file asked for, under its own name.
        let to: PathBuf = if index == 0 {
            path.to_owned()
        } else {
            folder.join(name)
        };
        std::fs::write(&to, bytes).map_err(|e| failed(&to, e))?;
        written.push(to.to_string_lossy().into_owned());
    }
    Ok(written)
}

/// An airflow study's brief in `simulation_studies`, for the Browser: the
/// drag with whether it is checked, and whether the design changed since.
pub(super) fn browser_json(found: &AirflowResults, key: &str) -> Value {
    json!({
        "drag": found.results.force()[0],
        "checked": found.results.numbers.checked,
        "ended": found.results.ended.as_str(),
        "current": found.key == key,
    })
}

/// The report's set-up of an airflow study.
pub(super) fn setup_html(out: &mut String, wind: &StudyAirflow, bodies: &[String]) {
    let vector = |v: &[f64; 3]| {
        let parts: Vec<String> = v.iter().map(|v| number(*v)).collect();
        format!("({})", parts.join(", "))
    };
    let fluid = match wind.fluid {
        StudyFluid::Named(NamedFluid::Air) => format!(
            "Air at {} °C, {} m above the sea",
            number(wind.temperature),
            number(wind.height)
        ),
        StudyFluid::Named(NamedFluid::Water) => {
            format!("Water at {} °C", number(wind.temperature))
        }
        StudyFluid::Own(own) => format!(
            "Density {} kg/m³, viscosity {} Pa·s",
            number(own.density),
            number(own.viscosity)
        ),
    };
    let row = |name: &str, value: String| vec![escape(name), escape(&value)];
    let mut rows = vec![
        row("Bodies", bodies.join(", ")),
        row("Incoming flow", format!("{} m/s", number(wind.speed))),
        row("Direction", vector(&wind.direction)),
        row("Fluid", fluid),
        row(
            "Ground",
            wind.ground.map_or("None".to_owned(), |gap| {
                format!("{} mm under the bodies, moving with the flow", number(gap))
            }),
        ),
    ];
    if let Some(size) = wind.cell_size {
        rows.push(row("Cell size", format!("{} mm", number(size))));
    }
    table(out, &["Setting", "Value"], &rows);
}

/// The report's results of an airflow study: `results` is the
/// `simulation_results` answer.
pub(super) fn results_html(out: &mut String, results: &Value) {
    let flow = &results["airflow"];
    let value = |key: &str| flow[key].as_f64().unwrap_or(f64::NAN);
    let row = |name: &str, value: String| vec![escape(name), escape(&value)];
    if let Some(warning) = flow["warning"].as_str() {
        let _ = writeln!(out, "<p class=\"warning\">{}</p>", escape(warning));
    }
    match flow["ended"].as_str() {
        Some(ended) if ended == Ended::Stopped.as_str() => out.push_str(
            "<p class=\"warning\">The analysis was stopped before the force settled.</p>\n",
        ),
        Some(ended) if ended == Ended::Longest.as_str() => out
            .push_str("<p class=\"note\">The force had not settled when the analysis ended.</p>\n"),
        _ => {}
    }
    if flow["swings"].as_bool() == Some(true) {
        let _ = writeln!(out, "<p class=\"warning\">{}</p>", escape(SWINGS));
    }
    let share = |key: &str| {
        flow[key]
            .as_f64()
            .map_or("–".to_owned(), |v| format!("{} %", number(100.0 * v)))
    };
    let mut rows = vec![
        row("Mean drag", format!("{} N", number(value("drag")))),
        row("Mean lift", format!("{} N", number(value("lift")))),
        row("Mean side force", format!("{} N", number(value("side")))),
        row(
            "Largest force across the flow",
            format!("{} N", number(value("largest_across"))),
        ),
        row("Drag coefficient", number(value("drag_coefficient"))),
        row(
            "Frontal area",
            format!("{} mm²", number(value("frontal_area"))),
        ),
        row("Reynolds number", number(value("reynolds"))),
        row("Change between the last windows", share("spread")),
        row(
            "Cells across the bodies",
            format!(
                "{} of {} mm",
                number(value("cells_across")),
                number(value("cell_size"))
            ),
        ),
        row(
            "Solved on",
            flow["device"].as_str().unwrap_or("–").to_owned(),
        ),
    ];
    if flow["shedding_frequency"].is_number() {
        rows.push(row(
            "Vortex shedding",
            format!("{} Hz", number(value("shedding_frequency"))),
        ));
    }
    table(out, &["Result", "Value"], &rows);
    out.push_str("<h3>Limits</h3>\n<ul>\n");
    for limit in LIMITS {
        let _ = writeln!(out, "<li>{}</li>", escape(limit));
    }
    out.push_str("</ul>\n");
}

/// The report's probes of an airflow study: the `probe` objects of
/// `simulation_results` with `at`.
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
                cell("air_speed", "m/s"),
                cell("pressure", "Pa"),
            ]
        })
        .collect();
    table(out, &["Probe", "Flow speed", "Pressure"], &rows);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_values_come_from_their_neighbours() {
        let triangles = [[0, 1, 2], [2, 1, 3], [4, 5, 6]];
        let known = vec![Some(1.0), Some(3.0), None, None, None, None, None];
        let values = filled(known, &triangles);
        // The third from the first two, the fourth from the second and,
        // once it is known, the third.
        assert_eq!(
            values,
            vec![1.0, 3.0, 2.333_333_333_333_333_5, 3.0, 0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn a_section_runs_across_the_bodies_by_its_share() {
        let points = [[0.0, 0.0, 0.0], [10.0, 20.0, 40.0]];
        let input = |text: &str| serde_json::from_str::<SectionInput>(text).expect("a section");
        let (origin, normal) =
            plane_of(&input(r#"{"normal": [0, 0, 2], "share": 0.25}"#), &points).expect("a plane");
        assert_eq!(normal, [0.0, 0.0, 1.0]);
        assert_eq!(origin, [5.0, 10.0, 10.0]);
        assert!(plane_of(&input(r#"{"normal": [0, 0, 0]}"#), &points).is_err());
        assert!(plane_of(&input(r#"{"normal": [1, 0, 0], "share": 2}"#), &points).is_err());
    }
}
