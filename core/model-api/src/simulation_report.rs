// SPDX-License-Identifier: MIT
//! A simulation study's report (mitcad#1335 section 14 "Report",
//! mitcad#3352): one HTML page with the study's set-up (its bodies with
//! their materials' values and sources, supports, loads, load cases,
//! thermal conditions, contacts, mesh and solver settings), the mesh's
//! statistics and checks, its results (the largest displacement and von
//! Mises stress per load case with their places, the lowest safety factor,
//! the reactions; the modes, the temperatures or the load steps of the
//! other kinds), the probes asked for, the mesh convergence history, and
//! the pictures of the view the caller adds. Its units are stated at the
//! top: the model's (mm, N, MPa) or an inch design's (in, lbf, psi), under
//! the notice that simulation is experimental.
//!
//! The page is plain HTML with its style inside, so that a browser opens
//! it as it is and the application prints it or turns it into a PDF.
//! `simulation_report` answers it; `solve_simulation_study` with `report`
//! writes it to a file after the solve (`mitcad-cli simulate --report`).

use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation::{ResultsQuery, results_json};
use super::simulation_experimental::EXPERIMENTAL_NOTICE;
// Propeller studies' parts (mitcad#6074).
use super::simulation_airflow;
// Cooling studies (mitcad#6431).
use super::simulation_cooling;
use super::simulation_propeller as propeller;
// Wind turbine studies' parts (mitcad#8139).
use super::simulation_wind_turbine as wind_turbine;
// Pump studies' parts (mitcad#6075).
use super::simulation_fan as fan;
use super::simulation_pump as pump;
// Loudspeaker studies' parts (mitcad#7998).
use super::simulation_loudspeaker as loudspeaker;
// Aerodynamics studies' parts (mitcad#6073).
use super::simulation_aerodynamics as aerodynamics;
// Thermal studies over time (mitcad#6152).
use super::simulation_transient;
// Fatigue studies' parts (mitcad#6150).
use super::simulation_fatigue as fatigue;
// Vibration studies' parts (mitcad#6433).
use super::simulation_lightest::{lightest_html, lightest_print_html};
use super::simulation_vibration as vibration;
// Rubber (mitcad#6434).
use super::simulation_rubber;
// Drop studies' parts (mitcad#6432).
use super::simulation_drop;
// The set-up's other rows (mitcad#6634).
use super::simulation_report_setup as report_setup;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::material::MaterialProperties;
use mitcad_model::simulation::bolts::BoltSpec;
use mitcad_model::simulation::transient::over_time;
use mitcad_model::simulation::{SimulationStudy, StudyKind, SupportSpec};

/// The `simulation_report` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReportQuery {
    study: String,
    /// `metric` (mm, N, MPa; the default) or `inch` (in, lbf, psi).
    #[serde(default)]
    units: ReportUnits,
    /// Points (mm) whose values the report lists, every load case each.
    #[serde(default)]
    probes: Vec<[f64; 3]>,
    /// Pictures of the view, each with its title and its `src` (a data
    /// URL, or a name the caller resolves), in their order: the views the
    /// user chose for the report, or the current one (mitcad#5179).
    #[serde(default)]
    pictures: Vec<Picture>,
}

/// A picture of the view in the report.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Picture {
    title: String,
    src: String,
    /// The picture's legend in words, under its caption (mitcad#5179):
    /// the shown range with its unit, the bands and the deformation's
    /// scale ("0.42 MPa to 61.8 MPa; Deformation ×12.5").
    #[serde(default)]
    legend: Option<String>,
    /// Values in words, a table under the picture (mitcad#6974): the
    /// lowest and the highest of what it shows, and each probe's.
    #[serde(default)]
    values: Vec<PictureValue>,
}

/// A row of a picture's table: what the value is of, and the value with its
/// unit ("Highest", "61.8 MPa").
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct PictureValue {
    name: String,
    value: String,
}

/// The report's unit system.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReportUnits {
    #[default]
    Metric,
    Inch,
}

/// A shown unit: its name and its size in the model's unit.
#[derive(Clone, Copy)]
pub(super) struct Unit {
    pub(super) name: &'static str,
    pub(super) size: f64,
}

impl Unit {
    fn shown(self, model: f64) -> f64 {
        model / self.size
    }

    pub(super) fn text(self, model: f64) -> String {
        format!("{} {}", number(self.shown(model)), self.name)
    }

    /// The square of a length unit.
    pub(super) fn area(self, model: f64) -> String {
        format!("{} {}²", number(model / (self.size * self.size)), self.name)
    }

    pub(super) fn vector(self, model: &[f64]) -> String {
        let parts: Vec<String> = model.iter().map(|v| number(self.shown(*v))).collect();
        format!("({}) {}", parts.join(", "), self.name)
    }
}

/// The units of a unit system.
#[derive(Clone, Copy)]
pub(super) struct Units {
    pub(super) length: Unit,
    pub(super) force: Unit,
    pub(super) stress: Unit,
    pub(super) moment: Unit,
    acceleration: Unit,
    pub(super) density: Unit,
    /// A part's mass, from kg, and a print's, from g (mitcad#6645).
    pub(super) mass: Unit,
    pub(super) print_mass: Unit,
}

const NEWTONS_PER_POUND: f64 = 4.448_221_615_260_5;
/// In kg.
const POUND: f64 = 0.453_592_37;

impl Units {
    /// A flow of air (m³/h), in the inch system in cubic feet a minute.
    pub(super) fn air_flow(&self, value: f64) -> String {
        // Cubic metres an hour in one of them.
        const CFM: f64 = 1.699_010_795_52;
        if self.length.size == 1.0 {
            format!("{} m³/h", number(value))
        } else {
            format!("{} CFM", number(value / CFM))
        }
    }

    pub(super) fn of(system: ReportUnits) -> Self {
        match system {
            ReportUnits::Metric => Units {
                length: Unit {
                    name: "mm",
                    size: 1.0,
                },
                force: Unit {
                    name: "N",
                    size: 1.0,
                },
                stress: Unit {
                    name: "MPa",
                    size: 1.0,
                },
                moment: Unit {
                    name: "N·mm",
                    size: 1.0,
                },
                acceleration: Unit {
                    name: "mm/s²",
                    size: 1.0,
                },
                density: Unit {
                    name: "g/cm³",
                    size: 1.0,
                },
                mass: Unit {
                    name: "kg",
                    size: 1.0,
                },
                print_mass: Unit {
                    name: "g",
                    size: 1.0,
                },
            },
            ReportUnits::Inch => Units {
                length: Unit {
                    name: "in",
                    size: 25.4,
                },
                force: Unit {
                    name: "lbf",
                    size: NEWTONS_PER_POUND,
                },
                // 1 psi is 1 lbf over a square inch, in MPa (N/mm²).
                stress: Unit {
                    name: "psi",
                    size: NEWTONS_PER_POUND / (25.4 * 25.4),
                },
                moment: Unit {
                    name: "lbf·in",
                    size: NEWTONS_PER_POUND * 25.4,
                },
                acceleration: Unit {
                    name: "in/s²",
                    size: 25.4,
                },
                // 1 lb/in³ in g/cm³.
                density: Unit {
                    name: "lb/in³",
                    size: 453.592_37 / (2.54 * 2.54 * 2.54),
                },
                mass: Unit {
                    name: "lb",
                    size: POUND,
                },
                print_mass: Unit {
                    name: "oz",
                    size: 1000.0 * POUND / 16.0,
                },
            },
        }
    }
}

/// A body of the report: its name and its material's values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReportBody {
    pub name: String,
    pub material: String,
    /// g/cm³.
    pub density: f64,
    pub properties: MaterialProperties,
    /// Where the material's values came from, in words.
    pub source: Option<String>,
}

/// What the report takes from the document: the study and its bodies, so
/// that it can be written on another thread after a solve.
#[derive(Debug, Clone)]
pub(crate) struct ReportSetup {
    pub study: SimulationStudy,
    pub bodies: Vec<ReportBody>,
    pub units: ReportUnits,
    pub extras: report_setup::SetupExtras,
}

impl ReportSetup {
    /// The study `name` of the document.
    pub(crate) fn of<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        units: ReportUnits,
    ) -> Result<Self, ApiError> {
        // With the bodies an aircraft's linked wings are now (mitcad#7785).
        let mut study = doc
            .with_linked_wings(doc.simulation_study(name)?)
            .into_owned();
        // The axes that follow the design, where they are now.
        doc.place_simulation_axes(&mut study);
        let bodies = study
            .bodies
            .iter()
            .map(|body| {
                let material = doc.simulation_material(&study, body);
                let source = material.reference.as_ref().map(|reference| {
                    [
                        Some(reference.source.as_str()),
                        reference.material.as_deref(),
                        reference.grade.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<&str>>()
                    .join(", ")
                });
                ReportBody {
                    // With its placement when the study has the body in
                    // more than one (mitcad#3896).
                    name: doc.simulation_body_label(&study, body),
                    material: material.name.clone(),
                    density: material.density,
                    properties: material.properties.clone(),
                    source: source.filter(|text| !text.is_empty()),
                }
            })
            .collect();
        let extras = report_setup::SetupExtras {
            bolt_materials: study
                .bolts
                .iter()
                .filter_map(|bolt| match &bolt.kind {
                    BoltSpec::Connector {
                        material: Some(id), ..
                    } => Some((id.clone(), doc.material(id)?.name.clone())),
                    _ => None,
                })
                .collect(),
            print: (study.kind == StudyKind::PrintStrength).then(|| doc.simulation_print(&study)),
            drivers: if study.kind == StudyKind::Loudspeaker {
                doc.loudspeaker_drivers(name).unwrap_or_default()
            } else {
                Vec::new()
            },
        };
        Ok(ReportSetup {
            study,
            bodies,
            units,
            extras,
        })
    }
}

/// The `simulation_report` query: `study`, `solved`, `current`, `title`
/// and the page as `html`.
pub(super) fn report_json<K: Kernel>(
    doc: &Document<K>,
    query: &ReportQuery,
) -> Result<Value, ApiError> {
    let setup = ReportSetup::of(doc, &query.study, query.units)?;
    let results = results_json(doc, &ResultsQuery::of(&query.study, None))?;
    let solved = results["solved"].as_bool().unwrap_or(false);
    let current = results["current"].as_bool().unwrap_or(false);
    let mut probes = Vec::new();
    // A study without a mesh has nothing to probe (mitcad#6074,
    // mitcad#6075), but the air of an airflow study (mitcad#6076) and of a
    // cooling one (mitcad#6431).
    let kind = setup.study.kind;
    if solved && (kind.is_meshed() || matches!(kind, StudyKind::Airflow | StudyKind::Cooling)) {
        // The study's probes picked in the view (mitcad#3881) by their
        // names, then the points the query gives.
        let kept = doc.simulation_study(&query.study)?.probes.clone();
        let named = kept.iter().map(|p| (Some(p.name.as_str()), p.at));
        for (name, point) in named.chain(query.probes.iter().map(|p| (None, *p))) {
            let probed = results_json(doc, &ResultsQuery::of(&query.study, Some(point)))?;
            let mut probe = probed["probe"].clone();
            if let Some(name) = name {
                probe["name"] = json!(name);
            }
            probes.push(probe);
        }
    }
    let html = report_html(
        &setup,
        solved.then_some(&results),
        current,
        &probes,
        &query.pictures,
    );
    Ok(json!({
        "study": query.study,
        "solved": solved,
        "current": current,
        "title": title(&setup.study.name),
        "html": keep_units(&html),
    }))
}

