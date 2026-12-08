// SPDX-License-Identifier: MIT
//! The sketch Rectangular Pattern's Guide Curve and Size Increment
//! (mitcad#3525, GitHub mitcad/Mitcad#1170): a row of upright slots whose
//! lower cap centres follow an arc while their tops stay level, a row of
//! circles that grow or shrink by a step per copy, and the refusals of a
//! guide the copies cannot reach, an ambiguous one, and sizes the step
//! leaves without a size.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn status_ok(doc: &Document<MockKernel>, feature: &str) {
    match doc.status(feature.parse().unwrap()) {
        Some(FeatureStatus::Ok) => {}
        other => panic!("{feature}: {other:?}"),
    }
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("{id} not in the sketch"))
        .clone()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let e = entity(s, id);
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("{v} is no text"))
        .to_owned()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

/// The copy of every original of the pattern at `index`: original id to
/// copy id.
fn copy_of(s: &Value, index: [u32; 2]) -> Vec<(String, String)> {
    s["patterns"][0]["copies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["index"] == json!(index))
        .unwrap_or_else(|| panic!("no copy {index:?}: {}", s["patterns"]))["entities"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(o, c)| (o.clone(), text(c)))
        .collect()
}

/// The guide arc's circle: centre (20, 100), radius `r`.
const GUIDE_CENTRE: [f64; 2] = [20.0, 100.0];

/// Where the guide circle of radius `r` lies under `x` (its lower half).
fn guide_y(r: f64, x: f64) -> f64 {
    GUIDE_CENTRE[1] - (r * r - (x - GUIDE_CENTRE[0]).powi(2)).sqrt()
}

/// The reported design rebuilt: a block (Sketch1, Extrude1) and on its
/// bottom plane Sketch2 (F3) with one upright 4 mm slot, its upper cap
/// centre fixed at the origin, its lower cap centre on a construction arc
/// (radius 130 about (20, 100), from 240° to 300°) that a radius dimension
/// sizes. Returns the document, the slot's curves, its upper and lower
/// cap centres, the lower cap's arc, the guide arc and its radius
/// dimension.
struct Slots {
    doc: Document<MockKernel>,
    slot: Vec<String>,
    upper: String,
    lower: String,
    lower_arc: String,
    guide: String,
    radius: String,
}

fn slots() -> Slots {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let block = command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-20, -60],
               "width": 100, "height": 80}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": block["region"]}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let r: f64 = 130.0;
    let (from, to) = (240f64.to_radians(), 300f64.to_radians());
    let point = |a: f64| [GUIDE_CENTRE[0] + r * a.cos(), GUIDE_CENTRE[1] + r * a.sin()];
    let arc = command(
        &mut doc,
        json!({"cmd": "sketch.arc", "sketch": "F3", "mode": "center", "center": GUIDE_CENTRE,
               "start": point(from), "end": point(to), "construction": true}),
    );
    let guide = text(&arc["made"][0]);
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.slot", "sketch": "F3", "mode": "center_to_center",
               "a": [0, 0], "b": [0, guide_y(r, 0.0)], "width": 4}),
    );
    let slot: Vec<String> = made["made"].as_array().unwrap().iter().map(text).collect();
    assert_eq!(slot.len(), 4, "{made}");
    let s = sketch(&doc, "F3");
    // Top line, the arc about b (the lower cap), bottom line, the arc
    // about a (the upper cap).
    let lower_arc = slot[1].clone();
    let lower = text(&entity(&s, &lower_arc)["center"]);
    let upper = text(&entity(&s, &slot[3])["center"]);
    let axis = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "line" && e["start"] == upper.as_str() && e["end"] == lower.as_str())
        .map(|e| text(&e["id"]))
        .expect("the slot's centre line");
    let guide_centre = text(&entity(&s, &guide)["center"]);
    command(
        &mut doc,
        json!({"cmd": "sketch.set_fixed", "sketch": "F3", "entities": [upper, guide_centre]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "sketch": "F3",
               "constraint": {"type": "vertical", "line": axis}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "sketch": "F3",
               "constraint": {"type": "coincident", "point": lower, "entity": guide}}),
    );
    let dimension = command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F3",
               "dimension": {"type": "radius", "curve": guide}, "value": r}),
    );
    let radius = text(&dimension["dimensions"][0]);
    Slots {
        doc,
        slot,
        upper,
        lower,
        lower_arc,
        guide,
        radius,
    }
}

