// SPDX-License-Identifier: MIT
//! Wind turbine studies in the API (mitcad#8139): what `simulation_blade`,
//! `simulation_results` and `simulation_field` answer for a study of this
//! kind, and its part of the report. Its solve is the propeller studies'
//! (`simulation_propeller.rs`). See `reference/simulation.md`, "Simulation:
//! wind turbine performance".
//!
//! The results are in SI units (N, N·m, W, m/s), lengths on the rotor in the
//! design's millimeters.

use std::fmt::Write as _;

use serde_json::{Value, json};

use super::ApiError;
use super::simulation_propeller::{MM, colored, rotation};
use super::simulation_report::{Units, escape, number, table};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::wind_turbine::{
    LIMITS, StudyWindTurbine, WindPoint, WindSide, WindTurbineResults, rpm,
};
use mitcad_model::simulation::{SimulationStudy, StudyKind};

/// Whether a study is calculated here.
pub(super) fn is_wind_turbine<K: Kernel>(doc: &Document<K>, name: &str) -> Result<bool, ApiError> {
    Ok(doc.simulation_study(name)?.kind == StudyKind::WindTurbine)
}

/// The `simulation_blade` query of a wind turbine study: as a propeller
/// study's, with `wind_direction` in place of `thrust_direction` and
/// `rotation` seen from behind the rotor, looking into the wind. A blade is
/// told as a wind turbine's: `twist` positive with the leading edge turned
/// into the wind, `camber`, `zero_lift` and the `outline`'s y positive down
/// the wind. `set` is taken in place of the study's own values.
pub(super) fn blade_json<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    set: Option<&StudyWindTurbine>,
) -> Result<Value, ApiError> {
    let (blades, facing) = doc.simulation_wind_with(study, set)?;
    // The reader tells it as a propeller that pulls into the wind, or away
    // from it.
    let (twist, bulge) = match facing.side {
        WindSide::Front => (1.0, -1.0),
        WindSide::Behind => (-1.0, 1.0),
    };
    let stations: Vec<Value> = blades
        .stations
        .iter()
        .map(|station| {
            let outline: Vec<[f64; 2]> = station
                .outline
                .points()
                .iter()
                .map(|p| [p[0], bulge * p[1]])
                .collect();
            json!({
                "radius": station.radius,
                "chord": station.chord,
                "twist": twist * station.twist.to_degrees(),
                "thickness": station.outline.thickness(),
                "camber": bulge * station.outline.camber(),
                "zero_lift": bulge * station.outline.zero_lift().to_degrees(),
                "outline": outline,
                "section": blades.section_on_blade(0, station),
            })
        })
        .collect();
    Ok(json!({
        "study": study,
        "blades": blades.azimuths.len(),
        "diameter": 2.0 * blades.radius,
        "blade_start": blades.blade_start,
        "rotation": rotation(facing.clockwise),
        "axis": {"origin": blades.axis.origin, "direction": blades.axis.direction},
        "wind_direction": facing.direction,
        "stations": stations,
        "notes": facing.notes(&blades),
    }))
}

fn point_json(point: &WindPoint) -> Value {
    json!({
        "wind_speed": point.wind,
        "rotation_speed": rpm(point.rotation),
        "tip_speed_ratio": point.tip_speed_ratio,
        "power": point.power,
        "torque": point.torque,
        "thrust": point.thrust,
        "power_coefficient": point.power_coefficient,
        "thrust_coefficient": point.thrust_coefficient,
    })
}

