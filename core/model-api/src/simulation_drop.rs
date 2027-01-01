// SPDX-License-Identifier: MIT
//! The answers of a drop study (mitcad#6432): what happened to each body,
//! the forces, decelerations and energies over time, the bodies at a chosen
//! moment, how long a solve takes before it starts, and its rows in the
//! report. Times are in seconds, forces in N, masses in kg, energies in J and
//! decelerations in g.

use std::fmt::Write as _;

use serde_json::{Value, json};

use mitcad_fea::impact::{Energies, Peak};
use mitcad_fea::probe::{Location, node_value_at};
use mitcad_fea::store::StoredResults;
use mitcad_fea::{ImpactResults, StaticResult, SymTensor};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::drop::{DEFAULT_FRICTION, highest_stresses, warnings};
use mitcad_model::simulation::{STANDARD_GRAVITY, SimulationStudy, StudyKind};

use super::ApiError;
use super::simulation_report::{ReportSetup, Unit, Units, escape, number, table};
use super::simulation_safety::Placed;

/// The quantity of `simulation_field` that shows the shape the bodies are
/// left with.
pub(super) const PERMANENT: &str = "permanent_displacement";

/// The solver's tonnes in kg.
const MASS_TO_KG: f64 = 1e3;
/// The solver's N·mm in J.
const ENERGY_TO_J: f64 = 1e-3;

/// The names of the energies in the answers, in the order of
/// [`Energies::values`].
const ENERGIES: [&str; 9] = [
    "motion",
    "elastic",
    "plastic",
    "wave_damping",
    "floor",
    "friction",
    "contact",
    "gravity",
    "missing",
];

/// Whether a study is a drop study.
pub(super) fn is_drop(study: &SimulationStudy) -> bool {
    study.kind == StudyKind::Drop
}

/// Refuses a time a drop study cannot have, before it is solved.
pub(super) fn check_time(study: &SimulationStudy, time: f64) -> Result<(), ApiError> {
    let end = study.drop.time.unwrap_or(f64::INFINITY);
    if time.is_finite() && (0.0..=end).contains(&time) {
        Ok(())
    } else {
        Err(ApiError(format!(
            "the time must be from 0 to the end of {}",
            study.name
        )))
    }
}

/// The time kept that is shown for `time`: the nearest.
pub(super) fn shown_time(impact: &ImpactResults, study: &str, time: f64) -> Result<f64, ApiError> {
    if !(0.0..=impact.end).contains(&time) {
        return Err(ApiError(format!(
            "{study} is solved from 0 to {} s: choose a time between them",
            impact.end
        )));
    }
    impact
        .nearest(time)
        .map(|frame| frame.time)
        .ok_or_else(|| ApiError(format!("{study} has no results")))
}

/// The bodies at the kept moment nearest `time`, as a load case.
pub(super) fn moment(
    results: &StoredResults,
    study: &str,
    time: f64,
) -> Result<Option<(StaticResult, f64)>, ApiError> {
    let Some(impact) = &results.impact else {
        return Ok(None);
    };
    let time = shown_time(impact, study, time)?;
    Ok(impact
        .case_at(&results.mesh, time, "Moment")
        .map(|case| (case, time)))
}

/// The shape the bodies are left with, as a load case.
pub(super) fn permanent_case(
    results: &StoredResults,
    study: &str,
) -> Result<StaticResult, ApiError> {
    let impact = results.impact.as_ref().ok_or_else(|| {
        ApiError(format!(
            "{study} has no permanent displacement: it is not a drop test"
        ))
    })?;
    let mut case = results
        .solution
        .cases
        .last()
        .cloned()
        .ok_or_else(|| ApiError(format!("{study} has no results")))?;
    case.displacement = if impact.permanent.is_empty() {
        vec![[0.0; 3]; results.mesh.nodes.len()]
    } else {
        impact.permanent.iter().map(|u| u.map(f64::from)).collect()
    };
    Ok(case)
}

fn peak(value: &Peak, scale: f64) -> Value {
    if value.value > 0.0 {
        json!({"value": scale * value.value, "time": value.time})
    } else {
        Value::Null
    }
}

/// The largest displacement of the moments kept, mm, and when it is; null
/// when nothing moves.
fn largest_displacement(impact: &ImpactResults) -> Value {
    let mut largest = Peak::default();
    for frame in &impact.frames {
        for u in &frame.displacement {
            let moved = u.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
            if moved > largest.value {
                largest = Peak {
                    value: moved,
                    time: frame.time,
                };
            }
        }
    }
    peak(&largest, 1.0)
}