/// Checks the five slots against a guide of radius `r`: each copy's upper
/// cap centre 10 mm on from the last at the same height, its lower cap
/// centre on the guide straight below it, the lower cap's arc and the ends
/// of the sides with it, the rest moved by the pitch; the slot regions
/// closed, of the slots' lengths.
fn assert_slots(s: &Value, t: &Slots, r: f64) {
    let moving: Vec<String> = {
        let arc = entity(s, &t.lower_arc);
        vec![text(&arc["center"]), text(&arc["start"]), text(&arc["end"])]
    };
    assert!(near(at(s, &t.upper), [0.0, 0.0]));
    assert!(
        near(at(s, &t.lower), [0.0, guide_y(r, 0.0)]),
        "{:?}",
        at(s, &t.lower)
    );
    for k in 1..5u32 {
        let x = 10.0 * k as f64;
        let drop = guide_y(r, x) - guide_y(r, 0.0);
        for (original, made) in copy_of(s, [k, 0]) {
            if !original.starts_with('p') {
                continue;
            }
            let o = at(s, &original);
            let by = if moving.contains(&original) {
                [x, drop]
            } else {
                [x, 0.0]
            };
            let want = [o[0] + by[0], o[1] + by[1]];
            assert!(
                near(at(s, &made), want),
                "copy {k} of {original}: {:?}, want {want:?}",
                at(s, &made)
            );
        }
    }
    // Five closed slots of 4 mm width, as long as their caps are apart.
    let mut areas: Vec<f64> = s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["area"].as_f64().unwrap())
        .collect();
    areas.sort_by(f64::total_cmp);
    let mut want: Vec<f64> = (0..5)
        .map(|k| std::f64::consts::PI * 4.0 - 4.0 * guide_y(r, 10.0 * k as f64))
        .collect();
    want.sort_by(f64::total_cmp);
    assert_eq!(areas.len(), 5, "{areas:?}");
    for (a, b) in areas.iter().zip(&want) {
        assert!((a - b).abs() < 1e-6, "{areas:?} != {want:?}");
    }
}

#[test]
fn slots_follow_a_guide_arc_with_their_tops_level_and_cut_the_block() {
    let mut t = slots();
    let made = command(
        &mut t.doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F3", "entities": t.slot,
               "direction": [1, 0], "count": [5, 1], "spacing": [10, 10],
               "guide": {"curve": t.guide, "point": t.lower}}),
    );
    let pattern = text(&made["constraints"][0]);
    let s = sketch(&t.doc, "F3");
    assert_eq!(
        s["patterns"][0]["guide"],
        json!({"curve": t.guide, "point": t.lower})
    );
    assert_slots(&s, &t, 130.0);
    // The slots cut the block.
    let regions: Vec<Value> = s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| json!({"sketch": "F3", "region": r["key"]}))
        .collect();
    command(
        &mut t.doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "profiles": regions,
               "extent": {"type": "distance", "distance": 10}, "operation": "cut"}}),
    );
    status_ok(&t.doc, "F4");
    // The arc made smaller: the slots get shorter, their tops stay.
    command(
        &mut t.doc,
        json!({"cmd": "sketch.set_dimension", "sketch": "F3", "dimension": t.radius,
               "value": 125}),
    );
    let s = sketch(&t.doc, "F3");
    assert_slots(&s, &t, 125.0);
    status_ok(&t.doc, "F3");
    status_ok(&t.doc, "F4");
    // Saved and opened again: the record and the places stay.
    let mut loaded = Document::from_json(&t.doc.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let after = sketch(&loaded, "F3");
    assert_eq!(after["patterns"], s["patterns"]);
    assert_slots(&after, &t, 125.0);
    // Edit Pattern keeps the guide when it is left out; a new pitch
    // slides the copies along the arc; `null` takes the guide away and
    // the copies are plain copies again.
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F3", "pattern": pattern,
               "spacing": [8, 10]}),
    );
    let s = sketch(&loaded, "F3");
    assert_eq!(s["patterns"][0]["guide"]["point"], t.lower.as_str());
    let (_, copy) = copy_of(&s, [3, 0])
        .into_iter()
        .find(|(o, _)| *o == t.lower)
        .unwrap();
    assert!(
        near(at(&s, &copy), [24.0, guide_y(125.0, 24.0)]),
        "{:?}",
        at(&s, &copy)
    );
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F3", "pattern": pattern,
               "guide": null}),
    );
    let s = sketch(&loaded, "F3");
    assert!(s["patterns"][0]["guide"].is_null(), "{}", s["patterns"][0]);
    let (_, copy) = copy_of(&s, [3, 0])
        .into_iter()
        .find(|(o, _)| *o == t.lower)
        .unwrap();
    assert!(
        near(at(&s, &copy), [24.0, guide_y(125.0, 0.0)]),
        "{:?}",
        at(&s, &copy)
    );
}

