// SPDX-License-Identifier: MIT
//! Print Appearance's Threads where a pattern or mirror repeats a cosmetic
//! Thread feature alone (mitcad#6744), with the mock kernel: it takes the
//! faces the thread is put on by their places (here the other holes of an
//! earlier pattern of the plain hole, whose names do not tell of it), what
//! the thread made of them, and their copies with the body; also of a linked
//! design's body, which has the faces without their features.
//!
//! The real kernel's: `cli.print_appearance`
//! (`tools/cli/print-appearance-test.py`).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Axis, Cylinder, Kernel};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{
    Document, FeatureStatus, FileFormat, InsertOptions, PrintAppearance, PrintSmooth,
};
use mitcad_model_api::DocumentApi;

const BODY: &str = "F2.b0";
/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";
/// How far apart the four holes are along X, the first at x 8.
const APART: f64 = 12.0;

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

fn features(uids: &[&str]) -> Value {
    json!({"type": "features", "features": uids})
}

/// A Rectangular Pattern of `objects`: `quantity` along X, `distance` apart.
fn along(objects: &Value, quantity: u32, distance: f64) -> Value {
    json!({"type": "rectangular_pattern", "objects": objects,
           "direction1": {"axis": "x", "quantity": quantity, "distance": distance},
           "distance_type": "spacing"})
}

/// The wall of the `k`th hole by its name: the copies are Pattern1's (F4).
fn hole(k: u32) -> String {
    if k == 0 {
        WALL.to_owned()
    } else {
        format!("F4:inst{k}({WALL})")
    }
}

fn holes(of: impl IntoIterator<Item = u32>) -> BTreeSet<String> {
    of.into_iter().map(hole).collect()
}

