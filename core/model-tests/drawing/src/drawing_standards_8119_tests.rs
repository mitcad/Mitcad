// SPDX-License-Identifier: MIT
//! A drawing's shared text height and alternate units, and a leader note's
//! box (mitcad#8119), on the mock kernel and on what is drawn on the sheets,
//! so that a reopened design measures and lays out as before.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_dxf::{Drawing, Geometry};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn add(doc: &mut Doc, sheet: usize, mut annotation: Value) -> Value {
    annotation["cmd"] = json!("add_drawing_annotation");
    annotation["drawing"] = json!("D1");
    annotation["sheet"] = json!(sheet);
    command(doc, annotation)
}

fn edit(doc: &mut Doc, id: u64, mut change: Value) {
    change["cmd"] = json!("edit_drawing_annotation");
    change["drawing"] = json!("D1");
    change["annotation"] = json!(id);
    command(doc, change);
}

fn id_of(added: &Value) -> u64 {
    added["annotation"]
        .as_u64()
        .unwrap_or_else(|| panic!("{added}"))
}

fn sheet(doc: &Doc, sheet: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": sheet}),
    )["sheets"][sheet]
        .clone()
}

fn entry(doc: &Doc, on: usize, id: u64) -> Value {
    sheet(doc, on)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id} on sheet {on}"))
}

fn label(doc: &Doc, on: usize, id: u64) -> String {
    entry(doc, on, id)["label"].as_str().unwrap().to_owned()
}

/// The items an annotation is drawn with.
fn items(doc: &Doc, on: usize, id: u64) -> Vec<Value> {
    sheet(doc, on)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .and_then(|g| g["items"].as_array().cloned())
        .unwrap_or_else(|| panic!("annotation {id} is not drawn on sheet {on}"))
}

/// The texts an annotation is drawn with, from the top down.
fn texts(doc: &Doc, on: usize, id: u64) -> Vec<Value> {
    let mut out: Vec<Value> = items(doc, on, id)
        .into_iter()
        .filter(|i| i["text"].is_string())
        .collect();
    out.sort_by(|a, b| {
        b["at"][1]
            .as_f64()
            .unwrap()
            .total_cmp(&a["at"][1].as_f64().unwrap())
    });
    out
}

/// The text height an annotation is drawn with.
fn height(doc: &Doc, on: usize, id: u64) -> f64 {
    texts(doc, on, id)[0]["height"].as_f64().unwrap()
}

fn reopened(doc: &Doc) -> Doc {
    let saved = doc.to_json();
    let read = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(read.to_json(), saved);
    read
}

/// A sheet written as PDF, DXF and DWG.
struct Files {
    pdf: Vec<u8>,
    dxf: Vec<String>,
    dwg: Vec<String>,
}

impl Files {
    fn of(doc: &mut Doc, folder: &str, sheet: usize) -> Files {
        let dir: PathBuf = unique_temp_dir(folder);
        let mut paths = Vec::new();
        for name in ["sheet.pdf", "sheet.dxf", "sheet.dwg"] {
            let path = dir.join(name);
            command(
                doc,
                json!({"cmd": "export_drawing", "drawing": "D1", "sheet": sheet,
                       "path": path.to_str().unwrap()}),
            );
            paths.push(path);
        }
        let texts = |d: &Drawing| -> Vec<String> {
            d.entities
                .iter()
                .filter_map(|e| match &e.geometry {
                    Geometry::Text(t) => Some(t.content.clone()),
                    _ => None,
                })
                .collect()
        };
        let dwg = mitcad_dwg::read(&std::fs::read(&paths[2]).unwrap()).unwrap();
        Files {
            pdf: std::fs::read(&paths[0]).unwrap(),
            dxf: texts(&mitcad_dxf::read_file(&paths[1]).unwrap()),
            dwg: texts(&mitcad_dwg::flat::drawing(&dwg)),
        }
    }

    /// Whether each file has the text as one of its own.
    fn have(&self, text: &str) -> [bool; 3] {
        let shown = format!("({text})").into_bytes();
        [
            self.pdf.windows(shown.len()).any(|w| w == shown),
            self.dxf.iter().any(|t| t == text),
            self.dwg.iter().any(|t| t == text),
        ]
    }
}

