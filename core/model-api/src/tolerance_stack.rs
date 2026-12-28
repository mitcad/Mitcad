// SPDX-License-Identifier: MIT
//! The `tolerance_stack` query (mitcad#7237;
//! `reference/construction-measure.md`, "Tolerance stack"): the gap a chain
//! of dimensions leaves with every dimension off within its tolerance, of a
//! kept tolerance stack (by its `name`) or of a definition (`def`).
//!
//! Here each row gets its numbers: the picks are measured as annotations
//! measure theirs (`AnalysisOps::measure_picks`, kept while what they are
//! on stays the same) and laid along the stack's direction, the typed
//! values are evaluated, and the tolerance is found: the row's own, the
//! annotation's, or the stack's general one. The gap itself is
//! `mitcad_model::tolerance_stack::calculate`.
//!
//! What keeps a row from being calculated is said at that row (`error`,
//! with `broken` when what it was picked from is gone), and the stack is
//! then not calculated. A chain whose nominal values do not add up to the
//! gap picked in the model is calculated, and passes by no method.

use mitcad_vec3::{add_scaled, dot, norm, sub, unit};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::analysis::MeasuredPicks;
use super::measure_axes::Element;
use super::measurements::{Drawn, values_of};
use super::prelude::*;
use mitcad_model::datum::Vec3;
use mitcad_model::kernel::Kernel;
use mitcad_model::tolerance_stack::{
    GapRange, SpreadGap, StackResult, StackRow, StackSettings, calculate, nominal_gap,
};
use mitcad_model::{
    AnalysisDef, Annotation, DimensionWay, Document, GeneralTolerance, MeasureKind, MeasurePick,
    StackGap, StackSign, StackSource, StackTolerance, Tolerance, ToleranceStackAnalysis,
    ToleranceStackRow,
};

/// A direction this much (radians) off the stack's is another direction: a
/// length turned by it is shorter by less than a billionth of itself.
const SLANT: f64 = 1e-5;

/// The rows add up to the measured gap within this (mm).
const ADDS_UP: f64 = 1e-3;

/// Picks closer than this (mm) give no direction between them.
const TOUCHING: f64 = 1e-6;

const SLANTED: &str = "it does not run along the stack's direction: a stack adds up dimensions in \
                       one direction";

const NOT_FOUND: &str = "what it was picked from is not in the design at the timeline marker: \
                         pick it again";

/// The `tolerance_stack` query: a kept stack by its `name`, or a
/// definition as `add_analysis` takes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToleranceStackQuery {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    def: Option<Box<AnalysisDef>>,
}

/// Why a row has no numbers.
struct RowError {
    why: String,
    /// What it was picked from is gone.
    broken: bool,
}

impl RowError {
    fn gone() -> Self {
        Self {
            why: NOT_FOUND.to_owned(),
            broken: true,
        }
    }
}

impl From<String> for RowError {
    fn from(why: String) -> Self {
        Self { why, broken: false }
    }
}

/// A row's nominal value.
#[derive(Default)]
struct Nominal {
    value: f64,
    /// Where it is along the direction, for a row picked in the model.
    ends: Option<[f64; 2]>,
    /// A point of the model on it.
    point: Option<Vec3>,
    /// The upper and lower deviation of the annotation it is taken from.
    tolerance: Option<(f64, f64)>,
    /// It is a radius: a fit is of its diameter, and half of it.
    radius: bool,
    /// Its direction in the model is not known: not checked.
    way_unknown: bool,
}

