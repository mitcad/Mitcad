// SPDX-License-Identifier: MIT
//! A sketch's region as a profile's section (mitcad#5762, GitHub #1807:
//! Profile's Custom Sketch Profile) with the mock kernel and no library:
//! the reported angle of unequal legs placed at 1000 mm, preview and place
//! alike; a hollow section keeps its hole; the section along two sketch
//! lines follows its lines and its sketch; Length and Ends edited on a
//! member; the cut list; undo, redo, save and reopen; refusals and a lost
//! region in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::AnalysisApi;
use mitcad_model_tests_support::steel::seen;
use mitcad_model_tests_support::test_library::*;

/// A sketch on XY: points `p<n>` at `points[n - 1]`, lines `c<n>` between
/// two of them, numbered on from the points. Returns its uid.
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

/// The sketch edited to these points and lines.
fn redraw(
    doc: &mut Document<MockKernel>,
    sketch: &str,
    points: &[[f64; 2]],
    lines: &[(usize, usize)],
) {
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": sketch, "def": sketch_def(points, lines)}),
    )
    .unwrap_or_else(|e| panic!("edit: {e}"));
}

/// The reported angle (GitHub #1807): legs of 50 and 30 mm, 5 mm thick,
/// its corner at the origin.
const ANGLE: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [50.0, 0.0],
    [50.0, 5.0],
    [5.0, 5.0],
    [5.0, 30.0],
    [0.0, 30.0],
];
/// The same angle with its long leg 60 mm.
const WIDER: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [60.0, 0.0],
    [60.0, 5.0],
    [5.0, 5.0],
    [5.0, 30.0],
    [0.0, 30.0],
];
const ANGLE_SIDES: [(usize, usize); 6] = [(1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 1)];

/// A 40 x 40 mm square tube's section: a 30 x 30 hole.
const TUBE: [[f64; 2]; 8] = [
    [0.0, 0.0],
    [40.0, 0.0],
    [40.0, 40.0],
    [0.0, 40.0],
    [5.0, 5.0],
    [35.0, 5.0],
    [35.0, 35.0],
    [5.0, 35.0],
];
const TUBE_SIDES: [(usize, usize); 8] = [
    (1, 2),
    (2, 3),
    (3, 4),
    (4, 1),
    (5, 6),
    (6, 7),
    (7, 8),
    (8, 5),
];

/// A sketch's regions: each key with its number of loops.
fn regions(doc: &Document<MockKernel>, sketch: &str) -> Vec<(String, usize)> {
    let uid: FeatureUid = sketch.parse().unwrap();
    doc.sketch_output(uid)
        .unwrap_or_else(|| panic!("{sketch} has no result"))
        .regions
        .iter()
        .map(|r| (r.key.to_string(), r.loops.len()))
        .collect()
}

/// `build_place`'s part: the sketch's region with the most loops (the one
/// region of an angle, a tube's ring with its hole).
fn section(doc: &Document<MockKernel>, sketch: &str) -> Value {
    let found = regions(doc, sketch);
    let (key, _) = found
        .iter()
        .max_by_key(|(_, loops)| *loops)
        .unwrap_or_else(|| panic!("{sketch} has no region"));
    json!({"section": {"sketch": sketch, "region": key}})
}

/// Places a member of the section of `sketch` (its region with the most
/// loops) with the other fields given; returns the answer.
fn place_section(doc: &mut Document<MockKernel>, sketch: &str, mut fields: Value) -> Value {
    fields["part"] = section(doc, sketch);
    place(doc, fields)
}

fn line(sketch: &str, curve: usize) -> Value {
    json!({"sketch": sketch, "curve": format!("c{curve}")})
}

fn members(answer: &Value) -> Vec<ComponentUid> {
    answer["members"]
        .as_array()
        .unwrap_or_else(|| panic!("no members: {answer}"))
        .iter()
        .map(|m| m.as_str().unwrap().parse().unwrap())
        .collect()
}

