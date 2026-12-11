// SPDX-License-Identifier: MIT
//! A surface loft from sections of curves to a point (mitcad#4290, GitHub
//! #1479) in documents with the mock kernel: an open chain of a sketch's
//! curves, a closed one, a chain of a body's edges and a 3D sketch's curve
//! each loft to a point first or last through the kernel's `loft` (never
//! `loft_sheet`), the point a point section; free, Point Sharp, Point
//! Tangent and Ruled reach the kernel; a point in the middle, a closed loft
//! with a point and point conditions at a curve stay refused, and a loft of
//! curves alone still goes to `loft_sheet`. The geometry (a sheet ending in
//! the point) is checked in `geometry.loft_point_chains`.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, TopoName};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn loft_specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|spec| spec.starts_with("loft ") || spec.starts_with("loft_sheet("))
        .cloned()
        .collect()
}

fn last_loft(doc: &Document<MockKernel>) -> String {
    loft_specs(doc).last().cloned().unwrap_or_default()
}

fn with_fields(mut value: Value, extra: Value) -> Value {
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn surface_loft(sections: Value, extra: Value) -> Value {
    with_fields(
        json!({"type": "loft", "sections": sections, "surface": true,
               "operation": "new_body", "tangent_edges": "merge"}),
        extra,
    )
}

/// The apex the reporter's surface ends in: a fixed point off the
/// sketches' plane.
fn apex() -> Value {
    json!({"type": "point", "point": {"point": [0, 0, 30]}})
}

/// The block (F1, F2, its body F2.b0), a sketch on XY (F3) with an open
/// arc-like chain of two lines c1, c2 and a sketch on XY (F4) with a
/// circle c1: an open and a closed section.
struct Setup {
    doc: Document<MockKernel>,
    body: BodyUid,
    top: String,
    open: Vec<String>,
}

fn line(doc: &mut Document<MockKernel>, sketch: &str, a: [f64; 2], b: [f64; 2]) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": a, "end": b}),
    );
    made["made"][0].as_str().unwrap().to_owned()
}

fn setup() -> Setup {
    let b = block();
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    let mut doc = b.doc;
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let first = line(&mut doc, "F3", [-10.0, 0.0], [0.0, 10.0]);
    let second = line(&mut doc, "F3", [0.0, 10.0], [10.0, 0.0]);
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 0], "diameter": 10}),
    );
    Setup {
        doc,
        body: b.body,
        top,
        open: vec![first, second],
    }
}

fn open_chain(s: &Setup) -> Value {
    json!({"type": "curves", "sketch": "F3", "curves": [s.open[0]], "chain": true})
}

