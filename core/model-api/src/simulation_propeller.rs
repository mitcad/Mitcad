// SPDX-License-Identifier: MIT
//! Propeller studies in the API (mitcad#6074): the `simulation_blade`
//! query (the blades found on the study's bodies), what
//! `simulation_results`, `simulation_field` and `solve_simulation_study`
//! answer for a study of this kind, and its part of the report. See
//! `reference/simulation.md`, "Simulation: propeller performance".
//!
//! The results are in SI units (N, N·m, W, m/s), lengths on the propeller
//! in the design's millimeters.

use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation_fan as fan;
use super::simulation_report::{Units, escape, number, table};
use super::simulation_wind_turbine as wind_turbine;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::fan::StudyFan;
use mitcad_model::simulation::propeller::{LIMITS, PropellerResults, StudyPropeller};
use mitcad_model::simulation::rotor_study::RotorStudy;
use mitcad_model::simulation::wind_turbine::StudyWindTurbine;
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::{Document, PreparedRotor};
use mitcad_vec3::Vec3;

/// Millimeters in a meter.
pub(super) const MM: f64 = 1000.0;

pub(super) fn rotation(clockwise: bool) -> &'static str {
    if clockwise {
        "clockwise"
    } else {
        "counterclockwise"
    }
}

/// Whether a study is calculated here.
pub(super) fn is_propeller<K: Kernel>(doc: &Document<K>, name: &str) -> Result<bool, ApiError> {
    Ok(doc.simulation_study(name)?.kind == StudyKind::Propeller)
}

/// The `simulation_blade` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BladeQuery {
    study: String,
    /// For a wind turbine study: read with these values in place of its own.
    #[serde(default)]
    wind_turbine: Option<StudyWindTurbine>,
}

/// The `simulation_blade` query: the blades found on a propeller study's
/// bodies, before any solve: `blades` (their count), `diameter` and
/// `blade_start` (mm), `rotation` (`clockwise` or `counterclockwise` seen
/// from behind, looking the way it pulls), the `axis` it turns about and
/// the unit `thrust_direction`, `stations` (by rising `radius`, mm:
/// `chord` mm, `twist` degrees to the plane of rotation, `thickness` and
/// `camber` as shares of the chord, `zero_lift` degrees, `outline` as
/// x, y pairs with the chord from 0 to 1, `section` as those points on the
/// first blade, mm in the design's coordinates) and `notes`, what the user
/// should check, in words. A wind turbine study's differs in what
/// [`wind_turbine::blade_json`] says.
pub(super) fn blade_json<K: Kernel>(
    doc: &Document<K>,
    query: &BladeQuery,
) -> Result<Value, ApiError> {
    if wind_turbine::is_wind_turbine(doc, &query.study)? {
        return wind_turbine::blade_json(doc, &query.study, query.wind_turbine.as_ref());
    }
    if query.wind_turbine.is_some() {
        return Err(ApiError(format!(
            "{}: only a wind turbine study takes a wind turbine's operating point",
            query.study
        )));
    }
    let blades = doc.simulation_blade(&query.study)?;
    let stations: Vec<Value> = blades
        .stations
        .iter()
        .map(|station| {
            json!({
                "radius": station.radius,
                "chord": station.chord,
                "twist": station.twist.to_degrees(),
                "thickness": station.outline.thickness(),
                "camber": station.outline.camber(),
                "zero_lift": station.outline.zero_lift().to_degrees(),
                "outline": station.outline.points(),
                "section": blades.section_on_blade(0, station),
            })
        })
        .collect();
    Ok(json!({
        "study": query.study,
        "blades": blades.azimuths.len(),
        "diameter": 2.0 * blades.radius,
        "blade_start": blades.blade_start,
        "rotation": rotation(blades.clockwise()),
        "axis": {"origin": blades.axis.origin, "direction": blades.axis.direction},
        "thrust_direction": blades.thrust_direction,
        "stations": stations,
        "notes": blades.notes,
    }))
}

