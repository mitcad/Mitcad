// SPDX-License-Identifier: MIT
//! Rubber in the simulation's answers (mitcad#6434): the `rubber_fit` query
//! (a rubber's constants, with the law drawn over the measured points and
//! the stretches it holds for), and of a nonlinear study's results the
//! largest stretch of each load step, the force over the squeeze, the
//! warning where the stretch passes the material's data, and the report's
//! part of them.

use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_fea::store::StoredResults;
use mitcad_fea::surface::Quantity as Shown;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::material_rubber::{
    ResolvedRubber, RubberLawName, RubberProperties, RubberSource, SHORE_A_SOURCE,
};
use mitcad_model::material_units::{Quantity, TemperatureUnit, UnitSystem, shown_unit};
use mitcad_model::simulation::{SimulationStudy, SupportSpec};

use super::ApiError;
use super::materials::system_of;
use super::simulation_report::{ReportSetup, Units, escape, number, table};
use super::simulation_safety::Placed;

/// The `rubber_fit` query: a design's material, or a rubber's values as a
/// material takes them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RubberFitQuery {
    /// A material of the design by its id.
    #[serde(default)]
    material: Option<String>,
    /// The values to try before a material has them, in MPa.
    #[serde(default)]
    rubber: Option<RubberProperties>,
    /// Poisson's ratio with `rubber`; the material's own otherwise.
    #[serde(default)]
    poissons_ratio: Option<f64>,
    /// `metric` (MPa) or `imperial` (psi) for the answer's stresses; metric
    /// when left out.
    #[serde(default)]
    units: Option<String>,
}

/// The `rubber_fit` query's answer.
pub(super) fn fit_json<K: Kernel>(
    doc: &Document<K>,
    query: &RubberFitQuery,
) -> Result<Value, ApiError> {
    let (rubber, nu) = match (&query.material, &query.rubber) {
        (Some(id), None) => {
            let material = doc
                .material(id)
                .ok_or_else(|| ApiError(format!("there is no material {id}")))?;
            let rubber = material
                .properties
                .rubber
                .clone()
                .ok_or_else(|| ApiError(format!("{} gives no rubber law", material.name)))?;
            (rubber, material.properties.poissons_ratio)
        }
        (None, Some(rubber)) => (rubber.clone(), query.poissons_ratio),
        _ => {
            return Err(ApiError(
                "give a material or a rubber's values, one of the two".to_owned(),
            ));
        }
    };
    let system = match query.units.as_deref() {
        Some(text) => system_of(text)?,
        None => UnitSystem::Metric,
    };
    let unit = shown_unit(Quantity::Stress, system, TemperatureUnit::Celsius);
    // In the words of a material that refuses the same values.
    let resolved = rubber
        .resolved(nu)
        .map_err(|e| ApiError(format!("The rubber's values cannot be used: {e}")))?;
    let mut answer = resolved_json(&rubber, &resolved, |stress| unit.from_model(stress));
    answer["unit"] = json!(unit.symbol);
    // The three laws on one curve, to choose by.
    if !rubber.curve.is_empty() {
        let laws: Vec<Value> = RubberLawName::ALL
            .into_iter()
            .map(|law| {
                let other = RubberProperties {
                    law,
                    ..rubber.clone()
                };
                match other.resolved(nu) {
                    Ok(found) => json!({"law": law.id(), "title": law.title(),
                                        "deviation": found.deviation}),
                    Err(why) => json!({"law": law.id(), "title": law.title(), "problem": why}),
                }
            })
            .collect();
        answer["laws"] = json!(laws);
    }
    Ok(answer)
}

