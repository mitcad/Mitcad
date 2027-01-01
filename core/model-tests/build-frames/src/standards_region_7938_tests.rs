// SPDX-License-Identifier: MIT
//! Build parts named by the standards of the region they were placed for
//! (mitcad#7938), with the mock kernel and a library in memory whose rows
//! have an ISO and a JIS standard: the designation, the parts list and the
//! cut list, after the design is opened again and after edits that give
//! another region; the screws of a mount made again; and a board inserted
//! from the library at a length (mitcad#7967).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::ValueInput;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{LibraryRequest, LibraryRow, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryPart};
use mitcad_model_tests_support::test_library::*;

use crate::mount_component_4345_tests::{mount_fields, setup};

const ISO: &str = "ISO 4014";
const JIS: &str = "JIS B 1180";

/// The test library with a board in the rows C16 and C24, and with an ISO
/// and a JIS standard for each row of it and of its cap screw.
struct Library(TestLibrary);

impl Library {
    fn new() -> Arc<Self> {
        let mut parts = TestLibrary::new().parts.clone();
        // `graded_length` has its length as an option of its own.
        for (id, own) in [
            ("graded", json!({"parameters": []})),
            (
                "graded_length",
                json!({"options": ["L"], "open": ["L"], "closed": true, "parameters": []}),
            ),
        ] {
            let mut doc =
                Document::from_json(&board_design(98.0, 48.0, &[]), MockKernel::default()).unwrap();
            let mut table = own;
            table["default"] = json!("C16");
            table["rows"] = json!([{"name": "C16"}, {"name": "C24"}]);
            command(
                &mut doc,
                json!({"cmd": "set_configurations", "configurations": table}),
            )
            .unwrap();
            let board = Part {
                text: doc.to_json(),
                build: Some(board_build(98.0, 48.0, "planed")),
                part_number: String::new(),
                name: "Board".into(),
                designation: String::new(),
            };
            parts.insert((id.into(), V1.into()), board);
        }
        Arc::new(Self(TestLibrary { parts }))
    }
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let mut source = self.0.library_source(request)?;
        let rows: &[&str] = match request.component.as_str() {
            "graded" | "graded_length" => &["C16", "C24"],
            "iso4762" => &["M5x16", "M5x20", "M5x25"],
            _ => return Ok(source),
        };
        source.designation = "{standard} {config}".to_owned();
        for name in rows {
            source.rows.insert(
                (*name).to_owned(),
                LibraryRow {
                    standards: vec![ISO.to_owned(), JIS.to_owned()],
                    ..LibraryRow::default()
                },
            );
        }
        Ok(source)
    }
}

fn place_board(doc: &mut Document<MockKernel>, region: Option<&str>) -> ComponentUid {
    let mut board = part("graded");
    if let Some(region) = region {
        board["standards_region"] = json!(region);
    }
    let placed = place(
        doc,
        json!({"part": board, "at": {"point": [0, 0, 0]}, "length": 600}),
    );
    all_ok(doc);
    component(&placed)
}

/// Every board's standard and designation in the parts list, and how many
/// the cut list has of each designation.
#[track_caller]
fn assert_named(doc: &Document<MockKernel>, wanted: &[(ComponentUid, &str, &str)]) {
    let parts = query(doc, json!({"query": "parts_list"}));
    let list = doc.parts_list();
    let mut cut: BTreeMap<String, u64> = BTreeMap::new();
    for (board, standard, row) in wanted {
        let designation = format!("{standard} {row}");
        let line = parts["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["component"] == json!(board))
            .unwrap();
        assert_eq!(line["designation"], json!(designation), "{line}");
        let listed = list.iter().find(|line| line.component == *board).unwrap();
        assert_eq!(listed.library.as_ref().unwrap().standard, *standard);
        *cut.entry(designation).or_default() += 1;
    }
    let answer = query(doc, json!({"query": "build_cut_list"}));
    let rows: BTreeMap<String, u64> = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let designation = r["designation"].as_str().unwrap().to_owned();
            (designation, r["quantity"].as_u64().unwrap())
        })
        .collect();
    assert_eq!(rows, cut, "{answer}");
}

#[test]
fn a_part_keeps_the_standard_of_the_region_it_was_placed_for() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Library::new()));
    let plain = place_board(&mut doc, None);
    let japan = place_board(&mut doc, Some("japan"));
    // The row has no standard of Korea: the component's own order.
    let korea = place_board(&mut doc, Some("korea"));
    let placed = [
        (plain, ISO, "C16"),
        (japan, JIS, "C16"),
        (korea, ISO, "C16"),
    ];
    assert_named(&doc, &placed);
    // The components' own names have the row and its standard too (the board
    // is cut to length and its rows are chosen by name).
    let names =
        |doc: &Document<MockKernel>| [plain, japan, korea].map(|board| doc.assembly().name(board));
    assert_eq!(
        names(&doc),
        ["ISO 4014 C16", "JIS B 1180 C16", "ISO 4014 C16 (1)"]
    );

    // Opened again, without the library.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_named(&opened, &placed);

    // The same component in another row, with the filter on other regions:
    // each keeps the standard it has.
    let source = opened
        .assembly()
        .component(japan)
        .and_then(|c| c.build.as_ref())
        .and_then(|b| b.source)
        .unwrap();
    for (board, region) in [(japan, "korea"), (plain, "japan")] {
        command(
            &mut opened,
            json!({"cmd": "build_edit", "component": board,
                   "part": {"source": source, "config": "C24", "standards_region": region}}),
        )
        .unwrap();
        all_ok(&opened);
    }
    let edited = [
        (plain, ISO, "C24"),
        (japan, JIS, "C24"),
        (korea, ISO, "C16"),
    ];
    assert_named(&opened, &edited);
    assert_eq!(
        names(&opened),
        ["ISO 4014 C24", "JIS B 1180 C24", "ISO 4014 C16 (1)"]
    );
}

