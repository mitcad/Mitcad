// SPDX-License-Identifier: MIT
//! Profiles along sketch lines (mitcad#1965) with the mock kernel: a
//! rectangle of four sketch lines gives four members with shared miters at
//! the corners, a T gives a butt, and a member follows its line when the
//! sketch changes; arcs are refused in words. A sketch in another component
//! is followed where its occurrence places it, as previewed (mitcad#7778).

use std::f64::consts::FRAC_PI_4;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::edge_frame::{LINE_ELSEWHERE, LINE_GONE};
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

/// A sketch on XY with the points and lines given: points `p<n>` at
/// `points[n - 1]`, lines `c<n>` between two of them. Returns its uid.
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

const RECTANGLE: [[f64; 2]; 4] = [[0.0, 0.0], [1000.0, 0.0], [1000.0, 600.0], [0.0, 600.0]];
const SIDES: [(usize, usize); 4] = [(1, 2), (2, 3), (3, 4), (4, 1)];

fn line(sketch: &str, curve: usize) -> Value {
    json!({"sketch": sketch, "curve": format!("c{curve}")})
}

fn members(answer: &Value) -> Vec<Value> {
    answer["members"]
        .as_array()
        .unwrap_or_else(|| panic!("no members: {answer}"))
        .iter()
        .map(|m| json!({"component": m}))
        .collect()
}

fn length(doc: &Document<MockKernel>, member: &Value) -> f64 {
    doc.part_info(component(member)).unwrap().length.unwrap().1
}

/// A member's row of `build_parts`.
fn row(doc: &Document<MockKernel>, member: &Value) -> Value {
    query(doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == member["component"])
        .cloned()
        .unwrap()
}

/// Where a member's end A is, its occurrence's placement.
fn end_a(doc: &Document<MockKernel>, member: &Value) -> [f64; 3] {
    let occurrence = doc.placed_in_host(component(member)).unwrap();
    // Through the frame's occurrence the member is in (mitcad#5579).
    doc.path_transform(&occurrence).translation
}

fn miter(cut: &Value) -> f64 {
    cut["angle"]
        .as_f64()
        .unwrap_or_else(|| panic!("not mitered: {cut}"))
}

#[test]
fn a_rectangle_of_four_picked_lines_gives_four_members_in_l_corners() {
    let mut doc = design();
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    let answer = place(
        &mut doc,
        json!({"part": part("p30"),
               "lines": {"curves": [line(&s, 5), line(&s, 6), line(&s, 7), line(&s, 8)]}}),
    );
    all_ok(&doc);
    assert_eq!(answer["place"], "lines", "{answer}");
    assert_eq!(answer["count"], 4, "{answer}");
    let m = members(&answer);
    // Each follows its line, centred: placed along it by an edge frame.
    for member in &m {
        assert!(row(&doc, member)["along"]["line"]["align"] == "center");
    }
    // An L at each corner.
    let junctions = doc.build_junctions(None);
    assert_eq!(junctions.len(), 4, "{junctions:?}");
    assert!(junctions.iter().all(|j| j.kind == "L"), "{junctions:?}");
}

#[test]
fn a_whole_sketch_picked_gives_a_member_per_line() {
    let mut doc = design();
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    let answer = place(
        &mut doc,
        json!({"part": part("p30"), "lines": {"curves": [{"sketch": s}]}}),
    );
    all_ok(&doc);
    assert_eq!(answer["count"], 4, "{answer}");
    // One line and its chain: the whole closed rectangle.
    let mut doc = design();
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    let answer = place(
        &mut doc,
        json!({"part": part("p30"), "lines": {"curves": [line(&s, 5)], "chain": true}}),
    );
    assert_eq!(answer["count"], 4, "{answer}");
}

