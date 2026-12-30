// SPDX-License-Identifier: MIT
//! A surface loft from sections of curves to a point (mitcad#4290, GitHub
//! #1479) in documents with the mock kernel: an open chain of a sketch's
//! curves and a closed one each loft to a point first or last through the
//! kernel's `loft` (never `loft_sheet`), the point a point section; free,
//! Point Sharp, Point Tangent and Ruled reach the kernel. The geometry (a
//! sheet ending in the point) is checked in `geometry.loft_point_chains`.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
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

/// The block (F1, F2), a sketch on XY (F3) with an open
/// arc-like chain of two lines c1, c2 and a sketch on XY (F4) with a
/// circle c1: an open and a closed section.
struct Setup {
    doc: Document<MockKernel>,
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
    let mut doc = block().doc;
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
}
