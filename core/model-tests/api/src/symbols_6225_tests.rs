// SPDX-License-Identifier: MIT
//! The Symbol Library through the JSON commands (mitcad#6225): a symbol of
//! a sketch placed from My Library in another design's sketch, Model tab
//! and sheet; one of the Model tab placed in a sketch without its text;
//! both sizes beside views of two scales, in the view, the PDF and the DXF
//! file; the library's symbol replaced and the placed ones updated on
//! request; This Design's library saved, My Library's kept in its folder,
//! and copies, library files and refusals in words.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::sketch::EntityKind;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;
use mitcad_model_api::classes::{ApiClass, command_class_with};

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Doc, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} ran: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

fn undo_label(doc: &Doc) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A design with Sketch1 (F1), empty, and the drawing D1 in a unit
/// (`millimeters`, `inches`).
fn design(unit: &str) -> Doc {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": unit}),
    );
    doc
}

/// Adds entities to D1's model space; their handles.
fn add(doc: &mut Doc, entities: Value) -> Vec<Value> {
    command(
        doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": entities}),
    )["handles"]
        .as_array()
        .unwrap()
        .clone()
}

/// A drawing's text style Standard, which a text names by its handle.
fn text_style(doc: &Doc, drawing: &str) -> Value {
    let list = query(
        doc,
        json!({"query": "drafting_text_styles", "drawing": drawing}),
    );
    list["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Standard")
        .unwrap_or_else(|| panic!("no style Standard: {list}"))["handle"]
        .clone()
}

/// A line of Sketch1; its curve.
fn sketch_line(doc: &mut Doc, start: [f64; 2], end: [f64; 2]) -> String {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The ends of Sketch1's lines that are no construction, in micrometers,
/// sorted.
fn points(doc: &Doc) -> Vec<(i64, i64)> {
    let FeatureDef::Sketch(def) = &doc.feature(FeatureUid(1)).unwrap().def else {
        panic!("Sketch1");
    };
    let mut out: Vec<(i64, i64)> = def
        .entities
        .iter()
        .filter(|e| e.axis.is_none() && !e.construction && !e.is_point())
        .flat_map(|e| e.kind.points())
        .filter_map(|id| match def.entity(id)?.kind {
            EntityKind::Point { at } => Some((
                (at[0] * 1000.0).round() as i64,
                (at[1] * 1000.0).round() as i64,
            )),
            _ => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The horizontal lines a view of D1 draws, the length of each: of the
/// model space viewport `view` of the first sheet, or of its paper space.
fn drawn(doc: &Doc, view: Option<&Value>) -> Vec<f64> {
    let mut ask = json!({"query": "drafting_view", "drawing": "D1", "sheet": 0, "pixel": 0.001});
    match view {
        Some(view) => ask["view"] = view.clone(),
        None => ask["window"] = json!([[-1000, -1000], [1000, 1000]]),
    }
    let answer = query(doc, ask);
    answer["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["groups"].as_array().unwrap().clone())
        .flat_map(|g| g["lines"].as_array().cloned().unwrap_or_default())
        .map(|l| {
            let at = |i: usize| l[i].as_f64().unwrap();
            assert!(near(at(1), at(3)), "not level: {l}");
            (at(2) - at(0)).abs()
        })
        .collect()
}

/// A view of D1's model space on its first sheet.
fn add_view(doc: &mut Doc, scale: f64, at: [f64; 2]) {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "model_space",
                           "window": {"min": [-20.0, -20.0], "max": [220.0, 20.0]},
                           "scale": scale},
               "at": at}),
    );
}

fn view_ids(doc: &Doc) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].clone())
        .collect()
}