fn title(study: &str) -> String {
    format!("{study}: simulation report")
}

/// A number with four significant digits at most, without trailing zeros
/// ("61.83", "0.0005123", "1.500e7" for large ones).
pub(super) fn number(value: f64) -> String {
    if !value.is_finite() {
        return "–".to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let magnitude = value.abs().log10().floor() as i32;
    if !(-4..6).contains(&magnitude) {
        return format!("{value:.3e}");
    }
    let decimals = (3 - magnitude).max(0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Text made safe for HTML.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// "2 faces", "1 edge and 3 vertices": what a support or load names.
fn applied_to(item: &Value) -> String {
    let mut parts = Vec::new();
    for (key, one, many) in [
        ("faces", "face", "faces"),
        ("edges", "edge", "edges"),
        ("vertices", "vertex", "vertices"),
        ("bodies", "body", "bodies"),
    ] {
        let count = item[key].as_array().map_or(0, Vec::len);
        if count > 0 {
            parts.push(format!("{count} {}", if count == 1 { one } else { many }));
        }
    }
    // A load on a sketch's profiles (mitcad#6151); the faces they lie on
    // may be left out.
    if item["area"].is_object() {
        return if parts.is_empty() {
            "a part of a face".to_owned()
        } else {
            format!("a part of {}", parts.join(" and "))
        };
    }
    if item["type"] == "aircraft" {
        return "the aircraft's wings, tailplanes and fins".to_owned();
    }
    if parts.is_empty() {
        "every body".to_owned()
    } else {
        parts.join(" and ")
    }
}

/// The International Table British thermal unit per hour in W.
const BTU_PER_HOUR: f64 = 1_055.055_852_62 / 3600.0;
/// The foot in m.
const FOOT: f64 = 0.3048;

/// The unit of a film coefficient and a contact's conductance; the model's
/// is W/(m²·K).
pub(super) fn film_unit(units: &Units) -> Unit {
    if units.length.name == "in" {
        Unit {
            name: "BTU/(h·ft²·°F)",
            size: BTU_PER_HOUR / (FOOT.powi(2) * 5.0 / 9.0),
        }
    } else {
        Unit {
            name: "W/(m²·K)",
            size: 1.0,
        }
    }
}

/// A value of an elastic support, a point mass, a liquid or an area
/// (mitcad#6151) in words: `None` for another key, `Some(None)` for one
/// told with another value.
fn condition_text(item: &Value, key: &str, value: &Value, units: &Units) -> Option<Option<String>> {
    let inch = units.length.name == "in";
    let unit = |metric: &'static str, imperial: &'static str, size: f64| {
        if inch {
            Unit {
                name: imperial,
                size,
            }
        } else {
            Unit {
                name: metric,
                size: 1.0,
            }
        }
    };
    let single = |unit: Unit| unit.text(value.as_f64().unwrap_or(0.0));
    // A thermal condition's values, in the units its panel takes them in;
    // temperatures in °C as the results'.
    let kind = item["type"].as_str().unwrap_or_default();
    let heat = |metric: &'static str, imperial: &'static str, feet: i32| {
        single(unit(metric, imperial, BTU_PER_HOUR / FOOT.powi(feet)))
    };
    let degrees = || format!("{} °C", number(value.as_f64().unwrap_or(0.0)));
    match (kind, key) {
        ("temperature", "temperature") => {
            return Some(Some(format!("Temperature: {}", degrees())));
        }
        ("convection", "ambient") => {
            return Some(Some(format!("Fluid's temperature: {}", degrees())));
        }
        ("radiation", "ambient") => {
            return Some(Some(format!("Surroundings' temperature: {}", degrees())));
        }
        ("heat_flux", "flux") => {
            let flux = heat("W/m²", "BTU/(h·ft²)", 2);
            return Some(Some(format!("Heat flux: {flux}")));
        }
        ("heat_generation", "power") => {
            let power = heat("W/m³", "BTU/(h·ft³)", 3);
            return Some(Some(format!("Heat generation: {power}")));
        }
        ("convection", "coefficient") => {
            let film = single(film_unit(units));
            return Some(Some(format!("Coefficient: {film}")));
        }
        _ => {}
    }
    let text = match key {
        "stiffness" if item["per_area"] == true => format!(
            "Stiffness per area: {}",
            single(unit(
                "N/mm³",
                "lbf/in³",
                NEWTONS_PER_POUND / 25.4_f64.powi(3)
            ))
        ),
        "stiffness" => format!(
            "Stiffness: {}",
            single(unit("N/mm", "lbf/in", NEWTONS_PER_POUND / 25.4))
        ),
        "per_area" | "area" => return Some(None),
        "along" if value == "all" => "Gives: in every direction".to_owned(),
        "along" => "Gives: along the normal".to_owned(),
        "mass" => format!("Mass: {}", single(unit("kg", "lb", POUND))),
        "inertia" => {
            let values: Vec<f64> = value
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            let unit = unit("kg·mm²", "lb·in²", POUND * 25.4 * 25.4);
            format!("Moments of inertia: {}", unit.vector(&values))
        }
        "liquid" => {
            let density = units.density.text(value["density"].as_f64().unwrap_or(0.0));
            let surface = match value["height"].as_f64() {
                Some(height) => format!("its surface at {}", units.length.text(height)),
                None => "its surface on a picked face or plane".to_owned(),
            };
            format!("Liquid: {density}, {surface}")
        }
        _ => return None,
    };
    Some(Some(text))
}

/// A key of a support's, load's or condition's values in words.
fn key_words(key: &str) -> String {
    let words = key.replace('_', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => words,
    }
}

/// The values of a support, load or thermal condition (its file form
/// without its name, type and entities), each with its unit.
fn values_text(item: &Value, units: &Units) -> String {
    let Some(fields) = item.as_object() else {
        return String::new();
    };
    let mut parts = Vec::new();
    for (key, value) in fields {
        if matches!(
            key.as_str(),
            "name" | "type" | "faces" | "edges" | "vertices" | "bodies" | "axis_reference"
        ) {
            continue;
        }
        if let Some(text) = condition_text(item, key, value, units) {
            parts.extend(text);
            continue;
        }
        let unit = match key.as_str() {
            "force" => Some(units.force),
            "pressure" => Some(units.stress),
            "moment" => Some(units.moment),
            "acceleration" => Some(units.acceleration),
            // An Aircraft Load's own flight (mitcad#8144).
            "speed" if item["type"] == "aircraft" => Some(Unit {
                name: "m/s",
                size: 1.0,
            }),
            "angle" => Some(Unit {
                name: "°",
                size: 1.0,
            }),
            // A rotation load's (mitcad#6074).
            "speed" => Some(Unit {
                name: "rpm",
                size: 1.0,
            }),
            "x" | "y" | "z" | "point" => Some(units.length),
            _ => None,
        };
        let text = match (value, unit) {
            // A thermal condition's factor over time (mitcad#6152).
            (Value::Array(rows), _) if key == "time_table" => {
                simulation_transient::table_words(rows)
            }
            (Value::Number(n), Some(unit)) => unit.text(n.as_f64().unwrap_or(0.0)),
            (Value::Array(items), Some(unit)) if items.iter().all(Value::is_number) => {
                let numbers: Vec<f64> = items.iter().filter_map(Value::as_f64).collect();
                unit.vector(&numbers)
            }
            (Value::Number(n), None) => number(n.as_f64().unwrap_or(0.0)),
            (Value::Bool(true), _) => "held".to_owned(),
            (Value::Bool(false), _) => "free".to_owned(),
            (Value::String(text), _) => text.clone(),
            (Value::Object(axis), _) if axis.contains_key("origin") => {
                let point = |k: &str| -> Vec<f64> {
                    axis.get(k)
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_f64).collect())
                        .unwrap_or_default()
                };
                let direction: Vec<String> =
                    point("direction").iter().map(|v| number(*v)).collect();
                format!(
                    "through {} along ({})",
                    units.length.vector(&point("origin")),
                    direction.join(", ")
                )
            }
            (other, _) => other.to_string(),
        };
        parts.push(format!("{}: {}", key_words(key), text));
    }
    parts.join("; ")
}

/// An optimised infill (mitcad#6068): its wall loops, zones and the uniform
/// infill of the same mass beside it, then every wall loop count tried.
/// Nothing for results without one.
fn optimised_infill(out: &mut String, found: &Value, units: &Units) {
    if !found.is_object() {
        return;
    }
    if found["lightest"].is_object() {
        lightest_print_html(out, found, units);
        return;
    }
    let empty = Vec::new();
    let of = |value: &Value| value.as_f64().map_or_else(|| "none".to_owned(), number);
    let with = |value: &Value, unit: &str| {
        value
            .as_f64()
            .map_or_else(|| "none".to_owned(), |v| format!("{} {unit}", number(v)))
    };
    out.push_str("<h3>Optimized infill</h3>\n");
    let zones: Vec<String> = found["zones"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .map(|zone| {
            format!(
                "{} % in {} % of the infill",
                of(&zone["density"]),
                number((1000.0 * zone["share"].as_f64().unwrap_or(0.0)).round() / 10.0)
            )
        })
        .collect();
    let uniform = &found["uniform"];
    let estimate = &found["estimate"];
    let chosen = found["tried"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .find(|t| t["chosen"] == true)
        .cloned()
        .unwrap_or_default();
    let filament = |side: &str| {
        estimate[side]["filament_length"]
            .as_f64()
            .map_or_else(|| "none".to_owned(), |m| format!("{} m", number(m)))
    };
    let rows = vec![
        vec![
            "Wall loops".to_owned(),
            of(&found["wall_loops"]),
            of(&uniform["wall_loops"]),
        ],
        vec![
            "Infill".to_owned(),
            zones.join("<br>"),
            with(&uniform["density"], "%"),
        ],
        vec![
            "Compliance".to_owned(),
            with(&found["compliance"], "N·mm"),
            with(&uniform["compliance"], "N·mm"),
        ],
        vec![
            "Lowest material safety factor".to_owned(),
            of(&chosen["min_material_safety"]),
            of(&uniform["min_material_safety"]),
        ],
        vec![
            "Lowest layer adhesion safety factor".to_owned(),
            of(&chosen["min_layer_safety"]),
            of(&uniform["min_layer_safety"]),
        ],
        vec![
            "Estimated mass".to_owned(),
            with(&estimate["zones"]["mass"], "g"),
            with(&estimate["uniform"]["mass"], "g"),
        ],
        vec![
            "Estimated filament".to_owned(),
            filament("zones"),
            filament("uniform"),
        ],
    ];
    table(
        out,
        &["Value", "Optimized", "Uniform infill of the same mass"],
        &rows,
    );
    let tried: Vec<Vec<String>> = found["tried"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .map(|t| {
            let loops = of(&t["wall_loops"]);
            let left_out = |why: &str| {
                let mut row = vec![loops.clone(), why.to_owned()];
                row.resize(5, String::new());
                row
            };
            match t["outcome"].as_str() {
                Some("no_interior") => left_out("no interior left"),
                Some("too_heavy") => left_out("heavier than the budget"),
                _ => vec![
                    if t["chosen"] == true {
                        format!("{loops} (chosen)")
                    } else {
                        loops
                    },
                    with(&t["mean_density"], "%"),
                    of(&t["stiffness"]),
                    of(&t["min_material_safety"]),
                    of(&t["min_layer_safety"]),
                ],
            }
        })
        .collect();
    table(
        out,
        &[
            "Wall loops tried",
            "Mean infill",
            "Stiffness (uniform = 1)",
            "Material safety factor",
            "Layer adhesion safety factor",
        ],
        &tried,
    );
    for note in found["notes"].as_array().unwrap_or(&empty) {
        let _ = writeln!(
            out,
            "<p class=\"note\">Note: {}.</p>",
            escape(note.as_str().unwrap_or_default())
        );
    }
    out.push_str("<p class=\"note\">The infill's density is optimized for the largest stiffness at the mass of the study's print, then rounded into levels and zones; every wall loop count is tried. The zones are estimates of a linear analysis, made for stiffness: the strength is read from the safety factors.</p>\n");
}

/// A word of more letters than this may be parted in a table's cell.
const LONG_WORD: usize = 20;

/// A table: its header cells and rows of cells (already escaped).
pub(super) fn table(out: &mut String, header: &[&str], rows: &[Vec<String>]) {
    // The headings in a group of their own: a browser and the application
    // write them again on each page the table goes on to (mitcad#7830).
    out.push_str("<table>\n<thead><tr>");
    for cell in header {
        let _ = write!(out, "<th>{}</th>", escape(cell));
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for row in rows {
        out.push_str("<tr>");
        for cell in row {
            // Only a long name may be parted anywhere: a value or a word is
            // whole, so that its column is as wide as it (mitcad#8158).
            let long = cell
                .split([' ', '\u{a0}', '<', '>'])
                .any(|word| word.chars().count() > LONG_WORD);
            let class = if long { " class=\"long\"" } else { "" };
            let _ = write!(out, "<td{class}>{cell}</td>");
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody></table>\n");
}

/// The units a value stands before in the report's tables.
const UNITS: [&str; 53] = [
    "%", "°", "°C", "°F", "K", "mm", "cm", "m", "in", "ft", "µm", "mm²", "in²", "mm³", "in³", "N",
    "kN", "lbf", "N·mm", "N·m", "lbf·in", "lbf·ft", "MPa", "GPa", "kPa", "Pa", "psi", "bar", "g",
    "kg", "lb", "s", "ms", "min", "h", "Hz", "rpm", "W", "kW", "J", "mJ", "mm/s²", "in/s²", "m/s",
    "ft/s", // A loudspeaker's (mitcad#7998).
    "dB", "Ω", "L", "ft³", "V", "mH", "µF", "cm²",
];

/// The page with each value of its tables kept on one line with its unit
/// (mitcad#7830): a no-break space between them, so that a narrow cell wraps
/// before the value.
pub(super) fn keep_units(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 64);
    let mut rest = html;
    while let Some(start) = rest.find("<td") {
        let cell = &rest[start..];
        let end = cell.find("</td>").unwrap_or(cell.len());
        out.push_str(&rest[..start]);
        let mut before = ' ';
        for (at, c) in cell[..end].char_indices() {
            if c == ' ' && (before.is_ascii_digit() || before == ')') {
                let word = &cell[at + 1..end];
                let word = &word[..word.find([' ', '<', ',', ';']).unwrap_or(word.len())];
                let unit = word.trim_end_matches([')', '.', ':']);
                // A unit over another ("W/m²", "g/cm³") too.
                let first = word.split('/').next().unwrap_or(word);
                if UNITS.contains(&unit) || (first != word && UNITS.contains(&first)) {
                    out.push('\u{a0}');
                    before = c;
                    continue;
                }
            }
            out.push(c);
            before = c;
        }
        rest = &cell[end..];
    }
    out.push_str(rest);
    out
}

fn kind_words(kind: StudyKind) -> &'static str {
    match kind {
        StudyKind::Static => "Linear static analysis",
        StudyKind::Modal => "Modal analysis: natural frequencies and mode shapes",
        StudyKind::Buckling => "Linear buckling analysis: load multipliers and buckling shapes",
        // Over time its own words (mitcad#6152, `report_html`).
        StudyKind::Thermal => "Steady-state thermal analysis",
        StudyKind::ThermalStress => "Thermal stress analysis",
        StudyKind::Nonlinear => "Nonlinear static analysis in load steps",
        // mitcad#3281.
        StudyKind::Topology => {
            "Topology Optimization: the stiffest shape for a target volume, checked by a static analysis"
        }
        // mitcad#5986.
        StudyKind::PrintStrength => {
            "Print strength: a static analysis of the part as printed, with its material and layer adhesion safety factors"
        }
        // mitcad#6074.
        StudyKind::Propeller => {
            "Propeller performance: thrust, torque and shaft power by blade element momentum theory"
        }
        // mitcad#8139.
        StudyKind::WindTurbine => {
            "Wind turbine performance: shaft power, torque and thrust of a rotor in the wind by blade element momentum theory"
        }
        // mitcad#8138.
        StudyKind::Fan => {
            "Fan performance: pressure, shaft power and efficiency over the flow by blade elements in a duct or a wheel's mean line"
        }
        // mitcad#6076.
        StudyKind::Airflow => "External Flow: the drag, the lift and the flow around the bodies",
        // mitcad#6075.
        StudyKind::Pump => {
            "Pump performance: flow, head, shaft power and efficiency of an impeller by a mean-line calculation"
        }
        // mitcad#6073.
        StudyKind::Aerodynamics => {
            "Aircraft: stall, speeds, balance and stability by a vortex lattice with the wing's section data"
        }
        // mitcad#6150.
        StudyKind::Fatigue => {
            "Fatigue: the life of the bodies under a static study's loads repeated, by the stress life method"
        }
        // mitcad#6433.
        StudyKind::Vibration => {
            "Vibration: how strongly the bodies shake over a range of frequencies, by their modes"
        }
        // mitcad#6432.
        StudyKind::Drop => {
            "Drop Test: the bodies fall on a hard floor or are struck by a hard ball, solved in time"
        }
        // mitcad#6431.
        StudyKind::Cooling => "Cooling: the temperatures of the bodies in still or moving air",
        // mitcad#7998.
        StudyKind::Loudspeaker => {
            "Loudspeaker: the response of the box, the air and the walls inside it and the sound around it"
        }
    }
}

// The page's style, written without spaces and every rule's first property
// hyphenated: it is no text for the user (a literal with words side by
// side, also around a rule that reads as a format placeholder such as
// `{color:…}`, would be listed as a model message).
const STYLE: &str = "body{font-family:sans-serif;font-size:10pt;color:#202020;margin:2em;}\
h1{font-size:16pt;}h2{font-size:13pt;margin-top:1.5em;border-bottom-width:1px;\
border-bottom-style:solid;border-bottom-color:#808080;}h3{font-size:11pt;}\
table{border-collapse:collapse;margin-top:0.5em;margin-bottom:0.5em;}\
th,td{border-width:1px;border-style:solid;border-color:#a0a0a0;padding-top:2px;\
padding-bottom:2px;padding-left:6px;padding-right:6px;text-align:left;vertical-align:top;}\
th{background-color:#e8e8e8;}.note{font-style:normal;color:#505050;}\
.warning{font-weight:bold;color:#8a4b00;}\
.long{overflow-wrap:anywhere;}tr{break-inside:avoid;}h1,h2,h3{break-after:avoid;}\
figure{margin-top:1em;margin-bottom:1em;break-inside:avoid;}img{max-width:100%;height:auto;}";

/// The report of a study: its set-up, and with `results` (the
/// `simulation_results` answer of every load case) its mesh, results,
/// `probes` (the `probe` objects of `simulation_results` with `at`) and
/// convergence history; `pictures` at the end.
pub(crate) fn report_html(
    setup: &ReportSetup,
    results: Option<&Value>,
    current: bool,
    probes: &[Value],
    pictures: &[Picture],
) -> String {
    let units = Units::of(setup.units);
    let study = &setup.study;
    let mut out = String::new();
    let _ = write!(
        out,
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<h1>{}</h1>\n",
        escape(&title(&study.name)),
        escape(&title(&study.name))
    );
    let _ = writeln!(
        out,
        "<p class=\"warning\">{}</p>",
        escape(EXPERIMENTAL_NOTICE)
    );
    let _ = writeln!(
        out,
        "<p>{}.</p>",
        if over_time(study).is_some() {
            "Thermal analysis over time"
        } else {
            kind_words(study.kind)
        }
    );
    // An airflow study's page names each value's unit (mitcad#6076).
    let airflow = study.kind == StudyKind::Airflow;
    if !airflow {
        let _ = writeln!(
            out,
            "<p class=\"note\">Units: lengths in {}, forces in {}, stresses in {}, moments in {}, temperatures in °C.</p>",
            units.length.name, units.force.name, units.stress.name, units.moment.name
        );
    }
    match results {
        None => out.push_str(
            "<p class=\"warning\">The study has not been solved: the report holds its set-up only.</p>\n",
        ),
        Some(_) if !current => out.push_str(
            "<p class=\"warning\">The results are out of date: the design or the study changed since they were solved.</p>\n",
        ),
        Some(_) => {}
    }

    out.push_str("<h2>Set-up</h2>\n");
    // A propeller, an airflow, a pump, an aerodynamics and a fatigue study
    // have no materials, supports, loads or mesh (mitcad#6074, mitcad#6076,
    // mitcad#6075, mitcad#6073, mitcad#6150).
    let meshed = study.kind.is_meshed();
    let flies = study.kind == StudyKind::Aerodynamics;
    if airflow {
        let bodies: Vec<String> = setup.bodies.iter().map(|b| b.name.clone()).collect();
        simulation_airflow::setup_html(&mut out, &study.airflow, &bodies);
    } else if study.kind == StudyKind::Cooling {
        simulation_cooling::setup_html(&mut out, setup, &units);
    } else if study.kind == StudyKind::Pump {
        pump::setup_html(&mut out, setup, &units);
    } else if study.kind == StudyKind::WindTurbine {
        wind_turbine::setup_html(&mut out, study, &units);
    } else if study.kind == StudyKind::Fan {
        fan::setup_html(&mut out, study, &units);
    } else if study.kind == StudyKind::Loudspeaker {
        loudspeaker::setup_html(&mut out, setup, &units);
    } else if study.kind == StudyKind::Fatigue {
        fatigue::setup_html(&mut out, setup, &units);
    } else if meshed {
        setup_html(&mut out, setup, &units);
    } else if flies {
        let names: Vec<String> = setup.bodies.iter().map(|b| b.name.clone()).collect();
        aerodynamics::setup_html(&mut out, study, &names, &units);
    } else {
        propeller::setup_html(&mut out, study, &units);
    }
    if let Some(results) = results.filter(|_| !meshed) {
        out.push_str("<h2>Results</h2>\n");
        if airflow {
            simulation_airflow::results_html(&mut out, results);
            simulation_airflow::probes_html(&mut out, probes);
        } else if study.kind == StudyKind::Cooling {
            simulation_cooling::results_html(&mut out, results, &units);
            simulation_cooling::probes_html(&mut out, probes);
        } else if study.kind == StudyKind::Pump {
            pump::results_html(&mut out, results, &units);
        } else if study.kind == StudyKind::WindTurbine {
            wind_turbine::results_html(&mut out, results, &units);
        } else if study.kind == StudyKind::Fan {
            fan::results_html(&mut out, results, &units);
        } else if study.kind == StudyKind::Loudspeaker {
            loudspeaker::results_html(&mut out, results, setup, &units);
        } else if study.kind == StudyKind::Fatigue {
            fatigue::results_html(&mut out, results, &units);
        } else if flies {
            aerodynamics::results_html(&mut out, results, &units);
        } else {
            propeller::results_html(&mut out, results, &units);
        }
    }
    if let Some(results) = results.filter(|_| meshed) {
        out.push_str("<h2>Mesh</h2>\n");
        mesh_html(&mut out, results, &units);
        out.push_str("<h2>Results</h2>\n");
        results_html(&mut out, results, &units);
        convergence_html(&mut out, results, &units);
        if study.kind == StudyKind::Vibration {
            vibration::results_html(&mut out, &results["vibration"], &units);
            vibration::probes_html(&mut out, probes, &units);
        } else {
            probes_html(&mut out, probes, &units);
        }
    }
    if !pictures.is_empty() {
        out.push_str("<h2>Pictures</h2>\n");
        for (index, picture) in pictures.iter().enumerate() {
            // Numbered when there are more than one (mitcad#5179), the
            // legend's words under the title.
            let caption = if pictures.len() > 1 {
                format!("Picture {}: {}", index + 1, picture.title)
            } else {
                picture.title.clone()
            };
            let legend = picture
                .legend
                .as_deref()
                .filter(|legend| !legend.is_empty())
                .map(|legend| format!("<br><span class=\"note\">{}</span>", escape(legend)))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "<figure><img src=\"{}\" alt=\"{}\"><figcaption>{}{legend}</figcaption></figure>",
                escape(&picture.src),
                escape(&picture.title),
                escape(&caption)
            );
            if !picture.values.is_empty() {
                let rows: Vec<Vec<String>> = picture
                    .values
                    .iter()
                    .map(|row| vec![escape(&row.name), escape(&row.value)])
                    .collect();
                table(&mut out, &["Place", "Value"], &rows);
            }
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

fn setup_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let study = &setup.study;
    let thermal = matches!(study.kind, StudyKind::Thermal | StudyKind::ThermalStress);
    out.push_str("<h3>Bodies and materials</h3>\n");
    let optional = |value: Option<f64>, unit: Option<Unit>| match (value, unit) {
        (Some(v), Some(unit)) => unit.text(v),
        (Some(v), None) => number(v),
        (None, _) => "not given".to_owned(),
    };
    let mut header = vec![
        "Body",
        "Material",
        "Young's modulus",
        "Poisson's ratio",
        "Yield strength",
        "Density",
    ];
    if thermal {
        header.extend(["Thermal conductivity", "Thermal expansion"]);
    }
    header.push("Source");
    let rows: Vec<Vec<String>> = setup
        .bodies
        .iter()
        .map(|body| {
            let p = &body.properties;
            let mut row = vec![
                escape(&body.name),
                escape(&body.material),
                optional(p.youngs_modulus, Some(units.stress)),
                optional(p.poissons_ratio, None),
                optional(p.yield_strength, Some(units.stress)),
                units.density.text(body.density),
            ];
            if thermal {
                // In the model's thermal units in either unit system.
                let conductivity = Unit {
                    name: "W/(m·K)",
                    size: 1.0,
                };
                let expansion = Unit {
                    name: "µm/(m·°C)",
                    size: 1.0,
                };
                row.push(optional(p.thermal_conductivity, Some(conductivity)));
                row.push(optional(p.thermal_expansion, Some(expansion)));
            }
            row.push(escape(body.source.as_deref().unwrap_or("–")));
            row
        })
        .collect();
    table(out, &header, &rows);
    // Rubber's laws and their fits (mitcad#6434).
    simulation_rubber::setup_html(out, setup, units);
    report_setup::idealised_html(out, setup, units);
    report_setup::nonlinear_html(out, setup, units);
    report_setup::print_html(out, setup, units);

    let items = |list: Vec<Value>| -> Vec<Vec<String>> {
        list.iter()
            .map(|item| {
                vec![
                    escape(item["name"].as_str().unwrap_or_default()),
                    escape(&key_words(item["type"].as_str().unwrap_or_default())),
                    applied_to(item),
                    escape(&values_text(item, units)),
                ]
            })
            .collect()
    };
    let supports: Vec<Value> = study
        .supports
        .iter()
        .filter_map(|s| serde_json::to_value(s).ok())
        .collect();
    let loads: Vec<Value> = study
        .loads
        .iter()
        .filter_map(|l| serde_json::to_value(l).ok())
        // A force that points by geometry in words (mitcad#6149).
        .map(super::simulation_reactions::load_in_words)
        .collect();
    let conditions: Vec<Value> = study
        .thermal
        .iter()
        .filter_map(|t| serde_json::to_value(t).ok())
        .map(|mut condition| {
            // A steady study reads no tables over time (mitcad#6152).
            if over_time(study).is_none()
                && let Some(fields) = condition.as_object_mut()
            {
                fields.remove("time_table");
            }
            condition
        })
        .collect();
    let header = ["Name", "Type", "Applied to", "Values"];
    out.push_str("<h3>Supports</h3>\n");
    if supports.is_empty() {
        out.push_str("<p>None.</p>\n");
    } else {
        table(out, &header, &items(supports));
        // What an ideal support does that a real one does not.
        let pins = study
            .supports
            .iter()
            .any(|s| matches!(s.kind, SupportSpec::Pin { radial: true, .. }));
        let slides = study
            .supports
            .iter()
            .any(|s| matches!(s.kind, SupportSpec::Frictionless));
        if pins {
            out.push_str("<p class=\"note\">A pin that holds radially holds the whole hole, so it also pulls where a real pin comes loose: the stresses beside the hole are too low.</p>\n");
        }
        if slides {
            out.push_str("<p class=\"note\">A frictionless support pulls as well as it pushes: its faces cannot lift off.</p>\n");
        }
    }
    if !conditions.is_empty() || matches!(study.kind, StudyKind::Thermal) {
        out.push_str("<h3>Thermal conditions</h3>\n");
        if conditions.is_empty() {
            out.push_str("<p>None.</p>\n");
        } else {
            table(out, &header, &items(conditions));
        }
    }
    report_setup::temperatures_html(out, study);
    // A drop study uses no loads (mitcad#6432).
    simulation_drop::setup_html(out, setup, units);
    if !matches!(study.kind, StudyKind::Thermal | StudyKind::Drop) {
        out.push_str("<h3>Loads</h3>\n");
        if loads.is_empty() {
            out.push_str("<p>None.</p>\n");
        } else {
            table(out, &header, &items(loads));
        }
    }
    report_setup::bolts_html(out, setup, units);
    // Every load of a vibration study swings at once, or its supports do
    // (mitcad#6433).
    if study.kind == StudyKind::Vibration {
        vibration::setup_html(out, study, units);
    } else if !matches!(study.kind, StudyKind::Thermal) {
        out.push_str("<h3>Load cases</h3>\n");
        if study.load_cases.is_empty() {
            out.push_str("<p>One load case of every load at its full value.</p>\n");
        } else {
            let rows: Vec<Vec<String>> = study
                .load_cases
                .iter()
                .map(|case| {
                    let loads: Vec<String> = case
                        .loads
                        .iter()
                        .map(|(load, factor)| format!("{load} × {}", number(*factor)))
                        .collect();
                    vec![escape(&case.name), escape(&loads.join(", "))]
                })
                .collect();
            table(out, &["Load case", "Loads and factors"], &rows);
        }
        if let Some(used) = report_setup::used_load_case(study) {
            let _ = writeln!(out, "<p>{}</p>", escape(&used));
        }
    }
    if study.bodies.len() > 1 || !study.contacts.is_empty() {
        out.push_str("<h3>Contacts</h3>\n");
        if study.contacts.is_empty() {
            out.push_str("<p>None: the bodies are not joined.</p>\n");
        } else {
            let rows: Vec<Vec<String>> = study
                .contacts
                .iter()
                .map(|c| {
                    vec![
                        escape(&c.name),
                        escape(&key_words(c.kind.name())),
                        report_setup::contact_values(study, c, units),
                        if c.suppressed {
                            "suppressed".to_owned()
                        } else if c.automatic {
                            "found automatically".to_owned()
                        } else {
                            "added by hand".to_owned()
                        },
                    ]
                })
                .collect();
            table(out, &["Contact", "Type", "Values", "State"], &rows);
        }
        let _ = writeln!(
            out,
            "<p>Faces of different bodies within {} of each other count as touching.{}</p>",
            units.length.text(study.contact_tolerance),
            if study.contacts.is_empty() {
                ""
            } else {
                " Bodies that touch without a contact in the table are not joined."
            }
        );
    }

    out.push_str("<h3>Mesh and solver settings</h3>\n");
    let mesh = &study.mesh;
    let mut rows = vec![
        vec![
            "Element size".to_owned(),
            mesh.max_size.map_or_else(
                || "a twentieth of each body's box diagonal".to_owned(),
                |size| units.length.text(size),
            ),
        ],
        vec![
            "Smallest element".to_owned(),
            mesh.min_size.map_or_else(
                || "the mesher's own".to_owned(),
                |size| units.length.text(size),
            ),
        ],
        vec!["Elements per 90° of arc".to_owned(), number(mesh.curvature)],
        vec!["Growth rate".to_owned(), number(mesh.growth)],
    ];
    for local in &mesh.local {
        // With whole bodies (mitcad#3881).
        let at = serde_json::to_value(local).unwrap_or_default();
        rows.push(vec![
            format!("Local size on {}", applied_to(&at)),
            units.length.text(local.size),
        ]);
    }
    if let Some(convergence) = &study.convergence {
        let settings = serde_json::to_value(convergence).unwrap_or_default();
        rows.push(vec![
            "Mesh convergence".to_owned(),
            format!(
                "refined {} until the {} changes less than {} %, at most {} solves",
                match settings["refinement"].as_str() {
                    Some("local") => "where the error is large",
                    _ => "everywhere",
                },
                watch_words(settings["watch"].as_str().unwrap_or_default()),
                number(100.0 * convergence.tolerance),
                convergence.max_solves
            ),
        ]);
    }
    // A thermal study's end time, step and start (mitcad#6152).
    rows.extend(simulation_transient::setup_rows(study));
    let solver = serde_json::to_value(study.solver).unwrap_or_default();
    rows.push(vec![
        "Solver".to_owned(),
        match solver["method"].as_str() {
            // No system of equations is solved (mitcad#6432).
            _ if study.kind == StudyKind::Drop => "in time, step by step",
            Some("direct") => "direct",
            Some("iterative") => "iterative",
            _ => "direct when its factor fits in memory, iterative otherwise",
        }
        .to_owned(),
    ]);
    table(out, &["Setting", "Value"], &rows);
}

fn watch_words(watch: &str) -> &'static str {
    match watch {
        "max_displacement" => "largest displacement",
        "probe" => "von Mises stress at the probe point",
        _ => "largest von Mises stress",
    }
}

fn mesh_html(out: &mut String, results: &Value, units: &Units) {
    let mesh = &results["mesh"];
    let _ = writeln!(
        out,
        "<p>{} nodes, {} quadratic tetrahedra; the solver's unknowns: {}{}.</p>",
        mesh["nodes"].as_u64().unwrap_or(0),
        mesh["elements"].as_u64().unwrap_or(0),
        results["solver"]["dofs"].as_u64().unwrap_or(0),
        // The device the solves ran on (mitcad#3882).
        match results["solver"]["device"].as_str() {
            Some(device) if !device.is_empty() => format!(", solved on {}", escape(device)),
            _ => String::new(),
        }
    );
    // Why the CPU solved it in the GPU's place (mitcad#7295).
    if let Some(gpu) = results["solver"]["fallback"]["device"].as_str() {
        let _ = writeln!(
            out,
            "<p>The study did not fit in the memory of {}, so the CPU solved it.</p>",
            escape(gpu)
        );
    }
    for warning in mesh["warnings"].as_array().into_iter().flatten() {
        let text = escape(warning.as_str().unwrap_or_default());
        let _ = writeln!(out, "<p class=\"warning\">{text}</p>");
    }
    let Some(bodies) = mesh["bodies"].as_array() else {
        return;
    };
    // Two tables with the body in both: eleven columns have no room beside
    // each other on a page (mitcad#8158).
    let sizes: Vec<Vec<String>> = bodies
        .iter()
        .map(|body| {
            vec![
                escape(body["body"].as_str().unwrap_or_default()),
                body["nodes"].as_u64().unwrap_or(0).to_string(),
                body["elements"].as_u64().unwrap_or(0).to_string(),
                body["size"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |v| units.length.text(v)),
                body["volume_difference"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |v| format!("{} %", number(100.0 * v))),
                body["node_distance"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |v| units.length.text(v)),
            ]
        })
        .collect();
    let qualities: Vec<Vec<String>> = bodies
        .iter()
        .map(|body| {
            let q = &body["quality"];
            let float = |v: &Value| v.as_f64().map_or_else(|| "–".to_owned(), number);
            vec![
                escape(body["body"].as_str().unwrap_or_default()),
                format!(
                    "{}° to {}°",
                    float(&q["min_dihedral"]),
                    float(&q["max_dihedral"])
                ),
                format!(
                    "{} (mean {})",
                    float(&q["min_radius_ratio"]),
                    float(&q["mean_radius_ratio"])
                ),
                q["slivers"].as_u64().unwrap_or(0).to_string(),
                body["missing_faces"].as_u64().unwrap_or(0).to_string(),
                // Its meshing time (mitcad#5178).
                body["seconds"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |s| format!("{} s", number(s))),
            ]
        })
        .collect();
    out.push_str("<h3>Mesh size</h3>\n");
    table(
        out,
        &[
            "Body",
            "Nodes",
            "Elements",
            "Largest element",
            "Volume against the body's",
            "Largest node distance",
        ],
        &sizes,
    );
    out.push_str("<h3>Mesh quality</h3>\n");
    table(
        out,
        &[
            "Body",
            "Dihedral angles",
            "Smallest radius ratio",
            "Slivers",
            "Faces left out",
            "Meshing time",
        ],
        &qualities,
    );
}

/// "61.8 MPa at (100, 5, 10) mm".
pub(super) fn value_at(value: &Value, unit: Unit, length: Unit) -> String {
    let Some(v) = value["value"].as_f64() else {
        return "–".to_owned();
    };
    let at: Vec<f64> = value["at"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    if at.len() == 3 {
        format!("{} at {}", unit.text(v), length.vector(&at))
    } else {
        unit.text(v)
    }
}

/// Each beam's and shell's largest stress and displacement by load case;
/// nothing for a study without them.
fn idealised_html(out: &mut String, results: &Value, units: &Units) {
    let mut rows = Vec::new();
    for (key, kind) in [("members", "Beam"), ("shells", "Shell")] {
        for body in results[key].as_array().into_iter().flatten() {
            for case in body["cases"].as_array().into_iter().flatten() {
                let stress = [
                    "max_equivalent",
                    "max_von_mises_bottom",
                    "max_von_mises_top",
                ]
                .iter()
                .filter_map(|key| case[*key].as_f64())
                .fold(0.0, f64::max);
                rows.push(vec![
                    escape(body["name"].as_str().unwrap_or_default()),
                    match body["thickness"].as_f64() {
                        Some(thickness) => format!("{kind}, {}", units.length.text(thickness)),
                        None => kind.to_owned(),
                    },
                    escape(case["load_case"].as_str().unwrap_or_default()),
                    units.stress.text(stress),
                    units
                        .length
                        .text(case["max_displacement"].as_f64().unwrap_or(0.0)),
                ]);
            }
        }
    }
    if rows.is_empty() {
        return;
    }
    out.push_str("<h3>Beams and shells</h3>\n");
    table(
        out,
        &[
            "Body",
            "Counted as",
            "Load case",
            "Largest stress",
            "Largest displacement",
        ],
        &rows,
    );
    out.push_str("<p class=\"note\">A beam's stress is its largest normal and shear stress combined as the von Mises stress, a shell's the von Mises stress on its two faces.</p>\n");
}

/// The flights of a study's Aircraft Loads (mitcad#8144).
fn air_loads_html(out: &mut String, results: &Value, units: &Units) {
    let Some(loads) = results["air_loads"].as_array().filter(|l| !l.is_empty()) else {
        return;
    };
    out.push_str("<h3>Aircraft loads</h3>\n");
    let value = |load: &Value, key: &str| load[key].as_f64().unwrap_or(0.0);
    let rows: Vec<Vec<String>> = loads
        .iter()
        .map(|load| {
            let surfaces: Vec<&str> = load["surfaces"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            vec![
                escape(load["load"].as_str().unwrap_or_default()),
                escape(&surfaces.join(", ")),
                format!("{} m/s", number(value(load, "speed"))),
                format!("{}°", number(value(load, "angle"))),
                units.force.text(value(load, "lift")),
                units.force.text(value(load, "drag")),
                load["load_factor"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), number),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Load",
            "Acts on",
            "Speed",
            "Angle of attack",
            "Lift of the aircraft",
            "Drag of the aircraft",
            "Load factor",
        ],
        &rows,
    );
}

fn results_html(out: &mut String, results: &Value, units: &Units) {
    let empty = Vec::new();
    for warning in results["warnings"].as_array().unwrap_or(&empty) {
        let text = escape(warning.as_str().unwrap_or_default());
        let _ = writeln!(out, "<p class=\"warning\">{text}</p>");
    }
    let cases = results["cases"].as_array().unwrap_or(&empty);
    let modes = results["modes"].as_array();
    air_loads_html(out, results, units);
    // What the numbers below assume of the materials and what the supports,
    // bolts and conditions leave out of them, before them.
    let assumed = ["material_notes", "method_notes"]
        .into_iter()
        .flat_map(|key| results[key].as_array().unwrap_or(&empty));
    for note in assumed {
        let _ = writeln!(
            out,
            "<p class=\"warning\">Note: {}.</p>",
            escape(note.as_str().unwrap_or_default())
        );
    }
    if let Some(modes) = modes {
        out.push_str("<h3>Modes</h3>\n");
        let buckling = results["analysis"].as_str() == Some("buckling");
        let rows: Vec<Vec<String>> = modes
            .iter()
            .map(|mode| {
                let name = escape(mode["name"].as_str().unwrap_or_default());
                if buckling {
                    vec![
                        name,
                        mode["multiplier"].as_f64().map_or_else(String::new, number),
                        if mode["reversed"].as_bool().unwrap_or(false) {
                            "buckles under the load reversed".to_owned()
                        } else {
                            String::new()
                        },
                    ]
                } else {
                    vec![
                        name,
                        mode["frequency"]
                            .as_f64()
                            .map_or_else(String::new, |f| format!("{} Hz", number(f))),
                        if mode["rigid"].as_bool().unwrap_or(false) {
                            "rigid body mode".to_owned()
                        } else {
                            String::new()
                        },
                    ]
                }
            })
            .collect();
        table(
            out,
            &[
                "Mode",
                if buckling {
                    "Load multiplier"
                } else {
                    "Frequency"
                },
                "Note",
            ],
            &rows,
        );
        out.push_str("<p class=\"note\">A mode shape is scaled to a largest displacement of 1 mm: its displacements and stresses are relative.</p>\n");
        if buckling {
            out.push_str("<p class=\"note\">The load multipliers are upper bounds, for a perfect shape that does not yield. Thin shells often buckle at a third of them.</p>\n");
            if let Some(multiplier) = results["yields_first"]["multiplier"].as_f64() {
                let _ = writeln!(
                    out,
                    "<p class=\"warning\">{} yields first, at its most stressed place from about {} times the loads.</p>",
                    escape(results["yields_first"]["body"].as_str().unwrap_or_default()),
                    number(multiplier)
                );
            }
        }
        if let Some(limit) = results["no_multiplier_up_to"].as_f64() {
            let _ = writeln!(
                out,
                "<p class=\"note\">In the direction of the loads the bodies do not buckle up to {} times the loads.</p>",
                number(limit)
            );
        }
    }
    // The lightest shape (mitcad#6645).
    let lightest = &results["topology"]["lightest"];
    if lightest.is_object() {
        out.push_str("<h3>Lightest shape</h3>\n");
        lightest_html(
            out,
            lightest,
            false,
            results["topology"]["volume_fraction"].as_f64(),
            units,
        );
    }
    if !cases.is_empty() && modes.is_none() {
        let nonlinear = results["analysis"].as_str() == Some("nonlinear");
        // The highest stress of the whole time and the end (mitcad#6432).
        let in_time = results["drop"].is_object();
        let _ = writeln!(
            out,
            "<h3>{}</h3>",
            if nonlinear {
                "Load steps"
            } else if in_time {
                "Moments"
            } else {
                "Load cases"
            }
        );
        // A study that stopped short of its load: the load of the set-up is
        // not the one the results are at.
        let steps = results["nonlinear"]["steps"].as_array().unwrap_or(&empty);
        let share = |step: Option<&Value>| {
            let factor = step.and_then(|step| step["factor"].as_f64());
            format!("{} %", number(100.0 * factor.unwrap_or(0.0)))
        };
        if results["nonlinear"]["completed"] == json!(false) {
            let _ = writeln!(
                out,
                "<p class=\"warning\">The study stopped at {} of the load. The results do not show that the part carries more than that.</p>",
                share(steps.last())
            );
        }
        // A part as printed has its own safety factors, below: the solid
        // plastic's strength is not its infill's.
        let as_printed = results["printed"].is_object();
        // Of several bodies, the one the number is of.
        let list = |key: &str| results[key].as_array().unwrap_or(&empty);
        let count = list("bodies").len() + list("members").len() + list("shells").len();
        let in_body = |value: &Value| match value["body"].as_str() {
            Some(body) if count > 1 => format!(", {}", escape(body)),
            _ => String::new(),
        };
        let rows: Vec<Vec<String>> = cases
            .iter()
            .map(|case| {
                let stress = &case["max_von_mises"];
                let safety = &case["min_safety_factor"];
                let name = case["name"].as_str().unwrap_or_default();
                let step = steps.iter().find(|step| step["name"] == case["name"]);
                let mut row = vec![
                    if nonlinear {
                        format!("{} ({} of the load)", escape(name), share(step))
                    } else {
                        escape(name)
                    },
                    value_at(&case["max_displacement"], units.length, units.length),
                    value_at(stress, units.stress, units.length) + &in_body(stress),
                ];
                if !as_printed {
                    row.push(match safety["value"].as_f64() {
                        Some(factor) => number(factor) + &in_body(safety),
                        None => "no yield strength given".to_owned(),
                    });
                }
                row
            })
            .collect();
        let mut headings = vec![
            if nonlinear {
                "Load step"
            } else if in_time {
                "Moment"
            } else {
                "Load case"
            },
            "Largest displacement",
            "Largest von Mises stress",
        ];
        if !as_printed {
            headings.push("Lowest safety factor");
        }
        table(out, &headings, &rows);
        let factor = if as_printed {
            ""
        } else {
            " The safety factor is the yield strength over the von Mises stress."
        };
        let _ = writeln!(
            out,
            "<p class=\"note\">Stresses are averaged at the nodes within each body.{factor} A stress at a sharp corner, a point load or a support's edge does not settle as the mesh is refined: read it away from there.</p>"
        );
        if nonlinear {
            out.push_str("<p class=\"note\">A plastic body's safety factor is measured from the stress its law starts to yield at. At 1 or below the body yields; the factor does not say how much more load the part carries.</p>\n");
        }
        idealised_html(out, results, units);
        report_setup::bolt_forces_html(out, cases, units);
        // The rubber's stretch, the contacts and the force over the squeeze
        // (mitcad#6434).
        simulation_rubber::results_html(out, results, units);
        simulation_drop::results_html(out, results, units);
        // A part as printed (mitcad#5986): its two safety factors' minima
        // and its mass.
        let printed = &results["printed"];
        if printed.is_object() {
            out.push_str("<h3>As printed</h3>\n");
            let lowest = |key: &str| {
                let value = &printed[key];
                match value["value"].as_f64() {
                    Some(factor) => format!(
                        "{} ({})",
                        number(factor),
                        escape(value["load_case"].as_str().unwrap_or_default())
                    ),
                    None => "none".to_owned(),
                }
            };
            let rows = vec![
                vec![
                    "Lowest material safety factor".to_owned(),
                    lowest("min_material_safety"),
                ],
                vec![
                    "Lowest layer adhesion safety factor".to_owned(),
                    lowest("min_layer_safety"),
                ],
                vec![
                    "Mass as printed".to_owned(),
                    format!("{} g", number(printed["mass"].as_f64().unwrap_or(0.0))),
                ],
            ];
            table(out, &["Value", "As printed"], &rows);
            out.push_str("<p class=\"note\">The material's safety factor is the tensile strength over the von Mises stress, the layer adhesion's combines the tension across the layers and the shear along them; both are scaled by the infill where the part is not shell and are at most 10. A linear, advisory estimate: no residual stresses, warping or print defects.</p>\n");
            // What they assume: a short load, a mesh as fine as the shell.
            for note in printed["notes"].as_array().into_iter().flatten() {
                let mut rest = note.as_str().unwrap_or_default().chars();
                let first: String = rest
                    .next()
                    .into_iter()
                    .flat_map(char::to_uppercase)
                    .collect();
                let _ = writeln!(
                    out,
                    "<p class=\"note\">{first}{}.</p>",
                    escape(rest.as_str())
                );
            }
            optimised_infill(out, &printed["optimised"], units);
        }
        for case in cases {
            let Some(reactions) = case["reactions"].as_array().filter(|r| !r.is_empty()) else {
                continue;
            };
            let _ = writeln!(
                out,
                "<h3>Reactions: {}</h3>",
                escape(case["name"].as_str().unwrap_or_default())
            );
            let vector = |v: &Value, unit: Unit| {
                let numbers: Vec<f64> = v
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default();
                unit.vector(&numbers)
            };
            let row = |name: &str, r: &Value| {
                vec![
                    escape(name),
                    vector(&r["force"], units.force),
                    vector(&r["moment"], units.moment),
                ]
            };
            let mut rows: Vec<Vec<String>> = reactions
                .iter()
                .map(|r| row(r["support"].as_str().unwrap_or_default(), r))
                .collect();
            // Their sum beside the loads' (mitcad#6149).
            for (name, sum) in super::simulation_reactions::sum_rows(case) {
                rows.push(row(name, sum));
            }
            table(out, &["Support", "Force", "Moment about the origin"], &rows);
        }
    }
    if let Some(thermal) = results["thermal"].as_object() {
        out.push_str("<h3>Temperatures</h3>\n");
        let celsius = Unit {
            name: "°C",
            size: 1.0,
        };
        let flux = Unit {
            name: "W/m²",
            size: 1.0,
        };
        let mut rows = vec![
            vec![
                "Lowest temperature".to_owned(),
                value_at(&thermal["min_temperature"], celsius, units.length),
            ],
            vec![
                "Highest temperature".to_owned(),
                value_at(&thermal["max_temperature"], celsius, units.length),
            ],
            vec![
                "Largest heat flux".to_owned(),
                value_at(&thermal["max_heat_flux"], flux, units.length),
            ],
        ];
        for heat in thermal["heat"].as_array().unwrap_or(&empty) {
            rows.push(vec![
                format!(
                    "Heat into the bodies through {}",
                    escape(heat["condition"].as_str().unwrap_or_default())
                ),
                heat["heat"]
                    .as_f64()
                    .map_or_else(String::new, |w| format!("{} W", number(w))),
            ]);
        }
        table(out, &["Result", "Value"], &rows);
        // The whole time of a study over time (mitcad#6152).
        simulation_transient::report_html(out, &results["thermal"]);
    }
}

fn convergence_html(out: &mut String, results: &Value, units: &Units) {
    let history = &results["convergence"];
    let Some(steps) = history["steps"].as_array() else {
        return;
    };
    out.push_str("<h3>Mesh convergence</h3>\n");
    let watch = history["watch"].as_str().unwrap_or_default();
    let unit = if watch == "max_displacement" {
        units.length
    } else {
        units.stress
    };
    let settled = history["converged"].as_bool().unwrap_or(false);
    let _ = writeln!(
        out,
        "<p>The {} {} after {} mesh(es).</p>",
        watch_words(watch),
        if settled {
            format!(
                "settled within {} %",
                number(100.0 * history["tolerance"].as_f64().unwrap_or(0.0))
            )
        } else {
            "did not settle".to_owned()
        },
        steps.len()
    );
    // Every load case is watched; the numbers are of one.
    if let Some(case) = history["load_case"].as_str() {
        let _ = writeln!(
            out,
            "<p>Every load case was watched. The table is of {}, which changed the most.</p>",
            escape(case)
        );
    }
    let rows: Vec<Vec<String>> = steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            vec![
                (index + 1).to_string(),
                step["nodes"].as_u64().unwrap_or(0).to_string(),
                step["elements"].as_u64().unwrap_or(0).to_string(),
                step["value"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |v| unit.text(v)),
                step["change"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |c| format!("{} %", number(100.0 * c))),
                step["error"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |e| format!("{} %", number(100.0 * e))),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Solve",
            "Nodes",
            "Elements",
            "Watched value",
            "Change",
            "Estimated error (energy, whole mesh)",
        ],
        &rows,
    );
    if history["rising"].as_bool().unwrap_or(false) {
        out.push_str("<p class=\"warning\">The peak kept rising as the mesh was refined: a sharp corner or a point load, whose stress does not converge. Read the results away from it.</p>\n");
    } else if let Some(left) = history["left"].as_f64() {
        let _ = writeln!(
            out,
            "<p>By its last changes, still finer meshes would change it by about {} %.</p>",
            number(100.0 * left)
        );
    }
    if let Some(why) = history["stopped"].as_str() {
        let _ = writeln!(
            out,
            "<p class=\"warning\">A finer mesh could not be solved, so the results are of the last one that was: {}</p>",
            escape(why)
        );
    } else if !settled && stayed_coarse(steps, history["tolerance"].as_f64().unwrap_or(0.0)) {
        out.push_str("<p class=\"warning\">The value hardly changed because the mesh did not become finer where it is read. Give the faces there a local size.</p>\n");
    }
    out.push_str("<p class=\"note\">The estimated error is that of the energy in the whole mesh, not of the stress at one place, and is often a third to two thirds too low. A peak's error can be many times larger: judge the watched value by its change.</p>\n");
}

/// Whether the last solve changed the value within the tolerance only since
/// the elements round its place stayed about as large as they were.
fn stayed_coarse(steps: &[Value], tolerance: f64) -> bool {
    steps.last().is_some_and(|last| {
        last["change"].as_f64().is_some_and(|c| c <= tolerance)
            && last["refined"].as_f64().is_some_and(|r| r > 0.84)
    })
}

fn probes_html(out: &mut String, probes: &[Value], units: &Units) {
    if probes.is_empty() {
        return;
    }
    out.push_str("<h3>Probes</h3>\n");
    let mut rows = Vec::new();
    for probe in probes {
        let at: Vec<f64> = probe["at"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        // A probe picked in the view by its name (mitcad#3881).
        let point = match probe["name"].as_str() {
            Some(name) => format!("{}: {}", escape(name), units.length.vector(&at)),
            None => units.length.vector(&at),
        };
        let body = probe["body"].as_str().unwrap_or("outside the bodies");
        for case in probe["cases"].as_array().into_iter().flatten() {
            let name = escape(case["load_case"].as_str().unwrap_or_default());
            if case["outside"].as_bool().unwrap_or(false) {
                rows.push(vec![
                    point.clone(),
                    "outside the bodies".to_owned(),
                    name,
                    "–".to_owned(),
                    "–".to_owned(),
                ]);
                continue;
            }
            let u: Vec<f64> = case["displacement"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            let size = u.iter().map(|v| v * v).sum::<f64>().sqrt();
            rows.push(vec![
                point.clone(),
                escape(body),
                name,
                units.length.text(size),
                case["von_mises"]
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |s| units.stress.text(s)),
            ]);
        }
        if let Some(temperature) = probe["temperature"].as_f64() {
            rows.push(vec![
                point.clone(),
                escape(body),
                "temperature".to_owned(),
                format!("{} °C", number(temperature)),
                "–".to_owned(),
            ]);
        }
    }
    table(
        out,
        &[
            "Point",
            "Body",
            "Load case",
            "Displacement",
            "Von Mises stress",
        ],
        &rows,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(units: ReportUnits) -> ReportSetup {
        let study: SimulationStudy = serde_json::from_value(json!({
            "name": "Bracket <1>", "kind": "static",
            "bodies": [{"body": "F1.b0"}],
            "supports": [{"name": "Wall", "faces": ["F1:side3"], "type": "fixed"}],
            "loads": [{"name": "Tip", "faces": ["F1:side1", "F1:side2"], "type": "force", "force": [0, 0, -100]},
                      {"name": "Weight", "type": "gravity"}],
            "load_cases": [{"name": "Service", "loads": [["Tip", 1], ["Weight", 1.5]]}],
            "mesh": {"max_size": 2.5, "local": [{"faces": ["F1:top"], "size": 0.5}]},
            "convergence": {"refinement": "local", "watch": "max_von_mises", "tolerance": 0.02, "max_solves": 4}
        }))
        .expect("the study reads");
        ReportSetup {
            study,
            bodies: vec![ReportBody {
                name: "Body1".to_owned(),
                material: "Shop steel".to_owned(),
                density: 7.85,
                properties: MaterialProperties {
                    youngs_modulus: Some(210_000.0),
                    poissons_ratio: Some(0.3),
                    yield_strength: Some(235.0),
                    ..MaterialProperties::default()
                },
                source: Some("Handbook, S235".to_owned()),
            }],
            units,
            extras: report_setup::SetupExtras::default(),
        }
    }

    fn results() -> Value {
        json!({
            "solved": true, "current": true, "analysis": "static",
            "mesh": {"nodes": 1200, "elements": 600, "bodies": [{
                "body": "Body1", "nodes": 1200, "elements": 600, "size": 2.5,
                "volume_difference": -0.0012, "node_distance": 0.001, "missing_faces": 0, "seconds": 0.25,
                "quality": {"min_dihedral": 12.5, "max_dihedral": 151.0, "min_radius_ratio": 0.31,
                            "mean_radius_ratio": 0.82, "slivers": 0}}]},
            "solver": {"method": "direct", "dofs": 3600, "device": "CPU"},
            "cases": [{"name": "Service",
                "max_displacement": {"value": 0.192, "at": [100.0, 5.0, 10.0]},
                "max_von_mises": {"value": 61.8, "at": [0.0, 5.0, 10.0]},
                "min_safety_factor": {"value": 3.8, "at": [0.0, 5.0, 10.0]},
                "reactions": [{"support": "Wall", "force": [0.0, 0.0, 100.12], "moment": [0.0, 10000.0, 0.0]}],
                "reactions_sum": {"force": [0.0, 0.0, 100.12], "moment": [0.0, 10000.0, 0.0]},
                "applied": {"force": [0.0, 0.0, -100.12], "moment": [0.0, -10000.0, 0.0]}}],
            "convergence": {"watch": "max_von_mises", "tolerance": 0.02, "converged": true, "rising": false,
                "steps": [{"nodes": 800, "elements": 400, "value": 58.0, "change": null, "error": 0.1},
                          {"nodes": 1200, "elements": 600, "value": 61.8, "change": 0.0655, "error": 0.06}]}
        })
    }

    #[test]
    fn a_solved_study_has_its_set_up_mesh_and_results() {
        let html = report_html(
            &setup(ReportUnits::Metric),
            Some(&results()),
            true,
            &[],
            &[],
        );
        assert!(html.starts_with("<!DOCTYPE html>"));
        // The study's name escaped in the title and the heading.
        assert!(html.contains("<title>Bracket &lt;1&gt;: simulation report</title>"));
        // Then that simulation is experimental, before any number.
        assert!(html.contains(&format!(
            "<h1>Bracket &lt;1&gt;: simulation report</h1>\n<p class=\"warning\">{EXPERIMENTAL_NOTICE}</p>\n"
        )));
        assert!(html.contains("Linear static analysis."));
        assert!(html.contains("lengths in mm, forces in N, stresses in MPa"));
        assert!(!html.contains("out of date"));
        // The material's values and source.
        assert!(html.contains("<td>Shop steel</td><td>210000 MPa</td><td>0.3</td><td>235 MPa</td><td>7.85 g/cm³</td><td>Handbook, S235</td>"));
        // Supports and loads by what they are applied to, never by names.
        assert!(html.contains("<td>Wall</td><td>Fixed</td><td>1 face</td><td></td>"));
        assert!(
            html.contains(
                "<td>Tip</td><td>Force</td><td>2 faces</td><td>Force: (0, 0, -100) N</td>"
            )
        );
        assert!(html.contains("<td>Weight</td><td>Gravity</td><td>every body</td><td>Acceleration: (0, 0, -9807) mm/s²</td>"));
        assert!(!html.contains("F1:side"));
        assert!(html.contains("<td>Service</td><td>Tip × 1, Weight × 1.5</td>"));
        assert!(html.contains("<td>Element size</td><td>2.5 mm</td>"));
        assert!(html.contains("<td>Local size on 1 face</td><td>0.5 mm</td>"));
        assert!(html.contains("refined where the error is large until the largest von Mises stress changes less than 2 %, at most 4 solves"));
        // The mesh's checks.
        assert!(html.contains(
            "1200 nodes, 600 quadratic tetrahedra; the solver's unknowns: 3600, solved on CPU."
        ));
        // Only a study the GPU's memory did not hold says so (mitcad#7295).
        assert!(!html.contains("did not fit"));
        let mut fallen = results();
        fallen["solver"]["fallback"] = json!({"device": "Some GPU (Vulkan)", "reason": "memory"});
        let page = report_html(&setup(ReportUnits::Metric), Some(&fallen), true, &[], &[]);
        assert!(page.contains("solved on CPU.</p>\n<p>The study did not fit in the memory of Some GPU (Vulkan), so the CPU solved it.</p>"));
        assert!(html.contains("<td>-0.12 %</td>"));
        assert!(html.contains("<td>12.5° to 151°</td><td>0.31 (mean 0.82)</td>"));
        // The body's meshing time (mitcad#5178).
        assert!(html.contains("<td>0</td><td>0.25 s</td>"));
        // In two tables that each name the body, no value to be parted
        // (mitcad#8158).
        for group in [
            "<h3>Mesh size</h3>\n<table>\n<thead><tr><th>Body</th>",
            "<h3>Mesh quality</h3>\n<table>\n<thead><tr><th>Body</th>",
        ] {
            assert!(html.contains(group), "{group}");
        }
        assert_eq!(html.matches("<td>Body1</td><td>1").count(), 2);
        assert!(!STYLE.contains("td{overflow-wrap"));
        // The results with their places, the safety factor, the reactions.
        assert!(html.contains("<td>Service</td><td>0.192 mm at (100, 5, 10) mm</td><td>61.8 MPa at (0, 5, 10) mm</td><td>3.8</td>"));
        assert!(html.contains("<h3>Reactions: Service</h3>"));
        assert!(html.contains("<td>Wall</td><td>(0, 0, 100.1) N</td><td>(0, 10000, 0) N·mm</td>"));
        assert!(html.contains(
            "<td>Sum of the loads</td><td>(0, 0, -100.1) N</td><td>(0, -10000, 0) N·mm</td>"
        ));
        // The convergence history.
        assert!(html.contains("settled within 2 % after 2 mesh(es)"));
        assert!(html.contains(
            "<td>2</td><td>1200</td><td>600</td><td>61.8 MPa</td><td>6.55 %</td><td>6 %</td>"
        ));
        assert!(html.ends_with("</html>\n"));
    }

    /// Of several bodies the report names the one with the largest stress and
    /// the one with the lowest factor, and lists the beams' and shells' own.
    #[test]
    fn beams_and_shells_are_in_the_report() {
        let mut results = results();
        results["bodies"] = json!(["Foot"]);
        results["members"] = json!([{"name": "Rail", "cases": [
            {"load_case": "Service", "max_equivalent": 300.0, "max_displacement": 0.5}]}]);
        results["shells"] = json!([{"name": "Lid", "cases": [
            {"load_case": "Service", "max_von_mises_bottom": 20.0, "max_von_mises_top": 25.0,
             "max_displacement": 0.25}]}]);
        results["cases"][0]["max_von_mises"] =
            json!({"value": 300.0, "at": [0.0, 5.0, 10.0], "body": "Rail"});
        results["cases"][0]["min_safety_factor"] =
            json!({"value": 1.183, "at": [0.0, 5.0, 10.0], "body": "Rail"});
        let html = report_html(&setup(ReportUnits::Metric), Some(&results), true, &[], &[]);
        assert!(html.contains("<td>300 MPa at (0, 5, 10) mm, Rail</td><td>1.183, Rail</td>"));
        assert!(
            html.contains(
                "<td>Rail</td><td>Beam</td><td>Service</td><td>300 MPa</td><td>0.5 mm</td>"
            )
        );
        assert!(
            html.contains(
                "<td>Lid</td><td>Shell</td><td>Service</td><td>25 MPa</td><td>0.25 mm</td>"
            )
        );
    }

    /// 3 MPa in 20 % gyroid of a 50 MPa plastic: 50 · 0.2^1.5 / 3 = 1.49,
    /// and not the solid plastic's strength over 3 MPa.
    #[test]
    fn a_printed_part_has_only_its_own_safety_factors() {
        let mut results = results();
        results["analysis"] = json!("print_strength");
        results["printed"] = json!({"mass": 5.0,
            "min_material_safety": {"value": 50.0 * 0.2_f64.powf(1.5) / 3.0, "load_case": "Service"},
            "min_layer_safety": {"value": 1.2, "load_case": "Service"}});
        let html = report_html(&setup(ReportUnits::Metric), Some(&results), true, &[], &[]);
        assert!(html.contains("<td>Lowest material safety factor</td><td>1.491 (Service)</td>"));
        assert!(!html.contains("Lowest safety factor"));
        assert!(!html.contains("The safety factor is the yield strength"));
    }

    /// A perfectly plastic bar of 100 mm² and 250 MPa carries 25 kN of the
    /// 40 kN asked: 62.5 %.
    #[test]
    fn a_study_stopped_at_its_limit_load_says_so() {
        let mut results = results();
        results["analysis"] = json!("nonlinear");
        results["cases"][0]["name"] = json!("Step 5");
        results["nonlinear"] = json!({"completed": false,
            "steps": [{"name": "Step 5", "factor": 250.0 * 100.0 / 40_000.0}]});
        let report = |results: &Value| {
            report_html(&setup(ReportUnits::Metric), Some(results), true, &[], &[])
        };
        let warning = "The study stopped at 62.5 % of the load.";
        let html = report(&results);
        assert!(html.contains(warning));
        assert!(html.contains("<td>Step 5 (62.5 % of the load)</td>"));
        results["nonlinear"]["completed"] = json!(true);
        assert!(!report(&results).contains("The study stopped at"));
    }

    /// What a finer mesh would still change, the load case the history is
    /// of, why a refinement ended and the mesh's warnings.
    #[test]
    fn a_study_that_did_not_settle_says_what_is_left() {
        let report = |results: &Value| {
            report_html(&setup(ReportUnits::Metric), Some(results), true, &[], &[])
        };
        let mut results = results();
        assert!(!report(&results).contains("Every load case was watched"));
        assert!(!report(&results).contains("still finer meshes"));
        results["convergence"]["converged"] = json!(false);
        results["convergence"]["load_case"] = json!("Service <2>");
        results["convergence"]["left"] = json!(0.043);
        results["convergence"]["steps"][1]["change"] = json!(0.001);
        results["convergence"]["steps"][1]["refined"] = json!(1.0);
        results["mesh"]["warnings"] = json!(["The mesh of Body1 leaves out faces."]);
        let html = report(&results);
        assert!(html.contains("did not settle after 2 mesh(es)"));
        assert!(html.contains("The table is of Service &lt;2&gt;, which changed the most."));
        assert!(html.contains("still finer meshes would change it by about 4.3 %"));
        assert!(html.contains("the mesh did not become finer where it is read"));
        assert!(html.contains("<p class=\"warning\">The mesh of Body1 leaves out faces.</p>"));
        results["convergence"]["stopped"] = json!("the model is too large");
        let html = report(&results);
        assert!(html.contains("of the last one that was: the model is too large</p>"));
        assert!(!html.contains("did not become finer"));
    }

    #[test]
    fn an_unsolved_or_changed_study_says_so() {
        let html = report_html(&setup(ReportUnits::Metric), None, false, &[], &[]);
        assert!(html.contains("has not been solved: the report holds its set-up only"));
        assert!(!html.contains("<h2>Results</h2>"));
        assert!(html.contains("<h2>Set-up</h2>"));
        let html = report_html(
            &setup(ReportUnits::Metric),
            Some(&results()),
            false,
            &[],
            &[],
        );
        assert!(html.contains("The results are out of date"));
    }

    #[test]
    fn an_inch_report_converts_its_values() {
        let html = report_html(&setup(ReportUnits::Inch), Some(&results()), true, &[], &[]);
        assert!(html.contains("lengths in in, forces in lbf, stresses in psi, moments in lbf·in"));
        // 210 000 MPa is 30 458 000 psi; 100 N is 22.48 lbf; 61.8 MPa is
        // 8963 psi; 0.192 mm is 0.007559 in.
        assert!(html.contains("3.046e7 psi"));
        assert!(html.contains("Force: (0, 0, -22.48) lbf"));
        assert!(html.contains("<td>0.007559 in at (3.937, 0.1969, 0.3937) in</td><td>8963 psi at"));
        assert!(html.contains("0.2836 lb/in³"));
    }

    /// 10 BTU/(h·ft²·°F) is 56.78 W/(m²·K), 100 BTU/(h·ft²) 315.5 W/m² and
    /// 1000 BTU/(h·ft³) 10 350 W/m³ (1 BTU = 1055.055 852 62 J, 1 ft =
    /// 0.3048 m).
    #[test]
    fn thermal_conditions_have_their_units() {
        let values = |item: Value, system| values_text(&item, &Units::of(system));
        let film = json!({"type": "convection", "coefficient": 56.782_633_411_1, "ambient": 60.0});
        assert_eq!(
            values(film.clone(), ReportUnits::Metric),
            "Fluid's temperature: 60 °C; Coefficient: 56.78 W/(m²·K)"
        );
        assert_eq!(
            values(film, ReportUnits::Inch),
            "Fluid's temperature: 60 °C; Coefficient: 10 BTU/(h·ft²·°F)"
        );
        let flux = json!({"type": "heat_flux", "flux": 315.459_074_506});
        assert_eq!(
            values(flux, ReportUnits::Inch),
            "Heat flux: 100 BTU/(h·ft²)"
        );
        let power = json!({"type": "heat_generation", "power": 10_349.707_169_5});
        assert_eq!(
            values(power.clone(), ReportUnits::Inch),
            "Heat generation: 1000 BTU/(h·ft³)"
        );
        assert_eq!(
            values(power, ReportUnits::Metric),
            "Heat generation: 10350 W/m³"
        );
    }

    /// A thermal study's whole page in inches: places in inches, a film in
    /// BTU/(h·ft²·°F). The results stay in °C, W/m² and W and a conductivity
    /// in W/(m·K), as the page has them in either unit system; the view of an
    /// inch design shows °F and BTU.
    #[test]
    fn a_thermal_studys_inch_report_has_its_units() {
        let mut heat = setup(ReportUnits::Inch);
        heat.study = serde_json::from_value(json!({
            "name": "Heat", "kind": "thermal", "bodies": [{"body": "F1.b0"}],
            "thermal": [
                {"name": "Hot", "faces": ["F1:side3"], "type": "temperature", "temperature": 80.0},
                {"name": "Air", "faces": ["F1:side1"], "type": "convection",
                 "coefficient": 56.782_633_411_1, "ambient": 20.0}]
        }))
        .expect("the study reads");
        heat.bodies[0].properties.thermal_conductivity = Some(50.0);
        let results = json!({"solved": true, "analysis": "thermal",
            "mesh": {"nodes": 10, "elements": 1}, "solver": {"dofs": 10},
            "thermal": {
                "min_temperature": {"value": 72.5, "at": [101.6, 12.7, 0.0]},
                "max_temperature": {"value": 80.0, "at": [0.0, 0.0, 0.0]},
                "max_heat_flux": {"value": 2981.0, "at": [50.8, 0.0, 25.4]},
                "heat": [{"condition": "Hot", "heat": 1.25}, {"condition": "Air", "heat": -1.25}]}});
        let html = report_html(&heat, Some(&results), true, &[], &[]);
        for said in [
            "lengths in in",
            "temperatures in °C",
            "<td>50 W/(m·K)</td>",
            "Temperature: 80 °C",
            "Coefficient: 10 BTU/(h·ft²·°F)",
            "<td>Lowest temperature</td><td>72.5 °C at (4, 0.5, 0) in</td>",
            "<td>Highest temperature</td><td>80 °C at (0, 0, 0) in</td>",
            "<td>Largest heat flux</td><td>2981 W/m² at (2, 0, 1) in</td>",
            "<td>Heat into the bodies through Hot</td><td>1.25 W</td>",
            "<td>Heat into the bodies through Air</td><td>-1.25 W</td>",
        ] {
            assert!(html.contains(said), "{said}: {html}");
        }
        assert!(!html.contains("<h3>Loads</h3>"));
    }

    /// A thermal stress study with a bolt in inches: 12 000 N is 2698 lbf,
    /// 13 500 N 3035 lbf, 6.8 mm 0.2677 in, 24 mm 0.9449 in and 0.02 mm
    /// 0.000 787 4 in (1 lbf = 4.448 221 615 260 5 N, 1 in = 25.4 mm).
    #[test]
    fn a_thermal_stress_studys_inch_report_has_its_bolts() {
        let mut hot = setup(ReportUnits::Inch);
        hot.study = serde_json::from_value(json!({
            "name": "Hot flange", "kind": "thermal_stress", "bodies": [{"body": "F1.b0"}],
            "supports": [{"name": "Wall", "faces": ["F1:side3"], "type": "fixed"}],
            "temperatures": {"uniform": 120.0, "reference": -20.0},
            "bolts": [{"name": "M8", "bolt": "connector", "ends": [["F1:top"], ["F1:bottom"]],
                       "diameter": 6.8, "preload": "force", "force": 12000.0}]
        }))
        .expect("the study reads");
        hot.bodies[0].properties.thermal_expansion = Some(12.0);
        let mut results = results();
        results["analysis"] = json!("thermal_stress");
        results["cases"][0]["bolts"] = json!([{"bolt": "M8", "force": 13500.0,
            "shortening": 0.02, "length": 24.0, "material": "Steel"}]);
        let html = report_html(&hot, Some(&results), true, &[], &[]);
        for said in [
            "<td>12 µm/(m·°C)</td>",
            "120 °C everywhere",
            "<td>Strain-free temperature</td><td>-20 °C</td>",
            "<td>connector, diameter 0.2677 in, steel</td><td>2698 lbf</td><td>used</td>",
            "<td>M8</td><td>Service</td><td>3035 lbf</td><td>0.0007874 in</td>\
             <td>0.9449 in</td><td>Steel</td>",
            "8963 psi at",
        ] {
            assert!(html.contains(said), "{said}: {html}");
        }
    }

    /// What touches is not bonded by touching: only the table's contacts
    /// join bodies.
    #[test]
    fn faces_that_touch_are_not_called_bonded() {
        let mut two = setup(ReportUnits::Metric);
        two.study.bodies.push(two.study.bodies[0].clone());
        let html = report_html(&two, None, false, &[], &[]);
        assert!(html.contains("None: the bodies are not joined."));
        assert!(html.contains("of each other count as touching."));
        assert!(!html.contains("bonded"), "{html}");
    }

    #[test]
    fn probes_and_pictures_are_listed() {
        let probe = json!({"name": "P1 <tip>", "at": [50.0, 5.0, 10.0], "body": "Body1", "cases": [
            {"load_case": "Service", "displacement": [0.0, 0.0, -0.06], "von_mises": 30.5}]});
        let outside = json!({"at": [500.0, 0.0, 0.0], "body": null, "cases": [
            {"load_case": "Service", "outside": true}]});
        let pictures = vec![Picture {
            title: "Von Mises stress".to_owned(),
            src: "data:image/png;base64,AAAA".to_owned(),
            legend: Some("0.42 MPa to 61.8 MPa".to_owned()),
            values: vec![PictureValue {
                name: "P1 <tip>".to_owned(),
                value: "12.3 MPa".to_owned(),
            }],
        }];
        let html = report_html(
            &setup(ReportUnits::Metric),
            Some(&results()),
            true,
            &[probe, outside],
            &pictures,
        );
        assert!(html.contains(
            "<td>P1 &lt;tip&gt;: (50, 5, 10) mm</td><td>Body1</td><td>Service</td><td>0.06 mm</td><td>30.5 MPa</td>"
        ));
        assert!(
            html.contains("<td>(500, 0, 0) mm</td><td>outside the bodies</td><td>Service</td>")
        );
        assert!(html.contains("<figcaption>Von Mises stress<br><span class=\"note\">0.42 MPa to 61.8 MPa</span></figcaption></figure>\n"));
        assert!(html.contains("<tr><td>P1 &lt;tip&gt;</td><td>12.3 MPa</td></tr>"));
        // A wide table goes on to the next page with its headings again, and no
        // value parts from its unit; the page around the tables is as it was
        // (mitcad#7830).
        assert!(html.contains("<thead><tr><th>Point</th><th>Body</th>"));
        assert_eq!(
            html.matches("<thead>").count(),
            html.matches("</tbody>").count()
        );
        let kept = keep_units(&html);
        assert!(kept.contains(
            "(50, 5, 10)\u{a0}mm</td><td>Body1</td><td>Service</td><td>0.06\u{a0}mm</td><td>30.5\u{a0}MPa</td>"
        ));
        assert_eq!(kept.replace('\u{a0}', " "), html);
        assert_eq!(
            keep_units("<p>5 mm</p><td>2 faces, 0.1 W/m² at 3 s; 4 in</td>"),
            "<p>5 mm</p><td>2 faces, 0.1\u{a0}W/m² at 3\u{a0}s; 4\u{a0}in</td>"
        );
        // Only a cell with a long name may be parted anywhere (mitcad#8158).
        let name = "Bracket_left_with_ribs_and_bosses";
        let mut long = String::new();
        table(
            &mut long,
            &["Body", "Size"],
            &[vec![name.to_owned(), "7.161e-15 mm".to_owned()]],
        );
        assert!(keep_units(&long).contains(&format!(
            "<td class=\"long\">{name}</td><td>7.161e-15\u{a0}mm</td>"
        )));
    }

    #[test]
    fn a_list_of_reversed_multipliers_says_how_far_the_loads_were_followed() {
        let mut buckling = setup(ReportUnits::Metric);
        buckling.study.kind = StudyKind::Buckling;
        let mut results = json!({"solved": true, "analysis": "buckling",
            "mesh": {"nodes": 10, "elements": 1}, "solver": {"dofs": 30},
            "cases": [{"name": "Mode 1"}],
            "modes": [{"name": "Mode 1", "multiplier": -2.5, "reversed": true}]});
        let told = "do not buckle up to 100 times the loads";
        let html = report_html(&buckling, Some(&results), true, &[], &[]);
        assert!(!html.contains(told));
        assert!(html.contains("The load multipliers are upper bounds"));
        results["yields_first"] = json!({"body": "Column", "multiplier": 1.5});
        let html = report_html(&buckling, Some(&results), true, &[], &[]);
        assert!(html.contains("Column yields first, at its most stressed place from about 1.5"));
        results["no_multiplier_up_to"] = json!(100.0);
        assert!(report_html(&buckling, Some(&results), true, &[], &[]).contains(told));
    }
}
