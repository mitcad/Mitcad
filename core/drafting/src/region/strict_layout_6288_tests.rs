// SPDX-License-Identifier: MIT
//! Regions in DXF files of R2013 and R2018 as a strict writer's files have
//! them (mitcad#6288): the entity says that it has a body in the data
//! storage section (290 1) with an identifier of its own, the section's
//! groups one by one, a file laid out as the strict writer's read and kept,
//! and a region MitCad wrote before with 290 0 and a null identifier given
//! its groups anew by a save.

use std::f64::consts::{PI, TAU};

use mitcad_asm::asm::file::OLDER_MAGIC;
use mitcad_asm::asm::writer::Writer;

use super::*;
use crate::dxf::{DxfVersion, WriteOptions, read, write};

const APART: [DxfVersion; 2] = [DxfVersion::R2013, DxfVersion::R2018];
const NULL: &str = "{00000000-0000-0000-0000-000000000000}";

fn options(version: DxfVersion) -> WriteOptions {
    WriteOptions {
        version: Some(version),
        ..WriteOptions::default()
    }
}

fn round(center: P2, radius: f64) -> Region {
    Region::of_loops(vec![RegionLoop {
        edges: vec![HatchEdge::Arc {
            center,
            radius,
            start_angle: 0.0,
            end_angle: TAU,
            ccw: true,
        }],
    }])
}

fn add(d: &mut Drafting, r: Region) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, EntityKind::Region(r))
        .unwrap()
}

/// A written file's groups, their values without the spaces around them.
fn pairs(text: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| (c[0].trim().parse().unwrap(), c[1].trim().to_string()))
        .collect()
}

/// Each region's groups from its subclass on, in the file's order.
fn region_groups(text: &str) -> Vec<Vec<(i32, String)>> {
    let all = pairs(text);
    (0..all.len())
        .filter(|i| all[*i] == (0, "REGION".to_string()))
        .map(|i| {
            all[i + 1..]
                .iter()
                .take_while(|p| p.0 != 0)
                .skip_while(|p| p.1 != "AcDbModelerGeometry")
                .cloned()
                .collect()
        })
        .collect()
}

/// The only region of a read file.
fn only_region(text: &str) -> Region {
    let back = read(text.as_bytes()).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    let mut found = back.drafting.model.iter().filter_map(|e| match &e.kind {
        EntityKind::Region(r) => Some(r.clone()),
        _ => None,
    });
    let r = found.next().expect("a region");
    assert!(found.next().is_none(), "one region");
    r
}

/// The entity's groups: its subclass, the flag, an identifier, no version.
fn identifier_of(groups: &[(i32, String)]) -> &str {
    let codes: Vec<i32> = groups.iter().map(|g| g.0).collect();
    assert_eq!(codes, [100, 290, 2], "{groups:?}");
    assert_eq!(groups[1].1, "1", "it has a body in the section");
    let id = groups[2].1.as_str();
    assert_ne!(id, NULL);
    let parts: Vec<&str> = id
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .expect("braces")
        .split('-')
        .collect();
    let lengths: Vec<usize> = parts.iter().map(|p| p.len()).collect();
    assert_eq!(lengths, [8, 4, 4, 4, 12], "{id}");
    assert!(
        parts
            .concat()
            .chars()
            .all(|c| matches!(c, '0'..='9' | 'a'..='f')),
        "{id}"
    );
    // The version 4 in the eighth byte, the variant in the ninth.
    assert_eq!(&parts[2][2..3], "4", "{id}");
    assert!(matches!(&parts[3][..1], "8" | "9" | "a" | "b"), "{id}");
    id
}

#[test]
fn a_region_says_that_it_has_a_body_in_the_section_and_names_it() {
    let mut d = Drafting::new();
    // Two equal regions and another one.
    add(&mut d, round([0.0, 0.0], 5.0));
    add(&mut d, round([0.0, 0.0], 5.0));
    let third = add(&mut d, round([20.0, 0.0], 5.0));
    let mut before: Option<Vec<String>> = None;
    for version in APART {
        let text = write(&d, &options(version));
        let ids: Vec<String> = region_groups(&text)
            .iter()
            .map(|g| identifier_of(g).to_string())
            .collect();
        assert_eq!(ids.len(), 3, "{version:?}");
        assert!(
            ids[0] != ids[1] && ids[0] != ids[2] && ids[1] != ids[2],
            "each its own: {ids:?}"
        );
        // Written twice: the same file.
        assert_eq!(write(&d, &options(version)), text, "{version:?}");
        if let Some(before) = &before {
            assert_eq!(&ids, before, "the same body, the same identifier");
        }
        before = Some(ids);
    }
    // Another body: another identifier, the others' as they were.
    let before = before.unwrap();
    assert!(d.model.modify(third, |e| {
        e.kind = EntityKind::Region(round([20.0, 0.0], 6.0));
    }));
    let text = write(&d, &options(DxfVersion::R2018));
    let groups = region_groups(&text);
    assert_eq!(identifier_of(&groups[0]), before[0]);
    assert_eq!(identifier_of(&groups[1]), before[1]);
    assert_ne!(identifier_of(&groups[2]), before[2]);
}

