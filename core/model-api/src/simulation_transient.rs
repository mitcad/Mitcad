// SPDX-License-Identifier: MIT
//! The answers of a thermal study over time (mitcad#6152): its temperatures
//! at a chosen time, the time each place first passes a temperature, the
//! extremes of the whole time, the probes' curves, and its rows in the
//! report. Times are in seconds, temperatures in °C, heats over time in J.

use std::borrow::Cow;
use std::fmt::Write as _;

use serde_json::{Value, json};

use mitcad_fea::probe::{Location, locate};
use mitcad_fea::store::StoredResults;
use mitcad_fea::transient::first_time;
use mitcad_fea::{Extreme, ThermalSolution, TransientResults};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::transient::{StudyOverTime, over_time};
use mitcad_model::simulation::{SimulationStudy, StudyProbe};

use super::simulation_report::{escape, table};
use super::{ApiError, simulation_drop};

/// The solver's heat over time (mJ) in J.
const SOLVER_ENERGY_TO_J: f64 = 1e-3;

/// The quantity of `simulation_field` that shows when each place first
/// passes a temperature.
pub(super) const TIME_TO_REACH: &str = "time_to_reach";

/// The results over time, when the study's are.
pub(super) fn times_of(results: &StoredResults) -> Option<&TransientResults> {
    results
        .thermal
        .as_ref()
        .and_then(|thermal| thermal.transient.as_ref())
}

/// Refuses a time the study cannot have, before it is solved.
pub(super) fn check_time<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    time: Option<f64>,
) -> Result<(), ApiError> {
    let Some(time) = time else {
        return Ok(());
    };
    let found = doc.simulation_study(study)?;
    // A drop study's moments (mitcad#6432).
    if simulation_drop::is_drop(found) {
        return simulation_drop::check_time(found, time);
    }
    let Some(settings) = over_time(found) else {
        return Err(no_times(study));
    };
    if (0.0..=settings.end).contains(&time) {
        Ok(())
    } else {
        Err(ApiError(format!(
            "the time must be from 0 to {} s, the end of {study}",
            settings.end
        )))
    }
}

fn no_times(study: &str) -> ApiError {
    ApiError(format!(
        "{study} has no times to choose: it is neither a thermal study over time nor a drop test"
    ))
}

/// The results over time and `time` in them; the last time solved when
/// none is given.
fn chosen<'a>(
    results: &'a StoredResults,
    study: &str,
    time: Option<f64>,
) -> Result<Option<(&'a TransientResults, f64)>, ApiError> {
    match (times_of(results), time) {
        (None, None) => Ok(None),
        (None, Some(_)) => Err(no_times(study)),
        (Some(transient), time) => {
            let last = transient.times.last().copied().unwrap_or(0.0);
            let time = time.unwrap_or(last);
            if !(0.0..=last).contains(&time) {
                return Err(ApiError(format!(
                    "{study} is solved from 0 to {last} s: choose a time between them"
                )));
            }
            Ok(Some((transient, time)))
        }
    }
}

/// A study's heat conduction as shown: a steady one's, or one over time at
/// `time` (the last time solved without one). Without `flux` the heat flux
/// of a chosen time is left empty: only the temperatures are read, as when
/// a time is dragged.
pub(super) fn heat_at<'a>(
    results: &'a StoredResults,
    study: &str,
    time: Option<f64>,
    flux: bool,
) -> Result<(Cow<'a, ThermalSolution>, Option<f64>), ApiError> {
    let thermal = results.thermal.as_ref().ok_or_else(|| {
        ApiError(format!(
            "{study} has no temperatures: it is not a thermal study, nor takes a thermal study's temperatures"
        ))
    })?;
    let Some((transient, shown)) = chosen(results, study, time)? else {
        return Ok((Cow::Borrowed(thermal), None));
    };
    if time.is_none() {
        return Ok((Cow::Borrowed(thermal), Some(shown)));
    }
    let solution = if flux {
        transient
            .solution_at(&results.mesh, thermal, shown)
            .map_err(|e| ApiError(e.to_string()))?
    } else {
        ThermalSolution {
            temperature: transient.temperature_at(shown),
            flux: Vec::new(),
            heat: Vec::new(),
            iterations: thermal.iterations,
            solver_iterations: thermal.solver_iterations,
            method: thermal.method,
            dofs: thermal.dofs,
            memory: thermal.memory,
            device: thermal.device.clone(),
            gpu_full: thermal.gpu_full.clone(),
            transient: None,
        }
    };
    Ok((Cow::Owned(solution), Some(shown)))
}

