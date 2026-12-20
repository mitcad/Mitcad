// SPDX-License-Identifier: MIT
//! Objects whose owner is gone (mitcad#5065): an erased entity's
//! extension dictionary with what is under it, and an erased copy's
//! context data, are not written; objects of what is still in the drawing
//! are, and every object written has its owner in the file. An undone
//! erase writes its objects again.
//!
//! With `MITCAD_DXF_PROBE_DIR` set, the files written are saved there
//! (`5065-*.dxf`), to be opened by another program's reader.

use std::collections::HashSet;

use super::tests::dxf;
use super::{WriteOptions, read, write_bytes};
use crate::handle::Handle;
use crate::modify::{erase, transform};
use crate::space::{Drafting, SpaceId};
use crate::transform::Similarity;

const MODEL: SpaceId = SpaceId::Model;

/// An annotative text (20) at 1:50 and 1:5 with its extension dictionary
/// (21), context data manager (22), list (23) and context data (24, 25);
/// a line (26) with an extension dictionary (27) holding a record (28);
/// layer 0 (10) with an extension dictionary (50) holding a record (51);
/// a record (42) in the named object dictionary (40). Its objects have
/// the groups a file's have, so that the files written open in a strict
/// reader (subclass markers, two-dimensional text context data).
const FILE: &str = "
0|SECTION|2|TABLES
0|TABLE|2|LAYER|5|2|330|0|100|AcDbSymbolTable|70|1
0|LAYER|5|10|102|{ACAD_XDICTIONARY|360|50|102|}|330|2|100|AcDbSymbolTableRecord
100|AcDbLayerTableRecord|2|0|70|0|62|7|6|Continuous
0|ENDTAB
0|ENDSEC
0|SECTION|2|ENTITIES
0|TEXT|5|20|102|{ACAD_XDICTIONARY|360|21|102|}|8|0|10|0|20|0|40|125|1|NOTE
1001|AcadAnnotative|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
0|LINE|5|26|102|{ACAD_XDICTIONARY|360|27|102|}|8|0|10|0|20|0|11|10|21|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|40|330|0|100|AcDbDictionary|281|1|3|ACAD_SCALELIST|350|41|3|MITCAD_NOTE|350|42
0|DICTIONARY|5|41|330|40|100|AcDbDictionary|281|1|3|A0|350|30|3|A1|350|31
0|XRECORD|5|42|330|40|100|AcDbXrecord|280|1|1|kept
0|DICTIONARY|5|21|330|20|100|AcDbDictionary|281|1|3|AcDbContextDataManager|360|22
0|DICTIONARY|5|22|330|21|100|AcDbDictionary|281|1|3|ACDB_ANNOTATIONSCALES|360|23
0|DICTIONARY|5|23|330|22|100|AcDbDictionary|281|1|3|*A1|360|24|3|*A2|360|25
0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|24|330|23|100|AcDbObjectContextData|70|4|290|1
100|AcDbAnnotScaleObjectContextData|340|30|70|0|50|0|10|0|20|0|11|0|21|0
0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|25|330|23|100|AcDbObjectContextData|70|4|290|0
100|AcDbAnnotScaleObjectContextData|340|31|70|0|50|0|10|5|20|-3|11|0|21|0
0|DICTIONARY|5|27|330|26|100|AcDbDictionary|281|1|3|MITCAD_LINE|360|28
0|XRECORD|5|28|330|27|100|AcDbXrecord|280|1|1|under the line
0|DICTIONARY|5|50|330|10|100|AcDbDictionary|281|1|3|MITCAD_LAYER|360|51
0|XRECORD|5|51|330|50|100|AcDbXrecord|280|1|1|under the layer
0|SCALE|5|30|330|41|100|AcDbScale|70|0|300|1:50|140|1|141|50|290|0
0|SCALE|5|31|330|41|100|AcDbScale|70|0|300|1:5|140|1|141|5|290|0
0|ENDSEC
0|EOF";

const TEXT: Handle = Handle(0x20);
const LINE: Handle = Handle(0x26);

/// The text's extension dictionary, manager, list and context data.
const TEXT_OBJECTS: [Handle; 5] = [
    Handle(0x21),
    Handle(0x22),
    Handle(0x23),
    Handle(0x24),
    Handle(0x25),
];

/// The objects of what stays: the named object dictionary's record, the
/// scale list, the layer's dictionary and record.
const OTHERS: [Handle; 7] = [
    Handle(0x40),
    Handle(0x41),
    Handle(0x42),
    Handle(0x30),
    Handle(0x31),
    Handle(0x50),
    Handle(0x51),
];

