// SPDX-License-Identifier: MIT
//! A study's result along a path (mitcad#8145, `simulation_path_curve`): the
//! path is edges of bodies or curves of a sketch that meet end to end, and
//! the answer has the values over the distance along it. The path and the
//! answer are the same for every kind of study; [`curve_json`] asks the
//! study's kind for the values at the path's places: an external flow's of
//! `simulation_airflow_curves.rs`, the others' of `simulation_field`, which
//! reads them as it reads the probes.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::curvature_comb::item_curves;
use super::simulation::{self, FieldAveraging, FieldQuery};
use super::simulation_airflow::FlowMoment;
use super::simulation_airflow_curves;
use mitcad_fea::store::StoredResults;
use mitcad_model::Document;
use mitcad_model::curvature_comb::Bendable;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::StudyKind;
use mitcad_model::simulation::study_bodies::StudyBodies;
use mitcad_vec3::{self as v3, Vec3};

/// The most places a path is read at, its curves' ends beside them.
const MOST: f64 = 600.0;
/// The chords a curve is measured on.
const CHORDS: usize = 2000;
/// Ends this near to each other (mm) meet.
const MEET: f64 = 1e-4;

/// The `simulation_path_curve` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PathCurveQuery {
    pub(super) study: String,
    /// Edges (`{"body", "edge"}`) or sketch curves (`{"sketch", "curve"}`),
    /// each with the `occurrence` that places it, as `curvature_comb` takes
    /// them, in any order; the path starts with the first of them when that is
    /// at an end of it.
    pub(super) path: Vec<Value>,
    /// What is read, as `simulation_field` names it; the study's first when
    /// left out.
    #[serde(default)]
    pub(super) quantity: Option<String>,
    /// An external flow's: `mean` (the default) or `last`.
    #[serde(default)]
    pub(super) moment: Option<FlowMoment>,
    /// The load case (a mode, a load step), the `time`, the temperature to
    /// `reach`, the `scale` the view draws the shape at and the steps kept
    /// `so_far`, each as `simulation_field` takes it.
    #[serde(default)]
    pub(super) load_case: Option<String>,
    #[serde(default)]
    time: Option<f64>,
    #[serde(default)]
    reach: Option<f64>,
    #[serde(default)]
    scale: Option<f64>,
    #[serde(default)]
    so_far: bool,
    /// `averaged` or `unaveraged`, as `simulation_field` takes it
    /// (mitcad#8205).
    #[serde(default)]
    averaging: FieldAveraging,
}

/// The places a path is read at, in the design.
pub(super) struct PathPlaces {
    /// Each with whether it is on an edge of a body.
    pub(super) places: Vec<(Vec3, bool)>,
    /// The number of the path's item each is of.
    items: Vec<usize>,
    /// From the path's start (mm).
    distance: Vec<f64>,
    closed: bool,
}

/// What a study reads at a path's places, and where the view shows them.
pub(super) struct PathReading {
    pub(super) current: bool,
    pub(super) quantity: String,
    pub(super) unit: String,
    /// The load case that is read, of a study that has them.
    pub(super) load_case: Option<String>,
    /// The time that is read and the study's last one (s), of a study over
    /// time.
    pub(super) time: Option<f64>,
    pub(super) end: Option<f64>,
    /// One for each place; none where the results have no value.
    pub(super) values: Vec<Option<f64>>,
    /// Where the view shows the places, flat x, y, z, when it is not where
    /// they are: on the shape as it is drawn.
    pub(super) drawn: Option<Vec<f64>>,
    /// What makes the values less sure, in words.
    pub(super) warning: Option<String>,
}