#[test]
fn moving_a_sketch_line_moves_and_resizes_its_member() {
    let mut doc = design();
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    let answer = place(
        &mut doc,
        json!({"part": part("p30"),
               "lines": {"curves": [line(&s, 5), line(&s, 6), line(&s, 7), line(&s, 8)]}}),
    );
    let m = members(&answer);
    // The right line moved 200 mm out.
    let moved = [[0.0, 0.0], [1200.0, 0.0], [1200.0, 600.0], [0.0, 600.0]];
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": s, "def": sketch_def(&moved, &SIDES)}),
    )
    .unwrap_or_else(|e| panic!("edit: {e}"));
    all_ok(&doc);
    // Its member went with it, the bottom and the top ones longer, the
    // miters kept.
    assert!(
        close(end_a(&doc, &m[1]), [1200.0, -15.0, 0.0]),
        "{:?}",
        end_a(&doc, &m[1])
    );
    assert!((length(&doc, &m[1]) - 630.0).abs() < 1e-6);
    assert!(
        (length(&doc, &m[0]) - 1230.0).abs() < 1e-6,
        "{}",
        length(&doc, &m[0])
    );
    assert!((length(&doc, &m[2]) - 1230.0).abs() < 1e-6);
    let ends = &row(&doc, &m[0])["ends"];
    assert!((miter(&ends["b"]) - FRAC_PI_4).abs() < 1e-9, "{ends}");
}

#[test]
fn alignment_rotation_and_flip_place_the_section_and_the_ends() {
    let mut doc = design();
    let s = sketch(&mut doc, &[[0.0, 0.0], [1000.0, 0.0]], &[(1, 2)]);
    // Resting on the sketch's plane, to the left of the line.
    let answer = place(
        &mut doc,
        json!({"part": part("p30"),
               "lines": {"curves": [line(&s, 3)], "align": "left_above"}}),
    );
    all_ok(&doc);
    let m = members(&answer);
    assert!(
        close(end_a(&doc, &m[0]), [0.0, 15.0, 15.0]),
        "{:?}",
        end_a(&doc, &m[0])
    );
    assert_eq!(row(&doc, &m[0])["along"]["line"]["align"], "left_above");
    // Flipped: end A at the line's end, running back.
    let mut doc = design();
    let s = sketch(&mut doc, &[[0.0, 0.0], [1000.0, 0.0]], &[(1, 2)]);
    let answer = place(
        &mut doc,
        json!({"part": part("p30"), "flip": true, "rotate": "90 deg",
               "lines": {"curves": [line(&s, 3)]}}),
    );
    all_ok(&doc);
    let m = members(&answer);
    assert!(
        close(end_a(&doc, &m[0]), [1000.0, 0.0, 0.0]),
        "{:?}",
        end_a(&doc, &m[0])
    );
    let t = doc.path_transform(&doc.placed_in_host(component(&m[0])).unwrap());
    assert!(close(t.apply_vector([0.0, 0.0, 1.0]), [-1.0, 0.0, 0.0]));
    let line_row = &row(&doc, &m[0])["along"]["line"];
    assert_eq!(line_row["flip"], true, "{line_row}");
    assert!((line_row["rotate"].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    // Edited back: unflipped, centered.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": m[0]["component"], "flip": false,
               "rotate": 0, "along": {"align": "center"}}),
    )
    .unwrap_or_else(|e| panic!("edit: {e}"));
    all_ok(&doc);
    assert!(
        close(end_a(&doc, &m[0]), [0.0, 0.0, 0.0]),
        "{:?}",
        end_a(&doc, &m[0])
    );
}

#[test]
fn arcs_are_refused_in_words() {
    let mut doc = design();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [500, 0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
            {"id": "p4", "type": "point", "at": [500, 200]},
            {"id": "c5", "type": "circle", "center": "p4", "radius": 50}]}}),
    )
    .unwrap();
    let s = added["uid"].as_str().unwrap().to_owned();
    let refused = command(
        &mut doc,
        json!({"cmd": "build_place", "part": part("p30"), "lines": {"curves": [{"sketch": s}]}}),
    )
    .unwrap_err();
    assert!(refused.contains("straight lines only"), "{refused}");
    assert!(!refused.contains("c5"), "{refused}");
    // Nothing was placed.
    assert!(doc.build_parts_info().is_empty());
    // An origin axis is not a sketch line: `lines` takes sketches only.
    let refused = command(
        &mut doc,
        json!({"cmd": "build_place", "part": part("p30"),
               "lines": {"curves": ["x"]}}),
    )
    .unwrap_err();
    assert!(refused.contains("pick lines of a sketch"), "{refused}");
}

