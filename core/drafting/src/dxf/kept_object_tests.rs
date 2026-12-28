// SPDX-License-Identifier: MIT
//! Kept objects without their kind's subclass groups (mitcad#5165): a
//! `MATERIAL` and a `VISUALSTYLE` kept as the `.dwg` conversion keeps an
//! object it does not decode (its head and its stored bytes, nothing of
//! its own subclass) are written as `ACAD_PROXY_OBJECT`s of their classes
//! in every version, R2000 to R2018 (mitcad#5193), whatever comes before
//! them, and the classes they name are written: the file's, or made after
//! them. A strict reader discarded a drawing with such an object under its
//! own type. With `MITCAD_DXF_PROBE_DIR` set, each file written is kept
//! there (`5165/<version>/`) for a strict reader's probe, each test's
//! files named in its manifest (`5165/manifest-<drawing>.tsv`: file,
//! version and what it holds, tab separated).

use std::path::PathBuf;

use super::constraints::object_class;
use super::tests::dxf;
use super::{DxfVersion, WriteOptions, read, write_bytes};
use crate::handle::Handle;
use crate::space::Drafting;

const VERSIONS: [DxfVersion; 6] = DxfVersion::ALL;

const MATERIAL: u64 = 0x40;
const VISUAL_STYLE: u64 = 0x50;

/// The stored bytes of the objects, as the conversion keeps them.
const STORED: &str = "0123456789ABCDEF";

/// The root dictionary, naming the dictionaries of materials and visual
/// styles.
const ROOT: &str = "0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_MATERIAL|350|D
    3|ACAD_VISUALSTYLE|350|E";

/// The dictionary of materials, naming the material.
const MATERIALS: &str = "0|DICTIONARY|5|D|102|{ACAD_REACTORS|330|C|102|}|330|C
    100|AcDbDictionary|281|1|3|Global|350|40";

/// The dictionary of visual styles, naming the visual style.
const VISUAL_STYLES: &str = "0|DICTIONARY|5|E|102|{ACAD_REACTORS|330|C|102|}|330|C
    100|AcDbDictionary|281|1|3|2dWireframe|350|50";

/// Options writing in a version.
fn options(v: DxfVersion) -> WriteOptions {
    WriteOptions {
        version: Some(v),
        ..WriteOptions::default()
    }
}

/// Keeps a file written for a strict reader's probe, when asked.
fn probe(bytes: &[u8], name: &str, v: DxfVersion) {
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = PathBuf::from(dir).join("5165").join(v.name());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.dxf")), bytes).unwrap();
    }
}

/// Names a test's files kept for the probe in its manifest, when asked:
/// one line per version, the file (relative to `5165/`), its version and
/// what it holds (mitcad#5193).
fn probe_manifest(name: &str, holds: &str) {
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = PathBuf::from(dir).join("5165");
        std::fs::create_dir_all(&dir).unwrap();
        let mut text = String::from("file\tversion\tholds\n");
        for v in VERSIONS {
            let version = v.name();
            text.push_str(&format!("{version}/{name}.dxf\t{version}\t{holds}\n"));
        }
        std::fs::write(dir.join(format!("manifest-{name}.tsv")), text).unwrap();
    }
}

type Record = (String, Vec<(i32, String)>);

