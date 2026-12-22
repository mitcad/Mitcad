// SPDX-License-Identifier: MIT
//! The copies of a cosmetic taper pipe thread over the whole face
//! (mitcad#5554), with the mock kernel: an Rc 3/4 Full Length in a hole 22
//! across and 22 deep, as reported, mirrored and patterned, as a Thread
//! feature and as a tapped hole. The thread's cone is wider than the hole
//! all along, so it takes all of the wall, on the original and on each copy
//! alike: no copy of the wall is left at the marker, only the copy of the
//! cone. The `threads` query lists each copy, named by the copy of the
//! wall, with the original's span carried over through the cones: its
//! `start` and `end` the image of the original's, its `taper_from_end` the
//! original's.
//!
//! The mock takes the whole wall as the OCCT facade does
//! (`taper_takes_whole_face`); each test gives the cones' geometry
//! (`face_cones`): Rc tapers 1/16 on the diameter, a half angle of
//! atan(1/32), its apex 421 past the thread's start on its axis, the radius
//! growing towards the end it starts at. As on the facade, whose taper tool
//! gives all its faces the cone's name, the name has two pieces, a flat
//! ring at the hole's closed end (`#0`) and the cone (`#1`): the cone is
//! given by its piece's name only, so the query finds the piece on the
//! cone (the pieces of the cone's name as a whole lie on no one cone).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FaceName;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::ConeFace;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(doc.status(uid).cloned(), Some(FeatureStatus::Ok), "{uid}");
    uid
}

/// A 100 x 40 x 22 block (Sketch1 F1, Extrude1 F2: F2.b0) with Hole1
/// (F3) 22 across at its middle (x 50, y 20) on its top, `thread` its
/// tapped thread (none: plain). The mock's wall runs about the block's
/// middle from z 0 to 22 along +z. The mock takes the whole wall where a
/// cosmetic tapering thread runs over all of it, as the OCCT facade does.
fn holed(thread: Option<Value>) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.taper_takes_whole_face.set(true);
    let mut doc = Document::new(kernel);
    let sketch = doc
        .add_sketch(mitcad_model::features::SketchPlane::Xy)
        .unwrap()
        .uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(40.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 22.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    assert_eq!(block, FeatureUid(2));
    let mut hole = json!({"type": "hole", "diameter": 22,
        "extent": {"type": "distance", "depth": 22},
        "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[50, 20, 22]]}});
    if let Some(thread) = thread {
        hole["thread"] = thread;
    }
    assert_eq!(add(&mut doc, hole), FeatureUid(3));
    doc
}

/// Thread1 (F4) on Hole1's wall: Rc 3/4 Full Length, from its low end (z
/// 0; the mock tells no free end). Its cone takes all of the wall.
fn threaded() -> Document<MockKernel> {
    let mut doc = holed(None);
    let thread = add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
               "thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
               "taper": true, "location": "low_end"}),
    );
    assert_eq!(thread, FeatureUid(4));
    doc
}

/// A tapped Rc 3/4 Hole1 Full Length, from the hole's start (the high end
/// of the mock wall's axis, z 22). Its cone takes all of the wall.
fn tapped() -> Document<MockKernel> {
    let thread = json!({"standard": "iso_taper", "designation": "Rc 3/4", "taper": true});
    holed(Some(thread))
}

/// The cone `face` of a Full Length Rc thread on a body: its apex at
/// `apex`, its radius growing along `axis`.
fn cone(doc: &Document<MockKernel>, face: &str, apex: [f64; 3], axis: [f64; 3]) {
    doc.kernel().face_cones.borrow_mut().insert(
        face.to_owned(),
        ConeFace {
            apex,
            axis,
            half_angle: (1.0_f64 / 32.0).atan(),
            internal: true,
        },
    );
}

/// The thread on `face` the `threads` query lists: its body, its start,
/// its end and whether it starts at its end.
fn span_on(doc: &Document<MockKernel>, face: &str) -> (String, [f64; 3], [f64; 3], bool) {
    let threads = query(doc, json!({"query": "threads"}));
    let thread = threads
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["face"] == face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads}"));
    assert_eq!(thread["designation"], "Rc 3/4", "{thread}");
    assert_eq!(thread["taper"], 0.0625, "{thread}");
    assert_eq!(thread["modeled"], false, "{thread}");
    let point =
        |key: &str| -> [f64; 3] { std::array::from_fn(|i| thread[key][i].as_f64().unwrap()) };
    (
        thread["body"].as_str().unwrap().to_owned(),
        point("start"),
        point("end"),
        thread["taper_from_end"].as_bool().unwrap(),
    )
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// The thread on `face` is on `body`, from `start` to `end`, starting at
/// its end or not.
fn assert_span(
    doc: &Document<MockKernel>,
    face: &str,
    body: &str,
    (start, end, from_end): ([f64; 3], [f64; 3], bool),
) {
    let (b, s, e, f) = span_on(doc, face);
    assert!(
        b == body && near(s, start) && near(e, end) && f == from_end,
        "{face}: on {b} {s:?} to {e:?} from its end {f}, \
         not on {body} {start:?} to {end:?} from its end {from_end}"
    );
}

