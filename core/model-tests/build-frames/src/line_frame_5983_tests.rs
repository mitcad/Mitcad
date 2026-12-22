// SPDX-License-Identifier: MIT
//! A frame along sketch lines saved and opened again after Delete Frame and
//! after a Corners edit, and the warnings of the joints a Corners edit
//! cannot make (mitcad#5983, follow-up of mitcad#5893, GitHub #1841), with
//! the mock kernel: a deleted frame leaves no member, joint, timeline group
//! or component in the reopened design, the sketch kept; a frame whose
//! corners went from Miter to Butt, and one with a joint changed on its own
//! that then took corners alone, keep their ends and cut lengths when
//! opened again, and Profile's preview of those lines in the reopened
//! design shows the ends the frame has; a `build_edit` with `corners` says
//! the joints it cannot make in `warnings`, in the placing's words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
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

/// The report's frame: a closed square of four lines, 500 mm a side.
const SQUARE: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [500.0, 500.0], [0.0, 500.0]];
const SIDES: [(usize, usize); 4] = [(1, 2), (2, 3), (3, 4), (4, 1)];

/// Three lines from one point: along X (picked first, it runs through),
/// along Y and one only a few degrees from it. The two that stop at the
/// first one's side would still overlap there.
const FAN: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [0.0, 400.0], [40.0, 400.0]];
const FAN_LINES: [(usize, usize); 3] = [(1, 2), (1, 3), (1, 4)];

fn uid(value: &Value) -> ComponentUid {
    value
        .as_str()
        .unwrap_or_else(|| panic!("no uid: {value}"))
        .parse()
        .unwrap()
}

fn members(answer: &Value) -> Vec<ComponentUid> {
    answer["members"]
        .as_array()
        .unwrap_or_else(|| panic!("no members: {answer}"))
        .iter()
        .map(uid)
        .collect()
}

/// The fields of Profile's Along sketch lines on every line of a sketch.
fn fields(s: &str, corners: &str) -> Value {
    json!({"part": part("p20-rows"), "lines": {"curves": [{"sketch": s}], "corners": corners}})
}

/// A member's row of `build_parts`.
fn row(doc: &Document<MockKernel>, member: ComponentUid) -> Value {
    query(doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == json!(member))
        .cloned()
        .unwrap_or_else(|| panic!("no row of {member}"))
}

/// How a placed member is: its length, its end A in the host and its end
/// cuts' angles (None: square).
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    length: f64,
    end_a: [f64; 3],
    cuts: [Option<f64>; 2],
}

fn near(a: &Shown, b: &Shown) -> bool {
    (a.length - b.length).abs() < 1e-6
        && close(a.end_a, b.end_a)
        && a.cuts.iter().zip(&b.cuts).all(|(x, y)| match (x, y) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-9,
            (None, None) => true,
            _ => false,
        })
}

fn angle(cut: &Value) -> Option<f64> {
    cut["angle"].as_f64()
}

/// The members as placed.
fn placed(doc: &Document<MockKernel>, m: &[ComponentUid]) -> Vec<Shown> {
    m.iter()
        .map(|member| {
            let r = row(doc, *member);
            Shown {
                length: doc.part_info(*member).unwrap().length.unwrap().1,
                end_a: doc
                    .path_transform(&doc.placed_in_host(*member).unwrap())
                    .translation,
                cuts: [angle(&r["ends"]["a"]), angle(&r["ends"]["b"])],
            }
        })
        .collect()
}

/// The members as Profile's preview of these fields shows them.
fn previewed(doc: &Document<MockKernel>, fields: &Value) -> Vec<Shown> {
    let mut q = fields.clone();
    q["query"] = json!("build_preview");
    let shown = query(doc, q);
    let lines = &shown["lines"];
    let lengths = lines["lengths"]
        .as_array()
        .unwrap_or_else(|| panic!("no lengths: {shown}"));
    (0..lengths.len())
        .map(|i| {
            let origin = &lines["frames"][i]["origin"];
            Shown {
                length: lengths[i].as_f64().unwrap(),
                end_a: [0, 1, 2].map(|k| origin[k].as_f64().unwrap()),
                cuts: [angle(&lines["ends"][i]["a"]), angle(&lines["ends"][i]["b"])],
            }
        })
        .collect()
}

