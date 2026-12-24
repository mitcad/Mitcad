// SPDX-License-Identifier: MIT
//! New Component's In Its Own File (mitcad#6002) as the app runs it: an
//! empty component made with the Component preset (`create_component` with
//! `policy: "part"`), written as a design of its own and replaced by a link
//! to it (`save_component_as_design` with `replace`), the two one undo step
//! (`merge_undo`). In an Assembly design the new file's root has the
//! Component policy, the component is linked from it where New Component
//! placed it, and one undo takes the link and the occurrence back; the
//! written file stays.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::features::FeatureDef;
use mitcad_model::file::design_preset_of_text;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::{DesignPreset, Policy};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// The commands New Component runs with In Its Own File checked, as one
/// undo step named as New Component names it: the component's and the
/// occurrence's uids.
fn new_component_in_own_file(
    doc: &mut Document<MockKernel>,
    name: &str,
    policy: &str,
    path: &std::path::Path,
    base: &std::path::Path,
) -> (ComponentUid, OccurrenceUid) {
    let depth = doc.undo_depth();
    let made = command(
        doc,
        json!({"cmd": "create_component", "name": name, "policy": policy, "activate": false}),
    );
    let saved = command(
        doc,
        json!({"cmd": "save_component_as_design", "component": name, "path": path,
               "base": base, "replace": true}),
    );
    assert_eq!(saved["replaced"], true, "{saved}");
    command(
        doc,
        json!({"cmd": "merge_undo", "depth": depth,
               "label": format!("New Component {name} in Its Own File")}),
    );
    let component = made["component"].as_str().unwrap().parse().unwrap();
    let occurrence = made["occurrence"].as_str().unwrap().parse().unwrap();
    (component, occurrence)
}

#[test]
fn an_empty_component_in_its_own_file_is_one_undo_step() {
    let dir = mitcad_model::testing::unique_temp_dir("6002-own-file");
    let mut doc = Document::new_design_from_preset(
        MockKernel::default(),
        LengthUnit::Millimetre,
        DesignPreset::Assembly,
    );
    let depth = doc.undo_depth();
    let path = dir.join("Component1.mitcad");

    let (component, occurrence) =
        new_component_in_own_file(&mut doc, "Component1", "part", &path, &dir);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");

    // The new file: an empty design whose root has the Component policy.
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        design_preset_of_text(&text),
        Ok(Some(DesignPreset::Component))
    );

    // The component is linked from it, placed in the root (the active
    // component), and the design stays an Assembly design; the root stays
    // active (a linked component cannot be).
    let def = doc.assembly().component(component).unwrap();
    let link = def.link.clone().unwrap();
    assert_eq!(link.path, "Component1.mitcad");
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().parent,
        ComponentUid::ROOT
    );
    assert_eq!(doc.active_component(), ComponentUid::ROOT);
    assert_eq!(doc.design_preset(), Some(DesignPreset::Assembly));
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    // Its link holds no bodies yet: the design is empty.
    let FeatureDef::Base(base) = &doc.feature(link.feature).unwrap().def else {
        panic!("the link's feature is a base feature");
    };
    assert!(base.bodies.is_empty());
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }

    // One undo takes the link and the occurrence back; the file stays.
    assert_eq!(
        doc.undo().as_deref(),
        Some("New Component Component1 in Its Own File")
    );
    assert!(doc.assembly().is_empty(), "{:?}", doc.assembly());
    assert!(path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project whose enforced design policy does not allow the Component
/// preset: the app gives the project's default preset instead, and the
/// new file's root has it.
#[test]
fn the_new_file_takes_the_preset_it_is_given() {
    let dir = mitcad_model::testing::unique_temp_dir("6002-own-file-preset");
    let mut doc = Document::new_design_from_preset(
        MockKernel::default(),
        LengthUnit::Millimetre,
        DesignPreset::Assembly,
    );
    let path = dir.join("Frame.mitcad");
    let (component, _) = new_component_in_own_file(&mut doc, "Frame", "assembly", &path, &dir);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        design_preset_of_text(&text),
        Ok(Some(DesignPreset::Assembly))
    );
    assert!(doc.assembly().component(component).unwrap().link.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Only a component that holds nothing becomes an empty link: one with a
/// sketch and no bodies to show is refused as before, and nothing changes.
#[test]
fn a_component_without_bodies_that_holds_a_sketch_is_not_replaced() {
    let dir = mitcad_model::testing::unique_temp_dir("6002-own-file-sketch");
    let mut doc = Document::new_design(MockKernel::default());
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket", "activate": true}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let depth = doc.undo_depth();
    let path = dir.join("Bracket.mitcad");
    let error = doc
        .command(
            &json!({"cmd": "save_component_as_design", "component": made["component"],
                    "path": path, "replace": true})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("has no bodies to show"), "{error}");
    assert_eq!(doc.undo_depth(), depth);
    let component: ComponentUid = made["component"].as_str().unwrap().parse().unwrap();
    assert!(doc.assembly().component(component).unwrap().link.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
