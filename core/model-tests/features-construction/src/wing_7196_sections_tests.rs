// SPDX-License-Identifier: MIT
//! A wing of several sections (mitcad#7196) in the timeline, with the mock
//! kernel: a single panel is saved as before; the edits of the sections keep
//! parameters, formulas and faces in one undo step; the queries `wing_sections` and
//! `wing_info`; and refusals that leave the design as it was. The numbers
//! are worked out by hand: a chord and an incidence change evenly along a
//! panel, and a place goes along a straight line.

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

fn ask(doc: &Document<MockKernel>, value: &Value) -> Result<Value, String> {
    doc.query(&value.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    ask(doc, &value).unwrap_or_else(|e| panic!("{value}: {e}"))
}

fn naca(thickness: &str) -> Value {
    json!({"type": "naca_four_digit", "camber_ratio": "2 %",
           "camber_position_ratio": "40 %", "thickness_ratio": thickness})
}

/// One panel in the fields it always had.
fn single() -> Value {
    json!({"type": "wing", "plane": "xy", "span": "800 mm",
           "root_chord": "RootChord = 300 mm", "tip_chord": "RootChord * 0.6",
           "sweep_angle": "12 deg", "twist_angle": "-4 deg", "root_profile": naca("Thick = 12 %"),
           "operation": "new_body"})
}

/// Two panels of a half span that is a parameter.
fn cranked() -> Value {
    json!({"type": "wing", "plane": "xy", "root_chord": "RootChord = 300 mm",
           "root_profile": naca("Thick = 12 %"),
           "sections": [
               {"id": "p1", "name": "Inner", "span": "HalfSpan * 0.6", "chord": "RootChord * 0.8"},
               {"id": "p2", "span": "HalfSpan * 0.4", "sweep_angle": "45 deg",
                "chord": "120 mm", "twist_angle": "-2 deg"}],
           "operation": "new_body"})
}

/// A design with the parameter HalfSpan, 1 m, and the wing F1.
#[track_caller]
fn design(def: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().stitch_closes.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "HalfSpan", "expression": "1000 mm"}),
    );
    let added = command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    assert_eq!(added["uid"], "F1");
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

/// An edit of F1's sections; the section it answers.
#[track_caller]
fn edit(doc: &mut Document<MockKernel>, fields: Value) -> String {
    let mut value = fields;
    value["cmd"] = json!("edit_wing_sections");
    value["uid"] = json!("F1");
    let answer = command(doc, value);
    answer["section"].as_str().unwrap().to_owned()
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

#[track_caller]
fn near(found: &Value, expected: f64) {
    let found = found.as_f64().unwrap();
    assert!((found - expected).abs() < 1e-9, "{found}, not {expected}");
}

fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let mut names: Vec<String> = query(doc, json!({"query": "faces", "body": "F1.b0"}))
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|face| face["names"].as_array().unwrap().clone())
        .map(|name| name.as_str().unwrap().replace("F1:", ""))
        .collect();
    names.sort_unstable();
    names
}

fn ids(def: &Value) -> Vec<String> {
    def["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|section| section["id"].as_str().unwrap().to_owned())
        .collect()
}

/// A wing of one panel has none of the new fields, in the answers and in the
/// file, and it is still the kernel's loft.
#[test]
fn a_single_panel_is_saved_and_made_as_before() {
    let doc = design(single());
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    // A feature's fields stand beside its uid, name and type.
    let stored = file["features"][0].as_object().unwrap();
    let mut fields: Vec<&str> = stored.keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        [
            "center",
            "name",
            "operation",
            "plane",
            "root_chord",
            "root_profile",
            "span",
            "sweep_angle",
            "tip_chord",
            "twist_angle",
            "type",
            "uid"
        ]
    );
    let def = ok(&doc);
    for field in [
        "span",
        "root_chord",
        "tip_chord",
        "sweep_angle",
        "twist_angle",
    ] {
        assert!(stored[field].is_string(), "{field}: {stored:?}");
        assert_eq!(stored[field], def[field], "{field}");
    }
    assert_eq!(stored["root_chord"], "RootChord");
    assert_eq!(
        faces(&doc),
        ["lower", "root", "tip", "trailing_edge", "upper"]
    );
    assert!(
        doc.kernel()
            .specs
            .borrow()
            .iter()
            .any(|spec| spec.starts_with("loft "))
    );
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), saved);
}

