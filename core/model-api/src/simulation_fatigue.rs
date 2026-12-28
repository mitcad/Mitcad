// SPDX-License-Identifier: MIT
//! Fatigue studies in the API (mitcad#6150): the `simulation_fatigue_curve`
//! query (the bodies' S-N curves with what the part's factors do to them),
//! the `simulation_load_history` query (a CSV file's column as factors of a
//! load case), the results, fields, solve and report of a fatigue study.
//! See `reference/simulation.md`, "Simulation studies: fatigue".

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation::{
    FieldQuery, ResultsQuery, extremes, field_probes, outline_json, stage_name,
};
use super::simulation_mesh::meshing_json;
use super::simulation_overlays as overlays;
use super::simulation_report::{ReportSetup, Units, escape, number, table};
use mitcad_fea::Stage;
use mitcad_fea::probe::locate;
use mitcad_fea::surface::node_field;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::fatigue::{
    CurveNumbers, EventCycle, FatigueNumbers, FatigueQuantity, FatigueResults, LIMITS, MOST_LIFE,
    StudyFatigue, event_label,
};
use mitcad_model::simulation::load_history::HistoryFile;
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::{Document, FatigueProgress, PreparedFatigue};

/// The largest fatigue safety factor told.
const MOST_SAFETY: f64 = mitcad_fea::fatigue::evaluate::MOST_SAFETY;

/// The `simulation_fatigue_curve` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CurveQuery {
    study: String,
    /// Values in the place of the study's own, not kept: what they would
    /// do.
    #[serde(default)]
    fatigue: Option<StudyFatigue>,
}

/// The `simulation_load_history` query: a file or its text.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HistoryQuery {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    text: Option<String>,
    /// The column that holds the factors; the only one when left out.
    #[serde(default)]
    column: Option<String>,
}

/// The `simulation_fatigue_curve` query: the static study's load cases and
/// each of its bodies with its material's curve and the part's, or why it
/// has none.
pub(super) fn curve_json<K: Kernel>(
    doc: &Document<K>,
    query: &CurveQuery,
) -> Result<Value, ApiError> {
    let study = doc.simulation_study(&query.study)?;
    let values = query.fatigue.as_ref().unwrap_or(&study.fatigue);
    let source = match doc.fatigue_source(values) {
        Ok(source) => source,
        Err(why) => {
            return Ok(json!({
                "study": query.study, "source": Value::Null, "problem": why,
                "load_cases": [], "bodies": [],
            }));
        }
    };
    let bodies: Vec<Value> = doc
        .fatigue_curves(values, source)
        .into_iter()
        .map(|(name, curve)| match curve {
            Ok(curve) => json!({"name": name, "curve": CurveNumbers::from(&curve)}),
            Err(why) => json!({"name": name, "curve": Value::Null, "problem": why}),
        })
        .collect();
    Ok(json!({
        "study": query.study,
        "source": source.name,
        "load_cases": doc.static_load_cases(source),
        "bodies": bodies,
        "units": {"stress": "MPa", "life": "cycles"},
    }))
}

/// The `simulation_load_history` query: the file's columns and, of the one
/// named (or the only one), its turning points as `factors`.
pub(super) fn history_json(query: &HistoryQuery) -> Result<Value, ApiError> {
    let text = match (&query.path, &query.text) {
        (Some(path), None) => {
            std::fs::read_to_string(path).map_err(|e| ApiError(format!("{path}: {e}")))?
        }
        (None, Some(text)) => text.clone(),
        _ => {
            return Err(ApiError(
                "a load history is read from a path or from a text".to_owned(),
            ));
        }
    };
    let file = HistoryFile::read(&text).map_err(ApiError)?;
    let mut answer = json!({"columns": file.columns, "column": Value::Null});
    let column = match &query.column {
        Some(column) => column.trim(),
        None if file.columns.len() == 1 => &file.columns[0],
        None => return Ok(answer),
    };
    let history = file.history(Some(column)).map_err(ApiError)?;
    answer["column"] = json!(column);
    answer["values"] = json!(history.values);
    answer["factors"] = json!(history.factors);
    answer["lowest"] = json!(history.lowest);
    answer["highest"] = json!(history.highest);
    Ok(answer)
}

