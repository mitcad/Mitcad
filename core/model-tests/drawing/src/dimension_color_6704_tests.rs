// SPDX-License-Identifier: MIT
//! New Dimension Color (mitcad#6704, GitHub #1928): a drawing's
//! `dimension_color`, set and cleared by `edit_drawing` as one undo step
//! each, is the color every dimension added without its own takes, on a
//! view and of what is drawn on the sheet; one added with a color, one there
//! before and every annotation that is no dimension keep theirs; exported
//! as a color set by hand; kept in the file and, by Save as Template…, in a
//! sheet template, whose new drawings start with it; nothing written where
//! it is not set.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::testing::MockKernel;

use super::annotation_color_tests::{
    added, annotation, ballooned, called_out, command, drawn_color, drawn_text_color, export,
    group_of, own_folder, plate, query, refused, undo_depth, undo_label,
};

/// The drawing's setting as the `drawing` query answers it.
fn setting(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["dimension_color"].clone()
}

/// The setting changed to `color`, checked to be one undo step.
fn set_default(doc: &mut Document<MockKernel>, color: Value) {
    let depth = undo_depth(doc);
    command(
        doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "dimension_color": color}),
    );
    assert_eq!(undo_depth(doc), depth + 1, "one step");
    assert_eq!(undo_label(doc), "Edit Drawing1");
    assert_eq!(setting(doc), color);
}

/// An annotation added to Drawing1 with these fields; its id.
fn add(doc: &mut Document<MockKernel>, fields: Value) -> u64 {
    let mut c = json!({"cmd": "add_drawing_annotation", "drawing": "D1"});
    for (key, value) in fields.as_object().unwrap() {
        c[key] = value.clone();
    }
    added(&command(doc, c))
}

/// The design's drawings as its file keeps them.
fn drawings(doc: &Document<MockKernel>) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["drawings"].clone()
}

/// The annotation is stored and drawn in Auto.
fn is_auto(doc: &Document<MockKernel>, id: u64, what: &str) {
    let entry = annotation(doc, id);
    assert!(entry.get("color").is_none(), "{what}: {entry}");
    assert_eq!(drawn_color(doc, id), None, "{what}");
}

#[test]
fn the_setting_is_set_and_cleared_as_one_step_each() {
    let (mut doc, _) = plate();
    assert_eq!(setting(&doc), Value::Null);
    let before = drawings(&doc);
    assert!(before[0].get("defaults").is_none(), "{before}");

    set_default(&mut doc, json!("blue"));
    let file = drawings(&doc);
    assert_eq!(file[0]["defaults"], json!({"dimension_color": "blue"}));
    // The dimensions there keep their color.
    for id in 1..=4 {
        is_auto(&doc, id, "there before");
    }
    // Saved and opened again.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(setting(&loaded), "blue");

    // An unknown color refused in words, nothing changed.
    let depth = undo_depth(&doc);
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "dimension_color": "purple"}),
    );
    assert!(error.contains("purple"), "{error}");
    assert_eq!(undo_depth(&doc), depth);
    assert_eq!(setting(&doc), "blue");

    // Another setting leaves it alone; undone and cleared, the file is as
    // it was.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "decimals": 2}),
    );
    assert_eq!(setting(&doc), "blue");
    command(&mut doc, json!({"cmd": "undo"}));
    set_default(&mut doc, Value::Null);
    assert_eq!(drawings(&doc), before);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(setting(&doc), "blue");
}