/// A written file's records: each kind with its groups.
fn records(text: &str) -> Vec<Record> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<Record> = Vec::new();
    for pair in lines.chunks(2) {
        let [code, value] = pair else {
            continue;
        };
        let code: i32 = code.trim().parse().expect("a group code");
        if code == 0 {
            out.push((value.to_string(), Vec::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push((code, value.to_string()));
        }
    }
    out
}

fn value(groups: &[(i32, String)], code: i32) -> Option<&str> {
    groups.iter().find(|g| g.0 == code).map(|g| g.1.as_str())
}

/// The record of a handle.
fn by_handle(written: &[Record], h: u64) -> &Record {
    let hex = format!("{h:X}");
    written
        .iter()
        .find(|r| value(&r.1, 5) == Some(hex.as_str()))
        .unwrap_or_else(|| panic!("no record {hex}"))
}

/// The records of the OBJECTS section.
fn objects(written: &[Record]) -> &[Record] {
    let start = written
        .iter()
        .position(|r| r.0 == "SECTION" && value(&r.1, 2) == Some("OBJECTS"))
        .expect("the OBJECTS section");
    let end = written[start..]
        .iter()
        .position(|r| r.0 == "ENDSEC")
        .map_or(written.len(), |i| start + i);
    &written[start + 1..end]
}

/// The CLASS records written, in their order.
fn classes(written: &[Record]) -> Vec<&[(i32, String)]> {
    written
        .iter()
        .filter(|r| r.0 == "CLASS")
        .map(|r| r.1.as_slice())
        .collect()
}

/// A kept object's reactor and owner.
fn reactor(owner: &str) -> [(i32, &str); 4] {
    [
        (102, "{ACAD_REACTORS"),
        (330, owner),
        (102, "}"),
        (330, owner),
    ]
}

/// A kept object as the conversion keeps one it does not decode: its
/// reactor and owner (none: `0`), then its stored bytes (its type,
/// `class`, and its 310s).
fn kept(kind: &str, handle: u64, owner: &str, class: u32) -> String {
    let reactors = if owner == "0" {
        String::new()
    } else {
        format!("102|{{ACAD_REACTORS|330|{owner}|102|}}|")
    };
    format!(
        "0|{kind}|5|{handle:X}|{reactors}330|{owner}|\
         102|{{MITCAD_DWG|70|{class}|310|{STORED}|102|}}"
    )
}

/// A drawing read from an R2018 file with these classes and objects.
fn drawing(classes: &str, objects: &[String]) -> Drafting {
    let file = format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|AC1032|0|ENDSEC\n\
         0|SECTION|2|CLASSES\n{classes}\n0|ENDSEC\n\
         0|SECTION|2|OBJECTS\n{}\n0|ENDSEC|0|EOF",
        objects.join("\n")
    );
    read(&dxf(&file)).unwrap_or_else(|e| panic!("{e}")).drafting
}

/// Checks a proxy object written for a kept object: its head as it was,
/// its `AcDbProxyObject` part naming its class (`kind`) by its number,
/// its stored bytes after it.
fn check_proxy(written: &[Record], h: u64, head: &[(i32, &str)], kind: &str, v: DxfVersion) {
    let (written_as, groups) = by_handle(written, h);
    assert_eq!(written_as, "ACAD_PROXY_OBJECT", "{v:?} {h:X}");
    let number: usize = value(groups, 91).unwrap().parse().unwrap();
    let class = classes(written)[number - 500];
    assert_eq!(value(class, 1), Some(kind), "{v:?}");
    let mut want: Vec<(i32, String)> = vec![(5, format!("{h:X}"))];
    want.extend(head.iter().map(|(c, s)| (*c, s.to_string())));
    let part = [
        (100, "AcDbProxyObject".to_string()),
        (90, "499".to_string()),
        (91, number.to_string()),
        (93, "0".to_string()),
        (94, "0".to_string()),
        (95, "0".to_string()),
        (70, "0".to_string()),
    ];
    want.extend(part);
    want.push((102, "{MITCAD_DWG".to_string()));
    // Written in another version than R2018's, which the drawing was read
    // in: its bytes' frame named (mitcad#5230).
    if v != DxfVersion::R2018 {
        want.push((1, "AC1032".to_string()));
    }
    let stored = [
        (70, number.to_string()),
        (310, STORED.to_string()),
        (102, "}".to_string()),
    ];
    want.extend(stored);
    assert_eq!(groups, &want, "{v:?} {h:X}");
}