/// A propeller study's results without the study's name.
fn summary(results: &PropellerResults) -> Value {
    let performance = &results.performance;
    let shape = &results.shape;
    let stations: Vec<Value> = performance
        .rings
        .iter()
        .map(|ring| {
            json!({
                "radius": MM * ring.radius(),
                "from": MM * ring.from,
                "to": MM * ring.to,
                "thrust_per_length": ring.axial,
                "drag_per_length": ring.tangential,
                "angle_of_attack": ring.attack.to_degrees(),
                "reynolds": ring.reynolds,
                "stalled": ring.stalled,
            })
        })
        .collect();
    let curve: Vec<Value> = results
        .sweep
        .points
        .iter()
        .map(|point| {
            json!({
                "flight_speed": point.speed,
                "advance_ratio": point.advance_ratio,
                "thrust": point.thrust,
                "torque": point.torque,
                "power": point.power,
                "ct": point.ct,
                "cp": point.cp,
                "efficiency": point.efficiency,
            })
        })
        .collect();
    let operation = &performance.operation;
    json!({
        "analysis": "propeller",
        "rotation_speed": operation.rotation * 30.0 / std::f64::consts::PI,
        "flight_speed": operation.speed,
        "air": {
            "density": operation.air.density,
            "viscosity": operation.air.viscosity,
            "speed_of_sound": operation.air.sound,
        },
        "thrust": performance.thrust,
        "torque": performance.torque,
        "power": performance.power,
        "efficiency": performance.efficiency,
        "figure_of_merit": performance.figure_of_merit,
        "ct": performance.ct,
        "cp": performance.cp,
        "advance_ratio": performance.advance_ratio,
        "tip_mach": performance.tip_mach,
        "reynolds": performance.reynolds,
        "stalled": performance.stalled,
        "blades": shape.blades,
        "diameter": 2.0 * shape.radius,
        "blade_start": shape.blade_start,
        "rotation": rotation(shape.clockwise),
        "axis": {"origin": shape.axis.origin, "direction": shape.axis.direction},
        "thrust_direction": shape.thrust_direction,
        "stations": stations,
        "curve": curve,
        "end_speed": results.sweep.end,
        "notes": shape.notes,
        "warnings": results.warnings,
        "limits": LIMITS,
    })
}

/// A solved propeller study's row in `simulation_studies`: its thrust,
/// torque and shaft power, `current` false when the design or the study
/// changed since.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Option<Value> {
    let results = doc.propeller_results(&study.name)?;
    let performance = &results.performance;
    Some(json!({
        "thrust": performance.thrust,
        "torque": performance.torque,
        "power": performance.power,
        "current": doc.simulation_key(&study.name).is_ok_and(|key| key == results.key),
    }))
}

/// `simulation_results` of a propeller study. It has no load cases and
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
            "{study} has nothing to probe: a propeller study does not solve its bodies' inside"
        )));
    }
    let folder = cache.map(ResultsFolder::new);
    let current = doc
        .current_propeller_results(study, folder.as_ref())?
        .is_some();
    let Some(results) = doc.propeller_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mut answer = summary(&results);
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(current);
    Ok(answer)
}

/// What `simulation_field` colors a propeller by, along the blades.
#[derive(Clone, Copy)]
enum AlongBlade {
    Thrust,
    Attack,
}

/// `simulation_field` of a propeller study: its bodies as they are, colored
/// by `thrust_per_length` (N/m of one blade, the default) or
/// `angle_of_attack` (degrees); 0 in the hub.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    quantity: Option<&str>,
) -> Result<Value, ApiError> {
    let name = quantity.unwrap_or("thrust_per_length");
    let (shown, unit) = match name {
        "thrust_per_length" => (AlongBlade::Thrust, "N/m"),
        "angle_of_attack" => (AlongBlade::Attack, "°"),
        _ => {
            return Err(ApiError(format!(
                "unknown quantity “{name}” (thrust_per_length or angle_of_attack)"
            )));
        }
    };
    let Some(results) = doc.propeller_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let current = results.key == doc.simulation_key(study)?;
    let view = doc.propeller_view(study)?;
    let values: Vec<f64> = view
        .0
        .iter()
        .map(|&place| match (results.ring_at(place), shown) {
            (Some(ring), AlongBlade::Thrust) => ring.axial,
            (Some(ring), AlongBlade::Attack) => ring.attack.to_degrees(),
            (None, _) => 0.0,
        })
        .collect();
    Ok(colored(study, current, (name, unit), &view, values))
}

