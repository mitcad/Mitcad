// SPDX-License-Identifier: MIT
//! Offset's Maintain Source Construction Mode (mitcad#3835, GitHub
//! mitcad/Mitcad#1335), with the mock kernel: `sketch.offset` with
//! `keep_construction` makes construction copies of construction curves and
//! ordinary copies of ordinary ones; without it every copy is an ordinary
//! curve, as before.
//!
//! - The reported case: a construction circle and an ordinary line, each
//!   offset by 0.5, give a construction circle outside the profiles and an
//!   ordinary line; the same without the option gives ordinary curves.
//! - A mixed chain, a round corner (construction only when both curves it
//!   joins are), lines that run on along each other across a notch
//!   (`merged`: construction only when both are), derived offsets of a
//!   spline and an elliptical arc in One Side, Two Sides and Symmetric, and
//!   a derived chain's round join.
//! - Edit Offset's other side takes the option; a rebuild that removes and
//!   restores results keeps the flags of those that stay (also one set by
//!   hand), and those that come back take their sources' again; Undo, save
//!   and reopen keep the option and the flags. A source toggled later
//!   leaves its copy as it is.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), json, "saving again gives the same file");
    loaded.recompute();
    loaded
}

fn sketch_of(entities: Value) -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
               "entities": entities}}),
    );
    d
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn exists(s: &Value, id: &str) -> bool {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["id"] == id)
}

fn construction(s: &Value, id: &str) -> bool {
    entity(s, id)["construction"] == true
}

fn names(list: &Value) -> Vec<String> {
    list.as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn offsets(s: &Value) -> Vec<Value> {
    s["offsets"].as_array().cloned().unwrap_or_default()
}

/// The offset record `id`.
fn offset(s: &Value, id: &str) -> Value {
    offsets(s)
        .into_iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("no offset {id} in {s}"))
}

/// Each source curve that has a result, with its result (in chain order).
fn pairs(record: &Value) -> Vec<(String, String)> {
    let dropped = names(&record["dropped"]);
    names(&record["curves"])
        .into_iter()
        .filter(|c| !dropped.contains(c))
        .zip(names(&record["results"]))
        .collect()
}

/// The result of source `curve` in `record`.
fn result_of(record: &Value, curve: &str) -> String {
    pairs(record)
        .into_iter()
        .find(|(c, _)| c == curve)
        .map(|(_, r)| r)
        .unwrap_or_else(|| panic!("{curve} has no result: {record}"))
}

/// The corner arcs of `record`.
fn corner_arcs(record: &Value) -> Vec<String> {
    record["corners"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| c["arc"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn region_count(s: &Value) -> usize {
    s["regions"].as_array().map_or(0, Vec::len)
}

/// Every result of every offset has its source's flag, and every corner
/// arc is construction exactly when all sources are (one-curve sources
/// here, no `merged`).
fn results_follow_their_sources(s: &Value) {
    for record in offsets(s) {
        assert_eq!(record["keep_construction"], true, "{record}");
        for (source, result) in pairs(&record) {
            assert_eq!(
                construction(s, &result),
                construction(s, &source),
                "{result} of {source}: {s}"
            );
        }
        let all = names(&record["curves"]).iter().all(|c| construction(s, c));
        for arc in corner_arcs(&record) {
            assert_eq!(construction(s, &arc), all, "{arc}: {s}");
        }
    }
}

/// F1: a construction circle c2 of radius 2 about p1 (0, 0) and an
/// ordinary line c5 from p3 (5, -1) to p4 (15, -1), as reported.
fn reported() -> Document<MockKernel> {
    sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "c2", "type": "circle", "center": "p1", "radius": 2, "construction": true},
        {"id": "p3", "type": "point", "at": [5.0, -1.0]},
        {"id": "p4", "type": "point", "at": [15.0, -1.0]},
        {"id": "c5", "type": "line", "start": "p3", "end": "p4"}]))
}

fn offset_cmd(curves: &[&str], distance: Value, keep: Option<bool>) -> Value {
    let mut cmd = json!({"cmd": "sketch.offset", "sketch": "F1", "curves": curves,
                         "distance": distance});
    if let Some(keep) = keep {
        cmd["keep_construction"] = json!(keep);
    }
    cmd
}