fn length(doc: &Document<MockKernel>, member: ComponentUid) -> f64 {
    doc.part_info(member).unwrap().length.unwrap().1
}

/// A member's body's box in its component's coordinates.
fn body_box(doc: &Document<MockKernel>, member: ComponentUid) -> BoundingBox {
    let part = derived(doc, member);
    doc.body_shape(BodyUid::new(part, 0))
        .unwrap_or_else(|| panic!("{member} has no body"))
        .bounds
        .unwrap()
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

fn vector(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| value[i].as_f64().unwrap())
}

/// The status and message of a feature.
fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> (&'static str, String) {
    let item = doc
        .timeline()
        .into_iter()
        .find(|i| i.entry.uid == uid)
        .unwrap();
    (item.status_text(), item.message().unwrap_or_default())
}

#[test]
fn the_reported_angle_is_placed_at_1000_mm_without_a_library() {
    // No library is set up.
    let mut doc = Document::new(MockKernel::default());
    let s = sketch(&mut doc, &ANGLE, &ANGLE_SIDES);
    let mut fields = json!({"part": section(&doc, &s), "at": {"point": [100.0, 50.0, 0.0]},
                            "length": "1000 mm"});
    fields["query"] = json!("build_preview");
    let report = query(&doc, fields.clone());
    assert_eq!(report["problems"], json!([]), "{report}");
    assert_eq!(report["designation"], "Sketch1 profile L=1000", "{report}");
    // Its box centred on the member's axis, the sketch's x along X.
    assert!(
        close(vector(&report["box"]["min"]), [-25.0, -15.0, 0.0]),
        "{report}"
    );
    assert!(
        close(vector(&report["box"]["max"]), [25.0, 15.0, 1000.0]),
        "{report}"
    );
    let revision = doc.revision();
    fields.as_object_mut().unwrap().remove("query");
    fields["shape"] = json!("build_preview");
    let shown = doc
        .analysis_shape(&fields.to_string())
        .unwrap()
        .unwrap()
        .bounds
        .unwrap();
    assert_eq!(doc.revision(), revision, "a preview changed the design");
    fields.as_object_mut().unwrap().remove("shape");
    let answer = place(&mut doc, fields);
    all_ok(&doc);
    let member = component(&answer);
    // Placed as previewed: the same section, orientation, offset and
    // length.
    let local = body_box(&doc, member);
    assert!(
        close(local.min, [-25.0, -15.0, 0.0]) && close(local.max, [25.0, 15.0, 1000.0]),
        "{local:?}"
    );
    let at = placed(&doc, occurrence(&answer));
    assert!(close(at.translation, [100.0, 50.0, 0.0]), "{at:?}");
    assert!(
        close(shown.min, [75.0, 35.0, 0.0]) && close(shown.max, [125.0, 65.0, 1000.0]),
        "{shown:?}"
    );
    assert!((length(&doc, member) - 1000.0).abs() < 1e-6);
    let r = row(&doc, member);
    assert_eq!(r["designation"], "Sketch1 profile L=1000", "{r}");
    assert_eq!(r["role"], "profile", "{r}");
    assert_eq!(r["section"]["sketch"], json!(s), "{r}");
    // No library part: the design's library parts list none.
    assert_eq!(
        query(&doc, json!({"query": "library_parts"}))["parts"],
        json!([])
    );
    // Its end frames as a library profile's: end A at the origin, end B
    // at the length, both pointing out along the axis.
    let frames = doc.part_info(member).unwrap().mounts;
    assert!(close(frames["end_a"].translation, [0.0; 3]));
    assert!(close(frames["end_b"].translation, [0.0, 0.0, 1000.0]));
}

