// SPDX-License-Identifier: MIT
//! Guided wingtips, winglets and transitions between panels (mitcad#7785)
//! with the mock kernel: their faces and bodies, their values as parameters,
//! what `wing_info` tells of them, the sketches they are made from, and what
//! is refused. The shapes are the evaluated wing's (`core/wing/`) and OCCT's
//! (`geometry.wing_custom_tips`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn empty() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().stitch_closes.set(true);
    doc
}

/// One section all along, 100 mm of chord and of span: its last leading edge
/// is at (-25, 0, 100), the end of its chord at (75, 0, 100).
fn wing(extra: Value) -> Value {
    let mut def = json!({"type": "wing", "plane": "xy", "root_chord": "100 mm",
        "root_profile": {"type": "naca_four_digit", "camber_ratio": 0,
                         "camber_position_ratio": 0, "thickness_ratio": "12 %"},
        "sections": [{"id": "p1", "span": "100 mm", "chord": "100 mm"}],
        "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        def[key] = item.clone();
    }
    def
}

/// A design with the wing F1, computed.
#[track_caller]
fn design(def: Value) -> Document<MockKernel> {
    let mut doc = empty();
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    ok(&doc, "F1");
    doc
}

/// The feature is computed; its definition.
#[track_caller]
fn ok(doc: &Document<MockKernel>, uid: &str) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["status"], "ok", "{feature}");
    feature["def"].clone()
}

#[track_caller]
fn info(doc: &Document<MockKernel>, uid: &str) -> Value {
    let info = query(doc, json!({"query": "wing_info", "uid": uid}));
    assert!(info.get("error").is_none(), "{info}");
    info
}

#[track_caller]
fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let mut names: Vec<String> = query(doc, json!({"query": "faces", "body": body}))
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|face| face["names"].as_array().unwrap().clone())
        .map(|name| name.as_str().unwrap().split_once(':').unwrap().1.to_owned())
        .collect();
    names.sort_unstable();
    names
}

#[track_caller]
fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap_or(f64::NAN);
    assert!((value - expected).abs() < 1e-6, "{value}, not {expected}");
}

#[track_caller]
fn near_point(value: &Value, expected: [f64; 3]) {
    for (k, expected) in expected.into_iter().enumerate() {
        near(&value[k], expected);
    }
}

const UPRIGHT: [&str; 8] = [
    "lower",
    "root",
    "tip",
    "trailing_edge",
    "upper",
    "wingtip_lower",
    "wingtip_trailing_edge",
    "wingtip_upper",
];

/// The sketches F1 and F2 in the plane of the wing's chords, each a guide:
/// `lead` and `trail` go straight to their ends. A point is how far aft and
/// how far outwards it is.
fn guides(doc: &mut Document<MockKernel>, lead: [[f64; 2]; 2], trail: [[f64; 2]; 2]) {
    for (sketch, ends) in [("F1", lead), ("F2", trail)] {
        command(doc, json!({"cmd": "sketch.create", "plane": "xz"}));
        // The sketch's second axis goes against the span.
        let [start, end] = ends.map(|[aft, out]| [aft, -out]);
        command(
            doc,
            json!({"cmd": "sketch.add_line", "sketch": sketch, "start": start, "end": end}),
        );
    }
}

fn guided(extra: Value) -> Value {
    let mut tip = json!({"type": "guided",
        "leading_guide": {"sketch": "F1", "curves": ["c1"]},
        "trailing_guide": {"sketch": "F2", "curves": ["c1"]}});
    for (key, item) in extra.as_object().unwrap() {
        tip[key] = item.clone();
    }
    tip
}

const NOSE: [f64; 2] = [-25.0, 100.0];
const TAIL: [f64; 2] = [75.0, 100.0];
/// Halfway round a quarter of a circle of 50 mm.
const ROUND: f64 = 50.0 * std::f64::consts::FRAC_1_SQRT_2;