#[test]
fn every_kind_of_new_dimension_takes_it_unless_it_has_its_own() {
    let (mut doc, names) = plate();
    // The front's bottom edge, for an angle with its left side.
    doc.kernel().edge_curves.borrow_mut().insert(
        names[3].clone(),
        CurveGeometry::Line {
            start: [0.0, 0.0, 0.0],
            end: [40.0, 0.0, 0.0],
        },
    );
    let pick = |i: usize| json!({"body": "F2.b0", "edge": names[i]});
    let start = |i: usize| json!({"body": "F2.b0", "edge": names[i], "point": "start"});
    let dimensions = [
        json!({"view": 1, "type": "linear", "picks": [pick(0), pick(1)], "at": [100, 80]}),
        json!({"view": 1, "type": "angle", "picks": [pick(0), pick(3)], "at": [90, 120]}),
        json!({"view": 2, "type": "radius", "picks": [pick(2)]}),
        json!({"view": 2, "type": "diameter", "picks": [pick(2)]}),
        json!({"view": 1, "type": "ordinate", "along": "horizontal",
               "picks": [start(0), start(1)], "at": [120, 90]}),
    ];

    // Without the setting: Auto, as before.
    for fields in &dimensions {
        let id = add(&mut doc, fields.clone());
        is_auto(&doc, id, fields["type"].as_str().unwrap());
        command(&mut doc, json!({"cmd": "undo"}));
    }

    set_default(&mut doc, json!("blue"));
    let mut blue = Vec::new();
    for fields in &dimensions {
        let kind = fields["type"].as_str().unwrap();
        let id = add(&mut doc, fields.clone());
        let entry = annotation(&doc, id);
        assert_eq!(entry["type"], kind, "{entry}");
        assert_eq!(entry["broken"], false, "{entry}");
        assert_eq!(entry["color"], "blue", "{entry}");
        // Same as Color: its text, lines, extension lines and arrows are
        // one group in the one color.
        assert!(entry.get("text_color").is_none(), "{entry}");
        assert_eq!(drawn_color(&doc, id).as_deref(), Some("#0000ff"), "{kind}");
        assert_eq!(drawn_text_color(&doc, id), None, "{kind}");
        blue.push(id);

        // One added with a color keeps it, Auto (`null`) too.
        let mut own = fields.clone();
        own["color"] = json!("red");
        let id = add(&mut doc, own.clone());
        assert_eq!(annotation(&doc, id)["color"], "red", "{kind}");
        own["color"] = Value::Null;
        let id = add(&mut doc, own);
        is_auto(&doc, id, kind);
    }
    let group = group_of(&doc, blue[0]);
    let items = group["items"].as_array().unwrap();
    for part in ["line", "fill", "text"] {
        assert!(
            items.iter().any(|i| i.get(part).is_some()),
            "{part}: {group}"
        );
    }

    // A chain's dimensions, all of them.
    let series = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "series": "chain", "along": "horizontal", "at": [100, 70],
               "picks": [start(0), start(1), start(0)]}),
    );
    let series = series["annotations"].as_array().unwrap().clone();
    assert_eq!(series.len(), 2, "{series:?}");
    for id in series {
        assert_eq!(annotation(&doc, id.as_u64().unwrap())["color"], "blue");
    }

    // The setting changed: the dimensions there keep theirs.
    set_default(&mut doc, json!("green"));
    for id in &blue {
        assert_eq!(annotation(&doc, *id)["color"], "blue", "{id}");
    }
    // Their own Color as on any dimension, Auto included.
    for (color, drawn) in [(json!("red"), Some("#ff0000")), (Value::Null, None)] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": blue[0],
                   "color": color}),
        );
        assert_eq!(drawn_color(&doc, blue[0]).as_deref(), drawn);
    }
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, blue[0])["color"], "blue");

    // Saved and opened again.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn other_annotations_stay_auto() {
    let (mut doc, names) = plate();
    // The plate's own center mark, added again below.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": 4}),
    );
    set_default(&mut doc, json!("blue"));
    let pick = |i: usize| json!({"body": "F2.b0", "edge": names[i]});
    for fields in [
        json!({"view": 1, "type": "note", "picks": [pick(0)], "text": "DEBURR"}),
        json!({"view": 1, "type": "datum", "picks": [pick(1)]}),
        json!({"view": 1, "type": "finish", "picks": [pick(0)],
               "finish": {"process": "removal", "text": "Ra 1.6"}}),
        json!({"view": 2, "type": "center_mark", "picks": [pick(2)]}),
        json!({"sheet": 0, "type": "text", "at": [20, 30], "text": "Break sharp edges"}),
        json!({"sheet": 0, "type": "custom_table", "at": [250, 100]}),
    ] {
        let id = add(&mut doc, fields.clone());
        is_auto(&doc, id, fields["type"].as_str().unwrap());
    }
    // A note and a text take one given; a line drawn on the sheet none.
    for fields in [
        json!({"view": 1, "type": "note", "picks": [pick(0)], "text": "SEE A", "color": "red"}),
        json!({"sheet": 0, "type": "text", "at": [20, 50], "text": "NOTES", "color": "red"}),
    ] {
        let id = add(&mut doc, fields);
        assert_eq!(annotation(&doc, id)["color"], "red");
    }
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "line",
               "points": [[20, 20], [60, 20]], "color": "red"}),
    );
    assert!(error.contains("keeps the sheet's ink"), "{error}");

    // A hole callout.
    let mut doc = called_out();
    set_default(&mut doc, json!("blue"));
    let callout = add(
        &mut doc,
        json!({"view": 1, "type": "hole_callout", "at": [185, 120],
               "picks": [{"body": "F2.b0", "face": "F3:hole0.wall"}]}),
    );
    is_auto(&doc, callout, "hole callout");

    // A balloon, added again with the setting on.
    let mut doc = ballooned();
    let picks = annotation(&doc, 2)["picks"].clone();
    set_default(&mut doc, json!("blue"));
    let balloon = add(
        &mut doc,
        json!({"view": 1, "type": "balloon", "picks": picks}),
    );
    is_auto(&doc, balloon, "balloon");
}