/// A component made in the active one and activated; the command's answer.
fn new_component(doc: &mut Document<MockKernel>, name: &str, transform: Value) -> Value {
    command(
        doc,
        json!({"cmd": "create_component", "name": name, "transform": transform}),
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn activate(doc: &mut Document<MockKernel>, component: &Value) {
    command(
        doc,
        json!({"cmd": "activate_component", "component": component}),
    )
    .unwrap_or_else(|e| panic!("activate {component}: {e}"));
}

/// Places what `fields` say, each member where and as long as the preview
/// showed it.
fn placed_as_previewed(doc: &mut Document<MockKernel>, fields: &Value) -> Vec<Value> {
    let mut asked = fields.clone();
    asked["query"] = json!("build_preview");
    let shown = query(doc, asked);
    let answer = place(doc, fields.clone());
    all_ok(doc);
    let m = members(&answer);
    assert_eq!(shown["lines"]["count"], m.len(), "{shown}");
    for (i, member) in m.iter().enumerate() {
        let origin = &shown["lines"]["frames"][i]["origin"];
        let at = [0, 1, 2].map(|k| origin[k].as_f64().unwrap());
        assert!(close(at, end_a(doc, member)), "{shown}");
        let long = shown["lines"]["lengths"][i].as_f64().unwrap();
        assert!((long - length(doc, member)).abs() < 1e-6, "{shown}");
    }
    m
}

/// Asserts where the members' ends A are and how long they are.
fn stand(doc: &Document<MockKernel>, m: &[Value], expected: &[([f64; 3], f64)]) {
    assert_eq!(m.len(), expected.len());
    for (member, (at, long)) in m.iter().zip(expected) {
        assert!(close(end_a(doc, member), *at), "{:?}", end_a(doc, member));
        assert!(
            (length(doc, member) - long).abs() < 1e-6,
            "{}",
            length(doc, member)
        );
    }
}

#[test]
fn lines_of_a_moved_components_sketch_are_followed_where_it_is_placed() {
    let mut doc = design();
    let layout = new_component(
        &mut doc,
        "Layout",
        json!([[0, -1, 0, 100], [1, 0, 0, 200], [0, 0, 1, 300]]),
    );
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    activate(&mut doc, &json!("C0"));
    let mut fields = json!({"part": part("p30"), "lines": {"curves": [line(&s, 5), line(&s, 6)]}});

    // Without the way to it the preview refuses the pick as Place does, and
    // nothing is placed.
    let mut asked = fields.clone();
    asked["query"] = json!("build_preview");
    let shown = query(&doc, asked)["problems"][0].clone();
    let mut asked = fields.clone();
    asked["cmd"] = json!("build_place");
    let refused = command(&mut doc, asked).unwrap_err();
    for text in [shown.as_str().unwrap_or_default(), &refused] {
        assert!(text.contains(LINE_ELSEWHERE), "{text}");
    }
    assert!(doc.build_parts_info().is_empty());

    // A corner of two lines, mitered: 15 mm out at the corner.
    fields["lines"]["occurrence"] = layout["occurrence"].clone();
    let m = placed_as_previewed(&mut doc, &fields);
    stand(
        &doc,
        &m,
        &[
            ([100.0, 200.0, 300.0], 1015.0),
            ([115.0, 1200.0, 300.0], 615.0),
        ],
    );

    // The members follow the component when it moves and the sketch when it
    // changes, also in the design opened again.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": layout["occurrence"],
               "transform": [[0, -1, 0, 0], [1, 0, 0, 200], [0, 0, 1, 500]]}),
    )
    .unwrap_or_else(|e| panic!("move: {e}"));
    all_ok(&doc);
    stand(
        &doc,
        &m,
        &[
            ([0.0, 200.0, 500.0], 1015.0),
            ([15.0, 1200.0, 500.0], 615.0),
        ],
    );
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    doc.set_link_resolver(Some(TestLibrary::new()));
    doc.recompute();
    all_ok(&doc);
    let edit = |doc: &mut Document<MockKernel>, sketch: &str, long: f64| {
        let points = [[0.0, 0.0], [long, 0.0], [long, 600.0], [0.0, 600.0]];
        command(
            doc,
            json!({"cmd": "edit_feature", "uid": sketch, "def": sketch_def(&points, &SIDES)}),
        )
        .unwrap_or_else(|e| panic!("edit: {e}"));
        all_ok(doc);
    };
    edit(&mut doc, &s, 1200.0);
    let longer = [
        ([0.0, 200.0, 500.0], 1215.0),
        ([15.0, 1400.0, 500.0], 615.0),
    ];
    stand(&doc, &m, &longer);

    // The occurrence made unique: its members go with its own sketch, both
    // lines of the corner, and no more with the one it had.
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": layout["occurrence"]}),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    let (_, copy) = doc.make_unique(occurrence(&layout)).unwrap();
    all_ok(&doc);
    edit(&mut doc, &s, 700.0);
    stand(&doc, &m, &longer);
    let old: FeatureUid = s.parse().unwrap();
    let own = copy.features[&old].to_string();
    edit(&mut doc, &own, 1000.0);
    stand(
        &doc,
        &m,
        &[
            ([0.0, 200.0, 500.0], 1015.0),
            ([15.0, 1200.0, 500.0], 615.0),
        ],
    );
}

