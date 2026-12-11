// SPDX-License-Identifier: MIT
//! The file's colours as document appearances (mitcad#4191), on the mock
//! kernel: bodies, faces and components, one appearance per colour and
//! opacity, named by the file's names; a design without colours keeps
//! MitCad's look; the import's one undo step takes them back.

use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyUid, Document};
use serde_json::{Value, json};

use super::*;

fn import_value(v: Value, options: &SolidcraftOptions) -> (Document<MockKernel>, SolidcraftReport) {
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    // The boxes' faces on their bounds, so that a face's point finds it.
    doc.kernel().box_faces.set(true);
    let report = import_solidcraft_file(&mut doc, file, "looks.solidcraft", options).unwrap();
    (doc, report)
}

fn block(id: u64, name: &str, component: u64, corner: [f64; 3]) -> Value {
    json!({"id": id, "name": name, "type": "box", "component": component, "corner": corner,
        "length": "40", "width": "40", "height": "10", "body_names": [name]})
}

/// A design of four blocks: Plate (root, red, its top face yellow), Rail
/// and Glass in the component Frame (the frame dark; Glass a see-through
/// colour of its own), Plain (root, no colour). The file also colours a
/// body that is not there and a face where Plate has none.
fn design() -> Value {
    let yellow = json!({"name": "Signal yellow", "color": [240, 200, 0], "opacity": 1.0});
    json!({"format": "solidcraft/63", "name": "Looks", "params": [],
        "components": [{"id": 20, "name": "Frame"}],
        "appearances": {
            "bodies": {
                "Plate": {"name": "Custom", "color": [204, 51, 51], "opacity": 1.0},
                "Glass": {"name": "Custom", "color": [210, 226, 240], "opacity": 0.35},
                "Gone": {"name": "Custom", "color": [1, 2, 3], "opacity": 1.0}},
            "faces": [
                {"body": "Plate", "point": [20.0, 20.0, 10.0], "look": yellow, "name": "Plate:top"},
                {"body": "Plate", "point": [20.0, 20.0, 500.0], "look": yellow}],
            "components": {"20": {"name": "Dark frame", "color": [30, 30, 35], "opacity": 1.0}}},
        "features": [
            block(1, "Plate", 0, [0.0, 0.0, 0.0]),
            block(2, "Rail", 20, [100.0, 0.0, 0.0]),
            block(3, "Glass", 20, [200.0, 0.0, 0.0]),
            block(4, "Plain", 0, [0.0, 100.0, 0.0])]})
}

fn body(doc: &Document<MockKernel>, name: &str) -> BodyUid {
    doc.bodies()
        .into_iter()
        .find(|b| b.name == name)
        .unwrap_or_else(|| panic!("no body {name}"))
        .uid
}

/// The name of a body's own appearance.
fn look(doc: &Document<MockKernel>, name: &str) -> Option<String> {
    let id = doc.body_appearance(body(doc, name))?;
    Some(doc.appearance(id).expect("the appearance").name.clone())
}