/// A rubber's law with its constants, small-strain stiffness, range and the
/// curves to draw, its stresses turned by `shown`.
fn resolved_json(
    rubber: &RubberProperties,
    resolved: &ResolvedRubber,
    shown: impl Fn(f64) -> f64,
) -> Value {
    let [c10, c01, c20, c30] = resolved.rubber.law.constants();
    let constants = match rubber.law {
        RubberLawName::NeoHookean => json!({"c10": shown(c10)}),
        RubberLawName::MooneyRivlin => json!({"c10": shown(c10), "c01": shown(c01)}),
        RubberLawName::Yeoh => {
            json!({"c10": shown(c10), "c20": shown(c20), "c30": shown(c30)})
        }
    };
    let (youngs, nu) = resolved.rubber.small_strain();
    let points = |points: &[[f64; 2]]| -> Vec<[f64; 2]> {
        points
            .iter()
            .map(|[stretch, stress]| [*stretch, shown(*stress)])
            .collect()
    };
    json!({
        "law": rubber.law.id(),
        "title": rubber.law.title(),
        "source": resolved.source.id(),
        "estimate": resolved.source == RubberSource::ShoreA,
        "estimate_source": (resolved.source == RubberSource::ShoreA).then_some(SHORE_A_SOURCE),
        "constants": constants,
        "shear_modulus": shown(resolved.rubber.law.shear_modulus()),
        "youngs_modulus": shown(youngs),
        "poissons_ratio": nu,
        "bulk_modulus": shown(resolved.rubber.bulk_modulus),
        "range": resolved.range,
        "holds_to": resolved.holds_to,
        "deviation": resolved.deviation,
        "measured": points(&rubber.curve),
        "fitted": points(&rubber.drawn_curve(resolved)),
    })
}

/// How far a support moves its faces at the full load, and which way.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Motion {
    support: String,
    direction: [f64; 3],
    distance: f64,
}

/// The supports of `study` (in the design's axes) that move their faces.
pub(super) fn motions(study: &SimulationStudy) -> Vec<Motion> {
    study
        .supports
        .iter()
        .filter_map(|support| {
            let SupportSpec::Displacement { axes, x, y, z } = &support.kind else {
                return None;
            };
            let mut moved = [0.0; 3];
            for (axis, value) in axes.iter().zip([x, y, z]) {
                for (sum, part) in moved.iter_mut().zip(axis) {
                    *sum += value.unwrap_or(0.0) * part;
                }
            }
            let distance = moved.iter().map(|v| v * v).sum::<f64>().sqrt();
            (distance > 0.0).then(|| Motion {
                support: support.name.clone(),
                direction: moved.map(|v| v / distance),
                distance,
            })
        })
        .collect()
}

/// The largest stretch of each body of rubber (the mesh's body, the stretch,
/// its node) in every kept step; no steps without rubber.
pub(super) fn stretches(results: &StoredResults, placed: &Placed) -> Vec<Vec<(usize, f64, usize)>> {
    let large = results
        .nonlinear
        .as_ref()
        .is_some_and(|n| n.summary.large_displacements);
    if !large || !placed.solids.iter().any(|body| body.rubber) {
        return Vec::new();
    }
    let node_bodies = results.mesh.node_bodies();
    results
        .solution
        .cases
        .iter()
        .map(|case| {
            let values = mitcad_fea::surface::node_values(&results.mesh, case, Shown::Stretch);
            let mut largest: Vec<Option<(f64, usize)>> = vec![None; placed.solids.len()];
            for (node, (value, body)) in values.iter().zip(&node_bodies).enumerate() {
                let Some(most) = largest.get_mut(*body) else {
                    continue;
                };
                if most.is_none_or(|(value_so_far, _)| *value > value_so_far) {
                    *most = Some((*value, node));
                }
            }
            largest
                .into_iter()
                .enumerate()
                .filter(|(body, _)| placed.solids[*body].rubber)
                .filter_map(|(body, most)| most.map(|(value, node)| (body, value, node)))
                .collect()
        })
        .collect()
}

/// The bodies of rubber stretched past what their materials' data reaches,
/// in words, over every kept step.
pub(super) fn past_the_data(
    results: &StoredResults,
    placed: &Placed,
    stretches: &[Vec<(usize, f64, usize)>],
) -> Vec<String> {
    placed
        .solids
        .iter()
        .enumerate()
        .filter_map(|(body, strength)| {
            let holds_to = strength.holds_to?;
            let most = stretches
                .iter()
                .flatten()
                .filter(|(of, _, _)| *of == body)
                .map(|(_, value, _)| *value)
                .fold(1.0, f64::max);
            let name = results.bodies.get(body)?;
            (most > holds_to).then(|| {
                format!(
                    "{name} stretches to {} times its length, and its material's data reaches {}. What the law says past that is a guess: the forces and pressures may be far off.",
                    number(most),
                    number(holds_to)
                )
            })
        })
        .collect()
}