/// The answer of `simulation_field` for bodies' points and triangles with a
/// value at each point: `(quantity, unit)`.
pub(super) fn colored(
    study: &str,
    current: bool,
    (name, unit): (&str, &str),
    (places, triangles): &(Vec<Vec3>, Vec<[u32; 3]>),
    values: Vec<f64>,
) -> Value {
    let (min_at, max_at) = super::simulation::extremes(places, &values);
    let points: Vec<f64> = places.iter().flatten().copied().collect();
    let flat: Vec<u32> = triangles.iter().flatten().copied().collect();
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    json!({
        "study": study,
        "solved": true,
        "current": current,
        "load_case": Value::Null,
        "quantity": name,
        "unit": unit,
        "scale": 0.0,
        "min": least,
        "max": most,
        "min_at": min_at,
        "max_at": max_at,
        "points": points,
        "values": values,
        "triangles": flat,
        "section": Value::Null,
        "probes": [],
        "iso": [],
        "outline": [],
    })
}

/// The solve of a study of one kind, and what its results answer.
pub(super) struct RotorSolve<S: RotorStudy> {
    prepared: PreparedRotor<S>,
    summary: fn(&S::Results) -> Value,
}

/// A propeller, a wind turbine or a fan study's solve prepared on the
/// document's thread.
pub(super) enum PropellerSolve {
    Propeller(RotorSolve<StudyPropeller>),
    WindTurbine(RotorSolve<StudyWindTurbine>),
    Fan(RotorSolve<StudyFan>),
}

impl PropellerSolve {
    /// Whether a study is solved here.
    pub(super) fn solves<K: Kernel>(doc: &Document<K>, name: &str) -> Result<bool, ApiError> {
        Ok(is_propeller(doc, name)?
            || wind_turbine::is_wind_turbine(doc, name)?
            || fan::is_fan(doc, name)?)
    }

    pub(super) fn prepare<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        folder: Option<&ResultsFolder>,
        vtk: bool,
    ) -> Result<Self, ApiError> {
        if wind_turbine::is_wind_turbine(doc, name)? {
            if vtk {
                return Err(ApiError(format!(
                    "{name} has no mesh to write to a VTK file: a wind turbine study is calculated without one"
                )));
            }
            return Ok(Self::WindTurbine(RotorSolve {
                prepared: doc.prepare_wind_turbine_solve(name, folder)?,
                summary: wind_turbine::summary,
            }));
        }
        if fan::is_fan(doc, name)? {
            if vtk {
                return Err(ApiError(format!(
                    "{name} has no mesh to write to a VTK file: a fan study is calculated without one"
                )));
            }
            return Ok(Self::Fan(RotorSolve {
                prepared: doc.prepare_fan_solve(name, folder)?,
                summary: fan::summary,
            }));
        }
        if vtk {
            return Err(ApiError(format!(
                "{name} has no mesh to write to a VTK file: a propeller study is calculated without one"
            )));
        }
        Ok(Self::Propeller(RotorSolve {
            prepared: doc.prepare_propeller_solve(name, folder)?,
            summary,
        }))
    }

    /// The answer of `solve_simulation_study` without the study's name.
    pub(super) fn run(&self) -> Result<Value, ApiError> {
        match self {
            Self::Propeller(solve) => solve.run(),
            Self::WindTurbine(solve) => solve.run(),
            Self::Fan(solve) => solve.run(),
        }
    }

    pub(super) fn cancel(&self) {
        match self {
            Self::Propeller(solve) => solve.cancel(),
            Self::WindTurbine(solve) => solve.cancel(),
            Self::Fan(solve) => solve.cancel(),
        }
    }

    pub(super) fn progress(&self) -> Value {
        match self {
            Self::Propeller(solve) => solve.progress(),
            Self::WindTurbine(solve) => solve.progress(),
            Self::Fan(solve) => solve.progress(),
        }
    }
}

impl<S: RotorStudy> RotorSolve<S> {
    fn run(&self) -> Result<Value, ApiError> {
        let solved;
        let report = match &self.prepared {
            PreparedRotor::Current(report) => report,
            PreparedRotor::Job(job) => {
                solved = job.run().map_err(ApiError)?;
                &solved
            }
        };
        let mut answer = (self.summary)(&report.results);
        answer["from_cache"] = json!(report.from_cache);
        if let Some(file) = &report.file {
            answer["file"] = json!(file.to_string_lossy());
        }
        Ok(answer)
    }

    fn cancel(&self) {
        if let PreparedRotor::Job(job) = &self.prepared {
            job.cancel();
        }
    }

    /// The stage is `solve` from the start to the end.
    fn progress(&self) -> Value {
        match &self.prepared {
            PreparedRotor::Current(_) => json!({"stage": Value::Null, "fraction": 1.0}),
            PreparedRotor::Job(job) => {
                let fraction = job.progress();
                json!({"stage": fraction.map(|_| "solve"), "fraction": fraction.unwrap_or(0.0)})
            }
        }
    }
}