/// The lengths of the red lines of a PDF file, in millimeters.
fn red_lines(pdf: &str) -> Vec<f64> {
    let mut red = false;
    let mut at = [0.0, 0.0];
    let mut out = Vec::new();
    let mut last: Vec<f64> = Vec::new();
    for token in pdf.split_whitespace() {
        if let Ok(v) = token.parse::<f64>() {
            last.push(v);
            continue;
        }
        let n = last.len();
        match token {
            "RG" if n >= 3 => red = last[n - 3..] == [1.0, 0.0, 0.0],
            "Q" => red = false,
            "m" if n >= 2 => at = [last[n - 2], last[n - 1]],
            "l" if n >= 2 => {
                let to = [last[n - 2], last[n - 1]];
                if red {
                    out.push((to[0] - at[0]).hypot(to[1] - at[1]));
                }
                at = to;
            }
            _ => {}
        }
        last.clear();
    }
    out
}

/// My Library's folder is one for the process: the only test that writes
/// there.
#[test]
fn a_symbol_of_a_sketch_goes_from_my_library_into_another_design() {
    use mitcad_model::print_library::{set_user_library, user_library};
    struct Restore(Option<std::path::PathBuf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_user_library(self.0.take());
        }
    }
    let dir = unique_temp_dir("symbols-6225-my");
    let _restore = Restore(user_library());
    set_user_library(Some(dir.clone()));

    // An angle of two lines, 20 by 10, its base point at its corner.
    let mut doc = design("millimeters");
    let level = sketch_line(&mut doc, [10.0, 10.0], [30.0, 10.0]);
    let upright = sketch_line(&mut doc, [10.0, 10.0], [10.0, 20.0]);
    let before = points(&doc);
    let seen = query(
        &doc,
        json!({"query": "symbol_selection", "sketch": "F1", "items": [level, upright]}),
    );
    assert_eq!(seen["base"], json!([20.0, 15.0]), "its middle: {seen}");
    let step = undo_label(&doc);
    let made = command(
        &mut doc,
        json!({"cmd": "symbol.add", "library": "my", "name": "Angle 6225", "group": "Marks / Corners",
               "words": "bracket", "sketch": "F1", "items": [level, upright], "base": [10, 10]}),
    );
    assert_eq!(made["group"], "Marks/Corners", "{made}");
    assert_eq!(points(&doc), before, "what was drawn stays");
    assert_eq!(undo_label(&doc), step, "no step of the design");

    // Another design, in inches; the library read from its folder.
    let mut other = design("inches");
    let found = query(&other, json!({"query": "symbols", "text": "bracket"}));
    assert_eq!(found["symbols"][0]["name"], "Angle 6225", "{found}");
    assert_eq!(found["symbols"][0]["library"], "my");
    command(
        &mut other,
        json!({"cmd": "symbol.place", "symbol": "my:angle 6225", "sketch": "F1",
               "at": [100, 0], "angle": std::f64::consts::FRAC_PI_2}),
    );
    assert_eq!(undo_label(&other), "Add Symbol Angle 6225");
    assert_eq!(
        points(&other),
        [(90_000, 0), (100_000, 0), (100_000, 20_000)],
        "turned about its base point"
    );
    // On the Model tab in inches and on the sheet in millimeters.
    let on_model = command(
        &mut other,
        json!({"cmd": "symbol.place", "symbol": "my:Angle 6225", "drawing": "D1", "at": [1, 2]}),
    );
    let model = query(
        &other,
        json!({"query": "drafting_query", "drawing": "D1", "window": [[-9, -9], [9, 9]],
               "crossing": true}),
    );
    let reference = &model["entities"][0];
    assert_eq!(reference["handle"], on_model["handle"], "{model}");
    assert_eq!(reference["at"], json!([1.0, 2.0]), "{model}");
    let scale = reference["scale"][0].as_f64().unwrap();
    assert!(near(scale * 25.4, 1.0), "{reference}");
    command(
        &mut other,
        json!({"cmd": "symbol.place", "symbol": "my:Angle 6225", "drawing": "D1", "sheet": 0,
               "at": [100, 100]}),
    );

    // Replaced: refused without asking, then a new version; what is placed
    // stays until it is updated.
    let long = sketch_line(&mut doc, [0.0, 0.0], [40.0, 0.0]);
    let again = json!({"cmd": "symbol.add", "library": "my", "name": "angle 6225",
                       "sketch": "F1", "items": [long], "base": [0, 0]});
    let why = refused(&mut doc, again.clone());
    assert!(why.contains("already"), "{why}");
    let mut replace = again;
    replace["replace"] = json!(true);
    let made = command(&mut doc, replace);
    assert_eq!(
        (&made["version"], &made["replaced"]),
        (&json!(2), &json!(true))
    );
    assert_eq!(
        (&made["group"], &made["words"]),
        (&json!("Marks/Corners"), &json!("bracket")),
        "what was not given stays: {made}"
    );
    let placed = points(&other);
    let FeatureDef::Sketch(def) = &other.feature(FeatureUid(1)).unwrap().def else {
        panic!("Sketch1");
    };
    let instance = json!(def.blocks[0].id);
    let origin = query(
        &other,
        json!({"query": "symbol_origin", "sketch": "F1", "instances": [instance]}),
    );
    assert_eq!(origin["placed"][0]["version"], 1, "{origin}");
    assert_eq!(origin["placed"][0]["latest"], 2, "{origin}");
    let updated = command(
        &mut other,
        json!({"cmd": "symbol.update", "sketch": "F1", "instance": instance}),
    );
    assert_eq!(updated["updated"], true, "{updated}");
    assert_eq!(points(&other), [(100_000, 0), (100_000, 40_000)]);
    command(&mut other, json!({"cmd": "undo"}));
    assert_eq!(points(&other), placed);

    // Into This Design as a symbol of its own, and out of My Library.
    let id = made["id"].clone();
    let copied = command(
        &mut other,
        json!({"cmd": "symbol.copy", "from": "my", "ids": [id], "to": "design"}),
    );
    assert_eq!(copied["added"], 1, "{copied}");
    assert_ne!(json!(other.symbols()[0].id), id);
    command(
        &mut other,
        json!({"cmd": "symbol.delete", "library": "my", "ids": [id]}),
    );
    let left = query(&other, json!({"query": "symbols", "libraries": ["my"]}));
    assert_eq!(left["found"], 0, "{left}");
}

