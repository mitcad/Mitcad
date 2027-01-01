// SPDX-License-Identifier: MIT
//! Propeller (mitcad#7254) in the timeline: its values as parameters with
//! names that stay through stations put in, moved and taken out, its bodies
//! and faces through every change, undo, redo and saving, a preview that
//! leaves nothing, the `propeller_blade` query, and refusals that leave the
//! design as it was, with the mock kernel. The blade's numbers are
//! `features/propeller/tests.rs`'s; the solids are OCCT's:
//! `tools/cli/propeller-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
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

/// The reference's example, its stations without ids; the fields of `extra`
/// instead of or beside its own (null takes one away).
fn propeller(extra: Value) -> Value {
    let mut def = json!({"type": "propeller", "plane": "xy",
        "diameter": "Diameter = 300 mm", "count": 3,
        "hub_diameter": 40, "hub_length": 32, "bore_diameter": "8 mm",
        "profile": {"type": "naca_four_digit", "camber_ratio": "4 %",
                    "camber_position_ratio": "40 %", "thickness_ratio": "12 %"},
        "stations": [
            {"radius": 22, "section": {"type": "circle", "diameter": "Shank = 14 mm"}},
            {"radius": 30, "section": {"type": "circle", "diameter": "Shank"}},
            {"radius": 42, "section": {"type": "ellipse", "chord": 20, "thickness": 11}},
            {"radius_ratio": "50 %", "name": "Middle",
             "section": {"type": "airfoil", "chord": "MiddleChord = 34 mm"}},
            {"radius_ratio": "90 %", "section": {"type": "airfoil", "chord": 18}}],
        "pitch": "Pitch = 150 mm",
        "tip": {"type": "elliptical", "length": 12},
        "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        if item.is_null() {
            def.as_object_mut().unwrap().remove(key);
        } else {
            def[key] = item.clone();
        }
    }
    def
}

fn made(extra: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": propeller(extra)}),
    );
    assert_eq!(added["uid"], "F1");
    good(&doc);
    doc
}

#[track_caller]
fn good(doc: &Document<MockKernel>) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(feature["status"], "ok", "{feature}");
    feature["def"].clone()
}

fn value(doc: &Document<MockKernel>, name: &str) -> Option<f64> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .map(|p| p["value"].as_f64().unwrap())
}

fn parameters(doc: &Document<MockKernel>) -> usize {
    let list = query(doc, json!({"query": "parameters"}));
    list.as_array().unwrap().len()
}

/// The bodies' ids and names.
fn bodies(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| ["uid", "name"].map(|key| b[key].as_str().unwrap().to_owned()))
        .map(|[uid, name]| (uid, name))
        .collect()
}

fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let mut names: Vec<String> = query(doc, json!({"query": "faces", "body": body}))
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|face| face["names"].as_array().unwrap().clone())
        .map(|name| name.as_str().unwrap().to_owned())
        .collect();
    names.sort_unstable();
    names
}

fn ids(def: &Value) -> Vec<&str> {
    def["stations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect()
}

/// Propeller as a wind turbine and back (mitcad#8139): the stations, the
/// parameters and the faces stay, the wind blows against the normal, and a
/// propeller is saved as it was before there was a choice.
#[test]
fn the_choice_of_a_wind_turbine_keeps_everything_else() {
    let mut doc = made(json!({}));
    let before = good(&doc);
    assert!(before.get("used_as").is_none(), "{before}");
    assert!(blade(&doc).get("wind_direction").is_none());
    let names = faces(&doc, "F1.b0");
    let count = parameters(&doc);
    let mut turbine = before.clone();
    turbine["used_as"] = json!("wind_turbine");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": turbine}),
    );
    assert_eq!(good(&doc), turbine);
    let shown = blade(&doc);
    assert_eq!(shown["used_as"], "wind_turbine");
    near(&shown["wind_direction"][2], -1.0);
    near(&shown["axis"][2], 1.0);
    assert_eq!(value(&doc, "MiddleChord"), Some(34.0));
    assert_eq!(faces(&doc, "F1.b0"), names);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": before}),
    );
    assert_eq!(good(&doc), before);
    assert_eq!(parameters(&doc), count);
}

fn blade(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "propeller_blade", "uid": "F1"}))
}

#[track_caller]
fn near(found: &Value, expected: f64) {
    let found = found.as_f64().unwrap_or(f64::NAN);
    assert!((found - expected).abs() < 1e-6, "{found}, not {expected}");
}