/// Adds to a nonlinear study's `steps` the largest stretch of its rubber,
/// and to its answer the force over the squeeze: per support that moves its
/// faces, how far it has moved them in each step and with what force it
/// pushes that way (`motions` none: the results are of another state of the
/// study).
pub(super) fn add_to_steps(
    answer: &mut Value,
    results: &StoredResults,
    stretches: &[Vec<(usize, f64, usize)>],
    motions: Option<&[Motion]>,
) {
    if let Some(steps) = answer["steps"].as_array_mut() {
        for (step, bodies) in steps.iter_mut().zip(stretches) {
            let largest = bodies.iter().max_by(|a, b| a.1.total_cmp(&b.1));
            step["max_stretch"] = json!(largest.map(|(body, value, node)| json!({
                "value": value,
                "at": results.mesh.nodes.get(*node),
                "body": results.bodies.get(*body),
            })));
        }
    }
    let Some(nonlinear) = &results.nonlinear else {
        return;
    };
    let squeezes: Vec<Value> = motions
        .unwrap_or_default()
        .iter()
        .map(|motion| {
            let points: Vec<Value> = results
                .solution
                .cases
                .iter()
                .zip(&nonlinear.summary.factors)
                .map(|(case, factor)| {
                    let force: f64 = case
                        .reactions
                        .iter()
                        .filter(|r| r.support == motion.support)
                        .flat_map(|r| r.force.iter().zip(&motion.direction))
                        .map(|(f, d)| f * d)
                        .sum();
                    json!({"step": case.load_case, "distance": factor * motion.distance,
                           "force": force})
                })
                .collect();
            json!({"support": motion.support, "direction": motion.direction, "points": points})
        })
        .collect();
    answer["squeeze"] = json!(squeezes);
}

/// The report's rubber materials: each law with its constants, where they
/// came from and how far they hold, a curve's fit drawn over its points.
pub(super) fn setup_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let mut shown: Vec<&str> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut charts = String::new();
    for body in &setup.bodies {
        let Some(rubber) = &body.properties.rubber else {
            continue;
        };
        if shown.contains(&body.material.as_str()) {
            continue;
        }
        let Ok(resolved) = rubber.resolved(body.properties.poissons_ratio) else {
            continue;
        };
        shown.push(&body.material);
        let constants: Vec<String> = ["C10", "C01", "C20", "C30"]
            .iter()
            .zip(resolved.rubber.law.constants())
            .filter(|(_, value)| *value != 0.0)
            .map(|(name, value)| format!("{name} = {}", units.stress.text(value)))
            .collect();
        let from = match resolved.source {
            RubberSource::Constants => "given constants".to_owned(),
            RubberSource::Curve => format!(
                "a tensile test's curve, within {} %",
                number(100.0 * resolved.deviation.unwrap_or(0.0))
            ),
            RubberSource::ShoreA => format!(
                "a rough estimate from Shore A {} ({SHORE_A_SOURCE})",
                number(rubber.shore_a.unwrap_or(0.0))
            ),
        };
        rows.push(vec![
            escape(&body.material),
            rubber.law.title().to_owned(),
            escape(&constants.join(", ")),
            units.stress.text(resolved.rubber.bulk_modulus),
            escape(&from),
            resolved
                .holds_to
                .map_or_else(|| "not known".to_owned(), number),
        ]);
        let line = turned(&rubber.drawn_curve(&resolved), 1.0, units.stress.size);
        if !line.is_empty() {
            let _ = writeln!(
                charts,
                "<h3>Measured curve and the fitted law: {}</h3>",
                escape(&body.material)
            );
            Chart {
                across: "Stretch".to_owned(),
                up: format!("Nominal stress, {}", units.stress.name),
                points: turned(&rubber.curve, 1.0, units.stress.size),
                line,
            }
            .draw(&mut charts);
        }
    }
    if rows.is_empty() {
        return;
    }
    out.push_str("<h3>Rubber</h3>\n");
    table(
        out,
        &[
            "Material",
            "Law",
            "Constants",
            "Bulk modulus",
            "Constants from",
            "Holds to a stretch of",
        ],
        &rows,
    );
    out.push_str(&charts);
}