#[test]
fn a_guide_the_copies_cannot_reach_or_reach_ambiguously_is_refused_in_words() {
    let mut t = slots();
    // A pitch of 30 mm puts the last copies past the arc's end.
    let far = rejected(
        &mut t.doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F3", "entities": t.slot,
               "direction": [1, 0], "count": [5, 1], "spacing": [30, 10],
               "guide": {"curve": t.guide, "point": t.lower}}),
    );
    assert!(far.contains("does not cross"), "{far}");
    // Two rows, the end of an arc as the guided point, and a patterned
    // curve as the guide.
    let rows = rejected(
        &mut t.doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F3", "entities": t.slot,
               "direction": [1, 0], "count": [5, 2], "spacing": [10, 10],
               "guide": {"curve": t.guide, "point": t.lower}}),
    );
    assert!(rows.contains("one row"), "{rows}");
    let s = sketch(&t.doc, "F3");
    let end = text(&entity(&s, &t.lower_arc)["end"]);
    let kept = rejected(
        &mut t.doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F3", "entities": t.slot,
               "direction": [1, 0], "count": [5, 1], "spacing": [10, 10],
               "guide": {"curve": t.guide, "point": end}}),
    );
    assert!(kept.contains("end of an arc"), "{kept}");
    let own = rejected(
        &mut t.doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F3", "entities": t.slot,
               "direction": [1, 0], "count": [5, 1], "spacing": [10, 10],
               "guide": {"curve": t.slot[0], "point": t.lower}}),
    );
    assert!(
        own.contains("cannot be one of the patterned objects"),
        "{own}"
    );
    // Nothing was made.
    assert!(
        sketch(&t.doc, "F3")["patterns"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // A circle row about a guide circle centred on the row: each copy's
    // reach meets it above and below, equally far.
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let dot = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [0, 0],
               "radius": 1}),
    );
    let dot = text(&dot["made"][0]);
    let ring = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [20, 0],
               "radius": 30, "construction": true}),
    );
    let ring = text(&ring["made"][0]);
    let centre = text(&entity(&sketch(&d, "F1"), &dot)["center"]);
    let ambiguous = rejected(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [dot],
               "direction": [1, 0], "count": [3, 1], "spacing": [10, 10],
               "guide": {"curve": ring, "point": centre}}),
    );
    assert!(ambiguous.contains("ambiguous"), "{ambiguous}");
}

#[test]
fn a_circle_row_slides_its_centres_onto_a_guide_line() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let circle = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [0, 0],
               "radius": 2}),
    );
    let circle = text(&circle["made"][0]);
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-10, -5], "end": [100, 50],
               "construction": true}),
    );
    let line = text(&line["made"][0]);
    let s = sketch(&d, "F1");
    let centre = text(&entity(&s, &circle)["center"]);
    command(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [circle],
               "direction": [1, 0], "count": [5, 1], "spacing": [10, 10],
               "guide": {"curve": line, "point": centre}}),
    );
    let s = sketch(&d, "F1");
    for k in 1..5u32 {
        let x = 10.0 * k as f64;
        for (original, made) in copy_of(&s, [k, 0]) {
            if original == centre {
                assert!(
                    near(at(&s, &made), [x, x / 2.0]),
                    "copy {k}: {:?}",
                    at(&s, &made)
                );
            } else if original == circle {
                let radius = entity(&s, &made)["radius"].as_f64().unwrap();
                assert!((radius - 2.0).abs() < 1e-9, "copy {k}: radius {radius}");
            }
        }
    }
}

/// A 12 mm circle about a fixed centre at the origin with its diameter
/// dimension: the document, the circle and the dimension.
fn dot() -> (Document<MockKernel>, String, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let circle = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [0, 0],
               "radius": 6}),
    );
    let circle = text(&circle["made"][0]);
    let centre = text(&entity(&sketch(&d, "F1"), &circle)["center"]);
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [centre]}),
    );
    let dimension = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "diameter", "curve": circle}, "value": 12}),
    );
    let dimension = text(&dimension["dimensions"][0]);
    (d, circle, dimension)
}

