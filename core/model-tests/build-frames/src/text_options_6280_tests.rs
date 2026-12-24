// SPDX-License-Identifier: MIT
//! A library profile with text options (mitcad#6280): a beam sold in the
//! sizes HEB 200 and HEB 220 and in two steels, a closed table of the four
//! combinations. Placed with `build_place` and changed with `build_edit`,
//! its body's material follows its options as an inserted component's does,
//! and the cut list and the parts list write the texts.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryPart, ValueInput};
use mitcad_model_tests_support::test_library::*;

const S235: &str = "Steel S235JR";
const S355: &str = "Steel S355J2";

/// How the beam's library gives its material: its design binds its body's
/// to the option Material, or its `build` block names one for each row.
#[derive(Clone, Copy, PartialEq)]
enum Gives {
    BoundBody,
    BlockRows,
}

/// A design whose library has the beam: `W` x 100 mm, W by the option
/// Size, L long.
fn beams(gives: Gives) -> Document<MockKernel> {
    let mut source = Document::new(MockKernel::default());
    for (name, expression, values) in [
        ("Size", "'HEB 200'", json!(["'HEB 200'", "'HEB 220'"])),
        (
            "Material",
            "'Steel S235JR'",
            json!(["'Steel S235JR'", "'Steel S355J2'"]),
        ),
        ("L", "1000 mm", Value::Null),
        ("W", "if(Size == 'HEB 200'; 200 mm; 220 mm)", Value::Null),
    ] {
        let mut add = json!({"cmd": "add_parameter", "name": name, "expression": expression});
        if !values.is_null() {
            add["values"] = values;
        }
        command(&mut source, add).unwrap();
    }
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = source
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("W".into()),
            &ValueInput::Number(100.0),
        )
        .unwrap()
        .region;
    let solid = source
        .add_feature(
            &def(
                json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                        "extent": {"type": "distance", "distance": "L"}, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    fixed_frame(
        &mut source,
        "end_a",
        [0.0; 3],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
    );
    source
        .add_feature(
            &def(
                json!({"type": "joint_origin", "geometry": {"body": format!("{solid}.b0"),
                        "face": format!("{solid}:end({region})")}}),
            ),
            Some("mount:end_b"),
        )
        .unwrap();
    if gives == Gives::BoundBody {
        for (id, name, density) in [("s235", S235, 7.85), ("s355", S355, 7.8)] {
            command(
                &mut source,
                json!({"cmd": "create_material", "id": id, "name": name, "density": density}),
            )
            .unwrap();
        }
        command(
            &mut source,
            json!({"cmd": "set_body_material", "uid": format!("{solid}.b0"),
                   "expression": "Material"}),
        )
        .unwrap();
    }
    let mut build = profile_build("I", 8.0, 200.0, &[]);
    build["material"] = json!({"density": 7850});
    let mut rows = Vec::new();
    for (size, mass) in [("200", "61.3 kg"), ("220", "71.5 kg")] {
        for grade in ["S235JR", "S355J2"] {
            let row = format!("HEB {size} {grade}");
            rows.push(
                json!({"name": row, "part_number": format!("B{size}-{grade}"),
                       "values": {"Size": format!("'HEB {size}'"),
                                  "Material": format!("'Steel {grade}'")}}),
            );
            build["rows"][&row] = json!({"mass_per_metre": mass});
            if gives == Gives::BlockRows {
                build["rows"][&row]["material"] =
                    json!({"product": format!("steel {grade}"), "density": 7850});
            }
        }
    }
    command(
        &mut source,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Size", "Material"], "closed": true, "default": "HEB 200 S235JR",
            "rows": rows}}),
    )
    .unwrap();
    source.recompute();
    all_ok(&source);
    let mut library = TestLibrary::default();
    library.parts.insert(
        ("beam".into(), V1.into()),
        Part {
            text: source.to_json(),
            build: Some(build),
            part_number: "B".into(),
            name: "Beam".into(),
            designation: "{Size} EN 10365, {Material}, L={L}".into(),
        },
    );
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(library)));
    doc
}

/// Places the beam 500 mm long at x = `x` with `parameters`.
fn place_beam(doc: &mut Document<MockKernel>, x: f64, parameters: Value) -> Value {
    let mut selected = part("beam");
    selected["parameters"] = parameters;
    let placed = place(
        doc,
        json!({"part": selected, "at": {"point": [x, 0, 0]}, "length": 500}),
    );
    all_ok(doc);
    placed
}

