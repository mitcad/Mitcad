// SPDX-License-Identifier: MIT
//! Materials' mechanical and thermal properties (mitcad#1213) through the
//! JSON api with the mock kernel: set, saved, read back and undone; shown
//! in the design's units; materials made from the bundled dataset; and
//! materials exported and imported as JSON and CSV, with invalid rows
//! reported and name conflicts decided.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap())
        .unwrap_or_else(|e| panic!("{query}: {e}"))
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn material(doc: &Document<MockKernel>, id: &str) -> Value {
    query(doc, json!({"query": "materials"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

fn named(doc: &Document<MockKernel>, name: &str) -> Value {
    query(doc, json!({"query": "materials"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == name)
        .cloned()
        .unwrap_or(Value::Null)
}

/// A 20 x 20 x 20 block (F2.b0) on a rectangle on XY.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc
}

fn close(a: &Value, b: f64) -> bool {
    a.as_f64()
        .is_some_and(|a| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0))
}

#[test]
fn properties_are_set_saved_read_back_and_undone() {
    let mut doc = block();
    let id = command(
        &mut doc,
        json!({"cmd": "create_material", "name": "Shop steel", "density": 7.85, "class": "metal",
               "properties": {"youngs_modulus": 210000, "poissons_ratio": 0.3},
               "reference": {"source": "Mill sheet", "grade": "S235"}}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let shown = material(&doc, &id);
    assert_eq!(
        shown["properties"],
        json!({"youngs_modulus": 210000.0, "poissons_ratio": 0.3})
    );
    // A value not given is left out, never 0.
    assert!(shown["properties"].get("yield_strength").is_none());
    assert_eq!(
        shown["reference"],
        json!({"source": "Mill sheet", "grade": "S235"})
    );

    // Given and taken away in one edit, one undo step.
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": id,
               "properties": {"yield_strength": 235, "poissons_ratio": null}}),
    );
    assert_eq!(
        material(&doc, &id)["properties"],
        json!({"youngs_modulus": 210000.0, "yield_strength": 235.0})
    );
    assert_eq!(undo_label(&doc), "Edit Material Shop steel");

    // The design file keeps them; a design read back has them.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["materials"][0]["properties"],
        json!({"youngs_modulus": 210000.0, "yield_strength": 235.0})
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(
        material(&loaded, &id)["properties"],
        material(&doc, &id)["properties"]
    );
    assert_eq!(loaded.to_json(), saved);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        material(&doc, &id)["properties"],
        json!({"youngs_modulus": 210000.0, "poissons_ratio": 0.3})
    );

    // Out of range, 0 and unknown keys are refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_material", "id": id, "properties": {"youngs_modulus": 0}}),
    );
    assert!(
        error.contains("Young's modulus must be greater than zero"),
        "{error}"
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_material", "id": id, "properties": {"poissons_ratio": 0.7}}),
    );
    assert!(error.contains("Poisson's ratio"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_material", "id": id, "properties": {"hardness": 3}}),
    );
    assert!(error.contains("hardness"), "{error}");
}

#[test]
fn values_are_shown_in_the_designs_units() {
    let mut doc = block();
    let metric = query(&doc, json!({"query": "material_units"}));
    assert_eq!(metric["units"], "metric");
    assert_eq!(metric["quantities"]["stress"]["symbol"], "MPa");
    assert_eq!(metric["quantities"]["density"]["symbol"], "g/cm³");
    assert_eq!(metric["quantities"]["expansion"]["symbol"], "µm/(m·°C)");
    assert_eq!(metric["quantities"]["temperature"]["symbol"], "°C");
    // The properties in their groups, then the print settings' two.
    let keys: Vec<&str> = metric["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "youngs_modulus",
            "poissons_ratio",
            "yield_strength",
            "tensile_strength",
            "elongation",
            "tensile_strength_xy",
            "tensile_strength_z",
            "youngs_modulus_z",
            "endurance_limit",
            "max_service_temperature",
            "thermal_expansion",
            "thermal_conductivity",
            "specific_heat"
        ]
    );
    assert_eq!(metric["properties"][8]["group"], "mechanical");
    assert_eq!(metric["properties"][9]["group"], "thermal");
    // mitcad#5713: the elongation in %, the specific heat in J/(kg·K).
    assert_eq!(metric["quantities"]["strain"]["symbol"], "%");
    assert_eq!(metric["quantities"]["specific_heat"]["symbol"], "J/(kg·K)");
    assert_eq!(metric["properties"][4]["quantity"], "strain");
    assert_eq!(metric["properties"][12]["name"], "Specific heat capacity");
    // The stress–strain curve (mitcad#3353): a table in Mechanical, its
    // stresses in the design's unit.
    let curve = &metric["curves"][0];
    assert_eq!(curve["key"], "stress_strain_curve");
    assert_eq!(curve["group"], "mechanical");
    assert_eq!(curve["stress_quantity"], "stress");
    assert_eq!(curve["unit"]["symbol"], "MPa");
    // The S-N curve (mitcad#6150) after it, its first column the cycles.
    let fatigue = &metric["curves"][1];
    assert_eq!(fatigue["key"], "sn_curve");
    assert_eq!(fatigue["strain_name"], "Cycles");
    assert_eq!(fatigue["stress_name"], "Stress amplitude");
    assert_eq!(metric["printing"][0]["key"], "temperature");
    assert_eq!(metric["printing"][1]["key"], "bed_temperature");

    // An inch design: psi, lb/in³, µin/(in·°F); temperatures as preferred.
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    let inch = query(&doc, json!({"query": "material_units", "temperature": "F"}));
    assert_eq!(inch["units"], "imperial");
    let stress = &inch["quantities"]["stress"];
    assert_eq!(stress["symbol"], "psi");
    assert_eq!(inch["curves"][0]["unit"]["symbol"], "psi");
    // 1 MPa is 145.04 psi.
    assert!(close(&stress["scale"], 145.037_737_730_209));
    assert_eq!(inch["quantities"]["density"]["symbol"], "lb/in³");
    assert_eq!(inch["quantities"]["expansion"]["symbol"], "µin/(in·°F)");
    assert_eq!(inch["quantities"]["strain"]["symbol"], "%");
    assert_eq!(inch["quantities"]["specific_heat"]["symbol"], "BTU/(lb·°F)");
    let temperature = &inch["quantities"]["temperature"];
    assert_eq!(
        (
            &temperature["symbol"],
            &temperature["scale"],
            &temperature["offset"]
        ),
        (&json!("°F"), &json!(1.8), &json!(32.0))
    );
    let celsius = query(&doc, json!({"query": "material_units", "temperature": "C"}));
    assert_eq!(celsius["quantities"]["temperature"]["symbol"], "°C");
    assert_eq!(celsius["quantities"]["stress"]["symbol"], "psi");

    // Physical Properties writes the body's material's values in them.
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "shop_steel", "name": "Shop steel", "density": 7.85,
               "properties": {"youngs_modulus": 200000, "max_service_temperature": 100}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "shop_steel"}),
    );
    // The mock kernel measures the box only when asked to.
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    let properties = query(&doc, json!({"query": "properties", "temperature": "F"}));
    let rows = &properties["bodies"][0]["material_properties"];
    assert_eq!(
        rows,
        &json!([
            {"key": "youngs_modulus", "name": "Young's modulus", "group": "mechanical",
             "text": "29007500 psi"},
            {"key": "max_service_temperature", "name": "Maximum service temperature",
             "group": "thermal", "text": "212 °F"},
        ])
    );
    // The design's system, and the rows in each system for the window's
    // unit choice (mitcad#2905); temperatures stay as preferred.
    assert_eq!(properties["units"], "imperial");
    let by_units = &properties["bodies"][0]["material_properties_by_units"];
    assert_eq!(&by_units["imperial"], rows);
    assert_eq!(
        by_units["metric"],
        json!([
            {"key": "youngs_modulus", "name": "Young's modulus", "group": "mechanical",
             "text": "200000 MPa"},
            {"key": "max_service_temperature", "name": "Maximum service temperature",
             "group": "thermal", "text": "212 °F"},
        ])
    );
    command(&mut doc, json!({"cmd": "set_units", "length": "mm"}));
    let metric = query(&doc, json!({"query": "properties", "temperature": "C"}));
    assert_eq!(metric["units"], "metric");
    assert_eq!(
        metric["bodies"][0]["material_properties"][0]["text"],
        "200000 MPa"
    );
    assert_eq!(
        metric["bodies"][0]["material_properties_by_units"]["imperial"][1]["text"],
        "100 °C"
    );
}

