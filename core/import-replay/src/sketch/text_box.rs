// SPDX-License-Identifier: MIT
//! A text box's rectangle (mitcad#3819).
//!
//! A text in a box is laid out in a rectangle of four construction lines,
//! which the file ties to its text with a box constraint
//! (`TextBoxConstraint`). That constraint also keeps the lines a
//! rectangle: the file's own constraints on them are only what places the
//! box (a horizontal side, corners on other geometry), so without it the
//! corners the file leaves to the box are free, and a size change swings
//! them out of square (a reported spring generator's boxes, tied to the
//! plates they label by a corner or a side, overhung their plates when
//! the width grew, and the letters cut the plates' edges). Here the box
//! comes in as the rectangle it is: one side perpendicular to the next,
//! the opposite sides parallel. A relation two of its lines already have
//! from the file (both horizontal or vertical, or parallel or
//! perpendicular to each other) is not stated again, and a box whose
//! stored lines are not a rectangle gets none.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

/// How far from parallel or perpendicular (the sine or cosine of the
/// angle between two sides) a stored box's sides may be and still be the
/// rectangle the file keeps.
const SQUARE: f64 = 1e-6;

/// The rectangle constraints of a text box whose four lines are `lines`
/// (sketch names `c<n>`), given the sketch's `entities` by name, the
/// stored positions `at` of its points by number and the `constraints`
/// already read. Empty when the lines are not four lines that close a
/// rectangle.
pub(super) fn rectangle(
    lines: &[String],
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
    constraints: &[Value],
) -> Vec<Value> {
    let Some(sides) = loop_order(lines, entities) else {
        return Vec::new();
    };
    let direction = |line: &(String, String, String)| -> Option<[f64; 2]> {
        let point = |p: &str| at.get(&p.strip_prefix('p')?.parse::<u32>().ok()?).copied();
        let (a, b) = (point(&line.1)?, point(&line.2)?);
        let d = [b[0] - a[0], b[1] - a[1]];
        let n = d[0].hypot(d[1]);
        (n > 0.0).then(|| [d[0] / n, d[1] / n])
    };
    let Some(d) = sides.iter().map(direction).collect::<Option<Vec<_>>>() else {
        return Vec::new();
    };
    let cross = |a: [f64; 2], b: [f64; 2]| (a[0] * b[1] - a[1] * b[0]).abs();
    let dot = |a: [f64; 2], b: [f64; 2]| (a[0] * b[0] + a[1] * b[1]).abs();
    let square =
        dot(d[0], d[1]) <= SQUARE && cross(d[0], d[2]) <= SQUARE && cross(d[1], d[3]) <= SQUARE;
    if !square {
        return Vec::new();
    }
    // Lines whose direction the file's constraints already fix.
    let directed: HashSet<&str> = constraints
        .iter()
        .filter(|k| matches!(k["type"].as_str(), Some("horizontal" | "vertical")))
        .filter_map(|k| k["line"].as_str())
        .collect();
    let related = |a: &str, b: &str| {
        (directed.contains(a) && directed.contains(b))
            || constraints.iter().any(|k| {
                matches!(
                    k["type"].as_str(),
                    Some("parallel" | "perpendicular" | "collinear")
                ) && ((k["a"] == a && k["b"] == b) || (k["a"] == b && k["b"] == a))
            })
    };
    [
        ("perpendicular", &sides[0].0, &sides[1].0),
        ("parallel", &sides[0].0, &sides[2].0),
        ("parallel", &sides[1].0, &sides[3].0),
    ]
    .into_iter()
    .filter(|(_, a, b)| !related(a, b))
    .map(|(t, a, b)| json!({"type": t, "a": a, "b": b}))
    .collect()
}

