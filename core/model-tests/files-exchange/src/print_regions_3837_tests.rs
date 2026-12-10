// SPDX-License-Identifier: MIT
//! Print Regions' colours in the exports (mitcad#3837), with the mock
//! kernel: an imported mesh body (the mock's 10 mm box) painted with a red
//! band between two heights is written to a 3MF file with red on the
//! triangles of the band's face and the rest in the body's colour, and the
//! file read back brings the red in as a face appearance; an OBJ file gets
//! the band's face colour beside the body's, and a split's pieces are
//! written each in its own colour. A body without regions writes as before.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{
    BaseInput, ExportFormat, ExportOptions, ExportPlacement, FaceColor, ImportBody,
    ImportStructure, ImportedFile, ReadOptions,
};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::topo::{FaceName, RoleKey};
use mitcad_model_api::DocumentApi;

const RED: [f64; 3] = [1.0, 0.0, 0.0];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

fn bytes(color: [f64; 3]) -> [u8; 3] {
    color.map(|c| (c * 255.0).round() as u8)
}

/// A design of one imported mesh body, F1.b0.
fn scan() -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(MockKernel::default());
    let imported = doc
        .add_base_feature(BaseInput {
            name: Some("scan".to_owned()),
            ..BaseInput::new(vec![ImportBody {
                name: Some("Scan".to_owned()),
                color: None,
                shape: MockShape::imported("mesh", 1),
                face_colors: Vec::new(),
            }])
        })
        .unwrap();
    let mesh = imported.bodies[0].uid;
    (doc, mesh)
}

/// Print Regions of the scan: a red band from z 3 to z 7; the feature F2.
fn painted(split: bool) -> (Document<MockKernel>, BodyUid, FeatureUid) {
    let (mut doc, mesh) = scan();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "print_regions",
            "body": mesh.to_string(),
            "split": split,
            "regions": [{"color": RED, "picks": [{"height": {"from": 3.0, "to": 7.0}}]}],
        }}),
    )
    .unwrap();
    let feature = FeatureUid(2);
    assert!(doc.feature(feature).is_some());
    (doc, mesh, feature)
}

/// The visible bodies written: the scan a Print Regions was made of is
/// hidden.
fn export(doc: &Document<MockKernel>, path: &str, format: ExportFormat) {
    doc.export_bodies(
        path,
        &[],
        &ExportOptions::new(format),
        &BTreeMap::new(),
        &ExportPlacement {
            visible: true,
            ..ExportPlacement::default()
        },
    )
    .unwrap();
}

#[test]
fn a_band_s_color_is_written_on_its_triangles_and_read_back_from_3mf() {
    let (doc, _, feature) = painted(false);
    let dir = mitcad_model::testing::unique_temp_dir("print-regions-3mf");
    let path = dir.join("band.3mf").to_str().unwrap().to_owned();
    export(&doc, &path, ExportFormat::ThreeMf);
    let model = mitcad_3mf::read(&std::fs::read(&path).unwrap()).unwrap();
    // The colored body alone: the scan it was made from is hidden.
    assert_eq!(model.parts.len(), 1);
    let part = &model.parts[0];
    let red = part
        .mesh
        .triangle_colors
        .iter()
        .filter(|c| c.map(bytes) == Some(bytes(RED)))
        .count();
    assert!(red > 0 && red < part.mesh.triangles.len());
    assert!(part.color.is_some_and(|c| bytes(c) != bytes(RED)));
    // Read back: the red triangles a face of their own, in a red
    // appearance. 3MF files are read by the model, through the import
    // that knows their structure (the kernel's read knows no 3MF).
    let mut again = Document::new(MockKernel::default());
    let imported = again
        .import_file_structured(&path, &ReadOptions::default(), None, ImportStructure::Base)
        .unwrap();
    let ImportedFile::Base(imported) = imported else {
        panic!("one base feature of one body");
    };
    let body = BodyUid::new(imported.feature.uid, 0);
    let looks: Vec<[u8; 3]> = again
        .face_appearances(body)
        .iter()
        .filter_map(|f| again.appearance(&f.appearance))
        .map(|a| bytes(a.display_color()))
        .collect();
    assert_eq!(looks, [bytes(RED)], "{feature}");
}

#[test]
fn obj_writes_the_band_s_face_in_its_color() {
    let (doc, _, feature) = painted(false);
    export(&doc, "/out/band.obj", ExportFormat::Obj);
    let faces = doc.kernel().written_face_colors.borrow().last().cloned();
    assert_eq!(
        faces,
        Some(vec![vec![FaceColor {
            face: 1,
            color: RED
        }]])
    );
    let written = doc.kernel().written.borrow().last().cloned().unwrap();
    assert_eq!(written.2.len(), 1);
    // Face 1 of the written body is the band's.
    let band = FaceName::new(feature, "import", Some(RoleKey::Index(1))).to_string();
    let painted = doc.face_appearances(BodyUid::new(feature, 0));
    assert_eq!(painted.len(), 1);
    assert_eq!(painted[0].face, band);
    // The OBJ file read back as the kernel's reader gives it: the band a
    // face in red, a red face appearance on the body.
    let mut again = Document::new(MockKernel::default());
    again.kernel().files.borrow_mut().insert(
        "/models/band.obj".to_owned(),
        vec![ImportBody {
            name: Some("Band".to_owned()),
            color: Some([0.8, 0.8, 0.8]),
            shape: MockShape::imported("mesh", 2),
            face_colors: vec![FaceColor {
                face: 1,
                color: RED,
            }],
        }],
    );
    let imported = again
        .import_file("/models/band.obj", &ReadOptions::default(), None)
        .unwrap();
    let body = BodyUid::new(imported.feature.uid, 0);
    let looks: Vec<[u8; 3]> = again
        .face_appearances(body)
        .iter()
        .filter_map(|f| again.appearance(&f.appearance))
        .map(|a| bytes(a.display_color()))
        .collect();
    assert_eq!(looks, [bytes(RED)]);
}

#[test]
fn split_pieces_are_written_each_in_its_color() {
    let (doc, _, feature) = painted(true);
    export(&doc, "/out/pieces.obj", ExportFormat::Obj);
    let (_, _, bodies) = doc.kernel().written.borrow().last().cloned().unwrap();
    assert_eq!(bodies.len(), 3, "{bodies:?}");
    // The band's piece red, the pieces above and below it not.
    let reds = bodies
        .iter()
        .filter(|(_, c)| c.map(bytes) == Some(bytes(RED)))
        .count();
    assert_eq!(reds, 1, "{bodies:?} of {feature}");
    let faces = doc.kernel().written_face_colors.borrow().last().cloned();
    assert_eq!(faces, Some(vec![Vec::new(); 3]));
}

#[test]
fn a_body_without_regions_writes_one_color_as_before() {
    let (doc, _) = scan();
    export(&doc, "/out/scan.obj", ExportFormat::Obj);
    let faces = doc.kernel().written_face_colors.borrow().last().cloned();
    assert_eq!(faces, Some(vec![Vec::new()]));
    let dir = mitcad_model::testing::unique_temp_dir("print-regions-plain-3mf");
    let path = dir.join("scan.3mf").to_str().unwrap().to_owned();
    export(&doc, &path, ExportFormat::ThreeMf);
    let model = mitcad_3mf::read(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(model.parts.len(), 1);
    assert!(model.parts[0].mesh.triangle_colors.is_empty());
}