#[test]
fn a_winglet_has_its_faces_its_numbers_and_its_frames() {
    let tip = json!({"type": "winglet", "height": "80 mm", "cant_angle": "60 deg",
                     "sweep_angle": 0, "chord": "100 mm", "junction_radius": "20 mm"});
    let doc = design(wing(json!({"wingtip": tip, "symmetry": "both"})));
    let mut both: Vec<String> = UPRIGHT
        .iter()
        .filter(|name| **name != "root")
        .flat_map(|name| [(*name).to_owned(), format!("{name}(m)")])
        .collect();
    both.sort_unstable();
    assert_eq!(faces(&doc, "F1.b0"), both);

    let info = info(&doc, "F1");
    near(&info["half_span"], 100.0);
    near(&info["developed_half_span"], 180.0);
    near(&info["developed_wingspan"], 360.0);
    let turn = 60.0_f64.to_radians();
    for (key, side) in [("winglet", 1.0), ("mirrored_winglet", -1.0)] {
        let winglet = &info[key];
        near(&winglet["developed_length"], 80.0);
        near(&winglet["junction_length"], 1.5 * turn * 20.0);
        let stations = winglet["stations"].as_array().unwrap();
        assert_eq!(stations.len(), 3);
        near_point(&stations[0]["point"], [0.0, 0.0, side * 100.0]);
        near_point(&stations[0]["normal"], [0.0, 0.0, side]);
        let end = &stations[2];
        near_point(&end["normal"], [0.0, turn.sin(), side * turn.cos()]);
        near_point(&end["x_axis"], [1.0, 0.0, 0.0]);
        near_point(&end["y_axis"], [0.0, turn.cos(), -side * turn.sin()]);
        let (out, up) = (&winglet["projected_span"], &winglet["projected_height"]);
        let (out, up) = (out.as_f64().unwrap(), up.as_f64().unwrap());
        // Shorter than along it, and steeper after the bend than in it.
        assert!(out.hypot(up) < 80.0 && up > 0.0 && out > 80.0 * turn.cos());
        near_point(&end["point"], [0.0, up, side * (100.0 + out)]);
    }
}

/// Up and down, joined and as bodies of their own on both halves.
#[test]
fn separate_winglets_have_their_bodies() {
    let tip = json!({"type": "winglet", "cant_angle": "-70 deg", "separate_body": true});
    let doc = design(wing(json!({"wingtip": tip, "symmetry": "both"})));
    let bodies: Vec<Value> = query(&doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|body| json!([body["uid"], body["name"]]))
        .collect();
    assert_eq!(
        bodies,
        [
            json!(["F1.b0", "Wing1"]),
            json!(["F1.b499000", "Wing1 Wingtip"]),
            json!(["F1.b999000", "Wing1 Wingtip (mirrored)"]),
        ]
    );
    let own = |key: &str| {
        [
            "tip",
            "wingtip_base",
            "wingtip_lower",
            "wingtip_trailing_edge",
            "wingtip_upper",
        ]
        .map(|name| format!("{name}{key}"))
    };
    assert_eq!(faces(&doc, "F1.b499000"), own(""));
    assert_eq!(faces(&doc, "F1.b999000"), own("(m)"));
    let info = info(&doc, "F1");
    assert!(info["winglet"]["projected_height"].as_f64().unwrap() < 0.0);
}

