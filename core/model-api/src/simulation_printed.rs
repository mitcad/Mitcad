// SPDX-License-Identifier: MIT
//! Print Strength studies in the API (mitcad#5986): the `simulation_print`
//! query (each print value with where it comes from, the material the
//! study prints with, what is missing, and the print's estimate), and the
//! printed part's lines of the `simulation_results` summary (the safety
//! factors' minima and the mass).

use serde_json::{Value, json};

use super::ApiError;
use super::print::PrintLocal;
use super::simulation::CheckQuery;
use mitcad_fea::printed::{PrintLayout, PrintedResults, PrintedSafety};
use mitcad_fea::store::StoredResults;
use mitcad_fea::topology::infill::{InfillResults, TrialOutcome};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::print_analysis::{self, EstimateSettings};
use mitcad_model::print_keys::Value as PrintValue;
use mitcad_model::print_time::{PrintSpeeds, extrusion_time};
use mitcad_model::simulation::printed::{PrintSource, printed_material_problems};
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::{Document, PrintTarget};

/// The printed part of a study's results: each safety factor's lowest
/// value with its place and load case, the lower of the two (the part's),
/// the mass of the part as printed (each element's solid share times its
/// body's density), the build direction and whether the infill pattern has
/// laws of its own, and whether the mesh is too coarse for the shell.
pub(super) fn printed_summary(results: &StoredResults, printed: &PrintedResults) -> Value {
    let mesh = &results.mesh;
    let cases = &results.solution.cases;
    let lowest = |which: PrintedSafety| {
        printed
            .min_safety(mesh, cases, which)
            .map(|(case, node, value)| {
                json!({
                    "value": value,
                    "at": mesh.nodes.get(node).copied().unwrap_or_default(),
                    "load_case": cases.get(case).map(|c| c.load_case.clone()),
                })
            })
    };
    let mut out = json!({
        "min_material_safety": lowest(PrintedSafety::Material),
        "min_layer_safety": lowest(PrintedSafety::Layer),
        "min_safety": lowest(PrintedSafety::Worst),
        "mass": printed.mass(mesh),
        "build_direction": printed.build,
        "infill_density": printed.infill_density,
        "infill_pattern_calibrated": printed.calibrated,
        // Whether the elements are too large to lie in the shell.
        "coarse_mesh": printed.coarse(mesh),
        "notes": notes(printed.coarse(mesh)),
        // Whether its infill's density changes by place (mitcad#6068).
        "zoned": printed.optimised.is_some() || !printed.infill.is_empty(),
    });
    if let Some(found) = printed.optimised.as_deref() {
        out["optimised"] = optimised_json(found);
    }
    out
}

/// What a printed part's numbers assume, in words, for the Results panel and
/// the report. The values are of quick tests at room temperature: ASA keeps
/// 1400 of its 2600 MPa after 1000 h under load (INEOS Luran S 757R, ISO
/// 899), and PLA bends in the heat from 58 °C, ABS from 98 °C (Polymaker's
/// data sheets, ISO 75, 1.8 MPa).
pub(super) fn notes(coarse: bool) -> Vec<&'static str> {
    let mut out = vec![
        "the strengths and the stiffness are those of a short load at room temperature: under a steady load a plastic part bends about twice as much in time and breaks at a lower load, and a warm one softens, PLA from about 55 °C",
    ];
    if coarse {
        out.push(
            "the mesh's elements are larger than the walls and the top and bottom layers, so the deflection and the stresses beside them are rough: a smaller mesh size brings them closer",
        );
    }
    out
}

/// A density of 0 to 1 in percent, to a thousandth.
fn percent(density: f64) -> f64 {
    (density * 1e5).round() / 1e3
}

/// An optimisation's zones from the lightest: each density in percent and
/// its share of the infill's volume.
fn zones_json(found: &InfillResults) -> Vec<Value> {
    found
        .zones
        .iter()
        .map(|z| json!({"density": percent(z.density), "share": z.share}))
        .collect()
}

