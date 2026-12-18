// SPDX-License-Identifier: MIT
//! Faces coloured on their own as a slicer's multi-filament painting
//! (mitcad#4348), with the mock kernel: a mesh body painted by Print
//! Regions (blue from z 7 up, a red band from z 3 to 6, the rest in the
//! body's own colour), with a material, exports to the Bambu Studio
//! family's projects and PrusaSlicer's as one part on three filament slots:
//! the body's, then a slot of the material in each face colour, each
//! painted triangle carrying the slicer's paint code of its colour's slot
//! (`paint_color`, `slic3rpe:mmu_segmentation`) beside its core colour.
//! Without a material the export stays geometry only and says how to make
//! it a print project; Cura and a plain 3MF get no painting.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::print_files_tests::command;
use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::print_files::PAINTED_GEOMETRY_ONLY;
use mitcad_model::testing::{MockKernel, MockShape};

const BLUE: [f64; 3] = [0.16, 0.36, 0.86];
const RED: [f64; 3] = [0.86, 0.16, 0.16];

/// `#RRGGBB` of an sRGB colour, as the files write it.
fn hex(color: [f64; 3]) -> String {
    let [r, g, b] = color.map(|c| (c * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A scanned mesh body (F1.b0) painted by Print Regions (F2.b0, the scan
/// hidden): blue from z 7 to 10, red from z 3 to 6; with `material`, PLA
/// on the painted body.
fn painted(material: bool) -> Document<MockKernel> {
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
    command(
        &mut doc,
        json!({"cmd": "add_feature", "name": "colours", "def": {
            "type": "print_regions",
            "body": mesh.to_string(),
            "split": false,
            "regions": [
                {"color": BLUE, "picks": [{"height": {"from": 7.0, "to": 10.0}}]},
                {"color": RED, "picks": [{"height": {"from": 3.0, "to": 6.0}}]},
            ],
        }}),
    );
    if material {
        command(
            &mut doc,
            json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "pla"}),
        );
    }
    doc
}

/// Exports the painted body (as the reporter's export names it) for a
/// slicer: the answer and the file.
fn export_painted(doc: &mut Document<MockKernel>, name: &str, dialect: &str) -> (Value, Vec<u8>) {
    let dir = mitcad_model::testing::unique_temp_dir("painted-export");
    let path = dir.join(name).to_str().unwrap().to_owned();
    let result = command(
        doc,
        json!({"cmd": "export", "path": path, "bodies": ["F2.b0"], "dialect": dialect}),
    );
    (result, std::fs::read(&path).unwrap())
}

/// The model part's XML of a 3MF file.
fn model_xml(data: &[u8]) -> String {
    let archive = mitcad_zip::Archive::new(data.to_vec()).unwrap();
    String::from_utf8(archive.read_by_name("3D/3dmodel.model").unwrap()).unwrap()
}

/// Each triangle's value of `attribute` in the model's XML, in order (one
/// triangle per line as the writer writes them).
fn triangle_attribute(xml: &str, attribute: &str) -> Vec<Option<String>> {
    let key = format!(" {attribute}=\"");
    xml.lines()
        .filter(|line| line.trim_start().starts_with("<triangle "))
        .map(|line| {
            let start = line.find(&key)? + key.len();
            let end = line[start..].find('"')?;
            Some(line[start..start + end].to_owned())
        })
        .collect()
}

/// Each triangle's core colour of the file read back (`#RRGGBB`, None for
/// the part's own), and the part's count.
fn triangle_colours(data: &[u8]) -> Vec<Option<String>> {
    let model = mitcad_3mf::read(data).expect("MitCad's 3MF reader reads the file");
    assert_eq!(model.parts.len(), 1, "one painted part");
    let part = &model.parts[0];
    assert!(!part.mesh.triangle_colors.is_empty(), "core colours kept");
    part.mesh
        .triangle_colors
        .iter()
        .map(|c| c.map(hex))
        .collect()
}

/// Checks a painted project's triangles: every triangle in a colour of its
/// own carries the paint code of the slot whose `filament_colour` is that
/// colour, every other one none; both colours are painted.
fn check_painting(data: &[u8], attribute: &str, colours: &[String]) {
    let xml = model_xml(data);
    let codes = triangle_attribute(&xml, attribute);
    let core = triangle_colours(data);
    assert_eq!(codes.len(), core.len(), "{xml}");
    let mut painted: BTreeSet<usize> = BTreeSet::new();
    for (code, colour) in codes.iter().zip(&core) {
        match colour {
            Some(colour) => {
                let code = code.as_deref().unwrap_or_else(|| panic!("{colour}: {xml}"));
                let state = usize::from(
                    mitcad_3mf::paint::whole_triangle_state(code).expect("a whole triangle's code"),
                );
                assert!(state >= 2, "{code}");
                assert!(
                    colours[state - 1].eq_ignore_ascii_case(colour),
                    "slot {state} is {}, the triangle {colour}",
                    colours[state - 1]
                );
                painted.insert(state);
            }
            None => assert_eq!(code, &None, "a triangle in the body's own colour"),
        }
    }
    assert_eq!(painted, BTreeSet::from([2, 3]));
    // MitCad's reader reads the painting back as written (mitcad#4406).
    let model = mitcad_3mf::read(data).unwrap();
    let paint = model.parts[0]
        .mesh
        .triangle_paint
        .iter()
        .find(|p| p.attribute == attribute)
        .expect("the painting read back");
    let read_back: Vec<Option<String>> = paint
        .values
        .iter()
        .map(|v| (!v.is_empty()).then(|| v.clone()))
        .collect();
    assert_eq!(read_back, codes);
}

/// The three slots' colours: the body's, then blue and red in some order.
fn check_colours(colours: &[String]) {
    assert_eq!(colours.len(), 3, "{colours:?}");
    let painted: BTreeSet<String> = colours[1..].iter().map(|c| c.to_uppercase()).collect();
    assert_eq!(painted, BTreeSet::from([hex(BLUE), hex(RED)]));
    assert!(!painted.contains(&colours[0].to_uppercase()), "{colours:?}");
}

#[test]
fn painted_faces_print_in_filaments_of_their_own_in_the_bambu_family() {
    for dialect in ["bambu_studio", "orcaslicer", "qidi_studio"] {
        let mut doc = painted(true);
        let (result, data) = export_painted(&mut doc, &format!("{dialect}.3mf"), dialect);
        assert_eq!(result["delivery"], "project", "{dialect}: {result}");
        assert_eq!(result["filaments"], json!([1, 2, 3]), "{dialect}: {result}");
        assert_eq!(result["printed"][0]["painted"], json!([2, 3]), "{result}");
        let package = mitcad_3mf::read_package(&data).unwrap();
        let settings: Map<String, Value> =
            serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap())
                .unwrap();
        let colours: Vec<String> = settings["filament_colour"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().to_owned())
            .collect();
        check_colours(&colours);
        // Each slot a filament of the body's material.
        assert_eq!(
            settings["filament_type"],
            json!(["PLA", "PLA", "PLA"]),
            "{dialect}"
        );
        check_painting(&data, "paint_color", &colours);
        // The part stays on the body's slot.
        let model = std::str::from_utf8(package.file("Metadata/model_settings.config").unwrap())
            .unwrap()
            .to_owned();
        assert!(
            model.contains("<metadata key=\"extruder\" value=\"1\"/>"),
            "{model}"
        );
        assert!(!model.contains("<metadata key=\"extruder\" value=\"2\"/>"));
    }
}

#[test]
fn painted_faces_are_prusaslicer_s_mmu_painting() {
    let mut doc = painted(true);
    let (result, data) = export_painted(&mut doc, "prusa.3mf", "prusaslicer");
    assert_eq!(result["delivery"], "project", "{result}");
    assert_eq!(result["filaments"], json!([1, 2, 3]), "{result}");
    let package = mitcad_3mf::read_package(&data).unwrap();
    let config = std::str::from_utf8(package.file("Metadata/Slic3r_PE.config").unwrap())
        .unwrap()
        .to_owned();
    let line = config
        .lines()
        .find(|l| l.starts_with("; filament_colour = "))
        .unwrap_or_else(|| panic!("{config}"));
    let colours: Vec<String> = line["; filament_colour = ".len()..]
        .split(';')
        .map(|c| c.trim().trim_matches('"').to_owned())
        .collect();
    check_colours(&colours);
    assert!(
        config.contains("; filament_type = PLA;PLA;PLA\n"),
        "{config}"
    );
    let xml = model_xml(&data);
    assert!(
        xml.contains("xmlns:slic3rpe=\"http://schemas.slic3r.org/3mf/2017/06\""),
        "{xml}"
    );
    check_painting(&data, "slic3rpe:mmu_segmentation", &colours);
}

#[test]
fn a_painted_body_without_a_material_is_geometry_only_and_told_so() {
    let mut doc = painted(false);
    for dialect in ["bambu_studio", "prusaslicer"] {
        let (result, data) = export_painted(&mut doc, &format!("{dialect}-plain.3mf"), dialect);
        assert_eq!(result["delivery"], "geometry", "{result}");
        assert_eq!(result["filaments"], json!([1]), "{result}");
        assert!(
            result["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w == PAINTED_GEOMETRY_ONLY),
            "{result}"
        );
        assert_eq!(result["printed"][0].get("painted"), None);
        let xml = model_xml(&data);
        assert!(!xml.contains("paint_color"), "{xml}");
        assert!(!xml.contains("mmu_segmentation"), "{xml}");
        // The core colours as before.
        triangle_colours(&data);
    }
}

#[test]
fn cura_and_plain_3mf_get_no_painting() {
    let mut doc = painted(true);
    let (result, data) = export_painted(&mut doc, "cura.3mf", "cura");
    assert_eq!(result["filaments"], json!([1]), "{result}");
    assert_eq!(result["printed"][0].get("painted"), None);
    let xml = model_xml(&data);
    assert!(!xml.contains("paint_color") && !xml.contains("mmu_segmentation"));
    triangle_colours(&data);

    let dir = mitcad_model::testing::unique_temp_dir("painted-plain");
    let path = dir.join("plain.3mf").to_str().unwrap().to_owned();
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": path, "bodies": ["F2.b0"]}),
    );
    assert_eq!(result.get("filaments"), None, "{result}");
    let data = std::fs::read(&path).unwrap();
    let xml = model_xml(&data);
    assert!(!xml.contains("paint_color") && !xml.contains("mmu_segmentation"));
    triangle_colours(&data);
}
