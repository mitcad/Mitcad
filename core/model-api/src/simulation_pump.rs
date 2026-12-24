// SPDX-License-Identifier: MIT
//! Pump studies in the API (mitcad#6075): the `simulation_impeller` query
//! (the impeller's numbers as MitCad reads them off the study's bodies),
//! the `simulation_results` of a pump study, its solve, and its part of the
//! report. See `reference/simulation.md`, "Simulation studies: pump performance".

use serde_json::{Value, json};

use super::ApiError;
use super::simulation::CheckQuery;
use super::simulation_report::{ReportSetup, Units, escape, number, table};
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::pump::{
    CasingSource, EdgeNumbers, ImpellerNumbers, LIMITS, PumpResults, Rotation, Shroud, StudyLiquid,
};
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::{Document, PreparedPump};

/// The `simulation_impeller` query: the impeller's numbers of a pump
/// study, read off its bodies as they are now (kept until they or the
/// study's axis change). An error in words when no impeller is found.
pub(super) fn impeller_json<K: Kernel>(
    doc: &Document<K>,
    query: &CheckQuery,
) -> Result<Value, ApiError> {
    let impeller = doc.simulation_impeller(&query.study)?;
    Ok(json!({
        "study": query.study,
        "impeller": ImpellerNumbers::of(&impeller),
        "units": {"length": "mm", "angle": "°"},
    }))
}

/// A pump study's results as `simulation_results` and
/// `solve_simulation_study` give them.
pub(super) fn results_value(results: &PumpResults) -> Value {
    let mut answer = json!(results);
    answer["analysis"] = json!("pump");
    answer["units"] = json!({
        "flow": "m³/h", "head": "m", "pressure": "bar", "power": "W", "efficiency": "%",
        "torque": "N·m", "npsh": "m", "length": "mm", "angle": "°", "speed": "m/s",
        "rotation_speed": "rpm", "density": "g/cm³", "viscosity": "mm²/s", "area": "mm²",
    });
    answer["limits"] = json!(LIMITS);
    answer
}

/// Whether a study is calculated here.
pub(super) fn is_pump<K: Kernel>(doc: &Document<K>, name: &str) -> Result<bool, ApiError> {
    Ok(doc.simulation_study(name)?.kind == StudyKind::Pump)
}

/// A solved pump study's row in `simulation_studies`: its best flow and the
/// head, shaft power and efficiency there, `current` false when the design
/// or the study changed since.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Option<Value> {
    let results = doc.pump_results(&study.name)?;
    let best = &results.best;
    Some(json!({
        "flow": best.flow,
        "head": best.head,
        "shaft_power": best.shaft_power,
        "efficiency": best.efficiency,
        "current": doc.simulation_key(&study.name).is_ok_and(|key| key == results.key),
    }))
}

/// The `simulation_results` of a pump study: the session's last ones, or
/// the current ones of the results folder `cache`. It has no load cases
/// and nothing to probe inside its bodies.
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
            "{study} has nothing to probe: a pump study does not solve its bodies' inside"
        )));
    }
    let folder = cache.map(ResultsFolder::new);
    let current = doc.current_pump_results(study, folder.as_ref())?.is_some();
    let Some(results) = doc.pump_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mut answer = results_value(&results);
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(current);
    Ok(answer)
}

/// Why a pump study has no `simulation_field`: its results give the
/// liquid's speeds at the blades' ends instead (`inlet`, `outlet`).
pub(super) fn no_field(study: &str) -> ApiError {
    ApiError(format!(
        "{study} has no field to color its bodies by: a pump study does not solve its bodies' inside"
    ))
}

/// A pump study's solve prepared on the document's thread.
pub(super) struct PumpSolve(PreparedPump);

impl PumpSolve {
    pub(super) fn prepare<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        folder: Option<&ResultsFolder>,
        vtk: bool,
    ) -> Result<Self, ApiError> {
        if vtk {
            return Err(ApiError(format!(
                "{name} has no mesh to write to a VTK file: a pump study is calculated without one"
            )));
        }
        Ok(Self(doc.prepare_pump_solve(name, folder)?))
    }

    /// The answer of `solve_simulation_study` without the study's name.
    pub(super) fn run(&self) -> Result<Value, ApiError> {
        let report = match &self.0 {
            PreparedPump::Current(report) => report.clone(),
            PreparedPump::Job(job) => job.run().map_err(ApiError)?,
        };
        let mut answer = results_value(&report.results);
        answer["from_cache"] = json!(report.from_cache);
        if let Some(file) = &report.file {
            answer["file"] = json!(file.to_string_lossy());
        }
        Ok(answer)
    }

    pub(super) fn cancel(&self) {
        if let PreparedPump::Job(job) = &self.0 {
            job.cancel();
        }
    }

    /// The stage is `solve` from the start to the end.
    pub(super) fn progress(&self) -> Value {
        match &self.0 {
            PreparedPump::Current(_) => json!({"stage": Value::Null, "fraction": 1.0}),
            PreparedPump::Job(job) => {
                let fraction = job.progress();
                json!({"stage": fraction.map(|_| "solve"), "fraction": fraction.unwrap_or(0.0)})
            }
        }
    }
}

