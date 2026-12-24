// SPDX-License-Identifier: MIT
//! Regions' bodies in the data storage section of R2013 and later
//! (mitcad#5251): the section's schemas and data records, a made region
//! with a hole written as R2013 and R2018 and read back with its loops, a
//! file's region kept through a save (DXF in its own version and R2013,
//! the saved form) and written from its loops once changed or saved as
//! R2010. The binary body's tokens (mitcad#5369): `tests.rs`.

use std::f64::consts::TAU;

use super::sat::sab_bytes;
use super::*;
use crate::dxf::{DxfVersion, WriteOptions, in_version, read, write};
use crate::transform::Similarity;

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// A rectangle's loop, counter-clockwise.
fn rectangle(min: P2, max: P2) -> RegionLoop {
    let corners = [min, [max[0], min[1]], max, [min[0], max[1]]];
    RegionLoop {
        edges: (0..4)
            .map(|i| HatchEdge::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect(),
    }
}

/// A circle's loop, clockwise (a hole).
fn hole(center: P2, radius: f64) -> RegionLoop {
    let mut l = RegionLoop {
        edges: vec![HatchEdge::Arc {
            center,
            radius,
            start_angle: 0.0,
            end_angle: TAU,
            ccw: true,
        }],
    };
    reverse_loop(&mut l);
    l
}

/// A frame of 30 by 20 with a hole of radius 4: the loops and their area.
fn framed() -> (Vec<RegionLoop>, f64) {
    let loops = vec![rectangle([0.0, 0.0], [30.0, 20.0]), hole([10.0, 10.0], 4.0)];
    let area = loops.iter().map(loop_area).sum();
    (loops, area)
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, kind).unwrap()
}

fn options(version: DxfVersion) -> WriteOptions {
    WriteOptions {
        version: Some(version),
        ..WriteOptions::default()
    }
}

/// The regions of a drawing's model space.
fn regions(d: &Drafting) -> Vec<(Handle, Region)> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Region(r) => Some((e.handle, r.clone())),
            _ => None,
        })
        .collect()
}

/// The written file's groups as (code, value) pairs.
fn pairs(text: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| (c[0].trim().parse().unwrap(), c[1].to_string()))
        .collect()
}

/// The groups of the first record of a kind, after its kind.
fn first_record(text: &str, kind: &str) -> Vec<(i32, String)> {
    let all = pairs(text);
    let at = all
        .iter()
        .position(|p| p.0 == 0 && p.1 == kind)
        .unwrap_or_else(|| panic!("no {kind}"));
    all[at + 1..]
        .iter()
        .take_while(|p| p.0 != 0)
        .cloned()
        .collect()
}

