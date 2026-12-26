// SPDX-License-Identifier: MIT
//! Convert to Features keeps what names a part's bodies and its feature
//! (mitcad#6311), with the mock kernel: a component linked with options, of
//! a solid body with a painted face and a surface body, with Display States
//! that hide the surface and isolate it, the surface in a construction set,
//! an appearance on the part's feature and that feature in a selection set.
//! Converted, the Display States show and hide the new bodies, the sets
//! hold the new items and the faces show the appearance, saved and opened
//! too, and undo gives the part all of them back.

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::features::{OccurrencePath, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::{ConstructionMember, Document, Isolated, SetMember};

use super::purchased_inserted_tests::base;
use super::purchased_items_tests::command;

const FILE: &str = "cover.mitcad";

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A cover with the option Finish: a solid body with one face painted blue,
/// and a surface body beside it.
fn cover() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Finish", "expression": "'Raw'"}),
    );
    for (y, surface) in [(0.0, false), (50.0, true)] {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, y], &num(100.0), &num(20.0))
            .unwrap()
            .region;
        let added = run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {
                "type": "extrude",
                "profiles": [{"sketch": sketch, "region": region}],
                "extent": {"type": "distance", "distance": 12.0},
                "operation": "new_body", "surface": surface}}),
        );
        if !surface {
            let feature: FeatureUid = added["uid"].as_str().unwrap().parse().unwrap();
            let solid = BodyUid::new(feature, 0);
            let face = doc.body_shape(solid).unwrap().faces[0].to_string();
            doc.set_face_appearance(solid, &[face], Some("paint_blue"))
                .unwrap();
        }
    }
    doc
}

/// The colours of a body's faces that show an appearance other than the
/// body's, by the face's place.
fn painted(doc: &Document<MockKernel>, body: BodyUid) -> BTreeMap<usize, [f64; 3]> {
    doc.body_display_colors(body).1
}

/// Every face of the body in `color`.
fn all_in(doc: &Document<MockKernel>, body: BodyUid, color: [f64; 3]) -> BTreeMap<usize, [f64; 3]> {
    let faces = doc.body_shape(body).unwrap().faces.len();
    assert!(faces > 0);
    (0..faces).map(|face| (face, color)).collect()
}

/// The bodies the view shows.
fn shown(doc: &Document<MockKernel>) -> Vec<BodyUid> {
    let mut bodies: Vec<BodyUid> = doc.shown_instances().iter().map(|i| i.body).collect();
    bodies.sort();
    bodies
}

fn sorted(mut bodies: Vec<BodyUid>) -> Vec<BodyUid> {
    bodies.sort();
    bodies
}

