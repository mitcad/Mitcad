// SPDX-License-Identifier: MIT
//! Profiles along sketch lines joined to ones placed earlier (mitcad#7751,
//! Cloud report #2682) with the mock kernel, on the report's layout: a rail
//! placed first, then an upright at each of its ends and one at its middle.
//! With `existing` the corners take the rail in, as the preview shows it: a
//! shared miter, a butt the rail runs through, the middle upright stopping at
//! its side; without it nothing changes. The joints survive undo, redo, a
//! reopened file, a sketch edit and the frames' own edits, and go with the
//! uprights. Ends that are not free, that several profiles meet or whose
//! center lines pass, that would take the rail past its longest length, and
//! another occurrence's, stay as they are, and the reason names those it is
//! about (mitcad#7888).

use std::f64::consts::FRAC_PI_4;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::AnalysisApi;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

/// The rail's line `c8` along X, the uprights' `c9` (at its start), `c10`
/// (at its middle) and `c11` (at its end), and `c12` in line with the rail.
const LINES: [(usize, usize); 5] = [(1, 2), (1, 3), (4, 5), (2, 6), (2, 7)];
const RAIL: usize = 8;
const LEFT: usize = 9;
const MIDDLE: usize = 10;
const RIGHT: usize = 11;

/// The rail 600 mm long, the uprights 300 mm; its end moved by `more`.
fn points(more: f64) -> [[f64; 2]; 7] {
    let end = 600.0 + more;
    [
        [0.0, 0.0],
        [end, 0.0],
        [0.0, 300.0],
        [300.0, 0.0],
        [300.0, 300.0],
        [end, 300.0],
        [end + 200.0, 0.0],
    ]
}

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

fn sketch(doc: &mut Document<MockKernel>, points: &[[f64; 2]], lines: &[(usize, usize)]) -> String {
    let added = run(
        doc,
        json!({"cmd": "add_feature", "def": sketch_def(points, lines)}),
    );
    added["uid"]
        .as_str()
        .or_else(|| added["feature"].as_str())
        .unwrap_or_else(|| panic!("no feature in {added}"))
        .to_owned()
}

fn run(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    command(doc, fields.clone()).unwrap_or_else(|e| panic!("{fields}: {e}"))
}

/// Profile's fields along lines of a sketch, 20 x 20 mm.
fn fields(s: &str, curves: &[usize], corners: &str, existing: bool) -> Value {
    let curves: Vec<Value> = curves
        .iter()
        .map(|c| json!({"sketch": s, "curve": format!("c{c}")}))
        .collect();
    json!({"part": part("p20-rows"),
           "lines": {"curves": curves, "corners": corners, "existing": existing}})
}

/// The rail placed alone in the size `config` (`20x40`: 20 mm to each side
/// of its line in the sketch); its component.
fn rail(doc: &mut Document<MockKernel>, s: &str, config: &str) -> Value {
    let mut f = fields(s, &[RAIL], "mitre", false);
    f["part"]["config"] = json!(config);
    place(doc, f)["component"].clone()
}

fn preview(doc: &Document<MockKernel>, f: &Value) -> Value {
    let mut q = f.clone();
    q["query"] = json!("build_preview");
    let shown = query(doc, q);
    assert!(shown["lines"].is_object(), "{shown}");
    shown["lines"].clone()
}

/// A member's `build_parts` row.
fn row(doc: &Document<MockKernel>, member: &Value) -> Value {
    query(doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == *member)
        .cloned()
        .unwrap_or_else(|| panic!("no row of {member}"))
}

fn parts(doc: &Document<MockKernel>) -> usize {
    query(doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .map_or(0, Vec::len)
}

/// A profile: its length, its end A in the design and its cuts' angles.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    length: f64,
    end_a: [f64; 3],
    cuts: [Option<f64>; 2],
}

fn at(point: &Value) -> [f64; 3] {
    [0, 1, 2].map(|k| point[k].as_f64().unwrap())
}

