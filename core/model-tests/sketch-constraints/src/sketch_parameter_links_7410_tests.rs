// SPDX-License-Identifier: MIT
//! Which sketch dimensions the `sketch` query marks as linked to a
//! parameter (`parameter_link`, mitcad#7410): those whose value is a
//! parameter's name alone, whose expression reads like a typed number. A
//! number of its own is not marked, also not under a name of its own, nor
//! is a formula or a driven dimension.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn dimensions(doc: &Document<MockKernel>, sketch: &str) -> Vec<Value> {
    let s: Value = serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": sketch}).to_string())
            .unwrap(),
    )
    .unwrap();
    s["dimensions"].as_array().unwrap().clone()
}

/// The marked dimensions of a sketch.
fn linked(doc: &Document<MockKernel>, sketch: &str) -> Vec<String> {
    dimensions(doc, sketch)
        .iter()
        .filter(|d| d["parameter_link"] == true)
        .map(|d| d["id"].as_str().unwrap().to_owned())
        .collect()
}

fn dimension(doc: &Document<MockKernel>, sketch: &str, id: &str) -> Value {
    dimensions(doc, sketch)
        .into_iter()
        .find(|d| d["id"] == id)
        .unwrap()
}

/// A free line of its own, 20 mm long, with its length as a dimension.
fn length(doc: &mut Document<MockKernel>, sketch: &str, y: f64, fields: Value) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [0, y], "end": [20, y]}),
    );
    let line = made["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e.as_str().unwrap().starts_with('c'))
        .unwrap();
    let mut add = json!({"cmd": "sketch.add_dimension", "sketch": sketch,
                         "dimension": {"type": "length", "line": line}});
    for (key, value) in fields.as_object().unwrap() {
        add[key] = value.clone();
    }
    let added = command(doc, add);
    added["dimensions"][0].as_str().unwrap().to_owned()
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

#[test]
fn a_dimension_that_is_a_parameters_name_alone_is_marked() {
    let mut d = Document::new(MockKernel::default());
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "20 mm"}),
    );
    command(&mut d, json!({"cmd": "sketch.create"}));
    let typed = length(&mut d, "F1", 0.0, json!({"value": 20}));
    let user = length(&mut d, "F1", 10.0, json!({"value": "Width"}));
    let other = length(&mut d, "F1", 20.0, json!({"value": 15}));
    let name = dimension(&d, "F1", &typed)["value"].clone();
    let formula = format!("{} / 2", name.as_str().unwrap());
    length(&mut d, "F1", 30.0, json!({"value": formula}));
    length(&mut d, "F1", 40.0, json!({"driven": true}));
    // All but the formula read as a number was typed.
    let marked = dimension(&d, "F1", &user);
    assert_eq!(marked["expression"], "20 mm", "{marked}");
    assert_eq!(linked(&d, "F1"), std::slice::from_ref(&user));

    // A name of its own is no link, nor is another sketch's use of it a
    // link here.
    command(
        &mut d,
        json!({"cmd": "rename_parameter", "name": name, "new_name": "Leg"}),
    );
    command(&mut d, json!({"cmd": "sketch.create"}));
    let outside = length(&mut d, "F2", 0.0, json!({"value": "Leg"}));
    assert_eq!(linked(&d, "F1"), std::slice::from_ref(&user));
    assert_eq!(linked(&d, "F2"), [outside]);

    // Another dimension of the sketch set to that name, and one made with
    // it: they share one parameter, and nothing tells whose it was.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": other, "value": "Leg"}),
    );
    let all = [typed.clone(), user.clone(), other.clone()];
    assert_eq!(linked(&d, "F1"), all);
    assert_eq!(linked(&reopened(&d), "F1"), all);
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(linked(&d, "F1"), std::slice::from_ref(&user));
    let made = length(&mut d, "F1", 50.0, json!({"value": "Leg"}));
    assert_eq!(
        linked(&d, "F1"),
        [typed.clone(), user.clone(), made.clone()]
    );

    // A formula of its own ends the link, for both.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": made,
               "value": "Leg + 1 mm"}),
    );
    assert_eq!(linked(&d, "F1"), [user]);
}