/// A wind turbine study's results without the study's name.
pub(super) fn summary(results: &WindTurbineResults) -> Value {
    let performance = &results.performance;
    let shape = &results.shape;
    let curves = &results.curves;
    let stations: Vec<Value> = performance
        .rings
        .iter()
        .map(|ring| {
            json!({
                "radius": MM * ring.radius(),
                "from": MM * ring.from,
                "to": MM * ring.to,
                "power_per_length": ring.power,
                "thrust_per_length": ring.thrust,
                "drive_per_length": ring.drive,
                "angle_of_attack": ring.attack.to_degrees(),
                "reynolds": ring.reynolds,
                "stalled": ring.stalled,
            })
        })
        .collect();
    let rows = |points: &[WindPoint]| points.iter().map(point_json).collect::<Vec<Value>>();
    let operation = &performance.operation;
    json!({
        "analysis": "wind_turbine",
        "wind_speed": operation.wind,
        "rotation_speed": rpm(operation.rotation),
        "air": {
            "density": operation.air.density,
            "viscosity": operation.air.viscosity,
            "speed_of_sound": operation.air.sound,
        },
        "power": performance.power,
        "torque": performance.torque,
        "thrust": performance.thrust,
        "power_coefficient": performance.power_coefficient,
        "thrust_coefficient": performance.thrust_coefficient,
        "tip_speed_ratio": performance.tip_speed_ratio,
        "tip_mach": performance.tip_mach,
        "reynolds": performance.reynolds,
        "stalled": performance.stalled,
        "starting_torque": results.starting_torque,
        "best": curves.best.as_ref().map(point_json),
        "runaway_speed": curves.runaway.map(rpm),
        "blades": shape.blades,
        "diameter": 2.0 * shape.radius,
        "blade_start": shape.blade_start,
        "rotation": rotation(shape.clockwise),
        "axis": {"origin": shape.axis.origin, "direction": shape.axis.direction},
        "wind_direction": shape.wind_direction,
        "stations": stations,
        "over_tip_speed_ratio": rows(&curves.by_ratio),
        "over_wind": rows(&curves.by_wind),
        "over_wind_at_best": rows(&curves.by_wind_at_best),
        "notes": shape.notes,
        "warnings": results.warnings,
        "limits": LIMITS,
    })
}

/// A solved wind turbine study's row in `simulation_studies`, `current` false
/// when the design or the study changed since.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Option<Value> {
    let results = doc.wind_turbine_results(&study.name)?;
    let performance = &results.performance;
    Some(json!({
        "power": performance.power,
        "torque": performance.torque,
        "thrust": performance.thrust,
        "current": doc.simulation_key(&study.name).is_ok_and(|key| key == results.key),
    }))
}

/// `simulation_results` of a wind turbine study. It has no load cases and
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
            "{study} has nothing to probe: a wind turbine study does not solve its bodies' inside"
        )));
    }
    let folder = cache.map(ResultsFolder::new);
    let current = doc
        .current_wind_turbine_results(study, folder.as_ref())?
        .is_some();
    let Some(results) = doc.wind_turbine_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mut answer = summary(&results);
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(current);
    Ok(answer)
}

/// `simulation_field` of a wind turbine study: its bodies as they are,
/// colored by `power_per_length` (W/m of one blade, the default) or
/// `angle_of_attack` (degrees); 0 in the hub.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    quantity: Option<&str>,
) -> Result<Value, ApiError> {
    let name = quantity.unwrap_or("power_per_length");
    let (attack, unit) = match name {
        "power_per_length" => (false, "W/m"),
        "angle_of_attack" => (true, "°"),
        _ => {
            return Err(ApiError(format!(
                "unknown quantity “{name}” (power_per_length or angle_of_attack)"
            )));
        }
    };
    let Some(results) = doc.wind_turbine_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let current = results.key == doc.simulation_key(study)?;
    let view = doc.propeller_view(study)?;
    let values = view
        .0
        .iter()
        .map(|&place| match results.ring_at(place) {
            Some(ring) if attack => ring.attack.to_degrees(),
            Some(ring) => ring.power,
            None => 0.0,
        })
        .collect();
    Ok(colored(study, current, (name, unit), &view, values))
}

/// The report's set-up of a wind turbine study: its operating point.
pub(super) fn setup_html(out: &mut String, study: &SimulationStudy, units: &Units) {
    let values = &study.wind_turbine;
    let mut rows: Vec<Vec<String>> = [
        ("Wind speed", format!("{} m/s", number(values.wind_speed))),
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
    ]
    .map(|(name, value)| vec![name.to_owned(), value])
    .to_vec();
    if let Some(start) = values.blade_start {
        rows.push(vec![
            "Blades begin".to_owned(),
            format!("{} from the axis", units.length.text(start)),
        ]);
    }
    for (set, name) in [
        (values.reverse, "Direction of rotation"),
        (values.wind_from_other_side, "Wind direction"),
    ] {
        if set {
            rows.push(vec![name.to_owned(), "reversed".to_owned()]);
        }
    }
    out.push_str("<h3>Operating point</h3>\n");
    table(out, &["Setting", "Value"], &rows);
}