#[test]
fn a_made_region_is_written_as_r2013_and_r2018_and_read_back_with_its_loops() {
    let (loops, area) = framed();
    let mut d = Drafting::new();
    let h = add(&mut d, EntityKind::Region(Region::of_loops(loops.clone())));
    for version in [DxfVersion::R2013, DxfVersion::R2018] {
        let (_, left) = in_version(&d, version.code());
        assert_eq!(left.regions, 0, "{version:?}");
        let text = write(&d, &options(version));
        // The entity without a body of its own, the body in the data
        // storage section after the objects.
        let entity = first_record(&text, "REGION");
        assert!(!entity.iter().any(|g| g.0 == 1 || g.0 == 70), "{entity:?}");
        assert!(entity.contains(&(290, "1".to_string())), "{entity:?}");
        let objects = text.find("\nOBJECTS\n").unwrap();
        let storage = text.find("\nACDSDATA\n").expect("the data storage section");
        assert!(objects < storage && storage < text.find("\nEOF\n").unwrap());
        assert_eq!(text.matches("\nACDSSCHEMA\n").count(), 6);
        assert_eq!(text.matches("  0\nACDSRECORD\n").count(), 1);
        // The section's version and its writer's number after its name.
        let all = pairs(&text);
        let at = all
            .iter()
            .position(|p| *p == (2, "ACDSDATA".to_string()))
            .unwrap();
        assert_eq!(
            all[at + 1..at + 3],
            [(70, "2".to_string()), (71, "8".to_string())]
        );
        let record = first_record(&text, "ACDSRECORD");
        assert_eq!(
            record[..6],
            [
                (90, "0".to_string()),
                (2, "AcDbDs::ID".to_string()),
                (280, "10".to_string()),
                (320, h.hex()),
                (2, "ASM_Data".to_string()),
                (280, "15".to_string()),
            ]
        );
        let data = sab_bytes(&loops).unwrap();
        assert_eq!(record[6], (94, data.len().to_string()));
        let hex: Vec<&String> = record[7..]
            .iter()
            .map(|g| {
                assert_eq!(g.0, 310);
                &g.1
            })
            .collect();
        assert!(hex.iter().all(|v| v.len() <= 254));
        assert_eq!(hex.iter().map(|v| v.len()).sum::<usize>(), 2 * data.len());
        // Read back: the region with its two loops and its body kept.
        let back = read(text.as_bytes()).unwrap();
        assert!(back.defects.is_empty(), "{:?}", back.defects);
        let found = regions(&back.drafting);
        assert_eq!(found.len(), 1, "{version:?}");
        let (handle, r) = &found[0];
        assert_eq!(*handle, h);
        assert_eq!(r.loops.len(), 2, "{version:?}");
        assert!(close(r.area(), area, 1e-9), "{version:?}");
        assert_eq!(r.stored, data);
    }
    // The schemas: the bodies' and the thumbnails' data, then the four
    // the attributes name.
    let text = write(&d, &options(DxfVersion::R2018));
    let all = pairs(&text);
    let names: Vec<&str> = all
        .windows(4)
        .filter(|w| w[0] == (0, "ACDSSCHEMA".to_string()) && w[2].0 == 1)
        .map(|w| w[2].1.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "AcDb3DSolid_ASM_Data",
            "AcDb_Thumbnail_Schema",
            "AcDbDs::TreatedAsObjectDataSchema",
            "AcDbDs::LegacySchema",
            "AcDbDs::IndexedPropertySchema",
            "AcDbDs::HandleAttributeSchema",
        ]
    );
    // Without a region nothing of it is written.
    let plain = write(&Drafting::new(), &options(DxfVersion::R2018));
    assert!(!plain.contains("ACDSDATA"));
}

/// An R2018 file with a region whose body is in its data storage.
fn newer_file(data: &[u8]) -> Vec<u8> {
    let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
    let mut groups: Vec<(i32, String)> = [
        (0, "SECTION"),
        (2, "HEADER"),
        (9, "$ACADVER"),
        (1, "AC1032"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "ENTITIES"),
        (0, "REGION"),
        (5, "2A"),
        (100, "AcDbEntity"),
        (8, "0"),
        (100, "AcDbModelerGeometry"),
        (290, "1"),
        (2, "{3f0c6a52-91d7-084e-a35b-7c21e9f4d860}"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "ACDSDATA"),
        (70, "2"),
        (71, "8"),
        (0, "ACDSRECORD"),
        (90, "0"),
        (2, "AcDbDs::ID"),
        (280, "10"),
        (320, "2A"),
        (2, "ASM_Data"),
        (280, "15"),
    ]
    .iter()
    .map(|(c, v)| (*c, v.to_string()))
    .collect();
    groups.push((94, data.len().to_string()));
    for chunk in hex.as_bytes().chunks(254) {
        groups.push((310, String::from_utf8(chunk.to_vec()).unwrap()));
    }
    groups.push((0, "ENDSEC".to_string()));
    groups.push((0, "EOF".to_string()));
    let mut out = String::new();
    for (code, value) in groups {
        out.push_str(&format!("{code}\n{value}\n"));
    }
    out.into_bytes()
}

/// A triangle of area 50 in the text form of version 400.
const TRIANGLE: &str = "400 0 1 0\n\
    4 Test 7 ASM 4.0 4 date\n\
    1 9.9999999999999995e-07 1e-10\n\
    body $-1 $1 $-1 $-1 #\n\
    lump $-1 $-1 $2 $0 #\n\
    shell $-1 $-1 $-1 $3 $-1 $1 #\n\
    face $-1 $-1 $4 $2 $-1 $5 reversed double out #\n\
    loop $-1 $-1 $6 $3 #\n\
    plane-surface $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I #\n\
    coedge $-1 $7 $8 $-1 $9 forward $4 $-1 #\n\
    coedge $-1 $8 $6 $-1 $10 forward $4 $-1 #\n\
    coedge $-1 $6 $7 $-1 $11 forward $4 $-1 #\n\
    edge $-1 $12 $14 $6 $18 forward #\n\
    edge $-1 $14 $13 $7 $19 forward #\n\
    edge $-1 $13 $12 $8 $20 forward #\n\
    vertex $-1 $9 $15 #\n\
    vertex $-1 $10 $16 #\n\
    vertex $-1 $9 $17 #\n\
    point $-1 0 0 0 #\n\
    point $-1 10 0 0 #\n\
    point $-1 0 10 0 #\n\
    straight-curve $-1 0 0 0 0 1 0 I I #\n\
    straight-curve $-1 0 10 0 0.7071067811865476 -0.7071067811865476 0 I I #\n\
    straight-curve $-1 10 0 0 -1 0 0 I I #\n";