#[test]
fn a_replaced_layout_without_the_lines_leaves_the_frames_with_their_reason() {
    let still = json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]);
    let mut doc = design();
    let bare = new_component(&mut doc, "Bare", still.clone());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    )
    .unwrap_or_else(|e| panic!("box: {e}"));
    activate(&mut doc, &json!("C0"));
    let layout = new_component(&mut doc, "Layout", still);
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    activate(&mut doc, &json!("C0"));
    // Two lines that meet: each frame names the other's line too.
    let lines = json!({"occurrence": layout["occurrence"], "curves": [line(&s, 5), line(&s, 6)]});
    placed_as_previewed(&mut doc, &json!({"part": part("p30"), "lines": lines}));
    command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": layout["occurrence"],
               "with": bare["component"]}),
    )
    .unwrap_or_else(|e| panic!("replace: {e}"));
    let errors: Vec<Option<String>> = doc
        .timeline()
        .into_iter()
        .filter(|item| matches!(item.entry.def, FeatureDef::EdgeFrame(_)))
        .map(|item| item.error().map(str::to_owned))
        .collect();
    assert_eq!(errors.len(), 2);
    for error in errors {
        assert_eq!(error.as_deref(), Some(LINE_GONE));
    }
}

#[test]
fn lines_inside_a_flexible_component_are_followed_where_it_has_them() {
    let still = json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]);
    let mut doc = design();
    let holder = new_component(&mut doc, "Holder", still.clone());
    let layout = new_component(&mut doc, "Layout", still);
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    activate(&mut doc, &holder["component"]);
    // The layout turns about the holder's origin.
    let joint = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": layout["occurrence"], "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    )
    .unwrap_or_else(|e| panic!("joint: {e}"));
    activate(&mut doc, &json!("C0"));
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": holder["occurrence"]}),
    )
    .unwrap_or_else(|e| panic!("flexible: {e}"));
    let drive = |doc: &mut Document<MockKernel>, turn: &str| {
        command(
            doc,
            json!({"cmd": "drive_joint", "joint": joint["uid"], "occurrence": holder["occurrence"],
                   "values": {"rz": turn}}),
        )
        .unwrap_or_else(|e| panic!("drive: {e}"));
        all_ok(doc);
    };
    drive(&mut doc, "90 deg");
    let at = |id: &Value| id.as_str().unwrap().to_owned();
    let path = format!(
        "{}/{}",
        at(&holder["occurrence"]),
        at(&layout["occurrence"])
    );
    let m = placed_as_previewed(
        &mut doc,
        &json!({"part": part("p30"), "lines": {"occurrence": path, "curves": [line(&s, 6)]}}),
    );
    stand(&doc, &m, &[([0.0, 1000.0, 0.0], 600.0)]);
    drive(&mut doc, "0 deg");
    stand(&doc, &m, &[([1000.0, 0.0, 0.0], 600.0)]);
}
