// SPDX-License-Identifier: MIT
//! A frame along sketch lines whose section is a sketch's region keeps its
//! corners when that sketch changes (mitcad#6248, GitHub #1883) with the
//! mock kernel and no library: the reported 40 x 30 section on a 500 x 350
//! rectangle made 60 wide meets at every corner as a new frame of that
//! section does, in the sketch edit's one undo step, for Miter, Butt and
//! Square, a T and three ends at a point; turned, run the other way and
//! beside its line; a corner changed on its own; the sketch edited with the
//! timeline rolled back; a section too wide for a stem and back; the whole
//! frame given another section, or a library's component and back; and a
//! section drawn after the frame, its sketch moved to before it, or refused
//! when it needs what comes after, with Undo and Redo as before
//! (mitcad#6784).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{fails_and_leaves_redo, undo_a_step};
use mitcad_model::testing::MockKernel;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

fn sketch_def(points: &[[f64; 2]], lines: &[(usize, usize)]) -> Value {
    let mut entities = Vec::new();
    for (i, p) in points.iter().enumerate() {
        entities.push(json!({"id": format!("p{}", i + 1), "type": "point", "at": p}));
    }
    let first = points.len() + 1;
    for (k, (a, b)) in lines.iter().enumerate() {
        entities.push(json!({"id": format!("c{}", first + k), "type": "line",
                             "start": format!("p{a}"), "end": format!("p{b}")}));
    }
    json!({"type": "sketch", "plane": "xy", "entities": entities})
}

/// A sketch on XY with points `p<n>` and lines `c<n>` after them; its uid.
fn sketch(doc: &mut Document<MockKernel>, points: &[[f64; 2]], lines: &[(usize, usize)]) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": sketch_def(points, lines)}),
    )
    .unwrap_or_else(|e| panic!("sketch: {e}"));
    added["uid"]
        .as_str()
        .or_else(|| added["feature"].as_str())
        .unwrap_or_else(|| panic!("no feature in {added}"))
        .to_owned()
}

const SIDES: [(usize, usize); 4] = [(1, 2), (2, 3), (3, 4), (4, 1)];

/// The reported section, `width` x 30 mm.
fn rectangle(width: f64) -> [[f64; 2]; 4] {
    [[0.0, 0.0], [width, 0.0], [width, 30.0], [0.0, 30.0]]
}

/// The section's sketch edited to `width`.
fn widen(doc: &mut Document<MockKernel>, sketch: &str, width: f64) {
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": sketch, "def": sketch_def(&rectangle(width), &SIDES)}),
    )
    .unwrap_or_else(|e| panic!("width {width}: {e}"));
}

/// The one region of a section's sketch, as a part.
fn section(doc: &Document<MockKernel>, sketch: &str) -> Value {
    let uid: FeatureUid = sketch.parse().unwrap();
    let output = doc.sketch_output(uid).unwrap();
    let key = output.regions[0].key.to_string();
    json!({"section": {"sketch": sketch, "region": key}})
}

/// The reported frame's lines: 500 x 350 mm.
const FRAME: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [500.0, 350.0], [0.0, 350.0]];

/// A T: a line along X and a stem coming down to its middle.
const TEE: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [250.0, 300.0], [250.0, 0.0]];
const TEE_LINES: [(usize, usize); 2] = [(1, 2), (3, 4)];

/// Three lines from one point: along X, along Y and a diagonal between.
const THREE: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [0.0, 400.0], [300.0, 300.0]];
const THREE_LINES: [(usize, usize); 3] = [(1, 2), (1, 3), (1, 4)];

/// A frame of the `width` x 30 section: the section's sketch, the frame's
/// component and its members.
struct Frame {
    doc: Document<MockKernel>,
    section: String,
    own: ComponentUid,
    members: Vec<ComponentUid>,
}

fn uid(value: &Value) -> ComponentUid {
    value
        .as_str()
        .unwrap_or_else(|| panic!("no uid: {value}"))
        .parse()
        .unwrap()
}

/// Places a frame on every line of a new sketch in `doc`; `with`: further
/// fields of `build_place`.
fn frame_in(
    mut doc: Document<MockKernel>,
    width: f64,
    points: &[[f64; 2]],
    lines: &[(usize, usize)],
    corners: &str,
    with: &Value,
) -> Frame {
    let section_sketch = sketch(&mut doc, &rectangle(width), &SIDES);
    let along = sketch(&mut doc, points, lines);
    let mut fields = with.clone();
    fields["part"] = section(&doc, &section_sketch);
    fields["lines"]["curves"] = json!([{"sketch": along}]);
    fields["lines"]["corners"] = json!(corners);
    let answer = place(&mut doc, fields);
    all_ok(&doc);
    Frame {
        own: uid(&answer["frame"]["component"]),
        members: answer["members"]
            .as_array()
            .unwrap_or_else(|| panic!("no members: {answer}"))
            .iter()
            .map(uid)
            .collect(),
        section: section_sketch,
        doc,
    }
}

