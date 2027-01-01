// SPDX-License-Identifier: MIT
//! The report's rows of the set-up that decides the result besides the
//! materials, supports and loads: which bodies are beams and shells, a
//! thermal stress study's temperatures, bolts, the contacts' friction and
//! conductance, the plastic bodies, the load case used and the print
//! settings (mitcad#6634).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::Value;

use mitcad_model::ids::BodyUid;
use mitcad_model::simulation::bolts::{BoltSpec, PreloadSpec};
use mitcad_model::simulation::contacts::{ContactType, StudyContact};
use mitcad_model::simulation::loudspeaker_response::StudyDriver;
use mitcad_model::simulation::printed::{PrintSource, ResolvedPrint, Sourced};
use mitcad_model::simulation::structural::Idealisation;
use mitcad_model::simulation::{SimulationStudy, StudyKind};

use super::simulation_report::{ReportSetup, Units, escape, film_unit, number, table};

/// The most points of a stress–strain curve written out.
const MOST_POINTS: usize = 20;

/// What the set-up takes from the document besides the study and its bodies.
#[derive(Debug, Clone, Default)]
pub(crate) struct SetupExtras {
    /// The names of the bolt connectors' materials by their ids.
    pub bolt_materials: BTreeMap<String, String>,
    /// A print strength study's print values with where they come from.
    pub print: Option<ResolvedPrint>,
    /// A loudspeaker study's drivers with their data (mitcad#7998); none when
    /// they cannot be read, which the results then say.
    pub drivers: Vec<StudyDriver>,
}

/// The names of a body in the study's list, one per placement.
fn names_of(setup: &ReportSetup, body: BodyUid) -> String {
    let names: Vec<&str> = setup
        .study
        .bodies
        .iter()
        .zip(&setup.bodies)
        .filter(|(own, _)| own.body == body)
        .map(|(_, named)| named.name.as_str())
        .collect();
    escape(&names.join(", "))
}

/// Which bodies are not calculated as solids.
pub(super) fn idealised_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let rows: Vec<Vec<String>> = setup
        .study
        .idealisations
        .iter()
        .map(|ideal| {
            let (kind, how) = match ideal.kind {
                Idealisation::Beam { pinned, elements } => (
                    "Beam",
                    format!(
                        "the body's own cross-section, {}, {elements} elements",
                        if pinned {
                            "pinned ends"
                        } else {
                            "ends that carry bending"
                        }
                    ),
                ),
                Idealisation::Shell { thickness } if thickness > 0.0 => (
                    "Shell",
                    format!("thickness {}", units.length.text(thickness)),
                ),
                Idealisation::Shell { .. } => {
                    ("Shell", "the sheet metal's own thickness".to_owned())
                }
            };
            vec![names_of(setup, ideal.body), kind.to_owned(), how]
        })
        .collect();
    if rows.is_empty() {
        return;
    }
    out.push_str("<h3>Bodies counted as beams and shells</h3>\n");
    table(out, &["Body", "Counted as", "Values"], &rows);
}

/// A thermal stress study's temperatures: its stress comes from their
/// difference to the strain-free one.
pub(super) fn temperatures_html(out: &mut String, study: &SimulationStudy) {
    let Some(temperatures) = study
        .temperatures
        .as_ref()
        .filter(|_| study.kind == StudyKind::ThermalStress)
    else {
        return;
    };
    let degrees = |value: f64| format!("{} °C", number(value));
    let given = match (&temperatures.study, temperatures.uniform) {
        (Some(source), _) => match temperatures.time {
            Some(time) => format!(
                "the result of {} at {}",
                escape(source),
                super::simulation_transient::time_words(time)
            ),
            None => format!("the result of {}", escape(source)),
        },
        (None, Some(value)) => format!("{} everywhere", degrees(value)),
        (None, None) => "not given".to_owned(),
    };
    out.push_str("<h3>Temperatures of the set-up</h3>\n");
    table(
        out,
        &["Temperature", "Value"],
        &[
            vec!["The bodies'".to_owned(), given],
            vec![
                "Strain-free temperature".to_owned(),
                degrees(temperatures.reference),
            ],
        ],
    );
}

