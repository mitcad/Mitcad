// SPDX-License-Identifier: MIT
//! Interference pairs whose overlap could not be computed (mitcad#6392) on
//! the mock kernel (`MockKernel::uncomputed_overlaps`): the check still
//! lists the other pairs and names the two bodies of such a pair, in the
//! root and in two placements of one body, in the answer, its text and a
//! kept check; the callers that need every pair's answer (the overlap the
//! application draws, `assembly_path`) fail; and a script that expects the
//! pairs does not take such a pair for a clear one.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::{AnalysisApi, DocumentApi, ScriptApi};

const NOT_COMPUTED: &str = "the overlap of two of the bodies could not be computed";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 10 mm cube with its corner at (`x`, 0, 0) of the active component, a
/// new body; its uid.
fn cube(doc: &mut Document<MockKernel>, x: f64) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    format!("{}.b0", added["uid"].as_str().unwrap())
}

/// Three cubes at x 0, 5 and 12: the first two overlap by 500 mm³, the
/// last two by 300 mm³, which the kernel cannot compute.
fn three_cubes() -> (Document<MockKernel>, [String; 3]) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_interferences.set(true);
    let bodies = [0.0, 5.0, 12.0].map(|x| cube(&mut doc, x));
    doc.kernel().uncomputed_overlaps.borrow_mut().insert((1, 2));
    (doc, bodies)
}

fn name_of(doc: &Document<MockKernel>, uid: &str) -> String {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|body| body["uid"] == uid)
        .and_then(|body| body["name"].as_str())
        .unwrap_or_else(|| panic!("no body {uid}"))
        .to_owned()
}

#[test]
fn the_other_pairs_are_listed_and_the_uncomputed_one_is_named() {
    let (mut doc, [a, b, c]) = three_cubes();
    let names = [&a, &b, &c].map(|uid| name_of(&doc, uid));
    let answer = query(&doc, json!({"query": "interference"}));
    assert_eq!(answer["bodies"], 3);
    assert_eq!(
        answer["pairs"],
        json!([{"a": &a, "b": &b, "volume": 500.0, "names": [&names[0], &names[1]],
                "kind": "solid", "excused_volume": 0.0, "remaining_volume": 500.0}])
    );
    assert_eq!(
        answer["uncomputed"],
        json!([{"a": &b, "b": &c, "names": [&names[1], &names[2]]}])
    );
    let warning = answer["warning"].as_str().unwrap();
    assert!(
        warning.contains(&format!("{} and {}", names[1], names[2])),
        "{warning}"
    );
    assert!(warning.contains("could not be computed"), "{warning}");
    // In words: no uid.
    assert!(!warning.contains(&b) && !warning.contains(&c), "{warning}");
    let text = doc
        .analysis(&json!({"query": "interference"}).to_string(), false)
        .unwrap();
    assert!(text.contains("Interferences: 1"), "{text}");
    assert!(text.contains(warning), "{text}");

    // A kept check answers the same.
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference"}}),
    );
    assert_eq!(
        query(
            &doc,
            json!({"query": "interference", "name": "Interference1"})
        ),
        answer
    );

    // Two such pairs: both named in one warning.
    doc.kernel().uncomputed_overlaps.borrow_mut().insert((0, 1));
    let two = query(&doc, json!({"query": "interference"}));
    assert_eq!(two["pairs"], json!([]));
    assert_eq!(two["uncomputed"].as_array().unwrap().len(), 2, "{two}");
    let warning = two["warning"].as_str().unwrap();
    for pair in [[0, 1], [1, 2]] {
        let named = format!("{} and {}", names[pair[0]], names[pair[1]]);
        assert!(warning.contains(&named), "{warning}");
    }

    // Every pair computed: no trace of them.
    doc.kernel().uncomputed_overlaps.borrow_mut().clear();
    let all = query(&doc, json!({"query": "interference"}));
    assert_eq!(all["pairs"].as_array().unwrap().len(), 2, "{all}");
    assert!(all.get("uncomputed").is_none(), "{all}");
    assert!(all.get("warning").is_none(), "{all}");
}

#[test]
fn two_placements_of_one_body_are_named_with_their_occurrences() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_interferences.set(true);
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Pin", "transform": {"translation": [0, 0, 0]}}),
    );
    let first = made["occurrence"].as_str().unwrap().to_owned();
    let body = cube(&mut doc, 0.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let copied = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": &first, "transform": {"translation": [5, 0, 0]}}),
    );
    let second = copied["occurrence"].as_str().unwrap().to_owned();
    doc.kernel().uncomputed_overlaps.borrow_mut().insert((0, 1));
    let answer = query(&doc, json!({"query": "interference"}));
    assert_eq!(answer["pairs"], json!([]));
    let pair = &answer["uncomputed"][0];
    assert_eq!(pair["a"], json!(&body));
    assert_eq!(pair["b"], json!(&body));
    assert_eq!(pair["occurrences"], json!([&first, &second]));
    let warning = answer["warning"].as_str().unwrap();
    for side in 0..2 {
        let place = pair["occurrence_names"][side].as_str().unwrap();
        assert!(!place.is_empty(), "{answer}");
        assert!(warning.contains(&format!("({place})")), "{warning}");
    }
}

#[test]
fn callers_that_need_every_pair_fail() {
    let (doc, [a, b, _]) = three_cubes();
    doc.kernel().measures_selections.set(true);
    let shape = json!({"shape": "interference", "a": &a, "b": &b}).to_string();
    let path = json!({"query": "assembly_path", "body": &a, "against": [&b],
                      "slide": {"direction": [0, 0, 1], "distance": 20}, "steps": 2})
    .to_string();
    // These ask about the two bodies alone: the first pair of their list.
    assert!(doc.analysis_shape(&shape).unwrap().is_some());
    doc.kernel().uncomputed_overlaps.borrow_mut().insert((0, 1));
    let error = doc.analysis_shape(&shape).err().unwrap().to_string();
    assert!(error.contains(NOT_COMPUTED), "{error}");
    let error = doc.query(&path).unwrap_err().to_string();
    assert!(error.contains(NOT_COMPUTED), "{error}");
}

#[test]
fn a_script_that_expects_the_pairs_sees_the_uncomputed_one() {
    let (mut doc, [a, b, c]) = three_cubes();
    let expect = |bodies: [&String; 2], result: Value| {
        json!([{"expect": {"query": {"query": "interference", "bodies": bodies}, "result": result}}])
            .to_string()
    };
    // A and C are apart.
    doc.run_script(&expect([&a, &c], json!({"bodies": 2, "pairs": []})))
        .unwrap();
    doc.kernel().uncomputed_overlaps.borrow_mut().insert((0, 1));
    let error = doc
        .run_script(&expect([&b, &c], json!({"bodies": 2, "pairs": []})))
        .unwrap_err()
        .to_string();
    assert!(error.contains("every pair's overlap computed"), "{error}");
    // Expected as such, it passes.
    doc.run_script(&expect(
        [&b, &c],
        json!({"pairs": [], "uncomputed": [{"a": &b, "b": &c}]}),
    ))
    .unwrap();
}
