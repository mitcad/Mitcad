// SPDX-License-Identifier: MIT
//! Start Setback and End Setback of a Helix Curve (mitcad#8169), with the mock
//! kernel: each way of measuring at each end leaves the part of the same helix
//! it says, the curve in its place, so its points and tangents are the whole
//! one's; both ends at once, each its own way; more than there is refused. On
//! the winding of the reported springs.

use std::f64::consts::{PI, TAU};

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};

const RADIUS: f64 = 12.75;
const PITCH: f64 = 4.5;
const TURNS: f64 = 46.5;

fn helix(extra: Value) -> Value {
    let mut value = json!({"type": "helix_curve", "axis": "z", "radius": RADIUS,
                           "pitch": PITCH, "revolutions": TURNS});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn curve(doc: &Document<MockKernel>, uid: FeatureUid) -> Curve3 {
    let curve = doc
        .feature_curve(uid)
        .unwrap_or_else(|| panic!("no curve: {:?}", doc.status(uid)));
    let [piece] = curve.as_slice() else {
        panic!("not one piece: {curve:?}");
    };
    piece.curve.clone()
}

/// The angles between which `curve` runs, the rest of it as `whole`'s.
fn kept(whole: &Curve3, curve: &Curve3) -> [f64; 2] {
    let Curve3::Helix { start, end, .. } = *curve else {
        panic!("no helix: {curve:?}");
    };
    let mut same = curve.clone();
    let (
        Curve3::Helix {
            start: from,
            end: to,
            ..
        },
        Curve3::Helix {
            start: first,
            end: last,
            ..
        },
    ) = (&mut same, whole)
    else {
        panic!("no helix: {whole:?}");
    };
    (*from, *to) = (*first, *last);
    assert_eq!(&same, whole);
    [start, end]
}

#[test]
fn a_setback_leaves_the_rest_of_the_helix_where_it_is() {
    let mut doc = Document::new(MockKernel::default());
    let uid = doc.add_feature(&def(helix(json!({}))), None).unwrap().uid;
    let whole = curve(&doc, uid);
    let all = TAU * TURNS;
    assert_eq!(kept(&whole, &whole), [0.0, all]);
    // The length of a radian of it.
    let long = RADIUS.hypot(PITCH / TAU);
    for (setback, taken) in [
        (json!({"angle": "90 deg"}), PI / 2.0),
        (json!({"arc_length": "20 mm"}), 20.0 / long),
        (json!({"fraction": 0.25}), 0.25 * all),
        (json!({"axial_distance": "9 mm"}), 2.0 * TAU),
    ] {
        for (field, expected) in [
            ("start_setback", [taken, all]),
            ("end_setback", [0.0, all - taken]),
        ] {
            let mut extra = json!({});
            extra[field] = setback.clone();
            doc.edit_feature(uid, &def(helix(extra))).unwrap();
            let [from, to] = kept(&whole, &curve(&doc, uid));
            assert!(
                (from - expected[0]).abs() < 1e-9 && (to - expected[1]).abs() < 1e-9,
                "{field} {setback}: {from} to {to}, expected {expected:?}"
            );
        }
    }
    // Each end its own way.
    let both = json!({"start_setback": {"axial_distance": "4.5 mm"},
                      "end_setback": {"angle": "30 deg"}});
    doc.edit_feature(uid, &def(helix(both))).unwrap();
    let [from, to] = kept(&whole, &curve(&doc, uid));
    assert!(
        (from - TAU).abs() < 1e-9 && (to - (all - PI / 6.0)).abs() < 1e-9,
        "{from} to {to}"
    );
    // Half of it from each end leaves nothing.
    let nothing = json!({"start_setback": {"fraction": 0.5}, "end_setback": {"fraction": 0.5}});
    doc.edit_feature(uid, &def(helix(nothing))).unwrap();
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => assert!(
            error.agent_text().contains("take away the whole winding"),
            "{}",
            error.agent_text()
        ),
        other => panic!("not refused: {other:?}"),
    }
}
