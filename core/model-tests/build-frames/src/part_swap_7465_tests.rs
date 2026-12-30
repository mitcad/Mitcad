// SPDX-License-Identifier: MIT
//! Placed profiles made from another library part in their places
//! (mitcad#7465, `build_edit` with `part` and `components`), with the mock
//! kernel:
//!
//! - a frame of twelve profiles driven by three parameters, all of another
//!   section in one undo step: the same components and joints, every
//!   profile seated for the new section, the lists the new part's, and each
//!   parameter still driving it;
//! - every kind of placement alone: lying, on a side, on an end, at a
//!   corner, by two points, in parallel, in a spacing set, along a line;
//! - what named the old section's faces and frames follows by what they
//!   are, and what has no counterpart is listed;
//! - a connector, a panel and a mounted component on the profiles;
//! - what is refused changes nothing;
//! - the cut list goes by the derived part's source, whoever changed it,
//!   and says what it leaves out.
//!
//! The profiles are 30, 20 and 40 mm wide, so that their halves are 15, 10
//! and 20.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::internal::build::moved_box;
use mitcad_model::kernel::{BoundingBox, Plane};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

use crate::mount_component_4345_tests::{mount_fields, setup as bracket_and_profile};

/// The least and the most along x, y and z.
type Box3 = [[f64; 2]; 3];

fn run(doc: &mut Document<MockKernel>, what: Value) -> Value {
    command(doc, what.clone()).unwrap_or_else(|e| panic!("{what}: {e}"))
}

/// `build_edit` of components to another part.
fn swap(doc: &mut Document<MockKernel>, components: &[ComponentUid], to: &str) -> Value {
    run(
        doc,
        json!({"cmd": "build_edit", "components": components, "part": part(to)}),
    )
}

/// A component's body box in the design.
fn world_box(doc: &Document<MockKernel>, c: ComponentUid) -> BoundingBox {
    let path = doc.placed_in_host(c).unwrap();
    moved_box(&doc.part_bounds(c).unwrap(), &doc.path_transform(&path))
}

fn assert_box(doc: &Document<MockKernel>, c: ComponentUid, wanted: Box3, what: &str) {
    let b = world_box(doc, c);
    for (axis, [low, high]) in wanted.into_iter().enumerate() {
        assert!(
            (b.min[axis] - low).abs() < 1e-6 && (b.max[axis] - high).abs() < 1e-6,
            "{what}, axis {axis}: {b:?}, wanted {low} to {high}"
        );
    }
}

fn joint_of(doc: &Document<MockKernel>, c: ComponentUid) -> Option<FeatureUid> {
    doc.part_info(c).unwrap().record.joint
}

fn cut_list(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "build_cut_list"}))
}

/// The part numbers of the cut list's rows.
fn numbers(list: &Value) -> BTreeSet<String> {
    list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["part_number"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// `at` on a mount frame of a placed part, with `more` merged in.
fn on(doc: &Document<MockKernel>, target: &Value, frame: &str, more: Value) -> Value {
    let tp = derived(doc, component(target));
    let mut at = json!({"occurrence": target["occurrence"],
                        "geometry": {"mount": format!("{tp}:mount({frame})")}});
    for (key, value) in more.as_object().unwrap() {
        at[key] = value.clone();
    }
    at
}

// A frame driven by parameters.

/// The frame's posts at the corners of a rectangle `frame_w` x `frame_d`,
/// `frame_h` high, and eight rungs between them, flush with the posts' ends
/// and bound to the next post.
fn frame() -> (Document<MockKernel>, Vec<ComponentUid>) {
    let mut doc = design();
    for (name, value) in [
        ("frame_w", "600 mm"),
        ("frame_d", "400 mm"),
        ("frame_h", "1000 mm"),
    ] {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value}),
        );
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let named = |name: &str| ValueInput::Name(name.to_owned());
    doc.add_rectangle(sketch, [0.0, 0.0], &named("frame_w"), &named("frame_d"))
        .unwrap();
    let corner = |doc: &Document<MockKernel>, at: [f64; 2]| -> Value {
        let points = &doc.sketch_output(sketch).unwrap().solved.points;
        let (uid, _) = points
            .iter()
            .find(|(_, p)| (p[0] - at[0]).abs() < 1e-6 && (p[1] - at[1]).abs() < 1e-6)
            .unwrap_or_else(|| panic!("no corner at {at:?}: {points:?}"));
        json!({"sketch": sketch, "point": format!("p{}", uid.0)})
    };
    let mut parts = Vec::new();
    for at in [[0.0, 0.0], [600.0, 0.0], [600.0, 400.0], [0.0, 400.0]] {
        let geometry = corner(&doc, at);
        parts.push(place(
            &mut doc,
            json!({"part": part("p30"), "at": {"geometry": geometry}, "length": "frame_h"}),
        ));
    }
    for end in ["a", "b"] {
        for (from, to, axis) in [(0, 1, "x"), (3, 2, "x"), (0, 3, "y"), (1, 2, "y")] {
            let at = on(
                &doc,
                &parts[from],
                &format!("slot_{axis}+_1"),
                json!({"from": end, "offset": 0}),
            );
            let bind = on(&doc, &parts[to], &format!("slot_{axis}-_1"), json!({}));
            parts.push(place(
                &mut doc,
                json!({"part": {"source": "S1"}, "at": at, "length": {"bind": bind}}),
            ));
        }
    }
    all_ok(&doc);
    let components = parts.iter().map(component).collect();
    (doc, components)
}

