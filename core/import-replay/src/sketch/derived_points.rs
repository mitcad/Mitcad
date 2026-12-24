// SPDX-License-Identifier: MIT
//! What the sketch says at the points a derived offset computes
//! (mitcad#5533). MitCad computes a derived offset's curves and their
//! points from the source chain after every solve; the solve itself leaves
//! them out. So a curve of the sketch that shares one of those points (a
//! line the file runs on from an offset spline's free end) names a point
//! the solve does not have, and the model refused the whole sketch ("point
//! … does not exist"); and a relation or dimension that names one (a
//! Tangent or Smooth of two curves of the sketch at a result's end, a
//! result's end on a curve of the sketch, a distance from it) is refused as
//! a relation on what the offset computes. The model takes a Coincident of
//! a point of the sketch with the computed point, which its solve holds on
//! the exact offset of the source (`offset_hold` in the sketch crate). So
//! each computed point that the sketch's own curves, relations or
//! dimensions name gets one point of the sketch at its place, held there by
//! a Coincident; they name that point instead, and the file's position of
//! the computed point is its position too. A Coincident the model holds as
//! it is (a point of the sketch at a computed point or on a computed curve,
//! a computed point at a point of the sketch) is kept.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Value, json};

/// Whether a value names a sketch point (`p12`).
fn is_point(name: &str) -> bool {
    name.strip_prefix('p')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The point names an entity's, a relation's or a dimension's fields hold
/// (ends, centre, control points, the points a relation or dimension
/// names), not its own id.
fn point_names(e: &Value) -> Vec<&str> {
    let Some(map) = e.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, v) in map {
        if key == "id" {
            continue;
        }
        match v {
            Value::String(s) if is_point(s) => out.push(s.as_str()),
            Value::Array(list) => out.extend(
                list.iter()
                    .filter_map(Value::as_str)
                    .filter(|s| is_point(s)),
            ),
            _ => {}
        }
    }
    out
}

/// Renames the point names an entity's fields hold by `map`.
fn rename(e: &mut Value, map: &BTreeMap<String, String>) {
    let Some(fields) = e.as_object_mut() else {
        return;
    };
    for (key, v) in fields.iter_mut() {
        if key == "id" {
            continue;
        }
        let values: Vec<&mut Value> = match v {
            Value::Array(list) => list.iter_mut().collect(),
            other => vec![other],
        };
        for value in values {
            if let Some(new) = value.as_str().and_then(|s| map.get(s)) {
                *value = json!(new);
            }
        }
    }
}

/// Whether the model holds a relation on what derived offsets compute as
/// it is: a Coincident of a point of the sketch at a computed point or on a
/// computed curve, or of a computed point at a point of the sketch
/// (`check_derived` in the sketch crate's `def`). Any other relation that
/// names a computed point is refused; one that names only computed curves
/// is the model's to judge (a Tangent of a circle, a Perpendicular).
fn held_as_it_is(c: &Value, computed: &BTreeSet<String>) -> bool {
    if c["type"] != "coincident" {
        return false;
    }
    let (Some(point), Some(entity)) = (c["point"].as_str(), c["entity"].as_str()) else {
        return false;
    };
    if !computed.contains(point) {
        return true;
    }
    is_point(entity) && !computed.contains(entity)
}

