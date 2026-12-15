// SPDX-License-Identifier: MIT
//! Boundary Surface's Network meeting faces along its outer curves
//! (mitcad#4571, GitHub mitcad/Mitcad#1516) with the mock kernel: the first
//! and the last curve of each way may take a `continuity` G1 or G2 to a
//! face, an edge to the face beside it and a sketch curve or a curve
//! feature's curve to the face `to_face` picks. As the report's strip: two
//! Blend Curves one way between two surface bodies, an open edge of each
//! body crossing them. The kernel gets each curve's continuity and face, the
//! feature refers to the picked face's body, the design file keeps the
//! entries, a network without continuity is as before, and an inner curve
//! with a continuity, a sketch curve's continuity without its face, a face
//! with G0, a face on edges and a face in a loop are refused in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(answer) => panic!("{value} was taken: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with("boundary_surface"))
        .cloned()
        .collect()
}

fn only_face(doc: &Document<MockKernel>, body: &str) -> String {
    let body: BodyUid = body.parse().unwrap();
    let faces = &doc.body_shape(body).expect("the body").faces;
    assert_eq!(faces.len(), 1, "{faces:?}");
    faces[0].to_string()
}

/// A 3D sketch on XY with one line, c3, from `a` to `b`.
fn line_sketch(a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

/// A Blend Curve from an end of 3DSketch1's line to the same end of
/// 3DSketch2's, Tangent at both.
fn blend(end: &str) -> Value {
    let side = |sketch: &str| json!({"curve": {"sketch": sketch, "curve": "c3"}, "end": end, "continuity": "tangent"});
    json!({"type": "blend_curve", "first": side("F1"), "second": side("F2")})
}

/// The report's strip: 3DSketch1 (F1) and 3DSketch2 (F2), a line each;
/// BlendCurve1 (F3) between their starts and BlendCurve2 (F4) between their
/// ends; Sketch1 (F5) on XY with the lugs' lines, Extrude1 (F6) and
/// Extrude2 (F7) each a surface of one line, 10 up: the two lugs' faces.
/// The faces' names with the document.
fn lugs() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    assert_eq!(add(&mut doc, line_sketch([0.0; 3], [0.0, 10.0, 0.0])), "F1");
    assert_eq!(
        add(&mut doc, line_sketch([40.0, 0.0, 10.0], [40.0, 10.0, 10.0])),
        "F2"
    );
    assert_eq!(add(&mut doc, blend("start")), "F3");
    assert_eq!(add(&mut doc, blend("end")), "F4");
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(sketch, "F5");
    let mut lug = |a: [f64; 2], b: [f64; 2]| {
        let made = command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": "F5", "start": a, "end": b}),
        );
        let curve = made["made"][0].as_str().unwrap().to_owned();
        add(
            &mut doc,
            json!({"type": "extrude", "curves": {"sketch": "F5", "curves": [curve]},
                   "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
                   "surface": true}),
        )
    };
    assert_eq!(lug([0.0, 0.0], [0.0, 10.0]), "F6");
    assert_eq!(lug([40.0, 0.0], [40.0, 10.0]), "F7");
    for feature in ["F3", "F4", "F6", "F7"] {
        assert_eq!(status(&doc, feature), FeatureStatus::Ok, "{feature}");
    }
    let first = only_face(&doc, "F6.b0");
    let second = only_face(&doc, "F7.b0");
    (doc, first, second)
}

/// An open edge of a lug's face, picked by its opening and a point on it.
fn open_edge(body: &str, face: &str, at: [f64; 3]) -> Value {
    json!({"body": body, "openings": [{"opening": {"faces": [face]}, "at": [at]}]})
}

/// The report's network: the two blends one way, an open edge of each lug
/// across them, each edge with `continuity`.
fn strip(first: &str, second: &str, continuity: &str) -> Value {
    let mut a = open_edge("F6.b0", first, [0.0, 5.0, 10.0]);
    let mut b = open_edge("F7.b0", second, [40.0, 5.0, 10.0]);
    if continuity != "g0" {
        a["continuity"] = json!(continuity);
        b["continuity"] = json!(continuity);
    }
    json!({"type": "boundary_surface", "u": [{"feature": "F3"}, {"feature": "F4"}], "v": [a, b]})
}

