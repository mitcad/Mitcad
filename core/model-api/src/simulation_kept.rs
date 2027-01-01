// SPDX-License-Identifier: MIT
//! Changing the design from a flow or a static study and comparing its
//! results in the API (mitcad#6123, mitcad#8144), one implementation for all of
//! them: the parameters a study lists and their
//! change, results kept under names, the `simulation_comparison` query,
//! Use These Values, and a parameter's range (`solve_simulation_range`,
//! `simulation_range`, `simulation_range_estimate`). See
//! `reference/simulation.md`, "Simulation: parameters and kept
//! results".
//!
//! The comparison and a range answer in the same shape: `rows`, and beside
//! them each parameter, setting, number and curve once with a value per
//! row, so that a table takes them line by line and a chart curve by curve.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::simulation::CheckQuery;
use super::simulation_experimental::marked;
use mitcad_model::expr::{DEFAULT_DECIMALS, format_value};
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::aircraft_load::FlightValue;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::kept::{
    KeptCurve, KeptNumber, KeptParameter, KeptSetting, SettingValue, Snapshot,
};
use mitcad_model::{
    Document, KeptValues, PresentResult, RangeEnd, RangeParameter, SimulationRangeJob, StudyRange,
};

/// A parameter's value: a number in millimeters, radians or without a
/// unit, or a text with units (`120 mm`).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum ValueText {
    Number(f64),
    Text(String),
}

impl ValueText {
    /// The number for a parameter. An unknown parameter is refused in the
    /// words the change of one is.
    fn number<K: Kernel>(&self, doc: &Document<K>, parameter: &str) -> Result<f64, ApiError> {
        match self {
            Self::Number(number) => Ok(*number),
            Self::Text(text) => {
                let parameters = doc.parameters();
                let unit = parameters
                    .find(parameter)
                    .and_then(|id| parameters.get(id))
                    .ok_or_else(|| ApiError(format!("there is no parameter {parameter}")))?
                    .unit();
                parameters
                    .table()
                    .evaluate(text, unit)
                    .map(|quantity| quantity.value)
                    .map_err(|e| ApiError(format!("{parameter}: {e}")))
            }
        }
    }
}

impl ValueText {
    /// The number for a value of an Aircraft Load's flight: degrees or m/s,
    /// with or without the unit.
    fn flight(&self, name: &str, value: FlightValue) -> Result<f64, ApiError> {
        let text = match self {
            Self::Number(number) => return Ok(*number),
            Self::Text(text) => text.trim(),
        };
        let units: &[&str] = match value {
            FlightValue::Angle => &["°", "deg"],
            FlightValue::Speed => &["m/s"],
        };
        let number = units.iter().find_map(|unit| text.strip_suffix(unit));
        number.unwrap_or(text).trim().parse().map_err(|_| {
            ApiError(format!(
                "{name}: “{text}” is not a number in {}",
                match value {
                    FlightValue::Angle => "degrees",
                    FlightValue::Speed => "m/s",
                }
            ))
        })
    }
}

/// A parameter of a range, or a value of an Aircraft Load's flight,
/// `<load>.angle` or `<load>.speed` (mitcad#8144).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RangeInput {
    parameter: String,
    first: ValueText,
    last: ValueText,
    steps: usize,
}