/// The faces the `threads` query lists threads on, in its order.
fn listed(doc: &Document<MockKernel>) -> Vec<String> {
    let threads = query(doc, json!({"query": "threads"}));
    threads
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["face"].as_str().unwrap().to_owned())
        .collect()
}

/// Whether body `body` has face `face` at the marker, or pieces of it.
fn has_face(doc: &Document<MockKernel>, body: &str, face: &str) -> bool {
    let shape = doc.body_shape(body.parse().unwrap()).unwrap();
    let face: FaceName = face.parse().unwrap();
    shape.faces.iter().any(|f| f.matches(&face))
}

#[test]
fn a_mirrored_whole_face_cosmetic_taper_threads_copy_spans_its_cone() {
    let mut doc = threaded();
    // The original: the cone took all of the wall, and the thread is
    // measured on the wall as it was (mitcad#5137).
    assert!(!has_face(&doc, "F2.b0", WALL));
    assert!(has_face(&doc, "F2.b0", "F4:thread_taper(F3:hole0.wall)"));
    let original = ([50.0, 20.0, 0.0], [50.0, 20.0, 22.0], false);
    assert_span(&doc, WALL, "F2.b0", original);

    // Mirrored with its hole across the plane x = 65: the copy at x 80.
    // The mirror repeats the thread on the copy of the wall, whose cone
    // takes all of it: only the repeated thread's cone is left.
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": ["F3", "F4"]},
               "plane": {"origin": [65, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_eq!(mirror, FeatureUid(5));
    let copy = "F5:inst1(F3:hole0.wall)";
    let copied_cone = "F5:thread_taper(F5:inst1(F3:hole0.wall))";
    assert!(!has_face(&doc, "F2.b0", copy));
    assert!(has_face(&doc, "F2.b0", copied_cone));
    cone(
        &doc,
        "F4:thread_taper(F3:hole0.wall)#1",
        [50.0, 20.0, 421.0],
        [0.0, 0.0, -1.0],
    );
    cone(
        &doc,
        &format!("{copied_cone}#1"),
        [80.0, 20.0, 421.0],
        [0.0, 0.0, -1.0],
    );
    assert_eq!(listed(&doc), [WALL, copy]);
    assert_span(&doc, WALL, "F2.b0", original);
    assert_span(
        &doc,
        copy,
        "F2.b0",
        ([80.0, 20.0, 0.0], [80.0, 20.0, 22.0], false),
    );
}

#[test]
fn a_patterned_whole_face_cosmetic_taper_threads_copy_spans_its_cone() {
    let mut doc = threaded();
    add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": ["F3", "F4"]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 30},
               "distance_type": "spacing"}),
    );
    let copy = "F5:inst1(F3:hole0.wall)";
    let copied_cone = "F5:thread_taper(F5:inst1(F3:hole0.wall))";
    assert!(!has_face(&doc, "F2.b0", copy));
    cone(
        &doc,
        "F4:thread_taper(F3:hole0.wall)#1",
        [50.0, 20.0, 421.0],
        [0.0, 0.0, -1.0],
    );
    cone(
        &doc,
        &format!("{copied_cone}#1"),
        [80.0, 20.0, 421.0],
        [0.0, 0.0, -1.0],
    );
    assert_eq!(listed(&doc), [WALL, copy]);
    assert_span(
        &doc,
        WALL,
        "F2.b0",
        ([50.0, 20.0, 0.0], [50.0, 20.0, 22.0], false),
    );
    assert_span(
        &doc,
        copy,
        "F2.b0",
        ([80.0, 20.0, 0.0], [80.0, 20.0, 22.0], false),
    );
}

