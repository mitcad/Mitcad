// SPDX-License-Identifier: MIT
//! Wing Structure (mitcad#7196, `docs/wings.md`) in the timeline, with the
//! mock kernel: the definition and its parameters through edits, saving and
//! undo; each rib's own body number, name and material while others come and
//! go; an override and a rib left out that follow their rib or wait for one,
//! and two overrides for one; what is refused
//! and what a later edit of the wing makes of it; the wing as a reference or
//! a physical body in masses, the parts list, exports, print plates and
//! linked designs, and left out of packs, title blocks, purge volumes, the
//! build volume, a CAM setup, a single body, distances, contact and what is
//! in a tool's way unless it is named, each file that is written without it
//! saying so; a feature on an opening's face while the ribs change their
//! mode; and the materials of linked ribs and spars (mitcad#7693).
//!
//! The expected numbers are worked out here. The wing's chord is the same
//! everywhere, so its ribs are alike and a spar along a share of the chord
//! is parallel to the span: a rod's box is its diameter twice and its
//! length, and two ribs' boxes are as their thicknesses. A rib's number is
//! 1 000 000 for its group, 1000 for each number of its panel and its place
//! in it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::drawing::DecimalSeparator;
use mitcad_model::features::Brep;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{
    AccessibilityAnalysis, ComponentKind, Document, FileFormat, MaterialSource, REFERENCE_WING,
};
use mitcad_model_api::DocumentApi;

/// The wing's body, renamed.
const WING: &str = "Outer Wing";
const SOURCE: &str = "wing.mitcad";

fn run(doc: &mut Document<MockKernel>, value: &Value) -> Result<Value, String> {
    doc.command(&value.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    run(doc, &value).unwrap_or_else(|e| panic!("{value}: {e}"))
}

#[track_caller]
fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

#[track_caller]
fn feature(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

/// The feature's definition, changed as an agent changes it: read and sent
/// back.
fn edit(
    doc: &mut Document<MockKernel>,
    uid: &str,
    change: impl FnOnce(&mut Value),
) -> Result<Value, String> {
    let mut def = feature(doc, uid)["def"].clone();
    change(&mut def);
    run(doc, &json!({"cmd": "edit_feature", "uid": uid, "def": def}))
}

fn parameter(doc: &Document<MockKernel>, name: &Value) -> Value {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == *name)
        .unwrap_or_else(|| panic!("no parameter {name}"))
        .clone()
}

fn body(uid: &str) -> BodyUid {
    uid.parse().unwrap()
}

#[track_caller]
fn near(found: &Value, expected: f64) {
    let found = found.as_f64().unwrap();
    assert!(
        (found - expected).abs() <= 1e-9 * expected.abs().max(1.0),
        "{found}, not {expected}"
    );
}

fn wing(sections: Value) -> Value {
    json!({"type": "wing", "plane": "xy", "root_chord": "200 mm",
           "root_profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                            "camber_position_ratio": "40 %", "thickness_ratio": "12 %"},
           "sections": sections, "operation": "new_body"})
}

/// Two panels of 300 mm.
fn two_panels() -> Value {
    wing(json!([{"id": "p1", "span": "300 mm", "chord": "200 mm"},
                {"id": "p2", "span": "300 mm", "chord": "200 mm"}]))
}

/// One panel of 600 mm.
fn one_panel() -> Value {
    wing(json!([{"id": "p1", "span": "600 mm", "chord": "200 mm"}]))
}

/// A rib every `Pitch` and a rod of 6 mm through the two panels.
fn structure() -> Value {
    json!({"type": "wing_structure", "source": "F1",
           "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": "Pitch"},
                     "thickness": "RibThickness = Pitch / 50", "material": "wood_balsa"}],
           "spars": [{"id": "s1", "name": "Main Spar",
                      "section": {"type": "rod", "diameter": "SparDiameter = 6 mm"},
                      "start": {"panel": "p1", "at_ratio": "0 %", "chord_ratio": "30 %"},
                      "end": {"panel": "p2", "at_ratio": "100 %", "chord_ratio": "30 %"},
                      "clearance": "0.1 mm", "material": "carbon_fiber"}]})
}

/// The parameter Pitch, 100 mm, and the wing F1.
#[track_caller]
fn design(wing: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().stitch_closes.set(true);
    doc.kernel().physical.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Pitch", "expression": "100 mm"}),
    );
    let added = command(&mut doc, json!({"cmd": "add_feature", "def": wing}));
    assert_eq!(added["uid"], "F1");
    doc.rename_body(body("F1.b0"), WING).unwrap();
    assert_eq!(feature(&doc, "F1")["status"], "ok");
    doc
}

/// The wing of two panels and its structure F2.
#[track_caller]
fn built() -> Document<MockKernel> {
    let mut doc = design(two_panels());
    let added = command(&mut doc, json!({"cmd": "add_feature", "def": structure()}));
    assert_eq!(added["uid"], "F2");
    let made = feature(&doc, "F2");
    assert_eq!(made["status"], "ok", "{made}");
    doc
}

/// The bodies of the structure F2 by their numbers, with their names.
fn parts(doc: &Document<MockKernel>) -> BTreeMap<String, String> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| {
            let uid = row["uid"].as_str()?.strip_prefix("F2.b")?;
            Some((uid.to_owned(), row["name"].as_str()?.to_owned()))
        })
        .collect()
}

fn named(parts: &[(&str, &str)]) -> BTreeMap<String, String> {
    parts
        .iter()
        .map(|(number, name)| ((*number).to_owned(), (*name).to_owned()))
        .collect()
}

/// Root, two inside each panel, the panels' shared station, the tip, and
/// the spar.
const PARTS: [(&str, &str); 8] = [
    ("1000000", "Rib 1"),
    ("1001001", "Rib 2"),
    ("1001002", "Rib 3"),
    ("1001000", "Rib 4"),
    ("1002001", "Rib 5"),
    ("1002002", "Rib 6"),
    ("1000001", "Rib 7"),
    ("1000", "Main Spar"),
];

/// The ribs' thicknesses by their keys.
fn thicknesses(doc: &Document<MockKernel>) -> BTreeMap<String, f64> {
    query(doc, json!({"query": "wing_structure_info", "uid": "F2"}))["ribs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rib| {
            (
                rib["key"].as_str().unwrap().to_owned(),
                rib["thickness"].as_f64().unwrap(),
            )
        })
        .collect()
}

/// The ribs' keys whose thickness is `size`.
fn as_thick(doc: &Document<MockKernel>, size: f64) -> Vec<String> {
    thicknesses(doc)
        .into_iter()
        .filter(|(_, thickness)| (thickness - size).abs() < 1e-9)
        .map(|(key, _)| key)
        .collect()
}

/// The names in a list of an answer; none when it has no such list.
fn names(answer: &Value, list: &str) -> BTreeSet<String> {
    answer[list]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

fn properties(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "properties"}))
}

/// Whether the whole design's mass has the wing among its bodies: it does,
/// or it tells that it left it out, never both or neither.
#[track_caller]
fn wing_counts(doc: &Document<MockKernel>) -> bool {
    let answer = properties(doc);
    let (counted, left) = (names(&answer, "bodies"), names(&answer, "left_out"));
    assert!(counted.contains("Main Spar"), "{answer}");
    if counted.contains(WING) {
        assert!(left.is_empty(), "{answer}");
        true
    } else {
        assert_eq!(left, BTreeSet::from([WING.to_owned()]), "{answer}");
        false
    }
}

/// The document read again from its text.
fn reopened(saved: &str) -> Document<MockKernel> {
    let mut opened = Document::from_json(saved, MockKernel::default()).unwrap();
    opened.kernel().stitch_closes.set(true);
    opened.kernel().physical.set(true);
    opened.recompute();
    opened
}