/// Every number of a winglet is a parameter, and one left out has the
/// default of docs/wings.md.
#[test]
fn a_winglets_values_are_parameters() {
    let tip = json!({"type": "winglet", "height": "Height = 70 mm", "cant_angle": "Cant = 60 deg",
                     "sweep_angle": "20 deg", "toe_angle": "1 deg", "chord": "Height / 2",
                     "twist_angle": "-1 deg", "junction_radius": "Height / 5",
                     "profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                                 "camber_position_ratio": "40 %", "thickness_ratio": "Thin = 9 %"}});
    let mut doc = design(wing(json!({"wingtip": tip})));
    let made = ok(&doc, "F1");
    for key in [
        "height",
        "cant_angle",
        "sweep_angle",
        "toe_angle",
        "chord",
        "twist_angle",
        "junction_radius",
    ] {
        assert!(made["wingtip"][key].is_string(), "{key}: {made}");
    }
    assert_eq!(made["wingtip"]["profile"]["thickness_ratio"], "Thin");
    let end = |doc: &Document<MockKernel>, key: &str| {
        info(doc, "F1")["winglet"]["stations"][2][key].clone()
    };
    near(&end(&doc, "chord"), 35.0);
    near(&end(&doc, "along"), 70.0);
    near(&end(&doc, "incidence_angle"), 0.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "value": 90}),
    );
    near(&end(&doc, "chord"), 45.0);
    near(&end(&doc, "along"), 90.0);
    let plain = design(wing(json!({"wingtip": {"type": "winglet"}})));
    near(&end(&plain, "chord"), 50.0);
    let winglet = &info(&plain, "F1")["winglet"];
    near(&winglet["developed_length"], 100.0);
    near(
        &winglet["junction_length"],
        1.5 * std::f64::consts::FRAC_PI_2 * 15.0,
    );
    near_point(&winglet["stations"][2]["normal"], [0.0, 1.0, 0.0]);
}

/// Guides that end apart have a plane end, ones that meet have none; the
/// wing follows its sketches through undo, redo and a file.
#[test]
fn a_guided_wingtip_goes_between_its_sketches() {
    let mut doc = empty();
    guides(&mut doc, [NOSE, [5.0, 140.0]], [TAIL, [65.0, 140.0]]);
    let own = json!({"type": "naca_four_digit", "camber_ratio": 0,
                     "camber_position_ratio": 0, "thickness_ratio": "8 %"});
    let tip = guided(json!({"profile": own}));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": wing(json!({"wingtip": tip}))}),
    );
    let made = ok(&doc, "F3");
    assert_eq!(faces(&doc, "F3.b0"), UPRIGHT);
    near(&info(&doc, "F3")["half_span_with_tip"], 140.0);

    // The wing is what the sketches' dependents are.
    let alone = run(&mut doc, &json!({"cmd": "delete_feature", "uid": "F2"}));
    assert!(alone.is_err(), "{alone:?}");

    let saved = doc.to_json();
    let kernel = MockKernel::default();
    kernel.stitch_closes.set(true);
    let mut opened = Document::from_json(&saved, kernel).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), saved);
    assert_eq!(ok(&opened, "F3"), made);
    assert_eq!(faces(&opened, "F3.b0"), UPRIGHT);

    // Other curves, in the same sketches, that meet.
    let [lead, trail] =
        [("F1", NOSE[0], -ROUND), ("F2", TAIL[0], ROUND)].map(|(sketch, x, out)| {
            let made = command(
                &mut doc,
                json!({"cmd": "sketch.arc", "sketch": sketch, "mode": "three_point",
                   "start": [x, -100], "through": [25.0 + out, -100.0 - ROUND],
                   "end": [25, -150]}),
            );
            json!({"sketch": sketch, "curves": [made["made"][0]]})
        });
    let round = json!({"type": "guided", "leading_guide": lead, "trailing_guide": trail});
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": wing(json!({"wingtip": round}))}),
    );
    ok(&doc, "F3");
    let round = faces(&doc, "F3.b0");
    assert!(!round.contains(&"tip".to_owned()) && round.contains(&"wingtip_upper".to_owned()));
    near(&info(&doc, "F3")["half_span_with_tip"], 150.0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(faces(&doc, "F3.b0"), UPRIGHT);
    near(&info(&doc, "F3")["half_span_with_tip"], 140.0);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(faces(&doc, "F3.b0"), round);
}