fn frame(width: f64, points: &[[f64; 2]], lines: &[(usize, usize)], corners: &str) -> Frame {
    let doc = Document::new(MockKernel::default());
    frame_in(doc, width, points, lines, corners, &json!({"lines": {}}))
}

/// How a member is: its length, its end A in the host and its end cuts'
/// angles (None: square).
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    length: f64,
    end_a: [f64; 3],
    cuts: [Option<f64>; 2],
}

fn parts(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "build_parts"}))["parts"].clone()
}

fn row(doc: &Document<MockKernel>, member: ComponentUid) -> Value {
    parts(doc)
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == json!(member))
        .cloned()
        .unwrap_or_else(|| panic!("no row of {member}"))
}

fn shown(f: &Frame) -> Vec<Shown> {
    f.members
        .iter()
        .map(|member| {
            let r = row(&f.doc, *member);
            Shown {
                length: f.doc.part_info(*member).unwrap().length.unwrap().1,
                end_a: f
                    .doc
                    .path_transform(&f.doc.placed_in_host(*member).unwrap())
                    .translation,
                cuts: ["a", "b"].map(|end| r["ends"][end]["angle"].as_f64()),
            }
        })
        .collect()
}

fn assert_same(what: &str, a: &[Shown], b: &[Shown]) {
    assert_eq!(a.len(), b.len(), "{what}: {a:?} {b:?}");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        let cuts = x.cuts.iter().zip(&y.cuts).all(|(p, q)| match (p, q) {
            (Some(p), Some(q)) => (p - q).abs() < 1e-9,
            (None, None) => true,
            _ => false,
        });
        assert!(
            (x.length - y.length).abs() < 1e-6 && close(x.end_a, y.end_a) && cuts,
            "{what}, member {}: {x:?} and {y:?}",
            i + 1
        );
    }
}

/// Every joint of the design keeps the sections its members have where they
/// are placed: `build_end_meets` finds none out of date. Returns how many
/// ends are mitered.
fn joints_up_to_date(what: &str, doc: &Document<MockKernel>) -> usize {
    let ends = query(doc, json!({"query": "build_end_meets"}))["ends"].clone();
    let joints: Vec<Value> = ends
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["joint"].clone())
        .filter(|j| !j.is_null())
        .collect();
    for joint in &joints {
        assert_eq!(joint["warning"], Value::Null, "{what}: {joint}");
    }
    joints.iter().filter(|j| j["condition"] == "mitre").count()
}

#[test]
fn the_reported_frame_made_60_wide_meets_at_every_corner() {
    let mut f = frame(40.0, &FRAME, &SIDES, "mitre");
    let narrow = shown(&f);
    // To the outer corners of the 40 mm section.
    for (s, length) in narrow.iter().zip([540.0, 390.0, 540.0, 390.0]) {
        assert!((s.length - length).abs() < 1e-6, "{narrow:?}");
    }
    let depth = f.doc.undo_depth();
    widen(&mut f.doc, &f.section, 60.0);
    all_ok(&f.doc);
    assert_eq!(f.doc.undo_depth(), depth + 1, "one undo step");
    let wide = shown(&f);
    // To the outer corners of the 60 mm section, cut at 45 degrees: the
    // miters meet.
    for (s, length) in wide.iter().zip([560.0, 410.0, 560.0, 410.0]) {
        assert!((s.length - length).abs() < 1e-6, "{wide:?}");
        for cut in s.cuts {
            assert!(
                cut.is_some_and(|a| (a - std::f64::consts::FRAC_PI_4).abs() < 1e-9),
                "{wide:?}"
            );
        }
    }
    assert!(close(wide[0].end_a, [-30.0, 0.0, 0.0]), "{wide:?}");
    assert_eq!(joints_up_to_date("60 wide", &f.doc), 8);
    // Recompute All changes nothing further.
    command(&mut f.doc, json!({"cmd": "recompute", "all": true}))
        .unwrap_or_else(|e| panic!("recompute: {e}"));
    all_ok(&f.doc);
    assert_same("recomputed", &shown(&f), &wide);
    // One undo brings the 40 mm frame back with its corners, one redo the
    // 60 mm one.
    assert!(f.doc.undo().is_some());
    all_ok(&f.doc);
    assert_same("undone", &shown(&f), &narrow);
    assert_eq!(joints_up_to_date("undone", &f.doc), 8);
    assert!(f.doc.redo().is_some());
    all_ok(&f.doc);
    assert_same("redone", &shown(&f), &wide);
}

