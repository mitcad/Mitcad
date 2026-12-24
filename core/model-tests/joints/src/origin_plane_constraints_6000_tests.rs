// SPDX-License-Identifier: MIT
//! Constraints between origin planes (mitcad#6000, cloud report #2317): a
//! component's YZ plane aligned with another component's YZ, and with the
//! assembly's own YZ, with the mock kernel. Each side is the occurrence's
//! path with the origin datum as its geometry (the root's own without a
//! path), resolved where that occurrence places it. The `constraint_row`
//! query gives Align for two origin planes (the application's Automatic
//! type), the moving component lies with its YZ on the other's (facing,
//! or the same way with `flip`) or `offset` above it, follows when the
//! other moves, and keeps that after the design is saved and reopened.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn assert_near(found: f64, wanted: f64, what: &str) {
    assert!(
        (found - wanted).abs() < 1e-6,
        "{what}: {found}, not {wanted}"
    );
}

/// A rigid placement turned by `degrees` about Z, then moved to `at`.
fn placed(at: Vec3, degrees: f64) -> Transform {
    Transform::translation(at)
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], degrees.to_radians()).unwrap())
}

/// An occurrence's YZ plane in the design: its origin and its normal.
fn yz_plane(doc: &Document<MockKernel>, o: OccurrenceUid) -> (Vec3, Vec3) {
    let placement = doc.placement(o).unwrap();
    (
        placement.apply_point([0.0; 3]),
        placement.apply_vector([1.0, 0.0, 0.0]),
    )
}

/// The design's own YZ plane.
const ROOT_YZ: (Vec3, Vec3) = ([0.0; 3], [1.0, 0.0, 0.0]);

/// A's YZ lies `offset` above `on` along its normal, facing it (or the
/// same way with `same_way`).
fn assert_aligned(a: (Vec3, Vec3), on: (Vec3, Vec3), offset: f64, same_way: bool, what: &str) {
    let apart = std::array::from_fn(|i| a.0[i] - on.0[i]);
    assert_near(dot(apart, on.1), offset, &format!("{what}: the offset"));
    assert_near(
        dot(a.1, on.1),
        if same_way { 1.0 } else { -1.0 },
        &format!("{what}: the normals"),
    );
}

/// Root with A:1 (free, turned 30 degrees about Z, at (40, 30, 10)) and
/// B:1 (grounded, turned a quarter about Z, at (-20, 5, 0)); the root
/// active. Neither holds geometry of its own: their origins are enough.
struct Rig {
    doc: Document<MockKernel>,
    a: OccurrenceUid,
    b: OccurrenceUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, a) = doc
        .create_component(Some("A"), placed([40.0, 30.0, 10.0], 30.0), false)
        .unwrap();
    let (_, b) = doc
        .create_component(Some("B"), placed([-20.0, 5.0, 0.0], 90.0), false)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(b, true).unwrap();
    Rig { doc, a, b }
}

/// A side on an occurrence's origin datum, or the root's own without one.
fn side(occurrence: Option<OccurrenceUid>, datum: &str) -> Value {
    match occurrence {
        Some(o) => json!({"occurrence": o.to_string(), "geometry": datum}),
        None => json!({"geometry": datum}),
    }
}

/// The type the application's Automatic row takes for two references:
/// the `constraint_row` query's first, with the kinds it read.
fn automatic(doc: &Document<MockKernel>, a: &Value, b: &Value) -> Value {
    query(doc, json!({"query": "constraint_row", "a": a, "b": b}))
}

fn add_set(doc: &mut Document<MockKernel>, row: Value) -> String {
    let set = run(doc, json!({"cmd": "add_constraint_set", "rows": [row]}));
    assert_eq!(set["solved"], true, "{set}");
    set["uid"].as_str().unwrap().to_owned()
}

#[test]
fn a_components_yz_aligns_with_another_components_yz() {
    let Rig { mut doc, a, b } = rig();
    let first = side(Some(a), "yz");
    let second = side(Some(b), "yz");
    let row = automatic(&doc, &first, &second);
    assert_eq!(row["type"], "align", "{row}");
    assert_eq!(row["kinds"], json!({"a": "plane", "b": "plane"}), "{row}");

    let set = add_set(
        &mut doc,
        json!({"type": "align", "offset": 0, "a": first, "b": second}),
    );
    assert_aligned(
        yz_plane(&doc, a),
        yz_plane(&doc, b),
        0.0,
        false,
        "A on B, facing",
    );
    // B grounded where it was.
    let (b_origin, _) = yz_plane(&doc, b);
    assert_near(b_origin[0], -20.0, "B stays");
    assert_near(b_origin[1], 5.0, "B stays");

    // Where B goes, A follows.
    doc.set_occurrence_grounded(b, false).unwrap();
    doc.set_occurrence_transform(b, placed([10.0, -40.0, 7.0], 45.0), false)
        .unwrap();
    doc.set_occurrence_grounded(b, true).unwrap();
    assert_aligned(
        yz_plane(&doc, a),
        yz_plane(&doc, b),
        0.0,
        false,
        "A follows B",
    );

    // Offset 12, the same way round.
    let mut def = query(&doc, json!({"query": "feature", "uid": set}))["def"].clone();
    def["rows"][0]["offset"] = json!(12);
    def["rows"][0]["flip"] = json!(true);
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": set, "def": def}),
    );
    assert_aligned(
        yz_plane(&doc, a),
        yz_plane(&doc, b),
        12.0,
        true,
        "A 12 mm off B",
    );
    // The sides are kept as paths with the origin datum.
    let def = query(&doc, json!({"query": "feature", "uid": set}))["def"].clone();
    assert_eq!(def["rows"][0]["a"]["geometry"], "yz", "{def}");
    assert_eq!(def["rows"][0]["a"]["occurrence"], a.to_string(), "{def}");
    assert_eq!(def["rows"][0]["b"]["occurrence"], b.to_string(), "{def}");

    // Saved and reopened: the same.
    let text = doc.to_json();
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_aligned(
        yz_plane(&reopened, a),
        yz_plane(&reopened, b),
        12.0,
        true,
        "reopened",
    );
}

#[test]
fn a_components_yz_aligns_with_the_assemblys_own_yz() {
    let Rig { mut doc, a, .. } = rig();
    let first = side(Some(a), "yz");
    let root = side(None, "yz");
    let row = automatic(&doc, &first, &root);
    assert_eq!(row["type"], "align", "{row}");
    assert_eq!(row["kinds"], json!({"a": "plane", "b": "plane"}), "{row}");

    let set = add_set(
        &mut doc,
        json!({"type": "align", "offset": 0, "a": first, "b": root}),
    );
    assert_aligned(yz_plane(&doc, a), ROOT_YZ, 0.0, false, "A on the root's YZ");
    // Saved without a path: the root's own geometry.
    let def = query(&doc, json!({"query": "feature", "uid": set}))["def"].clone();
    assert_eq!(def["rows"][0]["b"]["geometry"], "yz", "{def}");
    assert!(
        def["rows"][0]["b"]["occurrence"]
            .as_str()
            .is_none_or(str::is_empty),
        "{def}"
    );

    // Offset 25.
    let mut edited = def.clone();
    edited["rows"][0]["offset"] = json!(25);
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": set, "def": edited}),
    );
    assert_aligned(
        yz_plane(&doc, a),
        ROOT_YZ,
        25.0,
        false,
        "A 25 mm off the root's YZ",
    );

    let text = doc.to_json();
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_aligned(yz_plane(&reopened, a), ROOT_YZ, 25.0, false, "reopened");
}
