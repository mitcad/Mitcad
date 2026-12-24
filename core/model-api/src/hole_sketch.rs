// SPDX-License-Identifier: MIT
//! Holes at points clicked on one face, kept with their placement sketch
//! (mitcad#4777, GitHub mitcad/Mitcad#1639): `add_feature` of a hole with
//! `placement_sketch`, the places of its holes as a hole's `at` placement
//! takes one (`{"face": …, "edge1": …, "offset1": …, "edge2": …,
//! "offset2": …}`), all on one planar face of a body. In one undo step, all
//! or nothing: a sketch on that face with a point at each place, each
//! point's distances from its place's two lines as driving
//! `point_line_distance` dimensions to those lines projected into the
//! sketch, linked; then the hole on every point of that sketch
//! (`sketch_points` with `all`), so that Edit Sketch moves the holes, a
//! point added there adds one and a point deleted takes its hole away. The
//! definition's own placement (the holes at the clicked points, which the
//! preview shows) is replaced by the sketch's.

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, HolePlacement, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Added, Document};

use super::{ApiError, DocumentApi, DocumentLocal};

/// The document's methods of the placement sketch (mitcad#777: the api
/// lives in a crate above the model).
pub(crate) trait HoleSketchOps<K: Kernel> {
    /// Adds the placement sketch of `places` and then `def`, a hole, on
    /// every point of it, in `component` (the active one when None), as
    /// one undo step named as the hole's add is; returns the hole as added
    /// and the sketch's uid. A refusal leaves the design as it was.
    fn add_hole_with_sketch(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
        component: Option<ComponentUid>,
        places: &[Value],
    ) -> Result<(Added, FeatureUid), ApiError>;
}

impl<K: Kernel> HoleSketchOps<K> for Document<K> {
    fn add_hole_with_sketch(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
        component: Option<ComponentUid>,
        places: &[Value],
    ) -> Result<(Added, FeatureUid), ApiError> {
        if !matches!(def, FeatureDef::Hole(_)) {
            return Err(ApiError(
                "a placement sketch is a hole's: placement_sketch goes with a hole only".to_owned(),
            ));
        }
        let face = one_face(places)?;
        // Where each hole is now, before anything is added.
        let mut points = Vec::with_capacity(places.len());
        for (index, place) in places.iter().enumerate() {
            points.push(
                place_point(self, place)
                    .map_err(|e| ApiError(format!("placement_sketch[{index}]: {e}")))?,
            );
        }
        let depth = self.undo_depth();
        let (added, sketch) = self.all_or_nothing(|doc| -> Result<_, ApiError> {
            let sketch = placement_sketch(doc, &face, component, places, &points)?;
            let mut hole = def.clone();
            if let FeatureDef::Hole(hole) = &mut hole {
                hole.placement = HolePlacement::SketchPoints {
                    sketch,
                    points: Vec::new(),
                    all: true,
                    start: None,
                };
            }
            let added = doc.add_feature_to(&hole, name, component)?;
            Ok((added, sketch))
        })?;
        let label = self
            .undo_label()
            .map_or_else(|| format!("Add {}", added.name), str::to_owned);
        self.merge_undo(depth, &label);
        Ok((added, sketch))
    }
}

/// The face every place lies on: a planar face of a body
/// (`{"body": …, "face": …}`), the same for all of them.
fn one_face(places: &[Value]) -> Result<Value, ApiError> {
    let Some(first) = places.first() else {
        return Err(ApiError(
            "placement_sketch lists the places of the holes: one at least".to_owned(),
        ));
    };
    let face = first.get("face").cloned().unwrap_or(Value::Null);
    let on_body = face.get("body").is_some_and(Value::is_string)
        && face.get("face").is_some_and(Value::is_string);
    if !on_body {
        return Err(ApiError(
            "the holes of a placement sketch are placed on a face of a body".to_owned(),
        ));
    }
    if places.iter().any(|place| place.get("face") != Some(&face)) {
        return Err(ApiError(
            "the holes of a placement sketch are placed on one face".to_owned(),
        ));
    }
    Ok(face)
}

/// Where a place puts its hole, in its component's coordinates (the
/// `place_frame` query's origin).
fn place_point<K: Kernel>(doc: &Document<K>, place: &Value) -> Result<[f64; 3], ApiError> {
    let answer = doc.query(&json!({"query": "place_frame", "at": place}).to_string())?;
    let answer: Value =
        serde_json::from_str(&answer).map_err(|e| ApiError(format!("place_frame: {e}")))?;
    let origin = answer.get("origin").and_then(Value::as_array);
    let coordinate = |i: usize| origin.and_then(|o| o.get(i)).and_then(Value::as_f64);
    match (coordinate(0), coordinate(1), coordinate(2)) {
        (Some(x), Some(y), Some(z)) => Ok([x, y, z]),
        _ => Err(ApiError(
            "the hole's place does not resolve to a point".to_owned(),
        )),
    }
}