fn edit_beam(doc: &mut Document<MockKernel>, beam: &Value, parameters: Value) {
    command(
        doc,
        json!({"cmd": "build_edit", "component": component(beam), "parameters": parameters}),
    )
    .unwrap();
    all_ok(doc);
}

fn body_of(doc: &Document<MockKernel>, beam: &Value) -> BodyUid {
    BodyUid::new(derived(doc, component(beam)), 0)
}

/// The name and density of the material a body has, and its appearance.
fn look_of(doc: &Document<MockKernel>, body: BodyUid) -> (String, f64, Option<String>) {
    let attributes = doc.body_attributes(body);
    let id = attributes.material.expect("the body has a material");
    let material = doc.material(&id).expect("a known material");
    (
        material.name.clone(),
        material.density,
        attributes.appearance,
    )
}

fn material_of(doc: &Document<MockKernel>, beam: &Value) -> String {
    look_of(doc, body_of(doc, beam)).0
}

fn width_of(doc: &Document<MockKernel>, beam: &Value) -> f64 {
    let bounds = doc.body_shape(body_of(doc, beam)).unwrap().bounds.unwrap();
    bounds.max[0] - bounds.min[0]
}

#[test]
fn a_beams_material_follows_its_text_option_as_an_inserted_components() {
    let mut doc = beams(Gives::BoundBody);
    let insert = |doc: &mut Document<MockKernel>, size: &str, material: &str| {
        let value = |text: &str| ValueInput::Name(text.to_owned());
        let options = InsertOptions {
            parameters: Some(BTreeMap::from([
                ("Size".to_owned(), value(&format!("'{size}'"))),
                ("Material".to_owned(), value(&format!("'{material}'"))),
                ("L".to_owned(), value("500 mm")),
            ])),
            ..InsertOptions::default()
        };
        let library_part = LibraryPart {
            library: LIBRARY.to_owned(),
            url: URL.to_owned(),
            rev: "v1.0.0".to_owned(),
            component: "beam".to_owned(),
            config: None,
            standard: String::new(),
            part: None,
        };
        let (made, _) = doc
            .insert_library_component(&library_part, &options)
            .unwrap();
        look_of(doc, doc.component_bodies(made)[0])
    };

    // Placed in S355J2, which is not the library design's own material.
    let beam = place_beam(
        &mut doc,
        0.0,
        json!({"Size": "'HEB 200'", "Material": "'Steel S355J2'"}),
    );
    let placed = look_of(&doc, body_of(&doc, &beam));
    assert_eq!((placed.0.as_str(), placed.1), (S355, 7.8));
    assert_eq!(placed, insert(&mut doc, "HEB 200", S355));

    // Another size and material: the section, the material and the name.
    edit_beam(
        &mut doc,
        &beam,
        json!({"Size": "'HEB 220'", "Material": "'Steel S235JR'"}),
    );
    let edited = look_of(&doc, body_of(&doc, &beam));
    assert_eq!((edited.0.as_str(), edited.1), (S235, 7.85));
    assert_eq!(edited, insert(&mut doc, "HEB 220", S235));
    assert!((width_of(&doc, &beam) - 220.0).abs() < 1e-6);
    // Each of the library's materials is in the design once.
    let names: Vec<&str> = doc
        .custom_materials()
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(names, [S355, S235]);
}

#[test]
fn a_changed_text_option_is_one_undo_step_with_its_material_and_name() {
    // The material bound in the library's design, or named by its build
    // block for the row the options choose.
    for gives in [Gives::BoundBody, Gives::BlockRows] {
        let mut doc = beams(gives);
        let beam = place_beam(
            &mut doc,
            0.0,
            json!({"Size": "'HEB 200'", "Material": "'Steel S355J2'"}),
        );
        let name = |doc: &Document<MockKernel>| doc.assembly().name(component(&beam));
        assert_eq!(material_of(&doc, &beam), S355);
        assert_eq!(name(&doc), "HEB 200 EN 10365, Steel S355J2, L=500");
        let undo = doc.undo_depth();
        edit_beam(&mut doc, &beam, json!({"Material": "'Steel S235JR'"}));
        assert_eq!(doc.undo_depth(), undo + 1);
        assert_eq!(material_of(&doc, &beam), S235);
        assert_eq!(name(&doc), "HEB 200 EN 10365, Steel S235JR, L=500");
        doc.undo().unwrap();
        assert_eq!(material_of(&doc, &beam), S355);
        assert_eq!(name(&doc), "HEB 200 EN 10365, Steel S355J2, L=500");
    }
}

