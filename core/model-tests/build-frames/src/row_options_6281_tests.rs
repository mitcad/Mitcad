// SPDX-License-Identifier: MIT
//! A Build member's option given in `parameters` chooses its table row as
//! the row's name does (mitcad#6281): `build_place`, `build_edit` and a
//! member by two points placed anew, with the mock kernel and a timber in
//! memory whose Size sets the columns W and T, with a section and a
//! standard per row.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{LibraryRequest, LibraryRow, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

/// The timber's rows: its Size, W and T (mm) and the standard it is made to.
const ROWS: [(&str, f64, f64, &str); 3] = [
    ("48x98", 98.0, 48.0, "EN 336"),
    ("48x148", 148.0, 48.0, "EN 338"),
    ("73x223", 223.0, 73.0, "EN 1912"),
];

fn row(size: &str) -> (f64, f64, &'static str) {
    let (_, w, t, standard) = ROWS.iter().find(|row| row.0 == size).unwrap();
    (*w, *t, standard)
}

/// The timber's design: W x T, L long, only in the rows of its table.
fn timber() -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [
        ("Size", "'48x98'"),
        ("W", "98 mm"),
        ("T", "48 mm"),
        ("L", "3000 mm"),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        )
        .unwrap();
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("W".into()),
            &ValueInput::Name("T".into()),
        )
        .unwrap()
        .region;
    let solid = doc
        .add_feature(
            &def(
                json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                        "extent": {"type": "distance", "distance": "L"}, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    let along = [0.0, 0.0, 1.0];
    fixed_frame(
        &mut doc,
        "end_a",
        [0.0; 3],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
    );
    doc.add_feature(
        &def(
            json!({"type": "joint_origin", "geometry": {"body": format!("{solid}.b0"),
                    "face": format!("{solid}:end({region})")}}),
        ),
        Some("mount:end_b"),
    )
    .unwrap();
    for (name, origin, z) in [
        ("face_xp", [98.0, 24.0, 0.0], [1.0, 0.0, 0.0]),
        ("face_xn", [0.0, 24.0, 0.0], [-1.0, 0.0, 0.0]),
        ("face_yp", [49.0, 48.0, 0.0], [0.0, 1.0, 0.0]),
        ("face_yn", [49.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
    ] {
        fixed_frame(&mut doc, name, origin, z, along);
    }
    let rows: Vec<Value> = ROWS
        .iter()
        .map(|(size, w, t, _)| {
            json!({"name": size, "values": {"Size": format!("'{size}'"),
                   "W": format!("{w} mm"), "T": format!("{t} mm")}})
        })
        .collect();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Size"], "closed": true, "parameters": ["W", "T"],
            "default": "48x98", "rows": rows}}),
    )
    .unwrap();
    doc.recompute();
    all_ok(&doc);
    doc.to_json()
}

/// The library in memory: the timber with its rows' standards.
struct Library(TestLibrary);

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let mut source = self.0.library_source(request)?;
        source.standard = "EN 336 / EN 338 / EN 1912".to_owned();
        for (size, _, _, standard) in ROWS {
            let row = LibraryRow {
                standards: vec![standard.to_owned()],
                ..LibraryRow::default()
            };
            source.rows.insert(size.to_owned(), row);
        }
        Ok(source)
    }
}

fn design_with_timber() -> Document<MockKernel> {
    let mut build = board_build(98.0, 48.0, "planed");
    build["rows"] = json!({});
    for (size, w, t, _) in ROWS {
        build["rows"][size] =
            json!({"section": {"width": format!("{w} mm"), "height": format!("{t} mm")}});
    }
    let mut library = TestLibrary::default();
    library.parts.insert(
        ("timber".into(), V1.into()),
        Part {
            text: timber(),
            build: Some(build),
            part_number: String::new(),
            name: "Timber".into(),
            designation: "{standard} timber {config}".into(),
        },
    );
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library(library))));
    doc
}

/// The timber's part input with the fields given.
fn timber_part(fields: Value) -> Value {
    let mut selected = part("timber");
    for (name, value) in fields.as_object().unwrap() {
        selected[name.as_str()] = value.clone();
    }
    selected
}

/// Whether the member is the timber of the row `size`, `length` long: its
/// box, its row, that row's section, and its designation, also in the parts
/// list.
#[track_caller]
fn assert_member(doc: &Document<MockKernel>, member: ComponentUid, size: &str, length: f64) {
    let (w, t, standard) = row(size);
    let bounds = doc.part_bounds(member).unwrap();
    let made: [f64; 3] = std::array::from_fn(|i| bounds.max[i] - bounds.min[i]);
    assert!(close(made, [w, t, length]), "{size}: {made:?}");
    let info = doc.part_info(member).unwrap();
    assert_eq!(info.config().as_deref(), Some(size));
    let [width, height] = info.meta.section_size().unwrap();
    assert!(
        close([width, height, 0.0], [w, t, 0.0]),
        "{width} x {height}"
    );
    let designation = format!("{standard} timber {size}");
    assert_eq!(
        info.designation(doc.parameters()).as_deref(),
        Some(designation.as_str())
    );
    let rows = query(doc, json!({"query": "parts_list"}))["rows"].clone();
    assert_eq!(rows[0]["designation"], json!(designation), "{rows}");
}

