// SPDX-License-Identifier: MIT
//! Curve on Face's ends at curves of another component (mitcad#4183,
//! follow-up of mitcad#4145) with the mock kernel: an end held Tangent to a
//! 3D sketch's line in another component, linked through the occurrence it
//! was picked at (`datum_links`), meets the line where the occurrence shows
//! it, and follows it when the line changes and when the occurrence moves
//! and turns (the direction turning with it); an end at another
//! component's curve feature (another Curve on Face) the same. Without the
//! link the other component's curve is refused, as before; a link that no
//! end uses is refused in words; the links are kept through save and
//! reopen, and a curve without them is written as before (old files load
//! unchanged).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The refusal of a command.
fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(result) => panic!("{value} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// A 60 x 40 block 20 high on XY of the active component: its body and
/// its top face.
fn block(doc: &mut Document<MockKernel>) -> (String, String) {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    let extrude = add(
        doc,
        json!({"type": "extrude",
               "profiles": [{"sketch": sketch, "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}),
    );
    let top = format!("{extrude}:end(r{{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}})")
        .parse::<TopoName>()
        .unwrap()
        .to_string();
    (format!("{extrude}.b0"), top)
}

/// A 3D sketch on XY with one line, c3, from `a` (p1) to `b` (p2).
fn line(a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

/// The last held curve the kernel was asked for: its first point and the
/// direction its start takes (`start tangent x,y,z`).
fn held_start(doc: &Document<MockKernel>) -> ([f64; 3], [f64; 3]) {
    let spec = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("curve_on_face_with_ends "))
        .cloned()
        .expect("a curve with held ends");
    let xyz = |text: &str| -> [f64; 3] {
        let v: Vec<f64> = text
            .split(',')
            .map(|n| n.trim().parse().unwrap_or_else(|_| panic!("{spec}")))
            .collect();
        [v[0], v[1], v[2]]
    };
    let first = spec
        .split("points: ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("{spec}"));
    let way = spec
        .split("start tangent ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("{spec}"));
    (xyz(first), xyz(way))
}

fn assert_near(got: [f64; 3], want: [f64; 3], what: &str) {
    assert!(
        (0..3).all(|k| (got[k] - want[k]).abs() <= 1e-9),
        "{what}: {got:?}, not {want:?}"
    );
}

/// Rail (Rail:1, `O`) placed 10 mm along X holds 3DSketch1 with a line
/// from (0, 5, 20) to (5, 5, 20); the root has the block. Returns the
/// document, Rail's component and occurrence, the 3D sketch, and the
/// block's body and top.
fn rail_and_block() -> (
    Document<MockKernel>,
    ComponentUid,
    OccurrenceUid,
    String,
    String,
    String,
) {
    let mut doc = Document::new(MockKernel::default());
    let (rail, occurrence) = doc
        .create_component(Some("Rail"), Transform::translation([10.0, 0.0, 0.0]), true)
        .unwrap();
    let sketch = add(&mut doc, line([0.0, 5.0, 20.0], [5.0, 5.0, 20.0]));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (body, top) = block(&mut doc);
    (doc, rail, occurrence, sketch, body, top)
}

/// The root's curve on the block's top from (20, 10, 20) to (40, 30, 20),
/// its start Tangent to Rail's line, linked from `occurrence` when given.
fn tangent_to_rail(
    body: &str,
    top: &str,
    sketch: &str,
    occurrence: Option<OccurrenceUid>,
) -> Value {
    let mut def = json!({"type": "curve_on_face", "face": {"body": body, "face": top},
                         "points": [[20, 10, 20], [40, 30, 20]],
                         "start": {"condition": "tangent",
                                   "curve": {"spatial_sketch": sketch, "curves": ["c3"]}}});
    if let Some(occurrence) = occurrence {
        def["datum_links"] = json!({sketch: {"source": occurrence.to_string()}});
    }
    def
}

#[test]
fn an_end_tangent_to_another_components_line_follows_it_and_its_occurrence() {
    let (mut doc, rail, occurrence, sketch, body, top) = rail_and_block();

    // Without the link the line is Rail's, which the root's curve cannot
    // use (as before mitcad#4183).
    let unlinked = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": tangent_to_rail(&body, &top, &sketch, None)}),
    );
    assert!(unlinked.contains("Rail"), "{unlinked}");

    // Linked from Rail:1: the line's end nearer the first point, (5, 5, 20)
    // in Rail, is (15, 5, 20) in the root, and the curve goes on along +X.
    let curve = add(
        &mut doc,
        tangent_to_rail(&body, &top, &sketch, Some(occurrence)),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let (at, way) = held_start(&doc);
    assert_near(at, [15.0, 5.0, 20.0], "the start at the moved line's end");
    assert_near(way, [1.0, 0.0, 0.0], "on along the line");

    // Rail:1 turned a quarter about the upright through (10, 10): Rail's
    // (x, y) is the root's (20 - y, x). The line runs from (15, 0, 20) to
    // (15, 5, 20), along +Y: the start follows, its direction turned.
    let turned = Transform::rotation(
        [10.0, 10.0, 0.0],
        [0.0, 0.0, 1.0],
        std::f64::consts::FRAC_PI_2,
    )
    .expect("a rotation");
    doc.set_occurrence_transform(occurrence, turned, false)
        .unwrap();
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let (at, way) = held_start(&doc);
    assert_near(
        at,
        [15.0, 5.0, 20.0],
        "the start where the turned line ends",
    );
    assert_near(
        way,
        [0.0, 1.0, 0.0],
        "the direction turned with the occurrence",
    );

    // The line changed in Rail, to (10, 5, 20): its end, (15, 10, 20) in
    // the root, and the start with it.
    doc.activate_component(rail).unwrap();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": sketch, "def": line([0.0, 5.0, 20.0], [10.0, 5.0, 20.0])}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let (at, way) = held_start(&doc);
    assert_near(
        at,
        [15.0, 10.0, 20.0],
        "the start at the changed line's end",
    );
    assert_near(way, [0.0, 1.0, 0.0], "on along the changed line");

    // The link kept in the file under the sketch, and the same curve made
    // after save and reopen.
    let saved = doc.to_json();
    let feature: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": curve}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        feature["def"]["datum_links"][&sketch]["source"],
        json!(occurrence.to_string()),
        "{feature}"
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, &curve), FeatureStatus::Ok);
    let (at, way) = held_start(&loaded);
    assert_near(at, [15.0, 10.0, 20.0], "reopened");
    assert_near(way, [0.0, 1.0, 0.0], "reopened");
}

#[test]
fn an_end_at_another_components_curve_feature_follows_its_occurrence() {
    let mut doc = Document::new(MockKernel::default());
    // Plate (Plate:1) at the root's origin with a block of its own and a
    // curve on its top from (5, 30, 20) to (15, 35, 20).
    let (_, occurrence) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let (plate_body, plate_top) = block(&mut doc);
    let other = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": {"body": plate_body, "face": plate_top},
               "points": [[5, 30, 20], [15, 35, 20]]}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (body, top) = block(&mut doc);
    let def = |linked: bool| {
        let mut def = json!({"type": "curve_on_face", "face": {"body": body, "face": top},
                             "points": [[20, 30, 20], [40, 10, 20]],
                             "start": {"condition": "tangent", "curve": {"feature": other},
                                       "end": "end"}});
        if linked {
            def["datum_links"] = json!({&other: {"source": occurrence.to_string()}});
        }
        def
    };
    let unlinked = refused(&mut doc, json!({"cmd": "add_feature", "def": def(false)}));
    assert!(unlinked.contains("Plate"), "{unlinked}");

    let curve = add(&mut doc, def(true));
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let along = [2.0 / 5.0_f64.sqrt(), 1.0 / 5.0_f64.sqrt(), 0.0];
    let (at, way) = held_start(&doc);
    assert_near(at, [15.0, 35.0, 20.0], "at the other curve's end");
    assert_near(way, along, "on along the other curve");

    // Plate:1 moved 5 mm along X: the other curve's end, and the start
    // with it.
    doc.set_occurrence_transform(occurrence, Transform::translation([5.0, 0.0, 0.0]), false)
        .unwrap();
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let (at, way) = held_start(&doc);
    assert_near(at, [20.0, 35.0, 20.0], "at the moved curve's end");
    assert_near(way, along, "on along the moved curve");
}

#[test]
fn links_no_end_uses_are_refused_and_unlinked_curves_are_written_as_before() {
    let (mut doc, _, occurrence, sketch, body, top) = rail_and_block();
    // A link of a feature none of the ends meets.
    let mut stray = json!({"type": "curve_on_face", "face": {"body": body, "face": top},
                           "points": [[20, 10, 20], [40, 30, 20]]});
    stray["datum_links"] = json!({&sketch: {"source": occurrence.to_string()}});
    let refusal = refused(&mut doc, json!({"cmd": "add_feature", "def": stray}));
    assert!(refusal.contains("none of its ends meets"), "{refusal}");
    // A link of a body no end meets, the face's neither.
    let mut stray_body = tangent_to_rail(&body, &top, &sketch, Some(occurrence));
    stray_body["links"] = json!({"F9.b0": {"source": occurrence.to_string()}});
    let refusal = refused(&mut doc, json!({"cmd": "add_feature", "def": stray_body}));
    assert!(refusal.contains("not the one of its face"), "{refusal}");

    // A curve held at nothing of another component writes no links: a file
    // of before mitcad#4183 reads and writes the same.
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": {"body": body, "face": top},
               "points": [[20, 10, 20], [40, 30, 20]]}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let saved = doc.to_json();
    assert!(!saved.contains("datum_links"), "{saved}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
}