#[test]
fn along_two_lines_the_section_follows_its_lines_and_its_sketch() {
    let mut doc = Document::new(MockKernel::default());
    let angle = sketch(&mut doc, &ANGLE, &ANGLE_SIDES);
    // Two lines apart: c5 800 mm long, c6 500 mm long.
    let paths = [[0.0, 300.0], [800.0, 300.0], [0.0, 600.0], [500.0, 600.0]];
    let lines = sketch(&mut doc, &paths, &[(1, 2), (3, 4)]);
    let answer = place_section(
        &mut doc,
        &angle,
        json!({"lines": {"curves": [line(&lines, 5), line(&lines, 6)]}}),
    );
    all_ok(&doc);
    let m = members(&answer);
    assert_eq!(m.len(), 2, "{answer}");
    assert!((length(&doc, m[0]) - 800.0).abs() < 1e-6);
    assert!((length(&doc, m[1]) - 500.0).abs() < 1e-6);
    // One source for the section, both members of it.
    assert_eq!(row(&doc, m[0])["source"], row(&doc, m[1])["source"]);
    // A path changed: the first line 1000 mm long; its member's run
    // follows, the other stays.
    let longer = [[0.0, 300.0], [1000.0, 300.0], [0.0, 600.0], [500.0, 600.0]];
    redraw(&mut doc, &lines, &longer, &[(1, 2), (3, 4)]);
    all_ok(&doc);
    assert!((length(&doc, m[0]) - 1000.0).abs() < 1e-6);
    assert!((length(&doc, m[1]) - 500.0).abs() < 1e-6);
    // The section changed (its long leg 60 mm): both members take it,
    // their lengths kept, in the sketch edit's one undo step.
    let depth = doc.undo_depth();
    redraw(&mut doc, &angle, &WIDER, &ANGLE_SIDES);
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1);
    for (member, run) in [(m[0], 1000.0), (m[1], 500.0)] {
        let b = body_box(&doc, member);
        assert!((b.max[0] - b.min[0] - 60.0).abs() < 1e-6, "{b:?}");
        assert!((b.max[1] - b.min[1] - 30.0).abs() < 1e-6, "{b:?}");
        assert!((length(&doc, member) - run).abs() < 1e-6);
    }
    // Undo and redo take the section back and forth.
    assert!(doc.undo().is_some());
    all_ok(&doc);
    let b = body_box(&doc, m[1]);
    assert!((b.max[0] - b.min[0] - 50.0).abs() < 1e-6, "{b:?}");
    assert!(doc.redo().is_some());
    all_ok(&doc);
    let b = body_box(&doc, m[1]);
    assert!((b.max[0] - b.min[0] - 60.0).abs() < 1e-6, "{b:?}");

    // A free member of the same section: its Length and Ends edited, its
    // section kept.
    let free = component(&place_section(
        &mut doc,
        &angle,
        json!({"at": {"point": [0.0, 0.0, 0.0]}, "length": 1000}),
    ));
    assert_eq!(row(&doc, free)["source"], row(&doc, m[0])["source"]);
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": free, "length": 700}),
    )
    .unwrap();
    all_ok(&doc);
    assert!((length(&doc, free) - 700.0).abs() < 1e-6);
    let b = body_box(&doc, free);
    assert!((b.max[0] - b.min[0] - 60.0).abs() < 1e-6, "{b:?}");
    assert!((b.max[2] - b.min[2] - 700.0).abs() < 1e-6, "{b:?}");
    // The end cut: the mock kernel's cut keeps its cutting box's bounds,
    // so the section is checked above and the cut by its row and length.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": free, "ends": {"b": {"angle": "30 deg"}}}),
    )
    .unwrap();
    all_ok(&doc);
    assert!((length(&doc, free) - 700.0).abs() < 1e-6);
    assert_eq!(row(&doc, free)["source"], row(&doc, m[0])["source"]);
    let ends = &row(&doc, free)["ends"];
    assert!(
        (ends["b"]["angle"].as_f64().unwrap() - 30f64.to_radians()).abs() < 1e-9,
        "{ends}"
    );
    assert_eq!(ends["a"], Value::Null, "{ends}");

    // Another section 500 mm long, as long as the second member.
    let tube = sketch(&mut doc, &TUBE, &TUBE_SIDES);
    place_section(
        &mut doc,
        &tube,
        json!({"at": {"point": [300.0, 0.0, 0.0]}, "length": 500}),
    );
    all_ok(&doc);
    // The cut list: a row per length and ends of the angle, and the tube's
    // own row, apart from the angle's of the same length.
    let list = query(&doc, json!({"query": "build_cut_list"}));
    let rows = list["rows"].as_array().unwrap();
    let find = |designation: &str| -> &Value {
        rows.iter()
            .find(|r| r["designation"] == designation)
            .unwrap_or_else(|| panic!("no row {designation}: {list}"))
    };
    for (designation, quantity, run) in [
        ("Sketch1 profile L=1000", 1, 1000.0),
        ("Sketch1 profile L=500", 1, 500.0),
        ("Sketch1 profile L=700", 1, 700.0),
        ("Sketch3 profile L=500", 1, 500.0),
    ] {
        let r = find(designation);
        assert_eq!(r["quantity"], quantity, "{designation}: {list}");
        assert!(
            (r["length"].as_f64().unwrap() - run).abs() < 1e-6,
            "{designation}: {list}"
        );
        // No supplier data and no mass: the section has no material.
        assert_eq!(r["supplier"], "", "{designation}: {list}");
        assert_eq!(r["mass"], Value::Null, "{designation}: {list}");
    }
    assert_ne!(
        find("Sketch1 profile L=500")["source"],
        find("Sketch3 profile L=500")["source"]
    );
    assert_eq!(rows.len(), 4, "{list}");
}