/// The first edit of a single panel keeps its parameters: the panel is `p1`.
#[test]
fn a_single_panel_gets_a_second_one_and_keeps_its_parameters() {
    let mut doc = design(single());
    let before = ok(&doc);
    let saved = doc.to_json();
    assert_eq!(edit(&mut doc, json!({"op": "add"})), "p2");
    let after = ok(&doc);
    assert_eq!(ids(&after), ["p1", "p2"]);
    let [first, second] = [0, 1].map(|i| after["sections"][i].clone());
    for (old, new) in [
        ("span", "span"),
        ("tip_chord", "chord"),
        ("sweep_angle", "sweep_angle"),
        ("twist_angle", "twist_angle"),
    ] {
        assert_eq!(first[new], before[old], "{old}");
        assert!(after.get(old).is_none(), "{after}");
    }
    // The new one goes on as the last did, with parameters of its own.
    assert_ne!(second["span"], first["span"]);
    near(&parameter(&doc, &second["span"])["value"], 800.0);
    near(
        &parameter(&doc, &second["sweep_angle"])["value"],
        12f64.to_radians(),
    );
    assert!(second.get("chord").is_none(), "{second}");
    assert_eq!(
        faces(&doc),
        [
            "lower",
            "lower(p2)",
            "root",
            "tip",
            "trailing_edge",
            "trailing_edge(p2)",
            "upper",
            "upper(p2)"
        ]
    );
    // One undo step.
    let edited = doc.to_json();
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), saved);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), edited);
}

#[test]
fn a_split_keeps_formulas_parameters_and_what_uses_them() {
    let mut doc = design(cranked());
    let before = ok(&doc);
    let span = before["sections"][0]["span"].clone();
    // Used elsewhere.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Rib", "expression": "RootChord * Thick"}),
    );
    assert_eq!(
        edit(
            &mut doc,
            json!({"op": "split", "section": "p1", "at_ratio": "25 %"})
        ),
        "p3"
    );
    let after = ok(&doc);
    assert_eq!(ids(&after), ["p3", "p1", "p2"]);
    assert_eq!(after["sections"][2], before["sections"][1]);
    let [inner, outer] = [0, 1].map(|i| after["sections"][i].clone());
    assert_eq!(outer["name"], "Inner");
    assert_eq!(outer["span"], span);
    let of = |value: &Value| {
        let found = parameter(&doc, value);
        (
            found["expression"].as_str().unwrap().to_owned(),
            found["value"].as_f64().unwrap(),
        )
    };
    let (text, value) = of(&inner["span"]);
    assert_eq!(text, "(HalfSpan * 0.6) * 0.25");
    assert!((value - 150.0).abs() < 1e-9, "{value}");
    let (text, value) = of(&outer["span"]);
    assert_eq!(text, "(HalfSpan * 0.6) * 0.75");
    assert!((value - 450.0).abs() < 1e-9, "{value}");
    // From 300 to 240 mm, a quarter of the way.
    assert!((of(&inner["chord"]).1 - 285.0).abs() < 1e-9);
    assert_eq!(of(&outer["chord"]).0, "RootChord * 0.8");
    // The formulas still follow.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "HalfSpan", "value": 2000}),
    );
    near(&parameter(&doc, &outer["span"])["value"], 900.0);
    near(&parameter(&doc, &json!("Rib"))["value"], 36.0);
    ok(&doc);
}

/// The formula and the value of a parameter, by its name in a slot.
fn known(doc: &Document<MockKernel>, name: &Value) -> (String, f64) {
    let found = parameter(doc, name);
    let text = found["expression"].as_str().unwrap().to_owned();
    (text, found["value"].as_f64().unwrap())
}

#[track_caller]
fn has(doc: &Document<MockKernel>, name: &Value, text: &str, value: f64) {
    let (found, number) = known(doc, name);
    assert_eq!(found, text);
    assert!(
        (number - value).abs() < 1e-9,
        "{name}: {number}, not {value}"
    );
}