/// When each node first passes a temperature.
pub(super) struct Reached {
    /// The temperature (°C).
    pub temperature: f64,
    /// Each node's time (s); the last time solved where it never does.
    pub times: Vec<f64>,
    /// How many nodes never do.
    pub never: usize,
}

/// The time each place first passes `temperature`, which the query must
/// give.
pub(super) fn reached(
    results: &StoredResults,
    study: &str,
    temperature: Option<f64>,
) -> Result<Reached, ApiError> {
    let transient = times_of(results).ok_or_else(|| no_times(study))?;
    let temperature = temperature
        .filter(|t| t.is_finite())
        .ok_or_else(|| ApiError("give the temperature to reach".to_owned()))?;
    let last = transient.times.last().copied().unwrap_or(0.0);
    let times = transient.time_to_reach(temperature);
    Ok(Reached {
        temperature,
        never: times.iter().filter(|time| time.is_none()).count(),
        times: times.iter().map(|time| time.unwrap_or(last)).collect(),
    })
}

/// When the place of a probe first passes `temperature`.
pub(super) fn reached_at(
    results: &StoredResults,
    location: Location,
    temperature: f64,
) -> Option<f64> {
    let transient = times_of(results)?;
    let curve = transient.history(&results.mesh, location);
    first_time(&transient.times, |i| curve[i], temperature)
}

/// A study over time in brief: its end and whether it was reached, its
/// steps and the kept ones' times, the highest and the lowest temperature
/// of the whole time with when they occur, the heat stored and the heat
/// each condition brought in (J), and the probes' temperatures at the kept
/// times.
pub(super) fn over_time_json(
    results: &StoredResults,
    transient: &TransientResults,
    probes: &[StudyProbe],
) -> Value {
    let extreme = |extreme: &Extreme| {
        json!({
            "value": extreme.temperature,
            "time": extreme.time,
            "at": results.mesh.nodes.get(extreme.node),
        })
    };
    let probes: Vec<Value> = probes
        .iter()
        .map(|probe| probe_json(results, transient, probe))
        .collect();
    let brought: Vec<Value> = transient
        .brought
        .iter()
        .map(|heat| json!({"condition": heat.condition, "heat": heat.heat * SOLVER_ENERGY_TO_J}))
        .collect();
    json!({
        "end": transient.end,
        "completed": transient.completed,
        "automatic": transient.automatic,
        "steps": transient.steps,
        "first_order_steps": transient.first_order_steps,
        "step_range": transient.step_range,
        "factorisations": transient.factorisations,
        "times": transient.times,
        "highest": extreme(&transient.highest),
        "lowest": extreme(&transient.lowest),
        "stored": transient.stored * SOLVER_ENERGY_TO_J,
        "brought": brought,
        "probes": probes,
        "warnings": super::simulation_warnings::time_warnings(transient),
    })
}

fn probe_json(results: &StoredResults, transient: &TransientResults, probe: &StudyProbe) -> Value {
    let location = locate(&results.mesh, probe.at);
    json!({
        "name": probe.name,
        "at": probe.at,
        "body": location.and_then(|l| results.bodies.get(results.mesh.elements[l.element].body)),
        "temperatures": location.map(|l| transient.history(&results.mesh, l)),
    })
}

/// A probed point's curve: its temperature at each kept time.
pub(super) fn curve_json(
    results: &StoredResults,
    transient: &TransientResults,
    location: Location,
) -> Value {
    let points: Vec<Value> = transient
        .times
        .iter()
        .zip(transient.history(&results.mesh, location))
        .map(|(time, temperature)| json!({"time": time, "temperature": temperature}))
        .collect();
    json!(points)
}

