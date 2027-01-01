// SPDX-License-Identifier: MIT
//! Fan studies in the API (mitcad#8138): the `simulation_fan` query (the fan
//! found on the study's bodies), what `simulation_results` answers for a study
//! of this kind, and its part of the report. Its solve is the propeller studies'
//! (`simulation_propeller.rs`). See `reference/simulation.md`, "Simulation: fan
//! performance".
//!
//! Flows are in m³/h and pressures in Pa, as a cooling study's fan takes them;
//! lengths are in the design's millimeters.

use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation_propeller::rotation;
use super::simulation_report::{Units, escape, number, table};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::fan::{FanResults, FanShape, FanType, LIMITS, StudyFan};
use mitcad_model::simulation::{SimulationStudy, StudyKind};

/// Newton millimeters in a newton meter, as the report's moments are.
const NMM: f64 = 1000.0;

/// Whether a study is calculated here.
pub(super) fn is_fan<K: Kernel>(doc: &Document<K>, name: &str) -> Result<bool, ApiError> {
    Ok(doc.simulation_study(name)?.kind == StudyKind::Fan)
}

/// The `simulation_fan` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FanStudyQuery {
    study: String,
    /// Read with these values in place of the study's own.
    #[serde(default)]
    fan: Option<StudyFan>,
}

/// A fan's numbers: its shape's own form, with `rotation` in words in place of
/// `clockwise`.
fn shape_json(shape: &FanShape) -> Value {
    let mut value = json!(shape);
    if let Some(fields) = value.as_object_mut() {
        fields.remove("clockwise");
        fields.insert("rotation".to_owned(), json!(rotation(shape.clockwise)));
    }
    value
}

/// The `simulation_fan` query: the fan found on a fan study's bodies, before
/// any solve. An error in words when none is found.
pub(super) fn fan_json<K: Kernel>(
    doc: &Document<K>,
    query: &FanStudyQuery,
) -> Result<Value, ApiError> {
    let reading = doc.simulation_fan(&query.study, query.fan.as_ref())?;
    Ok(json!({
        "study": query.study,
        "fan": shape_json(&FanShape::of(&reading)),
        "units": {"length": "mm", "angle": "°", "area": "mm²"},
    }))
}

/// A fan study's results without the study's name.
pub(super) fn summary(results: &FanResults) -> Value {
    let highest = results
        .curve
        .iter()
        .map(|row| row.pressure)
        .reduce(f64::max);
    json!({
        "analysis": "fan",
        "fan": shape_json(&results.shape),
        "rotation_speed": results.rotation_speed,
        "air": {
            "density": results.air.density,
            "viscosity": results.air.viscosity,
            "speed_of_sound": results.air.sound,
        },
        "best": results.best,
        "free_flow": results.curve.last().map(|row| row.flow),
        "highest_pressure": highest,
        "standing": results.standing,
        "tip_mach": results.tip_mach,
        "curve": results.curve,
        "cooling_curve": results.cooling_curve(),
        "units": {
            "flow": "m³/h", "pressure": "Pa", "power": "W", "torque": "N·m", "efficiency": "%",
            "thrust": "N", "speed": "m/s", "length": "mm", "angle": "°", "area": "mm²",
            "rotation_speed": "rpm",
        },
        "warnings": results.warnings,
        "limits": LIMITS,
    })
}

/// A solved fan study's row in `simulation_studies`, `current` false when the
/// design or the study changed since.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Option<Value> {
    let results = doc.fan_results(&study.name)?;
    let best = &results.best;
    Some(json!({
        "flow": best.flow,
        "pressure": best.pressure,
        "shaft_power": best.shaft_power,
        "efficiency": best.efficiency,
        "free_flow": results.curve.last().map(|row| row.flow),
        "thrust": results.standing.map(|standing| standing.thrust),
        "current": doc.simulation_key(&study.name).is_ok_and(|key| key == results.key),
    }))
}

/// `simulation_results` of a fan study. It has no load cases and nothing to
/// probe inside its bodies.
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
            "{study} has nothing to probe: a fan study does not solve its bodies' inside"
        )));
    }
    let folder = cache.map(ResultsFolder::new);
    let current = doc.current_fan_results(study, folder.as_ref())?.is_some();
    let Some(results) = doc.fan_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mut answer = summary(&results);
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(current);
    Ok(answer)
}

/// Why a fan study has no `simulation_field`.
pub(super) fn no_field(study: &str) -> ApiError {
    ApiError(format!(
        "{study} has no field to color its bodies by: a fan study does not solve its bodies' inside"
    ))
}

