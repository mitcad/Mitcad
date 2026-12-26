// SPDX-License-Identifier: MIT
//! A frame along sketch lines' corners and its preview (mitcad#5893, GitHub
//! #1841) with the mock kernel: the preview of Profile's Along sketch lines
//! shows each member's ends as its joints make them (its length, where its
//! end A is and its end cuts), the same as the placing makes them, for
//! Miter, Butt and Square, a T and three ends at a point; one `build_edit`
//! with `corners` treats every joint of a frame anew in one undo step, as
//! a new placing with those corners would, alone or with a size swap; the
//! frame reports how its joints are treated (`custom` once one is changed
//! on its own, kept through a size swap until `corners` is given); and
//! `corners` is refused in words where it is not for.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::AnalysisApi;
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

/// A T: a line along X and a stem coming down to its middle.
const TEE: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [250.0, 300.0], [250.0, 0.0]];
const TEE_LINES: [(usize, usize); 2] = [(1, 2), (3, 4)];

/// Three lines from one point: along X, along Y and a diagonal between.
const THREE: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [0.0, 400.0], [300.0, 300.0]];
const THREE_LINES: [(usize, usize); 3] = [(1, 2), (1, 3), (1, 4)];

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
fn fields(s: &str, config: Option<&str>, corners: &str) -> Value {
    let mut p = part("p20-rows");
    if let Some(config) = config {
        p["config"] = json!(config);
    }
    json!({"part": p, "lines": {"curves": [{"sketch": s}], "corners": corners}})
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

/// The members as the preview shows them.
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

/// Previews and then places members along every line of a new sketch;
/// the preview, the placed members and the answer.
fn preview_and_place(
    points: &[[f64; 2]],
    lines: &[(usize, usize)],
    config: Option<&str>,
    corners: &str,
) -> (Document<MockKernel>, Vec<Shown>, Vec<Shown>, Value) {
    let mut doc = design();
    let s = sketch(&mut doc, points, lines);
    let f = fields(&s, config, corners);
    let shown = previewed(&doc, &f);
    let answer = place(&mut doc, f);
    all_ok(&doc);
    let made = placed(&doc, &members(&answer));
    (doc, shown, made, answer)
}

fn assert_same(what: &str, a: &[Shown], b: &[Shown]) {
    assert_eq!(a.len(), b.len(), "{what}: {a:?} {b:?}");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(near(x, y), "{what}, member {}: {x:?} and {y:?}", i + 1);
    }
}

fn edit(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut c = fields;
    c["cmd"] = json!("build_edit");
    command(doc, c).unwrap_or_else(|e| panic!("build_edit: {e}"))
}

fn refused(doc: &mut Document<MockKernel>, fields: Value) -> String {
    let mut c = fields;
    c["cmd"] = json!("build_edit");
    match command(doc, c) {
        Ok(answer) => panic!("not refused: {answer}"),
        Err(e) => e,
    }
}

/// How the frame reports its joints treated (the lead's `framing`).
fn corners_now(doc: &Document<MockKernel>, lead: ComponentUid) -> Value {
    row(doc, lead)["framing"]["corners"].clone()
}