/// A drawing of two millimeter sheets, a rectangle of 25.4 by 19.05 mm at
/// (100, 100) drawn on each, its lower side's length and a note on its upper
/// right corner: the two dimensions and the two notes.
fn two_sheets() -> (Doc, [u64; 2], [u64; 2]) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "units": "mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let (mut dimensions, mut notes) = ([0; 2], [0; 2]);
    for on in 0..2 {
        add(
            &mut doc,
            on,
            json!({"type": "rectangle", "points": [[100, 100], [125.4, 119.05]]}),
        );
        dimensions[on] = dimension(&mut doc, on, 90.0);
        notes[on] = id_of(&add(
            &mut doc,
            on,
            json!({"type": "note", "picks": [[125.4, 119.05]], "at": [140, 130], "text": "DEBURR"}),
        ));
    }
    (doc, dimensions, notes)
}

/// The length of the rectangle's lower side, its line at `y`.
fn dimension(doc: &mut Doc, on: usize, y: f64) -> u64 {
    id_of(&add(
        doc,
        on,
        json!({"type": "dimension", "picks": [[110, 100.1]], "at": [112, y]}),
    ))
}

#[test]
fn a_drawing_s_text_height_and_alternate_units_reach_every_sheet() {
    let (mut doc, dimensions, notes) = two_sheets();
    // Off in a new drawing, and nothing of it in the file.
    assert_eq!(label(&doc, 0, dimensions[0]), "25.4");
    assert!(!doc.to_json().contains("alternate_units"));

    // Set once.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "text_height": 5, "alternate_units": "in"}),
    );
    let new = dimension(&mut doc, 1, 80.0);
    for (on, id) in [(0, dimensions[0]), (1, dimensions[1]), (1, new)] {
        assert_eq!(label(&doc, on, id), "25.4 mm / 1 in", "sheet {on}");
        assert_eq!(height(&doc, on, id), 5.0);
        assert!(
            texts(&doc, on, id)
                .iter()
                .any(|t| t["text"] == "25.4 mm / 1 in")
        );
    }
    assert_eq!(
        [height(&doc, 0, notes[0]), height(&doc, 1, notes[1])],
        [5.0; 2]
    );
    // An angle and a text in place of the value have one value.
    let angle = id_of(&add(
        &mut doc,
        0,
        json!({"type": "angle", "picks": [[110, 100.1], [100.1, 110]], "at": [106, 106]}),
    ));
    assert!(!label(&doc, 0, angle).contains('/'), "an angle");
    edit(&mut doc, new, json!({"format": {"replace": "SEE TABLE"}}));
    assert_eq!(label(&doc, 1, new), "SEE TABLE");
    edit(&mut doc, new, json!({"format": {"replace": null}}));

    // Fractions at the drawing's Fraction Precision.
    let side = id_of(&add(
        &mut doc,
        0,
        json!({"type": "dimension", "picks": [[100.1, 110]], "at": [85, 110]}),
    ));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "alternate_units": "fractional_inches",
               "fraction_precision": 2}),
    );
    let halves = label(&doc, 0, side);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "fraction_precision": 4}),
    );
    let quarters = label(&doc, 0, side);
    assert!(quarters.ends_with("/ 3/4\""), "{quarters}");
    assert_ne!(halves, quarters);
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(label(&doc, 0, dimensions[0]), "25.4 mm / 1 in");

    // One opts out, one keeps its own, one note its own height.
    edit(
        &mut doc,
        dimensions[0],
        json!({"format": {"alternate_units": "off"}}),
    );
    edit(
        &mut doc,
        dimensions[1],
        json!({"format": {"alternate_units": "cm"}}),
    );
    edit(&mut doc, notes[0], json!({"height": 7}));
    let files = Files::of(&mut doc, "standards-8119", 1);
    assert_eq!(files.have("25.4 mm / 2.54 cm"), [true; 3]);
    assert_eq!(files.have("25.4 mm / 1 in"), [true; 3]);

    let mut doc = reopened(&doc);
    assert_eq!(label(&doc, 0, dimensions[0]), "25.4");
    assert_eq!(label(&doc, 1, dimensions[1]), "25.4 mm / 2.54 cm");
    assert_eq!(label(&doc, 1, new), "25.4 mm / 1 in");
    assert_eq!(height(&doc, 0, notes[0]), 7.0);
    assert_eq!(height(&doc, 1, notes[1]), 5.0);

    // Back to the drawing's, and reopened again.
    for id in dimensions {
        edit(&mut doc, id, json!({"format": {"alternate_units": null}}));
    }
    edit(&mut doc, notes[0], json!({"height": null}));
    let mut doc = reopened(&doc);
    for (on, id) in [(0, dimensions[0]), (1, dimensions[1])] {
        assert_eq!(label(&doc, on, id), "25.4 mm / 1 in");
    }
    assert_eq!(height(&doc, 0, notes[0]), 5.0);

    // The drawing's off: one value again, one undo step.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "alternate_units": null}),
    );
    assert_eq!(label(&doc, 0, dimensions[0]), "25.4");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(label(&doc, 0, dimensions[0]), "25.4 mm / 1 in");
}

