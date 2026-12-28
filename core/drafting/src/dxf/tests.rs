// SPDX-License-Identifier: MIT
//! Tests of the drafting DXF reader (mitcad#4736): every entity it reads,
//! the tables, blocks with references kept, units, a drawing seen from
//! below, what it does not read and why (kept as the file has it), a
//! generated drawing of a hundred thousand entities, and the 2D DXF corpus
//! (`MITCAD_DXF2D_CORPUS`). File fidelity and the further kinds:
//! `fidelity_tests.rs`.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};

use super::*;
use crate::entity::{Color, EntityKind, LinetypeRef, Lineweight};
use crate::header::Measurement;
use crate::units::Units;

/// A DXF file from `code|value|code|value…` (newlines between groups
/// ignored).
pub(super) fn dxf(text: &str) -> Vec<u8> {
    let flat: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("|");
    // Empty values stay: `1||2` is group 1 with no text.
    let parts: Vec<&str> = flat.split('|').collect();
    assert_eq!(parts.len() & 1, 0, "groups come in pairs: {parts:?}");
    let mut out = String::new();
    for pair in parts.chunks(2) {
        out.push_str(pair[0]);
        out.push('\n');
        out.push_str(pair[1]);
        out.push('\n');
    }
    out.into_bytes()
}

fn kinds(read: &DxfRead) -> Vec<&'static str> {
    read.drafting
        .model
        .iter()
        .map(|e| e.kind.dxf_type())
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

const TABLES: &str = "
0|SECTION|2|TABLES
0|TABLE|2|LTYPE
0|LTYPE|2|HIDDEN2|3|Hidden (.5x)|72|65|73|2|40|9.525|49|6.35|49|-3.175
0|ENDTAB
0|TABLE|2|LAYER
0|LAYER|2|Walls|70|0|62|5|6|HIDDEN2|370|35
0|LAYER|2|Hidden|70|5|62|-3|6|Continuous|290|0
0|LAYER|2|0|70|0|62|7|6|Continuous|420|16744448
0|ENDTAB
0|TABLE|2|STYLE
0|STYLE|2|Notes|70|0|40|0|41|0.8|50|0|71|0|3|isocp.shx
0|STYLE|2||70|1|3|ltypeshp.shx
0|ENDTAB
0|ENDSEC";