fn assert_same(what: &str, a: &[Shown], b: &[Shown]) {
    assert_eq!(a.len(), b.len(), "{what}: {a:?} {b:?}");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(near(x, y), "{what}, member {}: {x:?} and {y:?}", i + 1);
    }
}

/// A frame placed along every line of a new sketch with `corners`: the
/// design, the sketch, the members and the frame's own component, and the
/// placing's answer.
struct Framed {
    doc: Document<MockKernel>,
    sketch: String,
    members: Vec<ComponentUid>,
    own: ComponentUid,
    answer: Value,
}

fn framed(points: &[[f64; 2]], lines: &[(usize, usize)], corners: &str) -> Framed {
    let mut doc = design();
    let s = sketch(&mut doc, points, lines);
    let answer = place(&mut doc, fields(&s, corners));
    all_ok(&doc);
    Framed {
        members: members(&answer),
        own: uid(&answer["frame"]["component"]),
        doc,
        sketch: s,
        answer,
    }
}

/// The members a new placing with `corners` makes, as placed.
fn fresh(points: &[[f64; 2]], lines: &[(usize, usize)], corners: &str) -> Vec<Shown> {
    let f = framed(points, lines, corners);
    placed(&f.doc, &f.members)
}

fn edit(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut c = fields;
    c["cmd"] = json!("build_edit");
    command(doc, c).unwrap_or_else(|e| panic!("build_edit: {e}"))
}

/// The design saved and opened again, its library at hand, computed.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(TestLibrary::new()));
    opened.recompute();
    all_ok(&opened);
    opened
}

/// How the frame reports its joints treated (the lead's `framing`).
fn corners_now(doc: &Document<MockKernel>, lead: ComponentUid) -> Value {
    row(doc, lead)["framing"]["corners"].clone()
}

/// The condition of the joint an end of a member is in.
fn condition(doc: &Document<MockKernel>, member: ComponentUid, end: &str) -> Value {
    query(
        doc,
        json!({"query": "build_end_meets", "component": member}),
    )["ends"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["component"] == json!(member) && e["end"] == end)
        .map(|e| e["joint"]["condition"].clone())
        .unwrap_or_else(|| panic!("no end {end} of {member}"))
}

/// The design's assembly joints.
fn joints(doc: &Document<MockKernel>) -> usize {
    query(doc, json!({"query": "joints"}))["joints"]
        .as_array()
        .map_or(0, Vec::len)
}

/// The design's library sources, by component name.
fn sources(doc: &Document<MockKernel>) -> Vec<String> {
    doc.state()
        .library_sources
        .0
        .iter()
        .map(|s| s.library.component.clone())
        .collect()
}