#[test]
fn every_treatment_follows_the_section_as_a_new_frame_of_it() {
    for (what, points, lines) in [
        ("rectangle", FRAME.as_slice(), SIDES.as_slice()),
        ("T", TEE.as_slice(), TEE_LINES.as_slice()),
        ("three ends", THREE.as_slice(), THREE_LINES.as_slice()),
    ] {
        for corners in ["mitre", "butt", "none"] {
            let what = format!("{what}, {corners}");
            let mut f = frame(40.0, points, lines, corners);
            let narrow = shown(&f);
            widen(&mut f.doc, &f.section, 60.0);
            all_ok(&f.doc);
            let fresh = frame(60.0, points, lines, corners);
            assert_same(&what, &shown(&f), &shown(&fresh));
            joints_up_to_date(&what, &f.doc);
            assert_eq!(
                row(&f.doc, f.members[0])["framing"]["corners"],
                row(&fresh.doc, fresh.members[0])["framing"]["corners"],
                "{what}: its treatment"
            );
            // Square ends stay at their lines' ends, as before.
            if corners == "none" {
                assert_same(&what, &shown(&f), &narrow);
            }
        }
    }
    // The T's stem stops at the new near side.
    let mut f = frame(40.0, &TEE, &TEE_LINES, "mitre");
    assert!((shown(&f)[1].length - 280.0).abs() < 1e-6);
    widen(&mut f.doc, &f.section, 60.0);
    assert!((shown(&f)[1].length - 270.0).abs() < 1e-6);
}

#[test]
fn a_frame_turned_reversed_and_beside_its_lines_keeps_its_corners() {
    for with in [
        json!({"lines": {}, "rotate": "90 deg"}),
        json!({"lines": {}, "flip": true}),
        json!({"lines": {"align": "left_above"}}),
        json!({"lines": {"align": "right_below"}, "rotate": "270 deg", "flip": true}),
    ] {
        let doc = Document::new(MockKernel::default());
        let mut f = frame_in(doc, 40.0, &FRAME, &SIDES, "mitre", &with);
        assert_eq!(joints_up_to_date(&format!("{with}, placed"), &f.doc), 8);
        widen(&mut f.doc, &f.section, 60.0);
        all_ok(&f.doc);
        assert_eq!(joints_up_to_date(&format!("{with}, 60 wide"), &f.doc), 8);
    }
    // Turned a quarter, the 30 mm side is across the line: the width
    // reaches out of the plane and the corners stay.
    let turned = json!({"lines": {}, "rotate": "90 deg"});
    let doc = Document::new(MockKernel::default());
    let mut f = frame_in(doc, 40.0, &FRAME, &SIDES, "mitre", &turned);
    let before = shown(&f);
    widen(&mut f.doc, &f.section, 60.0);
    assert_same("turned", &shown(&f), &before);
}

#[test]
fn a_corner_changed_on_its_own_stays_its_kind() {
    let butt = |f: &mut Frame| {
        let edit = json!({"cmd": "build_edit", "component": f.members[0],
                          "joint": {"end": "a", "condition": "butt"}});
        command(&mut f.doc, edit).unwrap_or_else(|e| panic!("joint: {e}"));
        all_ok(&f.doc);
    };
    let mut f = frame(40.0, &FRAME, &SIDES, "mitre");
    butt(&mut f);
    widen(&mut f.doc, &f.section, 60.0);
    all_ok(&f.doc);
    assert_eq!(row(&f.doc, f.members[0])["framing"]["corners"], "custom");
    let mut fresh = frame(60.0, &FRAME, &SIDES, "mitre");
    butt(&mut fresh);
    assert_same("one butt", &shown(&f), &shown(&fresh));
    joints_up_to_date("one butt", &f.doc);
}

#[test]
fn a_sketch_edited_with_the_timeline_rolled_back_takes_the_corners_along() {
    let mut f = frame(40.0, &FRAME, &SIDES, "mitre");
    let end = f.doc.features().count();
    // Back to the section's sketch, before every member.
    command(&mut f.doc, json!({"cmd": "set_marker", "position": 1})).unwrap();
    widen(&mut f.doc, &f.section, 60.0);
    command(&mut f.doc, json!({"cmd": "set_marker", "position": end})).unwrap();
    all_ok(&f.doc);
    let fresh = frame(60.0, &FRAME, &SIDES, "mitre");
    assert_same("rolled back", &shown(&f), &shown(&fresh));
    joints_up_to_date("rolled back", &f.doc);
}