/// The bolts with their preload.
pub(super) fn bolts_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    if setup.study.bolts.is_empty() {
        return;
    }
    let rows: Vec<Vec<String>> = setup
        .study
        .bolts
        .iter()
        .map(|bolt| {
            let kind = match &bolt.kind {
                BoltSpec::Body { body, .. } => format!("the body {}", names_of(setup, *body)),
                BoltSpec::Connector {
                    diameter, material, ..
                } => {
                    let of = match material {
                        None => "steel",
                        Some(id) => setup
                            .extras
                            .bolt_materials
                            .get(id)
                            .map_or("a material that is not in the design", String::as_str),
                    };
                    format!(
                        "connector, diameter {}, {}",
                        units.length.text(*diameter),
                        escape(of)
                    )
                }
            };
            let preload = match bolt.preload {
                PreloadSpec::Force { force } => units.force.text(force),
                PreloadSpec::Shortening { shortening } => {
                    format!("shortened by {}", units.length.text(shortening))
                }
            };
            let state = if bolt.suppressed {
                "suppressed"
            } else {
                "used"
            };
            vec![escape(&bolt.name), kind, preload, state.to_owned()]
        })
        .collect();
    out.push_str("<h3>Bolts</h3>\n");
    table(out, &["Bolt", "Type", "Preload", "State"], &rows);
}

/// A contact's values: whether a body touches itself there, its friction, a
/// thermal study's conductance and a tolerance of its own.
pub(super) fn contact_values(
    study: &SimulationStudy,
    contact: &StudyContact,
    units: &Units,
) -> String {
    let mut values = Vec::new();
    if contact.touches_itself() {
        values.push("a body touching itself".to_owned());
    }
    if let (ContactType::Friction, Some(friction)) = (contact.kind, contact.friction) {
        values.push(format!("coefficient of friction {}", number(friction)));
    }
    if study.kind == StudyKind::Thermal {
        values.push(match contact.conductance {
            Some(conductance) => format!("conductance {}", film_unit(units).text(conductance)),
            None => "perfect contact: no temperature difference".to_owned(),
        });
    }
    if let Some(tolerance) = contact.tolerance {
        values.push(format!("tolerance {}", units.length.text(tolerance)));
    }
    if values.is_empty() {
        "–".to_owned()
    } else {
        values.join(", ")
    }
}

/// The load case a modal, buckling or nonlinear study is of.
pub(super) fn used_load_case(study: &SimulationStudy) -> Option<String> {
    let first = || match study.load_cases.first() {
        Some(case) => format!("The study is of the load case {}.", case.name),
        None => "The study is of every load at its full value.".to_owned(),
    };
    let named = |name: &String| format!("The study is of the load case {name}.");
    match study.kind {
        StudyKind::Modal => Some(match &study.eigen.load_case {
            Some(name) => format!("The bodies are prestressed by the load case {name}."),
            None => "The bodies are not prestressed: no force or pressure is used.".to_owned(),
        }),
        StudyKind::Buckling => Some(study.eigen.load_case.as_ref().map_or_else(first, named)),
        StudyKind::Nonlinear => Some(study.nonlinear.load_case.as_ref().map_or_else(first, named)),
        _ => None,
    }
}

/// How large a nonlinear study takes displacements to be, and its plastic
/// bodies with their laws.
pub(super) fn nonlinear_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let study = &setup.study;
    if study.kind != StudyKind::Nonlinear {
        return;
    }
    out.push_str("<h3>Nonlinear behavior</h3>\n");
    let _ = writeln!(
        out,
        "<p>Displacements: {}.</p>",
        if study.nonlinear.large_displacements {
            "large, so the loads act on the deformed shape"
        } else {
            "small, so the loads act on the undeformed shape"
        }
    );
    if study.nonlinear.plastic.is_empty() {
        out.push_str("<p>No body is plastic: none yields.</p>\n");
        return;
    }
    let stress = |value: f64| units.stress.text(value);
    let rows: Vec<Vec<String>> = study
        .nonlinear
        .plastic
        .iter()
        .map(|plastic| {
            let properties = study
                .bodies
                .iter()
                .position(|b| b.body == plastic.body)
                .and_then(|at| setup.bodies.get(at))
                .map(|b| &b.properties);
            let curve = properties.map_or(&[][..], |p| p.stress_strain_curve.as_slice());
            let of_material = plastic.takes_material_law();
            let law = plastic.with_material_curve(curve);
            let (yields, after) = if let Some(tangent) = law.tangent_modulus {
                (
                    law.yield_strength
                        .or(properties.and_then(|p| p.yield_strength)),
                    format!("a line of slope {}", stress(tangent)),
                )
            } else if law.curve.is_empty() {
                (None, "not given".to_owned())
            } else {
                let mut points: Vec<String> = law
                    .curve
                    .iter()
                    .take(MOST_POINTS)
                    .map(|[strain, at]| format!("{} at {}", stress(*at), number(*strain)))
                    .collect();
                if law.curve.len() > MOST_POINTS {
                    points.push(format!("and {} more points", law.curve.len() - MOST_POINTS));
                }
                (
                    law.curve.first().map(|point| point[1]),
                    format!(
                        "{} stress–strain curve: {}",
                        if of_material {
                            "the material's"
                        } else {
                            "the study's"
                        },
                        points.join("; ")
                    ),
                )
            };
            vec![
                names_of(setup, plastic.body),
                yields.map_or_else(|| "not given".to_owned(), stress),
                after,
            ]
        })
        .collect();
    table(out, &["Plastic body", "Yields at", "After that"], &rows);
}