#[test]
fn a_whole_face_cosmetic_taper_thread_copied_with_its_body_spans_its_cone() {
    // The body mirrored across the plane z = -5: a body of its own with the
    // copy of the cone, its axis turned (z' = -10 - z). The copy's span is
    // the image of the original's: from z -10 (the image of z 0, where it
    // starts) to -32.
    let mut doc = threaded();
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "plane": {"origin": [0, 0, -5], "normal": [0, 0, 1]}}),
    );
    let copy = format!("{mirror}:inst1(F3:hole0.wall)");
    let copied_cone = format!("{mirror}:inst1(F4:thread_taper(F3:hole0.wall)#1)");
    cone(
        &doc,
        "F4:thread_taper(F3:hole0.wall)#1",
        [50.0, 20.0, 421.0],
        [0.0, 0.0, -1.0],
    );
    cone(&doc, &copied_cone, [50.0, 20.0, -431.0], [0.0, 0.0, 1.0]);
    let (body, ..) = span_on(&doc, &copy);
    assert_ne!(body, "F2.b0");
    assert!(has_face(&doc, &body, &copied_cone));
    assert!(!has_face(&doc, &body, &copy));
    assert_span(
        &doc,
        &copy,
        &body,
        ([50.0, 20.0, -10.0], [50.0, 20.0, -32.0], false),
    );
    assert_eq!(listed(&doc).len(), 2);
}

#[test]
fn a_mirrored_and_a_patterned_whole_face_tapped_taper_holes_copies_span_their_cones() {
    // Tapped Full Length from the hole's start (z 22), where the taper
    // starts: its cone over the whole wall, the radius growing towards z
    // 22. A pattern or mirror of a tapering tapped hole's feature repeats
    // no tool (`HoleDef::tool_use`), so its body is copied, and the cone
    // with it.
    let original = ([50.0, 20.0, 0.0], [50.0, 20.0, 22.0], true);
    let made = "F3:thread_taper(F3:hole0.wall)";

    // Mirrored across the plane z = -5: the image of z 22, where it starts,
    // is z -32.
    let mut doc = tapped();
    assert!(!has_face(&doc, "F2.b0", WALL));
    assert!(has_face(&doc, "F2.b0", made));
    assert_span(&doc, WALL, "F2.b0", original);
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "plane": {"origin": [0, 0, -5], "normal": [0, 0, 1]}}),
    );
    let copy = format!("{mirror}:inst1(F3:hole0.wall)");
    cone(
        &doc,
        &format!("{made}#1"),
        [50.0, 20.0, -399.0],
        [0.0, 0.0, 1.0],
    );
    cone(
        &doc,
        &format!("{mirror}:inst1({made}#1)"),
        [50.0, 20.0, 389.0],
        [0.0, 0.0, -1.0],
    );
    let (body, ..) = span_on(&doc, &copy);
    assert_ne!(body, "F2.b0");
    assert_span(&doc, WALL, "F2.b0", original);
    assert_span(
        &doc,
        &copy,
        &body,
        ([50.0, 20.0, -10.0], [50.0, 20.0, -32.0], true),
    );

    // Patterned 120 along x: the copy at x 170.
    let mut doc = tapped();
    let pattern = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 120},
               "distance_type": "spacing"}),
    );
    let copy = format!("{pattern}:inst1(F3:hole0.wall)");
    cone(
        &doc,
        &format!("{made}#1"),
        [50.0, 20.0, -399.0],
        [0.0, 0.0, 1.0],
    );
    cone(
        &doc,
        &format!("{pattern}:inst1({made}#1)"),
        [170.0, 20.0, -399.0],
        [0.0, 0.0, 1.0],
    );
    let (body, ..) = span_on(&doc, &copy);
    assert_ne!(body, "F2.b0");
    assert_span(&doc, WALL, "F2.b0", original);
    assert_span(
        &doc,
        &copy,
        &body,
        ([170.0, 20.0, 0.0], [170.0, 20.0, 22.0], true),
    );
    assert_eq!(listed(&doc).len(), 2);
}

#[test]
fn a_whole_face_copys_cone_of_another_angle_is_not_carried_over() {
    // A copy whose cone is no image of the original's (another angle) is
    // not given the original's span.
    let mut doc = threaded();
    add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": ["F3", "F4"]},
               "plane": {"origin": [65, 0, 0], "normal": [1, 0, 0]}}),
    );
    cone(
        &doc,
        "F4:thread_taper(F3:hole0.wall)#1",
        [50.0, 20.0, 421.0],
        [0.0, 0.0, -1.0],
    );
    doc.kernel().face_cones.borrow_mut().insert(
        "F5:thread_taper(F5:inst1(F3:hole0.wall))#1".to_owned(),
        ConeFace {
            apex: [80.0, 20.0, 221.0],
            axis: [0.0, 0.0, -1.0],
            half_angle: (1.0_f64 / 16.0).atan(),
            internal: true,
        },
    );
    assert_eq!(listed(&doc), [WALL]);
}