#[test]
fn bodies_faces_and_components_get_the_files_colours() {
    let (doc, report) = import_value(design(), &SolidcraftOptions::default());
    for f in &report.features {
        assert_eq!(f.outcome, Outcome::Parametric, "{}: {:?}", f.name, f.notes);
    }
    // One appearance per colour and opacity, named as the file names it.
    let names: Vec<&str> = doc
        .custom_appearances()
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    for name in [
        "Custom(204,51,51)",
        "Custom(210,226,240,0.35)",
        "Dark frame",
        "Signal yellow",
    ] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
    let glass = doc
        .custom_appearances()
        .iter()
        .find(|a| a.name == "Custom(210,226,240,0.35)")
        .unwrap();
    assert!((glass.opacity - 0.35).abs() < 1e-9, "{}", glass.opacity);
    let dark = doc
        .custom_appearances()
        .iter()
        .find(|a| a.name == "Dark frame")
        .unwrap();
    for (c, byte) in dark.base_color.iter().zip([30.0, 30.0, 35.0]) {
        assert!((c - byte / 255.0).abs() < 1e-9, "{:?}", dark.base_color);
    }
    // A body's own colour, else its component's; none: MitCad's look.
    assert_eq!(look(&doc, "Plate").as_deref(), Some("Custom(204,51,51)"));
    assert_eq!(look(&doc, "Rail").as_deref(), Some("Dark frame"));
    assert_eq!(
        look(&doc, "Glass").as_deref(),
        Some("Custom(210,226,240,0.35)")
    );
    assert_eq!(look(&doc, "Plain"), None);
    // The face at the file's point: Plate's top, by MitCad's name.
    let plate = doc.body_attributes(body(&doc, "Plate"));
    let yellow = doc
        .custom_appearances()
        .iter()
        .find(|a| a.name == "Signal yellow")
        .unwrap()
        .id
        .clone();
    assert_eq!(
        plate.face_appearances.len(),
        1,
        "{:?}",
        plate.face_appearances
    );
    let (face, id) = plate.face_appearances.iter().next().unwrap();
    assert_eq!(id, &yellow);
    assert!(face.contains("top"), "{face}");
    // The report: what each appearance was given to, the bodies' looks, and
    // what was not set.
    let entry = |name: &str| {
        report
            .appearances
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("no {name} in {:?}", report.appearances))
    };
    assert_eq!(entry("Dark frame").bodies, ["Rail"]);
    assert_eq!(entry("Dark frame").color, [30, 30, 35]);
    assert_eq!(entry("Signal yellow").faces, 1);
    assert!(entry("Signal yellow").bodies.is_empty());
    let reported = |name: &str| {
        report
            .bodies
            .iter()
            .find(|b| b.name == name)
            .unwrap()
            .appearance
            .clone()
    };
    assert_eq!(reported("Rail").as_deref(), Some("Dark frame"));
    assert_eq!(reported("Plain"), None);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("did not come in") && n.contains("Gone")),
        "{:?}",
        report.notes
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("face colors not set") && n.contains("Plate (1)")),
        "{:?}",
        report.notes
    );
}

/// A design without colours keeps MitCad's look: no appearance is made.
#[test]
fn a_design_without_colours_keeps_the_default_look() {
    let mut v = design();
    v.as_object_mut().unwrap().remove("appearances");
    let (doc, report) = import_value(v, &SolidcraftOptions::default());
    assert!(doc.custom_appearances().is_empty());
    assert!(report.appearances.is_empty());
    for b in doc.bodies() {
        assert_eq!(doc.body_appearance(b.uid), None, "{}", b.name);
        assert!(doc.body_attributes(b.uid).face_appearances.is_empty());
    }
}

/// The colours are part of the import's one undo step.
#[test]
fn the_colours_are_part_of_the_imports_undo_step() {
    let options = SolidcraftOptions {
        undo_label: Some("Import Looks".to_owned()),
        ..SolidcraftOptions::default()
    };
    let (mut doc, _) = import_value(design(), &options);
    assert_eq!(doc.custom_appearances().len(), 4);
    doc.undo();
    assert!(doc.custom_appearances().is_empty());
    assert!(doc.bodies().is_empty());
}

/// The check compares the appearances made and the bodies' looks with the
/// expected values.
#[test]
fn the_check_compares_the_appearances() {
    let expected = json!({
        "appearance_count": 4,
        "appearances": [
            {"name": "Dark frame", "color": [30, 30, 35], "bodies": ["Rail"]},
            {"color": [210, 226, 240], "opacity": 0.35, "bodies": ["Glass"]},
            {"name": "Signal yellow", "faces": 1}],
        "bodies": [
            {"name": "Plate", "appearance": "Custom(204,51,51)"},
            {"name": "Plain", "appearance": null}]});
    let options = SolidcraftOptions {
        expected: Some(expected),
        ..SolidcraftOptions::default()
    };
    let (_, report) = import_value(design(), &options);
    let check = report.check.as_ref().unwrap();
    assert!(check.passed, "{:?}", check.failures);
    assert_eq!(check.checks, 6);
    let wrong = json!({
        "appearances": [{"name": "Dark frame", "bodies": ["Plain"]}],
        "bodies": [{"name": "Rail", "appearance": null}]});
    let failed = super::check(&report, &wrong);
    assert!(!failed.passed);
    assert_eq!(failed.failures.len(), 2, "{:?}", failed.failures);
}