const NOTE: &str = "REMOVE ALL BURRS AND BREAK SHARP EDGES BEFORE COATING\nMASK THREADS";

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{v} is no number"))
}

/// The left and right side of a note's box.
fn sides(e: &Value) -> [f64; 2] {
    [number(&e["text_box"][0][0]), number(&e["text_box"][1][0])]
}

/// The arrow's tip: the start of the note's leader.
fn tip(doc: &Doc, id: u64) -> Value {
    items(doc, 0, id)
        .iter()
        .find(|i| i["line"].is_array())
        .expect("a leader")["line"][0]
        .clone()
}

fn written(doc: &Doc, id: u64) -> Vec<String> {
    texts(doc, 0, id)
        .iter()
        .map(|t| t["text"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_long_note_reflows_in_its_box_on_either_side_of_its_target() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    add(
        &mut doc,
        0,
        json!({"type": "rectangle", "points": [[200, 100], [220, 120]]}),
    );
    // Its text right of its target, and left of it.
    for (target, at) in [([220, 120], [235, 140]), ([200, 120], [185, 140])] {
        let right = at[0] > target[0];
        let id = id_of(&add(
            &mut doc,
            0,
            json!({"type": "note", "picks": [target], "at": at, "text": NOTE,
                   "style": {"bold": true}}),
        ));
        let natural = entry(&doc, 0, id);
        let arrow = tip(&doc, id);
        assert_eq!(written(&doc, id).join("\n"), NOTE, "as typed at first");
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;

        let mut counts = Vec::new();
        for width in [40.0, 90.0] {
            edit(&mut doc, id, json!({"text_width": width}));
            let e = entry(&doc, 0, id);
            let lines = texts(&doc, 0, id);
            let words = written(&doc, id);
            counts.push(words.len());
            // Every word there, the typed break kept, each line in the box.
            assert_eq!(words.join(" "), NOTE.replace('\n', " "));
            assert_eq!(words.last().unwrap(), "MASK THREADS");
            for line in &lines {
                assert!(number(&line["width"]) <= width + 1e-6, "{line}");
                assert_eq!(line["bold"], true, "{line}");
            }
            let [low, high] = sides(&e);
            assert!(near(high - low, width), "{e}");
            assert!(near(
                if right { low } else { high },
                sides(&natural)[usize::from(!right)]
            ));
            // The box is picked and grows with its lines; the arrow stays.
            for k in 0..2 {
                assert!(number(&e["box"][0][k]) <= number(&e["text_box"][0][k]));
                assert!(number(&e["box"][1][k]) >= number(&e["text_box"][1][k]));
            }
            assert_eq!(tip(&doc, id), arrow);
            assert_eq!(e["text"], NOTE);

            for (align, at, anchor) in [
                (json!("left"), low, "start"),
                (json!("center"), (low + high) / 2.0, "middle"),
                (json!("right"), high, "end"),
                // Auto: from the leader's side.
                (
                    Value::Null,
                    if right { low } else { high },
                    if right { "start" } else { "end" },
                ),
            ] {
                edit(&mut doc, id, json!({"text_align": align}));
                for line in texts(&doc, 0, id) {
                    assert!(near(number(&line["at"][0]), at), "{align}: {line}");
                    assert_eq!(line["anchor"], anchor, "{align}");
                }
                assert_eq!(sides(&entry(&doc, 0, id)), [low, high]);
            }
        }
        assert!(
            counts[0] > counts[1] && counts[1] > 2,
            "narrower, more lines: {counts:?}"
        );

        // One undo step each; kept in the file; the files have its lines.
        edit(
            &mut doc,
            id,
            json!({"text_width": 60, "text_align": "center"}),
        );
        let set = entry(&doc, 0, id);
        let lines = written(&doc, id);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(written(&doc, id).len(), counts[1]);
        command(&mut doc, json!({"cmd": "redo"}));
        let again = reopened(&doc);
        assert_eq!(entry(&again, 0, id), set);
        assert_eq!(written(&again, id), lines);
        assert_eq!(tip(&again, id), arrow);
        let files = Files::of(&mut doc, "note-box-8119", 0);
        for line in &lines {
            assert_eq!(files.have(line), [true; 3], "{line}");
        }
        // Blank again: as wide as its text.
        edit(
            &mut doc,
            id,
            json!({"text_width": null, "text_align": null}),
        );
        assert_eq!(entry(&doc, 0, id)["text_box"], natural["text_box"]);
    }
}