/// A formula, a name and an own number of a value are there after saving
/// and opening, and the text is the same again.
#[test]
fn the_definition_is_the_same_after_saving_and_opening() {
    let doc = built();
    let def = feature(&doc, "F2")["def"].clone();
    // Left out is what was not given: the defaults are not written.
    for left_out in [
        "panels",
        "sides",
        "source_use",
        "skin",
        "overrides",
        "output",
    ] {
        assert!(def.get(left_out).is_none(), "{left_out}: {def}");
    }
    assert_eq!(def["ribs"][0]["thickness"], "RibThickness");
    let thickness = parameter(&doc, &json!("RibThickness"));
    assert_eq!(thickness["expression"], "Pitch / 50");
    near(&thickness["value"], 2.0);
    near(&parameter(&doc, &json!("SparDiameter"))["value"], 6.0);
    near(
        &parameter(&doc, &def["spars"][0]["clearance"])["value"],
        0.1,
    );

    let saved = doc.to_json();
    let opened = reopened(&saved);
    assert_eq!(opened.to_json(), saved);
    assert_eq!(feature(&opened, "F2")["def"], def);
    assert_eq!(feature(&opened, "F2")["status"], "ok");
    assert_eq!(parts(&opened), named(&PARTS));
}

/// The values keep their parameters when another group comes before their
/// own in the list, and the formula goes on working.
#[test]
fn an_edit_keeps_the_parameters_of_the_ribs_and_spars() {
    let mut doc = built();
    let before = feature(&doc, "F2")["def"].clone();
    edit(&mut doc, "F2", |def| {
        let second = json!({"id": "r2", "name": "Nose Rib", "panels": ["p1"],
                            "distribution": {"type": "positions",
                                             "positions": [{"id": "x1", "distance": "50 mm"}]},
                            "thickness": "NoseThickness = 1 mm",
                            "chord_end_ratio": "25 %"});
        def["ribs"].as_array_mut().unwrap().insert(0, second);
        def["spars"][0]["name"] = json!("Front Spar");
    })
    .unwrap();
    let after = feature(&doc, "F2")["def"].clone();
    assert_eq!(after["ribs"][1], before["ribs"][0]);
    assert_eq!(
        after["spars"][0]["clearance"],
        before["spars"][0]["clearance"]
    );
    assert_eq!(after["spars"][0]["section"], before["spars"][0]["section"]);
    let thickness = parameter(&doc, &json!("RibThickness"));
    assert_eq!(thickness["expression"], "Pitch / 50");

    // 150 mm: two intervals of a panel, ribs of 3 mm.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Pitch", "expression": "150 mm"}),
    );
    assert_eq!(
        as_thick(&doc, 3.0),
        ["r1:p1", "r1:p1.1", "r1:p2.1", "r1:root", "r1:tip"]
    );
    assert_eq!(as_thick(&doc, 1.0), ["r2:x1"]);
    let now = named(&[
        ("1000000", "Rib 1"),
        ("1001001", "Rib 2"),
        ("1001000", "Rib 3"),
        ("1002001", "Rib 4"),
        ("1000001", "Rib 5"),
        ("2000011", "Nose Rib 1"),
        ("1000", "Front Spar"),
    ]);
    assert_eq!(parts(&doc), now);
}

/// One more rib between the second and the third: all others stay the
/// bodies they were, with the name and the material a person gave one.
#[test]
fn a_rib_added_in_the_middle_leaves_the_others_their_bodies() {
    let mut doc = built();
    assert_eq!(parts(&doc), named(&PARTS));
    let third = body("F2.b1001002");
    doc.rename_body(third, "Servo Rib").unwrap();
    doc.set_body_material(third, Some("plywood_birch")).unwrap();
    let before = doc.to_json();

    edit(&mut doc, "F2", |def| {
        def["ribs"][0]["extra"] = json!([{"id": "x1", "panel": "p1", "distance": "150 mm"}]);
    })
    .unwrap();
    let with_extra = named(&[
        ("1000000", "Rib 1"),
        ("1001001", "Rib 2"),
        ("1000011", "Rib 3"),
        ("1001002", "Servo Rib"),
        ("1001000", "Rib 5"),
        ("1002001", "Rib 6"),
        ("1002002", "Rib 7"),
        ("1000001", "Rib 8"),
        ("1000", "Main Spar"),
    ]);
    assert_eq!(parts(&doc), with_extra);
    let material = |doc: &Document<MockKernel>| doc.body_attributes(third).material;
    assert_eq!(material(&doc).as_deref(), Some("plywood_birch"));

    // One undo step takes the rib away with the names it moved.
    let after = doc.to_json();
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(parts(&doc)["1001002"], "Servo Rib");
    assert_eq!(parts(&doc)["1001000"], "Rib 4");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), after);
    assert_eq!(parts(&doc), with_extra);
    assert_eq!(material(&doc).as_deref(), Some("plywood_birch"));
}

/// The rib in the middle of its panel, 3 of 6, is 4 of 8 when there are
/// more; of 7 none is in the middle, and the values wait without going to a
/// neighbor.
#[test]
fn an_override_follows_its_rib_or_waits_for_one() {
    let mut doc = design(one_panel());
    let def = json!({"type": "wing_structure", "source": "F1",
                     "ribs": [{"id": "r1", "thickness": "2 mm",
                               "distribution": {"type": "count", "count": 7}}],
                     "overrides": [{"rib": "r1:p1.3", "of": 6, "thickness": "5 mm"}]});
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    assert_eq!(thicknesses(&doc).len(), 7);
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.3"]);
    let count = |doc: &mut Document<MockKernel>, count: u32| {
        edit(doc, "F2", |def| {
            def["ribs"][0]["distribution"]["count"] = json!(count);
        })
        .unwrap();
    };

    count(&mut doc, 9);
    assert_eq!(thicknesses(&doc).len(), 9);
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.4"]);
    assert_eq!(feature(&doc, "F2")["status"], "ok");

    count(&mut doc, 8);
    assert_eq!(thicknesses(&doc).len(), 8);
    assert!(as_thick(&doc, 5.0).is_empty());
    let info = query(&doc, json!({"query": "wing_structure_info", "uid": "F2"}));
    assert_eq!(
        info["unresolved"],
        json!([{"rib": "r1:p1.3", "of": 6,
                "choices": ["r1:p1.1", "r1:p1.2", "r1:p1.3", "r1:p1.4", "r1:p1.5", "r1:p1.6"]}])
    );
    assert_eq!(info["findings"][0]["kind"], "unresolved_override");
    let made = feature(&doc, "F2");
    let warned = made["warnings"][0].as_str().unwrap();
    assert!(warned.contains("is not there any more"), "{made}");
    assert!(made["error"].is_null(), "{made}");

    // It is still in the definition, for when its rib comes back.
    count(&mut doc, 7);
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.3"]);
    assert!(feature(&doc, "F2").get("warnings").is_none());
}

/// Ribs named by their keys alone are stored with their places in their
/// stretches, 3 of 6 and 2 of 6: with a rib between any two of them they are
/// 6 and 4 of 12. The second of 6 is none of 8: the one left out is told,
/// and nothing else is left out for it.
#[test]
fn a_rib_named_by_its_key_is_stored_with_its_place() {
    let mut doc = design(one_panel());
    let def = json!({"type": "wing_structure", "source": "F1",
                     "ribs": [{"id": "r1", "thickness": "2 mm", "exclude": ["p1.2", "tip"],
                               "distribution": {"type": "count", "count": 7}}],
                     "overrides": [{"rib": "r1:p1.3", "thickness": "5 mm"}]});
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    let stored = feature(&doc, "F2")["def"].clone();
    let exclude = &stored["ribs"][0]["exclude"];
    for (one, rib, share) in [
        (&stored["overrides"][0], "r1:p1.3", 0.5),
        (&exclude[0], "p1.2", 1.0 / 3.0),
    ] {
        assert_eq!(one["rib"], rib, "{stored}");
        assert_eq!(one["of"], 6, "{stored}");
        assert_eq!(one["between"], json!(["root", "p1"]), "{stored}");
        near(&one["share"], share);
    }
    // One at an end is that end's.
    assert_eq!(exclude[1], "tip");
    let count = |doc: &mut Document<MockKernel>, count: u32| {
        edit(doc, "F2", |def| {
            def["ribs"][0]["distribution"]["count"] = json!(count);
        })
        .unwrap();
    };

    count(&mut doc, 13);
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.6"]);
    let there = thicknesses(&doc);
    assert_eq!(there.len(), 11);
    assert!(!there.contains_key("r1:p1.4") && there.contains_key("r1:p1.2"));

    count(&mut doc, 9);
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.4"]);
    assert_eq!(thicknesses(&doc).len(), 8);
    let info = query(&doc, json!({"query": "wing_structure_info", "uid": "F2"}));
    let choices: Vec<String> = (1..8).map(|n| format!("r1:p1.{n}")).collect();
    assert_eq!(
        info["unresolved"],
        json!([{"rib": "r1:p1.2", "of": 6, "excluded": true, "choices": choices}])
    );
    assert_eq!(info["findings"][0]["kind"], "unresolved_override");
    let made = feature(&doc, "F2");
    let warned = made["warnings"][0].as_str().unwrap();
    assert!(warned.contains("left out is not there"), "{made}");
}

