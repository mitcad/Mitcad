// SPDX-License-Identifier: MIT
//! Mount Component's Rivet nut holes (mitcad#4373), with the mock kernel: a
//! bracket mounted on a square tube without slots, a blind rivet nut in
//! each of its holes in the tube's first wall, and screws into the nuts.
//!
//! The bracket is a plate 40 x 40 x 4 on XY lying on its underside, its
//! face frame `base` there (z out of it) and four hole frames of 5.5 mm
//! (M5's ISO 273 clearance) 10 mm from its middle each way. The tube is the
//! test library's 40 x 40 profile without slots, along +Z from the origin
//! (end A at z = 0), its side `face_xp` at x = 20; the mock kernel reads it
//! as a square tube with walls 2 mm thick (`square_tube_walls`), as a
//! 40x40x2 tube. Mounted 100 mm from end A with Rivet nut M5:
//!
//! - each hole is the rivet nut's 7 mm mounting hole through the first
//!   wall (2 mm deep), its Hole naming `rivet_nut` M5, at a linked point on
//!   the tube's face (x = 20, z = 110 and 130, y = ±10);
//! - the wall takes the grip 0.5-3, so the rivet nuts are the library's
//!   `rivet-nut-flat` in the row `M5 0.5-3 Steel`, seated by their `seat`
//!   frame on the tube's face, their heads 1 mm high under the bracket,
//!   which lies on them (1 mm off the face);
//! - the screws are ISO 4762 M5 of the standard length 20: the bracket's
//!   4 mm and the 12.5 mm a screw reaches from the head's top to the
//!   nut's open end, 16.5 mm, rounded up;
//! - the reduced head and aluminum take their rows and the screw's reach
//!   (0.6 mm head, 12.1 mm);
//! - a tube whose wall is 8 mm thick is refused in words, nothing changed.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::screw_length;
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a micrometre.
const EPS: f64 = 1e-3;

/// A bracket component in the active component: a plate 40 x 40 x 4 on
/// XY, its face frame `base` on its underside (z -Z) and hole frames of
/// `diameter` at (±10, ±10). The active component again after.
fn bracket(doc: &mut Document<MockKernel>, name: &str, diameter: f64) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": name})).unwrap();
    let made = doc.active_component();
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [-20, -20],
                    "length": 40, "width": 40, "height": 4, "operation": "new_body"})),
        None,
    )
    .unwrap();
    doc.add_feature(
        &def(json!({"type": "joint_origin",
                    "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                    "mount": {"name": "base", "kind": "face"}})),
        Some("mount:base"),
    )
    .unwrap();
    for (k, (x, y)) in [(-10, -10), (10, -10), (10, 10), (-10, 10)]
        .into_iter()
        .enumerate()
    {
        let hole = format!("hole_{}", k + 1);
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [x, y, 0], "normal": [0, 0, -1],
                                     "x_axis": [1, 0, 0]},
                        "mount": {"name": hole, "kind": "hole", "diameter": diameter}})),
            Some(&format!("mount:{hole}")),
        )
        .unwrap();
    }
    command(
        doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    made
}

/// A design with the 40 x 40 tube along +Z from the origin, 1000 long, its
/// walls `walls` thick, and a bracket: the tube's answer and the bracket.
fn setup(walls: f64) -> (Document<MockKernel>, Value, ComponentUid) {
    let mut doc = design();
    let tube = first(&mut doc, "tube40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc, "Bracket", 5.5);
    doc.kernel().square_tube_walls.set(Some(walls));
    (doc, tube, made)
}

/// The mount's fields: the bracket on the tube's x+ side, 100 mm from end
/// A, Rivet nut M5 with `rivet_nut`'s head and material, ISO 4762 screws
/// without washers.
fn rivet_fields(tube: &Value, made: ComponentUid, rivet_nut: Value) -> Value {
    json!({
        "cmd": "build_mount",
        "component": made.to_string(),
        "at": {"occurrence": tube["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": 100.0, "from": "a"},
        "hole": {"kind": "rivet_nut", "rivet_nut": rivet_nut},
        "hardware": {"screw": "iso4762", "washer": false},
    })
}

fn uids(value: &Value) -> Vec<FeatureUid> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().parse().unwrap())
        .collect()
}

/// A feature's definition as the api gives it.
fn feature_def(doc: &Document<MockKernel>, feature: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": feature.to_string()}))["def"].clone()
}