#[test]
fn a_propeller_is_one_named_body_with_values_of_its_own() {
    let doc = made(json!({}));
    let def = good(&doc);
    assert_eq!(ids(&def), ["s1", "s2", "s3", "s4", "s5"]);
    assert_eq!(bodies(&doc), [("F1.b0".to_owned(), "Propeller".to_owned())]);
    // Angles, ratios and counts are what their fields say.
    for (name, expected) in [("Diameter", 300.0), ("Shank", 14.0), ("Pitch", 150.0)] {
        assert_eq!(value(&doc, name), Some(expected), "{name}");
    }
    let of = |field: &Value| value(&doc, field.as_str().unwrap()).unwrap();
    assert_eq!(of(&def["count"]), 3.0);
    assert!((of(&def["stations"][3]["radius_ratio"]) - 0.5).abs() < 1e-12);
    let names = faces(&doc, "F1.b0");
    for part in [
        "hub",
        "hub_front",
        "hub_back",
        "bore",
        "blade1_upper",
        "blade3_lower",
        "blade2_shank_trailing_edge",
    ] {
        assert!(names.contains(&format!("F1:{part}")), "{part}: {names:?}");
    }
}

#[test]
fn the_query_says_what_the_blade_is() {
    let doc = made(json!({}));
    let report = blade(&doc);
    assert_eq!(report["blades"], 3);
    assert_eq!(report["rotation"], "clockwise");
    assert_eq!(report["name"], "Propeller1");
    near(&report["spacing_deg"], 120.0);
    assert_eq!(report["axis"], json!([0.0, 0.0, 1.0]));
    // Clockwise from behind is by the right-hand rule about the way it
    // pulls: the blade along x moves along y.
    near(&report["motion"][1], 1.0);
    near(&report["widest"]["chord"], 34.0);
    near(&report["stations"][3]["radius"], 75.0);
    near(&report["stations"][3]["center"][0], 75.0);
    assert_eq!(report["stations"][3]["name"], "Middle");
    // The leading edge ahead both ways.
    let nose = &report["stations"][3]["leading_edge"];
    assert!(nose[1].as_f64().unwrap() > 7.0 && nose[2].as_f64().unwrap() > 2.0);
    let asked = query(
        &doc,
        json!({"query": "propeller_blade", "uid": "F1", "radii": [60]}),
    );
    let pitch = (150.0 / (std::f64::consts::TAU * 60.0)).atan().to_degrees();
    near(&asked["sections"][0]["blade_angle_deg"], pitch);

    let other = made(json!({"rotation": "counterclockwise"}));
    let report = blade(&other);
    near(&report["motion"][1], -1.0);
    assert_eq!(report["axis"], json!([0.0, 0.0, 1.0]));
    let nose = &report["stations"][3]["leading_edge"];
    assert!(nose[1].as_f64().unwrap() < -7.0 && nose[2].as_f64().unwrap() > 2.0);
    // The first blade turned from the plane's x axis.
    let turned = made(json!({"start_angle": "90 deg"}));
    near(&blade(&turned)["stations"][3]["center"][1], 75.0);
}