fn cuts(ends: &Value) -> [Option<f64>; 2] {
    ["a", "b"].map(|e| ends[e]["angle"].as_f64())
}

fn placed_now(doc: &Document<MockKernel>, member: &Value) -> Shown {
    let c = member.as_str().unwrap().parse().unwrap();
    Shown {
        length: doc.part_info(c).unwrap().length.unwrap().1,
        end_a: doc
            .path_transform(&doc.placed_in_host(c).unwrap())
            .translation,
        cuts: cuts(&row(doc, member)["ends"]),
    }
}

fn same(what: &str, a: &Shown, b: &Shown) {
    let angles = a.cuts.iter().zip(&b.cuts).all(|(x, y)| match (x, y) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        (None, None) => true,
        _ => false,
    });
    assert!(
        (a.length - b.length).abs() < 1e-6 && close(a.end_a, b.end_a) && angles,
        "{what}: {a:?} and {b:?}"
    );
}

fn lengths(doc: &Document<MockKernel>, members: &[Value]) -> Vec<f64> {
    members
        .iter()
        .map(|m| (placed_now(doc, m).length * 1e6).round() / 1e6)
        .collect()
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(TestLibrary::new()));
    opened.recompute();
    all_ok(&opened);
    opened
}

/// Whether a preview's only existing profile gets the length `mm`.
fn existing_is(shown: &Value, mm: f64) -> bool {
    shown["existing"]
        .as_array()
        .is_some_and(|e| e.len() == 1 && (e[0]["length"].as_f64().unwrap() - mm).abs() < 1e-6)
}

/// The preview's only reason why the profiles `about` are not joined: said
/// once, with their occurrences as its places, by the placing's notice too.
fn placed_with_reason(
    doc: &mut Document<MockKernel>,
    f: Value,
    why: &str,
    about: &[Value],
) -> Value {
    let places: Vec<Value> = about
        .iter()
        .map(|member| {
            let c = member.as_str().unwrap().parse().unwrap();
            let path: Vec<String> = doc.assembly().paths_to(c)[0]
                .iter()
                .map(ToString::to_string)
                .collect();
            json!({"kind": "occurrence", "path": path.join("/")})
        })
        .collect();
    let shown = preview(doc, &f);
    assert_eq!(shown["existing"], json!([]), "{why}: {shown}");
    let note = shown["notes"][0].as_str().unwrap_or_default();
    assert!(note.contains(why), "{why}: {shown}");
    let notice = json!({"level": "warning", "message": note, "places": places});
    assert_eq!(shown["notes"], json!([note]), "{why}: {shown}");
    assert_eq!(shown["notices"], json!([notice]), "{why}: {shown}");
    let answer = place(doc, f);
    all_ok(doc);
    let holds = |key: &str, value: Value| answer[key].as_array().unwrap().contains(&value);
    assert!(holds("warnings", json!(note)), "{why}: {answer}");
    assert!(holds("notices", notice), "{why}: {answer}");
    answer
}

/// The new members of an answer.
fn members(answer: &Value) -> Vec<Value> {
    answer["members"].as_array().unwrap().clone()
}