#[test]
fn a_symbol_of_the_model_tab_goes_into_a_sketch_without_its_text() {
    let mut doc = design("inches");
    let style = text_style(&doc, "D1");
    let handles = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [1, 0]},
               {"type": "TEXT", "at": [0, 1], "height": 0.2, "text": "M1",
                "style": style}]),
    );
    command(
        &mut doc,
        json!({"cmd": "symbol.add", "name": "Motor 6225", "drawing": "D1", "handles": handles,
               "base": [1, 0]}),
    );
    assert_eq!(undo_label(&doc), "Export Motor 6225 as Symbol");
    let picture = query(
        &doc,
        json!({"query": "symbol_picture", "symbol": "design:Motor 6225", "sketch": true}),
    );
    assert_eq!(picture["left_out"], 1, "{picture}");
    assert_eq!(picture["outline"].as_array().unwrap().len(), 1);
    let placed = command(
        &mut doc,
        json!({"cmd": "symbol.place", "symbol": "Motor 6225", "sketch": "F1", "at": [50, 5]}),
    );
    assert_eq!(placed["left_out"], 1, "{placed}");
    assert_eq!(points(&doc), [(24_600, 5_000), (50_000, 5_000)]);

    // Saved with the design; the block still knows its symbol.
    let path = unique_temp_dir("symbols-6225-save").join("symbols.mitcad");
    doc.save_file(&path, FileFormat::Single).unwrap();
    let mut again = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(again.symbols(), doc.symbols());
    let label = undo_label(&again);
    command(
        &mut again,
        json!({"cmd": "symbol.place", "symbol": "Motor 6225", "sketch": "F1", "at": [0, 0]}),
    );
    assert_ne!(undo_label(&again), label);
    assert_eq!(again.sketch_blocks().len(), 1, "the block it has");
}