/// Whether a study is a fatigue study.
pub(super) fn is_fatigue<K: Kernel>(doc: &Document<K>, name: &str) -> Result<bool, ApiError> {
    Ok(doc.simulation_study(name)?.kind == StudyKind::Fatigue)
}

/// A fatigue study's results as `simulation_results` and
/// `solve_simulation_study` give them.
fn results_value(numbers: &FatigueNumbers) -> Value {
    let mut answer = json!(numbers);
    answer["analysis"] = json!("fatigue");
    answer["units"] = json!({"stress": "MPa", "life": "cycles", "length": "mm"});
    answer["limits"] = json!(LIMITS);
    answer
}

/// Adds what the static study's stresses assume of its materials to a
/// result's warnings.
pub(super) fn add_warnings(answer: &mut Value, assumed: &[String]) {
    if let Some(warnings) = answer["warnings"].as_array_mut() {
        warnings.extend(assumed.iter().map(|note| json!(note)));
    }
}

/// Whether results are of the study and the design as they are now.
fn is_current<K: Kernel>(doc: &Document<K>, study: &str, results: &FatigueResults) -> bool {
    doc.simulation_key(study)
        .is_ok_and(|key| key == results.numbers.key)
}

/// A solved fatigue study's row in `simulation_studies`.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Option<Value> {
    let results = doc.fatigue_results(&study.name)?;
    let numbers = &results.numbers;
    Some(json!({
        "verdict": numbers.verdict,
        "life": numbers.life,
        "repeats": numbers.repeats,
        "damage": numbers.damage,
        "safety_factor": numbers.safety_factor,
        "estimated": numbers.bodies.iter().any(|b| b.curve.estimated),
        "current": is_current(doc, &study.name, &results),
    }))
}

