// SPDX-License-Identifier: MIT
//! Filaments imported from an installed slicer's presets with their colour
//! and every other value they inherit (mitcad#1053), with the mock kernel
//! and a synthetic Bambu Studio data folder the tests write (never a real
//! slicer's): a user preset that inherits a system preset, which inherits
//! two more levels, the colour and the temperatures spread over them; a
//! user preset whose base is missing; presets with no `filament_colour`
//! anywhere, one with the family's `default_filament_colour`. Every
//! imported filament gets an appearance, the neutral one when no colour is
//! found, and the material's colour is its appearance's. A colour with an
//! alpha (`#RRGGBBAA`, a translucent filament) keeps it as the appearance's
//! opacity and is written back as it was, one without stays without, after
//! a reopen and by every export (mitcad#6675).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::print_files_tests::{command, design, design_of, export_to, project};
use mitcad_model::Document;
use mitcad_model::print_files::NEUTRAL_FILAMENT_COLOR;
use mitcad_model::print_library::{ItemData, ItemKind, Libraries, LibraryKind};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn write(path: &Path, value: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, value.to_string()).unwrap();
}

/// `#RRGGBB` as the sRGB components an appearance has.
fn rgb(hex: &str) -> [f64; 3] {
    let byte = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
    [byte(1), byte(3), byte(5)]
}

/// The test's folder and a Bambu Studio data folder in it. System presets
/// of a vendor Acme: `fdm_filament_common` (density, temperatures, a
/// plate temperature) ← `Acme PLA Basic @base` (type, colour `#FF8000`,
/// nozzle 220) ← `Acme PLA Basic @Acme X` (the plate 60), and `Acme PETG`
/// (no colour, an empty default colour). The user's: `My PLA` (inherits
/// the PLA, its own first layer), `My Lost PLA` (inherits a preset that is
/// not there), `My PETG` and `My Green PETG` (with a default colour).
fn slicer_folder(name: &str) -> (PathBuf, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_dir(&format!("colour-{name}"));
    let slicer = dir.join("BambuStudio");
    let system = slicer.join("system").join("Acme").join("filament");
    write(
        &system.join("fdm_filament_common.json"),
        &json!({"type": "filament", "name": "fdm_filament_common", "instantiation": "false",
                "filament_density": ["1.24"], "nozzle_temperature": ["200"],
                "nozzle_temperature_initial_layer": ["205"], "hot_plate_temp": ["55"]}),
    );
    write(
        &system.join("Acme PLA Basic @base.json"),
        &json!({"type": "filament", "name": "Acme PLA Basic @base", "instantiation": "false",
                "inherits": "fdm_filament_common", "filament_type": ["PLA"],
                "filament_colour": ["#FF8000"], "nozzle_temperature": ["220"]}),
    );
    write(
        &system.join("Acme PLA Basic @Acme X.json"),
        &json!({"type": "filament", "name": "Acme PLA Basic @Acme X", "instantiation": "true",
                "inherits": "Acme PLA Basic @base", "hot_plate_temp": ["60"]}),
    );
    write(
        &system.join("Acme PETG.json"),
        &json!({"type": "filament", "name": "Acme PETG", "instantiation": "true",
                "inherits": "fdm_filament_common", "filament_type": ["PETG"],
                "default_filament_colour": [""], "nozzle_temperature": ["240"]}),
    );
    let user = slicer.join("user").join("default").join("filament");
    write(
        &user.join("My PLA.json"),
        &json!({"name": "My PLA", "inherits": "Acme PLA Basic @Acme X", "from": "User",
                "nozzle_temperature_initial_layer": ["215"]}),
    );
    write(
        &user.join("My Lost PLA.json"),
        &json!({"name": "My Lost PLA", "inherits": "Gone PLA", "from": "User",
                "filament_type": ["PLA"], "nozzle_temperature": ["230"]}),
    );
    write(
        &user.join("My PETG.json"),
        &json!({"name": "My PETG", "inherits": "Acme PETG", "from": "User",
                "nozzle_temperature": ["245"]}),
    );
    write(
        &user.join("My Green PETG.json"),
        &json!({"name": "My Green PETG", "inherits": "Acme PETG", "from": "User",
                "default_filament_colour": ["#00AE42"]}),
    );
    (dir, slicer)
}

/// A user filament preset's file.
fn preset(slicer: &Path, name: &str) -> PathBuf {
    slicer
        .join("user")
        .join("default")
        .join("filament")
        .join(format!("{name}.json"))
}