#[test]
fn a_section_too_wide_for_a_stem_fails_it_until_it_fits_again() {
    let mut f = frame(40.0, &TEE, &TEE_LINES, "mitre");
    let before = shown(&f);
    // 700 wide, the bar's near side is past the 300 mm stem's far end.
    widen(&mut f.doc, &f.section, 700.0);
    let failed = f
        .doc
        .timeline()
        .into_iter()
        .filter(|item| item.status_text() == "error")
        .count();
    assert!(failed > 0, "a stem of no length");
    // Narrow again by another edit, not by undo.
    widen(&mut f.doc, &f.section, 40.0);
    all_ok(&f.doc);
    assert_same("fits again", &shown(&f), &before);
    joints_up_to_date("fits again", &f.doc);
}

#[test]
fn a_frame_takes_another_section_or_a_library_component_and_back() {
    let mut f = frame_in(
        design(),
        40.0,
        &FRAME,
        &SIDES,
        "mitre",
        &json!({"lines": {}}),
    );
    let wide = sketch(&mut f.doc, &rectangle(60.0), &SIDES);
    let (narrow_part, wide_part) = (section(&f.doc, &f.section), section(&f.doc, &wide));
    let narrow = shown(&f);
    // Profile Frame's edits: another sketch's region, a library's
    // component, the first region again; each one undo step.
    for (what, part, width) in [
        ("another section", wide_part, 60.0),
        ("a library's component", part("p20-rows"), 20.0),
        ("the first section", narrow_part, 40.0),
    ] {
        let depth = f.doc.undo_depth();
        command(
            &mut f.doc,
            json!({"cmd": "build_edit", "component": f.own, "set": true, "part": part}),
        )
        .unwrap_or_else(|e| panic!("{what}: {e}"));
        all_ok(&f.doc);
        assert_eq!(f.doc.undo_depth(), depth + 1, "{what}: one undo step");
        let now = shown(&f);
        assert!(
            (now[0].length - 500.0 - width).abs() < 1e-6,
            "{what}: {now:?}"
        );
        for member in &f.members {
            assert_eq!(
                row(&f.doc, *member)["section"],
                part.get("section").cloned().unwrap_or(Value::Null),
                "{what}"
            );
        }
        joints_up_to_date(what, &f.doc);
    }
    assert_same("back", &shown(&f), &narrow);
}

/// Adds a feature; its uid.
fn feature(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}))
        .unwrap_or_else(|e| panic!("feature: {e}"));
    added["uid"]
        .as_str()
        .or_else(|| added["feature"].as_str())
        .unwrap_or_else(|| panic!("no feature in {added}"))
        .to_owned()
}

/// A construction plane `distance` over `plane` and the `width` x 30
/// section drawn on it; their uids.
fn section_over(
    doc: &mut Document<MockKernel>,
    plane: &Value,
    distance: f64,
    width: f64,
) -> [String; 2] {
    let over = feature(
        doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": plane, "distance": distance}}),
    );
    let mut def = sketch_def(&rectangle(width), &SIDES);
    def["plane"] = json!(over);
    let drawn = feature(doc, def);
    [over, drawn]
}

/// A box 100 mm high beside the frame, its faces planes on its bounds; its
/// uid.
fn block(doc: &mut Document<MockKernel>) -> String {
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    feature(
        doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [2000, 0],
               "length": 300, "width": 300, "height": 100, "operation": "new_body"}),
    )
}

/// The timeline's order.
fn order(doc: &Document<MockKernel>) -> Vec<String> {
    doc.features().map(|e| e.uid.to_string()).collect()
}

/// The section given to one member, or to the whole frame.
fn give(f: &mut Frame, component: ComponentUid, sketch: &str, set: bool) -> Result<Value, String> {
    let part = section(&f.doc, sketch);
    command(
        &mut f.doc,
        json!({"cmd": "build_edit", "component": component, "set": set, "part": part}),
    )
}

