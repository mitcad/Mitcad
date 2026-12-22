// SPDX-License-Identifier: MIT
//! Profiles along sketch lines as one frame (mitcad#5579) with the mock
//! kernel, built like the report: a 500 x 300 mm rectangle of four lines
//! on XY gets a member on each line. The members are one component
//! (`Frame 1`) and their features one folded timeline group; one
//! `build_edit` with `set` (or on the frame's component) makes every member
//! in another size and of another part, the miters and a T's condition
//! kept, no component or source left over; `build_remove` with `set` takes
//! the frame whole. A single member still takes another part on its own,
//! and members placed along an edge one by one (no frame) keep working.

use std::f64::consts::FRAC_PI_4;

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

/// The report's rectangle: 500 x 300 mm.
const RECTANGLE: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [500.0, 300.0], [0.0, 300.0]];
const SIDES: [(usize, usize); 4] = [(1, 2), (2, 3), (3, 4), (4, 1)];
const LENGTHS: [f64; 4] = [500.0, 300.0, 500.0, 300.0];

/// A T: a line along X from the origin and a stem coming down to it at
/// x 250.
const TEE: [[f64; 2]; 4] = [[0.0, 0.0], [500.0, 0.0], [250.0, 300.0], [250.0, 0.0]];

fn line(sketch: &str, curve: usize) -> Value {
    json!({"sketch": sketch, "curve": format!("c{curve}")})
}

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

/// The report's frame: a member of `component` on each side of the
/// rectangle, mitered. Returns the design and the answer.
fn rectangle(component: &str, config: Option<&str>) -> (Document<MockKernel>, Value) {
    let mut doc = design();
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    let mut part = part(component);
    if let Some(config) = config {
        part["config"] = json!(config);
    }
    let answer = place(
        &mut doc,
        json!({"part": part, "lines": {"curves": [{"sketch": s}]}}),
    );
    all_ok(&doc);
    (doc, answer)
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

fn length(doc: &Document<MockKernel>, member: ComponentUid) -> f64 {
    doc.part_info(member).unwrap().length.unwrap().1
}

/// Where a member's end A is in the design: through the frame's
/// occurrence it is placed in.
fn end_a(doc: &Document<MockKernel>, member: ComponentUid) -> [f64; 3] {
    doc.path_transform(&doc.placed_in_host(member).unwrap())
        .translation
}

fn mitred(doc: &Document<MockKernel>, member: ComponentUid) -> bool {
    let ends = &row(doc, member)["ends"];
    ["a", "b"].iter().all(|end| {
        ends[*end]["angle"]
            .as_f64()
            .is_some_and(|a| (a - FRAC_PI_4).abs() < 1e-9)
    })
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

#[test]
fn a_rectangle_along_sketch_lines_is_one_component_and_one_folded_timeline_group() {
    let (mut doc, answer) = rectangle("p20-rows", None);
    let m = members(&answer);
    assert_eq!(m.len(), 4, "{answer}");
    // One frame, named, with its own component and that component's
    // occurrence in the host.
    let frame = &answer["frame"];
    assert_eq!(frame["name"], "Frame 1", "{answer}");
    assert_eq!(uid(&frame["lead"]), m[0], "{answer}");
    let own = uid(&frame["component"]);
    assert_eq!(doc.assembly().name(own), "Frame 1");
    let o = doc
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.component == own)
        .cloned()
        .expect("the frame's occurrence");
    assert_eq!(json!(o.uid), frame["occurrence"], "{answer}");
    assert!(o.grounded, "the frame stays where the host's origin is");
    assert!(
        o.flexible.as_ref().is_some_and(|f| f.free_parts),
        "flexible with free parts, so that the host's joints place the members in it"
    );
    // Every member is placed in it, and still on its line: centred, mitered
    // at the outer corners, 10 mm past each end of its line.
    for (member, line) in m.iter().zip(LENGTHS) {
        let path = doc.placed_in_host(*member).unwrap();
        assert_eq!(path.len(), 2, "{path:?}");
        assert_eq!(path[0], o.uid);
        assert!((length(&doc, *member) - (line + 20.0)).abs() < 1e-6);
        assert!(mitred(&doc, *member), "{}", row(&doc, *member));
    }
    assert!(
        close(end_a(&doc, m[0]), [-10.0, 0.0, 0.0]),
        "{:?}",
        end_a(&doc, m[0])
    );
    assert!(
        close(end_a(&doc, m[1]), [500.0, -10.0, 0.0]),
        "{:?}",
        end_a(&doc, m[1])
    );
    // The host holds the frame's component only: one row of the tree, not
    // four.
    let in_host: Vec<ComponentUid> = doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| o.parent == ComponentUid::ROOT)
        .map(|o| o.component)
        .collect();
    assert_eq!(in_host, vec![own]);
    // Each member names the lead and its line; the lead keeps the frame.
    for (i, member) in m.iter().enumerate() {
        let r = row(&doc, *member);
        assert_eq!(r["frame"], json!(m[0]), "{r}");
        assert_eq!(r["member"], format!("line.{}", i + 1), "{r}");
        assert_eq!(r["frame_component"], json!(own), "{r}");
        assert_eq!(r["frame_name"], "Frame 1", "{r}");
        assert_eq!(r["frame_kind"], "lines", "{r}");
    }
    let lead = row(&doc, m[0]);
    assert_eq!(lead["framing"]["name"], "Frame 1", "{lead}");
    assert_eq!(lead["framing"]["count"], 4, "{lead}");
    assert!(lead["framing"]["lines"]["curves"].is_array(), "{lead}");
    // One timeline group of every feature the frame made (all but the
    // sketch), named after it and folded.
    let groups = doc.timeline_groups();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].name, "Frame 1");
    assert_eq!(answer["frame"]["group"], "Frame 1", "{answer}");
    assert!(groups[0].folded);
    assert_eq!(groups[0].features.len(), doc.features().count() - 1);
    assert_eq!(groups[0].features.len(), 16, "four features a member");
    let timeline = query(&doc, json!({"query": "timeline"}));
    assert_eq!(timeline["groups"][0]["folded"], true, "{timeline}");
    // The cut list's rows are the frame's.
    let cut_list = query(&doc, json!({"query": "build_cut_list"})).to_string();
    assert!(cut_list.contains("Frame 1"), "{cut_list}");
    // A second frame is Frame 2.
    let s = sketch(&mut doc, &[[0.0, 1000.0], [500.0, 1000.0]], &[(1, 2)]);
    let second = place(
        &mut doc,
        json!({"part": part("p30"), "lines": {"curves": [line(&s, 3)]}}),
    );
    all_ok(&doc);
    assert_eq!(second["frame"]["name"], "Frame 2", "{second}");
    assert_eq!(doc.timeline_groups().len(), 2);
    // The whole placing is one undo step: the frame, its component and
    // its group go.
    assert!(doc.undo().is_some());
    assert!(doc.undo().is_some()); // the second sketch
    assert!(doc.undo().is_some());
    assert!(doc.build_parts_info().is_empty());
    assert!(doc.timeline_groups().is_empty());
    assert!(doc.assembly().component(own).is_none());
}