/// A definition's value: a number, or its parameter's value.
fn number(doc: &Document<MockKernel>, value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(name) => {
            let id = doc.parameters().find(name).unwrap();
            doc.parameters().value(id).unwrap()
        }
        other => panic!("no value: {other}"),
    }
}

/// The preview of a mount's fields.
fn preview(doc: &Document<MockKernel>, fields: &Value) -> Value {
    let mut fields = fields.clone();
    fields.as_object_mut().unwrap().remove("cmd");
    fields["query"] = json!("build_mount_preview");
    query(doc, fields)
}

#[test]
fn rivet_nuts_in_a_tube_wall_hold_a_bracket_with_m5_screws() {
    let (mut doc, tube, made) = setup(2.0);
    let fields = rivet_fields(&tube, made, json!({"size": "M5"}));
    // The preview: each hole a rivet nut M5 in the 2 mm wall, grip 0.5-3,
    // its screw 20 long; the bracket on the heads, 1 mm off the side.
    let planned = preview(&doc, &fields);
    assert_eq!(planned["side"], "face_xp", "{planned}");
    assert!(
        (planned["lift"].as_f64().unwrap() - 1.0).abs() < EPS,
        "{planned}"
    );
    let holes = planned["holes"].as_array().unwrap();
    assert_eq!(holes.len(), 4, "{planned}");
    for h in holes {
        assert_eq!(h["kind"], "rivet_nut", "{h}");
        assert_eq!(h["size"], "M5", "{h}");
        assert!((h["drill"].as_f64().unwrap() - 7.0).abs() < EPS, "{h}");
        assert!((h["depth"].as_f64().unwrap() - 2.0).abs() < EPS, "{h}");
        let nut = &h["rivet_nut"];
        assert!((nut["wall"].as_f64().unwrap() - 2.0).abs() < EPS, "{h}");
        assert_eq!(nut["grip"], "0.5-3", "{h}");
        assert_eq!(nut["component"], "rivet-nut-flat", "{h}");
        assert_eq!(nut["row"], "M5 0.5-3 Steel", "{h}");
        assert!((nut["reach"].as_f64().unwrap() - 12.5).abs() < EPS, "{h}");
        assert_eq!(h["screw_length"].as_f64(), Some(20.0), "{h}");
        assert_eq!(h["hardware"].as_array().unwrap().len(), 2, "{h}");
    }
    assert!(
        planned["warnings"].as_array().unwrap().is_empty(),
        "{planned}"
    );

    let answer = command(&mut doc, fields).unwrap();
    all_ok(&doc);
    // The holes: the 7 mm mounting hole through the first wall, naming the
    // rivet nut, at its point on the tube's side frame.
    let holes = uids(&answer["holes"]);
    assert_eq!(holes.len(), 4, "{answer}");
    let tube_component = component(&tube);
    for h in &holes {
        assert_eq!(doc.feature(*h).unwrap().component, tube_component);
        let d = feature_def(&doc, *h);
        assert_eq!(d["type"], "hole", "{d}");
        assert_eq!(d["rivet_nut"]["size"], "M5", "{d}");
        assert!(d.get("thread").is_none_or(Value::is_null), "{d}");
        assert!((number(&doc, &d["diameter"]) - 7.0).abs() < EPS, "{d}");
        assert_eq!(d["extent"]["type"], "distance", "{d}");
        assert!(
            (number(&doc, &d["extent"]["depth"]) - 2.0).abs() < EPS,
            "{d}"
        );
        let plane = d["placement"]["at"]["plane"]["mount"].as_str().unwrap();
        assert!(plane.contains("mount(face_xp)"), "{d}");
    }
    // The points lie on the tube's face, under the bracket's holes.
    let mut places: Vec<[f64; 3]> = uids(&answer["points"])
        .iter()
        .map(|p| match doc.datum(*p) {
            Some(mitcad_model::datum::Datum::Point(point)) => point.point,
            other => panic!("{p} is no point: {other:?}"),
        })
        .collect();
    places.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[2].total_cmp(&b[2])));
    let expected = [
        [20.0, -10.0, 110.0],
        [20.0, -10.0, 130.0],
        [20.0, 10.0, 110.0],
        [20.0, 10.0, 130.0],
    ];
    for (p, q) in places.iter().zip(&expected) {
        assert!((0..3).all(|i| (p[i] - q[i]).abs() < EPS), "{places:?}");
    }
    // The hardware: four rivet nuts M5 0.5-3 and four screws M5x20, added
    // by the bracket.
    let hardware: Vec<ComponentUid> = answer["hardware"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(hardware.len(), 8, "{answer}");
    let mut rows = Vec::new();
    for c in &hardware {
        let record = doc
            .assembly()
            .component(*c)
            .and_then(|d| d.build.clone())
            .unwrap();
        assert_eq!(record.added_by, Some(made));
        let part = feature_def(&doc, record.part.unwrap());
        let row = part["config"].as_str().unwrap().to_owned();
        if row.starts_with("M5 0.5-3") {
            // Its seat on the tube's face, its head's top under the
            // bracket, its body into the hole.
            let occurrence = doc.assembly().occurrences_of(*c).next().unwrap().uid;
            let at = placed(&doc, occurrence);
            let seat = at.apply_point([0.0, 0.0, 11.5]);
            let top = at.apply_point([0.0, 0.0, 12.5]);
            let open = at.apply_point([0.0, 0.0, 0.0]);
            assert!((seat[0] - 20.0).abs() < EPS, "{seat:?}");
            assert!((top[0] - 21.0).abs() < EPS, "{top:?}");
            assert!((open[0] - 8.5).abs() < EPS, "{open:?}");
        }
        rows.push(row);
    }
    rows.sort();
    assert_eq!(
        rows,
        [
            "M5 0.5-3 Steel",
            "M5 0.5-3 Steel",
            "M5 0.5-3 Steel",
            "M5 0.5-3 Steel",
            "M5x20",
            "M5x20",
            "M5x20",
            "M5x20"
        ],
        "{answer}"
    );
    // The record keeps the rivet nut; the holes follow the bracket.
    let record = doc
        .assembly()
        .component(made)
        .and_then(|c| c.build.clone())
        .unwrap();
    assert_eq!(record.role.as_str(), "mounted");
    assert_eq!(record.adds.len(), 16, "{answer}");
    let mount = record.mount.unwrap();
    assert_eq!(mount["hole"]["kind"], "rivet_nut", "{mount}");
    let mounts = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["mounts"][0]["out_of_date"], false, "{mounts}");
}