/// The four holes' walls as the cylinders they are, up from z 0.
fn give_walls(doc: &Document<MockKernel>) {
    for k in 0..4 {
        doc.kernel().face_cylinders.borrow_mut().insert(
            hole(k),
            Cylinder {
                axis: Axis {
                    origin: [8.0 + APART * f64::from(k), 20.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                radius: 4.188,
                length: 20.0,
                internal: true,
            },
        );
    }
}

/// The 60 x 40 x 20 block with a plain Hole1 (F3) through it at (8, 20),
/// Pattern1 (F4) of it, four in all, and a cosmetic M10 Thread1 (F5) on the
/// first hole's wall, with the fields `more` besides.
fn threaded(more: &Value) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    give_walls(&doc);
    add(
        &mut doc,
        &json!({"type": "hole", "diameter": 8.376, "extent": {"type": "through_all"},
            "placement": {"type": "face", "body": BODY, "face": TOP,
                          "points": [[8, 20, 20]]}}),
    );
    add(&mut doc, &along(&features(&["F3"]), 4, APART));
    let mut thread = json!({"type": "thread", "faces": [{"body": BODY, "face": WALL}],
                            "location": "low_end",
                            "thread": {"designation": "M10", "class": "6H"}});
    for (key, value) in more.as_object().unwrap() {
        thread[key] = value.clone();
    }
    assert_eq!(add(&mut doc, &thread), FeatureUid(5));
    doc
}

/// The names of the body's faces, and whether each is of the Threads kind.
fn kinds(doc: &Document<MockKernel>, body: BodyUid) -> Vec<(String, bool)> {
    let faces = doc
        .kernel()
        .faces(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .map(|face| face.names[0].clone());
    let (setting, inherited) = doc
        .print_appearance(body)
        .map_or((PrintAppearance::default(), false), |(own, inherited)| {
            (own.clone(), inherited)
        });
    let on = doc
        .print_appearance_faces(body, &setting, inherited)
        .unwrap();
    faces
        .zip(on.kinds)
        .map(|(face, kinds)| (face, kinds.contains(&PrintSmooth::Threads)))
        .collect()
}

/// The faces of the body that are of the Threads kind.
fn threads(doc: &Document<MockKernel>, body: &str) -> BTreeSet<String> {
    kinds(doc, body.parse().unwrap())
        .into_iter()
        .filter(|(_, threaded)| *threaded)
        .map(|(face, _)| face)
        .collect()
}

#[test]
fn threads_takes_the_holes_a_pattern_of_the_thread_alone_goes_on() {
    let mut doc = threaded(&json!({}));
    assert_eq!(threads(&doc, BODY), holes([0]));
    add(&mut doc, &along(&features(&["F5"]), 4, APART));
    assert_eq!(threads(&doc, BODY), holes(0..4));

    // Without the pattern the first hole alone, as before.
    doc.undo();
    assert_eq!(threads(&doc, BODY), holes([0]));

    // On fewer places than there are holes: the last stays a plain one.
    add(&mut doc, &along(&features(&["F5"]), 3, APART));
    assert_eq!(threads(&doc, BODY), holes(0..3));
}

#[test]
fn threads_takes_the_holes_of_a_table_pattern_and_of_a_mirror() {
    let mut doc = threaded(&json!({}));
    let rows = json!([[APART], [2.0 * APART], [3.0 * APART]]);
    let table = json!({"cmd": "set_table", "name": "Rows",
        "table": {"columns": [{"name": "X", "unit": "mm"}], "rows": rows}});
    doc.command(&table.to_string()).unwrap();
    add(
        &mut doc,
        &json!({"type": "table_pattern", "objects": features(&["F5"]), "table": "Rows",
                "placement": {"x": "X"}, "variables": {}}),
    );
    assert_eq!(threads(&doc, BODY), holes(0..4));

    doc.undo();
    // The plane between the first hole and the second.
    add(
        &mut doc,
        &json!({"type": "mirror", "objects": features(&["F5"]),
                "plane": {"origin": [14, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_eq!(threads(&doc, BODY), holes([0, 1]));
}

#[test]
fn threads_takes_the_copies_of_the_body_and_not_of_the_plain_holes() {
    let mut doc = threaded(&json!({}));
    add(&mut doc, &along(&features(&["F5"]), 4, APART));
    let body = json!({"type": "bodies", "bodies": [BODY]});
    add(&mut doc, &along(&body, 2, 100.0));
    let copied: BTreeSet<String> = (0..4).map(|k| format!("F7:inst1({})", hole(k))).collect();
    assert_eq!(threads(&doc, "F7.b0"), copied);
    assert_eq!(threads(&doc, BODY), holes(0..4));

    // The holes patterned again without the thread: plain ones.
    doc.undo();
    add(&mut doc, &along(&features(&["F4"]), 2, 5.0));
    let faces = kinds(&doc, BODY.parse().unwrap());
    let copies = faces
        .iter()
        .filter(|(face, _)| face.starts_with("F7:") && face.contains(WALL));
    assert!(copies.count() > 0, "no copy of a hole: {faces:?}");
    assert_eq!(threads(&doc, BODY), holes(0..4));
}

#[test]
fn threads_takes_what_the_thread_made_at_the_holes() {
    let mut doc = threaded(&json!({"length": 8, "chamfer": "both"}));
    add(&mut doc, &along(&features(&["F5"]), 4, APART));
    let taken = threads(&doc, BODY);
    assert!(taken.is_superset(&holes(0..4)), "{taken:?}");
    for k in 0..4 {
        // The first hole's by the thread, the others' by the pattern.
        let by = if k == 0 { "F5" } else { "F6" };
        let chamfer = |face: &String| {
            face.starts_with(&format!("{by}:thread_chamfer_"))
                && face.ends_with(&format!("({})", hole(k)))
        };
        assert!(taken.iter().any(chamfer), "hole {k}: {taken:?}");
    }
    let left: Vec<String> = kinds(&doc, BODY.parse().unwrap())
        .into_iter()
        .filter(|(face, threaded)| !threaded && face.contains(WALL))
        .map(|(face, _)| face)
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_linked_body_knows_the_threads_its_design_s_pattern_put_on() {
    let mut source = threaded(&json!({}));
    add(&mut source, &along(&features(&["F5"]), 4, APART));
    let set = json!({"cmd": "set_print_appearance", "uid": BODY, "setting": {"depth": 0.5}});
    source.command(&set.to_string()).unwrap();
    let dir = mitcad_model::testing::unique_temp_dir("print-placed-threads");
    source
        .save_file(&dir.join("plate.mitcad"), FileFormat::Auto)
        .unwrap();

    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    give_walls(&doc);
    let options = InsertOptions {
        link: true,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (component, _) = doc.insert_component("plate.mitcad", &options).unwrap();
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let known = kinds(&doc, bodies[0]);
    let count = known.iter().filter(|(_, threaded)| *threaded).count();
    assert_eq!(count, 4, "{known:?}");
    mitcad_model::testing::remove_temp(&dir);
}