/// The surface node nearest to a point, when the point is in a body; and
/// the body.
fn surface_node(results: &FatigueResults, at: [f64; 3]) -> Option<(usize, usize)> {
    let mesh = &results.source.mesh;
    let body = mesh.elements[locate(mesh, at)?.element].body;
    let distance = |node: usize| {
        let p = mesh.nodes[node];
        (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f64>()
    };
    mitcad_fea::surface::outer_faces(mesh)
        .into_iter()
        .filter(|(element, _)| mesh.elements[*element].body == body)
        .flat_map(|(element, local)| {
            mitcad_fea::mesh::TET10_FACES[local].map(|l| mesh.elements[element].nodes[l])
        })
        .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
        .map(|node| (node, body))
}

/// The `simulation_results` of a fatigue study: the current ones, worked
/// out from its static study's results when those are at hand, else the
/// session's last ones.
pub(super) fn results_json<K: Kernel>(
    doc: &Document<K>,
    query: &ResultsQuery,
) -> Result<Value, ApiError> {
    let study = query.study();
    if query.load_case().is_some() {
        return Err(ApiError(format!(
            "{study} has no load cases of its own: its load cycles are counted together"
        )));
    }
    let folder = query.cache().map(ResultsFolder::new);
    doc.current_fatigue_results(study, folder.as_ref())?;
    let Some(results) = doc.fatigue_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mut answer = results_value(&results.numbers);
    let own = doc.simulation_study(study)?;
    add_warnings(&mut answer, &doc.simulation_material_notes(own));
    add_warnings(&mut answer, &doc.simulation_method_notes(own));
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(is_current(doc, study, &results));
    if let Some(at) = query.at() {
        let value = |node: usize, quantity| results.values(quantity)[node];
        answer["probe"] = match surface_node(&results, at) {
            Some((node, body)) => json!({
                "at": at,
                "body": results.numbers.bodies.get(body).map(|b| &b.name),
                "surface_at": results.source.mesh.nodes[node],
                "life": value(node, FatigueQuantity::Life),
                "damage": value(node, FatigueQuantity::Damage),
                "fatigue_safety_factor": value(node, FatigueQuantity::FatigueSafetyFactor),
                "equivalent_alternating_stress":
                    value(node, FatigueQuantity::EquivalentAlternatingStress),
            }),
            None => json!({"at": at, "body": Value::Null}),
        };
    }
    Ok(answer)
}

/// The `simulation_field` of a fatigue study: a quantity on the bodies'
/// surfaces, undeformed. `scale_type` is `logarithmic` for the life;
/// `or_more` the value that stands for itself and everything over it.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    query: &FieldQuery,
) -> Result<Value, ApiError> {
    let study = &query.study;
    if query.load_case.is_some() {
        return Err(ApiError(format!(
            "{study} has no load cases of its own: its load cycles are counted together"
        )));
    }
    if query.section.is_some() || !query.iso.is_empty() {
        return Err(ApiError(format!(
            "{study} has no sections or iso-surfaces: a crack starts at the surface, and only the surface's life is calculated"
        )));
    }
    let name = query.quantity.as_deref().unwrap_or("life");
    let quantity: FatigueQuantity = serde_json::from_value(json!(name)).map_err(|_| {
        ApiError(format!(
            "a fatigue study has no {name} (life, damage, fatigue_safety_factor or equivalent_alternating_stress)"
        ))
    })?;
    // Worked out again from the static study's results when those are new.
    doc.current_fatigue_results(study, None)?;
    let Some(results) = doc.fatigue_results(study) else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let mesh = &results.source.mesh;
    let nodal = results.values(quantity);
    let mut field = node_field(mesh, &nodal, None, 0.0);
    let (min_at, max_at) = extremes(&field.points, &field.values);
    let outline = if query.outline {
        outline_json(&field)
    } else {
        Value::Null
    };
    // What is drawn over the results (mitcad#6728).
    let over = if query.overlays().any() {
        let whole = field.clone();
        let surface = overlays::Surface {
            rest: &whole,
            drawn: &whole,
            solid_triangles: whole.triangles.len(),
            edges: None,
            plane: None,
            load_case: None,
        };
        overlays::put(doc, query.overlays(), surface, &mut field)?
    } else {
        overlays::Overlays::default()
    };
    let (unit, or_more) = match quantity {
        FatigueQuantity::Life => ("cycles", Some(MOST_LIFE)),
        FatigueQuantity::Damage => ("", None),
        FatigueQuantity::FatigueSafetyFactor => ("", Some(MOST_SAFETY)),
        FatigueQuantity::EquivalentAlternatingStress => ("MPa", results.breaking_stress()),
    };
    let probes: Vec<Value> = field_probes(doc, query)
        .iter()
        .map(|probe| {
            let found = surface_node(&results, probe.at);
            json!({
                "name": probe.name,
                "at": probe.at,
                "body": found.and_then(|(_, body)| results.numbers.bodies.get(body))
                    .map(|b| &b.name),
                "value": found.map(|(node, _)| nodal[node]),
                "drawn": probe.at,
            })
        })
        .collect();
    let points: Vec<f64> = field.points.iter().flatten().copied().collect();
    let triangles: Vec<u32> = field.triangles.iter().flatten().copied().collect();
    let mut answer = json!({
        "study": study,
        "solved": true,
        "current": is_current(doc, study, &results),
        "load_case": Value::Null,
        "quantity": name,
        "unit": unit,
        "scale": 0.0,
        "scale_type": if quantity == FatigueQuantity::Life { "logarithmic" } else { "linear" },
        "or_more": or_more,
        "min": field.min,
        "max": field.max,
        "min_at": min_at,
        "max_at": max_at,
        // Where the bodies crack first, whatever is shown.
        "worst_at": results.numbers.at,
        "points": points,
        "values": field.values,
        "triangles": triangles,
        "section": Value::Null,
        "probes": probes,
        "iso": [],
        "outline": outline,
    });
    over.write(&mut answer);
    Ok(answer)
}

/// A fatigue study's solve prepared on the document's thread.
pub(super) struct FatigueSolve(PreparedFatigue);