/// The other values that use the divided span or twist keep theirs, and
/// the link: also one that is the same parameter.
#[test]
fn a_split_leaves_what_uses_the_span_and_the_twist() {
    let mut def = single();
    def["span"] = json!("Span = 800 mm");
    def["tip_chord"] = json!("Span / 4");
    def["twist_angle"] = json!("Wash = -4 deg");
    def["wingtip"] = json!({"type": "raked", "extension": "TipOut = Span / 40",
                            "height": "TipOut / 4", "rotation_angle": "Wash"});
    let mut doc = design(def);
    let before = ok(&doc);
    assert_eq!(before["wingtip"]["rotation_angle"], "Wash");
    let saved = doc.to_json();
    let fields = json!({"op": "split", "section": "p1", "at_ratio": "25 %"});
    assert_eq!(edit(&mut doc, fields), "p2");
    let after = ok(&doc);
    let outer = &after["sections"][1];
    assert_eq!(
        (&outer["span"], &outer["twist_angle"]),
        (&json!("Span"), &json!("Wash"))
    );
    has(&doc, &outer["span"], "600 mm", 600.0);
    has(&doc, &outer["twist_angle"], "-3 deg", (-3f64).to_radians());
    has(&doc, &outer["chord"], "(Span / 0.75) / 4", 200.0);
    let tip = &after["wingtip"];
    has(&doc, &tip["extension"], "(Span / 0.75) / 40", 20.0);
    // It uses the extension, whose value stays.
    has(&doc, &tip["height"], "TipOut / 4", 5.0);
    has(
        &doc,
        &tip["rotation_angle"],
        "Wash / 0.75",
        (-4f64).to_radians(),
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Span", "value": 1200}),
    );
    near(&parameter(&doc, &outer["chord"])["value"], 400.0);
    for _ in 0..2 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(doc.to_json(), saved);
}

/// Something outside the wing would get another value: refused, with the
/// parameter's name and the way out.
#[test]
fn a_split_does_not_change_what_is_outside_the_wing() {
    let split = json!({"cmd": "edit_wing_sections", "uid": "F1", "op": "insert",
                       "section": "p1"});
    for (field, value, name, user) in [
        (
            "span",
            "Span = 800 mm",
            "Span",
            json!({"cmd": "add_parameter", "name": "Rib", "expression": "Span / 10"}),
        ),
        (
            "twist_angle",
            "Wash = -4 deg",
            "Wash",
            json!({"cmd": "add_parameter", "name": "Turn", "expression": "Wash * 2"}),
        ),
        (
            "span",
            "Span = 800 mm",
            "Span",
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": [500, 0], "length": "Span", "width": 10, "height": 10,
                   "operation": "new_body"}}),
        ),
    ] {
        let mut def = single();
        def[field] = json!(value);
        let mut doc = design(def);
        command(&mut doc, user);
        let saved = doc.to_json();
        let error = run(&mut doc, split.clone()).unwrap_err();
        assert!(error.contains(&format!("“{name}”")), "{error}");
        assert!(error.contains("make a user parameter"), "{error}");
        assert_eq!(doc.to_json(), saved);
        // A panel's unsaved definition of that wing likewise.
        let mut asked = split.clone();
        let fields = asked.as_object_mut().unwrap();
        fields.remove("cmd");
        fields.insert("query".to_owned(), json!("wing_sections"));
        let error = ask(&doc, &asked).unwrap_err();
        assert!(error.contains(&format!("“{name}”")), "{error}");
    }
}

/// A name that a removed section gave: in a stored wing its parameter
/// stays while a formula uses it, in a definition the value moves.
#[test]
fn a_removed_section_leaves_the_names_others_use() {
    let mut def = cranked();
    def["sections"][0]["chord"] = json!("C1 = 240 mm");
    def["sections"][1]["chord"] = json!("C1 * 0.8");
    let mut doc = design(def.clone());
    let fields = json!({"op": "remove", "section": "p1"});
    assert_eq!(edit(&mut doc, fields), "p2");
    let chord = ok(&doc)["sections"][0]["chord"].clone();
    has(&doc, &chord, "C1 * 0.8", 192.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "C1", "value": 250}),
    );
    near(&parameter(&doc, &chord)["value"], 200.0);
    let saved = doc.to_json();
    let kernel = MockKernel::default();
    kernel.stitch_closes.set(true);
    let mut opened = Document::from_json(&saved, kernel).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), saved);

    let mut doc = Document::new(MockKernel::default());
    doc.kernel().stitch_closes.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "HalfSpan", "expression": "1000 mm"}),
    );
    let answer = query(
        &doc,
        json!({"query": "wing_sections", "def": def, "op": "remove", "section": "p1"}),
    );
    assert_eq!(answer["def"]["sections"][0]["chord"], "(240 mm) * 0.8");
    // It is a wing as it stands.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": answer["def"]}),
    );
    let chord = ok(&doc)["sections"][0]["chord"].clone();
    near(&parameter(&doc, &chord)["value"], 192.0);
}

