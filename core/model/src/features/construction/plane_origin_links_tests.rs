// SPDX-License-Identifier: MIT
//! A construction plane naming origin datums of another component through
//! its `origin_links` (mitcad#5112): a plane at an angle in a component
//! placed turned 45 degrees about Y, made about the root's Y axis from the
//! root's XY plane, lies where the root's planes are seen from the
//! component; without the links the same definition takes the component's
//! own XY. The links read and write by the origin datums' ids, are kept
//! through a save and open, and must name an origin datum the definition
//! uses.

use serde_json::json;

use crate::Document;
use crate::datum::{Datum, OriginDatum};
use crate::features::{FeatureDef, ValueInput};
use crate::ids::{ComponentUid, FeatureUid};
use crate::test_support::def;
use crate::testing::MockKernel;
use crate::transform::Transform;

const QUARTER: f64 = std::f64::consts::FRAC_PI_4;

/// A component placed turned 45 degrees about Y, active, and its
/// occurrence's path.
fn turned_component(doc: &mut Document<MockKernel>) -> String {
    let turn = Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], QUARTER).expect("a turn about Y");
    let (_, occurrence) = doc
        .create_component(Some("Plate"), turn, true)
        .expect("the component");
    occurrence.to_string()
}

#[track_caller]
fn plane_normal(doc: &Document<MockKernel>, uid: FeatureUid) -> [f64; 3] {
    match doc.datum(uid) {
        Some(Datum::Plane(plane)) => plane.normal(),
        other => panic!(
            "no plane: {other:?}, the feature's status {:?}",
            doc.status(uid)
        ),
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

fn angle_plane(links: Option<serde_json::Value>) -> serde_json::Value {
    let mut plane = json!({
        "type": "construction_plane",
        "definition": {"type": "angle", "line": "y", "angle": "45 deg", "plane": "xy"},
    });
    if let Some(links) = links {
        plane["origin_links"] = links;
    }
    plane
}

#[test]
fn a_plane_turns_from_the_roots_xy_seen_through_the_occurrence() {
    let mut doc = Document::new(MockKernel::default());
    let occurrence = turned_component(&mut doc);
    let link = json!({"target": occurrence});
    let linked = doc
        .add_feature(
            &def(angle_plane(Some(json!({"xy": link, "y": link})))),
            None,
        )
        .expect("the plane with the root's origin")
        .uid;
    // The root's XY seen from the component turned +45 degrees about Y
    // has its normal at -45 degrees; turned +45 degrees about the root's Y
    // (the component's Y as well) it is the component's Z.
    let normal = plane_normal(&doc, linked);
    assert!(near(normal, [0.0, 0.0, 1.0]), "{normal:?}");

    // The component's own XY turned the same way: 45 degrees off its Z.
    let own = doc
        .add_feature(&def(angle_plane(None)), None)
        .expect("the plane with the component's origin")
        .uid;
    let normal = plane_normal(&doc, own);
    let s = QUARTER.sin();
    assert!(near(normal, [s, 0.0, s]), "{normal:?}");

    // As written and read back from the design's file.
    let FeatureDef::ConstructionPlane(plane) = &doc.feature(linked).expect("the plane").def else {
        panic!("not a construction plane");
    };
    assert_eq!(
        plane.origin_links.keys().copied().collect::<Vec<_>>(),
        vec![OriginDatum::Xy, OriginDatum::Y]
    );
    // An opened document evaluates its timeline at its first recompute.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).expect("opened");
    opened.recompute();
    let normal = plane_normal(&opened, linked);
    assert!(near(normal, [0.0, 0.0, 1.0]), "{normal:?}");
}

#[test]
fn an_origin_link_names_an_origin_datum_the_plane_uses() {
    let mut doc = Document::new(MockKernel::default());
    let occurrence = turned_component(&mut doc);
    let link = json!({"target": occurrence});
    let refused = doc.add_feature(&def(angle_plane(Some(json!({"xz": link})))), None);
    assert!(refused.is_err(), "{refused:?}");
    // An id that is no origin datum is not read.
    let unknown =
        serde_json::from_value::<FeatureDef<ValueInput>>(angle_plane(Some(json!({"ab": link}))));
    let error = unknown.expect_err("an unknown origin datum").to_string();
    assert!(error.contains("unknown origin datum"), "{error}");
    doc.activate_component(ComponentUid::ROOT)
        .expect("the root");
}