/// Two overrides are for one rib by where it is, not by its key: 3 of 6 and
/// 3 of 12 are two ribs, 3 of 6 and 6 of 12 are one.
#[test]
fn two_overrides_are_compared_by_the_ribs_they_mean() {
    let mut doc = design(one_panel());
    let def = json!({"type": "wing_structure", "source": "F1",
                     "ribs": [{"id": "r1", "thickness": "2 mm",
                               "distribution": {"type": "count", "count": 7}}],
                     "overrides": [{"rib": "r1:p1.3", "thickness": "5 mm"}]});
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    edit(&mut doc, "F2", |def| {
        def["ribs"][0]["distribution"]["count"] = json!(13);
    })
    .unwrap();
    let with = |doc: &mut Document<MockKernel>, rib: &str| {
        edit(doc, "F2", |def| {
            let one = json!({"rib": rib, "thickness": "3 mm"});
            def["overrides"].as_array_mut().unwrap().push(one);
        })
    };
    let before = doc.to_json();
    let error = with(&mut doc, "r1:p1.6").unwrap_err();
    assert!(error.contains("same rib"), "{error}");
    assert_eq!(doc.to_json(), before);
    with(&mut doc, "r1:p1.3").unwrap();
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.6"]);
    assert_eq!(as_thick(&doc, 3.0), ["r1:p1.3"]);
}

/// Two overrides with one key, 3 of 6 and 3 of 12, have values of their own
/// in any order of the list; a value typed for one leaves the other's. One
/// sent by its key alone is the one stored with it, whose value keeps its
/// parameter.
#[test]
fn overrides_with_one_key_have_their_own_values() {
    let mut doc = design(one_panel());
    let def = json!({"type": "wing_structure", "source": "F1",
                     "ribs": [{"id": "r1", "thickness": "2 mm",
                               "distribution": {"type": "count", "count": 7}}],
                     "overrides": [{"rib": "r1:p1.3", "thickness": "Strong = 4 mm",
                                    "clearance": "0.1 mm"}]});
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    edit(&mut doc, "F2", |def| {
        def["overrides"] = json!([{"rib": "r1:p1.3", "thickness": "5 mm"}]);
    })
    .unwrap();
    let stored = feature(&doc, "F2")["def"]["overrides"].clone();
    assert_eq!(stored[0]["thickness"], "Strong", "{stored}");
    assert_eq!(stored[0]["of"], 6, "{stored}");
    near(&parameter(&doc, &json!("Strong"))["value"], 5.0);
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.3"]);

    // 3 of 12, before the other in the list.
    edit(&mut doc, "F2", |def| {
        def["ribs"][0]["distribution"]["count"] = json!(13);
        let one = json!({"rib": "r1:p1.3", "thickness": "3 mm"});
        def["overrides"].as_array_mut().unwrap().insert(0, one);
    })
    .unwrap();
    assert_eq!(as_thick(&doc, 5.0), ["r1:p1.6"]);
    assert_eq!(as_thick(&doc, 3.0), ["r1:p1.3"]);
    let stored = feature(&doc, "F2")["def"]["overrides"].clone();
    assert_eq!(
        (&stored[0]["of"], &stored[1]["of"]),
        (&json!(12), &json!(6))
    );
    assert_eq!(stored[1]["thickness"], "Strong", "{stored}");

    edit(&mut doc, "F2", |def| {
        def["overrides"].as_array_mut().unwrap().reverse();
        def["overrides"][0]["thickness"] = json!("6 mm");
    })
    .unwrap();
    assert_eq!(as_thick(&doc, 6.0), ["r1:p1.6"]);
    assert_eq!(as_thick(&doc, 3.0), ["r1:p1.3"]);
    near(&parameter(&doc, &json!("Strong"))["value"], 6.0);
}

/// A spar made of a piece for each panel has none in a panel that the
/// structure leaves out: its two pieces are that panel's 200 mm apart.
#[test]
fn a_spar_over_a_panel_left_out_has_a_gap() {
    let section = |id: &str| json!({"id": id, "span": "200 mm", "chord": "200 mm"});
    let doc = design(wing(json!([section("p1"), section("p2"), section("p3")])));
    let info = |panels: Value| {
        let mut def = structure();
        def["panels"] = panels;
        def["spars"][0]["path"] = json!({"type": "per_panel"});
        def["spars"][0]["end"]["panel"] = json!("p3");
        query(&doc, json!({"query": "wing_structure_info", "def": def}))
    };
    let apart = info(json!(["p1", "p3"]));
    let findings = apart["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{apart}");
    assert_eq!(findings[0]["kind"], "panel_transition");
    assert_eq!(findings[0]["spars"], json!(["s1"]));
    assert_eq!(findings[0]["places"].as_array().unwrap().len(), 2);
    near(&findings[0]["amount"], 200.0);
    assert_eq!(info(json!(["p1", "p2", "p3"]))["findings"], json!([]));
}

/// What a refused structure's error is about is beside it: the spar, or the
/// rib group and the rib; nothing where it is about the whole.
#[test]
fn an_error_says_which_spar_or_rib_it_is_about() {
    let doc = design(two_panels());
    let told = |at: &str, value: Value| {
        let mut def = structure();
        def["panels"] = json!([]);
        def["skin"] = json!({});
        *def.pointer_mut(at).unwrap() = value;
        let answer = query(&doc, json!({"query": "wing_structure_info", "def": def}));
        assert!(answer["error"].is_string(), "{answer}");
        answer
    };
    let end = |place: &str, chord: &str| json!({"panel": "p2", "at_distance": place, "chord_ratio": chord});
    // A wall of more than half the tube, an end past its panel, and a place
    // behind the trailing edge.
    let wall = json!({"type": "tube", "diameter": "6 mm", "wall": "3.5 mm"});
    for (at, value, words) in [
        ("/spars/0/section", wall, "does not fit its tube"),
        (
            "/spars/0/end",
            end("310 mm", "30 %"),
            "outside its wing panel",
        ),
        ("/spars/0/end", end("300 mm", "130 %"), "outside the chord"),
    ] {
        let answer = told(at, value);
        let error = answer["error"].as_str().unwrap();
        assert!(error.contains(words), "{answer}");
        assert_eq!(answer["spars"], json!(["s1"]), "{answer}");
        assert!(answer.get("ribs").is_none(), "{answer}");
    }
    let answer = told("/ribs/0/thickness", json!("0 mm"));
    assert_eq!(answer["ribs"], json!(["r1"]), "{answer}");
    let skins = json!({"upper_allowance": "14 mm", "lower_allowance": "14 mm"});
    let answer = told("/skin", skins);
    assert_eq!(answer["ribs"], json!(["r1"]), "{answer}");
    assert_eq!(answer["rib"], "r1:root", "{answer}");
    let answer = told("/panels", json!(["p7"]));
    for about in ["spars", "ribs", "rib"] {
        assert!(answer.get(about).is_none(), "{answer}");
    }
}