#[test]
fn the_reported_circle_and_line_keep_their_construction_mode() {
    let mut d = reported();
    let circle = command(&mut d, offset_cmd(&["c2"], json!(0.5), Some(true)));
    let line = command(&mut d, offset_cmd(&["c5"], json!(0.5), Some(true)));
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let outer = names(&circle["made"])[0].clone();
    let copy = names(&line["made"])[0].clone();
    // A dashed construction circle outside the profiles, 2.5 in radius.
    assert_eq!(entity(&s, &outer)["type"], "circle", "{s}");
    assert!(
        (entity(&s, &outer)["geometry"]["radius"].as_f64().unwrap() - 2.5).abs() < 1e-9,
        "{s}"
    );
    assert!(construction(&s, &outer), "{s}");
    assert!(!construction(&s, &copy), "{s}");
    assert_eq!(region_count(&s), 0, "no profile: {s}");
    // The sources as they were; the exact offset's radial helper still a
    // construction line holding the distance.
    assert!(construction(&s, "c2") && !construction(&s, "c5"), "{s}");
    let record = offset(&s, names(&circle["constraints"])[0].as_str());
    for helper in names(&record["helpers"]) {
        assert!(construction(&s, &helper), "{s}");
    }
    assert_eq!(s["redundant"], json!([]), "{s}");

    // Without the option (left out or false), the same curves as before:
    // ordinary copies, the circle's ring and disc profiles.
    for keep in [None, Some(false)] {
        let mut d = reported();
        let circle = command(&mut d, offset_cmd(&["c2"], json!(0.5), keep));
        let line = command(&mut d, offset_cmd(&["c5"], json!(0.5), keep));
        let s = sketch(&d);
        assert!(!construction(&s, &names(&circle["made"])[0]), "{s}");
        assert!(!construction(&s, &names(&line["made"])[0]), "{s}");
        for record in offsets(&s) {
            assert!(record.get("keep_construction").is_none(), "{record}");
        }
        assert_eq!(region_count(&s), 1, "the offset circle's disc: {s}");
    }
}

#[test]
fn ordinary_closed_profiles_work_as_before_with_the_option() {
    let mut d = sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "c2", "type": "circle", "center": "p1", "radius": 2}]));
    let made = command(&mut d, offset_cmd(&["c2"], json!(0.5), Some(true)));
    let s = sketch(&d);
    assert!(!construction(&s, &names(&made["made"])[0]), "{s}");
    assert_eq!(region_count(&s), 2, "the disc and the ring: {s}");
}

/// F1: an open chain, c4 from p1 (0, 0) to p2 (40, 0), c5 on to p3 (40,
/// 30); `first` and `second` say which are construction.
fn corner(first: bool, second: bool) -> Document<MockKernel> {
    sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "p2", "type": "point", "at": [40.0, 0.0]},
        {"id": "p3", "type": "point", "at": [40.0, 30.0]},
        {"id": "c4", "type": "line", "start": "p1", "end": "p2", "construction": first},
        {"id": "c5", "type": "line", "start": "p2", "end": "p3", "construction": second}]))
}

#[test]
fn a_mixed_chain_and_its_round_corner_in_every_direction() {
    for direction in ["one_side", "two_sides", "symmetric"] {
        for (first, second) in [(true, false), (false, true), (true, true)] {
            let mut d = corner(first, second);
            let mut cmd = offset_cmd(&["c4", "c5"], json!(3), Some(true));
            cmd["corners"] = json!("round");
            cmd["direction"] = json!(direction);
            if direction == "two_sides" {
                cmd["distance2"] = json!(5);
            }
            command(&mut d, cmd);
            let s = sketch(&d);
            assert!(s["error"].is_null(), "{direction}: {s}");
            let records = offsets(&s);
            let sides = if direction == "one_side" { 1 } else { 2 };
            assert_eq!(records.len(), sides, "{direction}: {s}");
            // The outer corner (to the right of the chain) is rounded.
            assert!(
                records.iter().any(|r| !corner_arcs(r).is_empty()),
                "{direction}: {s}"
            );
            results_follow_their_sources(&s);

            // The same without the option: ordinary copies, as many
            // freedoms and no more constraints.
            let mut plain = corner(first, second);
            let mut cmd = offset_cmd(&["c4", "c5"], json!(3), None);
            cmd["corners"] = json!("round");
            cmd["direction"] = json!(direction);
            if direction == "two_sides" {
                cmd["distance2"] = json!(5);
            }
            command(&mut plain, cmd);
            let p = sketch(&plain);
            for record in offsets(&p) {
                for curve in names(&record["results"])
                    .into_iter()
                    .chain(corner_arcs(&record))
                {
                    assert!(!construction(&p, &curve), "{direction}: {p}");
                }
            }
            assert_eq!(s["dof"], p["dof"], "{direction}: {s}");
            assert_eq!(s["redundant"], p["redundant"], "{direction}: {s}");
            assert_eq!(
                s["dimensions"].as_array().map(Vec::len),
                p["dimensions"].as_array().map(Vec::len),
                "{direction}: {s}"
            );
        }
    }
}

