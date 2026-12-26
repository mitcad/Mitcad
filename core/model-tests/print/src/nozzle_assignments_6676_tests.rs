// SPDX-License-Identifier: MIT
//! Nozzles assigned to a plate's filaments by hand (mitcad#6676), with
//! synthetic Bambu Studio projects of a printer of two nozzles whose own
//! mode is automatic: read from the plate, kept in the design through a
//! save, written back with the slots of the bodies there are, for the one
//! build and for print plates; asked for when the plate is not clear;
//! edited, undone and cleared; and what a design without them, another
//! slicer and a library get. Whether the slicer then prints so is a run by
//! hand (`tools/cli/plate-nozzles-slice-test.py`).

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::print_files_tests::{command, export_to, project, small_block};
use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::print_files::{NOZZLES_DIFFER, NOZZLES_LEFT_OUT, read_file};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const COLORS: [&str; 5] = ["#FFFFFF", "#101010", "#C02020", "#2060C0", "#20A040"];

/// A plate of the project: its number, its name and its own keys.
fn plate(number: usize, name: &str, keys: &[(&str, &str)]) -> String {
    let mut out = format!(
        "  <plate>\n    <metadata key=\"plater_id\" value=\"{number}\"/>\n    \
         <metadata key=\"plater_name\" value=\"{name}\"/>\n"
    );
    for (key, value) in keys {
        out.push_str(&format!(
            "    <metadata key=\"{key}\" value=\"{value}\"/>\n"
        ));
    }
    out + "  </plate>\n"
}

/// A plate assigned by hand.
fn by_hand(number: usize, name: &str, nozzles: &str, volumes: &str) -> String {
    plate(
        number,
        name,
        &[
            ("filament_map_mode", "Manual"),
            ("filament_maps", nozzles),
            ("filament_volume_maps", volumes),
        ],
    )
}

/// A project of five PLA filaments of one preset in five colours on a
/// printer of two nozzles, its own mode Auto For Flush, with these plates.
fn five_pla(plates: &[String]) -> Vec<u8> {
    let five = |text: &str| json!([text, text, text, text, text]);
    let settings = json!({
        "printer_settings_id": "Bench Duo 0.4 nozzle",
        "printer_model": "Bench Duo",
        "printable_area": ["0x0", "256x0", "256x256", "0x256"],
        "printable_height": "250",
        "nozzle_diameter": ["0.4", "0.4"],
        "extruder_type": ["Direct Drive", "Direct Drive"],
        "print_settings_id": "0.20mm Standard",
        "layer_height": "0.2",
        "filament_settings_id": five("Bench PLA"),
        "filament_type": five("PLA"),
        "filament_colour": COLORS,
        "nozzle_temperature": five("220"),
        "filament_density": five("1.24"),
        "filament_map_mode": "Auto For Flush",
        "filament_map": ["1", "2", "2", "1", "2"],
    });
    let model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n{}</config>\n",
        plates.concat()
    );
    project(
        "BambuStudio-02.09.02.65",
        vec![
            (
                "Metadata/project_settings.config",
                settings.to_string().into_bytes(),
            ),
            ("Metadata/model_settings.config", model.into_bytes()),
        ],
        Vec::new(),
    )
}

/// The project as reported: one plate, every filament on nozzle 1.
fn reported() -> Vec<u8> {
    five_pla(&[by_hand(1, "", "1 1 1 1 1", "0 0 0 0 0")])
}

fn write_project(data: &[u8]) -> String {
    let path = mitcad_model::testing::unique_temp_dir("plate-nozzles").join("project.3mf");
    std::fs::write(&path, data).unwrap();
    path.to_str().unwrap().to_owned()
}