/// Values that make no structure, also those that are only wrong in this
/// wing, are refused in words, as one is added and as one is edited, and
/// the design is as it was.
#[test]
fn values_that_make_no_structure_change_nothing() {
    let beyond = json!({"panel": "p2", "at_distance": "310 mm", "chord_ratio": "30 %"});
    let nowhere = json!({"panel": "p7", "at_ratio": "50 %", "chord_ratio": "30 %"});
    let cases: [(&str, Value, &str); 6] = [
        ("/ribs/0/thickness", json!("0 mm"), "greater than zero"),
        // The wing is 24 mm thick at most.
        (
            "/skin",
            json!({"upper_allowance": "14 mm", "lower_allowance": "14 mm"}),
            "leave nothing of a rib",
        ),
        ("/spars/0/end", beyond, "ends outside its wing panel"),
        ("/spars/0/end", nowhere, "is not among its panels"),
        // The two panels of 300 mm are one place to lie in.
        (
            "/ribs/0/thickness",
            json!("601 mm"),
            "thicker than the wing panel",
        ),
        ("/ribs/0/material", json!("no_such_wood"), "does not know"),
    ];
    let put = |def: &mut Value, at: &str, value: &Value| {
        if at == "/skin" {
            def["skin"] = value.clone();
        } else {
            *def.pointer_mut(at).unwrap() = value.clone();
        }
    };
    let mut bare = design(two_panels());
    let mut doc = built();
    let (without, with) = (bare.to_json(), doc.to_json());
    for (at, value, words) in &cases {
        let mut def = structure();
        put(&mut def, at, value);
        let error = run(&mut bare, &json!({"cmd": "add_feature", "def": def})).unwrap_err();
        assert!(error.contains(words), "added, {at} {value}: {error}");
        assert_eq!(bare.to_json(), without, "added, {at} {value}");
        let error = edit(&mut doc, "F2", |def| put(def, at, value)).unwrap_err();
        assert!(error.contains(words), "edited, {at} {value}: {error}");
        assert_eq!(doc.to_json(), with, "edited, {at} {value}");
    }
    assert_eq!(feature(&doc, "F2")["status"], "ok");
}

/// The structure follows its wing. An edit that leaves no place for it
/// stands all the same: the structure fails, also when the design is opened
/// again, until the wing is as it was.
#[test]
fn the_structure_follows_an_edit_of_its_wing() {
    let mut doc = built();
    let before = doc.to_json();
    edit(&mut doc, "F1", |def| {
        def["sections"][1]["span"] = json!("200 mm");
    })
    .unwrap();
    // Two intervals in the outer panel, and a rod of 500 mm.
    let shorter = named(&[
        ("1000000", "Rib 1"),
        ("1001001", "Rib 2"),
        ("1001002", "Rib 3"),
        ("1001000", "Rib 4"),
        ("1002001", "Rib 5"),
        ("1000001", "Rib 6"),
        ("1000", "Main Spar"),
    ]);
    assert_eq!(parts(&doc), shorter);
    let spar = query(&doc, json!({"query": "properties", "bodies": ["F2.b1000"]}));
    near(&spar["bodies"][0]["volume"], 6.0 * 6.0 * 500.0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);

    // The spar ends in the panel that goes.
    command(
        &mut doc,
        json!({"cmd": "edit_wing_sections", "uid": "F1", "op": "remove", "section": "p2"}),
    );
    let failed = |doc: &Document<MockKernel>, words: &str| {
        assert_eq!(feature(doc, "F1")["status"], "ok");
        let made = feature(doc, "F2");
        assert_eq!(made["status"], "error", "{made}");
        let error = made["error"].as_str().unwrap();
        assert!(error.contains(words), "{error}");
        assert!(parts(doc).is_empty());
    };
    failed(&doc, "is not among");
    failed(&reopened(&doc.to_json()), "is not among");
    // A wing whose structure is not there is a body as any other.
    let answer = properties(&doc);
    assert_eq!(names(&answer, "bodies"), BTreeSet::from([WING.to_owned()]));
    assert!(answer.get("left_out").is_none(), "{answer}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(parts(&doc), named(&PARTS));

    // So does a parameter that leaves nothing between the skins.
    edit(&mut doc, "F2", |def| {
        def["skin"] = json!({"upper_allowance": "Skin = 1 mm", "lower_allowance": "Skin"});
    })
    .unwrap();
    assert_eq!(feature(&doc, "F2")["status"], "ok");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Skin", "expression": "14 mm"}),
    );
    failed(&doc, "leave nothing of a rib");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Skin", "expression": "1.5 mm"}),
    );
    assert_eq!(parts(&doc), named(&PARTS));
}

/// The wing cannot go from under its structure; with it, both go and come
/// back in one step.
#[test]
fn the_wing_is_deleted_only_with_its_structure() {
    let mut doc = built();
    let before = doc.to_json();
    assert!(run(&mut doc, &json!({"cmd": "delete_feature", "uid": "F1"})).is_err());
    assert_eq!(doc.to_json(), before);
    command(
        &mut doc,
        json!({"cmd": "delete_feature", "uid": "F1", "dependents": true}),
    );
    assert_eq!(query(&doc, json!({"query": "bodies"})), json!([]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(parts(&doc), named(&PARTS));
}

/// Adding the structure is one step: undone, the wing is a body as any
/// other again; redone, everything is as it was.
#[test]
fn undo_and_redo_of_a_new_structure() {
    let mut doc = design(two_panels());
    let without = doc.to_json();
    command(&mut doc, json!({"cmd": "add_feature", "def": structure()}));
    let with = doc.to_json();
    assert_eq!(doc.reference_wing_bodies(), [body("F1.b0")]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), without);
    assert!(parts(&doc).is_empty());
    assert!(doc.reference_wing_bodies().is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), with);
    assert_eq!(parts(&doc), named(&PARTS));
    assert_eq!(doc.reference_wing_bodies(), [body("F1.b0")]);
}

