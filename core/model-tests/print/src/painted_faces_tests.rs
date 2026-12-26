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
//!
//! Faces with filament materials of their own (mitcad#5758): two blocks,
//! the main one Galaxy with faces in the looks and materials of four other
//! presets and the separate one Translucent, saved and opened again,
//! export each preset once with its own values, the yellow faces on the
//! separate body's slot; two faces of one colour in two materials, and a
//! face in the body's colour in another material, are filaments of their
//! own; a face with an appearance only prints in the body's material. The
//! model commands set, list, clear and undo the faces' materials.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::print_files_tests::command;
use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::print_files::PAINTED_GEOMETRY_ONLY;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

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

/// The filament presets a painted part must print with (mitcad#5758): the
/// part (its index in the file), each slot's preset (the project's
/// `filament_settings_id`, slot 1 first) and each of the part's triangles'
/// preset: the preset its painted slot has, None for a triangle left on
/// the part's own filament.
struct Presets<'a> {
    part: usize,
    slots: &'a [String],
    triangles: &'a [Option<&'a str>],
}

/// Each triangle's core colour of part `part` of a file read back
/// (`#RRGGBB`, None for the part's own).
fn part_colours(model: &mitcad_3mf::Model, part: usize) -> Vec<Option<String>> {
    let part = &model.parts[part];
    assert!(!part.mesh.triangle_colors.is_empty(), "core colours kept");
    part.mesh
        .triangle_colors
        .iter()
        .map(|c| c.map(hex))
        .collect()
}

/// Checks a painted project's triangles: every triangle in a colour of its
/// own carries the paint code of the slot whose `filament_colour` is that
/// colour, every other one none; the slots painted are `painted`. With
/// `presets`, that part's triangles (else the one part's), each painted
/// one's slot the preset it must print with (mitcad#5758: a face's own
/// filament material, also beside another face of the same colour in
/// another material, or in the body's colour).
fn check_painting(
    data: &[u8],
    attribute: &str,
    colours: &[String],
    painted_slots: &[usize],
    presets: Option<&Presets<'_>>,
) {
    let xml = model_xml(data);
    let model = mitcad_3mf::read(data).expect("MitCad's 3MF reader reads the file");
    let part = presets.map_or(0, |p| p.part);
    let core = match presets {
        Some(_) => part_colours(&model, part),
        None => triangle_colours(data),
    };
    // The part's triangles in the model's XML, after the parts before it.
    let before: usize = model.parts[..part]
        .iter()
        .map(|p| p.mesh.triangles.len())
        .sum();
    let codes: Vec<Option<String>> = triangle_attribute(&xml, attribute)
        .into_iter()
        .skip(before)
        .take(core.len())
        .collect();
    assert_eq!(codes.len(), core.len(), "{xml}");
    if let Some(presets) = presets {
        assert_eq!(presets.triangles.len(), core.len(), "{xml}");
    }
    let mut painted: BTreeSet<usize> = BTreeSet::new();
    for (t, (code, colour)) in codes.iter().zip(&core).enumerate() {
        let preset = presets.and_then(|p| p.triangles[t]);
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
                if let Some(presets) = presets {
                    let preset = preset.unwrap_or_else(|| panic!("triangle {t} is painted"));
                    assert_eq!(
                        presets.slots[state - 1],
                        preset,
                        "triangle {t} ({colour}) prints with slot {state}"
                    );
                }
                painted.insert(state);
            }
            None => {
                assert_eq!(code, &None, "a triangle in the body's own colour");
                assert_eq!(preset, None, "triangle {t} is left on the part's filament");
            }
        }
    }
    assert_eq!(
        painted,
        painted_slots.iter().copied().collect::<BTreeSet<usize>>()
    );
    // MitCad's reader reads the painting back as written (mitcad#4406).
    let paint = model.parts[part]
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
        check_painting(&data, "paint_color", &colours, &[2, 3], None);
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
    check_painting(&data, "slic3rpe:mmu_segmentation", &colours, &[2, 3], None);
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

// Faces in filament materials of their own (mitcad#5758): a main body of
// one filament preset with faces given the looks of four others and those
// presets as their filament materials, beside a separate body of one of
// them, prints each preset once with its own values, and the faces of the
// separate body's colour print on that body's slot.