#[test]
fn both_sizes_beside_a_view_at_1_10_and_at_1_1_on_screen_in_pdf_and_in_dxf() {
    let dir = unique_temp_dir("symbols-6225-sizes");
    let mut doc = design("millimeters");
    let line = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [20, 0], "color": 1}]),
    );
    for (name, size) in [("True 6225", "true"), ("Paper 6225", "paper")] {
        command(
            &mut doc,
            json!({"cmd": "symbol.add", "name": name, "size": size, "drawing": "D1",
                   "handles": line, "base": [0, 0]}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "drafting_erase", "drawing": "D1", "handles": line}),
    );
    for (name, y) in [("True 6225", 0), ("Paper 6225", 10)] {
        command(
            &mut doc,
            json!({"cmd": "symbol.place", "symbol": name, "drawing": "D1", "at": [0, y]}),
        );
    }
    // One view there before the paper symbol's scale was asked, one after.
    add_view(&mut doc, 0.1, [100.0, 150.0]);
    add_view(&mut doc, 1.0, [270.0, 80.0]);
    let on_paper = |doc: &Doc| {
        for (view, scale) in view_ids(doc).iter().zip([0.1, 1.0]) {
            let mut lengths: Vec<f64> = drawn(doc, Some(view)).iter().map(|l| l * scale).collect();
            lengths.sort_by(f64::total_cmp);
            assert_eq!(lengths.len(), 2, "1:{}", 1.0 / scale);
            assert!(near(lengths[0], 20.0 * scale), "true size: {lengths:?}");
            assert!(near(lengths[1], 20.0), "paper size: {lengths:?}");
        }
    };
    on_paper(&doc);

    // On the sheet beside each view: True Size at the view's scale.
    for (name, at, expected) in [
        ("True 6225", [100, 150], 0.1),
        ("True 6225", [270, 80], 1.0),
        ("Paper 6225", [100, 140], 1.0),
    ] {
        let placed = command(
            &mut doc,
            json!({"cmd": "symbol.place", "symbol": name, "drawing": "D1", "sheet": 0, "at": at}),
        );
        assert_eq!(placed["view_scale"], expected, "{placed}");
    }
    let mut paper = drawn(&doc, None);
    paper.sort_by(f64::total_cmp);
    assert_eq!(paper.len(), 3, "{paper:?}");
    for (got, wanted) in paper.iter().zip([2.0, 20.0, 20.0]) {
        assert!(near(*got, wanted), "{paper:?}");
    }

    // The PDF file: the same lines, the views' and the sheet's.
    let pdf = dir.join("sizes.pdf");
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": pdf.to_str().unwrap()}),
    );
    let mut lengths = red_lines(&String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()));
    lengths.sort_by(f64::total_cmp);
    assert_eq!(lengths.len(), 7, "{lengths:?}");
    for (got, wanted) in lengths.iter().zip([2.0, 2.0, 20.0, 20.0, 20.0, 20.0, 20.0]) {
        assert!((got - wanted).abs() < 1e-3, "{lengths:?}");
    }

    // The DXF file, read back.
    let dxf = dir.join("sizes.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": dxf.to_str().unwrap()}),
    );
    let mut back = Document::new(MockKernel::default());
    command(
        &mut back,
        json!({"cmd": "drafting_import_dxf", "path": dxf.to_str().unwrap()}),
    );
    on_paper(&back);
}

