// SPDX-License-Identifier: MIT
//! Wingtips, halves and separate bodies of a wing (mitcad#7196) with the
//! mock kernel: which faces and bodies there are and what they are called,
//! a wingtip's values as parameters, the operations that take one body, and
//! refusals. The shapes are the evaluated wing's (`core/wing/`) and OCCT's
//! (`cli.wing_tips`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, value: Value) -> Result<Value, String> {
    doc.command(&value.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let shown = value.to_string();
    run(doc, value).unwrap_or_else(|e| panic!("{shown}: {e}"))
}

#[track_caller]
fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A wing of two panels; the fields of `extra` beside its own.
fn wing(extra: Value) -> Value {
    let mut def = json!({"type": "wing", "plane": "xy", "root_chord": "300 mm",
        "root_profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                         "camber_position_ratio": "40 %", "thickness_ratio": "12 %"},
        "sections": [{"id": "p1", "span": "400 mm", "chord": "240 mm"},
                     {"id": "p2", "name": "Outer", "span": "300 mm", "chord": "160 mm",
                      "dihedral_angle": "5 deg"}],
        "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        def[key] = item.clone();
    }
    def
}

/// A design with the wing F1, computed.
#[track_caller]
fn design(def: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().stitch_closes.set(true);
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    ok(&doc);
    doc
}

/// The wing is computed; its definition.
#[track_caller]
fn ok(doc: &Document<MockKernel>) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(feature["status"], "ok", "{feature}");
    feature["def"].clone()
}

#[track_caller]
fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let mut names: Vec<String> = query(doc, json!({"query": "faces", "body": body}))
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|face| face["names"].as_array().unwrap().clone())
        .map(|name| name.as_str().unwrap().replace("F1:", ""))
        .collect();
    names.sort_unstable();
    names
}

/// The bodies' numbers and names.
fn bodies(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|body| (text(&body["uid"]), text(&body["name"])))
        .collect()
}

/// The sides of the two panels, on the mirrored half with its key.
fn sides(mirrored: bool) -> Vec<String> {
    let (first, second) = if mirrored {
        ("(m)", "(p2,m)")
    } else {
        ("", "(p2)")
    };
    ["lower", "trailing_edge", "upper"]
        .iter()
        .flat_map(|name| [format!("{name}{first}"), format!("{name}{second}")])
        .collect()
}

fn sorted(mut names: Vec<String>, more: &[&str]) -> Vec<String> {
    names.extend(more.iter().map(|name| (*name).to_owned()));
    names.sort_unstable();
    names
}

const TIP_SIDES: [&str; 3] = ["wingtip_lower", "wingtip_trailing_edge", "wingtip_upper"];

#[test]
fn every_wingtip_has_its_faces() {
    let tips: [(Value, &[&str]); 6] = [
        (json!({"type": "flat"}), &["tip"]),
        (
            json!({"type": "beveled"}),
            &[
                "wingtip_lower",
                "wingtip_trailing_edge",
                "wingtip_upper",
                "tip",
            ],
        ),
        (
            json!({"type": "rounded"}),
            &["wingtip_side", "wingtip_trailing_edge"],
        ),
        (json!({"type": "elliptical"}), &TIP_SIDES),
        (
            json!({"type": "raked"}),
            &[
                "wingtip_lower",
                "wingtip_trailing_edge",
                "wingtip_upper",
                "tip",
            ],
        ),
        (json!({"type": "pointed"}), &TIP_SIDES),
    ];
    for (tip, own) in tips {
        let doc = design(wing(json!({"wingtip": tip})));
        let expected = sorted(sorted(sides(false), own), &["root"]);
        assert_eq!(faces(&doc, "F1.b0"), expected, "{tip}");
        assert_eq!(bodies(&doc).len(), 1, "{tip}");
    }
    // A flat end is what a wing without a wingtip has.
    let doc = design(wing(json!({"wingtip": {"type": "flat"}})));
    assert!(ok(&doc).get("wingtip").is_none());
}

/// Both halves in one: no wall at the root, and each half's own names.
#[test]
fn both_halves_are_one_body_without_a_root() {
    let doc = design(wing(json!({"symmetry": "both"})));
    let halves = [sides(false), sides(true)].concat();
    assert_eq!(faces(&doc, "F1.b0"), sorted(halves, &["tip", "tip(m)"]));
    assert_eq!(bodies(&doc), [("F1.b0".to_owned(), "Body1".to_owned())]);
    // The other half alone has the plain names.
    let doc = design(wing(json!({"symmetry": "mirrored"})));
    assert_eq!(faces(&doc, "F1.b0"), sorted(sides(false), &["root", "tip"]));
    let info = query(&doc, json!({"query": "wing_info", "uid": "F1"}));
    assert_eq!(info["stations"][2]["point"][2], -700.0);
}