#[test]
fn stations_come_and_go_and_the_others_keep_their_values() {
    let mut doc = made(json!({}));
    let before = good(&doc);
    // Where the blade is, with what it has there.
    let added = command(
        &mut doc,
        json!({"cmd": "add_propeller_station", "uid": "F1",
               "station": {"radius_ratio": "70 %", "name": "Outer"}}),
    );
    assert_eq!(
        (&added["station"], &added["index"]),
        (&json!("s6"), &json!(4))
    );
    let def = good(&doc);
    assert_eq!(ids(&def), ["s1", "s2", "s3", "s4", "s6", "s5"]);
    for (now, then) in [(0, 0), (3, 3), (5, 4)] {
        assert_eq!(def["stations"][now], before["stations"][then]);
    }
    let put = &blade(&doc)["stations"][4];
    near(&put["radius"], 105.0);
    let chord = put["chord"].as_f64().unwrap();
    assert!(chord > 18.0 && chord < 34.0, "{chord}");
    assert!(def["stations"][4].get("blade_angle").is_none(), "{def}");

    // A duplicate has values of its own.
    command(
        &mut doc,
        json!({"cmd": "add_propeller_station", "uid": "F1", "like": "s4",
               "station": {"radius": "85 mm"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "MiddleChord", "value": 40}),
    );
    let report = blade(&doc);
    near(&report["stations"][3]["chord"], 40.0);
    near(&report["stations"][4]["chord"], 34.0);
    assert_eq!(report["stations"][4]["id"], "s7");

    // One field of a station, its place given the other way.
    command(
        &mut doc,
        json!({"cmd": "edit_propeller_station", "uid": "F1", "station": "s7",
               "changes": {"radius_ratio": "60 %", "section": {"chord": "31 mm"},
                           "name": "Second"}}),
    );
    let report = blade(&doc);
    near(&report["stations"][4]["radius"], 90.0);
    near(&report["stations"][4]["chord"], 31.0);
    assert_eq!(report["stations"][4]["name"], "Second");

    let many = parameters(&doc);
    command(
        &mut doc,
        json!({"cmd": "remove_propeller_stations", "uid": "F1", "stations": ["s6", "s7"]}),
    );
    // A radius and a chord of each went with it.
    assert_eq!(parameters(&doc), many - 4);
    let def = good(&doc);
    assert_eq!(def, before);
    assert_eq!(value(&doc, "MiddleChord"), Some(40.0));
    // The next free number.
    let again = command(
        &mut doc,
        json!({"cmd": "add_propeller_station", "uid": "F1", "station": {"radius": 100}}),
    );
    assert_eq!(again["station"], "s6");

    let kept = doc.to_json();
    for (wrong, says) in [
        (
            json!({"cmd": "add_propeller_station", "uid": "F1", "station": {}}),
            "needs a radius",
        ),
        (
            json!({"cmd": "add_propeller_station", "uid": "F1", "station": {"radius": 145}}),
            "between the hub and the start of its tip",
        ),
        (
            json!({"cmd": "add_propeller_station", "uid": "F1", "like": "s9",
                   "station": {"radius": 80}}),
            "no such station",
        ),
        (
            json!({"cmd": "remove_propeller_stations", "uid": "F1",
                   "stations": ["s1", "s2", "s3", "s4", "s6"]}),
            "two stations or more",
        ),
        (
            json!({"cmd": "edit_propeller_station", "uid": "F1", "station": "s4",
                   "changes": {"radius": 30}}),
            "not in order",
        ),
        (
            json!({"cmd": "edit_propeller_station", "uid": "F1", "station": "s4",
                   "changes": {"id": "s8"}}),
            "keeps its id",
        ),
    ] {
        let error = run(&mut doc, wrong.clone()).unwrap_err();
        assert!(error.contains(says), "{wrong}: {error}");
        assert_eq!(doc.to_json(), kept, "{wrong}");
    }
}

#[test]
fn blades_and_hub_keep_their_bodies() {
    let mut doc = made(json!({"output": "separate"}));
    let named = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(uid, name)| ((*uid).to_owned(), (*name).to_owned()))
            .collect()
    };
    let three = named(&[
        ("F1.b0", "Hub"),
        ("F1.b1", "Blade 1"),
        ("F1.b2", "Blade 2"),
        ("F1.b3", "Blade 3"),
    ]);
    assert_eq!(bodies(&doc), three);
    let edit = |doc: &mut Document<MockKernel>, field: &str, value: Value| {
        let mut def = good(doc);
        def[field] = value;
        command(doc, json!({"cmd": "edit_feature", "uid": "F1", "def": def}));
        good(doc);
    };
    edit(&mut doc, "count", json!(2));
    assert_eq!(bodies(&doc), three[..3]);
    edit(&mut doc, "count", json!(5));
    assert_eq!(bodies(&doc)[..4], three);
    let mut def = good(&doc);
    def["output"] = json!("single_blade");
    def.as_object_mut().unwrap().remove("bore_diameter");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": def}),
    );
    good(&doc);
    assert_eq!(bodies(&doc), three[1..2]);
}

#[test]
fn undo_redo_and_saving_keep_the_propeller() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": propeller(json!({}))}),
    );
    let first = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "add_propeller_station", "uid": "F1", "station": {"radius": 100}}),
    );
    let second = doc.to_json();
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), first);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), empty);
    command(&mut doc, json!({"cmd": "redo"}));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), second);

    let mut opened = Document::from_json(&second, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), second);
    assert_eq!(good(&opened), good(&doc));
    assert_eq!(blade(&opened), blade(&doc));
    assert_eq!(faces(&opened, "F1.b0"), faces(&doc, "F1.b0"));
}

#[test]
fn a_preview_leaves_nothing_and_says_what_it_shows() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    let text = json!({"cmd": "add_feature", "def": propeller(json!({}))}).to_string();
    let shown: Value = serde_json::from_str(&doc.preview(&text).unwrap()).unwrap();
    assert_eq!(shown["status"], "ok", "{shown}");
    assert_eq!(shown["propeller"]["blades"], 3);
    near(&shown["propeller"]["stations"][4]["radius"], 135.0);
    let asked = query(&doc, json!({"query": "propeller_blade", "preview": true}));
    assert_eq!(asked["status"], "preview");
    assert_eq!(asked["stations"], shown["propeller"]["stations"]);
    assert_eq!(doc.to_json(), empty);
    assert!(doc.bodies().is_empty());
}