/// The warnings of an answer about joints, in their order.
fn joint_warnings(answer: &Value) -> Vec<String> {
    answer["warnings"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .filter(|w| w.contains("at their joint") || w.contains("in a corner"))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_deleted_frame_stays_gone_when_the_design_is_opened_again() {
    // Delete Frame sends `build_remove` with `set` on the lead; Delete on
    // the frame's component the same on its own component.
    // The assembly joints of the design with the sketch alone.
    let bare = {
        let mut doc = design();
        sketch(&mut doc, &SQUARE, &SIDES);
        joints(&doc)
    };
    for from_own in [false, true] {
        let mut f = framed(&SQUARE, &SIDES, "mitre");
        let on = if from_own { f.own } else { f.members[0] };
        command(
            &mut f.doc,
            json!({"cmd": "build_remove", "component": on, "set": true}),
        )
        .unwrap_or_else(|e| panic!("Delete Frame: {e}"));
        all_ok(&f.doc);
        let opened = reopened(&f.doc);
        let what = if from_own {
            "its component"
        } else {
            "a member"
        };
        // No member, no row, no occurrence or body of one.
        assert!(opened.build_parts_info().is_empty(), "{what}");
        assert_eq!(
            query(&opened, json!({"query": "build_parts"}))["parts"],
            json!([]),
            "{what}"
        );
        assert!(
            f.members
                .iter()
                .all(|c| opened.assembly().component(*c).is_none()),
            "{what}"
        );
        assert!(opened.assembly().occurrences.is_empty(), "{what}");
        assert!(opened.bodies().is_empty(), "{what}");
        // No frame component, group, joint or source.
        assert!(opened.assembly().component(f.own).is_none(), "{what}");
        assert!(opened.timeline_groups().is_empty(), "{what}");
        assert_eq!(joints(&opened), bare, "{what}");
        assert!(sources(&opened).is_empty(), "{what}");
        // The sketch stays, alone on the timeline.
        assert_eq!(opened.features().count(), 1, "{what}");
        let sketch = query(&opened, json!({"query": "feature", "uid": f.sketch}));
        assert_eq!(sketch["def"]["type"], "sketch", "{what}: {sketch}");
        // Opened once more: still gone.
        let again = reopened(&opened);
        assert!(again.build_parts_info().is_empty(), "{what}");
        assert!(again.timeline_groups().is_empty(), "{what}");
        assert_eq!(again.features().count(), 1, "{what}");
    }
}

#[test]
fn a_frame_butted_from_miters_keeps_its_ends_when_opened_again() {
    let mut f = framed(&SQUARE, &SIDES, "mitre");
    let mitred = placed(&f.doc, &f.members);
    let edited = edit(&mut f.doc, json!({"component": f.own, "corners": "butt"}));
    all_ok(&f.doc);
    assert_eq!(edited["changed"], json!(["frame", "corners"]), "{edited}");
    let butted = placed(&f.doc, &f.members);
    assert_same("butted", &butted, &fresh(&SQUARE, &SIDES, "butt"));
    let mut opened = reopened(&f.doc);
    // The same ends and cut lengths, the treatment recorded.
    assert_same(
        "butted, opened again",
        &placed(&opened, &f.members),
        &butted,
    );
    assert_eq!(corners_now(&opened, f.members[0]), "butt");
    assert_eq!(
        row(&opened, f.members[0])["framing"]["lines"]["corners"],
        "butt"
    );
    // Profile's preview of those lines with Butt shows the ends the frame
    // has.
    assert_same(
        "preview after opening",
        &previewed(&opened, &fields(&f.sketch, "butt")),
        &butted,
    );
    // Profile Frame's preview of Miter (its edit applied and taken back):
    // the miters a placing makes, then the butts as they were.
    let depth = opened.undo_depth();
    edit(&mut opened, json!({"component": f.own, "corners": "mitre"}));
    all_ok(&opened);
    assert_eq!(opened.undo_depth(), depth + 1, "one undo step");
    assert_same("Miter after opening", &placed(&opened, &f.members), &mitred);
    assert!(opened.undo().is_some());
    all_ok(&opened);
    assert_same(
        "taken back after opening",
        &placed(&opened, &f.members),
        &butted,
    );
    assert_eq!(corners_now(&opened, f.members[0]), "butt");
}

#[test]
fn corners_alone_on_a_frame_with_a_joint_changed_on_its_own_keep_their_ends_when_opened_again() {
    let mut f = framed(&SQUARE, &SIDES, "mitre");
    let m = f.members.clone();
    // One corner butted on its own: the frame's corners are mixed, and
    // stay so in the design opened again.
    command(
        &mut f.doc,
        json!({"cmd": "build_edit", "component": m[0], "joint": {"end": "a", "condition": "butt"}}),
    )
    .unwrap_or_else(|e| panic!("joint: {e}"));
    all_ok(&f.doc);
    let custom = placed(&f.doc, &m);
    let mut opened = reopened(&f.doc);
    assert_same("mixed, opened again", &placed(&opened, &m), &custom);
    assert_eq!(corners_now(&opened, m[0]), "custom");
    assert_eq!(condition(&opened, m[0], "a"), "butt");
    // Corners alone (Square) in the design opened, then saved and opened
    // once more: every end as a new placing with those corners makes it.
    let square = fresh(&SQUARE, &SIDES, "none");
    let edited = edit(&mut opened, json!({"component": f.own, "corners": "none"}));
    all_ok(&opened);
    assert_eq!(edited["changed"], json!(["frame", "corners"]), "{edited}");
    assert_same("square", &placed(&opened, &m), &square);
    let again = reopened(&opened);
    assert_same("square, opened again", &placed(&again, &m), &square);
    assert_eq!(corners_now(&again, m[0]), "none");
    assert_same(
        "preview of square after opening",
        &previewed(&again, &fields(&f.sketch, "none")),
        &square,
    );
    // The same on the frame first saved with its mixed joints: corners
    // alone (Miter) there, saved and opened again.
    let mitred = fresh(&SQUARE, &SIDES, "mitre");
    edit(&mut f.doc, json!({"component": f.own, "corners": "mitre"}));
    all_ok(&f.doc);
    let opened = reopened(&f.doc);
    assert_same("mitred, opened again", &placed(&opened, &m), &mitred);
    assert_eq!(corners_now(&opened, m[0]), "mitre");
    assert_eq!(condition(&opened, m[0], "a"), "mitre");
    assert_same(
        "preview of miters after opening",
        &previewed(&opened, &fields(&f.sketch, "mitre")),
        &mitred,
    );
}

#[test]
fn a_joint_the_corners_cannot_make_is_said_as_the_placing_says_it() {
    // A placing with Butt: the two profiles that stop at the first one's
    // side would still overlap, so their ends are left square and said.
    let placing = framed(&FAN, &FAN_LINES, "butt");
    let said = joint_warnings(&placing.answer);
    assert!(!said.is_empty(), "{}", placing.answer);
    assert!(
        said.iter().all(|w| w.contains("would still overlap")),
        "{said:?}"
    );
    // Placed square (no joint, nothing said), then Butt chosen for the
    // whole frame: the same warnings in the edit's answer, the same ends.
    let mut f = framed(&FAN, &FAN_LINES, "none");
    assert!(joint_warnings(&f.answer).is_empty(), "{}", f.answer);
    let depth = f.doc.undo_depth();
    let edited = edit(&mut f.doc, json!({"component": f.own, "corners": "butt"}));
    all_ok(&f.doc);
    assert_eq!(f.doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(edited["changed"], json!(["frame", "corners"]), "{edited}");
    assert_eq!(joint_warnings(&edited), said, "{edited}");
    assert_same(
        "butt",
        &placed(&f.doc, &f.members),
        &placed(&placing.doc, &placing.members),
    );
    // Miter treats three ends at a point the same way: said again.
    let edited = edit(&mut f.doc, json!({"component": f.own, "corners": "mitre"}));
    all_ok(&f.doc);
    assert_eq!(joint_warnings(&edited), said, "{edited}");
    // Square makes no joint: nothing said, no list.
    let edited = edit(&mut f.doc, json!({"component": f.own, "corners": "none"}));
    all_ok(&f.doc);
    assert!(edited.get("warnings").is_none(), "{edited}");
    // A size swap alone treats no joint: nothing said.
    let edited = edit(&mut f.doc, json!({"component": f.own, "config": "20x40"}));
    all_ok(&f.doc);
    assert!(edited.get("warnings").is_none(), "{edited}");
    // A frame whose corners can all be made: nothing said.
    let mut square = framed(&SQUARE, &SIDES, "mitre");
    let edited = edit(
        &mut square.doc,
        json!({"component": square.own, "corners": "butt"}),
    );
    assert!(edited.get("warnings").is_none(), "{edited}");
}