/// The mass of the design is its ribs' and spars', each of its own
/// material, with the wing told as left out; with a physical wing it is all
/// of them.
#[test]
fn the_mass_is_the_structures_unless_the_wing_is_physical() {
    let mut doc = built();
    edit(&mut doc, "F2", |def| {
        def["overrides"] = json!([{"rib": "r1:p1.1", "of": 3, "thickness": "3 mm"}]);
    })
    .unwrap();
    let answer = properties(&doc);
    assert_eq!(
        names(&answer, "bodies"),
        PARTS.iter().map(|(_, name)| (*name).to_owned()).collect()
    );
    assert_eq!(answer["left_out"][0]["body"], "F1.b0");
    assert!(!wing_counts(&doc));
    let of = |answer: &Value, uid: &str| {
        answer["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["uid"] == uid)
            .unwrap_or_else(|| panic!("no {uid}: {answer}"))
            .clone()
    };
    // 21 600 mm³ of 1.6 g/cm³.
    let spar = of(&answer, "F2.b1000");
    near(&spar["volume"], 21_600.0);
    near(&spar["mass"], 0.034_56);
    assert_eq!(spar["material"], "carbon_fiber");
    let [thick, thin] = ["F2.b1001001", "F2.b1001002"].map(|uid| of(&answer, uid));
    assert_eq!(thin["material"], "wood_balsa");
    let volume = thin["volume"].as_f64().unwrap();
    near(&thick["volume"], volume * 3.0 / 2.0);
    // 0.16 g/cm³.
    near(&thin["mass"], volume * 0.16e-6);
    // Six ribs of 2 mm and one of 3 mm.
    let ribs = volume * (6.0 + 3.0 / 2.0);
    near(&answer["total"]["volume"], 21_600.0 + ribs);
    near(&answer["total"]["mass"], 0.034_56 + ribs * 0.16e-6);

    // Asked for by its name it is measured.
    let named = query(&doc, json!({"query": "properties", "bodies": ["F1.b0"]}));
    assert_eq!(names(&named, "bodies"), BTreeSet::from([WING.to_owned()]));
    let shape = named["bodies"][0]["volume"].as_f64().unwrap();

    edit(&mut doc, "F2", |def| def["source_use"] = json!("physical")).unwrap();
    assert!(wing_counts(&doc));
    near(
        &properties(&doc)["total"]["volume"],
        21_600.0 + ribs + shape,
    );
}

/// The parts list has a row for each rib and spar and none for the wing;
/// an export that names no bodies writes the same and tells it, one that
/// names the wing writes it.
#[test]
fn the_reference_wing_is_left_out_of_parts_lists_and_exports() {
    let mut doc = built();
    let listed = |doc: &Document<MockKernel>| -> BTreeSet<String> {
        query(doc, json!({"query": "parts_list"}))["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row["body"].as_str().map(str::to_owned))
            .collect()
    };
    let made: BTreeSet<String> = PARTS
        .iter()
        .map(|(number, _)| format!("F2.b{number}"))
        .collect();
    let mut all = made.clone();
    all.insert("F1.b0".to_owned());
    // How many bodies the kernel's last file had.
    let written = |doc: &Document<MockKernel>| {
        let files = doc.kernel().written.borrow();
        files.last().map(|(_, _, bodies)| bodies.len())
    };
    let export = json!({"cmd": "export", "path": "all.obj"});

    assert_eq!(listed(&doc), made);
    let answer = command(&mut doc, export.clone());
    assert_eq!(
        names(&answer, "left_out"),
        BTreeSet::from([WING.to_owned()])
    );
    assert_eq!(written(&doc), Some(8));
    let answer = command(
        &mut doc,
        json!({"cmd": "export", "path": "wing.obj", "bodies": ["F1.b0"]}),
    );
    assert!(answer.get("left_out").is_none(), "{answer}");
    assert_eq!(written(&doc), Some(1));

    edit(&mut doc, "F2", |def| def["source_use"] = json!("physical")).unwrap();
    assert_eq!(listed(&doc), all);
    let answer = command(&mut doc, export);
    assert!(answer.get("left_out").is_none(), "{answer}");
    assert_eq!(written(&doc), Some(9));
}

/// What a person puts on a print plate is printed and analysed, the
/// reference wing too; by itself it goes on none.
#[test]
fn a_plate_prints_and_analyses_the_same_bodies() {
    let mut doc = built();
    doc.kernel().measures_selections.set(true);
    let plate = command(&mut doc, json!({"cmd": "add_print_plate"}));
    let plate = plate["id"].as_str().unwrap().to_owned();
    let printed = |doc: &Document<MockKernel>| -> BTreeSet<String> {
        query(doc, json!({"query": "print_plates"}))["plates"][0]["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["body"].as_str().unwrap().to_owned())
            .collect()
    };
    let analysed = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "print_min_gap", "plate": plate.as_str()}),
        )["bodies"]
            .clone()
    };
    let on = |doc: &mut Document<MockKernel>, body: &str| {
        command(
            doc,
            json!({"cmd": "place_on_plate", "plate": plate.as_str(), "items": [{"body": body}]}),
        );
    };
    on(&mut doc, "F2.b1000000");
    assert!(!printed(&doc).contains("F1.b0"));
    assert_eq!(analysed(&doc), json!(printed(&doc).len()));
    let before = printed(&doc).len();
    on(&mut doc, "F1.b0");
    assert!(printed(&doc).contains("F1.b0"));
    assert_eq!(printed(&doc).len(), before + 1);
    assert_eq!(analysed(&doc), json!(before + 1));
    // The mass of the design is as before.
    assert!(!wing_counts(&doc));
}

/// A feature on the round face of an opening, and the four of one with
/// corners, stay when the ribs go from flat to conforming and back: the
/// faces have the same names.
#[test]
fn a_face_of_an_opening_stays_when_the_ribs_change_their_mode() {
    let mut doc = design(two_panels());
    let mut def = structure();
    let mut second = def["spars"][0].clone();
    second["id"] = json!("s2");
    second["name"] = json!("Rear Spar");
    second["section"] = json!({"type": "rectangle", "width": "3 mm", "height": "5 mm"});
    for end in ["start", "end"] {
        second[end]["chord_ratio"] = json!("60 %");
    }
    def["spars"].as_array_mut().unwrap().push(second);
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    let rib = "F2.b1001001";
    let round = "F2:opening1_round(1001001)";
    command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": {"type": "move_face", "body": rib, "faces": [round],
                       "transform": {"type": "free_values", "x": 0, "y": 0, "z": 1,
                                     "x_angle": 0, "y_angle": 0, "z_angle": 0,
                                     "pivot": [0, 0, 0]}}}),
    );
    // The mock kernel moves only a face that the body has.
    let holds = |doc: &Document<MockKernel>, mode: &str| {
        for uid in ["F2", "F3"] {
            let made = feature(doc, uid);
            assert_eq!(made["status"], "ok", "{mode}: {made}");
        }
        let faces: BTreeSet<String> = doc
            .body_shape(body(rib))
            .unwrap()
            .faces
            .iter()
            .map(ToString::to_string)
            .collect();
        let corners =
            ["front", "lower", "rear", "upper"].map(|side| format!("F2:opening2_{side}(1001001)"));
        for name in corners.iter().map(String::as_str).chain([round]) {
            assert!(faces.contains(name), "{mode}: no {name} among {faces:?}");
        }
    };
    holds(&doc, "flat");
    for mode in ["conforming", "flat"] {
        edit(&mut doc, "F2", |def| def["ribs"][0]["mode"] = json!(mode)).unwrap();
        holds(&doc, mode);
    }
}

/// The design `source` written to the folder under the name `file`.
fn write(dir: &Path, file: &str, source: &Document<MockKernel>) {
    std::fs::write(dir.join(file), source.to_json()).unwrap();
}

/// A design with `file` of the folder linked, `more` its other fields.
fn linking(dir: &Path, file: &str, more: &[(&str, Value)]) -> (Document<MockKernel>, ComponentUid) {
    linking_in(MockKernel::default(), dir, file, more)
}

/// [`linking`] with a kernel set up for more.
fn linking_in(
    kernel: MockKernel,
    dir: &Path,
    file: &str,
    more: &[(&str, Value)],
) -> (Document<MockKernel>, ComponentUid) {
    let mut doc = Document::new(kernel);
    // The linked design is computed with this kernel.
    doc.kernel().stitch_closes.set(true);
    doc.kernel().physical.set(true);
    let mut insert = json!({"cmd": "insert_component", "path": file, "link": true,
                            "base": dir.to_string_lossy()});
    for (field, value) in more {
        insert[*field] = value.clone();
    }
    let answer = command(&mut doc, insert);
    let component = answer["component"].as_str().unwrap().parse().unwrap();
    (doc, component)
}

/// What an answer says of the wing `body` it leaves out; `structure`: the
/// Wing Structure's name, when it is in the design.
fn left_out_row(body: &Value, structure: Option<&Value>) -> Value {
    let mut row = json!({"body": body, "name": WING, "reason": REFERENCE_WING, "reference": true});
    if let Some(structure) = structure {
        row["reference_of"] = structure.clone();
    }
    row
}

/// Read again as it was saved beside the design it links.
fn opened_beside(dir: &Path, saved: &str) -> Document<MockKernel> {
    let path = dir.join("host.mitcad");
    let mut opened = Document::from_json_at(saved, &path, MockKernel::default()).unwrap();
    opened.kernel().stitch_closes.set(true);
    opened.kernel().physical.set(true);
    opened.recompute();
    opened
}