/// Where the frame's parts are, in their order, for a section `2 * h` wide.
fn frame_boxes(h: f64, [w, d, height]: [f64; 3]) -> Vec<Box3> {
    let mut out: Vec<Box3> = [[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]]
        .into_iter()
        .map(|[x, y]| [[x - h, x + h], [y - h, y + h], [0.0, height]])
        .collect();
    for z in [[0.0, 2.0 * h], [height - 2.0 * h, height]] {
        out.push([[h, w - h], [-h, h], z]);
        out.push([[h, w - h], [d - h, d + h], z]);
        out.push([[-h, h], [h, d - h], z]);
        out.push([[w - h, w + h], [h, d - h], z]);
    }
    out
}

fn assert_frame(
    doc: &Document<MockKernel>,
    parts: &[ComponentUid],
    h: f64,
    size: [f64; 3],
    what: &str,
) {
    all_ok(doc);
    for (i, (c, wanted)) in parts.iter().zip(frame_boxes(h, size)).enumerate() {
        assert_box(doc, *c, wanted, &format!("{what}, part {i}"));
    }
}

#[test]
fn a_frame_of_twelve_takes_another_section_in_one_step_and_keeps_its_parameters() {
    let (mut doc, parts) = frame();
    let size = [600.0, 400.0, 1000.0];
    assert_frame(&doc, &parts, 15.0, size, "as placed");
    let places = |doc: &Document<MockKernel>| -> Vec<_> {
        parts
            .iter()
            .map(|c| {
                let occurrences: Vec<_> =
                    doc.assembly().occurrences_of(*c).map(|o| o.uid).collect();
                let record = doc.part_info(*c).unwrap().record;
                (
                    occurrences,
                    record.part,
                    record.joint,
                    record.bound,
                    record.from,
                )
            })
            .collect()
    };
    let before = places(&doc);
    let depth = doc.undo_depth();

    let answer = swap(&mut doc, &parts, "p20");
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(answer["unmatched"], json!([]), "{answer}");
    assert_eq!(answer["warnings"], json!([]), "{answer}");
    let listed = answer["components"].as_array().unwrap();
    assert_eq!(listed.len(), 12, "{answer}");
    for entry in listed {
        assert_eq!(entry["changed"], json!(["part"]), "{answer}");
        assert_eq!(entry["warnings"], json!([]), "{answer}");
        // The automatic name goes with the designation.
        let name = entry["name"].as_str().unwrap();
        assert!(name.starts_with("Profile 20x20 I5"), "{name}");
    }
    // The same places, parts, joints and lengths, for the new section.
    assert_eq!(places(&doc), before);
    assert_frame(&doc, &parts, 10.0, size, "of the 20 mm profile");

    // The lists at once: nothing of the old part, nothing left out.
    let list = cut_list(&doc);
    assert_eq!(numbers(&list), BTreeSet::from(["P20_N5_I".to_owned()]));
    assert_eq!(list["left_out"], json!([]), "{list}");
    let rows = list["rows"].as_array().unwrap();
    let mut lengths: Vec<(i64, u64)> = rows
        .iter()
        .map(|r| {
            assert_eq!(r["supplier"], "Test supplier", "{r}");
            #[allow(clippy::cast_possible_truncation)]
            let length = r["length"].as_f64().unwrap().round() as i64;
            (length, r["quantity"].as_u64().unwrap())
        })
        .collect();
    lengths.sort_unstable();
    assert_eq!(lengths, vec![(380, 4), (580, 4), (1000, 4)], "{list}");

    // Each parameter still drives it.
    let mut now = size;
    for (i, (name, value)) in [("frame_w", 700.0), ("frame_d", 500.0), ("frame_h", 1200.0)]
        .into_iter()
        .enumerate()
    {
        run(
            &mut doc,
            json!({"cmd": "set_parameter", "name": name, "value": value}),
        );
        now[i] = value;
        assert_frame(&doc, &parts, 10.0, now, name);
    }
    for _ in 0..3 {
        assert!(doc.undo().is_some());
    }
    assert!(doc.undo().is_some());
    assert_frame(&doc, &parts, 15.0, size, "undone");
    assert_eq!(
        numbers(&cut_list(&doc)),
        BTreeSet::from(["P30_N8_B".to_owned()])
    );
    assert!(doc.redo().is_some());
    assert_frame(&doc, &parts, 10.0, size, "redone");
}

#[test]
fn the_order_the_components_are_named_in_makes_no_difference() {
    let results: Vec<(Vec<Value>, Value)> = [false, true]
        .into_iter()
        .map(|turned| {
            let (mut doc, mut parts) = frame();
            if turned {
                parts.reverse();
            }
            let answer = swap(&mut doc, &parts, "p40");
            if turned {
                parts.reverse();
            }
            assert_frame(
                &doc,
                &parts,
                20.0,
                [600.0, 400.0, 1000.0],
                "named in any order",
            );
            let names = parts
                .iter()
                .map(|c| json!([c, doc.assembly().name(*c)]))
                .collect();
            (names, answer)
        })
        .collect();
    assert_eq!(results[0], results[1]);
}

// Each kind of placement alone.

/// A standing 30 mm profile 1000 long on the origin.
fn target(doc: &mut Document<MockKernel>) -> Value {
    first(doc, "p30", [0.0; 3], 1000.0)
}

