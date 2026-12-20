// SPDX-License-Identifier: MIT
//! An annotative text of a DXF file erased on the command line is written
//! by `drafting_export_dxf` without its extension dictionary and context
//! data; with the erase undone, with them again (mitcad#5065).

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::drafting::handle::Handle;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use crate::drafting_dxf_groups::dxf;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// An annotative text (20) at 1:50 and 1:5: its extension dictionary
/// (21), context data manager (22), list (23) and context data (24, 25).
const FILE: &str = "
0|SECTION|2|ENTITIES
0|TEXT|5|20|102|{ACAD_XDICTIONARY|360|21|102|}|8|0|10|0|20|0|40|125|1|NOTE
1001|AcadAnnotative|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
0|LINE|5|26|8|0|10|0|20|0|11|10|21|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|40|330|0|3|ACAD_SCALELIST|350|41
0|DICTIONARY|5|41|330|40|3|A0|350|30|3|A1|350|31
0|DICTIONARY|5|21|330|20|3|AcDbContextDataManager|360|22
0|DICTIONARY|5|22|330|21|3|ACDB_ANNOTATIONSCALES|360|23
0|DICTIONARY|5|23|330|22|3|*A1|360|24|3|*A2|360|25
0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|24|330|23|100|AcDbObjectContextData|70|4|290|1
100|AcDbAnnotScaleObjectContextData|340|30|70|0|50|0|10|0|20|0|30|0|11|0|21|0|31|0
0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|25|330|23|100|AcDbObjectContextData|70|4|290|0
100|AcDbAnnotScaleObjectContextData|340|31|70|0|50|0|10|5|20|-3|30|0|11|0|21|0|31|0
0|SCALE|5|30|330|41|100|AcDbScale|70|0|300|1:50|140|1|141|50|290|0
0|SCALE|5|31|330|41|100|AcDbScale|70|0|300|1:5|140|1|141|5|290|0
0|ENDSEC
0|EOF";

/// The text's objects.
const TEXT_OBJECTS: [Handle; 5] = [
    Handle(0x21),
    Handle(0x22),
    Handle(0x23),
    Handle(0x24),
    Handle(0x25),
];

fn input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

/// The drawing exported and read again: its objects' handles, and how
/// many context data objects the file has.
fn exported(doc: &mut Document<MockKernel>, path: &Path) -> (Vec<Handle>, usize) {
    command(
        doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let contexts = lines
        .windows(2)
        .filter(|w| w[0].trim() == "0" && w[1].trim().ends_with("CONTEXTDATA_CLASS"))
        .count();
    let back = read_file(path).unwrap();
    let handles = back.drafting.objects.iter().map(|o| o.handle).collect();
    (handles, contexts)
}

#[test]
fn an_erased_text_is_exported_without_its_objects_and_an_undo_brings_them_back() {
    let dir = unique_temp_dir("drafting-orphans-5065");
    let path = dir.join("note.dxf");
    std::fs::write(&path, dxf(FILE)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );

    let (objects, contexts) = exported(&mut doc, &dir.join("kept.dxf"));
    assert!(
        TEXT_OBJECTS.iter().all(|h| objects.contains(h)),
        "{objects:?}"
    );
    assert_eq!(contexts, 2);

    input(&mut doc, json!({"input": "text", "text": "e"}));
    let r = input(&mut doc, json!({"input": "selection", "handles": ["20"]}));
    assert_eq!(r["ended"], "finished", "{r}");
    let (objects, contexts) = exported(&mut doc, &dir.join("erased.dxf"));
    assert!(
        !TEXT_OBJECTS.iter().any(|h| objects.contains(h)),
        "{objects:?}"
    );
    assert_eq!(contexts, 0);
    // The scale list and its scales stay.
    for h in [Handle(0x41), Handle(0x30), Handle(0x31)] {
        assert!(objects.contains(&h), "{objects:?}");
    }

    command(&mut doc, json!({"cmd": "undo"}));
    let (objects, contexts) = exported(&mut doc, &dir.join("undone.dxf"));
    assert!(
        TEXT_OBJECTS.iter().all(|h| objects.contains(h)),
        "{objects:?}"
    );
    assert_eq!(contexts, 2);
}