fn drawing() -> Drafting {
    let read = read(&dxf(FILE)).unwrap();
    let d = read.drafting;
    assert!(d.model.contains(TEXT) && d.model.contains(LINE));
    assert_eq!(contexts(&d, TEXT), [Handle(0x24), Handle(0x25)]);
    d
}

/// A record of a written file.
struct Record {
    section: String,
    kind: String,
    groups: Vec<(i32, String)>,
}

impl Record {
    fn handle(&self) -> Option<Handle> {
        let code = if self.kind == "DIMSTYLE" { 105 } else { 5 };
        self.groups
            .iter()
            .find(|g| g.0 == code)
            .and_then(|g| Handle::parse_hex(&g.1))
    }

    /// Its owner: its first 330 outside the `{…}` groups before its first
    /// subclass marker; None for 0 or none.
    fn owner(&self) -> Option<Handle> {
        let mut inside = false;
        for (code, value) in &self.groups {
            match *code {
                102 => inside = value.trim_start().starts_with('{'),
                100 => return None,
                330 if !inside => return Handle::parse_hex(value).filter(|h| !h.is_none()),
                _ => {}
            }
        }
        None
    }

    /// A dictionary's entries.
    fn entries(&self) -> Vec<Handle> {
        self.groups
            .iter()
            .filter(|g| matches!(g.0, 350 | 360))
            .filter_map(|g| Handle::parse_hex(&g.1))
            .collect()
    }
}

/// The records of a written file, each with its section.
fn records(bytes: &[u8]) -> Vec<Record> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<Record> = Vec::new();
    let mut section = String::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        let code: i32 = lines[i].trim().parse().expect("a group code");
        let value = lines[i + 1].trim().to_string();
        i += 2;
        if code == 0 {
            out.push(Record {
                section: section.clone(),
                kind: value,
                groups: Vec::new(),
            });
            continue;
        }
        let Some(last) = out.last_mut() else {
            continue;
        };
        if last.kind == "SECTION" && code == 2 && last.groups.is_empty() {
            section = value.clone();
        }
        last.groups.push((code, value));
    }
    out
}

/// The handles of a written file's objects, after checking that every
/// object's owner is in the file.
fn objects(bytes: &[u8]) -> Vec<Handle> {
    let records = records(bytes);
    let handles: HashSet<Handle> = records
        .iter()
        .filter(|r| r.kind != "SECTION")
        .filter_map(Record::handle)
        .collect();
    let mut out = Vec::new();
    for r in records.iter().filter(|r| r.section == "OBJECTS") {
        let Some(h) = r.handle() else {
            continue;
        };
        if let Some(owner) = r.owner() {
            assert!(
                handles.contains(&owner),
                "{} {} is owned by {}, not in the file",
                r.kind,
                h.hex(),
                owner.hex()
            );
        }
        out.push(h);
    }
    out
}

/// A written object of the file.
fn object(bytes: &[u8], h: Handle) -> Record {
    records(bytes)
        .into_iter()
        .find(|r| r.section == "OBJECTS" && r.handle() == Some(h))
        .unwrap_or_else(|| panic!("no object {}", h.hex()))
}

/// The drawing as a DXF file, saved for a probe when asked.
fn written(d: &Drafting, name: &str) -> Vec<u8> {
    let bytes = write_bytes(d, &WriteOptions::default());
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("5065-{name}.dxf")), &bytes).unwrap();
    }
    // It reads back.
    read(&bytes).unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)));
    bytes
}

fn has_all(written: &[Handle], wanted: &[Handle]) -> bool {
    wanted.iter().all(|h| written.contains(h))
}

fn has_none(written: &[Handle], unwanted: &[Handle]) -> bool {
    !unwanted.iter().any(|h| written.contains(h))
}

#[test]
fn nothing_erased_every_object_is_written_with_its_owner() {
    let d = drawing();
    let all = objects(&written(&d, "kept"));
    assert!(has_all(&all, &TEXT_OBJECTS), "{all:?}");
    assert!(has_all(&all, &OTHERS), "{all:?}");
    assert!(has_all(&all, &[Handle(0x27), Handle(0x28)]), "{all:?}");
}

#[test]
fn an_erased_annotative_text_s_extension_dictionary_and_context_data_are_not_written() {
    let mut d = drawing();
    assert_eq!(erase(&mut d, &MODEL, &[TEXT]), 1);
    let bytes = written(&d, "erased-text");
    let all = objects(&bytes);
    assert!(has_none(&all, &TEXT_OBJECTS), "{all:?}");
    assert!(has_all(&all, &OTHERS), "{all:?}");
    assert!(has_all(&all, &[Handle(0x27), Handle(0x28)]), "{all:?}");
    // No context data at all, the drawing's only annotative object gone.
    let context = records(&bytes)
        .into_iter()
        .filter(|r| r.kind.ends_with("CONTEXTDATA_CLASS"))
        .count();
    assert_eq!(context, 0);
    // Nothing taken out of the drawing: the erase can be undone.
    assert!(TEXT_OBJECTS.iter().all(|h| d.objects.contains(*h)));
}