/// `member` before the change, after `changed` took the 40 mm profile, and
/// before again once it is undone.
fn seated(
    doc: &mut Document<MockKernel>,
    changed: &[&Value],
    member: &Value,
    before: Box3,
    after: Box3,
    what: &str,
) {
    all_ok(doc);
    let c = component(member);
    assert_box(doc, c, before, &format!("{what}, before"));
    let components: Vec<ComponentUid> = changed.iter().map(|v| component(v)).collect();
    let answer = swap(doc, &components, "p40");
    all_ok(doc);
    assert_eq!(answer["unmatched"], json!([]), "{what}: {answer}");
    assert_box(doc, c, after, &format!("{what}, after"));
    assert!(doc.undo().is_some());
    all_ok(doc);
    assert_box(doc, c, before, &format!("{what}, undone"));
}

const WIDE: [f64; 2] = [-15.0, 15.0];
const WIDER: [f64; 2] = [-20.0, 20.0];

#[test]
fn a_lying_profile_rests_on_its_plane_again() {
    for at in [
        json!({"point": [0, 0, 0], "direction": [1, 0, 0]}),
        json!({"geometry": "xy", "point": [0, 0, 0], "direction": [1, 0, 0]}),
    ] {
        let mut doc = design();
        let member = place(
            &mut doc,
            json!({"part": part("p30"), "at": at, "length": 200}),
        );
        seated(
            &mut doc,
            &[&member],
            &member,
            [[0.0, 200.0], WIDE, [0.0, 30.0]],
            [[0.0, 200.0], WIDER, [0.0, 40.0]],
            &at.to_string(),
        );
    }
}

#[test]
fn a_profile_on_a_side_keeps_its_offset_from_what_it_is_placed_from() {
    for (from, before, after) in [
        ("a", [0.0, 30.0], [0.0, 40.0]),
        ("b", [970.0, 1000.0], [960.0, 1000.0]),
        ("middle", [485.0, 515.0], [480.0, 520.0]),
    ] {
        let mut doc = design();
        let t = target(&mut doc);
        let at = on(&doc, &t, "slot_x+_1", json!({"from": from, "offset": 0}));
        let m = place(
            &mut doc,
            json!({"part": {"source": "S1"}, "at": at, "length": 200}),
        );
        let was = [[15.0, 215.0], WIDE, before];
        // Both, the one on the side alone, and the one it stands on alone.
        seated(
            &mut doc,
            &[&t, &m],
            &m,
            was,
            [[20.0, 220.0], WIDER, after],
            from,
        );
        seated(
            &mut doc,
            &[&m],
            &m,
            was,
            [[15.0, 215.0], WIDER, after],
            from,
        );
        seated(
            &mut doc,
            &[&t],
            &m,
            was,
            [[20.0, 220.0], WIDE, before],
            from,
        );
    }
}

#[test]
fn a_profile_on_an_end_stays_on_it_straight_and_at_a_corner() {
    let end = |direction: Value, mitre: Value| {
        let mut doc = design();
        let t = target(&mut doc);
        let at = on(&doc, &t, "end_b", json!({"direction": direction}));
        let mut fields = json!({"part": {"source": "S1"}, "at": at, "length": 200});
        if !mitre.is_null() {
            fields["mitre"] = mitre;
        }
        let m = place(&mut doc, fields);
        (doc, t, m)
    };
    let (mut doc, t, m) = end(json!([0, 0, 1]), Value::Null);
    let z = [1000.0, 1200.0];
    seated(
        &mut doc,
        &[&t, &m],
        &m,
        [WIDE, WIDE, z],
        [WIDER, WIDER, z],
        "straight",
    );

    // A corner lies on the end's face, flush with the outer side.
    let (mut doc, t, m) = end(json!([1, 0, 0]), Value::Null);
    let was = [[-15.0, 185.0], WIDE, [1000.0, 1030.0]];
    let z = [1000.0, 1040.0];
    seated(
        &mut doc,
        &[&t, &m],
        &m,
        was,
        [[-20.0, 180.0], WIDER, z],
        "corner",
    );
    seated(
        &mut doc,
        &[&m],
        &m,
        was,
        [[-15.0, 185.0], WIDER, z],
        "corner alone",
    );

    // Mitered: the outer corners meet.
    let (mut doc, t, m) = end(json!([1, 0, 0]), json!({"cut": "shared"}));
    all_ok(&doc);
    let start = |doc: &Document<MockKernel>| placed(doc, occurrence(&m)).translation;
    assert!(close(start(&doc), [-15.0, 0.0, 985.0]), "{:?}", start(&doc));
    swap(&mut doc, &[component(&t), component(&m)], "p40");
    all_ok(&doc);
    assert!(close(start(&doc), [-20.0, 0.0, 980.0]), "{:?}", start(&doc));
}