/// Gives each point computed by a derived offset of `offsets` that a curve
/// of the sketch (not one the offsets compute), a relation of
/// `constraints` the model would refuse or a dimension of `dimensions`
/// names one point of the sketch at its place, numbered by `fresh`; those
/// name it instead. Returns the Coincidents that hold the new points at the
/// computed ones. The new points take the computed points' file positions
/// (`positions`, by number), so that the solve is measured at them too.
pub(super) fn own_points(
    entities: &mut Vec<Value>,
    constraints: &mut [Value],
    dimensions: &mut [Value],
    offsets: &[Value],
    positions: &mut Vec<(u32, [f64; 2])>,
    fresh: &mut dyn FnMut() -> u32,
) -> Vec<Value> {
    // The curves derived offsets compute: their results and corner arcs.
    let made: BTreeSet<&str> = offsets
        .iter()
        .filter(|o| o["derived"] == true)
        .flat_map(|o| {
            let results = o["results"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str);
            let corners = o["corners"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["arc"].as_str());
            results.chain(corners)
        })
        .collect();
    if made.is_empty() {
        return Vec::new();
    }
    let is_made = |e: &Value| e["id"].as_str().is_some_and(|id| made.contains(id));
    let at: HashMap<String, [f64; 2]> = entities
        .iter()
        .filter(|e| e["type"] == "point")
        .filter_map(|e| {
            let id = e["id"].as_str()?;
            let p: [f64; 2] = serde_json::from_value(e["at"].clone()).ok()?;
            Some((id.to_owned(), p))
        })
        .collect();
    let computed: BTreeSet<String> = entities
        .iter()
        .filter(|e| is_made(e))
        .flat_map(point_names)
        .filter(|p| at.contains_key(*p))
        .map(str::to_owned)
        .collect();
    // What names a computed point, and which: the sketch's own curves, the
    // relations the model would refuse, the dimensions.
    let curves = entities
        .iter_mut()
        .filter(|e| e["type"] != "point" && !is_made(e));
    let relations = constraints
        .iter_mut()
        .filter(|c| !held_as_it_is(c, &computed));
    let naming: Vec<&mut Value> = curves
        .chain(relations)
        .chain(dimensions.iter_mut())
        .filter(|e| point_names(e).iter().any(|p| computed.contains(*p)))
        .collect();
    let mut map = BTreeMap::new();
    for e in &naming {
        for p in point_names(e) {
            if computed.contains(p) && !map.contains_key(p) {
                map.insert(p.to_owned(), String::new());
            }
        }
    }
    let file_at: HashMap<u32, [f64; 2]> = positions.iter().copied().collect();
    let number = |name: &str| name.get(1..).and_then(|n| n.parse::<u32>().ok());
    let mut points = Vec::new();
    let mut held = Vec::new();
    for (old, new) in map.iter_mut() {
        let n = fresh();
        *new = format!("p{n}");
        points.push(json!({"id": new, "type": "point", "at": at[old]}));
        if let Some(p) = number(old).and_then(|k| file_at.get(&k)) {
            positions.push((n, *p));
        }
        held.push(json!({"type": "coincident", "point": new, "entity": old}));
    }
    for e in naming {
        rename(e, &map);
    }
    entities.extend(points);
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A derived offset of the line c4 (p4 to p5) with its result c1 (p1 to
    /// p2), a line c3 of the sketch run on from the result's end p2 to p3,
    /// an arc c7 of the sketch from p2 too, and the source's own spline c6
    /// from p5.
    fn sketch() -> (Vec<Value>, Vec<Value>) {
        let point =
            |n: u32, at: [f64; 2]| json!({"id": format!("p{n}"), "type": "point", "at": at});
        let entities = vec![
            point(1, [0.0, 2.0]),
            point(2, [10.0, 2.0]),
            point(3, [12.0, 3.0]),
            point(4, [0.0, 0.0]),
            point(5, [10.0, 0.0]),
            point(8, [11.0, 6.0]),
            point(9, [8.0, 6.0]),
            json!({"id": "c1", "type": "line", "start": "p1", "end": "p2"}),
            json!({"id": "c3", "type": "line", "start": "p2", "end": "p3"}),
            json!({"id": "c4", "type": "line", "start": "p4", "end": "p5"}),
            json!({"id": "c6", "type": "spline", "control": ["p5", "p3"]}),
            json!({"id": "c7", "type": "arc", "center": "p8", "start": "p2", "end": "p9"}),
        ];
        let offsets = vec![json!({"curves": ["c4"], "results": ["c1"], "derived": true})];
        (entities, offsets)
    }

    /// Numbers from 10 on.
    fn numbers() -> impl FnMut() -> u32 {
        let mut next = 10;
        move || {
            next += 1;
            next - 1
        }
    }

    #[test]
    fn curves_on_a_computed_point_share_one_of_their_own_held_there() {
        let (mut entities, offsets) = sketch();
        let mut positions = vec![(2, [10.0, 2.0]), (3, [12.0, 3.0])];
        let held = own_points(
            &mut entities,
            &mut [],
            &mut [],
            &offsets,
            &mut positions,
            &mut numbers(),
        );
        assert_eq!(
            held,
            [json!({"type": "coincident", "point": "p10", "entity": "p2"})]
        );
        let line = entities.iter().find(|e| e["id"] == "c3").unwrap();
        assert_eq!(
            (&line["start"], &line["end"]),
            (&json!("p10"), &json!("p3"))
        );
        let arc = entities.iter().find(|e| e["id"] == "c7").unwrap();
        assert_eq!(arc["start"], "p10");
        // The result and the source's curves stay as they are.
        let result = entities.iter().find(|e| e["id"] == "c1").unwrap();
        assert_eq!(result["end"], "p2");
        let spline = entities.iter().find(|e| e["id"] == "c6").unwrap();
        assert_eq!(spline["control"], json!(["p5", "p3"]));
        assert!(
            entities
                .iter()
                .any(|e| e["id"] == "p10" && e["at"] == json!([10.0, 2.0]))
        );
        assert_eq!(positions.last(), Some(&(10, [10.0, 2.0])));
    }

    /// A Tangent of two curves of the sketch where they meet at a result's
    /// end (the model names the computed point it is at), and a result's
    /// end on a curve of the sketch, name the point the curves share.
    #[test]
    fn relations_at_a_computed_point_name_the_sketch_s_own() {
        let (mut entities, offsets) = sketch();
        let mut constraints = vec![
            json!({"type": "tangent", "a": "c3", "b": "c7", "at": "p2"}),
            json!({"type": "coincident", "point": "p1", "entity": "c6"}),
        ];
        let held = own_points(
            &mut entities,
            &mut constraints,
            &mut [],
            &offsets,
            &mut Vec::new(),
            &mut numbers(),
        );
        assert_eq!(
            held,
            [
                json!({"type": "coincident", "point": "p10", "entity": "p1"}),
                json!({"type": "coincident", "point": "p11", "entity": "p2"}),
            ]
        );
        assert_eq!(constraints[0]["at"], "p11");
        assert_eq!(
            constraints[1],
            json!({"type": "coincident", "point": "p10", "entity": "c6"})
        );
        let line = entities.iter().find(|e| e["id"] == "c3").unwrap();
        assert_eq!(line["start"], "p11");
    }

    /// Relations between points and dimensions from a computed point name a
    /// point of the sketch held there.
    #[test]
    fn points_relations_and_dimensions_name_the_sketch_s_own() {
        let (mut entities, offsets) = sketch();
        let mut constraints = vec![json!({"type": "horizontal_points", "a": "p1", "b": "p9"})];
        let mut dimensions = vec![
            json!({"type": "distance", "a": "p1", "b": "p4", "value": 2.0}),
            json!({"type": "point_line_distance", "point": "p2", "line": "c4", "value": 2.0}),
        ];
        let held = own_points(
            &mut entities,
            &mut constraints,
            &mut dimensions,
            &offsets,
            &mut Vec::new(),
            &mut numbers(),
        );
        // p1 for the relation and a dimension, p2 for the arc, the line and
        // the other dimension.
        assert_eq!(held.len(), 2);
        assert_eq!(constraints[0]["a"], "p10");
        assert_eq!(dimensions[0]["a"], "p10");
        assert_eq!(dimensions[1]["point"], "p11");
        assert_eq!(dimensions[0]["b"], "p4");
    }

    /// The Coincidents the model holds as they are stay: a point of the
    /// sketch at a computed point or on a computed curve, a computed point
    /// at a point of the sketch.
    #[test]
    fn coincidents_the_model_holds_stay() {
        let (mut entities, offsets) = sketch();
        entities.retain(|e| e["id"] != "c3" && e["id"] != "c7");
        let mut constraints = vec![
            json!({"type": "coincident", "point": "p3", "entity": "p2"}),
            json!({"type": "coincident", "point": "p3", "entity": "c1"}),
            json!({"type": "coincident", "point": "p2", "entity": "p9"}),
        ];
        let before = constraints.clone();
        let held = own_points(
            &mut entities,
            &mut constraints,
            &mut [],
            &offsets,
            &mut Vec::new(),
            &mut numbers(),
        );
        assert!(held.is_empty());
        assert_eq!(constraints, before);
    }

    #[test]
    fn without_a_derived_offset_nothing_changes() {
        let (mut entities, mut offsets) = sketch();
        offsets[0]["derived"] = json!(false);
        let before = entities.clone();
        let mut constraints = vec![json!({"type": "tangent", "a": "c3", "b": "c7", "at": "p2"})];
        let mut positions = Vec::new();
        let held = own_points(
            &mut entities,
            &mut constraints,
            &mut [],
            &offsets,
            &mut positions,
            &mut || 7,
        );
        assert!(held.is_empty());
        assert_eq!(entities, before);
        assert_eq!(constraints[0]["at"], "p2");
        assert!(positions.is_empty());
    }
}
