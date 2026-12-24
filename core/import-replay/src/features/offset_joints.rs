// SPDX-License-Identifier: MIT
//! Where the results of a derived offset meet (mitcad#5533). MitCad's
//! derived offset (`sketch::groups::spline_offset`) joins two results where
//! the exact offsets of their sources meet: at the offset of the sources'
//! joint where the chain runs on smoothly. The file's offset curves are
//! another program's construction, its splines within a hundredth of a
//! millimetre of the exact offset, and its results meet where those curves
//! cross. Where they run on nearly tangent, that crossing lies well along
//! the curves from MitCad's joint *(the private corpus: 104 joints of
//! offsets of arcs and splines in 26 parts, 0.05 to 0.09 mm along the
//! curves from MitCad's joint where the results meet at less than 1°, each
//! within 3e-4 mm of the exact offset)*. The curves are the file's within
//! the import's geometric tolerance, and only the point where they meet
//! slid along them. Such a joint is measured by how far the file's point
//! lies from the solved curves that meet there (or from the solved point,
//! where that is nearer). Every other point is still measured from its
//! solved point, and a solve within the tolerance still keeps the file's
//! regions.

use std::collections::{BTreeMap, HashMap, HashSet};

use mitcad_model::EntityUid;
use mitcad_model::sketch::geometry::Curve2;
use serde_json::Value;

/// A point where results of a derived offset meet and no other curve of
/// the sketch goes through: its number and those results' numbers.
pub(super) type Joint = (u32, Vec<u32>);

/// The number of a sketch entity id (`p12`, `c7`).
fn number(id: &str) -> Option<u32> {
    id.get(1..)?.parse().ok()
}

/// A curve entity's end points: a line's or an arc's start and end, a
/// spline's first and last control points; none for other curves.
fn ends(e: &Value) -> Option<[&str; 2]> {
    match e["type"].as_str()? {
        "line" | "arc" | "elliptical_arc" => Some([e["start"].as_str()?, e["end"].as_str()?]),
        "spline" => {
            let control = e["control"].as_array()?;
            Some([control.first()?.as_str()?, control.last()?.as_str()?])
        }
        _ => None,
    }
}

/// Every point a curve entity goes through or is built on.
fn points_of(e: &Value) -> Vec<&str> {
    let mut out: Vec<&str> = ["start", "end", "center", "major"]
        .iter()
        .filter_map(|k| e[*k].as_str())
        .collect();
    if let Some(control) = e["control"].as_array() {
        out.extend(control.iter().filter_map(Value::as_str));
    }
    out
}

/// The joints of the derived offsets among `offsets` (their records with
/// `derived` and `results`): the points that are ends of two of an
/// offset's results and of no other curve of `entities`.
pub(super) fn joints(entities: &[Value], offsets: &[Value]) -> Vec<Joint> {
    let curves: HashMap<&str, &Value> = entities
        .iter()
        .filter(|e| e["type"] != "point")
        .filter_map(|e| Some((e["id"].as_str()?, e)))
        .collect();
    let mut users: HashMap<&str, usize> = HashMap::new();
    for e in curves.values() {
        let mut seen = HashSet::new();
        for p in points_of(e) {
            if seen.insert(p) {
                *users.entry(p).or_default() += 1;
            }
        }
    }
    let mut out: Vec<Joint> = Vec::new();
    for o in offsets.iter().filter(|o| o["derived"] == true) {
        let results: Vec<&str> = o["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut at: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        for r in &results {
            let Some(e) = curves.get(r) else {
                continue;
            };
            let Some(pair) = ends(e) else {
                continue;
            };
            for p in pair {
                if let Some(n) = number(r) {
                    let list = at.entry(p).or_default();
                    if !list.contains(&n) {
                        list.push(n);
                    }
                }
            }
        }
        for (p, list) in at {
            if list.len() == 2
                && users.get(p) == Some(&2)
                && let Some(n) = number(p)
                && !out.iter().any(|(q, _)| *q == n)
            {
                out.push((n, list));
            }
        }
    }
    out
}

/// How far a solve is from the file's positions `expected`, mm, as
/// `sketch::position_error` (with `slack`: points of `reference` within
/// it count as on, as `sketch::position_error_slack`), except at the
/// `joints`: there the file's point is measured from the nearest solved
/// curve that meets there, where that is nearer than the solved point.
pub(super) fn error(
    expected: &[(u32, [f64; 2])],
    points: &BTreeMap<EntityUid, [f64; 2]>,
    curves: &BTreeMap<EntityUid, Curve2>,
    joints: &[Joint],
    slack: Option<(&HashSet<u32>, f64)>,
) -> f64 {
    expected
        .iter()
        .filter_map(|(n, at)| {
            let s = points.get(&EntityUid(*n))?;
            let d = (s[0] - at[0]).hypot(s[1] - at[1]);
            if let Some((reference, slack)) = slack
                && reference.contains(n)
                && d <= slack
            {
                return Some(0.0);
            }
            let along = joints
                .iter()
                .find(|(p, _)| p == n)
                .into_iter()
                .flat_map(|(_, list)| list)
                .filter_map(|c| curves.get(&EntityUid(*c)))
                .map(|c| c.closest(*at).1)
                .fold(f64::INFINITY, f64::min);
            Some(d.min(along))
        })
        .fold(0.0, f64::max)
}