#[test]
fn members_by_two_points_in_parallel_and_along_a_line_keep_their_places() {
    // Between two posts 500 apart: butts both, centered on its points.
    let mut doc = design();
    let t = target(&mut doc);
    let other = first(&mut doc, "p30", [500.0, 0.0, 0.0], 1000.0);
    let m = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": {"point": [0, 0, 500]},
               "to": {"point": [500, 0, 500]}, "lie": "flat"}),
    );
    let was = [[15.0, 485.0], WIDE, [485.0, 515.0]];
    // All of them, the posts alone, and the member alone: it is as long as
    // what is left between the posts.
    seated(
        &mut doc,
        &[&t, &other, &m],
        &m,
        was,
        [[20.0, 480.0], WIDER, [480.0, 520.0]],
        "by two points",
    );
    seated(
        &mut doc,
        &[&t, &other],
        &m,
        was,
        [[20.0, 480.0], WIDE, [485.0, 515.0]],
        "by two points, the posts alone",
    );
    seated(
        &mut doc,
        &[&m],
        &m,
        was,
        [[15.0, 485.0], WIDER, [480.0, 520.0]],
        "by two points, the member alone",
    );
    // A length typed since stays the one it is.
    run(
        &mut doc,
        json!({"cmd": "build_edit", "component": m["component"], "length": 300}),
    );
    seated(
        &mut doc,
        &[&t, &other, &m],
        &m,
        [[15.0, 315.0], WIDE, [485.0, 515.0]],
        [[20.0, 320.0], WIDER, [480.0, 520.0]],
        "by two points, its length typed",
    );

    // Along the post, against its side.
    let mut doc = design();
    let t = target(&mut doc);
    let at = on(
        &doc,
        &t,
        "slot_x+_1",
        json!({"place": "parallel", "offset": 0}),
    );
    let m = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": at, "length": 500}),
    );
    seated(
        &mut doc,
        &[&t, &m],
        &m,
        [[15.0, 45.0], WIDE, [0.0, 500.0]],
        [[20.0, 60.0], WIDER, [0.0, 500.0]],
        "in parallel",
    );

    // Above a sketch line: it rests on the sketch's plane.
    let mut doc = design();
    let sketch = run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [500, 0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}}),
    );
    let sketch = [&sketch["uid"], &sketch["feature"]]
        .into_iter()
        .find_map(Value::as_str)
        .unwrap()
        .to_owned();
    let m = place(
        &mut doc,
        json!({"part": part("p30"),
               "along": {"edge": {"sketch": sketch, "curve": "c3"}, "align": "above"}}),
    );
    seated(
        &mut doc,
        &[&m],
        &m,
        [[0.0, 500.0], WIDE, [0.0, 30.0]],
        [[0.0, 500.0], WIDER, [0.0, 40.0]],
        "along a line",
    );
}

/// A 30 mm profile 1000 long lying along x, its slot `slot_y+_1` up.
fn beam(doc: &mut Document<MockKernel>) -> Value {
    place(
        doc,
        json!({"part": part("p30"), "length": 1000,
               "at": {"point": [0, 0, 0], "direction": [1, 0, 0]}}),
    )
}

#[test]
fn a_member_by_two_points_goes_with_what_it_lies_on_and_runs_between() {
    // Lying across a beam: on its top again, whichever of them changes.
    let mut doc = design();
    let b = beam(&mut doc);
    let at = on(&doc, &b, "slot_y+_1", json!({"point": [500, -200, 30]}));
    let m = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": at,
               "to": {"point": [500, 200, 30]}, "lie": "flat"}),
    );
    let y = [-200.0, 200.0];
    let was = [[485.0, 515.0], y, [30.0, 60.0]];
    seated(
        &mut doc,
        &[&b, &m],
        &m,
        was,
        [[480.0, 520.0], y, [40.0, 80.0]],
        "across a beam",
    );
    seated(
        &mut doc,
        &[&b],
        &m,
        was,
        [[485.0, 515.0], y, [40.0, 70.0]],
        "across a beam that changes alone",
    );

    // Between the first two of a set of posts, which is laid out again:
    // the first stays flush with the beam's end.
    let mut doc = design();
    let b = beam(&mut doc);
    let at = on(&doc, &b, "slot_y+_1", json!({}));
    let posts = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": at, "length": 200,
               "spacing": {"mode": "centre", "distance": 300}}),
    );
    let m = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": {"point": [15, 0, 130]},
               "to": {"point": [315, 0, 130]}, "lie": "flat"}),
    );
    seated(
        &mut doc,
        &[&b, &posts, &m],
        &m,
        [[30.0, 300.0], WIDE, [115.0, 145.0]],
        [[40.0, 300.0], WIDER, [110.0, 150.0]],
        "between a set's posts",
    );
}

#[test]
fn a_spacing_set_changes_whole_and_is_laid_out_again() {
    let mut doc = design();
    let t = target(&mut doc);
    let at = on(&doc, &t, "slot_x+_1", json!({}));
    let set = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": at, "length": 200,
               "spacing": {"mode": "centre", "distance": 300}}),
    );
    all_ok(&doc);
    let members: Vec<ComponentUid> = set["set"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(members.len(), 5, "{set}");
    // One member named: all of them, and it says so.
    let answer = swap(&mut doc, &members[1..2], "p40");
    all_ok(&doc);
    assert_eq!(
        answer["components"].as_array().unwrap().len(),
        5,
        "{answer}"
    );
    assert!(
        answer["warnings"].to_string().contains("spacing set"),
        "{answer}"
    );
    // The first flush with end A, the last with end B, as they were.
    let x = [15.0, 215.0];
    assert_box(&doc, members[0], [x, WIDER, [0.0, 40.0]], "the first");
    assert_box(&doc, members[4], [x, WIDER, [960.0, 1000.0]], "the last");
}

// What is on the profiles, and what named their geometry.

