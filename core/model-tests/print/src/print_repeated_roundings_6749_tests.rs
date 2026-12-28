// SPDX-License-Identifier: MIT
//! Print Appearance's Fillets and Chamfers where a pattern or mirror repeats
//! a Fillet or Chamfer feature (mitcad#6749), with the mock kernel: it takes
//! what they make at each copy, as on the original, and the copies of those
//! faces with the body. A hole repeated without them has none.
//!
//! The real kernel's, and the crests of a modelled thread:
//! `cli.print_exclude_copies` (`tools/cli/print-exclude-copies-test.py`).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus, PrintAppearance, PrintSmooth};

const BODY: &str = "F2.b0";

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// The 60 x 40 x 20 block with a hole (F4), a chamfer on its rim (F5) and a
/// fillet between the chamfer and the wall (F6).
fn rounded_hole() -> Document<MockKernel> {
    let mut doc = block().doc;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut doc,
        &json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                "extent": {"type": "through_all"}, "operation": "cut"}),
    );
    let side: FaceName = format!("{cut}:side(c1)").parse().unwrap();
    let rim = EdgeName::new(side.clone(), FaceName::end(cut, region));
    let chamfer = add(
        &mut doc,
        &json!({"type": "chamfer", "body": BODY, "edges": [rim],
                "size": {"type": "equal_distance", "distance": 1}}),
    );
    let bevel = FaceName::chamfer(chamfer, rim);
    let fillet = add(
        &mut doc,
        &json!({"type": "fillet", "body": BODY, "edges": [EdgeName::new(bevel, side)],
                "radius": 0.5}),
    );
    assert_eq!(fillet, FeatureUid(6));
    doc
}

/// The names of the body's faces, and those of the Fillets and Chamfers kind.
fn rounded(doc: &Document<MockKernel>, body: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let body: BodyUid = body.parse().unwrap();
    let faces = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
    let on = doc
        .print_appearance_faces(body, &PrintAppearance::default(), false)
        .unwrap();
    let names: Vec<String> = faces
        .into_iter()
        .map(|face| face.names[0].clone())
        .collect();
    let taken = names
        .iter()
        .zip(on.kinds)
        .filter(|(_, kinds)| kinds.contains(&PrintSmooth::FilletsAndChamfers))
        .map(|(face, _)| face.clone())
        .collect();
    (names.into_iter().collect(), taken)
}

/// Checks that the kind has the chamfer and the fillet of the first hole and
/// `copies` of each made by `by`, and no other face.
fn takes(doc: &Document<MockKernel>, by: FeatureUid, copies: usize) -> BTreeSet<String> {
    let (all, taken) = rounded(doc, BODY);
    let made = |start: String| all.iter().filter(move |f| f.starts_with(&start)).cloned();
    let own: BTreeSet<String> = made("F5:chamfer(".to_owned())
        .chain(made("F6:fillet(".to_owned()))
        .collect();
    let repeated: BTreeSet<String> = made(format!("{by}:chamfer("))
        .chain(made(format!("{by}:fillet(")))
        .collect();
    assert_eq!((own.len(), repeated.len()), (2, 2 * copies), "{all:?}");
    assert_eq!(taken, own.union(&repeated).cloned().collect());
    taken
}

fn along(features: &[&str]) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": features},
           "direction1": {"axis": "x", "quantity": 3, "distance": 20},
           "distance_type": "spacing"})
}

#[test]
fn fillets_and_chamfers_takes_those_of_every_copy_of_a_pattern() {
    let mut doc = rounded_hole();
    let pattern = add(&mut doc, &along(&["F4", "F5", "F6"]));
    let taken = takes(&doc, pattern, 2);

    // The body copied after that has the copies of the same faces.
    let bodies = add(
        &mut doc,
        &json!({"type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": [BODY]},
                "direction1": {"axis": "x", "quantity": 2, "distance": 100},
                "distance_type": "spacing"}),
    );
    let copied: BTreeSet<String> = taken
        .iter()
        .map(|f| format!("{bodies}:inst1({f})"))
        .collect();
    assert_eq!(rounded(&doc, &format!("{bodies}.b0")).1, copied);
}

#[test]
fn fillets_and_chamfers_takes_those_of_a_mirrored_hole() {
    let mut doc = rounded_hole();
    let mirror = add(
        &mut doc,
        &json!({"type": "mirror",
                "objects": {"type": "features", "features": ["F4", "F5", "F6"]},
                "plane": {"origin": [30, 0, 0], "normal": [1, 0, 0]}}),
    );
    takes(&doc, mirror, 1);
}

#[test]
fn fillets_and_chamfers_leaves_a_hole_repeated_without_them() {
    let mut doc = rounded_hole();
    let pattern = add(&mut doc, &along(&["F4"]));
    let (all, _) = rounded(&doc, BODY);
    assert!(all.contains(&format!("{pattern}:inst1(F4:side(c1))")));
    takes(&doc, pattern, 0);
}
