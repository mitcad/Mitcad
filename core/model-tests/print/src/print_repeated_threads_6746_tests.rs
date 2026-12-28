// SPDX-License-Identifier: MIT
//! Print Appearance's Threads where a pattern or mirror repeats a Thread
//! feature (mitcad#6746), with the mock kernel: it takes what the thread
//! makes at each copy, as on the original, of a modelled thread on a round
//! boss and a cosmetic one with an undercut and end chamfers in a hole,
//! repeated with the boss or hole or alone, and the copies of those faces
//! with the body. A boss or hole repeated without its thread is a plain one.
//!
//! The real kernel's: `cli.print_repeated_threads`
//! (`tools/cli/print-repeated-threads-test.py`).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Axis, Cylinder, Kernel};
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, PrintAppearance, PrintSmooth};
use mitcad_model_api::DocumentApi;

const BODY: &str = "F2.b0";
/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";
const BOSS: &str = "F4:side(c1)";
/// How far apart the copies are along X, the first at x 8.
const APART: f64 = 16.0;

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// A Rectangular Pattern of features: three along X.
fn along(features: &[&str]) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": features},
           "direction1": {"axis": "x", "quantity": 3, "distance": APART},
           "distance_type": "spacing"})
}

/// The face and its two copies by pattern `by`.
fn copies(by: &str, face: &str) -> [String; 3] {
    [
        face.to_owned(),
        format!("{by}:inst1({face})"),
        format!("{by}:inst2({face})"),
    ]
}

/// The faces are cylinders `radius` round, up from z 0, `APART` apart.
fn cylinders(doc: &Document<MockKernel>, faces: &[String], radius: f64, internal: bool) {
    let mut known = doc.kernel().face_cylinders.borrow_mut();
    for (face, k) in faces.iter().zip(0u32..) {
        known.insert(
            face.clone(),
            Cylinder {
                axis: Axis {
                    origin: [8.0 + APART * f64::from(k), 20.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                radius,
                length: 20.0,
                internal,
            },
        );
    }
}

/// The 60 x 40 x 20 block with a round boss (Sketch2 F3, Extrude2 F4) 10
/// across.
fn boss() -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_circle(sketch, [8.0, 20.0], &num(10.0))
        .unwrap()
        .region;
    let extrude = add(
        &mut doc,
        &json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                "extent": {"type": "distance", "distance": 30}, "operation": "join"}),
    );
    assert_eq!(extrude, FeatureUid(4));
    doc
}

/// A modelled M10x1.5 thread on the boss.
fn boss_thread() -> Value {
    json!({"type": "thread", "faces": [{"body": BODY, "face": BOSS}], "modeled": true,
           "thread": {"designation": "M10x1.5", "class": "6g"}, "chamfer": "both"})
}

/// The block with a plain Hole1 (F3) through it.
fn hole() -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    add(
        &mut doc,
        &json!({"type": "hole", "diameter": 8.376, "extent": {"type": "through_all"},
            "placement": {"type": "face", "body": BODY, "face": TOP,
                          "points": [[8, 20, 20]]}}),
    );
    doc
}

/// A cosmetic M10 thread in the hole with an undercut and end chamfers.
fn hole_thread() -> Value {
    json!({"type": "thread", "faces": [{"body": BODY, "face": WALL}], "location": "low_end",
           "thread": {"designation": "M10", "class": "6H"}, "chamfer": "both", "undercut": {}})
}

/// The names of the body's faces, and whether each is of the Threads kind.
fn kinds(doc: &Document<MockKernel>, body: &str) -> Vec<(String, bool)> {
    let body: BodyUid = body.parse().unwrap();
    let faces = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
    let on = doc
        .print_appearance_faces(body, &PrintAppearance::default(), false)
        .unwrap();
    faces
        .into_iter()
        .map(|face| face.names[0].clone())
        .zip(on.kinds)
        .map(|(face, kinds)| (face, kinds.contains(&PrintSmooth::Threads)))
        .collect()
}

/// The faces of the body that are of the Threads kind.
fn threads(doc: &Document<MockKernel>, body: &str) -> BTreeSet<String> {
    kinds(doc, body)
        .into_iter()
        .filter(|(_, threaded)| *threaded)
        .map(|(face, _)| face)
        .collect()
}

/// What thread or pattern `by` makes of `face`, by the roles.
fn made(by: &str, face: &str, roles: &[&str]) -> Vec<String> {
    roles
        .iter()
        .map(|role| format!("{by}:{role}({face})"))
        .collect()
}

const MODELLED: [&str; 3] = ["thread", "thread_chamfer_low", "thread_chamfer_high"];
const COSMETIC: [&str; 3] = [
    "thread_chamfer_low",
    "thread_chamfer_high",
    "thread_undercut",
];

/// A modelled thread's faces on `faces`: the first by `thread`, the others
/// by the pattern or mirror `by`.
fn modelled(thread: &str, by: &str, faces: &[String]) -> BTreeSet<String> {
    let own = made(thread, &faces[0], &MODELLED);
    let others = faces[1..].iter().flat_map(|f| made(by, f, &MODELLED));
    own.into_iter().chain(others).collect()
}

/// A cosmetic thread's: the walls themselves too.
fn cosmetic(thread: &str, by: &str, faces: &[String]) -> BTreeSet<String> {
    let own = made(thread, &faces[0], &COSMETIC);
    let others = faces[1..].iter().flat_map(|f| made(by, f, &COSMETIC));
    let walls = faces.iter().cloned();
    own.into_iter().chain(others).chain(walls).collect()
}