/// By when each body has yielded: the first moment kept at which it has a
/// plastic strain; none for one that has not.
fn yielded_by(impact: &ImpactResults, body_of_node: &[usize]) -> Vec<Option<f64>> {
    let mut by = vec![None; impact.bodies.len()];
    for frame in &impact.frames {
        for (strain, body) in frame.plastic.iter().zip(body_of_node) {
            if *strain > 0.0
                && let Some(found @ None) = by.get_mut(*body)
            {
                *found = Some(frame.time);
            }
        }
    }
    by
}

fn energies_json(energies: &Energies) -> Value {
    ENERGIES
        .iter()
        .zip(energies.values())
        .map(|(name, value)| ((*name).to_owned(), json!(ENERGY_TO_J * value)))
        .collect::<serde_json::Map<String, Value>>()
        .into()
}

/// Puts a drop study's results into the summary `answer`.
pub(super) fn add_summary(
    answer: &mut Value,
    results: &StoredResults,
    impact: &ImpactResults,
    placed: &Placed,
) {
    let mesh = &results.mesh;
    let node = |index: usize| mesh.nodes.get(index).copied();
    let strengths: Vec<[Option<f64>; 2]> = placed
        .solids
        .iter()
        .map(|strength| [strength.yields, strength.tensile])
        .collect();
    let highest = highest_stresses(results);
    let bodies_of = mesh.node_bodies();
    let yielded = yielded_by(impact, &bodies_of);
    let bodies: Vec<Value> = results
        .bodies
        .iter()
        .zip(&impact.bodies)
        .enumerate()
        .map(|(index, (name, body))| {
            let [yields, tensile] = strengths.get(index).copied().unwrap_or_default();
            let stress = highest.get(index).copied().flatten();
            let passes = |limit: Option<f64>| Some(stress?.value > limit?);
            json!({
                "name": name,
                "mass": MASS_TO_KG * body.mass,
                "elastic": !body.yields,
                "breaks": body.breaks,
                "follows_strain_rate": body.follows_speed,
                "highest_stress": stress.map(|s| json!({
                    "value": s.value, "at": s.at, "time": s.time,
                })),
                "yield_strength": yields,
                "tensile_strength": tensile,
                "passes_yield_strength": passes(yields),
                "passes_tensile_strength": passes(tensile),
                "plastic_strain": (body.plastic > 0.0).then(|| json!({
                    "value": body.plastic, "at": node(body.plastic_node),
                })),
                "yielded_by": yielded.get(index).copied().flatten(),
                "permanent_displacement": (body.permanent > 0.0).then(|| json!({
                    "value": body.permanent, "at": node(body.permanent_node),
                })),
                "deceleration": peak(&body.acceleration, 1.0 / STANDARD_GRAVITY),
                "broken_elements": body.broken,
            })
        })
        .collect();
    let history = &impact.history;
    let count = results.bodies.len();
    let decelerations: Vec<Value> = results
        .bodies
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let values: Vec<f64> = history
                .accelerations
                .iter()
                .skip(index)
                .step_by(count.max(1))
                .map(|a| a / STANDARD_GRAVITY)
                .collect();
            json!({"name": name, "values": values})
        })
        .collect();
    let energies: serde_json::Map<String, Value> = ENERGIES
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let values: Vec<f64> = history
                .energies
                .iter()
                .map(|e| ENERGY_TO_J * e.values()[k])
                .collect();
            ((*name).to_owned(), json!(values))
        })
        .collect();
    let times: Vec<f64> = impact.frames.iter().map(|frame| frame.time).collect();
    answer["analysis"] = json!("drop");
    answer["solver"]["method"] = json!("explicit");
    answer["units"]["time"] = json!("s");
    answer["units"]["mass"] = json!("kg");
    answer["units"]["energy"] = json!("J");
    answer["units"]["deceleration"] = json!("g");
    answer["drop"] = json!({
        "end": impact.end,
        "planned": impact.planned,
        "automatic": impact.automatic,
        "touching_at_end": impact.touching,
        "touched": impact.touched,
        "steps": impact.steps,
        "shortest_step": impact.shortest_step,
        "linear_elements": impact.elements,
        "straightened": impact.straightened,
        "estimated_seconds": impact.estimated_seconds,
        "seconds": impact.seconds,
        "mass": MASS_TO_KG * impact.mass,
        "added_mass": MASS_TO_KG * impact.added_mass,
        "highest_stress": {
            "value": impact.highest.value,
            "at": node(impact.highest_node),
            "body": bodies_of
                .get(impact.highest_node)
                .and_then(|body| results.bodies.get(*body)),
            "time": impact.highest.time,
        },
        "largest_displacement": largest_displacement(impact),
        "bodies": bodies,
        "floor_force": peak(&impact.floor_force, 1.0),
        "ball_force": peak(&impact.ball_force, 1.0),
        "energies": energies_json(&impact.energies()),
        "energy_error": impact.energy_error(),
        "times": times,
        "curves": {
            "times": history.times,
            "floor_force": history.floor,
            "ball_force": history.ball,
            "support_force": history.supports,
            "decelerations": decelerations,
            "energies": energies,
        },
    });
    if let Some(list) = answer["warnings"].as_array_mut() {
        list.extend(warnings(results, &strengths).into_iter().map(Value::from));
    }
}