/// The print values a print strength study solves with.
pub(super) fn print_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let Some(print) = &setup.extras.print else {
        return;
    };
    fn row<T>(name: &str, value: &Sourced<T>, text: impl Fn(&T) -> String) -> Vec<String> {
        vec![
            name.to_owned(),
            value
                .value
                .as_ref()
                .map_or_else(|| "not given".to_owned(), text),
            match value.from {
                PrintSource::Study => "the study",
                PrintSource::Body => "the body's print settings",
                PrintSource::Orientation => "the body's print orientation",
                PrintSource::Zones => "the body's Infill Zones, on average",
                PrintSource::Default => "the default",
                PrintSource::Missing => "–",
            }
            .to_owned(),
        ]
    }
    let length = |value: &f64| units.length.text(*value);
    let count = |value: &u32| value.to_string();
    let mut rows = vec![
        row("Layer height", &print.layer_height, length),
        row("Line width", &print.line_width, length),
        row("Wall loops", &print.wall_loops, count),
        row("Top layers", &print.top_layers, count),
        row("Bottom layers", &print.bottom_layers, count),
        row("Infill density", &print.infill_density, |value| {
            format!("{} %", number(*value))
        }),
        row("Infill pattern", &print.infill_pattern, |value| {
            escape(&value.replace('_', " "))
        }),
        row("Build direction", &print.build_direction, |value| {
            let parts: Vec<String> = value.iter().map(|v| number(*v)).collect();
            format!("({})", parts.join(", "))
        }),
    ];
    if let Some(shear) = setup.study.print.shear_strength_z {
        rows.push(vec![
            "Shear strength along the layers".to_owned(),
            units.stress.text(shear),
            "the study".to_owned(),
        ]);
    }
    out.push_str("<h3>Print settings</h3>\n");
    table(out, &["Setting", "Value", "From"], &rows);
}