#[test]
fn a_replaced_symbol_changes_a_drawing_on_request_in_one_undo_step() {
    let mut doc = design("millimeters");
    let short = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [10, 0]}]),
    );
    let symbol = |handles: &[Value], replace: bool| {
        json!({"cmd": "symbol.add", "name": "Bar 6225", "drawing": "D1", "handles": handles,
               "base": [0, 0], "replace": replace})
    };
    command(&mut doc, symbol(&short, false));
    let mut placed = Vec::new();
    for x in [100, 200] {
        placed.push(
            command(
                &mut doc,
                json!({"cmd": "symbol.place", "symbol": "Bar 6225", "drawing": "D1", "at": [x, 0]}),
            )["handle"]
                .clone(),
        );
    }
    // Whether the reference at 100 reaches 129: of the new form.
    let reaches = |doc: &Doc| {
        let e = query(
            doc,
            json!({"query": "drafting_pick", "drawing": "D1", "at": [129, 0], "tolerance": 0.01}),
        )["entity"]
            .clone();
        e["handle"] == placed[0]
    };
    let long = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [30, 0]}]),
    );
    command(&mut doc, symbol(&long, true));
    assert_eq!(undo_label(&doc), "Replace the symbol Bar 6225");
    assert!(!reaches(&doc), "the placed one is as it was");
    // One placed now is of the new form, beside the old.
    command(
        &mut doc,
        json!({"cmd": "symbol.place", "symbol": "Bar 6225", "drawing": "D1", "at": [300, 0]}),
    );
    let blocks = |doc: &Doc| {
        query(doc, json!({"query": "drafting_blocks", "drawing": "D1"}))["blocks"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(blocks(&doc), 2);
    command(&mut doc, json!({"cmd": "undo"}));

    let updated = command(
        &mut doc,
        json!({"cmd": "symbol.update", "drawing": "D1", "handle": placed[1]}),
    );
    assert_eq!(updated["updated"], true, "{updated}");
    assert_eq!(undo_label(&doc), "Update Bar 6225 from Library");
    assert!(reaches(&doc), "every one of the block");
    let again = command(
        &mut doc,
        json!({"cmd": "symbol.update", "drawing": "D1", "handle": placed[0]}),
    );
    assert_eq!(again["updated"], false);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!reaches(&doc));
    let why = refused(
        &mut doc,
        json!({"cmd": "symbol.update", "drawing": "D1", "handle": long[0]}),
    );
    assert_eq!(why, "Select a symbol placed from a library.");
}

#[test]
fn a_replaced_symbol_keeps_the_group_words_and_size_not_given() {
    let mut doc = design("millimeters");
    let line = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [10, 0]}]),
    );
    let mut symbol = json!({"cmd": "symbol.add", "name": "Mark 6225", "drawing": "D1",
                            "handles": line, "base": [0, 0], "group": "Marks/Plates",
                            "words": "sign", "size": "paper"});
    command(&mut doc, symbol.clone());
    let fields = symbol.as_object_mut().unwrap();
    for given in ["group", "words", "size"] {
        fields.remove(given);
    }
    // The name in another case and with a space, as it may be typed.
    symbol["name"] = json!(" mark 6225");
    symbol["replace"] = json!(true);
    let label = |made: &Value| json!([made["group"], made["words"], made["size"]]);
    let made = command(&mut doc, symbol.clone());
    assert_eq!(label(&made), json!(["Marks/Plates", "sign", "paper"]));
    // Given ones are as given, empty ones too.
    symbol["group"] = json!("");
    symbol["words"] = json!("");
    symbol["size"] = json!("true");
    let made = command(&mut doc, symbol);
    assert_eq!(label(&made), json!(["", "", "true"]));
    assert_eq!(made["version"], 3, "{made}");
}

#[test]
fn a_block_alone_gives_its_block_from_a_drawing_and_from_a_sketch() {
    let mut doc = design("millimeters");
    // A sketch's block, its instance turned a quarter.
    let level = sketch_line(&mut doc, [0.0, 0.0], [20.0, 0.0]);
    let made = command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [level], "name": "Rail",
               "base": [20, 0], "angle": std::f64::consts::FRAC_PI_2}),
    );
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    let instance = &sketch["blocks"][0];
    assert_eq!(instance["id"], made["instance"], "{sketch}");
    let items = instance["entities"].clone();
    let seen = query(
        &doc,
        json!({"query": "symbol_selection", "sketch": "F1", "items": items}),
    );
    assert_eq!(seen["name"], "Rail", "{seen}");
    assert_eq!(seen["base"], json!([20.0, 0.0]), "{seen}");
    command(
        &mut doc,
        json!({"cmd": "symbol.add", "name": "Rail", "sketch": "F1", "items": items}),
    );
    command(
        &mut doc,
        json!({"cmd": "symbol.place", "symbol": "Rail", "sketch": "F1", "at": [100, 100]}),
    );
    // In the block's own directions: its line goes up from its base point.
    assert_eq!(
        points(&doc),
        [(0, 0), (20_000, 0), (100_000, 100_000), (100_000, 120_000)]
    );
    let form = doc.symbols()[0].sketch.as_ref().unwrap().blocks.clone();
    assert_eq!(form.as_array().unwrap().len(), 1, "no block in a block");
    let drawn = query(&doc, json!({"query": "symbol_picture", "symbol": "Rail"}));
    let line = &drawn["draw"]["lines"][0];
    assert!(
        near(line[0].as_f64().unwrap(), line[2].as_f64().unwrap()),
        "{drawn}"
    );
}