/// A drawing made with `template`, a rectangle drawn on its sheet: the
/// rectangle's first side.
fn drawn_on(template: &Value) -> (Document<MockKernel>, u64) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "template": template}),
    );
    let side = add(
        &mut doc,
        json!({"sheet": 0, "type": "rectangle", "points": [[40, 100], [80, 120]]}),
    );
    (doc, side)
}

/// The length of a drawn side.
fn side_length(side: u64) -> Value {
    json!({"sheet": 0, "type": "dimension", "picks": [{"item": side}], "at": [60, 90]})
}

#[test]
fn a_dimension_of_what_is_drawn_on_the_sheet_takes_it() {
    let (mut doc, side) = drawn_on(&json!("iso"));
    let plain = add(&mut doc, side_length(side));
    is_auto(&doc, plain, "no setting");
    set_default(&mut doc, json!("magenta"));
    let id = add(&mut doc, side_length(side));
    assert_eq!(annotation(&doc, id)["type"], "linear");
    assert_eq!(annotation(&doc, id)["color"], "magenta");
    assert_eq!(drawn_color(&doc, id).as_deref(), Some("#ff00ff"));
    let mut own = side_length(side);
    own["color"] = Value::Null;
    let id = add(&mut doc, own);
    is_auto(&doc, id, "Auto given");
    let note = add(
        &mut doc,
        json!({"sheet": 0, "type": "note", "picks": [{"item": side}], "text": "CHECK",
               "at": [30, 80]}),
    );
    is_auto(&doc, note, "a note there");
}