/// `import_slicer_presets` of the user's filament presets `names`.
fn import(
    doc: &mut Document<MockKernel>,
    slicer: &Path,
    into: &str,
    project: &Path,
    names: &[&str],
    same_name: &str,
) -> Value {
    let presets: Vec<Value> = names
        .iter()
        .map(|n| json!({"path": preset(slicer, n), "same_name": same_name}))
        .collect();
    command(
        doc,
        json!({"cmd": "import_slicer_presets", "dialect": "bambu_studio", "folder": slicer,
               "into": into, "project": project, "presets": presets}),
    )
}

/// The design's material of an import's answer's `materials[index]`, and
/// its appearance's colour.
fn material_and_colour(
    doc: &Document<MockKernel>,
    result: &Value,
    index: usize,
) -> (mitcad_model::material::Material, [f64; 3]) {
    let id = result["materials"][index]["id"].as_str().unwrap();
    let material = doc.material(id).unwrap().clone();
    let look = material
        .appearance
        .as_deref()
        .unwrap_or_else(|| panic!("{id} has no appearance"));
    let colour = doc.appearance(look).unwrap().base_color;
    (material, colour)
}

fn log(result: &Value) -> Vec<String> {
    result["report"]["log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_user_preset_takes_its_colour_and_temperatures_from_the_presets_it_inherits() {
    let (dir, slicer) = slicer_folder("chain");
    let project = dir.join("project");
    let mut doc = Document::new(MockKernel::default());
    let result = import(
        &mut doc,
        &slicer,
        "design",
        &project,
        &["My PLA", "My Lost PLA"],
        "copy",
    );
    assert_eq!(result["materials"][0]["name"], "My PLA");
    let (pla, colour) = material_and_colour(&doc, &result, 0);
    // Every value of the chain, the nearest winning.
    assert_eq!(
        pla.filament["temperature"], 220.0,
        "from Acme PLA Basic @base"
    );
    assert_eq!(pla.filament["first_layer_temperature"], 215.0, "its own");
    assert_eq!(pla.filament["hot_plate_temp"], 60.0, "from @Acme X");
    assert_eq!(pla.density, 1.24, "from fdm_filament_common");
    assert_eq!(pla.based_on.as_deref(), Some("pla"));
    // Its colour is its appearance's: the system preset's colour.
    assert_eq!(colour, rgb("#FF8000"));
    assert!(
        !pla.filament.contains_key("filament_colour"),
        "the material keeps no colour of its own: {:?}",
        pla.filament
    );

    // A missing base: its own values, the neutral appearance, and the
    // values it inherits reported as not read.
    let (lost, colour) = material_and_colour(&doc, &result, 1);
    assert_eq!(lost.name, "My Lost PLA");
    assert_eq!(lost.filament["temperature"], 230.0);
    assert_eq!(colour, NEUTRAL_FILAMENT_COLOR);
    let left_out = result["report"]["left_out"].as_array().unwrap();
    assert!(
        left_out
            .iter()
            .any(|l| l.as_str().unwrap().contains("system preset Gone PLA")),
        "{left_out:?}"
    );
    assert_eq!(
        log(&result),
        vec![
            "Slicer import: My PLA inherits Acme PLA Basic @Acme X > Acme PLA Basic @base > \
             fdm_filament_common, colour #FF8000",
            "Slicer import: My Lost PLA inherits Gone PLA (missing), colour none",
        ]
    );
}

#[test]
fn a_filament_with_no_colour_anywhere_gets_the_neutral_appearance() {
    let (dir, slicer) = slicer_folder("neutral");
    let project = dir.join("project");
    let mut doc = Document::new(MockKernel::default());
    let result = import(
        &mut doc,
        &slicer,
        "design",
        &project,
        &["My PETG", "My Green PETG"],
        "copy",
    );
    let (petg, colour) = material_and_colour(&doc, &result, 0);
    assert_eq!(petg.name, "My PETG");
    assert_eq!(petg.filament["temperature"], 245.0);
    assert_eq!(colour, NEUTRAL_FILAMENT_COLOR, "never no appearance");
    let look = doc.appearance(petg.appearance.as_deref().unwrap()).unwrap();
    assert_eq!(look.name, "My PETG color", "named for the material");
    // The family's default colour when the chain has no filament colour.
    let (green, colour) = material_and_colour(&doc, &result, 1);
    assert_eq!(green.name, "My Green PETG");
    assert_eq!(green.filament["temperature"], 240.0, "from Acme PETG");
    assert_eq!(colour, rgb("#00AE42"));
    assert_eq!(
        log(&result),
        vec![
            "Slicer import: My PETG inherits Acme PETG > fdm_filament_common, colour none",
            "Slicer import: My Green PETG inherits Acme PETG > fdm_filament_common, \
             colour #00AE42",
        ]
    );
}

#[test]
fn a_preset_file_in_a_slicer_folder_is_imported_with_its_chain() {
    // Import from Slicer... with the user preset's own file: the values it
    // inherits come from the data folder it lies in.
    let (_dir, slicer) = slicer_folder("file");
    let mut doc = Document::new(MockKernel::default());
    let result = command(
        &mut doc,
        json!({"cmd": "import_print_profile", "path": preset(&slicer, "My PLA")}),
    );
    let (pla, colour) = material_and_colour(&doc, &result, 0);
    assert_eq!(pla.filament["temperature"], 220.0);
    assert_eq!(pla.filament["hot_plate_temp"], 60.0);
    assert_eq!(colour, rgb("#FF8000"));
    let left_out = result["report"]["left_out"].as_array().unwrap();
    assert!(
        !left_out
            .iter()
            .any(|l| l.as_str().unwrap().contains("system preset")),
        "nothing left to the system presets: {left_out:?}"
    );
    assert_eq!(
        log(&result),
        vec![
            "Slicer import: My PLA inherits Acme PLA Basic @Acme X > Acme PLA Basic @base > \
             fdm_filament_common, colour #FF8000"
        ]
    );
}

#[test]
fn an_override_takes_the_new_colour_into_the_design_and_the_library() {
    let (dir, slicer) = slicer_folder("override");
    let project = dir.join("project");
    let base = slicer
        .join("system")
        .join("Acme")
        .join("filament")
        .join("Acme PLA Basic @base.json");

    // The design: imported, then the slicer's colour changes and the
    // preset overrides the design's material.
    let mut doc = Document::new(MockKernel::default());
    let first = import(&mut doc, &slicer, "design", &project, &["My PLA"], "copy");
    let id = first["materials"][0]["id"].as_str().unwrap().to_owned();
    write(
        &base,
        &json!({"type": "filament", "name": "Acme PLA Basic @base", "instantiation": "false",
                "inherits": "fdm_filament_common", "filament_type": ["PLA"],
                "filament_colour": ["#0000FF"], "nozzle_temperature": ["225"]}),
    );
    let result = import(
        &mut doc,
        &slicer,
        "design",
        &project,
        &["My PLA"],
        "override",
    );
    assert_eq!(result["overridden"][0]["id"], id.as_str());
    let material = doc.material(&id).unwrap();
    assert_eq!(material.filament["temperature"], 225.0);
    let look = doc
        .appearance(material.appearance.as_deref().unwrap())
        .unwrap();
    assert_eq!(look.base_color, rgb("#0000FF"));

    // The project's library: version 1 orange; overridden, version 2
    // carries the blue appearance.
    write(
        &base,
        &json!({"type": "filament", "name": "Acme PLA Basic @base", "instantiation": "false",
                "inherits": "fdm_filament_common", "filament_type": ["PLA"],
                "filament_colour": ["#FF8000"], "nozzle_temperature": ["220"]}),
    );
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &slicer, "project", &project, &["My PLA"], "copy");
    write(
        &base,
        &json!({"type": "filament", "name": "Acme PLA Basic @base", "instantiation": "false",
                "inherits": "fdm_filament_common", "filament_type": ["PLA"],
                "filament_colour": ["#0000FF"], "nozzle_temperature": ["225"]}),
    );
    let result = import(
        &mut doc,
        &slicer,
        "project",
        &project,
        &["My PLA"],
        "override",
    );
    assert_eq!(result["overridden"][0]["version"], 2);
    let item = Libraries::load(Vec::new(), None, Some(project.as_path()))
        .items
        .into_iter()
        .find(|i| {
            i.library == LibraryKind::Project
                && i.data.kind() == ItemKind::Material
                && i.data.name() == "My PLA"
        })
        .unwrap()
        .data;
    let ItemData::Material {
        material,
        appearances,
    } = item
    else {
        panic!("a material");
    };
    assert_eq!(material.version, Some(2));
    assert_eq!(material.filament["temperature"], 225.0);
    let appearance =
        mitcad_model::print_library::carried(&appearances, material.appearance.as_deref())
            .expect("the file carries its appearance");
    assert_eq!(material.appearance.as_deref(), Some(appearance.id.as_str()));
    assert_eq!(appearance.base_color, rgb("#0000FF"));
}