#[test]
fn a_library_is_one_file_and_names_are_kept_apart() {
    let dir = unique_temp_dir("symbols-6225-file");
    let path = dir.join("marks.mitcad-symbols");
    let mut doc = design("millimeters");
    let line = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [10, 0]}]),
    );
    for name in ["One", "Two"] {
        command(
            &mut doc,
            json!({"cmd": "symbol.add", "name": name, "group": "Marks", "drawing": "D1",
                   "handles": line}),
        );
    }
    let written = command(
        &mut doc,
        json!({"cmd": "symbol.export", "library": "design", "path": path.to_str().unwrap()}),
    );
    assert_eq!(written["exported"], 2);

    let ids: Vec<String> = doc.symbols().iter().map(|s| s.id.clone()).collect();
    let taken = refused(
        &mut doc,
        json!({"cmd": "symbol.edit", "library": "design", "ids": [ids[0]], "name": "two"}),
    );
    assert!(taken.contains("already"), "{taken}");
    command(
        &mut doc,
        json!({"cmd": "symbol.edit", "library": "design", "ids": [ids[0]], "name": "Three",
               "words": "dash"}),
    );
    let import =
        json!({"cmd": "symbol.import", "library": "design", "path": path.to_str().unwrap()});
    let plan = query(
        &doc,
        json!({"query": "symbol_import", "library": "design", "path": path.to_str().unwrap()}),
    );
    assert_eq!(plan, json!({"count": 2, "clashes": ["Two"]}));
    assert!(refused(&mut doc, import.clone()).contains("already"));
    let mut keep = import.clone();
    keep["clash"] = json!("keep_both");
    assert_eq!(command(&mut doc, keep)["added"], 2);
    let names: Vec<&str> = doc.symbols().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Three", "Two", "One", "Two (2)"]);
    let mut skip = import;
    skip["clash"] = json!("skip");
    assert_eq!(command(&mut doc, skip)["skipped"], 2);
    // Replaced by what they are already: no new version, so that nothing
    // placed is offered an update.
    let mut same = json!({"cmd": "symbol.import", "library": "design",
                          "path": path.to_str().unwrap()});
    same["clash"] = json!("replace");
    assert_eq!(command(&mut doc, same)["replaced"], 2);
    let versions: Vec<u32> = doc.symbols().iter().map(|s| s.version).collect();
    assert_eq!(versions, [1, 1, 1, 1]);

    // Read only, and what is no library.
    let mitcad = json!({"cmd": "symbol.delete", "library": "mitcad", "ids": ["el-lamp"]});
    assert!(refused(&mut doc, mitcad).contains("read only"));
    std::fs::write(&path, "{}").unwrap();
    let why = refused(
        &mut doc,
        json!({"cmd": "symbol.import", "library": "design", "path": path.to_str().unwrap()}),
    );
    assert!(!why.contains("marks"), "no path: {why}");

    // A file named by a path is no external client's.
    for (cmd, class) in [
        ("symbol.place", ApiClass::Model),
        ("symbol.add", ApiClass::Model),
        ("symbol.import", ApiClass::FileIo),
        ("symbol.export", ApiClass::FileIo),
    ] {
        assert_eq!(
            command_class_with(&json!({"cmd": cmd})),
            Some(class),
            "{cmd}"
        );
    }
}