/// The zones the `simulation_field` legend lists for the infill's
/// quantities (mitcad#6068): the optimisation's, else the body's Infill
/// Zones while the results are of the design as it is.
pub(super) fn field_zones<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    printed: Option<&PrintedResults>,
    current: bool,
) -> Value {
    if let Some(found) = printed.and_then(|p| p.optimised.as_deref()) {
        return Value::Array(zones_json(found));
    }
    let body = doc
        .simulation_study(study)
        .ok()
        .and_then(|s| s.bodies.first())
        .filter(|_| current);
    body.and_then(|b| doc.effective_infill_zones(b.body))
        .map_or(Value::Null, |zones| zones.to_json()["zones"].take())
}

/// What an infill optimisation found (mitcad#6068), densities in percent as
/// the print settings give them: the wall loops chosen, the zones, every
/// count tried, the uniform infill of the same mass and what is better or
/// worse than it, the lower safety factors also in words.
fn optimised_json(found: &InfillResults) -> Value {
    let compliance = found.compliance();
    // The stiffness beside the uniform infill's: its compliance over this.
    let stiffness = |own: f64| (own > 0.0).then(|| found.uniform.compliance / own);
    let tried: Vec<Value> = found
        .trials
        .iter()
        .map(|t| {
            let solved = t.outcome == TrialOutcome::Solved;
            json!({
                "wall_loops": t.wall_loops,
                "outcome": match t.outcome {
                    TrialOutcome::Solved => "solved",
                    TrialOutcome::NoInterior => "no_interior",
                    TrialOutcome::TooHeavy => "too_heavy",
                },
                "chosen": solved && t.wall_loops == found.wall_loops,
                "mean_density": solved.then(|| percent(t.mean)),
                "mass": t.mass,
                "compliance": solved.then_some(t.compliance),
                "stiffness": if solved { stiffness(t.compliance) } else { None },
                "iterations": t.iterations,
                "min_material_safety": t.material_safety,
                "min_layer_safety": t.layer_safety,
            })
        })
        .collect();
    let uniform = &found.uniform;
    let chosen = found.chosen();
    let mut lower = Vec::new();
    let mut notes = Vec::new();
    for (id, what, own, other) in [
        (
            "material",
            "material",
            chosen.and_then(|t| t.material_safety),
            uniform.material_safety,
        ),
        (
            "layer",
            "layer adhesion",
            chosen.and_then(|t| t.layer_safety),
            uniform.layer_safety,
        ),
    ] {
        // Not for a difference the shown values do not have.
        if let (Some(own), Some(other)) = (own, other)
            && own < other - 0.005
        {
            lower.push(id);
            notes.push(format!(
                "the lowest {what} safety factor is {own:.2} with the zones and {other:.2} with the uniform infill of the same mass: the optimization makes the part stiffer, not stronger"
            ));
        }
    }
    if found.stopped {
        notes.push("the search was stopped before its last wall loop count".to_owned());
    }
    json!({
        "wall_loops": found.wall_loops,
        "stopped": found.stopped,
        "zones": zones_json(found),
        "mean_density": percent(found.mean_density()),
        "budget": found.budget,
        "mass": chosen.map(|t| t.mass),
        "compliance": compliance,
        "stiffness_gain": found.stiffness_gain(),
        "tried": tried,
        "uniform": {
            "wall_loops": uniform.wall_loops,
            "density": percent(uniform.density),
            "mass": uniform.mass,
            "compliance": uniform.compliance,
            "min_material_safety": uniform.material_safety,
            "min_layer_safety": uniform.layer_safety,
        },
        "lower_safety": lower,
        "notes": notes,
        "member_size": found.member_size,
        "filter_radius": found.filter_radius,
        "voxel_size": found.grid.size,
        "history": found.history,
    })
}

/// A printed part's infill density by place as a `simulation_field`
/// quantity (mitcad#6068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InfillQuantity {
    /// The optimisation's density before the levels; without an
    /// optimisation the zones' as the analysis has them.
    Density,
    /// The zones' densities.
    Zones,
}