#[test]
fn every_entity_it_reads_is_kept_as_the_file_has_it() {
    let text = format!(
        "0|SECTION|2|HEADER|9|$INSUNITS|70|4|9|$CLAYER|8|Walls|0|ENDSEC
        {TABLES}
        0|SECTION|2|BLOCKS
        0|BLOCK|8|0|2|*Model_Space|70|0|10|0|20|0|30|0|0|ENDBLK
        0|BLOCK|8|0|2|Bolt|70|2|10|1|20|1|30|0|4|A bolt
        0|CIRCLE|8|0|10|1|20|1|40|0.5
        0|ATTDEF|8|0|10|0.6|20|0.8|40|0.25|1||2|SIZE|3|Size
        0|ENDBLK
        0|ENDSEC
        0|SECTION|2|ENTITIES
        0|LINE|8|Walls|62|1|6|HIDDEN2|48|2|370|50|10|0|20|0|30|0|11|10|21|5|31|0
        0|ARC|8|Walls|10|0|20|0|40|3|50|90|51|180
        0|CIRCLE|8|Walls|10|5|20|5|40|2
        0|LWPOLYLINE|8|Walls|90|3|70|1|43|0
        10|0|20|0|40|0.5|41|1|42|1
        10|10|20|0
        10|10|20|10
        0|POLYLINE|8|Walls|66|1|70|1|40|0.2|41|0.2|10|0|20|0|30|0
        0|VERTEX|8|Walls|10|0|20|0|30|0|42|-1
        0|VERTEX|8|Walls|10|4|20|0|30|0|40|0.4
        0|VERTEX|8|Walls|10|4|20|4|30|0
        0|SEQEND|8|Walls
        0|TEXT|8|Walls|7|Notes|10|1|20|2|40|2.5|1|Room 1 \\U+00E4|50|90|72|1|11|3|21|2
        0|MTEXT|8|Walls|7|Notes|10|0|20|20|40|3|41|50|71|5|3|First part |1|\\Psecond|11|0|21|1|31|0
        0|POINT|8|Walls|10|7|20|8
        0|ELLIPSE|8|Walls|10|0|20|0|11|4|21|0|40|0.5|41|0|42|3.14159
        0|SPLINE|8|Walls|70|8|71|2|72|6|73|3
        40|0|40|0|40|0|40|1|40|1|40|1
        10|0|20|0|10|1|20|2|10|2|20|0
        0|XLINE|8|Walls|10|1|20|1|11|0|21|2
        0|RAY|8|Walls|10|1|20|1|11|3|21|0
        0|INSERT|8|0|66|1|2|bolt|10|20|20|0|41|2|42|2|50|90
        0|ATTRIB|8|0|10|20|20|1|40|0.25|1|M8|2|SIZE|70|0
        0|SEQEND|8|0
        0|ENDSEC
        0|EOF",
    );
    let read = read(&dxf(&text)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert!(read.not_read.is_empty(), "{:?}", read.not_read);
    assert_eq!(
        read.read.get("ATTDEF"),
        Some(&1),
        "the block's attribute definition"
    );
    assert_eq!(read.drafting.units().unit, Units::Millimeters);
    assert_eq!(
        kinds(&read),
        vec![
            "LINE",
            "ARC",
            "CIRCLE",
            "LWPOLYLINE",
            "LWPOLYLINE",
            "TEXT",
            "MTEXT",
            "POINT",
            "ELLIPSE",
            "SPLINE",
            "XLINE",
            "RAY",
            "INSERT"
        ]
    );
    // The block's circle is read beside the model's.
    assert_eq!(read.read.get("CIRCLE"), Some(&2));
    assert_eq!(read.read_count(), 15);
    let tables = &read.drafting.tables;
    let walls = tables.layers.by_name("walls").unwrap();
    assert_eq!(walls.color, Color::Index(5));
    assert_eq!(walls.lineweight, Lineweight::Hundredths(35));
    let hidden2 = tables.linetypes.by_name("HIDDEN2").unwrap();
    assert_eq!(walls.linetype, hidden2.handle);
    assert_eq!(hidden2.pattern, vec![6.35, -3.175]);
    let hidden = tables.layers.by_name("Hidden").unwrap();
    assert!(hidden.off && hidden.frozen && hidden.locked && !hidden.plot);
    assert_eq!(hidden.color, Color::Index(3));
    assert_eq!(
        tables.layers.by_name("0").unwrap().color,
        Color::Rgb([255, 128, 0])
    );
    assert_eq!(tables.current_layer, walls.handle, "$CLAYER");
    let notes = tables.text_styles.by_name("notes").unwrap();
    assert_eq!(notes.font, "isocp.shx");
    assert!(close(notes.width_factor, 0.8));
    // Notes and the Standard the style-less attributes take (the file has
    // none: added, said); a shape file is no text style.
    assert_eq!(tables.text_styles.len(), 2);
    assert!(tables.text_styles.by_name("Standard").is_some());
    assert!(
        read.warnings
            .iter()
            .any(|w| w.contains("“Standard”: it was added"))
    );

    let entities: Vec<_> = read.drafting.model.iter().cloned().collect();
    let line = &entities[0];
    assert_eq!(line.common.layer, walls.handle);
    assert_eq!(line.common.color, Color::Index(1));
    assert_eq!(line.common.linetype, LinetypeRef::Handle(hidden2.handle));
    assert_eq!(line.common.lineweight, Lineweight::Hundredths(50));
    assert!(close(line.common.linetype_scale, 2.0));
    match &line.kind {
        EntityKind::Line(l) => assert_eq!((l.start, l.end), ([0.0, 0.0], [10.0, 5.0])),
        other => panic!("{other:?}"),
    }
    match &entities[1].kind {
        EntityKind::Arc(a) => {
            assert!(close(a.start_angle, FRAC_PI_2) && close(a.end_angle, PI));
            assert!(close(a.radius, 3.0));
        }
        other => panic!("{other:?}"),
    }
    match &entities[3].kind {
        EntityKind::Polyline(p) => {
            assert!(p.closed);
            assert_eq!(p.vertices.len(), 3);
            assert!(close(p.vertices[0].bulge, 1.0));
            assert!(close(p.vertices[0].start_width, 0.5) && close(p.vertices[0].end_width, 1.0));
        }
        other => panic!("{other:?}"),
    }
    match &entities[4].kind {
        EntityKind::Polyline(p) => {
            assert!(p.closed);
            assert_eq!(p.vertices.len(), 3);
            assert!(close(p.vertices[0].bulge, -1.0));
            assert!(
                close(p.vertices[0].start_width, 0.2),
                "the polyline's default width"
            );
            assert!(
                close(p.vertices[1].start_width, 0.4),
                "the vertex's own width"
            );
        }
        other => panic!("{other:?}"),
    }
    match &entities[5].kind {
        EntityKind::Text(t) => {
            assert_eq!(t.text, "Room 1 ä");
            assert_eq!(t.style, notes.handle);
            assert!(close(t.rotation, FRAC_PI_2));
            assert_eq!((t.halign, t.align_at), (1, Some([3.0, 2.0])));
        }
        other => panic!("{other:?}"),
    }
    match &entities[6].kind {
        EntityKind::MText(m) => {
            // A value's trailing spaces are not kept (the tokenizer's).
            assert_eq!(m.text, "First part\\Psecond");
            assert_eq!(m.attachment, 5);
            assert!(close(m.rotation, FRAC_PI_2), "from the direction 11");
            assert!(close(m.width, 50.0));
        }
        other => panic!("{other:?}"),
    }
    match &entities[9].kind {
        EntityKind::Spline(s) => {
            assert_eq!((s.degree, s.control.len(), s.knots.len()), (2, 3, 6));
            assert_eq!(s.control[1], [1.0, 2.0]);
        }
        other => panic!("{other:?}"),
    }
    match &entities[10].kind {
        EntityKind::XLine(x) => assert_eq!(x.direction, [0.0, 1.0]),
        other => panic!("{other:?}"),
    }
    let bolt = tables.blocks.by_name("Bolt").unwrap();
    assert_eq!(bolt.base, [1.0, 1.0]);
    assert!(bolt.attributes);
    assert_eq!(
        bolt.entities.len(),
        2,
        "its circle and its attribute definition"
    );
    assert!(
        tables.blocks.by_name("*Model_Space").is_none(),
        "a layout is no block"
    );
    match &entities[12].kind {
        EntityKind::Insert(i) => {
            assert_eq!(
                i.block, bolt.handle,
                "kept as a reference, the name in any case"
            );
            assert_eq!(i.scale, [2.0, 2.0]);
            assert_eq!(i.attributes.len(), 1);
            assert_eq!(
                (i.attributes[0].tag.as_str(), i.attributes[0].text.as_str()),
                ("SIZE", "M8")
            );
            // The block's circle (radius 0.5 about its base) at 20,0 turned
            // a quarter and doubled.
            let extent = i.extent.expect("an extent");
            assert!(close(extent.min[0], 19.0) && close(extent.max[0], 21.0));
            assert!(close(extent.min[1], -1.0) && close(extent.max[1], 1.0));
        }
        other => panic!("{other:?}"),
    }
    // Every handle is unique and the seed is past them.
    let mut handles = read.drafting.handles();
    let count = handles.len();
    handles.sort();
    handles.dedup();
    assert_eq!(handles.len(), count);
    let mut drafting = read.drafting.clone();
    let next = drafting.next_handle();
    assert!(handles.iter().all(|h| *h < next));
}

/// A file in this unit: a header with `$INSUNITS` (none for `None`), a
/// line, a circle and a line type, and some other header variables.
fn file_in(insunits: Option<i32>) -> Vec<u8> {
    let units = insunits.map_or(String::new(), |u| format!("9|$INSUNITS|70|{u}|"));
    dxf(&format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|{units}9|$LTSCALE|40|2.5|9|$HANDSEED|5|FF|0|ENDSEC
        0|SECTION|2|TABLES|0|TABLE|2|LTYPE
        0|LTYPE|5|20|2|DASHED|3|Dashed|72|65|73|2|40|0.75|49|0.5|49|-0.25
        0|ENDTAB|0|ENDSEC
        0|SECTION|2|ENTITIES
        0|LINE|5|30|8|0|6|DASHED|10|0|20|0|11|1|21|2
        0|CIRCLE|5|31|8|0|10|1|20|0|40|0.5
        0|ENDSEC|0|EOF"
    ))
}