fn range_parameters<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    inputs: &[RangeInput],
) -> Result<Vec<RangeParameter>, ApiError> {
    let study = doc.simulation_study(study)?;
    inputs
        .iter()
        .map(|input| {
            let name = &input.parameter;
            let number = |value: &ValueText| match study.flight_value(name) {
                Some((_, flight)) => value.flight(name, flight),
                None => value.number(doc, name),
            };
            Ok(RangeParameter {
                name: name.clone(),
                first: number(&input.first)?,
                last: number(&input.last)?,
                steps: input.steps,
            })
        })
        .collect()
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum SimulationKeptCommand {
        // The design's parameters a flow study lists, in place of those it
        // has.
        "set_simulation_parameters" => SetSimulationParameters {
            name: String,
            parameters: Vec<String>,
        },
        // The ordinary edit of parameters the study lists, by name.
        "change_simulation_parameters" => ChangeSimulationParameters {
            name: String,
            values: std::collections::BTreeMap<String, ValueText>,
        },
        // Keep Result.
        "keep_simulation_result" => KeepSimulationResult {
            name: String,
            /// The next free `Result 1` when left out.
            #[serde(default)]
            result: Option<String>,
        },
        "rename_simulation_result" => RenameSimulationResult {
            name: String,
            result: String,
            new_name: String,
        },
        "delete_simulation_result" => DeleteSimulationResult {
            name: String,
            result: String,
        },
        // Use These Values: of a kept result or of a step of the range.
        "use_simulation_values" => UseSimulationValues {
            name: String,
            #[serde(default)]
            result: Option<String>,
            #[serde(default)]
            step: Option<usize>,
        },
        // One or two parameters' range, solved on a copy of the design.
        "solve_simulation_range" => SolveSimulationRange {
            name: String,
            parameters: Vec<RangeInput>,
            #[serde(default)]
            cache: Option<String>,
            #[serde(default)]
            gpu: Option<bool>,
        },
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SimulationKeptCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        SimulationKeptCommand::SetSimulationParameters { name, parameters } => {
            doc.set_simulation_parameters(&name, &parameters)?;
            json!({"parameters": doc.simulation_study(&name)?.parameters})
        }
        SimulationKeptCommand::ChangeSimulationParameters { name, values } => {
            let values: Vec<(String, f64)> = values
                .iter()
                .map(|(parameter, value)| Ok((parameter.clone(), value.number(doc, parameter)?)))
                .collect::<Result<_, ApiError>>()?;
            json!({"changed": doc.change_simulation_parameters(&name, &values)?})
        }
        SimulationKeptCommand::KeepSimulationResult { name, result } => {
            json!({"result": doc.keep_simulation_result(&name, result.as_deref())?})
        }
        SimulationKeptCommand::RenameSimulationResult {
            name,
            result,
            new_name,
        } => {
            doc.rename_simulation_result(&name, &result, &new_name)?;
            json!({"result": new_name.trim()})
        }
        SimulationKeptCommand::DeleteSimulationResult { name, result } => {
            doc.delete_simulation_result(&name, &result)?;
            json!({})
        }
        SimulationKeptCommand::UseSimulationValues { name, result, step } => {
            let from = match (&result, step) {
                (Some(result), None) => KeptValues::Result(result),
                (None, Some(step)) => KeptValues::Step(step),
                _ => {
                    return Err(ApiError(
                        "give either the kept result or the step of the range whose values are used"
                            .to_owned(),
                    ));
                }
            };
            json!({"changed": doc.use_simulation_values(&name, from)?})
        }
        SimulationKeptCommand::SolveSimulationRange {
            name,
            parameters,
            cache,
            gpu,
        } => prepare(doc, &name, &parameters, cache, gpu)?.run()?,
    })
}

/// A range prepared on the document's thread with a copy of the design:
/// `run` solves on any thread and answers what `solve_simulation_range`
/// does, `progress` and `cancel` work while it runs.
pub struct PreparedRange<K: Kernel> {
    job: SimulationRangeJob<K>,
}

fn prepare<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    parameters: &[RangeInput],
    cache: Option<String>,
    gpu: Option<bool>,
) -> Result<PreparedRange<K>, ApiError> {
    let parameters = range_parameters(doc, study, parameters)?;
    let folder = cache.map(ResultsFolder::new);
    Ok(PreparedRange {
        job: doc.prepare_simulation_range(study, parameters, folder, gpu.unwrap_or(true))?,
    })
}

/// Prepares `{"cmd": "solve_simulation_range", ...}`.
pub fn prepare_simulation_range<K: Kernel>(
    doc: &Document<K>,
    request: &str,
) -> Result<PreparedRange<K>, ApiError> {
    let request = super::read_json(request)?;
    super::unfinished::refuse_command(doc, &request)?;
    let command: SimulationKeptCommand = super::parse(request, "command")?;
    match command {
        SimulationKeptCommand::SolveSimulationRange {
            name,
            parameters,
            cache,
            gpu,
        } => prepare(doc, &name, &parameters, cache, gpu),
        _ => Err(ApiError(
            "only solve_simulation_range is prepared".to_owned(),
        )),
    }
}