/// The section after a removed one keeps the airfoil and the chord it
/// followed, with their parameters.
#[test]
fn a_removed_section_s_airfoil_and_chord_go_to_the_one_that_followed() {
    let mut def = cranked();
    def["sections"][1]["chord"] = json!("C2 = 200 mm");
    def["sections"][1]["profile"] = naca("Thin = 10 %");
    let third = json!({"id": "p3", "span": "100 mm"});
    def["sections"].as_array_mut().unwrap().push(third);
    let mut doc = design(def);
    let stations = |doc: &Document<MockKernel>| {
        let info = query(doc, json!({"query": "wing_info", "uid": "F1"}));
        info["stations"].as_array().unwrap().clone()
    };
    let before = stations(&doc);
    assert_eq!(
        edit(&mut doc, json!({"op": "remove", "section": "p2"})),
        "p3"
    );
    let after = ok(&doc);
    assert_eq!(ids(&after), ["p1", "p3"]);
    let last = &after["sections"][1];
    assert_eq!(last["chord"], "C2");
    assert_eq!(last["profile"]["thickness_ratio"], "Thin");
    let now = stations(&doc);
    for field in ["chord", "profile"] {
        assert_eq!(now[2][field], before[3][field], "{field}");
        assert_eq!(now[1][field], before[1][field], "{field}");
    }
}

#[test]
fn sections_are_named_moved_copied_and_removed() {
    let mut doc = design(cranked());
    let before = ok(&doc);
    let fields = json!({"op": "rename", "section": "p2", "name": "Outer", "station_name": "Tip"});
    assert_eq!(edit(&mut doc, fields), "p2");
    let named = ok(&doc);
    assert_eq!(named["sections"][1]["name"], "Outer");
    assert_eq!(named["sections"][1]["span"], before["sections"][1]["span"]);
    let fields = json!({"op": "rename", "section": "root", "name": "Fuselage"});
    assert_eq!(edit(&mut doc, fields), "root");
    assert_eq!(ok(&doc)["root_name"], "Fuselage");

    // An airfoil of its own, thinner than the root's by its own parameter.
    let fields = json!({"op": "copy_profile", "section": "p2", "from": "root"});
    assert_eq!(edit(&mut doc, fields), "p2");
    let thickness = ok(&doc)["sections"][1]["profile"]["thickness_ratio"].clone();
    assert_ne!(thickness, "Thick");
    near(&parameter(&doc, &thickness)["value"], 0.12);
    let fields = json!({"op": "reset_profile", "section": "p2", "profile": "root"});
    edit(&mut doc, fields);
    assert_eq!(ok(&doc)["sections"][1]["profile"], "root");

    assert_eq!(
        edit(&mut doc, json!({"op": "duplicate", "section": "p1"})),
        "p3"
    );
    assert_eq!(ids(&ok(&doc)), ["p1", "p3", "p2"]);
    assert_eq!(
        edit(&mut doc, json!({"op": "move", "section": "p3", "to": 2})),
        "p3"
    );
    let moved = ok(&doc);
    assert_eq!(ids(&moved), ["p1", "p2", "p3"]);
    // The faces are the panels', wherever they stand.
    assert!(faces(&doc).contains(&"upper(p3)".to_owned()));
    assert_eq!(moved["sections"][0], before["sections"][0]);
    assert_eq!(
        edit(&mut doc, json!({"op": "remove", "section": "p3"})),
        "p2"
    );
    assert_eq!(
        edit(&mut doc, json!({"op": "insert", "section": "p2"})),
        "p3"
    );
    let inserted = ok(&doc);
    assert_eq!(ids(&inserted), ["p1", "p3", "p2"]);
    near(
        &parameter(&doc, &inserted["sections"][1]["span"])["value"],
        200.0,
    );
    // Saved and opened as it is.
    let saved = doc.to_json();
    let kernel = MockKernel::default();
    kernel.stitch_closes.set(true);
    let mut opened = Document::from_json(&saved, kernel).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), saved);
    assert_eq!(ok(&opened), inserted);
}