#[test]
fn lengths_keep_the_file_unit() {
    // Inches, metres and no unit: the values as the file has them, the
    // unit the drawing's (mitcad#4900); nothing multiplied.
    for (insunits, unit, measurement) in [
        (Some(1), Units::Inches, Measurement::Imperial),
        (Some(6), Units::Meters, Measurement::Metric),
        (Some(0), Units::Unitless, Measurement::Metric),
        (None, Units::Unitless, Measurement::Metric),
    ] {
        let read = read(&file_in(insunits)).unwrap();
        let d = &read.drafting;
        assert_eq!(d.units().unit, unit, "{insunits:?}");
        assert_eq!(d.header.measurement, measurement, "{insunits:?}");
        assert_eq!(d.header.ltscale, 2.5);
        assert_eq!(d.header.other("$ACADVER").unwrap().groups[0].1, "AC1027");
        assert!(d.header.other("$HANDSEED").is_none(), "the seed's");
        let entities: Vec<_> = d.model.iter().cloned().collect();
        match &entities[0].kind {
            EntityKind::Line(l) => assert_eq!((l.start, l.end), ([0.0, 0.0], [1.0, 2.0])),
            other => panic!("{other:?}"),
        }
        match &entities[1].kind {
            EntityKind::Circle(c) => assert_eq!((c.center, c.radius), ([1.0, 0.0], 0.5)),
            other => panic!("{other:?}"),
        }
        let dashed = d.tables.linetypes.by_name("DASHED").unwrap();
        assert_eq!(dashed.pattern, [0.5, -0.25]);

        // Saved in chunk files and in one file, read again: the same
        // drawing, its header and values unchanged.
        let store = crate::save::MemoryChunkStore::default();
        let mut cache = crate::save::SaveCache::new();
        let (saved, _) = crate::save::save(d, &store, &mut cache).unwrap();
        let json = serde_json::to_string(&saved).unwrap();
        let reopened: crate::save::SavedDrafting = serde_json::from_str(&json).unwrap();
        let back = crate::save::load(&reopened, Some(&store), None).unwrap();
        assert_eq!(&back, d, "{insunits:?}");
        let inline = crate::save::save_inline(d);
        let back = crate::save::load(&inline, None, None).unwrap();
        assert_eq!(&back, d);
    }
    // An unknown unit: unitless, the variable kept as the file has it.
    let read = read(&file_in(Some(99))).unwrap();
    assert_eq!(read.drafting.units().unit, Units::Unitless);
    assert!(read.drafting.header.other("$INSUNITS").is_some());
    assert!(read.warnings.iter().any(|w| w.contains("$INSUNITS 99")));
    // The header written as DXF variables reads back the same.
    let h = &read.drafting.header;
    let mut text = String::from("0|SECTION|2|HEADER|");
    for v in h.to_dxf() {
        text.push_str(&format!("9|{}|", v.name));
        for g in &v.groups {
            text.push_str(&format!("{}|{}|", g.0, g.1));
        }
    }
    text.push_str("0|ENDSEC|0|EOF");
    let again = super::read(&dxf(&text)).unwrap();
    assert_eq!(&*again.drafting.header, &**h);
    // Unitless: layer 0 is still there.
    let unitless = "0|SECTION|2|ENTITIES|0|LINE|10|0|20|0|11|1|21|0|0|ENDSEC|0|EOF";
    let read = super::read(&dxf(unitless)).unwrap();
    assert_eq!(read.read.get("LINE"), Some(&1));
    assert!(read.drafting.tables.layers.by_name("0").is_some());
}