/// The report's set-up of a propeller study: its operating point.
pub(super) fn setup_html(out: &mut String, study: &SimulationStudy, units: &Units) {
    let values = &study.propeller;
    let mut rows = vec![
        vec![
            "Rotation speed".to_owned(),
            format!("{} rpm", number(values.rotation_speed)),
        ],
        vec![
            "Flight speed".to_owned(),
            if values.flight_speed > 0.0 {
                format!("{} m/s", number(values.flight_speed))
            } else {
                "standing still".to_owned()
            },
        ],
        vec![
            "Height above the sea".to_owned(),
            format!("{} m", number(values.height)),
        ],
        vec![
            "Air temperature".to_owned(),
            format!("{} °C", number(values.temperature)),
        ],
    ];
    if let Some(start) = values.blade_start {
        rows.push(vec![
            "Blades begin".to_owned(),
            format!("{} from the axis", units.length.text(start)),
        ]);
    }
    if values.reverse {
        rows.push(vec![
            "Direction of rotation".to_owned(),
            "reversed".to_owned(),
        ]);
    }
    out.push_str("<h3>Operating point</h3>\n");
    table(out, &["Setting", "Value"], &rows);
}

/// The report's results of a propeller study, from its
/// `simulation_results`.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let of = |key: &str| results[key].as_f64();
    let shown = |value: Option<f64>, unit: &str| {
        value.map_or_else(
            || "–".to_owned(),
            |v| format!("{} {unit}", number(v)).trim_end().to_owned(),
        )
    };
    let force = |value: Option<f64>| value.map_or_else(|| "–".to_owned(), |v| units.force.text(v));
    // N·mm, as the report's moments are.
    let moment =
        |value: Option<f64>| value.map_or_else(|| "–".to_owned(), |v| units.moment.text(MM * v));
    let percent = |value: Option<f64>| shown(value.map(|v| 100.0 * v), "%");
    let length =
        |value: Option<f64>| value.map_or_else(|| "–".to_owned(), |v| units.length.text(v));
    let mut rows: Vec<Vec<String>> = [
        ("Thrust", force(of("thrust"))),
        ("Torque", moment(of("torque"))),
        ("Shaft power", shown(of("power"), "W")),
    ]
    .map(|(name, value)| vec![name.to_owned(), value])
    .to_vec();
    rows.push(if of("efficiency").is_some() {
        vec!["Efficiency".to_owned(), percent(of("efficiency"))]
    } else {
        vec![
            "Figure of merit".to_owned(),
            shown(of("figure_of_merit"), ""),
        ]
    });
    for (name, value) in [
        ("Thrust coefficient", shown(of("ct"), "")),
        ("Power coefficient", shown(of("cp"), "")),
        ("Advance ratio", shown(of("advance_ratio"), "")),
        ("Blade tip Mach number", shown(of("tip_mach"), "")),
        (
            "Reynolds number at 75 % of the radius",
            shown(of("reynolds"), ""),
        ),
        ("Blades", shown(of("blades"), "")),
        ("Diameter", length(of("diameter"))),
        ("Speed where the thrust ends", shown(of("end_speed"), "m/s")),
    ] {
        rows.push(vec![name.to_owned(), value]);
    }
    out.push_str("<h3>Performance</h3>\n");
    table(out, &["Value", "Result"], &rows);
    for warning in results["warnings"].as_array().into_iter().flatten() {
        let _ = writeln!(
            out,
            "<p class=\"warning\">{}</p>",
            escape(warning.as_str().unwrap_or_default())
        );
    }
    out.push_str("<h3>Over the flight speed</h3>\n");
    let curve: Vec<Vec<String>> = results["curve"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            vec![
                shown(row["flight_speed"].as_f64(), "m/s"),
                force(row["thrust"].as_f64()),
                moment(row["torque"].as_f64()),
                shown(row["power"].as_f64(), "W"),
                percent(row["efficiency"].as_f64()),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Flight speed",
            "Thrust",
            "Torque",
            "Shaft power",
            "Efficiency",
        ],
        &curve,
    );
    out.push_str("<h3>Limits</h3>\n");
    for limit in results["limits"].as_array().into_iter().flatten() {
        let _ = writeln!(
            out,
            "<p class=\"note\">{}</p>",
            escape(limit.as_str().unwrap_or_default())
        );
    }
}