impl FatigueSolve {
    pub(super) fn prepare<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        folder: Option<&ResultsFolder>,
        vtk: bool,
        gpu: bool,
    ) -> Result<Self, ApiError> {
        if vtk {
            return Err(ApiError(format!(
                "{name} writes no VTK file: write its static study's"
            )));
        }
        let mut prepared = doc.prepare_fatigue_solve(name, folder)?;
        if let PreparedFatigue::Job(job) = &mut prepared {
            job.set_gpu(gpu);
        }
        Ok(Self(prepared))
    }

    /// The answer of `solve_simulation_study` without the study's name.
    pub(super) fn run(&self) -> Result<Value, ApiError> {
        let report = match &self.0 {
            PreparedFatigue::Current(report) => report.clone(),
            PreparedFatigue::Job(job) => job.run().map_err(ApiError)?,
        };
        let mut answer = results_value(&report.results.numbers);
        answer["from_cache"] = json!(report.from_cache);
        Ok(answer)
    }

    pub(super) fn cancel(&self) {
        if let PreparedFatigue::Job(job) = &self.0 {
            job.cancel();
        }
    }

    /// The static study's stages while it is solved, then `fatigue`.
    pub(super) fn progress(&self) -> Value {
        let (progress, meshing) = match &self.0 {
            PreparedFatigue::Current(_) => (FatigueProgress::Done, None),
            PreparedFatigue::Job(job) => (job.progress(), job.meshing()),
        };
        match progress {
            FatigueProgress::StaticStudy(stage, fraction) => {
                let mut answer = json!({"stage": stage.map(stage_name), "fraction": fraction});
                if let (Some(Stage::Mesh), Some(meshing)) = (stage, meshing) {
                    answer["meshing"] = meshing_json(&meshing);
                }
                answer
            }
            FatigueProgress::Fatigue => json!({"stage": "fatigue", "fraction": 0.0}),
            FatigueProgress::Done => json!({"stage": Value::Null, "fraction": 1.0}),
        }
    }
}

fn row(name: &str, value: String) -> Vec<String> {
    vec![name.to_owned(), escape(&value)]
}

/// What load cycles do, in words.
fn cycle_words(load: &EventCycle) -> String {
    let named = |name: &str| {
        if name.is_empty() {
            "the load".to_owned()
        } else {
            name.to_owned()
        }
    };
    match load {
        EventCycle::Reversed { load_case } => format!("{} fully reversed", named(load_case)),
        EventCycle::ZeroToFull { load_case } => format!("{} from zero to full", named(load_case)),
        EventCycle::Ratio { load_case, ratio } => {
            format!(
                "{} with a load ratio of {}",
                named(load_case),
                number(*ratio)
            )
        }
        EventCycle::Between { load_case, other } => format!("between {load_case} and {other}"),
        EventCycle::History {
            load_case,
            factors,
            file,
        } => {
            let from = if file.is_empty() {
                String::new()
            } else {
                format!(" from {file}")
            };
            format!(
                "{} by a history{from} of {} turning points",
                named(load_case),
                factors.len()
            )
        }
    }
}

/// A setting's words: its name in the file form with spaces.
fn setting(values: &Value, key: &str) -> String {
    values[key]
        .as_str()
        .unwrap_or_default()
        .replace("von_mises", "von Mises")
        .replace('_', " ")
}

/// A fatigue study's set-up in the report.
pub(super) fn setup_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let values = &setup.study.fatigue;
    let written = json!(values);
    let mut list = vec![
        row("Study", values.study.clone()),
        row("Stress", setting(&written, "criterion")),
        row("Mean stress", setting(&written, "mean_stress")),
        row("Surface finish", setting(&written, "finish")),
        row(
            "Section diameter",
            values
                .diameter
                .map_or_else(|| "not counted".to_owned(), |d| units.length.text(d)),
        ),
        row("Kind of loading", setting(&written, "loading")),
        row(
            "Reliability",
            format!("{} %", number(values.reliability.percent())),
        ),
        row("Notch factor", number(values.notch)),
    ];
    // Of a vibration study's stress (mitcad#6433).
    if let Some(frequency) = values.frequency {
        list.insert(1, row("Frequency", format!("{} Hz", number(frequency))));
    }
    table(out, &["Setting", "Value"], &list);
    out.push_str("<h3>Load cycles</h3>\n");
    let events: Vec<Vec<String>> = values
        .events
        .iter()
        .enumerate()
        .map(|(i, event)| {
            vec![
                escape(&event_label(event, i)),
                escape(&cycle_words(&event.load)),
                grouped(event.cycles),
            ]
        })
        .collect();
    table(out, &["Name", "Load", "Cycles"], &events);
}