/// Refused in words, and the design is as it was.
#[test]
fn what_a_wing_cannot_have_leaves_the_design_as_it_was() {
    let mut doc = design(cranked());
    let saved = doc.to_json();
    let mut definition = cranked();
    definition["root_chord"] = json!("300 mm");
    definition["root_profile"] = naca("12 %");
    definition["sections"][0]["chord"] = json!("240 mm");
    let with = |change: &dyn Fn(&mut Value)| {
        let mut def = definition.clone();
        change(&mut def);
        json!({"cmd": "add_feature", "def": def})
    };
    let edit = |fields: Value| {
        let mut value = fields;
        value["cmd"] = json!("edit_wing_sections");
        value["uid"] = json!("F1");
        value
    };
    for (value, says) in [
        (
            with(&|def| def["sections"][1]["incidence_angle"] = json!("1 deg")),
            "either an incidence or a twist",
        ),
        (with(&|def| def["span"] = json!("1 m")), "not both"),
        (
            with(&|def| def["sections"] = json!([])),
            "a wing needs a span",
        ),
        (
            with(&|def| def["sections"][1]["id"] = json!("p1")),
            "same id",
        ),
        (
            with(&|def| def["sections"][1]["id"] = json!("p500")),
            "p1 to p499",
        ),
        (
            with(&|def| def["sections"][1]["span"] = json!("-400 mm")),
            "same side",
        ),
        // A length where an angle is asked for, and a value of itself.
        (
            with(&|def| def["sections"][1]["sweep_angle"] = json!("5 mm")),
            "sweep_angle",
        ),
        (
            with(&|def| def["sections"][1]["span"] = json!("Loop = Loop * 2")),
            "Loop",
        ),
        (
            with(&|def| def["sections"][1]["profile"] = json!("next")),
            "next",
        ),
        (
            edit(json!({"op": "split", "section": "p1", "at_ratio": "100 %"})),
            "between its ends",
        ),
        (
            edit(json!({"op": "split", "section": "p1", "at_ratio": "5 mm"})),
            "at_ratio",
        ),
        (edit(json!({"op": "remove"})), "needs section"),
        (
            edit(json!({"op": "remove", "section": "p7"})),
            "no section p7",
        ),
        (
            edit(json!({"op": "remove", "section": "root"})),
            "no section",
        ),
        (
            edit(json!({"op": "add", "section": "p1"})),
            "takes no section",
        ),
        (edit(json!({"op": "move", "section": "p1"})), "needs to"),
        (edit(json!({"op": "twist"})), "twist"),
    ] {
        let error = run(&mut doc, value.clone()).unwrap_err();
        assert!(error.contains(says), "{value}: {error}");
        assert_eq!(doc.to_json(), saved, "{value}");
    }
}

/// A panel's unsaved definition: only what the edit changes is another.
#[test]
fn a_definition_is_edited_with_its_texts() {
    let doc = design(cranked());
    let saved = doc.to_json();
    let mut def = cranked();
    def["root_chord"] = json!("Chord = 250 mm");
    def["sections"][0]["chord"] = json!("Chord * 0.8");
    def["sections"][1]["twist_axis_ratio"] = json!("30 %");
    let answer = query(
        &doc,
        json!({"query": "wing_sections", "def": def, "op": "insert", "section": "p2"}),
    );
    assert_eq!(answer["section"], "p3");
    let after = &answer["def"];
    assert_eq!(after["type"], "wing");
    for same in ["plane", "root_chord", "root_profile", "operation"] {
        assert_eq!(after[same], def[same], "{same}");
    }
    assert_eq!(after["sections"][0], def["sections"][0]);
    let [inner, outer] = [1, 2].map(|i| &after["sections"][i]);
    assert_eq!(inner["span"], "(HalfSpan * 0.4) * 0.5");
    // Halfway from 200 to 120 mm.
    assert_eq!(inner["chord"], "160 mm");
    assert_eq!(outer["chord"], "120 mm");
    assert_eq!(outer["twist_axis_ratio"], "30 %");
    assert_eq!(outer["sweep_angle"], "45 deg");
    // Without a type none comes back.
    def.as_object_mut().unwrap().remove("type");
    let answer = query(
        &doc,
        json!({"query": "wing_sections", "def": def, "op": "add"}),
    );
    assert!(answer["def"].get("type").is_none(), "{answer}");
    // Of a wing by its parameters' names.
    let answer = query(
        &doc,
        json!({"query": "wing_sections", "uid": "F1", "op": "remove", "section": "p1"}),
    );
    assert_eq!(answer["section"], "p2");
    assert_eq!(answer["def"]["sections"][0], ok(&doc)["sections"][1]);
    let error = ask(&doc, &json!({"query": "wing_sections", "op": "add"})).unwrap_err();
    assert!(error.contains("uid or a definition"), "{error}");
    let box_def = json!({"type": "box"});
    let error = ask(&doc, &json!({"query": "wing_info", "def": box_def})).unwrap_err();
    assert!(error.contains("not a wing"), "{error}");
    assert_eq!(doc.to_json(), saved);
}