#[test]
fn a_dataset_material_is_chosen_and_saved_as_the_users_own() {
    let mut doc = block();
    let found = query(
        &doc,
        json!({"query": "material_dataset", "search": "6061 t6"}),
    );
    assert_eq!(found["license"], "Apache-2.0");
    // Not "typical": the dataset holds standards' least values too (mitcad#7500).
    let caution = found["caution"].as_str().unwrap().to_lowercase();
    assert!(caution.contains("supplier") && !caution.contains("typical"));
    let entries = found["materials"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["id"], "aluminum/6061/t6");
    // In the model's units: 0.098 lb/in³ as g/cm³.
    assert!(close(&entries[0]["density"], 2.712_630_661_599_9));

    let id = command(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "aluminum/6061/t6"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let made = material(&doc, &id);
    assert_eq!(made["name"], "Aluminum 6061, T6");
    assert_eq!(made["class"], "metal");
    assert_eq!(made["appearance"], "aluminum_anodized");
    assert_eq!(
        (&made["reference"]["material"], &made["reference"]["grade"]),
        (&json!("6061"), &json!("T6"))
    );
    assert!(close(
        &made["properties"]["youngs_modulus"],
        71_016.000_119_634
    ));
    assert_eq!(undo_label(&doc), "Create Material Aluminum 6061, T6");
    // The user edits it as their own; a second one is numbered.
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": id, "properties": {"yield_strength": 250}}),
    );
    assert_eq!(material(&doc, &id)["properties"]["yield_strength"], 250.0);
    let second = command(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "aluminum/6061/t6"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(material(&doc, &second)["name"], "Aluminum 6061, T6 (2)");
    // Reading the dataset again never changes the user's material.
    query(&doc, json!({"query": "material_dataset"}));
    assert_eq!(material(&doc, &id)["properties"]["yield_strength"], 250.0);
    // A printing material's temperatures are its print settings.
    let pla = command(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "3dprinting/pla/default"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let pla = material(&doc, &pla);
    assert_eq!(pla["class"], "fdm_plastic");
    assert_eq!(pla["filament"]["temperature"], 205.0);
    assert_eq!(pla["filament"]["nozzle_temperature_range_low"], 180);

    let error = refused(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "nothing/at/all"}),
    );
    assert!(error.contains("no material nothing/at/all"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "aluminum/6061/t6", "based_on": "steel"}),
    );
    assert!(error.contains("not both"), "{error}");
}