#[test]
fn the_slicer_gets_the_imported_filament_s_appearance_colour() {
    // Bound together: the colour written for the slot is the appearance's.
    let (dir, slicer) = slicer_folder("export");
    let project = dir.join("project");
    let mut doc = design();
    let result = import(&mut doc, &slicer, "design", &project, &["My PLA"], "copy");
    let id = result["materials"][0]["id"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "Arm", "material": id}),
    );
    let (_, data) = export_to(&mut doc, "colour.3mf", "bambu_studio");
    let package = mitcad_3mf::read_package(&data).unwrap();
    let settings: Map<String, Value> =
        serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap()).unwrap();
    assert_eq!(settings["filament_settings_id"][1], "My PLA");
    assert_eq!(settings["filament_colour"][1], "#FF8000");
    assert_eq!(settings["nozzle_temperature"][1], "220");

    // A project's translucent filament and the same colour in other alphas
    // (none, 40, FF, 00), each on a solid of its own (mitcad#6675): five
    // materials of one preset, saved and opened again.
    let colours = [
        "#F5DBAB80",
        "#F5DBAB",
        "#F5DBAB40",
        "#F5DBABFF",
        "#F5DBAB00",
    ];
    let data = translucent_project(&colours);
    let doc = design_of("translucent.3mf", &data, &[0, 1, 2, 3, 4]);
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(doc.to_json(), saved);
    command(&mut doc, json!({"cmd": "recompute"}));
    let looks: Vec<String> = doc
        .custom_materials()
        .iter()
        .map(|m| m.appearance.clone().unwrap())
        .collect();
    let opacities: Vec<(f64, bool)> = looks
        .iter()
        .map(|id| {
            let look = doc.appearance(id).unwrap();
            for (c, expected) in look.base_color.iter().zip(rgb("#F5DBAB")) {
                assert!((c - expected).abs() < 1e-9, "{id}: {:?}", look.base_color);
            }
            (look.opacity, look.filament_rgba)
        })
        .collect();
    let expected = [
        (128.0 / 255.0, true),
        (1.0, false),
        (64.0 / 255.0, true),
        (1.0, true),
        (0.0, true),
    ];
    assert_eq!(opacities.len(), expected.len());
    for (read, expected) in opacities.iter().zip(&expected) {
        assert!((read.0 - expected.0).abs() < 1e-9, "{opacities:?}");
        assert_eq!(read.1, expected.1, "{opacities:?}");
    }
    // What the 3D view draws the look with.
    let listed: Value = serde_json::from_str(
        &doc.query(&json!({"query": "appearances", "ids": [looks[0]]}).to_string())
            .unwrap(),
    )
    .unwrap();
    let opacity = listed[0]["opacity"].as_f64().unwrap();
    assert!((opacity - 128.0 / 255.0).abs() < 1e-9, "{listed}");
    for (route, written) in exported_colours(&mut doc) {
        assert_eq!(written, colours, "{route}");
    }

    // Edited: the colour and the opacity shown are written, each in the
    // form its import had.
    command(
        &mut doc,
        json!([
            {"cmd": "edit_appearance", "id": looks[0], "base_color": [0.0, 1.0, 0.0]},
            {"cmd": "edit_appearance", "id": looks[1], "opacity": 0.5},
            {"cmd": "edit_appearance", "id": looks[2], "opacity": 1.0},
            {"cmd": "edit_appearance", "id": looks[3], "opacity": 0.2},
        ]),
    );
    for (route, written) in exported_colours(&mut doc) {
        assert_eq!(
            written,
            [
                "#00FF0080",
                "#F5DBAB",
                "#F5DBABFF",
                "#F5DBAB33",
                "#F5DBAB00"
            ],
            "{route}"
        );
    }

    // OrcaSlicer and QIDI Studio read the family's form; PrusaSlicer's
    // colours stay without an alpha.
    for dialect in ["orcaslicer", "qidi_studio"] {
        let (_, data) = export_to(&mut doc, "family.3mf", dialect);
        assert_eq!(project_colours(&data)[0], "#00FF0080", "{dialect}");
    }
    let (_, data) = export_to(&mut doc, "prusa.3mf", "prusaslicer");
    let package = mitcad_3mf::read_package(&data).unwrap();
    let config = std::str::from_utf8(package.file("Metadata/Slic3r_PE.config").unwrap()).unwrap();
    assert!(
        config.contains("; filament_colour = #00FF00;#F5DBAB;#F5DBAB;#F5DBAB;#F5DBAB\n"),
        "{config}"
    );
}