/// The `simulation_path_curve` query: `distance` (mm from the path's start),
/// `points` (three numbers each, mm) and `values` in `unit`, null where the
/// results have none; `length`, whether the path is `closed`, and `min` and
/// `max` over the values; `drawn`, the points on the deformed shape; and of a
/// study over time the `time` read and the study's `end` (s).
pub(super) fn curve_json<K: Kernel>(
    doc: &Document<K>,
    query: &PathCurveQuery,
) -> Result<Value, ApiError> {
    let kind = doc.simulation_study(&query.study)?.kind;
    if query.averaging == FieldAveraging::Unaveraged && !simulation::keeps_elements(kind) {
        return Err(simulation::not_by_element(&query.study));
    }
    let read = match kind {
        StudyKind::Airflow => simulation_airflow_curves::along_path(doc, query)?,
        StudyKind::Static
        | StudyKind::Modal
        | StudyKind::Buckling
        | StudyKind::Thermal
        | StudyKind::ThermalStress
        | StudyKind::Nonlinear
        | StudyKind::Topology
        | StudyKind::PrintStrength
        | StudyKind::Drop => in_bodies(doc, query)?,
        _ => {
            return Err(ApiError(format!(
                "{} has no results along a path",
                query.study
            )));
        }
    };
    let Some((path, reading)) = read else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let known = || reading.values.iter().copied().flatten();
    let points: Vec<Vec3> = path.places.iter().map(|(p, _)| *p).collect();
    Ok(json!({
        "study": query.study,
        "solved": true,
        "current": reading.current,
        "load_case": reading.load_case,
        "time": reading.time,
        "end": reading.end,
        "quantity": reading.quantity,
        "unit": reading.unit,
        "length": path.distance.last(),
        "closed": path.closed,
        "distance": path.distance,
        "points": points.as_flattened(),
        "drawn": reading.drawn,
        "values": reading.values,
        "min": known().reduce(f64::min),
        "max": known().reduce(f64::max),
        "warning": reading.warning,
    }))
}

/// What a study with results on its bodies' mesh reads along a path; none
/// without results.
fn in_bodies<K: Kernel>(
    doc: &Document<K>,
    query: &PathCurveQuery,
) -> Result<Option<(PathPlaces, PathReading)>, ApiError> {
    if query.moment.is_some() {
        return Err(ApiError(
            "only an external flow study has a moment to show".to_owned(),
        ));
    }
    let (Some(results), _) = simulation::shown_results(doc, &query.study, query.so_far) else {
        return Ok(None);
    };
    let path = PathPlaces::of(doc, &query.path, 0.0)?;
    let bodies: Vec<Option<usize>> = query
        .path
        .iter()
        .map(|item| body_of(doc, &results, item))
        .collect();
    let mut field: FieldQuery = serde_json::from_value(json!({
        "study": query.study,
        "load_case": query.load_case,
        "quantity": query.quantity,
        "scale": query.scale,
        "time": query.time,
        "reach": query.reach,
        "so_far": query.so_far,
    }))
    .map_err(|e| ApiError(e.to_string()))?;
    field.averaging = query.averaging;
    field.along = Some(
        path.places
            .iter()
            .zip(&path.items)
            .map(|((point, _), item)| (*point, bodies[*item]))
            .collect(),
    );
    let mut read = simulation::field_one(doc, &field)?;
    let text = |value: &Value| value.as_str().map(str::to_owned);
    // A member's diagram is no value of a place.
    let values = match read["along"]["values"].as_array() {
        Some(values) => values.iter().map(Value::as_f64).collect(),
        None => vec![None; path.places.len()],
    };
    let drawn = serde_json::from_value(read["along"]["drawn"].take()).unwrap_or_default();
    let reading = PathReading {
        current: read["current"] == json!(true),
        quantity: text(&read["quantity"]).unwrap_or_default(),
        unit: text(&read["unit"]).unwrap_or_default(),
        load_case: text(&read["load_case"]),
        time: read["time"].as_f64(),
        end: read["end"].as_f64(),
        values,
        drawn,
        warning: None,
    };
    Ok(Some((path, reading)))
}

/// A number no body of a mesh has.
const NOT_MESHED: usize = usize::MAX;

/// The mesh's body that a picked edge is of, so that an edge between two
/// bodies reads its own; none for a sketch's curve and an edge of a body that
/// is not in the study, which read whichever body they lie in. A beam's and a
/// shell's edge has no mesh to read.
fn body_of<K: Kernel>(doc: &Document<K>, results: &StoredResults, item: &Value) -> Option<usize> {
    let text = |key: &str| item.get(key).and_then(Value::as_str);
    let body: BodyUid = simulation::body_ref(doc, text("body")?).ok()?;
    let path = doc
        .assembly()
        .find_path(text("occurrence").unwrap_or_default())?;
    let origin = StudyBodies::of(results)?;
    // In the placement picked, else in the only one the study has.
    let exact =
        |own: &mitcad_model::simulation::StudyBody| own.body == body && own.occurrence.0 == path;
    let same: Vec<usize> = (0..origin.solids.len())
        .filter(|i| origin.solids[*i].body == body)
        .collect();
    origin
        .solids
        .iter()
        .position(exact)
        .or_else(|| (same.len() == 1).then(|| same[0]))
        .or_else(|| {
            let mut others = origin.members.iter().chain(&origin.shells);
            others.any(|own| own.body == body).then_some(NOT_MESHED)
        })
}

