// SPDX-License-Identifier: MIT
//! Sketch Fillet on a profile whose lower arc is a mirrored copy of the
//! upper one (mitcad#5730): after the upper pair of corners is rounded,
//! the lower arc still ends at its corners and its two corners round too,
//! by curves or by corner points, one after another in either order or all
//! four at once: one closed profile with four tangent fillets. The
//! symmetry keeps holding the arcs' old extents (construction arcs), so a
//! height change still moves both arcs together; each fillet is one undo
//! step.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// Half the profile's height (its sides are 63.5 mm long).
const H: f64 = 31.75;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn made(result: &Value) -> Vec<String> {
    result["made"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn near(a: &Value, b: [f64; 2]) -> bool {
    close(a[0].as_f64().unwrap(), b[0]) && close(a[1].as_f64().unwrap(), b[1])
}

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

fn entity<'s>(s: &'s Value, id: &str) -> &'s Value {
    entities(s)
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// The id of the point at a position.
fn point_id(s: &Value, at: [f64; 2]) -> String {
    entities(s)
        .iter()
        .find(|e| e["type"] == "point" && near(&e["at"], at))
        .unwrap_or_else(|| panic!("no point at {at:?} in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn at(s: &Value, point: &str) -> [f64; 2] {
    let p = &entity(s, point)["at"];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

/// Whether the curve `curve` ends at the point `point`.
fn ends_at(s: &Value, curve: &str, point: &str) -> bool {
    let e = entity(s, curve);
    e["start"] == point || e["end"] == point
}

/// The drawn arcs of radius `r`.
fn arcs_of(s: &Value, r: f64) -> Vec<&Value> {
    entities(s)
        .iter()
        .filter(|e| {
            e["type"] == "arc"
                && e["construction"] != true
                && close(e["geometry"]["radius"].as_f64().unwrap(), r)
        })
        .collect()
}

fn count(s: &Value, kind: &str) -> usize {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == kind)
        .count()
}

/// The reported profile: a shallow upper arc, Mirror on the arc alone
/// about the sketch's x axis, vertical sides joining the corresponding
/// ends, the left one 63.5 mm long.
struct Profile {
    doc: Document<MockKernel>,
    upper: String,
    lower: String,
    left: String,
    right: String,
    /// Upper left, upper right, lower left, lower right.
    corners: [String; 4],
    height: String,
}

fn profile() -> Profile {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let upper = made(&command(
        &mut doc,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [0, -8.25],
               "start": [20, H], "end": [-20, H]}),
    ))[0]
        .clone();
    let copies = made(&command(
        &mut doc,
        json!({"cmd": "sketch.mirror", "sketch": "F1", "entities": [upper], "axis": "x"}),
    ));
    let s = sketch(&doc);
    let lower = copies
        .iter()
        .find(|c| entity(&s, c)["type"] == "arc")
        .unwrap_or_else(|| panic!("an arc among {copies:?}"))
        .clone();
    let corners = [[-20.0, H], [20.0, H], [-20.0, -H], [20.0, -H]].map(|p| point_id(&s, p));
    let mut side = |top: &str, bottom: &str| {
        made(&command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": top, "end": bottom}),
        ))[0]
            .clone()
    };
    let left = side(&corners[0], &corners[2]);
    let right = side(&corners[1], &corners[3]);
    let height = command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": left}, "value": 2.0 * H}),
    )["dimensions"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let s = sketch(&doc);
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
    Profile {
        doc,
        upper,
        lower,
        left,
        right,
        corners,
        height,
    }
}

impl Profile {
    /// Rounds one corner with 3 mm, picked as two curves or as its point;
    /// checks that every point of the sketch stays where it was, with no
    /// new conflict or repeat and the same freedom, and that one undo
    /// brings back the sketch as it was.
    fn fillet(&mut self, pick: Value) {
        let before = sketch(&self.doc);
        let mut fillet = json!({"cmd": "sketch.fillet", "sketch": "F1", "radius": 3});
        for (k, v) in pick.as_object().unwrap() {
            fillet[k] = v.clone();
        }
        let result = command(&mut self.doc, fillet.clone());
        assert_eq!(made(&result).len(), 1, "{fillet}: {result}");
        let after = sketch(&self.doc);
        assert!(after["conflicts"].as_array().unwrap().is_empty(), "{after}");
        assert!(
            after["redundant"].as_array().unwrap().len()
                <= before["redundant"].as_array().unwrap().len(),
            "{fillet}: {}",
            after["redundant"]
        );
        assert_eq!(after["dof"], before["dof"], "{fillet}");
        for e in entities(&before).iter().filter(|e| e["type"] == "point") {
            let id = e["id"].as_str().unwrap();
            assert!(
                near(&entity(&after, id)["at"], at(&before, id)),
                "{fillet}: {id} stays at {}",
                e["at"]
            );
        }
        // Undo takes back this fillet alone, redo makes it again.
        command(&mut self.doc, json!({"cmd": "undo"}));
        let undone = sketch(&self.doc);
        for key in ["entities", "constraints", "dimensions"] {
            assert_eq!(undone[key], before[key], "{fillet}: undo restores {key}");
        }
        command(&mut self.doc, json!({"cmd": "redo"}));
        assert_eq!(sketch(&self.doc)["entities"], after["entities"]);
    }