#[test]
fn the_reduced_head_and_aluminum_take_their_rows_and_reach() {
    let (doc, tube, made) = setup(2.0);
    let fields = rivet_fields(
        &tube,
        made,
        json!({"head": "reduced", "material": "aluminum"}),
    );
    let planned = preview(&doc, &fields);
    assert!(
        (planned["lift"].as_f64().unwrap() - 0.6).abs() < EPS,
        "{planned}"
    );
    for h in planned["holes"].as_array().unwrap() {
        // The size from the bracket's 5.5 mm holes: M5.
        assert_eq!(h["size"], "M5", "{h}");
        let nut = &h["rivet_nut"];
        assert_eq!(nut["component"], "rivet-nut-reduced", "{h}");
        assert_eq!(nut["row"], "M5 0.5-3 Aluminum", "{h}");
        assert!((nut["reach"].as_f64().unwrap() - 12.1).abs() < EPS, "{h}");
        // 4 + 12.1: the next standard length up is 20.
        assert_eq!(h["screw_length"].as_f64(), Some(20.0), "{h}");
    }
    // Nothing changed.
    assert!(doc.assembly().component(made).unwrap().build.is_none());
}

#[test]
fn a_wall_outside_the_grips_is_refused_in_words() {
    let (mut doc, tube, made) = setup(8.0);
    let before = doc.to_json();
    let error = command(&mut doc, rivet_fields(&tube, made, json!({"size": "M5"}))).unwrap_err();
    assert!(
        error.contains(
            "the wall is too thick for a rivet nut M5: it is 8 mm thick, and the rivet nut grips \
             walls 0.5 to 5.5 mm thick; choose another size or a drilled or tapped hole"
        ),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);
}

#[test]
fn the_screw_reaches_through_the_component_into_the_rivet_nut() {
    // The bracket's 4 mm and an M5 flat head's 12.5 mm: 16.5, so 20; with
    // a 1 mm washer 17.5, still 20.
    assert_eq!(screw_length(4.0 + 12.5), Some(20.0));
    assert_eq!(screw_length(4.0 + 1.0 + 12.5), Some(20.0));
    // A 10 mm plate on an M5 rivet nut of the 3-5.5 grip (1 mm head, 14
    // mm body): 25.
    assert_eq!(screw_length(10.0 + 15.0), Some(25.0));
}