/// A time in words: "90 s", "12.5 min", "3 h".
pub(super) fn time_words(seconds: f64) -> String {
    let (value, unit) = if seconds.abs() >= 7200.0 {
        (seconds / 3600.0, "h")
    } else if seconds.abs() >= 120.0 {
        (seconds / 60.0, "min")
    } else {
        (seconds, "s")
    };
    // Four significant digits at most, no trailing zeros.
    let digits = if value == 0.0 {
        0
    } else {
        (3 - value.abs().log10().floor() as i32).clamp(0, 9) as usize
    };
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    format!("{text} {unit}")
}

/// A condition's table over time in words: "×1 at 0 s, ×0 at 60 s".
pub(super) fn table_words(rows: &[Value]) -> String {
    rows.iter()
        .filter_map(|row| {
            let row = row.as_array()?;
            let time = row.first()?.as_f64()?;
            let factor = row.get(1)?.as_f64()?;
            Some(format!("×{factor} at {}", time_words(time)))
        })
        .collect::<Vec<String>>()
        .join(", ")
}

/// The report's set-up rows of a study over time: its end, its step and
/// where it starts from.
pub(super) fn setup_rows(study: &SimulationStudy) -> Vec<Vec<String>> {
    let Some(settings) = over_time(study) else {
        return Vec::new();
    };
    let StudyOverTime {
        end,
        step,
        start,
        start_study,
    } = settings;
    vec![
        vec!["End time".to_owned(), time_words(*end)],
        vec![
            "Time step".to_owned(),
            step.map_or_else(|| "automatic, by an error estimate".to_owned(), time_words),
        ],
        vec![
            "Starting temperature".to_owned(),
            match start_study {
                Some(source) => format!("the result of {}", escape(source)),
                None => format!(
                    "{} °C",
                    start.unwrap_or(mitcad_model::simulation::transient::DEFAULT_START)
                ),
            },
        ],
    ]
}

/// How many rows the report's table of the probes' temperatures has at
/// most: the kept times evenly thinned.
const REPORT_TIMES: usize = 25;