/// F1: a 40 x 20 rectangle with a 4 mm wide, 5 mm deep notch up into its
/// bottom side, counter-clockwise, its points fixed: the bottom's left
/// piece c9, the notch's walls and bottom c10 to c12, the bottom's right
/// piece c13, then c14 to c16. Offset outward by 3 the notch closes and
/// c13's offset runs on along c9's (`merged`); by 1 it stays open.
fn notched(construction: &[&str]) -> Document<MockKernel> {
    let at = [
        [10.0, 10.0],
        [28.0, 10.0],
        [28.0, 15.0],
        [32.0, 15.0],
        [32.0, 10.0],
        [50.0, 10.0],
        [50.0, 30.0],
        [10.0, 30.0],
    ];
    let mut entities = Vec::new();
    for (k, p) in at.iter().enumerate() {
        entities.push(
            json!({"id": format!("p{}", k + 1), "type": "point", "at": p,
                             "fixed": true}),
        );
    }
    for k in 0..8 {
        let id = format!("c{}", k + 9);
        entities.push(
            json!({"id": id, "type": "line", "start": format!("p{}", k + 1),
                             "end": format!("p{}", (k + 1) % 8 + 1),
                             "construction": construction.contains(&id.as_str())}),
        );
    }
    sketch_of(Value::Array(entities))
}

const NOTCHED: [&str; 8] = ["c9", "c10", "c11", "c12", "c13", "c14", "c15", "c16"];

#[test]
fn lines_that_run_on_along_each_other_are_construction_only_when_both_are() {
    for (marked, merged_construction) in [(vec!["c13"], false), (vec!["c9", "c13"], true)] {
        let mut d = notched(&marked);
        let made = command(&mut d, offset_cmd(&NOTCHED, json!(3), Some(true)));
        let s = sketch(&d);
        let record = offset(&s, names(&made["constraints"])[0].as_str());
        assert_eq!(record["merged"][0]["into"], "c9", "{s}");
        assert_eq!(record["merged"][0]["curve"], "c13", "{s}");
        assert_eq!(
            construction(&s, &result_of(&record, "c9")),
            merged_construction,
            "{marked:?}: {s}"
        );
        for side in ["c14", "c15", "c16"] {
            assert!(!construction(&s, &result_of(&record, side)), "{s}");
        }
    }
}

#[test]
fn a_rebuild_keeps_the_flags_of_what_stays_and_restores_the_sources_flags() {
    // The notch's walls and bottom and the bottom's right piece are
    // construction lines.
    let mut d = notched(&["c10", "c11", "c12", "c13"]);
    let made = command(&mut d, offset_cmd(&NOTCHED, json!(1), Some(true)));
    let id = names(&made["constraints"])[0].clone();
    let s = sketch(&d);
    let record = offset(&s, &id);
    assert_eq!(pairs(&record).len(), 8, "the notch stays open: {s}");
    results_follow_their_sources(&s);
    // c14's result made a construction line by hand; c9 toggled later.
    let side = result_of(&record, "c14");
    let bottom = result_of(&record, "c9");
    command(
        &mut d,
        json!({"cmd": "sketch.set_construction", "sketch": "F1", "curves": [side]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.set_construction", "sketch": "F1", "curves": ["c9"]}),
    );
    let s = sketch(&d);
    assert!(construction(&s, &side), "{s}");
    assert!(!construction(&s, &bottom), "a source toggled later: {s}");

    // At 3 the notch closes: its results go, those that stay keep their
    // flags.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id, "distance": 3}),
    );
    let s = sketch(&d);
    let record = offset(&s, &id);
    assert_eq!(pairs(&record).len(), 4, "{s}");
    assert_eq!(result_of(&record, "c14"), side, "{s}");
    assert_eq!(result_of(&record, "c9"), bottom, "{s}");
    assert!(construction(&s, &side), "kept by hand: {s}");
    assert!(!construction(&s, &bottom), "kept as made: {s}");
    assert!(!construction(&s, &result_of(&record, "c15")), "{s}");
    assert_eq!(record["keep_construction"], true, "{s}");

    // Undo of the edit, then again; saved and opened again.
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(pairs(&offset(&s, &id)).len(), 8, "{s}");
    assert!(construction(&s, &side) && !construction(&s, &bottom), "{s}");
    command(&mut d, json!({"cmd": "redo"}));
    let mut d = reopened(&d);
    let s = sketch(&d);
    assert_eq!(offset(&s, &id)["keep_construction"], true, "{s}");
    assert!(construction(&s, &side) && !construction(&s, &bottom), "{s}");

    // Back at 1 the notch's results come back with their sources' flags.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id, "distance": 1}),
    );
    let s = sketch(&d);
    let record = offset(&s, &id);
    assert_eq!(pairs(&record).len(), 8, "{s}");
    for back in ["c10", "c11", "c12", "c13"] {
        assert!(construction(&s, &result_of(&record, back)), "{back}: {s}");
    }
    assert!(construction(&s, &side), "{s}");
    assert!(!construction(&s, &bottom), "{s}");
    assert!(!construction(&s, &result_of(&record, "c16")), "{s}");
}