/// The test library with one more 40 mm profile of system B8, whose section
/// is drawn with other curves (`c5` to `c8`): none of its faces has the
/// name of one of the 30 mm profile's.
fn library_with_other_faces() -> Arc<TestLibrary> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "L", "expression": "1000 mm"}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [-20, -20]},
            {"id": "p2", "type": "point", "at": [20, -20]},
            {"id": "p3", "type": "point", "at": [20, 20]},
            {"id": "p4", "type": "point", "at": [-20, 20]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]}}),
    );
    let sketch: FeatureUid = "F1".parse().unwrap();
    let region = doc.sketch_output(sketch).unwrap().regions[0].key.clone();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": "L"}, "operation": "new_body"}}),
    );
    fixed_frame(
        &mut doc,
        "end_a",
        [0.0; 3],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
    );
    run(
        &mut doc,
        json!({"cmd": "add_feature", "name": "mount:end_b", "def": {"type": "joint_origin",
               "geometry": {"body": "F2.b0", "face": format!("F2:end({region})")}}}),
    );
    for (side, z) in [
        ("x+", [1.0, 0.0, 0.0]),
        ("x-", [-1.0, 0.0, 0.0]),
        ("y+", [0.0, 1.0, 0.0]),
        ("y-", [0.0, -1.0, 0.0]),
    ] {
        let origin = z.map(|v: f64| v * 20.0);
        fixed_frame(
            &mut doc,
            &format!("slot_{side}_1"),
            origin,
            z,
            [0.0, 0.0, 1.0],
        );
    }
    doc.recompute();
    let mut parts = TestLibrary::new().parts.clone();
    parts.insert(
        ("q40".to_owned(), V1.to_owned()),
        Part {
            text: doc.to_json(),
            build: Some(profile_build("B", 8.0, 40.0, &ALL_SIDES)),
            part_number: "Q40".to_owned(),
            name: "Profile 40x40 B8".to_owned(),
            designation: "Profile 40x40 B8 L={L}".to_owned(),
        },
    );
    Arc::new(TestLibrary { parts })
}

fn design_with_other_faces() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library_with_other_faces()));
    doc
}

/// The library's name of the side on curve `c<i>`, with the curves before
/// and after it round the section: `c1` to `c4` the 30 mm profile's, `c5` to
/// `c8` the 40 mm one's with other faces.
fn side_face(i: usize) -> String {
    let first = if i <= 4 { 1 } else { 5 };
    let round = |by: usize| first + (i - first + by) % 4;
    format!("F2:side(c{i}[c{},c{}])", round(3), round(1))
}