/// The report's results of rubber and of a nonlinear study's contacts: the
/// largest stretch and the contacts' forces and pressures step by step, and
/// the force over the squeeze as a chart.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let nonlinear = &results["nonlinear"];
    let empty = Vec::new();
    let steps = nonlinear["steps"].as_array().unwrap_or(&empty);
    let text = |value: &Value| escape(value.as_str().unwrap_or_default());
    let stretched: Vec<Vec<String>> = steps
        .iter()
        .filter_map(|step| {
            let largest = &step["max_stretch"];
            Some(vec![
                text(&step["name"]),
                number(largest["value"].as_f64()?),
                text(&largest["body"]),
            ])
        })
        .collect();
    if !stretched.is_empty() {
        out.push_str("<h3>Stretch of the rubber</h3>\n");
        table(out, &["Load step", "Largest stretch", "Body"], &stretched);
    }
    let mut touching = Vec::new();
    for case in results["cases"].as_array().unwrap_or(&empty) {
        for contact in case["contacts"].as_array().unwrap_or(&empty) {
            let force = |key: &str| units.force.text(contact[key].as_f64().unwrap_or(0.0));
            touching.push(vec![
                text(&case["name"]),
                text(&contact["contact"]),
                force("normal_force"),
                force("friction_force"),
                units
                    .stress
                    .text(contact["max_pressure"].as_f64().unwrap_or(0.0)),
            ]);
        }
    }
    if !touching.is_empty() {
        out.push_str("<h3>Contact forces and pressures</h3>\n");
        table(
            out,
            &[
                "Load case or step",
                "Contact",
                "Pressing force",
                "Friction force",
                "Largest pressure",
            ],
            &touching,
        );
        if !stretched.is_empty() {
            out.push_str("<p class=\"note\">A seal holds a pressure as long as it presses on its groove harder than that pressure, all the way around: compare the largest contact pressure of each of its contacts with the pressure to hold. The pressure behind the seal, wear, ageing and the slow loss of the squeeze are not in this study.</p>\n");
        }
    }
    for squeeze in nonlinear["squeeze"].as_array().unwrap_or(&empty) {
        let mut line = vec![[0.0, 0.0]];
        line.extend(
            squeeze["points"]
                .as_array()
                .unwrap_or(&empty)
                .iter()
                .filter_map(|p| Some([p["distance"].as_f64()?, p["force"].as_f64()?])),
        );
        let line = turned(&line, units.length.size, units.force.size);
        if line.len() < 2 {
            continue;
        }
        let _ = writeln!(
            out,
            "<h3>Force over the movement: {}</h3>",
            text(&squeeze["support"])
        );
        Chart {
            across: format!("Movement, {}", units.length.name),
            up: format!("Force, {}", units.force.name),
            points: line[1..].to_vec(),
            line,
        }
        .draw(out);
    }
}

/// Points of the model's units over the sizes of the shown ones.
fn turned(points: &[[f64; 2]], across: f64, up: f64) -> Vec<[f64; 2]> {
    points.iter().map(|[x, y]| [x / across, y / up]).collect()
}

/// A line with points over it, drawn into the page as SVG.
struct Chart {
    across: String,
    up: String,
    points: Vec<[f64; 2]>,
    line: Vec<[f64; 2]>,
}

impl Chart {
    const WIDTH: f64 = 480.0;
    const HEIGHT: f64 = 300.0;
    /// Left, top, right and bottom of the drawn field's margins.
    const MARGINS: [f64; 4] = [70.0, 20.0, 20.0, 45.0];