#[test]
fn uprights_placed_later_join_the_rail_as_previewed() {
    // Each treatment: the rail's length and the uprights' at its start, its
    // middle and its end. A miter runs to the outer corners, a butt's rail to
    // the uprights' outer sides; an upright stops 20 mm off the rail's line.
    for (corners, rail_now, uprights) in [
        ("mitre", 620.0, [320.0, 280.0, 320.0]),
        ("butt", 620.0, [280.0, 280.0, 280.0]),
        ("none", 600.0, [300.0, 300.0, 300.0]),
    ] {
        let mut doc = design();
        let s = sketch(&mut doc, &points(0.0), &LINES);
        let r = rail(&mut doc, &s, "20x40");
        let before = placed_now(&doc, &r);
        // Without the option as ever: one upright, square, the rail left out.
        let alone = preview(&doc, &fields(&s, &[LEFT], corners, false));
        let length = alone["lengths"][0].as_f64().unwrap();
        assert!((length - 300.0).abs() < 1e-6, "{corners}: {alone}");
        assert!(alone.get("existing").is_none(), "{corners}: {alone}");

        let f = fields(&s, &[LEFT, MIDDLE, RIGHT], corners, true);
        let revision = doc.revision();
        let shown = preview(&doc, &f);
        assert_eq!(doc.revision(), revision, "a preview changed the design");
        assert_eq!(shown["count"], 3, "{corners}: {shown}");
        assert_eq!(shown["notes"], json!([]), "{corners}: {shown}");
        let depth = doc.undo_depth();
        let answer = place(&mut doc, f);
        all_ok(&doc);
        let m = members(&answer);
        assert_eq!(doc.undo_depth(), depth + 1, "{corners}: one undo step");
        assert_eq!(parts(&doc), 4, "{corners}: no second rail");
        assert_eq!(lengths(&doc, &m), uprights, "{corners}");
        assert_eq!(lengths(&doc, std::slice::from_ref(&r)), [rail_now]);
        // The preview showed just that, the rail apart from the new ones.
        for (i, member) in m.iter().enumerate() {
            let previewed = Shown {
                length: shown["lengths"][i].as_f64().unwrap(),
                end_a: at(&shown["frames"][i]["origin"]),
                cuts: cuts(&shown["ends"][i]),
            };
            same(corners, &previewed, &placed_now(&doc, member));
        }
        let old = shown["existing"].as_array().unwrap();
        if corners == "none" {
            assert!(old.is_empty(), "{shown}");
            same(corners, &before, &placed_now(&doc, &r));
        } else {
            assert_eq!(old.len(), 1, "{shown}");
            assert_eq!(old[0]["component"], r);
            assert_eq!(old[0]["changed"], true);
            assert!((old[0]["was"].as_f64().unwrap() - 600.0).abs() < 1e-6);
            let previewed = Shown {
                length: old[0]["length"].as_f64().unwrap(),
                end_a: at(&old[0]["frame"]["origin"]),
                cuts: cuts(&old[0]["ends"]),
            };
            same(corners, &previewed, &placed_now(&doc, &r));
            assert_eq!(answer["existing"], json!([r]));
        }
        let cut = (corners == "mitre").then_some(FRAC_PI_4);
        let now = placed_now(&doc, &r).cuts;
        assert!(
            now.iter().all(|c| c.is_some() == cut.is_some()
                && (c.unwrap_or(0.0) - cut.unwrap_or(0.0)).abs() < 1e-9),
            "{corners}: {now:?}"
        );
        // The rail stays in its own frame.
        assert_eq!(row(&doc, &r)["frame"], r);
        assert_eq!(row(&doc, &m[0])["frame"], m[0]);

        // One undo takes the uprights away and gives the rail back, a redo
        // brings both again; a reopened file keeps the joints, which follow
        // the sketch.
        assert!(doc.undo().is_some());
        all_ok(&doc);
        assert_eq!(parts(&doc), 1);
        same("undone", &before, &placed_now(&doc, &r));
        assert!(doc.redo().is_some());
        let mut opened = reopened(&doc);
        assert_eq!(lengths(&opened, &m), uprights, "{corners}, reopened");
        run(
            &mut opened,
            json!({"cmd": "edit_feature", "uid": s, "def": sketch_def(&points(50.0), &LINES)}),
        );
        all_ok(&opened);
        assert_eq!(lengths(&opened, &m), uprights, "{corners}, rail longer");
        assert_eq!(lengths(&opened, &[r]), [rail_now + 50.0], "{corners}");
    }
}