/// The bodies in brief at the kept moment nearest `time`.
pub(super) fn moment_json(
    results: &StoredResults,
    study: &str,
    time: f64,
) -> Result<Value, ApiError> {
    let Some((case, time)) = moment(results, study, time)? else {
        return Ok(Value::Null);
    };
    let node = |index: usize| results.mesh.nodes.get(index).copied();
    let (moved, displacement) = case.max_displacement();
    let (stressed, von_mises) = case.max_von_mises(&results.mesh);
    Ok(json!({
        "time": time,
        "max_displacement": {"value": displacement, "at": node(moved)},
        "max_von_mises": {"value": von_mises, "at": node(stressed)},
    }))
}

/// A probed point's curve: how far it has moved, its von Mises stress and
/// its plastic strain at each kept moment.
pub(super) fn curve_json(
    results: &StoredResults,
    impact: &ImpactResults,
    location: Location,
) -> Value {
    let mesh = &results.mesh;
    let points: Vec<Value> = impact
        .frames
        .iter()
        .map(|frame| {
            let at = |values: Vec<f64>| node_value_at(mesh, &values, location);
            let moved = [0, 1, 2].map(|k| {
                at(frame.displacement.iter().map(|u| f64::from(u[k])).collect()).unwrap_or(0.0)
            });
            let stress = frame
                .stress
                .iter()
                .map(|s| SymTensor(s.map(f64::from)).von_mises())
                .collect();
            let plastic = frame
                .plastic
                .iter()
                .map(|p| f64::from(*p))
                .collect::<Vec<_>>();
            json!({
                "time": frame.time,
                "displacement": moved,
                "von_mises": at(stress),
                "plastic_strain": if plastic.is_empty() { None } else { at(plastic) },
            })
        })
        .collect();
    json!(points)
}

/// The laws of a drop study's bodies with their names, for
/// `simulation_studies`.
pub(super) fn laws_json<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Value {
    let rows: Vec<Value> = study
        .bodies
        .iter()
        .zip(doc.simulation_drop_laws(study))
        .map(|(body, law)| {
            let mut row = json!(law);
            row["name"] = json!(doc.simulation_body_label(study, body));
            row
        })
        .collect();
    json!(rows)
}

/// How long a solve takes, for `simulation_mesh_estimate`; null for another
/// study.
pub(super) fn estimate_json(estimate: Option<&mitcad_fea::impact::Estimate>) -> Value {
    estimate.map_or(Value::Null, |e| {
        json!({
            "end": e.end,
            "automatic": e.automatic,
            "step": e.step,
            "steps": e.steps.round() as u64,
            "linear_elements": e.elements.round() as u64,
            "seconds": e.seconds,
            "in_words": forecast_words(e),
        })
    })
}

/// A time of the clock in words: "less than a second", "40 s", "12 min",
/// "3.5 h".
fn clock_words(seconds: f64) -> String {
    if seconds < 1.0 {
        "less than a second".to_owned()
    } else if seconds < 120.0 {
        format!("{seconds:.0} s")
    } else if seconds < 7200.0 {
        format!("{:.0} min", seconds / 60.0)
    } else {
        format!("{:.1} h", seconds / 3600.0)
    }
}

/// A forecast in words: "40 s" for a time that is given, and "up to about 40 s,
/// if the whole planned time is solved" for one that is found, as the solve
/// ends when the impact is over (mitcad#8063).
fn forecast_words(estimate: &mitcad_fea::impact::Estimate) -> String {
    let clock = clock_words(estimate.seconds);
    if !estimate.automatic {
        return clock;
    }
    let up_to = if estimate.seconds < 1.0 {
        ""
    } else {
        "up to about "
    };
    format!("{up_to}{clock}, if the whole planned time is solved")
}

/// A moment of an impact in words, in ms.
fn moment_words(seconds: f64) -> String {
    format!("{} ms", number(1000.0 * seconds))
}

