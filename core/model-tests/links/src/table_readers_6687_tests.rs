// SPDX-License-Identifier: MIT
//! Formulas kept beside the parameters that look values up in a table of
//! the design (mitcad#6687), with the mock kernel: an Equation Curve of a
//! sketch, a 3D Equation Curve and an option of a linked design follow the
//! rename of the table and of its column, each in the rename's undo step;
//! and a table, or a column, that only a binding, a purchased item, the
//! form, the formula of a name, an Equation Curve or a linked design's
//! option reads is not deleted, the refusal naming its user in words.
//!
//! The linked design is the drawer slide of `link_tree_options_tests`: its
//! option Pituus (350 mm or 450 mm) sets the travel (300 mm or 400 mm).

use serde_json::{Value, json};

use mitcad_model::features::intersection_curve::curve_polyline;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

use crate::link_tree_options_tests::{insert, listed, saved, travel};

/// The region of a sketch's first rectangle, and a side face of the block
/// extruded from it.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const SIDE: &str = "F2:side(c1[c4,c2])";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} was taken: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

/// What the curves and the option have typed: the sketch curve's formula
/// and end, the 3D curve's formula and end, the option.
fn typed(doc: &Document<MockKernel>, linked: ComponentUid) -> [Value; 5] {
    let sketch = query(doc, json!({"query": "sketch", "uid": "F1"}));
    let curve = &sketch["equations"][0];
    let feature = query(doc, json!({"query": "feature", "uid": "F2"}));
    let def = &feature["def"];
    [
        curve["y"].clone(),
        curve["end"].clone(),
        def["y"].clone(),
        def["end"].clone(),
        listed(doc, linked)["link_options"]["parameters"]["Pituus"].clone(),
    ]
}

/// [`typed`] with the column of the table named so.
fn reading(column: &str) -> [Value; 5] {
    [
        json!(format!("INDEX({column}; 1) * x^2 / 100")),
        json!(format!("INDEX({column}; 1) / 2")),
        json!(format!("INDEX({column}; 1) * t")),
        json!(format!("INDEX({column}; 1) / 10 mm")),
        json!(format!("Length = INDEX({column}; 1) * 10 + 150 mm")),
    ]
}

/// Evaluated anew, the sketch's curve ends at (10, 20), the 3D one at (2,
/// 40, 4), and the slide is 350 mm long, all without a word.
fn assert_works(doc: &mut Document<MockKernel>, linked: ComponentUid, end: &str) {
    doc.recompute();
    assert_eq!(doc.status(uid("F1")), Some(&FeatureStatus::Ok));
    let warnings = doc.warnings(uid("F1"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let sketch = query(doc, json!({"query": "sketch", "uid": "F1"}));
    let at = sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == end)
        .map(|e| [0_usize, 1].map(|i| e["at"][i].as_f64().unwrap()))
        .unwrap_or_else(|| panic!("no {end} in {sketch}"));
    assert!((at[0] - 10.0).hypot(at[1] - 20.0) < 1e-6, "{at:?}");

    assert_eq!(doc.status(uid("F2")), Some(&FeatureStatus::Ok));
    let points = curve_polyline(&doc.feature_curve(uid("F2")).expect("a curve"));
    let last = points[points.len() - 1];
    assert!(
        (0..3).all(|i| (last[i] - [2.0, 40.0, 4.0][i]).abs() < 1e-6),
        "{last:?}"
    );

    // The option is worked out again by the query itself.
    let options = listed(doc, linked)["link_options"].clone();
    assert_eq!(options["error"], Value::Null, "{options}");
    assert_eq!(travel(doc, linked), 300.0);
}

#[test]
fn curves_and_linked_options_follow_a_renamed_table_and_column() {
    let dir = saved("6687-renames", None);
    let mut doc = Document::new(MockKernel::default());
    let [y, end, y3, end3, option] = reading("Sizes.Rise");
    command(
        &mut doc,
        json!([
            {"cmd": "set_table", "name": "Sizes", "table": {
                "columns": [{"name": "Rise", "unit": "mm"}], "rows": [[20]]}},
            {"cmd": "sketch.create", "plane": "xy"},
        ]),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": y, "start": 0, "end": end}),
    );
    let last = made["points"].as_array().unwrap().last().unwrap().clone();
    let last = last.as_str().unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "equation_curve",
               "x": "t", "y": y3, "z": "t^2", "start": 0, "end": end3}}),
    );
    let (linked, _) = insert(&mut doc, &dir, json!({"parameters": {"Pituus": option}}));
    assert_eq!(typed(&doc, linked), reading("Sizes.Rise"));
    assert_works(&mut doc, linked, last);
    let before = doc.to_json();
    let depth = doc.undo_depth();

    command(
        &mut doc,
        json!({"cmd": "rename_table", "name": "Sizes", "new_name": "Heights"}),
    );
    assert_eq!(typed(&doc, linked), reading("Heights.Rise"));
    assert_works(&mut doc, linked, last);
    let table_renamed = doc.to_json();

    command(
        &mut doc,
        json!({"cmd": "rename_table_column", "table": "Heights", "name": "Rise",
               "new_name": "Lift"}),
    );
    assert_eq!(typed(&doc, linked), reading("Heights.Lift"));
    assert_works(&mut doc, linked, last);
    assert_eq!(doc.undo_depth(), depth + 2);

    // Undo brings the old names back, a rename at a time.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), table_renamed);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(typed(&doc, linked), reading("Sizes.Rise"));
    assert_works(&mut doc, linked, last);
    mitcad_model::testing::remove_temp(&dir);
}