/// A Bambu Studio project of one filament preset in `colours`, a slot each.
fn translucent_project(colours: &[&str]) -> Vec<u8> {
    let n = colours.len();
    let settings = json!({
        "printer_settings_id": "Acme X 0.4 nozzle",
        "printable_area": ["0x0", "256x0", "256x256", "0x256"],
        "nozzle_diameter": ["0.4"],
        "print_settings_id": "Standard",
        "layer_height": "0.2",
        "filament_settings_id": vec!["Acme PLA Translucent @Acme X"; n],
        "filament_type": vec!["PLA"; n],
        "filament_colour": colours,
        "nozzle_temperature": vec!["220"; n],
        "filament_density": vec!["1.24"; n],
    });
    project(
        "BambuStudio-02.09.02.65",
        vec![(
            "Metadata/project_settings.config",
            settings.to_string().into_bytes(),
        )],
        Vec::new(),
    )
}

/// The filament colours of a 3MF project of the Bambu family, by slot.
fn project_colours(data: &[u8]) -> Vec<String> {
    let package = mitcad_3mf::read_package(data).unwrap();
    let settings: Map<String, Value> =
        serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap()).unwrap();
    settings["filament_colour"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect()
}

/// The filament colours Export, `model_export` and Send to Slicer each
/// write for Bambu Studio.
fn exported_colours(doc: &mut Document<MockKernel>) -> [(&'static str, Vec<String>); 3] {
    let (_, exported) = export_to(doc, "export.3mf", "bambu_studio");
    let dir = mitcad_model::testing::unique_temp_dir("colour-routes");
    // The command an assistant's model_export runs.
    let path = dir.join("agent.3mf");
    let plan = mitcad_mcp::export_plan::export_plan(
        &json!({"format": "3mf", "dialect": "bambu_studio"}),
        &path,
    )
    .unwrap();
    command(doc, plan.command);
    let agent = std::fs::read(&path).unwrap();
    // The application's: the bodies listed, on the print bed.
    let path = dir.join("send.3mf");
    let rows: Value =
        serde_json::from_str(&doc.query(&json!({"query": "bodies"}).to_string()).unwrap()).unwrap();
    let bodies: Vec<Value> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uid"].clone())
        .collect();
    command(
        doc,
        json!({"cmd": "export", "path": path.to_str().unwrap(), "format": "3mf",
               "bodies": bodies, "refinement": "medium", "on_bed": true,
               "dialect": "bambu_studio"}),
    );
    let sent = std::fs::read(&path).unwrap();
    [
        ("Export", project_colours(&exported)),
        ("model_export", project_colours(&agent)),
        ("Send to Slicer", project_colours(&sent)),
    ]
}

#[test]
fn a_preset_s_default_colour_keeps_its_alpha() {
    // The family's default colour, when the chain has no filament colour
    // (mitcad#6675).
    let (dir, slicer) = slicer_folder("default-alpha");
    write(
        &preset(&slicer, "My Green PETG"),
        &json!({"name": "My Green PETG", "inherits": "Acme PETG", "from": "User",
                "default_filament_colour": ["#00AE4280"]}),
    );
    let mut doc = design();
    let result = import(
        &mut doc,
        &slicer,
        "design",
        &dir.join("project"),
        &["My Green PETG"],
        "copy",
    );
    let (green, colour) = material_and_colour(&doc, &result, 0);
    assert_eq!(colour, rgb("#00AE42"));
    let look = doc
        .appearance(green.appearance.as_deref().unwrap())
        .unwrap();
    assert_eq!(look.opacity, 128.0 / 255.0);
    assert_eq!(
        log(&result),
        vec![
            "Slicer import: My Green PETG inherits Acme PETG > fdm_filament_common, \
             colour #00AE4280"
        ]
    );
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "Arm", "material": green.id}),
    );
    let (_, data) = export_to(&mut doc, "default.3mf", "bambu_studio");
    assert_eq!(project_colours(&data)[1], "#00AE4280");
}
