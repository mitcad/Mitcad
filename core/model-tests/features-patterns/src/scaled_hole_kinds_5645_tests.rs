// SPDX-License-Identifier: MIT
//! Size per Step copies of tapped, press-fit and nut-pocket holes and of
//! holes with a cut scope (mitcad#5645, a follow-up of mitcad#5626), with
//! the mock kernel: a Rectangular Pattern of each, Size per Step 90 and
//! 120, builds every copy again at its place, its start on the face where
//! the original starts, its extent (Through All) or depth its own, and its
//! diameters scaled: a tapped hole's thread takes the size of its series
//! at or below the scaled one (its bore that size's minor diameter), a
//! press fit keeps its interference, a nut pocket keeps its depth and
//! scales its width across the flats. A copy whose thread has no size
//! that small is left out with a warning.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::thread_table::{ThreadStandard, lookup, size_at_most};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{FeatureDef, Transform, ValueInput};

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A hole into the block's top at (8, 20), Through All, with `extra`'s
/// values (its diameter, thread, press fit or kind).
fn top_hole(extra: Value) -> Value {
    let mut hole = json!({"type": "hole",
        "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[8, 20, 20]]},
        "diameter": 6, "extent": {"type": "through_all"}});
    for (key, value) in extra.as_object().expect("an object") {
        hole[key] = value.clone();
    }
    hole
}

/// A rectangular pattern of `feature` along X: `quantity` copies
/// `spacing` apart, each `size_step` % of the one before.
fn pattern(feature: &str, quantity: u32, spacing: f64, size_step: f64) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [feature]},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": quantity,
                          "distance": spacing, "size_step": size_step},
           "distance_type": "spacing", "compute": "adjust"})
}

/// A hole the mock kernel built: its start, its axis, its diameter and its
/// spec.
struct Built {
    at: [f64; 3],
    direction: [f64; 3],
    diameter: f64,
    spec: String,
}

/// The numbers of `text` up to its first `]`, comma separated.
fn numbers(text: &str) -> Vec<f64> {
    text.split(']')
        .next()
        .unwrap()
        .split(',')
        .map(|n| n.trim().parse().expect("a number"))
        .collect()
}

/// The number after `key` in `spec`.
fn value_after(spec: &str, key: &str) -> f64 {
    spec.split(key)
        .nth(1)
        .and_then(|rest| {
            let end = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e'))
                .unwrap_or(rest.len());
            rest[..end].parse().ok()
        })
        .unwrap_or_else(|| panic!("no {key} in {spec}"))
}

/// The holes the mock kernel built from `from` on.
fn holes_since(doc: &Document<MockKernel>, from: usize) -> Vec<Built> {
    let specs = doc.kernel().specs.borrow();
    specs[from..]
        .iter()
        .filter(|spec| spec.starts_with("hole "))
        .map(|spec| {
            // `hole F3 at [([x, y, z], [dx, dy, dz])] diameter d ...`
            let at = spec.split("at [([").nth(1).expect("a position");
            let origin = numbers(at);
            let direction = numbers(at.split("], [").nth(1).expect("a direction"));
            Built {
                at: [origin[0], origin[1], origin[2]],
                direction: [direction[0], direction[1], direction[2]],
                diameter: value_after(spec, "diameter "),
                spec: spec.clone(),
            }
        })
        .collect()
}

/// The copy built at x = `x`.
fn copy_at(built: &[Built], x: f64) -> &Built {
    built.iter().find(|b| near(b.at[0], x)).unwrap_or_else(|| {
        let specs: Vec<&str> = built.iter().map(|b| b.spec.as_str()).collect();
        panic!("no hole built at x = {x}: {specs:?}")
    })
}

/// Adds the pattern of Hole (F3) at `size_step` (copies 14 apart from
/// x = 8), or sets it to that; checks it computes and gives the holes it
/// built.
fn patterned(
    doc: &mut Document<MockKernel>,
    uid: Option<FeatureUid>,
    quantity: u32,
    size_step: f64,
) -> (FeatureUid, Vec<Built>) {
    let from = doc.kernel().specs.borrow().len();
    let value = pattern("F3", quantity, 14.0, size_step);
    let uid = match uid {
        Some(uid) => {
            doc.edit_feature(uid, &def(value)).unwrap();
            uid
        }
        None => add(doc, value),
    };
    assert_eq!(status(doc, uid), FeatureStatus::Ok, "{size_step} %");
    (uid, holes_since(doc, from))
}

