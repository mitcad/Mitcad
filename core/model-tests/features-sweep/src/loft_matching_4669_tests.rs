// SPDX-License-Identifier: MIT
//! A loft's matching points, tangency at inner sections and connection
//! lines (mitcad#4669) in documents with the mock kernel: matching points
//! reach the kernel's loft as one point per section (a point section's own
//! point there), a surface loft of curves with them goes to the kernel's
//! `loft` (never `loft_sheet`), open curves with one match and with two and
//! Reverse Edge Pairing too (mitcad#6198), so do those of a ruled loft
//! through three sections, open and closed, and of a hollow loft, and they
//! are refused with rails, along a center line and with a wrong number of
//! points; inner sections crossed at right angles reach the kernel by their
//! indices, along rails too, and are refused at the first or last section,
//! twice, in a ruled loft, along a center line and at a chain of a body's
//! edges; both fields are
//! saved and read back; the preview reports the loft's connection lines,
//! which the loft panel draws. The geometry (the sections matched at the
//! points, the derivative across a crossed section along its normal, the
//! connection lines of the built loft) is checked in
//! `geometry.loft_matching`.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

/// The lofts the kernel was asked for, `loft …` and `loft_sheet(…)`.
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

fn feature_def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    answer["def"].clone()
}

/// Sketch1 (F1) on XY: a 40 mm circle (c1); Plane1 (F2) 30 mm up with
/// Sketch2 (F3): a 24 mm circle; Plane2 (F4) 60 mm up with Sketch3 (F5):
/// a 30 mm circle. Every circle's region is `r{c1}`.
fn circles() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 40},
            {"cmd": "add_feature", "def": {"type": "construction_plane",
              "definition": {"type": "offset", "plane": "xy", "distance": 30}}},
            {"cmd": "sketch.create", "plane": "F2"},
            {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 24},
            {"cmd": "add_feature", "def": {"type": "construction_plane",
              "definition": {"type": "offset", "plane": "xy", "distance": 60}}},
            {"cmd": "sketch.create", "plane": "F4"},
            {"cmd": "sketch.add_circle", "sketch": "F5", "center": [0, 0], "diameter": 30},
        ]),
    );
    doc
}

fn profile(sketch: &str) -> Value {
    json!({"type": "profile", "sketch": sketch, "region": "r{c1}"})
}

fn fixed(point: [f64; 3]) -> Value {
    json!({"point": point})
}