/// mitcad#7967: a board cut to length whose rows set nothing, inserted from
/// the library in a row that is not the default, has the row and its
/// standard in its name, its record, the parts list and the pickers, also
/// after its length changes; with the length option it is read with
/// (`graded`) and with one of its own table (`graded_length`).
#[test]
fn a_board_inserted_at_a_length_is_named_by_its_row() {
    for id in ["graded", "graded_length"] {
        let mut doc = Document::new(MockKernel::default());
        doc.set_link_resolver(Some(Library::new()));
        let wanted = LibraryPart {
            library: LIBRARY.to_owned(),
            url: URL.to_owned(),
            rev: "v1.0.0".to_owned(),
            component: id.to_owned(),
            config: Some("C24".to_owned()),
            standard: JIS.to_owned(),
            part: None,
        };
        let length = ValueInput::Name("600 mm".to_owned());
        let options = InsertOptions {
            parameters: Some(BTreeMap::from([("L".to_owned(), length)])),
            ..InsertOptions::default()
        };
        let (board, _) = doc.insert_library_component(&wanted, &options).unwrap();
        for length in [600.0, 800.0] {
            if length > 600.0 {
                command(
                    &mut doc,
                    json!({"cmd": "set_component_parameters", "component": board,
                           "parameters": {"L": "800 mm"}}),
                )
                .unwrap();
            }
            all_ok(&doc);
            let named = "JIS B 1180 C24";
            assert_eq!(doc.assembly().name(board), named, "{id} {length}");
            let component = doc.assembly().component(board).unwrap();
            let record = component.library.as_ref().unwrap();
            assert_eq!(record.config.as_deref(), Some("C24"), "{id} {length}");
            assert_eq!(record.standard, JIS, "{id} {length}");
            assert_eq!(record.designation, named, "{id} {length}");
            let parts = query(&doc, json!({"query": "parts_list"}));
            let mut lines = parts["rows"].as_array().unwrap().iter();
            let line = lines.find(|line| line["component"] == json!(board));
            assert_eq!(line.unwrap()["designation"], json!(named), "{parts}");
            let shown = query(&doc, json!({"query": "configure", "component": board}));
            assert_eq!(shown["row"], "C24", "{shown}");
            assert_eq!(shown["designation"], json!(named), "{shown}");
            assert_eq!(shown["options"][0]["name"], "L", "{shown}");
            assert_eq!(shown["options"][0]["value"], json!(length), "{shown}");
        }
    }
}

#[test]
fn a_mount_made_again_keeps_its_screws_names() {
    let (mut doc, profile, bracket) = setup(5.5);
    doc.set_link_resolver(Some(Library::new()));
    let named_japanese = |doc: &Document<MockKernel>, answer: &Value| {
        let screws = answer["hardware"].as_array().unwrap();
        assert!(!screws.is_empty(), "{answer}");
        for screw in screws {
            let screw: ComponentUid = screw.as_str().unwrap().parse().unwrap();
            let name = doc.assembly().name(screw);
            assert!(name.starts_with("JIS B 1180 M5x"), "{name}");
        }
    };
    // (The length given: this mock kernel measures no wall to choose it by.)
    let hardware = json!({"screw": "iso4762", "washer": false, "length": 16});
    let mounted = command(
        &mut doc,
        mount_fields(
            &profile,
            bracket,
            100.0,
            json!({"hardware": hardware, "standards_region": "japan"}),
        ),
    )
    .unwrap();
    named_japanese(&doc, &mounted);
    // Edited with the filter on Europe, which gives no region, and copied.
    let edited = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": bracket, "hardware": hardware,
               "standards_region": null, "repeat": {"count": 2, "distance": 200}}),
    )
    .unwrap();
    all_ok(&doc);
    named_japanese(&doc, &edited);
    // The copy's screws too: every one in the design.
    let screws: Vec<String> = doc
        .assembly()
        .components
        .iter()
        .map(|c| doc.assembly().name(c.uid))
        .filter(|name| name.contains("M5x"))
        .collect();
    assert_eq!(
        screws.len(),
        2 * edited["hardware"].as_array().unwrap().len(),
        "{screws:?}"
    );
    assert!(screws.iter().all(|n| n.starts_with(JIS)), "{screws:?}");
}
