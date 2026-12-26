// SPDX-License-Identifier: MIT
//! Insert DXF's One sketch per layer (mitcad#5748, cloud report #2220):
//! `sketch.import_dxf_layers` makes a sketch of each chosen layer, named as
//! the layer, in one undo step, on the layered plate of
//! `ui_gaps_tests.rs` (`a_dxf_drawing_tells_its_layers_and_takes_some_of_them`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::test_support::{
    block, cancelled_leaves_redo, fails_and_leaves_redo, undo_a_step,
};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// A 60 x 40 rectangle on layer Outline, a circle on the frozen layer
/// Holes and a text on a layer the table does not list, in millimetres
/// (as `ui_gaps_tests.rs`'s plate).
const LAYERED: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n2\n\
0\nLAYER\n2\nOutline\n70\n0\n62\n7\n6\nCONTINUOUS\n\
0\nLAYER\n2\nHoles\n70\n1\n62\n-1\n6\nCONTINUOUS\n0\nENDTAB\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\nOutline\n10\n0\n20\n0\n11\n60\n21\n0\n\
0\nLINE\n8\nOutline\n10\n60\n20\n0\n11\n60\n21\n40\n\
0\nLINE\n8\nOutline\n10\n60\n20\n40\n11\n0\n21\n40\n\
0\nLINE\n8\nOutline\n10\n0\n20\n40\n11\n0\n21\n0\n\
0\nCIRCLE\n8\nHoles\n10\n30\n20\n20\n40\n5\n\
0\nTEXT\n8\nNotes\n10\n0\n20\n-5\n40\n2\n1\nPLATE\n\
0\nENDSEC\n0\nEOF\n";

/// The plate's header naming millimetres.
const HEADER: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|answer| panic!("{command} was taken: {answer}"))
        .unwrap_err()
        .0
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &Value) -> Value {
    query(doc, json!({"query": "sketch", "uid": uid}))
}

/// The plate written to a file of its own; the folder and the path.
fn plate(text: &str, tag: &str) -> (std::path::PathBuf, String) {
    let dir = mitcad_model::testing::unique_temp_dir(tag);
    let path = dir.join("plate.dxf");
    std::fs::write(&path, text).unwrap();
    let path = path.to_str().unwrap().to_owned();
    (dir, path)
}

fn import(path: &str, layers: &[&str], at: [f64; 2]) -> Value {
    json!({"cmd": "sketch.import_dxf_layers", "plane": "xy", "path": path,
           "at": at, "layers": layers})
}

/// The names of the document's features, in order.
fn names(doc: &Document<MockKernel>) -> Vec<String> {
    doc.features().map(|f| f.name.clone()).collect()
}

/// A sketch's curves of a type.
fn curves<'a>(sketch: &'a Value, kind: &str) -> Vec<&'a Value> {
    sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .collect()
}

fn has_line(sketch: &Value, start: [f64; 2], end: [f64; 2]) -> bool {
    curves(sketch, "line").iter().any(|line| {
        line["geometry"]["start"] == json!(start) && line["geometry"]["end"] == json!(end)
    })
}