/// Checks that copy `k` (at x = 8 + 14 k) starts on the top face, goes
/// Through All and is `diameter` across; gives its spec.
fn check_copy(built: &[Built], k: i32, diameter: f64) -> &str {
    let x = 8.0 + 14.0 * f64::from(k);
    let copy = copy_at(built, x);
    let spec = &copy.spec;
    assert!(
        near(copy.at[1], 20.0) && near(copy.at[2], 20.0),
        "copy {k} does not start on the top face: {spec}"
    );
    assert!(
        near(copy.direction[2], -1.0),
        "copy {k} does not go down: {spec}"
    );
    assert!(
        spec.contains("through 1 bodies"),
        "copy {k} does not go Through All: {spec}"
    );
    assert!(
        near(copy.diameter, diameter),
        "copy {k} is {} across, not {diameter}: {spec}",
        copy.diameter
    );
    spec
}

fn minor(designation: &str) -> f64 {
    lookup(ThreadStandard::IsoMetric, designation)
        .unwrap()
        .minor
}

#[test]
fn scaled_copies_of_a_tapped_hole_go_through_at_the_next_smaller_size() {
    let mut b = block();
    let doc = &mut b.doc;
    let hole = add(
        doc,
        top_hole(json!({"thread": {"designation": "M10", "class": "6H"}})),
    );
    assert_eq!(status(doc, hole), FeatureStatus::Ok);

    // 90 %: 9, 8.1 and 7.29 mm on the major diameter take M9, M8 and M7
    // at their coarse pitch, each through the block.
    let (uid, built) = patterned(doc, None, 4, 90.0);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    for (k, size) in [(1, "M9x1.25"), (2, "M8x1.25"), (3, "M7x1")] {
        check_copy(&built, k, minor(size));
    }

    // 120 %: 12, 14.4 and 17.28 mm take M12, M14 and M17.
    let (uid, built) = patterned(doc, Some(uid), 4, 120.0);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    for (k, size) in [(1, "M12x1.75"), (2, "M14x2"), (3, "M17x1.5")] {
        check_copy(&built, k, minor(size));
    }

    // 100 %: the copies as before, none built again.
    let (_, built) = patterned(doc, Some(uid), 4, 100.0);
    assert!(
        built.iter().all(|b| near(b.diameter, minor("M10x1.5"))),
        "100 % built other holes"
    );
}

#[test]
fn a_scaled_copy_with_no_thread_size_that_small_is_left_out_with_a_warning() {
    let mut b = block();
    let doc = &mut b.doc;
    add(doc, top_hole(json!({"thread": {"designation": "M1.2"}})));
    // 90 %: copy 1 (1.08 mm) takes M1, copy 2 (0.972 mm) has no size.
    let (uid, built) = patterned(doc, None, 3, 90.0);
    check_copy(&built, 1, minor("M1x0.25"));
    assert!(
        built.iter().all(|b| !near(b.at[0], 36.0)),
        "copy 2 was built"
    );
    let warnings = doc.warnings(uid);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].starts_with("copy 2 is left out: its thread has no standard size"),
        "{warnings:?}"
    );
}

#[test]
fn scaled_copies_of_a_nut_pocket_keep_its_depth() {
    let mut b = block();
    let doc = &mut b.doc;
    add(
        doc,
        top_hole(json!({"diameter": 3.4,
                        "kind": {"type": "nut_pocket", "across_flats": 6, "depth": 3}})),
    );
    for size_step in [90.0, 120.0] {
        let s: f64 = size_step / 100.0;
        let (uid, built) = patterned(doc, None, 3, size_step);
        assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
        for k in 1..=2 {
            let factor = s.powi(k);
            let spec = check_copy(&built, k, 3.4 * factor);
            let pocket = spec.split("NutPocket").nth(1).expect("a nut pocket");
            assert!(
                near(value_after(pocket, "across_flats: "), 6.0 * factor),
                "{size_step} %: copy {k}'s pocket is not scaled across the flats: {spec}"
            );
            assert!(
                near(value_after(pocket, "depth: "), 3.0),
                "{size_step} %: copy {k}'s pocket is not 3 deep: {spec}"
            );
        }
        doc.undo();
    }
}