#[test]
fn one_edit_swaps_every_member_to_another_size_and_another_part() {
    let (mut doc, answer) = rectangle("p20-rows", None);
    let m = members(&answer);
    let own = uid(&answer["frame"]["component"]);
    let components = doc.assembly().components.len();
    // Another size of every member, from any member, one undo step.
    let depth = doc.undo_depth();
    let edited = edit(
        &mut doc,
        json!({"component": m[2], "set": true, "config": "20x40"}),
    );
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(edited["changed"], json!(["frame", "config"]), "{edited}");
    assert_eq!(edited["frame"]["name"], "Frame 1", "{edited}");
    assert_eq!(edited["frame"]["count"], 4, "{edited}");
    for member in &m {
        assert_eq!(row(&doc, *member)["config"], "20x40");
        assert!(mitred(&doc, *member), "{}", row(&doc, *member));
    }
    assert_eq!(doc.assembly().components.len(), components);
    assert_eq!(sources(&doc), vec!["p20-rows".to_owned()]);
    // Another part (as a square tube for a rectangular one): the frame's
    // own component edited, every member made of it, still mitered at the
    // outer corners of its 40 mm section.
    let depth = doc.undo_depth();
    let edited = edit(&mut doc, json!({"component": own, "part": part("tube40")}));
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(edited["changed"], json!(["frame", "part"]), "{edited}");
    for (member, line) in m.iter().zip(LENGTHS) {
        let r = row(&doc, *member);
        assert!(
            r["designation"]
                .as_str()
                .unwrap_or("")
                .starts_with("SHS 40x40x3"),
            "{r}"
        );
        assert!(mitred(&doc, *member), "{r}");
        assert!(
            (length(&doc, *member) - (line + 40.0)).abs() < 1e-6,
            "{} for {line}",
            length(&doc, *member)
        );
        assert_eq!(r["frame"], json!(m[0]), "still the frame's: {r}");
    }
    assert!(
        close(end_a(&doc, m[0]), [-20.0, 0.0, 0.0]),
        "{:?}",
        end_a(&doc, m[0])
    );
    // No component, row or source left over: the old source went with its
    // last member.
    assert_eq!(doc.assembly().components.len(), components);
    assert_eq!(sources(&doc), vec!["tube40".to_owned()]);
    let parts = query(&doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(parts, 4);
    // One undo brings the old part back, in its size.
    assert!(doc.undo().is_some());
    all_ok(&doc);
    for member in &m {
        assert_eq!(row(&doc, *member)["config"], "20x40");
    }
    assert_eq!(sources(&doc), vec!["p20-rows".to_owned()]);
}

#[test]
fn a_t_keeps_its_condition_when_the_frame_swaps_size() {
    let mut doc = design();
    let s = sketch(&mut doc, &TEE, &[(1, 2), (3, 4)]);
    let answer = place(
        &mut doc,
        json!({"part": part("p20-rows"), "lines": {"curves": [line(&s, 5), line(&s, 6)]}}),
    );
    all_ok(&doc);
    let m = members(&answer);
    let (through, stem) = (m[0], m[1]);
    // The stem's end B at the 20x20's near side.
    let stem_end = |doc: &Document<MockKernel>| {
        let t = doc.path_transform(&doc.placed_in_host(stem).unwrap());
        let z = t.apply_vector([0.0, 0.0, 1.0]);
        let l = length(doc, stem);
        t.translation[1] + z[1] * l
    };
    assert!((stem_end(&doc) - 10.0).abs() < 1e-6, "{}", stem_end(&doc));
    edit(
        &mut doc,
        json!({"component": stem, "set": true, "config": "20x40"}),
    );
    all_ok(&doc);
    assert_eq!(row(&doc, through)["config"], "20x40");
    assert_eq!(row(&doc, stem)["config"], "20x40");
    // At the 20x40's near side: 20 from the through member's line.
    assert!((stem_end(&doc) - 20.0).abs() < 1e-6, "{}", stem_end(&doc));
    let ends =
        query(&doc, json!({"query": "build_end_meets", "component": stem}))["ends"].to_string();
    assert!(ends.contains("near_side"), "{ends}");
}

#[test]
fn remove_with_set_takes_the_frame_whole_with_its_component_and_group() {
    let (mut doc, answer) = rectangle("p20-rows", None);
    let m = members(&answer);
    let own = uid(&answer["frame"]["component"]);
    let removed = command(
        &mut doc,
        json!({"cmd": "build_remove", "component": m[1], "set": true}),
    )
    .unwrap_or_else(|e| panic!("remove: {e}"));
    all_ok(&doc);
    assert_eq!(
        removed["removed"]["components"].as_array().unwrap().len(),
        4,
        "{removed}"
    );
    assert!(doc.build_parts_info().is_empty());
    assert!(
        doc.assembly().component(own).is_none(),
        "its component goes"
    );
    assert!(doc.timeline_groups().is_empty(), "its group goes");
    assert_eq!(doc.features().count(), 1, "the sketch stays");
    assert!(sources(&doc).is_empty());
    // Nothing of it is left to draw (mitcad#5893): no occurrence, no
    // component of a member, no body.
    let gone = |doc: &Document<MockKernel>| {
        doc.assembly().occurrences.is_empty()
            && m.iter().all(|c| doc.assembly().component(*c).is_none())
            && doc.bodies().is_empty()
    };
    assert!(gone(&doc), "{:?}", doc.assembly().occurrences);
    // Undo brings back one group and its four members in the frame.
    let restore = |doc: &Document<MockKernel>| {
        all_ok(doc);
        assert_eq!(doc.build_parts_info().len(), 4);
        assert_eq!(doc.timeline_groups().len(), 1);
        assert_eq!(doc.timeline_groups()[0].name, "Frame 1");
        assert_eq!(doc.timeline_groups()[0].features.len(), 16);
        for (i, member) in m.iter().enumerate() {
            let r = row(doc, *member);
            assert_eq!(r["frame"], json!(m[0]), "{r}");
            assert_eq!(r["member"], format!("line.{}", i + 1), "{r}");
            assert_eq!(r["frame_component"], json!(own), "{r}");
            assert_eq!(doc.placed_in_host(*member).unwrap().len(), 2);
        }
        assert!(mitred(doc, m[0]));
    };
    assert!(doc.undo().is_some());
    restore(&doc);
    // Redo takes it whole again.
    assert!(doc.redo().is_some());
    all_ok(&doc);
    assert!(doc.build_parts_info().is_empty());
    assert!(doc.timeline_groups().is_empty());
    assert!(gone(&doc));
    assert!(doc.undo().is_some());
    restore(&doc);
    // From the frame's own component (the Browser's row of the frame, its
    // timeline group's Delete Frame): the same, one undo step.
    let depth = doc.undo_depth();
    let removed = command(
        &mut doc,
        json!({"cmd": "build_remove", "component": own, "set": true}),
    )
    .unwrap_or_else(|e| panic!("remove: {e}"));
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(
        removed["removed"]["components"].as_array().unwrap().len(),
        4,
        "{removed}"
    );
    assert!(doc.build_parts_info().is_empty());
    assert!(doc.timeline_groups().is_empty());
    assert_eq!(doc.features().count(), 1, "the sketch stays");
    assert!(gone(&doc));
    assert!(doc.undo().is_some());
    restore(&doc);
}

#[test]
fn a_single_member_takes_another_part_on_its_own() {
    let (mut doc, answer) = rectangle("p20-rows", None);
    let m = members(&answer);
    let edited = edit(&mut doc, json!({"component": m[0], "part": part("p30")}));
    all_ok(&doc);
    assert!(
        edited["changed"]
            .as_array()
            .unwrap()
            .contains(&json!("part")),
        "{edited}"
    );
    assert!(edited.get("frame").is_none(), "{edited}");
    // The others keep theirs; both sources are used.
    assert_eq!(
        doc.part_info(m[0]).unwrap().meta.section_size(),
        Some([30.0, 30.0])
    );
    assert_eq!(
        doc.part_info(m[1]).unwrap().meta.section_size(),
        Some([20.0, 20.0])
    );
    let mut both = sources(&doc);
    both.sort();
    assert_eq!(both, vec!["p20-rows".to_owned(), "p30".to_owned()]);
    // Still in the frame, still along its line: its mitred end reaches the
    // outer side of its neighbour, still 20 wide, at x = -10.
    assert_eq!(row(&doc, m[0])["frame"], json!(m[0]));
    assert!(
        close(end_a(&doc, m[0]), [-10.0, 0.0, 0.0]),
        "{:?}",
        end_a(&doc, m[0])
    );
    // Another part needs a profile cut to length.
    let e = refused(
        &mut doc,
        json!({"component": m[0], "part": part("plywood")}),
    );
    // Refused in words: as no profile, or (said first) as a panel.
    assert!(
        e.contains("is no profile") || e.contains("is a panel"),
        "{e}"
    );
    assert_eq!(
        doc.part_info(m[0]).unwrap().meta.section_size(),
        Some([30.0, 30.0])
    );
}

#[test]
fn a_frame_edit_is_refused_in_words() {
    let (mut doc, answer) = rectangle("p20-rows", None);
    let m = members(&answer);
    let own = uid(&answer["frame"]["component"]);
    // The frame's members are edited together in their part and size only.
    let e = refused(
        &mut doc,
        json!({"component": m[0], "set": true, "rotate": "90 deg"}),
    );
    assert!(e.contains("edit `rotate` on one member"), "{e}");
    let e = refused(&mut doc, json!({"component": own}));
    assert!(e.contains("name the part"), "{e}");
    let e = refused(&mut doc, json!({"component": own, "part": part("plywood")}));
    assert!(e.contains("is no profile cut to length"), "{e}");
    // A row one source lacks refuses the whole edit: nothing changed.
    let depth = doc.undo_depth();
    let before: Vec<Value> = m
        .iter()
        .map(|member| row(&doc, *member)["config"].clone())
        .collect();
    let e = refused(&mut doc, json!({"component": own, "config": "50x50"}));
    assert!(e.contains("has no configuration 50x50"), "{e}");
    assert_eq!(doc.undo_depth(), depth);
    for (member, config) in m.iter().zip(&before) {
        assert_eq!(&row(&doc, *member)["config"], config);
        assert_eq!(
            doc.part_info(*member).unwrap().meta.section_size(),
            Some([20.0, 20.0])
        );
    }
    // A timber frame's `frame` is not for it.
    let e = refused(
        &mut doc,
        json!({"component": m[0], "frame": {"spacing": "400 mm"}}),
    );
    assert!(e.contains("frame along sketch lines"), "{e}");
}

#[test]
fn members_placed_along_lines_one_by_one_keep_working_alone() {
    let mut doc = design();
    let s = sketch(&mut doc, &RECTANGLE, &SIDES);
    // A member along a line placed on its own: no frame, flat in the host.
    let single = place(
        &mut doc,
        json!({"part": part("p20-rows"), "along": {"edge": line(&s, 5)}}),
    );
    all_ok(&doc);
    let c = component(&single);
    assert!(single.get("frame").is_none(), "{single}");
    assert_eq!(doc.placed_in_host(c).unwrap().len(), 1);
    assert!(doc.timeline_groups().is_empty());
    // Its size and part change alone.
    edit(&mut doc, json!({"component": c, "config": "20x40"}));
    all_ok(&doc);
    assert_eq!(row(&doc, c)["config"], "20x40");
    edit(&mut doc, json!({"component": c, "part": part("p30")}));
    all_ok(&doc);
    assert_eq!(sources(&doc), vec!["p30".to_owned()]);
    // `set` is for a frame along sketch lines.
    let e = refused(
        &mut doc,
        json!({"component": c, "set": true, "config": "20x20"}),
    );
    assert!(e.contains("is in no frame along sketch lines"), "{e}");
}