#[test]
fn a_section_is_saved_and_follows_its_sketch_when_reopened() {
    let mut doc = Document::new(MockKernel::default());
    let s = sketch(&mut doc, &ANGLE, &ANGLE_SIDES);
    let member = component(&place_section(
        &mut doc,
        &s,
        json!({"at": {"point": [0.0, 0.0, 0.0]}, "length": 1000}),
    ));
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    all_ok(&opened);
    let b = body_box(&opened, member);
    assert!(
        close(b.min, [-25.0, -15.0, 0.0]) && close(b.max, [25.0, 15.0, 1000.0]),
        "{b:?}"
    );
    assert_eq!(row(&opened, member)["section"]["sketch"], json!(s));
    // The source keeps its section in the file, and follows the sketch
    // there.
    redraw(&mut opened, &s, &WIDER, &ANGLE_SIDES);
    all_ok(&opened);
    let b = body_box(&opened, member);
    assert!(
        close(b.min, [-30.0, -15.0, 0.0]) && close(b.max, [30.0, 15.0, 1000.0]),
        "{b:?}"
    );
    // Placing the same region again uses the same source.
    let again = component(&place_section(
        &mut opened,
        &s,
        json!({"at": {"point": [200.0, 0.0, 0.0]}, "length": 300}),
    ));
    assert_eq!(
        row(&opened, again)["source"],
        row(&opened, member)["source"]
    );
}

#[test]
fn an_open_outline_and_other_parts_are_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    // Three lines of the angle left open: no region.
    let s = sketch(&mut doc, &ANGLE, &ANGLE_SIDES[..3]);
    assert!(regions(&doc, &s).is_empty());
    let depth = doc.undo_depth();
    let error = command(
        &mut doc,
        json!({"cmd": "build_place",
               "part": {"section": {"sketch": s, "region": "r{c7[c9,c8],c8[c7,c9],c9[c8,c7]}"}},
               "at": {"point": [0.0, 0.0, 0.0]}, "length": 1000}),
    )
    .unwrap_err();
    assert!(error.contains("is not in the sketch"), "{error}");
    assert_eq!(doc.undo_depth(), depth);
    // A section beside a library's component.
    let closed = sketch(&mut doc, &ANGLE, &ANGLE_SIDES);
    let depth = doc.undo_depth();
    let mut part = section(&doc, &closed);
    part["component"] = json!("p30");
    let error = command(
        &mut doc,
        json!({"cmd": "build_place", "part": part, "at": {"point": [0.0, 0.0, 0.0]}}),
    )
    .unwrap_err();
    assert!(error.contains("one of them"), "{error}");
    assert_eq!(doc.undo_depth(), depth);
    // Not a sketch.
    let error = command(
        &mut doc,
        json!({"cmd": "build_place",
               "part": {"section": {"sketch": "F99", "region": "r{c7[c12,c8]}"}},
               "at": {"point": [0.0, 0.0, 0.0]}}),
    )
    .unwrap_err();
    assert!(error.contains("no longer in the design"), "{error}");
}