/// A linked design's wing counts as it does there: left out while it is a
/// reference, after saving and opening too; an update takes what the file
/// says now. A design saved before links kept this has it as any body.
#[test]
fn a_linked_wing_is_a_reference_as_in_its_own_design() {
    let dir = unique_temp_dir("7196-linked");
    let mut source = built();
    write(&dir, SOURCE, &source);
    let (mut doc, component) = linking(&dir, SOURCE, &[]);
    assert_eq!(doc.component_bodies(component).len(), 9);
    assert_eq!(doc.physical_component_bodies(component).len(), 8);
    assert!(!wing_counts(&doc));
    let answer = command(&mut doc, json!({"cmd": "export", "path": "all.obj"}));
    assert_eq!(
        names(&answer, "left_out"),
        BTreeSet::from([WING.to_owned()])
    );

    let saved = doc
        .save_file(&dir.join("host.mitcad"), FileFormat::Auto)
        .unwrap();
    let opened = opened_beside(&dir, &saved);
    assert_eq!(opened.physical_component_bodies(component).len(), 8);
    assert!(!wing_counts(&opened));

    // The mark is on one body of the file; without it there is none.
    let mut old: Value = serde_json::from_str(&saved).unwrap();
    let mut marks = 0;
    for made in old["features"].as_array_mut().unwrap() {
        let bodies = made.get_mut("bodies").and_then(Value::as_array_mut);
        for one in bodies.into_iter().flatten() {
            if let Some(mark) = one.as_object_mut().and_then(|one| one.remove("reference")) {
                assert_eq!(mark, true);
                marks += 1;
            }
        }
    }
    assert_eq!(marks, 1);
    assert!(wing_counts(&opened_beside(&dir, &old.to_string())));

    let update = json!({"cmd": "update_link", "component": component.to_string(),
                        "base": dir.to_string_lossy()});
    for (use_, counts) in [("physical", true), ("reference", false)] {
        edit(&mut source, "F2", |def| def["source_use"] = json!(use_)).unwrap();
        write(&dir, SOURCE, &source);
        command(&mut doc, update.clone());
        assert_eq!(wing_counts(&doc), counts, "{use_}");
    }
    remove_temp(&dir);
}

/// A link of a design that links the wing, and a link with a value of its
/// own, which is computed here.
#[test]
fn a_reference_wing_stays_one_through_two_links_and_with_options() {
    let dir = unique_temp_dir("7196-nested");
    write(&dir, SOURCE, &built());
    let (middle, _) = linking(&dir, SOURCE, &[]);
    write(&dir, "middle.mitcad", &middle);
    let (outer, _) = linking(&dir, "middle.mitcad", &[]);
    assert_eq!(outer.reference_wing_bodies().len(), 1);
    assert!(!wing_counts(&outer));

    // Five ribs 150 mm apart, the spar and the wing.
    let options = [("parameters", json!({"Pitch": "150 mm"}))];
    let (doc, component) = linking(&dir, SOURCE, &options);
    assert_eq!(doc.component_bodies(component).len(), 7);
    assert_eq!(doc.physical_component_bodies(component).len(), 6);
    assert!(!wing_counts(&doc));
    remove_temp(&dir);
}

/// The wing of two panels and a structure of its spar alone, F2.b1000: a
/// box 6 mm across the chord and through the thickness and 600 mm along
/// the span. The origin is at the quarter chord, so the spar at 30 % of the
/// 200 mm chord is about x = 10, and the wing goes from x = -50 to 150.
#[track_caller]
fn spar_only() -> Document<MockKernel> {
    let mut doc = design(two_panels());
    let mut def = structure();
    def["ribs"] = json!([]);
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    let made = feature(&doc, "F2");
    assert_eq!(made["status"], "ok", "{made}");
    assert_eq!(parts(&doc), named(&[("1000", "Main Spar")]));
    doc
}

/// Export Pack writes a component without the reference wing; the wing's
/// own row writes it, and the design's names no bodies, as its export
/// leaves the wing out by itself.
#[test]
fn a_pack_writes_a_component_without_its_reference_wing() {
    let dir = unique_temp_dir("7196-pack");
    write(&dir, SOURCE, &built());
    let (mut doc, component) = linking(&dir, SOURCE, &[]);
    let listed = query(&doc, json!({"query": "bodies"}));
    let name_of = |uid: &Value| -> String {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["uid"] == *uid)
            .and_then(|row| row["name"].as_str())
            .unwrap_or_else(|| panic!("no body {uid}: {listed}"))
            .to_owned()
    };
    let answer = mitcad_model_api::pack_items(&doc, r#"{"name": "Host"}"#).unwrap();
    let items: Value = serde_json::from_str(&answer).unwrap();
    let rows = items["rows"].as_array().unwrap();
    let row = |of: &dyn Fn(&Value) -> bool| -> &Value {
        rows.iter()
            .find(|row| of(row))
            .unwrap_or_else(|| panic!("no such row: {items}"))
    };
    let made: BTreeSet<String> = PARTS.iter().map(|(_, name)| (*name).to_owned()).collect();
    let component = json!(component);
    let whole = row(&|row| row["row"] == "component" && row["component"] == component);
    let wing = row(&|row| row["row"] == "body" && row["name"] == WING);
    let design = row(&|row| row["row"] == "design");
    for kind in ["step", "3mf"] {
        let written: BTreeSet<String> = whole[kind]["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .map(name_of)
            .collect();
        assert_eq!(written, made, "{kind}");
        assert_eq!(wing[kind]["bodies"], json!([wing["body"]]), "{kind}");
        assert!(design[kind].is_object(), "{kind}: {design}");
        assert!(design[kind].get("bodies").is_none(), "{kind}: {design}");
    }
    // The files of the component and of the design say what they are without;
    // the wing's own is without nothing.
    let mut files = Vec::new();
    for (name, row) in [("whole", whole), ("design", design), ("wing", wing)] {
        let mut item = row["step"].clone();
        item["path"] = json!(dir.join(format!("{name}.step")).to_string_lossy());
        files.push(item);
    }
    let answer: Value = serde_json::from_str(
        &mitcad_model_api::export_pack_items(&mut doc, &json!({"items": files}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(answer["written"], 3, "{answer}");
    for (k, left_out) in [(0, true), (1, true), (2, false)] {
        let result = &answer["items"][k]["result"];
        if left_out {
            // The structure is in the linked design.
            assert_eq!(
                result["left_out"],
                json!([left_out_row(&wing["body"], None)])
            );
        } else {
            assert!(result.get("left_out").is_none(), "{answer}");
        }
    }
    // The Properties window counts the component's bodies the same way.
    for body in properties(&doc)["bodies"].as_array().unwrap() {
        assert_eq!(body["component_bodies"], 8, "{body}");
    }
    remove_temp(&dir);
}

/// The title block names the material and gives the mass of what the parts
/// list has: 21 600 mm³ of 1.6 g/cm³, with nothing of the steel wing that
/// the view shows too.
#[test]
fn a_title_block_counts_no_reference_wing() {
    let mut doc = spar_only();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "steel"}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "direction": "front", "at": [150, 150], "scale": "1:2"}),
    );
    let field = |doc: &Document<MockKernel>, label: &str| -> String {
        let answer = query(
            doc,
            json!({"query": "drawing", "drawing": "D1", "sheet": 0, "title": "Wing"}),
        );
        answer["sheets"][0]["title_fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|field| field["label"] == label)
            .unwrap_or_else(|| panic!("no field {label}: {answer}"))["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let name_of = |doc: &Document<MockKernel>, id: &str| doc.material(id).unwrap().name.clone();
    let (carbon, steel) = (name_of(&doc, "carbon_fiber"), name_of(&doc, "steel"));
    // The bodies' volumes, only now: with them a wing would be compared
    // with its own volume, which the mock kernel does not have.
    doc.kernel().measures.set(true);
    assert_eq!(field(&doc, "MATERIAL"), carbon);
    assert_eq!(
        field(&doc, "MASS"),
        doc.mass_text(0.034_56, DecimalSeparator::Point)
    );
    doc.kernel().measures.set(false);

    // A physical wing is a body like the others.
    edit(&mut doc, "F2", |def| def["source_use"] = json!("physical")).unwrap();
    let both = field(&doc, "MATERIAL");
    assert_eq!(
        both.split(", ").collect::<BTreeSet<_>>(),
        BTreeSet::from([carbon.as_str(), steel.as_str()])
    );
}

/// What names no bodies takes the spar alone: the purge volumes, as the 3MF
/// export writes them, the bodies outside the printer's build volume and
/// the stock round what a CAM setup machines. The wing named is taken.
#[test]
fn what_names_no_bodies_leaves_the_reference_wing_out() {
    let mut doc = spar_only();
    let slots = |doc: &Document<MockKernel>, ask: Value| -> Vec<Value> {
        query(doc, ask)["slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|slot| slot["bodies"].clone())
            .collect()
    };
    assert_eq!(
        slots(&doc, json!({"query": "purge_volumes"})),
        [json!(["F2.b1000"])]
    );
    assert_eq!(
        slots(&doc, json!({"query": "purge_volumes", "bodies": ["F1.b0"]})),
        [json!(["F1.b0"])]
    );

    // Both are longer than the 250 mm that the printer prints.
    command(
        &mut doc,
        json!({"cmd": "create_print_profile", "kind": "printer", "name": "Bench printer",
               "values": {"bed_shape": [[0, 0], [256, 0], [256, 256], [0, 256]],
                          "max_print_height": 250}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Print Printer",
               "key": "profile", "value": "bench-printer"}),
    );
    let outside: Vec<Value> = query(&doc, json!({"query": "build_volume"}))["outside"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["body"].clone())
        .collect();
    assert_eq!(outside, [json!("F2.b1000")]);

    // The stock is the box of the bodies machined.
    command(&mut doc, json!({"cmd": "cam_setup_add", "setup": {}}));
    let stock = |doc: &Document<MockKernel>| -> [f64; 3] {
        let answer = query(doc, json!({"query": "cam_setups"}));
        let work = &answer["setups"][0]["work"];
        std::array::from_fn(|k| {
            let end = |of: &str| {
                work[of][k]
                    .as_f64()
                    .unwrap_or_else(|| panic!("no {of}: {answer}"))
            };
            end("stock_max") - end("stock_min")
        })
    };
    for (found, expected) in stock(&doc).into_iter().zip([6.0, 6.0, 600.0]) {
        near(&json!(found), expected);
    }
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"bodies": ["F1.b0"]}}),
    );
    // The chord of 200 mm.
    let wide = stock(&doc)[0];
    assert!(wide > 190.0, "{wide}");
}