/// Rows of a two-column table.
fn rows<const N: usize>(list: [(&str, String); N]) -> Vec<Vec<String>> {
    list.into_iter()
        .map(|(name, value)| vec![name.to_owned(), escape(&value)])
        .collect()
}

/// A pump study's set-up in the report.
pub(super) fn setup_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let pump = &setup.study.pump;
    let names: Vec<&str> = setup.bodies.iter().map(|b| b.name.as_str()).collect();
    let vector = |v: [f64; 3]| {
        let parts = v.map(number);
        format!("({})", parts.join(", "))
    };
    let list = rows([
        ("Bodies", names.join(", ")),
        (
            "Axis",
            pump.axis.map_or_else(
                || "found from the bodies".to_owned(),
                |axis| {
                    format!(
                        "through {} along {}",
                        units.length.vector(&axis.origin),
                        vector(axis.direction)
                    )
                },
            ),
        ),
        (
            "Rotation speed",
            format!("{} rpm", number(pump.rotation_speed)),
        ),
        (
            "Liquid",
            match pump.liquid {
                StudyLiquid::Water { temperature } => {
                    format!("water at {} °C", number(temperature))
                }
                StudyLiquid::Other { density, viscosity } => {
                    format!("{} g/cm³, {} mm²/s", number(density), number(viscosity))
                }
            },
        ),
        ("Ring gap", units.length.text(pump.ring_gap)),
        ("Surface roughness", units.length.text(pump.roughness)),
        (
            "Casing throat area",
            pump.throat_area.map_or_else(
                || "assumed to suit the impeller".to_owned(),
                |area| format!("{} mm²", number(area)),
            ),
        ),
    ]);
    table(out, &["Setting", "Value"], &list);
}

/// A pump study's results in the report, from the results themselves.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let Ok(r) = serde_json::from_value::<PumpResults>(results.clone()) else {
        return;
    };
    let with = |value: f64, unit: &str| format!("{} {unit}", number(value));
    let range =
        |low: f64, high: f64, unit: &str| format!("{} to {} {unit}", number(low), number(high));
    out.push_str("<h3>Best point</h3>\n");
    let best = &r.best;
    table(
        out,
        &["Value", "At the best point"],
        &rows([
            ("Flow", with(best.flow, "m³/h")),
            ("Its range", range(best.flow_low, best.flow_high, "m³/h")),
            ("Head", with(best.head, "m")),
            ("Pressure rise", with(best.pressure_rise, "bar")),
            ("Shaft power", with(best.shaft_power, "W")),
            ("Torque", with(best.torque, "N·m")),
            ("Efficiency", with(best.efficiency, "%")),
            ("NPSH needed", range(r.npsh.low, r.npsh.high, "m")),
            ("Specific speed", number(best.specific_speed)),
            (
                "Casing throat area",
                format!(
                    "{} mm² ({})",
                    number(r.casing.throat_area),
                    match r.casing.from {
                        CasingSource::Assumed => "assumed",
                        CasingSource::Given => "given",
                    }
                ),
            ),
        ]),
    );
    notes_html(out, "warning", &r.warnings);

    out.push_str("<h3>Impeller</h3>\n");
    let i = &r.impeller;
    let edge = |edge: &EdgeNumbers| {
        format!(
            "diameter {}, width {}, blade angle {}°, blade thickness {}",
            units.length.text(edge.diameter),
            units.length.text(edge.width),
            number(edge.angle),
            units.length.text(edge.thickness)
        )
    };
    table(
        out,
        &["Value", "Read off the bodies"],
        &rows([
            ("Blades", i.blades.to_string()),
            (
                "Turns, seen from the suction side",
                match i.rotation {
                    Some(Rotation::Clockwise) => "clockwise",
                    Some(Rotation::Counterclockwise) => "counterclockwise",
                    None => "not told by the blades",
                }
                .to_owned(),
            ),
            (
                "Shroud",
                match i.shroud {
                    Shroud::Closed => "yes",
                    Shroud::Open => "no",
                }
                .to_owned(),
            ),
            ("Inlet", edge(&i.inlet)),
            ("Outlet", edge(&i.outlet)),
            ("Suction opening", units.length.text(i.eye_diameter)),
            ("Hub", units.length.text(i.hub_diameter)),
            ("Wear ring", units.length.text(i.ring_diameter)),
        ]),
    );
    notes_html(out, "note", &i.notes);

    out.push_str("<h3>Losses at the best point</h3>\n");
    let losses = &r.losses;
    table(
        out,
        &["Value", "At the best point"],
        &rows([
            ("Head the blades give", with(losses.blade_head, "m")),
            (
                "Friction in the impeller",
                with(losses.impeller_friction, "m"),
            ),
            ("Incidence at the inlet", with(losses.incidence, "m")),
            ("Mixing at the outlet", with(losses.mixing, "m")),
            ("Volute", with(losses.volute, "m")),
            ("Discharge nozzle", with(losses.nozzle, "m")),
            (
                "Leakage through the wear ring",
                with(losses.leakage, "m³/h"),
            ),
            (
                "Disk friction, seals and bearings",
                with(losses.disk_friction, "W"),
            ),
        ]),
    );

    out.push_str("<h3>Curves</h3>\n");
    let curve: Vec<Vec<String>> = r
        .curve
        .iter()
        // Every fifth of the 31 points: from half to 1.25 times the best
        // flow, itself among them.
        .step_by(5)
        .map(|p| {
            vec![
                number(p.flow),
                number(p.head),
                number(p.shaft_power),
                number(p.efficiency),
                format!("{} to {}", number(p.npsh_low), number(p.npsh_high)),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Flow, m³/h",
            "Head, m",
            "Shaft power, W",
            "Efficiency, %",
            "NPSH needed, m",
        ],
        &curve,
    );
    let limits: Vec<String> = LIMITS.iter().map(|l| (*l).to_owned()).collect();
    out.push_str("<h3>Limits</h3>\n");
    notes_html(out, "note", &limits);
}

