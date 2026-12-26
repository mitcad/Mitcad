// SPDX-License-Identifier: MIT
//! A tapped hole whose bores the file's history widens to the thread's
//! minor diameter in a state of its own after the hole's (mitcad#4835): the
//! hole's own state has bores of its diameter parameter (4.23 mm), the
//! state after it, which no item names, the thread's mean minor diameter
//! (4.234 mm). The hole comes in with the minor diameter, so that the
//! replay's final bodies are the file's; without that state it keeps its
//! diameter parameter.

use super::*;
use mitcad_model::testing::replay::BORES_BLOCK;
use mitcad_model_api::DocumentApi;

/// The test kernel whose solids measure by their holes' bores.
fn kernel() -> MockKernel {
    MockKernel {
        face_listing: true,
        bores: true,
        ..replay_kernel()
    }
}

/// The block (sketch and extrusion) and, with `diameter` (mm), a tapped
/// M5x0.8 hole 8 mm deep in the middle of its top with that diameter
/// parameter and the thread's minor diameter 4.234 mm, cosmetic, full
/// length.
fn items(diameter: Option<f64>) -> Vec<Value> {
    let mut items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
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
fn imported(states: Vec<Vec<MockShape>>) -> (DesignReport, Document<MockKernel>) {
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

/// The hole's definition and its bore's diameter (mm).
fn hole(doc: &Document<MockKernel>) -> (Value, Option<f64>) {
    let def =
        serde_json::from_str::<Value>(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap())
            .unwrap()["def"]
            .clone();
    let params = doc.parameters();
    let bore = def["diameter"].as_f64().or_else(|| {
        let id = params.find(def["diameter"].as_str()?)?;
        params.get(id).map(|p| p.value())
    });
    (def, bore)
}

/// The volume a 4.234 mm bore 8 mm deep leaves of the block (mm³).
fn widened_volume() -> f64 {
    BORES_BLOCK.0 - std::f64::consts::PI / 4.0 * 4.234 * 4.234 * 8.0
}

#[test]
fn a_tapped_holes_bore_comes_in_widened_where_the_history_widens_it() {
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
    let (def, bore) = hole(&doc);
    assert_eq!(def["type"], "hole", "{def}");
    assert!(
        bore.is_some_and(|b| (b - 4.234).abs() < 1e-9),
        "the bore is the thread's minor diameter: {def}\n{text}"
    );
    // Its thread on its wall.
    let thread =
        serde_json::from_str::<Value>(&doc.query(r#"{"query": "feature", "uid": "F4"}"#).unwrap())
            .unwrap()["def"]
            .clone();
    assert_eq!(thread["type"], "thread", "{thread}");
    assert_eq!(thread["faces"][0]["face"], "F3:hole0.wall", "{thread}");
    // The final body is the file's: no material only in the replay.
    let bodies = doc.bodies();
    assert_eq!(bodies.len(), 1, "{text}");
    let volume = doc
        .kernel()
        .mass_properties(bodies[0].shape)
        .unwrap()
        .volume;
    assert!(
        (volume - widened_volume()).abs() < 1e-9,
        "{volume} against {}\n{text}",
        widened_volume()
    );
}

#[test]
fn a_tapped_holes_bore_keeps_its_diameter_without_the_widening() {
    let (report, doc) = imported(vec![Vec::new(), state(None), state(Some(4.23))]);
    let text = report.text();
    assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
    let (def, bore) = hole(&doc);
    assert!(
        bore.is_some_and(|b| (b - 4.23).abs() < 1e-9),
        "the bore is the hole's diameter parameter: {def}\n{text}"
    );
}
