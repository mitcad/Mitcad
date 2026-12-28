// SPDX-License-Identifier: MIT
//! The middle of a free stretch of a side (mitcad#1401), with the mock
//! kernel: on a side with a cross member at its middle, a click near the
//! middle of either half snaps to the middle of that free stretch, and the
//! part placed there stays centred between the cross member and the
//! side's end when the cross member moves or the side's length changes;
//! when the cross member goes, each keeps its place, bound to the nearer
//! end of the side. An edit to Middle of Gap keeps a part in place and
//! binds it the same way. A profile removed takes its slide's parameter
//! along also when its own length uses it (mitcad#6722).
//!
//! Also the profiles that touch the side without standing on it
//! (mitcad#7303, MitCad Cloud report #2605): the member of a corner the side
//! hangs from by either end, one lying across it, and a crossbar of the
//! opposite rail that ends against it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// A 30 profile 1000 long standing at the origin (the side), and its slot
/// `slot_y+_1` as `at.geometry`.
fn target(doc: &mut Document<MockKernel>) -> (Value, Value) {
    let t = first(doc, "p30", [0.0; 3], 1000.0);
    let tp = derived(doc, component(&t));
    (t, json!({"mount": format!("{tp}:mount(slot_y+_1)")}))
}

fn side_at(t: &Value, slot: &Value, at: Value) -> Value {
    let mut fields = json!({"occurrence": t["occurrence"], "geometry": slot});
    for (key, value) in at.as_object().unwrap() {
        fields[key] = value.clone();
    }
    fields
}

/// A 30 profile 200 long on the side's y+ slot with `at` merged in.
fn on_side(doc: &mut Document<MockKernel>, t: &Value, slot: &Value, at: Value) -> Value {
    place(
        doc,
        json!({"part": {"source": "S1"}, "at": side_at(t, slot, at), "length": 200}),
    )
}

/// What `build_preview` says of a part 200 long on the side.
fn preview(doc: &Document<MockKernel>, t: &Value, slot: &Value, at: Value) -> Value {
    query(
        doc,
        json!({"query": "build_preview", "part": {"source": "S1"}, "length": 200,
               "at": side_at(t, slot, at)}),
    )
}

/// Where a part on the side stands along it (its centre's z).
fn along(doc: &Document<MockKernel>, answer: &Value) -> f64 {
    placed(doc, occurrence(answer)).translation[2]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn assert_at(doc: &Document<MockKernel>, answer: &Value, expected: f64) {
    let at = along(doc, answer);
    assert!(near(at, expected), "{at} instead of {expected}");
}

/// Sets the side's length.
fn lengthen(doc: &mut Document<MockKernel>, t: &Value, length: f64) {
    let id = doc.part_info(component(t)).unwrap().length.unwrap().0;
    let name = doc.parameters().name(id);
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "value": length}),
    )
    .unwrap();
    all_ok(doc);
}

/// The record's reference of a placed part.
fn from_of(doc: &Document<MockKernel>, answer: &Value) -> Option<&'static str> {
    doc.part_info(component(answer))
        .and_then(|i| i.record.from)
        .map(|f| f.as_str())
}

/// The name and the expression of the parameter a placed part's joint
/// slides by.
fn slide(doc: &Document<MockKernel>, answer: &Value) -> (String, String) {
    let joint = answer["joint"].as_str().unwrap().parse().unwrap();
    let FeatureDef::Joint(j) = &doc.feature(joint).unwrap().def else {
        panic!("a joint");
    };
    let id = j.position[&mitcad_model::joints::Motion::Tx];
    let p = doc.parameters().get(id).unwrap();
    (p.name().to_owned(), p.expression().to_owned())
}