/// The units of an impact beside the report's own.
struct ImpactUnits {
    speed: Unit,
    mass: Unit,
    energy: Unit,
}

impl ImpactUnits {
    /// Of values in m/s, kg and J.
    fn of(units: &Units) -> Self {
        let unit = |metric: &'static str, inch: &'static str, size: f64| {
            if units.length.name == "in" {
                Unit { name: inch, size }
            } else {
                Unit {
                    name: metric,
                    size: 1.0,
                }
            }
        };
        Self {
            speed: unit("m/s", "ft/s", 0.3048),
            mass: unit("kg", "lb", 0.453_592_37),
            energy: unit("J", "ft·lbf", 1.355_817_948_331_4),
        }
    }
}

/// The report's set-up of the fall or the knock.
pub(super) fn setup_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let study = &setup.study;
    if !is_drop(study) {
        return;
    }
    let drop = &study.drop;
    let own = ImpactUnits::of(units);
    let mut rows = vec![vec![
        "What moves".to_owned(),
        if drop.ball.is_some() {
            "a hard ball strikes the bodies"
        } else {
            "the bodies fall on a hard floor"
        }
        .to_owned(),
    ]];
    if let Some(height) = drop.height {
        rows.push(vec!["Height".to_owned(), units.length.text(height)]);
    }
    if let Some(speed) = drop.impact_speed() {
        rows.push(vec![
            "Speed at the impact".to_owned(),
            own.speed.text(speed),
        ]);
    }
    if let Some(ball) = &drop.ball {
        rows.push(vec![
            "Mass of the ball".to_owned(),
            own.mass.text(ball.mass),
        ]);
        rows.push(vec![
            "Diameter of the ball".to_owned(),
            units.length.text(2.0 * ball.radius()),
        ]);
    }
    if drop.has_floor() {
        rows.push(vec![
            "Way down".to_owned(),
            if let Some([x, y, z]) = drop.direction {
                format!("({}, {}, {})", number(x), number(y), number(z))
            } else if !drop.first.faces.is_empty() {
                "a picked face first".to_owned()
            } else if !drop.first.edges.is_empty() {
                "a picked edge first".to_owned()
            } else if !drop.first.vertices.is_empty() {
                "a picked corner first".to_owned()
            } else {
                "(0, 0, -1)".to_owned()
            },
        ]);
    }
    rows.push(vec![
        "Coefficient of friction".to_owned(),
        number(drop.friction.unwrap_or(DEFAULT_FRICTION)),
    ]);
    rows.push(vec![
        "Time solved".to_owned(),
        drop.time.map_or_else(
            || "found from the size, the speed and the materials".to_owned(),
            moment_words,
        ),
    ]);
    rows.push(vec![
        "Mass scaling".to_owned(),
        drop.mass_scaling.map_or_else(
            || "off".to_owned(),
            |step| format!("elements heavier up to a time step of {step:.2e} s"),
        ),
    ]);
    out.push_str("<h3>Fall and knock</h3>\n");
    table(out, &["Setting", "Value"], &rows);
}

/// How many rows the report's table over time has at most.
const REPORT_TIMES: usize = 25;

