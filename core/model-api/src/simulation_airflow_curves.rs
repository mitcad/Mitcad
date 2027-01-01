// SPDX-License-Identifier: MIT
//! Curves of an external flow's results (mitcad#8145): the pressure
//! coefficient around the bodies in a section (`simulation_section_curve`),
//! and what the flow reads along a path (`simulation_path_curve`,
//! `simulation_path.rs`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation::SectionInput;
use super::simulation_airflow::{
    FlowMoment, Quantity, body_names, flow_of, no_load_case, plane_of,
};
use super::simulation_path::{PathCurveQuery, PathPlaces, PathReading};
use mitcad_flow::around::{Outline, Place, Side};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

/// The `simulation_section_curve` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SectionCurveQuery {
    study: String,
    /// The plane, as `simulation_field` takes it.
    section: SectionInput,
    #[serde(default)]
    moment: FlowMoment,
}

/// The `simulation_section_curve` query: for each body that the plane cuts
/// its `name` and two `sides`, each with `place` (0 at the body's front, 1 at
/// its end along the flow), `pressure_coefficient` there (null where the
/// cells do not see the flow, and between two pieces of the body) and
/// `points` (three numbers each, mm); and its `lowest` and `highest`.
/// `along_flow` is false, and there are no bodies, for a plane square to the
/// flow.
pub(super) fn section_curve_json<K: Kernel>(
    doc: &Document<K>,
    query: &SectionCurveQuery,
) -> Result<Value, ApiError> {
    let Some((found, current)) = flow_of(doc, &query.study)? else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let results = &found.results;
    let surface: Vec<[f64; 3]> = results
        .surface
        .points
        .iter()
        .map(|p| results.frame.point_back(*p))
        .collect();
    let (origin, normal) = plane_of(&query.section, &surface)?;
    let names = body_names(doc, doc.simulation_study(&query.study)?);
    let outlines = results.around(query.moment.when(), origin, normal);
    let bodies: Vec<Value> = outlines
        .iter()
        .flatten()
        .map(|outline| body_json(names.get(outline.body as usize), outline))
        .collect();
    Ok(json!({
        "study": query.study,
        "solved": true,
        "current": current,
        "origin": origin,
        "normal": normal,
        "along_flow": outlines.is_some(),
        "bodies": bodies,
        "checked": results.numbers.checked,
        "warning": results.numbers.warning(&names),
    }))
}

/// One body of the answer: its two sides, and its lowest and highest
/// coefficient with their places.
fn body_json(name: Option<&String>, outline: &Outline) -> Value {
    let known = || {
        outline
            .sides
            .iter()
            .flat_map(|side| side.runs.iter().flatten())
            .filter_map(|at| at.pressure.map(|pressure| (pressure, at)))
    };
    let told = |found: Option<(f64, &Place)>| {
        found.map(|(pressure, at)| {
            json!({"pressure_coefficient": pressure, "place": at.along, "point": at.point})
        })
    };
    json!({
        "name": name,
        "sides": outline.sides.iter().map(side_json).collect::<Vec<_>>(),
        "lowest": told(known().min_by(|a, b| a.0.total_cmp(&b.0))),
        "highest": told(known().max_by(|a, b| a.0.total_cmp(&b.0))),
    })
}

fn side_json(side: &Side) -> Value {
    let (mut place, mut pressure, mut points) = (Vec::new(), Vec::new(), Vec::new());
    for run in &side.runs {
        if !place.is_empty() {
            // The next piece of the body: no line between the two.
            place.push(run[0].along);
            pressure.push(None);
            points.extend(run[0].point);
        }
        for at in run {
            place.push(at.along);
            pressure.push(at.pressure);
            points.extend(at.point);
        }
    }
    json!({
        "side": side.name,
        "place": place,
        "pressure_coefficient": pressure,
        "points": points,
    })
}

/// What an external flow reads along a path; none without results.
pub(super) fn along_path<K: Kernel>(
    doc: &Document<K>,
    query: &PathCurveQuery,
) -> Result<Option<(PathPlaces, PathReading)>, ApiError> {
    no_load_case(&query.study, query.load_case.as_deref())?;
    let name = query.quantity.as_deref().unwrap_or("pressure");
    let quantity = Quantity::named(name)?;
    let Some((found, current)) = flow_of(doc, &query.study)? else {
        return Ok(None);
    };
    let results = &found.results;
    // Two places in a cell: the values between the cells are straight lines.
    let path = PathPlaces::of(doc, &query.path, 0.5 * results.numbers.cell_size)?;
    let values = results
        .along(query.moment.unwrap_or_default().when(), &path.places)
        .into_iter()
        .map(|read| read.map(|read| read.value(|at| quantity.of(results, at))))
        .collect();
    let names = body_names(doc, doc.simulation_study(&query.study)?);
    Ok(Some((
        path,
        PathReading {
            current,
            quantity: name.to_owned(),
            unit: quantity.unit().to_owned(),
            load_case: None,
            time: None,
            end: None,
            values,
            drawn: None,
            warning: results.numbers.warning(&names),
        },
    )))
}