/// The five filament presets of the design: (material id, preset name,
/// nozzle temperature, appearance id, colour bytes).
const PRESETS: [(&str, &str, u32, &str, [u8; 3]); 5] = [
    (
        "galaxy",
        "Galaxy PLA",
        220,
        "galaxy_look",
        [0x2E, 0x2A, 0x4F],
    ),
    ("matte", "Matte PLA", 212, "matte_look", [0xC8, 0x10, 0x2E]),
    ("basic", "Basic PLA", 218, "basic_look", [0x00, 0xAE, 0x42]),
    ("silk", "Silk+ PLA", 226, "silk_look", [0xD4, 0xAF, 0x37]),
    (
        "translucent",
        "Translucent PLA",
        208,
        "yellow_look",
        [0xF5, 0xDB, 0xAB],
    ),
];

/// A preset's entry of [`PRESETS`] by material id.
fn preset(id: &str) -> (&'static str, &'static str, u32, &'static str, [u8; 3]) {
    *PRESETS.iter().find(|p| p.0 == id).unwrap()
}

/// `#RRGGBB` of colour bytes.
fn hex_bytes([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// The face `i` of the main body (F1.b0): the mock kernel meshes it as
/// the triangles 2i and 2i + 1.
fn main_face(i: u32) -> String {
    mitcad_model::topo::FaceName::new(
        mitcad_model::ids::FeatureUid(1),
        "import",
        Some(mitcad_model::topo::RoleKey::Index(i)),
    )
    .to_string()
}

/// Two blocks of six faces (F1.b0 the main body, F1.b1 a separate one),
/// an appearance and a material for each preset of [`PRESETS`] (the
/// material that preset in its colour, with its name as the Bambu
/// family's preset and its nozzle temperature), the main body Galaxy in
/// its look and the separate one Translucent (yellow).
fn presets_design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let block = |name: &str| ImportBody {
        name: Some(name.to_owned()),
        color: None,
        shape: MockShape::imported("block", 6),
        face_colors: Vec::new(),
    };
    doc.add_base_feature(BaseInput {
        name: Some("blocks".to_owned()),
        ..BaseInput::new(vec![block("Main"), block("Insert")])
    })
    .unwrap();
    for (id, name, temperature, look, bytes) in PRESETS {
        let color = bytes.map(|c| f64::from(c) / 255.0);
        command(
            &mut doc,
            json!({"cmd": "create_appearance", "id": look, "name": name, "base_color": color}),
        );
        command(
            &mut doc,
            json!({"cmd": "create_material", "id": id, "name": name, "based_on": "pla",
                   "appearance": look,
                   "filament": {"temperature": temperature,
                                "filament_settings_id": {"bambu_studio": name}}}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "galaxy"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "galaxy_look"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b1", "material": "translucent"}),
    );
    doc
}

/// Gives face `i` of the main body an appearance and, with `material`, a
/// filament material of its own.
fn paint_face(doc: &mut Document<MockKernel>, i: u32, look: &str, material: Option<&str>) {
    let mut cmd = json!({"cmd": "set_face_appearance", "uid": "F1.b0",
                         "faces": [main_face(i)], "appearance": look});
    if let Some(material) = material {
        cmd["filament_material"] = json!(material);
    }
    command(doc, cmd);
}

/// The project's filament settings of a Bambu Studio export of `bodies`:
/// the answer, the file and its `project_settings.config`.
fn export_presets(
    doc: &mut Document<MockKernel>,
    name: &str,
    bodies: &[&str],
) -> (Value, Vec<u8>, Map<String, Value>) {
    let dir = mitcad_model::testing::unique_temp_dir("painted-presets");
    let path = dir.join(name).to_str().unwrap().to_owned();
    let result = command(
        doc,
        json!({"cmd": "export", "path": path, "bodies": bodies, "dialect": "bambu_studio"}),
    );
    let data = std::fs::read(&path).unwrap();
    let package = mitcad_3mf::read_package(&data).unwrap();
    let settings: Map<String, Value> =
        serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap()).unwrap();
    (result, data, settings)
}

/// A per-slot list of the project's settings as texts.
fn slot_texts(settings: &Map<String, Value>, key: &str) -> Vec<String> {
    settings[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key}: {settings:?}"))
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

/// Checks that each slot of the project is its expected preset (by
/// material id): its preset name, its nozzle temperature and its colour
/// (`colours`, by colour bytes); returns the preset names.
fn check_slots(
    settings: &Map<String, Value>,
    materials: &[&str],
    colours: &[[u8; 3]],
) -> Vec<String> {
    let names = slot_texts(settings, "filament_settings_id");
    let expected: Vec<&str> = materials.iter().map(|m| preset(m).1).collect();
    assert_eq!(names, expected, "{settings:?}");
    let temperatures = slot_texts(settings, "nozzle_temperature");
    let expected: Vec<String> = materials.iter().map(|m| preset(m).2.to_string()).collect();
    assert_eq!(temperatures, expected, "each slot its own preset's values");
    let written: Vec<String> = slot_texts(settings, "filament_colour")
        .into_iter()
        .map(|c| c.to_uppercase())
        .collect();
    let expected: Vec<String> = colours.iter().map(|c| hex_bytes(*c)).collect();
    assert_eq!(written, expected);
    names
}

#[test]
fn faces_print_in_their_own_filament_presets_after_a_reopen() {
    // The reported case: Galaxy on the main body, Translucent on a
    // separate body, and faces of the main body in the looks and presets
    // of Matte, Basic, Silk+ and the separate body's Translucent yellow.
    let mut doc = presets_design();
    paint_face(&mut doc, 1, "matte_look", Some("matte"));
    paint_face(&mut doc, 2, "basic_look", Some("basic"));
    paint_face(&mut doc, 3, "silk_look", Some("silk"));
    paint_face(&mut doc, 4, "yellow_look", Some("translucent"));
    // Saved and opened again: the faces' materials are the design's.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["bodies"][0]["face_materials"],
        json!({
            main_face(1): "matte", main_face(2): "basic",
            main_face(3): "silk", main_face(4): "translucent",
        }),
        "{saved}"
    );
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(doc.to_json(), saved);
    command(&mut doc, json!({"cmd": "recompute"}));

    let (result, data, settings) = export_presets(&mut doc, "presets.3mf", &["F1.b0", "F1.b1"]);
    assert_eq!(result["delivery"], "project", "{result}");
    // Five slots, each preset once: the bodies' own, then the faces'
    // presets the bodies do not print with; the yellow faces share the
    // separate body's Translucent slot.
    assert_eq!(result["filaments"], json!([1, 2, 3, 4, 5]), "{result}");
    assert_eq!(
        result["printed"][0]["painted"],
        json!([3, 4, 5, 2]),
        "{result}"
    );
    let order = ["galaxy", "translucent", "matte", "basic", "silk"];
    let colours: Vec<[u8; 3]> = order.iter().map(|m| preset(m).4).collect();
    let names = check_slots(&settings, &order, &colours);
    let unique: BTreeSet<&String> = names.iter().collect();
    assert_eq!(unique.len(), 5, "{names:?}");
    let triangles = [
        None,
        None,
        Some("Matte PLA"),
        Some("Matte PLA"),
        Some("Basic PLA"),
        Some("Basic PLA"),
        Some("Silk+ PLA"),
        Some("Silk+ PLA"),
        Some("Translucent PLA"),
        Some("Translucent PLA"),
        None,
        None,
    ];
    let colour_texts: Vec<String> = colours.iter().map(|c| hex_bytes(*c)).collect();
    check_painting(
        &data,
        "paint_color",
        &colour_texts,
        &[2, 3, 4, 5],
        Some(&Presets {
            part: 0,
            slots: &names,
            triangles: &triangles,
        }),
    );
}

#[test]
fn faces_of_one_colour_in_different_materials_are_different_filaments() {
    // On the main body alone: two yellow faces, one Translucent and one
    // Basic; a face in the body's own colour (its own look) in Matte; a
    // yellow face with an appearance only, which prints in the body's
    // Galaxy in yellow.
    let mut doc = presets_design();
    paint_face(&mut doc, 1, "yellow_look", Some("translucent"));
    paint_face(&mut doc, 2, "yellow_look", Some("basic"));
    paint_face(&mut doc, 3, "galaxy_look", Some("matte"));
    paint_face(&mut doc, 4, "yellow_look", None);
    let (result, data, settings) = export_presets(&mut doc, "same-colour.3mf", &["F1.b0"]);
    assert_eq!(result["delivery"], "project", "{result}");
    assert_eq!(result["filaments"], json!([1, 2, 3, 4, 5]), "{result}");
    let yellow = preset("translucent").4;
    let galaxy = preset("galaxy").4;
    let names = check_slots(
        &settings,
        &["galaxy", "translucent", "basic", "matte", "galaxy"],
        &[galaxy, yellow, yellow, galaxy, yellow],
    );
    let triangles = [
        None,
        None,
        Some("Translucent PLA"),
        Some("Translucent PLA"),
        Some("Basic PLA"),
        Some("Basic PLA"),
        Some("Matte PLA"),
        Some("Matte PLA"),
        Some("Galaxy PLA"),
        Some("Galaxy PLA"),
        None,
        None,
    ];
    let colour_texts: Vec<String> = [galaxy, yellow, yellow, galaxy, yellow]
        .iter()
        .map(|c| hex_bytes(*c))
        .collect();
    check_painting(
        &data,
        "paint_color",
        &colour_texts,
        &[2, 3, 4, 5],
        Some(&Presets {
            part: 0,
            slots: &names,
            triangles: &triangles,
        }),
    );
}

#[test]
fn appearance_only_faces_print_as_before() {
    // Without filament materials the faces print in the body's material
    // in their colours, and a face in the body's colour adds no slot.
    let mut doc = presets_design();
    paint_face(&mut doc, 1, "matte_look", None);
    paint_face(&mut doc, 2, "galaxy_look", None);
    let (result, data, settings) = export_presets(&mut doc, "looks.3mf", &["F1.b0"]);
    assert_eq!(result["filaments"], json!([1, 2]), "{result}");
    let names = check_slots(
        &settings,
        &["galaxy", "galaxy"],
        &[preset("galaxy").4, preset("matte").4],
    );
    let xml = model_xml(&data);
    let codes = triangle_attribute(&xml, "paint_color");
    let painted: Vec<bool> = codes.iter().map(Option::is_some).collect();
    assert_eq!(
        painted,
        [
            false, false, true, true, false, false, false, false, false, false, false, false
        ],
        "{names:?}"
    );
}

/// The main body's face appearances as the `bodies` query lists them.
fn listed_faces(doc: &Document<MockKernel>) -> Value {
    let bodies: Value =
        serde_json::from_str(&doc.query(&json!({"query": "bodies"}).to_string()).unwrap()).unwrap();
    bodies
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == "F1.b0")
        .and_then(|b| b.get("face_appearances").cloned())
        .unwrap_or(Value::Null)
}

/// The error of a command that is refused.
fn refused(doc: &mut Document<MockKernel>, cmd: Value) -> String {
    match doc.command(&cmd.to_string()) {
        Ok(result) => panic!("{cmd} was carried out: {result}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn face_filament_materials_are_set_listed_cleared_and_undone() {
    let mut doc = presets_design();
    let face = main_face(1);
    paint_face(&mut doc, 1, "yellow_look", Some("translucent"));
    assert_eq!(
        listed_faces(&doc),
        json!([{"face": face, "appearance": "yellow_look", "faces": [face],
                "filament_material": "translucent"}])
    );
    // Undo takes the appearance and the material back as one step; redo
    // brings both.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(listed_faces(&doc), Value::Null);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(listed_faces(&doc)[0]["filament_material"], "translucent");
    // Another appearance without the field keeps the material.
    paint_face(&mut doc, 1, "matte_look", None);
    assert_eq!(listed_faces(&doc)[0]["appearance"], "matte_look");
    assert_eq!(listed_faces(&doc)[0]["filament_material"], "translucent");
    // null takes the material away and keeps the appearance.
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F1.b0", "faces": [face],
               "appearance": "matte_look", "filament_material": null}),
    );
    assert_eq!(
        listed_faces(&doc),
        json!([{"face": face, "appearance": "matte_look", "faces": [face]}])
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(listed_faces(&doc)[0]["filament_material"], "translucent");
    // The appearance taken away takes the material with it.
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F1.b0", "faces": [face], "appearance": null}),
    );
    assert_eq!(listed_faces(&doc), Value::Null);
    assert!(!doc.to_json().contains("face_materials"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(listed_faces(&doc)[0]["filament_material"], "translucent");
    // So does clearing every face appearance of the body.
    command(
        &mut doc,
        json!({"cmd": "clear_face_appearances", "uid": "F1.b0"}),
    );
    assert_eq!(listed_faces(&doc), Value::Null);
    assert!(!doc.to_json().contains("face_materials"));
    command(&mut doc, json!({"cmd": "undo"}));
    // A material without an appearance, an unknown one and one beside an
    // expression are refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F1.b0", "faces": [main_face(2)],
               "filament_material": "basic"}),
    );
    assert!(error.contains("appearance"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F1.b0", "faces": [main_face(2)],
               "appearance": "basic_look", "filament_material": "no_such_material"}),
    );
    assert!(error.contains("no material"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F1.b0", "faces": [main_face(2)],
               "expression": "'basic_look'", "filament_material": "basic"}),
    );
    assert!(error.contains("expression"), "{error}");
    // Deleting the material takes it from the face, which keeps its look.
    command(
        &mut doc,
        json!({"cmd": "delete_material", "id": "translucent"}),
    );
    assert_eq!(
        listed_faces(&doc),
        json!([{"face": face, "appearance": "matte_look", "faces": [face]}])
    );
    // A design file naming an unknown material for a face is refused.
    command(&mut doc, json!({"cmd": "undo"}));
    let saved = doc.to_json();
    let mut file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["bodies"][0]["face_materials"],
        json!({face.clone(): "translucent"}),
        "{saved}"
    );
    file["bodies"][0]["face_materials"][face.as_str()] = json!("nowhere");
    let broken = file.to_string();
    let Err(error) = Document::from_json(&broken, MockKernel::default()) else {
        panic!("an unknown face material was read");
    };
    assert!(error.to_string().contains("face_materials"), "{error}");
}