/// Between two different airfoils a split makes a stored section, with the
/// knots of its curves: the file has it to the last digit.
#[test]
fn a_split_between_two_airfoils_is_saved_with_its_curves() {
    let mut def = cranked();
    def["sections"][1]["profile"] = naca("9 %");
    def["trailing_edge"] = json!({"type": "sharp"});
    let mut doc = design(def);
    let fields = json!({"op": "split", "section": "p2", "at_ratio": "30 %"});
    assert_eq!(edit(&mut doc, fields), "p3");
    let after = ok(&doc);
    let inner = &after["sections"][1];
    assert_eq!(inner["profile"]["type"], "file");
    assert_eq!(inner["trailing_edge"]["type"], "standard");
    let stations = inner["profile"]["stations"].as_array().unwrap();
    assert!(stations.len() > 2, "{inner}");
    let saved = doc.to_json();
    let kernel = MockKernel::default();
    kernel.stitch_closes.set(true);
    let mut opened = Document::from_json(&saved, kernel).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), saved);
    assert_eq!(ok(&opened), after);
    // Split again, the stored section is one of the two.
    let fields = json!({"op": "insert", "section": "p2"});
    assert_eq!(edit(&mut doc, fields), "p4");
    ok(&doc);
}

#[track_caller]
fn at(point: &Value, expected: [f64; 3]) {
    for (k, value) in expected.into_iter().enumerate() {
        near(&point[k], value);
    }
}

#[test]
fn the_numbers_and_lines_of_a_wing() {
    let mut def = cranked();
    def["center"] = json!([10, 20]);
    def["incidence_angle"] = json!("1 deg");
    def["symmetry"] = json!("both");
    def["wingtip"] = json!({"type": "pointed", "extension": "50 mm"});
    let doc = design(def);
    let info = query(&doc, json!({"query": "wing_info", "uid": "F1"}));
    assert!(info.get("error").is_none(), "{info}");
    near(&info["half_span"], 1000.0);
    near(&info["half_span_with_tip"], 1050.0);
    near(&info["wingspan"], 2100.0);
    // Twice 600 · 270 + 400 · 180.
    near(&info["planform_area"], 468_000.0);

    let stations = info["stations"].as_array().unwrap();
    let names: Vec<&Value> = stations.iter().map(|s| &s["name"]).collect();
    assert_eq!(names, ["Root", "Station 1", "Station 2"]);
    for (station, (id, place, chord, incidence)) in stations.iter().zip([
        ("root", 0.0, 300.0, 1.0_f64),
        ("p1", 600.0, 240.0, 1.0),
        ("p2", 1000.0, 120.0, -1.0),
    ]) {
        assert_eq!(station["id"], id);
        near(&station["at"], place);
        near(&station["chord"], chord);
        near(&station["incidence_angle"], incidence.to_radians());
        assert_eq!(station["profile"], "NACA 2412");
    }
    assert!(stations[0]["twist_angle"].is_null());
    near(&stations[2]["twist_angle"], (-2f64).to_radians());
    // 45 degrees of sweep over 400 mm.
    at(&stations[2]["point"], [410.0, 20.0, 1000.0]);

    let panels = info["panels"].as_array().unwrap();
    assert_eq!(panels[0]["name"], "Inner");
    assert_eq!(panels[1]["name"], "Panel 2");
    near(&panels[1]["start"], 600.0);
    near(&panels[1]["end"], 1000.0);
    let mirrored = info["mirrored_panels"].as_array().unwrap();
    assert_eq!(mirrored.len(), 2);
    for (panel, other) in panels.iter().zip(mirrored) {
        assert_eq!(panel["id"], other["id"]);
        for line in ["outline", "station"] {
            let points = panel[line].as_array().unwrap();
            assert!((20..=60).contains(&points.len()), "{}", points.len());
            assert_eq!(points.first(), points.last());
            // The mirror image in the root's plane, z = 0.
            for (p, q) in points.iter().zip(other[line].as_array().unwrap()) {
                assert_eq!((&p[0], &p[1]), (&q[0], &q[1]));
                near(&q[2], -p[2].as_f64().unwrap());
            }
        }
        for point in panel["station"].as_array().unwrap() {
            near(&point[2], panel["end"].as_f64().unwrap());
        }
    }
    // The root's leading edge is a quarter chord ahead of the center, turned
    // up by 1 degree.
    let turn = 1f64.to_radians();
    let first = &panels[0]["outline"][0];
    let expected = [10.0 - 75.0 * turn.cos(), 20.0 + 75.0 * turn.sin(), 0.0];
    for (k, value) in expected.into_iter().enumerate() {
        let off = (first[k].as_f64().unwrap() - value).abs();
        assert!(off < 1e-3, "{first}");
    }
}