/// The import's answer and the ids of its five materials.
fn import(doc: &mut Document<MockKernel>, data: &[u8]) -> (Value, Vec<String>) {
    let path = write_project(data);
    let answer = command(doc, json!({"cmd": "import_print_profile", "path": path}));
    let materials: Vec<String> = answer["materials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(materials.len(), 5, "{answer}");
    (answer, materials)
}

/// A solid of each of these filaments (indices of the project's).
fn solids(doc: &mut Document<MockKernel>, materials: &[String], of: &[usize]) -> Vec<BodyUid> {
    of.iter()
        .map(|&i| {
            let body = small_block(doc);
            command(
                doc,
                json!({"cmd": "set_body_material", "uid": body.to_string(),
                       "material": materials[i]}),
            );
            body
        })
        .collect()
}

/// The design saved and opened again, its bodies computed: a loaded
/// document has none before that.
fn reload(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    loaded
}

fn plates_query(doc: &Document<MockKernel>) -> Value {
    let query = json!({"query": "print_plates", "filaments": true});
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// What a written project says of its nozzles.
struct Written {
    /// `project_settings.config`.
    project: Map<String, Value>,
    /// `model_settings.config`.
    model: String,
    /// The colours of the filament slots.
    colors: Vec<String>,
}

impl Written {
    fn read(data: &[u8]) -> Written {
        let package = mitcad_3mf::read_package(data).unwrap();
        let project: Map<String, Value> =
            serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap())
                .unwrap();
        let model = std::str::from_utf8(package.file("Metadata/model_settings.config").unwrap())
            .unwrap()
            .to_owned();
        let colors = project["filament_colour"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().to_owned())
            .collect();
        Written {
            project,
            model,
            colors,
        }
    }

    fn plates(&self) -> Vec<&str> {
        self.model
            .split("<plate>")
            .skip(1)
            .map(|rest| rest.split("</plate>").next().unwrap())
            .collect()
    }

    /// A key of a plate, None when the plate does not have it.
    fn value(&self, plate: usize, key: &str) -> Option<String> {
        let start = format!("<metadata key=\"{key}\" value=\"");
        let rest = self.plates()[plate].split(&start).nth(1)?;
        Some(rest.split('"').next().unwrap().to_owned())
    }

    /// The numbers of a plate's list in the order of `of` (indices of the
    /// project's filaments), found by the slots' colours.
    fn list_of(&self, plate: usize, key: &str, of: &[usize]) -> Vec<u32> {
        let list: Vec<u32> = self
            .value(plate, key)
            .unwrap_or_else(|| panic!("no {key}: {}", self.model))
            .split(' ')
            .map(|n| n.parse().unwrap())
            .collect();
        assert_eq!(list.len(), self.colors.len(), "{}", self.model);
        of.iter()
            .map(|&i| list[self.colors.iter().position(|c| c == COLORS[i]).unwrap()])
            .collect()
    }

    /// The objects a plate names.
    fn instances(&self, plate: usize) -> BTreeSet<u32> {
        self.plates()[plate]
            .split("<metadata key=\"object_id\" value=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().parse().unwrap())
            .collect()
    }

    /// The objects the file describes.
    fn objects(&self) -> BTreeSet<u32> {
        self.model
            .split("<object id=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().parse().unwrap())
            .collect()
    }
}

fn warnings(answer: &Value) -> Vec<&str> {
    answer["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect()
}

fn export_plates(doc: &mut Document<MockKernel>, what: Value) -> (Value, Written) {
    let path = mitcad_model::testing::unique_temp_dir("plate-nozzles-out").join("plates.3mf");
    let mut export = json!({"cmd": "export", "path": path.to_str().unwrap(),
                            "dialect": "bambu_studio"});
    for (key, value) in what.as_object().unwrap() {
        export[key.as_str()] = value.clone();
    }
    let answer = command(doc, export);
    (answer, Written::read(&std::fs::read(&path).unwrap()))
}

/// The reported design: one hand-assigned plate, the project's own mode
/// automatic, five solids, saved and opened again. The one build gets a
/// plate with the three values and its objects; the project's mode stays,
/// as the one text the slicer reads.
#[test]
fn the_reported_plate_keeps_its_nozzles_through_a_save() {
    let mut doc = Document::new(MockKernel::default());
    let (answer, materials) = import(&mut doc, &reported());
    assert_eq!(answer["nozzle_assignments"]["plate"], Value::Null);
    let nozzles = answer["nozzle_assignments"]["nozzles"].as_array().unwrap();
    assert_eq!(nozzles.len(), 5, "{answer}");
    solids(&mut doc, &materials, &[0, 1, 2, 3, 4]);
    let mut doc = reload(&doc);

    let (answer, data) = export_to(&mut doc, "back.3mf", "bambu_studio");
    let written = Written::read(&data);
    assert_eq!(written.plates().len(), 1, "{}", written.model);
    let value = |key: &str| written.value(0, key);
    assert_eq!(value("filament_map_mode").as_deref(), Some("Manual"));
    assert_eq!(value("filament_maps").as_deref(), Some("1 1 1 1 1"));
    assert_eq!(value("filament_volume_maps").as_deref(), Some("0 0 0 0 0"));
    assert_eq!(written.project["filament_map_mode"], "Auto For Flush");
    // The plate names every object of the file, by the build's ids.
    let read = mitcad_3mf::read(&data).unwrap();
    assert_eq!(read.parts.len(), 5);
    let built: BTreeSet<u32> = (0..read.objects.len().max(1))
        .map(|i| mitcad_3mf::build_object_id(read.parts.len(), i))
        .collect();
    assert_eq!(written.instances(0), built, "{}", written.model);
    assert_eq!(written.objects(), built);
    assert!(
        !warnings(&answer)
            .iter()
            .any(|w| w.contains("Plate Settings")),
        "{answer}"
    );
    // Read again, the file assigns the same.
    let again = read_file("back.3mf", &data, None).unwrap();
    assert_eq!(again.nozzles.len(), 1);
    assert!(
        again.nozzles[0]
            .filaments
            .iter()
            .all(|f| (f.1, f.2) == (1, 0))
    );
}

/// The slots of an export are numbered by the bodies, not by the project:
/// both lists follow the filaments, one left out included.
#[test]
fn both_lists_follow_the_filaments_to_their_slots() {
    let data = five_pla(&[by_hand(1, "", "1 2 1 2 1", "0 1 0 0 2")]);
    let mut doc = Document::new(MockKernel::default());
    let (_, materials) = import(&mut doc, &data);
    let order = [3, 0, 4, 1];
    solids(&mut doc, &materials, &order);
    let (_, data) = export_to(&mut doc, "order.3mf", "bambu_studio");
    let written = Written::read(&data);
    assert_eq!(written.colors.len(), 4);
    assert_ne!(
        written.colors,
        COLORS[..4],
        "the slots are in another order"
    );
    assert_eq!(written.list_of(0, "filament_maps", &order), [2, 1, 1, 2]);
    assert_eq!(
        written.list_of(0, "filament_volume_maps", &order),
        [0, 0, 2, 1]
    );
}

/// Two plates of one design with nozzles of their own: each plate's block
/// has its own, alone too; the bodies without their plates have no one
/// mapping, which is said.
#[test]
fn two_plates_keep_their_own_nozzles() {
    let mut doc = Document::new(MockKernel::default());
    let two = five_pla(&[
        by_hand(1, "Left", "1 1 1 1 1", "0 0 0 0 0"),
        by_hand(2, "Right", "2 1 2 2 2", "0 1 0 0 0"),
    ]);
    // Two mappings have no one target: they are the answer's to choose.
    let (answer, materials) = import(&mut doc, &two);
    let choose = answer["nozzle_assignments"]["choose"].as_array().unwrap();
    assert_eq!(choose.len(), 2, "{answer}");
    assert_eq!(choose[1]["number"], 2);
    assert_eq!(choose[1]["name"], "Right");
    assert!(answer["nozzle_assignments"]["message"].is_string());
    assert!(doc.nozzle_assignments(None).is_empty());
    let bodies = solids(&mut doc, &materials, &[0, 1]);
    for name in ["A", "B"] {
        command(&mut doc, json!({"cmd": "add_print_plate", "name": name}));
    }
    command(
        &mut doc,
        json!({"cmd": "place_on_plate", "plate": "B",
               "items": [{"body": bodies[1].to_string()}]}),
    );
    // As the answer gives them.
    for (i, name) in ["A", "B"].into_iter().enumerate() {
        command(
            &mut doc,
            json!({"cmd": "edit_print_plate", "plate": name, "nozzles": choose[i]["nozzles"]}),
        );
    }
    let mut doc = reload(&doc);

    let (_, written) = export_plates(&mut doc, json!({"plates": "one_file"}));
    assert_eq!(written.plates().len(), 2, "{}", written.model);
    assert_eq!(written.list_of(0, "filament_maps", &[0, 1]), [1, 1]);
    assert_eq!(written.list_of(1, "filament_maps", &[0, 1]), [2, 1]);
    assert_eq!(written.list_of(1, "filament_volume_maps", &[0, 1]), [0, 1]);
    assert_eq!(written.value(1, "plater_name").as_deref(), Some("B"));
    assert_eq!(written.project["filament_map_mode"], "Auto For Flush");
    let (first, second) = (written.instances(0), written.instances(1));
    assert_eq!((first.len(), second.len()), (1, 1));
    assert!(first.is_disjoint(&second));

    let (_, alone) = export_plates(&mut doc, json!({"plate": "B"}));
    assert_eq!(alone.plates().len(), 1);
    assert_eq!(alone.list_of(0, "filament_maps", &[1]), [1]);
    assert_eq!(alone.list_of(0, "filament_volume_maps", &[1]), [1]);

    let (answer, data) = export_to(&mut doc, "bodies.3mf", "bambu_studio");
    assert!(warnings(&answer).contains(&NOZZLES_DIFFER), "{answer}");
    assert!(Written::read(&data).plates().is_empty());
}

/// Set, undone, redone and cleared, for the one build and for a plate;
/// what is not an assignment is refused and changes nothing.
#[test]
fn assignments_are_edited_undone_and_cleared() {
    let mut doc = Document::new(MockKernel::default());
    let (_, materials) = import(&mut doc, &reported());
    solids(&mut doc, &materials, &[0, 1]);
    let imported = doc.nozzle_assignments(None).to_vec();
    let first = json!({"material": materials[0], "nozzle": 2, "volume": 1});
    let second = json!({"material": materials[1], "nozzle": 1});
    command(
        &mut doc,
        json!({"cmd": "edit_print_plate", "nozzles": [first, second]}),
    );
    assert_eq!(doc.undo_label(), Some("Set Nozzle Assignments"));
    let answer = plates_query(&doc);
    assert_eq!(answer["printer_nozzles"], 2, "{answer}");
    assert_eq!(answer["nozzles"].as_array().unwrap().len(), 2);
    let rows = answer["filaments"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{answer}");
    assert_eq!(rows[0]["assignment"], json!({"material": materials[0]}));
    assert_eq!(
        (&rows[0]["nozzle"], &rows[0]["volume"], &rows[0]["color"]),
        (&json!(2), &json!(1), &json!("#FFFFFF"))
    );
    assert_eq!(rows[1]["nozzle"], 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.nozzle_assignments(None), imported);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.nozzle_assignments(None).len(), 2);

    let before = doc.to_json();
    for bad in [
        json!({"cmd": "edit_print_plate", "nozzles": [{"material": materials[0], "nozzle": 0}]}),
        json!({"cmd": "edit_print_plate", "nozzles": [{"material": "no such", "nozzle": 1}]}),
        json!({"cmd": "edit_print_plate", "nozzles": [{"material": materials[0],
               "appearance": "no such", "nozzle": 1}]}),
        json!({"cmd": "edit_print_plate", "nozzles": [second, second]}),
        json!({"cmd": "edit_print_plate", "name": "A"}),
        json!({"cmd": "edit_print_plate", "plate": "A", "nozzles": []}),
    ] {
        assert!(doc.command(&bad.to_string()).is_err(), "{bad}");
    }
    assert_eq!(doc.to_json(), before);

    // Cleared, the project's own mode decides: no plate is written.
    command(
        &mut doc,
        json!({"cmd": "edit_print_plate", "nozzles": null}),
    );
    assert_eq!(doc.undo_label(), Some("Clear Nozzle Assignments"));
    assert!(plates_query(&doc).get("nozzles").is_none());
    let (_, data) = export_to(&mut doc, "cleared.3mf", "bambu_studio");
    assert!(Written::read(&data).plates().is_empty());
    command(&mut doc, json!({"cmd": "undo"}));

    // The first plate takes the build's over, with its own steps; the last
    // one deleted gives them back.
    command(&mut doc, json!({"cmd": "add_print_plate", "name": "A"}));
    assert!(doc.nozzle_assignments(None).is_empty());
    assert_eq!(doc.nozzle_assignments(Some("plate1")).len(), 2);
    assert_eq!(plates_query(&doc)["plates"][0]["filaments"][0]["nozzle"], 2);
    assert!(
        doc.command(&json!({"cmd": "edit_print_plate", "nozzles": []}).to_string())
            .is_err(),
        "a design with plates needs the plate"
    );
    command(
        &mut doc,
        json!({"cmd": "edit_print_plate", "plate": "A", "nozzles": []}),
    );
    assert_eq!(doc.undo_label(), Some("Clear Nozzle Assignments of A"));
    let (_, written) = export_plates(&mut doc, json!({"plates": "one_file"}));
    assert_eq!(written.value(0, "filament_map_mode"), None);
    assert_eq!(written.value(0, "filament_maps"), None);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.nozzle_assignments(Some("plate1")).len(), 2);
    command(&mut doc, json!({"cmd": "delete_print_plate", "plate": "A"}));
    assert_eq!(doc.nozzle_assignments(None).len(), 2);
    assert!(doc.nozzle_assignments(Some("plate1")).is_empty());
}

/// Where an import's mapping goes: plates alike are one mapping, a
/// design's one plate takes it, more plates or `choose` false ask; plates
/// in another mode have none, and numbers out of range are the slicer's.
#[test]
fn an_import_applies_one_mapping_and_asks_otherwise() {
    let alike = five_pla(&[
        by_hand(1, "One", "2 2 2 2 2", "0 0 0 0 0"),
        by_hand(2, "Two", "2 2 2 2 2", "0 0 0 0 0"),
        plate(3, "Three", &[("filament_map_mode", "Auto For Flush")]),
    ]);
    let mut doc = Document::new(MockKernel::default());
    let added = command(&mut doc, json!({"cmd": "add_print_plate", "name": "A"}));
    let (answer, _) = import(&mut doc, &alike);
    assert_eq!(
        answer["nozzle_assignments"]["plate"], added["id"],
        "{answer}"
    );
    let own = doc.nozzle_assignments(Some("plate1"));
    assert_eq!(own.len(), 5);
    assert!(own.iter().all(|a| a.nozzle == 2));
    // With the import's one undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.nozzle_assignments(Some("plate1")).is_empty());

    command(&mut doc, json!({"cmd": "add_print_plate", "name": "B"}));
    let (answer, _) = import(&mut doc, &alike);
    let choose = &answer["nozzle_assignments"]["choose"];
    assert_eq!(choose.as_array().unwrap().len(), 2, "{answer}");
    assert_eq!(choose[0]["nozzles"].as_array().unwrap().len(), 5);
    assert!(doc.nozzle_assignments(Some("plate1")).is_empty());
    assert!(doc.nozzle_assignments(Some("plate2")).is_empty());

    let mut doc = Document::new(MockKernel::default());
    let path = write_project(&reported());
    let answer = command(
        &mut doc,
        json!({"cmd": "import_print_profile", "path": path, "choose": false}),
    );
    assert!(
        answer["nozzle_assignments"]["choose"].is_array(),
        "{answer}"
    );
    assert!(doc.nozzle_assignments(None).is_empty());

    let odd = five_pla(&[
        by_hand(1, "", "0 2 99 -1 2", "0 77 1"),
        plate(2, "", &[("filament_map_mode", "Manual")]),
        plate(3, "", &[("filament_map_mode", "Auto For Match")]),
    ]);
    let read = read_file("odd.3mf", &odd, None).unwrap();
    assert_eq!(read.nozzles.len(), 1);
    assert_eq!(
        read.nozzles[0].filaments,
        [(0, 1, 0), (1, 2, 0), (2, 1, 1), (3, 1, 0), (4, 2, 0)]
    );
    for said in ["give no nozzle", "choose their nozzles"] {
        assert!(
            read.report.left_out.iter().any(|l| l.contains(said)),
            "{said}: {:?}",
            read.report.left_out
        );
    }
}

/// An import into a library changes no design, and says what it leaves.
#[test]
fn a_library_import_leaves_the_design_s_nozzles() {
    use mitcad_model::print_library::LibraryKind;
    let folder = mitcad_model::testing::unique_temp_dir("plate-nozzles-library");
    let mut doc = Document::new(MockKernel::default());
    let before = doc.to_json();
    let read = read_file("project.3mf", &reported(), None).unwrap();
    let answer = doc
        .import_print_settings_read(
            "project.3mf",
            read,
            Some(LibraryKind::Project),
            Some(&folder),
            true,
        )
        .unwrap();
    assert_eq!(doc.to_json(), before);
    assert!(answer.get("nozzle_assignments").is_none(), "{answer}");
    assert!(
        answer["report"]["left_out"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l.as_str().unwrap().contains("nozzle assignments")),
        "{answer}"
    );
}

/// A filament without a nozzle among others that have one, a mapping of
/// other filaments and a nozzle the printer lacks are warnings.
#[test]
fn what_does_not_match_is_a_warning() {
    let mut doc = Document::new(MockKernel::default());
    let (_, materials) = import(&mut doc, &reported());
    solids(&mut doc, &materials, &[0, 1]);
    let set = |doc: &mut Document<MockKernel>, material: &str, nozzle: u32| {
        command(
            doc,
            json!({"cmd": "edit_print_plate",
                   "nozzles": [{"material": material, "nozzle": nozzle}]}),
        );
        let (answer, data) = export_to(doc, "match.3mf", "bambu_studio");
        let said: Vec<String> = warnings(&answer).into_iter().map(str::to_owned).collect();
        (said.join("\n"), Written::read(&data))
    };
    let (said, written) = set(&mut doc, &materials[1], 2);
    assert!(said.contains("has no nozzle assigned"), "{said}");
    assert_eq!(written.list_of(0, "filament_maps", &[0, 1]), [1, 2]);

    let (said, written) = set(&mut doc, &materials[4], 2);
    assert!(said.contains("for other filaments"), "{said}");
    assert!(written.plates().is_empty());

    let (said, written) = set(&mut doc, &materials[0], 3);
    assert!(said.contains("the printer does not have"), "{said}");
    assert_eq!(written.list_of(0, "filament_maps", &[0]), [3]);

    // A material taken out of the design takes its assignment along.
    command(
        &mut doc,
        json!({"cmd": "delete_material", "id": materials[0]}),
    );
    assert!(doc.nozzle_assignments(None).is_empty());
}

/// The other slicers' files are as without assignments, with a warning; a
/// project without any keeps the file it had.
#[test]
fn other_slicers_and_unmapped_projects_are_unchanged() {
    let automatic = five_pla(&[plate(1, "", &[("filament_map_mode", "Auto For Flush")])]);
    let design = |data: &[u8]| {
        let mut doc = Document::new(MockKernel::default());
        let (answer, materials) = import(&mut doc, data);
        solids(&mut doc, &materials, &[0, 1]);
        (doc, answer)
    };
    let (mut mapped, _) = design(&reported());
    let (mut plain, answer) = design(&automatic);
    assert!(answer.get("nozzle_assignments").is_none(), "{answer}");
    assert!(!plain.to_json().contains("nozzle_assignments"));
    for dialect in ["orcaslicer", "qidi_studio", "prusaslicer"] {
        let (with, a) = export_to(&mut mapped, "same.3mf", dialect);
        let (without, b) = export_to(&mut plain, "same.3mf", dialect);
        assert!(a == b, "{dialect}: another file");
        assert!(warnings(&with).contains(&NOZZLES_LEFT_OUT), "{with}");
        assert!(!warnings(&without).contains(&NOZZLES_LEFT_OUT));
    }
    let (_, data) = export_to(&mut plain, "plain.3mf", "bambu_studio");
    assert!(Written::read(&data).plates().is_empty());
    // The mapped one differs in the plate alone: the objects lie alike.
    let (_, other) = export_to(&mut mapped, "plain.3mf", "bambu_studio");
    let (a, b) = (
        mitcad_3mf::read(&data).unwrap(),
        mitcad_3mf::read(&other).unwrap(),
    );
    let places = |m: &mitcad_3mf::Model| {
        m.parts
            .iter()
            .map(|p| format!("{:?}", p.placements))
            .collect::<Vec<_>>()
    };
    assert_eq!(places(&a), places(&b));
}