/// The ticket's drawing: its only kept objects a material and a visual
/// style, no class of theirs in the file. Each is written as a proxy
/// object in every version, and their classes are made, first
/// after the file's (none), with their C++ names and an instance count
/// from R2004 on.
#[test]
fn a_material_and_a_visual_style_alone_are_written_as_proxy_objects() {
    let d = drawing(
        "",
        &[
            kept("MATERIAL", MATERIAL, "0", 500),
            kept("VISUALSTYLE", VISUAL_STYLE, "0", 501),
        ],
    );
    assert_eq!(d.objects.len(), 2);
    assert!(d.tables.classes.is_empty());
    for v in VERSIONS {
        let bytes = write_bytes(&d, &options(v));
        probe(&bytes, "alone", v);
        let text = String::from_utf8(bytes).unwrap();
        let all = records(&text);
        assert!(
            !all.iter()
                .any(|r| r.0 == "MATERIAL" || r.0 == "VISUALSTYLE"),
            "{v:?}"
        );
        let head = [(330, "0")];
        check_proxy(&all, MATERIAL, &head, "MATERIAL", v);
        check_proxy(&all, VISUAL_STYLE, &head, "VISUALSTYLE", v);
        let made = classes(&all);
        let expected = [
            ("MATERIAL", "AcDbMaterial", "1153"),
            ("VISUALSTYLE", "AcDbVisualStyle", "4095"),
        ];
        for (i, (name, cpp, flags)) in expected.into_iter().enumerate() {
            let class = made[i];
            assert_eq!(value(class, 1), Some(name), "{v:?}");
            assert_eq!(value(class, 2), Some(cpp), "{v:?}");
            assert_eq!(value(class, 90), Some(flags), "{v:?}");
            assert_eq!(value(class, 281), Some("0"), "{v:?}");
            let counted = class.iter().any(|g| g.0 == 91);
            assert_eq!(counted, v >= DxfVersion::R2004, "{v:?}");
        }
    }
    probe_manifest(
        "alone",
        "a material and a visual style kept without their subclass groups, no class of \
         theirs in the file: written as proxy objects of classes made after the file's",
    );
}

/// A drawing whose first kept object is a material without its
/// subclass, then a visual style, before the dictionaries that hold them
/// and the file's classes of both: no proxy object comes before them, and
/// they are still written as proxy objects naming the file's classes,
/// their dictionaries' entries kept. Read back, each is a proxy object of
/// its class, and written again the same.
#[test]
fn a_kept_object_without_its_subclass_goes_as_a_proxy_wherever_it_stands() {
    let file_classes = "0|CLASS|1|MATERIAL|2|AcDbMaterial|3|ObjectDBX Classes|90|1153|91|1\n\
        280|0|281|0\n\
        0|CLASS|1|VISUALSTYLE|2|AcDbVisualStyle|3|ObjectDBX Classes|90|4095|91|1\n\
        280|0|281|0";
    let d = drawing(
        file_classes,
        &[
            kept("MATERIAL", MATERIAL, "D", 500),
            kept("VISUALSTYLE", VISUAL_STYLE, "E", 501),
            ROOT.to_string(),
            MATERIALS.to_string(),
            VISUAL_STYLES.to_string(),
        ],
    );
    assert_eq!(d.tables.classes.len(), 2);
    for v in VERSIONS {
        let bytes = write_bytes(&d, &options(v));
        probe(&bytes, "first", v);
        let text = String::from_utf8(bytes.clone()).unwrap();
        let all = records(&text);
        assert!(
            !all.iter()
                .any(|r| r.0 == "MATERIAL" || r.0 == "VISUALSTYLE"),
            "{v:?}"
        );
        // The first object after the dictionaries is the material's.
        let first = objects(&all)
            .iter()
            .find(|r| r.0 != "DICTIONARY" && r.0 != "ACDBDICTIONARYWDFLT")
            .expect("an object");
        assert_eq!(value(&first.1, 5), Some("40"), "{v:?}: {first:?}");
        check_proxy(&all, MATERIAL, &reactor("D"), "MATERIAL", v);
        check_proxy(&all, VISUAL_STYLE, &reactor("E"), "VISUALSTYLE", v);
        // The file's classes, no other of the kinds.
        let names: Vec<&str> = classes(&all).iter().filter_map(|c| value(c, 1)).collect();
        assert_eq!(&names[..2], ["MATERIAL", "VISUALSTYLE"], "{v:?}");
        assert_eq!(names.iter().filter(|n| **n == "MATERIAL").count(), 1);
        // The dictionaries still name them.
        let (_, dict) = by_handle(&all, 0xD);
        assert!(dict.contains(&(350, "40".to_string())), "{v:?}: {dict:?}");

        // Read back: proxy objects of their classes, written again the
        // same.
        let again = read(&bytes).unwrap().drafting;
        for (h, kind) in [(MATERIAL, "MATERIAL"), (VISUAL_STYLE, "VISUALSTYLE")] {
            let o = again.objects.get(Handle(h)).expect("the proxy object");
            assert_eq!(o.kind, "ACAD_PROXY_OBJECT", "{v:?}");
            assert_eq!(object_class(o, &again.tables.classes), kind, "{v:?}");
        }
        let twice = String::from_utf8(write_bytes(&again, &options(v))).unwrap();
        let twice = records(&twice);
        for h in [MATERIAL, VISUAL_STYLE] {
            assert_eq!(by_handle(&twice, h), by_handle(&all, h), "{v:?} {h:X}");
        }
    }
    probe_manifest(
        "first",
        "a material and a visual style kept without their subclass groups, the first \
         objects before the dictionaries naming them, with the file's classes of both: \
         written as proxy objects of those classes",
    );
}