/// A number of cycles with its digits in groups.
fn grouped(value: f64) -> String {
    if !(1.0..1e15).contains(&value) {
        return number(value);
    }
    let digits = format!("{value:.0}");
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

/// A life; none: without end.
fn life_text(life: Option<f64>) -> String {
    match life {
        None => "without end".to_owned(),
        Some(life) if life < 1.0 => "under one cycle".to_owned(),
        Some(life) if life > MOST_LIFE => format!("over {}", grouped(MOST_LIFE)),
        Some(life) => grouped(life),
    }
}

/// A fatigue study's results in the report, from the results themselves.
pub(super) fn results_html(out: &mut String, results: &Value, units: &Units) {
    let Ok(r) = serde_json::from_value::<FatigueNumbers>(results.clone()) else {
        return;
    };
    let paragraph = |out: &mut String, class: &str, text: &str| {
        out.push_str(&format!("<p class=\"{class}\">{}</p>\n", escape(text)));
    };
    let several = r.bodies.len() > 1;
    let first = r.bodies.get(r.worst_body).map_or("", |b| b.name.as_str());
    let verdict = if several {
        format!("{first}: {}.", r.verdict)
    } else {
        format!("{}.", r.verdict)
    };
    out.push_str(&format!("<p><b>{}</b></p>\n", escape(&verdict)));
    for warning in &r.warnings {
        paragraph(out, "warning", warning);
    }
    let rows: Vec<Vec<String>> = r
        .bodies
        .iter()
        .map(|b| {
            vec![
                escape(&b.name),
                life_text(b.life),
                number(b.damage),
                units.length.vector(&b.at),
                number(b.safety_factor),
                units.length.vector(&b.safety_factor_at),
                b.yield_safety_factor
                    .map_or_else(|| "no yield strength given".to_owned(), number),
                units.stress.text(b.largest_stress),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Body",
            "Life, cycles",
            "Damage",
            "Cracks first at",
            "Lowest fatigue safety factor",
            "At",
            "Safety factor against yielding",
            "Largest von Mises stress",
        ],
        &rows,
    );
    for b in &r.bodies {
        out.push_str(&format!("<h3>{}: S-N curve</h3>\n", escape(&b.name)));
        if b.curve.estimated {
            paragraph(
                out,
                "warning",
                "Estimated from the tensile strength, not measured.",
            );
        }
        let limit = |limit: Option<f64>| {
            limit.map_or_else(|| "none".to_owned(), |limit| units.stress.text(limit))
        };
        let f = &b.curve.factors;
        table(
            out,
            &["Value", "Number"],
            &[
                row("Material", b.curve.material.clone()),
                row(
                    "Endurance limit, smooth specimen",
                    limit(b.curve.specimen_limit),
                ),
                row("Surface finish", format!("× {}", number(f.finish))),
                row("Size", format!("× {}", number(f.size))),
                row("Kind of loading", format!("× {}", number(f.loading))),
                row("Reliability", format!("× {}", number(f.reliability))),
                row("Notch", format!("÷ {}", number(f.notch))),
                row("Endurance limit, part", limit(b.curve.part_limit)),
            ],
        );
        let points = |points: &[[f64; 2]]| -> Vec<Vec<String>> {
            points
                .iter()
                .map(|[cycles, stress]| vec![grouped(*cycles), units.stress.text(*stress)])
                .collect()
        };
        table(
            out,
            &["Cycles", "Stress amplitude, part"],
            &points(&b.curve.part),
        );
        out.push_str("<h3>Load cycles where it cracks first</h3>\n");
        let events: Vec<Vec<String>> = b
            .events
            .iter()
            .map(|e| {
                vec![
                    escape(&e.name),
                    grouped(e.cycles),
                    units.stress.text(e.amplitude),
                    units.stress.text(e.mean),
                    e.reversed
                        .map_or_else(|| "breaks".to_owned(), |s| units.stress.text(s)),
                    life_text(e.life),
                    number(e.damage),
                ]
            })
            .collect();
        table(
            out,
            &[
                "Name",
                "Cycles",
                "Stress amplitude",
                "Mean stress",
                "Equivalent alternating stress",
                "Life of it alone",
                "Damage",
            ],
            &events,
        );
    }
    out.push_str("<h3>Limits</h3>\n");
    for limit in LIMITS {
        paragraph(out, "note", limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation_report::ReportUnits;

    fn results() -> Value {
        let curve = json!({
            "material": "Steel <A>", "estimated": true,
            "specimen": [[1000, 400], [1_000_000, 200]], "part": [[1000, 400], [1_000_000, 100]],
            "specimen_limit": 200, "part_limit": 100,
            "factors": {"finish": 0.7, "size": 1, "loading": 0.85, "reliability": 0.814, "notch": 1}
        });
        let event = json!({"name": "Start", "cycles": 100_000, "damage": 1.2, "amplitude": 150,
                           "mean": 0, "reversed": 150, "life": 83_520});
        let body = json!({
            "name": "Arm", "curve": curve, "life": 83_520, "repeats": 0.8352, "damage": 1.197,
            "safety_factor": 0.97, "safety_factor_at": [50.8, 0, 0], "at": [25.4, 0, 0],
            "largest_stress": 150, "largest_stress_at": [25.4, 0, 0], "yield_strength": 250,
            "yield_safety_factor": 1.667, "events": [event]
        });
        json!({
            "key": "0a", "source": "Static1", "cycles": 100_000,
            "verdict": "Cracks after about 84 000 cycles, before the 100 000 asked for",
            "worst_body": 0, "life": 83_520, "repeats": 0.8352, "damage": 1.197,
            "safety_factor": 0.97, "at": [25.4, 0, 0], "bodies": [body],
            "warnings": ["The curve is estimated."]
        })
    }

    /// What `simulation_results` adds does not keep the report from reading
    /// the results; stresses and lengths are in the report's units.
    #[test]
    fn the_report_shows_the_results() {
        let read: FatigueNumbers = serde_json::from_value(results()).expect("the results' form");
        let mut answer = results_value(&read);
        answer["study"] = json!("Fatigue1");
        let mut out = String::new();
        results_html(&mut out, &answer, &Units::of(ReportUnits::Inch));
        for part in [
            "<b>Cracks after about 84 000 cycles, before the 100 000 asked for.</b>",
            "<p class=\"warning\">The curve is estimated.</p>",
            "<p class=\"warning\">Estimated from the tensile strength, not measured.</p>",
            "<td>83 520</td>",
            "<td>(1, 0, 0) in</td>",
            // Where the loads can grow the least, and to yielding.
            "<td>(2, 0, 0) in</td>",
            "<td>1.667</td>",
            "Steel &lt;A&gt;",
            "<td>× 0.814</td>",
            " psi</td>",
        ] {
            assert!(out.contains(part), "{part} is not in {out}");
        }
        assert!(out.contains(&escape(LIMITS[2])));
    }

    #[test]
    fn a_history_gives_its_columns_then_its_factors() {
        let query = |value: Value| serde_json::from_value::<HistoryQuery>(value).unwrap();
        let text = "time,load\n0,0\n1,1\n2,-0.5\n3,0\n";
        let columns = history_json(&query(json!({"text": text}))).unwrap();
        assert_eq!(columns["columns"], json!(["time", "load"]));
        assert!(columns["column"].is_null() && columns.get("factors").is_none());
        let read = history_json(&query(json!({"text": text, "column": "load"}))).unwrap();
        assert_eq!(read["factors"], json!([0.0, 1.0, -0.5, 0.0]));
        assert_eq!(read["values"], 4);
        assert!(history_json(&query(json!({}))).is_err());
    }
}