fn loft(sections: Value, extra: Value) -> Value {
    let mut value = json!({"type": "loft", "sections": sections, "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, String> {
    doc.add_feature(&def(value), None)
        .map(|added| added.uid)
        .map_err(|e| e.to_string())
}

#[test]
fn matching_points_reach_the_kernel_one_per_section() {
    let mut doc = circles();
    let uid = add(
        &mut doc,
        loft(
            json!([profile("F1"), profile("F3")]),
            json!({"matching": [
                {"points": [fixed([20.0, 0.0, 0.0]), fixed([0.0, 12.0, 30.0])]},
                {"points": [fixed([-20.0, 0.0, 0.0]), fixed([0.0, -12.0, 30.0])]}]}),
        ),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = last_loft(&doc);
    assert!(
        spec.ends_with(" match 20 0 0 / 0 12 30 match -20 0 0 / 0 -12 30"),
        "{spec}"
    );
    // Saved and read back as written.
    let saved = feature_def(&doc, uid);
    assert_eq!(
        saved["matching"][1]["points"][1],
        json!({"point": [0.0, -12.0, 30.0]})
    );
}

#[test]
fn a_point_section_brings_its_own_point_to_each_match() {
    let mut doc = circles();
    let apex = json!({"type": "point", "point": {"point": [0, 0, 50]}});
    let uid = add(
        &mut doc,
        loft(
            json!([profile("F1"), apex]),
            json!({"matching": [{"points": [fixed([20.0, 0.0, 0.0])]}]}),
        ),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = last_loft(&doc);
    assert!(spec.ends_with(" match 20 0 0 / 0 0 50"), "{spec}");
}

#[test]
fn a_surface_loft_of_curves_with_matching_points_goes_to_the_kernels_loft() {
    let mut doc = circles();
    let curves = |sketch: &str| json!({"type": "curves", "sketch": sketch, "curves": ["c1"]});
    let uid = add(
        &mut doc,
        loft(
            json!([curves("F1"), curves("F3")]),
            json!({"surface": true,
                   "matching": [{"points": [fixed([20.0, 0.0, 0.0]), fixed([12.0, 0.0, 30.0])]}]}),
        ),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = last_loft(&doc);
    assert!(spec.starts_with("loft "), "{spec}");
    assert!(spec.contains(" surface"), "{spec}");
    assert!(spec.ends_with(" match 20 0 0 / 12 0 30"), "{spec}");
}

#[test]
fn matching_points_are_refused_where_they_cannot_match() {
    let mut doc = circles();
    let two = json!([profile("F1"), profile("F3")]);
    // One point short.
    let short = add(
        &mut doc,
        loft(
            two.clone(),
            json!({"matching": [{"points": [fixed([20.0, 0.0, 0.0])]}]}),
        ),
    )
    .unwrap_err();
    assert!(
        short.contains(
            "matching point 1: it needs a point on each of the 2 sections that are not points, \
             in their order"
        ),
        "{short}"
    );
    let pair = json!([{"points": [fixed([20.0, 0.0, 0.0]), fixed([12.0, 0.0, 30.0])]}]);
    // Rails match the sections themselves.
    let railed = add(
        &mut doc,
        loft(
            two.clone(),
            json!({"matching": pair,
                   "rails": [{"sketch": "F1", "curves": ["c1"]}]}),
        ),
    )
    .unwrap_err();
    assert!(
        railed.contains("a loft matches its sections by its rails or by matching points, not both"),
        "{railed}"
    );
    // Along a center line, whose sweep matches the sections itself.
    let along = add(
        &mut doc,
        loft(
            two.clone(),
            json!({"matching": pair, "centerline": {"sketch": "F1", "curves": ["c1"]}}),
        ),
    )
    .unwrap_err();
    assert!(
        along.contains("matching points of a loft along a center line"),
        "{along}"
    );
    // Two sections ruled are matched as a smooth loft through them is.
    let two_ruled = add(
        &mut doc,
        loft(two, json!({"ruled": true, "matching": pair})),
    )
    .unwrap();
    assert_eq!(doc.status(two_ruled), Some(&FeatureStatus::Ok));
}

#[test]
fn inner_sections_crossed_at_right_angles_reach_the_kernel() {
    let mut doc = circles();
    let three = json!([profile("F1"), profile("F3"), profile("F5")]);
    let uid = add(
        &mut doc,
        loft(three.clone(), json!({"inner_tangency": [1]})),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = last_loft(&doc);
    assert!(spec.ends_with(" perpendicular at 1"), "{spec}");
    assert_eq!(feature_def(&doc, uid)["inner_tangency"], json!([1]));
    // The first and the last section take end conditions.
    for index in [0, 2] {
        let refused = add(
            &mut doc,
            loft(three.clone(), json!({"inner_tangency": [index]})),
        )
        .unwrap_err();
        assert!(
            refused.contains(&format!(
                "tangency at inner sections: section {} is not an inner section",
                index + 1
            )),
            "{refused}"
        );
    }
    let twice = add(
        &mut doc,
        loft(three.clone(), json!({"inner_tangency": [1, 1]})),
    )
    .unwrap_err();
    assert!(
        twice.contains("tangency at inner sections: section 2 is listed more than once"),
        "{twice}"
    );
    let ruled = add(
        &mut doc,
        loft(three, json!({"ruled": true, "inner_tangency": [1]})),
    )
    .unwrap_err();
    assert!(
        ruled.contains("a ruled loft runs straight between its sections"),
        "{ruled}"
    );
}

/// Sketch1 (F1) on XY: the line c1 from (0, 0) to (40, 0); Plane1 (F2)
/// 30 mm up with Sketch2 (F3): the line c1 from (20, -20) to (20, 20).
fn open_lines() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [40, 0]},
            {"cmd": "add_feature", "def": {"type": "construction_plane",
              "definition": {"type": "offset", "plane": "xy", "distance": 30}}},
            {"cmd": "sketch.create", "plane": "F2"},
            {"cmd": "sketch.add_line", "sketch": "F3", "start": [20, -20], "end": [20, 20]},
        ]),
    );
    doc
}

#[test]
fn open_curves_with_one_match_and_with_two_reach_the_kernels_loft() {
    let mut doc = open_lines();
    let sections = json!([
        {"type": "curves", "sketch": "F1", "curves": ["c1"]},
        {"type": "curves", "sketch": "F3", "curves": ["c1"]}]);
    let one = json!({"points": [fixed([10.0, 0.0, 0.0]), fixed([20.0, 10.0, 30.0])]});
    let other = json!({"points": [fixed([40.0, 0.0, 0.0]), fixed([20.0, -20.0, 30.0])]});
    let first = " match 10 0 0 / 20 10 30";
    for (matching, reverse, end) in [
        (json!([one]), false, first.to_owned()),
        (json!([one]), true, first.to_owned()),
        (
            json!([one, other]),
            false,
            format!("{first} match 40 0 0 / 20 -20 30"),
        ),
    ] {
        let uid = add(
            &mut doc,
            loft(
                sections.clone(),
                json!({"surface": true, "matching": matching, "reverse_pairing": reverse}),
            ),
        )
        .unwrap();
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        let spec = last_loft(&doc);
        assert!(spec.starts_with("loft "), "{spec}");
        assert!(spec.contains(" surface"), "{spec}");
        assert!(spec.ends_with(&end), "{spec}");
        assert_eq!(feature_def(&doc, uid)["matching"], matching);
    }
}

#[test]
fn ruled_lofts_through_three_sections_take_matching_points() {
    let mut doc = circles();
    let three = json!([profile("F1"), profile("F3"), profile("F5")]);
    for closed in [false, true] {
        let uid = add(
            &mut doc,
            loft(
                three.clone(),
                json!({"ruled": true, "closed": closed, "matching": [{"points": [
                    fixed([20.0, 0.0, 0.0]), fixed([12.0, 0.0, 30.0]), fixed([15.0, 0.0, 60.0])]}]}),
            ),
        )
        .unwrap();
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        let spec = last_loft(&doc);
        assert!(
            spec.contains(&format!(" ruled true closed {closed} ")),
            "{spec}"
        );
        assert!(
            spec.ends_with(" match 20 0 0 / 12 0 30 / 15 0 60"),
            "{spec}"
        );
    }
}

#[test]
fn a_hollow_loft_takes_matching_points() {
    // Rings: a second circle (c2) in Sketch1 and Sketch2.
    let mut doc = circles();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 20},
            {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 10},
        ]),
    );
    let uid = add(
        &mut doc,
        loft(
            json!([profile("F1"), profile("F3")]),
            json!({"matching": [
                {"points": [fixed([20.0, 0.0, 0.0]), fixed([0.0, 12.0, 30.0])]},
                {"points": [fixed([10.0, 0.0, 0.0]), fixed([0.0, 5.0, 30.0])]}]}),
        ),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = last_loft(&doc);
    assert!(
        spec.ends_with(" match 20 0 0 / 0 12 30 match 10 0 0 / 0 5 30"),
        "{spec}"
    );
}