    fn draw(&self, out: &mut String) {
        let ticks = [0, 1].map(|k| {
            let values: Vec<f64> = self
                .points
                .iter()
                .chain(&self.line)
                .map(|point| point[k])
                .collect();
            Self::ticks(
                values.iter().copied().fold(f64::INFINITY, f64::min),
                values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        });
        let ends = ticks.each_ref().map(|t| (t[0], t[t.len() - 1]));
        let [left, top, right, bottom] = Self::MARGINS;
        let at = |[x, y]: [f64; 2]| {
            let share = |k: usize, v: f64| (v - ends[k].0) / (ends[k].1 - ends[k].0);
            [
                left + share(0, x) * (Self::WIDTH - left - right),
                Self::HEIGHT - bottom - share(1, y) * (Self::HEIGHT - top - bottom),
            ]
        };
        out.push_str("<figure>");
        element(
            out,
            "svg",
            &[
                ("xmlns", "http://www.w3.org/2000/svg"),
                ("width", &place(Self::WIDTH)),
                ("height", &place(Self::HEIGHT)),
            ],
        );
        let label = |out: &mut String, [x, y]: [f64; 2], anchor: &str, turned: bool, text: &str| {
            let (x, y) = (place(x), place(y));
            let turn = format!("rotate(-90,{x},{y})");
            let mut attributes = vec![
                ("x", x.as_str()),
                ("y", y.as_str()),
                ("font-size", "11"),
                ("text-anchor", anchor),
            ];
            if turned {
                attributes.push(("transform", &turn));
            }
            element(out, "text", &attributes);
            out.push_str(&escape(text));
            out.push_str("</text>");
        };
        for (k, ticks) in ticks.iter().enumerate() {
            for tick in ticks {
                let (from, to) = if k == 0 {
                    ([*tick, ends[1].0], [*tick, ends[1].1])
                } else {
                    ([ends[0].0, *tick], [ends[0].1, *tick])
                };
                path(out, &[at(from), at(to)], "#d0d0d0", "1");
                let [x, y] = at(from);
                if k == 0 {
                    label(out, [x, y + 15.0], "middle", false, &number(*tick));
                } else {
                    label(out, [x - 6.0, y + 4.0], "end", false, &number(*tick));
                }
            }
        }
        let line: Vec<[f64; 2]> = self.line.iter().copied().map(at).collect();
        path(out, &line, "#1f5fa8", "2");
        for point in &self.points {
            let [x, y] = at(*point);
            element(
                out,
                "circle",
                &[
                    ("cx", &place(x)),
                    ("cy", &place(y)),
                    ("r", "3"),
                    ("fill", "#8a4b00"),
                ],
            );
            out.push_str("</circle>");
        }
        label(
            out,
            [0.5 * (left + Self::WIDTH - right), Self::HEIGHT - 8.0],
            "middle",
            false,
            &self.across,
        );
        label(
            out,
            [14.0, 0.5 * (top + Self::HEIGHT - bottom)],
            "middle",
            true,
            &self.up,
        );
        out.push_str("</svg></figure>\n");
    }

    /// Round values from at most `low` to at least `high`.
    fn ticks(low: f64, high: f64) -> Vec<f64> {
        if !(low.is_finite() && high.is_finite()) {
            return vec![0.0, 1.0];
        }
        let span = (high - low).max(1e-9 * high.abs()).max(1e-12);
        let rough = span / 5.0;
        let power = 10f64.powf(rough.log10().floor());
        let step = [1.0, 2.0, 2.5, 5.0, 10.0]
            .into_iter()
            .map(|m| m * power)
            .find(|step| *step >= rough * (1.0 - 1e-9))
            .unwrap_or(10.0 * power);
        let first = (low / step + 1e-9).floor();
        let last = (high / step - 1e-9).ceil().max(first + 1.0);
        (0..=(last - first) as usize)
            .map(|k| (first + k as f64) * step)
            .collect()
    }
}

/// A place on the drawing to a tenth.
fn place(value: f64) -> String {
    format!("{value:.1}")
}

/// An element's opening tag.
fn element(out: &mut String, name: &str, attributes: &[(&str, &str)]) {
    out.push('<');
    out.push_str(name);
    for (key, value) in attributes {
        out.push(' ');
        out.push_str(key);
        out.push_str("=\"");
        out.push_str(&escape(value));
        out.push('"');
    }
    out.push('>');
}

/// A line through places of the drawing.
fn path(out: &mut String, places: &[[f64; 2]], color: &str, width: &str) {
    let points: Vec<String> = places
        .iter()
        .map(|[x, y]| format!("{},{}", place(*x), place(*y)))
        .collect();
    element(
        out,
        "polyline",
        &[
            ("points", &points.join(" ")),
            ("fill", "none"),
            ("stroke", color),
            ("stroke-width", width),
        ],
    );
    out.push_str("</polyline>");
}

#[cfg(test)]
mod tests {
    use super::super::simulation_report::ReportUnits;
    use super::*;