#[test]
fn separate_bodies_have_their_numbers_and_names() {
    let named = |doc: &Document<MockKernel>, expected: &[(&str, &str)]| {
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(uid, name)| ((*uid).to_owned(), (*name).to_owned()))
            .collect();
        assert_eq!(bodies(doc), expected);
    };
    let doc = design(wing(json!({"symmetry": "both", "bodies": "halves"})));
    named(
        &doc,
        &[("F1.b0", "Wing1"), ("F1.b500000", "Wing1 (mirrored)")],
    );
    assert_eq!(faces(&doc, "F1.b0"), sorted(sides(false), &["root", "tip"]));
    assert_eq!(
        faces(&doc, "F1.b500000"),
        sorted(sides(true), &["root(m)", "tip(m)"])
    );

    let tip = json!({"type": "pointed", "separate_body": true});
    let doc = design(wing(
        json!({"symmetry": "both", "bodies": "panels", "wingtip": tip}),
    ));
    named(
        &doc,
        &[
            ("F1.b1", "Wing1 Panel 1"),
            ("F1.b2", "Wing1 Outer"),
            ("F1.b499000", "Wing1 Wingtip"),
            ("F1.b500001", "Wing1 Panel 1 (mirrored)"),
            ("F1.b500002", "Wing1 Outer (mirrored)"),
            ("F1.b999000", "Wing1 Wingtip (mirrored)"),
        ],
    );
    assert_eq!(
        faces(&doc, "F1.b1"),
        ["end(p1)", "lower", "root", "trailing_edge", "upper"]
    );
    assert_eq!(
        faces(&doc, "F1.b500002"),
        [
            "end(p2,m)",
            "lower(p2,m)",
            "start(p2,m)",
            "trailing_edge(p2,m)",
            "upper(p2,m)"
        ]
    );
    let tip = TIP_SIDES.map(str::to_owned).to_vec();
    assert_eq!(faces(&doc, "F1.b499000"), sorted(tip, &["wingtip_base"]));
}

fn folders(doc: &Document<MockKernel>, bodies: &[&str]) -> Vec<Option<String>> {
    bodies
        .iter()
        .map(|uid| doc.body_attributes(uid.parse().unwrap()).folder)
        .collect()
}

/// The bodies of a wing of several are in a folder with its name, which
/// follows the wing's; one that is a single body is in none, and one that a
/// person put elsewhere stays there.
#[test]
fn several_bodies_are_in_the_wings_folder() {
    let all = ["F1.b1", "F1.b2", "F1.b499000"];
    let tip = json!({"type": "pointed", "separate_body": true});
    let several = wing(json!({"bodies": "panels", "wingtip": tip}));
    let mut doc = design(several.clone());
    let named = |name: &str| Some(name.to_owned());
    let before = doc.to_json();
    assert_eq!(folders(&doc, &all), vec![named("Wing1"); 3]);
    doc.rename_feature("F1".parse().unwrap(), "Main Wing")
        .unwrap();
    assert_eq!(folders(&doc, &all), vec![named("Main Wing"); 3]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);

    let second = "F1.b2".parse().unwrap();
    doc.set_body_folder(second, Some("Outside")).unwrap();
    doc.rename_feature("F1".parse().unwrap(), "Main Wing")
        .unwrap();
    assert_eq!(
        folders(&doc, &all),
        [named("Main Wing"), named("Outside"), named("Main Wing")]
    );
    let saved = doc.to_json();
    let kernel = MockKernel::default();
    kernel.stitch_closes.set(true);
    let mut opened = Document::from_json(&saved, kernel).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), saved);

    // One body again, and several once more.
    let edit = |doc: &mut Document<MockKernel>, def: &Value| {
        command(doc, json!({"cmd": "edit_feature", "uid": "F1", "def": def}));
        ok(doc);
    };
    let mut doc = design(wing(json!({})));
    assert_eq!(folders(&doc, &["F1.b0"]), [None]);
    edit(&mut doc, &several);
    assert_eq!(folders(&doc, &all), vec![named("Wing1"); 3]);
    edit(&mut doc, &wing(json!({})));
    assert_eq!(
        folders(&doc, &["F1.b0", "F1.b1", "F1.b2", "F1.b499000"]),
        vec![None; 4]
    );
    // Panels of a wing that has only one are one body.
    let mut one = wing(json!({"bodies": "panels"}));
    one["sections"].as_array_mut().unwrap().truncate(1);
    let doc = design(one);
    assert_eq!(folders(&doc, &["F1.b1"]), [None]);
}