#[test]
fn a_whole_sketch_gives_no_second_profile_and_a_later_rail_cuts_the_uprights() {
    // The sketch picked whole: the rail's line is left out.
    let mut doc = design();
    let s = sketch(&mut doc, &points(0.0), &LINES[..4]);
    let r = rail(&mut doc, &s, "20x20");
    let mut f = fields(&s, &[], "butt", true);
    f["lines"]["curves"] = json!([{"sketch": s}]);
    let shown = preview(&doc, &f);
    assert_eq!(shown["left_out"], 1, "{shown}");
    let mut shape = f.clone();
    shape["shape"] = json!("build_preview");
    // The rail is drawn as it will be, beside the three uprights.
    let drawn = doc.analysis_shape(&shape.to_string()).unwrap().unwrap();
    assert_eq!(drawn.parts.len(), 4);
    let bounds = drawn.parts[3].bounds.expect("the rail's box");
    assert!(
        (bounds.min[0] + 10.0).abs() < 1e-6 && (bounds.max[0] - 610.0).abs() < 1e-6,
        "{bounds:?}"
    );
    place(&mut doc, f.clone());
    all_ok(&doc);
    assert_eq!(parts(&doc), 4);
    f["cmd"] = json!("build_place");
    let e = command(&mut doc, f).expect_err("every line has a profile");
    assert!(e.contains("has a profile already"), "{e}");
    assert_eq!(lengths(&doc, &[r]), [620.0]);

    // The middle upright first: the rail placed on its end cuts it back.
    let mut doc = design();
    let s = sketch(&mut doc, &points(0.0), &LINES);
    let upright = place(&mut doc, fields(&s, &[MIDDLE], "mitre", false))["component"].clone();
    let f = fields(&s, &[RAIL], "mitre", true);
    let shown = preview(&doc, &f);
    assert!(existing_is(&shown, 290.0), "{shown}");
    let answer = place(&mut doc, f);
    all_ok(&doc);
    assert_eq!(lengths(&doc, &[upright]), [290.0]);
    assert_eq!(lengths(&doc, &members(&answer)), [600.0]);
}

#[test]
fn a_joined_frame_is_edited_and_removed_on_its_own() {
    let mut doc = design();
    let s = sketch(&mut doc, &points(0.0), &LINES);
    let r = rail(&mut doc, &s, "20x40");
    let square = placed_now(&doc, &r);
    let m = members(&place(
        &mut doc,
        fields(&s, &[LEFT, MIDDLE, RIGHT], "mitre", true),
    ));
    let joined = lengths(&doc, &m);
    // Each frame still reports its own corners, and choosing others for the
    // rail's frame leaves the joints with the other frame whole.
    assert_eq!(row(&doc, &r)["framing"]["corners"], "mitre");
    assert_eq!(row(&doc, &m[0])["framing"]["corners"], "mitre");
    run(
        &mut doc,
        json!({"cmd": "build_edit", "component": r, "set": true, "corners": "none"}),
    );
    all_ok(&doc);
    assert_eq!(row(&doc, &r)["framing"]["corners"], "none");
    assert_eq!(lengths(&doc, &m), joined);
    assert_eq!(lengths(&doc, std::slice::from_ref(&r)), [620.0]);
    // Another size for the rail: the uprights meet its new sides.
    run(
        &mut doc,
        json!({"cmd": "build_edit", "component": r, "set": true, "config": "20x20"}),
    );
    all_ok(&doc);
    assert_eq!(lengths(&doc, &m), [310.0, 290.0, 310.0]);
    // Ends changes the joint of both.
    run(
        &mut doc,
        json!({"cmd": "build_edit", "component": m[0], "joint": {"end": "a", "condition": "butt"}}),
    );
    all_ok(&doc);
    assert_eq!(lengths(&doc, &m), [290.0, 290.0, 310.0]);
    assert_eq!(placed_now(&doc, &r).cuts[0], None);
    // The uprights' frame removed: the rail square at its line's ends again.
    run(
        &mut doc,
        json!({"cmd": "build_remove", "component": m[0], "set": true}),
    );
    all_ok(&doc);
    assert_eq!(parts(&doc), 1);
    same("the uprights gone", &square, &placed_now(&doc, &r));
}

