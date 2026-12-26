// SPDX-License-Identifier: MIT
//! The material new designs start with (mitcad#6570, Preferences › Design ›
//! Default material): a built-in material or one of My library as the
//! default material of a new design's root, whatever its preset, as its
//! initial state (no undo step, not modified); a body without a material of
//! its own is made of it and shows its appearance. Steel names nothing, and
//! a material that is not there is an error.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::expr::LengthUnit;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::policy::DesignPreset;
use mitcad_model::print_library::{set_user_library, user_library};
use mitcad_model::project_policy::StartPreset;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::{Document, SketchDisplay, StartMaterial};
use mitcad_model_api::DocumentApi;

const PRESETS: [DesignPreset; 4] = [
    DesignPreset::Hybrid,
    DesignPreset::Assembly,
    DesignPreset::Component,
    DesignPreset::DrawingOnly,
];

fn new_design(preset: DesignPreset, material: Option<&StartMaterial>) -> Document<MockKernel> {
    Document::new_design_with_material(
        MockKernel::default(),
        LengthUnit::Millimetre,
        StartPreset::BuiltIn(preset),
        &SketchDisplay::default(),
        false,
        material,
    )
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A block in the active component; its row of the `bodies` query.
fn block(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 20, "width": 10, "height": 5, "operation": "new_body"}}),
    );
    let bodies = query(doc, json!({"query": "bodies"}));
    bodies.as_array().unwrap().last().unwrap().clone()
}

/// My library's folder is one for the process: put back when dropped.
struct Library(Option<PathBuf>);

impl Drop for Library {
    fn drop(&mut self) {
        set_user_library(self.0.take());
    }
}

/// My library in a folder of the test's own, with the PLA `shop-pla` that
/// carries its own orange.
fn library() -> Library {
    let folder = unique_temp_dir("start-material-6570");
    let restore = Library(user_library());
    let materials = folder.join("materials");
    std::fs::create_dir_all(&materials).unwrap();
    let item = json!({"format": "mitcad-print-item", "version": 1,
        "material": {"id": "shop-pla", "name": "Shop PLA", "density": 1.24, "version": 3,
                     "appearance": "shop_orange", "filament": {"filament_type": "PLA"}},
        "appearance": {"id": "shop_orange", "name": "Shop orange",
                       "base_color": [1.0, 0.4, 0.0]}});
    std::fs::write(materials.join("shop-pla.json"), item.to_string()).unwrap();
    set_user_library(Some(folder));
    restore
}

#[test]
fn every_preset_starts_with_a_built_in_material() {
    let pla = StartMaterial::find("mitcad/pla")
        .unwrap()
        .expect("not steel");
    for preset in PRESETS {
        let doc = new_design(preset, Some(&pla));
        assert_eq!(
            doc.component_material(ComponentUid::ROOT),
            Some("pla"),
            "{preset:?}"
        );
        // Named by its id, as a choice of it in the Material tool.
        assert!(doc.custom_materials().is_empty(), "{preset:?}");
        assert_eq!(doc.undo_depth(), 0, "{preset:?}");
        assert!(!doc.is_modified(), "{preset:?}");
    }
}

#[test]
fn steel_leaves_a_new_design_as_it_was() {
    for key in ["", "mitcad/steel"] {
        assert_eq!(StartMaterial::find(key).unwrap(), None, "{key:?}");
    }
    for preset in PRESETS {
        let before = Document::new_design_start(
            MockKernel::default(),
            LengthUnit::Millimetre,
            StartPreset::BuiltIn(preset),
            &SketchDisplay::default(),
            false,
        );
        let now = new_design(preset, None);
        assert_eq!(now.to_json(), before.to_json(), "{preset:?}");
        assert_eq!(now.component_material(ComponentUid::ROOT), None);
    }
}

#[test]
fn a_material_that_cannot_be_used_is_an_error() {
    for key in [
        "mitcad/no-such-material",
        "project/shop-pla",
        "design/custom1",
        "user/",
        "pla",
    ] {
        assert!(StartMaterial::find(key).is_err(), "{key}");
    }
}

/// The only test of this crate that sets My library's folder.
#[test]
fn a_material_of_my_library_is_copied_in_and_shown() {
    let _library = library();
    let pla = StartMaterial::find("user/shop-pla")
        .unwrap()
        .expect("a library's material");
    for preset in PRESETS {
        let doc = new_design(preset, Some(&pla));
        let id = doc.component_material(ComponentUid::ROOT).unwrap();
        let [copy] = doc.custom_materials() else {
            panic!("{preset:?}: one copy");
        };
        assert_eq!(copy.id, id, "{preset:?}");
        assert_eq!(copy.name, "Shop PLA");
        // Where it came from, for the library's later versions.
        let origin = copy.origin.as_ref().expect("its origin");
        assert_eq!(
            (origin.library.as_str(), origin.id.as_str(), origin.version),
            ("user", "shop-pla", Some(3))
        );
        assert_eq!(doc.undo_depth(), 0, "{preset:?}");
        assert!(!doc.is_modified(), "{preset:?}");
    }

    // A new body is made of it and shows its appearance; neither is the
    // body's own.
    let mut doc = new_design(DesignPreset::Hybrid, Some(&pla));
    let body = block(&mut doc);
    assert_eq!(body.get("material"), None, "{body}");
    assert_eq!(body.get("appearance"), None, "{body}");
    assert_eq!(body["component_appearance"], "shop_orange", "{body}");
    let uid = body["uid"].clone();
    let made = query(&doc, json!({"query": "body_material", "body": uid}));
    assert_eq!(made["name"], "Shop PLA", "{made}");
    assert_eq!(made["source"], "component", "{made}");
    assert_eq!(made["component"], "C0", "{made}");
    // So do the pictures and the files that keep colours.
    let id: BodyUid = uid.as_str().unwrap().parse().unwrap();
    let orange = doc.appearance("shop_orange").unwrap().display_color();
    assert_eq!(doc.body_display_colors(id).0, orange);
    assert_eq!(doc.export_look_color(id), orange);

    // Saved and read again: the same.
    let mut read = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    read.recompute();
    let again = query(&read, json!({"query": "bodies"}));
    assert_eq!(again[0]["component_appearance"], "shop_orange", "{again}");
    assert_eq!(
        read.component_material(ComponentUid::ROOT),
        doc.component_material(ComponentUid::ROOT)
    );

    // An appearance or a material of its own comes first.
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": uid, "appearance": "paint_red"}),
    );
    let bodies = query(&doc, json!({"query": "bodies"}));
    assert_eq!(bodies[0]["appearance"], "paint_red", "{bodies}");
    assert_eq!(bodies[0].get("component_appearance"), None, "{bodies}");
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": uid, "appearance": null}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": uid, "material": "brass"}),
    );
    let bodies = query(&doc, json!({"query": "bodies"}));
    assert_eq!(bodies[0].get("component_appearance"), None, "{bodies}");

    // Not in My library: an error, which the application answers with Steel.
    assert!(StartMaterial::find("user/deleted-pla").is_err());
}