/// The report's results of a wind turbine study, from its
/// `simulation_results`.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let missing = || "–".to_owned();
    let shown = |value: &Value, unit: &str| {
        value.as_f64().map_or_else(missing, |v| {
            format!("{} {unit}", number(v)).trim_end().to_owned()
        })
    };
    let force = |value: &Value| value.as_f64().map_or_else(missing, |v| units.force.text(v));
    // N·mm, as the report's moments are.
    let moment = |value: &Value| {
        value
            .as_f64()
            .map_or_else(missing, |v| units.moment.text(MM * v))
    };
    let length = |value: &Value| {
        value
            .as_f64()
            .map_or_else(missing, |v| units.length.text(v))
    };
    let percent = |value: &Value| {
        value
            .as_f64()
            .map_or_else(missing, |v| format!("{} %", number(100.0 * v)))
    };
    let best = &results["best"];
    let rows: Vec<Vec<String>> = [
        ("Shaft power", shown(&results["power"], "W")),
        ("Torque", moment(&results["torque"])),
        ("Thrust", force(&results["thrust"])),
        (
            "Power coefficient",
            shown(&results["power_coefficient"], ""),
        ),
        (
            "Thrust coefficient",
            shown(&results["thrust_coefficient"], ""),
        ),
        ("Tip speed ratio", shown(&results["tip_speed_ratio"], "")),
        ("Stalled", percent(&results["stalled"])),
        ("Starting torque", moment(&results["starting_torque"])),
        (
            "Best rotation speed in this wind",
            shown(&best["rotation_speed"], "rpm"),
        ),
        ("Shaft power there", shown(&best["power"], "W")),
        (
            "Rotation speed without a load",
            shown(&results["runaway_speed"], "rpm"),
        ),
        ("Blade tip Mach number", shown(&results["tip_mach"], "")),
        (
            "Reynolds number at 75 % of the radius",
            shown(&results["reynolds"], ""),
        ),
        ("Blades", shown(&results["blades"], "")),
        ("Diameter", length(&results["diameter"])),
    ]
    .map(|(name, value)| vec![name.to_owned(), value])
    .to_vec();
    out.push_str("<h3>Performance</h3>\n");
    table(out, &["Value", "Result"], &rows);
    let texts = |out: &mut String, key: &str, class: &str| {
        for text in results[key].as_array().into_iter().flatten() {
            let _ = writeln!(
                out,
                "<p class=\"{class}\">{}</p>",
                escape(text.as_str().unwrap_or_default())
            );
        }
    };
    texts(out, "warnings", "warning");
    let points = |key: &str| results[key].as_array().into_iter().flatten();
    out.push_str("<h3>Over the tip speed ratio</h3>\n");
    let rows: Vec<Vec<String>> = points("over_tip_speed_ratio")
        .map(|row| {
            vec![
                shown(&row["tip_speed_ratio"], ""),
                shown(&row["rotation_speed"], "rpm"),
                shown(&row["power_coefficient"], ""),
                shown(&row["power"], "W"),
                moment(&row["torque"]),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Tip speed ratio",
            "Rotation speed",
            "Power coefficient",
            "Shaft power",
            "Torque",
        ],
        &rows,
    );
    for (heading, key) in [
        ("Over the wind speed at this rotation speed", "over_wind"),
        (
            "Over the wind speed at each wind's best rotation speed",
            "over_wind_at_best",
        ),
    ] {
        let rows: Vec<Vec<String>> = points(key)
            .map(|row| {
                vec![
                    shown(&row["wind_speed"], "m/s"),
                    shown(&row["rotation_speed"], "rpm"),
                    shown(&row["power"], "W"),
                    moment(&row["torque"]),
                    force(&row["thrust"]),
                ]
            })
            .collect();
        let _ = writeln!(out, "<h3>{}</h3>", escape(heading));
        table(
            out,
            &[
                "Wind speed",
                "Rotation speed",
                "Shaft power",
                "Torque",
                "Thrust",
            ],
            &rows,
        );
    }
    out.push_str("<h3>Limits</h3>\n");
    texts(out, "limits", "note");
}