fn notes_html(out: &mut String, class: &str, notes: &[String]) {
    for note in notes {
        out.push_str(&format!("<p class=\"{class}\">{}</p>\n", escape(note)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation_report::ReportUnits;

    fn results() -> Value {
        let edge = json!({"diameter": 50.8, "width": 16, "angle": 25, "thickness": 5});
        let flow = json!({
            "at": [31, 0, 8], "blade_speed": 9.6, "blade_angle": 25, "relative_speed": 10.4,
            "relative_angle": 23, "relative": [4, 9.6, 0], "absolute_speed": 4,
            "absolute_angle": 90, "absolute": [4, 0, 0]
        });
        let row = |flow: f64| {
            json!({"flow": flow, "head": 55, "shaft_power": 8600, "efficiency": 54,
                   "npsh_low": 1, "npsh_high": 2})
        };
        let curve: Vec<Value> = (0..31).map(|i| row(100.0 + f64::from(i))).collect();
        json!({
            "key": "0a1b", "rotation_speed": 2950, "density": 0.998, "viscosity": 1,
            "impeller": {
                "axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]}, "suction": [0, 0, 1],
                "blades": 5, "rotation": "clockwise", "shroud": "open", "inlet": edge,
                "outlet": edge, "inlet_edge": [50, 51], "blade_length": 160,
                "eye_diameter": 63, "hub_diameter": 0, "ring_diameter": 75,
                "notes": ["A note <1>."]
            },
            "best": {"flow": 31.2, "flow_low": 27.9, "flow_high": 34.6, "head": 55.85,
                     "pressure_rise": 5.47, "shaft_power": 8628, "efficiency": 54.9,
                     "torque": 27.9, "specific_speed": 13.4},
            "npsh": {"low": 1.05, "high": 2.14},
            "losses": {"blade_head": 80, "impeller_friction": 5, "incidence": 0.1, "mixing": 1,
                       "volute": 3, "nozzle": 4, "leakage": 3, "disk_friction": 1200},
            "inlet": flow, "outlet": flow, "slip_factor": 0.7,
            "casing": {"from": "given", "throat_area": 642},
            "curve": curve, "warnings": ["A warning."]
        })
    }

    /// What `simulation_results` adds does not keep the report from reading
    /// the results; lengths are in the report's unit, the notes are escaped
    /// and the curve has every fifth row.
    #[test]
    fn the_report_shows_the_results() {
        let read: PumpResults = serde_json::from_value(results()).expect("the results' form");
        let mut answer = results_value(&read);
        answer["study"] = json!("Pump1");
        let mut out = String::new();
        results_html(&mut out, &answer, &Units::of(ReportUnits::Inch));
        for part in [
            "<td>31.2 m³/h</td>",
            "<td>27.9 to 34.6 m³/h</td>",
            "<td>642 mm² (given)</td>",
            "diameter 2 in,",
            "<p class=\"warning\">A warning.</p>",
            "<p class=\"note\">A note &lt;1&gt;.</p>",
            "<td>130</td>",
        ] {
            assert!(out.contains(part), "{part} is not in {out}");
        }
        assert!(!out.contains("<td>101</td>"));
        assert!(out.contains(&escape(LIMITS[0])));
    }
}
