// SPDX-License-Identifier: MIT
//! Cosmetic weld beads on drawing views (mitcad#2745) on the mock kernel,
//! whose boxes have their faces, edges and crossings on their bounds: a
//! tee welded with a cosmetic fillet draws its bead on the front view (the
//! toe up the stem's face, with the visible pen), where a solid one would
//! be the body the kernel projects; seen from the back the stem hides the
//! bead and the view, without hidden lines, draws none of it; a weld no
//! longer built draws nothing; a section cuts the bead's lines exactly
//! where it cuts the parts (mitcad#7142).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type Line = [[f64; 2]; 2];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The sheet's lines drawn with the visible pen.
fn thick(doc: &Document<MockKernel>) -> Vec<Line> {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    let sheet = serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone();
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["pen"] == "thick" && i.get("line").is_some())
        .map(|i| serde_json::from_value(i["line"].clone()).unwrap())
        .collect()
}

fn same(a: &Line, b: &Line) -> bool {
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
    (near(a[0], b[0]) && near(a[1], b[1])) || (near(a[0], b[1]) && near(a[1], b[0]))
}

/// The lines of `after` that `before` does not have.
fn added(before: &[Line], after: &[Line]) -> Vec<Line> {
    after
        .iter()
        .filter(|l| !before.iter().any(|b| same(b, l)))
        .copied()
        .collect()
}

/// Upright lines (along the sheet's y) `height` long.
fn upright(lines: &[Line], height: f64) -> Vec<Line> {
    lines
        .iter()
        .filter(|[a, b]| (a[0] - b[0]).abs() < 1e-6 && ((a[1] - b[1]).abs() - height).abs() < 1e-6)
        .copied()
        .collect()
}

/// A tee: the wall Box1 (F1.b0) 10 thick from x = 0, 200 across and 100
/// high, the stem Box2 (F2.b0) 80 long to x = 0, 10 thick (y from -5 to 5)
/// and 100 high against it; a drawing with a view from `direction` at 1:1.
fn tee(direction: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.lists_geometry.set(true);
    for (corner, size) in [([0, -100], [10, 200, 100]), ([-80, -5], [80, 10, 100])] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box",
                   "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
                   "length": size[0], "width": size[1], "height": size[2],
                   "operation": "new_body"}}),
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": direction,
               "at": [200, 150], "scale": "1:1"}),
    );
    doc
}

/// Weld1 (F3): a cosmetic 5 mm fillet along the stem's upright edge at y =
/// -5 on the wall; its bead's toes run up the wall at y = -10 and up the
/// stem's face at x = -5.
fn weld(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "weld", "kind": "fillet", "body": "F2.b0",
               "other": "F1.b0", "edges": ["E{F2:side0|F2:side1}"], "size": 5,
               "bead": "cosmetic"}}),
    );
}

#[test]
fn a_cosmetic_bead_is_drawn_on_the_view() {
    let mut doc = tee("front");
    let before = thick(&doc);
    weld(&mut doc);
    let new = added(&before, &thick(&doc));
    // The toe up the stem's face, 5 from the joint at x = 0, 100 high,
    // seen: between the bodies' upright edges at x = -80 (the stem's far
    // end), 0 (the joint) and 10 (the wall's back).
    let toe = upright(&new, 100.0);
    assert_eq!(toe.len(), 1, "{new:?}");
    let x = toe[0][0][0];
    let edges: Vec<f64> = upright(&before, 100.0).iter().map(|l| l[0][0]).collect();
    for offset in [-75.0, 5.0, 15.0] {
        assert!(
            edges.iter().any(|e| (e - x - offset).abs() < 1e-6),
            "no edge {offset} from the toe at {x}: {edges:?}"
        );
    }
    // (The bead's ends, seen edge-on, lie on the stem's top and bottom
    // edges in this view.)
    // The weld suppressed: nothing of it is drawn.
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F3"}));
    assert!(added(&before, &thick(&doc)).is_empty());
}

#[test]
fn a_bead_the_parts_hide_is_not_drawn_without_hidden_lines() {
    // Seen from the back the stem stands between the eye and the bead.
    let mut doc = tee("back");
    let before = thick(&doc);
    weld(&mut doc);
    let new = added(&before, &thick(&doc));
    assert!(upright(&new, 100.0).is_empty(), "{new:?}");
}

#[test]
fn a_bead_ends_where_a_limited_section_cuts_it() {
    // A section behind the bead (x 7, the bead at x -5 to 0), limited to its
    // line from z 10.3 to 60.7, looking along +x: the bead stays below and
    // above that alone, not to a whole millimetre.
    let mut doc = tee("front");
    doc.kernel().cuts_sections.set(true);
    let place = |doc: &Document<MockKernel>, view: usize| -> [f64; 2] {
        let answer = doc
            .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
            .unwrap();
        let answer: Value = serde_json::from_str(&answer).unwrap();
        serde_json::from_value(answer["sheets"][0]["views"][view]["place"].clone()).unwrap()
    };
    let front = place(&doc, 0);
    let line = [10.3, 60.7].map(|z| [front[0] + 7.0, front[1] + z]);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "at": [330, 150], "line": line, "bounded": true}),
    );
    let section = place(&doc, 1);
    let before = thick(&doc);
    weld(&mut doc);
    // The upright lines of the bead in the section, by their y and z.
    let drawn: Vec<(f64, [f64; 2])> = added(&before, &thick(&doc))
        .iter()
        .filter(|[a, b]| (a[0] - b[0]).abs() < 1e-6 && a[0] > section[0] - 1.0)
        .map(|[a, b]| {
            let z = [a[1] - section[1], b[1] - section[1]];
            (section[0] - a[0], [z[0].min(z[1]), z[0].max(z[1])])
        })
        .collect();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let kept = [[0.0, 10.3], [60.7, 100.0]];
    for (y, z) in &drawn {
        assert!(
            kept.iter().any(|k| near(z[0], k[0]) && near(z[1], k[1])),
            "at y {y}: {z:?}"
        );
    }
    // The toe up the wall at y -10, which nothing hides.
    for k in kept {
        assert!(
            drawn
                .iter()
                .any(|(y, z)| near(*y, -10.0) && near(z[0], k[0]) && near(z[1], k[1])),
            "no {k:?}: {drawn:?}"
        );
    }
}