#[test]
fn a_files_region_keeps_its_stored_body_through_a_save() {
    // A body in the later layout (its header record first), as the
    // newer files' bodies are.
    let data = mitcad_asm::asm::text::to_binary(TRIANGLE.as_bytes()).unwrap();
    let d = read(&newer_file(&data)).unwrap().drafting;
    let found = regions(&d);
    assert_eq!(found.len(), 1);
    let (h, r) = &found[0];
    assert_eq!(*h, Handle(0x2A));
    assert_eq!(r.stored, data);
    assert!(close(r.area(), 50.0, 1e-9));
    // Saved in its own version and as R2013: the same bytes by the same
    // handle, the entity's groups as read.
    for options in [WriteOptions::default(), options(DxfVersion::R2013)] {
        let text = write(&d, &options);
        assert_eq!(text.matches("  0\nACDSRECORD\n").count(), 1);
        let record = first_record(&text, "ACDSRECORD");
        assert!(record.contains(&(320, "2A".to_string())));
        assert!(record.contains(&(94, data.len().to_string())));
        let entity = first_record(&text, "REGION");
        assert!(entity.contains(&(290, "1".to_string())));
        assert!(entity.contains(&(2, "{3f0c6a52-91d7-084e-a35b-7c21e9f4d860}".to_string())));
        let back = read(text.as_bytes()).unwrap();
        let found = regions(&back.drafting);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.stored, data, "the stored body kept");
        assert_eq!(found[0].1.body, r.body);
        assert!(close(found[0].1.area(), 50.0, 1e-9));
    }
    // In MitCad's saved form: the bytes as hexadecimal text, read back.
    let json = serde_json::to_value(r).unwrap();
    let hex = json["stored"].as_str().expect("hexadecimal text");
    assert_eq!(hex.len(), 2 * data.len());
    let loaded: Region = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(&loaded, r);
    // Only the body saved (no loops): its loops from the stored bytes.
    let only = serde_json::json!({ "body": json["body"], "stored": hex });
    let loaded: Region = serde_json::from_value(only).unwrap();
    assert!(close(loaded.area(), 50.0, 1e-9));
    // Text that is no hexadecimal is refused.
    assert!(serde_json::from_value::<Region>(serde_json::json!({ "stored": "XY" })).is_err());
    // Saved as R2010: the body written from its loops into the entity.
    let text = write(&d, &options(DxfVersion::R2010));
    assert!(!text.contains("ACDSDATA"));
    let back = read(text.as_bytes()).unwrap();
    let found = regions(&back.drafting);
    assert_eq!(found.len(), 1);
    assert!(found[0].1.body.iter().any(|g| g.0 == 1));
    assert!(close(found[0].1.area(), 50.0, 1e-9));
}

#[test]
fn a_changed_region_of_a_newer_file_is_written_from_its_loops() {
    let data = mitcad_asm::asm::text::to_binary(TRIANGLE.as_bytes()).unwrap();
    let mut d = read(&newer_file(&data)).unwrap().drafting;
    let h = Handle(0x2A);
    assert!(d.model.modify(h, |e| {
        assert!(e.transform(&Similarity::translation([100.0, 0.0]), false));
    }));
    let r = regions(&d).remove(0).1;
    assert!(r.stored.is_empty() && r.body.is_empty(), "written anew");
    let text = write(&d, &WriteOptions::default());
    let back = read(text.as_bytes()).unwrap();
    let found = regions(&back.drafting);
    assert_eq!(found.len(), 1);
    let moved = &found[0].1;
    assert_ne!(moved.stored, data);
    assert_eq!(moved.stored, sab_bytes(&r.loops).unwrap());
    assert!(close(moved.area(), 50.0, 1e-9));
    assert!(moved.contains([102.0, 2.0]) && !moved.contains([2.0, 2.0]));
}