/// The note that says why the model refused every sketch with the derived
/// offsets kept (`why`, its first refusal), so that an import's report (a
/// corpus run's log among them) shows the cause without a traced run.
pub(super) fn refusal_note(why: &str) -> String {
    format!("the model refused the sketch with that offset: {why}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An offset's two results, an arc and a line running on from it
    /// tangentially at p3, and a line of the sketch's own from p4.
    fn sketch() -> (Vec<Value>, Vec<Value>) {
        let entities = vec![
            json!({"id": "p1", "type": "point", "at": [0.0, 0.0]}),
            json!({"id": "p2", "type": "point", "at": [10.0, 0.0]}),
            json!({"id": "p3", "type": "point", "at": [0.0, 10.0]}),
            json!({"id": "p4", "type": "point", "at": [-20.0, 10.0]}),
            json!({"id": "p5", "type": "point", "at": [-20.0, 30.0]}),
            json!({"id": "c6", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}),
            json!({"id": "c7", "type": "line", "start": "p3", "end": "p4"}),
            json!({"id": "c8", "type": "line", "start": "p4", "end": "p5"}),
        ];
        let offsets = vec![json!({"curves": ["c9", "c10"], "results": ["c6", "c7"],
                                  "distance": 2.0, "left": true, "derived": true})];
        (entities, offsets)
    }

    #[test]
    fn a_joint_of_two_results_and_no_other_curve() {
        let (entities, offsets) = sketch();
        assert_eq!(joints(&entities, &offsets), vec![(3, vec![6, 7])]);
        // p4 ends a line of the sketch's own too; p2 ends one result only.
        // An offset MitCad does not derive has no such joints.
        let mut kept = offsets.clone();
        kept[0]["derived"] = json!(false);
        assert!(joints(&entities, &kept).is_empty());
    }

    /// The file's joint 0.087 mm along the line from where MitCad's offset
    /// joins its results (the arc's end, at the top of its circle): the
    /// curves are the file's, the point slid along them. A point off the
    /// curves still counts by how far it moved.
    #[test]
    fn a_joint_that_slid_along_its_curves_counts_by_its_distance_from_them() {
        let (entities, offsets) = sketch();
        let joints = joints(&entities, &offsets);
        let file = [(2, [10.0, 0.0]), (3, [-0.087, 10.0]), (4, [-20.0, 10.0])];
        let points: BTreeMap<EntityUid, [f64; 2]> = [
            (EntityUid(2), [10.0, 0.0]),
            (EntityUid(3), [0.0, 10.0]),
            (EntityUid(4), [-20.0, 10.0]),
        ]
        .into_iter()
        .collect();
        let curves: BTreeMap<EntityUid, Curve2> = [
            (
                EntityUid(6),
                Curve2::Arc {
                    center: [0.0, 0.0],
                    radius: 10.0,
                    start: 0.0,
                    end: std::f64::consts::FRAC_PI_2,
                },
            ),
            (
                EntityUid(7),
                Curve2::Line {
                    a: [0.0, 10.0],
                    b: [-20.0, 10.0],
                },
            ),
        ]
        .into_iter()
        .collect();
        let measured = error(&file, &points, &curves, &joints, None);
        assert!(measured < 1e-9, "{measured}");
        assert!(
            (error(&file, &points, &curves, &[], None) - 0.087).abs() < 1e-9,
            "without the joints the point counts as moved"
        );
        // The file's joint off the line by 0.05 mm: it counts so.
        let off = [(3, [-0.087, 10.05])];
        let measured = error(&off, &points, &curves, &joints, None);
        assert!((measured - 0.05).abs() < 1e-9, "{measured}");
        // A point that is no joint counts from its solved point.
        let moved = [(4, [-20.0, 10.03])];
        let measured = error(&moved, &points, &curves, &joints, None);
        assert!((measured - 0.03).abs() < 1e-9, "{measured}");
        // Reference points within the slack count as on.
        let reference: HashSet<u32> = [4].into_iter().collect();
        assert_eq!(
            error(&moved, &points, &curves, &joints, Some((&reference, 0.05))),
            0.0
        );
    }

    #[test]
    fn a_refusal_is_noted_in_the_model_s_words() {
        assert_eq!(
            refusal_note("k3: p9 is computed from an offset"),
            "the model refused the sketch with that offset: k3: p9 is computed from an offset"
        );
    }
}
