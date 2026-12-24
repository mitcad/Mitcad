// SPDX-License-Identifier: MIT
//! An `.ipt` hole of a thread size (mitcad#6020): its diameter parameter is
//! already its tap drill, the thread's minor diameter, so the hole comes in
//! bored to that parameter and untapped, as the decoder gives it, where its
//! history state has bores of that diameter.

use super::*;
use mitcad_model_api::DocumentApi;

/// The test kernel whose solids measure by their holes' bores.
fn kernel() -> TestKernel {
    TestKernel {
        face_listing: true,
        bores: true,
        ..TestKernel::default()
    }
}

/// The block (sketch and extrusion) and, with `diameter` (mm), a hole
/// 8 mm deep in the middle of its top with that diameter parameter.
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
    let detail = json!({
        "holeType": "SimpleHoleType",
        "holeDiameter": param("d6", &format!("{diameter} mm"), diameter / 10.0, "mm"),
        "extentDefinition": {"_type": "DistanceExtentDefinition",
                             "distance": param("d8", "8 mm", 0.8, "mm")},
        "position": [2.0, 1.0, 1.0],
        "holePositionDefinition": {"planarEntity": {
            "kind": "face", "geometry": {"type": "Plane"},
            "point_on_face": face_point(&top).map(|x| x / 10.0)}}
    });
    items.push(
        json!({"index": 2, "name": "Hole1", "objectType": "HoleFeature",
                      "detail": detail}),
    );
    items
}

/// The bodies of the block with a hole of `diameter` (mm), built without
/// a history: the file's states.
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

#[test]
fn an_ipt_holes_diameter_parameter_is_its_bore_untapped() {
    // M6x1's tap drill (its basic minor diameter) as the diameter
    // parameter, and the history's hole state bored to it.
    let drill = 4.917;
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), state(None), state(Some(drill))],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items(Some(drill))),
        &mut geometry,
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
    let def =
        serde_json::from_str::<Value>(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap())
            .unwrap()["def"]
            .clone();
    assert_eq!(def["type"], "hole", "{def}");
    let params = doc.parameters();
    let bore = def["diameter"].as_f64().or_else(|| {
        let id = params.find(def["diameter"].as_str()?)?;
        params.get(id).map(|p| p.value())
    });
    assert!(
        bore.is_some_and(|b| (b - drill).abs() < 1e-9),
        "the bore is the hole's diameter parameter: {def}\n{text}"
    );
    // Untapped: no thread after it.
    assert!(
        doc.query(r#"{"query": "feature", "uid": "F4"}"#).is_err(),
        "{text}"
    );
}