impl InfillQuantity {
    pub(super) fn named(name: &str) -> Option<Self> {
        match name {
            "infill_density" => Some(Self::Density),
            "infill_zones" => Some(Self::Zones),
            _ => None,
        }
    }

    /// Each node's density in percent, at the shell that of the infill
    /// beside it; none for a part with one density everywhere.
    pub(super) fn node_values(
        self,
        mesh: &mitcad_fea::Mesh,
        printed: &PrintedResults,
    ) -> Option<Vec<f64>> {
        if let Some(found) = printed.optimised.as_deref() {
            let field = match self {
                Self::Density => found.density_field(),
                Self::Zones => found.zone_field(),
            };
            return Some(mesh.nodes.iter().map(|&p| 100.0 * field.at(p)).collect());
        }
        if printed.infill.len() != mesh.elements.len() {
            return None;
        }
        let mut sum = vec![(0.0, 0.0); mesh.nodes.len()];
        for (element, density) in mesh.elements.iter().zip(&printed.infill) {
            for &node in &element.nodes {
                let (total, count) = &mut sum[node];
                *total += density;
                *count += 1.0;
            }
        }
        Some(
            sum.into_iter()
                .map(|(total, count)| {
                    if count > 0.0 {
                        100.0 * total / count
                    } else {
                        0.0
                    }
                })
                .collect(),
        )
    }
}

/// The estimate of a study's bodies printed with `layout`, `infill` each
/// body's mean density (0 to 1): the mass, the filament, the volume and the
/// print time, s, as the extrusion's (none while a speed is not given).
fn estimate_json<K: Kernel>(
    doc: &Document<K>,
    study: &SimulationStudy,
    layout: &PrintLayout,
    infill: &dyn Fn(BodyUid) -> f64,
) -> Result<Value, String> {
    let mut total = print_analysis::Estimate::default();
    let mut time = Some(0.0);
    for body in &study.bodies {
        let path = (!body.occurrence.is_empty()).then(|| body.occurrence.0.clone());
        let print = doc.effective_print(&PrintTarget::Body(body.body, path));
        let filament_diameter = match print.value("filament_diameter") {
            Some(PrintValue::Number(d)) if d > 0.0 => d,
            _ => print_analysis::DEFAULT_FILAMENT_DIAMETER,
        };
        let settings = EstimateSettings {
            line_width: layout.line_width,
            walls: layout.wall_loops,
            layer_height: layout.layer_height,
            top_bottom_layers: layout.top_layers.max(layout.bottom_layers),
            infill: infill(body.body),
            filament_diameter,
            price_per_kg: None,
        };
        let bodies = doc.print_bodies(&[body.body])?;
        let found = bodies
            .first()
            .ok_or_else(|| format!("body {} is gone", body.body))?;
        let (volume, area) = doc.print_measures(found)?;
        let density = doc.simulation_material(study, body).density;
        let one = print_analysis::estimate(volume, area, density, &settings);
        total.volume += one.volume;
        total.area += one.area;
        total.filament_volume += one.filament_volume;
        total.mass += one.mass;
        total.length += one.length;
        time = time
            .zip(extrusion_time(&one, &settings, &PrintSpeeds::of(&print)))
            .map(|(sum, one)| sum + one);
    }
    Ok(json!({
        "mass": total.mass,
        "filament_length": total.length,
        "filament_volume": total.filament_volume,
        "volume": total.volume,
        "print_time": time,
    }))
}