/// The planes of a placed profile's sides, of the 30 mm one (`c1` to `c4`)
/// and of the 40 mm one with other faces (`c5` to `c8`).
fn give_planes(doc: &Document<MockKernel>, part: FeatureUid) {
    let kernel = doc.kernel();
    kernel.measures_selections.set(true);
    let normals = [
        [0.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
    ];
    for i in 0..8 {
        let normal: [f64; 3] = normals[i % 4];
        let half = if i < 4 { 15.0 } else { 20.0 };
        let face = side_face(i + 1);
        let origin = normal.map(|n| n * half);
        kernel.surfaces.borrow_mut().insert(
            format!("{part}:part({face})"),
            SurfaceGeometry::Plane { origin, normal },
        );
        kernel
            .side_planes
            .borrow_mut()
            .insert(face, Plane { origin, normal });
    }
}

fn definition(doc: &Document<MockKernel>, feature: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": feature}))["def"].clone()
}

#[test]
fn what_named_a_side_s_face_names_the_new_part_s_face_of_that_side() {
    let mut doc = design_with_other_faces();
    let t = target(&mut doc);
    let other = first(&mut doc, "p30", [500.0, 0.0, 0.0], 1000.0);
    let (tp, op) = (
        derived(&doc, component(&t)),
        derived(&doc, component(&other)),
    );
    give_planes(&doc, tp);
    give_planes(&doc, op);
    let face = |part: FeatureUid, curve: usize| json!({"body": format!("{part}.b0"), "face": format!("{part}:part({})", side_face(curve))});
    // A length to the other post's face, a sketch and a hole on this one's.
    let at = on(&doc, &t, "slot_x+_1", json!({"from": "a", "offset": 0}));
    let rung = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": at,
               "length": {"mode": "to_face",
                          "face": {"occurrence": other["occurrence"], "geometry": face(op, 4)}}}),
    );
    let mut added = Vec::new();
    for def in [
        json!({"type": "sketch", "plane": face(tp, 2), "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [5, 0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}),
        json!({"type": "hole", "placement": {"type": "plane", "plane": face(tp, 2),
                                             "points": [[15, 0, 500]]},
               "diameter": 5, "extent": {"type": "distance", "depth": 4}}),
    ] {
        let made = run(
            &mut doc,
            json!({"cmd": "add_feature", "component": t["component"], "def": def}),
        );
        let uid = [&made["uid"], &made["feature"]]
            .into_iter()
            .find_map(Value::as_str)
            .unwrap();
        added.push(uid.parse::<FeatureUid>().unwrap());
    }
    all_ok(&doc);
    let length =
        |doc: &Document<MockKernel>| doc.part_info(component(&rung)).unwrap().length.unwrap().1;
    assert!((length(&doc) - 470.0).abs() < 1e-6, "{}", length(&doc));

    let all = [&t, &other, &rung].map(component);
    let answer = swap(&mut doc, &all, "q40");
    all_ok(&doc);
    assert_eq!(answer["unmatched"], json!([]), "{answer}");
    // Between the new sides, on the new faces of the sides they were on.
    assert!((length(&doc) - 460.0).abs() < 1e-6, "{}", length(&doc));
    let bound = doc.part_info(component(&rung)).unwrap().record.bound[0];
    assert_eq!(
        definition(&doc, bound)["to"]["geometry"]["face"],
        face(op, 8)["face"]
    );
    let sketch = definition(&doc, added[0]);
    assert_eq!(sketch["plane"]["face"], face(tp, 6)["face"], "{sketch}");
    let frame = doc.sketch_output(added[0]).unwrap().frame;
    assert!((frame.origin[0] - 20.0).abs() < 1e-6, "{frame:?}");
    let hole = definition(&doc, added[1]);
    assert_eq!(
        hole["placement"]["plane"]["face"],
        face(tp, 6)["face"],
        "{hole}"
    );
}

#[test]
fn a_side_the_new_part_does_not_have_is_listed_and_nothing_else_moves_there() {
    let mut doc = design();
    let t = target(&mut doc);
    let mut rungs = Vec::new();
    for side in ["x+", "y+"] {
        let at = on(&doc, &t, &format!("slot_{side}_1"), json!({"offset": 100}));
        rungs.push(place(
            &mut doc,
            json!({"part": {"source": "S1"}, "at": at, "length": 200}),
        ));
    }
    all_ok(&doc);
    // Slots on its x sides only.
    let answer = swap(&mut doc, &[component(&t)], "p30-2n");
    let lost: BTreeSet<String> = answer["unmatched"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| {
            assert!(!u["reason"].as_str().unwrap().is_empty(), "{answer}");
            assert!(!u["field"].as_str().unwrap().is_empty(), "{answer}");
            u["feature"].as_str().unwrap().to_owned()
        })
        .collect();
    let joint = joint_of(&doc, component(&rungs[1])).unwrap();
    assert_eq!(lost, BTreeSet::from([joint.to_string()]), "{answer}");
    // Its joint waits for other geometry and still names what it stood on.
    assert!(
        definition(&doc, joint).to_string().contains("slot_y+_1"),
        "{}",
        definition(&doc, joint)
    );
    assert!(doc.feature_result(joint).unwrap().status.error().is_some());
    let x = [[15.0, 215.0], WIDE, [100.0, 130.0]];
    assert_box(&doc, component(&rungs[0]), x, "the one with a slot");
}

#[test]
fn a_connector_follows_the_corner_or_stays_and_says_that_it_does_not_fit() {
    let mut doc = design_with_other_faces();
    let t = target(&mut doc);
    let at = on(&doc, &t, "slot_x+_1", json!({"from": "a", "offset": 0}));
    let rung = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": at, "length": 400}),
    );
    let junctions = doc.build_junctions(None);
    assert_eq!(junctions.len(), 1, "{junctions:?}");
    let connector = component(&run(
        &mut doc,
        json!({"cmd": "build_connect", "junction": junctions[0].id, "part": part("bracket30")}),
    ));
    all_ok(&doc);
    // In the inner corner, against both: 40 along each, 20 across.
    let corner = |half: f64| {
        [
            [half, half + 40.0],
            [-10.0, 10.0],
            [2.0 * half, 2.0 * half + 40.0],
        ]
    };
    assert_box(&doc, connector, corner(15.0), "the bracket");
    let both = [component(&t), component(&rung)];
    // Of the same system, wider: into the new corner.
    let answer = swap(&mut doc, &both, "q40");
    all_ok(&doc);
    assert_eq!(answer["warnings"], json!([]), "{answer}");
    assert_box(
        &doc,
        connector,
        corner(20.0),
        "the bracket on the wider profiles",
    );
    assert!(doc.undo().is_some());
    // Of another system: it stays, and is named with both systems.
    let answer = swap(&mut doc, &both, "p20");
    let said = answer["warnings"].to_string();
    for word in ["Bracket 30 B8", "does not fit", "B8", "I5"] {
        assert!(said.contains(word), "{word}: {said}");
    }
}

#[test]
fn a_panel_fills_the_frame_s_new_opening() {
    let mut doc = design_with_other_faces();
    // Two along X, 300 apart, and two standing beside their ends.
    let mut parts = Vec::new();
    for z in [0, 300] {
        parts.push(place(
            &mut doc,
            json!({"part": part("p30"), "at": {"geometry": "yz", "point": [0, 0, z]}, "length": 400}),
        ));
    }
    for x in [-15.0, 415.0] {
        parts.push(first(&mut doc, "p30", [x, 0.0, 0.0], 300.0));
    }
    let at = on(&doc, &parts[0], "slot_x-_1", json!({"point": [200, 0, 15]}));
    let panel = component(&run(
        &mut doc,
        json!({"cmd": "build_panel", "part": part("panel"), "at": at}),
    ));
    all_ok(&doc);
    let size = |doc: &Document<MockKernel>| {
        let info = doc.part_info(panel).unwrap();
        let values = mitcad_model::internal::build::part_values(
            info.def.as_ref().unwrap(),
            doc.parameters(),
        );
        [values["W"], values["H"]]
    };
    // 8.5 into each slot of an opening of 400 x 270.
    let near = |a: [f64; 2], b: [f64; 2]| (0..2).all(|i| (a[i] - b[i]).abs() < 1e-6);
    assert!(near(size(&doc), [417.0, 287.0]), "{:?}", size(&doc));
    let across = |doc: &Document<MockKernel>| {
        let b = world_box(doc, panel);
        [b.min[0], b.max[0], b.min[2], b.max[2]]
    };
    let same = |a: [f64; 4], b: [f64; 4]| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-6);
    assert!(
        same(across(&doc), [-8.5, 408.5, 6.5, 293.5]),
        "{:?}",
        across(&doc)
    );
    // Wider ones, their axes where they were: an opening of 390 x 260.
    let all: Vec<ComponentUid> = parts.iter().map(component).collect();
    let answer = swap(&mut doc, &all, "q40");
    all_ok(&doc);
    assert_eq!(answer["unmatched"], json!([]), "{answer}");
    assert!(near(size(&doc), [407.0, 277.0]), "{:?}", size(&doc));
    assert!(
        same(across(&doc), [-3.5, 403.5, 11.5, 288.5]),
        "{:?}",
        across(&doc)
    );
}