/// The four lines in their order round the box, each with its two end
/// points: the first as given, then each line that shares an end with the
/// one before. None unless they are four distinct lines that close.
fn loop_order(
    lines: &[String],
    entities: &HashMap<String, &Value>,
) -> Option<Vec<(String, String, String)>> {
    let mut left: Vec<(String, String, String)> = lines
        .iter()
        .map(|name| {
            let e = entities.get(name)?;
            (e["type"] == "line").then_some(())?;
            Some((
                name.clone(),
                e["start"].as_str()?.to_owned(),
                e["end"].as_str()?.to_owned(),
            ))
        })
        .collect::<Option<_>>()?;
    let distinct: HashSet<&String> = left.iter().map(|l| &l.0).collect();
    if left.len() != 4 || distinct.len() != 4 {
        return None;
    }
    let mut order = vec![left.remove(0)];
    let mut end = order[0].2.clone();
    while !left.is_empty() {
        let k = left.iter().position(|l| l.1 == end || l.2 == end)?;
        let next = left.remove(k);
        end = if next.1 == end {
            next.2.clone()
        } else {
            next.1.clone()
        };
        order.push(next);
    }
    (end == order[0].1).then_some(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four construction lines of a box from (0, 0) to (20, 5), lines
    /// c1..c4 between p1..p4, in the order `names`.
    fn box_entities() -> (Vec<Value>, HashMap<u32, [f64; 2]>) {
        let line = |c: &str, a: &str, b: &str| json!({"id": c, "type": "line", "start": a, "end": b, "construction": true});
        let entities = vec![
            line("c1", "p1", "p2"),
            line("c2", "p2", "p3"),
            line("c3", "p3", "p4"),
            line("c4", "p4", "p1"),
        ];
        let at = HashMap::from([
            (1, [0.0, 0.0]),
            (2, [20.0, 0.0]),
            (3, [20.0, 5.0]),
            (4, [0.0, 5.0]),
        ]);
        (entities, at)
    }

    fn by_name(entities: &[Value]) -> HashMap<String, &Value> {
        entities
            .iter()
            .map(|e| (e["id"].as_str().unwrap().to_owned(), e))
            .collect()
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    /// The reported case: one side horizontal, the box otherwise held by
    /// nothing of the file's but its box constraint. It comes in as a
    /// rectangle: the next side perpendicular, the opposite sides parallel.
    #[test]
    fn a_box_with_one_horizontal_side_comes_in_as_a_rectangle() {
        let (entities, at) = box_entities();
        let constraints = vec![json!({"type": "horizontal", "line": "c1"})];
        // The file lists the lines in any order.
        let got = rectangle(
            &names(&["c1", "c3", "c2", "c4"]),
            &by_name(&entities),
            &at,
            &constraints,
        );
        assert_eq!(
            got,
            vec![
                json!({"type": "perpendicular", "a": "c1", "b": "c2"}),
                json!({"type": "parallel", "a": "c1", "b": "c3"}),
                json!({"type": "parallel", "a": "c2", "b": "c4"}),
            ]
        );
    }

    /// What the file's own constraints already fix is not stated again: a
    /// horizontal side and a vertical one are perpendicular, two
    /// horizontal sides parallel.
    #[test]
    fn relations_the_file_already_has_are_left_out() {
        let (entities, at) = box_entities();
        let constraints = vec![
            json!({"type": "horizontal", "line": "c1"}),
            json!({"type": "vertical", "line": "c2"}),
            json!({"type": "horizontal", "line": "c3"}),
            json!({"type": "parallel", "a": "c4", "b": "c2"}),
        ];
        let got = rectangle(
            &names(&["c1", "c2", "c3", "c4"]),
            &by_name(&entities),
            &at,
            &constraints,
        );
        assert!(got.is_empty(), "{got:?}");
    }

    /// A box whose stored lines are not a rectangle, or lines that do not
    /// close round it, get nothing.
    #[test]
    fn a_box_that_is_not_a_rectangle_gets_nothing() {
        let (entities, mut at) = box_entities();
        at.insert(3, [21.0, 5.0]);
        let got = rectangle(
            &names(&["c1", "c2", "c3", "c4"]),
            &by_name(&entities),
            &at,
            &[],
        );
        assert!(got.is_empty(), "{got:?}");
        let (entities, at) = box_entities();
        let got = rectangle(&names(&["c1", "c2", "c3"]), &by_name(&entities), &at, &[]);
        assert!(got.is_empty(), "{got:?}");
        let got = rectangle(
            &names(&["c1", "c2", "c3", "c3"]),
            &by_name(&entities),
            &at,
            &[],
        );
        assert!(got.is_empty(), "{got:?}");
    }
}