/// The diameters of the original circle and its copies, in the copy
/// order, with their centres' x.
fn diameters(s: &Value, circle: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut of = |c: &str| {
        let e = entity(s, c);
        out.push((
            at(s, &text(&e["center"]))[0],
            2.0 * e["radius"].as_f64().unwrap(),
        ));
    };
    of(circle);
    for copy in s["patterns"][0]["copies"].as_array().unwrap() {
        of(copy["entities"][circle].as_str().unwrap());
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn assert_diameters(s: &Value, circle: &str, want: &[f64]) {
    let got = diameters(s, circle);
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (k, ((x, d), w)) in got.iter().zip(want).enumerate() {
        assert!((x - 20.0 * k as f64).abs() < 1e-6, "{got:?}");
        assert!((d - w).abs() < 1e-6, "{got:?} != {want:?}");
    }
}

#[test]
fn a_size_increment_steps_the_copies_diameters() {
    let (mut d, circle, dimension) = dot();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [circle],
               "direction": [1, 0], "count": [5, 1], "spacing": [20, 10],
               "size_increment": {"dimension": dimension, "step": -2}}),
    );
    let pattern = text(&made["constraints"][0]);
    let s = sketch(&d, "F1");
    assert_diameters(&s, &circle, &[12.0, 10.0, 8.0, 6.0, 4.0]);
    // The step is the pattern's own value, listed with the spacings.
    let values = s["patterns"][0]["values"].as_array().unwrap();
    assert_eq!(values.len(), 3, "{values:?}");
    assert_eq!(values[2]["value"], -2.0);
    assert_eq!(
        s["patterns"][0]["size_increment"]["dimension"],
        dimension.as_str()
    );
    // The copies follow the dimension.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension,
               "value": 14}),
    );
    assert_diameters(&sketch(&d, "F1"), &circle, &[14.0, 12.0, 10.0, 8.0, 6.0]);
    // Saved and opened again.
    let before = sketch(&d, "F1");
    let mut loaded = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let after = sketch(&loaded, "F1");
    assert_eq!(after["patterns"], before["patterns"]);
    assert_diameters(&after, &circle, &[14.0, 12.0, 10.0, 8.0, 6.0]);
    // Growth, and a zero step (copies of the original's size).
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": pattern,
               "size_increment": {"dimension": dimension, "step": 3}}),
    );
    assert_diameters(
        &sketch(&loaded, "F1"),
        &circle,
        &[14.0, 17.0, 20.0, 23.0, 26.0],
    );
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": pattern,
               "size_increment": {"dimension": dimension, "step": 0}}),
    );
    assert_diameters(&sketch(&loaded, "F1"), &circle, &[14.0; 5]);
    // A step that leaves the last copy without a size, and a dimension
    // that does the same, are refused in words; the pattern stays.
    let zero = rejected(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": pattern,
               "size_increment": {"dimension": dimension, "step": -3.5}}),
    );
    assert!(zero.contains("zero or less"), "{zero}");
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": pattern,
               "size_increment": {"dimension": dimension, "step": -2}}),
    );
    let small = rejected(
        &mut loaded,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension,
               "value": 8}),
    );
    assert!(small.contains("zero or less"), "{small}");
    assert_diameters(
        &sketch(&loaded, "F1"),
        &circle,
        &[14.0, 12.0, 10.0, 8.0, 6.0],
    );
    // `null` takes the increment away.
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": pattern,
               "size_increment": null}),
    );
    let s = sketch(&loaded, "F1");
    assert!(s["patterns"][0]["size_increment"].is_null());
    assert_diameters(&s, &circle, &[14.0; 5]);
}

#[test]
fn a_size_increment_needs_a_diameter_or_radius_of_a_patterned_circle() {
    let (mut d, circle, _) = dot();
    let other = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [0, 30],
               "radius": 3}),
    );
    let other = text(&other["made"][0]);
    let foreign = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "radius", "curve": other}, "value": 3}),
    );
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [circle],
               "direction": [1, 0], "count": [5, 1], "spacing": [20, 10],
               "size_increment": {"dimension": foreign["dimensions"][0], "step": 1}}),
    );
    assert!(
        refused.contains("diameter or radius dimension of a patterned circle"),
        "{refused}"
    );
    // A radius dimension steps the radius.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [other],
               "direction": [1, 0], "count": [3, 1], "spacing": [20, 10],
               "size_increment": {"dimension": foreign["dimensions"][0], "step": 1}}),
    );
    assert!(made["constraints"][0].is_string());
    let s = sketch(&d, "F1");
    let radii: Vec<f64> = s["patterns"][0]["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            entity(&s, c["entities"][&other].as_str().unwrap())["radius"]
                .as_f64()
                .unwrap()
        })
        .collect();
    assert_eq!(radii.len(), 2);
    assert!(
        (radii[0] - 4.0).abs() < 1e-6 && (radii[1] - 5.0).abs() < 1e-6,
        "{radii:?}"
    );
}