#[test]
fn a_loft_along_rails_may_cross_an_inner_section_at_right_angles() {
    let mut doc = circles();
    let three = json!([profile("F1"), profile("F3"), profile("F5")]);
    let uid = add(
        &mut doc,
        loft(
            three.clone(),
            json!({"inner_tangency": [1], "rails": [
                {"start": [20, 0, 0], "end": [15, 0, 60]}]}),
        ),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = last_loft(&doc);
    assert!(spec.contains(" rails "), "{spec}");
    assert!(spec.ends_with(" perpendicular at 1"), "{spec}");
    // The sweep along a center line takes no direction at a section.
    let along = add(
        &mut doc,
        loft(
            three,
            json!({"inner_tangency": [1], "centerline": {"start": [0, 0, 0], "end": [0, 0, 60]}}),
        ),
    )
    .unwrap_err();
    assert!(
        along.contains("tangency at inner sections of a loft along a center line"),
        "{along}"
    );
}

#[test]
fn a_chain_of_edges_has_no_plane_to_cross_at_right_angles() {
    // The block (F1, F2, its body), two sketches of circles on XY (F3, F4).
    let b = block();
    let top = FaceName::end(b.extrude, b.region.clone());
    let mut doc = b.doc;
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create", "plane": "xy"},
            {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 10},
            {"cmd": "sketch.create", "plane": "xy"},
            {"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 0], "diameter": 20},
        ]),
    );
    let side = doc
        .body_shape(b.body)
        .unwrap()
        .faces
        .iter()
        .find(|face| face.to_string().contains(":side("))
        .cloned()
        .expect("a side face");
    let edge = EdgeName::new(top, side).to_string();
    let curves = |sketch: &str| json!({"type": "curves", "sketch": sketch, "curves": ["c1"]});
    let edges = json!({"type": "edges", "body": b.body, "edges": [edge]});
    let refused = add(
        &mut doc,
        loft(
            json!([curves("F3"), edges, curves("F4")]),
            json!({"surface": true, "inner_tangency": [1]}),
        ),
    )
    .unwrap_err();
    assert!(
        refused.contains(
            "section 2: tangency at an inner section needs a section that lies in a plane"
        ),
        "{refused}"
    );
}

#[test]
fn the_preview_reports_the_lofts_connection_lines() {
    let mut doc = circles();
    let command = json!({"cmd": "add_feature", "def": loft(
        json!([profile("F1"), profile("F3"), profile("F5")]), json!({}))});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    // The mock's lines: one from each section to the next.
    assert_eq!(
        report["preview_lines"],
        json!([
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]
        ])
    );
    // Made for the preview only, never in a plain recompute.
    let before = doc.kernel().count("loft_connections");
    assert!(before >= 1, "{before}");
    let uid = add(
        &mut doc,
        loft(json!([profile("F1"), profile("F3")]), json!({})),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(doc.kernel().count("loft_connections"), before);
}
