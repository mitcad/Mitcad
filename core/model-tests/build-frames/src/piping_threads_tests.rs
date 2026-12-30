// SPDX-License-Identifier: MIT
//! Modeled Threads in Piping with the mock kernel: offered for a component
//! that has a cosmetic thread, null for one without; placed with it, the
//! threads are cut into the body; an edit says and changes it, and one that
//! leaves it out, of another size, keeps it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::query;

use crate::piping_7161_tests::{
    ALONG, Component, DOWN, Pipes, UP, design_with, end, made, press_pipe, run,
};

/// A nipple of two sizes with a cosmetic thread, and a pipe without one.
fn library() -> Arc<Pipes> {
    let threaded = |name: &str, normal: [f64; 3], offset: f64| {
        let port = json!({"joint": "thread", "side": "outside", "size": "Size"});
        let mut end = end(name, "shaft", normal, ALONG, json!(offset), port);
        end["mount"]["thread"] = json!({"side": "outside", "designation": "R 1/2",
                                        "standard": "iso_taper", "length": 13});
        end
    };
    let nipple = made(
        &[("Size", "'1/2'"), ("D", "21 mm")],
        vec![
            json!({"type": "cylinder", "plane": "xy", "center": [40, 0], "diameter": "D",
                   "height": 30, "operation": "new_body"}),
            json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side0"}],
                   "thread": {"standard": "custom"}, "custom": {"major": "D", "pitch": "1.8 mm"},
                   "modeled": false}),
            threaded("end_a", DOWN, 0.0),
            threaded("end_b", UP, 30.0),
        ],
        json!({"options": ["Size"], "closed": true, "parameters": ["D"], "rows": [
            {"name": "1/2", "values": {"Size": "'1/2'", "D": "21 mm"}},
            {"name": "3/4", "values": {"Size": "'3/4'", "D": "26 mm"}}]}),
    );
    let ends = |joint: &str| {
        json!([{"name": "end_a", "joint": joint, "side": "outside"},
               {"name": "end_b", "joint": joint, "side": "outside"}])
    };
    Pipes::of(BTreeMap::from([
        (
            "nipple",
            Component::piping(
                "Nipple",
                nipple,
                json!({"shape": "nipple", "material": "Brass", "ends": ends("thread")}),
            ),
        ),
        (
            "pipe",
            Component::piping(
                "Press pipe",
                press_pipe(),
                json!({"shape": "pipe", "material": "Stainless steel",
                       "length": {"parameter": "L", "min": "30 mm", "max": "6 m"},
                       "ends": ends("press")}),
            ),
        ),
    ]))
}

fn nipple(size: &str) -> Value {
    json!({"material": "Brass", "joint": "threaded", "shape": "nipple", "size": size})
}

/// Whether the threads of a placed component are cut into its body.
fn is_modeled(doc: &mut Document<MockKernel>, placed: &Value) -> bool {
    doc.recompute();
    let component = placed["component"].as_str().unwrap().parse().unwrap();
    doc.component_bodies(component)
        .into_iter()
        .any(|body| doc.body_shape(body).unwrap().history.contains("thread("))
}

#[test]
fn threads_are_modeled_where_a_component_has_them_and_an_edit_keeps_or_changes_it() {
    let mut doc = design_with(library());
    let choices = |doc: &Document<MockKernel>, more: Value| {
        let mut asked = json!({"query": "build_piping_choices"});
        for (key, value) in more.as_object().unwrap() {
            asked[key] = value.clone();
        }
        query(doc, asked)["modeled_threads"].clone()
    };
    let one = nipple("1/2");
    assert_eq!(choices(&doc, json!({"choice": one})), json!(false));
    let on = json!({"choice": one, "modeled_threads": true});
    assert_eq!(choices(&doc, on), json!(true));
    let pipe = json!({"choice": {"shape": "pipe"}, "modeled_threads": true});
    assert_eq!(choices(&doc, pipe), Value::Null);

    // Nothing to model: the choice does nothing.
    let pipe = json!({"material": "Stainless steel", "shape": "pipe", "size": "22"});
    let pipe = json!({"cmd": "build_piping", "choice": pipe, "modeled_threads": true});
    let pipe = run(&mut doc, pipe);
    assert!(!is_modeled(&mut doc, &pipe));

    let plain = run(&mut doc, json!({"cmd": "build_piping", "choice": one}));
    assert!(!is_modeled(&mut doc, &plain));
    let placed = run(
        &mut doc,
        json!({"cmd": "build_piping", "choice": one, "modeled_threads": true}),
    );
    assert!(is_modeled(&mut doc, &placed));
    assert!(!is_modeled(&mut doc, &plain));

    // Another size keeps it; off, it is off, and the size stays.
    let occurrence = placed["occurrence"].clone();
    let now = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "build_piping_part", "occurrence": occurrence}),
        )
    };
    assert_eq!(now(&doc)["modeled_threads"], json!(true));
    let edited = run(
        &mut doc,
        json!({"cmd": "build_piping_edit", "occurrence": occurrence, "choice": nipple("3/4")}),
    );
    assert!(is_modeled(&mut doc, &edited));
    let edited = run(
        &mut doc,
        json!({"cmd": "build_piping_edit", "occurrence": occurrence, "choice": nipple("3/4"),
               "modeled_threads": false}),
    );
    assert!(!is_modeled(&mut doc, &edited));
    let shown = now(&doc);
    assert_eq!(
        (&shown["modeled_threads"], &shown["choice"]["size"]),
        (&json!(false), &json!("3/4"))
    );
}