#[test]
fn a_member_placed_by_its_option_is_the_rows_member() {
    for (size, _, _, standard) in ROWS {
        let given = json!({"Size": format!("'{size}'")});
        // By the row's name, by the part's option and by the command's own.
        for fields in [
            json!({"part": timber_part(json!({"config": size}))}),
            json!({"part": timber_part(json!({"parameters": given}))}),
            json!({"part": timber_part(json!({})), "parameters": given}),
        ] {
            let mut doc = design_with_timber();
            let mut fields = fields;
            fields["at"] = json!({"point": [0, 0, 0]});
            fields["length"] = json!(600);
            // The preview names it as the member placed is named.
            let mut asked = fields.clone();
            asked["query"] = json!("build_preview");
            let shown = query(&doc, asked);
            let wanted = json!(format!("{standard} timber {size}"));
            assert_eq!(shown["problems"], json!([]), "{shown}");
            assert_eq!(shown["designation"], wanted, "{shown}");
            let placed = place(&mut doc, fields);
            all_ok(&doc);
            assert_eq!(placed["name"], wanted, "{placed}");
            assert_member(&doc, component(&placed), size, 600.0);
        }
    }
}

#[test]
fn build_edit_takes_the_values_of_the_row_an_option_chooses() {
    let mut doc = design_with_timber();
    let placed = place(
        &mut doc,
        json!({"part": timber_part(json!({"parameters": {"Size": "'48x148'"}})),
               "at": {"point": [0, 0, 0]}, "length": 600}),
    );
    let member = component(&placed);
    for (size, fields) in [
        ("73x223", json!({"parameters": {"Size": "'73x223'"}})),
        ("48x98", json!({"config": "48x98"})),
        ("48x148", json!({"parameters": {"Size": "'48x148'"}})),
        ("73x223", json!({"config": "73x223"})),
    ] {
        let mut edit = fields;
        edit["cmd"] = json!("build_edit");
        edit["component"] = json!(member);
        command(&mut doc, edit).unwrap();
        all_ok(&doc);
        assert_member(&doc, member, size, 600.0);
    }
}

#[test]
fn a_member_by_two_points_keeps_the_row_its_option_chose() {
    let mut doc = design_with_timber();
    let placed = place(
        &mut doc,
        json!({"part": timber_part(json!({"parameters": {"Size": "'48x148'"}})),
               "at": {"point": [0, 0, 0]}, "to": {"point": [1000, 0, 0]}, "lie": "flat"}),
    );
    let member = component(&placed);
    all_ok(&doc);
    assert_member(&doc, member, "48x148", 1000.0);
    // Edited to another row and placed anew: that row, not the first.
    for fields in [
        json!({"parameters": {"Size": "'73x223'"}}),
        json!({"lie": "edge"}),
    ] {
        let mut edit = fields;
        edit["cmd"] = json!("build_edit");
        edit["component"] = json!(member);
        command(&mut doc, edit).unwrap();
        all_ok(&doc);
        assert_member(&doc, member, "73x223", 1000.0);
    }
    // Both in one edit.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": member, "lie": "flat",
               "parameters": {"Size": "'48x98'"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_member(&doc, member, "48x98", 1000.0);
}

#[test]
fn values_no_row_has_together_are_refused_with_the_options_name() {
    let mut doc = design_with_timber();
    let before = doc.to_json();
    let mut fields = json!({"cmd": "build_place", "at": {"point": [0, 0, 0]}, "length": 600});
    fields["part"] = timber_part(json!({"parameters": {"Size": "'48x120'"}}));
    let why = command(&mut doc, fields.clone()).unwrap_err();
    assert!(
        why.contains("no row of its table has Size 48x120 (its rows have 48x98, 48x148, 73x223)"),
        "{why}"
    );
    fields["part"] = timber_part(json!({"parameters": {"Size": "'48x148'", "W": "98 mm"}}));
    let why = command(&mut doc, fields.clone()).unwrap_err();
    assert!(
        why.contains("W 98 mm does not go with Size 48x148: that row has W 148 mm"),
        "{why}"
    );
    assert_eq!(doc.to_json(), before, "a refusal must leave the design");

    fields["part"] = timber_part(json!({"parameters": {"Size": "'48x148'"}}));
    let member = component(&command(&mut doc, fields).unwrap());
    let before = doc.to_json();
    for (parameters, reason) in [
        (json!({"Size": "'48x120'"}), "has Size 48x120"),
        (
            json!({"Size": "'73x223'", "T": "48 mm"}),
            "T 48 mm does not go with Size 73x223",
        ),
    ] {
        let why = command(
            &mut doc,
            json!({"cmd": "build_edit", "component": member, "parameters": parameters}),
        )
        .unwrap_err();
        assert!(why.contains(reason), "{why}");
    }
    assert_eq!(doc.to_json(), before, "a refusal must leave the design");
    assert_member(&doc, member, "48x148", 600.0);
}