/// The report's set-up of a fan study: its operating point.
pub(super) fn setup_html(out: &mut String, study: &SimulationStudy, units: &Units) {
    let values = &study.fan;
    let mut rows: Vec<Vec<String>> = [
        (
            "Rotation speed",
            format!("{} rpm", number(values.rotation_speed)),
        ),
        (
            "Height above the sea",
            format!("{} m", number(values.height)),
        ),
        (
            "Air temperature",
            format!("{} °C", number(values.temperature)),
        ),
        (
            "Gap",
            values.gap.map_or_else(
                || "found from the bodies".to_owned(),
                |gap| units.length.text(gap),
            ),
        ),
    ]
    .map(|(name, value)| vec![name.to_owned(), escape(&value)])
    .to_vec();
    if values.reverse {
        rows.push(vec![
            "Direction of rotation".to_owned(),
            "reversed".to_owned(),
        ]);
    }
    out.push_str("<h3>Operating point</h3>\n");
    table(out, &["Setting", "Value"], &rows);
}

/// The report's results of a fan study, from its `simulation_results`.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let missing = || "–".to_owned();
    let shown = |value: &Value, unit: &str| {
        value.as_f64().map_or_else(missing, |v| {
            format!("{} {unit}", number(v)).trim_end().to_owned()
        })
    };
    let flow = |value: &Value| value.as_f64().map_or_else(missing, |v| units.air_flow(v));
    let force = |value: &Value| value.as_f64().map_or_else(missing, |v| units.force.text(v));
    let moment = |value: &Value| {
        value
            .as_f64()
            .map_or_else(missing, |v| units.moment.text(NMM * v))
    };
    let length = |value: &Value| {
        value
            .as_f64()
            .map_or_else(missing, |v| units.length.text(v))
    };
    let (best, fan) = (&results["best"], &results["fan"]);
    let mut rows: Vec<(&str, String)> = vec![
        ("Air at the best efficiency", flow(&best["flow"])),
        ("Pressure there", shown(&best["pressure"], "Pa")),
        ("Shaft power there", shown(&best["shaft_power"], "W")),
        ("Torque there", moment(&best["torque"])),
        ("Efficiency there", shown(&best["efficiency"], "%")),
        ("Air at free delivery", flow(&results["free_flow"])),
        (
            "Highest pressure",
            shown(&results["highest_pressure"], "Pa"),
        ),
    ];
    let standing = &results["standing"];
    if !standing.is_null() {
        rows.extend([
            ("Standing thrust", force(&standing["thrust"])),
            ("Shaft power standing", shown(&standing["shaft_power"], "W")),
            ("Speed of the jet", shown(&standing["speed"], "m/s")),
            ("Figure of merit", shown(&standing["figure_of_merit"], "")),
        ]);
    }
    let radial = fan["fan_type"] == json!(FanType::Radial);
    rows.extend([
        (
            "Fan type",
            if radial { "Blower" } else { "Axial" }.to_owned(),
        ),
        ("Blades", shown(&fan["blades"], "")),
        ("Diameter", length(&fan["diameter"])),
        (
            if radial {
                "Gap at the inlet"
            } else {
                "Tip gap"
            },
            length(&fan["gap"]),
        ),
        ("Blade tip Mach number", shown(&results["tip_mach"], "")),
    ]);
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .map(|(name, value)| vec![name.to_owned(), escape(&value)])
        .collect();
    out.push_str("<h3>Performance</h3>\n");
    table(out, &["Value", "Result"], &rows);
    let texts = |out: &mut String, list: &Value, class: &str| {
        for text in list.as_array().into_iter().flatten() {
            let _ = writeln!(
                out,
                "<p class=\"{class}\">{}</p>",
                escape(text.as_str().unwrap_or_default())
            );
        }
    };
    texts(out, &fan["notes"], "note");
    texts(out, &results["warnings"], "warning");
    out.push_str("<h3>Over the flow</h3>\n");
    let curve: Vec<Vec<String>> = results["curve"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            vec![
                escape(&flow(&row["flow"])),
                shown(&row["pressure"], "Pa"),
                shown(&row["total_pressure"], "Pa"),
                shown(&row["shaft_power"], "W"),
                shown(&row["efficiency"], "%"),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Air",
            "Pressure",
            "Total pressure",
            "Shaft power",
            "Efficiency",
        ],
        &curve,
    );
    out.push_str("<h3>Limits</h3>\n");
    texts(out, &results["limits"], "note");
}