/// A curve of the path as chords.
struct Piece {
    points: Vec<Vec3>,
    /// The number of the path's item it is of.
    item: usize,
    edge: bool,
    closed: bool,
}

impl Piece {
    fn of(curve: &Bendable, item: usize, edge: bool) -> Result<Self, ApiError> {
        let (t0, t1) = curve.domain;
        let points: Vec<Vec3> = (0..=CHORDS)
            .map(|k| curve.eval(t0 + (t1 - t0) * k as f64 / CHORDS as f64)[0])
            .collect();
        if !points.iter().flatten().all(|v| v.is_finite()) {
            return Err(ApiError("a curve has no solved geometry".to_owned()));
        }
        let closed = curve.closed || v3::distance(points[0], points[CHORDS]) <= MEET;
        Ok(Self {
            points,
            item,
            edge,
            closed,
        })
    }

    fn length(&self) -> f64 {
        self.points
            .windows(2)
            .map(|p| v3::distance(p[0], p[1]))
            .sum()
    }

    fn ends(&self) -> [Vec3; 2] {
        [self.points[0], self.points[self.points.len() - 1]]
    }
}

impl PathPlaces {
    /// The places of the path of `items`, `step` (mm) apart or farther on a
    /// long one (0: as many as a path has at most), and at every end of its
    /// curves.
    pub(super) fn of<K: Kernel>(
        doc: &Document<K>,
        items: &[Value],
        step: f64,
    ) -> Result<Self, ApiError> {
        let mut pieces = Vec::new();
        for (number, item) in items.iter().enumerate() {
            let found = item_curves(doc, item, false)?;
            for curve in &found.curves {
                pieces.push(Piece::of(curve, number, found.kind == "edge")?);
            }
        }
        let (pieces, closed) = joined(pieces).map_err(ApiError)?;
        let whole: f64 = pieces.iter().map(Piece::length).sum();
        if whole <= MEET {
            return Err(ApiError("the path has no length".to_owned()));
        }
        let step = step.max(whole / MOST);
        let mut out = Self {
            places: Vec::new(),
            items: Vec::new(),
            distance: Vec::new(),
            closed,
        };
        let mut before = 0.0;
        for piece in &pieces {
            let length = piece.length();
            // A whole number of steps but for rounding is that number.
            let count = (length / step - 1e-6).ceil().max(1.0) as usize;
            // Where the last curve ended, this one starts.
            let first = usize::from(!out.places.is_empty());
            let (mut chord, mut passed) = (0, 0.0);
            for k in first..=count {
                let target = length * k as f64 / count as f64;
                let point = loop {
                    let (a, b) = (piece.points[chord], piece.points[chord + 1]);
                    let long = v3::distance(a, b);
                    if passed + long >= target || chord + 2 == piece.points.len() {
                        let share = if long > 0.0 {
                            ((target - passed) / long).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        break v3::add_scaled(a, v3::sub(b, a), share);
                    }
                    passed += long;
                    chord += 1;
                };
                out.places.push((point, piece.edge));
                out.items.push(piece.item);
                out.distance.push(before + target);
            }
            before += length;
        }
        Ok(out)
    }
}

/// The curves in order along the path, each running along it, and whether
/// the path is closed. It starts with the first curve when that is at an end of
/// it or the path is closed, else at the free end before the first curve.
fn joined(mut pieces: Vec<Piece>) -> Result<(Vec<Piece>, bool), String> {
    if pieces.is_empty() {
        return Err("the path has no curves".to_owned());
    }
    if pieces.len() == 1 {
        let closed = pieces[0].closed;
        return Ok((pieces, closed));
    }
    if pieces.iter().any(|p| p.closed) {
        return Err(
            "one of the path's curves is closed: a closed curve can only be a path by itself"
                .to_owned(),
        );
    }
    let mut nodes: Vec<(Vec3, usize)> = Vec::new();
    let links: Vec<[usize; 2]> = pieces
        .iter()
        .map(|piece| {
            piece.ends().map(|end| {
                let node = nodes
                    .iter()
                    .position(|(p, _)| v3::distance(*p, end) <= MEET)
                    .unwrap_or_else(|| {
                        nodes.push((end, 0));
                        nodes.len() - 1
                    });
                nodes[node].1 += 1;
                node
            })
        })
        .collect();
    if let Some((_, count)) = nodes.iter().find(|(_, count)| *count > 2) {
        return Err(format!(
            "the path branches at a point: {count} curves meet there"
        ));
    }
    let mut used = vec![false; pieces.len()];
    // Back from the first curve's start to a free end.
    let mut node = links[0][0];
    used[0] = true;
    while let Some(i) = (0..links.len()).find(|i| !used[*i] && links[*i].contains(&node)) {
        used[i] = true;
        node = links[i][usize::from(links[i][0] == node)];
    }
    let closed = used.iter().all(|u| *u) && node == links[0][1];
    let [start, end] = links[0];
    let mut node = if closed {
        start
    } else if nodes[start].1 > 1 && nodes[end].1 == 1 {
        // The first curve is an end of the path, by its own end.
        end
    } else {
        node
    };
    let mut order = Vec::new();
    let mut used = vec![false; pieces.len()];
    while let Some(i) = (0..links.len()).find(|i| !used[*i] && links[*i].contains(&node)) {
        used[i] = true;
        let forward = links[i][0] == node;
        node = links[i][usize::from(forward)];
        order.push((i, forward));
    }
    if order.len() < pieces.len() {
        return Err(
            "the path's curves are not connected: a curve does not join the others".to_owned(),
        );
    }
    let path = order
        .into_iter()
        .map(|(i, forward)| {
            let mut points = std::mem::take(&mut pieces[i].points);
            if !forward {
                points.reverse();
            }
            Piece {
                points,
                item: pieces[i].item,
                edge: pieces[i].edge,
                closed: false,
            }
        })
        .collect();
    Ok((path, closed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: Vec3, b: Vec3) -> Piece {
        Piece {
            points: vec![a, b],
            item: 0,
            edge: false,
            closed: false,
        }
    }

    /// Curves in any order and direction make one path, from the end that the
    /// first pick is at.
    #[test]
    fn curves_join_end_to_end() {
        let at = |x: f64| [x, 0.0, 0.0];
        let ends = |pieces: Vec<Piece>| {
            joined(pieces).map(|(path, closed)| {
                let ends: Vec<[f64; 2]> = path.iter().map(|p| p.ends().map(|e| e[0])).collect();
                (ends, closed)
            })
        };
        let path = ends(vec![
            line(at(1.0), at(0.0)),
            line(at(3.0), at(2.0)),
            line(at(1.0), at(2.0)),
        ]);
        assert_eq!(path, Ok((vec![[0.0, 1.0], [1.0, 2.0], [2.0, 3.0]], false)));
        let path = ends(vec![line(at(1.0), at(2.0)), line(at(1.0), at(0.0))]);
        assert_eq!(path, Ok((vec![[2.0, 1.0], [1.0, 0.0]], false)));
        // The first pick in the middle.
        let path = ends(vec![
            line(at(1.0), at(2.0)),
            line(at(2.0), at(3.0)),
            line(at(0.0), at(1.0)),
        ]);
        assert_eq!(path, Ok((vec![[0.0, 1.0], [1.0, 2.0], [2.0, 3.0]], false)));
        let corner = [0.0, 1.0, 0.0];
        let (path, closed) = joined(vec![
            line(at(0.0), at(1.0)),
            line(corner, at(1.0)),
            line(corner, at(0.0)),
        ])
        .expect("a triangle");
        assert!(closed && path[0].ends() == [at(0.0), at(1.0)]);
        assert!(path[1].ends() == [at(1.0), corner]);
        let apart = joined(vec![line(at(0.0), at(1.0)), line(at(2.0), at(3.0))]);
        assert!(apart.is_err_and(|e| e.contains("not connected")));
        let branch = joined(vec![
            line(at(0.0), at(1.0)),
            line(at(1.0), at(2.0)),
            line(at(1.0), corner),
        ]);
        assert!(branch.is_err_and(|e| e.contains("branches")));
    }
}