/// The query and the feature judge the same values alike, and a panel
/// without a span is named.
#[test]
fn the_query_refuses_what_the_feature_refuses() {
    let mut twisted = single();
    for (field, value) in [
        ("span", "1 mm"),
        ("root_chord", "400 mm"),
        ("tip_chord", "20 mm"),
        ("sweep_angle", "0 deg"),
        ("twist_angle", "80 deg"),
        ("twist_axis_ratio", "100 %"),
    ] {
        twisted[field] = json!(value);
    }
    twisted["root_profile"] = naca("12 %");
    let mut cases = vec![(twisted, "twisted too far")];
    // Against the normal the panel without a span is still what is wrong.
    for other in ["600 mm", "-600 mm"] {
        for (flat, words) in [(0, "the panel “Inner”"), (1, "the panel “Panel 2”")] {
            let mut def = cranked();
            def["root_chord"] = json!("300 mm");
            def["root_profile"] = naca("12 %");
            def["sections"][0]["chord"] = json!("240 mm");
            def["sections"][flat]["span"] = json!("0 mm");
            def["sections"][1 - flat]["span"] = json!(other);
            cases.push((def, words));
        }
    }
    let mut doc = design(single());
    for (def, words) in cases {
        let info = query(&doc, json!({"query": "wing_info", "def": def}));
        let said = info["error"].as_str().unwrap_or_default().to_owned();
        assert!(said.contains(words), "{info}");
        let refused = run(&mut doc, json!({"cmd": "add_feature", "def": def})).unwrap_err();
        assert!(refused.contains(&said), "{refused}: {said}");
    }
}

/// While a panel is typed in: what is wrong, not a refusal.
#[test]
fn values_that_make_no_wing_are_said_in_the_answer() {
    let doc = design(single());
    let mut def = single();
    def["root_chord"] = json!("300 mm");
    def["tip_chord"] = json!("0 mm");
    def["root_profile"] = naca("12 %");
    let info = query(&doc, json!({"query": "wing_info", "def": def}));
    assert_eq!(info.as_object().unwrap().len(), 1, "{info}");
    assert!(
        info["error"].as_str().unwrap().contains("tip chord"),
        "{info}"
    );
    // Of one panel, against the plane's normal.
    def["tip_chord"] = json!("180 mm");
    def["span"] = json!("-800 mm");
    let info = query(&doc, json!({"query": "wing_info", "def": def}));
    near(&info["wingspan"], 800.0);
    near(&info["panels"][0]["station"][0][2], -800.0);
    assert!(info.get("mirrored_panels").is_none());
    // Not placed yet: the numbers without the lines.
    def.as_object_mut().unwrap().remove("plane");
    let info = query(&doc, json!({"query": "wing_info", "def": def}));
    near(&info["half_span"], 800.0);
    assert!(info["error"].as_str().unwrap().contains("place"), "{info}");
    assert!(info["panels"][0]["outline"].is_null(), "{info}");
}