#[test]
fn line_weights_are_the_standard_ones() {
    // 33 and 34 are no standard weights: the nearest, 35; out of range:
    // by layer.
    let text = "0|SECTION|2|TABLES|0|TABLE|2|LAYER
        0|LAYER|2|0|70|0|62|7|6|Continuous|370|33
        0|ENDTAB|0|ENDSEC
        0|SECTION|2|ENTITIES
        0|LINE|8|0|370|34|10|0|20|0|11|1|21|0
        0|LINE|8|0|370|211|10|0|20|0|11|1|21|0
        0|LINE|8|0|370|500|10|0|20|0|11|1|21|0
        0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    let layer = read.drafting.tables.layers.by_name("0").unwrap();
    assert_eq!(layer.lineweight, Lineweight::Hundredths(35));
    let weights: Vec<Lineweight> = read
        .drafting
        .model
        .iter()
        .map(|e| e.common.lineweight)
        .collect();
    assert_eq!(
        weights,
        [
            Lineweight::Hundredths(35),
            Lineweight::Hundredths(211),
            Lineweight::ByLayer
        ]
    );
}

#[test]
fn an_arc_seen_from_below_is_mirrored() {
    let text = "0|SECTION|2|ENTITIES
        0|ARC|8|0|10|2|20|1|40|1|50|0|51|90|210|0|220|0|230|-1
        0|LWPOLYLINE|8|0|90|2|70|0|10|1|20|0|42|0.5|10|2|20|0|210|0|220|0|230|-1
        0|CIRCLE|8|0|10|0|20|0|40|1|210|1|220|0|230|0
        0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    let entities: Vec<_> = read.drafting.model.iter().cloned().collect();
    match &entities[0].kind {
        // Seen from below, the arc from 0° to 90° about (2, 1) is the arc
        // from 90° to 180° about (-2, 1).
        EntityKind::Arc(a) => {
            assert_eq!(a.center, [-2.0, 1.0]);
            assert!(close(a.start_angle, FRAC_PI_2) && close(a.end_angle, PI));
        }
        other => panic!("{other:?}"),
    }
    match &entities[1].kind {
        EntityKind::Polyline(p) => {
            assert_eq!(p.vertices[0].at, [-1.0, 0.0]);
            assert!(close(p.vertices[0].bulge, -0.5));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        read.not_read.get("CIRCLE outside the drawing's plane"),
        Some(&1)
    );
    // The tilted circle is kept as the file has it.
    assert_eq!(entities.len(), 3);
    match &entities[2].kind {
        EntityKind::Unknown(raw) => {
            assert_eq!(raw.dxf_type, "CIRCLE");
            assert!(raw.groups.iter().any(|g| g.0 == 210 && g.1 == "1"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(entities[2].kind.dxf_name(), "CIRCLE");
}

#[test]
fn what_it_does_not_read_and_the_file_s_defects_are_counted() {
    let text = "0|SECTION|2|BLOCKS
        0|BLOCK|8|0|2|*Paper_Space|70|0|10|0|20|0|30|0
        0|LINE|8|0|10|0|20|0|11|1|21|1
        0|ENDBLK
        0|ENDSEC
        0|SECTION|2|ENTITIES
        0|OLE2FRAME|8|0
        0|HELIX|8|0
        0|LINE|8|0|67|1|10|0|20|0|11|1|21|1
        0|POLYLINE|8|0|66|1|70|8
        0|VERTEX|8|0|10|0|20|0|30|0
        0|VERTEX|8|0|10|1|20|0|30|5
        0|SEQEND
        0|3DFACE|8|0
        0|CIRCLE|8|0|10|0|20|0|40|0
        0|LINE|8|0|10|x|20|0|11|1|21|1
        0|INSERT|8|0|2|Nowhere|10|0|20|0
        0|SPLINE|8|0|71|3|10|0|20|0|10|1|20|1
        0|LINE|8|0|10|0|20|0|11|1|21|1
        0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    // The two paper space lines are read into the active layout's paper
    // space (mitcad#4748).
    assert_eq!(read.read_count(), 3);
    assert_eq!(
        read.drafting.papers.get("*Paper_Space").map(|p| p.len()),
        Some(2)
    );
    let not_read: BTreeMap<&str, usize> = read
        .not_read
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(
        not_read,
        BTreeMap::from([
            ("OLE2FRAME", 1),
            ("HELIX", 1),
            ("POLYLINE (3D)", 1),
            ("3DFACE (3D)", 1),
        ])
    );
    let defects: Vec<(&str, usize)> = read
        .defects
        .iter()
        .map(|d| (d.kind.as_str(), d.line))
        .collect();
    assert_eq!(defects.len(), 4, "{:?}", read.defects);
    assert_eq!(
        defects.iter().map(|d| d.0).collect::<Vec<_>>(),
        vec!["CIRCLE", "LINE", "INSERT", "SPLINE"]
    );
    assert!(
        read.defects
            .iter()
            .all(|d| d.line > 0 && !d.reason.is_empty())
    );
    assert!(read.defects[2].reason.contains("Nowhere"));
    assert_eq!(read.refused_count(), 8);
    // Each of them is kept as the file has it: the line read and eight
    // raw ones, the 3D polyline with its vertices and its end.
    let model: Vec<_> = read.drafting.model.iter().cloned().collect();
    assert_eq!(model.len(), 9);
    let raw: Vec<&str> = model
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Unknown(_)))
        .map(|e| e.kind.dxf_name())
        .collect();
    assert_eq!(
        raw,
        vec![
            "OLE2FRAME",
            "HELIX",
            "POLYLINE",
            "3DFACE",
            "CIRCLE",
            "LINE",
            "INSERT",
            "SPLINE"
        ]
    );
    let polyline = model
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Unknown(raw) if raw.dxf_type == "POLYLINE" => Some(raw.clone()),
            _ => None,
        })
        .unwrap();
    let followers: Vec<&str> = polyline.followers.iter().map(|f| f.kind.as_str()).collect();
    assert_eq!(followers, vec!["VERTEX", "VERTEX", "SEQEND"]);
    // A file that is no DXF at all is refused.
    assert!(super::read(b"hello").is_err());
    assert!(super::read(b"").is_err());
}

#[test]
fn nested_blocks_take_their_inner_blocks_extents() {
    // Outer holds a reference to Inner, defined after it.
    let text = "0|SECTION|2|BLOCKS
        0|BLOCK|8|0|2|Outer|70|0|10|0|20|0|30|0
        0|INSERT|8|0|2|Inner|10|10|20|0
        0|ENDBLK
        0|BLOCK|8|0|2|Inner|70|0|10|0|20|0|30|0
        0|CIRCLE|8|0|10|0|20|0|40|1
        0|ENDBLK
        0|ENDSEC
        0|SECTION|2|ENTITIES
        0|INSERT|8|0|2|OUTER|10|100|20|0
        0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    let insert = read.drafting.model.iter().next().unwrap().clone();
    match &insert.kind {
        EntityKind::Insert(i) => {
            let e = i.extent.expect("an extent through the inner block");
            assert!(close(e.min[0], 109.0) && close(e.max[0], 111.0), "{e:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_generated_drawing_of_a_hundred_thousand_entities_reads_whole() {
    let text = sample_drawing(100_000);
    assert_eq!(text, sample_drawing(100_000), "the same text every time");
    let read = read(text.as_bytes()).unwrap();
    assert!(read.defects.is_empty() && read.not_read.is_empty());
    assert_eq!(read.drafting.model.len(), 100_000);
    // The door block's two entities beside them.
    assert_eq!(read.read_count(), 100_002);
    let inserts = read
        .drafting
        .model
        .iter()
        .filter(|e| matches!(&e.kind, EntityKind::Insert(i) if i.extent.is_some()))
        .count();
    assert_eq!(inserts, 12_500);
    assert_eq!(read.drafting.tables.layers.len(), 4);
}

// --- The corpus -----------------------------------------------------------------

/// The `.dxf` files under a folder, sorted, as paths relative to it with
/// `/` between folders.
pub(super) fn dxf_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("dxf"))
            {
                let relative = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((relative, path));
            }
        }
    }
    out.sort();
    out
}

