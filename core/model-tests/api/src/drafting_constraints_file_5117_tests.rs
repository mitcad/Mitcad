// SPDX-License-Identifier: MIT
//! Constraints and DXF files (mitcad#5117) through the JSON commands:
//! `drafting_export_dxf` writes the drawing's constraints in MitCad's own
//! records and `drafting_import_dxf` reads them back (none counted as not
//! written); `drafting_import_dxf` keeps a file's own constraint objects,
//! says so in its `warnings`, and the export writes them back as they
//! were read, with a note.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::constraints::{FileConstraints, GROUP};
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use crate::drafting_dxf_groups::dxf;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn texts(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("not a list: {v}"))
        .iter()
        .map(|t| t.as_str().unwrap_or_default().to_owned())
        .collect()
}

/// A line held by a constraint group of the file's, with a variable (the
/// objects' subclass groups are the test's own: the format's DXF layout
/// of them is not known).
const FILE: &str = "
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|9|$HANDSEED|5|100|0|ENDSEC
0|SECTION|2|CLASSES
0|CLASS|1|ACDBASSOCNETWORK|2|AcDbAssocNetwork|3|ObjectDBX Classes|90|1025|91|1|280|0|281|0
0|CLASS|1|ACDBASSOC2DCONSTRAINTGROUP|2|AcDbAssoc2dConstraintGroup|3|ObjectDBX Classes
90|1025|91|1|280|0|281|0
0|CLASS|1|ACDBASSOCVARIABLE|2|AcDbAssocVariable|3|ObjectDBX Classes|90|1025|91|1|280|0|281|0
0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|26|8|0|10|0|20|0|11|10|21|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_ASSOCNETWORK|350|60
0|DICTIONARY|5|60|330|C|100|AcDbDictionary|280|1|281|1|3|ACAD_ASSOCNETWORK|360|61
0|ACDBASSOCNETWORK|5|61|330|60|100|AcDbAssocNetwork|90|2|360|64|360|65
0|ACDBASSOC2DCONSTRAINTGROUP|5|64|330|61|100|AcDbAssoc2dConstraintGroup|90|0|330|26
0|ACDBASSOCVARIABLE|5|65|330|61|100|AcDbAssocVariable|1|width|1|10
0|ENDSEC
0|EOF";

/// The kinds of a drawing's constraints, sorted, and its dimensional
/// ones' names and expressions.
fn listed(doc: &Document<MockKernel>, drawing: &Value) -> (Vec<String>, Vec<(String, String)>) {
    let r = query(
        doc,
        json!({"query": "drafting_constraints", "drawing": drawing.clone()}),
    );
    let all = r["constraints"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .clone();
    let mut kinds: Vec<String> = all
        .iter()
        .map(|c| c["kind"].as_str().unwrap_or_default().to_owned())
        .collect();
    kinds.sort();
    let named = all
        .iter()
        .filter(|c| c["dimensional"].is_object())
        .map(|c| {
            let dim = &c["dimensional"];
            (
                dim["name"].as_str().unwrap_or_default().to_owned(),
                dim["expression"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    (kinds, named)
}

#[test]
fn the_drawing_s_constraints_go_round_through_dxf() {
    let dir = unique_temp_dir("drafting-constraints-file-5117-own");
    let path = dir.join("own.dxf");
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 1]},
            {"type": "LINE", "start": [10, 1], "end": [10, 10]}
        ]}),
    );
    let (a, b) = (r["handles"][0].clone(), r["handles"][1].clone());
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "horizontal",
               "refs": [{"entity": a}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "perpendicular",
               "refs": [{"entity": a}, {"entity": b}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned",
               "refs": [{"entity": a}], "expression": "12"}),
    );
    let before = listed(&doc, &json!("D1"));
    assert_eq!(before.0, ["aligned", "horizontal", "perpendicular"]);
    assert_eq!(before.1, [("d1".to_owned(), "12".to_owned())]);
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    assert_eq!(r["constraints_not_written"], 0, "{r}");
    assert_eq!(r["notes"], json!([]), "{r}");
    // In the file: the lines, MitCad's records, none of the format's own
    // constraint objects; opened again, the drawing has its constraints
    // and the import says nothing of them.
    let read = read_file(&path).unwrap();
    assert_eq!(read.read.get("LINE"), Some(&2));
    assert!(FileConstraints::of(&read.drafting).is_empty());
    assert_eq!(read.drafting.constraints.len(), 3);
    let opened = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert!(
        !texts(&opened["warnings"])
            .iter()
            .any(|w| w.contains("constraint")),
        "{opened}"
    );
    assert_eq!(listed(&doc, &opened["drawing"]), before);
}

#[test]
fn a_file_s_constraints_are_kept_and_written_back() {
    let dir = unique_temp_dir("drafting-constraints-file-5117-file");
    let path = dir.join("held.dxf");
    std::fs::write(&path, dxf(FILE)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let opened = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert!(
        texts(&opened["warnings"]).contains(
            &"1 constraint group of the file kept as they are and written back unchanged: \
              they are not read as constraints, as their layout in the file is not known"
                .to_owned()
        ),
        "{opened}"
    );
    let drawing = opened["drawing"].clone();
    let listed = query(
        &doc,
        json!({"query": "drafting_constraints", "drawing": drawing.clone()}),
    );
    assert_eq!(
        listed["constraints"].as_array().map(Vec::len),
        Some(0),
        "{listed}"
    );

    let out = dir.join("again.dxf");
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": drawing,
               "path": out.to_str().unwrap()}),
    );
    assert_eq!(r["constraints_not_written"], 0, "{r}");
    assert_eq!(
        texts(&r["notes"]),
        [
            "1 constraint group of the file written back as they were read: edits made since \
          are not in them"
        ],
        "{r}"
    );
    let again = read_file(&out).unwrap();
    assert_eq!(
        FileConstraints::of(&again.drafting),
        FileConstraints {
            groups: 1,
            variables: 1
        }
    );
    let group = again
        .drafting
        .objects
        .iter()
        .find(|o| o.kind == GROUP)
        .expect("the constraint group written back");
    assert_eq!(group.value(330), Some("61"), "{group:?}");
}