/// The groups of a schema with data (the bodies' or the thumbnails'), as
/// the strict writer's files have them.
fn data_schema(number: &str, name: &str, data: &str) -> Vec<(i32, String)> {
    let mut out = vec![
        (0, "ACDSSCHEMA"),
        (90, number),
        (1, name),
        (2, "AcDbDs::ID"),
        (280, "10"),
        (91, "8"),
        (2, data),
        (280, "15"),
        (91, "0"),
    ];
    for (property, name) in [
        ("2", "AcDbDs::TreatedAsObjectData"),
        ("3", "AcDbDs::Legacy"),
    ] {
        out.extend([
            (101, "ACDSRECORD"),
            (95, number),
            (90, property),
            (2, name),
            (280, "1"),
            (291, "1"),
        ]);
    }
    out.extend([
        (101, "ACDSRECORD"),
        (1, "AcDbDs::ID"),
        (90, "4"),
        (2, "AcDs:Indexable"),
        (280, "1"),
        (291, "1"),
        (101, "ACDSRECORD"),
        (1, "AcDbDs::ID"),
        (90, "5"),
        (2, "AcDbDs::HandleAttribute"),
        (280, "7"),
        (282, "1"),
    ]);
    out.into_iter().map(|(c, v)| (c, v.to_string())).collect()
}

/// The groups of the four schemas of single properties.
fn property_schemas() -> Vec<(i32, String)> {
    let mut out = Vec::new();
    for (number, schema, property) in [
        (
            "2",
            "AcDbDs::TreatedAsObjectDataSchema",
            "AcDbDs::TreatedAsObjectData",
        ),
        ("3", "AcDbDs::LegacySchema", "AcDbDs::Legacy"),
        ("4", "AcDbDs::IndexedPropertySchema", "AcDs:Indexable"),
    ] {
        out.extend([
            (0, "ACDSSCHEMA"),
            (90, number),
            (1, schema),
            (2, property),
            (280, "1"),
            (91, "0"),
        ]);
    }
    out.extend([
        (0, "ACDSSCHEMA"),
        (90, "5"),
        (1, "AcDbDs::HandleAttributeSchema"),
        (2, "AcDbDs::HandleAttribute"),
        (280, "7"),
        (91, "1"),
        (284, "1"),
    ]);
    out.into_iter().map(|(c, v)| (c, v.to_string())).collect()
}

#[test]
fn the_sections_groups_are_a_strict_writers() {
    let mut d = Drafting::new();
    add(&mut d, round([0.0, 0.0], 5.0));
    let mut want: Vec<(i32, String)> = [(2, "ACDSDATA"), (70, "2"), (71, "8")]
        .iter()
        .map(|(c, v)| (*c, v.to_string()))
        .collect();
    want.extend(data_schema("0", "AcDb3DSolid_ASM_Data", "ASM_Data"));
    want.extend(data_schema("1", "AcDb_Thumbnail_Schema", "Thumbnail_Data"));
    want.extend(property_schemas());
    want.push((0, "ACDSRECORD".to_string()));
    for version in APART {
        let all = pairs(&write(&d, &options(version)));
        let at = all
            .iter()
            .position(|p| *p == (2, "ACDSDATA".to_string()))
            .expect("the section");
        assert_eq!(all[at..at + want.len()], want, "{version:?}");
    }
}

/// A ring's body laid out as the strict writer's: its two loops first and
/// their edges after them, closed edges from half a turn back to half a
/// turn on, the vertices' ends 2 and 0, the plane inside the shape.
fn strict_ring(center: P2, outer: f64, inner: f64) -> Vec<u8> {
    let mut w = Writer {
        data: OLDER_MAGIC.to_vec(),
    };
    for v in [21800i32, 0, 2, 12] {
        w.data.extend_from_slice(&v.to_le_bytes());
    }
    w.str("Test writer")
        .str("ASM 226.0.0.65535 NT")
        .str("Thu Jan 01 00:00:00 1970")
        .dbl(1.0)
        .dbl(1e-6)
        .dbl(1e-10);
    w.record("asmheader")
        .ptr(-1)
        .int(-1)
        .str("226.0.0.65535")
        .end();
    let at = [center[0], center[1], 0.0];
    w.record("body").head().ptr(2).ptr(-1).ptr(-1).end();
    w.record("lump").head().ptr(-1).ptr(3).ptr(1).end();
    w.record("shell")
        .head()
        .ptr(-1)
        .ptr(-1)
        .ptr(4)
        .ptr(-1)
        .ptr(2)
        .end();
    w.record("face")
        .head()
        .ptr(-1)
        .ptr(5)
        .ptr(3)
        .ptr(-1)
        .ptr(7)
        .bool(false)
        .bool(true)
        .bool(false)
        .end();
    w.record("loop").head().ptr(6).ptr(8).ptr(4).end();
    w.record("loop").head().ptr(-1).ptr(9).ptr(4).end();
    w.record("plane-surface")
        .head()
        .pos(at)
        .vec([0.0, 0.0, 1.0])
        .vec([1.0, 0.0, 0.0]);
    for _ in 0..5 {
        w.bool(false);
    }
    w.end();
    for k in 0..2 {
        w.record("coedge")
            .head()
            .ptr(8 + k)
            .ptr(8 + k)
            .ptr(-1)
            .ptr(10 + k)
            .bool(false)
            .ptr(5 + k)
            .int(0)
            .ptr(-1)
            .end();
    }
    for k in 0..2 {
        w.record("edge")
            .head()
            .ptr(12 + k)
            .dbl(-PI)
            .ptr(12 + k)
            .dbl(PI)
            .ptr(8 + k)
            .ptr(14 + k)
            .bool(false)
            .str("unknown")
            .end();
    }
    for (k, end) in [(0, 2), (1, 0)] {
        w.record("vertex")
            .head()
            .ptr(10 + k)
            .int(end)
            .ptr(16 + k)
            .end();
    }
    for (radius, up) in [(outer, 1.0), (inner, -1.0)] {
        w.record("ellipse-curve")
            .head()
            .pos(at)
            .vec([0.0, 0.0, up])
            .vec([-radius, 0.0, 0.0])
            .dbl(1.0)
            .bool(false)
            .bool(false)
            .end();
    }
    for radius in [outer, inner] {
        w.record("point")
            .head()
            .pos([center[0] + radius, center[1], 0.0])
            .end();
    }
    w.finish()
}