#[test]
fn the_preview_shows_the_ends_the_placing_makes() {
    for corners in ["mitre", "butt", "none"] {
        let (_, shown, made, _) = preview_and_place(&SQUARE, &SIDES, None, corners);
        assert_same(&format!("square, {corners}"), &shown, &made);
        // Not the square ends the preview showed before.
        if corners != "none" {
            assert!(
                shown.iter().any(|s| (s.length - 500.0).abs() > 1e-6),
                "{corners}: {shown:?}"
            );
        }
    }
    // The report's miters: each member 20 mm longer than its line (to the
    // outer corners of the 20 mm section), cut at 45 degrees at both ends.
    let (_, shown, _, _) = preview_and_place(&SQUARE, &SIDES, None, "mitre");
    for s in &shown {
        assert!((s.length - 520.0).abs() < 1e-6, "{s:?}");
        for cut in s.cuts {
            assert!(
                cut.is_some_and(|a| (a - std::f64::consts::FRAC_PI_4).abs() < 1e-9),
                "{s:?}"
            );
        }
    }
    // Butt: the first line's member runs through at both of its corners.
    let (_, shown, _, _) = preview_and_place(&SQUARE, &SIDES, None, "butt");
    assert!((shown[0].length - 520.0).abs() < 1e-6, "{shown:?}");
    assert!(shown.iter().all(|s| s.cuts == [None, None]), "{shown:?}");
    // Another size, a T and three ends at one point.
    let (_, shown, made, _) = preview_and_place(&SQUARE, &SIDES, Some("20x40"), "mitre");
    assert_same("square in 20x40", &shown, &made);
    for corners in ["mitre", "butt", "none"] {
        let (_, shown, made, _) = preview_and_place(&TEE, &TEE_LINES, None, corners);
        assert_same(&format!("T, {corners}"), &shown, &made);
        let (_, shown, made, _) = preview_and_place(&THREE, &THREE_LINES, None, corners);
        assert_same(&format!("three at a point, {corners}"), &shown, &made);
    }
    // The T's stem stops at the near side of the member it meets.
    let (_, shown, _, _) = preview_and_place(&TEE, &TEE_LINES, None, "mitre");
    assert!((shown[1].length - 290.0).abs() < 1e-6, "{shown:?}");
    // The preview's shape is made from the same ends (butt: the first
    // member runs 10 mm past both of its corners), the design unchanged.
    let mut doc = design();
    let s = sketch(&mut doc, &SQUARE, &SIDES);
    let mut f = fields(&s, None, "butt");
    f["shape"] = json!("build_preview");
    let revision = doc.revision();
    let shown = doc
        .analysis_shape(&f.to_string())
        .unwrap_or_else(|e| panic!("preview shape: {e}"))
        .unwrap_or_else(|| panic!("no preview shape"));
    assert_eq!(shown.parts.len(), 4);
    let first = shown.parts[0].bounds.expect("the first member's box");
    assert!(
        (first.min[0] + 10.0).abs() < 1e-6 && (first.max[0] - 510.0).abs() < 1e-6,
        "{first:?}"
    );
    assert_eq!(doc.revision(), revision, "a preview changed the design");
}

#[test]
fn one_edit_treats_every_corner_of_the_frame_as_a_placing_would() {
    let (mut doc, _, mitred, answer) = preview_and_place(&SQUARE, &SIDES, None, "mitre");
    let m = members(&answer);
    let own = uid(&answer["frame"]["component"]);
    assert_eq!(corners_now(&doc, m[0]), "mitre");
    let components = doc.assembly().components.len();
    // Each choice from the frame's own component (Profile Frame's
    // command) or a member with `set`: as a new placing with it.
    for (corners, on) in [("butt", own), ("none", m[2]), ("mitre", own)] {
        let (_, _, fresh, _) = preview_and_place(&SQUARE, &SIDES, None, corners);
        let depth = doc.undo_depth();
        let mut fields = json!({"component": on, "corners": corners});
        if on != own {
            fields["set"] = json!(true);
        }
        let edited = edit(&mut doc, fields);
        all_ok(&doc);
        assert_eq!(doc.undo_depth(), depth + 1, "{corners}: one undo step");
        assert_eq!(edited["changed"], json!(["frame", "corners"]), "{edited}");
        assert_eq!(edited["frame"]["corners"], corners, "{edited}");
        assert_same(corners, &placed(&doc, &m), &fresh);
        assert_eq!(corners_now(&doc, m[0]), corners);
        assert_eq!(
            row(&doc, m[0])["framing"]["lines"]["corners"],
            corners,
            "recorded with the frame"
        );
        assert_eq!(doc.assembly().components.len(), components);
    }
    assert_same("mitre again", &placed(&doc, &m), &mitred);
    // Undo brings the corners before back; redo the new ones.
    assert!(doc.undo().is_some());
    all_ok(&doc);
    assert_eq!(corners_now(&doc, m[0]), "none");
    assert!(placed(&doc, &m).iter().all(|s| s.cuts == [None, None]));
    assert!(doc.redo().is_some());
    all_ok(&doc);
    assert_same("redone", &placed(&doc, &m), &mitred);
    // Another size and other corners in one edit: as a placing in that
    // size with those corners.
    let (_, _, fresh, _) = preview_and_place(&SQUARE, &SIDES, Some("20x40"), "butt");
    let depth = doc.undo_depth();
    let edited = edit(
        &mut doc,
        json!({"component": own, "config": "20x40", "corners": "butt"}),
    );
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(
        edited["changed"],
        json!(["frame", "config", "corners"]),
        "{edited}"
    );
    assert_same("20x40 butt", &placed(&doc, &m), &fresh);
}

