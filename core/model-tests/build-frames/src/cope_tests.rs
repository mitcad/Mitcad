// SPDX-License-Identifier: MIT
//! Coped ends (mitcad#7286) with the mock kernel, on square tubes 40 x 40
//! along sketch lines (`steel.rs`): a T's stem coped to the member it meets
//! ends on that member's surface, follows it when it moves and gets larger,
//! and with a gap ends that much short of it; the Cut List's length and
//! angle; the template of the end on a cut sheet; other conditions and
//! Remove take the cope off; the refusals in words. Round tubes and ends at
//! an angle are cut by OCCT in `cli.build_cope`.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_tests_support::steel::*;
use mitcad_model_tests_support::test_library::*;

/// A main member along X at `y` and a stem along Y from (500, 0) to
/// (500, 600), its end A at the main member.
fn tee(y: f64) -> [([f64; 2], [f64; 2]); 2] {
    [([0.0, y], [1000.0, y]), ([500.0, 0.0], [500.0, 600.0])]
}

/// The tee's design, its sketch and its members. The old end's face goes
/// with the cope, as it does in the geometry kernel.
fn frame() -> (Document<MockKernel>, String, Vec<Value>) {
    let mut doc = steel();
    let (sketch, m) = flat_frame(&mut doc, &tee(0.0));
    lose_ends(&doc, &m[1]);
    (doc, sketch, m)
}

/// Sets an end's joint.
fn set(doc: &mut Document<MockKernel>, member: &Value, joint: Value) -> Result<Value, String> {
    run(
        doc,
        "build_edit",
        json!({"component": member, "joint": joint}),
    )
}

/// `build_end_meets` of an end.
fn end_of(doc: &Document<MockKernel>, member: &Value, end: &str) -> Value {
    query(
        doc,
        json!({"query": "build_end_meets", "component": member}),
    )["ends"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["component"] == *member && e["end"] == end)
        .cloned()
        .unwrap()
}

fn copes(doc: &Document<MockKernel>) -> usize {
    count(doc, |f| matches!(f, FeatureDef::Cope(_)))
}

#[test]
fn a_coped_stem_ends_on_the_surface_it_meets_and_follows_it() {
    let (mut doc, sketch, m) = frame();
    let adds = row(&doc, &m[1])["adds"].clone();
    let before = end_of(&doc, &m[1], "a")["cope"].clone();
    assert_eq!(before["coped"], false, "{before}");
    assert_eq!(before["problem"], Value::Null, "{before}");
    assert_eq!(before["components"], json!([m[0]]), "{before}");
    set(&mut doc, &m[1], json!({"end": "a", "condition": "cope"})).unwrap();
    assert_eq!(copes(&doc), 1);
    // From the main member's side at y = 20 to y = 600.
    let listed = cut_row(&doc, &m[1]);
    assert!(
        near(number(&listed["length"]), 580.0),
        "{listed}\nstem: {}\nmain member: {}",
        made_of(&doc, &m[1]),
        made_of(&doc, &m[0])
    );
    assert!(near(number(&listed["coped"]["a"]), FRAC_PI_2), "{listed}");
    assert_eq!(listed["coped"]["b"], Value::Null, "{listed}");
    let now = end_of(&doc, &m[1], "a");
    assert_eq!(now["cope"]["coped"], true, "{now}");
    assert_eq!(now["joint"]["condition"], "cope", "{now}");
    assert_eq!(row(&doc, &m[1])["copes"]["a"]["to"], json!([m[0]]));
    // Undone and redone in one step.
    assert!(doc.undo().is_some());
    assert_eq!(copes(&doc), 0);
    assert!(doc.redo().is_some());
    all_ok(&doc);
    // With 2 mm of room for the weld: the same cope changed.
    set(
        &mut doc,
        &m[1],
        json!({"end": "a", "condition": "cope", "gap": "2 mm"}),
    )
    .unwrap();
    assert_eq!(copes(&doc), 1);
    assert!(near(number(&cut_row(&doc, &m[1])["length"]), 578.0));
    // Set again without a gap it keeps the one it has.
    set(&mut doc, &m[1], json!({"end": "a", "condition": "cope"})).unwrap();
    assert!(near(number(&end_of(&doc, &m[1], "a")["cope"]["gap"]), 2.0));
    set(
        &mut doc,
        &m[1],
        json!({"end": "a", "condition": "cope", "gap": 0}),
    )
    .unwrap();
    // The main member moved 50 towards the stem.
    move_lines(&mut doc, &sketch, &tee(50.0));
    assert!(near(number(&cut_row(&doc, &m[1])["length"]), 530.0));
    move_lines(&mut doc, &sketch, &tee(0.0));
    assert!(near(number(&cut_row(&doc, &m[1])["length"]), 580.0));
    // Another condition takes it off.
    set(
        &mut doc,
        &m[1],
        json!({"end": "a", "condition": "near_side"}),
    )
    .unwrap();
    assert_eq!(copes(&doc), 0);
    assert_eq!(row(&doc, &m[1])["adds"], adds);
    let listed = cut_row(&doc, &m[1]);
    assert!(near(number(&listed["length"]), 580.0), "{listed}");
    assert!(listed.get("coped").is_none(), "{listed}");
}

#[test]
fn a_cope_goes_with_the_member_it_is_cut_to() {
    let (mut doc, _, m) = frame();
    let adds = row(&doc, &m[1])["adds"].clone();
    set(&mut doc, &m[1], json!({"end": "a", "condition": "cope"})).unwrap();
    assert_ne!(row(&doc, &m[1])["adds"], adds);
    run(&mut doc, "build_remove", json!({"component": m[0]})).unwrap();
    assert_eq!(copes(&doc), 0);
    assert_eq!(row(&doc, &m[1])["adds"], adds);
}