#[test]
fn edit_offsets_other_side_takes_the_option() {
    let mut d = corner(true, false);
    let made = command(&mut d, offset_cmd(&["c4", "c5"], json!(3), Some(true)));
    let id = names(&made["constraints"])[0].clone();
    command(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id,
               "direction": "symmetric"}),
    );
    let s = sketch(&d);
    assert_eq!(offsets(&s).len(), 2, "{s}");
    results_follow_their_sources(&s);

    // An offset made without the option gets an ordinary other side.
    let mut d = corner(true, false);
    let made = command(&mut d, offset_cmd(&["c4", "c5"], json!(3), None));
    let id = names(&made["constraints"])[0].clone();
    command(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id,
               "direction": "two_sides", "distance2": 2}),
    );
    let s = sketch(&d);
    for record in offsets(&s) {
        assert!(record.get("keep_construction").is_none(), "{s}");
        for r in names(&record["results"]) {
            assert!(!construction(&s, &r), "{s}");
        }
    }
}

#[test]
fn derived_offsets_of_a_spline_and_an_elliptical_arc_in_every_direction() {
    for direction in ["one_side", "two_sides", "symmetric"] {
        // A construction fit point spline c5 through p1 to p4 and an
        // ordinary line c7 on from its end p4 to p6 (30, -10): a derived
        // chain with a round join on its outer side.
        let mut d = sketch_of(json!([
            {"id": "p1", "type": "point", "at": [0.0, 0.0]},
            {"id": "p2", "type": "point", "at": [10.0, 6.0]},
            {"id": "p3", "type": "point", "at": [20.0, 4.0]},
            {"id": "p4", "type": "point", "at": [30.0, 10.0]},
            {"id": "c5", "type": "fitted_spline", "points": ["p1", "p2", "p3", "p4"],
             "construction": true},
            {"id": "p6", "type": "point", "at": [30.0, -10.0]},
            {"id": "c7", "type": "line", "start": "p4", "end": "p6"}]));
        let mut cmd = offset_cmd(&["c5", "c7"], json!(2), Some(true));
        cmd["direction"] = json!(direction);
        if direction == "two_sides" {
            cmd["distance2"] = json!(1);
        }
        command(&mut d, cmd);
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{direction}: {s}");
        for record in offsets(&s) {
            assert_eq!(record["derived"], true, "{direction}: {s}");
            assert!(construction(&s, &result_of(&record, "c5")), "{s}");
            assert!(!construction(&s, &result_of(&record, "c7")), "{s}");
            for arc in corner_arcs(&record) {
                assert!(!construction(&s, &arc), "mixed join {arc}: {s}");
            }
        }
        if direction != "one_side" {
            assert!(
                offsets(&s).iter().any(|r| !corner_arcs(r).is_empty()),
                "a round join on one side: {s}"
            );
        }

        // The upper half of an ellipse made a construction curve.
        let mut d = sketch_of(json!([]));
        let arc = names(
            &command(
                &mut d,
                json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
                       "major": [10, 0], "minor_radius": 5, "start": [10, 0],
                       "end": [-10, 0]}),
            )["made"],
        )[0]
        .clone();
        command(
            &mut d,
            json!({"cmd": "sketch.set_construction", "sketch": "F1", "curves": [arc]}),
        );
        let mut cmd = offset_cmd(&[&arc], json!(2), Some(true));
        cmd["direction"] = json!(direction);
        if direction == "two_sides" {
            cmd["distance2"] = json!(1);
        }
        command(&mut d, cmd);
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{direction}: {s}");
        let sides = if direction == "one_side" { 1 } else { 2 };
        assert_eq!(offsets(&s).len(), sides, "{direction}: {s}");
        results_follow_their_sources(&s);
        for record in offsets(&s) {
            assert_eq!(record["derived"], true, "{direction}: {s}");
            assert!(construction(&s, &result_of(&record, &arc)), "{s}");
        }
        // Undo takes the offset (both sides) back.
        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        assert!(offsets(&s).is_empty(), "{direction}: {s}");
        assert!(exists(&s, &arc), "{s}");
    }
}
