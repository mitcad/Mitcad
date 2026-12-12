// SPDX-License-Identifier: MIT
//! A sketch text's Height, Position X and Y, Angle and Character Spacing
//! as parameters (mitcad#4328, cloud report #1640) through the api: a
//! parameter's name or an expression in `sketch.add_text` and
//! `sketch.edit_text` stays with the text, the sketch query tells it, a
//! changed parameter lays the text out again at its new size and place, a
//! number typed over it replaces it, a move leaves what a formula places,
//! and the design file keeps it. Then the reporter's design
//! (`MITCAD_MITCAD_REPORTED`/`cloud-1640`, the report's zip with content id
//! `6ab9eab6`, when it is there): it opens with its numbers as saved, and
//! its text in the second sketch follows parameters typed into Height and
//! Position Y, its text parameter (`text(dodaybot/1mm)`) follows that
//! parameter, and the extrude of a letter computes with them.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn text_of(doc: &Document<MockKernel>, sketch: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": sketch}))["texts"][0].clone()
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is not a number"))
}

/// The lower left and upper right corners of the first text's laid out
/// outlines in sketch `uid` as it last evaluated.
fn outline_box(doc: &Document<MockKernel>, uid: u64) -> ([f64; 2], [f64; 2]) {
    let output = doc
        .sketch_output(FeatureUid(uid))
        .expect("the sketch evaluated");
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for contour in &output.texts[0].contours {
        for part in &contour.parts {
            let (a, b) = part.bounds();
            for i in 0..2 {
                low[i] = low[i].min(a[i]).min(b[i]);
                high[i] = high[i].max(a[i]).max(b[i]);
            }
        }
    }
    assert!(low[0].is_finite(), "the text has no outlines");
    (low, high)
}

/// A sketch with parameters `TextH` 4 mm and `PosX` 10 mm and a text `X`
/// whose height is `TextH` and whose anchor is `PosX` and `PosX / 2`.
fn formula_text() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "TextH", "expression": "4 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "PosX", "expression": "10 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "X",
               "at": ["PosX", "PosX / 2"], "height": "TextH"}),
    );
    d
}

#[test]
fn a_text_follows_the_parameters_of_its_height_and_place() {
    let mut d = formula_text();
    let t = text_of(&d, "F1");
    assert!((number(&t["height"]) - 4.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][0]) - 10.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 5.0).abs() < TOL, "{t}");
    // The parameter a number follows: a name, or the sketch's own
    // expression.
    assert_eq!(t["numbers"]["height"]["parameter"], "TextH", "{t}");
    assert_eq!(t["numbers"]["height"]["own"], false);
    assert_eq!(t["numbers"]["x"]["parameter"], "PosX");
    assert_eq!(t["numbers"]["y"]["expression"], "PosX / 2");
    assert_eq!(t["numbers"]["y"]["own"], true);
    assert!(t["numbers"].get("angle").is_none(), "{t}");
    let (low, high) = outline_box(&d, 1);

    // A changed parameter lays the text out again: larger and moved.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "TextH", "expression": "8 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "PosX", "expression": "20 mm"}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["height"]) - 8.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][0]) - 20.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 10.0).abs() < TOL, "{t}");
    let (low2, high2) = outline_box(&d, 1);
    let width = high[0] - low[0];
    assert!(
        ((high2[0] - low2[0]) - 2.0 * width).abs() < 1e-6,
        "{low2:?} {high2:?}"
    );
    // The anchor moved by (10, 5): the outlines' corner by that and by
    // their doubled offset from the anchor.
    for i in 0..2 {
        let anchor = [10.0, 5.0][i];
        let moved = [20.0, 10.0][i];
        assert!(
            ((low2[i] - moved) - 2.0 * (low[i] - anchor)).abs() < 1e-6,
            "{low:?} {low2:?}"
        );
    }

    // Edit Text: the angle and the spacing too, the height a number again.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": "t1",
               "height": "6 mm", "angle": "TextH * 5 deg / 1 mm", "spacing": "TextH / 1 mm"}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["height"]) - 6.0).abs() < TOL, "{t}");
    assert!(t["numbers"].get("height").is_none(), "{t}");
    assert!(
        (number(&t["angle"]) - 40f64.to_radians()).abs() < TOL,
        "{t}"
    );
    assert!((number(&t["spacing"]) - 8.0).abs() < TOL, "{t}");
    assert_eq!(t["numbers"]["angle"]["expression"], "TextH * 5 deg / 1 mm");
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "TextH", "expression": "2 mm"}),
    );
    let t = text_of(&d, "F1");
    assert!(
        (number(&t["angle"]) - 10f64.to_radians()).abs() < TOL,
        "{t}"
    );
    assert!((number(&t["spacing"]) - 2.0).abs() < TOL, "{t}");
    assert!((number(&t["height"]) - 6.0).abs() < TOL, "{t}");

    // A height the text cannot have is refused in words; nothing changes.
    let error = d
        .command(
            &json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": "t1",
                    "height": "TextH - 3 mm"})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("greater than zero"), "{error}");
}

