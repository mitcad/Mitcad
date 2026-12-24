// SPDX-License-Identifier: MIT
//! The .solidcraft import on the model's mock kernel: the structure the
//! import makes (timeline, parameters, sketches, components, placeholders).
//! Geometry (volumes, boxes, references by point) is checked with OCCT by
//! `tools/cli/solidcraft-test.cmake`. Contact sets, motion studies and
//! motion links, read through the api's queries, are tested in
//! `core/model-tests/imports` (mitcad#831).

use std::path::{Path, PathBuf};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureDef};
use serde_json::json;

use super::*;

fn design(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../solidcraft/tests/designs")
        .join(name)
}

fn import(name: &str, options: &SolidcraftOptions) -> (Document<MockKernel>, SolidcraftReport) {
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft(&mut doc, &design(name), options)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    (doc, report)
}

fn outcome(report: &SolidcraftReport, name: &str) -> Outcome {
    report
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name} in {:?}", report.features))
        .outcome
}

/// The timeline, parameters and sketches of a part: user parameters keep
/// their names and expressions, a dimension's parameter is its own
/// (`d1 = width`), a feature's input its slot's (`d3 = height`).
#[test]
fn a_part_comes_in_with_its_parameters_and_sketches() {
    let (doc, report) = import(
        "box-fillet-hole.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_eq!(report.format, 27);
    let names: Vec<&str> = report.features.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["Sketch1", "Extrude1", "Fillet1", "Sketch2", "Hole cut"]
    );
    assert_eq!(outcome(&report, "Sketch1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Extrude1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Sketch2"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Hole cut"), Outcome::Parametric);
    let p = doc.parameters();
    let expr = |n: &str| {
        let id = p.find(n).unwrap_or_else(|| panic!("no parameter {n}"));
        p.get(id).unwrap().expression().to_owned()
    };
    assert_eq!(expr("width"), "40 mm");
    assert_eq!(expr("height"), "20 mm");
    assert_eq!(expr("d1"), "width");
    assert_eq!(expr("d3"), "height");
    assert_eq!(expr("d5"), "10 mm");
    // Parameters the dimensions and features own.
    let owner = |n: &str| p.owner(p.find(n).unwrap());
    let extrude = doc.features().find(|f| f.name == "Extrude1").unwrap().uid;
    assert_eq!(owner("d3"), Some(extrude));
    assert_eq!(owner("width"), None);
    let s1 = report
        .sketches
        .iter()
        .find(|s| s.name == "Sketch1")
        .unwrap();
    assert_eq!((s1.curves, s1.constraints, s1.dimensions), (4, 5, 2));
    assert_eq!((s1.constraints_mapped, s1.dimensions_mapped), (5, 2));
    assert!(s1.dropped.is_empty(), "{:?}", s1.dropped);
    // The sketch's dimensions are MitCad's, with the file's parameters.
    let sketch = doc.features().find(|f| f.name == "Sketch1").unwrap();
    let FeatureDef::Sketch(def) = &sketch.def else {
        panic!("Sketch1 is not a sketch")
    };
    assert_eq!(def.entities.len(), 9);
    assert_eq!(def.constraints.len(), 5);
    assert_eq!(def.dimensions.len(), 2);
    // The body has the file's name.
    let body = doc.bodies().into_iter().find(|b| b.name == "Block");
    assert!(
        body.is_some(),
        "{:?}",
        doc.bodies()
            .iter()
            .map(|b| b.name.clone())
            .collect::<Vec<_>>()
    );
}

/// A changed parameter recomputes the features that use it.
#[test]
fn a_changed_parameter_rebuilds() {
    let options = SolidcraftOptions {
        set_parameters: vec![("height".to_owned(), "35 mm".to_owned())],
        ..SolidcraftOptions::default()
    };
    let (doc, report) = import("box-fillet-hole.solidcraft.json", &options);
    assert_eq!(report.changed, [("height".to_owned(), "35 mm".to_owned())]);
    let p = doc.parameters();
    assert_eq!(p.value(p.find("d3").unwrap()), Some(35.0));
    assert!(
        import_solidcraft(
            &mut Document::new(MockKernel::default()),
            &design("box-fillet-hole.solidcraft.json"),
            &SolidcraftOptions {
                set_parameters: vec![("nothing".to_owned(), "1".to_owned())],
                ..SolidcraftOptions::default()
            }
        )
        .unwrap_err()
        .contains("nothing")
    );
}

/// An older format is upgraded first; components get their occurrences.
#[test]
fn an_old_format_comes_in_upgraded() {
    let (doc, report) = import("format-1.solidcraft.json", &SolidcraftOptions::default());
    assert_eq!(report.format, 1);
    assert!(report.upgrades.iter().any(|u| u == "5 to 6"));
    assert_eq!(report.components, 1);
    assert_eq!(report.occurrences, 1);
    // The old XZ plane is a plane of its own with the axes it had.
    let sketch = report
        .features
        .iter()
        .find(|f| f.name == "Sketch1")
        .unwrap();
    assert_eq!(sketch.outcome, Outcome::Parametric, "{:?}", sketch.notes);
    assert!(
        doc.features()
            .any(|f| f.def.type_name() == "construction_plane")
    );
}
/// Features without a MitCad counterpart (here options MitCad has not) are
/// named in the report and hold their place as suppressed placeholders;
/// the timeline goes on.
#[test]
fn unmapped_features_are_placeholders() {
    let v = json!({"format": "solidcraft/27", "name": "U", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10", "height": "10",
         "body_names": ["B"]},
        {"id": 2, "name": "SurfaceTrim1", "type": "surface_trim", "body": "B", "with": "B", "keep": [5, 5, 5],
         "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "2"}},
        {"id": 3, "name": "SurfaceUntrim1", "type": "surface_untrim", "face": {"body": "B", "point": [5, 5, 10]},
         "holes": [[5, 5, 10]]},
        {"id": 4, "name": "Box2", "type": "box", "corner": [20, 0, 0], "length": "5", "width": "5", "height": "5"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "u.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    assert_eq!(outcome(&report, "SurfaceTrim1"), Outcome::Unmapped);
    assert_eq!(outcome(&report, "SurfaceUntrim1"), Outcome::Unmapped);
    assert_eq!(outcome(&report, "Box2"), Outcome::Parametric);
    assert_eq!(
        report.unmapped,
        [
            ("SurfaceTrim".to_owned(), 1),
            ("SurfaceUntrim".to_owned(), 1)
        ]
    );
    let placeholder = doc.features().find(|f| f.name == "SurfaceTrim1").unwrap();
    assert!(placeholder.suppressed);
    assert!(
        doc.import_note(placeholder.uid)
            .unwrap()
            .contains("no MitCad counterpart")
    );
    // Every input is a parameter, the unmapped ones' too.
    assert!(
        report
            .parameters
            .iter()
            .any(|p| p.name == "d4" && p.error.is_none())
    );
}

/// A design of the newest format opens (mitcad#1331): the kinds of the
/// later formats MitCad has no feature for (a path flange, Repair Part;
/// a cone comes in as a Cone since mitcad#2239) and the options it has not (a hole placed by edge distances, a
/// coil of a sketch's profile) are placeholders with their reasons, and
/// the timeline goes on; a pattern names its seed by id. A frame member
/// is one Pipe or Sweep per line (mitcad#2157): this one's lines' sketch
/// is not in the file, so it fails with that reason.
#[test]
fn a_format_50_design_opens_with_placeholders_for_what_has_no_counterpart() {
    let v = json!({"format": "solidcraft/50", "name": "N50", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "40", "width": "40", "height": "10",
         "body_names": ["B"]},
        {"id": 2, "name": "Cone1", "type": "cone", "base": [60, 0, 0], "radius": "5", "top_radius": "0", "height": "10"},
        {"id": 3, "name": "Frame1", "type": "frame_member", "path_sketch": 9, "lines": ["l1"],
         "profile": {"source": "library", "profile": {"kind": "rect_tube", "width": 40, "height": 40, "wall": 3}}},
        {"id": 4, "name": "Repair1", "type": "repair", "body": "B", "gap": "0.1"},
        {"id": 5, "name": "Path1", "type": "sheet_path", "edge": [0, 0, 0], "sketch": 9, "curves": ["l1"]},
        {"id": 6, "name": "Hole1", "type": "hole", "position": [10, 10, 10], "direction": [0, 0, -1],
         "diameter": "3", "references": [{"edge": [0, 5, 10], "distance": "10"}]},
        {"id": 7, "name": "Coil1", "type": "coil", "base": [0, 0, 0], "sketch": 9, "pitch": "2", "turns": "3"},
        {"id": 8, "name": "Copies", "type": "pattern", "features": [1],
         "pattern": {"type": "rectangular", "dir1": [1, 0, 0], "count1": "2", "spacing1": "50"}}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    assert_eq!(file.saved_format, 50);
    // Only the steps of formats 51 to 57 (mitcad#1994), none of its own.
    assert!(
        !file.upgrades.iter().any(|u| u == "thread-nominal-size"),
        "{:?}",
        file.upgrades
    );
    assert!(
        file.upgrades
            .iter()
            .any(|u| u == "two-sided-extrude-fixed-sides"),
        "{:?}",
        file.upgrades
    );
    assert!(file.newer.is_none());
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "n.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    for name in ["Repair1", "Path1", "Hole1", "Coil1"] {
        assert_eq!(outcome(&report, name), Outcome::Unmapped, "{name}");
    }
    assert_eq!(outcome(&report, "Frame1"), Outcome::Failed);
    let frame = doc.features().find(|f| f.name == "Frame1").unwrap();
    assert!(
        doc.import_note(frame.uid)
            .unwrap()
            .contains("the lines' sketch did not come in"),
        "{:?}",
        doc.import_note(frame.uid)
    );
    assert_eq!(outcome(&report, "Box1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Copies"), Outcome::Parametric);
    // A cone is MitCad's Cone since mitcad#2239.
    assert_eq!(outcome(&report, "Cone1"), Outcome::Parametric);
}

/// A SolidCraft drawing is a file of its own: refused as a drawing.
#[test]
fn a_drawing_is_refused_as_one() {
    let e = mitcad_solidcraft::SolidcraftFile::from_value(
        json!({"format": "solidcraft-drawing/1", "sheets": [], "sources": []}),
    )
    .unwrap_err();
    assert!(e.contains("drawing"), "{e}");
}

/// A design whose expected values disagree fails the check.
#[test]
fn the_check_compares_with_expected_values() {
    let options = SolidcraftOptions {
        expected: Some(json!({"timeline": [{"name": "Sketch1"}], "body_count": 7})),
        ..SolidcraftOptions::default()
    };
    let (_, report) = import("box-fillet-hole.solidcraft.json", &options);
    let check = report.check.unwrap();
    assert!(!check.passed);
    assert_eq!(check.failures.len(), 2, "{:?}", check.failures);
}

/// `"valid": true` checks every body with the kernel's checker
/// (mitcad#2175): only then is validity measured; a body the kernel finds
/// not valid, or cannot check (the mock kernel), fails the check.
#[test]
fn the_check_asks_for_valid_bodies() {
    let (_, plain) = import(
        "box-fillet-hole.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert!(!plain.bodies.is_empty());
    assert!(plain.bodies.iter().all(|b| b.valid.is_none()));
    let options = SolidcraftOptions {
        expected: Some(json!({"valid": true})),
        ..SolidcraftOptions::default()
    };
    let (_, report) = import("box-fillet-hole.solidcraft.json", &options);
    let asked = report.check.clone().unwrap();
    assert!(!asked.passed);
    assert!(
        asked
            .failures
            .iter()
            .all(|f| f.contains("validity was not checked")),
        "{:?}",
        asked.failures
    );
    // Measured by a kernel that checks: one body not valid fails, all
    // valid pass.
    let mut measured = report.clone();
    for b in &mut measured.bodies {
        b.valid = Some(true);
    }
    assert!(check(&measured, &json!({"valid": true})).passed);
    measured.bodies[0].valid = Some(false);
    let failed = check(&measured, &json!({"valid": true}));
    assert!(!failed.passed);
    assert_eq!(
        failed.failures,
        [format!("{}: not valid", measured.bodies[0].name)]
    );
    assert!(measured.text().contains(", not valid"));
}

/// Expressions keep their meaning in MitCad's language.
#[test]
fn expressions_are_translated() {
    let v = json!({"format": "solidcraft/27", "name": "E",
        "params": [{"name": "a", "expr": "2,5 mm", "unit": "mm"},
                   {"name": "E", "expr": "hypot(3, 4) mm", "unit": "mm"},
                   {"name": "n", "expr": "3", "unit": ""}],
        "features": []});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "e.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let p = doc.parameters();
    assert_eq!(p.value(p.find("a").unwrap()), Some(2.5));
    // `E` is MitCad's constant: the parameter is `E_`.
    assert_eq!(p.value(p.find("E_").unwrap()), Some(5.0));
    assert_eq!(p.value(p.find("n").unwrap()), Some(3.0));
    let e = report.parameters.iter().find(|r| r.name == "E").unwrap();
    assert_eq!(e.renamed.as_deref(), Some("E_"));
}

/// Embosses come in as MitCad's (mitcad#458): a deboss sinks, one without
/// a face starts from the sketch plane on its targets, one on a wall names
/// the face the import finds.
#[test]
fn embosses_come_in() {
    let (doc, report) = import("emboss.solidcraft.json", &SolidcraftOptions::default());
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    use mitcad_model::features::{EmbossDef, EmbossMode};
    let def = |name: &str| -> EmbossDef {
        let f = doc.features().find(|f| f.name == name).unwrap();
        match &f.def {
            FeatureDef::Emboss(e) => e.clone(),
            other => panic!("{name}: {other:?}"),
        }
    };
    assert_eq!(outcome(&report, "Emboss3"), Outcome::Parametric);
    let top = def("Emboss3");
    assert!(top.face.is_none());
    assert_eq!(top.mode, EmbossMode::Raise);
    assert_eq!(top.participants.len(), 1);
    for (name, mode) in [
        ("Emboss1", EmbossMode::Raise),
        ("Emboss2", EmbossMode::Sink),
    ] {
        let f = report.features.iter().find(|f| f.name == name).unwrap();
        assert_ne!(f.outcome, Outcome::Unmapped, "{name}: {:?}", f.notes);
        if f.outcome != Outcome::Failed {
            assert_eq!(def(name).mode, mode);
        }
    }
}

/// Bounding solids come in as MitCad's `bounding_solid` features
/// (mitcad#460): the bodies the file names (none: every body), the margin
/// its input's parameter (`gap`, or 0 when the file has none), and the
/// box named as SolidCraft names it (the stored name, else `Bounding`).
#[test]
fn bounding_solids_come_in() {
    let (doc, report) = import(
        "bounding-solid.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    for name in ["Stock box", "Lug box", "Envelope"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    let def = |name: &str| {
        let entry = doc.features().find(|f| f.name == name).unwrap();
        let FeatureDef::BoundingSolid(def) = &entry.def else {
            panic!("{name} is not a bounding solid")
        };
        def.clone()
    };
    let p = doc.parameters();
    let expr = |id: mitcad_model::ParamId| p.get(id).unwrap().expression().to_owned();
    let stock = def("Stock box");
    assert_eq!(stock.bodies.len(), 2);
    assert_eq!(expr(stock.margin), "gap");
    let lug = def("Lug box");
    assert_eq!(lug.bodies.len(), 1);
    assert_eq!(p.value(lug.margin), Some(0.0));
    let envelope = def("Envelope");
    assert!(envelope.bodies.is_empty());
    assert_eq!(p.value(envelope.margin), Some(1.0));
    let mut names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Block", "Bounding", "Bounding (2)", "Lug", "Stock"]);
}

/// Boundary fills come in as `boundary_fill` features (mitcad#457): their
/// new bodies named as the file names them, the tools they remove gone,
/// a cut's participants the feature's.
#[test]
fn boundary_fills_come_in() {
    let (doc, report) = import(
        "boundary-fill.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    for name in ["CoreFill", "SidesFill", "SlotsFill"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    let mut names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Core", "Left", "Plate", "Right"]);
    let fill = |name: &str| {
        let entry = doc.features().find(|f| f.name == name).unwrap();
        let FeatureDef::BoundaryFill(def) = &entry.def else {
            panic!("{name} is no boundary fill: {:?}", entry.def);
        };
        def.clone()
    };
    let sides = fill("SidesFill");
    assert_eq!(sides.cells, [[5.0, 5.0, 5.0], [25.0, 25.0, 25.0]]);
    assert!(sides.remove_tools);
    assert!(sides.participants.is_empty());
    let slots = fill("SlotsFill");
    let plate = doc.bodies().iter().find(|b| b.name == "Plate").unwrap().uid;
    assert_eq!(slots.participants, [plate]);
    assert!(!fill("CoreFill").remove_tools);
}

/// Convert Mesh (mitcad#462): a mesh import's body converted by MitCad's
/// `mesh_convert`, its tolerance the input's parameter (`d1 = tol`); a
/// conversion of a body that is no mesh body fails and is a placeholder.
#[test]
fn a_mesh_conversion_comes_in_as_convert_mesh() {
    let (doc, report) = import(
        "mesh-convert.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_eq!(outcome(&report, "Mesh1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "ConvertMesh1"), Outcome::Parametric);
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    let convert = doc
        .features()
        .find(|f| f.name == "ConvertMesh1")
        .expect("ConvertMesh1");
    let FeatureDef::MeshConvert(def) = &convert.def else {
        panic!("{:?}", convert.def)
    };
    assert!(doc.status(convert.uid).is_some_and(|s| s.is_ok()));
    let p = doc.parameters();
    assert_eq!(p.name(def.tolerance), "d1");
    assert_eq!(p.get(def.tolerance).unwrap().expression(), "tol");
    let value = p.value(def.tolerance).unwrap();
    assert!((value - 0.1).abs() < 1e-12, "{value}");
    // The body keeps the file's name.
    assert!(
        doc.bodies()
            .iter()
            .any(|b| b.name == "Plate" && b.uid == def.body)
    );

    let v = json!({"format": "solidcraft/27", "name": "C", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
         "height": "10", "body_names": ["B"]},
        {"id": 2, "name": "ConvertMesh1", "type": "mesh_convert", "body": "B", "tolerance": "0.05"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "c.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    assert_eq!(outcome(&report, "Box1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "ConvertMesh1"), Outcome::Failed);
}

/// Patch, Stitch and Thicken come in as MitCad's (mitcad#456): a patch of
/// sketch regions makes a surface body of the file's name, a thicken new
/// bodies (the surface stays), a stitch keeps the first body's name; a
/// crown is noted as left out.
#[test]
fn surface_features_come_in() {
    let rectangle = |x: f64| {
        json!({"points": [
                {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
                {"id": "p1", "pos": [x, 0.0], "fixed": true},
                {"id": "p2", "pos": [x + 20.0, 0.0], "fixed": true},
                {"id": "p3", "pos": [x + 20.0, 10.0], "fixed": true},
                {"id": "p4", "pos": [x, 10.0], "fixed": true}],
            "curves": [
                {"id": "l1", "type": "line", "a": 1, "b": 2},
                {"id": "l2", "type": "line", "a": 2, "b": 3},
                {"id": "l3", "type": "line", "a": 3, "b": 4},
                {"id": "l4", "type": "line", "a": 4, "b": 1}],
            "constraints": []})
    };
    let v = json!({"format": "solidcraft/27", "name": "S", "params": [], "features": [
        {"id": 1, "name": "Sketch1", "type": "sketch", "plane": {"type": "origin", "name": "XY"},
         "sketch": rectangle(0.0)},
        {"id": 2, "name": "Patch1", "type": "patch", "body_names": ["Sheet"], "sketch": 1,
         "profiles": {"type": "all"}},
        {"id": 3, "name": "Sketch2", "type": "sketch", "plane": {"type": "origin", "name": "XY"},
         "sketch": rectangle(40.0)},
        {"id": 4, "name": "Patch2", "type": "patch", "body_names": ["Other"], "sketch": 3,
         "profiles": {"type": "all"}, "crown": 0.5},
        {"id": 5, "name": "Thicken1", "type": "thicken", "body_names": ["Plate"], "bodies": ["Sheet"],
         "thickness": "2 mm", "symmetric": true, "operation": "new_body"},
        {"id": 6, "name": "Stitch1", "type": "stitch", "bodies": ["Sheet", "Other"], "tolerance": "0.01 mm"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "s.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    for name in ["Patch1", "Thicken1", "Stitch1"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    assert_eq!(outcome(&report, "Patch2"), Outcome::Partial);
    let patch2 = report.features.iter().find(|f| f.name == "Patch2").unwrap();
    assert!(patch2.notes[0].contains("crown"), "{:?}", patch2.notes);
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    let types: Vec<&str> = doc.features().map(|f| f.def.type_name()).collect();
    for t in ["patch", "thicken", "stitch"] {
        assert!(types.contains(&t), "{types:?}");
    }
    // The stitch consumed Other into Sheet; the thickened Plate is new.
    let mut names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Plate", "Sheet"]);
    let thicken = doc.features().find(|f| f.name == "Thicken1").unwrap();
    let FeatureDef::Thicken(def) = &thicken.def else {
        panic!("Thicken1 is not a thicken")
    };
    assert!(def.symmetric);
    // Its thickness is the file's input, a parameter.
    assert_eq!(doc.parameters().value(def.thickness), Some(2.0));
}

/// A sweep's end scale and second rail and a pattern along a chain of
/// curves come in as MitCad's options (mitcad#464); a spline fillet
/// radius is no placeholder any more (its edge is found by its pick, which
/// the mock kernel does not place; OCCT's run is `cli.import_solidcraft`).
#[test]
fn spline_radii_end_scales_two_rails_and_chains_come_in() {
    let (doc, report) = import(
        "fillet-sweep-pattern-options.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_ne!(outcome(&report, "Fillet1"), Outcome::Unmapped);
    for name in ["Sweep1", "Sweep2", "Pattern1"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    let def = |name: &str| {
        doc.features()
            .find(|f| f.name == name)
            .map(|f| f.def.clone())
            .unwrap()
    };
    assert!(matches!(def("Sweep1"), FeatureDef::Sweep(s) if s.end_scale.is_some()));
    assert!(matches!(def("Sweep2"), FeatureDef::Sweep(s) if s.guide_rail2.is_some()));
    // The rails' points where they cross the plane square to the path
    // (mitcad#469; the volume of a rail where it matters is checked in
    // `cli.import_solidcraft`, design sweep-rail-plane).
    assert!(matches!(def("Sweep2"),
        FeatureDef::Sweep(s) if s.rail_point == mitcad_model::RailPoint::Plane));
    assert!(matches!(def("Sweep1"),
        FeatureDef::Sweep(s) if s.rail_point == mitcad_model::RailPoint::Fraction));
    let FeatureDef::PathPattern(pattern) = def("Pattern1") else {
        panic!("Pattern1 is not a path pattern");
    };
    let path = format!("{:?}", pattern.path);
    assert!(path.starts_with("SketchCurves"), "{path}");
    let p = doc.parameters();
    let scale = p.find("taper").unwrap();
    assert_eq!(p.value(scale), Some(0.5));
}

/// Surface extrude, revolve, sweep and loft come in as the solid features'
/// surface mode (mitcad#455): every one parametric, a surface body of each
/// (two of the extrude: its profile's walls and its curves'), named as the
/// file names them.
#[test]
fn surface_sweeps_come_in() {
    let (doc, report) = import(
        "surface-sweeps.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    for name in ["Walls", "Drum", "Swept", "Skin"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    let mut names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Drum", "Fence", "Skin", "Swept", "Tube"]);
    let surface = |name: &str| match &doc.features().find(|f| f.name == name).unwrap().def {
        FeatureDef::Extrude(d) => d.surface,
        FeatureDef::Revolve(d) => d.surface,
        FeatureDef::Sweep(d) => d.surface,
        FeatureDef::Loft(d) => d.surface,
        other => panic!("{name} is a {}", other.type_name()),
    };
    for name in ["Walls", "Drum", "Swept", "Skin"] {
        assert!(surface(name), "{name}");
    }
}

/// Offset Surface comes in as `offset_surface` (mitcad#455): every face of
/// the body without picks; an extend up to an object is not mapped, with
/// the reason.
#[test]
fn surface_offsets_come_in() {
    let v = json!({"format": "solidcraft/27", "name": "O", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10", "height": "10",
         "body_names": ["B"]},
        {"id": 2, "name": "Offset1", "type": "surface_offset", "body": "B", "distance": "1 mm",
         "body_names": ["Skin"], "chain": true},
        {"id": 3, "name": "Extend1", "type": "surface_extend", "body": "Skin", "edges": [[0, 0, 11]],
         "distance": "1", "up_to": "bounds"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "o.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    assert_eq!(outcome(&report, "Offset1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Extend1"), Outcome::Unmapped);
    let offset = doc.features().find(|f| f.name == "Offset1").unwrap();
    let FeatureDef::OffsetSurface(def) = &offset.def else {
        panic!("Offset1 is not an offset surface")
    };
    assert!(def.chain && def.faces.is_empty());
    assert!(doc.bodies().iter().any(|b| b.name == "Skin"));
}

/// Trim and Reverse Normal come in as `trim_surface` and `reverse_normal`
/// (mitcad#455), with the trim's keep point; a trim's "trim with" option and an untrim of some of a face's holes are
/// not mapped, with the reason.
#[test]
fn surface_trims_come_in() {
    let v = json!({"format": "solidcraft/27", "name": "T", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10", "height": "10",
         "body_names": ["B"]},
        {"id": 2, "name": "Offset1", "type": "surface_offset", "body": "B", "distance": "1 mm",
         "body_names": ["Skin"], "chain": true},
        {"id": 3, "name": "Trim1", "type": "surface_trim", "body": "Skin",
         "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "4 mm"},
         "keep": [5, 5, 10]},
        {"id": 4, "name": "Trim2", "type": "surface_trim", "body": "Skin",
         "plane": {"type": "origin", "name": "YZ"}, "keep": [5, 5, 10], "with": "mutual"},
        {"id": 5, "name": "Flip1", "type": "reverse_normal", "body": "Skin"},
        {"id": 6, "name": "Untrim1", "type": "surface_untrim", "face": {"body": "Skin", "point": [5, 5, 11]},
         "holes": [[5, 5, 11]]}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "t.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    assert_eq!(outcome(&report, "Trim1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Flip1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Trim2"), Outcome::Unmapped);
    assert_eq!(outcome(&report, "Untrim1"), Outcome::Unmapped);
    let trim = doc.features().find(|f| f.name == "Trim1").unwrap();
    let FeatureDef::TrimSurface(def) = &trim.def else {
        panic!("Trim1 is not a trim")
    };
    assert_eq!(def.keep, [[5.0, 5.0, 10.0]]);
    let flip = doc.features().find(|f| f.name == "Flip1").unwrap();
    assert!(matches!(&flip.def, FeatureDef::ReverseNormal(d) if d.faces.is_empty()));
}

/// Boundary patches, networks and fairings come in as `boundary_surface`
/// and `fair_surface` (mitcad#455): four curves a loop, two a loft of
/// them, a network of curves each way; a crowned patch is not mapped.
#[test]
fn boundary_surfaces_and_fairings_come_in() {
    let sketch = json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [0.0, 0.0], "fixed": true}, {"id": "p2", "pos": [10.0, 0.0], "fixed": true},
            {"id": "p3", "pos": [10.0, 10.0], "fixed": true}, {"id": "p4", "pos": [0.0, 10.0], "fixed": true}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2}, {"id": "l2", "type": "line", "a": 2, "b": 3},
            {"id": "l3", "type": "line", "a": 3, "b": 4}, {"id": "l4", "type": "line", "a": 4, "b": 1}],
        "constraints": []});
    let curve = |c: &str| json!({"sketch": 1, "curves": [c]});
    let v = json!({"format": "solidcraft/27", "name": "N", "params": [], "features": [
        {"id": 1, "name": "Square", "type": "sketch", "plane": {"type": "origin", "name": "XY"}, "sketch": sketch},
        {"id": 2, "name": "Lid", "type": "surface_boundary", "sketch": 1, "curves": ["l1", "l2", "l3", "l4"],
         "body_names": ["Lid"]},
        {"id": 3, "name": "Bridge", "type": "surface_boundary", "sketch": 1, "curves": ["l1", "l3"],
         "orders": ["g1", "g2"], "body_names": ["Bridge"]},
        {"id": 4, "name": "Dome", "type": "surface_boundary", "sketch": 1, "curves": ["l1", "l3"], "crown": 0.5},
        {"id": 5, "name": "Net", "type": "surface_network", "u": [curve("l1"), curve("l3")],
         "v": [curve("l2"), curve("l4")], "body_names": ["Net"]},
        {"id": 6, "name": "Smooth", "type": "surface_fair", "body": "Net", "tolerance": "0.2 mm",
         "iterations": 3, "keep_edges": false}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "n.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    for name in ["Lid", "Bridge", "Net", "Smooth"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    assert_eq!(outcome(&report, "Dome"), Outcome::Unmapped);
    let def = |name: &str| {
        doc.features()
            .find(|f| f.name == name)
            .map(|f| f.def.clone())
            .unwrap()
    };
    assert!(matches!(def("Lid"), FeatureDef::BoundarySurface(d) if d.boundary.len() == 4));
    assert!(
        matches!(def("Bridge"), FeatureDef::BoundarySurface(d) if d.u.len() == 2 && d.v.is_empty())
    );
    assert!(
        matches!(def("Net"), FeatureDef::BoundarySurface(d) if d.u.len() == 2 && d.v.len() == 2)
    );
    let FeatureDef::FairSurface(fair) = def("Smooth") else {
        panic!("Smooth is not a fairing")
    };
    assert!(fair.iterations == 3 && !fair.keep_edges && fair.faces.is_empty());
    assert_eq!(doc.parameters().value(fair.tolerance), Some(0.2));
}

/// A Join To Object of a design before format 40 keeps the body it runs to
/// apart (mitcad#1603): when that body is its only target, the one body of
/// its component or the one it names, the tool joins nothing and comes in
/// as a new body of its own, with a note, so the design has two bodies.
#[test]
fn a_join_keeping_its_only_target_apart_is_a_new_body() {
    use mitcad_model::features::{Extent, ExtentObject, Operation as ModelOperation};
    for targets in [json!([]), json!(["Body1"])] {
        let sketch = json!({
            "points": [
                {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
                {"id": "p1", "pos": [2.0, 2.0], "fixed": true},
                {"id": "p2", "pos": [4.0, 2.0], "fixed": true},
                {"id": "p3", "pos": [4.0, 4.0], "fixed": true},
                {"id": "p4", "pos": [2.0, 4.0], "fixed": true}],
            "curves": [
                {"id": "l1", "type": "line", "a": 1, "b": 2},
                {"id": "l2", "type": "line", "a": 2, "b": 3},
                {"id": "l3", "type": "line", "a": 3, "b": 4},
                {"id": "l4", "type": "line", "a": 4, "b": 1}],
            "constraints": []});
        // A box from z 0 to 10; a square sketched at z 20 extruded down to
        // the box's top face.
        let v = json!({"format": "solidcraft/39", "name": "J", "params": [], "features": [
            {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
             "height": "10", "body_names": ["Body1"]},
            {"id": 2, "name": "Sketch1", "type": "sketch",
             "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "20"},
             "sketch": sketch},
            {"id": 3, "name": "Extrude1", "type": "extrude", "sketch": 2, "profiles": {"type": "all"},
             "extent": {"distance": "10", "to": [3, 3, 10]}, "operation": "join", "targets": targets.clone()}]});
        let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
        let mut doc = Document::new(MockKernel::default());
        // The box's faces on its bounds, so that the extent's point finds
        // the top face (and the body it belongs to).
        doc.kernel().box_faces.set(true);
        let report = import_solidcraft_file(
            &mut doc,
            file,
            "j.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome(&report, "Box1"), Outcome::Parametric, "{targets}");
        let extrude = report
            .features
            .iter()
            .find(|f| f.name == "Extrude1")
            .unwrap();
        assert_eq!(
            extrude.outcome,
            Outcome::Partial,
            "{targets}: {:?}",
            extrude.notes
        );
        assert!(
            extrude.notes.iter().any(|n| n.contains("a new body")),
            "{targets}: {:?}",
            extrude.notes
        );
        let entry = doc.features().find(|f| f.name == "Extrude1").unwrap();
        let FeatureDef::Extrude(def) = &entry.def else {
            panic!("Extrude1 is not an extrude: {:?}", entry.def)
        };
        assert!(
            matches!(&def.extent, Extent::ToObject { object, .. }
                if matches!(**object, ExtentObject::Face { .. })),
            "{targets}: {:?}",
            def.extent
        );
        assert_eq!(def.operation, ModelOperation::NewBody, "{targets}");
        assert!(def.participants.is_empty(), "{targets}");
        assert!(
            doc.status(entry.uid).is_some_and(|s| s.is_ok()),
            "{targets}"
        );
        let names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
        assert_eq!(names.len(), 2, "{targets}: {names:?}");
        assert!(names.iter().any(|n| n == "Body1"), "{targets}: {names:?}");
    }
}

/// A join with no body to join comes in as a new body, as SolidCraft makes
/// it (mitcad#4408): a revolve, an extrude or a primitive joining with no
/// targets (or only `*`) and no body in its component yet, with a note. A
/// join after it, with that body there, still joins; a cut with no body
/// still fails.
#[test]
fn a_join_with_no_body_to_join_is_a_new_body() {
    use mitcad_model::features::Operation as ModelOperation;
    fn import(features: serde_json::Value) -> (Document<MockKernel>, SolidcraftReport) {
        let v = json!({"format": "solidcraft/36", "name": "J", "params": [], "features": features});
        let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import_solidcraft_file(
            &mut doc,
            file,
            "j.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        (doc, report)
    }
    fn entry<'r>(report: &'r SolidcraftReport, name: &str) -> &'r FeatureReport {
        report
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name} in {:?}", report.features))
    }
    fn operation(doc: &Document<MockKernel>, name: &str) -> ModelOperation {
        let e = doc.features().find(|f| f.name == name).unwrap();
        assert!(doc.status(e.uid).is_some_and(|s| s.is_ok()), "{name}");
        match &e.def {
            FeatureDef::Revolve(d) => d.operation,
            FeatureDef::Extrude(d) => d.operation,
            FeatureDef::Box(d) => d.operation,
            other => panic!("{name}: {other:?}"),
        }
    }
    const NOTE: &str = "a new body: it has no body to join";
    let sketch = json!({"id": 1, "name": "Sketch1", "type": "sketch",
        "plane": {"type": "origin", "name": "XY"},
        "sketch": {
            "points": [
                {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
                {"id": "p1", "pos": [2.0, 2.0], "fixed": true},
                {"id": "p2", "pos": [4.0, 2.0], "fixed": true},
                {"id": "p3", "pos": [4.0, 4.0], "fixed": true},
                {"id": "p4", "pos": [2.0, 4.0], "fixed": true}],
            "curves": [
                {"id": "l1", "type": "line", "a": 1, "b": 2},
                {"id": "l2", "type": "line", "a": 2, "b": 3},
                {"id": "l3", "type": "line", "a": 3, "b": 4},
                {"id": "l4", "type": "line", "a": 4, "b": 1}],
            "constraints": []}});
    // A join revolve first: a new body; a join extrude after it joins it.
    for targets in [json!([]), json!(["*"])] {
        let (doc, report) = import(json!([sketch,
            {"id": 2, "name": "Revolve1", "type": "revolve", "sketch": 1,
             "profiles": {"type": "all"}, "axis": {"type": "sketch_axis", "axis": "y"},
             "angle": "360 deg", "operation": "join", "targets": targets.clone()},
            {"id": 3, "name": "Extrude1", "type": "extrude", "sketch": 1,
             "profiles": {"type": "all"}, "extent": {"distance": "5"},
             "operation": "join", "targets": targets.clone()}]));
        let revolve = entry(&report, "Revolve1");
        assert_eq!(revolve.outcome, Outcome::Partial, "{targets}: {revolve:?}");
        assert_eq!(revolve.notes, [NOTE], "{targets}");
        assert_eq!(
            operation(&doc, "Revolve1"),
            ModelOperation::NewBody,
            "{targets}"
        );
        let extrude = entry(&report, "Extrude1");
        assert_eq!(
            extrude.outcome,
            Outcome::Parametric,
            "{targets}: {extrude:?}"
        );
        assert_eq!(
            operation(&doc, "Extrude1"),
            ModelOperation::Join,
            "{targets}"
        );
        assert_eq!(doc.bodies().len(), 1, "{targets}");
    }
    // A cut with no body still fails; a join extrude after it is a new
    // body, and a box joining every body (`*`) after that joins it.
    let (doc, report) = import(json!([sketch,
        {"id": 2, "name": "Cut1", "type": "extrude", "sketch": 1,
         "profiles": {"type": "all"}, "extent": {"distance": "5"}, "operation": "cut"},
        {"id": 3, "name": "Extrude1", "type": "extrude", "sketch": 1,
         "profiles": {"type": "all"}, "extent": {"distance": "5"}, "operation": "join"},
        {"id": 4, "name": "Box1", "type": "box", "corner": [3, 3, 0], "length": "4",
         "width": "4", "height": "2", "operation": "join", "participants": ["*"]}]));
    assert_eq!(outcome(&report, "Cut1"), Outcome::Failed);
    let extrude = entry(&report, "Extrude1");
    assert_eq!(extrude.outcome, Outcome::Partial, "{extrude:?}");
    assert_eq!(extrude.notes, [NOTE]);
    assert_eq!(operation(&doc, "Extrude1"), ModelOperation::NewBody);
    assert_eq!(outcome(&report, "Box1"), Outcome::Parametric);
    assert_eq!(operation(&doc, "Box1"), ModelOperation::Join);
    assert_eq!(doc.bodies().len(), 1);
    // A join box first in its design: a new body.
    let (doc, report) = import(json!([
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "4",
         "width": "4", "height": "2", "operation": "join"}]));
    assert_eq!(entry(&report, "Box1").notes, [NOTE]);
    assert_eq!(operation(&doc, "Box1"), ModelOperation::NewBody);
    assert_eq!(doc.bodies().len(), 1);
}

/// A modelled thread runs its grooves out (mitcad#1302): SolidCraft runs
/// its groove a pitch past an end of the face, a cone there too, and
/// leaves no flat lip. A cosmetic thread has no ends to cut.
#[test]
fn a_modelled_thread_runs_out() {
    let modelled = features::thread_def("F2.b0", "F2:side0", "M8", true, "high_end");
    assert_eq!(modelled["type"], "thread", "{modelled}");
    assert_eq!(modelled["modeled"], true, "{modelled}");
    assert_eq!(modelled["ends"], "run_out", "{modelled}");
    assert_eq!(
        modelled["faces"],
        json!([{"body": "F2.b0", "face": "F2:side0"}]),
        "{modelled}"
    );
    assert_eq!(
        modelled["thread"],
        json!({"designation": "M8"}),
        "{modelled}"
    );
    assert_eq!(modelled["location"], "high_end", "{modelled}");
    let cosmetic = features::thread_def("F2.b0", "F2:side0", "M8", false, "low_end");
    assert_eq!(cosmetic["modeled"], false, "{cosmetic}");
    assert!(cosmetic.get("ends").is_none(), "{cosmetic}");
}

/// The definition a feature of the import became, as its debug text.
fn def_of(doc: &Document<MockKernel>, name: &str) -> String {
    let entry = doc
        .features()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"));
    format!("{:?}", entry.def)
}

/// A design SolidCraft 0.43.0 saves (format 57, mitcad#1994) opens with
/// only the steps of formats 58 to 63 to run (none of which changes it)
/// and no warning: a two-sided extrude of
/// entered distances is MitCad's signed one (Direction fixes the sides, a
/// sign turns its own side over), a revolve's fixed axis whose origin is a
/// parameter is fixed where it puts it now, a revolve about another
/// sketch's line takes that line, a box placed by its center is MitCad's
/// box from its corner, its height both ways.
#[test]
fn a_format_57_design_opens_as_it_is() {
    use mitcad_model::features::Extent;
    let (doc, report) = import(
        "format-57-holes-threads-revolve.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_eq!(report.format, 57);
    assert!(report.newer.is_none());
    assert_eq!(
        report.upgrades,
        [
            "extrude-from-slanted-face",
            "sketch-reference-placements",
            "surface-sweep-exact-spline-path",
            "sheet-edge-names",
            "sheet-face-names",
            "sheet-hem-gap",
            "sheet-surface-convert"
        ],
        "{:?}",
        report.upgrades
    );
    assert_eq!(outcome(&report, "Slab"), Outcome::Parametric);
    let slab = doc.features().find(|f| f.name == "Slab").unwrap();
    let FeatureDef::Extrude(extrude) = &slab.def else {
        panic!("Slab is not an extrude: {:?}", slab.def)
    };
    assert!(
        matches!(extrude.extent, Extent::TwoSides { signed: true, .. }),
        "{:?}",
        extrude.extent
    );
    assert!(!extrude.flip);
    let ring = report.features.iter().find(|f| f.name == "Ring").unwrap();
    assert_eq!(ring.outcome, Outcome::Partial, "{:?}", ring.notes);
    assert!(
        ring.notes
            .iter()
            .any(|n| n.contains("axis is fixed where its expressions put it now")),
        "{:?}",
        ring.notes
    );
    let ring_def = def_of(&doc, "Ring");
    assert!(ring_def.contains("[60.0, 0.0, 0.0]"), "{ring_def}");
    assert_eq!(outcome(&report, "Collar"), Outcome::Parametric);
    let cube = def_of(&doc, "Cube");
    assert!(cube.contains("symmetric: true"), "{cube}");
    assert!(cube.contains("95.0") && cube.contains("-5.0"), "{cube}");
    // A tapped hole's tolerance class is a drawing's: nothing of it here.
    let tapped = report.features.iter().find(|f| f.name == "Tapped").unwrap();
    assert!(
        !tapped.notes.iter().any(|n| n.contains("6H")),
        "{:?}",
        tapped.notes
    );
}

/// The same two-sided extrude in a design before format 51 keeps its older
/// reading (`second_follows_first`): the first side goes where its sign
/// sends it and the second to the other side of it, MitCad's unsigned
/// sides with the extrude flipped.
#[test]
fn an_older_two_sided_extrude_keeps_its_sides() {
    use mitcad_model::features::Extent;
    let mut v: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(design("format-57-holes-threads-revolve.solidcraft.json"))
            .unwrap(),
    )
    .unwrap();
    v["format"] = json!("solidcraft/50");
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    assert!(
        file.upgrades
            .iter()
            .any(|u| u == "two-sided-extrude-fixed-sides")
    );
    let mut doc = Document::new(MockKernel::default());
    import_solidcraft_file(
        &mut doc,
        file,
        "old.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let slab = doc.features().find(|f| f.name == "Slab").unwrap();
    let FeatureDef::Extrude(extrude) = &slab.def else {
        panic!("Slab is not an extrude: {:?}", slab.def)
    };
    assert!(
        matches!(extrude.extent, Extent::TwoSides { signed: false, .. }),
        "{:?}",
        extrude.extent
    );
    assert!(
        extrude.flip,
        "a negative first side goes against the normal"
    );
}

/// A design a newer SolidCraft saved (format 64, past 0.45.0's 63) opens
/// with a warning that names its format and says features may build
/// differently; a feature of a kind this import does not know keeps its
/// place as a placeholder with the reason, and the section and the
/// parameter it cannot read are left out and named (mitcad#1994,
/// mitcad#2153).
#[test]
fn a_newer_design_opens_with_a_warning() {
    let (doc, report) = import(
        "format-64-newer.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_eq!(report.format, 64);
    let newer = report.newer.as_ref().expect("a newer design");
    assert_eq!((newer.format, newer.reads_up_to), (64, 63));
    assert!(
        newer
            .warning
            .starts_with("Saved by a newer SolidCraft (format 64;"),
        "{}",
        newer.warning
    );
    assert!(
        newer.warning.contains("may build differently"),
        "{}",
        newer.warning
    );
    assert!(
        newer
            .left_out
            .iter()
            .any(|l| l.contains("`lattice_library`")),
        "{:?}",
        newer.left_out
    );
    assert!(
        newer.left_out.iter().any(|l| l.contains("`spin`")),
        "{:?}",
        newer.left_out
    );
    assert_eq!(outcome(&report, "Block"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Lattice"), Outcome::Unmapped);
    assert_eq!(outcome(&report, "Lid"), Outcome::Parametric);
    let lattice = doc.features().find(|f| f.name == "Lattice").unwrap();
    assert!(lattice.suppressed);
    assert!(
        doc.import_note(lattice.uid)
            .unwrap()
            .contains("saved by a newer SolidCraft"),
    );
    // The warning is the result's first notice that is not an error.
    let notices = report.notices();
    assert_eq!(notices[0].message, newer.warning);
    assert!(
        report
            .text()
            .contains("warning: Saved by a newer SolidCraft")
    );
}

/// A design of the pinned format that lists a change this import does not
/// know opens too, the warning naming the change.
#[test]
fn an_unknown_change_opens_with_a_warning_naming_it() {
    let v = json!({"format": "solidcraft/57", "format_pending": ["a-later-change"], "name": "U",
        "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
         "height": "10", "body_names": ["B"]}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "u.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let newer = report.newer.as_ref().expect("a newer design");
    assert_eq!(newer.unknown_changes, ["a-later-change"]);
    assert!(
        newer.warning.contains("`a-later-change`"),
        "{}",
        newer.warning
    );
    assert_eq!(outcome(&report, "Box1"), Outcome::Parametric);
}

/// The kinds and options of formats 51 to 57 without a MitCad counterpart
/// are placeholders with their reasons, and the timeline goes on: a
/// patch of 3D sketch loops, a flange
/// whose edge is split into stretches, a move whose copies take their
/// sources' placements in another component (mitcad#1994). Notes anchored
/// in the model are named in the report.
#[test]
fn format_57_kinds_without_a_counterpart_are_placeholders() {
    let frame = json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [5, 0, 0, 1]]);
    let v = json!({"format": "solidcraft/57", "name": "K", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "40", "width": "40", "height": "10",
         "body_names": ["B"]},
        {"id": 3, "name": "Cap", "type": "frame_end_cap", "ends": [], "thickness": "3", "chamfer": "1"},
        {"id": 4, "name": "Patch3d", "type": "patch", "sketch": 9, "profiles_3d": [0]},
        {"id": 5, "name": "Flange", "type": "sheet_flange", "height": "10", "angle": "90 deg",
         "edges": [{"point": [0, 0, 0], "segments": [{"from": 0.0, "to": 0.5}]}]},
        {"id": 6, "name": "Copy", "type": "move", "bodies": ["B"], "translate": [0, 0, 0], "copy": true,
         "copy_frames": [frame]},
        {"id": 7, "name": "Box2", "type": "box", "corner": [60, 0, 0], "length": "5", "width": "5", "height": "5"}],
        "notes": [{"id": 8, "anchor": [0, 0, 10], "text": "Check this"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    assert!(file.newer.is_none());
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "k.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    for name in ["Patch3d", "Flange", "Copy"] {
        assert_eq!(outcome(&report, name), Outcome::Unmapped, "{name}");
    }
    // An end cap of no member's end fails in words (mitcad#2243: end caps
    // come in as `end_cap` features).
    assert_eq!(outcome(&report, "Cap"), Outcome::Failed);
    assert_eq!(outcome(&report, "Box2"), Outcome::Parametric);
    let cap = doc.features().find(|f| f.name == "Cap").unwrap();
    assert!(doc.import_note(cap.uid).unwrap().contains("end cap"));
    assert!(
        report.notes.iter().any(|n| n.starts_with("a note (text")),
        "{:?}",
        report.notes
    );
}

/// The options of formats 51 to 57 MitCad has come in: a bridged
/// counterbore as MitCad's stepped print bridging, a move about a point of
/// its own given by a parameter (mitcad#1994).
#[test]
fn format_57_options_come_in() {
    let v = json!({"format": "solidcraft/57", "name": "O", "params": [{"name": "px", "expr": "5 mm", "unit": "mm"}], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "40", "width": "40", "height": "10",
         "body_names": ["B"]},
        {"id": 2, "name": "Bridged", "type": "hole", "position": [20, 20, 10], "direction": [0, 0, -1],
         "diameter": "3", "hole": {"type": "counterbore", "cb_diameter": "6", "cb_depth": "2", "bridge": "0.2 mm"}},
        {"id": 3, "name": "Turn", "type": "move", "bodies": ["B"], "translate": [0, 0, 0],
         "rotate_axis": [0, 0, 1], "origin": ["px", 0, 0], "angle": "90 deg"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "o.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let bridged = report
        .features
        .iter()
        .find(|f| f.name == "Bridged")
        .unwrap();
    assert_eq!(bridged.outcome, Outcome::Partial, "{:?}", bridged.notes);
    assert!(
        bridged.notes.iter().any(|n| n.contains("print bridging")),
        "{:?}",
        bridged.notes
    );
    let hole = def_of(&doc, "Bridged");
    assert!(hole.contains("print_bridging: Stepped"), "{hole}");
    let turn = report.features.iter().find(|f| f.name == "Turn").unwrap();
    assert_eq!(turn.outcome, Outcome::Partial, "{:?}", turn.notes);
    let rotate = def_of(&doc, "Turn (turn)");
    assert!(rotate.contains("[5.0, 0.0, 0.0]"), "{rotate}");
}

/// A modelled hole tapped `Rp 1/2` (ISO 7-1's parallel internal thread) is
/// MitCad's since mitcad#6297, no placeholder.
#[test]
fn a_modelled_rp_hole_comes_in() {
    let v = json!({"format": "solidcraft/57", "name": "R", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "40", "width": "40", "height": "20",
         "body_names": ["B"]},
        {"id": 2, "name": "Socket", "type": "hole", "position": [20, 20, 20], "direction": [0, 0, -1],
         "diameter": "18.6", "hole": {"type": "simple"}, "thread": "Rp 1/2", "modeled": true}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "r.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    assert_eq!(outcome(&report, "Socket"), Outcome::Partial);
    let hole = def_of(&doc, "Socket");
    assert!(
        hole.contains("IsoParallel") && hole.contains("Rp 1/2"),
        "{hole}"
    );
}

/// A design SolidCraft 0.45.0 saves (format 63, mitcad#2153) opens without
/// the newer-format warning and with nothing to upgrade. A bounding solid
/// whose six side margins are one expression is MitCad's of that margin;
/// one with a margin of its own on each side is a placeholder with the
/// reason.
#[test]
fn a_format_63_design_opens_without_a_warning() {
    let (doc, report) = import(
        "format-63-hem-slanted-fillet-bounding.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_eq!(report.format, 63);
    assert!(report.newer.is_none());
    assert!(report.upgrades.is_empty(), "{:?}", report.upgrades);
    assert!(
        !report.notices().iter().any(|n| n.message.contains("newer")),
        "{:?}",
        report.notices()
    );
    let names: Vec<&str> = report.features.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Outline",
            "Base",
            "Hem1",
            "Hem2",
            "Block",
            "Bevel",
            "PegSketch",
            "Peg",
            "Cube",
            "Round",
            "Envelope",
            "Even"
        ]
    );
    assert_eq!(outcome(&report, "Envelope"), Outcome::Unmapped);
    let envelope = doc.features().find(|f| f.name == "Envelope").unwrap();
    assert!(envelope.suppressed);
    assert!(
        doc.import_note(envelope.uid)
            .unwrap()
            .contains("a margin of its own on each side")
    );
    assert_eq!(outcome(&report, "Even"), Outcome::Parametric);
    let even = doc.features().find(|f| f.name == "Even").unwrap();
    let FeatureDef::BoundingSolid(def) = &even.def else {
        panic!("Even is not a bounding solid: {:?}", even.def)
    };
    assert_eq!(doc.parameters().value(def.margin), Some(1.0));
}

/// The kinds and options of formats 58 to 63 without a MitCad counterpart
/// are placeholders with their reasons, and the timeline goes on: a
/// conversion of a whole body from its faces, a recognition from the
/// body's largest face, a conversion of several faces or with engravings,
/// an import kept as B-rep records, a pattern of bodies where a placement
/// shows them, a component's
/// envelope that has subcomponents (mitcad#2153). Drawings and rigid
/// groups are named in the report.
#[test]
fn format_63_kinds_without_a_counterpart_are_placeholders() {
    let v = json!({"format": "solidcraft/63", "name": "K", "params": [],
        "components": [{"id": 20, "name": "Sub"}],
        "assembly": {"rigid_groups": [{"id": 41, "name": "Board", "component": 20, "members": [21]}]},
        "drawings": [{"format": "solidcraft-drawing/1", "sheets": []}],
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "40", "width": "40", "height": "10",
         "body_names": ["B"]},
        {"id": 2, "name": "Whole", "type": "sheet_surface_convert", "body": "B"},
        {"id": 3, "name": "Largest", "type": "sheet_recognize", "body": "B"},
        {"id": 4, "name": "Bent", "type": "sheet_recognize", "body": "B", "face": [20, 20, 10],
         "bends": [[0, 20, 10]]},
        {"id": 5, "name": "Several", "type": "sheet_convert", "body": "B", "face": [20, 20, 10],
         "faces": [[20, 0, 5]], "bends": [[20, 0, 10]]},
        {"id": 6, "name": "Engraved", "type": "sheet_convert", "body": "B", "face": [20, 20, 10],
         "engrave": [[20, 20, 9]], "bends": [[20, 0, 10]]},
        {"id": 7, "name": "Outside", "type": "sheet_convert", "body": "B", "face": [20, 20, 10],
         "direction": "outside", "bends": [[20, 0, 10]]},
        {"id": 8, "name": "Records", "type": "import", "file": "part.rec", "step": "",
         "records": {"bodies": []}},
        {"id": 9, "name": "Placed", "type": "pattern", "features": [], "bodies": ["B"],
         "placements": [[21]], "pattern": {"type": "rectangular", "dir1": [1, 0, 0], "count1": "2", "spacing1": "50"}},
        {"id": 12, "name": "Contents", "type": "bounding_solid", "bodies": [], "contents": true},
        {"id": 13, "name": "Box2", "type": "box", "corner": [60, 0, 0], "length": "5", "width": "5", "height": "5"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    assert!(file.newer.is_none());
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "k.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    for (name, why) in [
        ("Whole", "whole body to sheet metal"),
        ("Largest", "largest face"),
        ("Bent", "bent walls"),
        ("Several", "several picked faces"),
        ("Engraved", "engravings"),
        ("Outside", "`outside`"),
        ("Records", "B-rep records"),
        ("Placed", "where a placement of their component shows them"),
        ("Contents", "subcomponents"),
    ] {
        assert_eq!(outcome(&report, name), Outcome::Unmapped, "{name}");
        let feature = doc.features().find(|f| f.name == name).unwrap();
        let note = doc.import_note(feature.uid).unwrap();
        assert!(note.contains(why), "{name}: {note}");
    }
    assert_eq!(outcome(&report, "Box2"), Outcome::Parametric);
    assert!(
        report.notes.iter().any(|n| n == "a drawing: not mapped"),
        "{:?}",
        report.notes
    );
    assert!(
        report.notes.iter().any(|n| n.starts_with("a rigid group")),
        "{:?}",
        report.notes
    );
}

/// A fillet that rounds each picked edge at its own radius (format 60) is
/// one MitCad fillet per body, a set per edge with its radius's slot; one
/// whose other options SolidCraft refuses edge radii with fails as it does
/// there (mitcad#2153).
#[test]
fn a_fillet_of_edge_radii_comes_in_as_a_set_per_edge() {
    let v = json!({"format": "solidcraft/63", "name": "R", "params": [{"name": "r2", "expr": "3 mm", "unit": "mm"}],
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "20", "width": "20", "height": "20",
         "body_names": ["B"]},
        {"id": 2, "name": "Round", "type": "fillet", "edges": [[10, 0, 20], [10, 20, 20]],
         "edge_names": ["F1:+z|F1:-y", "F1:+y|F1:+z"], "radius": "2", "edge_radii": ["2", "r2"],
         "tangent_chain": false},
        {"id": 3, "name": "Chained", "type": "fillet", "edges": [[0, 10, 20]],
         "radius": "1", "edge_radii": ["1"]}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "r.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    // The mock kernel finds a box's edges only as far as its faces go: where
    // it finds both, the fillet is one feature of a set per edge.
    let round = report.features.iter().find(|f| f.name == "Round").unwrap();
    if round.outcome == Outcome::Parametric {
        let def = def_of(&doc, "Round");
        assert_eq!(def.matches("Constant").count(), 2, "{def}");
    } else {
        assert_eq!(round.outcome, Outcome::Failed, "{:?}", round.notes);
    }
    // Tangent chains (the default) with edge radii: SolidCraft refuses it.
    let chained = report
        .features
        .iter()
        .find(|f| f.name == "Chained")
        .unwrap();
    assert_eq!(chained.outcome, Outcome::Failed);
    assert!(
        chained
            .notes
            .iter()
            .any(|n| n.contains("SolidCraft refuses it too")),
        "{:?}",
        chained.notes
    );
}

/// Cell grids come in as MitCad's `cell_grid` (mitcad#2238): the field's
/// profiles, the shape, size (its user parameter), web, edge cells, depth,
/// direction and targets the file has.
#[test]
fn cell_grids_come_in() {
    use mitcad_model::features::cell_grid::{CellClip, CellDirection, CellShape};
    let (doc, report) = import("cell-grid.solidcraft.json", &SolidcraftOptions::default());
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    assert_eq!(outcome(&report, "Vents"), Outcome::Parametric);
    let entry = doc.features().find(|f| f.name == "Vents").unwrap();
    let FeatureDef::CellGrid(grid) = &entry.def else {
        panic!("Vents is not a cell grid: {:?}", entry.def)
    };
    assert_eq!(grid.shape, CellShape::Hexagon);
    assert_eq!(grid.clip, CellClip::Whole);
    assert_eq!(grid.direction, CellDirection::Positive);
    assert!(!grid.through_all);
    assert_eq!(grid.profiles.len(), 1);
    assert_eq!(grid.targets.len(), 1);
    let p = doc.parameters();
    assert_eq!(p.value(grid.size), Some(8.0));
    assert_eq!(p.value(grid.web), Some(2.0));
    assert_eq!(grid.depth.and_then(|d| p.value(d)), Some(4.0));
    assert!(p.get(grid.size).unwrap().expression().contains("cell"));
    // Edge cells of the keep-outs as the field's: none of their own.
    assert_eq!(grid.keepout_clip, None);
}

/// A cell grid whose keep-outs have edge cells of their own (mitcad#4775)
/// keeps them as `keepout_clip`, without a note; a margin kept with whole
/// cells is noted when the keep-outs' cells are snapped.
#[test]
fn a_cell_grids_keep_out_edge_cells_come_in() {
    use mitcad_model::features::cell_grid::CellClip;
    let text = std::fs::read_to_string(design("cell-grid.solidcraft.json")).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    for (own, margin, noted) in [("free", None, false), ("snap", Some("1 mm"), true)] {
        let mut copy = value.clone();
        let mut grid = copy["features"][2].take();
        grid["keepout_clip"] = json!(own);
        if let Some(margin) = margin {
            grid["margin"] = json!(margin);
        }
        copy["features"][2] = grid;
        let file = mitcad_solidcraft::SolidcraftFile::from_value(copy).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import_solidcraft_file(
            &mut doc,
            file,
            "cell-grid.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        let entry = report
            .features
            .iter()
            .find(|f| f.name == "Vents")
            .expect("Vents");
        assert!(
            !entry
                .notes
                .iter()
                .any(|n| n.contains("keep-outs' edge cells are")),
            "{own}: {:?}",
            entry.notes
        );
        assert_eq!(
            entry
                .notes
                .iter()
                .any(|n| n.contains("snapped edge cells too")),
            noted,
            "{own}: {:?}",
            entry.notes
        );
        let feature = doc.features().find(|f| f.name == "Vents").unwrap();
        let FeatureDef::CellGrid(def) = &feature.def else {
            panic!("Vents is not a cell grid: {:?}", feature.def)
        };
        let want = if own == "free" {
            CellClip::Free
        } else {
            CellClip::Snap
        };
        assert_eq!(def.clip, CellClip::Whole);
        assert_eq!(def.keepout_clip, Some(want), "{own}");
    }
    // The file's own design is unchanged by the copies.
    assert!(value["features"][2].get("keepout_clip").is_none());
}

/// Cones and frustums (format 40) are MitCad's Cone (mitcad#2239), each on
/// the plane across its axis through its base point: a full cone ending in
/// an apex (no top face), a frustum along X sized by a parameter and
/// standing against its axis (a negative height), a frustum cut into a
/// block from its top face down; each parametric, its inputs the file's.
#[test]
fn cones_come_in_as_cones() {
    let (doc, report) = import(
        "format-50-cone.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    for name in ["Point", "Frustum", "Block", "Countersink"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    let p = doc.parameters();
    let cone = |name: &str| {
        let feature = doc.features().find(|f| f.name == name).unwrap();
        let FeatureDef::Cone(def) = &feature.def else {
            panic!("{name} is not a cone: {:?}", feature.def)
        };
        assert_eq!(
            doc.status(feature.uid),
            Some(&mitcad_model::FeatureStatus::Ok),
            "{name}"
        );
        (feature.uid, def.clone())
    };
    let values = |def: &mitcad_model::features::ConeDef| {
        (
            p.value(def.radius),
            def.top_radius.and_then(|t| p.value(t)),
            p.value(def.height),
        )
    };
    // A body's faces of its own cone: the countersink cuts every body of
    // the component (the file gives it no targets), and the mock kernel
    // adds the tool's faces to each body it cuts, near or not.
    let faces = |body: &str, feature: mitcad_model::FeatureUid| -> Vec<String> {
        let view = doc.bodies().into_iter().find(|b| b.name == body).unwrap();
        let own = format!("{feature}:");
        view.shape
            .faces
            .iter()
            .map(ToString::to_string)
            .filter(|face| face.starts_with(&own))
            .collect()
    };

    // The full cone on XY: its base and its side, no top.
    let (point, def) = cone("Point");
    assert!(matches!(def.plane, Some(mitcad_model::GeomRef::Origin(_))));
    assert_eq!(values(&def), (Some(5.0), Some(0.0), Some(10.0)));
    assert_eq!(
        faces("Point", point),
        [format!("{point}:bottom"), format!("{point}:side0")]
    );

    // The frustum on YZ by the parameter r, against the X axis.
    let (frustum, def) = cone("Frustum");
    assert!(matches!(def.plane, Some(mitcad_model::GeomRef::Origin(_))));
    assert_eq!(values(&def), (Some(8.0), Some(4.0), Some(-12.0)));
    let radius = p.get(def.radius).unwrap();
    assert_eq!(radius.expression(), "r");
    assert_eq!(
        faces("Frustum", frustum),
        [
            format!("{frustum}:bottom"),
            format!("{frustum}:top"),
            format!("{frustum}:side0")
        ]
    );

    // The countersink cuts the block: no body of its own.
    let (_, def) = cone("Countersink");
    assert_eq!(def.operation, mitcad_model::features::Operation::Cut);
    assert_eq!(values(&def), (Some(4.0), Some(1.0), Some(3.0)));
    assert_eq!(doc.bodies().len(), 3);
}

/// A conic comes in as MitCad's conic with its ends, shoulder and Rho
/// (mitcad#2236), and its profile with the line extrudes.
#[test]
fn a_conic_comes_in_with_its_rho() {
    let (doc, report) = import("conic.solidcraft.json", &SolidcraftOptions::default());
    assert_eq!(outcome(&report, "Sketch1"), Outcome::Parametric);
    assert_eq!(outcome(&report, "Extrude1"), Outcome::Parametric);
    let s1 = report
        .sketches
        .iter()
        .find(|s| s.name == "Sketch1")
        .unwrap();
    assert!(s1.dropped.is_empty(), "{:?}", s1.dropped);
    let sketch = doc.features().find(|f| f.name == "Sketch1").unwrap();
    let FeatureDef::Sketch(def) = &sketch.def else {
        panic!("Sketch1 is not a sketch")
    };
    let at = |id| match def.entity(id).map(|e| &e.kind) {
        Some(mitcad_model::sketch::EntityKind::Point { at }) => *at,
        other => panic!("{id:?} is {other:?}"),
    };
    let conic = def
        .entities
        .iter()
        .find_map(|e| match &e.kind {
            mitcad_model::sketch::EntityKind::Conic {
                start,
                end,
                apex,
                rho,
            } => Some((*start, *end, *apex, *rho)),
            _ => None,
        })
        .expect("a conic");
    let (start, end, apex, rho) = conic;
    assert!((rho - 0.7).abs() < 1e-12, "{rho}");
    assert_eq!(at(start), [0.0, 0.0]);
    assert_eq!(at(end), [20.0, 0.0]);
    assert_eq!(at(apex), [10.0, 10.0]);
    assert_eq!(doc.bodies().len(), 1);
}

/// Equation curves keep their formulas as the sketch's equation curves
/// (mitcad#2237): explicit without `x`, parametric with it, closed on a
/// periodic spline, their points fixed and placed by the formulas; one
/// whose variable is a length keeps them too, its variable a length
/// (mitcad#2264).
#[test]
fn equation_curves_keep_their_formulas() {
    use mitcad_model::sketch::EntityKind;
    use mitcad_model::sketch::equation::{EquationMode, VariableUnit};
    let (doc, report) = import(
        "equation-curves.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    let sketch = doc.features().find(|f| f.name == "Curves").unwrap();
    let FeatureDef::Sketch(def) = &sketch.def else {
        panic!("Curves is not a sketch: {:?}", sketch.def)
    };
    assert_eq!(def.equations.len(), 3, "{:?}", def.equations);
    let (parabola, circle, lengthwise) = (&def.equations[0], &def.equations[1], &def.equations[2]);
    // The import writes expressions in its own spacing (`x^2 / a`).
    let bare = |text: &str| text.split_whitespace().collect::<String>();
    assert_eq!(parabola.mode, EquationMode::Explicit);
    assert_eq!(
        (
            bare(&parabola.y),
            bare(&parabola.start),
            bare(&parabola.end)
        ),
        ("x^2/a".to_owned(), "-10".to_owned(), "10".to_owned())
    );
    assert_eq!(circle.mode, EquationMode::Parametric);
    assert_eq!(
        (bare(&circle.x), bare(&circle.y), circle.tolerance),
        ("30+rr*cos(t)".to_owned(), "rr*sin(t)".to_owned(), 0.02)
    );
    match &def.entity(circle.curve).unwrap().kind {
        EntityKind::FittedSpline { points, closed, .. } => {
            assert!(*closed);
            assert_eq!(points.len(), 4);
            for p in points {
                assert!(def.entity(*p).unwrap().fixed);
            }
        }
        other => panic!("not a fit point spline: {other:?}"),
    }
    assert_eq!(parabola.variable_unit, VariableUnit::Plain);
    assert_eq!(circle.variable_unit, VariableUnit::Plain);
    // The curve whose variable is a length keeps the file's formulas, its
    // variable a length.
    assert_eq!(lengthwise.mode, EquationMode::Parametric);
    assert_eq!(lengthwise.variable_unit, VariableUnit::Length);
    assert_eq!(
        (
            bare(&lengthwise.x),
            bare(&lengthwise.y),
            bare(&lengthwise.start),
            bare(&lengthwise.end),
            lengthwise.tolerance
        ),
        (
            "t".to_owned(),
            "20mm+t/5".to_owned(),
            "0mm".to_owned(),
            "10mm".to_owned(),
            0.01
        )
    );
    let curves = report.sketches.iter().find(|s| s.name == "Curves").unwrap();
    assert!(
        !curves.dropped.iter().any(|d| d.contains("equation curve")),
        "{:?}",
        curves.dropped
    );
    assert!(
        !curves.dropped.iter().any(|d| d.contains("periodic")),
        "{:?}",
        curves.dropped
    );
    // The sketch solves with the circle where its formulas put it.
    let output = doc.sketch_output(sketch.uid).expect("the sketch evaluates");
    let solved = &output.solved;
    let (points, _) = match &def.entity(circle.curve).unwrap().kind {
        EntityKind::FittedSpline { points, closed, .. } => (points.clone(), *closed),
        _ => unreachable!(),
    };
    for p in points {
        let at = solved.points[&p];
        assert!(((at[0] - 30.0).hypot(at[1]) - 10.0).abs() < 1e-9, "{at:?}");
    }
    // The length curve's points where the file's spline has them (within
    // its tolerance), on its formulas, fixed: x = t, y = 20 mm + t / 5.
    let points = match &def.entity(lengthwise.curve).unwrap().kind {
        EntityKind::FittedSpline { points, closed, .. } => {
            assert!(!*closed);
            points.clone()
        }
        other => panic!("not a fit point spline: {other:?}"),
    };
    let file = [[0.0, 20.0], [5.0, 21.0], [10.0, 22.0]];
    assert_eq!(points.len(), file.len());
    for (p, want) in points.iter().zip(file) {
        assert!(def.entity(*p).unwrap().fixed);
        let at = solved.points[p];
        assert!(
            (at[0] - want[0]).hypot(at[1] - want[1]) <= lengthwise.tolerance,
            "{at:?} against {want:?}"
        );
        assert!((at[1] - (20.0 + at[0] / 5.0)).abs() < 1e-9, "{at:?}");
    }
    assert!(def.entity(lengthwise.curve).unwrap().construction);
}

/// Box and cylinder cuts and joins change only the bodies the file names
/// (mitcad#2875): a format-74 design's explicit participants come in as
/// the primitives' participants, and "all profiles" of a sketch whose
/// curves are a text's outlines takes the letter with its counter as a
/// hole, not the counter too. The volumes are checked with OCCT by
/// `tools/cli/solidcraft-test.cmake`.
#[test]
fn primitives_change_only_the_bodies_they_name() {
    let (doc, report) = import(
        "format-74-primitive-participants.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert!(report.newer.is_some());
    let body = |name: &str| {
        doc.bodies()
            .iter()
            .find(|b| b.name == name)
            .unwrap_or_else(|| panic!("no body {name}"))
            .uid
    };
    let (base, lid) = (body("Base"), body("Lid"));
    let def = |name: &str| {
        doc.features()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .def
            .clone()
    };
    match def("Slot") {
        FeatureDef::Box(b) => assert_eq!(b.participants, [base]),
        other => panic!("Slot is no box: {other:?}"),
    }
    match def("Post") {
        FeatureDef::Box(b) => assert_eq!(b.participants, [lid]),
        other => panic!("Post is no box: {other:?}"),
    }
    match def("Pin") {
        FeatureDef::Cylinder(c) => assert_eq!(c.participants, [lid]),
        other => panic!("Pin is no cylinder: {other:?}"),
    }
    match def("LetterCut") {
        FeatureDef::Extrude(e) => assert_eq!(e.profiles.len(), 1, "{:?}", e.profiles),
        other => panic!("LetterCut is no extrude: {other:?}"),
    }
    for name in ["Slot", "Post", "Pin", "LetterCut"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    let sketch = report
        .sketches
        .iter()
        .find(|s| s.name == "LetterSketch")
        .expect("the sketch's record");
    assert!(
        sketch.dropped.iter().any(|d| d.starts_with("a text")),
        "{:?}",
        sketch.dropped
    );
}

/// A primitive's cut or join that names no participants, or every body
/// (`*`), reaches every body as before (mitcad#2875).
#[test]
fn primitives_without_participants_reach_every_body() {
    for participants in [None, Some(json!(["*"]))] {
        let mut cut = json!({"id": 3, "name": "Slot", "type": "box", "corner": [2, 2, 8],
            "length": "4", "width": "16", "height": "8", "operation": "cut"});
        let mut pin = json!({"id": 4, "name": "Pin", "type": "cylinder", "base": [10, 10, -1],
            "radius": "1", "height": "20", "operation": "cut"});
        if let Some(p) = &participants {
            cut["participants"] = p.clone();
            pin["participants"] = p.clone();
        }
        let v = json!({"format": "solidcraft/39", "name": "P", "params": [], "features": [
            {"id": 1, "name": "BaseBlock", "type": "box", "corner": [0, 0, 0], "length": "20",
             "width": "20", "height": "10", "body_names": ["Base"]},
            {"id": 2, "name": "LidPlate", "type": "box", "corner": [0, 0, 12], "length": "20",
             "width": "20", "height": "2", "body_names": ["Lid"]},
            cut, pin]});
        let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import_solidcraft_file(
            &mut doc,
            file,
            "p.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        for name in ["Slot", "Pin"] {
            assert_eq!(
                outcome(&report, name),
                Outcome::Parametric,
                "{participants:?}"
            );
            let entry = doc.features().find(|f| f.name == name).unwrap();
            let none = match &entry.def {
                FeatureDef::Box(b) => b.participants.is_empty(),
                FeatureDef::Cylinder(c) => c.participants.is_empty(),
                other => panic!("{name} is no primitive: {other:?}"),
            };
            assert!(none, "{name}, {participants:?}");
        }
    }
}

/// A pattern of a box cut that stands on a hidden helper plane copies
/// the box, not the plane (mitcad#3220: a reported enclosure's vent
/// patterns failed as "a construction_plane has no tool body"). The
/// volumes, and the root fillet whose edge a flush post's side names, are
/// checked with OCCT by `tools/cli/solidcraft-test.cmake`.
#[test]
fn a_pattern_of_a_primitive_copies_it_without_its_plane() {
    let (doc, report) = import(
        "format-74-pattern-flush-root.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_eq!(outcome(&report, "Vents"), Outcome::Parametric);
    let vent = doc
        .features()
        .find(|f| f.name == "Vent")
        .expect("the vent")
        .uid;
    let vents = doc
        .features()
        .find(|f| f.name == "Vents")
        .expect("the pattern");
    match &vents.def {
        FeatureDef::RectangularPattern(p) => match &p.objects {
            mitcad_model::features::PatternObjects::Features { features } => {
                assert_eq!(features, &[vent]);
            }
            other => panic!("the pattern copies {other:?}"),
        },
        other => panic!("Vents is no rectangular pattern: {other:?}"),
    }
    // The vent's plane is there, hidden, before the vent.
    let entry = report
        .features
        .iter()
        .find(|f| f.name == "Vent")
        .expect("the vent's record");
    assert_eq!(entry.features.len(), 2, "{:?}", entry.features);
    let plane: FeatureUid = entry.features[0].parse().expect("a feature id");
    assert!(matches!(
        doc.feature(plane).map(|f| &f.def),
        Some(FeatureDef::ConstructionPlane(_))
    ));
}

/// A design of sketches with offsets on the mock kernel (mitcad#3980): the
/// sketches named and their points, curves, constraints and offsets.
fn import_offsets(
    params: serde_json::Value,
    sketches: &[(&str, serde_json::Value)],
) -> (Document<MockKernel>, SolidcraftReport) {
    let features: Vec<serde_json::Value> = sketches
        .iter()
        .enumerate()
        .map(|(i, (name, sketch))| {
            json!({"id": i + 1, "name": name, "type": "sketch",
                   "plane": {"type": "origin", "name": "XY"}, "sketch": sketch})
        })
        .collect();
    let v = json!({"format": "solidcraft/63", "name": "Offsets", "units": "mm",
                   "params": params, "features": features});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report =
        import_solidcraft_file(&mut doc, file, "offsets.sc", &SolidcraftOptions::default())
            .unwrap();
    (doc, report)
}

/// A circle of diameter `d1` (150 mm) about the origin and its offset
/// outward (85 mm), the offset's distance `offset` (`d2`); `driven` gives
/// the distance to other relations, and the offset circle a diameter of its
/// own (`d6`, 170 mm) that sets it, as a driven offset is.
fn circle_offset(driven: bool) -> serde_json::Value {
    let mut constraints = vec![
        json!({"id": "k4", "type": "coincident", "p": 0, "q": 1}),
        json!({"id": "k5", "type": "diameter", "c": 0, "value": 150.0, "param": "d1"}),
        json!({"id": "k6", "type": "offset_distance", "output": "c3", "value": 10.0,
               "param": "d2", "driven": driven}),
    ];
    if driven {
        constraints
            .push(json!({"id": "k7", "type": "diameter", "c": 1, "value": 170.0, "param": "d6"}));
    }
    json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [0.0, 0.0]}
        ],
        "curves": [
            {"id": "c2", "type": "circle", "c": 1, "r": 75.0},
            {"id": "c3", "type": "circle", "c": 1, "r": 85.0}
        ],
        "constraints": constraints,
        // Outward: to the right of the circle, which runs counter-clockwise.
        "offsets": [{"sources": [["c2", true]], "outputs": ["c3"], "distance": -10.0, "closed": true}]
    })
}

/// Two lines, (0, 0) to (40, 0) (`d3`) and on to (40, 30) (`d4`), and
/// their offset 5 mm to the left of the way they run (`d5`), inside the
/// corner: (0, 5) to (35, 5) to (35, 30). A driving offset pins the ends
/// of its curves (`fixed`), as the file stores them.
fn chain_offset(driven: bool) -> serde_json::Value {
    let pinned = !driven;
    json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [0.0, 0.0]},
            {"id": "p2", "pos": [40.0, 0.0]},
            {"id": "p3", "pos": [40.0, 30.0]},
            {"id": "q1", "pos": [0.0, 5.0], "fixed": pinned},
            {"id": "q2", "pos": [35.0, 5.0], "fixed": pinned},
            {"id": "q3", "pos": [35.0, 30.0], "fixed": pinned}
        ],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2},
            {"id": "l2", "type": "line", "a": 2, "b": 3},
            {"id": "l3", "type": "line", "a": 4, "b": 5},
            {"id": "l4", "type": "line", "a": 5, "b": 6}
        ],
        "constraints": [
            {"id": "k1", "type": "coincident", "p": 0, "q": 1},
            {"id": "k2", "type": "horizontal", "l": 0},
            {"id": "k3", "type": "vertical", "l": 1},
            {"id": "k4", "type": "length", "l": 0, "value": 40.0, "param": "d3"},
            {"id": "k5", "type": "length", "l": 1, "value": 30.0, "param": "d4"},
            {"id": "k6", "type": "offset_distance", "output": "l3", "value": 5.0,
             "param": "d5", "driven": driven}
        ],
        "offsets": [{"sources": [["l1", true], ["l2", true]], "outputs": ["l3", "l4"],
                     "distance": 5.0, "closed": false}]
    })
}

fn offset_params() -> serde_json::Value {
    json!([
        {"name": "d1", "expr": "150 mm", "unit": "mm", "model": true},
        {"name": "d2", "expr": "10 mm", "unit": "mm", "model": true},
        {"name": "d3", "expr": "40 mm", "unit": "mm", "model": true},
        {"name": "d4", "expr": "30 mm", "unit": "mm", "model": true},
        {"name": "d5", "expr": "5 mm", "unit": "mm", "model": true},
        {"name": "d6", "expr": "170 mm", "unit": "mm", "model": true}
    ])
}

fn sketch_def<'d>(
    doc: &'d Document<MockKernel>,
    name: &str,
) -> (FeatureUid, &'d mitcad_model::features::SketchDef) {
    let f = doc
        .features()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"));
    match &f.def {
        FeatureDef::Sketch(def) => (f.uid, def),
        other => panic!("{name} is not a sketch: {other:?}"),
    }
}

fn solved_radius(
    doc: &Document<MockKernel>,
    sketch: FeatureUid,
    curve: mitcad_model::EntityUid,
) -> f64 {
    let output = doc.sketch_output(sketch).expect("the sketch evaluates");
    match output.solved.curves.get(&curve) {
        Some(mitcad_model::sketch::geometry::Curve2::Circle { radius, .. }) => *radius,
        other => panic!("{curve:?} is not a circle: {other:?}"),
    }
}

fn solved_point(
    doc: &Document<MockKernel>,
    sketch: FeatureUid,
    point: mitcad_model::EntityUid,
) -> [f64; 2] {
    let output = doc.sketch_output(sketch).expect("the sketch evaluates");
    *output
        .solved
        .points
        .get(&point)
        .unwrap_or_else(|| panic!("no {point:?}"))
}

/// A sketch's driving offsets come in as MitCad offset records
/// (mitcad#3980; cloud report #1428's sketch has a circle's): their
/// distance the file's parameter, their side the file's, their curves'
/// ends no longer pinned; an edit of a source's parameter moves the
/// offset's curves with it, and an edit of the distance too.
#[test]
fn a_driving_sketch_offset_comes_in_as_an_offset_record() {
    use mitcad_model::sketch::EntityKind;
    let (mut doc, report) = import_offsets(
        offset_params(),
        &[
            ("Ring", circle_offset(false)),
            ("Corner", chain_offset(false)),
        ],
    );
    for name in ["Ring", "Corner"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
        let s = report.sketches.iter().find(|s| s.name == name).unwrap();
        assert!(s.dropped.is_empty(), "{name}: {:?}", s.dropped);
        assert_eq!(s.dimensions_mapped, s.dimensions, "{name}");
        assert_eq!(s.constraints_mapped, s.constraints, "{name}");
    }
    // The circle: outward (to the right), the distance `d2`, one helper
    // across the gap.
    let (ring, def) = sketch_def(&doc, "Ring");
    assert_eq!(def.offsets.len(), 1, "{:?}", def.offsets);
    let offset = &def.offsets[0];
    assert!(!offset.left && !offset.derived);
    assert_eq!(doc.parameters().name(offset.distance), "d2");
    assert_eq!(
        (
            offset.curves.len(),
            offset.results.len(),
            offset.helpers.len()
        ),
        (1, 1, 1)
    );
    let made = offset.results[0];
    assert!((solved_radius(&doc, ring, made) - 85.0).abs() < 1e-6);
    // The chain: to the left, the distance `d5`, the curves' ends free of
    // the file's pins.
    let (corner_sketch, def) = sketch_def(&doc, "Corner");
    assert_eq!(def.offsets.len(), 1, "{:?}", def.offsets);
    let offset = &def.offsets[0];
    assert!(offset.left);
    assert_eq!(doc.parameters().name(offset.distance), "d5");
    assert_eq!((offset.curves.len(), offset.results.len()), (2, 2));
    let ends = |id| match def.entity(id).map(|e| &e.kind) {
        Some(EntityKind::Line { start, end, .. }) => (*start, *end),
        other => panic!("{id:?} is not a line: {other:?}"),
    };
    let ((start, corner), (corner2, free)) = (ends(offset.results[0]), ends(offset.results[1]));
    assert_eq!(corner, corner2);
    for p in [start, corner, free] {
        assert!(!def.entity(p).unwrap().fixed, "{p:?} is still fixed");
    }
    // The sources' parameters move the offsets' curves.
    doc.set_parameter_expression("d1", "170 mm", None).unwrap();
    doc.set_parameter_expression("d3", "60 mm", None).unwrap();
    assert!((solved_radius(&doc, ring, made) - 95.0).abs() < 1e-6);
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6;
    for (p, want) in [
        (start, [0.0, 5.0]),
        (corner, [55.0, 5.0]),
        (free, [55.0, 30.0]),
    ] {
        let at = solved_point(&doc, corner_sketch, p);
        assert!(near(at, want), "{p:?} at {at:?}, not {want:?}");
    }
    // And the distance its curves.
    doc.set_parameter_expression("d2", "20 mm", None).unwrap();
    doc.set_parameter_expression("d5", "8 mm", None).unwrap();
    assert!((solved_radius(&doc, ring, made) - 105.0).abs() < 1e-6);
    let at = solved_point(&doc, corner_sketch, corner);
    assert!(near(at, [52.0, 8.0]), "the corner at {at:?}");
}

/// A driven offset distance (format 80, mitcad#3980): MitCad's offset
/// record has no distance that other relations set, so a driven offset is
/// no record. Of one curve (a circle) the sketch's relations hold it as
/// exactly: round its source's centre, the distance a driven dimension
/// whose reference is the file's parameter, which reads what the offset
/// curve's own diameter makes it. Of several curves each follows its
/// source (parallel), and the one distance they share is named as left out.
#[test]
fn a_driven_sketch_offset_distance_is_read_by_a_driven_dimension() {
    use mitcad_model::sketch::{ConstraintKind, DimensionKind};
    let (mut doc, report) = import_offsets(
        offset_params(),
        &[
            ("Ring", circle_offset(true)),
            ("Corner", chain_offset(true)),
        ],
    );
    let entry = report.features.iter().find(|f| f.name == "Ring").unwrap();
    assert_eq!(entry.outcome, Outcome::Parametric, "{:?}", entry.notes);
    let s = report.sketches.iter().find(|s| s.name == "Ring").unwrap();
    assert!(s.dropped.is_empty(), "{:?}", s.dropped);
    let (ring, def) = sketch_def(&doc, "Ring");
    assert!(def.offsets.is_empty(), "{:?}", def.offsets);
    let reading = def
        .dimensions
        .iter()
        .find(|d| d.is_driven() && matches!(d.kind, DimensionKind::Length { .. }))
        .expect("a driven distance across the gap");
    let reference = reading.reference.expect("the file's parameter");
    assert_eq!(doc.parameters().name(reference), "d2");
    let made = def
        .entities
        .iter()
        .find(|e| matches!(e.kind, mitcad_model::sketch::EntityKind::Circle { radius, .. } if (radius - 85.0).abs() < 1e-9))
        .expect("the offset circle")
        .id;
    // The offset circle's own diameter sets the distance, which the driven
    // dimension reads.
    doc.set_parameter_expression("d6", "190 mm", None).unwrap();
    assert!((solved_radius(&doc, ring, made) - 95.0).abs() < 1e-6);
    let p = doc.parameters();
    assert!((p.value(p.find("d2").unwrap()).unwrap() - 20.0).abs() < 1e-6);
    // Several curves: each parallel to its source, the shared distance
    // named as left out.
    let s = report.sketches.iter().find(|s| s.name == "Corner").unwrap();
    assert!(
        s.dropped.iter().any(|d| d.contains("the one distance")),
        "{:?}",
        s.dropped
    );
    let (_, def) = sketch_def(&doc, "Corner");
    assert!(def.offsets.is_empty());
    let parallels = def
        .constraints
        .iter()
        .filter(|c| matches!(c.kind, ConstraintKind::Parallel { .. }))
        .count();
    assert_eq!(parallels, 2);
}

/// A plane through three snap points (format 55, mitcad#3967; a reported
/// design's planes failed as "a reference to the center … (a snap
/// point)"): the middle of a block's straight edge is that edge, the
/// centre of a cylinder's end face is the face's circular edge there, and
/// the centre of a sketch circle is the sketch's centre point, so the
/// plane follows an edit of the block and of the sketch. A snap MitCad has
/// no reference for (the middle of a sketch circle) is the snapped point,
/// fixed with a note; a turn's pivot on a snap is where the file snapped
/// it. The hole edge on a planar face is checked with OCCT by
/// `tools/cli/solidcraft-test.cmake` (`format-63-snap-points`).
#[test]
fn snap_points_are_the_edges_and_sketch_points_they_snap_to() {
    use mitcad_model::datum::CurveGeometry;
    use mitcad_model::{Datum, EdgeName, FaceName};

    let design = json!({"format": "solidcraft/63", "name": "Snaps", "units": "mm",
        "params": [{"name": "len", "expr": "20 mm", "unit": "mm"},
                   {"name": "cx", "expr": "10 mm", "unit": "mm"},
                   {"name": "cy", "expr": "20 mm", "unit": "mm"}],
        "features": [
        {"id": 1, "name": "Block", "type": "box", "body_names": ["Block"],
         "param_names": ["d1", "d2", "d3"], "corner": [0, 0, 0], "length": "len",
         "width": "10", "height": "5", "operation": "new_body"},
        {"id": 2, "name": "Post", "type": "cylinder", "body_names": ["Post"],
         "param_names": ["d4", "d5"], "base": [30, 0, 0], "radius": "5", "height": "10",
         "operation": "new_body"},
        {"id": 3, "name": "Sketch1", "type": "sketch", "plane": {"type": "origin", "name": "XY"},
         "sketch": {"points": [{"id": "origin", "pos": [0, 0], "fixed": true},
                               {"id": "c1.center", "pos": [10, 20], "exprs": {"x": "cx", "y": "cy"}}],
                    "curves": [{"id": "c1", "type": "circle", "c": 1, "r": 2.0}]}},
        {"id": 4, "name": "Plane1", "type": "construction_plane", "plane": {"type": "three_points",
         "a": {"type": "snap", "kind": "middle", "of": {"type": "edge", "at": [3, 0, 0]}, "at": [10, 0, 0]},
         "b": {"type": "snap", "kind": "centre", "of": {"type": "face", "at": [32, 2, 10]}, "at": [30, 0, 10]},
         "c": {"type": "snap", "kind": "centre", "of": {"type": "sketch_curve", "sketch": 3, "curve": "c1"},
               "at": [10, 20, 0]}}},
        {"id": 5, "name": "Plane2", "type": "construction_plane", "plane": {"type": "three_points",
         "a": {"type": "snap", "kind": "middle", "of": {"type": "sketch_curve", "sketch": 3, "curve": "c1"},
               "at": [12, 20, 0]},
         "b": {"type": "point", "p": [0, 0, 0]},
         "c": {"type": "point", "p": [0, 0, 10]}}},
        {"id": 6, "name": "Plane3", "type": "construction_plane", "plane": {"type": "at_angle",
         "base": {"type": "origin", "name": "XY"}, "axis_origin": [0, 0, 0], "axis_dir": [1, 0, 0],
         "angle": "30 deg", "direction_only": true,
         "pivot": {"type": "snap", "kind": "centre", "of": {"type": "edge", "at": [35, 0, 0]},
                   "at": [30, 0, 0]}}}
    ]});
    // The mock's box and cylinder faces lie on their bounds, a box's edges
    // where its sides meet; the cylinder's round edges are circles once
    // its feature is known (the first import names it).
    let run = |post: Option<FeatureUid>| {
        let file = mitcad_solidcraft::SolidcraftFile::from_value(design.clone()).unwrap();
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().box_faces.set(true);
        doc.kernel().box_edges.set(true);
        if let Some(post) = post {
            let face = |role: &str| FaceName::new(post, role, None);
            let circle = |z: f64| CurveGeometry::Circle {
                center: [30.0, 0.0, z],
                normal: [0.0, 0.0, 1.0],
                radius: 5.0,
                start: [35.0, 0.0, z],
                end: [35.0, 0.0, z],
            };
            let mut curves = doc.kernel().edge_curves.borrow_mut();
            curves.insert(
                EdgeName::new(face("bottom"), face("side0")).to_string(),
                circle(0.0),
            );
            curves.insert(
                EdgeName::new(face("side0"), face("top")).to_string(),
                circle(10.0),
            );
        }
        let report = import_solidcraft_file(
            &mut doc,
            file,
            "s.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        (doc, report)
    };
    let uid_of = |doc: &Document<MockKernel>, name: &str| {
        doc.features()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .uid
    };
    let (first, _) = run(None);
    let post = uid_of(&first, "Post");
    let (mut doc, report) = run(Some(post));
    assert_eq!(uid_of(&doc, "Post"), post);

    // Two edges (the block's, the cylinder top's circle) and the sketch's
    // centre point; no fixed point.
    let plane1 = report
        .features
        .iter()
        .find(|f| f.name == "Plane1")
        .expect("Plane1's record");
    assert_eq!(plane1.outcome, Outcome::Parametric, "{:?}", plane1.notes);
    let def = {
        let entry = doc.features().find(|f| f.name == "Plane1").unwrap();
        let named: FeatureDef<String> = entry
            .def
            .map_params(&mut |_, id: &mitcad_model::ParamId| {
                Ok::<_, ()>(doc.parameters().name(*id))
            })
            .unwrap();
        serde_json::to_value(&named).unwrap()
    };
    let points = &def["definition"];
    assert_eq!(points["type"], "three_points", "{def}");
    let block = uid_of(&doc, "Block");
    let block_edge = EdgeName::new(
        FaceName::new(block, "bottom", None),
        FaceName::new(block, "side0", None),
    )
    .to_string();
    let top = EdgeName::new(
        FaceName::new(post, "side0", None),
        FaceName::new(post, "top", None),
    )
    .to_string();
    assert_eq!(points["point1"]["edge"], json!(block_edge), "{def}");
    assert_eq!(points["point2"]["edge"], json!(top), "{def}");
    assert_eq!(
        points["point3"]["sketch"],
        json!(uid_of(&doc, "Sketch1").to_string()),
        "{def}"
    );
    assert!(points["point3"]["point"].is_string(), "{def}");

    // The plane through the points as they are now.
    let through = |doc: &Document<MockKernel>, points: &[[f64; 3]]| {
        let uid = uid_of(doc, "Plane1");
        let Some(Datum::Plane(p)) = doc.datum(uid) else {
            panic!("Plane1 has no plane: {:?}", doc.status(uid));
        };
        let x = p.x_axis;
        let y = p.y_axis;
        let n = [
            x[1] * y[2] - x[2] * y[1],
            x[2] * y[0] - x[0] * y[2],
            x[0] * y[1] - x[1] * y[0],
        ];
        points.iter().all(|q| {
            let d = [q[0] - p.origin[0], q[1] - p.origin[1], q[2] - p.origin[2]];
            (d[0] * n[0] + d[1] * n[1] + d[2] * n[2]).abs() < 1e-6
        })
    };
    assert!(through(
        &doc,
        &[[10.0, 0.0, 0.0], [30.0, 0.0, 10.0], [10.0, 20.0, 0.0]]
    ));
    // A longer block moves its edge's middle, and the plane with it.
    doc.set_parameter_expression("len", "30 mm", None).unwrap();
    assert!(through(
        &doc,
        &[[15.0, 0.0, 0.0], [30.0, 0.0, 10.0], [10.0, 20.0, 0.0]]
    ));
    assert!(!through(&doc, &[[10.0, 0.0, 0.0]]));
    // So does the sketch's circle.
    doc.set_parameter_expression("cy", "25 mm", None).unwrap();
    assert!(through(
        &doc,
        &[[15.0, 0.0, 0.0], [30.0, 0.0, 10.0], [10.0, 25.0, 0.0]]
    ));

    // The middle of a sketch circle: the snapped point, fixed, with a note.
    let plane2 = report
        .features
        .iter()
        .find(|f| f.name == "Plane2")
        .expect("Plane2's record");
    assert_eq!(plane2.outcome, Outcome::Partial);
    assert!(
        plane2
            .notes
            .iter()
            .any(|n| n.starts_with("the middle of an edge, face or curve it snaps to is fixed")),
        "{:?}",
        plane2.notes
    );
    assert!(def_of(&doc, "Plane2").contains("FixedPoint"));
    let plane2_uid = uid_of(&doc, "Plane2");
    assert!(doc.status(plane2_uid).is_some_and(|s| s.is_ok()));

    // A turn about a direction through a snapped pivot: the pivot fixed
    // where the file snapped it.
    let plane3 = report
        .features
        .iter()
        .find(|f| f.name == "Plane3")
        .expect("Plane3's record");
    assert_ne!(plane3.outcome, Outcome::Failed, "{:?}", plane3.notes);
    assert!(
        plane3.notes.iter().any(|n| n.contains("turns about")),
        "{:?}",
        plane3.notes
    );
    let plane3_uid = uid_of(&doc, "Plane3");
    assert!(doc.status(plane3_uid).is_some_and(|s| s.is_ok()));
}

/// The datum of the MitCad feature a file's feature became.
fn datum_of(doc: &Document<MockKernel>, name: &str) -> mitcad_model::Datum {
    let uid = doc
        .features()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .uid;
    doc.datum(uid)
        .unwrap_or_else(|| panic!("{name} has no datum"))
}

fn plane_of(doc: &Document<MockKernel>, name: &str) -> mitcad_model::datum::DatumPlane {
    match datum_of(doc, name) {
        mitcad_model::Datum::Plane(p) => p,
        other => panic!("{name} is no plane: {other:?}"),
    }
}

#[track_caller]
fn assert_close(actual: [f64; 3], expected: [f64; 3]) {
    let d = mitcad_import_base::geom::distance(actual, expected);
    assert!(d < 1e-6, "expected {expected:?}, got {actual:?}");
}

/// The reference forms of formats 64 to 80 (mitcad#3969) come in as MitCad
/// construction geometry of the same definitions, each with its own check:
/// a plane square to a sketch line or an origin axis through a point
/// (format 64), a point at the average of points (67), a plane at an angle
/// through the whole axis (74), a plane at an angle from one sketch line,
/// square to the line's sketch (`sketch_plane`, 78), a plane and a point
/// along a tangent chain of sketch curves and a plane lying along an arc
/// (80). A sketch's driven offset distance (80) is left out with the
/// offset, named in the sketch's record.
#[test]
fn format_80_reference_forms_come_in() {
    let (doc, report) = import(
        "format-80-reference-forms.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    assert_eq!(report.format, 80);
    let h = std::f64::consts::FRAC_1_SQRT_2;

    // Square to a line (64): normal along the line, through the point.
    assert_eq!(outcome(&report, "Across"), Outcome::Parametric);
    let across = plane_of(&doc, "Across");
    assert_close(across.normal(), [1.0, 0.0, 0.0]);
    assert!((across.origin[0] - 4.0).abs() < 1e-6, "{:?}", across.origin);
    let across_def = def_of(&doc, "Across");
    assert!(across_def.contains("OffsetThroughPoint"), "{across_def}");
    assert_eq!(outcome(&report, "SquareX"), Outcome::Parametric);
    let square_x = plane_of(&doc, "SquareX");
    assert_close(square_x.normal(), [1.0, 0.0, 0.0]);
    assert!(
        (square_x.origin[0] - 7.0).abs() < 1e-6,
        "{:?}",
        square_x.origin
    );

    // The average of three sketch points (67), MitCad's own definition.
    assert_eq!(outcome(&report, "Middle"), Outcome::Parametric);
    match datum_of(&doc, "Middle") {
        mitcad_model::Datum::Point(p) => assert_close(p.point, [4.0, 3.0, 0.0]),
        other => panic!("Middle is no point: {other:?}"),
    }
    assert!(def_of(&doc, "Middle").contains("Average"));

    // Through the whole axis (74): XY brought up onto the axis at z = 5,
    // then turned 30 degrees about it, as MitCad's Plane at Angle.
    assert_eq!(outcome(&report, "Through"), Outcome::Parametric);
    let through = plane_of(&doc, "Through");
    let s = 30f64.to_radians();
    assert_close(through.normal(), [0.0, -s.sin(), s.cos()]);
    assert!(
        mitcad_vec3::dot(
            mitcad_vec3::sub([0.0, 0.0, 5.0], through.origin),
            through.normal()
        )
        .abs()
            < 1e-6
    );
    assert!(def_of(&doc, "Through").contains("Angle"));

    // From one sketch line (78): square to the line's sketch through the
    // line, then 20 degrees about it; the square plane follows the sketch's
    // plane (a Plane at Angle, a quarter turn), not fixed.
    assert_eq!(outcome(&report, "FromLine"), Outcome::Parametric);
    let from_line = plane_of(&doc, "FromLine");
    let a = 20f64.to_radians();
    assert_close(from_line.normal(), [0.0, -a.cos(), -a.sin()]);

    // Along a tangent chain (80): the line, the arc and the line after
    // it; halfway along them is 45 degrees into the arc.
    assert_eq!(outcome(&report, "Chained"), Outcome::Parametric);
    let chained = plane_of(&doc, "Chained");
    let mid = [10.0 + 5.0 * h, 5.0 - 5.0 * h, 0.0];
    assert_close(chained.origin, mid);
    assert_close(chained.normal(), [h, h, 0.0]);
    let chained_def = def_of(&doc, "Chained");
    assert!(chained_def.contains("SketchCurves"), "{chained_def}");
    // A point along the same chain picked on its first line: a quarter of
    // its length.
    assert_eq!(outcome(&report, "ChainPoint"), Outcome::Parametric);
    let length = 20.0 + 2.5 * std::f64::consts::PI;
    match datum_of(&doc, "ChainPoint") {
        mitcad_model::Datum::Point(p) => assert_close(p.point, [0.25 * length, 0.0, 0.0]),
        other => panic!("ChainPoint is no point: {other:?}"),
    }

    // Lying along the arc (80): it holds the arc's tangent halfway along,
    // stands square to the sketch and faces out of the arc's turn, as
    // MitCad's Plane Lying Along Path, which works the side out from the
    // path on every recompute (mitcad#3981).
    let lying = report.features.iter().find(|f| f.name == "Lying").unwrap();
    assert_eq!(lying.outcome, Outcome::Parametric, "{:?}", lying.notes);
    let plane = plane_of(&doc, "Lying");
    assert_close(plane.origin, mid);
    assert_close(plane.x_axis, [h, h, 0.0]);
    assert_close(plane.normal(), [h, -h, 0.0]);
    assert!(def_of(&doc, "Lying").contains("LyingAlongPath"));

    // A driven offset distance (80) of one line, as the file stores it
    // (mitcad#3985: `[id, forward]` sources, the dimension naming the
    // output line): read by a driven distance between the lines, the line
    // held parallel to its source (mitcad#3980); no offset record.
    let offsets = report
        .sketches
        .iter()
        .find(|s| s.name == "Offsets")
        .expect("the sketch's record");
    assert!(offsets.dropped.is_empty(), "{:?}", offsets.dropped);
    let sketch = doc.features().find(|f| f.name == "Offsets").unwrap();
    let FeatureDef::Sketch(def) = &sketch.def else {
        panic!("Offsets is not a sketch")
    };
    assert!(def.offsets.is_empty(), "{:?}", def.offsets);
    assert!(
        def.dimensions.iter().any(|d| d.is_driven()
            && matches!(
                d.kind,
                mitcad_model::sketch::DimensionKind::LineDistance { .. }
            )),
        "{:?}",
        def.dimensions
    );
    assert!(
        def.constraints.iter().any(|c| matches!(
            c.kind,
            mitcad_model::sketch::ConstraintKind::Parallel { .. }
        )),
        "{:?}",
        def.constraints
    );
}

/// A form that cannot be resolved stays a placeholder whose note names it
/// (mitcad#3969, mitcad#3981): a plane lying along a straight line, which
/// turns in no plane (SolidCraft refuses it too), and a plane along a
/// tangent chain that branches, which has no one way round.
#[test]
fn unresolved_reference_forms_are_placeholders_with_their_reasons() {
    let (doc, _report) = import(
        "format-80-unresolved-forms.solidcraft.json",
        &SolidcraftOptions::default(),
    );
    for (name, why) in [("Flat", "straight path"), ("Branch", "branches")] {
        let f = doc.features().find(|f| f.name == name).unwrap();
        assert!(f.suppressed, "{name}");
        let note = doc.import_note(f.uid).unwrap_or_default();
        assert!(note.contains(why), "{name}: {note}");
    }
}

/// The forms mitcad#3969 left as placeholders come in (mitcad#3981): a
/// plane lying along a control spline and along an ellipse (MitCad's
/// Plane Lying Along Path on the sketch's curve), a plane along a tangent
/// chain through a fit spline (its directions read from the MitCad
/// sketch's spline), a plane along a tangent chain of 3D curves (the 3D
/// sketch's path) and a plane square to a construction axis through a
/// point (MitCad's Plane Normal to Line).
#[test]
fn format_80_forms_on_splines_chains_and_axes_come_in() {
    let (doc, report) = import(
        "format-80-more-forms.solidcraft.json",
        &SolidcraftOptions::default(),
    );

    // An arch (a clamped cubic up, across and down): halfway along it runs
    // along +x at its top and turns clockwise, so the plane faces up out
    // of the arch.
    assert_eq!(outcome(&report, "LyingSpline"), Outcome::Parametric);
    let arch = plane_of(&doc, "LyingSpline");
    assert_close(arch.origin, [10.0, 7.5, 0.0]);
    assert_close(arch.x_axis, [1.0, 0.0, 0.0]);
    assert_close(arch.normal(), [0.0, 1.0, 0.0]);
    assert!(def_of(&doc, "LyingSpline").contains("LyingAlongPath"));

    // Along the ellipse (centre (40, 0), radii 10 and 5): on it, along its
    // tangent, square to the sketch and facing out of the loop.
    assert_eq!(outcome(&report, "LyingEllipse"), Outcome::Parametric);
    let oval = plane_of(&doc, "LyingEllipse");
    let (dx, dy) = (oval.origin[0] - 40.0, oval.origin[1]);
    assert!(
        ((dx / 10.0).powi(2) + (dy / 5.0).powi(2) - 1.0).abs() < 1e-6,
        "{:?}",
        oval.origin
    );
    let n = oval.normal();
    assert!(n[2].abs() < 1e-9 && oval.x_axis[2].abs() < 1e-9, "{oval:?}");
    assert!(
        (oval.x_axis[0] * dx / 100.0 + oval.x_axis[1] * dy / 25.0).abs() < 1e-6,
        "{oval:?}"
    );
    assert!(n[0] * dx + n[1] * dy > 0.0, "{oval:?}");

    // A line, a fit spline going straight on from it and a line after it,
    // a line at a corner left out: halfway along the 40 mm is (20, -20).
    assert_eq!(outcome(&report, "ChainFit"), Outcome::Parametric);
    let fit = plane_of(&doc, "ChainFit");
    assert_close(fit.origin, [20.0, -20.0, 0.0]);
    assert_close(fit.normal(), [1.0, 0.0, 0.0]);
    assert!(def_of(&doc, "ChainFit").contains("SketchCurves"));

    // Square to the construction axis along Z, through the point.
    assert_eq!(outcome(&report, "SquareToAxis"), Outcome::Parametric);
    let square = plane_of(&doc, "SquareToAxis");
    assert_close(square.normal(), [0.0, 0.0, 1.0]);
    assert_close(square.origin, [3.0, 4.0, 6.0]);
    assert!(def_of(&doc, "SquareToAxis").contains("NormalToLine"));

    // Two 3D lines one after the other, a third at a corner left out:
    // halfway along the 200 mm.
    assert_eq!(outcome(&report, "Chain3D"), Outcome::Parametric);
    let route = plane_of(&doc, "Chain3D");
    assert_close(route.origin, [100.0, 0.0, 30.0]);
    assert_close(route.normal(), [1.0, 0.0, 0.0]);
    assert!(def_of(&doc, "Chain3D").contains("Spatial"));
}

/// A plane lying along an edge of the model (mitcad#3981): the rim edge
/// between a block's top and its side at y = 0, a half circle in the top
/// bulging into the block (as a hole's rim does), turns so that the plane
/// would face +y, into the material; the side beside the edge faces -y,
/// within 60 degrees of that, so the plane faces -y, out of the material.
/// A plane square to the round edge through a point is square to its
/// axis. The mock kernel is given the rim's curve by the edge's name,
/// which a first import reads off the block's feature.
#[test]
fn a_plane_lying_along_an_edge_faces_out_of_the_material() {
    use mitcad_model::datum::CurveGeometry;
    use mitcad_model::{EdgeName, FaceName};
    let name = "format-80-lying-on-edge.solidcraft.json";
    let kernel = || {
        let k = MockKernel::default();
        k.box_faces.set(true);
        k.edge_paths.set(true);
        k
    };
    let mut first = Document::new(kernel());
    import_solidcraft(&mut first, &design(name), &SolidcraftOptions::default()).unwrap();
    let block = first
        .features()
        .find(|f| f.name == "Block")
        .expect("the block")
        .uid;
    let rim = EdgeName::new(
        FaceName::new(block, "side0", None),
        FaceName::new(block, "top", None),
    );
    let k = kernel();
    k.edge_curves.borrow_mut().insert(
        rim.to_string(),
        CurveGeometry::Circle {
            center: [10.0, -10.0, 10.0],
            normal: [0.0, 0.0, 1.0],
            radius: 10.0,
            start: [20.0, -10.0, 10.0],
            end: [0.0, -10.0, 10.0],
        },
    );
    let mut doc = Document::new(k);
    let report = import_solidcraft(&mut doc, &design(name), &SolidcraftOptions::default()).unwrap();

    let lying = report.features.iter().find(|f| f.name == "Rim").unwrap();
    assert_eq!(lying.outcome, Outcome::Parametric, "{:?}", lying.notes);
    let plane = plane_of(&doc, "Rim");
    assert_close(plane.origin, [10.0, 0.0, 10.0]);
    assert_close(plane.x_axis, [-1.0, 0.0, 0.0]);
    assert_close(plane.normal(), [0.0, -1.0, 0.0]);
    assert!(def_of(&doc, "Rim").contains("LyingAlongPath"));

    assert_eq!(outcome(&report, "SquareToRim"), Outcome::Parametric);
    let square = plane_of(&doc, "SquareToRim");
    assert!((square.normal()[2].abs() - 1.0).abs() < 1e-9, "{square:?}");
    assert_close(square.origin, [5.0, 5.0, 4.0]);
    assert!(def_of(&doc, "SquareToRim").contains("NormalToLine"));
}

/// Expressions written with SolidCraft's formula marker, one `=` at the
/// start (mitcad#4365): `formula-marker` is `box-fillet-hole` with every
/// parameter, feature input and sketch dimension so written (the hole's
/// diameter `=height / 2`). It comes in as the design without the marker:
/// the same features with the same outcomes, the parameters' expressions
/// without the marker, the sketches' dimensions mapped.
#[test]
fn expressions_with_the_formula_marker_come_in() {
    let options = SolidcraftOptions::default();
    let (doc, report) = import("formula-marker.solidcraft.json", &options);
    let (_, plain) = import("box-fillet-hole.solidcraft.json", &options);
    assert_eq!(report.format, 77);
    let outcomes = |r: &SolidcraftReport| -> Vec<(String, Outcome)> {
        r.features
            .iter()
            .map(|f| (f.name.clone(), f.outcome))
            .collect()
    };
    assert_eq!(outcomes(&report), outcomes(&plain));
    for f in &report.features {
        assert!(
            f.notes.iter().all(|n| !n.contains("unexpected")),
            "{}: {:?}",
            f.name,
            f.notes
        );
    }
    for name in ["Sketch1", "Extrude1", "Sketch2", "Hole cut"] {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
    }
    let p = doc.parameters();
    let expr = |n: &str| {
        let id = p.find(n).unwrap_or_else(|| panic!("no parameter {n}"));
        p.get(id).unwrap().expression().to_owned()
    };
    assert_eq!(expr("width"), "40 mm");
    assert_eq!(expr("height"), "20 mm");
    assert_eq!(expr("d1"), "width");
    assert_eq!(expr("d2"), "30");
    assert_eq!(expr("d3"), "height");
    assert_eq!(expr("d5"), "height / 2");
    assert_eq!(expr("d6"), "height");
    // The fillet's radius `=3 mm` too (its edge is the kernel's: the
    // geometry test `tools/cli/solidcraft-test.cmake` rounds it).
    assert!(
        report.parameters.iter().all(|p| p.error.is_none()),
        "{:?}",
        report.parameters
    );
    for name in ["Sketch1", "Sketch2"] {
        let s = report.sketches.iter().find(|s| s.name == name).unwrap();
        assert_eq!(s.dimensions_mapped, s.dimensions, "{name}");
        assert_eq!(s.constraints_mapped, s.constraints, "{name}");
        assert!(s.dropped.is_empty(), "{name}: {:?}", s.dropped);
    }
    assert!(doc.bodies().iter().any(|b| b.name == "Block"));
}

/// A design of one sketch on XY and the features after it, imported on
/// the mock kernel (mitcad#4447).
fn import_sketch_design(
    params: serde_json::Value,
    sketch: serde_json::Value,
    mut features: Vec<serde_json::Value>,
) -> (Document<MockKernel>, SolidcraftReport) {
    features.insert(
        0,
        json!({"id": 1, "name": "Sketch1", "type": "sketch",
               "plane": {"type": "origin", "name": "XY"}, "sketch": sketch}),
    );
    let v = json!({"format": "solidcraft/36", "name": "S", "params": params,
                   "features": features});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "s.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    (doc, report)
}

/// A profile picked by its curves whose loop other curves now cut
/// (mitcad#4447; GitHub #1531's design fills a trough with a rectangle two
/// upright lines cross): SolidCraft takes the pieces inside the loop that
/// its curves bound, and so does the import, not a failure. A square
/// beside it on one of its sides is not inside it; a loop that bounds one
/// profile exactly is that profile; one that no longer closes on its own is
/// the profile that shares the most of its curves.
#[test]
fn a_curve_loop_cut_by_other_curves_picks_the_pieces_inside_it() {
    // A 40 x 20 rectangle l1..l4, the line l5 across it at x = 10, and a
    // 10 x 20 square on its right side (l2, l6, l7, l8).
    let sketch = json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p2", "pos": [40.0, 0.0], "fixed": true},
            {"id": "p3", "pos": [40.0, 20.0], "fixed": true},
            {"id": "p4", "pos": [0.0, 20.0], "fixed": true},
            {"id": "p5", "pos": [10.0, -5.0], "fixed": true},
            {"id": "p6", "pos": [10.0, 25.0], "fixed": true},
            {"id": "p7", "pos": [50.0, 0.0], "fixed": true},
            {"id": "p8", "pos": [50.0, 20.0], "fixed": true}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2},
            {"id": "l2", "type": "line", "a": 2, "b": 3},
            {"id": "l3", "type": "line", "a": 3, "b": 4},
            {"id": "l4", "type": "line", "a": 4, "b": 1},
            {"id": "l5", "type": "line", "a": 5, "b": 6},
            {"id": "l6", "type": "line", "a": 2, "b": 7},
            {"id": "l7", "type": "line", "a": 7, "b": 8},
            {"id": "l8", "type": "line", "a": 8, "b": 3}],
        "constraints": []});
    let extrude = |id: u64, name: &str, curves: serde_json::Value| {
        json!({"id": id, "name": name, "type": "extrude", "sketch": 1,
               "profiles": {"type": "curves", "loops": [curves]},
               "extent": {"distance": "5"}, "operation": "new_body"})
    };
    let (doc, report) = import_sketch_design(
        json!([]),
        sketch,
        vec![
            extrude(2, "Cut across", json!(["l1", "l2", "l3", "l4"])),
            extrude(3, "Exact", json!(["l2", "l6", "l7", "l8"])),
            extrude(4, "Open", json!(["l6", "l7"])),
        ],
    );
    let sketch = doc.features().find(|f| f.name == "Sketch1").unwrap().uid;
    let output = doc.sketch_output(sketch).expect("the sketch evaluates");
    // The areas of the regions a feature's profiles are, smaller first.
    let areas = |name: &str| {
        assert_eq!(outcome(&report, name), Outcome::Parametric, "{name}");
        let entry = doc.features().find(|f| f.name == name).unwrap();
        assert!(doc.status(entry.uid).is_some_and(|s| s.is_ok()), "{name}");
        let FeatureDef::Extrude(def) = &entry.def else {
            panic!("{name} is not an extrude: {:?}", entry.def)
        };
        let mut areas: Vec<f64> = def
            .profiles
            .iter()
            .map(|p| {
                output
                    .region_info
                    .iter()
                    .find(|r| r.profile.key == p.region)
                    .unwrap_or_else(|| panic!("{name}: no region {}", p.region))
                    .area
            })
            .collect();
        areas.sort_by(f64::total_cmp);
        areas
    };
    let close = |a: &[f64], b: &[f64]| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    };
    // The two pieces of the rectangle (10 x 20 and 30 x 20), not the square
    // beside it that l2 bounds too.
    let cut = areas("Cut across");
    assert!(close(&cut, &[200.0, 600.0]), "{cut:?}");
    let exact = areas("Exact");
    assert!(close(&exact, &[200.0]), "{exact:?}");
    let open = areas("Open");
    assert!(close(&open, &[200.0]), "{open:?}");
}

/// A line's angle from the x axis (mitcad#4447; GitHub #1531's design has
/// seven at 45 and 135 degrees): an angle dimension between the line and
/// the sketch's own x axis, which the import adds once as MitCad's sketch
/// axes are (mitcad#500); its value the file's parameter, the size of a
/// negative one (`abs`). A level line of a fixed value stays a horizontal
/// relation. A changed parameter turns the line.
#[test]
fn a_line_angle_is_an_angle_from_the_x_axis() {
    use mitcad_model::sketch::geometry::Curve2;
    use mitcad_model::sketch::{DimensionKind, EntityKind, SketchAxis};
    let s = std::f64::consts::FRAC_1_SQRT_2 * 10.0;
    let sketch = json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [0.0, 0.0]},
            {"id": "p2", "pos": [s, -s]},
            {"id": "p3", "pos": [20.0, 0.0], "fixed": true},
            {"id": "p4", "pos": [20.0 - s, s]},
            {"id": "p5", "pos": [0.0, 30.0], "fixed": true},
            {"id": "p6", "pos": [10.0, 30.0], "fixed": true}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2},
            {"id": "l2", "type": "line", "a": 3, "b": 4},
            {"id": "l3", "type": "line", "a": 5, "b": 6}],
        "constraints": [
            {"id": "k1", "type": "coincident", "p": 0, "q": 1},
            {"id": "k2", "type": "line_angle", "l": 0, "value": -std::f64::consts::FRAC_PI_4,
             "param": "d1"},
            {"id": "k3", "type": "length", "l": 0, "value": 10.0, "param": "d2"},
            {"id": "k4", "type": "line_angle", "l": 1, "value": 3.0 * std::f64::consts::FRAC_PI_4,
             "param": "d3"},
            {"id": "k5", "type": "length", "l": 1, "value": 10.0},
            {"id": "k6", "type": "line_angle", "l": 2, "value": 0.0}]});
    let params = json!([
        {"name": "d1", "expr": "-45", "unit": "deg", "model": true},
        {"name": "d2", "expr": "10", "unit": "mm", "model": true},
        {"name": "d3", "expr": "135", "unit": "deg", "model": true}]);
    let (mut doc, report) = import_sketch_design(params, sketch, Vec::new());
    assert_eq!(outcome(&report, "Sketch1"), Outcome::Parametric);
    let s1 = report
        .sketches
        .iter()
        .find(|s| s.name == "Sketch1")
        .unwrap();
    assert!(s1.dropped.is_empty(), "{:?}", s1.dropped);
    let (uid, def) = sketch_def(&doc, "Sketch1");
    // One x axis: a fixed construction line from a fixed point at the
    // origin to a fixed end on the axis.
    let axes: Vec<_> = def
        .entities
        .iter()
        .filter(|e| e.axis == Some(SketchAxis::X) && !e.is_point())
        .collect();
    assert_eq!(axes.len(), 1, "{:?}", def.entities);
    let axis = axes[0];
    assert!(axis.construction && axis.fixed, "{axis:?}");
    let EntityKind::Line { start, end, .. } = axis.kind else {
        panic!("the axis is not a line: {axis:?}")
    };
    let point = |id| def.entity(id).unwrap_or_else(|| panic!("no {id:?}"));
    assert!(point(start).fixed && point(start).axis.is_none());
    assert!(point(end).fixed && point(end).axis == Some(SketchAxis::X));
    // The two angles from it, measured from the lines' starts.
    let angles: Vec<_> = def
        .dimensions
        .iter()
        .filter_map(|d| match d.kind {
            DimensionKind::Angle {
                a,
                b,
                reverse_a,
                reverse_b,
            } => Some((a, b, reverse_a, reverse_b, d.value.is_some())),
            _ => None,
        })
        .collect();
    assert_eq!(angles.len(), 2, "{:?}", def.dimensions);
    for (_, b, reverse_a, reverse_b, driving) in &angles {
        assert_eq!(*b, axis.id);
        assert_eq!((*reverse_a, *reverse_b), (Some(false), Some(false)));
        assert!(driving);
    }
    // The lines lie where the file has them; a new angle turns the first.
    let direction = |doc: &Document<MockKernel>, from: [f64; 2]| {
        let output = doc.sketch_output(uid).expect("the sketch evaluates");
        output
            .solved
            .curves
            .values()
            .find_map(|c| match c {
                Curve2::Line { a, b }
                    if (a[0] - from[0]).abs() < 1e-6 && (a[1] - from[1]).abs() < 1e-6 =>
                {
                    let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                    Some(((b[1] - a[1]).atan2(b[0] - a[0]).to_degrees(), l))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no line from {from:?}"))
    };
    let near = |(angle, length): (f64, f64), want: f64| {
        (angle - want).abs() < 1e-6 && (length - 10.0).abs() < 1e-6
    };
    assert!(
        near(direction(&doc, [0.0, 0.0]), -45.0),
        "{:?}",
        direction(&doc, [0.0, 0.0])
    );
    assert!(
        near(direction(&doc, [20.0, 0.0]), 135.0),
        "{:?}",
        direction(&doc, [20.0, 0.0])
    );
    doc.set_parameter_expression("d1", "-30 deg", None).unwrap();
    assert!(
        near(direction(&doc, [0.0, 0.0]), -30.0),
        "{:?}",
        direction(&doc, [0.0, 0.0])
    );
}

/// A Through All extrude with a second distance (GitHub mitcad/Mitcad#1533)
/// has two sides: the first through all the way Direction gives, the
/// second `distance2` the other way, a negative one turned over (MitCad's
/// signed sides), both with the taper, in designs before format 51 too. A
/// symmetric direction with a second distance goes along the normal first;
/// without a second distance Through All stays one side or both.
#[test]
fn a_through_all_extrude_with_a_second_distance_has_two_sides() {
    use mitcad_model::features::{Extent, Side};
    let sketch = json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [2.0, 2.0], "fixed": true},
            {"id": "p2", "pos": [4.0, 2.0], "fixed": true},
            {"id": "p3", "pos": [4.0, 4.0], "fixed": true},
            {"id": "p4", "pos": [2.0, 4.0], "fixed": true}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2},
            {"id": "l2", "type": "line", "a": 2, "b": 3},
            {"id": "l3", "type": "line", "a": 3, "b": 4},
            {"id": "l4", "type": "line", "a": 4, "b": 1}],
        "constraints": []});
    // (format, direction, distance2, taper, flip): the cut's sides.
    let cases = [
        ("solidcraft/55", "positive", "3 mm", None, false),
        ("solidcraft/55", "negative", "3 mm", None, true),
        ("solidcraft/55", "positive", "-3 mm", None, false),
        ("solidcraft/55", "negative", "3 mm", Some("2 deg"), true),
        ("solidcraft/55", "symmetric", "3 mm", None, false),
        ("solidcraft/50", "positive", "3 mm", None, false),
        ("solidcraft/50", "negative", "-3 mm", None, true),
    ];
    for (format, direction, distance2, taper, flip) in cases {
        let case = format!("{format} {direction} {distance2} {taper:?}");
        let mut extent = json!({"convention": "total_distance", "direction": direction,
            "distance": "10 mm", "distance2": distance2, "through_all": true});
        if let Some(t) = taper {
            extent["taper"] = json!(t);
        }
        // A box from z 0 to 10; a square sketched at z 5 cut through all
        // one way and `distance2` the other.
        let v = json!({"format": format, "name": "T", "params": [], "features": [
            {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
             "height": "10", "body_names": ["Body1"]},
            {"id": 2, "name": "Sketch1", "type": "sketch",
             "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "5"},
             "sketch": sketch.clone()},
            {"id": 3, "name": "Cut1", "type": "extrude", "sketch": 2, "profiles": {"type": "all"},
             "extent": extent, "operation": "cut"}]});
        let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import_solidcraft_file(
            &mut doc,
            file,
            "t.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        let cut = report.features.iter().find(|f| f.name == "Cut1").unwrap();
        assert_eq!(cut.outcome, Outcome::Parametric, "{case}: {:?}", cut.notes);
        let entry = doc.features().find(|f| f.name == "Cut1").unwrap();
        let FeatureDef::Extrude(def) = &entry.def else {
            panic!("Cut1 is not an extrude: {:?}", entry.def)
        };
        let Extent::TwoSides {
            side1: Side::ThroughAll { taper: taper1 },
            side2:
                Side::Distance {
                    distance,
                    taper: taper2,
                },
            signed: true,
        } = &def.extent
        else {
            panic!(
                "{case}: not two signed sides through all and a distance: {:?}",
                def.extent
            )
        };
        assert_eq!(def.flip, flip, "{case}");
        let d2: f64 = distance2.trim_end_matches(" mm").parse().unwrap();
        assert_eq!(doc.parameters().value(*distance), Some(d2), "{case}");
        assert_eq!(taper1.is_some(), taper.is_some(), "{case}");
        assert_eq!(taper2.is_some(), taper.is_some(), "{case}");
        // One taper both ways: side two's follows side one's parameter.
        if let (Some(t1), Some(t2)) = (taper1, taper2) {
            let p = doc.parameters();
            let (v1, v2) = (p.value(*t1).unwrap(), p.value(*t2).unwrap());
            assert!((v1 - 2f64.to_radians()).abs() < 1e-9, "{case}: {v1}");
            assert!((v2 - v1).abs() < 1e-12, "{case}: {v1} {v2}");
        }
    }
    // Without a second distance: one side through all, or both.
    for (direction, both, flip) in [
        ("positive", false, false),
        ("negative", false, true),
        ("symmetric", true, false),
    ] {
        let v = json!({"format": "solidcraft/55", "name": "T", "params": [], "features": [
            {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
             "height": "10", "body_names": ["Body1"]},
            {"id": 2, "name": "Sketch1", "type": "sketch",
             "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "5"},
             "sketch": sketch.clone()},
            {"id": 3, "name": "Cut1", "type": "extrude", "sketch": 2, "profiles": {"type": "all"},
             "extent": {"direction": direction, "distance": "10 mm", "through_all": true},
             "operation": "cut"}]});
        let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
        let mut doc = Document::new(MockKernel::default());
        import_solidcraft_file(
            &mut doc,
            file,
            "t.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        let entry = doc.features().find(|f| f.name == "Cut1").unwrap();
        let FeatureDef::Extrude(def) = &entry.def else {
            panic!("Cut1 is not an extrude: {:?}", entry.def)
        };
        assert!(
            matches!(def.extent, Extent::ThroughAll { both_sides, .. } if both_sides == both),
            "{direction}: {:?}",
            def.extent
        );
        assert_eq!(def.flip, flip, "{direction}");
    }
}

/// A negative saved distance turns a Through All extrude over, as
/// SolidCraft builds it from format 52 on: one side, or the first of two
/// sides (the second then going the other way from it); a symmetric one
/// without a second distance goes both ways either way. A design that takes
/// the side from Direction alone (`through_all_by_direction`, which designs
/// before format 52 get as they are read) keeps the side Direction names
/// (mitcad#4458).
#[test]
fn a_through_all_extrude_with_a_negative_saved_distance_turns_over() {
    use mitcad_model::features::{Extent, Side};
    let sketch = json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [2.0, 2.0], "fixed": true},
            {"id": "p2", "pos": [4.0, 2.0], "fixed": true},
            {"id": "p3", "pos": [4.0, 4.0], "fixed": true},
            {"id": "p4", "pos": [2.0, 4.0], "fixed": true}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2},
            {"id": "l2", "type": "line", "a": 2, "b": 3},
            {"id": "l3", "type": "line", "a": 3, "b": 4},
            {"id": "l4", "type": "line", "a": 4, "b": 1}],
        "constraints": []});
    // (format, flag, direction, distance, distance2, both sides, flip).
    let cases = [
        // Format 52 on: a negative saved distance turns the side over.
        (
            "solidcraft/55",
            false,
            "positive",
            "-10 mm",
            None,
            false,
            true,
        ),
        (
            "solidcraft/55",
            false,
            "negative",
            "-10 mm",
            None,
            false,
            false,
        ),
        (
            "solidcraft/55",
            false,
            "positive",
            "10 mm",
            None,
            false,
            false,
        ),
        (
            "solidcraft/55",
            false,
            "negative",
            "10 mm",
            None,
            false,
            true,
        ),
        (
            "solidcraft/55",
            false,
            "positive",
            "-depth",
            None,
            false,
            true,
        ),
        (
            "solidcraft/55",
            false,
            "symmetric",
            "-10 mm",
            None,
            true,
            false,
        ),
        (
            "solidcraft/55",
            false,
            "positive",
            "-10 mm",
            Some("3 mm"),
            false,
            true,
        ),
        (
            "solidcraft/55",
            false,
            "negative",
            "-10 mm",
            Some("3 mm"),
            false,
            false,
        ),
        (
            "solidcraft/55",
            false,
            "positive",
            "-10 mm",
            Some("-3 mm"),
            false,
            true,
        ),
        (
            "solidcraft/55",
            false,
            "symmetric",
            "-10 mm",
            Some("3 mm"),
            false,
            true,
        ),
        // The design's own flag: the side Direction names.
        (
            "solidcraft/55",
            true,
            "positive",
            "-10 mm",
            None,
            false,
            false,
        ),
        (
            "solidcraft/55",
            true,
            "negative",
            "-10 mm",
            None,
            false,
            true,
        ),
        (
            "solidcraft/55",
            true,
            "positive",
            "-10 mm",
            Some("3 mm"),
            false,
            false,
        ),
        (
            "solidcraft/55",
            true,
            "negative",
            "-10 mm",
            Some("3 mm"),
            false,
            true,
        ),
        // Before format 52: flagged as it is read.
        (
            "solidcraft/51",
            false,
            "positive",
            "-10 mm",
            None,
            false,
            false,
        ),
        (
            "solidcraft/50",
            false,
            "negative",
            "-10 mm",
            None,
            false,
            true,
        ),
        (
            "solidcraft/50",
            false,
            "positive",
            "-10 mm",
            Some("3 mm"),
            false,
            false,
        ),
        (
            "solidcraft/50",
            false,
            "negative",
            "-10 mm",
            Some("3 mm"),
            false,
            true,
        ),
    ];
    for (format, flagged, direction, distance, distance2, both, flip) in cases {
        let case = format!("{format} {flagged} {direction} {distance} {distance2:?}");
        let mut extent = json!({"direction": direction, "distance": distance, "through_all": true});
        if let Some(d2) = distance2 {
            extent["distance2"] = json!(d2);
        }
        if flagged {
            extent["through_all_by_direction"] = json!(true);
        }
        // A box from z 0 to 10; a square sketched at z 5 cut through all.
        let v = json!({"format": format, "name": "T",
            "params": [{"name": "depth", "expr": "10 mm", "unit": "mm", "model": true}],
            "features": [
            {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
             "height": "10", "body_names": ["Body1"]},
            {"id": 2, "name": "Sketch1", "type": "sketch",
             "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "5"},
             "sketch": sketch.clone()},
            {"id": 3, "name": "Cut1", "type": "extrude", "sketch": 2, "profiles": {"type": "all"},
             "extent": extent, "operation": "cut"}]});
        let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import_solidcraft_file(
            &mut doc,
            file,
            "t.solidcraft",
            &SolidcraftOptions::default(),
        )
        .unwrap();
        let cut = report.features.iter().find(|f| f.name == "Cut1").unwrap();
        assert_eq!(cut.outcome, Outcome::Parametric, "{case}: {:?}", cut.notes);
        let entry = doc.features().find(|f| f.name == "Cut1").unwrap();
        let FeatureDef::Extrude(def) = &entry.def else {
            panic!("Cut1 is not an extrude: {:?}", entry.def)
        };
        if distance2.is_some() {
            assert!(
                matches!(
                    def.extent,
                    Extent::TwoSides {
                        side1: Side::ThroughAll { .. },
                        side2: Side::Distance { .. },
                        signed: true,
                    }
                ),
                "{case}: {:?}",
                def.extent
            );
        } else {
            assert!(
                matches!(def.extent, Extent::ThroughAll { both_sides, .. } if both_sides == both),
                "{case}: {:?}",
                def.extent
            );
        }
        assert_eq!(def.flip, flip, "{case}");
    }
}

/// Profiles picked by index follow SolidCraft's profile list (`assemble`
/// in its crates/sketch/src/profiles.rs, mitcad#4414): by the first of a
/// profile's outer curves in the file's curve order, then larger first.
/// Here the line `l1` listed first splits a 4 x 2 rectangle into a right
/// part (6 mm²) and a left one (2 mm²), both bounded by `l1`; a 10 x 10
/// square drawn after them comes third. By area alone the square would be
/// first and the left part last.
#[test]
fn profiles_by_index_follow_solidcraft_order() {
    let pt = |id: &str, x: f64, y: f64| json!({"id": id, "pos": [x, y], "fixed": true});
    let line = |id: &str, a: usize, b: usize| json!({"id": id, "type": "line", "a": a, "b": b});
    let sketch = json!({
        "points": [
            pt("origin", 0.0, 0.0),
            pt("p1", 11.0, 0.0), pt("p2", 11.0, 2.0),
            pt("p3", 10.0, 0.0), pt("p4", 14.0, 0.0), pt("p5", 14.0, 2.0), pt("p6", 10.0, 2.0),
            pt("p7", 20.0, 0.0), pt("p8", 30.0, 0.0), pt("p9", 30.0, 10.0), pt("p10", 20.0, 10.0)],
        "curves": [
            line("l1", 1, 2),
            line("l2", 3, 4), line("l3", 4, 5), line("l4", 5, 6), line("l5", 6, 3),
            line("l6", 7, 8), line("l7", 8, 9), line("l8", 9, 10), line("l9", 10, 7)],
        "constraints": []});
    let extrude = |id: u64, name: &str, index: usize| {
        json!({"id": id, "name": name, "type": "extrude", "sketch": 1,
               "profiles": {"type": "indices", "indices": [index]},
               "extent": {"distance": "1"}, "operation": "new_body"})
    };
    let v = json!({"format": "solidcraft/39", "name": "Order", "params": [], "features": [
        {"id": 1, "name": "Sketch1", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"}, "sketch": sketch},
        extrude(2, "First", 0), extrude(3, "Second", 1), extrude(4, "Third", 2)]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "order.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let area = |name: &str| -> f64 {
        let entry = doc.features().find(|f| f.name == name).unwrap();
        let FeatureDef::Extrude(def) = &entry.def else {
            panic!("{name} is not an extrude: {:?}", entry.def)
        };
        let [p] = def.profiles.as_slice() else {
            panic!("{name}: {:?} ({:?})", def.profiles, report.features)
        };
        doc.sketch_output(p.sketch)
            .unwrap()
            .region_info
            .iter()
            .find(|r| r.profile.key == p.region)
            .unwrap_or_else(|| panic!("{name}: no region {:?}", p.region))
            .area
    };
    for (name, want) in [("First", 6.0), ("Second", 2.0), ("Third", 100.0)] {
        let got = area(name);
        assert!((got - want).abs() < 1e-6, "{name}: {got} mm², not {want}");
    }
}

/// GitHub #1531's `Sketch2` (mitcad#4414): two circles of radius 100
/// centred 2 apart on the line `l1`, a short line `l2` on `l1` and a
/// 178 x 25 rectangle, the curves in the file's order `l1, c1, l2, c2, l3
/// ...`. Indices 4 and 5 are the two halves of the thin crescent between
/// the circles below the rectangle's top (about 130 mm² each), as in
/// SolidCraft; by area alone they were the two halves of `c2`'s segment
/// (about 1003 mm² each).
#[test]
fn profiles_by_index_pick_the_crescent_of_github_1531() {
    let pt = |id: &str, x: f64, y: f64| json!({"id": id, "pos": [x, y], "fixed": true});
    let line = |id: &str, a: usize, b: usize| json!({"id": id, "type": "line", "a": a, "b": b});
    let sketch = json!({
        "points": [
            pt("origin", 0.0, 0.0),
            pt("l1.start", 109.0, 0.0), pt("l1.end", 109.0, 200.0),
            pt("p1", 109.0, 100.0), pt("l2.end", 109.0, 102.0),
            pt("p2", 20.0, 0.0), pt("p3", 198.0, 0.0), pt("p4", 198.0, 25.0), pt("p5", 20.0, 25.0)],
        "curves": [
            line("l1", 1, 2),
            {"id": "c1", "type": "circle", "c": 3, "r": 100.0},
            line("l2", 3, 4),
            {"id": "c2", "type": "circle", "c": 4, "r": 100.0},
            line("l3", 5, 6), line("l4", 6, 7), line("l5", 7, 8), line("l6", 8, 5)],
        "constraints": []});
    let v = json!({"format": "solidcraft/35", "name": "Cradle", "params": [], "features": [
        {"id": 2, "name": "Sketch2", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"}, "sketch": sketch},
        {"id": 3, "name": "Extrude1", "type": "extrude", "sketch": 2,
         "profiles": {"type": "indices", "indices": [4, 5]},
         "extent": {"distance": "2"}, "operation": "new_body"}]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "cradle.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let entry = doc.features().find(|f| f.name == "Extrude1").unwrap();
    let FeatureDef::Extrude(def) = &entry.def else {
        panic!("Extrude1 is not an extrude: {:?}", entry.def)
    };
    assert_eq!(def.profiles.len(), 2, "{:?}", report.features);
    let mut picked: Vec<(f64, f64)> = def
        .profiles
        .iter()
        .map(|p| {
            let r = doc
                .sketch_output(p.sketch)
                .unwrap()
                .region_info
                .iter()
                .find(|r| r.profile.key == p.region)
                .unwrap_or_else(|| panic!("no region {:?}", p.region));
            (r.centroid[0], r.area)
        })
        .collect();
    picked.sort_by(|a, b| a.0.total_cmp(&b.0));
    // One half on each side of `l1`, each about 130 mm² (SolidCraft's
    // Extrude1: 519.89 mm³ at 2 mm).
    assert!(picked[0].0 < 109.0 && picked[1].0 > 109.0, "{picked:?}");
    for (_, area) in &picked {
        assert!((area - 129.97).abs() < 1.0, "{picked:?}");
    }
}

/// Picks on another component's body (mitcad#4893; cloud report #1859: a
/// component's first construction plane and sketches, and the root's,
/// stand on another component's faces): a pick that names no body and
/// finds nothing on its own component's bodies is looked for on the other
/// components' bodies where their occurrences place them, seen from the
/// feature's component. The plane and the sketch link the body, so they
/// follow an edit of it; the report says a pick was taken from another
/// component.
#[test]
fn picks_on_another_components_body_link_it_and_follow_its_edits() {
    // Cap at x + 10, Housing at y + 20 and 3 mm down; the Cap's top face
    // (its box's, h high) is at (20, 5, h) in the design, (20, -15, h + 3)
    // in Housing's coordinates.
    let design = json!({"format": "solidcraft/63", "name": "Cross", "units": "mm",
        "params": [{"name": "h", "expr": "5 mm", "unit": "mm"}],
        "components": [{"id": 101, "name": "Cap"}, {"id": 102, "name": "Housing"}],
        "occurrences": [
            {"id": 201, "component": 101, "name": "Cap:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [10, 0, 0, 1]]},
            {"id": 202, "component": 102, "name": "Housing:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 20, -3, 1]]}],
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "component": 101, "body_names": ["Cap"],
         "corner": [0, 0, 0], "length": "20", "width": "10", "height": "h",
         "operation": "new_body"},
        {"id": 2, "name": "Plane1", "type": "construction_plane", "component": 102,
         "plane": {"type": "face", "at": [20, -15, 8],
                   "plane": {"origin": [20, -15, 8], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}},
        {"id": 3, "name": "Sketch1", "type": "sketch", "component": 102,
         "plane": {"type": "face", "at": [20, -15, 8],
                   "plane": {"origin": [20, -15, 8], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}},
         "sketch": {"points": [{"id": "origin", "pos": [0, 0], "fixed": true},
                               {"id": "c1.center", "pos": [0, 0], "fixed": true}],
                    "curves": [{"id": "c1", "type": "circle", "c": 1, "r": 2.0}]}},
        {"id": 4, "name": "Plane2", "type": "construction_plane",
         "plane": {"type": "face", "at": [20, 5, 5],
                   "plane": {"origin": [20, 5, 5], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}},
        {"id": 5, "name": "Sketch2", "type": "sketch",
         "plane": {"type": "face", "at": [20, 5, 5],
                   "plane": {"origin": [20, 5, 5], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}},
         "sketch": {"points": [{"id": "origin", "pos": [0, 0], "fixed": true},
                               {"id": "c1.center", "pos": [0, 0], "fixed": true}],
                    "curves": [{"id": "c1", "type": "circle", "c": 1, "r": 2.0}]}}
    ]});
    let run = |h: Option<&str>| {
        let file = mitcad_solidcraft::SolidcraftFile::from_value(design.clone()).unwrap();
        let mut doc = Document::new(MockKernel::default());
        // The mock's box sides are planes (`face_plane`, `face_geometry`)
        // and found by a point (`face_point_normal`).
        doc.kernel().box_faces.set(true);
        doc.kernel().box_face_outlines.set(true);
        let options = SolidcraftOptions {
            set_parameters: h
                .map(|h| vec![("h".to_owned(), h.to_owned())])
                .unwrap_or_default(),
            ..SolidcraftOptions::default()
        };
        let report = import_solidcraft_file(&mut doc, file, "c.solidcraft", &options).unwrap();
        (doc, report)
    };
    let uid_of = |doc: &Document<MockKernel>, name: &str| {
        doc.features()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .uid
    };
    // The plane's height and the sketch frame's, in the feature's
    // component's coordinates. A plane on a face has its origin where the
    // component's origin projects onto it (`DatumPlane::on_plane`), not at
    // the picked point, so its height along its normal (up) is compared.
    let plane_height = |doc: &Document<MockKernel>, name: &str| match doc.datum(uid_of(doc, name)) {
        Some(mitcad_model::Datum::Plane(p)) => {
            let n = p.normal();
            assert!(
                n[0].abs() < 1e-9 && n[1].abs() < 1e-9 && (n[2] - 1.0).abs() < 1e-9,
                "{name}: {p:?}"
            );
            -p.distance_to([0.0; 3])
        }
        other => panic!("{name}: {other:?}"),
    };
    let sketch_height = |doc: &Document<MockKernel>, name: &str| {
        doc.sketch_output(uid_of(doc, name))
            .unwrap_or_else(|| panic!("{name} does not evaluate"))
            .frame
            .origin[2]
    };

    let (doc, report) = run(None);
    let cap = doc
        .bodies()
        .iter()
        .find(|b| b.name == "Cap")
        .expect("the Cap body")
        .uid;
    let path: Vec<String> = doc
        .instances()
        .into_iter()
        .find(|i| i.body == cap)
        .expect("the Cap's placement")
        .path
        .iter()
        .map(ToString::to_string)
        .collect();
    let source = path.join("/");
    for name in ["Plane1", "Sketch1", "Plane2", "Sketch2"] {
        let entry = report
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no record of {name}"));
        assert_eq!(
            entry.outcome,
            Outcome::Parametric,
            "{name}: {:?}",
            entry.notes
        );
        assert!(
            entry.notes.iter().any(|n| n == CROSS_PICK_NOTE),
            "{name}: {:?}",
            entry.notes
        );
        let e = doc.features().find(|f| f.name == name).unwrap();
        assert!(doc.status(e.uid).is_some_and(|s| s.is_ok()), "{name}");
        let link = match &e.def {
            FeatureDef::ConstructionPlane(d) => d.links.get(&cap).cloned(),
            FeatureDef::Sketch(d) => d.plane_link.clone(),
            other => panic!("{name}: {other:?}"),
        };
        let link = link.unwrap_or_else(|| panic!("{name} does not link the Cap"));
        assert_eq!(link.source.to_string(), source, "{name}");
    }
    // The definitions the import made, to tell a wrong plane from a wrong
    // placement when a height is off.
    let defs = |doc: &Document<MockKernel>| {
        ["Plane1", "Sketch1", "Plane2", "Sketch2"]
            .map(|name| format!("{name}: {:?}", doc.features().find(|f| f.name == name)))
            .join("\n")
    };
    // Each feature on the Cap's top face where it is seen from its own
    // component: h + 3 in Housing, h in the root.
    let heights = |doc: &Document<MockKernel>, h: f64| {
        for (name, want) in [
            ("Plane1", h + 3.0),
            ("Sketch1", h + 3.0),
            ("Plane2", h),
            ("Sketch2", h),
        ] {
            let got = if name.starts_with("Plane") {
                plane_height(doc, name)
            } else {
                sketch_height(doc, name)
            };
            assert!(
                (got - want).abs() < 1e-6,
                "{name}: {got}, not {want}\n{}",
                defs(doc)
            );
        }
    };
    heights(&doc, 5.0);

    // A taller Cap: the planes and sketches stay on its top face.
    let (doc, report) = run(Some("8 mm"));
    assert_eq!(report.changed, [("h".to_owned(), "8 mm".to_owned())]);
    heights(&doc, 8.0);
}

/// A pick on the feature's own component's body is taken there, with no
/// link and no note, also where another component's body lies at the same
/// point (mitcad#4893: the other components are only looked at when the
/// own ones have nothing within reach).
#[test]
fn a_pick_on_the_own_components_body_stays_there() {
    let design = json!({"format": "solidcraft/63", "name": "Own", "units": "mm", "params": [],
        "components": [{"id": 101, "name": "Cap"}],
        "occurrences": [{"id": 201, "component": 101, "name": "Cap:1"}],
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "component": 101, "body_names": ["Cap"],
         "corner": [0, 0, 0], "length": "20", "width": "10", "height": "5",
         "operation": "new_body"},
        {"id": 2, "name": "Box2", "type": "box", "body_names": ["Base"],
         "corner": [0, 0, 0], "length": "20", "width": "10", "height": "5",
         "operation": "new_body"},
        {"id": 3, "name": "Plane1", "type": "construction_plane",
         "plane": {"type": "face", "at": [10, 5, 5],
                   "plane": {"origin": [10, 5, 5], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}}
    ]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "o.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let entry = report.features.iter().find(|f| f.name == "Plane1").unwrap();
    assert_eq!(entry.outcome, Outcome::Parametric, "{:?}", entry.notes);
    assert!(
        !entry.notes.iter().any(|n| n == CROSS_PICK_NOTE),
        "{:?}",
        entry.notes
    );
    let base = doc.bodies().iter().find(|b| b.name == "Base").unwrap().uid;
    let e = doc.features().find(|f| f.name == "Plane1").unwrap();
    let FeatureDef::ConstructionPlane(def) = &e.def else {
        panic!("{:?}", e.def)
    };
    assert!(def.links.is_empty(), "{:?}", def.links);
    match &def.definition {
        mitcad_model::features::construction::PlaneDefinition::Offset {
            plane: mitcad_model::GeomRef::Face { body, .. },
            ..
        } => assert_eq!(*body, base),
        other => panic!("{other:?}"),
    }
}

/// A profile picked as the whole face a sketch projects (`linked_faces`,
/// format 76, mitcad#4893; cloud report #1859's extrudes failed with
/// "unknown variant `linked_faces`"): every profile inside the face its
/// projection outlines, also the pieces a curve drawn across it makes, and
/// no profile outside it.
#[test]
fn a_linked_faces_selection_takes_every_profile_inside_the_face() {
    let design = json!({"format": "solidcraft/63", "name": "Faces", "units": "mm", "params": [],
        "features": [
        {"id": 1, "name": "Sketch1", "type": "sketch", "plane": {"type": "origin", "name": "XY"},
         "sketch": {
            "points": [
                {"id": "origin", "pos": [0, 0], "fixed": true},
                {"id": "p1", "pos": [0, 0], "fixed": true, "link": "j1"},
                {"id": "p2", "pos": [20, 0], "fixed": true, "link": "j1"},
                {"id": "p3", "pos": [20, 10], "fixed": true, "link": "j1"},
                {"id": "p4", "pos": [0, 10], "fixed": true, "link": "j1"},
                {"id": "p5", "pos": [10, 0], "fixed": true},
                {"id": "p6", "pos": [10, 10], "fixed": true},
                {"id": "c1.center", "pos": [40, 5], "fixed": true}],
            "curves": [
                {"id": "l1", "type": "line", "a": 1, "b": 2, "link": "j1"},
                {"id": "l2", "type": "line", "a": 2, "b": 3, "link": "j1"},
                {"id": "l3", "type": "line", "a": 3, "b": 4, "link": "j1"},
                {"id": "l4", "type": "line", "a": 4, "b": 1, "link": "j1"},
                {"id": "l5", "type": "line", "a": 5, "b": 6},
                {"id": "c1", "type": "circle", "c": 7, "r": 3.0}],
            "links": [{"id": "j1", "kind": "project", "auto_face": true,
                       "source": {"type": "face", "at": [10, 5, 0], "body": "Base"}}],
            "constraints": []}},
        {"id": 2, "name": "Extrude1", "type": "extrude", "sketch": 1,
         "profiles": {"type": "linked_faces", "links": ["j1"]},
         "extent": {"distance": "5"}, "operation": "new_body"},
        {"id": 3, "name": "Extrude2", "type": "extrude", "sketch": 1,
         "profiles": {"type": "linked_faces", "links": ["j9"]},
         "extent": {"distance": "5"}, "operation": "new_body"}
    ]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "f.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    assert_eq!(outcome(&report, "Extrude1"), Outcome::Parametric);
    let entry = doc.features().find(|f| f.name == "Extrude1").unwrap();
    let FeatureDef::Extrude(def) = &entry.def else {
        panic!("Extrude1 is not an extrude: {:?}", entry.def)
    };
    let mut picked: Vec<(f64, f64)> = def
        .profiles
        .iter()
        .map(|p| {
            let r = doc
                .sketch_output(p.sketch)
                .unwrap()
                .region_info
                .iter()
                .find(|r| r.profile.key == p.region)
                .unwrap_or_else(|| panic!("no region {:?}", p.region));
            (r.centroid[0], r.area)
        })
        .collect();
    picked.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The face's two halves (each 10 x 10), not the circle beside it.
    assert_eq!(picked.len(), 2, "{picked:?}");
    assert!(
        (picked[0].0 - 5.0).abs() < 0.1 && (picked[1].0 - 15.0).abs() < 0.1,
        "{picked:?}"
    );
    for (_, area) in &picked {
        assert!((area - 100.0).abs() < 1.0, "{picked:?}");
    }
    // A projection the sketch does not have: the extrude fails with the
    // reason.
    let failed = report
        .features
        .iter()
        .find(|f| f.name == "Extrude2")
        .unwrap();
    assert_eq!(failed.outcome, Outcome::Failed, "{:?}", failed.notes);
    assert!(
        failed
            .notes
            .iter()
            .any(|n| n.contains("no projection of the face")),
        "{:?}",
        failed.notes
    );
}

/// A face pick named after another component's feature is that
/// component's face, also where a body of the picking component has a face
/// at the same place (mitcad#5088; GitHub #1686's design, format 91: two
/// components' plates lie one on the other, and an extrude of the second
/// runs up to the first's start face, keeping that body apart and joining
/// its own). The picks are as format 91 saves them, with their `anchor`;
/// the name decides, then the point, as before.
#[test]
fn a_named_pick_on_another_components_face_is_not_taken_by_an_own_face_there() {
    // A face pick at the plates' common top (z 2), named or not; the
    // anchor is the one the file keeps beside the pick. The plates stand
    // on the XY plane, so the import makes no hidden helper planes, whose
    // automatic names would take the planes' names below.
    let pick = |name: Option<&str>, component: u64, occurrence: u64, body: &str| {
        let mut face = json!({"type": "face", "at": [10, 5, 2],
            "plane": {"origin": [10, 5, 2], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]},
            "anchor": {"author_path": [203], "component": component, "coordinates": [0.0, 0.0],
                       "path": [occurrence], "x_axis": [1.0, 0.0],
                       "target": {"body": body, "certificate": {"kind": "lineage"},
                                  "point": [10, 5, 2]}}});
        if let Some(name) = name {
            face["name"] = json!(name);
            face["anchor"]["target"]["name"] = json!(name);
        }
        face
    };
    let design = json!({"format": "solidcraft/91", "name": "Stack", "units": "mm", "params": [],
        "components": [{"id": 102, "name": "Plate"}, {"id": 103, "name": "Cover"}],
        "occurrences": [{"id": 202, "component": 102, "name": "Plate:1"},
                        {"id": 203, "component": 103, "name": "Cover:1"}],
        "features": [
        {"id": 2, "name": "Box2", "type": "box", "component": 102, "body_names": ["Plate"],
         "corner": [0, 0, 0], "length": "20", "width": "10", "height": "2",
         "operation": "new_body"},
        {"id": 3, "name": "Box3", "type": "box", "component": 103, "body_names": ["Cover"],
         "corner": [0, 0, 0], "length": "20", "width": "10", "height": "2",
         "operation": "new_body"},
        // The Cover's planes: on the Plate's top by its name, on its own
        // top by its name, and by the point alone (its own).
        {"id": 4, "name": "Plane1", "type": "construction_plane", "component": 103,
         "plane": pick(Some("F2:+z"), 102, 202, "Plate")},
        {"id": 5, "name": "Plane2", "type": "construction_plane", "component": 103,
         "plane": pick(Some("F3:+z"), 103, 203, "Cover")},
        {"id": 6, "name": "Plane3", "type": "construction_plane", "component": 103,
         "plane": pick(None, 103, 203, "Cover")},
        // The root's plane 0.3 above the Cover's top, by its name (the
        // Plate's top is at the same place).
        {"id": 7, "name": "Plane4", "type": "construction_plane", "param_names": ["d7"],
         "plane": {"type": "offset", "base": pick(Some("F3:+z"), 103, 203, "Cover"),
                   "distance": ".3"}}
    ]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    // The mock's box sides are planes found by a point.
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "s.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let body = |name: &str| {
        doc.bodies()
            .iter()
            .find(|b| b.name == name)
            .unwrap_or_else(|| panic!("no body {name}"))
            .uid
    };
    let (plate, cover) = (body("Plate"), body("Cover"));
    // Each plane: the body its face is on, and whether it links it as
    // another component's.
    for (name, on, linked) in [
        ("Plane1", plate, true),
        ("Plane2", cover, false),
        ("Plane3", cover, false),
        ("Plane4", cover, true),
    ] {
        let entry = report
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no record of {name}"));
        assert_ne!(entry.outcome, Outcome::Failed, "{name}: {:?}", entry.notes);
        assert_eq!(
            entry.notes.iter().any(|n| n == CROSS_PICK_NOTE),
            linked,
            "{name}: {:?}",
            entry.notes
        );
        let e = doc.features().find(|f| f.name == name).unwrap();
        assert!(doc.status(e.uid).is_some_and(|s| s.is_ok()), "{name}");
        let FeatureDef::ConstructionPlane(def) = &e.def else {
            panic!("{name}: {:?}", e.def)
        };
        match &def.definition {
            mitcad_model::features::construction::PlaneDefinition::Offset {
                plane: mitcad_model::GeomRef::Face { body, .. },
                ..
            } => assert_eq!(*body, on, "{name}: {:?}", def.definition),
            other => panic!("{name}: {other:?}"),
        }
        assert_eq!(
            def.links.contains_key(&on),
            linked,
            "{name}: {:?}",
            def.links
        );
    }
}

/// A sketch of a component on a construction plane of the root, and a
/// construction plane of the component offset from it, link the root's
/// plane (mitcad#5088; GitHub #1686's design, format 91: a component's
/// sketch on a plane the root keeps above another component's face). Each
/// is where the root's plane is, seen from the component.
#[test]
fn a_components_sketch_on_a_root_plane_links_the_plane() {
    let design = json!({"format": "solidcraft/91", "name": "Lid", "units": "mm", "params": [],
        "components": [{"id": 102, "name": "Lid"}],
        "occurrences": [{"id": 202, "component": 102, "name": "Lid:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, -3, 1]]}],
        "features": [
        {"id": 2, "name": "Plane1", "type": "construction_plane", "param_names": ["d1"],
         "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "5"}},
        {"id": 3, "name": "Sketch1", "type": "sketch", "component": 102,
         "plane": {"type": "construction", "feature": 2},
         "sketch": {"points": [{"id": "origin", "pos": [0, 0], "fixed": true},
                               {"id": "c1.center", "pos": [0, 0], "fixed": true}],
                    "curves": [{"id": "c1", "type": "circle", "c": 1, "r": 2.0}]}},
        {"id": 4, "name": "Plane2", "type": "construction_plane", "component": 102,
         "param_names": ["d2"],
         "plane": {"type": "offset", "base": {"type": "construction", "feature": 2},
                   "distance": "1"}}
    ]});
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "l.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let feature = |name: &str| {
        doc.features()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let root_plane = feature("Plane1").uid;
    for name in ["Sketch1", "Plane2"] {
        let entry = report
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no record of {name}"));
        assert_ne!(entry.outcome, Outcome::Failed, "{name}: {:?}", entry.notes);
        assert!(
            entry.notes.iter().any(|n| n == CROSS_DATUM_NOTE),
            "{name}: {:?}",
            entry.notes
        );
        let e = feature(name);
        assert!(doc.status(e.uid).is_some_and(|s| s.is_ok()), "{name}");
        match &e.def {
            FeatureDef::Sketch(d) => {
                let link = d.plane_link.as_ref().expect("the sketch links its plane");
                assert!(link.source.is_empty(), "{link:?}");
            }
            FeatureDef::ConstructionPlane(d) => {
                assert!(d.datum_links.contains_key(&root_plane), "{d:?}");
            }
            other => panic!("{name}: {other:?}"),
        }
    }
    // The root's plane at z 5 is at z 8 in the component, placed 3 lower.
    let sketch = feature("Sketch1").uid;
    let origin = doc
        .sketch_output(sketch)
        .expect("the sketch evaluates")
        .frame
        .origin;
    assert!((origin[2] - 8.0).abs() < 1e-6, "{origin:?}");
    match doc.datum(feature("Plane2").uid) {
        Some(mitcad_model::Datum::Plane(p)) => {
            assert!((-p.distance_to([0.0; 3]) - 9.0).abs() < 1e-6, "{p:?}");
        }
        other => panic!("Plane2: {other:?}"),
    }
}