#[test]
fn scaled_copies_of_a_press_fit_keep_its_interference() {
    let mut b = block();
    let doc = &mut b.doc;
    add(
        doc,
        top_hole(json!({"press_fit": {"shape": "hex", "interference": 0.2}})),
    );
    for size_step in [90.0, 120.0] {
        let s: f64 = size_step / 100.0;
        let (uid, built) = patterned(doc, None, 3, size_step);
        assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
        for k in 1..=2 {
            let diameter = 6.0 * s.powi(k);
            let spec = check_copy(&built, k, diameter);
            assert!(
                near(value_after(spec, "inscribed "), diameter - 0.2),
                "{size_step} %: copy {k}'s flats are not 0.2 inside its diameter: {spec}"
            );
        }
        doc.undo();
    }
}

/// Part's box: 50 × 50 × 20 at its origin.
fn part_box() -> FeatureDef<ValueInput> {
    def(
        json!({"type": "box", "plane": "xy", "length": 50, "width": 50, "height": 20,
               "operation": "new_body"}),
    )
}

#[test]
fn scaled_copies_of_a_hole_with_a_cut_scope_go_through() {
    let mut doc = Document::new(MockKernel::default());
    let (part, part_at) = doc
        .create_component(
            Some("Part"),
            Transform::translation([100.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    assert_eq!((part, part_at), (ComponentUid(1), OccurrenceUid(1)));
    doc.add_feature(&part_box(), None).unwrap();
    // A hole of Part's own (its scope includes Part alone), up from its
    // bottom (XY, turned round) at (10, 25), through it.
    let hole = add(
        &mut doc,
        json!({"type": "hole",
            "placement": {"type": "plane", "plane": "xy", "points": [[10, 25, 0]]},
            "flip": true, "diameter": 6, "extent": {"type": "through_all"},
            "cut_scope": {"context": {"component": "C1", "occurrence": "O1"},
                "targets": {"type": "explicit",
                    "included": [{"component": "C1", "occurrence": "O1"}]}}}),
    );
    assert_eq!(status(&doc, hole), FeatureStatus::Ok);
    let feature = hole.to_string();
    for size_step in [90.0, 120.0] {
        let s: f64 = size_step / 100.0;
        let from = doc.kernel().specs.borrow().len();
        let uid = add(&mut doc, pattern(&feature, 3, 15.0, size_step));
        assert_eq!(status(&doc, uid), FeatureStatus::Ok, "{size_step} %");
        assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
        let built = holes_since(&doc, from);
        for k in 1..=2 {
            let copy = copy_at(&built, 10.0 + 15.0 * f64::from(k));
            let spec = &copy.spec;
            assert!(
                near(copy.at[1], 25.0) && near(copy.at[2], 0.0),
                "{size_step} %: copy {k} does not start on the bottom: {spec}"
            );
            assert!(
                near(copy.direction[2], 1.0),
                "{size_step} %: copy {k} does not go up: {spec}"
            );
            assert!(
                spec.contains("through"),
                "{size_step} %: copy {k} does not go Through All: {spec}"
            );
            assert!(
                near(copy.diameter, 6.0 * s.powi(k)),
                "{size_step} %: copy {k} is not scaled: {spec}"
            );
        }
        doc.undo();
    }
}

#[test]
fn a_scaled_thread_keeps_its_series() {
    let size = |standard, designation: &str, factor: f64| {
        let data = lookup(standard, designation).unwrap();
        size_at_most(&data, data.major * factor).map(|d| d.designation)
    };
    let iso = ThreadStandard::IsoMetric;
    // Coarse stays coarse, a fine pitch the nearest fine pitch.
    assert_eq!(size(iso, "M10", 0.9).as_deref(), Some("M9x1.25"));
    assert_eq!(size(iso, "M10x1", 0.9).as_deref(), Some("M9x1"));
    assert_eq!(size(iso, "M10x1.5", 1.2).as_deref(), Some("M12x1.75"));
    assert_eq!(size(iso, "M1", 0.9), None);
    // UNC stays UNC, a pipe thread a pipe thread.
    let unc = size(ThreadStandard::Unified, "1/2-13 UNC", 0.9).unwrap();
    assert!(unc.ends_with(" UNC"), "{unc}");
    let pipe = size(ThreadStandard::Whitworth, "G 1/2", 0.9).unwrap();
    assert!(pipe.starts_with("G "), "{pipe}");
}