    fn curves(&self, a: &str, b: &str) -> Value {
        json!({"a": a, "b": b})
    }

    fn point(&self, corner: usize) -> Value {
        json!({"points": [self.corners[corner]]})
    }

    /// The other arc still ends at its two corners.
    fn check_joined(&self, arc: &str, corners: [usize; 2]) {
        let s = sketch(&self.doc);
        for c in corners {
            assert!(
                ends_at(&s, arc, &self.corners[c]),
                "{arc} still ends at {}: {s}",
                self.corners[c]
            );
        }
    }

    /// One closed profile with four fillets of 3 mm, each tangent to both
    /// of its curves; the symmetry, now of the arcs' old extents, still
    /// moves the lower corners with the upper ones when the height changes.
    fn check_done(&mut self) {
        let s = sketch(&self.doc);
        assert_eq!(arcs_of(&s, 3.0).len(), 4, "{s}");
        assert_eq!(count(&s, "tangent"), 8, "{}", s["constraints"]);
        assert_eq!(
            s["regions"].as_array().unwrap().len(),
            1,
            "{}",
            s["regions"]
        );
        for curve in [&self.upper, &self.lower, &self.left, &self.right] {
            assert_ne!(entity(&s, curve)["construction"], true, "{curve}");
        }
        let dof = s["dof"].clone();
        command(
            &mut self.doc,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": self.height,
                   "value": "70"}),
        );
        let s = sketch(&self.doc);
        assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
        assert_eq!(s["dof"], dof);
        let [ul, ur, ll, lr] = [0, 1, 2, 3].map(|c| at(&s, &self.corners[c]));
        assert!(close(ul[1] - ll[1], 70.0), "{ul:?} {ll:?}");
        for (top, bottom) in [(ul, ll), (ur, lr)] {
            assert!(
                close(bottom[0], top[0]) && close(bottom[1], -top[1]),
                "{bottom:?} mirrors {top:?}"
            );
        }
        assert_eq!(arcs_of(&s, 3.0).len(), 4, "{s}");
    }
}

#[test]
fn upper_corners_then_lower_corners_by_curves() {
    let mut p = profile();
    let (upper, lower, left, right) = (
        p.upper.clone(),
        p.lower.clone(),
        p.left.clone(),
        p.right.clone(),
    );
    p.fillet(p.curves(&upper, &left));
    p.fillet(p.curves(&right, &upper));
    p.check_joined(&lower, [2, 3]);
    p.fillet(p.curves(&lower, &left));
    p.fillet(p.curves(&right, &lower));
    p.check_done();
}

#[test]
fn upper_corners_then_lower_corners_by_points() {
    let mut p = profile();
    let lower = p.lower.clone();
    p.fillet(p.point(0));
    p.fillet(p.point(1));
    p.check_joined(&lower, [2, 3]);
    p.fillet(p.point(2));
    p.fillet(p.point(3));
    p.check_done();
}

#[test]
fn lower_corners_first_then_upper_corners() {
    let mut p = profile();
    let (upper, left, right) = (p.upper.clone(), p.left.clone(), p.right.clone());
    p.fillet(p.point(3));
    p.fillet(p.point(2));
    p.check_joined(&upper, [0, 1]);
    p.fillet(p.curves(&left, &upper));
    p.fillet(p.curves(&upper, &right));
    p.check_done();
}

#[test]
fn all_four_corners_at_once() {
    for pick in ["curves", "points"] {
        let mut p = profile();
        let before = sketch(&p.doc);
        let corners = if pick == "curves" {
            json!({"curves": [p.upper, p.right, p.lower, p.left]})
        } else {
            json!({"points": p.corners})
        };
        let mut fillet = json!({"cmd": "sketch.fillet", "sketch": "F1", "radius": 3});
        for (k, v) in corners.as_object().unwrap() {
            fillet[k] = v.clone();
        }
        let result = command(&mut p.doc, fillet);
        assert_eq!(made(&result).len(), 4, "{pick}: {result}");
        let s = sketch(&p.doc);
        assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
        assert!(
            s["redundant"].as_array().unwrap().len()
                <= before["redundant"].as_array().unwrap().len(),
            "{pick}: {}",
            s["redundant"]
        );
        assert_eq!(s["dof"], before["dof"], "{pick}");
        p.check_done();
        // One undo step for all four: back to the sharp profile.
        command(&mut p.doc, json!({"cmd": "undo"}));
        command(&mut p.doc, json!({"cmd": "undo"}));
        let undone = sketch(&p.doc);
        for key in ["entities", "constraints", "dimensions"] {
            assert_eq!(undone[key], before[key], "{pick}: undo restores {key}");
        }
    }
}
