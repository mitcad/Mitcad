// SPDX-License-Identifier: MIT
//! A tapped hole whose bores the file's history widens to the thread's
//! minor diameter in a state of its own after the hole's (mitcad#4835), on
//! a body so large that the widening is below the measures' noise relative
//! to the body (mitcad#4898: 18 bores of 4.23 mm widened by 4 µm took 6.4
//! mm³ of a body of 10.5 dm³, 0.6e-6 of it, and the widening went
//! unnoticed). Here one bore of 4.23 mm 8 mm deep widened to 4.234 mm takes
//! 0.21 mm³ of a body of 0.8 dm³ (the 40 x 20 mm rectangle extruded by 1000
//! mm). The widening counts where its volume and area agree with the
//! bores'; a smaller change below the noise does not.

use super::*;
use mitcad_model_api::DocumentApi;

/// The volume (mm³) and area (mm²) of the body before its hole: the 40 x 20
/// mm rectangle extruded by 1000 mm, so that the extrusion's measures are
/// those of its profile and extent (the import checks the profile's area
/// times the extent against the state's change before it tries it).
const LARGE_BLOCK: (f64, f64) = (
    40.0 * 20.0 * 1000.0,
    2.0 * 40.0 * 20.0 + 2.0 * (40.0 + 20.0) * 1000.0,
);

/// The extrusion of the rectangle by 1000 mm (`extrude`'s, 10 mm there).
fn long_extrude() -> Value {
    let mut item = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    item["detail"]["extentOne"]["distance"] = param("d2", "1000 mm", 100.0, "mm");
    item
}

/// The test kernel whose solids measure as [`LARGE_BLOCK`] less their
/// holes' bores.
fn kernel() -> TestKernel {
    TestKernel {
        face_listing: true,
        bores: true,
        bores_block: Some(LARGE_BLOCK),
        ..TestKernel::default()
    }
}

/// The block (sketch and extrusion) and, with `diameter` (mm), a tapped
/// M5x0.8 hole 8 mm deep in the middle of its top with that diameter
/// parameter and the thread's minor diameter 4.234 mm, cosmetic, full
/// length.
fn items(diameter: Option<f64>) -> Vec<Value> {
    let mut items = vec![rectangle_sketch(0), long_extrude()];
    let Some(diameter) = diameter else {
        return items;
    };
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let top = reference.bodies()[0]
        .shape
        .faces
        .iter()
        .find(|f| f.role == "end")
        .cloned()
        .expect("a top face");
    items.push(json!({
        "index": 2, "name": "Hole1", "objectType": "HoleFeature",
        "detail": {
            "holeType": "SimpleHoleType", "holeTapType": "TappedHoleTapType",
            "holeDiameter": param("d6", &format!("{diameter} mm"), diameter / 10.0, "mm"),
            "tipAngle": param("d7", "118 deg", 2.0594885173533086, "deg"),
            "extentDefinition": {"_type": "DistanceExtentDefinition",
                                 "distance": param("d8", "8 mm", 0.8, "mm")},
            "position": [2.0, 1.0, 1.0],
            "holePositionDefinition": {"planarEntity": {
                "kind": "face", "geometry": {"type": "Plane"},
                "point_on_face": face_point(&top).map(|x| x / 10.0)}},
            "tappedHoleInfo": {"_type": "ThreadInfo", "threadType": "ISO Metric profile",
                               "threadDesignation": "M5x0.8", "threadClass": "6H",
                               "isInternal": true, "minorDiameter": 0.4234},
            "thread": {"_type": "ThreadFeature", "isModeled": false, "isFullLength": true}
        }
    }));
    items
}

/// The bodies of the design of [`items`], built without a history: the
/// file's states.
fn state(diameter: Option<f64>) -> Vec<MockShape> {
    let mut doc = Document::new(kernel());
    import_design(
        &mut doc,
        &timeline_dump(items(diameter)),
        &mut NoGeometry,
        &Options::default(),
    );
    shapes(&doc)
}

/// The hole imported against the history `states` (the block's state
/// 1, the hole's own 2); the report and the document.
fn imported(states: Vec<Vec<MockShape>>) -> (DesignReport, Document<TestKernel>) {
    let mut geometry = TestGeometry {
        states,
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items(Some(4.23))),
        &mut geometry,
        &Options::default(),
    );
    (report, doc)
}

/// The hole's bore's diameter (mm) and its definition.
fn bore(doc: &Document<TestKernel>) -> (Option<f64>, Value) {
    let def =
        serde_json::from_str::<Value>(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap())
            .unwrap()["def"]
            .clone();
    let params = doc.parameters();
    let bore = def["diameter"].as_f64().or_else(|| {
        let id = params.find(def["diameter"].as_str()?)?;
        params.get(id).map(|p| p.value())
    });
    (bore, def)
}

/// The volume (mm³) a bore of `diameter` mm 8 mm deep takes.
fn bore_volume(diameter: f64) -> f64 {
    std::f64::consts::PI / 4.0 * diameter * diameter * 8.0
}

#[test]
fn a_widening_below_the_bodys_noise_still_brings_the_minor_diameter() {
    // The case is the one of the ticket: the widening is below the noise
    // relative to the body, which hid it.
    let widening = bore_volume(4.234) - bore_volume(4.23);
    assert!(widening < 1e-6 * LARGE_BLOCK.0, "{widening}");
    let states = vec![
        Vec::new(),
        state(None),
        state(Some(4.23)),
        // The file's widening, no item's.
        state(Some(4.234)),
    ];
    let (report, doc) = imported(states);
    let text = report.text();
    assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
    let (bore, def) = bore(&doc);
    assert_eq!(def["type"], "hole", "{def}");
    assert!(
        bore.is_some_and(|b| (b - 4.234).abs() < 1e-9),
        "the bore is the thread's minor diameter: {def}\n{text}"
    );
    // The final body is the file's: no material only in the replay.
    let bodies = doc.bodies();
    assert_eq!(bodies.len(), 1, "{text}");
    let volume = doc
        .kernel()
        .mass_properties(bodies[0].shape)
        .unwrap()
        .volume;
    let widened = LARGE_BLOCK.0 - bore_volume(4.234);
    assert!(
        (volume - widened).abs() < 1e-6,
        "{volume} against {widened}\n{text}"
    );
}

#[test]
fn a_change_below_the_bodys_noise_that_is_not_the_bores_widening_keeps_the_diameter() {
    // A state after the hole's, no item's, whose bores are 1 µm wider: a
    // quarter of the widening to the minor diameter, below the noise
    // relative to the body, is not taken for it.
    let states = vec![
        Vec::new(),
        state(None),
        state(Some(4.23)),
        state(Some(4.231)),
    ];
    let (report, doc) = imported(states);
    let text = report.text();
    assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
    let (bore, def) = bore(&doc);
    assert!(
        bore.is_some_and(|b| (b - 4.23).abs() < 1e-9),
        "the bore is the hole's diameter parameter: {def}\n{text}"
    );
}