#[test]
fn what_makes_no_propeller_leaves_the_design_as_it_was() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    let stations = propeller(json!({}))["stations"].clone();
    let changed = |change: &dyn Fn(&mut Value)| {
        let mut stations = stations.clone();
        change(&mut stations);
        json!({"stations": stations})
    };
    for (extra, says) in [
        (json!({"hub_diameter": 0}), "hub's diameter"),
        (json!({"count": 0}), "whole number from 1"),
        (json!({"pitch": null}), "blade angle at every station"),
        (
            changed(&|s| s[3]["blade_angle"] = json!("20 deg")),
            "not both",
        ),
        (
            changed(&|s| (0..2).for_each(|i| s[i]["id"] = json!("s1"))),
            "more than once",
        ),
        (changed(&|s| s[1]["id"] = json!("A 1")), "lowercase"),
        (
            changed(&|s| s[2]["radius_ratio"] = json!("30 %")),
            "one of the two",
        ),
        (
            changed(&|s| s[4]["section"] = json!({"type": "circle", "diameter": 6})),
            "round stations come first",
        ),
        (
            json!({"output": "separate", "blend_radius": 2}),
            "one joined solid",
        ),
        (json!({"output": "single_blade"}), "no hub to bore"),
        (
            json!({"output": "separate", "operation": "join"}),
            "new bodies",
        ),
        (json!({"plane": null}), "needs a plane or a placement"),
        (json!({"paint": "red"}), "paint"),
    ] {
        let error = run(
            &mut doc,
            json!({"cmd": "add_feature", "def": propeller(extra.clone())}),
        )
        .unwrap_err();
        assert!(error.contains(says), "{extra}: {error}");
        assert_eq!(doc.to_json(), empty, "{extra}");
    }

    // A parameter changed into such a value fails the propeller alone, and
    // a good one mends it.
    let mut doc = made(json!({}));
    let set = |doc: &mut Document<MockKernel>, value: f64| {
        command(
            doc,
            json!({"cmd": "set_parameter", "name": "Diameter", "value": value}),
        );
    };
    set(&mut doc, 60.0);
    let failed = query(&doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(failed["status"], "error", "{failed}");
    set(&mut doc, 320.0);
    good(&doc);
    near(&blade(&doc)["stations"][4]["radius"], 144.0);
}

/// A join the kernel gives back without a blade is an error, not a hub that
/// passes for a propeller.
#[test]
fn a_join_that_loses_a_blade_fails() {
    let mut doc = Document::new(MockKernel::default());
    for part in ["lower", "upper", "trailing_edge"] {
        let name = format!("F1:blade2_shank_{part}");
        doc.kernel().lose.borrow_mut().push(name.parse().unwrap());
    }
    // (Applied, and the feature fails: whatever the command answers.)
    let _ = run(
        &mut doc,
        json!({"cmd": "add_feature", "def": propeller(json!({}))}),
    );
    let failed = query(&doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(failed["status"], "error", "{failed}");
    let text = failed.to_string();
    assert!(text.contains("could not be joined with the hub"), "{text}");
    assert!(bodies(&doc).is_empty(), "{:?}", bodies(&doc));
}

/// On a face of another component's body, as a primitive: its link places it
/// there and is kept, and it follows the component's occurrence.
#[test]
fn a_propeller_on_a_face_of_another_component_follows_it() {
    const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    let mut doc = Document::new(MockKernel::default());
    let (part, _) = doc
        .create_component(Some("Motor"), Transform::translation([0.0, 0.0, 5.0]), true)
        .unwrap();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}]),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let occurrence = doc.assembly().occurrences_of(part).next().unwrap().uid;
    let links = json!({"F2.b0": {"source": occurrence.to_string()}});
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": propeller(json!({
            "plane": {"body": "F2.b0", "face": format!("F2:end({REGION})")},
            "links": links}))}),
    );
    let uid = added["uid"].as_str().unwrap().to_owned();
    // The top face is at z = 20 in its component, 25 in the design.
    for (up, middle) in [(5.0, 25.0), (15.0, 35.0)] {
        doc.set_occurrence_transform(occurrence, Transform::translation([0.0, 0.0, up]), false)
            .unwrap();
        let feature = query(&doc, json!({"query": "feature", "uid": uid}));
        assert_eq!(feature["status"], "ok", "{feature}");
        assert_eq!(feature["def"]["links"], links, "the link is kept");
        let report = query(&doc, json!({"query": "propeller_blade", "uid": uid}));
        near(&report["center"][2], middle);
    }
}

/// The design review names a propeller on a plane of fixed numbers, as it
/// does a primitive, and not one on an origin plane.
#[test]
fn a_review_finds_a_propeller_on_a_fixed_plane() {
    let found = |doc: &Document<MockKernel>| {
        let review = query(
            doc,
            json!({"query": "design_review", "checks": ["fixed-placement"]}),
        );
        review["findings"].as_array().unwrap().len()
    };
    assert_eq!(found(&made(json!({}))), 0);
    let fixed = json!({"plane": {"origin": [0, 0, 0], "normal": [0, 0, 1]}});
    assert_eq!(found(&made(fixed)), 1);
}