#[test]
fn the_command_line_places_mitcad_symbols_beside_a_view() {
    let mut doc = design("millimeters");
    add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [40, 0]}]),
    );
    add_view(&mut doc, 0.1, [100.0, 150.0]);
    let line = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 5], "end": [40, 5]}]),
    );
    command(
        &mut doc,
        json!({"cmd": "symbol.add", "name": "Dash 6225", "drawing": "D1", "handles": line,
               "base": [0, 5]}),
    );
    let mut give = |text: &str| {
        command(
            &mut doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1", "sheet": 0,
                   "input": {"input": "text", "text": text}}),
        )
    };
    give("sy");
    give("design:Dash 6225");
    let placed = give("100,150");
    assert!(
        placed.to_string().contains("scale of the view beside it"),
        "{placed}"
    );
    // The angle typed turns the next.
    give("90");
    give("200,150");
    give("");
    assert_eq!(
        undo_label(&doc).as_str().unwrap().split(" in ").next(),
        Some("Add Symbol")
    );
    let all = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [420, 297]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(all.len(), 2, "{all:?}");
    for e in &all {
        assert!(near(e["scale"][0].as_f64().unwrap(), 0.1), "{e}");
    }
}

/// A contact sheet of each group of the MitCad set (its Done when): every
/// symbol placed on a sheet with its name under it, the sheets written as
/// SVG files, `symbols-<group>.svg`, into the folder of the look pictures
/// (`MITCAD_TEST_LOOK_DIR`) when a run asks for them.
#[test]
fn every_group_of_the_mitcad_set_makes_a_contact_sheet() {
    const COLUMNS: usize = 5;
    let dir = std::env::var_os("MITCAD_TEST_LOOK_DIR").map_or_else(
        || unique_temp_dir("symbols-6225-sheets"),
        std::path::PathBuf::from,
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let answer = query(
        &doc,
        json!({"query": "symbols", "libraries": ["mitcad"], "used": []}),
    );
    let symbols = answer["symbols"].as_array().unwrap();
    assert_eq!(symbols.len(), 64);
    let mut placed = 0;
    let groups = answer["libraries"][0]["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 13, "{groups:?}");
    for (index, group) in groups.iter().enumerate() {
        let drawing = format!("D{}", index + 1);
        command(&mut doc, json!({"cmd": "add_drawing", "size": "A4"}));
        let style = text_style(&doc, &drawing);
        let mut names = Vec::new();
        let of_group = symbols.iter().filter(|s| s["group"] == *group);
        for (i, symbol) in of_group.enumerate() {
            let x = 40.0 + 54.0 * (i % COLUMNS) as f64;
            let y = 185.0 - 45.0 * (i / COLUMNS) as f64;
            let key = format!("mitcad:{}", symbol["id"].as_str().unwrap());
            let made = command(
                &mut doc,
                json!({"cmd": "symbol.place", "symbol": key, "drawing": drawing, "sheet": 0,
                       "at": [x, y]}),
            );
            assert_eq!(made["view_scale"], 1.0, "{made}");
            names.push(
                json!({"type": "TEXT", "at": [x - 20.0, y - 27.0], "height": 2.5,
                       "text": symbol["name"], "style": style}),
            );
            placed += 1;
        }
        assert!(!names.is_empty() && names.len() <= 20, "{group}");
        command(
            &mut doc,
            json!({"cmd": "drafting_add", "drawing": drawing, "sheet": 0, "entities": names}),
        );
        let file: String = group
            .as_str()
            .unwrap()
            .to_lowercase()
            .replace(['/', ' '], "-");
        let path = dir.join(format!("symbols-{file}.svg"));
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": drawing, "format": "svg",
                   "path": path.to_str().unwrap()}),
        );
        let svg = std::fs::read_to_string(&path).unwrap();
        assert!(svg.contains("<svg"), "{group}");
    }
    assert_eq!(placed, 64);
}