#[test]
fn a_move_leaves_what_a_formula_places_and_a_number_replaces_it() {
    let mut d = formula_text();
    // The drag's and Move/Copy's command: x and y follow their formulas.
    command(
        &mut d,
        json!({"cmd": "sketch.move", "sketch": "F1", "texts": ["t1"], "by": [3, 4]}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["at"][0]) - 10.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 5.0).abs() < TOL, "{t}");
    // A number typed into Position X replaces its formula; y keeps its own.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": "t1", "at": [12, "PosX / 2"]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.move", "sketch": "F1", "texts": ["t1"], "by": [3, 4]}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["at"][0]) - 15.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 5.0).abs() < TOL, "{t}");
    assert!(t["numbers"].get("x").is_none(), "{t}");
    assert_eq!(t["numbers"]["y"]["expression"], "PosX / 2");
}

#[test]
fn the_design_file_keeps_the_formulas() {
    let d = formula_text();
    let file = d.to_json();
    let saved: Value = serde_json::from_str(&file).unwrap();
    let sketch = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == "F1")
        .unwrap();
    assert_eq!(
        sketch["text_numbers"][0],
        json!({"text": "t1", "of": "height", "value": "TextH"}),
        "{sketch}"
    );
    let mut back = Document::from_json(&file, MockKernel::default()).unwrap();
    back.recompute();
    command(
        &mut back,
        json!({"cmd": "set_parameter", "name": "PosX", "expression": "30 mm"}),
    );
    let t = text_of(&back, "F1");
    assert!((number(&t["at"][0]) - 30.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 15.0).abs() < TOL, "{t}");
    assert_eq!(t["numbers"]["y"]["expression"], "PosX / 2", "{t}");
}

/// The report's zip: the one in the report's folder whose note gives its
/// SHA-256 starting with the content id, else the folder's only zip; None,
/// and a note, when the private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-1640");
    let mut zips: Vec<PathBuf> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .collect();
    zips.sort();
    let by_id = zips.iter().find(|zip| {
        let mut note = zip.as_os_str().to_owned();
        note.push(".md");
        std::fs::read_to_string(PathBuf::from(note))
            .is_ok_and(|text| text.contains("SHA-256 6ab9eab6"))
    });
    let zip = by_id
        .cloned()
        .or_else(|| (zips.len() == 1).then(|| zips[0].clone()));
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The reporter's design unpacked into `dir` and loaded with the mock
/// kernel.
fn reported(dir: &Path) -> Option<Document<MockKernel>> {
    let zip = report_zip()?;
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.ends_with(".mitcad"))
        .unwrap_or_else(|| panic!("no design in {}", zip.display()));
    let bytes = archive.read(entry).unwrap();
    let design = dir.join("design.mitcad");
    std::fs::write(&design, &bytes).unwrap();
    let mut doc = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    doc.recompute();
    Some(doc)
}

/// That feature `uid` computes: its status is `ok` or a warning.
fn computes(doc: &Document<MockKernel>, uid: &str) {
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    assert!(
        feature["status"] == "ok" || feature["status"] == "warning",
        "{feature}"
    );
}

/// The second sketch, its text and the extrude of one of its letters, as
/// the design names them.
const SKETCH: &str = "F5";
const TEXT: &str = "t5";
const EXTRUDE: &str = "F6";

#[test]
fn the_reported_text_follows_its_height_position_and_text_parameters() {
    let dir = unique_temp_dir("sketch-text-numbers-4328");
    let Some(mut d) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    // As saved: plain numbers, the text from its text parameter.
    let t = text_of(&d, SKETCH);
    assert_eq!(t["text"], "5", "{t}");
    assert!((number(&t["height"]) - 5.0).abs() < TOL, "{t}");
    assert!(number(&t["at"][0]).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 28.5).abs() < TOL, "{t}");
    assert!(t.get("numbers").is_none(), "{t}");

    // Edit Text with parameters in Height and Position Y, a plain number
    // in Position X, as the panel sends them.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_text", "sketch": SKETCH, "id": TEXT,
               "height": "dodaybot", "at": ["0 mm", "vitritext"]}),
    );
    let t = text_of(&d, SKETCH);
    assert_eq!(t["numbers"]["height"]["parameter"], "dodaybot", "{t}");
    assert_eq!(t["numbers"]["y"]["parameter"], "vitritext", "{t}");
    assert!(t["numbers"].get("x").is_none(), "{t}");
    assert!((number(&t["at"][1]) - 28.75).abs() < TOL, "{t}");
    computes(&d, EXTRUDE);
    let (low, high) = outline_box(&d, 5);

    // The parameter changes the text, its height and its place.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "dodaybot", "expression": "8 mm"}),
    );
    let t = text_of(&d, SKETCH);
    assert_eq!(t["text"], "8", "{t}");
    assert!((number(&t["height"]) - 8.0).abs() < TOL, "{t}");
    // vitritext = dkrulo/2 + dodaybot/2.
    assert!((number(&t["at"][1]) - 30.25).abs() < TOL, "{t}");
    let (low2, high2) = outline_box(&d, 5);
    assert!(
        (high2[1] - low2[1]) > (high[1] - low[1]) * 1.5,
        "{low:?} {high:?} → {low2:?} {high2:?}"
    );
    computes(&d, EXTRUDE);

    // Kept in the design file.
    let file = d.to_json();
    let mut back = Document::from_json(&file, MockKernel::default()).unwrap();
    back.recompute();
    let t = text_of(&back, SKETCH);
    assert_eq!(t["numbers"]["height"]["parameter"], "dodaybot", "{t}");
    assert!((number(&t["height"]) - 8.0).abs() < TOL, "{t}");
    remove_temp(&dir);
}