fn without_folders(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.remove("folder");
            fields.values_mut().for_each(without_folders);
        }
        Value::Array(items) => items.iter_mut().for_each(without_folders),
        _ => {}
    }
}

/// A design from before the folders is not changed by an edit that has
/// nothing to do with where its bodies are.
#[test]
fn bodies_without_the_folder_stay_so() {
    let doc = design(wing(json!({"symmetry": "both", "bodies": "halves"})));
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    without_folders(&mut file);
    let kernel = MockKernel::default();
    kernel.stitch_closes.set(true);
    let mut opened = Document::from_json(&file.to_string(), kernel).unwrap();
    opened.recompute();
    let halves = ["F1.b0", "F1.b500000"];
    assert_eq!(folders(&opened, &halves), [None, None]);
    opened
        .rename_feature("F1".parse().unwrap(), "Main Wing")
        .unwrap();
    assert_eq!(folders(&opened, &halves), [None, None]);
}

/// The wingtip's values are parameters that other features can use, and one
/// left out has the default of its type.
#[test]
fn a_wingtips_values_are_parameters() {
    let tip = json!({"type": "raked", "extension": "Tip = 40 mm", "sweep_angle": "30 deg",
                     "chord_ratio": "60 %"});
    let mut doc = design(wing(json!({"wingtip": tip})));
    let block = json!({"type": "box", "plane": "xy", "corner": [500, 0], "length": "Tip / 2",
                       "width": 10, "height": 10, "operation": "new_body"});
    command(&mut doc, json!({"cmd": "add_feature", "def": block}));
    let value = |doc: &Document<MockKernel>, name: &Value| {
        query(doc, json!({"query": "parameters"}))
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == *name)
            .unwrap()["value"]
            .as_f64()
            .unwrap()
    };
    let length = query(&doc, json!({"query": "feature", "uid": "F2"}))["def"]["length"].clone();
    assert!((value(&doc, &length) - 20.0).abs() < 1e-9);
    let ratio = ok(&doc)["wingtip"]["chord_ratio"].clone();
    assert!((value(&doc, &ratio) - 0.6).abs() < 1e-12);
    let with_tip = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "wing_info", "uid": "F1"}))["half_span_with_tip"]
            .as_f64()
            .unwrap()
    };
    assert!((with_tip(&doc) - 740.0).abs() < 1e-9);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Tip", "value": 60}),
    );
    ok(&doc);
    assert!((value(&doc, &length) - 30.0).abs() < 1e-9);
    assert!((with_tip(&doc) - 760.0).abs() < 1e-9);

    // Half of the last chord, 160 mm.
    let doc = design(wing(json!({"wingtip": {"type": "pointed"}})));
    assert!((with_tip(&doc) - 780.0).abs() < 1e-9);
}

/// One joined wing is a body like any other; several are new bodies only.
#[test]
fn only_a_joined_wing_is_combined_with_bodies() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().stitch_closes.set(true);
    let block = json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 100,
                       "width": 100, "height": 100, "operation": "new_body"});
    command(&mut doc, json!({"cmd": "add_feature", "def": block}));
    let saved = doc.to_json();
    let joined = |extra: Value| {
        let mut def = wing(extra);
        def["operation"] = json!("join");
        def["participants"] = json!(["F1.b0"]);
        json!({"cmd": "add_feature", "def": def})
    };
    for (extra, says) in [
        (json!({"bodies": "panels"}), "new body"),
        (
            json!({"wingtip": {"type": "rounded", "separate_body": true}}),
            "new body",
        ),
        (json!({"bodies": "halves"}), "both halves"),
        (
            json!({"wingtip": {"type": "rounded", "rotation_angle": 1}}),
            "rotation_angle",
        ),
        (
            json!({"wingtip": {"type": "pointed", "extension": "0 mm"}}),
            "wingtip",
        ),
        // Turned so far that its lower edge would lie inside the panel.
        (
            json!({"wingtip": {"type": "beveled", "extension": "5 mm"}}),
            "use a longer extension or a smaller angle",
        ),
    ] {
        let value = joined(extra);
        let error = run(&mut doc, value.clone()).unwrap_err();
        assert!(error.contains(says), "{value}: {error}");
        assert_eq!(doc.to_json(), saved, "{value}");
    }
    let added = command(&mut doc, joined(json!({"symmetry": "both"})));
    let feature = query(&doc, json!({"query": "feature", "uid": added["uid"]}));
    assert_eq!(feature["status"], "ok", "{feature}");
    assert_eq!(doc.bodies().len(), 1);
}