#[test]
fn a_bound_option_moves_the_material_and_one_set_by_hand_stays() {
    let mut doc = beams(Gives::BoundBody);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Grade", "expression": "'Steel S355J2'"}),
    )
    .unwrap();
    let beam = place_beam(&mut doc, 0.0, json!({"Material": "Grade"}));
    let own = place_beam(&mut doc, 400.0, json!({"Material": "Grade"}));
    assert_eq!(material_of(&doc, &beam), S355);
    let body = body_of(&doc, &own);
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": body.to_string(), "material": "aluminum"}),
    )
    .unwrap();
    // The design's parameter changes: the beam is of the other steel, the
    // one whose material was chosen by hand keeps it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Grade", "expression": "'Steel S235JR'"}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(material_of(&doc, &beam), S235);
    assert_eq!(
        doc.body_attributes(body).material.as_deref(),
        Some("aluminum")
    );
    // The options command of inserted components does the same.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": component(&beam),
               "parameters": {"Material": "'Steel S355J2'"}}),
    )
    .unwrap();
    assert_eq!(material_of(&doc, &beam), S355);
}

#[test]
fn the_cut_list_and_the_parts_list_write_text_options_as_text() {
    let mut doc = beams(Gives::BoundBody);
    // Two rows of the table chosen by the options, a third by its name;
    // all of one length.
    place_beam(
        &mut doc,
        0.0,
        json!({"Size": "'HEB 200'", "Material": "'Steel S355J2'"}),
    );
    place_beam(
        &mut doc,
        400.0,
        json!({"Size": "'HEB 220'", "Material": "'Steel S355J2'"}),
    );
    let mut named = part("beam");
    named["config"] = json!("HEB 220 S235JR");
    place(
        &mut doc,
        json!({"part": named, "at": {"point": [800, 0, 0]}, "length": 500}),
    );
    all_ok(&doc);
    // Designation, option column, part number, mass each.
    let expected = [
        ("HEB 200", S355, "B200-S355J2", 30.65),
        ("HEB 220", S355, "B220-S355J2", 35.75),
        ("HEB 220", S235, "B220-S235JR", 35.75),
    ];
    let row_of = |rows: &Value, size: &str, material: &str| -> Value {
        let designation = format!("{size} EN 10365, {material}, L=500");
        rows.as_array()
            .unwrap()
            .iter()
            .find(|r| r["designation"] == designation.as_str())
            .unwrap_or_else(|| panic!("no row {designation}: {rows}"))
            .clone()
    };

    let cut = query(&doc, json!({"query": "build_cut_list"}));
    assert_eq!(cut["rows"].as_array().unwrap().len(), 3, "{cut}");
    for (size, material, number, mass) in expected {
        let row = row_of(&cut["rows"], size, material);
        assert_eq!(row["size"], format!("Size {size}, Material {material}"));
        assert_eq!(row["part_number"], number, "{row}");
        assert_eq!(row["quantity"], 1, "{row}");
        assert!((row["mass"].as_f64().unwrap() - mass).abs() < 1e-9, "{row}");
        // Each size and material is cut from its own stock.
        let stock = format!("Beam (Size {size}, Material {material})");
        assert!(
            cut["stock"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["designation"] == stock.as_str() && s["needed"] == 1),
            "{cut}"
        );
    }

    let parts = query(&doc, json!({"query": "parts_list"}));
    for (size, material, number, _) in expected {
        let row = row_of(&parts["rows"], size, material);
        assert_eq!(row["part_number"], number, "{row}");
        let option = |name: &str| -> Value {
            row["options"]["options"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["name"] == name)
                .unwrap_or_else(|| panic!("no option {name}: {row}"))["value"]
                .clone()
        };
        assert_eq!(option("Size"), size, "{row}");
        assert_eq!(option("Material"), material, "{row}");
    }
    // No number in a text's place and no pattern left.
    for row in cut["rows"]
        .as_array()
        .unwrap()
        .iter()
        .chain(cut["stock"].as_array().unwrap())
        .chain(parts["rows"].as_array().unwrap())
    {
        let designation = row["designation"].as_str().unwrap();
        assert!(!designation.contains(['{', '}']), "{designation}");
        assert!(
            !designation
                .split([' ', ','])
                .any(|word| word == "0" || word == "NaN"),
            "{designation}"
        );
    }
}