/// A cube inside a linked wing beside its spar: it is as far from the
/// component as from the spar, touches nothing and has the spar alone in a
/// tool's way. The wing picked itself is measured.
#[test]
fn a_part_inside_the_reference_wing_meets_only_its_structure() {
    let dir = unique_temp_dir("7196-inside");
    write(&dir, SOURCE, &spar_only());
    let kernel = MockKernel::default();
    // The linked spar and wing are where they are in their design.
    kernel.reads_bounds.set(true);
    let (mut doc, _) = linking_in(kernel, &dir, SOURCE, &[]);
    doc.kernel().measures_selections.set(true);
    let placed = query(&doc, json!({"query": "instances"}));
    let of = |name: &str| -> Value {
        placed
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .unwrap_or_else(|| panic!("no {name}: {placed}"))
            .clone()
    };
    let (wing, spar) = (of(WING), of("Main Spar"));
    assert_eq!(wing["reference"], true);
    let wing_path = wing["path"][0].clone();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Servo",
               "transform": {"translation": [0, 0, 100]}}),
    );
    // From x = 20 to 30, about the chord line, which the spar's middle is
    // less than 4 mm from.
    let cube = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [20, -5],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    let cube = format!("{}.b0", cube["uid"].as_str().unwrap());
    // Saved as a single body, the design is the spar and the cube, and the
    // wing's component the spar alone; both say that the wing is not in it.
    let left_out = json!([left_out_row(&wing["body"], None)]);
    for (occurrence, solids) in [(json!(""), 2), (wing_path.clone(), 1)] {
        let plan = query(
            &doc,
            json!({"query": "save_as_single_body", "occurrence": occurrence}),
        );
        assert_eq!(plan["solids"], solids, "{plan}");
        assert_eq!(plan["left_out"], left_out, "{plan}");
    }
    let placed = query(&doc, json!({"query": "instances"}));
    let cube_path = placed
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["body"] == cube.as_str())
        .unwrap_or_else(|| panic!("no {cube}: {placed}"))["path"][0]
        .clone();

    let distance = |to: Value| -> Value {
        query(
            &doc,
            json!({"query": "minimum_distance", "first": [{"body": cube.as_str(),
                   "occurrence": cube_path}], "second": [to]}),
        )
    };
    // The spar ends at x = 13.
    let component = distance(json!({"occurrence": wing_path}));
    near(&component["distance"], 7.0);
    assert_eq!(component["pairs"], 1);
    let wing_itself = distance(json!({"body": wing["body"], "occurrence": wing_path}));
    near(&wing_itself["distance"], 0.0);

    let in_the_way = |obstacles: Option<Value>| -> Vec<String> {
        let mut def = json!({"bodies": [cube.as_str()]});
        if let Some(obstacles) = obstacles {
            def["obstacles"] = obstacles;
        }
        let def: AccessibilityAnalysis = serde_json::from_value(def).unwrap();
        doc.accessibility_obstacles(&def)
            .unwrap()
            .into_iter()
            .map(|(body, _)| body.to_string())
            .collect()
    };
    let spar_alone = vec![spar["body"].as_str().unwrap().to_owned()];
    assert_eq!(in_the_way(None), spar_alone);
    assert_eq!(
        in_the_way(Some(json!([{"occurrence": wing_path}]))),
        spar_alone
    );
    assert_eq!(
        in_the_way(Some(json!([{"body": wing["body"]}]))),
        [wing["body"].as_str().unwrap()]
    );

    command(
        &mut doc,
        json!({"cmd": "add_contact_set", "occurrences": [wing_path, cube_path]}),
    );
    assert_eq!(
        query(&doc, json!({"query": "contact_check"}))["overlaps"],
        json!([])
    );
    remove_temp(&dir);
}

/// Every answer about a file that is written without the wing names the wing
/// and its structure: an export, one of the visible bodies while the wing is
/// shown, and Save as Single Body, which has the surface and mesh bodies in
/// the same list. The queries' rows name the structure too.
#[test]
fn what_is_written_without_the_wing_says_so() {
    let dir = unique_temp_dir("7196-says");
    let mut doc = spar_only();
    let structure = feature(&doc, "F2")["name"].clone();
    assert!(structure.is_string(), "{structure}");
    let row = left_out_row(&json!("F1.b0"), Some(&structure));
    for ask in ["bodies", "instances"] {
        let listed = query(&doc, json!({"query": ask}));
        let of: Vec<&Value> = listed
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row.get("reference_of"))
            .collect();
        assert_eq!(of, [&structure], "{ask}");
    }

    let all = json!({"cmd": "export", "path": "all.obj"});
    let visible = json!({"cmd": "export", "path": "all.obj", "visible": true});
    let single = json!({"cmd": "save_as_single_body",
                        "path": dir.join("single.mitcad").to_string_lossy()});
    for ask in [&all, &visible, &single] {
        let answer = command(&mut doc, ask.clone());
        assert_eq!(answer["left_out"], json!([row]), "{ask}");
    }
    // Hidden, it is not among the visible bodies, reference or not.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F1.b0", "visible": false}),
    );
    assert_eq!(command(&mut doc, all)["left_out"], json!([row]));
    let answer = command(&mut doc, visible);
    assert!(answer.get("left_out").is_none(), "{answer}");
    assert_eq!(command(&mut doc, single)["left_out"], Value::Null);
    remove_temp(&dir);
}

/// A component's Kind is that of the bodies made: with the structure's parts
/// in components of their own, the design's own bodies are the wing and an
/// imported one.
#[test]
fn a_components_kind_is_not_the_reference_wings() {
    let mut doc = spar_only();
    edit(&mut doc, "F2", |def| def["output"] = json!("components")).unwrap();
    assert_eq!(
        doc.component_kind(ComponentUid::ROOT, None),
        ComponentKind::Solid
    );
    let brep = serde_json::to_value(Brep::new(b"6 bolt".to_vec())).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "base", "source": "bolt.step",
               "bodies": [{"name": "Bolt", "brep": brep}]}}),
    );
    assert_eq!(
        doc.component_kind(ComponentUid::ROOT, None),
        ComponentKind::Imported
    );
    edit(&mut doc, "F2", |def| def["source_use"] = json!("physical")).unwrap();
    assert_eq!(
        doc.component_kind(ComponentUid::ROOT, None),
        ComponentKind::Mixed
    );
}