#[test]
fn an_erased_line_s_extension_dictionary_goes_with_what_is_under_it() {
    let mut d = drawing();
    assert_eq!(erase(&mut d, &MODEL, &[LINE]), 1);
    let all = objects(&written(&d, "erased-line"));
    assert!(has_none(&all, &[Handle(0x27), Handle(0x28)]), "{all:?}");
    assert!(has_all(&all, &TEXT_OBJECTS), "{all:?}");
    assert!(has_all(&all, &OTHERS), "{all:?}");
}

/// The context data objects of an entity's representations.
fn contexts(d: &Drafting, h: Handle) -> Vec<Handle> {
    let e = d.model.get(h).expect("the entity");
    let a = e.common.annotative.as_deref().expect("annotative");
    a.scales.iter().map(|r| r.context).collect()
}

/// The text and a copy of it, 40 to the right; the copy's handle.
fn copied() -> (Drafting, Handle) {
    let mut d = drawing();
    let m = Similarity::translation([40.0, 0.0]);
    let made = transform(&mut d, &MODEL, &[TEXT], &m, true).unwrap();
    let copy = *made.iter().find(|h| **h != TEXT).expect("the copy");
    let theirs = contexts(&d, copy);
    assert_eq!(theirs.len(), 2);
    for h in &theirs {
        assert!(d.objects.contains(*h) && !TEXT_OBJECTS.contains(h));
    }
    (d, copy)
}

#[test]
fn an_erased_copy_s_context_data_is_not_written_and_its_original_s_is() {
    let (mut d, copy) = copied();
    let theirs = contexts(&d, copy);
    // Before the erase both have theirs.
    let all = objects(&written(&d, "copy"));
    assert!(has_all(&all, &theirs), "{all:?}");
    assert!(has_all(&all, &TEXT_OBJECTS), "{all:?}");

    assert_eq!(erase(&mut d, &MODEL, &[copy]), 1);
    let bytes = written(&d, "erased-copy");
    let all = objects(&bytes);
    assert!(has_none(&all, &theirs), "{all:?}");
    assert!(has_all(&all, &TEXT_OBJECTS), "{all:?}");
    assert!(has_all(&all, &OTHERS), "{all:?}");
    // The original's context data under its list, as before; the list
    // names only them.
    for h in [Handle(0x24), Handle(0x25)] {
        assert_eq!(object(&bytes, h).owner(), Some(Handle(0x23)));
    }
    assert_eq!(
        object(&bytes, Handle(0x23)).entries(),
        [Handle(0x24), Handle(0x25)]
    );
    let back = read(&bytes).unwrap().drafting;
    assert_eq!(contexts(&back, TEXT), [Handle(0x24), Handle(0x25)]);
}

#[test]
fn a_copy_whose_original_is_erased_keeps_its_context_data() {
    let (mut d, copy) = copied();
    let theirs = contexts(&d, copy);
    assert_eq!(erase(&mut d, &MODEL, &[TEXT]), 1);
    let bytes = written(&d, "erased-original");
    let all = objects(&bytes);
    assert!(has_none(&all, &TEXT_OBJECTS), "{all:?}");
    assert!(has_all(&all, &theirs), "{all:?}");
    // Under the copy's own list, read back as the copy's.
    let back = read(&bytes).unwrap().drafting;
    assert_eq!(contexts(&back, copy), theirs);
}

#[test]
fn an_undone_erase_writes_its_objects_again() {
    let mut d = drawing();
    let before = d.clone();
    erase(&mut d, &MODEL, &[TEXT, LINE]);
    let all = objects(&written(&d, "erased-both"));
    assert!(has_none(&all, &TEXT_OBJECTS), "{all:?}");
    assert!(has_none(&all, &[Handle(0x27), Handle(0x28)]), "{all:?}");
    // An undo puts the snapshot back (`crate::space`).
    d = before;
    let bytes = written(&d, "undone");
    let all = objects(&bytes);
    assert!(has_all(&all, &TEXT_OBJECTS), "{all:?}");
    assert!(has_all(&all, &[Handle(0x27), Handle(0x28)]), "{all:?}");
    let back = read(&bytes).unwrap().drafting;
    assert_eq!(contexts(&back, TEXT), [Handle(0x24), Handle(0x25)]);
}
