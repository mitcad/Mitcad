// SPDX-License-Identifier: MIT
//! Loft's Keep Opening (mitcad#5928, MitCad Cloud report #2287) in
//! documents with the mock kernel:
//! - `keep_opening` reaches the kernel's loft of two face sections with
//!   free ends and with a Tangent end at either section, in either order;
//!   it is kept through saving and loading, lofted again when an earlier
//!   feature changes, and left out when off (a loft saved before it opens
//!   and builds as it did, each face lofting its outer boundary);
//! - its limits are refused in words before the kernel is asked: a surface
//!   loft, other than two sections, a section that is not a face, a closed
//!   loft, rails, a Smooth end and Tangent at both ends.
//!
//! The geometry (one valid hollow solid through a bend about the edge the
//! faces share, no face along that edge, the walls tangent at a Tangent
//! end, the source bodies unchanged, the filled loft without the option)
//! is checked in `geometry.loft_keep_opening`, and on the reported design
//! in `cli.loft_keep_opening_reported`.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

/// The lofts the kernel was asked for, in order.
fn lofts(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|spec| spec.starts_with("loft "))
        .cloned()
        .collect()
}

fn last_loft(doc: &Document<MockKernel>) -> String {
    lofts(doc).last().cloned().unwrap_or_default()
}

/// The saved definition of the feature.
fn saved(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .cloned()
        .unwrap()
}

/// The 60 x 40 x 20 block (F1, F2; its height the parameter d3) with its
/// top, bottom and a side face.
struct Setup {
    doc: Document<MockKernel>,
    body: BodyUid,
    region: String,
    top: String,
    bottom: String,
    side: String,
}

fn setup() -> Setup {
    let b = block();
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    let bottom = FaceName::start(b.extrude, b.region.clone()).to_string();
    let side = b
        .doc
        .body_shape(b.body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|name| name.contains(":side("))
        .expect("a side face");
    Setup {
        body: b.body,
        region: b.region.to_string(),
        doc: b.doc,
        top,
        bottom,
        side,
    }
}

fn face(s: &Setup, name: &str) -> Value {
    json!({"type": "face", "body": s.body, "face": name})
}

/// A loft between two of the block's faces with `extra` fields.
fn face_loft(s: &Setup, first: &str, second: &str, extra: Value) -> Value {
    let mut value = json!({"type": "loft", "sections": [face(s, first), face(s, second)],
        "operation": "new_body", "tangent_edges": "merge"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn added(s: &mut Setup, value: Value) -> FeatureUid {
    let uid = s.doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(
        status(&s.doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(&s.doc, uid)
    );
    uid
}

fn refused(s: &mut Setup, value: Value) -> String {
    s.doc
        .add_feature(&def(value), None)
        .unwrap_err()
        .to_string()
}

#[test]
fn keep_opening_reaches_the_kernels_loft_and_is_kept() {
    let mut s = setup();
    let (top, bottom) = (s.top.clone(), s.bottom.clone());
    // Off (left out): each face lofts its outer boundary, nothing saved.
    let plain = face_loft(&s, &top, &bottom, json!({}));
    let uid = added(&mut s, plain);
    let spec = last_loft(&s.doc);
    assert!(!spec.contains(" keep opening"), "{spec}");
    assert!(saved(&s.doc, uid).get("keep_opening").is_none());
    // On, free ends; a Tangent end at the last section, the reported edit;
    // the sections in the reverse order with the Tangent end at either.
    let cases = [
        (top.clone(), bottom.clone(), json!({})),
        (
            top.clone(),
            bottom.clone(),
            json!({"end_condition": {"type": "tangent", "weight": 1}}),
        ),
        (
            bottom.clone(),
            top.clone(),
            json!({"end_condition": {"type": "tangent", "weight": 1}}),
        ),
        (
            bottom.clone(),
            top.clone(),
            json!({"start_condition": {"type": "tangent", "weight": 1}}),
        ),
    ];
    let mut kept = None;
    for (first, second, mut extra) in cases {
        extra["keep_opening"] = json!(true);
        let value = face_loft(&s, &first, &second, extra);
        let uid = added(&mut s, value);
        let spec = last_loft(&s.doc);
        assert!(spec.contains(" keep opening"), "{spec}");
        assert!(
            spec.contains(&format!("face {first}; face {second}")),
            "{spec}"
        );
        assert_eq!(saved(&s.doc, uid)["keep_opening"], json!(true));
        kept = Some(uid);
    }
    let uid = kept.unwrap();
    // An earlier feature changed (the block's height): lofted again, still
    // keeping the opening.
    let before = lofts(&s.doc).len();
    command(
        &mut s.doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 30}),
    );
    assert_eq!(status(&s.doc, uid), FeatureStatus::Ok);
    let after = lofts(&s.doc);
    assert!(after.len() > before, "{after:?}");
    assert!(after.last().unwrap().contains(" keep opening"), "{after:?}");
    // Through saving and loading, the same.
    let text = s.doc.to_json();
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), text);
    assert_eq!(saved(&opened, uid)["keep_opening"], json!(true));
    // Turned off by an edit: the faces' outer boundaries again, the field
    // left out.
    let off = face_loft(
        &s,
        &bottom,
        &top,
        json!({"start_condition": {"type": "tangent", "weight": 1}}),
    );
    let reply = command(
        &mut s.doc,
        json!({"cmd": "edit_feature", "uid": uid.to_string(), "def": off}),
    );
    assert_eq!(status(&s.doc, uid), FeatureStatus::Ok, "{reply}");
    let spec = last_loft(&s.doc);
    assert!(!spec.contains(" keep opening"), "{spec}");
    assert!(saved(&s.doc, uid).get("keep_opening").is_none());
}