#[test]
fn deleting_an_ends_treatment_takes_its_cope_off() {
    let (mut doc, _, m) = frame();
    let adds = row(&doc, &m[1])["adds"].clone();
    set(&mut doc, &m[1], json!({"end": "a", "condition": "cope"})).unwrap();
    let answer = query(&doc, json!({"query": "build_operations"}));
    let found: Vec<&Value> = answer["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|op| op["kind"] == "ends" || op["kind"] == "end_holes")
        .collect();
    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(found[0]["detail"], "cope", "{answer}");
    assert_eq!(found[0]["ends"][0]["component"], m[1], "{answer}");
    let id = found[0]["id"].clone();
    run(&mut doc, "delete_set", json!({"operations": [id]})).unwrap();
    all_ok(&doc);
    assert_eq!(copes(&doc), 0);
    assert_eq!(row(&doc, &m[1])["adds"], adds);
    // Square, as drawn: from the main member's middle.
    let end = end_of(&doc, &m[1], "a");
    assert_eq!(end["joint"]["condition"], "square", "{end}");
    assert!(near(number(&cut_row(&doc, &m[1])["length"]), 600.0));
}

#[test]
fn the_template_of_a_coped_end_goes_on_a_cut_sheet() {
    let (mut doc, _, m) = frame();
    let refused = doc
        .query(&json!({"query": "cope_template", "component": m[1], "end": "a"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("is not coped"), "{refused}");
    set(&mut doc, &m[1], json!({"end": "a", "condition": "cope"})).unwrap();
    let flat = query(
        &doc,
        json!({"query": "cope_template", "component": m[1], "end": "a"}),
    );
    // Round the tube 4 x 40, straight across for a flat side.
    assert!(near(number(&flat["around"]), 160.0), "{flat}");
    assert!(near(number(&flat["height"]), 0.0), "{flat}");
    let points = flat["points"].as_array().unwrap();
    assert!(near(number(&points[0][0]), 0.0), "{flat}");
    assert!(near(number(&points[points.len() - 1][0]), 160.0), "{flat}");
    // On a sheet: 160 by the 20 mm behind the cut, named after its member,
    // with the line along the tube.
    let body = format!("{}.b0", derived(&doc, uid(&m[1])));
    let added = run(
        &mut doc,
        "add_cut_sheet",
        json!({"width": 600, "height": 400, "bodies": [{"body": body, "coped": "a"}]}),
    )
    .unwrap();
    let sheet = query(
        &doc,
        json!({"query": "cut_sheet", "drawing": added["drawing"]}),
    );
    let part = &sheet["parts"][0];
    assert_eq!(part["coped"], "a", "{sheet}");
    let name = doc.assembly().name(uid(&m[1]));
    assert_eq!(part["body_name"], format!("{name} (end A)"), "{sheet}");
    assert!(near(number(&part["size"][0]), 160.0), "{sheet}");
    assert!(near(number(&part["size"][1]), 20.0), "{sheet}");
    // End B is not coped: the command says so, or the part on the sheet.
    let refused = command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "bodies": [{"body": body, "coped": "b"}]}),
    );
    let words = match refused {
        Ok(answer) => {
            let sheet = query(
                &doc,
                json!({"query": "cut_sheet", "drawing": answer["drawing"]}),
            );
            sheet["parts"][0]["error"].to_string()
        }
        Err(text) => text,
    };
    assert!(words.contains("is not coped"), "{words}");
}

#[test]
fn an_end_that_cannot_be_coped_is_refused_in_words() {
    let (mut doc, _, m) = frame();
    let refused = set(&mut doc, &m[1], json!({"end": "b", "condition": "cope"})).unwrap_err();
    assert!(refused.contains("comes to no other member"), "{refused}");
    let refused = set(
        &mut doc,
        &m[1],
        json!({"end": "b", "condition": "cope", "with": m[0]}),
    )
    .unwrap_err();
    assert!(refused.contains("does not come to"), "{refused}");
    let refused = set(
        &mut doc,
        &m[1],
        json!({"end": "a", "condition": "cope", "gap": -1}),
    )
    .unwrap_err();
    assert!(refused.contains("zero or more"), "{refused}");
    // An end with a cap.
    run(
        &mut doc,
        "build_end_cap",
        json!({"ends": [{"component": m[1], "end": "a"}], "thickness": 5}),
    )
    .unwrap();
    let refused = set(&mut doc, &m[1], json!({"end": "a", "condition": "cope"})).unwrap_err();
    assert!(refused.contains("has an end cap"), "{refused}");
    let report = end_of(&doc, &m[1], "a")["cope"].clone();
    assert!(
        report["problem"].as_str().unwrap().contains("end cap"),
        "{report}"
    );
    // A slot profile standing on another.
    let mut doc = steel();
    let post = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let host = derived(&doc, component(&post));
    let rail = place(
        &mut doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": post["occurrence"],
                      "geometry": {"mount": format!("{host}:mount(slot_x+_1)")},
                      "offset": 500.0},
               "length": 300}),
    );
    let refused = set(
        &mut doc,
        &rail["component"],
        json!({"end": "a", "condition": "cope"}),
    )
    .unwrap_err();
    assert!(refused.contains("slot profile"), "{refused}");
}