/// An R2018 file laid out as the strict writer's: numbers with spaces
/// before them, the thumbnails' schema and record before the bodies'.
fn strict_file(flag: &str, id: &str, body: &[u8]) -> String {
    let mut groups: Vec<(i32, String)> = [
        (0, "SECTION"),
        (2, "HEADER"),
        (9, "$ACADVER"),
        (1, "AC1032"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "ENTITIES"),
        (0, "REGION"),
        (5, "8F"),
        (100, "AcDbEntity"),
        (8, "0"),
        (100, "AcDbModelerGeometry"),
        (290, flag),
        (2, id),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "ACDSDATA"),
        (70, "     2"),
        (71, "     8"),
    ]
    .iter()
    .map(|(c, v)| (*c, v.to_string()))
    .collect();
    groups.extend(data_schema("0", "AcDb_Thumbnail_Schema", "Thumbnail_Data"));
    groups.extend(data_schema("1", "AcDb3DSolid_ASM_Data", "ASM_Data"));
    groups.extend(property_schemas());
    let picture = [0x5Au8; 200];
    for (schema, owner, name, data) in [
        ("        0", "73", "Thumbnail_Data", &picture[..]),
        ("        1", "8F", "ASM_Data", body),
    ] {
        groups.extend([
            (0, "ACDSRECORD".to_string()),
            (90, schema.to_string()),
            (2, "AcDbDs::ID".to_string()),
            (280, "    10".to_string()),
            (320, owner.to_string()),
            (2, name.to_string()),
            (280, "    15".to_string()),
            (94, format!("{:9}", data.len())),
        ]);
        for chunk in data.chunks(127) {
            groups.push((310, chunk.iter().map(|b| format!("{b:02X}")).collect()));
        }
    }
    groups.push((0, "ENDSEC".to_string()));
    groups.push((0, "EOF".to_string()));
    groups.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
}

#[test]
fn a_strict_writers_region_is_read_and_kept() {
    let id = "{51d3a7c0-6e2b-944f-b81d-20c7f5a9e364}";
    let body = strict_ring([14.0, 12.0], 9.0, 4.0);
    let file = strict_file("     1", id, &body);
    let r = only_region(&file);
    assert_eq!(r.loops.len(), 2);
    let area = PI * (81.0 - 16.0);
    assert!((r.area() - area).abs() < 1e-9 * area, "{}", r.area());
    assert_eq!(r.stored, body);
    // Saved in both versions: its flag and identifier and its body as read.
    let d = read(file.as_bytes()).unwrap().drafting;
    for version in APART {
        let text = write(&d, &options(version));
        let groups = region_groups(&text);
        assert_eq!(groups.len(), 1, "{version:?}");
        assert_eq!(identifier_of(&groups[0]), id, "{version:?}");
        assert_eq!(only_region(&text).stored, body, "{version:?}");
    }
}

#[test]
fn a_region_written_without_the_flag_is_repaired_by_a_save() {
    let body = strict_ring([14.0, 12.0], 9.0, 4.0);
    let file = strict_file("0", NULL, &body);
    let r = only_region(&file);
    assert_eq!(r.stored, body, "read all the same");
    let d = read(file.as_bytes()).unwrap().drafting;
    let mut own = vec![write(&d, &WriteOptions::default())];
    own.extend(APART.map(|v| write(&d, &options(v))));
    for text in own {
        let groups = region_groups(&text);
        assert_eq!(groups.len(), 1);
        identifier_of(&groups[0]);
        assert_eq!(only_region(&text).stored, body, "its body kept");
    }
}