#[test]
fn a_mounted_component_and_its_holes_go_to_the_new_side() {
    let (mut doc, profile, bracket) = bracket_and_profile(5.5);
    let mounted = run(&mut doc, mount_fields(&profile, bracket, 100.0, json!({})));
    all_ok(&doc);
    let points: Vec<FeatureUid> = mounted["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().parse().unwrap())
        .collect();
    let on_side = |doc: &Document<MockKernel>, half: f64| {
        for p in &points {
            let Some(mitcad_model::datum::Datum::Point(point)) = doc.datum(*p) else {
                panic!("{p} is no point");
            };
            // On the side, 100 mm from end A and 8 or 32 into the bracket.
            let [x, _, z] = point.point;
            assert!((x - half).abs() < 1e-6, "{p}: {:?}", point.point);
            assert!(
                [108.0, 132.0].iter().any(|at| (z - at).abs() < 1e-6),
                "{p}: {:?}",
                point.point
            );
        }
    };
    on_side(&doc, 20.0);
    let adds = |doc: &Document<MockKernel>| {
        let record = doc.assembly().component(bracket).unwrap().build.clone();
        record.unwrap().adds
    };
    let before = adds(&doc);
    let answer = swap(&mut doc, &[component(&profile)], "p30");
    all_ok(&doc);
    assert_eq!(answer["unmatched"], json!([]), "{answer}");
    on_side(&doc, 15.0);
    // The same holes and points.
    assert_eq!(adds(&doc), before);
}

#[test]
fn what_no_other_part_can_be_given_is_refused_in_words_with_nothing_changed() {
    let mut doc = design();
    let t = target(&mut doc);
    let at = on(&doc, &t, "end_b", json!({}));
    let cap = place(&mut doc, json!({"part": part("cap30"), "at": at}));
    run(
        &mut doc,
        json!({"cmd": "build_frame", "kind": "wall", "part": part("rows98"), "start": [0, 2000, 0],
               "end": [3600, 2000, 0], "height": 2400, "spacing": 600}),
    );
    all_ok(&doc);
    let stud = doc
        .build_parts_info()
        .into_iter()
        .find(|i| i.record.frame.is_some())
        .unwrap()
        .component;
    let (post, cap) = (component(&t), component(&cap));
    let (text, revision) = (doc.to_json(), doc.revision());
    for (fields, said) in [
        (json!({"part": part("p40")}), "name what to edit"),
        (
            json!({"component": post, "components": [post], "part": part("p40")}),
            "not both",
        ),
        (
            json!({"components": [post], "part": part("p40"), "length": 500}),
            "`length` on one component",
        ),
        (
            json!({"components": [post]}),
            "name what the components change to",
        ),
        // All or nothing: the post is not changed either.
        (
            json!({"components": [post, cap], "part": part("p40")}),
            "no profile",
        ),
        (
            json!({"components": [post, stud], "part": part("p40")}),
            "`frame`",
        ),
        (json!({"component": stud, "part": part("p40")}), "`frame`"),
        // What takes its place is a profile cut to length.
        (
            json!({"components": [post], "part": part("cap30")}),
            "no profile cut to length",
        ),
        (
            json!({"components": [post], "part": part("panel")}),
            "no profile cut to length",
        ),
        (
            json!({"components": [post], "part": part("screw6")}),
            "build",
        ),
    ] {
        let mut edit = fields.clone();
        edit["cmd"] = json!("build_edit");
        let error = command(&mut doc, edit).unwrap_err();
        assert!(error.contains(said), "{fields}: {error}");
        assert_eq!(doc.revision(), revision, "{fields}");
    }
    assert_eq!(doc.to_json(), text);
}

// The source of a part is one truth.

#[test]
fn a_derived_part_edited_to_another_source_takes_its_record_and_the_lists_along() {
    let mut doc = design();
    let a = target(&mut doc);
    let b = first(&mut doc, "p30", [100.0, 0.0, 0.0], 500.0);
    first(&mut doc, "p20", [200.0, 0.0, 0.0], 300.0);
    all_ok(&doc);
    let source = |doc: &Document<MockKernel>, v: &Value| {
        doc.part_info(component(v)).unwrap().record.source.unwrap()
    };
    let old = source(&doc, &a);
    let depth = doc.undo_depth();
    for (i, v) in [&a, &b].into_iter().enumerate() {
        let part = derived(&doc, component(v));
        let mut def = definition(&doc, part);
        def["source"] = json!("S2");
        let answer = run(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": part, "def": def}),
        );
        assert_eq!(
            doc.undo_depth(),
            depth + i + 1,
            "the record in the edit's step"
        );
        assert!(
            answer["warnings"].to_string().contains("build_edit"),
            "{answer}"
        );
        assert_eq!(source(&doc, v).to_string(), "S2");
    }
    // The first source's last user is gone, and no part is missing.
    let list = cut_list(&doc);
    assert_eq!(
        numbers(&list),
        BTreeSet::from(["P20_N5_I".to_owned()]),
        "{list}"
    );
    assert_eq!(list["rows"].as_array().unwrap().len(), 3, "{list}");
    assert_eq!(list["left_out"], json!([]), "{list}");
    assert!(doc.undo().is_some());
    assert!(doc.undo().is_some());
    assert_eq!(source(&doc, &a), old);
    // One the design does not have.
    let revision = doc.revision();
    let part = derived(&doc, component(&a));
    let mut def = definition(&doc, part);
    def["source"] = json!("S9");
    let edit = json!({"cmd": "edit_feature", "uid": part, "def": def});
    assert!(command(&mut doc, edit).is_err());
    assert_eq!(doc.revision(), revision);
}

/// A saved design with `change` made to the Build record of a component.
fn with_record(text: &str, c: ComponentUid, change: &dyn Fn(&mut Value)) -> String {
    fn walk(value: &mut Value, uid: &str, change: &dyn Fn(&mut Value)) -> usize {
        match value {
            Value::Object(map) => {
                let own = map.get("uid").and_then(Value::as_str) == Some(uid);
                match map.get_mut("build") {
                    Some(record) if own => {
                        change(record);
                        1
                    }
                    _ => map.values_mut().map(|v| walk(v, uid, change)).sum(),
                }
            }
            Value::Array(items) => items.iter_mut().map(|v| walk(v, uid, change)).sum(),
            _ => 0,
        }
    }
    let mut value: Value = serde_json::from_str(text).unwrap();
    assert_eq!(walk(&mut value, &c.to_string(), change), 1, "{text}");
    value.to_string()
}

#[test]
fn a_design_saved_with_the_two_apart_lists_right_and_a_part_without_one_is_left_out() {
    let mut doc = design();
    let a = target(&mut doc);
    first(&mut doc, "p20", [200.0, 0.0, 0.0], 300.0);
    all_ok(&doc);
    let c = component(&a);
    let open = |text: &str| {
        let mut opened: Document<MockKernel> =
            Document::from_json(text, MockKernel::default()).unwrap();
        opened.recompute();
        opened
    };
    let apart = open(&with_record(&doc.to_json(), c, &|r| {
        r["source"] = json!("S2")
    }));
    let list = cut_list(&apart);
    assert_eq!(
        numbers(&list),
        BTreeSet::from(["P20_N5_I".to_owned(), "P30_N8_B".to_owned()]),
        "{list}"
    );
    assert_eq!(list["left_out"], json!([]), "{list}");
    // A record whose derived part is gone: named, with the reason in words.
    let without = open(&with_record(&doc.to_json(), c, &|r| {
        r.as_object_mut().unwrap().remove("part");
    }));
    let list = cut_list(&without);
    assert_eq!(
        numbers(&list),
        BTreeSet::from(["P20_N5_I".to_owned()]),
        "{list}"
    );
    let left = list["left_out"].as_array().unwrap();
    assert_eq!(left.len(), 1, "{list}");
    assert_eq!(left[0]["component"], a["component"], "{list}");
    assert!(
        left[0]["reason"]
            .as_str()
            .unwrap()
            .contains("no longer made from"),
        "{list}"
    );
}

#[test]
fn replace_component_keeps_a_profile_in_the_cut_list_or_says_that_it_leaves_it() {
    let mut doc = design();
    // A component that is no profile, made before the frame: what replaces
    // a joined one is before its joint on the timeline.
    run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Block"}),
    );
    let block = doc.active_component();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 30, "width": 30, "height": 200, "operation": "new_body"}}),
    );
    run(
        &mut doc,
        json!({"cmd": "activate_component", "component": ComponentUid::ROOT}),
    );
    let t = target(&mut doc);
    let at = on(&doc, &t, "slot_x+_1", json!({"from": "a", "offset": 0}));
    let m = place(
        &mut doc,
        json!({"part": {"source": "S1"}, "at": at, "length": 200}),
    );
    all_ok(&doc);
    let joint = joint_of(&doc, component(&m));
    let depth = doc.undo_depth();
    // By a library's profile, with the length a picker offers with it.
    let answer = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": m["occurrence"], "all": true,
               "library": {"id": LIBRARY, "url": URL, "rev": "v1.0.0", "component": "p40"},
               "parameters": {"L": "1000 mm"}}),
    );
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(answer["build_part"], true, "{answer}");
    assert_eq!(answer["component"], m["component"], "{answer}");
    assert_eq!(joint_of(&doc, component(&m)), joint);
    let seat = [[15.0, 215.0], WIDER, [0.0, 40.0]];
    assert_box(
        &doc,
        component(&m),
        seat,
        "replaced in its place and length",
    );
    let both = BTreeSet::from(["P30_N8_B".to_owned(), "P40_N8_I".to_owned()]);
    assert_eq!(numbers(&cut_list(&doc)), both);

    // By the component of the design that is no profile.
    let answer = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": m["occurrence"], "all": true,
               "with": block}),
    );
    assert_eq!(answer["build_part"], false, "{answer}");
    assert!(
        answer["warnings"]
            .to_string()
            .contains("not in the cut list any more"),
        "{answer}"
    );
    assert_eq!(
        numbers(&cut_list(&doc)),
        BTreeSet::from(["P30_N8_B".to_owned()])
    );
}