#[test]
fn a_lost_region_fails_its_members_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let s = sketch(&mut doc, &ANGLE, &ANGLE_SIDES);
    let member = component(&place_section(
        &mut doc,
        &s,
        json!({"at": {"point": [0.0, 0.0, 0.0]}, "length": 1000}),
    ));
    let part = derived(&doc, member);
    // The outline opened: the region is gone, and the member says so
    // rather than keep another shape.
    redraw(&mut doc, &s, &ANGLE, &ANGLE_SIDES[..5]);
    let (state, message) = status(&doc, part);
    assert_eq!(state, "error", "{message}");
    assert!(message.contains("no longer in its sketch"), "{message}");
    assert!(message.contains("pick the section again"), "{message}");
    // Closed again: the member builds.
    assert!(doc.undo().is_some());
    all_ok(&doc);
    // The sketch deleted: the member fails, saying its sketch is gone.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": s})).unwrap();
    let (state, message) = status(&doc, part);
    assert_eq!(state, "error", "{message}");
    assert!(message.contains("is gone"), "{message}");
}

/// Discard History with Flatten (mitcad#7286): the members stay where they
/// are, with the sketch of their section and that of their lines; only the
/// sketch nothing needs goes.
#[test]
fn flatten_keeps_the_sketch_of_a_section() {
    let mut doc = Document::new(MockKernel::default());
    let angle = sketch(&mut doc, &ANGLE, &ANGLE_SIDES);
    let paths = [[0.0, 300.0], [800.0, 300.0], [0.0, 600.0], [500.0, 600.0]];
    let lines = sketch(&mut doc, &paths, &[(1, 2), (3, 4)]);
    let spare = sketch(&mut doc, &TUBE, &TUBE_SIDES);
    let answer = place_section(
        &mut doc,
        &angle,
        json!({"lines": {"curves": [line(&lines, 5), line(&lines, 6)]}}),
    );
    all_ok(&doc);
    let m = members(&answer);
    let ends = |doc: &Document<MockKernel>| -> Vec<[f64; 3]> {
        [(m[0], 800.0), (m[1], 500.0)]
            .into_iter()
            .flat_map(|(member, run)| [0.0, run].map(|z| seen(doc, &json!(member), [0.0, 0.0, z])))
            .collect()
    };
    let before = ends(&doc);
    let plan = command(&mut doc, json!({"cmd": "discard_history", "flatten": true}))
        .unwrap_or_else(|e| panic!("flatten: {e}"));
    all_ok(&doc);
    assert_eq!(plan["sketches"], 1, "{plan}");
    assert_eq!(plan["kept_components"], 2, "{plan}");
    let has = |doc: &Document<MockKernel>, sketch: &str| {
        let uid: FeatureUid = sketch.parse().unwrap();
        doc.features().any(|f| f.uid == uid)
    };
    assert!(has(&doc, &angle) && has(&doc, &lines) && !has(&doc, &spare));
    for (now, before) in ends(&doc).into_iter().zip(before) {
        assert!(close(now, before), "{now:?}, not {before:?}");
    }
    // The members go on following the section's sketch.
    redraw(&mut doc, &angle, &WIDER, &ANGLE_SIDES);
    all_ok(&doc);
    for member in &m {
        let b = body_box(&doc, *member);
        assert!((b.max[0] - b.min[0] - 60.0).abs() < 1e-6, "{b:?}");
    }
}