/// The bolts' tension after the solve, per load case.
pub(super) fn bolt_forces_html(out: &mut String, cases: &[Value], units: &Units) {
    let mut rows = Vec::new();
    for case in cases {
        for bolt in case["bolts"].as_array().into_iter().flatten() {
            rows.push(vec![
                escape(bolt["bolt"].as_str().unwrap_or_default()),
                escape(case["name"].as_str().unwrap_or_default()),
                units.force.text(bolt["force"].as_f64().unwrap_or(0.0)),
                units
                    .length
                    .text(bolt["shortening"].as_f64().unwrap_or(0.0)),
                // A connector's: what its stiffness was calculated with.
                bolt["length"]
                    .as_f64()
                    .map_or_else(String::new, |length| units.length.text(length)),
                escape(bolt["material"].as_str().unwrap_or_default()),
            ]);
        }
    }
    if rows.is_empty() {
        return;
    }
    out.push_str("<h3>Bolt forces</h3>\n");
    table(
        out,
        &[
            "Bolt",
            "Load case",
            "Tension",
            "Shortened by",
            "Length",
            "Material",
        ],
        &rows,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation_report::{ReportBody, ReportUnits};
    use mitcad_model::material::MaterialProperties;
    use mitcad_model::simulation::printed::{BodyPrint, StudyPrint};
    use serde_json::json;

    fn setup(study: Value) -> ReportSetup {
        let body = |name: &str| ReportBody {
            name: name.to_owned(),
            material: "Steel".to_owned(),
            density: 7.85,
            properties: MaterialProperties {
                youngs_modulus: Some(210_000.0),
                yield_strength: Some(235.0),
                stress_strain_curve: vec![[0.0012, 250.0], [0.1, 400.0]],
                ..MaterialProperties::default()
            },
            source: None,
        };
        ReportSetup {
            study: serde_json::from_value(study).expect("the study reads"),
            bodies: vec![body("Bar"), body("Plate")],
            units: ReportUnits::Metric,
            extras: SetupExtras::default(),
        }
    }

    fn written(write: impl Fn(&mut String, &Units)) -> String {
        let mut out = String::new();
        write(&mut out, &Units::of(ReportUnits::Metric));
        out
    }

    /// The stress of a held bar is E α ΔT: without the strain-free
    /// temperature the report's 252 MPa cannot be told from 353 MPa.
    #[test]
    fn a_thermal_stress_studys_temperatures_are_said() {
        let of = |temperatures: Value| {
            let setup = setup(json!({"name": "S", "kind": "thermal_stress",
                "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
                "temperatures": temperatures}));
            written(|out, _| temperatures_html(out, &setup.study))
        };
        let typed = of(json!({"uniform": 120.0, "reference": -20.0}));
        assert!(typed.contains("120 °C everywhere"), "{typed}");
        assert!(typed.contains("-20 °C"), "{typed}");
        let taken = of(json!({"study": "Heat", "time": 90.0}));
        assert!(taken.contains("the result of Heat at 90 s"), "{taken}");
        assert!(taken.contains("20 °C"), "{taken}");
    }

    #[test]
    fn beams_shells_and_bolts_are_said() {
        let mut setup = setup(json!({"name": "S", "kind": "static",
            "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
            "idealisations": [
                {"body": "F1.b0", "as": "beam", "pinned": true},
                {"body": "F2.b0", "as": "shell", "thickness": 2.5}],
            "bolts": [
                {"name": "M8", "bolt": "connector", "ends": [["F1:top"], ["F2:top"]],
                 "diameter": 6.8, "material": "own", "preload": "force", "force": 12000.0},
                {"name": "Pin", "bolt": "body", "body": "F1.b0", "preload": "shortening",
                 "shortening": 0.05, "suppressed": true}]}));
        setup
            .extras
            .bolt_materials
            .insert("own".to_owned(), "Class 8.8".to_owned());
        let page = written(|out, units| {
            idealised_html(out, &setup, units);
            bolts_html(out, &setup, units);
        });
        for said in [
            "pinned ends",
            "thickness 2.5 mm",
            "connector, diameter 6.8 mm, Class 8.8",
            "12000 N",
            "the body Bar",
            "shortened by 0.05 mm",
            "suppressed",
        ] {
            assert!(page.contains(said), "{said}: {page}");
        }
        let cases = [json!({"name": "Service",
            "bolts": [{"bolt": "M8", "force": 13500.0, "shortening": 0.02,
                       "length": 24.0, "material": "Class 8.8"}]})];
        let after = written(|out, units| bolt_forces_html(out, &cases, units));
        for said in ["13500 N", "24 mm", "Class 8.8"] {
            assert!(after.contains(said), "{said}: {after}");
        }
    }

    #[test]
    fn a_nonlinear_studys_plastic_bodies_and_contacts_are_said() {
        let setup = setup(json!({"name": "S", "kind": "nonlinear",
            "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
            "load_cases": [{"name": "Service", "loads": []}],
            "contacts": [{"name": "C1", "type": "friction", "friction": 0.15,
                          "sides": [["F1:top"], ["F2:top"]]}],
            "nonlinear": {"large_displacements": false, "plastic": [
                {"body": "F1.b0", "tangent_modulus": 1500.0},
                {"body": "F2.b0"}]}}));
        let page = written(|out, units| nonlinear_html(out, &setup, units));
        for said in [
            "small, so the loads act on the undeformed shape",
            "235 MPa",
            "a line of slope 1500 MPa",
            "the material's stress–strain curve: 250 MPa at 0.0012; 400 MPa at 0.1",
        ] {
            assert!(page.contains(said), "{said}: {page}");
        }
        assert_eq!(
            used_load_case(&setup.study).as_deref(),
            Some("The study is of the load case Service.")
        );
        let units = Units::of(ReportUnits::Metric);
        assert_eq!(
            contact_values(&setup.study, &setup.study.contacts[0], &units),
            "coefficient of friction 0.15"
        );
        let mut thermal = setup.study.clone();
        thermal.kind = StudyKind::Thermal;
        thermal.contacts[0].kind = ContactType::Bonded;
        thermal.contacts[0].conductance = Some(5000.0);
        assert_eq!(
            contact_values(&thermal, &thermal.contacts[0], &units),
            "conductance 5000 W/(m²·K)"
        );
    }

    #[test]
    fn a_print_strength_studys_settings_are_said() {
        let mut setup = setup(json!({"name": "S", "kind": "print_strength",
            "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}]}));
        let study = StudyPrint {
            infill_density: Some(40.0),
            ..StudyPrint::default()
        };
        let body = BodyPrint {
            layer_height: Some(0.2),
            wall_loops: Some(3),
            build_direction: Some([1.0, 0.0, 0.0]),
            ..BodyPrint::default()
        };
        setup.extras.print = Some(ResolvedPrint::new(&study, &body));
        let page = written(|out, units| print_html(out, &setup, units));
        for said in [
            "0.2 mm",
            "40 %",
            "(1, 0, 0)",
            "the body's print orientation",
        ] {
            assert!(page.contains(said), "{said}: {page}");
        }
    }
}
