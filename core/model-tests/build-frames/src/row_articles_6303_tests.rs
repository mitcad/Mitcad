// SPDX-License-Identifier: MIT
//! A Build part's standard and suppliers' articles in the parts list
//! (mitcad#6303), with the mock kernel and a library in memory whose rows
//! have both: those of the row the part is made in, chosen by the row's
//! name or by an option, at `build_place` and after `build_edit`; none
//! when its values match no row.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{
    LibraryRequest, LibraryRow, LibrarySource, LinkResolver, SupplierPart,
};
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// The rows of every board here: the name, the standard and how many
/// articles it has. The first is the default.
const ROWS: [(&str, &str, usize); 3] = [("C16", "EN 336", 1), ("C24", "EN 338", 2), ("C30", "", 0)];

/// The row's standard and articles, as the library gives them.
fn block(name: &str) -> LibraryRow {
    let (_, standard, count) = ROWS.iter().find(|row| row.0 == name).unwrap();
    LibraryRow {
        standards: (!standard.is_empty())
            .then(|| (*standard).to_owned())
            .into_iter()
            .collect(),
        supplier_parts: (1..=*count)
            .map(|k| SupplierPart {
                supplier: "acme".to_owned(),
                supplier_name: "Acme".to_owned(),
                part_number: format!("A {name} {k}"),
                ..SupplierPart::default()
            })
            .collect(),
    }
}

/// The library in memory: its boards with their rows' standards and
/// articles.
struct Library(TestLibrary);

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let mut source = self.0.library_source(request)?;
        for (name, ..) in ROWS {
            source.rows.insert(name.to_owned(), block(name));
        }
        Ok(source)
    }
}

/// A board 98 x 48, `L` long, with a text parameter Grade and the
/// configuration table given.
fn board(table: Value) -> Part {
    let mut doc =
        Document::from_json(&board_design(98.0, 48.0, &[]), MockKernel::default()).unwrap();
    for asked in [
        json!({"cmd": "add_parameter", "name": "Grade", "expression": "'C16'"}),
        json!({"cmd": "set_configurations", "configurations": table}),
    ] {
        command(&mut doc, asked).unwrap();
    }
    Part {
        text: doc.to_json(),
        build: Some(board_build(98.0, 48.0, "planed")),
        part_number: String::new(),
        name: "Board".into(),
        designation: "Board {config}".into(),
    }
}

/// A design with the library of three boards: `graded`, whose option Grade
/// chooses the row; `lengths`, whose rows are lengths and which takes any
/// other length too; `named`, whose rows set nothing and are chosen by
/// their names.
fn design_with_boards() -> Document<MockKernel> {
    let rows = |values: [Value; 3]| {
        let row = |(k, values): (usize, Value)| json!({"name": ROWS[k].0, "values": values});
        json!(
            values
                .into_iter()
                .enumerate()
                .map(row)
                .collect::<Vec<Value>>()
        )
    };
    let graded = json!({"options": ["Grade"], "closed": true, "default": "C16",
        "rows": rows(ROWS.map(|row| json!({"Grade": format!("'{}'", row.0)})))});
    let lengths = json!({"options": ["L"], "default": "C16",
        "rows": rows([600, 1200, 1800].map(|l| json!({"L": format!("{l} mm")})))});
    let named = json!({"parameters": [], "default": "C16",
        "rows": ROWS.map(|row| json!({"name": row.0}))});
    let mut library = TestLibrary::default();
    for (component, table) in [("graded", graded), ("lengths", lengths), ("named", named)] {
        library
            .parts
            .insert((component.into(), V1.into()), board(table));
    }
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library(library))));
    doc
}

/// Places the board `component_id`, `length` long, with the part's fields
/// given.
#[track_caller]
fn place_board(
    doc: &mut Document<MockKernel>,
    component_id: &str,
    fields: Value,
    length: f64,
) -> ComponentUid {
    let mut selected = part(component_id);
    for (name, value) in fields.as_object().unwrap() {
        selected[name.as_str()] = value.clone();
    }
    let placed = place(
        doc,
        json!({"part": selected, "at": {"point": [0, 0, 0]}, "length": length}),
    );
    all_ok(doc);
    component(&placed)
}

#[track_caller]
fn edit(doc: &mut Document<MockKernel>, board: ComponentUid, fields: Value) {
    let mut asked = fields;
    asked["cmd"] = json!("build_edit");
    asked["component"] = json!(board);
    command(doc, asked).unwrap();
    all_ok(doc);
}

/// The parts list gives the board the standard and the articles of the row
/// `row`; neither for None.
#[track_caller]
fn assert_row(doc: &Document<MockKernel>, board: ComponentUid, row: Option<&str>) {
    let wanted = row.map(block).unwrap_or_default();
    let list = doc.parts_list();
    let listed = list.iter().find(|line| line.component == board).unwrap();
    let library = listed.library.as_ref().unwrap();
    let standard = wanted.standards.first().map_or("", String::as_str);
    assert_eq!(library.standard, standard, "{library:?}");
    assert_eq!(library.supplier_parts, wanted.supplier_parts);
    // As the query gives them.
    let answer = query(doc, json!({"query": "parts_list"}));
    let lines = answer["rows"].as_array().unwrap();
    let line = lines
        .iter()
        .find(|line| line["component"] == json!(board))
        .unwrap();
    assert_eq!(
        line["supplier_parts"],
        json!(wanted.supplier_parts),
        "{line}"
    );
    assert_eq!(
        line["designation"],
        json!(format!("Board {}", row.unwrap_or_default()).trim()),
        "{line}"
    );
}

#[test]
fn a_part_placed_by_its_rows_name_or_option_lists_that_rows_articles() {
    let mut doc = design_with_boards();
    for (row, ..) in ROWS {
        for fields in [
            json!({"config": row}),
            json!({"parameters": {"Grade": format!("'{row}'")}}),
        ] {
            let board = place_board(&mut doc, "graded", fields, 600.0);
            assert_row(&doc, board, Some(row));
        }
        let board = place_board(&mut doc, "named", json!({"config": row}), 600.0);
        assert_row(&doc, board, Some(row));
    }
    // Neither named: the default row.
    let board = place_board(&mut doc, "graded", json!({}), 600.0);
    assert_row(&doc, board, Some("C16"));
}

#[test]
fn build_edit_to_another_row_lists_that_rows_articles() {
    let mut doc = design_with_boards();
    let board = place_board(&mut doc, "graded", json!({"config": "C16"}), 600.0);
    for (row, fields) in [
        ("C24", json!({"parameters": {"Grade": "'C24'"}})),
        ("C16", json!({"config": "C16"})),
        ("C30", json!({"parameters": {"Grade": "'C30'"}})),
        ("C24", json!({"config": "C24"})),
    ] {
        edit(&mut doc, board, fields);
        assert_row(&doc, board, Some(row));
    }
    // Opened again without the library: the design's source has them all.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_row(&opened, board, Some("C24"));
    edit(
        &mut opened,
        board,
        json!({"parameters": {"Grade": "'C16'"}}),
    );
    assert_row(&opened, board, Some("C16"));
}

#[test]
fn a_length_that_no_row_has_lists_no_articles() {
    let mut doc = design_with_boards();
    let board = place_board(&mut doc, "lengths", json!({"config": "C24"}), 700.0);
    assert_row(&doc, board, None);
    // Its length is a row's, whichever row it was placed in.
    for (length, row) in [(1200, Some("C24")), (600, Some("C16")), (650, None)] {
        edit(&mut doc, board, json!({"length": length}));
        assert_row(&doc, board, row);
    }
}