#[test]
fn a_t_and_three_ends_at_a_point_take_the_corners_as_a_placing() {
    for (points, lines) in [
        (TEE.as_slice(), TEE_LINES.as_slice()),
        (THREE.as_slice(), THREE_LINES.as_slice()),
    ] {
        let (mut doc, _, _, answer) = preview_and_place(points, lines, None, "mitre");
        let m = members(&answer);
        let own = uid(&answer["frame"]["component"]);
        for corners in ["none", "butt", "mitre"] {
            let (_, _, fresh, _) = preview_and_place(points, lines, None, corners);
            edit(&mut doc, json!({"component": own, "corners": corners}));
            all_ok(&doc);
            assert_same(corners, &placed(&doc, &m), &fresh);
        }
    }
}

#[test]
fn a_joint_changed_on_its_own_stays_until_corners_are_chosen() {
    let (mut doc, _, mitred, answer) = preview_and_place(&SQUARE, &SIDES, None, "mitre");
    let m = members(&answer);
    let own = uid(&answer["frame"]["component"]);
    // One corner butted on its own: the frame's corners are mixed.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": m[0], "joint": {"end": "a", "condition": "butt"}}),
    )
    .unwrap_or_else(|e| panic!("joint: {e}"));
    all_ok(&doc);
    assert_eq!(corners_now(&doc, m[0]), "custom");
    let butted = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "build_end_meets", "component": m[0]}))["ends"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["component"] == json!(m[0]) && e["end"] == "a")
            .map(|e| e["joint"]["condition"].clone())
            .unwrap_or_else(|| panic!("no end a"))
    };
    assert_eq!(butted(&doc), "butt");
    // A size swap alone keeps it.
    edit(&mut doc, json!({"component": own, "config": "20x40"}));
    all_ok(&doc);
    assert_eq!(butted(&doc), "butt");
    assert_eq!(corners_now(&doc, m[0]), "custom");
    // Miter chosen: every corner mitered again, at the size.
    edit(
        &mut doc,
        json!({"component": own, "config": "20x20", "corners": "mitre"}),
    );
    all_ok(&doc);
    assert_eq!(corners_now(&doc, m[0]), "mitre");
    assert_same("mitred again", &placed(&doc, &m), &mitred);
}

#[test]
fn corners_are_refused_in_words_where_they_are_not_for() {
    let (mut doc, _, _, answer) = preview_and_place(&SQUARE, &SIDES, None, "mitre");
    let m = members(&answer);
    let depth = doc.undo_depth();
    // One member without `set`: its joints are `joint`'s.
    let e = refused(&mut doc, json!({"component": m[0], "corners": "butt"}));
    assert!(e.contains("give `set`"), "{e}");
    // Nothing to change.
    let own = uid(&answer["frame"]["component"]);
    let e = refused(&mut doc, json!({"component": own}));
    assert!(e.contains("the corners (`corners`)"), "{e}");
    // Not a treatment.
    let e = refused(&mut doc, json!({"component": own, "corners": "round"}));
    assert!(e.contains("corners is mitre, butt or none"), "{e}");
    assert_eq!(doc.undo_depth(), depth);
    // A member in no frame.
    let s = sketch(&mut doc, &[[0.0, 1000.0], [500.0, 1000.0]], &[(1, 2)]);
    let single = place(
        &mut doc,
        json!({"part": part("p20-rows"), "along": {"edge": {"sketch": s, "curve": "c3"}}}),
    );
    let e = refused(
        &mut doc,
        json!({"component": component(&single), "corners": "butt"}),
    );
    assert!(e.contains("is in no frame along sketch lines"), "{e}");
}