#[test]
fn a_converted_part_keeps_its_display_states_sets_and_appearance() {
    let dir = mitcad_model::testing::unique_temp_dir("6311-convert");
    std::fs::write(dir.join(FILE), cover().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": FILE, "link": true,
               "base": base(&dir), "parameters": {"Finish": "'Oiled'"}}),
    );
    let component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let at: OccurrenceUid = doc.assembly().occurrences_of(component).next().unwrap().uid;
    let part = doc.derived_part_of(component).expect("a derived part");
    let (solid, sheet) = (BodyUid::new(part, 0), BodyUid::new(part, 1));
    assert_eq!(
        sorted(doc.component_bodies(component)),
        vec![solid, sheet],
        "the part's bodies"
    );

    // One state hides the surface, another isolates it; then all shows.
    doc.set_body_visible(sheet, false).unwrap();
    doc.add_display_state("Closed", false).unwrap();
    doc.set_body_visible(sheet, true).unwrap();
    let isolated = |body: BodyUid| Isolated {
        body: Some(body),
        occurrence: at.to_string(),
    };
    doc.set_isolation(vec![isolated(sheet)]).unwrap();
    doc.add_display_state("Surface alone", false).unwrap();
    doc.set_isolation(Vec::new()).unwrap();
    assert_eq!(shown(&doc), vec![solid, sheet]);

    // The surface in a construction set of the component, as a design file
    // holds it: a linked component gets no new set.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["construction_sets"] = json!([
        {"name": "Guides", "component": component, "members": [{"body": sheet}]}
    ]);
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(
        doc.construction_sets()[0].members,
        vec![ConstructionMember::Body(sheet)]
    );

    // The part in one appearance: the face painted in its file shows it too
    // once its own is taken away here.
    doc.set_feature_appearance(&[part], Some("paint_red"))
        .unwrap();
    doc.clear_face_appearances(solid).unwrap();
    let red = doc.appearance("paint_red").unwrap().display_color();
    for body in [solid, sheet] {
        assert_eq!(painted(&doc, body), all_in(&doc, body, red));
    }

    // Its feature in a selection set, after its occurrence.
    let members = |feature: FeatureUid| {
        vec![
            SetMember::Occurrence {
                occurrence: OccurrencePath(vec![at]),
            },
            SetMember::Feature {
                feature,
                occurrence: OccurrencePath(vec![at]),
            },
        ]
    };
    doc.add_selection_set(Some("Covers"), members(part))
        .unwrap();
    let before = doc.to_json();

    let reply = run(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": component.to_string()}),
    );
    let made = |old: BodyUid| -> BodyUid {
        reply["bodies"][old.to_string()]
            .as_str()
            .unwrap_or_else(|| panic!("{old}: {reply}"))
            .parse()
            .unwrap()
    };
    let (new_solid, new_sheet) = (made(solid), made(sheet));
    assert_ne!(new_solid.feature, part);
    assert_ne!(new_sheet.feature, new_solid.feature);

    let check = |doc: &mut Document<MockKernel>| {
        // The sets hold the new items.
        let sets = doc.construction_sets();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].members, vec![ConstructionMember::Body(new_sheet)]);
        let sets = doc.selection_sets();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].members, members(new_solid.feature));
        // Every face is red still: by the two extrusions, not the sketches.
        for body in [new_solid, new_sheet] {
            assert_eq!(painted(doc, body), all_in(doc, body, red));
        }
        let mut linked: Vec<FeatureUid> = doc
            .feature_appearances()
            .into_iter()
            .map(|(feature, _)| feature)
            .collect();
        linked.sort();
        let mut extrusions = vec![new_solid.feature, new_sheet.feature];
        extrusions.sort();
        assert_eq!(linked, extrusions);
        // The Display States show and hide the new bodies.
        let both = sorted(vec![new_solid, new_sheet]);
        assert_eq!(shown(doc), both);
        doc.apply_display_state("Closed").unwrap();
        assert_eq!(shown(doc), vec![new_solid]);
        assert!(!doc.body_attributes(new_sheet).visible);
        doc.apply_display_state("Surface alone").unwrap();
        assert_eq!(shown(doc), vec![new_sheet]);
        assert_eq!(doc.isolation(), vec![isolated(new_sheet)]);
        doc.undo().unwrap();
        doc.undo().unwrap();
        assert_eq!(shown(doc), both);
    };
    check(&mut doc);
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    check(&mut opened);

    // One step back: the part has all of them again.
    assert_eq!(doc.undo().as_deref(), Some("Convert to Features"));
    assert_eq!(doc.to_json(), before);
    for body in [solid, sheet] {
        assert_eq!(painted(&doc, body), all_in(&doc, body, red));
    }
    assert_eq!(
        doc.construction_sets()[0].members,
        vec![ConstructionMember::Body(sheet)]
    );
    assert_eq!(doc.selection_sets()[0].members, members(part));
    doc.apply_display_state("Closed").unwrap();
    assert_eq!(shown(&doc), vec![solid]);
    doc.apply_display_state("Surface alone").unwrap();
    assert_eq!(shown(&doc), vec![sheet]);
    mitcad_model::testing::remove_temp(&dir);
}