/// Curves that make no wingtip: the wing says why, and is the wing it was
/// once they do again.
#[test]
fn guides_that_make_no_wingtip_say_why() {
    for (lead, trail, says) in [
        ([NOSE, [70.0, 140.0]], [TAIL, [50.0, 140.0]], "curves cross"),
        (
            [[-20.0, 100.0], [5.0, 140.0]],
            [TAIL, [65.0, 140.0]],
            "must start at the leading edge",
        ),
        ([NOSE, [5.0, 140.0]], [TAIL, [65.0, 130.0]], "same distance"),
    ] {
        let mut doc = empty();
        guides(&mut doc, lead, trail);
        let def = wing(json!({"wingtip": guided(json!({}))}));
        command(&mut doc, json!({"cmd": "add_feature", "def": def}));
        let feature = query(&doc, json!({"query": "feature", "uid": "F3"}));
        assert_eq!(feature["status"], "error", "{feature}");
        let error = feature["error"].as_str().unwrap();
        assert!(error.contains(says), "{error}");
        let told = query(&doc, json!({"query": "wing_info", "uid": "F3"}));
        assert!(told["error"].as_str().unwrap().contains(says), "{told}");
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F3", "def": wing(json!({}))}),
        );
        ok(&doc, "F3");
    }
}

/// Two panels, the inner one's transition to the outer one.
fn bent(transition: Option<&str>) -> Value {
    let mut def = wing(json!({"sections": [
        {"id": "p1", "span": "200 mm", "chord": "90 mm"},
        {"id": "p2", "span": "200 mm", "chord": "70 mm", "dihedral_angle": "8 deg"}]}));
    if let Some(transition) = transition {
        def["sections"][0]["transition"] = json!(transition);
    }
    def
}

#[test]
fn a_transition_keeps_the_faces_and_a_break_is_not_written() {
    let plain = design(bent(None));
    let said = |doc: &Document<MockKernel>| info(doc, "F1")["panels"][0]["transition"].clone();
    assert_eq!(said(&plain), "break");
    let explicit = design(bent(Some("break")));
    assert_eq!(ok(&explicit, "F1"), ok(&plain, "F1"));
    for transition in ["tangent", "smooth"] {
        let mut doc = design(bent(Some(transition)));
        assert_eq!(ok(&doc, "F1")["sections"][0]["transition"], transition);
        assert_eq!(said(&doc), transition);
        assert_eq!(faces(&doc, "F1.b0"), faces(&plain, "F1.b0"));
        // Two panels in the place of a bent one would have another shape.
        let before = doc.to_json();
        let split = json!({"cmd": "edit_wing_sections", "uid": "F1", "op": "split",
                           "section": "p2", "at_ratio": "50 %"});
        let error = run(&mut doc, &split).unwrap_err();
        assert!(error.contains("another shape"), "{error}");
        assert_eq!(doc.to_json(), before);
    }
}

#[test]
fn what_cannot_stand_together_is_refused() {
    let mut elliptical = bent(Some("tangent"));
    elliptical["sections"][1]["chord_distribution"] = json!({"type": "elliptical"});
    let winglet = |extra: Value| {
        let mut tip = json!({"type": "winglet"});
        for (key, item) in extra.as_object().unwrap() {
            tip[key] = item.clone();
        }
        wing(json!({"wingtip": tip}))
    };
    let mut doc = empty();
    let before = doc.to_json();
    for (def, says) in [
        (elliptical, "elliptical chord distribution"),
        (
            winglet(json!({"alignment": {"type": "leading_edge"}})),
            "are not aligned",
        ),
        (winglet(json!({"cant_angle": "95 deg"})), "cant"),
        (
            winglet(json!({"junction_radius": "0 mm"})),
            "needs a junction radius",
        ),
        (
            winglet(json!({"height": "20 mm"})),
            "longer than the whole winglet",
        ),
        (winglet(json!({"extension": "20 mm"})), "extension"),
        (
            wing(json!({"wingtip": {"type": "guided"}})),
            "leading_guide",
        ),
    ] {
        let given = json!({"cmd": "add_feature", "def": def});
        let error = run(&mut doc, &given).unwrap_err();
        assert!(error.contains(says), "{given}: {error}");
        assert_eq!(doc.to_json(), before, "{given}");
    }
}