#[test]
fn faces_of_one_colour_in_different_alphas_are_different_filaments() {
    // The main body in Translucent yellow kept with an alpha of 80
    // (mitcad#6675), faces in the same colour with 40, without one and with
    // the body's own.
    let mut doc = presets_design();
    let yellow = preset("translucent").4;
    let color = yellow.map(|c| f64::from(c) / 255.0);
    for (look, opacity, rgba) in [
        ("half", 128, true),
        ("quarter", 64, true),
        ("solid", 255, false),
    ] {
        command(
            &mut doc,
            json!({"cmd": "create_appearance", "id": look, "name": look, "base_color": color,
                   "opacity": f64::from(opacity) / 255.0, "filament_rgba": rgba}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "half"}),
    );
    paint_face(&mut doc, 1, "quarter", None);
    paint_face(&mut doc, 2, "solid", None);
    paint_face(&mut doc, 3, "half", None);
    paint_face(&mut doc, 4, "matte_look", None);
    let (result, data, settings) = export_presets(&mut doc, "alphas.3mf", &["F1.b0"]);
    assert_eq!(result["filaments"], json!([1, 2, 3, 4]), "{result}");
    assert_eq!(
        slot_texts(&settings, "filament_colour"),
        ["#F5DBAB80", "#F5DBAB40", "#F5DBAB", "#C8102E"]
    );
    let states: Vec<Option<usize>> = triangle_attribute(&model_xml(&data), "paint_color")
        .iter()
        .map(|code| {
            code.as_deref()
                .map(|c| usize::from(mitcad_3mf::paint::whole_triangle_state(c).unwrap()))
        })
        .collect();
    let faces = [None, Some(2), Some(3), None, Some(4), None];
    let expected: Vec<Option<usize>> = faces.iter().flat_map(|s| [*s, *s]).collect();
    assert_eq!(states, expected);
    // The triangles' core colours stay RGB.
    let model = mitcad_3mf::read(&data).unwrap();
    let core = part_colours(&model, 0);
    assert_eq!(core[2], Some(hex_bytes(yellow)));
    assert_eq!(core[4], Some(hex_bytes(yellow)));
    assert_eq!(core[6], None, "the body's own colour and alpha");

    // PrusaSlicer's colours have no alpha: only the red face is painted.
    let dir = mitcad_model::testing::unique_temp_dir("painted-alphas");
    let path = dir.join("prusa.3mf").to_str().unwrap().to_owned();
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": path, "bodies": ["F1.b0"], "dialect": "prusaslicer"}),
    );
    assert_eq!(result["filaments"], json!([1, 2]), "{result}");
}