/// `known.txt`: `<file>: <the file's defect>` per line, `#` comments.
pub(super) fn known_defects(root: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(root.join("known.txt")).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once(": "))
        .map(|(file, why)| (file.trim().to_string(), why.trim().to_string()))
        .collect()
}

/// The 2D DXF corpus (`mitcad_testfiles/dxf-2d/`, `MITCAD_DXF2D_CORPUS`):
/// each file's entities read and refused are reported; a file that does
/// not read, or has defective entities, must be listed in `known.txt`
/// with its defect, and a listed file must still have one. Skipped when
/// the variable is unset.
#[test]
#[ignore = "needs the drawings of MITCAD_DXF2D_CORPUS (the ctest core.drafting-dxf2d)"]
fn the_dxf_2d_corpus_reads() {
    let Some(root) = std::env::var_os("MITCAD_DXF2D_CORPUS") else {
        eprintln!("MITCAD_DXF2D_CORPUS is not set: the 2D DXF corpus is skipped");
        return;
    };
    let root = PathBuf::from(root);
    let files = dxf_files(&root);
    assert!(!files.is_empty(), "no .dxf files under {}", root.display());
    let known = known_defects(&root);
    let mut failures = Vec::new();
    for (name, path) in &files {
        let listed = known.get(name);
        match read_file(path) {
            Ok(read) => {
                let not_read: Vec<String> = read
                    .not_read
                    .iter()
                    .map(|(k, v)| format!("{k} {v}"))
                    .collect();
                eprintln!(
                    "{name}: read {} ({}), refused {} (not read yet: {}; defects: {})",
                    read.read_count(),
                    read.read
                        .iter()
                        .map(|(k, v)| format!("{k} {v}"))
                        .collect::<Vec<_>>()
                        .join(", "),
                    read.refused_count(),
                    if not_read.is_empty() {
                        "none".to_string()
                    } else {
                        not_read.join(", ")
                    },
                    read.defects.len(),
                );
                for defect in read.defects.iter().take(5) {
                    eprintln!("  line {}: {} {}", defect.line, defect.kind, defect.reason);
                }
                match (read.defects.is_empty(), listed) {
                    (false, None) => failures.push(format!(
                        "{name}: {} defective entities, not in known.txt (first: line {} {} {})",
                        read.defects.len(),
                        read.defects[0].line,
                        read.defects[0].kind,
                        read.defects[0].reason
                    )),
                    (true, Some(why)) => failures.push(format!(
                        "{name}: reads without defects now; take it out of known.txt ({why})"
                    )),
                    _ => {}
                }
            }
            Err(e) => {
                eprintln!("{name}: not read: {e}");
                if listed.is_none() {
                    failures.push(format!("{name}: not read ({e}), not in known.txt"));
                }
            }
        }
    }
    for listed in known.keys() {
        if !files.iter().any(|(name, _)| name == listed) {
            failures.push(format!(
                "known.txt names {listed}, which is not in the corpus"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