impl<K: Kernel> PreparedRange<K> {
    /// The study's name.
    pub fn study(&self) -> &str {
        self.job.study()
    }

    /// Solves the steps in turn; a cancelled range answers with the
    /// finished ones.
    pub fn run(&self) -> Result<Value, ApiError> {
        let range = self.job.run().map_err(ApiError)?;
        Ok(range_value(self.study(), &range))
    }

    pub fn cancel(&self) {
        self.job.cancel();
    }

    /// `{"done": 2, "steps": 5, "fraction": 0.46, "seconds_left": 12.5}`;
    /// `seconds_left` is null before the first step is finished.
    pub fn progress(&self) -> Value {
        let progress = self.job.progress();
        json!({
            "done": progress.done,
            "steps": progress.steps,
            "fraction": progress.fraction,
            "seconds_left": progress.seconds_left,
        })
    }
}

/// A parameter, setting or number with its cell in each row.
struct Column<'a, T> {
    name: &'a str,
    unit: &'a str,
    cells: Vec<Option<&'a T>>,
}

/// What the rows have of one kind, each once by its name and unit in the
/// order it is first met.
fn columns<'a, T>(
    rows: &[Option<&'a Snapshot>],
    of: impl Fn(&'a Snapshot) -> &'a [T],
    named: impl Fn(&'a T) -> (&'a str, &'a str),
) -> Vec<Column<'a, T>> {
    let mut found: Vec<Column<'a, T>> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let Some(snapshot) = *row else { continue };
        for item in of(snapshot) {
            let (name, unit) = named(item);
            let known = found.iter().position(|c| c.name == name && c.unit == unit);
            let at = known.unwrap_or(found.len());
            if known.is_none() {
                found.push(Column {
                    name,
                    unit,
                    cells: rows.iter().map(|_| None).collect(),
                });
            }
            found[at].cells[i] = Some(item);
        }
    }
    found
}

/// Whether the rows that have a result differ in a value; one without the
/// value differs from one with it.
fn differs<T: PartialEq>(rows: &[Option<&Snapshot>], values: &[Option<T>]) -> bool {
    let mut present = rows
        .iter()
        .zip(values)
        .filter(|(row, _)| row.is_some())
        .map(|(_, value)| value);
    let first = present.next();
    present.any(|value| Some(value) != first)
}

/// The rows' parameters, settings, numbers and curves, each with a value
/// per row (null in a row without it), in `answer`.
fn put_columns(answer: &mut Value, rows: &[Option<&Snapshot>]) {
    let parameters: Vec<Value> =
        columns::<KeptParameter>(rows, |s| s.parameters.as_slice(), |p| (p.name.as_str(), ""))
            .into_iter()
            .map(|column| {
                let cells = &column.cells;
                let values: Vec<Option<f64>> = cells.iter().map(|c| c.map(|p| p.value)).collect();
                let texts: Vec<Option<&str>> =
                    cells.iter().map(|c| c.map(|p| p.text.as_str())).collect();
                json!({
                    "name": column.name,
                    "values": values,
                    "texts": texts,
                    "differs": differs(rows, &values),
                })
            })
            .collect();
    let mut settings_differ = false;
    let settings: Vec<Value> = columns::<KeptSetting>(
        rows,
        |s| s.settings.as_slice(),
        |s| (s.name.as_str(), s.unit.as_str()),
    )
    .into_iter()
    .map(|column| {
        let values: Vec<Option<&SettingValue>> =
            column.cells.iter().map(|c| c.map(|s| &s.value)).collect();
        let marked = differs(rows, &values);
        settings_differ |= marked;
        json!({"name": column.name, "unit": column.unit, "values": values, "differs": marked})
    })
    .collect();
    let numbers: Vec<Value> = columns::<KeptNumber>(
        rows,
        |s| s.numbers.as_slice(),
        |n| (n.name.as_str(), n.unit.as_str()),
    )
    .into_iter()
    .map(|column| {
        let values: Vec<Option<f64>> = column.cells.iter().map(|c| c.map(|n| n.value)).collect();
        json!({"name": column.name, "unit": column.unit, "values": values})
    })
    .collect();
    answer["parameters"] = json!(parameters);
    answer["settings"] = json!(settings);
    answer["settings_differ"] = json!(settings_differ);
    answer["numbers"] = json!(numbers);
    answer["curves"] = curves(rows);
}