/// A table of one row: `Read`, which something reads, in `unit`, and
/// `Spare`, which nothing does.
fn table(name: &str, unit: &str, cell: Value) -> Value {
    json!({"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": "Read", "unit": unit}, {"name": "Spare", "unit": ""}],
        "rows": [[cell, 1]]}})
}

#[test]
fn a_table_or_column_only_one_formula_reads_is_not_deleted() {
    let dir = saved("6687-deletes", None);
    let mut doc = Document::new(MockKernel::default());
    let block = |height: f64| {
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": height}, "operation": "new_body"}})
    };
    // Three blocks (F2 to F4) on one rectangle, a sketch for curves (F5)
    // and two components placed in the root.
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20,
             "height": 20},
            block(20.0),
            block(10.0),
            block(5.0),
            {"cmd": "sketch.create"},
            {"cmd": "create_component", "name": "Board", "activate": false},
            {"cmd": "create_component", "name": "Plate", "activate": false},
        ]),
    );
    let read = |table: &str| format!("INDEX({table}.Read; 1)");
    let holds = |table: &str| format!("INDEX({table}.Read; 1) > 0");
    let curve = |y: &str, end: &str| json!({"cmd": "sketch.equation_curve", "sketch": "F5", "y": y, "start": 0, "end": end});
    let curve3 = |z: &str, end: &str| {
        json!({"cmd": "add_feature", "def": {"type": "equation_curve",
               "x": "t", "y": "t^2", "z": z, "start": 0, "end": end}})
    };
    command(
        &mut doc,
        Value::Array(vec![
            table("Looks", "Text", json!("paint_black")),
            json!({"cmd": "set_body_appearance", "uid": "F2.b0", "expression": read("Looks")}),
            table("FaceLooks", "Text", json!("paint_white")),
            json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE],
             "expression": read("FaceLooks")}),
            table("Stock", "Text", json!("pla")),
            json!({"cmd": "set_body_material", "uid": "F2.b0", "expression": read("Stock")}),
            table("ShownBodies", "", json!(1)),
            json!({"cmd": "set_body_visible", "uid": "F2.b0", "expression": holds("ShownBodies")}),
            table("ShownParts", "", json!(1)),
            json!({"cmd": "set_occurrence_visible", "occurrence": "Board:1",
             "expression": holds("ShownParts")}),
            table("LeftOut", "", json!(0)),
            json!({"cmd": "suppress_feature", "uid": "F4", "expression": holds("LeftOut")}),
            table("Counts", "", json!(4)),
            json!({"cmd": "add_purchased_item", "designation": "Magnet", "quantity": read("Counts")}),
            table("Cuts", "mm", json!(30)),
            json!({"cmd": "add_purchased_item", "designation": "Hinge pin", "quantity": "1",
             "length": read("Cuts")}),
            table("FieldsShown", "", json!(1)),
            json!({"cmd": "add_parameter", "name": "Depth", "expression": "10 mm", "group": "Case",
             "visible_when": holds("FieldsShown")}),
            table("SectionsShown", "", json!(1)),
            json!({"cmd": "set_parameter_group_properties", "group": "Case",
             "visible_when": holds("SectionsShown")}),
            // Overridden, so that the formula alone reads the table.
            table("Walls", "mm", json!(3)),
            json!({"cmd": "add_parameter", "name": "Wall", "unit": "mm", "formula": read("Walls")}),
            json!({"cmd": "set_parameter", "name": "Wall", "expression": "4 mm"}),
            table("PartNames", "Text", json!("Oak")),
            json!({"cmd": "rename_component", "component": "Plate",
             "formula": format!("'Panel ' & {}", read("PartNames"))}),
            table("BodyNames", "Text", json!("Oak top")),
            json!({"cmd": "rename_body", "uid": "F3.b0", "formula": read("BodyNames")}),
            table("Rises", "mm", json!(20)),
            curve(&format!("{} * x / 10", read("Rises")), "10 mm"),
            table("Reaches", "mm", json!(15)),
            curve("x^2 / 10", &read("Reaches")),
            table("Climbs", "mm", json!(20)),
            curve3(&format!("{} * t", read("Climbs")), "2"),
            table("Turns", "", json!(3)),
            curve3("t", &read("Turns")),
            table("Drawers", "mm", json!(450)),
        ]),
    );
    insert(
        &mut doc,
        &dir,
        json!({"parameters": {"Pituus": read("Drawers")}}),
    );
    let feature = |name: &str| doc.feature(uid(name)).unwrap().name.clone();
    let sketch_curve = format!("an Equation Curve of {}", feature("F5"));
    let readers = [
        ("Looks", "the appearance of Body1".to_owned()),
        ("FaceLooks", "a face appearance of Body1".to_owned()),
        ("Stock", "the material of Body1".to_owned()),
        ("ShownBodies", "the visibility of Body1".to_owned()),
        ("ShownParts", "the visibility of Board:1".to_owned()),
        ("LeftOut", format!("the suppression of {}", feature("F4"))),
        ("Counts", "the purchased item Magnet".to_owned()),
        ("Cuts", "the purchased item Hinge pin".to_owned()),
        ("FieldsShown", "the condition of the field Depth".to_owned()),
        (
            "SectionsShown",
            "the condition of the section Case".to_owned(),
        ),
        ("Walls", "the formula of Wall".to_owned()),
        (
            "PartNames",
            "the name of the component Panel Oak".to_owned(),
        ),
        ("BodyNames", "the name of the body Oak top".to_owned()),
        ("Rises", sketch_curve.clone()),
        ("Reaches", sketch_curve),
        ("Climbs", "EquationCurve1".to_owned()),
        ("Turns", "EquationCurve2".to_owned()),
        ("Drawers", "the option Pituus of slide".to_owned()),
    ];
    let before = doc.to_json();
    let depth = doc.undo_depth();
    for (name, user) in &readers {
        let message = refused(&mut doc, json!({"cmd": "delete_table", "name": name}));
        assert!(
            message.ends_with(&format!("table {name} is used by {user}")),
            "{message}"
        );
        // Nor is the column left out of the table.
        let message = refused(
            &mut doc,
            json!({"cmd": "set_table", "name": name, "table": {
                "columns": [{"name": "Spare", "unit": ""}], "rows": [[1]]}}),
        );
        assert!(
            message.ends_with(&format!("column {name}.Read is used by {user}")),
            "{message}"
        );
    }
    assert_eq!(doc.to_json(), before);
    assert_eq!(doc.undo_depth(), depth);

    // The column nothing reads is left out, and a table nothing reads any
    // more is deleted.
    command(
        &mut doc,
        json!([
            {"cmd": "set_table", "name": "Counts", "table": {
                "columns": [{"name": "Read", "unit": ""}], "rows": [[4]]}},
            {"cmd": "remove_purchased_item", "designation": "Magnet"},
            {"cmd": "delete_table", "name": "Counts"},
        ]),
    );
    assert!(doc.table("Counts").is_none());
    mitcad_model::testing::remove_temp(&dir);
}