/// Runs a command of the sketch and gives its answer.
fn run<K: Kernel>(doc: &mut Document<K>, command: Value) -> Result<Value, ApiError> {
    doc.run_checked_command(command)
}

/// The first curve (`c<n>`) an answer's `entities` (or, a projection that
/// used what the sketch had, `reused`) names.
fn made_curve(answer: &Value) -> Option<String> {
    ["entities", "reused"].iter().find_map(|key| {
        answer
            .get(*key)
            .and_then(Value::as_array)?
            .iter()
            .filter_map(Value::as_str)
            .find(|name| name.starts_with('c'))
            .map(str::to_owned)
    })
}

/// The first point (`p<n>`) an answer's `entities` names.
fn made_point(answer: &Value) -> Option<String> {
    answer
        .get("entities")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(Value::as_str)
        .find(|name| name.starts_with('p'))
        .map(str::to_owned)
}

/// A line a place is measured from as `sketch.project` takes it: a body's
/// edge by its name and body, a sketch line as it is, an origin or
/// construction axis as a datum.
fn projection(sketch: FeatureUid, line: &Value) -> Result<Value, ApiError> {
    let mut command = json!({"cmd": "sketch.project", "sketch": sketch, "linked": true});
    match line {
        Value::String(datum) => command["source"] = json!({"datum": datum}),
        Value::Object(map) if map.contains_key("edge") => {
            command["source"] = map["edge"].clone();
            if let Some(body) = map.get("body") {
                command["body"] = body.clone();
            }
        }
        Value::Object(map) if map.contains_key("sketch") && map.contains_key("curve") => {
            command["source"] = line.clone();
        }
        _ => {
            return Err(ApiError(
                "a hole is measured from an edge, a sketch line or an axis".to_owned(),
            ));
        }
    }
    Ok(command)
}

/// A distance as its dimension takes it: the size of a number (a place's
/// offsets are signed by the side), an expression as it is.
fn distance_value(offset: &Value) -> Value {
    match offset.as_f64() {
        Some(number) => json!(number.abs()),
        None => offset.clone(),
    }
}

/// The placement sketch: on `face`, a point at each of `points` with its
/// place's two distances.
fn placement_sketch<K: Kernel>(
    doc: &mut Document<K>,
    face: &Value,
    component: Option<ComponentUid>,
    places: &[Value],
    points: &[[f64; 3]],
) -> Result<FeatureUid, ApiError> {
    let mut add = json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": face}});
    if let Some(component) = component {
        add["component"] = json!(component.to_string());
    }
    let answer = run(doc, add)?;
    let sketch: FeatureUid = answer
        .get("uid")
        .and_then(Value::as_str)
        .and_then(|uid| uid.parse().ok())
        .ok_or_else(|| ApiError("the placement sketch was not added".to_owned()))?;
    let frame = doc
        .sketch_output(sketch)
        .map(|output| output.frame)
        .ok_or_else(|| ApiError("the placement sketch does not evaluate on the face".to_owned()))?;
    // Each line once, however many holes are measured from it.
    let mut lines: Vec<(Value, String)> = Vec::new();
    for (place, point) in places.iter().zip(points) {
        let d: [f64; 3] = std::array::from_fn(|i| point[i] - frame.origin[i]);
        let at = [
            mitcad_vec3::dot(d, frame.x_axis),
            mitcad_vec3::dot(d, frame.y_axis),
        ];
        let answer = run(
            doc,
            json!({"cmd": "sketch.add_point", "sketch": sketch, "at": at}),
        )?;
        let point = made_point(&answer)
            .ok_or_else(|| ApiError("a hole's point was not added to its sketch".to_owned()))?;
        for (edge, offset) in [("edge1", "offset1"), ("edge2", "offset2")] {
            let (Some(line), Some(distance)) = (place.get(edge), place.get(offset)) else {
                continue;
            };
            let curve = match lines.iter().find(|(known, _)| known == line) {
                Some((_, curve)) => curve.clone(),
                None => {
                    let answer = run(doc, projection(sketch, line)?)?;
                    let curve = made_curve(&answer).ok_or_else(|| {
                        ApiError("a line a hole is measured from did not project".to_owned())
                    })?;
                    lines.push((line.clone(), curve.clone()));
                    curve
                }
            };
            run(
                doc,
                json!({"cmd": "sketch.add_dimension", "sketch": sketch,
                       "dimension": {"type": "point_line_distance", "point": point, "line": curve},
                       "value": distance_value(distance)}),
            )?;
        }
    }
    Ok(sketch)
}