#[test]
fn a_section_drawn_after_the_frame_moves_to_before_it() {
    for set in [true, false] {
        let mut f = frame(40.0, &FRAME, &SIDES, "mitre");
        let [plane, late] = section_over(&mut f.doc, &json!("xy"), 200.0, 60.0);
        all_ok(&f.doc);
        let group = f.doc.timeline_groups()[0].features.clone();
        let (before, narrow, depth) = (order(&f.doc), shown(&f), f.doc.undo_depth());
        let component = if set { f.own } else { f.members[1] };
        give(&mut f, component, &late, set).unwrap_or_else(|e| panic!("set {set}: {e}"));
        all_ok(&f.doc);
        assert_eq!(f.doc.undo_depth(), depth + 1, "one undo step");
        // The sketch and the plane it lies on just before the frame, in
        // their order; the frame's timeline group its own as before.
        let now = order(&f.doc);
        let mut expected: Vec<String> = before[..2].to_vec();
        expected.extend([plane, late.clone()]);
        expected.extend_from_slice(&before[2..before.len() - 2]);
        assert_eq!(now, expected, "set {set}");
        assert_eq!(f.doc.timeline_groups()[0].features, group, "set {set}");
        for (i, member) in f.members.iter().enumerate() {
            let its = if set || i == 1 { &late } else { &f.section };
            assert_eq!(
                row(&f.doc, *member)["section"]["sketch"],
                json!(its),
                "set {set}, member {}",
                i + 1
            );
        }
        if set {
            assert!((shown(&f)[0].length - 560.0).abs() < 1e-6);
            // It follows its sketch from there.
            widen(&mut f.doc, &f.section, 50.0);
            all_ok(&f.doc);
            assert!((shown(&f)[0].length - 560.0).abs() < 1e-6);
            assert!(f.doc.undo().is_some());
        }
        // One undo brings the order and the frame back.
        assert!(f.doc.undo().is_some());
        all_ok(&f.doc);
        assert_eq!(order(&f.doc), before, "set {set}");
        assert_same("undone", &shown(&f), &narrow);
    }
}

/// A frame and a body made before it and moved after it: before the frame,
/// a sketch on that body would lie 10 mm lower.
fn frame_before_a_move() -> (Frame, String) {
    let mut doc = Document::new(MockKernel::default());
    let moved = block(&mut doc);
    let mut later_move = frame_in(doc, 40.0, &FRAME, &SIDES, "mitre", &json!({"lines": {}}));
    feature(
        &mut later_move.doc,
        json!({"type": "move", "bodies": [format!("{moved}.b0")],
               "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 10}}),
    );
    (later_move, moved)
}

#[test]
fn a_section_that_needs_what_comes_after_the_frame_is_refused_in_words() {
    // On a plane over a body made after the frame.
    let mut later_body = frame(40.0, &FRAME, &SIDES, "mitre");
    let body = block(&mut later_body.doc);
    // On one over a body moved after it.
    let (later_move, moved) = frame_before_a_move();
    for (mut f, body, words) in [
        (
            later_body,
            body,
            "which comes after the profiles in the timeline",
        ),
        (
            later_move,
            moved,
            "follows a change that comes after the profiles in the timeline",
        ),
    ] {
        let top = json!({"body": format!("{body}.b0"), "face": format!("{body}:top")});
        let [_, late] = section_over(&mut f.doc, &top, 5.0, 60.0);
        all_ok(&f.doc);
        let (before, narrow, depth) = (order(&f.doc), shown(&f), f.doc.undo_depth());
        for (component, set) in [(f.own, true), (f.members[1], false)] {
            let refused = give(&mut f, component, &late, set).expect_err(words);
            assert!(refused.contains(words), "{refused}");
            // Nothing changed, and nothing to redo.
            all_ok(&f.doc);
            assert_eq!(f.doc.undo_depth(), depth, "{words}");
            assert_eq!(f.doc.redo_label(), None, "{words}");
            assert_eq!(order(&f.doc), before, "{words}");
            assert_same(words, &shown(&f), &narrow);
        }
    }
}

/// One member's edit makes its step, finds the section's sketch elsewhere
/// and is refused (mitcad#6784).
#[test]
fn a_section_that_changes_when_it_is_moved_leaves_redo() {
    let (mut f, body) = frame_before_a_move();
    let top = json!({"body": format!("{body}.b0"), "face": format!("{body}:top")});
    let [_, late] = section_over(&mut f.doc, &top, 5.0, 60.0);
    let edit = json!({"cmd": "build_edit", "component": f.members[1], "set": false,
                      "part": section(&f.doc, &late)});
    undo_a_step(&mut f.doc);
    let refused = fails_and_leaves_redo(&mut f.doc, |doc| command(doc, edit));
    assert!(
        refused.contains("follows a change that comes after the profiles in the timeline"),
        "{refused}"
    );
}