/// Whether two curves are lines of one chart.
fn same_chart(a: &KeptCurve, b: &KeptCurve) -> bool {
    a.name == b.name && a.unit == b.unit && a.over == b.over && a.over_unit == b.over_unit
}

/// The rows' curves by name and what they are over: a chart's lines.
fn curves(rows: &[Option<&Snapshot>]) -> Value {
    let mut charts: Vec<&KeptCurve> = Vec::new();
    for curve in rows.iter().flatten().flat_map(|row| row.curves.iter()) {
        if !charts.iter().any(|chart| same_chart(chart, curve)) {
            charts.push(curve);
        }
    }
    let list: Vec<Value> = charts
        .into_iter()
        .map(|chart| {
            let lines: Vec<Value> = rows
                .iter()
                .map(|row| {
                    row.and_then(|row| row.curves.iter().find(|curve| same_chart(chart, curve)))
                        .map_or(Value::Null, |curve| json!({"x": curve.x, "y": curve.y}))
                })
                .collect();
            json!({
                "name": chart.name,
                "unit": chart.unit,
                "over": chart.over,
                "over_unit": chart.over_unit,
                "lines": lines,
            })
        })
        .collect();
    json!(list)
}

/// The `simulation_comparison` query: the kept results of a study in
/// the order they were kept and, while it is current, the present one.
pub(super) fn comparison_json<K: Kernel>(
    doc: &Document<K>,
    query: &CheckQuery,
) -> Result<Value, ApiError> {
    let study = &query.study;
    let present = doc.present_simulation_result(study)?;
    let own = doc.simulation_study(study)?;
    let mut rows: Vec<Value> = Vec::new();
    let mut snapshots: Vec<Option<&Snapshot>> = Vec::new();
    for kept in &own.kept_results {
        rows.push(json!({
            "name": kept.name,
            "kept": true,
            "warnings": kept.result.warnings,
        }));
        snapshots.push(Some(&kept.result));
    }
    let state = match &present {
        PresentResult::None => "none",
        PresentResult::Running => "running",
        PresentResult::OutOfDate => "out_of_date",
        PresentResult::Current(snapshot) => {
            rows.push(json!({
                "name": Value::Null,
                "kept": false,
                "warnings": snapshot.warnings,
            }));
            snapshots.push(Some(&**snapshot));
            "current"
        }
    };
    let mut answer = json!({"study": study, "kind": own.kind, "present": state, "rows": rows});
    put_columns(&mut answer, &snapshots);
    Ok(answer)
}

/// The `simulation_range_estimate` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RangeEstimateQuery {
    study: String,
    parameters: Vec<RangeInput>,
    /// Whether an airflow may use the GPU (true when left out).
    #[serde(default)]
    gpu: Option<bool>,
}

/// The `simulation_range_estimate` query: `steps`, and `seconds` for all of
/// them, null before the study has been solved in this session.
pub(super) fn estimate_json<K: Kernel>(
    doc: &Document<K>,
    query: &RangeEstimateQuery,
) -> Result<Value, ApiError> {
    let parameters = range_parameters(doc, &query.study, &query.parameters)?;
    let estimate =
        doc.simulation_range_estimate(&query.study, &parameters, query.gpu.unwrap_or(true))?;
    let note = estimate
        .seconds
        .is_none()
        .then_some("How long it takes is known once the study has been solved in this session.");
    Ok(json!({
        "study": query.study,
        "steps": estimate.steps,
        "seconds": estimate.seconds,
        "note": note,
    }))
}

/// Which end of a number is the best.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Goal {
    #[default]
    Highest,
    Lowest,
}