#[test]
fn the_outer_edges_of_a_network_meet_their_faces_with_g1_and_g2() {
    let (mut doc, first, second) = lugs();
    // Without continuity, as before: every curve G0.
    assert_eq!(add(&mut doc, strip(&first, &second, "g0")), "F8");
    assert_eq!(status(&doc, "F8"), FeatureStatus::Ok);
    assert_eq!(
        specs(&doc).last().map(String::as_str),
        Some(
            "boundary_surface(F8: u [curves F3:curve1 g0; curves F4:curve1 g0] \
             v [0 edges, 1 openings g0; 0 edges, 1 openings g0])"
        )
    );
    // Both edges G1, then G2: the kernel gets each edge's continuity.
    for continuity in ["g1", "g2"] {
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F8", "def": strip(&first, &second, continuity)}),
        );
        assert_eq!(status(&doc, "F8"), FeatureStatus::Ok, "{continuity}");
        assert_eq!(
            specs(&doc).last().cloned().unwrap(),
            format!(
                "boundary_surface(F8: u [curves F3:curve1 g0; curves F4:curve1 g0] \
                 v [0 edges, 1 openings {continuity}; 0 edges, 1 openings {continuity}])"
            )
        );
    }
    // Kept as given in the design file, and given the kernel so again.
    let spec = specs(&doc).last().cloned().unwrap();
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, "F8"), FeatureStatus::Ok);
    let queried: Value = serde_json::from_str(
        &loaded
            .query(&json!({"query": "feature", "uid": "F8"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        queried["def"]["v"][0]["continuity"],
        json!("g2"),
        "{queried}"
    );
    assert_eq!(specs(&loaded).last(), Some(&spec));
}

#[test]
fn a_feature_curve_on_the_outside_meets_the_face_picked_for_it() {
    let (mut doc, first, second) = lugs();
    // The blends one way meet the lugs' faces picked for them; the lines of
    // the 3D sketches cross them.
    let network = json!({"type": "boundary_surface",
        "u": [{"feature": "F3", "continuity": "g1", "to_face": {"body": "F6.b0", "face": first}},
              {"feature": "F4", "continuity": "g2", "to_face": {"body": "F7.b0", "face": second}}],
        "v": [{"sketch": "F1", "curves": ["c3"]}, {"sketch": "F2", "curves": ["c3"]}]});
    assert_eq!(add(&mut doc, network), "F8");
    assert_eq!(status(&doc, "F8"), FeatureStatus::Ok);
    let spec = specs(&doc).last().cloned().unwrap();
    assert!(
        spec.starts_with(&format!(
            "boundary_surface(F8: u [curves F3:curve1 g1 to {first}; curves F4:curve1 g2 to {second}] \
             v [curves "
        )),
        "{spec}"
    );
    // The surface follows both lugs' bodies.
    let references = doc.feature(uid("F8")).unwrap().def.references();
    for feature in ["F3", "F4", "F6", "F7"] {
        assert!(
            references.features.contains(&uid(feature)),
            "{feature}: {:?}",
            references.features
        );
    }
    // A sketch curve outside likewise.
    let network = json!({"type": "boundary_surface",
        "u": [{"sketch": "F1", "curves": ["c3"], "continuity": "g1",
               "to_face": {"body": "F6.b0", "face": first}},
              {"sketch": "F2", "curves": ["c3"]}],
        "v": [{"feature": "F3"}, {"feature": "F4"}]});
    assert_eq!(add(&mut doc, network), "F9");
    assert_eq!(status(&doc, "F9"), FeatureStatus::Ok);
    let spec = specs(&doc).last().cloned().unwrap();
    assert!(spec.contains(&format!("g1 to {first}; curves ")), "{spec}");
    // A loft of the curves one way only: its first and last meet faces too.
    let loft = json!({"type": "boundary_surface",
        "u": [{"feature": "F3"},
              {"feature": "F4", "continuity": "g1", "to_face": {"body": "F7.b0", "face": second}}]});
    assert_eq!(add(&mut doc, loft), "F10");
    assert_eq!(status(&doc, "F10"), FeatureStatus::Ok);
    assert!(
        specs(&doc)
            .last()
            .unwrap()
            .ends_with(&format!("g1 to {second}] v [])")),
        "{:?}",
        specs(&doc).last()
    );
}

#[test]
fn continuity_where_a_network_cannot_take_it_is_refused_in_words() {
    let (mut doc, first, _) = lugs();
    let face = json!({"body": "F6.b0", "face": first});
    let cases = [
        // An inner curve: the surface runs through it on both sides.
        (
            json!({"type": "boundary_surface",
                "u": [{"feature": "F3"}, {"sketch": "F1", "curves": ["c3"], "continuity": "g1",
                                          "to_face": face}, {"feature": "F4"}]}),
            "an inner curve of a network has no continuity",
        ),
        // A blend's continuity without the face it meets.
        (
            json!({"type": "boundary_surface",
                "u": [{"feature": "F3", "continuity": "g1"}, {"feature": "F4"}]}),
            "pick the face it meets",
        ),
        // A face without G1 or G2.
        (
            json!({"type": "boundary_surface",
                "u": [{"feature": "F3", "to_face": face}, {"feature": "F4"}]}),
            "goes with G1 or G2",
        ),
        // Edges meet the face beside them.
        (
            json!({"type": "boundary_surface",
                "u": [{"feature": "F3"}, {"feature": "F4"}],
                "v": [{"body": "F6.b0", "openings": [{"opening": {"faces": [first]}}],
                       "continuity": "g1", "to_face": face},
                      {"sketch": "F2", "curves": ["c3"]}]}),
            "edges meet the face beside them",
        ),
        // A loop meets the faces beside its edges or its sketches' planes.
        (
            json!({"type": "boundary_surface",
                "boundary": [{"sketch": "F1", "curves": ["c3"], "continuity": "g1",
                              "to_face": face}]}),
            "a face to meet is for an outer curve of a network",
        ),
    ];
    for (def, expected) in cases {
        let error = refused(&mut doc, json!({"cmd": "add_feature", "def": def}));
        assert!(error.contains(expected), "{expected}: {error}");
    }
    // Nothing was added.
    assert!(doc.feature(uid("F8")).is_none());
}