/// A row with its numbers.
struct Reckoned {
    nominal: Nominal,
    /// The deviations and where they are from (`row`, `annotation`,
    /// `general`); None for a row that lacks a tolerance.
    tolerance: Option<((f64, f64), &'static str)>,
}

/// The two directions are along each other, either way.
fn parallel(a: Vec3, b: Vec3) -> bool {
    norm(mitcad_vec3::cross(a, b)) <= SLANT
}

/// The two directions are square to each other.
fn square(a: Vec3, b: Vec3) -> bool {
    dot(a, b).abs() <= SLANT
}

/// Where a pick lies along the direction; None when that depends on where
/// on it one looks (a slanted face, an edge along the direction).
fn position(element: &Element, direction: Vec3) -> Option<f64> {
    match *element {
        Element::Plane { origin, normal } => {
            parallel(unit(normal)?, direction).then(|| dot(origin, direction))
        }
        Element::Line { start, end } => {
            square(unit(sub(end, start))?, direction).then(|| dot(start, direction))
        }
        // A circle square to the direction is at its center.
        Element::Axis {
            origin,
            direction: axis,
            center,
        } => (square(axis, direction) || (center && parallel(axis, direction)))
            .then(|| dot(origin, direction)),
        Element::Point(point) => Some(dot(point, direction)),
    }
}

/// The direction between two picks: a face's or plane's normal, else from
/// one axis, edge or point to the other.
fn direction_between(picks: &MeasuredPicks) -> Result<Vec3, String> {
    const NONE: &str = "the picks give no direction: choose the stack's direction";
    let normal = |element: &Option<Element>| match element {
        Some(Element::Plane { normal, .. }) => unit(*normal),
        _ => None,
    };
    let [a, b] = &picks.elements;
    match (normal(a), normal(b)) {
        (Some(a), Some(b)) if parallel(a, b) => return Ok(a),
        (Some(_), Some(_)) => {
            return Err(
                "the first and the last pick are not parallel: choose the stack's direction"
                    .to_owned(),
            );
        }
        (Some(n), None) | (None, Some(n)) => return Ok(n),
        (None, None) => {}
    }
    let found = values_of(picks);
    [
        MeasureKind::AxisDistance,
        MeasureKind::CenterDistance,
        MeasureKind::Distance,
    ]
    .into_iter()
    .filter_map(|kind| found.iter().find(|f| f.kind == kind))
    .find_map(|f| match f.drawn {
        Drawn::Ends([p, q]) if norm(sub(q, p)) > TOUCHING => unit(sub(q, p)),
        _ => None,
    })
    .ok_or_else(|| NONE.to_owned())
}

/// The first and the last pick the direction is found between: the gap's
/// two, else those of the rows.
fn outer_picks<K: Kernel>(
    doc: &Document<K>,
    def: &ToleranceStackAnalysis,
) -> Option<[MeasurePick; 2]> {
    if let Some(gap) = &def.gap {
        return Some([gap.a.clone(), gap.b.clone()]);
    }
    let mut picks: Vec<MeasurePick> = Vec::new();
    for row in &def.rows {
        match &row.from {
            StackSource::Measured { a, b } => picks.extend([(**a).clone(), (**b).clone()]),
            StackSource::Annotation {
                annotation,
                gone: false,
            } => {
                if let Ok(annotation) = doc.annotation(annotation)
                    && annotation.kind.is_length()
                {
                    picks.push(annotation.a.clone());
                    picks.extend(annotation.b.clone());
                }
            }
            _ => {}
        }
    }
    let last = picks.pop()?;
    let first = picks.into_iter().next()?;
    (first != last).then_some([first, last])
}

/// The deviations of an annotation's tolerance at its value.
fn annotation_deviations(
    tolerance: &Tolerance,
    value: f64,
    radius: bool,
) -> Result<(f64, f64), String> {
    match tolerance {
        Tolerance::Symmetric { value } => Ok((*value, -*value)),
        Tolerance::Deviations { upper, lower } | Tolerance::Limits { upper, lower } => {
            Ok((*upper, *lower))
        }
        Tolerance::Fit { code, .. } => fit_deviations(code, value, radius),
    }
}

/// An ISO 286 code's deviations at a value; a radius' are half its
/// diameter's.
fn fit_deviations(code: &str, value: f64, radius: bool) -> Result<(f64, f64), String> {
    if radius {
        let (upper, lower) = mitcad_model::iso286::deviations(code, 2.0 * value)?;
        Ok((upper / 2.0, lower / 2.0))
    } else {
        mitcad_model::iso286::deviations(code, value)
    }
}

/// An annotation's value along the direction.
fn annotation_nominal<K: Kernel>(
    doc: &Document<K>,
    annotation: &Annotation,
    direction: Option<Vec3>,
) -> Result<Nominal, RowError> {
    if !annotation.kind.is_length() {
        return Err("the annotation is not a length".to_owned().into());
    }
    let picks = doc
        .measure_picks(&annotation.a, annotation.b.as_ref())
        .map_err(|_| RowError::gone())?;
    let found = values_of(&picks)
        .into_iter()
        .find(|found| found.kind == annotation.kind)
        .ok_or_else(RowError::gone)?;
    let radius = annotation.kind == MeasureKind::Radius;
    let mut nominal = Nominal {
        value: found.value,
        radius,
        ..Nominal::default()
    };
    match (found.drawn, direction) {
        (Drawn::Ends([p, q]), Some(direction)) => {
            if let Some(way) = unit(sub(q, p)).filter(|_| norm(sub(q, p)) > TOUCHING)
                && !parallel(way, direction)
            {
                return Err(SLANTED.to_owned().into());
            }
            nominal.ends = Some([dot(p, direction), dot(q, direction)]);
            nominal.point = Some(p);
        }
        (Drawn::Circle { center, axis, .. }, Some(direction)) => {
            if !square(axis, direction) {
                return Err(SLANTED.to_owned().into());
            }
            let at = dot(center, direction);
            let r = if radius {
                found.value
            } else {
                found.value / 2.0
            };
            nominal.ends = Some([if radius { at } else { at - r }, at + r]);
            nominal.point = Some(center);
        }
        _ => {}
    }
    if let Some(tolerance) = &annotation.tolerance {
        nominal.tolerance = Some(annotation_deviations(tolerance, found.value, radius)?);
    }
    Ok(nominal)
}

/// The distance of two picks along the direction.
fn measured_nominal<K: Kernel>(
    doc: &Document<K>,
    a: &MeasurePick,
    b: &MeasurePick,
    direction: Option<Vec3>,
) -> Result<Nominal, RowError> {
    let picks = doc
        .measure_picks(a, Some(b))
        .map_err(|_| RowError::gone())?;
    let direction =
        direction.ok_or_else(|| RowError::from("choose the stack's direction".to_owned()))?;
    let at = |element: &Option<Element>| {
        element
            .as_ref()
            .and_then(|element| position(element, direction))
            .ok_or_else(|| RowError::from(SLANTED.to_owned()))
    };
    let ends = [at(&picks.elements[0])?, at(&picks.elements[1])?];
    Ok(Nominal {
        value: (ends[1] - ends[0]).abs(),
        ends: Some(ends),
        point: picks.between.map(|between| between.on_a),
        ..Nominal::default()
    })
}

/// A row's nominal value and tolerance.
fn reckon<K: Kernel>(
    doc: &Document<K>,
    def: &ToleranceStackAnalysis,
    row: &ToleranceStackRow,
    direction: Option<Vec3>,
) -> Result<Reckoned, RowError> {
    if let Some(why) = doc.stack_row_gone(row) {
        return Err(RowError { why, broken: true });
    }
    row.check()?;
    let nominal = match &row.from {
        StackSource::Annotation { annotation, .. } => {
            let annotation = doc.annotation(annotation).map_err(|_| RowError::gone())?;
            annotation_nominal(doc, annotation, direction)?
        }
        StackSource::Dimension { parameter, .. } => {
            // (A negative distance goes the other way: it is as long.)
            let value = doc.stack_length(parameter)?.abs();
            let way = doc.dimension_way(parameter);
            let runs = match (way, direction) {
                (Some(DimensionWay::Along(way)), Some(direction)) => parallel(way, direction),
                (Some(DimensionWay::Across(normal)), Some(direction)) => square(normal, direction),
                _ => true,
            };
            if !runs {
                return Err(SLANTED.to_owned().into());
            }
            Nominal {
                value,
                way_unknown: way.is_none(),
                ..Nominal::default()
            }
        }
        StackSource::Measured { a, b } => measured_nominal(doc, a, b, direction)?,
        StackSource::Value { value } => Nominal {
            value: doc.stack_length(value)?,
            ..Nominal::default()
        },
        StackSource::Coating { thickness, .. } => Nominal {
            value: doc.stack_length(thickness)?,
            ..Nominal::default()
        },
    };
    if nominal.value < 0.0 {
        return Err(
            "a dimension of the stack is not less than 0: choose whether it opens or closes the gap"
                .to_owned()
                .into(),
        );
    }
    let symmetric = |value: f64| {
        if value < 0.0 {
            Err("a symmetric tolerance is not less than 0".to_owned())
        } else {
            Ok((value, -value))
        }
    };
    let own = match &row.tolerance {
        Some(StackTolerance::Symmetric { value }) => Some(symmetric(doc.stack_length(value)?)?),
        Some(StackTolerance::Deviations { upper, lower }) => {
            let (upper, lower) = (doc.stack_length(upper)?, doc.stack_length(lower)?);
            if upper < lower {
                return Err("the upper deviation is less than the lower"
                    .to_owned()
                    .into());
            }
            Some((upper, lower))
        }
        Some(StackTolerance::Fit { code }) => {
            Some(fit_deviations(code, nominal.value, nominal.radius)?)
        }
        None => None,
    };
    let tolerance = match (own, nominal.tolerance, &def.general) {
        (Some(own), _, _) => Some((own, "row")),
        (None, Some(of), _) => Some((of, "annotation")),
        (None, None, Some(GeneralTolerance::Iso2768 { class })) => {
            Some((symmetric(class.deviation(nominal.value)?)?, "general"))
        }
        (None, None, Some(GeneralTolerance::Value { value })) => {
            Some((symmetric(doc.stack_length(value)?)?, "general"))
        }
        (None, None, None) => None,
    };
    Ok(Reckoned { nominal, tolerance })
}

/// The gap as it is in the model.
struct ModelGap {
    /// Less than 0 where the two faces have passed each other.
    value: f64,
    /// Where its first and second side are along the direction.
    ends: [f64; 2],
    point: Vec3,
    /// The way the gap opens, along the direction (1) or against it (-1).
    way: f64,
}

fn model_gap<K: Kernel>(
    doc: &Document<K>,
    gap: &StackGap,
    direction: Vec3,
) -> Result<ModelGap, String> {
    let picks = doc
        .measure_picks(&gap.a, Some(&gap.b))
        .map_err(|_| NOT_FOUND.to_owned())?;
    let [a, b] = &picks.elements;
    let at = |element: &Option<Element>| {
        element
            .as_ref()
            .and_then(|element| position(element, direction))
            .ok_or_else(|| SLANTED.to_owned())
    };
    let ends = [at(a)?, at(b)?];
    let apart = ends[1] - ends[0];
    // Two faces that look at each other: the first one's normal, out of its
    // material, says which way the gap opens, also once they overlap.
    let facing = match (a, b) {
        (Some(Element::Plane { normal: na, .. }), Some(Element::Plane { normal: nb, .. }))
            if gap.a.face.is_some() && gap.b.face.is_some() =>
        {
            let (na, nb) = (dot(*na, direction), dot(*nb, direction));
            (na * nb < 0.0).then_some(na.signum())
        }
        _ => None,
    };
    let way = facing.unwrap_or(if apart < 0.0 { -1.0 } else { 1.0 });
    let point = picks.between.map_or([0.0; 3], |between| between.on_a);
    Ok(ModelGap {
        value: apart * way + 0.0,
        ends,
        point,
        way,
    })
}

/// A gap's range by a method; a chain that does not add up passes by none.
fn range_json(range: &GapRange, adds_up: bool) -> Value {
    json!({
        "minimum": range.minimum,
        "maximum": range.maximum,
        "under": range.under,
        "over": range.over,
        "passed": range.passed.map(|passed| passed && adds_up),
    })
}

fn spread_json(gap: &SpreadGap, adds_up: bool) -> Value {
    let mut value = range_json(&gap.range, adds_up);
    value["mean"] = json!(gap.mean);
    value["deviation"] = json!(gap.deviation);
    value["outside"] = json!(gap.outside);
    value
}

fn write_result(answer: &mut Value, result: &StackResult, def: &ToleranceStackAnalysis) {
    let adds_up = answer["gap"]["adds_up"] != json!(false);
    answer["calculated"] = json!(true);
    answer["worst_case"] = range_json(&result.worst_case, adds_up);
    let mut statistical = spread_json(&result.statistical, adds_up);
    statistical["cpk"] = json!(def.cpk);
    statistical["assumes"] = json!(["independent dimensions", "centered processes"]);
    answer["statistical"] = statistical;
    let simulated = &result.simulated;
    let mut value = spread_json(&simulated.gap, adds_up);
    value["least_seen"] = json!(simulated.least_seen);
    value["largest_seen"] = json!(simulated.largest_seen);
    value["tries"] = json!(simulated.tries);
    value["seed"] = json!(simulated.seed);
    answer["simulated"] = value;
    answer["matters_most"] = result
        .shares
        .iter()
        .map(|share| {
            json!({
                "row": share.row,
                "name": answer["rows"][share.row]["name"],
                "worst_case": share.worst_case,
                "variance": share.variance,
            })
        })
        .collect();
}

/// The options the design has now, in their order, and its configuration's
/// row; Null in a design without options.
fn options_json<K: Kernel>(doc: &Document<K>) -> Value {
    let table = doc.configurations();
    if table.options.is_empty() && table.rows.is_empty() {
        return Value::Null;
    }
    let parameters = doc.parameters();
    let texts = table.designation_values(parameters);
    let options: Vec<Value> = table
        .options
        .iter()
        .filter_map(|name| {
            let parameter = parameters.get(parameters.find(name)?)?;
            // A text option's text, a number's expression with its unit.
            let value = if parameter.unit().is_text() {
                texts.get(name).cloned().unwrap_or_default()
            } else {
                parameter.expression().to_owned()
            };
            Some(json!({"name": name, "value": value}))
        })
        .collect();
    json!({
        "configuration": table.current(parameters).map(|row| row.name.clone()),
        "options": options,
    })
}

/// The answer to the `tolerance_stack` query.
pub(super) fn tolerance_stack_json<K: Kernel>(
    doc: &Document<K>,
    query: &ToleranceStackQuery,
) -> Result<Value, ApiError> {
    let def = match (&query.name, &query.def) {
        (Some(name), None) => {
            let analysis = doc
                .analyses()
                .iter()
                .find(|a| &a.name == name)
                .ok_or_else(|| ApiError(format!("there is no analysis {name}")))?;
            let AnalysisDef::ToleranceStack(def) = &analysis.def else {
                return Err(ApiError(format!("{name} is not a tolerance stack")));
            };
            def
        }
        (None, Some(def)) => {
            let AnalysisDef::ToleranceStack(def) = &**def else {
                return Err(ApiError(
                    "the definition is not a tolerance stack's".to_owned(),
                ));
            };
            def
        }
        _ => {
            return Err(ApiError(
                "give a kept tolerance stack's name or a definition, one of them".to_owned(),
            ));
        }
    };
    Ok(stack_json(doc, def))
}

fn stack_json<K: Kernel>(doc: &Document<K>, def: &ToleranceStackAnalysis) -> Value {
    // What keeps the whole stack from being calculated, the first of it.
    let mut problem: Option<String> = None;
    let (direction, direction_from) = match &def.direction {
        Some(reference) => match doc.pull_direction(reference, def.occurrence.as_ref()) {
            Ok(direction) => (Some(direction), "picked"),
            Err(_) => {
                problem = Some(
                    "the direction it was given is not in the design at the timeline marker: \
                     pick it again"
                        .to_owned(),
                );
                (None, "picked")
            }
        },
        None => match outer_picks(doc, def) {
            None => (None, "none"),
            Some([first, last]) => match doc.measure_picks(&first, Some(&last)) {
                // The row or the gap it is of says that it is gone.
                Err(_) => (None, "picks"),
                Ok(picks) => match direction_between(&picks) {
                    Ok(direction) => (Some(direction), "picks"),
                    Err(why) => {
                        problem = Some(why);
                        (None, "picks")
                    }
                },
            },
        },
    };

    let reckoned: Vec<Result<Reckoned, RowError>> = def
        .rows
        .iter()
        .map(|row| reckon(doc, def, row, direction))
        .collect();
    let times = |row: &ToleranceStackRow| match row.from {
        StackSource::Coating { times, .. } => times,
        _ => 1,
    };
    let mut rows: Vec<Value> = Vec::with_capacity(def.rows.len());
    let mut numbers: Vec<StackRow> = Vec::with_capacity(def.rows.len());
    let mut without: Vec<usize> = Vec::new();
    let mut failed = 0_usize;
    for (i, (row, found)) in def.rows.iter().zip(&reckoned).enumerate() {
        let mut value = json!({
            "row": i,
            "name": row.title().unwrap_or_default(),
            "sign": row.sign,
            "times": times(row),
            "distribution": row.distribution,
        });
        match found {
            Err(error) => {
                failed += 1;
                value["error"] = json!(error.why);
                if error.broken {
                    value["broken"] = json!(true);
                }
            }
            Ok(found) => {
                value["nominal"] = json!(found.nominal.value);
                if found.nominal.way_unknown && direction.is_some() {
                    value["direction_unknown"] = json!(true);
                }
                let (upper, lower) = match found.tolerance {
                    Some(((upper, lower), from)) => {
                        value["upper"] = json!(upper + 0.0);
                        value["lower"] = json!(lower + 0.0);
                        value["tolerance_from"] = json!(from);
                        (upper, lower)
                    }
                    None => {
                        without.push(i);
                        value["tolerance_from"] = Value::Null;
                        (0.0, 0.0)
                    }
                };
                numbers.push(StackRow {
                    opens: row.sign == StackSign::Opens,
                    times: times(row),
                    nominal: found.nominal.value,
                    upper,
                    lower,
                    distribution: row.distribution,
                });
            }
        }
        rows.push(value);
    }

    // The gap in the model, and whether the rows add up to it.
    let gap = match (&def.gap, direction) {
        (Some(gap), Some(direction)) => Some(model_gap(doc, gap, direction)),
        (Some(gap), None) => doc
            .measure_picks(&gap.a, Some(&gap.b))
            .is_err()
            .then(|| Err(NOT_FOUND.to_owned())),
        (None, _) => None,
    };
    let sum = (failed == 0 && !numbers.is_empty()).then(|| nominal_gap(&numbers));
    let mut gap_json = Value::Null;
    match &gap {
        Some(Err(why)) => {
            gap_json = json!({"error": why});
            problem.get_or_insert_with(|| format!("the gap: {why}"));
        }
        Some(Ok(gap)) => {
            gap_json = json!({"measured": gap.value});
            if let Some(sum) = sum {
                let difference = sum - gap.value;
                gap_json["difference"] = json!(difference);
                gap_json["adds_up"] = json!(difference.abs() <= ADDS_UP);
            }
        }
        None => {}
    }

    // The arrows, on one line along the direction.
    let mut gap_arrow = None;
    if let Some(direction) = direction {
        let gap = gap.as_ref().and_then(|gap| gap.as_ref().ok());
        let located = || {
            reckoned
                .iter()
                .flatten()
                .find(|r| r.nominal.point.is_some())
        };
        let way = gap.map_or(1.0, |gap| gap.way);
        let base = gap
            .map(|gap| gap.point)
            .or_else(|| located().and_then(|r| r.nominal.point))
            .unwrap_or([0.0; 3]);
        let point = |s: f64| {
            // + 0.0 turns -0.0 into 0.0.
            add_scaled(base, direction, s - dot(base, direction)).map(|c| c + 0.0)
        };
        // From the gap's first side round to its second.
        let start = gap.map(|gap| gap.ends[0]).unwrap_or_else(|| {
            located()
                .and_then(|r| r.nominal.ends)
                .map_or_else(|| dot(base, direction), |ends| ends[0].min(ends[1]))
        });
        // A chain that starts with what opens the gap, a housing's depth,
        // runs from the gap's second side back to its first, so that the
        // rows without a place of their own lie where the parts do.
        let back = gap.is_some()
            && def
                .rows
                .first()
                .is_some_and(|row| row.sign == StackSign::Opens);
        let mut at = match gap {
            Some(gap) if back => gap.ends[1],
            _ => start,
        };
        for ((row, found), value) in def.rows.iter().zip(&reckoned).zip(&mut rows) {
            let Ok(found) = found else { continue };
            let step = if row.sign == StackSign::Opens {
                way
            } else {
                -way
            };
            let (from, to) = match found.nominal.ends {
                // Where it is in the model, turned the way it counts.
                Some([a, b]) => {
                    if (b - a) * step < 0.0 {
                        (b, a)
                    } else {
                        (a, b)
                    }
                }
                None => {
                    let along = step * found.nominal.value * f64::from(times(row));
                    if back {
                        (at - along, at)
                    } else {
                        (at, at + along)
                    }
                }
            };
            value["arrow"] = json!([point(from), point(to)]);
            at = if back { from } else { to };
        }
        gap_arrow = match (gap, sum) {
            (Some(gap), _) => Some([point(gap.ends[0]), point(gap.ends[1])]),
            (None, Some(sum)) => Some([point(start), point(start + way * sum)]),
            (None, None) => None,
        };
    }

    let limit = |text: &Option<String>, what: &str, problem: &mut Option<String>| {
        let text = text.as_deref()?;
        match doc.stack_length(text) {
            Ok(value) => Some(value),
            Err(why) => {
                problem.get_or_insert_with(|| format!("{what}: {why}"));
                None
            }
        }
    };
    let least = limit(&def.least, "the least gap", &mut problem);
    let largest = limit(&def.largest, "the largest gap", &mut problem);
    let mut answer = json!({
        "calculated": false,
        "rows": rows,
        "direction": direction.map(|d| d.map(|c| c + 0.0)),
        "direction_from": direction_from,
        "nominal": sum,
        "gap": gap_json,
        "gap_arrow": gap_arrow,
        "without_tolerance": without,
        "target": {"least": least, "largest": largest},
    });
    let options = options_json(doc);
    if !options.is_null() {
        answer["shown_for"] = options;
    }
    let problem = problem.or_else(|| match (failed, without.len()) {
        (0, 0) => None,
        (0, 1) => Some(
            "a row has no tolerance: give it one, or choose a general tolerance for the stack"
                .to_owned(),
        ),
        (0, n) => Some(format!(
            "{n} rows have no tolerance: give them one, or choose a general tolerance for the stack"
        )),
        (1, _) => Some("a row cannot be calculated".to_owned()),
        (n, _) => Some(format!("{n} rows cannot be calculated")),
    });
    let result = match problem {
        Some(problem) => Err(problem),
        None => calculate(
            &numbers,
            &StackSettings {
                least,
                largest,
                cpk: def.cpk,
                tries: def.tries,
                ..StackSettings::default()
            },
        ),
    };
    match result {
        Ok(result) => write_result(&mut answer, &result, def),
        Err(why) => answer["error"] = json!(why),
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Vec3 = [0.0, 0.0, 1.0];

    #[test]
    fn a_pick_has_a_place_along_a_direction_it_is_square_to() {
        let at = |element: Element| position(&element, UP);
        let plane = |normal| Element::Plane {
            origin: [5.0, 5.0, 12.0],
            normal,
        };
        assert_eq!(at(plane([0.0, 0.0, -1.0])), Some(12.0));
        assert_eq!(at(plane([0.0, 0.1, 1.0])), None);
        let line = |end| Element::Line {
            start: [0.0, 0.0, 3.0],
            end,
        };
        assert_eq!(at(line([4.0, 0.0, 3.0])), Some(3.0));
        assert_eq!(at(line([4.0, 0.0, 4.0])), None);
        let axis = |direction, center| Element::Axis {
            origin: [1.0, 2.0, 7.0],
            direction,
            center,
        };
        // A bore across the direction, a rim square to it, a bore along it.
        assert_eq!(at(axis([1.0, 0.0, 0.0], false)), Some(7.0));
        assert_eq!(at(axis(UP, true)), Some(7.0));
        assert_eq!(at(axis(UP, false)), None);
        assert_eq!(at(Element::Point([9.0, 9.0, -2.0])), Some(-2.0));
    }

    #[test]
    fn a_radius_takes_half_its_diameter_s_fit() {
        // Ø20 H7: +0.021.
        assert_eq!(fit_deviations("H7", 20.0, false), Ok((0.021, 0.0)));
        assert_eq!(fit_deviations("H7", 10.0, true), Ok((0.0105, 0.0)));
    }
}