/// Checks that the body has copies of `face` by `by` and that Threads takes
/// none of them.
fn plain_copies(doc: &Document<MockKernel>, by: &str, face: &str) {
    let faces = kinds(doc, BODY);
    let copy = format!("{by}:inst1({face})");
    let found = faces.iter().find(|(name, _)| *name == copy);
    assert_eq!(found, Some(&(copy.clone(), false)), "{faces:?}");
}

#[test]
fn threads_takes_a_modelled_thread_on_every_copy_of_its_boss() {
    let mut doc = boss();
    let bosses = copies("F6", BOSS);
    cylinders(&doc, &bosses, 5.0, false);
    assert_eq!(add(&mut doc, &boss_thread()), FeatureUid(5));
    assert_eq!(threads(&doc, BODY), modelled("F5", "F6", &bosses[..1]));

    assert_eq!(add(&mut doc, &along(&["F4", "F5"])), FeatureUid(6));
    let all = modelled("F5", "F6", &bosses);
    assert_eq!(threads(&doc, BODY), all);

    // The body copied after that has the copies of the same faces.
    add(
        &mut doc,
        &json!({"type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": [BODY]},
                "direction1": {"axis": "x", "quantity": 2, "distance": 100},
                "distance_type": "spacing"}),
    );
    let copied: BTreeSet<String> = all.iter().map(|f| format!("F7:inst1({f})")).collect();
    assert_eq!(threads(&doc, "F7.b0"), copied);
    assert_eq!(threads(&doc, BODY), all);
}

#[test]
fn threads_takes_the_grooves_and_chamfers_of_every_copy_of_a_hole() {
    let mut doc = hole();
    let walls = copies("F5", WALL);
    // (The second pattern, below, may have the next number.)
    for by in ["F5", "F6"] {
        cylinders(&doc, &copies(by, WALL), 4.188, true);
    }
    assert_eq!(add(&mut doc, &hole_thread()), FeatureUid(4));
    assert_eq!(threads(&doc, BODY), cosmetic("F4", "F5", &walls[..1]));

    assert_eq!(add(&mut doc, &along(&["F3", "F4"])), FeatureUid(5));
    assert_eq!(threads(&doc, BODY), cosmetic("F4", "F5", &walls));
    doc.undo();

    // The same by a table's rows.
    let rows = json!([[APART], [2.0 * APART]]);
    let table = json!({"cmd": "set_table", "name": "Rows",
        "table": {"columns": [{"name": "X", "unit": "mm"}], "rows": rows}});
    doc.command(&table.to_string()).unwrap();
    let pattern = add(
        &mut doc,
        &json!({"type": "table_pattern", "table": "Rows", "placement": {"x": "X"},
                "objects": {"type": "features", "features": ["F3", "F4"]}, "variables": {}}),
    )
    .to_string();
    let walls = copies(&pattern, WALL);
    assert_eq!(threads(&doc, BODY), cosmetic("F4", &pattern, &walls));
}

#[test]
fn threads_takes_the_thread_of_a_mirrored_boss() {
    let mut doc = boss();
    let bosses = copies("F6", BOSS);
    cylinders(&doc, &bosses, 5.0, false);
    add(&mut doc, &boss_thread());
    let mirror = json!({"type": "mirror",
        "objects": {"type": "features", "features": ["F4", "F5"]},
        "plane": {"origin": [16, 0, 0], "normal": [1, 0, 0]}});
    assert_eq!(add(&mut doc, &mirror), FeatureUid(6));
    assert_eq!(threads(&doc, BODY), modelled("F5", "F6", &bosses[..2]));
}

#[test]
fn threads_takes_a_modelled_thread_repeated_alone() {
    let mut doc = boss();
    let bosses = copies("F5", BOSS);
    cylinders(&doc, &bosses, 5.0, false);
    // The plain boss three times, the thread on the first, then the thread
    // alone at the same places.
    assert_eq!(add(&mut doc, &along(&["F4"])), FeatureUid(5));
    assert_eq!(add(&mut doc, &boss_thread()), FeatureUid(6));
    assert_eq!(threads(&doc, BODY), modelled("F6", "F7", &bosses[..1]));
    assert_eq!(add(&mut doc, &along(&["F6"])), FeatureUid(7));
    assert_eq!(threads(&doc, BODY), modelled("F6", "F7", &bosses));
}

#[test]
fn threads_leaves_a_boss_or_hole_repeated_without_its_thread() {
    let mut doc = boss();
    let bosses = copies("F6", BOSS);
    cylinders(&doc, &bosses, 5.0, false);
    add(&mut doc, &boss_thread());
    add(&mut doc, &along(&["F4"]));
    plain_copies(&doc, "F6", BOSS);
    assert_eq!(threads(&doc, BODY), modelled("F5", "F6", &bosses[..1]));

    let mut doc = hole();
    let walls = copies("F5", WALL);
    cylinders(&doc, &walls, 4.188, true);
    add(&mut doc, &hole_thread());
    add(&mut doc, &along(&["F3"]));
    plain_copies(&doc, "F5", WALL);
    assert_eq!(threads(&doc, BODY), cosmetic("F4", "F5", &walls[..1]));
}
