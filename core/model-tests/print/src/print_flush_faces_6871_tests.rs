// SPDX-License-Identifier: MIT
//! Print Appearance's Exclude on a face that a feature's own face lies flush
//! with (mitcad#6871), with the mock kernel: the two are one face with the
//! names of both, and it is the body's, not of the feature's kind. Here a
//! modelled thread, alone and patterned with its boss, whose grooves end in
//! the block's top, and a lip that goes on from an outer wall.
//!
//! The rule for each kind: the unit tests of
//! `core/model/src/document/print_appearance.rs`. The real kernel's:
//! `cli.print_flush_faces` (`tools/cli/print-flush-faces-test.py`) and
//! `cli.print_repeated_threads`.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Axis, Cylinder, Kernel};
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, PrintAppearance, PrintSmooth};

const BODY: &str = "F2.b0";
/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const BOSS: &str = "F4:side(c1)";
/// How far apart the bosses are along X, the first at x 8.
const APART: f64 = 16.0;

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// The faces of the body that are of this kind, each by its first name.
fn faces(doc: &Document<MockKernel>, kind: PrintSmooth) -> BTreeSet<String> {
    let body: BodyUid = BODY.parse().unwrap();
    let faces = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
    let on = doc
        .print_appearance_faces(body, &PrintAppearance::default(), false)
        .unwrap();
    faces
        .iter()
        .zip(on.kinds)
        .filter(|(_, kinds)| kinds.contains(&kind))
        .map(|(face, _)| face.names[0].clone())
        .collect()
}

/// The face has these names too, as one joined of several has.
fn shared(doc: &Document<MockKernel>, face: &str, names: &[String]) {
    let body: BodyUid = BODY.parse().unwrap();
    let listed = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
    assert!(listed.iter().any(|f| f.names[0] == face), "{listed:?}");
    doc.kernel()
        .face_aliases
        .lock()
        .unwrap()
        .insert(face.to_owned(), names.to_vec());
    let listed = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
    let found = listed.iter().find(|f| f.names[0] == face).unwrap();
    // (Every one is a face's name.)
    assert_eq!(found.names.len(), 1 + names.len(), "{found:?}");
}

/// The 60 x 40 x 20 block with a round boss (Sketch2 F3, Extrude2 F4) 10
/// across, a modelled M10x1.5 thread on it (Thread1 F5) and both three times
/// along X (Pattern1 F6).
fn threaded_bosses() -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_circle(sketch, [8.0, 20.0], &num(10.0))
        .unwrap()
        .region;
    let bosses = [
        BOSS.to_owned(),
        format!("F6:inst1({BOSS})"),
        format!("F6:inst2({BOSS})"),
    ];
    for (face, k) in bosses.iter().zip(0u32..) {
        doc.kernel().face_cylinders.borrow_mut().insert(
            face.clone(),
            Cylinder {
                axis: Axis {
                    origin: [8.0 + APART * f64::from(k), 20.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                radius: 5.0,
                length: 20.0,
                internal: false,
            },
        );
    }
    for (feature, value) in [
        (
            4,
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": 30}, "operation": "join"}),
        ),
        (
            5,
            json!({"type": "thread", "faces": [{"body": BODY, "face": BOSS}], "modeled": true,
                   "thread": {"designation": "M10x1.5", "class": "6g"}, "chamfer": "both"}),
        ),
        (
            6,
            json!({"type": "rectangular_pattern",
                   "objects": {"type": "features", "features": ["F4", "F5"]},
                   "direction1": {"axis": "x", "quantity": 3, "distance": APART},
                   "distance_type": "spacing"}),
        ),
    ] {
        assert_eq!(add(&mut doc, &value), FeatureUid(feature));
    }
    doc
}

#[test]
fn the_top_that_threads_end_in_is_no_thread_s() {
    let doc = threaded_bosses();
    let threads = faces(&doc, PrintSmooth::Threads);
    let thread = format!("F5:thread({BOSS})");
    for face in [
        thread.clone(),
        format!("F5:thread_chamfer_low({BOSS})"),
        format!("F6:thread(F6:inst2({BOSS}))"),
    ] {
        assert!(threads.contains(&face), "{face}: {threads:?}");
    }
    assert!(!threads.contains(TOP), "{threads:?}");

    // The ends of the first thread's grooves and an undercut's side.
    let own = [
        format!("F5:thread({BOSS})#23#0"),
        format!("F5:low_thread({BOSS})#0#0"),
        format!("F5:thread_undercut({BOSS})#1"),
    ];
    shared(&doc, TOP, &own);
    assert_eq!(faces(&doc, PrintSmooth::Threads), threads);

    // The copies' alone, then all.
    let copies = [
        format!("F6:thread(F6:inst1({BOSS}))#23#0"),
        format!("F6:low_thread(F6:inst2({BOSS}))#0#0"),
    ];
    shared(&doc, TOP, &copies);
    assert_eq!(faces(&doc, PrintSmooth::Threads), threads);
    shared(&doc, TOP, &[&own[..], &copies[..]].concat());
    assert_eq!(faces(&doc, PrintSmooth::Threads), threads);

    // A flat face that only the thread has, by several names, is its own.
    shared(&doc, &thread, &own);
    assert_eq!(faces(&doc, PrintSmooth::Threads), threads);
}

#[test]
fn a_thread_s_root_that_goes_on_in_the_shaft_stays_a_thread_s() {
    let doc = threaded_bosses();
    let threads = faces(&doc, PrintSmooth::Threads);
    let thread = format!("F5:thread({BOSS})");
    shared(&doc, &thread, &["F4:side(c2)".to_owned()]);
    // Flat: the shaft's.
    let mut others = threads.clone();
    others.remove(&thread);
    assert_eq!(faces(&doc, PrintSmooth::Threads), others);
    doc.kernel().surfaces.borrow_mut().insert(
        thread,
        SurfaceGeometry::Cylinder {
            origin: [8.0, 20.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 4.08,
        },
    );
    assert_eq!(faces(&doc, PrintSmooth::Threads), threads);
}

#[test]
fn an_outer_wall_that_a_lip_goes_on_from_is_no_lip_s() {
    let mut doc = block().doc;
    let lip = json!({"type": "lip", "body": BODY, "face": TOP, "width": 1, "height": 2,
                     "outside": true});
    assert_eq!(add(&mut doc, &lip), FeatureUid(3));
    let of_lip = faces(&doc, PrintSmooth::FitsAndJoints);
    for face in ["F3:band_top", "F3:band_side", "F3:band_edge"] {
        assert!(of_lip.contains(face), "{face}: {of_lip:?}");
    }
    shared(&doc, "F3:band_edge", &["F2:side(c1[c4,c2])".to_owned()]);
    let mut own = of_lip;
    own.remove("F3:band_edge");
    assert_eq!(faces(&doc, PrintSmooth::FitsAndJoints), own);
}