/// The report's results of a drop study: nothing for another.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let drop = &results["drop"];
    if !drop.is_object() {
        return;
    }
    let own = ImpactUnits::of(units);
    let of = |value: &Value| value.as_f64();
    let none = || "none".to_owned();
    let with = |value: &Value, unit: Unit| of(value).map_or_else(none, |v| unit.text(v));
    // "61.8 MPa after 0.12 ms".
    let after = |value: &Value, text: &dyn Fn(f64) -> String| match (
        of(&value["value"]),
        of(&value["time"]),
    ) {
        (Some(found), Some(time)) => format!("{} after {}", text(found), moment_words(time)),
        (Some(found), None) => text(found),
        _ => none(),
    };
    let empty = Vec::new();
    let bodies = drop["bodies"].as_array().unwrap_or(&empty);
    out.push_str("<h3>Impact</h3>\n");
    let rows: Vec<Vec<String>> = bodies
        .iter()
        .map(|body| {
            vec![
                escape(body["name"].as_str().unwrap_or_default()),
                after(&body["highest_stress"], &|v| units.stress.text(v)),
                after(&body["plastic_strain"], &|v| {
                    format!("{} %", number(100.0 * v))
                }),
                after(&body["permanent_displacement"], &|v| units.length.text(v)),
                after(&body["deceleration"], &|v| format!("{} g", number(v))),
                body["broken_elements"].as_u64().unwrap_or(0).to_string(),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Body",
            "Highest stress",
            "Largest plastic strain",
            "Largest permanent displacement",
            "Largest deceleration",
            "Broken elements",
        ],
        &rows,
    );
    let energies = &drop["energies"];
    let mut rows = vec![
        vec![
            "Time solved".to_owned(),
            of(&drop["end"]).map_or_else(none, moment_words),
        ],
        vec![
            "Time steps".to_owned(),
            drop["steps"].as_u64().unwrap_or(0).to_string(),
        ],
        vec![
            "Largest force on the floor".to_owned(),
            after(&drop["floor_force"], &|v| units.force.text(v)),
        ],
        vec![
            "Largest force on the ball".to_owned(),
            after(&drop["ball_force"], &|v| units.force.text(v)),
        ],
        vec![
            "Mass of the bodies".to_owned(),
            with(&drop["mass"], own.mass),
        ],
        vec![
            "Mass added by mass scaling".to_owned(),
            with(&drop["added_mass"], own.mass),
        ],
    ];
    for (label, key) in [
        ("Energy of motion at the end", "motion"),
        ("Energy held in the bodies at the end", "elastic"),
        ("Energy taken by yielding", "plastic"),
        ("Energy taken by friction", "friction"),
        ("Energy missing", "missing"),
    ] {
        rows.push(vec![label.to_owned(), with(&energies[key], own.energy)]);
    }
    table(out, &["Result", "Value"], &rows);
    let _ = writeln!(
        out,
        "<p class=\"note\">The energies are the solve's own check: at most {} % was missing at any time. The strains are of a body that is the same in every direction, hits a floor that does not give, and does not touch itself.</p>",
        number(100.0 * of(&drop["energy_error"]).unwrap_or(0.0))
    );
    over_time_html(out, drop, units);
}

/// The forces and decelerations over time: the largest of each interval, so
/// that no spike is lost.
fn over_time_html(out: &mut String, drop: &Value, units: &Units) {
    let list = |value: &Value| -> Vec<f64> {
        value
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default()
    };
    let curves = &drop["curves"];
    let times = list(&curves["times"]);
    if times.len() < 2 {
        return;
    }
    let mut header = vec!["Until".to_owned()];
    let mut columns: Vec<(Vec<f64>, Option<Unit>)> = Vec::new();
    for (label, key) in [
        ("Force on the floor", "floor_force"),
        ("Force on the ball", "ball_force"),
    ] {
        if drop[key].is_object() {
            header.push(label.to_owned());
            columns.push((list(&curves[key]), Some(units.force)));
        }
    }
    for body in curves["decelerations"].as_array().into_iter().flatten() {
        let name = body["name"].as_str().unwrap_or_default();
        header.push(format!("Deceleration of {name}"));
        columns.push((list(&body["values"]), None));
    }
    let every = times.len().div_ceil(REPORT_TIMES);
    let rows: Vec<Vec<String>> = (0..times.len())
        .step_by(every)
        .map(|from| {
            let to = (from + every).min(times.len());
            let mut row = vec![moment_words(times[to - 1])];
            for (values, unit) in &columns {
                let most = values
                    .iter()
                    .take(to)
                    .skip(from)
                    .copied()
                    .fold(0.0, f64::max);
                row.push(match unit {
                    Some(unit) => unit.text(most),
                    None => format!("{} g", number(most)),
                });
            }
            row
        })
        .collect();
    out.push_str("<h3>Forces over time</h3>\n");
    let header: Vec<&str> = header.iter().map(String::as_str).collect();
    table(out, &header, &rows);
    out.push_str("<p class=\"note\">Each row has the largest values since the row before.</p>\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_keeps_the_highest_spike() {
        let times: Vec<f64> = (0..100).map(|i| f64::from(i) * 1e-5).collect();
        let mut force = vec![1.0; 100];
        force[42] = 777.0;
        let drop = json!({
            "floor_force": {"value": 777.0, "time": 4.2e-4},
            "ball_force": null,
            "curves": {
                "times": times,
                "floor_force": force,
                "ball_force": vec![0.0; 100],
                "decelerations": [{"name": "Case", "values": vec![2.0; 100]}],
            },
        });
        let mut out = String::new();
        over_time_html(
            &mut out,
            &drop,
            &Units::of(super::super::simulation_report::ReportUnits::Metric),
        );
        assert!(out.contains("777 N"), "{out}");
        assert!(out.contains("Deceleration of Case"));
        assert!(!out.contains("Force on the ball"));
        // 25 rows at most, and the header.
        assert_eq!(out.matches("<tr>").count(), 26);
    }
}