#[test]
fn it_is_exported_as_a_color_set_by_hand() {
    let dir = own_folder("dimension-color");
    // The same dimension, blue by the setting and by its own Color.
    let made = |by_setting: bool| {
        let (mut doc, names) = plate();
        if by_setting {
            set_default(&mut doc, json!("blue"));
        }
        let id = add(
            &mut doc,
            json!({"view": 1, "type": "linear", "at": [100, 80],
                   "picks": [{"body": "F2.b0", "edge": names[0]},
                             {"body": "F2.b0", "edge": names[1]}]}),
        );
        if !by_setting {
            command(
                &mut doc,
                json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                       "color": "blue"}),
            );
        }
        let name = if by_setting { "setting" } else { "hand" };
        let svg = export(&mut doc, &dir, &format!("{name}.svg"));
        let pdf = export(&mut doc, &dir, &format!("{name}.pdf"));
        let dxf = export(&mut doc, &dir, &format!("{name}.dxf"));
        let dwg = export(&mut doc, &dir, &format!("{name}.dwg"));
        (
            std::fs::read_to_string(svg).unwrap(),
            std::fs::read(pdf).unwrap(),
            mitcad_dxf::read_file(dxf).unwrap(),
            mitcad_dwg::flat::drawing(&mitcad_dwg::read(&std::fs::read(dwg).unwrap()).unwrap()),
        )
    };
    let (svg, pdf, dxf, dwg) = made(true);
    let (hand_svg, hand_pdf, hand_dxf, hand_dwg) = made(false);
    // The SVG, which the print prints too.
    assert!(svg.contains(r##"stroke="#0000ff""##));
    assert_eq!(svg, hand_svg);
    for bytes in [&pdf, &hand_pdf] {
        let text = String::from_utf8_lossy(bytes);
        let at = text.find("0 0 1 RG 0 0 1 rg").expect("the blue ink");
        assert!(text[at..].contains("(40) Tj"), "its text after it");
    }
    for name in ["DIMENSION_BLUE_THIN", "DIMENSION_BLUE_TEXT"] {
        assert_eq!(dxf.layer(name).map(|l| l.color), Some(5), "{name}");
        assert_eq!(dwg.layer(name).map(|l| l.color), Some(5), "{name}");
    }
    assert_eq!(dxf.layers, hand_dxf.layers);
    assert_eq!(dxf.entities, hand_dxf.entities);
    assert_eq!(dwg.layers, hand_dwg.layers);
    assert_eq!(dwg.entities, hand_dwg.entities);
    std::fs::remove_dir_all(&dir).ok();
}

/// Save as Template… of Drawing1's sheet to the project's library: the
/// file, and the template as Create Drawing gives it to the model.
fn saved_template(
    doc: &mut Document<MockKernel>,
    project: &std::path::Path,
    name: &str,
) -> (Value, Value) {
    let folder = project.to_string_lossy().into_owned();
    let saved = command(
        doc,
        json!({"cmd": "save_drawing_template", "drawing": "D1", "library": "project",
               "project": folder, "name": name}),
    );
    let path = saved["path"].as_str().unwrap();
    let file = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let listed = query(
        doc,
        json!({"query": "drawing_templates", "project": folder}),
    );
    let templates = listed["templates"].as_array().unwrap();
    // The built-in ones carry none.
    for t in templates.iter().filter(|t| t["library"] == "builtin") {
        assert!(t.get("dimension_color").is_none(), "{t}");
    }
    let mut ours = templates
        .iter()
        .find(|t| t["choice"] == saved["choice"])
        .unwrap_or_else(|| panic!("not listed: {listed}"))
        .clone();
    ours.as_object_mut().unwrap().remove("choice");
    (file, ours)
}

#[test]
fn a_sheet_template_carries_it_to_new_drawings() {
    let project = own_folder("dimension-color-project");
    let (mut doc, _) = drawn_on(&json!("iso"));
    // Not set: the template has none, and neither has a drawing made with
    // it.
    let (file, plain) = saved_template(&mut doc, &project, "Plain");
    assert!(file.get("dimension_color").is_none(), "{file}");
    let (mut made, side) = drawn_on(&plain);
    assert_eq!(setting(&made), Value::Null);
    let id = add(&mut made, side_length(side));
    is_auto(&made, id, "a template without it");

    // Set: a drawing made with the template starts with it.
    set_default(&mut doc, json!("blue"));
    let (file, ours) = saved_template(&mut doc, &project, "Blue Dimensions");
    assert_eq!(file["dimension_color"], "blue", "{file}");
    let (mut made, side) = drawn_on(&ours);
    assert_eq!(setting(&made), "blue");
    let id = add(&mut made, side_length(side));
    assert_eq!(annotation(&made, id)["color"], "blue");
    assert_eq!(drawn_color(&made, id).as_deref(), Some("#0000ff"));
    // Saved and opened again, the sheet's copy of the template with it.
    let saved = made.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // What the command gives wins over the template's, none too.
    for given in [json!("red"), Value::Null] {
        let mut other = Document::new(MockKernel::default());
        command(
            &mut other,
            json!({"cmd": "add_drawing", "template": ours, "dimension_color": given}),
        );
        assert_eq!(setting(&other), given);
    }

    // Cleared in the drawing made with it and saved again: none.
    set_default(&mut made, Value::Null);
    let (file, _) = saved_template(&mut made, &project, "Cleared");
    assert!(file.get("dimension_color").is_none(), "{file}");
    std::fs::remove_dir_all(&project).ok();
}