/// mitcad#1552: the dataset's woods and panels, read through the
/// `material_dataset` query: 17 of the class Wood, in g/cm³ and MPa (each
/// one's values are checked where the dataset is, in the model's
/// `material_dataset`);
/// `create_material` from `wood/walnut` makes a Wood material with its look
/// and its source; a new Wood material starts with the class's look.
#[test]
fn the_woods_and_panels_of_the_dataset_are_wood_materials() {
    let mut doc = block();
    let all = query(&doc, json!({"query": "material_dataset"}));
    assert_eq!(
        all["sources"],
        json!([
            {"name": "material-properties dataset", "license": "Apache-2.0"},
            {"name": "MitCad wood and panel materials", "license": "MIT"},
            {"name": "MitCad European material grades", "license": "MIT"}
        ])
    );
    let woods: Vec<&Value> = all["materials"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["class"] == "wood" && m["region"].is_null())
        .collect();
    assert_eq!(woods.len(), 17);
    // One whole entry, in the model's units.
    let osb3 = woods.iter().find(|m| m["id"] == "panel/osb3").unwrap();
    assert_eq!(osb3["name"], "OSB/3");
    assert!(close(&osb3["density"], 0.61), "{osb3}");
    assert!(
        close(&osb3["properties"]["youngs_modulus"], 4930.0),
        "{osb3}"
    );
    assert_eq!(osb3["reference"]["source"], "EGGER", "{osb3}");
    // A search finds the oak alone.
    let found = query(&doc, json!({"query": "material_dataset", "search": "oak"}));
    let found = found["materials"].as_array().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["name"], "Wood - Oak");

    // A wood that is not built in (the oak is since mitcad#1706).
    let id = command(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "wood/walnut"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let walnut = material(&doc, &id);
    assert_eq!(walnut["name"], "Wood - Walnut");
    assert_eq!(walnut["class"], "wood");
    assert_eq!(walnut["appearance"], "wood_walnut");
    assert!(close(&walnut["density"], 0.61));
    assert!(close(&walnut["properties"]["youngs_modulus"], 11_590.0));
    assert_eq!(
        walnut["reference"],
        json!({"source": "The Wood Database", "material": "Black walnut (Juglans nigra)"})
    );
    assert_eq!(undo_label(&doc), "Create Material Wood - Walnut");
    // A panel: its own look.
    let osb = command(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "panel/osb3"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let osb = material(&doc, &osb);
    assert_eq!(osb["class"], "wood");
    assert_eq!(osb["appearance"], "panel_osb");
    assert_eq!(osb["reference"]["grade"], "15 mm");
    // A new Wood material starts with the class's look; one that names
    // its appearance keeps it.
    let plain = command(
        &mut doc,
        json!({"cmd": "create_material", "class": "wood", "density": 0.5}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(material(&doc, &plain)["appearance"], "wood_oak");
    let painted = command(
        &mut doc,
        json!({"cmd": "create_material", "class": "wood", "density": 0.5,
               "appearance": "paint_white"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(material(&doc, &painted)["appearance"], "paint_white");
    let metal = command(
        &mut doc,
        json!({"cmd": "create_material", "class": "metal", "density": 7.85}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        material(&doc, &metal)
            .get("appearance")
            .is_none_or(Value::is_null)
    );
}

#[test]
fn materials_round_trip_through_json_and_csv() {
    let mut doc = block();
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    command(
        &mut doc,
        json!({"cmd": "create_material", "name": "Shop steel", "density": 7.85, "class": "metal",
               "properties": {"youngs_modulus": 210000, "poissons_ratio": 0.3, "yield_strength": 235,
                              "tensile_strength": 360, "elongation": 26,
                              "stress_strain_curve": [[0.00112, 235], [0.02, 280], [0.15, 410]],
                              "endurance_limit": 180, "sn_curve": [[1000, 324], [1000000, 180]],
                              "max_service_temperature": 400, "thermal_expansion": 12,
                              "thermal_conductivity": 50, "specific_heat": 486},
               "reference": {"source": "Mill sheet", "material": "S235JR", "grade": "JR"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_material", "name": "Shop PLA", "density": 1.24,
               "filament": {"filament_type": "PLA", "temperature": 210, "bed_temperature": 60}}),
    );
    for format in ["json", "csv"] {
        // In the design's units (an inch design: psi), temperatures in °F.
        let exported = query(
            &doc,
            json!({"query": "export_materials", "format": format, "temperature": "F"}),
        );
        assert_eq!(exported["count"], 2);
        assert_eq!(exported["units"], "imperial");
        let text = exported["text"].as_str().unwrap();
        if format == "csv" {
            assert!(text.contains("youngs_modulus [psi]"), "{text}");
            assert!(text.contains("extruder_temperature [F]"), "{text}");
            // mitcad#5713: the elongation in %, the specific heat in an
            // inch design's BTU/(lb·°F).
            assert!(text.contains("elongation [%]"), "{text}");
            assert!(text.contains("specific_heat [BTU/(lb*F)]"), "{text}");
        } else {
            assert!(text.contains("\"stress\": \"psi\""), "{text}");
        }
        let mut other = block();
        let imported = command(
            &mut other,
            json!({"cmd": "import_materials", "text": text, "format": format}),
        );
        assert_eq!(imported["errors"], json!([]), "{text}");
        assert_eq!(imported["added"].as_array().unwrap().len(), 2);
        assert_eq!(undo_label(&other), "Import Materials");
        let steel = named(&other, "Shop steel");
        let mine = named(&doc, "Shop steel");
        for key in [
            "youngs_modulus",
            "poissons_ratio",
            "yield_strength",
            "tensile_strength",
            "elongation",
            "max_service_temperature",
            "thermal_expansion",
            "thermal_conductivity",
            "specific_heat",
        ] {
            assert!(
                close(
                    &steel["properties"][key],
                    mine["properties"][key].as_f64().unwrap()
                ),
                "{format} {key}: {} {}",
                steel["properties"][key],
                mine["properties"][key]
            );
        }
        assert!(close(&steel["density"], 7.85));
        assert_eq!(steel["reference"], mine["reference"]);
        // The curve through psi and back (mitcad#3353).
        let curve = steel["properties"]["stress_strain_curve"]
            .as_array()
            .unwrap();
        assert_eq!(curve.len(), 3, "{format}");
        for (point, want) in curve
            .iter()
            .zip([[0.00112, 235.0], [0.02, 280.0], [0.15, 410.0]])
        {
            assert!(close(&point[0], want[0]), "{format} {point}");
            assert!(close(&point[1], want[1]), "{format} {point}");
        }
        // The S-N curve and its limit too (mitcad#6150).
        let fatigue = steel["properties"]["sn_curve"].as_array().unwrap();
        assert_eq!(fatigue.len(), 2, "{format}");
        for (point, want) in fatigue.iter().zip([[1e3, 324.0], [1e6, 180.0]]) {
            assert!(close(&point[0], want[0]), "{format} {point}");
            assert!(close(&point[1], want[1]), "{format} {point}");
        }
        assert!(close(&steel["properties"]["endurance_limit"], 180.0));
        let pla = named(&other, "Shop PLA");
        assert!(close(&pla["filament"]["temperature"], 210.0), "{pla}");
        assert!(close(&pla["filament"]["bed_temperature"], 60.0), "{pla}");
        // One undo step takes the whole import back.
        command(&mut other, json!({"cmd": "undo"}));
        assert!(named(&other, "Shop steel").is_null());
        assert!(named(&other, "Shop PLA").is_null());
    }
}

#[test]
fn an_import_reports_invalid_rows_and_decides_name_conflicts() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "create_material", "name": "Shop steel", "density": 7.85,
               "properties": {"youngs_modulus": 210000, "poissons_ratio": 0.3}}),
    );
    let csv = "name,density [g/cm3],yield_strength [MPa],poissons_ratio\r\n\
               Shop steel,,250,\r\n\
               Brass CZ121,8.5,300,0.34\r\n\
               Broken,8.5,-3,\r\n";
    // Ask: nothing is imported while a name is there; the names come back.
    let asked = command(
        &mut doc,
        json!({"cmd": "import_materials", "text": csv, "format": "csv", "conflict": "ask"}),
    );
    assert_eq!(asked["conflicts"], json!(["Shop steel"]));
    assert_eq!(asked["added"], json!([]));
    assert!(named(&doc, "Brass CZ121").is_null());
    // Keep (the default): the design's Shop steel stays as it was; the
    // invalid row is reported with its line and reason.
    let kept = command(
        &mut doc,
        json!({"cmd": "import_materials", "text": csv, "format": "csv"}),
    );
    assert_eq!(kept["kept"], json!(["Shop steel"]));
    assert_eq!(kept["added"].as_array().unwrap().len(), 1);
    assert_eq!(kept["errors"].as_array().unwrap().len(), 1);
    assert_eq!(kept["errors"][0]["row"], 4);
    assert_eq!(kept["errors"][0]["name"], "Broken");
    let message = kept["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("Yield strength must be greater than zero"),
        "{message}"
    );
    assert!(
        named(&doc, "Shop steel")["properties"]
            .get("yield_strength")
            .is_none()
    );
    assert!(close(
        &named(&doc, "Brass CZ121")["properties"]["poissons_ratio"],
        0.34
    ));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(named(&doc, "Brass CZ121").is_null());

    // Replace: the file's values over the design's, the others kept.
    let replaced = command(
        &mut doc,
        json!({"cmd": "import_materials", "text": csv, "format": "csv", "conflict": "replace"}),
    );
    assert_eq!(replaced["replaced"].as_array().unwrap().len(), 1);
    let steel = named(&doc, "Shop steel");
    assert_eq!(steel["properties"]["yield_strength"], 250.0);
    assert_eq!(steel["properties"]["youngs_modulus"], 210000.0);
    assert_eq!(steel["properties"]["poissons_ratio"], 0.3);
    assert_eq!(steel["density"], 7.85);
    command(&mut doc, json!({"cmd": "undo"}));

    // Keep both: the file's beside the design's, numbered.
    let both = command(
        &mut doc,
        json!({"cmd": "import_materials", "text": csv.replace("Shop steel,,", "Shop steel,7.9,"),
               "format": "csv", "conflict": "keep_both"}),
    );
    assert_eq!(both["added"].as_array().unwrap().len(), 2);
    assert_eq!(
        named(&doc, "Shop steel (2)")["properties"]["yield_strength"],
        250.0
    );
    assert!(
        named(&doc, "Shop steel")["properties"]
            .get("yield_strength")
            .is_none()
    );
    command(&mut doc, json!({"cmd": "undo"}));

    // A built-in's name replaced: the design's own in its place.
    let steel_csv = "name,yield_strength [psi]\r\nSteel,36000\r\n";
    command(
        &mut doc,
        json!({"cmd": "import_materials", "text": steel_csv, "format": "csv", "conflict": "replace"}),
    );
    let steel = material(&doc, "steel");
    assert_eq!(steel["built_in"], false);
    assert_eq!(steel["name"], "Steel");
    assert!(close(
        &steel["properties"]["yield_strength"],
        248.211_262_554_061
    ));

    // A file that cannot be read is refused whole; a conflict choice
    // must be one of the three.
    let error = refused(
        &mut doc,
        json!({"cmd": "import_materials", "text": "name,density\r\nX,1\r\n", "format": "csv"}),
    );
    assert!(error.contains("states no unit"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "import_materials", "text": csv, "format": "csv", "conflict": "merge"}),
    );
    assert!(error.contains("keep_both or ask"), "{error}");
}

/// Keep Both numbers a name that differs from the design's only in case,
/// as the clash is found (mitcad#1315): `steel` beside the built-in
/// `Steel` is `steel (2)`.
#[test]
fn keep_both_numbers_a_name_that_differs_only_in_case() {
    let mut doc = block();
    let both = command(
        &mut doc,
        json!({"cmd": "import_materials", "text": "name,density [g/cm3]\r\nsteel,7.9\r\n",
               "format": "csv", "conflict": "keep_both"}),
    );
    assert_eq!(both["added"].as_array().unwrap().len(), 1, "{both}");
    let added = named(&doc, "steel (2)");
    assert!(close(&added["density"], 7.9), "{added}");
    assert!(named(&doc, "steel").is_null());
    assert_eq!(material(&doc, "steel")["name"], "Steel");
}

/// mitcad#1706: common woods and panels are built in, of the class Wood,
/// with the dataset's values and looks; a body of the oak gets its mass
/// from the oak's density; a design's own material of a built-in wood's
/// name (made from the dataset before) still opens and changes.
#[test]
fn common_woods_and_panels_are_built_in() {
    let mut doc = block();
    let all = query(&doc, json!({"query": "materials"}));
    let woods: Vec<&Value> = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["class"] == "wood")
        .collect();
    assert!(woods.iter().all(|w| w["built_in"] == true), "{all}");
    let ids: Vec<&Value> = woods.iter().map(|w| &w["id"]).collect();
    assert_eq!(
        ids,
        [
            "wood_balsa",
            "wood_spruce",
            "wood_pine",
            "wood_oak",
            "wood_birch",
            "plywood_birch",
            "mdf_raw"
        ]
    );
    // One whole row; the others' values are checked where they are, in the
    // model's `material`.
    let oak = woods[3];
    assert_eq!(oak["name"], "Wood - Oak");
    assert!(close(&oak["density"], 0.755), "{oak}");
    assert!(
        close(&oak["properties"]["youngs_modulus"], 12_150.0),
        "{oak}"
    );
    assert_eq!(oak["appearance"], "wood_oak");
    assert_eq!(oak["reference"]["source"], "The Wood Database");

    // A body of the oak: the oak's density, its mass from it (the mock
    // kernel measures the box).
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "wood_oak"}),
    );
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    let properties = query(&doc, json!({"query": "properties"}));
    let body = &properties["bodies"][0];
    assert_eq!(body["material"], "wood_oak", "{properties}");
    assert!(close(&body["density"], 0.755), "{properties}");
    let volume = body["volume"].as_f64().unwrap();
    assert!(volume > 0.0, "{properties}");
    assert!(close(&body["mass"], volume / 1e6 * 0.755), "{properties}");
    // Saved and opened again, it is still the oak.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // A design's own `Wood - Oak` from before (as a design file of an
    // earlier version holds it) opens unchanged and still changes; a new
    // one of a built-in's name is refused as before.
    let mut own = block();
    let id = command(
        &mut own,
        json!({"cmd": "create_material", "name": "Oak of before", "density": 0.75,
               "class": "wood"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = own.to_json().replace("Oak of before", "Wood - Oak");
    let mut opened = Document::from_json(&before, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), before);
    assert_eq!(material(&opened, &id)["name"], "Wood - Oak");
    assert_eq!(material(&opened, "wood_oak")["name"], "Wood - Oak");
    command(
        &mut opened,
        json!({"cmd": "edit_material", "id": id, "density": 0.76}),
    );
    assert!(close(&material(&opened, &id)["density"], 0.76));
    let error = refused(
        &mut opened,
        json!({"cmd": "create_material", "name": "Wood - Pine", "density": 0.5}),
    );
    assert!(error.contains("a material is named Wood - Pine"), "{error}");
}

/// mitcad#1706: several materials of the dataset made at once, as one undo
/// step; a name there already (a built-in wood's, a design's own, one
/// named twice) is skipped and said; an entry the dataset lacks refuses
/// the whole; into a library likewise, one undo step for its files.
#[test]
fn dataset_materials_are_made_at_once_and_names_there_skipped() {
    let mut doc = block();
    let depth = doc.undo_depth();
    let made = command(
        &mut doc,
        json!({"cmd": "create_dataset_materials",
               "entries": ["panel/plywood_eucalyptus", "panel/plywood_pine",
                           "panel/plywood_spruce"]}),
    );
    assert_eq!(made["skipped"], json!([]), "{made}");
    let added: Vec<String> = made["added"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(added.len(), 3, "{made}");
    for (id, name, look) in [
        (&added[0], "Plywood - eucalyptus", "plywood_eucalyptus"),
        (&added[1], "Plywood - pine", "plywood_pine"),
        (&added[2], "Plywood - spruce", "plywood_spruce"),
    ] {
        let wood = material(&doc, id);
        assert_eq!(wood["name"], name, "{wood}");
        assert_eq!(wood["class"], "wood", "{wood}");
        assert_eq!(wood["appearance"], look, "{wood}");
        assert_eq!(wood["built_in"], false, "{wood}");
        // Each with its own source.
        assert!(wood["reference"]["source"].is_string(), "{wood}");
    }
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(undo_label(&doc), "Create Materials");

    // The built-in birch plywood and oak, a pine plywood made above and a
    // walnut named twice: only the first walnut is made.
    let again = command(
        &mut doc,
        json!({"cmd": "create_dataset_materials",
               "entries": ["panel/plywood_birch", "wood/oak", "panel/plywood_pine",
                           "wood/walnut", "wood/walnut"]}),
    );
    assert_eq!(again["added"].as_array().unwrap().len(), 1, "{again}");
    assert_eq!(
        again["skipped"],
        json!([
            "Plywood - birch",
            "Wood - Oak",
            "Plywood - pine",
            "Wood - Walnut"
        ])
    );
    assert_eq!(undo_label(&doc), "Create Material Wood - Walnut");
    // All of them there already: nothing made, no undo step.
    let none = command(
        &mut doc,
        json!({"cmd": "create_dataset_materials", "entries": ["wood/walnut"]}),
    );
    assert_eq!(none["added"], json!([]));
    assert_eq!(none["skipped"], json!(["Wood - Walnut"]));
    assert_eq!(doc.undo_depth(), depth + 2);
    // One undo takes the three plywoods away together.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.undo_depth(), depth);
    assert!(named(&doc, "Plywood - pine").is_null());

    let error = refused(
        &mut doc,
        json!({"cmd": "create_dataset_materials",
               "entries": ["wood/walnut", "nothing/at/all"]}),
    );
    assert!(error.contains("no material nothing/at/all"), "{error}");
    assert!(named(&doc, "Wood - Walnut").is_null());
    let error = refused(
        &mut doc,
        json!({"cmd": "create_dataset_materials", "entries": []}),
    );
    assert!(error.contains("at least one"), "{error}");

    // Into the project's library: a file each, one undo step, the built-in
    // name skipped there too.
    let root = mitcad_model::testing::unique_temp_path("dataset-materials");
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let folder = mitcad_model::print_library::project_library(&project);
    let path = project.to_string_lossy().to_string();
    let depth = doc.undo_depth();
    let made = command(
        &mut doc,
        json!({"cmd": "create_dataset_materials", "library": "project", "project": path,
               "entries": ["panel/plywood_birch", "wood/cedar", "wood/teak"]}),
    );
    assert_eq!(made["skipped"], json!(["Plywood - birch"]), "{made}");
    let files: Vec<std::path::PathBuf> = made["added"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| folder.join(format!("materials/{}.json", id.as_str().unwrap())))
        .collect();
    assert_eq!(files.len(), 2, "{made}");
    assert!(files.iter().all(|file| file.exists()), "{files:?}");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(undo_label(&doc), "Create Materials");
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(files.iter().all(|file| !file.exists()), "{files:?}");
}

/// mitcad#7235: a European grade is found through the query by its short
/// name, its number and its American counterpart, the grades of one region
/// alone when asked, each value with what it is and its source; a material
/// made from it keeps its values and its source, is found by the same names
/// in the lists of materials, and is the same after saving and opening, and
/// after a JSON and a CSV file.
#[test]
fn a_european_grade_is_found_made_kept_and_exchanged() {
    let mut doc = block();
    let ids = |doc: &Document<MockKernel>, search: &str, region: Option<&str>| -> Vec<String> {
        let mut asked = json!({"query": "material_dataset", "search": search});
        if let Some(region) = region {
            asked["region"] = json!(region);
        }
        query(doc, asked)["materials"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap().to_owned())
            .collect()
    };
    for search in ["S355J2", "1.0577", "st 52-3"] {
        assert_eq!(ids(&doc, search, None), ["en_steel/s355j2"], "{search}");
    }
    let any = ids(&doc, "304", None);
    let european = ids(&doc, "304", Some("european"));
    let american = ids(&doc, "304", Some("american"));
    assert_eq!(european, ["en_stainless/1_4301", "en_stainless/1_4307"]);
    assert_eq!(
        american,
        [
            "stainlesssteel/aisi_304/default",
            "stainlesssteel/aisi_304l/default"
        ]
    );
    assert_eq!(any.len(), european.len() + american.len());
    // The regions' grades and those of none are all there are.
    let all = query(&doc, json!({"query": "material_dataset"}));
    let count = |region: Value| {
        let of = |m: &&Value| m["region"] == region;
        all["materials"]
            .as_array()
            .unwrap()
            .iter()
            .filter(of)
            .count()
    };
    assert_eq!(
        count(json!("american")),
        ids(&doc, "", Some("american")).len()
    );
    assert_eq!(
        count(json!("european")),
        ids(&doc, "", Some("european")).len()
    );
    assert_eq!(count(Value::Null), 7 + 17);
    let error = doc
        .query(&json!({"query": "material_dataset", "region": "nowhere"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("european or american"), "{error}");

    // What each value is, and its source in words.
    let found = query(
        &doc,
        json!({"query": "material_dataset", "search": "1.0577"}),
    );
    let entry = &found["materials"][0];
    let yields = &entry["values"]["yield_strength"];
    assert_eq!(
        (&yields["kind"], &yields["of"], &yields["to"]),
        (&json!("minimum"), &json!("thickness"), &json!(16.0)),
        "{entry}"
    );
    assert!(
        yields["source"].as_str().unwrap().contains("https://"),
        "{entry}"
    );
    assert_eq!(entry["values"]["density"]["kind"], "typical");
    assert_eq!(entry["missing"], json!(["max_service_temperature"]));
    assert_eq!(entry["appearance"], "steel_satin");

    // Made in the design: a copy of its own.
    let id = command(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "en_steel/s355j2"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let made = material(&doc, &id);
    assert_eq!(made["name"], "S355J2");
    assert_eq!(made["class"], "metal");
    assert_eq!(made["appearance"], "steel_satin");
    assert_eq!(made["properties"], entry["properties"]);
    assert_eq!(made["reference"], entry["reference"]);
    assert_eq!(made["reference"]["material"], "S355J2 (1.0577)");
    assert!(
        made["reference"]["grade"]
            .as_str()
            .unwrap()
            .contains("up to 16 mm thick"),
        "{made}"
    );
    // The lists of materials say what else it is found by.
    for by_place in [false, true] {
        let items = query(
            &doc,
            json!({"query": "library_items", "kind": "material", "by_place": by_place}),
        );
        let items = items["items"].as_array().unwrap();
        let named = |name: &str| items.iter().find(|i| i["name"] == name).unwrap();
        assert_eq!(named("S355J2")["other_names"], entry["other_names"]);
        assert!(named("Steel").get("other_names").is_none());
    }

    // A body of it: its mass by its density (the mock kernel measures it).
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": id}),
    );
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    let properties = query(&doc, json!({"query": "properties"}));
    let body = &properties["bodies"][0];
    let volume = body["volume"].as_f64().unwrap();
    assert!(volume > 0.0, "{properties}");
    assert!(close(&body["mass"], volume / 1e6 * 7.85), "{properties}");

    // Saved and opened again.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(material(&loaded, &id), material(&doc, &id));

    // Exported and imported into another design, in both formats and unit
    // systems.
    for (format, units) in [("json", "metric"), ("csv", "metric"), ("csv", "imperial")] {
        let file = query(
            &doc,
            json!({"query": "export_materials", "format": format, "ids": [id], "units": units}),
        );
        let mut other = block();
        let imported = command(
            &mut other,
            json!({"cmd": "import_materials", "format": format, "text": file["text"]}),
        );
        assert_eq!(imported["errors"], json!([]), "{imported}");
        let back = named(&other, "S355J2");
        assert_eq!(back["reference"], made["reference"], "{format} {units}");
        assert_eq!(back["class"], "metal");
        for (key, value) in made["properties"].as_object().unwrap() {
            let value = value.as_f64().unwrap();
            assert!(
                (back["properties"][key].as_f64().unwrap() - value).abs() <= 1e-6 * value,
                "{format} {units} {key}: {back}"
            );
        }
    }
}

/// mitcad#7235: the built-in materials keep the values of their American
/// grades, and none of them is a European one.
#[test]
fn the_built_in_materials_are_as_before_the_european_grades() {
    let doc = block();
    for m in query(&doc, json!({"query": "materials"}))
        .as_array()
        .unwrap()
    {
        assert_ne!(
            m["reference"]["source"], "MitCad European material grades",
            "{m}"
        );
    }
    let steel = material(&doc, "steel");
    assert_eq!(steel["density"], 7.85);
    assert_eq!(steel["reference"]["material"], "ASTM_A36");
}
