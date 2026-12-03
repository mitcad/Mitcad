// SPDX-License-Identifier: MIT
//! Sketch Trim of a circle's cap on the sketch rebuilt from the screenshots
//! of GitHub mitcad/Mitcad#859 (mitcad#3042, a follow-up of mitcad#2788;
//! `MITCAD_MITCAD_REPORTED`/`sketch-trim-cap`, when it is there): a circle
//! of 49 mm across about a fixed centre, its size following a rim circle's
//! diameter parameter and a 4 mm rim; a level chord above the centre with
//! both ends held on the circle, collinear with a level line beside the
//! circle; a level construction line from a small circle out to the rim
//! circle, with a point held on it and on the circle. The rim's diameter
//! parameter was changed after the sketch was drawn, so the positions the
//! file stores are not those shown. One click halfway along the upper cap
//! removes the cap between the chord's ends, the lower arc and the chord
//! stay where they were shown, and one undo brings the circle back.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

/// The circle trimmed, the chord across its cap and the chord's ends, as
/// the rebuilt file names them.
const CIRCLE: &str = "c2";
const CHORD: &str = "c8";
const LEFT: &str = "p6";
const RIGHT: &str = "p7";
/// The circle's radius as shown and the chord's height above the centre.
const RADIUS: f64 = 24.5;
const HEIGHT: f64 = 8.2;

/// The rebuilt design copied into `dir` and loaded with the mock kernel,
/// with the file's own contents; None, and a note, when the private test
/// files are not here.
fn rebuilt(dir: &Path) -> Option<(Document<MockKernel>, Value)> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let file = PathBuf::from(root)
        .join("sketch-trim-cap")
        .join("sketch-trim-cap.mitcad");
    if !file.is_file() {
        eprintln!("skipped: {} is not here", file.display());
        return None;
    }
    let text = std::fs::read_to_string(&file).unwrap();
    let design = dir.join("design.mitcad");
    std::fs::write(&design, &text).unwrap();
    let mut doc = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    doc.recompute();
    Some((doc, serde_json::from_str(&text).unwrap()))
}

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

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    entities(s)
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap().to_owned()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    xy(&entity(s, id)["at"])
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Every point's id and position.
fn points(s: &Value) -> Vec<(String, [f64; 2])> {
    entities(s)
        .iter()
        .filter(|e| e["type"] == "point")
        .map(|e| (text(&e["id"]), xy(&e["at"])))
        .collect()
}

/// The sketch solves without a conflict.
fn solves(s: &Value) {
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["solved"], true, "{s}");
    assert!(
        s["conflicts"].as_array().is_none_or(|c| c.is_empty()),
        "{s}"
    );
}

/// A stored point's position in the file.
fn stored(file: &Value, id: &str) -> [f64; 2] {
    let sketch = &file["features"][0];
    let point = sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in the file"));
    xy(&point["at"])
}

#[test]
fn one_click_on_the_rebuilt_cap_removes_it_and_keeps_the_chord() {
    let dir = unique_temp_dir("3042-trim-cap");
    let Some((mut d, file)) = rebuilt(&dir) else {
        remove_temp(&dir);
        return;
    };
    let before = sketch(&d);
    solves(&before);
    // Shown: the circle 49 mm across, the chord's ends on it.
    let circle = entity(&before, CIRCLE);
    assert_eq!(circle["type"], "circle", "{before}");
    let shown_radius = circle["geometry"]["radius"].as_f64().unwrap();
    assert!((shown_radius - RADIUS).abs() <= 1e-6, "{circle}");
    let x = (RADIUS * RADIUS - HEIGHT * HEIGHT).sqrt();
    let (left, right) = ([-x, HEIGHT], [x, HEIGHT]);
    assert!(dist(at(&before, LEFT), left) <= 1e-6, "{before}");
    assert!(dist(at(&before, RIGHT), right) <= 1e-6, "{before}");
    // The file keeps the positions from before the parameter change: the
    // case the trim has to start from what is shown, not from them.
    assert!(dist(stored(&file, LEFT), left) > 1.0, "{file}");
    assert!(dist(stored(&file, RIGHT), right) > 1.0, "{file}");
    let constraints = before["constraints"].as_array().unwrap().len();
    let lines: Vec<String> = entities(&before)
        .iter()
        .filter(|e| e["type"] == "line")
        .map(|e| text(&e["id"]))
        .collect();

    // One click halfway along the upper cap.
    command(
        &mut d,
        json!({"cmd": "sketch.trim", "sketch": "F1", "curve": CIRCLE, "at": [0.0, RADIUS]}),
    );
    let s = sketch(&d);
    solves(&s);
    // The circle is an arc from the chord's left end round below to its
    // right end, on the circle as it was shown.
    let arc = entity(&s, CIRCLE);
    assert_eq!(arc["type"], "arc", "{s}");
    assert_eq!(
        (text(&arc["start"]), text(&arc["end"])),
        (LEFT.to_owned(), RIGHT.to_owned()),
        "{arc}"
    );
    let g = &arc["geometry"];
    assert!(
        (g["radius"].as_f64().unwrap() - RADIUS).abs() <= 1e-6,
        "{g}"
    );
    assert!(dist(xy(&g["start"]), left) <= 1e-6, "{g}");
    assert!(dist(xy(&g["end"]), right) <= 1e-6, "{g}");
    // It runs below the chord: more than half a turn, through the bottom;
    // the top, where the click was, is off it.
    let from = g["start_angle"].as_f64().unwrap();
    let to = g["end_angle"].as_f64().unwrap();
    assert!(to - from > std::f64::consts::PI, "{g}");
    let off = |angle: f64| (angle - from).rem_euclid(std::f64::consts::TAU);
    assert!(
        off(1.5 * std::f64::consts::PI) < to - from,
        "the bottom is off the arc: {g}"
    );
    assert!(
        off(0.5 * std::f64::consts::PI) > to - from,
        "the cap stays: {g}"
    );
    // The chord stays between the same points, every line stays, and no
    // point moved from where it was shown.
    let chord = entity(&s, CHORD);
    assert_eq!(chord["type"], "line", "{s}");
    assert_eq!(
        (text(&chord["start"]), text(&chord["end"])),
        (LEFT.to_owned(), RIGHT.to_owned()),
        "{chord}"
    );
    for line in &lines {
        assert_eq!(entity(&s, line)["type"], "line", "{line}: {s}");
    }
    for (id, was) in points(&before) {
        let now = at(&s, &id);
        assert!(dist(now, was) <= 1e-6, "{id} moved from {was:?} to {now:?}");
    }

    // One undo brings the circle back with everything where it was shown.
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    solves(&s);
    assert_eq!(entity(&s, CIRCLE)["type"], "circle", "{s}");
    assert_eq!(
        s["constraints"].as_array().unwrap().len(),
        constraints,
        "{s}"
    );
    for (id, was) in points(&before) {
        let now = at(&s, &id);
        assert!(
            dist(now, was) <= 1e-6,
            "{id} at {now:?} after the undo, was {was:?}"
        );
    }
    remove_temp(&dir);
}