#[test]
fn keep_opening_is_refused_in_words_where_it_cannot_loft() {
    let mut s = setup();
    let (top, bottom, side) = (s.top.clone(), s.bottom.clone(), s.side.clone());
    let keep = |extra: Value| {
        let mut value = extra;
        value["keep_opening"] = json!(true);
        value
    };
    // A surface loft.
    let surface = face_loft(&s, &top, &bottom, keep(json!({"surface": true})));
    let error = refused(&mut s, surface);
    assert!(
        error.contains("a surface loft has no opening to keep"),
        "{error}"
    );
    // Three sections.
    let mut three = face_loft(&s, &top, &bottom, keep(json!({})));
    three["sections"]
        .as_array_mut()
        .unwrap()
        .push(face(&s, &side));
    let error = refused(&mut s, three);
    assert!(
        error.contains("sections 1, 2 and 3: keeping the opening needs exactly two sections"),
        "{error}"
    );
    // A sketch profile as a section.
    let mut profile = face_loft(&s, &top, &bottom, keep(json!({})));
    profile["sections"][0] = json!({"type": "profile", "sketch": "F1", "region": s.region});
    let error = refused(&mut s, profile);
    assert!(
        error.contains("section 1: keeping the opening needs a face of a body"),
        "{error}"
    );
    // A closed loft (ruled, so that two sections may close).
    let closed = face_loft(
        &s,
        &top,
        &bottom,
        keep(json!({"closed": true, "ruled": true})),
    );
    let error = refused(&mut s, closed);
    assert!(
        error.contains("keeping the opening needs an open loft without rails or a center line"),
        "{error}"
    );
    // A Smooth end, and Tangent at both ends.
    let ends = [
        json!({"end_condition": {"type": "smooth", "weight": 1}}),
        json!({"start_condition": {"type": "tangent", "weight": 1},
               "end_condition": {"type": "tangent", "weight": 1}}),
    ];
    for extra in ends {
        let value = face_loft(&s, &top, &bottom, keep(extra));
        let error = refused(&mut s, value);
        assert!(
            error.contains("keeping the opening takes free ends or a tangent end at one of them"),
            "{error}"
        );
    }
    // Nothing reached the kernel's loft.
    assert!(lofts(&s.doc).is_empty(), "{:?}", lofts(&s.doc));
}