/// The layer, the sketch's name, curves and texts of each answered sketch.
fn made(answer: &Value) -> Vec<(String, String, u64, u64)> {
    answer["sketches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["layer"].as_str().unwrap().to_owned(),
                s["name"].as_str().unwrap().to_owned(),
                s["curves"].as_u64().unwrap(),
                s["text_count"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn the_checked_layers_become_a_named_sketch_each() {
    let (dir, path) = plate(LAYERED, "dxf-layer-sketches");
    let mut doc = Document::new(MockKernel::default());

    // The dialog's default checks (the frozen Holes off): the outline and
    // the text in sketches of their own.
    let answer = command(&mut doc, import(&path, &["Outline", "Notes"], [0.0, 0.0]));
    assert_eq!(
        made(&answer),
        [
            ("Outline".to_owned(), "Outline".to_owned(), 4, 0),
            ("Notes".to_owned(), "Notes".to_owned(), 0, 1),
        ],
        "{answer}"
    );
    assert_eq!(names(&doc), ["Outline", "Notes"]);
    assert_eq!(answer["curves"], 4);
    assert_eq!(answer["text_count"], 1);
    let outline = sketch(&doc, &answer["sketches"][0]["uid"]);
    assert_eq!(curves(&outline, "line").len(), 4, "{outline}");
    assert!(outline["texts"].as_array().unwrap().is_empty());
    assert_eq!(outline["regions"].as_array().unwrap().len(), 1);
    assert_eq!(answer["sketches"][0]["region_count"], 1);
    let notes = sketch(&doc, &answer["sketches"][1]["uid"]);
    assert!(notes["entities"].as_array().unwrap().is_empty(), "{notes}");
    assert_eq!(notes["texts"][0]["text"], "PLATE");
    // One undo step for the file.
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Insert plate.dxf"
    );

    // Holes checked too: a third sketch with the circle.
    let mut doc = Document::new(MockKernel::default());
    let answer = command(
        &mut doc,
        import(&path, &["Outline", "Holes", "Notes"], [0.0, 0.0]),
    );
    assert_eq!(names(&doc), ["Outline", "Holes", "Notes"]);
    let holes = sketch(&doc, &answer["sketches"][1]["uid"]);
    let circles = curves(&holes, "circle");
    assert_eq!(circles.len(), 1, "{holes}");
    assert_eq!(circles[0]["geometry"]["center"], json!([30.0, 20.0]));
    assert_eq!(circles[0]["geometry"]["radius"], 5.0);
    assert!(curves(&holes, "line").is_empty());

    // Just one layer: one named sketch.
    let mut doc = Document::new(MockKernel::default());
    let answer = command(&mut doc, import(&path, &["Holes"], [0.0, 0.0]));
    assert_eq!(names(&doc), ["Holes"]);
    assert_eq!(answer["sketches"].as_array().unwrap().len(), 1);

    // An empty selection is refused, as the combined import's dialog
    // refuses it; nothing is made.
    let mut doc = Document::new(MockKernel::default());
    let said = refused(&mut doc, import(&path, &[], [0.0, 0.0]));
    assert!(said.contains("Check a layer"), "{said}");
    assert!(names(&doc).is_empty());
    assert_eq!(doc.undo_depth(), 0);
    // A layer the drawing does not use is refused, naming it.
    let said = refused(
        &mut doc,
        import(&path, &["Outline", "Dimensions"], [0.0, 0.0]),
    );
    assert!(said.contains("Dimensions"), "{said}");
    assert!(names(&doc).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_sketch_is_placed_by_the_one_point_of_the_selection() {
    let (dir, path) = plate(LAYERED, "dxf-layer-places");
    let all = ["Outline", "Holes", "Notes"];

    // Lower left corner at (10, 5) mm: the checked layers' box runs from
    // (0, -5) (the text) to (60, 40), so the drawing's origin goes to
    // (10, 10), as the dialog works it out once for the selection.
    let mut doc = Document::new(MockKernel::default());
    let answer = command(&mut doc, import(&path, &all, [10.0 - 0.0, 5.0 - -5.0]));
    let outline = sketch(&doc, &answer["sketches"][0]["uid"]);
    assert!(has_line(&outline, [10.0, 10.0], [70.0, 10.0]), "{outline}");
    let holes = sketch(&doc, &answer["sketches"][1]["uid"]);
    assert_eq!(
        curves(&holes, "circle")[0]["geometry"]["center"],
        json!([40.0, 30.0])
    );
    let notes = sketch(&doc, &answer["sketches"][2]["uid"]);
    assert_eq!(notes["texts"][0]["at"], json!([10.0, 5.0]), "{notes}");

    // Center at (0, 0): the box's centre (30, 17.5) to the sketch origin.
    let mut doc = Document::new(MockKernel::default());
    let answer = command(&mut doc, import(&path, &all, [-30.0, -17.5]));
    let outline = sketch(&doc, &answer["sketches"][0]["uid"]);
    assert!(
        has_line(&outline, [-30.0, -17.5], [30.0, -17.5]),
        "{outline}"
    );
    let holes = sketch(&doc, &answer["sketches"][1]["uid"]);
    assert_eq!(
        curves(&holes, "circle")[0]["geometry"]["center"],
        json!([0.0, 2.5])
    );

    // Drawing origin at (0, 0): where the file has them.
    let mut doc = Document::new(MockKernel::default());
    let answer = command(&mut doc, import(&path, &all, [0.0, 0.0]));
    let outline = sketch(&doc, &answer["sketches"][0]["uid"]);
    assert!(has_line(&outline, [0.0, 0.0], [60.0, 0.0]), "{outline}");
    let notes = sketch(&doc, &answer["sketches"][2]["uid"]);
    assert_eq!(notes["texts"][0]["at"], json!([0.0, -5.0]), "{notes}");

    // A drawing that names no unit, taken as inches: every layer converted.
    let (inch_dir, inch_path) = plate(&LAYERED.replace(HEADER, ""), "dxf-layer-inches");
    let mut doc = Document::new(MockKernel::default());
    let answer = command(
        &mut doc,
        json!({"cmd": "sketch.import_dxf_layers", "path": inch_path, "unit": "in",
               "layers": ["Outline", "Holes"]}),
    );
    let outline = sketch(&doc, &answer["sketches"][0]["uid"]);
    assert!(
        has_line(&outline, [0.0, 0.0], [60.0 * 25.4, 0.0]),
        "{outline}"
    );
    let holes = sketch(&doc, &answer["sketches"][1]["uid"]);
    let circle = &curves(&holes, "circle")[0]["geometry"];
    assert!((circle["center"][0].as_f64().unwrap() - 30.0 * 25.4).abs() < 1e-9);
    assert!((circle["center"][1].as_f64().unwrap() - 20.0 * 25.4).abs() < 1e-9);
    assert!((circle["radius"].as_f64().unwrap() - 5.0 * 25.4).abs() < 1e-9);

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&inch_dir);
}

#[test]
fn the_sketches_go_on_a_selected_face_together() {
    let (dir, path) = plate(LAYERED, "dxf-layer-face");
    let mut b = block();
    let face = format!("F2:end({})", b.region);
    b.doc.kernel().surfaces.borrow_mut().insert(
        face.clone(),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 20.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    let plane = json!({"face": face, "body": "F2.b0"});
    let answer = command(
        &mut b.doc,
        json!({"cmd": "sketch.import_dxf_layers", "plane": plane, "path": path,
               "at": [5, 5], "layers": ["Outline", "Holes"]}),
    );
    // Each sketch is on the face, with the frame the face had when it was
    // placed (`SketchPlane::Face`'s `placed`, mitcad#2409): the same for
    // both, on the face's plane at z 20.
    let on_face = json!({"origin": [0.0, 0.0, 20.0], "x_axis": [1.0, 0.0, 0.0],
                         "y_axis": [0.0, 1.0, 0.0]});
    for made in answer["sketches"].as_array().unwrap() {
        let on = sketch(&b.doc, &made["uid"]);
        assert_eq!(on["plane"]["face"], plane["face"], "{on}");
        assert_eq!(on["plane"]["body"], plane["body"], "{on}");
        assert_eq!(on["plane"]["placed"], on_face, "{on}");
        assert_eq!(on["frame"]["origin"], json!([0.0, 0.0, 20.0]), "{on}");
        assert!(on["solved"].as_bool().unwrap(), "{on}");
    }
    let outline = sketch(&b.doc, &answer["sketches"][0]["uid"]);
    assert!(has_line(&outline, [5.0, 5.0], [65.0, 5.0]), "{outline}");
    let holes = sketch(&b.doc, &answer["sketches"][1]["uid"]);
    assert_eq!(
        curves(&holes, "circle")[0]["geometry"]["center"],
        json!([35.0, 25.0])
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sketches_are_one_undo_step_and_independent() {
    let (dir, path) = plate(LAYERED, "dxf-layer-undo");
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "name": "Outline"}));
    let depth = doc.undo_depth();
    let answer = command(
        &mut doc,
        import(&path, &["Outline", "Holes", "Notes"], [0.0, 0.0]),
    );
    // A shared name stays: the older sketch and the new one are both
    // Outline, told apart by their ids.
    assert_eq!(names(&doc), ["Outline", "Outline", "Holes", "Notes"]);
    let uids: Vec<Value> = answer["sketches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["uid"].clone())
        .collect();
    assert_eq!(uids, [json!("F2"), json!("F3"), json!("F4")]);
    assert_eq!(doc.undo_depth(), depth + 1);

    // One Undo takes the three away, one Redo brings them back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(names(&doc), ["Outline"]);
    assert_eq!(
        query(&doc, json!({"query": "document"}))["redo"],
        "Insert plate.dxf"
    );
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(names(&doc), ["Outline", "Outline", "Holes", "Notes"]);
    assert_eq!(curves(&sketch(&doc, &uids[0]), "line").len(), 4);

    // Each is edited on its own: a circle added to Notes leaves the
    // outline as it was; the outline deleted leaves the others.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": uids[2], "center": [100, 0],
               "diameter": 4}),
    );
    assert_eq!(curves(&sketch(&doc, &uids[2]), "circle").len(), 1);
    assert!(curves(&sketch(&doc, &uids[0]), "circle").is_empty());
    assert_eq!(curves(&sketch(&doc, &uids[1]), "circle").len(), 1);
    command(&mut doc, json!({"cmd": "delete_feature", "uid": uids[0]}));
    assert_eq!(names(&doc), ["Outline", "Holes", "Notes"]);
    assert_eq!(curves(&sketch(&doc, &uids[1]), "circle").len(), 1);
    assert_eq!(sketch(&doc, &uids[2])["texts"][0]["text"], "PLATE");

    // Saved and opened again: the layers' sketches with their geometry.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(names(&opened), ["Outline", "Holes", "Notes"]);
    let holes = sketch(&opened, &uids[1]);
    assert_eq!(
        curves(&holes, "circle")[0]["geometry"]["center"],
        json!([30.0, 20.0])
    );
    assert_eq!(sketch(&opened, &uids[2])["texts"][0]["text"], "PLATE");
    assert_eq!(curves(&sketch(&opened, &uids[2]), "circle").len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_blank_layer_gets_the_generated_name_and_layer_zero_its_own() {
    // An entity without a layer is on the reader's layer 0; one on a
    // layer of a blank name gets the ordinary sketch name.
    let text = LAYERED.replace(
        "0\nENDSEC\n0\nEOF\n",
        "0\nCIRCLE\n10\n0\n20\n0\n40\n1\n\
         0\nCIRCLE\n8\n\n10\n9\n20\n0\n40\n1\n0\nENDSEC\n0\nEOF\n",
    );
    let (dir, path) = plate(&text, "dxf-layer-names");
    let mut doc = Document::new(MockKernel::default());
    let used: Vec<String> = query(&doc, json!({"query": "dxf_info", "path": path}))["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap().to_owned())
        .collect();
    assert!(used.contains(&"0".to_owned()), "{used:?}");
    assert!(used.contains(&String::new()), "{used:?}");
    let answer = command(&mut doc, import(&path, &["0", "", "Outline"], [0.0, 0.0]));
    assert_eq!(
        made(&answer),
        [
            ("0".to_owned(), "0".to_owned(), 1, 0),
            (String::new(), "Sketch2".to_owned(), 1, 0),
            ("Outline".to_owned(), "Outline".to_owned(), 4, 0),
        ],
        "{answer}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_layer_that_fails_leaves_nothing_of_the_file() {
    // Layer Bad holds only a line without length, which a sketch leaves
    // out: nothing on it can go in.
    let text = LAYERED.replace(
        "0\nENDSEC\n0\nEOF\n",
        "0\nLINE\n8\nBad\n10\n5\n20\n5\n11\n5\n21\n5\n0\nENDSEC\n0\nEOF\n",
    );
    let (dir, path) = plate(&text, "dxf-layer-fails");
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "name": "Before"}));
    undo_a_step(&mut doc);
    // The sketches made before it go again: the design and Undo are as
    // before, and Redo offers the step the user had undone (mitcad#6786).
    let import = import(&path, &["Outline", "Notes", "Bad"], [0.0, 0.0]).to_string();
    let said = fails_and_leaves_redo(&mut doc, |doc| doc.command(&import));
    assert!(said.contains("Bad"), "{said}");
    assert!(said.contains("no sketch"), "{said}");
    assert_eq!(names(&doc), ["Before"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Cancelled in its first layer and in its second: the sketches go, though
/// the monitor that cancelled the command is still cancelled (mitcad#6786).
#[test]
fn an_import_of_layers_that_is_cancelled_leaves_redo() {
    let (dir, path) = plate(LAYERED, "dxf-layer-cancelled");
    let import = import(&path, &["Outline", "Notes"], [0.0, 0.0]).to_string();
    cancelled_leaves_redo(
        4,
        || Document::new(MockKernel::default()),
        |doc| doc.command(&import),
    );
    let _ = std::fs::remove_dir_all(&dir);
}