/// A nested part has its component's name alone when it is the only body made
/// of it. The spar of 600 mm goes on no sheet of 300 mm, and the issue names
/// it.
#[test]
fn a_nested_part_is_not_named_beside_the_reference_wing() {
    let dir = unique_temp_dir("7196-nest");
    let mut source = spar_only();
    for (use_, alone) in [("reference", true), ("physical", false)] {
        edit(&mut source, "F2", |def| def["source_use"] = json!(use_)).unwrap();
        write(&dir, SOURCE, &source);
        let (mut doc, component) = linking(&dir, SOURCE, &[]);
        let spar = doc
            .component_bodies(component)
            .into_iter()
            .find(|body| doc.body_name(*body) == "Main Spar")
            .unwrap();
        let nested = command(
            &mut doc,
            json!({"cmd": "nest_parts", "parts": [{"body": spar}],
                   "stocks": [{"kind": "rectangle", "width": 300, "height": 200}]}),
        );
        let name = doc.assembly().name(component);
        let expected = if alone {
            name
        } else {
            format!("{name}/Main Spar")
        };
        assert_eq!(nested["issues"][0]["name"], expected.as_str(), "{nested}");
    }
    remove_temp(&dir);
}

/// The one body made is the one that a simulation meshes when none is named.
/// The kernel gives no triangles, so that the answer names the body chosen
/// and nothing is meshed: a volume mesh of the 600 mm spar is long work that
/// says nothing about the choice (mitcad#7469).
/// `cli.simulation_glyphs_sections` meshes a body by this query.
#[test]
fn a_simulation_mesh_takes_the_only_body_that_is_made() {
    let mut doc = spar_only();
    doc.kernel().fail.borrow_mut().insert("triangle_mesh_faces");
    let refused = |doc: &Document<MockKernel>| {
        doc.query(r#"{"query": "simulation_mesh_body"}"#)
            .unwrap_err()
            .to_string()
    };
    let chosen = refused(&doc);
    assert!(
        chosen.contains("Main Spar cannot be meshed: its faces could not be triangulated"),
        "{chosen}"
    );
    edit(&mut doc, "F2", |def| def["source_use"] = json!("physical")).unwrap();
    let both = refused(&doc);
    assert!(both.contains("name the body to mesh"), "{both}");
}

/// The material of a body, when it has one of its own; None when its
/// component or nothing gives it one.
fn material_of(doc: &Document<MockKernel>, body: BodyUid) -> Option<String> {
    let (material, source) = doc.body_material(body, None);
    (source == MaterialSource::Body).then(|| material.id.clone())
}

/// [`material_of`] the body with this name.
#[track_caller]
fn own_material(doc: &Document<MockKernel>, name: &str) -> Option<String> {
    let bodies = doc.bodies();
    let one = bodies
        .iter()
        .find(|one| one.name == name)
        .unwrap_or_else(|| panic!("no body {name}"));
    material_of(doc, one.uid)
}

/// What a rib and the spar are made of.
#[track_caller]
fn made_of(doc: &Document<MockKernel>) -> [Option<String>; 2] {
    ["Rib 1", "Main Spar"].map(|name| own_material(doc, name))
}

/// Gives the ribs and the spar of the design's Wing Structure these
/// materials.
#[track_caller]
fn make_of(doc: &mut Document<MockKernel>, [rib, spar]: [&str; 2]) {
    let structure = doc
        .features()
        .find(|entry| entry.def.type_name() == "wing_structure")
        .map(|entry| entry.uid.to_string())
        .expect("a wing structure");
    edit(doc, &structure, |def| {
        def["ribs"][0]["material"] = json!(rib);
        def["spars"][0]["material"] = json!(spar);
    })
    .unwrap();
}

fn both(materials: [&str; 2]) -> [Option<String>; 2] {
    materials.map(|id| Some(id.to_owned()))
}

/// The materials that a Wing Structure gives its bodies come through a
/// plain link, one with the design's components and one with options, and
/// follow the file (mitcad#7693).
#[test]
fn linked_ribs_and_spars_follow_the_materials_of_their_structure() {
    let dir = unique_temp_dir("7693-linked");
    let options = vec![("parameters", json!({"Pitch": "150 mm"}))];
    for (output, more) in [
        ("bodies", Vec::new()),
        ("components", Vec::new()),
        ("bodies", options),
    ] {
        let mut source = built();
        edit(&mut source, "F2", |def| def["output"] = json!(output)).unwrap();
        write(&dir, SOURCE, &source);
        let (mut doc, _) = linking(&dir, SOURCE, &more);
        assert_eq!(
            made_of(&doc),
            both(["wood_balsa", "carbon_fiber"]),
            "{output} {more:?}"
        );
        make_of(&mut source, ["plywood_birch", "wood_spruce"]);
        write(&dir, SOURCE, &source);
        doc.update_links(Some(&dir)).unwrap();
        assert_eq!(
            made_of(&doc),
            both(["plywood_birch", "wood_spruce"]),
            "{output} {more:?}"
        );
    }
    remove_temp(&dir);
}

/// A joined structure is one body before and after a value of its link
/// changes, and has a material while all its parts have the same one: with
/// ribs 150 mm apart the rib of another material is not there any more
/// (mitcad#7693).
#[test]
fn a_linked_joined_structure_takes_its_material_with_other_values() {
    let dir = unique_temp_dir("7693-joined");
    let mut source = design(two_panels());
    // What touches is one solid.
    source.kernel().counts_solids.set(true);
    let mut def = structure();
    def["output"] = json!("joined");
    def["spars"][0]["material"] = json!("wood_balsa");
    def["overrides"] = json!([{"rib": "r1:p1.1", "material": "plywood_birch"}]);
    command(&mut source, json!({"cmd": "add_feature", "def": def}));
    let made = feature(&source, "F2");
    assert_eq!(made["status"], "ok", "{made}");
    write(&dir, SOURCE, &source);

    let kernel = MockKernel::default();
    kernel.counts_solids.set(true);
    let options = [("parameters", json!({"Pitch": "100 mm"}))];
    let (mut doc, component) = linking_in(kernel, &dir, SOURCE, &options);
    let bodies = doc.component_bodies(component);
    assert_eq!(own_material(&doc, "Ribs and Spars"), None);
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": component.to_string(),
               "parameters": {"Pitch": "150 mm"}}),
    );
    assert_eq!(doc.component_bodies(component), bodies);
    assert_eq!(
        own_material(&doc, "Ribs and Spars").as_deref(),
        Some("wood_balsa")
    );
    remove_temp(&dir);
}

/// The ribs and spars of a component replaced by a link to its saved design
/// keep the materials of their Wing Structure and follow the file
/// (mitcad#7693).
#[test]
fn a_structure_replaced_by_its_link_follows_the_files_materials() {
    let dir = unique_temp_dir("7693-replaced");
    write(&dir, SOURCE, &built());
    let (mut doc, component) = linking(&dir, SOURCE, &[("link", json!(false))]);
    // The link has the component's bodies in their order.
    let bodies = doc.component_bodies(component);
    let places = ["Rib 1", "Main Spar"].map(|name| {
        bodies
            .iter()
            .position(|body| doc.body_name(*body) == name)
            .unwrap_or_else(|| panic!("no body {name}"))
    });
    let path = dir.join("replaced.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component.to_string(),
               "path": path, "base": dir, "replace": true}),
    );
    let linked = doc.component_bodies(component);
    assert_eq!(linked.len(), bodies.len());
    let parts = places.map(|place| linked[place]);
    assert_eq!(
        parts.map(|body| material_of(&doc, body)),
        both(["wood_balsa", "carbon_fiber"])
    );

    let text = std::fs::read_to_string(&path).unwrap();
    let mut file = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
    file.kernel().stitch_closes.set(true);
    file.kernel().physical.set(true);
    file.recompute();
    make_of(&mut file, ["plywood_birch", "wood_spruce"]);
    file.save_file(&path, FileFormat::Auto).unwrap();
    doc.update_links(Some(&dir)).unwrap();
    assert_eq!(
        parts.map(|body| material_of(&doc, body)),
        both(["plywood_birch", "wood_spruce"])
    );
    remove_temp(&dir);
}