fn closed_chain() -> Value {
    json!({"type": "curves", "sketch": "F4", "curves": ["c1"], "chain": true})
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(
        status(doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(doc, uid)
    );
}

#[test]
fn sketch_curves_loft_to_a_point_through_the_kernels_loft() {
    let mut s = setup();
    // The reporter's case: the open chain first, the point last, free.
    let sections = json!([open_chain(&s), apex()]);
    let uid = s
        .doc
        .add_feature(&def(surface_loft(sections.clone(), json!({}))), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    let spec = last_loft(&s.doc);
    assert!(
        spec.starts_with(&format!("loft {uid} sections chain ")),
        "{spec}"
    );
    // Both curves of the chain (named before its plane's normal), then
    // the point.
    let chain = spec
        .split("sections chain ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|section| section.split(' ').next())
        .unwrap_or_default()
        .to_owned();
    let mut names: Vec<&str> = chain.split('>').collect();
    names.sort_unstable();
    let mut wanted = vec![s.open[0].as_str(), s.open[1].as_str()];
    wanted.sort_unstable();
    assert_eq!(names, wanted, "{spec}");
    assert!(spec.contains("; point [0.0, 0.0, 30.0] "), "{spec}");
    assert!(spec.contains(" ruled false closed false "), "{spec}");
    assert!(spec.contains(" surface"), "{spec}");
    assert!(
        !spec.contains(" start ") && !spec.contains(" end "),
        "{spec}"
    );
    // A sheet of its own: its faces after the chain's curves.
    let shape = s.doc.body_shape(BodyUid::new(uid, 0)).unwrap();
    assert_eq!(shape.faces.len(), 2, "{:?}", shape.faces);

    // Point Sharp imposes nothing; Point Tangent reaches the kernel.
    let sharp = json!({"end_condition": {"type": "point_sharp"}});
    let uid = s
        .doc
        .add_feature(&def(surface_loft(sections.clone(), sharp)), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    assert!(last_loft(&s.doc).starts_with(&format!("loft {uid} ")));
    let tangent = json!({"end_condition": {"type": "point_tangent", "weight": 1.5}});
    let uid = s
        .doc
        .add_feature(&def(surface_loft(sections.clone(), tangent)), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    let spec = last_loft(&s.doc);
    assert!(
        spec.contains(" end PointTangent angle 0 weight 1.5"),
        "{spec}"
    );
    // Ruled: straight lines to the point.
    let uid = s
        .doc
        .add_feature(&def(surface_loft(sections, json!({"ruled": true}))), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    assert!(last_loft(&s.doc).contains(" ruled true "));

    // The point first, a closed chain last: a cone-like tip at the start.
    let uid = s
        .doc
        .add_feature(
            &def(surface_loft(
                json!([apex(), closed_chain()]),
                json!({"start_condition": {"type": "point_tangent", "weight": 1}}),
            )),
            None,
        )
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    let spec = last_loft(&s.doc);
    assert!(
        spec.contains("sections point [0.0, 0.0, 30.0]; chain c1 normal "),
        "{spec}"
    );
    assert!(spec.contains(" start PointTangent "), "{spec}");

    // The definition keeps the point section through saving.
    let saved = s.doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let feature = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .unwrap();
    assert_eq!(feature["sections"][0]["type"], "point");
    assert_eq!(feature["sections"][1]["type"], "curves");
    let opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);

    // Curves alone still loft through loft_sheet.
    let uid = s
        .doc
        .add_feature(
            &def(surface_loft(
                json!([open_chain(&s), {"type": "curves", "sketch": "F4", "curves": ["c1"]}]),
                json!({}),
            )),
            None,
        )
        .unwrap()
        .uid;
    let _ = status(&s.doc, uid);
    assert!(
        last_loft(&s.doc).starts_with("loft_sheet("),
        "{}",
        last_loft(&s.doc)
    );
}

/// Three of the block's top edges named in the mock kernel with their
/// lines, as `loft_perpendicular_tests` names them.
fn top_edges(s: &Setup) -> Vec<String> {
    let shape = s.doc.body_shape(s.body).unwrap();
    let top: FaceName = s.top.parse().unwrap();
    let sides: Vec<FaceName> = shape
        .faces
        .iter()
        .filter(|face| face.to_string().contains(":side("))
        .take(3)
        .cloned()
        .collect();
    assert_eq!(sides.len(), 3, "{:?}", shape.faces);
    let corners = [
        [0.0, 0.0, 20.0],
        [60.0, 0.0, 20.0],
        [60.0, 40.0, 20.0],
        [0.0, 40.0, 20.0],
    ];
    let mut names = Vec::new();
    let mut named = s.doc.kernel().named_curves.borrow_mut();
    for (i, side) in sides.into_iter().enumerate() {
        let edge = EdgeName::new(top.clone(), side);
        named.insert(
            TopoName::Edge(edge.clone()).to_string(),
            Curve3::Line {
                start: corners[i],
                end: corners[i + 1],
            },
        );
        names.push(edge.to_string());
    }
    names
}

#[test]
fn a_chain_of_edges_and_a_3d_sketch_curve_loft_to_a_point() {
    let mut s = setup();
    let edges = top_edges(&s);
    // An open chain of the block's top edges to a point above it.
    let sections = json!([{"type": "edges", "body": s.body, "edges": edges},
                          {"type": "point", "point": {"point": [30, 20, 50]}}]);
    let uid = s
        .doc
        .add_feature(&def(surface_loft(sections, json!({}))), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    let spec = last_loft(&s.doc);
    assert!(
        spec.contains(&format!(
            "sections chain {}; point [30.0, 20.0, 50.0] ",
            edges.join(">")
        )),
        "{spec}"
    );

    // A 3D sketch's line to the origin.
    let sketch = command(&mut s.doc, json!({"cmd": "sketch3d.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let made = command(
        &mut s.doc,
        json!({"cmd": "sketch3d.add_line", "sketch": sketch, "start": [0, 0, 40],
               "end": [20, 10, 50]}),
    );
    let curve = made["made"][0].as_str().unwrap().to_owned();
    let sections = json!([{"type": "curves", "sketch": sketch, "curves": [curve]},
                          {"type": "point", "point": "origin"}]);
    let uid = s
        .doc
        .add_feature(&def(surface_loft(sections, json!({}))), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    let spec = last_loft(&s.doc);
    // A 3D sketch's chain has no plane of its own.
    assert!(
        spec.contains(&format!("sections chain {curve}; point [0.0, 0.0, 0.0] ")),
        "{spec}"
    );
}

#[test]
fn points_beside_curves_are_refused_where_they_do_not_fit() {
    let mut s = setup();
    for (sections, extra, expected) in [
        // A point in the middle.
        (
            json!([open_chain(&s), apex(), closed_chain()]),
            json!({}),
            "section 2: a point can only be the first or the last section",
        ),
        // A closed loft has no point sections.
        (
            json!([apex(), open_chain(&s), closed_chain()]),
            json!({"closed": true, "ruled": true}),
            "section 1: a closed loft has no point sections",
        ),
        // Point conditions only at the point, curve conditions not there.
        (
            json!([open_chain(&s), apex()]),
            json!({"start_condition": {"type": "point_sharp"}}),
            "the start condition point_sharp does not fit a curve section",
        ),
        (
            json!([open_chain(&s), apex()]),
            json!({"end_condition": {"type": "direction", "angle": 0, "weight": 1}}),
            "the end condition direction does not fit a point section",
        ),
        // Two points: a section that is not a point is needed.
        (
            json!([apex(), {"type": "point", "point": "origin"}]),
            json!({}),
            "a section that is not a point",
        ),
        // A solid loft still has no curve sections.
        (
            json!([open_chain(&s), apex()]),
            json!({"surface": false}),
            "only a surface loft has sections of curves",
        ),
        // Profiles and curves stay apart, a point beside them or not.
        (
            json!([{"type": "profile", "sketch": "F4", "region": "r{c1}"}, open_chain(&s), apex()]),
            json!({}),
            "a loft of curve sections has only curve sections, and points first or last",
        ),
    ] {
        match s.doc.add_feature(&def(surface_loft(sections, extra)), None) {
            Err(e) => assert!(e.to_string().contains(expected), "{e}"),
            Ok(added) => panic!("{} was added; expected {expected}", added.uid),
        }
    }
}