#[test]
fn ends_that_cannot_join_stay_and_say_why() {
    // What is placed before, the line picked, its alignment, what the note
    // says and the new profile's length.
    type Before = fn(&mut Document<MockKernel>, &str, &Value);
    let cases: [(&str, Before, usize, &str, &str); 4] = [
        (
            "moved by hand",
            |doc, _, r| {
                run(
                    doc,
                    json!({"cmd": "build_edit", "component": r, "along": {"end": -30}}),
                );
            },
            RIGHT,
            "center",
            "moved or cut on its own",
        ),
        (
            "two there already",
            |doc, s, _| {
                place(doc, fields(s, &[RIGHT], "butt", true));
            },
            12,
            "center",
            "meets more than one other",
        ),
        (
            "off the rail's plane",
            |_, _, _| {},
            RIGHT,
            "above",
            "passes beside",
        ),
        (
            "in line with the rail",
            |_, _, _| {},
            12,
            "center",
            "continues in line",
        ),
    ];
    for (what, before, line, align, why) in cases {
        let mut doc = design();
        let s = sketch(&mut doc, &points(0.0), &LINES);
        let r = rail(&mut doc, &s, "20x40");
        before(&mut doc, &s, &r);
        all_ok(&doc);
        let was = placed_now(&doc, &r);
        let mut f = fields(&s, &[line], "mitre", true);
        f["lines"]["align"] = json!(align);
        // Every profile there meets the new one: the rail, and the upright
        // where one was placed before.
        let there: Vec<Value> = query(&doc, json!({"query": "build_parts"}))["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["component"].clone())
            .collect();
        let answer = placed_with_reason(&mut doc, f, why, &there);
        same(what, &was, &placed_now(&doc, &r));
        let drawn = if line == 12 { 200.0 } else { 300.0 };
        assert_eq!(lengths(&doc, &members(&answer)), [drawn], "{what}");
    }

    // Two uprights, each moved by hand at the rail's end of it: one reason,
    // both of them its places.
    let mut doc = design();
    let s = sketch(&mut doc, &points(0.0), &LINES);
    let uprights = [LEFT, RIGHT].map(|line| {
        let upright = place(&mut doc, fields(&s, &[line], "mitre", false))["component"].clone();
        run(
            &mut doc,
            json!({"cmd": "build_edit", "component": upright, "along": {"start": -30}}),
        );
        upright
    });
    let f = fields(&s, &[RAIL], "mitre", true);
    let answer = placed_with_reason(&mut doc, f, "moved or cut on its own", &uprights);
    assert_eq!(lengths(&doc, &members(&answer)), [600.0]);
}

#[test]
fn a_rail_is_not_joined_past_its_longest_length() {
    // The rail 5990 mm, made up to 6000: one corner takes it there, two
    // would to 6010.
    for corners in ["mitre", "butt"] {
        let mut doc = design();
        let s = sketch(&mut doc, &points(5390.0), &LINES);
        let r = rail(&mut doc, &s, "20x40");
        let square = placed_now(&doc, &r);
        assert!((square.length - 5990.0).abs() < 1e-6, "{square:?}");
        // Both ends: neither goes before the other, the middle one joins.
        let f = fields(&s, &[LEFT, MIDDLE, RIGHT], corners, true);
        let shown = preview(&doc, &f);
        let note = shown["notes"][0].as_str().unwrap_or_default();
        assert!(note.contains("longer there than"), "{corners}: {shown}");
        assert_eq!(shown["notes"].as_array().unwrap().len(), 1, "{shown}");
        assert!(existing_is(&shown, 5990.0), "{corners}: {shown}");
        assert_eq!(shown["existing"][0]["changed"], false, "{shown}");
        let answer = place(&mut doc, f);
        all_ok(&doc);
        assert_eq!(answer["warnings"], json!([note]), "{corners}: {answer}");
        same(corners, &square, &placed_now(&doc, &r));
        let m = members(&answer);
        assert_eq!(lengths(&doc, &m), [300.0, 280.0, 300.0], "{corners}");
        for (i, member) in m.iter().enumerate() {
            let previewed = Shown {
                length: shown["lengths"][i].as_f64().unwrap(),
                end_a: at(&shown["frames"][i]["origin"]),
                cuts: cuts(&shown["ends"][i]),
            };
            same(corners, &previewed, &placed_now(&doc, member));
        }
        // One end alone: just the longest length.
        assert!(doc.undo().is_some());
        let f = fields(&s, &[RIGHT], corners, true);
        let shown = preview(&doc, &f);
        assert_eq!(shown["notes"], json!([]), "{corners}: {shown}");
        assert!(existing_is(&shown, 6000.0), "{corners}: {shown}");
        place(&mut doc, f);
        all_ok(&doc);
        assert_eq!(lengths(&doc, &[r]), [6000.0], "{corners}");
    }
}

#[test]
fn another_occurrence_of_the_sketch_is_not_joined() {
    let mut doc = design();
    // The sketch and its rail in a component of their own, placed twice.
    let layout = run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Layout"}),
    );
    let s = sketch(&mut doc, &points(0.0), &LINES);
    let r = rail(&mut doc, &s, "20x20");
    let before = placed_now(&doc, &r);
    let first = layout["occurrence"].clone();
    run(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let second = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first}),
    )["occurrence"]
        .clone();
    // From the design the rail is the component's, not one placed along the
    // sketch of either occurrence.
    for occurrence in [&first, &second] {
        let mut f = fields(&s, &[RIGHT], "mitre", true);
        f["lines"]["occurrence"] = occurrence.clone();
        let shown = preview(&doc, &f);
        assert_eq!(shown["existing"], json!([]), "{occurrence}: {shown}");
        let length = shown["lengths"][0].as_f64().unwrap();
        assert!((length - 300.0).abs() < 1e-6, "{occurrence}: {shown}");
    }
    // In the component itself the two are of one sketch and join.
    run(
        &mut doc,
        json!({"cmd": "activate_component", "component": layout["component"]}),
    );
    same("the previews", &before, &placed_now(&doc, &r));
    let f = fields(&s, &[RIGHT], "mitre", true);
    let shown = preview(&doc, &f);
    assert!(existing_is(&shown, 610.0), "{shown}");
    let answer = place(&mut doc, f);
    all_ok(&doc);
    assert_eq!(lengths(&doc, std::slice::from_ref(&r)), [610.0]);
    assert_eq!(lengths(&doc, &members(&answer)), [310.0]);
    // Placed from the design along one occurrence of the sketch, they join
    // there and nothing along the other, which lies on it (mitcad#7778).
    run(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let along = |curve: usize, occurrence: &Value, existing: bool| {
        let mut f = fields(&s, &[curve], "mitre", existing);
        f["lines"]["occurrence"] = occurrence.clone();
        f
    };
    let host = members(&place(&mut doc, along(RAIL, &first, false)));
    let other = members(&place(&mut doc, along(RIGHT, &second, true)));
    all_ok(&doc);
    assert_eq!(lengths(&doc, &host), [600.0]);
    assert_eq!(lengths(&doc, &other), [300.0]);
    let f = along(RIGHT, &first, true);
    let shown = preview(&doc, &f);
    assert!(existing_is(&shown, 610.0), "{shown}");
    let joined = members(&place(&mut doc, f));
    all_ok(&doc);
    assert_eq!(lengths(&doc, &host), [610.0]);
    assert_eq!(lengths(&doc, &joined), [310.0]);
    assert_eq!(lengths(&doc, &other), [300.0]);
    assert_eq!(lengths(&doc, &[r]), [610.0]);
}