/// The estimates of a study's optimised print and of the uniform infill of
/// the same mass (mitcad#6068), as `simulation_print` and
/// `simulation_results` give them; null without current optimised results.
pub(super) fn optimised_estimate<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Value {
    let (Some(layout), Some(results)) = (
        doc.simulation_print(study).layout(),
        doc.simulation_results(&study.name).filter(|r| {
            doc.simulation_key(&study.name)
                .is_ok_and(|key| key == r.key)
        }),
    ) else {
        return Value::Null;
    };
    let Some(found) = results
        .printed
        .as_ref()
        .and_then(|p| p.optimised.as_deref())
    else {
        return Value::Null;
    };
    let one = |wall_loops: u32, density: f64| {
        let layout = PrintLayout {
            wall_loops,
            ..layout.clone()
        };
        estimate_json(doc, study, &layout, &|_| density)
            .unwrap_or_else(|error| json!({"error": error}))
    };
    json!({
        "zones": one(found.wall_loops, found.mean_density()),
        "uniform": one(found.uniform.wall_loops, found.uniform.density),
    })
}

/// The `simulation_print` query (mitcad#5986): a print strength study's
/// print values, each `{value, from}` with `from` `study`, `body` (the
/// first body's print settings), `orientation` (its print orientation),
/// `default` (+Z) or `missing`; the shear strength along the layers (the
/// study's, else 0.6 times the material's tensile strength across them);
/// the material each body prints with; what keeps it from being solved in
/// words; the print's estimate of its bodies with these values (mass,
/// filament length and volume, and the print time as the extrusion's; none
/// while a value is missing); the Infill Zones that count for its first body; and the estimates of its optimised
/// print and the uniform one beside it (mitcad#6068).
pub(super) fn print_json<K: Kernel>(
    doc: &Document<K>,
    query: &CheckQuery,
) -> Result<Value, ApiError> {
    let study = doc.simulation_study(&query.study)?;
    if study.kind != StudyKind::PrintStrength {
        return Err(ApiError(format!(
            "{} is not a print strength study",
            study.name
        )));
    }
    let resolved = doc.simulation_print(study);
    let mut missing = resolved.missing();
    let mut materials = Vec::new();
    for body in &study.bodies {
        let material = doc.simulation_material(study, body);
        if !materials
            .iter()
            .any(|m: &Value| m["id"] == json!(material.id))
        {
            missing.extend(printed_material_problems(material));
            materials.push(json!({"id": material.id, "name": material.name}));
        }
    }
    let first = study
        .bodies
        .first()
        .map(|b| doc.simulation_material(study, b));
    // The material's: SHEAR_TO_TENSION times its strength across the layers.
    let from_material = first.and_then(|material| {
        material
            .properties
            .tensile_strength_z
            .map(|t| mitcad_fea::printed::SHEAR_TO_TENSION * t)
    });
    let shear = match study.print.shear_strength_z {
        Some(value) => {
            json!({"value": value, "from": PrintSource::Study.word(), "body": from_material})
        }
        None => json!({
            "value": from_material,
            "from": if from_material.is_some() { "material" } else { PrintSource::Missing.word() },
            "body": from_material,
        }),
    };
    // Each body's Infill Zones count while the study neither gives a
    // density nor looks for its own (mitcad#6068).
    let own_density = resolved.infill_density.body.unwrap_or_default();
    let counted = study.infill.is_none() && study.print.infill_density.is_none();
    let estimate = match resolved.layout() {
        Some(layout) => {
            let infill = |body: BodyUid| {
                counted
                    .then(|| doc.infill_zones_mean(body, own_density))
                    .flatten()
                    .map_or(
                        if counted {
                            own_density / 100.0
                        } else {
                            layout.infill_density
                        },
                        |mean| mean / 100.0,
                    )
            };
            match estimate_json(doc, study, &layout, &infill) {
                Ok(estimate) => estimate,
                Err(error) => return Ok(json!({"study": study.name, "error": error})),
            }
        }
        None => Value::Null,
    };
    let zones = study
        .bodies
        .first()
        .filter(|_| counted)
        .and_then(|b| doc.effective_infill_zones(b.body));
    Ok(json!({
        "study": study.name,
        "values": resolved.to_json(),
        "shear_strength_z": shear,
        "materials": materials,
        "missing": missing,
        "estimate": estimate,
        "infill_zones": zones.map(|z| z.to_json()),
        "optimised_estimate": optimised_estimate(doc, study),
    }))
}