    #[test]
    fn a_support_moves_along_its_own_axes() {
        let study: SimulationStudy = serde_json::from_value(json!({
            "name": "Seal", "kind": "nonlinear", "bodies": [{"body": "F1.b0"}],
            "supports": [
                {"name": "Groove", "faces": ["F1:bottom"], "type": "fixed"},
                {"name": "Held", "faces": ["F1:left"], "type": "displacement", "x": 0},
                {"name": "Lid", "faces": ["F1:top"], "type": "displacement",
                 "axes": [[0, 1, 0], [0, 0, 1], [1, 0, 0]], "x": 0, "y": -1.25}
            ]
        }))
        .unwrap();
        assert_eq!(
            motions(&study),
            [Motion {
                support: "Lid".to_owned(),
                direction: [0.0, 0.0, -1.0],
                distance: 1.25,
            }]
        );
    }

    #[test]
    fn a_chart_has_round_ticks_a_line_and_its_points() {
        let ticks = |low, high| -> Vec<String> {
            Chart::ticks(low, high).into_iter().map(number).collect()
        };
        assert_eq!(ticks(0.0, 1.25).join(" "), "0 0.25 0.5 0.75 1 1.25");
        assert_eq!(ticks(1.0, 2.0).join(" "), "1 1.2 1.4 1.6 1.8 2");
        assert!(Chart::ticks(0.0, 0.0).len() >= 2);
        let mut out = String::new();
        Chart {
            across: "Movement, mm".to_owned(),
            up: "Force, N".to_owned(),
            points: vec![[0.5, 2.0], [1.25, 7.0]],
            line: vec![[0.0, 0.0], [0.5, 2.0], [1.25, 7.0]],
        }
        .draw(&mut out);
        assert!(out.starts_with("<figure><svg xmlns="), "{out}");
        assert_eq!(out.matches("<circle").count(), 2);
        // The line starts in the field's lower left corner.
        assert!(out.contains("points=\"70.0,255.0 "), "{out}");
        assert!(!out.contains("NaN"), "{out}");
        assert!(out.contains(">Force, N</text>"), "{out}");
    }

    #[test]
    fn the_report_draws_the_force_over_the_movement() {
        let results = json!({
            "cases": [{"name": "Step 1", "contacts": [{"contact": "Seal", "normal_force": 4.0,
                       "friction_force": 0.0, "max_pressure": 1.5}]}],
            "nonlinear": {
                "steps": [{"name": "Step 1", "max_stretch": {"value": 1.25, "body": "Ring"}}],
                "squeeze": [{"support": "Lid", "points": [{"distance": 1.25, "force": 4.0}]}]
            }
        });
        let mut out = String::new();
        results_html(&mut out, &results, &Units::of(ReportUnits::Metric));
        assert!(
            out.contains("<td>Step 1</td><td>1.25</td><td>Ring</td>"),
            "{out}"
        );
        assert!(
            out.contains("<td>Seal</td><td>4 N</td><td>0 N</td><td>1.5 MPa</td>"),
            "{out}"
        );
        assert!(out.contains("Force over the movement: Lid"), "{out}");
        assert!(out.contains("A seal holds a pressure"), "{out}");
        // An inch design's force in pounds.
        let mut out = String::new();
        results_html(&mut out, &results, &Units::of(ReportUnits::Inch));
        assert!(out.contains("Movement, in"), "{out}");
        assert!(out.contains("Force, lbf"), "{out}");
        // Nothing of a study without rubber or contacts.
        let mut out = String::new();
        results_html(
            &mut out,
            &json!({"cases": []}),
            &Units::of(ReportUnits::Metric),
        );
        assert!(out.is_empty(), "{out}");
    }
}