/// A dynamic block's evaluation graph and a parameter of it kept as the
/// conversion keeps them, in a file with no class of theirs (mitcad#5205:
/// the changed door's DXF was discarded by a strict reader, "Class
/// separator for class AcDbEvalGraph expected"). Each is written as a
/// proxy object, their classes made after the file's with their C++
/// names; read back, each is a proxy object of its class.
#[test]
fn a_dynamic_block_s_graph_and_parameter_alone_are_written_as_proxy_objects() {
    const GRAPH: u64 = 0x31;
    const PARAMETER: u64 = 0x41;
    let d = drawing(
        "",
        &[
            kept("ACAD_EVALUATION_GRAPH", GRAPH, "0", 500),
            kept("BLOCKLINEARPARAMETER", PARAMETER, "31", 501),
        ],
    );
    assert!(d.tables.classes.is_empty());
    for v in VERSIONS {
        let bytes = write_bytes(&d, &options(v));
        let text = String::from_utf8(bytes.clone()).unwrap();
        let all = records(&text);
        assert!(
            !all.iter()
                .any(|r| r.0 == "ACAD_EVALUATION_GRAPH" || r.0 == "BLOCKLINEARPARAMETER"),
            "{v:?}"
        );
        check_proxy(&all, GRAPH, &[(330, "0")], "ACAD_EVALUATION_GRAPH", v);
        check_proxy(&all, PARAMETER, &reactor("31"), "BLOCKLINEARPARAMETER", v);
        let made = classes(&all);
        let expected = [
            ("ACAD_EVALUATION_GRAPH", "AcDbEvalGraph"),
            ("BLOCKLINEARPARAMETER", "AcDbBlockLinearParameter"),
        ];
        for (i, (name, cpp)) in expected.into_iter().enumerate() {
            assert_eq!(value(made[i], 1), Some(name), "{v:?}");
            assert_eq!(value(made[i], 2), Some(cpp), "{v:?}");
            assert_eq!(value(made[i], 90), Some("1025"), "{v:?}");
            assert_eq!(value(made[i], 281), Some("0"), "{v:?}");
        }
        let again = read(&bytes).unwrap().drafting;
        for (h, kind) in [
            (GRAPH, "ACAD_EVALUATION_GRAPH"),
            (PARAMETER, "BLOCKLINEARPARAMETER"),
        ] {
            let o = again.objects.get(Handle(h)).expect("the proxy object");
            assert_eq!(o.kind, "ACAD_PROXY_OBJECT", "{v:?}");
            assert_eq!(object_class(o, &again.tables.classes), kind, "{v:?}");
        }
    }
}