/// The report's part on the whole time: how it was solved, the extremes,
/// the heats and the probes' temperatures.
pub(super) fn report_html(out: &mut String, thermal: &Value) {
    let over = &thermal["over_time"];
    let Some(times) = over["times"].as_array().filter(|times| !times.is_empty()) else {
        return;
    };
    let times: Vec<f64> = times.iter().filter_map(Value::as_f64).collect();
    let last = times.last().copied().unwrap_or(0.0);
    out.push_str("<h3>Over time</h3>\n");
    let _ = writeln!(
        out,
        "<p>Solved from 0 to {} in {} step(s), {} time(s) kept. The temperatures above are of the last time.</p>",
        time_words(last),
        over["steps"].as_u64().unwrap_or(0),
        times.len()
    );
    for warning in over["warnings"].as_array().into_iter().flatten() {
        let text = escape(warning.as_str().unwrap_or_default());
        let _ = writeln!(out, "<p class=\"warning\">{text}</p>");
    }
    if over["completed"] == json!(false) {
        let _ = writeln!(
            out,
            "<p class=\"warning\">The solve was canceled before the end time, {}.</p>",
            time_words(over["end"].as_f64().unwrap_or(0.0))
        );
    }
    let number = |value: &Value| -> String {
        value
            .as_f64()
            .map_or_else(|| "–".to_owned(), |v| format!("{v:.1}"))
    };
    let when = |extreme: &Value| {
        format!(
            "{} °C after {}",
            number(&extreme["value"]),
            time_words(extreme["time"].as_f64().unwrap_or(0.0))
        )
    };
    let joules = |value: &Value| {
        value
            .as_f64()
            .map_or_else(|| "–".to_owned(), |v| format!("{v:.4e} J"))
    };
    let mut rows = vec![
        vec![
            "Highest temperature of the whole time".to_owned(),
            when(&over["highest"]),
        ],
        vec![
            "Lowest temperature of the whole time".to_owned(),
            when(&over["lowest"]),
        ],
        vec![
            "Heat stored in the bodies".to_owned(),
            joules(&over["stored"]),
        ],
    ];
    for heat in over["brought"].as_array().into_iter().flatten() {
        rows.push(vec![
            format!(
                "Heat brought in by {}",
                escape(heat["condition"].as_str().unwrap_or_default())
            ),
            joules(&heat["heat"]),
        ]);
    }
    table(out, &["Result", "Value"], &rows);
    // The probes inside the bodies, a column each.
    let probes: Vec<(&str, &Vec<Value>)> = over["probes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|probe| Some((probe["name"].as_str()?, probe["temperatures"].as_array()?)))
        .collect();
    if probes.is_empty() {
        return;
    }
    out.push_str("<h3>Probes over time</h3>\n");
    let names: Vec<String> = probes
        .iter()
        .map(|(name, _)| format!("{name} (°C)"))
        .collect();
    let mut head = vec!["Time"];
    head.extend(names.iter().map(String::as_str));
    let every = times.len().div_ceil(REPORT_TIMES).max(1);
    let rows: Vec<Vec<String>> = times
        .iter()
        .enumerate()
        .filter(|(index, _)| index % every == 0 || index + 1 == times.len())
        .map(|(index, time)| {
            let mut row = vec![time_words(*time)];
            row.extend(
                probes
                    .iter()
                    .map(|(_, values)| number(values.get(index).unwrap_or(&Value::Null))),
            );
            row
        })
        .collect();
    table(out, &head, &rows);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_in_words() {
        for (seconds, words) in [
            (0.0, "0 s"),
            (0.0125, "0.0125 s"),
            (90.0, "90 s"),
            (750.0, "12.5 min"),
            (7200.0, "2 h"),
            (100_000.0, "27.78 h"),
        ] {
            assert_eq!(time_words(seconds), words);
        }
    }

    #[test]
    fn a_table_in_words() {
        let rows = [json!([0.0, 1.0]), json!([60.0, 1.0]), json!([60.0, 0.0])];
        assert_eq!(table_words(&rows), "×1 at 0 s, ×1 at 60 s, ×0 at 60 s");
    }

    /// The report lists the extremes with their times and a probe's column,
    /// thinned to a page's worth, the last time always there.
    #[test]
    fn the_report_of_a_study_over_time() {
        let times: Vec<f64> = (0..=100).map(f64::from).collect();
        let curve: Vec<f64> = times.iter().map(|t| 20.0 + 0.5 * t).collect();
        let thermal = json!({"over_time": {
            "end": 200.0, "completed": false, "steps": 400, "times": times,
            "highest": {"value": 70.0, "time": 100.0},
            "lowest": {"value": 20.0, "time": 0.0},
            "stored": 1500.0,
            "brought": [{"condition": "Heater", "heat": 1500.0}],
            "probes": [{"name": "P1", "temperatures": curve},
                       {"name": "Out", "temperatures": null}],
        }});
        let mut out = String::new();
        report_html(&mut out, &thermal);
        assert!(out.contains("Solved from 0 to 100 s in 400 step(s), 101 time(s) kept."));
        assert!(out.contains("canceled before the end time, 3.333 min"));
        for cells in [
            "<td>Highest temperature of the whole time</td><td>70.0 °C after 100 s</td>",
            "<td>Heat brought in by Heater</td><td>1.5000e3 J</td>",
            "<th>Time</th><th>P1 (°C)</th></tr>",
            "<td>0 s</td><td>20.0</td>",
            "<td>5 s</td><td>22.5</td>",
            "<td>100 s</td><td>70.0</td>",
        ] {
            assert!(out.contains(cells), "{cells} is not in {out}");
        }
        assert!(!out.contains("<td>6 s</td>"));
        // A steady study has none of it.
        let mut steady = String::new();
        report_html(&mut steady, &json!({}));
        assert!(steady.is_empty());
    }
}