#[test]
fn a_profile_in_the_middle_of_a_free_stretch_stays_centred_between_the_profiles() {
    let mut doc = design();
    let (t, slot) = target(&mut doc);
    // A cross member at the side's middle: 485 to 515.
    let m = on_side(&mut doc, &t, &slot, json!({"point": [0.0, 15.0, 503.0]}));
    assert_at(&doc, &m, 500.0);
    // The free stretches either side of it, 0 to 485 and 515 to 1000, are
    // snaps at their middles (242.5 and 757.5, about a quarter and three
    // quarters of the side; the snaps' offsets are the near faces).
    let shown = preview(&doc, &t, &slot, json!({"point": [0.0, 15.0, 246.0]}));
    let gaps: Vec<f64> = shown["snaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "gap")
        .map(|s| s["offset"].as_f64().unwrap())
        .collect();
    assert_eq!(gaps.len(), 2, "{}", shown["snaps"]);
    assert!(near(gaps[0], 227.5) && near(gaps[1], 742.5), "{gaps:?}");
    // A click near the first one's middle takes it: from the middle of the
    // gap, offset 0, between end A and the cross member.
    let side = &shown["side"];
    assert_eq!(side["kind"], "gap", "{side}");
    assert_eq!(side["from"], "gap");
    assert!(near(side["offset"].as_f64().unwrap(), 0.0), "{side}");
    assert!(near(side["gap"]["start"].as_f64().unwrap(), 0.0), "{side}");
    assert!(near(side["gap"]["end"].as_f64().unwrap(), 485.0), "{side}");
    assert!(side["gap"]["a"].is_null(), "{side}");
    assert_eq!(side["gap"]["b"], m["component"], "{side}");
    let a = on_side(&mut doc, &t, &slot, json!({"point": [0.0, 15.0, 246.0]}));
    let b = on_side(&mut doc, &t, &slot, json!({"point": [0.0, 15.0, 760.0]}));
    assert_at(&doc, &a, 242.5);
    assert_at(&doc, &b, 757.5);
    assert_eq!(from_of(&doc, &a), Some("gap"));
    assert_eq!(from_of(&doc, &b), Some("gap"));
    let gap_of = |doc: &Document<MockKernel>, answer: &Value| {
        doc.part_info(component(answer)).unwrap().record.gap
    };
    assert_eq!(gap_of(&doc, &a), Some([None, Some(component(&m))]));
    assert_eq!(gap_of(&doc, &b), Some([Some(component(&m)), None]));
    all_ok(&doc);
    // Their slides are expressions of the cross member's slide (and of the
    // side's length towards end B).
    let (m_slide, _) = slide(&doc, &m);
    let length = doc.part_info(component(&t)).unwrap().length.unwrap().0;
    let length = doc.parameters().name(length);
    assert_eq!(slide(&doc, &a).1, format!("{m_slide} / 2 - 7.5"));
    assert_eq!(
        slide(&doc, &b).1,
        format!("({m_slide} + {length}) / 2 + 7.5")
    );
    // The cross member moves 100 towards end B: both stay centred.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": m["component"],
               "at": {"offset": 100, "from": "middle"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_at(&doc, &m, 600.0);
    assert_at(&doc, &a, 292.5);
    assert_at(&doc, &b, 807.5);
    // The side grows to 1200: the cross member at 700, the one towards end
    // B follows that end too.
    lengthen(&mut doc, &t, 1200.0);
    assert_at(&doc, &m, 700.0);
    assert_at(&doc, &a, 342.5);
    assert_at(&doc, &b, 957.5);
    // The cross member goes: no error, each keeps its place, bound to the
    // nearer end of the side, and its slide's parameter goes with it.
    command(
        &mut doc,
        json!({"cmd": "build_remove", "component": m["component"]}),
    )
    .unwrap();
    all_ok(&doc);
    assert_at(&doc, &a, 342.5);
    assert_at(&doc, &b, 957.5);
    assert_eq!(from_of(&doc, &a), Some("a"));
    assert_eq!(from_of(&doc, &b), Some("b"));
    assert_eq!(gap_of(&doc, &a), None);
    assert_eq!(gap_of(&doc, &b), None);
    assert!(
        doc.parameters().find(&m_slide).is_none(),
        "{m_slide} is still a parameter"
    );
    lengthen(&mut doc, &t, 1400.0);
    assert_at(&doc, &a, 342.5);
    assert_at(&doc, &b, 1157.5);
}

#[test]
fn an_edit_to_middle_of_gap_keeps_the_part_in_place_and_binds_it() {
    let mut doc = design();
    let (t, slot) = target(&mut doc);
    let m = on_side(&mut doc, &t, &slot, json!({"point": [0.0, 15.0, 503.0]}));
    // 100 from end A: its centre at 115, 127.5 before the middle of the
    // free stretch from end A to the cross member (242.5).
    let p = on_side(&mut doc, &t, &slot, json!({"offset": 100}));
    assert_at(&doc, &p, 115.0);
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": p["component"], "at": {"from": "gap"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_at(&doc, &p, 115.0);
    assert_eq!(from_of(&doc, &p), Some("gap"));
    // The cross member moves 100 towards end B: the stretch's middle at
    // 292.5, the part 127.5 before it.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": m["component"],
               "at": {"offset": 100, "from": "middle"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_at(&doc, &p, 165.0);
    // An offset alone is from the middle of the gap it has.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": p["component"], "at": {"offset": 0}}),
    )
    .unwrap();
    assert_at(&doc, &p, 292.5);
    // The cross member is never centred between parts bound to it (a
    // cycle): with p left out its free stretch is the whole side, and it
    // stays where it is, 100 past the middle.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": m["component"], "at": {"from": "gap"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_at(&doc, &m, 600.0);
    assert_at(&doc, &p, 292.5);
}

#[test]
fn a_removed_profile_takes_its_slide_that_its_own_length_uses() {
    // mitcad#6722: its joint goes before the profile does.
    let mut doc = design();
    let (t, slot) = target(&mut doc);
    let m = on_side(&mut doc, &t, &slot, json!({"point": [0.0, 15.0, 503.0]}));
    assert_at(&doc, &m, 500.0);
    let (m_slide, _) = slide(&doc, &m);
    let length = doc.part_info(component(&m)).unwrap().length.unwrap().0;
    let length = doc.parameters().name(length);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": length, "expression": format!("{m_slide} * 0.4")}),
    )
    .unwrap();
    all_ok(&doc);
    command(
        &mut doc,
        json!({"cmd": "build_remove", "component": m["component"]}),
    )
    .unwrap();
    all_ok(&doc);
    for name in [&m_slide, &length] {
        assert!(
            doc.parameters().find(name).is_none(),
            "{name} is still a parameter"
        );
    }
}

// Profiles that touch a side without standing on its slot (mitcad#7303).

/// A 30 post 1000 long standing at the origin and a rail `length` long
/// lying across its top: along +Y from the post's outer side (y -15), the
/// post's end against the rail's underside (z 1000) over the first 30 from
/// the rail's end A, or from its end B with `flip`. `at` is merged into
/// where the rail goes. Returns the post, the rail and the rail's slot
/// facing down.
fn corner(
    doc: &mut Document<MockKernel>,
    length: f64,
    flip: bool,
    at: Value,
) -> (Value, Value, Value) {
    let post = first(doc, "p30", [0.0; 3], 1000.0);
    let rail = across_end(doc, &post, "end_b", length, flip, at);
    let slot = slot_facing(doc, &rail, [0.0, 0.0, -1.0]);
    (post, rail, slot)
}

/// A 30 rail along +Y across the end `end` of a post.
fn across_end(
    doc: &mut Document<MockKernel>,
    post: &Value,
    end: &str,
    length: f64,
    flip: bool,
    at: Value,
) -> Value {
    let part = derived(doc, component(post));
    let geometry = json!({"mount": format!("{part}:mount({end})")});
    let mut fields = json!({"part": {"source": "S1"}, "length": length, "flip": flip});
    fields["at"] = side_at(post, &geometry, json!({"direction": [0, 1, 0]}));
    for (key, value) in at.as_object().unwrap() {
        if key == "mitre" {
            fields[key] = value.clone();
        } else {
            fields["at"][key] = value.clone();
        }
    }
    let rail = place(doc, fields);
    all_ok(doc);
    rail
}

/// The slot of a placed 30 profile that faces along `out` in the design, as
/// `at.geometry`.
fn slot_facing(doc: &Document<MockKernel>, part: &Value, out: [f64; 3]) -> Value {
    let info = doc.part_info(component(part)).unwrap();
    let world = placed(doc, occurrence(part));
    let (name, _) = info
        .slots()
        .into_iter()
        .find(|(_, t)| {
            let z = world.after(t).apply_vector([0.0, 0.0, 1.0]);
            (0..3).map(|i| z[i] * out[i]).sum::<f64>() > 1.0 - 1e-6
        })
        .expect("a slot that way");
    json!({"mount": format!("{}:mount({name})", info.part.unwrap())})
}

/// Where a part stands along the corner's rail in the design (its y).
fn y_of(doc: &Document<MockKernel>, answer: &Value) -> f64 {
    placed(doc, occurrence(answer)).translation[1]
}

fn assert_y(doc: &Document<MockKernel>, answer: &Value, expected: f64) {
    let y = y_of(doc, answer);
    assert!(near(y, expected), "{y} instead of {expected}");
}

/// A click on the underside of the corner's rail.
fn under(y: f64) -> Value {
    json!({"point": [0.0, y, 1000.0]})
}

/// The near faces of the 30 wide part at the preview's middle of gap
/// markers.
fn gap_markers(shown: &Value) -> Vec<f64> {
    shown["snaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "gap")
        .map(|s| s["offset"].as_f64().unwrap())
        .collect()
}

fn assert_markers(shown: &Value, expected: &[f64]) {
    let found = gap_markers(shown);
    assert!(
        found.len() == expected.len() && found.iter().zip(expected).all(|(a, b)| near(*a, *b)),
        "{found:?} instead of {expected:?}: {}",
        shown["snaps"]
    );
}

/// The name of a placed part's length parameter.
fn length_name(doc: &Document<MockKernel>, part: &Value) -> String {
    let id = doc.part_info(component(part)).unwrap().length.unwrap().0;
    doc.parameters().name(id)
}

/// The entry of a placed part in `build_parts`.
fn listed(doc: &Document<MockKernel>, part: &Value) -> Value {
    query(doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == part["component"])
        .unwrap()
        .clone()
}

fn assert_offset(doc: &Document<MockKernel>, part: &Value, expected: f64) {
    let entry = listed(doc, part);
    let offset = entry["offset"].as_f64().unwrap();
    assert!(near(offset, expected), "{offset} instead of {expected}");
}

fn edit_at(doc: &mut Document<MockKernel>, part: &Value, at: Value) {
    command(
        doc,
        json!({"cmd": "build_edit", "component": part["component"], "at": at}),
    )
    .unwrap();
    all_ok(doc);
}

#[test]
fn the_member_a_corner_hangs_the_side_from_bounds_the_free_stretch() {
    // The reported frame: a rail hung from a corner member by its end A, a
    // crossbar at its middle and one flush with its end B.
    let mut doc = design();
    let (post, rail, slot) = corner(&mut doc, 800.0, false, json!({}));
    let m = on_side(
        &mut doc,
        &rail,
        &slot,
        json!({"from": "middle", "offset": 0}),
    );
    assert_y(&doc, &m, 385.0);
    // The lower half still ends at the rail's free end B: 30 to 385 and 415
    // to 800, their middles 207.5 and 607.5 from end A.
    let shown = preview(&doc, &rail, &slot, under(385.0));
    assert_markers(&shown, &[192.5, 592.5]);
    let b = on_side(&mut doc, &rail, &slot, json!({"from": "b", "offset": 0}));
    assert_y(&doc, &b, 770.0);

    // The two markers, 30 to 385 and 415 to 770, and what a click on each
    // takes.
    let shown = preview(&doc, &rail, &slot, under(192.5));
    assert_markers(&shown, &[192.5, 577.5]);
    let side = &shown["side"];
    assert_eq!(side["kind"], "gap", "{side}");
    assert!(near(side["offset"].as_f64().unwrap(), 0.0), "{side}");
    assert!(near(side["gap"]["start"].as_f64().unwrap(), 30.0), "{side}");
    assert!(near(side["gap"]["end"].as_f64().unwrap(), 385.0), "{side}");
    assert_eq!(side["gap"]["a"], post["component"], "{side}");
    assert_eq!(side["gap"]["b"], m["component"], "{side}");
    let shown = preview(&doc, &rail, &slot, under(577.5));
    assert_eq!(shown["side"]["kind"], "gap", "{}", shown["side"]);
    assert_eq!(shown["side"]["gap"]["a"], m["component"]);
    assert_eq!(shown["side"]["gap"]["b"], b["component"]);

    let upper = on_side(&mut doc, &rail, &slot, under(192.5));
    let lower = on_side(&mut doc, &rail, &slot, under(577.5));
    all_ok(&doc);
    assert_y(&doc, &upper, 192.5);
    assert_y(&doc, &lower, 577.5);
    let record = doc.part_info(component(&upper)).unwrap().record;
    assert_eq!(
        record.gap,
        Some([Some(component(&post)), Some(component(&m))])
    );
    // The corner member is at rest with the rail's end A: no parameter.
    let (m_slide, _) = slide(&doc, &m);
    let (b_slide, _) = slide(&doc, &b);
    assert_eq!(slide(&doc, &upper).1, format!("{m_slide} / 2 + 7.5"));
    assert_eq!(
        slide(&doc, &lower).1,
        format!("({m_slide} + {b_slide}) / 2")
    );

    // Another width: the four clearances stay alike in pairs, all 87.5 at
    // 500 (30 to 117.5, 147.5 to 235, 265 to 352.5, 382.5 to 470).
    lengthen(&mut doc, &rail, 500.0);
    assert_y(&doc, &upper, 117.5);
    assert_y(&doc, &m, 235.0);
    assert_y(&doc, &lower, 352.5);
    assert_y(&doc, &b, 470.0);
    assert_offset(&doc, &upper, 0.0);
    assert_offset(&doc, &lower, 0.0);
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    all_ok(&doc);
    assert_y(&doc, &upper, 192.5);

    // Saved and opened again it follows the same way.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    all_ok(&opened);
    assert_y(&opened, &upper, 192.5);
    lengthen(&mut opened, &rail, 500.0);
    assert_y(&opened, &upper, 117.5);
    assert_offset(&opened, &upper, 0.0);

    // An offset from the middle, kept when the width changes.
    edit_at(&mut doc, &upper, json!({"offset": 20}));
    assert_y(&doc, &upper, 212.5);
    assert_eq!(slide(&doc, &upper).1, format!("{m_slide} / 2 + 27.5"));
    lengthen(&mut doc, &rail, 500.0);
    assert_y(&doc, &upper, 137.5);
    assert_offset(&doc, &upper, 20.0);

    // The corner member goes: the crossbar keeps its place, bound to the
    // nearer end, as when a profile on the slot goes.
    command(
        &mut doc,
        json!({"cmd": "build_remove", "component": post["component"]}),
    )
    .unwrap();
    all_ok(&doc);
    assert_y(&doc, &upper, 137.5);
    assert_eq!(from_of(&doc, &upper), Some("a"));
    assert_eq!(from_of(&doc, &lower), Some("gap"));
}

#[test]
fn a_part_saved_off_the_middle_beside_a_corner_opens_in_place_and_offset_0_centres_it() {
    let mut doc = design();
    let (_, rail, slot) = corner(&mut doc, 800.0, false, json!({}));
    let m = on_side(
        &mut doc,
        &rail,
        &slot,
        json!({"from": "middle", "offset": 0}),
    );
    let p = on_side(&mut doc, &rail, &slot, under(192.5));
    // As it was saved before the corner member counted: centred from the
    // rail's end A, 15 short.
    let (name, _) = slide(&doc, &p);
    let (m_slide, _) = slide(&doc, &m);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": name, "expression": format!("{m_slide} / 2 - 7.5")}),
    )
    .unwrap();
    all_ok(&doc);
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    all_ok(&opened);
    assert_y(&opened, &p, 177.5);
    assert_eq!(listed(&opened, &p)["from"], "gap");
    assert_offset(&opened, &p, -15.0);
    // From again alone keeps it there; an explicit 0 centres it.
    edit_at(&mut opened, &p, json!({"from": "gap"}));
    assert_y(&opened, &p, 177.5);
    assert_offset(&opened, &p, -15.0);
    edit_at(&mut opened, &p, json!({"from": "gap", "offset": 0}));
    assert_y(&opened, &p, 192.5);
    assert_offset(&opened, &p, 0.0);
    command(&mut opened, json!({"cmd": "undo"})).unwrap();
    all_ok(&opened);
    assert_y(&opened, &p, 177.5);
}

#[test]
fn a_corner_member_at_the_sides_end_b_stays_with_that_end() {
    // The rail hung by its end B: its end A is free, the corner member on
    // its last 30.
    let mut doc = design();
    let (post, rail, slot) = corner(&mut doc, 800.0, true, json!({}));
    let m = on_side(
        &mut doc,
        &rail,
        &slot,
        json!({"from": "middle", "offset": 0}),
    );
    // 0 to 385 from the free end A and 415 to 770 to the post: their
    // middles at 192.5 and 592.5 from end A, which is at y 785.
    let shown = preview(&doc, &rail, &slot, under(192.5));
    assert_markers(&shown, &[177.5, 577.5]);
    let side = &shown["side"];
    assert_eq!(side["kind"], "gap", "{side}");
    assert_eq!(side["gap"]["a"], m["component"], "{side}");
    assert_eq!(side["gap"]["b"], post["component"], "{side}");
    let p = on_side(&mut doc, &rail, &slot, under(192.5));
    all_ok(&doc);
    assert_y(&doc, &p, 192.5);
    let (m_slide, _) = slide(&doc, &m);
    let length = length_name(&doc, &rail);
    assert_eq!(
        slide(&doc, &p).1,
        format!("({m_slide} + {length}) / 2 - 7.5")
    );
    // 265 to 470 at 500: 367.5 from end A, now at y 485.
    lengthen(&mut doc, &rail, 500.0);
    assert_y(&doc, &p, 117.5);
    assert_offset(&doc, &p, 0.0);
}

#[test]
fn a_mitred_corner_and_one_set_in_take_up_what_they_cover() {
    // A shared miter: the rail level with the post's top, its underside
    // (z 970) free from the corner's inside on.
    let mut doc = design();
    doc.kernel().half_space_cuts.set(true);
    let (_, rail, slot) = corner(&mut doc, 800.0, false, json!({"mitre": {"cut": "shared"}}));
    let shown = preview(&doc, &rail, &slot, json!({"point": [0.0, 400.0, 970.0]}));
    assert_markers(&shown, &[400.0]);
    // The rail reaching 20 past the post: the post covers 20 to 50, and the
    // 20 before it take no 30 wide part.
    let mut doc = design();
    let (post, rail, slot) = corner(&mut doc, 800.0, false, json!({"offset": -20}));
    let shown = preview(&doc, &rail, &slot, under(390.0));
    assert_markers(&shown, &[410.0]);
    let gap = &shown["side"]["gap"];
    assert!(near(gap["start"].as_f64().unwrap(), 50.0), "{gap}");
    assert_eq!(gap["a"], post["component"], "{gap}");
    assert!(gap["b"].is_null(), "{gap}");
}

#[test]
fn only_a_profile_that_touches_the_side_counts() {
    let mut doc = design();
    let (post, rail, slot) = corner(&mut doc, 800.0, false, json!({}));
    let lying = |doc: &mut Document<MockKernel>, z: f64| {
        let p = place(
            doc,
            json!({"part": {"source": "S1"}, "length": 600,
                   "at": {"point": [-300.0, 300.0, z], "direction": [1, 0, 0]}}),
        );
        all_ok(doc);
        p
    };
    // Below the rail across its line, 20 off its underside: nothing.
    lying(&mut doc, 950.0);
    let shown = preview(&doc, &rail, &slot, under(600.0));
    assert_markers(&shown, &[400.0]);
    assert_eq!(shown["side"]["gap"]["a"], post["component"]);
    assert!(shown["side"]["gap"]["b"].is_null(), "{}", shown["side"]);
    // Against the underside (from 970 to 1000): it splits the side.
    let mut doc = design();
    let (_, rail, slot) = corner(&mut doc, 800.0, false, json!({}));
    let bar = lying(&mut doc, 970.0);
    let at = y_of(&doc, &bar) + 15.0;
    let shown = preview(&doc, &rail, &slot, under(600.0));
    assert_markers(
        &shown,
        &[
            (30.0 + at - 15.0) / 2.0 - 15.0,
            (at + 15.0 + 800.0) / 2.0 - 15.0,
        ],
    );
    assert_eq!(shown["side"]["gap"]["a"], bar["component"]);
}

#[test]
fn a_crossbar_of_the_opposite_rail_bounds_the_stretch_and_is_followed() {
    // Two rails, across the post's top and its foot; the crossbars stand on
    // the upper one and end against the lower one.
    let mut doc = design();
    let (post, upper, down) = corner(&mut doc, 800.0, false, json!({}));
    let lower = across_end(&mut doc, &post, "end_a", 800.0, false, json!({}));
    let up = slot_facing(&doc, &lower, [0.0, 0.0, 1.0]);
    let bar = |doc: &mut Document<MockKernel>, rail: &Value, slot: &Value, at: Value| {
        let p = place(
            doc,
            json!({"part": {"source": "S1"}, "at": side_at(rail, slot, at), "length": 1000}),
        );
        all_ok(doc);
        p
    };
    let m = bar(
        &mut doc,
        &upper,
        &down,
        json!({"from": "middle", "offset": 0}),
    );
    let b = bar(&mut doc, &upper, &down, json!({"from": "b", "offset": 0}));
    // On the lower rail's upper side: the same two stretches.
    let click = |y: f64| json!({"point": [0.0, y, 0.0]});
    let shown = preview(&doc, &lower, &up, click(192.5));
    assert_markers(&shown, &[192.5, 577.5]);
    assert_eq!(shown["side"]["gap"]["a"], post["component"]);
    assert_eq!(shown["side"]["gap"]["b"], m["component"]);
    let p = bar(&mut doc, &lower, &up, click(192.5));
    assert_y(&doc, &p, 192.5);
    // It follows the crossbar's slide on the other rail.
    let (m_slide, _) = slide(&doc, &m);
    let (b_slide, _) = slide(&doc, &b);
    assert_eq!(slide(&doc, &p).1, format!("{m_slide} / 2 + 7.5"));
    lengthen(&mut doc, &upper, 500.0);
    assert_y(&doc, &m, 235.0);
    assert_y(&doc, &p, 117.5);
    lengthen(&mut doc, &upper, 800.0);
    // The crossbar centred in its turn: the part that follows it ends
    // against its rail and is left out, so no cycle is made.
    edit_at(&mut doc, &m, json!({"from": "gap", "offset": 0}));
    assert_eq!(slide(&doc, &m).1, format!("{b_slide} / 2 + 7.5"));
    assert_y(&doc, &m, 385.0);
    assert_y(&doc, &p, 192.5);
}
