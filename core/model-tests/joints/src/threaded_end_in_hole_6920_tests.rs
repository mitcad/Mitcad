// SPDX-License-Identifier: MIT
//! A threaded end in the hole or on the round end of an ordinary body
//! (mitcad#6920): its shoulder stands its gap off the rim, in a plain hole
//! and in a tapped one, and follows a changed size; an inside end goes onto
//! a stub by the shorter of the two; what does not fit is told. A frame
//! without thread data stands as it did.

use serde_json::{Value, json};

use mitcad_model::ids::OccurrenceUid;

use super::holes_6920::{EPS, Hole, Shop, Walls, query, run, shop};

/// The height of the placed part's z = 0 (a plug's shoulder, a socket's rim)
/// over the component `on`'s own z = 0.
fn height(shop: &Shop, part: &Value, on: &Walls) -> f64 {
    let part: OccurrenceUid = part["occurrence"].as_str().unwrap().parse().unwrap();
    let into = mitcad_model::assembly::inverse(&shop.doc.placement(on.occurrence).unwrap());
    let at = into.after(&shop.doc.placement(part).unwrap());
    let [x, y, z] = at.apply_point([0.0; 3]);
    assert!(x.abs() < EPS && y.abs() < EPS, "off the axis: {x}, {y}");
    z
}

fn joint(shop: &Shop) -> Value {
    query(&shop.doc, json!({"query": "joints"}))["joints"][0].clone()
}

fn notes(shop: &Shop) -> Vec<String> {
    let joint = joint(shop);
    assert_eq!(joint["solved"], true, "{joint}");
    joint["threads"]["notes"]
        .as_array()
        .unwrap_or_else(|| panic!("no threads: {joint}"))
        .iter()
        .map(|note| note["note"].as_str().unwrap().to_owned())
        .collect()
}

fn row(shop: &mut Shop, part: &Value, config: &str) {
    run(
        &mut shop.doc,
        json!({"cmd": "update_library_parts", "changes": [
            {"component": part["component"], "config": config}]}),
    );
}

#[test]
fn the_shoulder_stands_the_gap_off_the_rim_of_a_plain_and_a_tapped_hole() {
    for thread in [None, Some("G 1")] {
        let mut s = shop();
        let block = s.block("Block", 50.0, 20.0, &[Hole(30.3, 0.0, 20.0, thread)]);
        let shown = s.preview("plug", "1", &block.picks[0], None);
        let plug = s.place("plug", "1", &block.picks[0], None).unwrap();
        // The rim is at the block's 20; the plug's gap is 2.
        assert!((height(&s, &plug, &block) - 22.0).abs() < EPS, "{plug}");
        assert_eq!(shown["threads"]["gap"], 2.0, "{shown}");
        assert_eq!(
            shown["placement"], plug["mount"]["placement"],
            "shown where it is placed"
        );
        assert!(notes(&s).is_empty(), "{:?}", notes(&s));
        assert_eq!(joint(&s)["b"]["frame_override"]["thread_end"], true);
        // The other size: its own gap, and that it does not fit.
        row(&mut s, &plug, "1 1/4");
        assert!((height(&s, &plug, &block) - 23.0).abs() < EPS);
        let note = if thread.is_some() { "size" } else { "diameter" };
        assert_eq!(notes(&s), [note]);
        // It is kept in the file.
        row(&mut s, &plug, "1");
        let kept: Value = serde_json::from_str(&s.doc.to_json()).unwrap();
        assert!(kept.to_string().contains("\"thread_end\":true"));
    }
}

#[test]
fn the_joint_has_its_own_gap_there_and_tells_a_hole_too_shallow() {
    let mut s = shop();
    let block = s.block("Block", 0.0, 20.0, &[Hole(30.3, 0.0, 5.0, None)]);
    s.doc.kernel().blind_hole_floor.set(Some([0.0, 0.0, 15.0]));
    let plug = s.place("plug", "1", &block.picks[0], None).unwrap();
    assert!((height(&s, &plug, &block) - 22.0).abs() < EPS);
    // 10 mm long less the gap of 2, in a hole of 5.
    assert_eq!(notes(&s), ["floor"]);
    let sides = joint(&s);
    let side = |key: &str| {
        let side = &sides[key];
        let mut origin = json!({"occurrence": side["occurrence"], "geometry": side["geometry"]});
        if side["frame_override"].is_object() {
            origin["frame_override"] = side["frame_override"].clone();
        }
        origin
    };
    let asked = query(
        &s.doc,
        json!({"query": "joint_gap", "a": side("a"), "b": side("b"), "flip": true, "gap": 6}),
    );
    assert_eq!(asked["threads"]["gap"], 6.0, "{asked}");
    assert_eq!(asked["threads"]["default_gap"], 2.0, "{asked}");
    assert_eq!(asked["threads"]["notes"], json!([]), "{asked}");
}

#[test]
fn an_inside_end_goes_onto_a_stub_by_the_shorter_of_the_two() {
    for (length, thread, onto) in [
        (25.0, Some("G 1"), 10.0),
        (25.0, None, 10.0),
        (7.0, Some("G 1"), 7.0),
    ] {
        let mut s = shop();
        let stub = s.stub(33.249, length, thread);
        let socket = s.place("socket", "1", &stub.picks[0], None).unwrap();
        // Its rim is that far down from the stub's end, less the gap of 2.
        let rim = length - (onto - 2.0);
        let at = height(&s, &socket, &stub);
        assert!((at - rim).abs() < EPS, "{length}: {at}, not {rim}");
        assert!(notes(&s).is_empty(), "{:?}", notes(&s));
        // The longer one by its own length and gap.
        row(&mut s, &socket, "1 1/4");
        let rim = length - (12.0f64.min(length) - 3.0);
        let at = height(&s, &socket, &stub);
        assert!((at - rim).abs() < EPS, "{length}: {at}, not {rim}");
    }
}

#[test]
fn a_frame_without_thread_data_and_a_hole_that_does_not_fit_are_as_before() {
    let mut s = shop();
    let block = s.block("Block", 0.0, 20.0, &[Hole(30.3, 0.0, 20.0, Some("G 1"))]);
    let nipple = s.place("nipple", "1", &block.picks[0], None).unwrap();
    // Its frame at the rim.
    assert!((height(&s, &nipple, &block) - 20.0).abs() < EPS);
    let made = joint(&s);
    assert_eq!(made["threads"], Value::Null, "{made}");
    assert_eq!(made["b"]["frame_override"]["thread_end"], Value::Null);
    // A plain hole the thread is not for: the end's frame at its rim, its
    // shoulder its length off.
    let mut s = shop();
    let block = s.block("Block", 0.0, 20.0, &[Hole(50.0, 0.0, 20.0, None)]);
    let plug = s.place("plug", "1", &block.picks[0], None).unwrap();
    assert!((height(&s, &plug, &block) - 30.0).abs() < EPS);
    assert_eq!(joint(&s)["threads"], Value::Null);
}