/// The `simulation_range` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RangeQuery {
    study: String,
    /// The number the best step is chosen by.
    #[serde(default)]
    best_by: Option<String>,
    #[serde(default)]
    goal: Goal,
}

/// A range's steps in the shape of the comparison.
fn range_value(study: &str, range: &StudyRange) -> Value {
    let rows: Vec<Value> = range
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut values = Map::new();
            let mut texts = Map::new();
            for parameter in &row.parameters {
                values.insert(parameter.name.clone(), json!(parameter.value));
                texts.insert(parameter.name.clone(), json!(parameter.text));
            }
            json!({
                "step": i + 1,
                "values": values,
                "texts": texts,
                "failure": row.outcome.as_ref().err(),
                "warnings": row.outcome.as_ref().map(|s| s.warnings.as_slice()).unwrap_or_default(),
                "seconds": row.seconds,
            })
        })
        .collect();
    let ranges: Vec<Value> = range
        .parameters
        .iter()
        .map(|p| json!({"parameter": p.name, "first": p.first, "last": p.last, "steps": p.steps}))
        .collect();
    let mut answer = json!({
        "study": study,
        "solved": true,
        "ended": range.end.as_str(),
        "steps": range.steps,
        "range": ranges,
        "rows": rows,
    });
    let snapshots: Vec<Option<&Snapshot>> =
        range.rows.iter().map(|r| r.outcome.as_ref().ok()).collect();
    put_columns(&mut answer, &snapshots);
    marked(answer)
}

/// The `simulation_range` query: the study's last range in this session,
/// `current` while the design is the one it started from or one of its
/// steps', and with `best_by` the `best` step.
pub(super) fn range_json<K: Kernel>(
    doc: &Document<K>,
    query: &RangeQuery,
) -> Result<Value, ApiError> {
    let study = &query.study;
    // Refuses a study of another kind in words.
    doc.present_simulation_result(study)?;
    let Some(range) = doc.simulation_range(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mut answer = range_value(study, &range);
    answer["current"] = json!(range.is_of(&doc.simulation_key(study)?));
    if let Some(number) = &query.best_by {
        let best = range.best(number, query.goal == Goal::Highest);
        let solved = range.rows.iter().any(|row| row.outcome.is_ok());
        answer["best"] = match best {
            Some((step, value)) => json!({"step": step, "number": number, "value": value}),
            // Nothing to choose among yet, or at all.
            None if !solved || range.end == RangeEnd::Running => Value::Null,
            None => {
                let mut known: Vec<&str> = Vec::new();
                for row in &range.rows {
                    for own in row.outcome.iter().flat_map(|s| &s.numbers) {
                        if !known.contains(&own.name.as_str()) {
                            known.push(&own.name);
                        }
                    }
                }
                return Err(ApiError(format!(
                    "no step of {study}'s range has the number {number}: choose one of {}",
                    known.join(", ")
                )));
            }
        };
    }
    Ok(answer)
}

/// The parameters a flow study lists with their values now, for its panel:
/// `name`, `value`, `text`, the limits `min` and `max` when it has them,
/// and `problem` in words when it cannot be changed (the design has it no
/// more, an expression drives it).
pub(super) fn parameters_json<K: Kernel>(
    doc: &Document<K>,
    query: &CheckQuery,
) -> Result<Value, ApiError> {
    let study = &query.study;
    // Refuses a study of another kind in words.
    doc.present_simulation_result(study)?;
    let table = doc.parameters();
    let rows: Vec<Value> = doc
        .simulation_study(study)?
        .parameters
        .iter()
        .map(|name| {
            let problem = doc.simulation_parameter_problem(name);
            let Some(parameter) = table.find(name).and_then(|id| table.get(id)) else {
                return json!({"name": name, "value": null, "text": null, "problem": problem});
            };
            let unit = parameter.unit();
            let bounds = parameter.bounds();
            json!({
                "name": name,
                "value": parameter.value(),
                "text": format_value(parameter.value(), unit, DEFAULT_DECIMALS),
                "min": bounds.min,
                "max": bounds.max,
                "problem": problem,
            })
        })
        .collect();
    Ok(json!({"study": study, "parameters": rows}))
}
