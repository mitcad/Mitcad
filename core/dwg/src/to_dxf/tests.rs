// SPDX-License-Identifier: MIT
//! The 2D test drawing ([`crate::sample2d`]) as DXF's groups, in every
//! version.

use mitcad_dxf::Pair;

use super::*;
use crate::sample2d::{self, handles};

/// The records of the groups: each `0` group with the groups up to the
/// next one.
fn records(pairs: &[Pair]) -> Vec<(&str, &[Pair])> {
    let mut out = Vec::new();
    let mut start = 0;
    for k in 1..=pairs.len() {
        if k == pairs.len() || pairs[k].code == 0 {
            out.push((pairs[start].value.as_str(), &pairs[start + 1..k]));
            start = k;
        }
    }
    out
}

fn value(groups: &[Pair], code: i32) -> Option<&str> {
    groups
        .iter()
        .find(|p| p.code == code)
        .map(|p| p.value.as_str())
}

fn values(groups: &[Pair], code: i32) -> Vec<&str> {
    groups
        .iter()
        .filter(|p| p.code == code)
        .map(|p| p.value.as_str())
        .collect()
}

/// The record of the handle (group 5, 105 for a dimension style).
fn by_handle<'a>(recs: &[(&'a str, &'a [Pair])], h: u64) -> (&'a str, &'a [Pair]) {
    let hex = format!("{h:X}");
    *recs
        .iter()
        .find(|(_, g)| value(g, 5) == Some(hex.as_str()) || value(g, 105) == Some(hex.as_str()))
        .unwrap_or_else(|| panic!("no record of the handle {hex}"))
}

/// Where a section starts and ends among the records.
fn section<'a>(recs: &[(&'a str, &'a [Pair])], name: &str) -> Vec<(&'a str, &'a [Pair])> {
    let start = recs
        .iter()
        .position(|(k, g)| *k == "SECTION" && value(g, 2) == Some(name))
        .unwrap_or_else(|| panic!("no section {name}"));
    recs[start + 1..]
        .iter()
        .take_while(|(k, _)| *k != "ENDSEC")
        .copied()
        .collect()
}

#[test]
fn the_2d_drawing_converts_in_every_version() {
    for v in Version::ALL {
        let bytes = sample2d::drawing(v);
        let c = convert(&bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(c.version, v);
        assert_eq!(c.failed, 0, "{v}: {:?}", c.warnings);
        let recs = records(&c.pairs);
        assert_eq!(recs.last().map(|r| r.0), Some("EOF"), "{v}");

        // The header: version, units, the handle seed past every handle.
        let (_, header) = recs[0];
        assert_eq!(value(header, 2), Some("HEADER"), "{v}");
        let var = |name: &str| {
            let at = header
                .iter()
                .position(|p| p.value == name)
                .unwrap_or_else(|| {
                    panic!("{v}: no {name} in the header {header:?}: {:?}", c.warnings)
                });
            header[at + 1].value.clone()
        };
        assert_eq!(var("$ACADVER"), v.id(), "{v}");
        // $INSUNITS came with R2000: R13 and R14 files have none to give.
        if v >= Version::R2000 {
            assert_eq!(var("$INSUNITS"), "4", "{v}");
        } else {
            assert!(!header.iter().any(|p| p.value == "$INSUNITS"), "{v}");
        }
        assert_eq!(var("$HANDSEED"), "100", "{v}");
        // The base point (mitcad#5192): its 10 group first.
        assert_eq!(var("$INSBASE").parse::<f64>().ok(), Some(5.0), "{v}");

        // Tables: the layer that is off and locked, the line types.
        let (kind, walls) = by_handle(&recs, handles::LAYER_WALLS);
        assert_eq!(kind, "LAYER");
        assert_eq!(value(walls, 2), Some("Walls"), "{v}");
        assert_eq!(value(walls, 62), Some("-1"), "{v}");
        assert_eq!(value(walls, 70), Some("4"), "{v}");
        assert_eq!(value(walls, 6), Some("Continuous"), "{v}");
        let (_, dashed) = by_handle(&recs, handles::DASHED);
        assert_eq!(value(dashed, 73), Some("2"), "{v}");
        assert_eq!(values(dashed, 49), vec!["0.5", "-0.25"], "{v}");
        let (_, standard) = by_handle(&recs, handles::STANDARD);
        assert_eq!(value(standard, 3), Some("arial.ttf"), "{v}");
        // The dimension style table's head has its own subclass, without
        // which a DXF reader discards the drawing.
        let (_, dimstyles) = *recs
            .iter()
            .find(|(k, g)| *k == "TABLE" && value(g, 2) == Some("DIMSTYLE"))
            .unwrap_or_else(|| panic!("{v}: no DIMSTYLE table"));
        assert_eq!(
            values(dimstyles, 100),
            vec!["AcDbSymbolTable", "AcDbDimStyleTable"],
            "{v}"
        );

        // The line on its layer with its extended data.
        let (kind, line) = by_handle(&recs, handles::LINE);
        assert_eq!(kind, "LINE", "{v}");
        assert_eq!(value(line, 8), Some("Walls"), "{v}");
        assert_eq!(value(line, 11), Some("10"), "{v}");
        assert_eq!(value(line, 1001), Some("MITCADTEST"), "{v}");
        assert_eq!(value(line, 1000), Some("hello"), "{v}");
        assert_eq!(value(line, 1070), Some("7"), "{v}");

        // The arc's angles in degrees, the polyline closed with its bulge.
        let (kind, arc) = by_handle(&recs, 0x32);
        assert_eq!(kind, "ARC", "{v}");
        let end: f64 = value(arc, 51).unwrap().parse().unwrap();
        assert!((end - 90.0).abs() < 1e-9, "{v}: {end}");
        let (kind, pl) = by_handle(&recs, 0x33);
        assert_eq!(kind, "LWPOLYLINE", "{v}");
        assert_eq!(value(pl, 70), Some("1"), "{v}");
        assert_eq!(value(pl, 43), Some("0.5"), "{v}");
        assert_eq!(values(pl, 42), vec!["1"], "{v}");
        assert_eq!(values(pl, 20), vec!["20", "20", "30"], "{v}");

        // Texts.
        let (_, text) = by_handle(&recs, 0x34);
        assert_eq!(value(text, 1), Some("Hello"), "{v}");
        assert_eq!(value(text, 7), Some("Standard"), "{v}");
        let (_, mtext) = by_handle(&recs, 0x35);
        assert_eq!(value(mtext, 1), Some("Line\\Ptwo"), "{v}");

        // The reference, its attribute and their end, in this order.
        let entities = section(&recs, "ENTITIES");
        let at = entities
            .iter()
            .position(|(_, g)| value(g, 5) == Some("36"))
            .unwrap();
        assert_eq!(entities[at].0, "INSERT", "{v}");
        assert_eq!(value(entities[at].1, 2), Some("Bolt"), "{v}");
        assert_eq!(value(entities[at].1, 66), Some("1"), "{v}");
        assert_eq!(entities[at + 1].0, "ATTRIB", "{v}");
        assert_eq!(value(entities[at + 1].1, 1), Some("M8"), "{v}");
        assert_eq!(value(entities[at + 1].1, 2), Some("SIZE"), "{v}");
        assert_eq!(entities[at + 2].0, "SEQEND", "{v}");

        // The hatch's loop, the dimension's type, the 3D polyline flat.
        let (_, hatch) = by_handle(&recs, 0x39);
        assert_eq!(value(hatch, 2), Some("SOLID"), "{v}");
        assert_eq!(value(hatch, 91), Some("1"), "{v}");
        assert_eq!(value(hatch, 92), Some("3"), "{v}");
        assert_eq!(value(hatch, 93), Some("4"), "{v}");
        let (kind, dim) = by_handle(&recs, 0x3A);
        assert_eq!(kind, "DIMENSION", "{v}");
        assert_eq!(value(dim, 70), Some("0"), "{v}");
        assert_eq!(value(dim, 42), (v >= Version::R2000).then_some("10"), "{v}");
        let (kind, pl3) = by_handle(&recs, handles::POLYLINE_3D);
        assert_eq!(kind, "POLYLINE", "{v}");
        assert_eq!(value(pl3, 100), Some("AcDbEntity"), "{v}");
        assert!(values(pl3, 100).contains(&"AcDb2dPolyline"), "{v}");
        let (_, vertex) = by_handle(&recs, 0x3F);
        assert_eq!(value(vertex, 30), Some("0"), "{v}");

        // The block with its entities.
        let blocks = section(&recs, "BLOCKS");
        let at = blocks
            .iter()
            .position(|(k, g)| *k == "BLOCK" && value(g, 2) == Some("Bolt"))
            .unwrap();
        assert_eq!(value(blocks[at].1, 70), Some("2"), "{v}");
        assert_eq!(blocks[at + 1].0, "CIRCLE", "{v}");
        assert_eq!(blocks[at + 2].0, "ATTDEF", "{v}");
        assert_eq!(value(blocks[at + 2].1, 3), Some("Size?"), "{v}");
        assert_eq!(blocks[at + 3].0, "ENDBLK", "{v}");
        assert!(
            blocks
                .iter()
                .any(|(k, g)| *k == "BLOCK" && value(g, 2) == Some("*Paper_Space")),
            "{v}"
        );

        // The paper: its entities marked, the viewports numbered.
        let (_, paper_line) = by_handle(&recs, handles::PAPER_LINE);
        assert_eq!(value(paper_line, 67), Some("1"), "{v}");
        let (_, own) = by_handle(&recs, handles::PAPER_VIEWPORT);
        assert_eq!(value(own, 69), Some("1"), "{v}");
        let (_, onto_model) = by_handle(&recs, handles::MODEL_VIEWPORT);
        assert_eq!(value(onto_model, 69), Some("2"), "{v}");
        assert_eq!(value(onto_model, 40), Some("120"), "{v}");

        // The objects: the root dictionary first, the layout, the group.
        let objects = section(&recs, "OBJECTS");
        assert_eq!(objects[0].0, "DICTIONARY", "{v}");
        assert_eq!(value(objects[0].1, 5), Some("60"), "{v}");
        let (kind, layout) = by_handle(&recs, handles::LAYOUT1);
        assert_eq!(kind, "LAYOUT", "{v}");
        assert_eq!(values(layout, 1).last().copied(), Some("Layout1"), "{v}");
        assert_eq!(value(layout, 71), Some("1"), "{v}");
        assert_eq!(values(layout, 330).last().copied(), Some("19"), "{v}");
        assert_eq!(value(layout, 44), Some("297"), "{v}");
        let (_, group) = by_handle(&recs, handles::GROUP);
        assert_eq!(values(group, 340), vec!["30", "31"], "{v}");

        // What is kept as stored, shown by proxy, left to the 3D import.
        let (kind, proxy) = by_handle(&recs, handles::PROXY);
        assert_eq!(kind, "ACAD_PROXY_ENTITY", "{v}");
        let graphics_len = sample2d::proxy_graphics().len().to_string();
        assert_eq!(value(proxy, 92), Some(graphics_len.as_str()), "{v}");
        assert!(values(proxy, 102).contains(&"{MITCAD_DWG"), "{v}");
        assert_eq!(c.proxies, 1, "{v}");
        assert_eq!(c.kept_raw.get("MITCADTHING"), Some(&1), "{v}");
        assert_eq!(c.kept_raw.get("MITCADDATA"), Some(&1), "{v}");
        let (kind, _) = by_handle(&recs, handles::UNKNOWN);
        assert_eq!(kind, "MITCADDATA", "{v}");
        assert_eq!(c.three_d.get("3DSOLID"), Some(&1), "{v}");
        assert!(!c.pairs.iter().any(|p| p.code == 0 && p.value == "3DSOLID"));
        assert_eq!(c.flattened, 1, "{v}");
        assert_eq!(c.entities.get("LINE"), Some(&3), "{v}");
    }
}

/// The dimension style table of the 2D test drawing: its record by
/// name with its sizes, decimals, text placement, zeros, separator and
/// text style, in every version.
#[test]
fn the_dimension_style_table_converts_in_every_version() {
    for v in Version::ALL {
        let c = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let recs = records(&c.pairs);
        let (_, table) = *recs
            .iter()
            .find(|(k, g)| *k == "TABLE" && value(g, 2) == Some("DIMSTYLE"))
            .unwrap_or_else(|| panic!("{v}: no DIMSTYLE table"));
        assert_eq!(value(table, 5), Some("6"), "{v}");
        assert_eq!(value(table, 70), Some("1"), "{v}");
        let (kind, iso) = by_handle(&recs, handles::ISO25);
        assert_eq!(kind, "DIMSTYLE", "{v}");
        assert_eq!(value(iso, 105), Some("17"), "{v}");
        assert_eq!(
            values(iso, 100),
            vec!["AcDbSymbolTableRecord", "AcDbDimStyleTableRecord"],
            "{v}"
        );
        assert_eq!(value(iso, 2), Some("ISO-25"), "{v}");
        for (code, expected) in [
            (40, "1"),
            (41, "2.5"),
            (42, "0.625"),
            (43, "3.75"),
            (44, "1.25"),
            (140, "3.5"),
            (141, "2.5"),
            (144, "1"),
            (147, "0.625"),
            (77, "1"),
            (78, "8"),
            (271, "2"),
            (340, "12"),
        ] {
            assert_eq!(value(iso, code), Some(expected), "{v}: group {code}");
        }
        // The decimal separator came with R2000.
        let separator = (v >= Version::R2000).then_some("44");
        assert_eq!(value(iso, 278), separator, "{v}");
    }
}

/// The arc length dimension, the multileader with its style and the
/// table with its style, in every version: each in its version's layout
/// (a table's cells as typed values in R2007, in a table content from
/// R2010; a table style's cell styles from R2010).
#[test]
fn annotations_of_classes_convert_in_every_version() {
    for v in Version::ALL {
        let c = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(c.failed, 0, "{v}: {:?}", c.warnings);
        let recs = records(&c.pairs);

        let (kind, arc) = by_handle(&recs, handles::ARC_DIMENSION);
        assert_eq!(kind, "ARC_DIMENSION", "{v}: {:?}", c.warnings);
        assert_eq!(values(arc, 70), vec!["5", "0"], "{v}");
        assert!(values(arc, 100).contains(&"AcDbArcDimension"), "{v}");
        assert_eq!(value(arc, 3), Some("ISO-25"), "{v}");
        assert_eq!(values(arc, 13), vec!["130"], "{v}");
        assert_eq!(values(arc, 15), vec!["120"], "{v}");
        // The arc's end comes after the common data's 41 (the text's line
        // spacing, R2000 on).
        let end: f64 = values(arc, 41).last().unwrap().parse().unwrap();
        assert!((end - std::f64::consts::PI).abs() < 1e-12, "{v}: {end}");

        let (kind, ml) = by_handle(&recs, handles::MLEADER);
        assert_eq!(kind, "MULTILEADER", "{v}: {:?}", c.warnings);
        let markers: Vec<&str> = ml
            .iter()
            .filter(|p| matches!(p.code, 300..=305) && p.value.ends_with(['{', '}']))
            .map(|p| p.value.as_str())
            .collect();
        assert_eq!(
            markers,
            vec!["CONTEXT_DATA{", "LEADER{", "LEADER_LINE{", "}", "}", "}"],
            "{v}"
        );
        assert!(values(ml, 304).contains(&"Note"), "{v}");
        assert!(values(ml, 10).contains(&"140"), "{v}");
        assert!(values(ml, 10).contains(&"148"), "{v}");
        assert!(values(ml, 340).contains(&"67"), "{v}");

        let (kind, mls) = by_handle(&recs, handles::MLEADER_STYLE);
        assert_eq!(kind, "MLEADERSTYLE", "{v}: {:?}", c.warnings);
        assert_eq!(value(mls, 3), Some("Notes of the test drawing"), "{v}");
        assert_eq!(value(mls, 43), Some("8"), "{v}");
        assert_eq!(value(mls, 44), Some("3"), "{v}");
        assert_eq!(value(mls, 45), Some("3.5"), "{v}");
        assert_eq!(value(mls, 342), Some("12"), "{v}");

        let (kind, table) = by_handle(&recs, handles::TABLE);
        assert_eq!(kind, "ACAD_TABLE", "{v}: {:?}", c.warnings);
        assert_eq!(value(table, 2), Some("*T1"), "{v}");
        assert_eq!(value(table, 91), Some("2"), "{v}");
        assert_eq!(value(table, 92), Some("2"), "{v}");
        assert_eq!(values(table, 142), vec!["20", "30"], "{v}");
        assert_eq!(values(table, 141), vec!["8", "8"], "{v}");
        // From R2007 the last cell is a field's, with its field's text.
        let last = if v >= Version::R2007 { "$378.00" } else { "B2" };
        assert_eq!(values(table, 1), vec!["A1", "B1", "A2", last], "{v}");
        assert_eq!(value(table, 342), Some("69"), "{v}");
        assert_eq!(c.kept_raw.get("ACAD_TABLE"), None, "{v}");
        // R2007's override of the first cell's alignment.
        let alignments = values(table, 170);
        if v == Version::R2007 {
            assert_eq!(alignments, vec!["5"], "{v}");
        } else {
            assert!(alignments.is_empty(), "{v}: {alignments:?}");
        }

        let (kind, ts) = by_handle(&recs, handles::TABLE_STYLE);
        assert_eq!(kind, "TABLESTYLE", "{v}: {:?}", c.warnings);
        assert_eq!(value(ts, 3), Some("Parts list"), "{v}");
        assert_eq!(values(ts, 140), vec!["4.5", "6", "4.5"], "{v}");
        assert_eq!(values(ts, 7), vec!["Standard"; 3], "{v}");
        assert_eq!(value(ts, 40), Some("1.5"), "{v}");
        assert_eq!(value(ts, 41), Some("1.5"), "{v}");
        assert_eq!(c.kept_raw.get("TABLESTYLE"), None, "{v}");
    }
}

#[test]
fn each_group_names_its_object() {
    let c = convert(&sample2d::drawing(Version::R2000)).unwrap();
    // The table's block holds a line too, before the model space's.
    let lines: Vec<u64> = c
        .pairs
        .iter()
        .filter(|p| p.code == 0 && p.value == "LINE")
        .map(|p| p.line as u64)
        .collect();
    assert!(lines.contains(&handles::TABLE_LINE), "{lines:?}");
    assert!(lines.contains(&handles::LINE), "{lines:?}");
}

#[test]
fn texts_before_r2007_read_as_code_page_1252() {
    assert_eq!(cp1252("\u{80}uro \u{e4}"), "\u{20ac}uro \u{e4}");
    assert_eq!(codepage_name(30), "ANSI_1252");
    assert_eq!(codepage_name(29), "ANSI_1251");
}

#[test]
fn reals_are_written_without_exponents() {
    assert_eq!(real_text(0.1), "0.1");
    assert_eq!(real_text(1e-10), "0.0000000001");
    assert_eq!(real_text(f64::NAN), "0");
    assert_eq!(real_text(90.0), "90");
}

#[test]
fn a_file_that_is_no_drawing_is_refused() {
    assert!(convert(b"AC1015 but nothing else").is_err());
}

/// Anonymous blocks stored by their bare prefix (`*D` each, as the 2D
/// DWG corpus's dimensions' blocks are) get numbers of their own, past
/// the names the file has, and the references by handle follow.
#[test]
fn bare_anonymous_block_names_are_numbered() {
    let mut items = BTreeMap::new();
    let mut names = HashMap::new();
    for (handle, name) in [
        (0x10, "*Model_Space"),
        (0x11, "*D"),
        (0x12, "*D"),
        (0x13, "*D2"),
        (0x14, "*U"),
        (0x15, "Bolt"),
    ] {
        let mut item = Item::new(handle, "BLOCK_RECORD");
        item.role = Role::Record("BLOCK_RECORD");
        item.body.s(100, "AcDbBlockTableRecord");
        item.body.s(2, name);
        item.block = Some(BlockInfo {
            name: name.to_string(),
            ..BlockInfo::default()
        });
        items.insert(handle, item);
        names.insert(handle, name.to_string());
    }
    number_anonymous_blocks(&mut items, &mut names);
    for (handle, name) in [
        (0x10, "*Model_Space"),
        (0x11, "*D1"),
        (0x12, "*D3"),
        (0x13, "*D2"),
        (0x14, "*U1"),
        (0x15, "Bolt"),
    ] {
        let item = &items[&handle];
        assert_eq!(item.block.as_ref().map(|b| b.name.as_str()), Some(name));
        assert!(item.body.0.contains(&(2, V::S(name.to_string()))), "{name}");
        assert_eq!(names.get(&handle).map(String::as_str), Some(name));
    }
}

/// An extended record's data block read into its groups, in both text
/// forms; a code of no known type is refused, so the record is kept as
/// stored.
#[test]
fn an_extended_record_s_groups_are_read() {
    let mut wide = Vec::new();
    wide.extend(1i16.to_le_bytes());
    wide.extend(3u16.to_le_bytes());
    for u in "12E".encode_utf16() {
        wide.extend(u.to_le_bytes());
    }
    wide.extend(10i16.to_le_bytes());
    for c in [1.0f64, 2.0, 0.0] {
        wide.extend(c.to_le_bytes());
    }
    wide.extend(70i16.to_le_bytes());
    wide.extend(5i16.to_le_bytes());
    wide.extend(340i16.to_le_bytes());
    wide.extend(0x2Au64.to_le_bytes());
    assert_eq!(
        objects::xrecord_groups(&wide, true).unwrap(),
        vec![
            (1, V::S("12E".to_string())),
            (10, V::R(1.0)),
            (20, V::R(2.0)),
            (30, V::R(0.0)),
            (70, V::I(5)),
            (340, V::H(0x2A)),
        ]
    );
    let mut narrow = Vec::new();
    narrow.extend(1i16.to_le_bytes());
    narrow.extend(8u16.to_le_bytes());
    narrow.push(30);
    narrow.extend(b"Standard");
    assert_eq!(
        objects::xrecord_groups(&narrow, false).unwrap(),
        vec![(1, V::S("Standard".to_string()))]
    );
    assert!(objects::xrecord_groups(&25i16.to_le_bytes(), true).is_err());
    assert!(objects::xrecord_groups(&narrow[..6], false).is_err());
}

/// The objects go as a DXF file has them: the named objects dictionary,
/// each dictionary followed by its entries in its order (the group
/// dictionary before the styles of a dictionary of a lower handle), then
/// what nothing reaches, by handle; the dictionaries before the rest.
#[test]
fn objects_follow_their_dictionaries() {
    let mut items = BTreeMap::new();
    let mut object = |handle: u64, kind: &str, owner: u64, entries: &[u64]| {
        let mut item = Item::new(handle, kind);
        item.owner = owner;
        item.body.s(100, "AcDbDictionary");
        for e in entries {
            item.body.s(3, format!("E{e:X}"));
            item.body.h(350, *e);
        }
        items.insert(handle, item);
    };
    object(0x10, "DICTIONARY", 0x13, &[0x11]);
    object(0x11, "ACAD_PROXY_OBJECT", 0x10, &[]);
    object(0x12, "XRECORD", 0x13, &[]);
    object(0x13, "DICTIONARY", 0, &[0x14, 0x10]);
    object(0x14, "DICTIONARY", 0x13, &[]);
    object(0x20, "DICTIONARY", 0x99, &[]);
    assert_eq!(
        object_order(&items),
        vec![0x13, 0x14, 0x10, 0x20, 0x11, 0x12]
    );
}

/// An object of the associative framework (a constraint group, its
/// variables, dependencies and network, mitcad#5117) is kept as a proxy
/// object with its class, data and handles, as stored, and counted under
/// its own type: a DXF reader discards a drawing whose object of such a
/// class has none of its own groups.
#[test]
fn associative_objects_are_kept_as_proxy_objects() {
    for v in Version::ALL {
        let bytes = sample2d::drawing_with(v, "ACDBASSOC2DCONSTRAINTGROUP");
        let c = convert(&bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(
            c.kept_raw.get("ACDBASSOC2DCONSTRAINTGROUP"),
            Some(&1),
            "{v}"
        );
        let recs = records(&c.pairs);
        let (kind, proxy) = by_handle(&recs, handles::UNKNOWN);
        assert_eq!(kind, "ACAD_PROXY_OBJECT", "{v}");
        assert_eq!(value(proxy, 100), Some("AcDbProxyObject"), "{v}");
        assert_eq!(value(proxy, 90), Some("499"), "{v}");
        assert_eq!(value(proxy, 91), Some("501"), "{v}");
        assert!(values(proxy, 102).contains(&"{MITCAD_DWG"), "{v}");
        // Its class stays among the classes, so that 91 names it.
        let classes = section(&recs, "CLASSES");
        assert!(
            classes
                .iter()
                .any(|(_, g)| value(g, 1) == Some("ACDBASSOC2DCONSTRAINTGROUP")),
            "{v}"
        );
    }
    for kind in [
        "ACDBASSOCNETWORK",
        "ACDBASSOCVARIABLE",
        "ACDBASSOCGEOMDEPENDENCY",
        "ACDBASSOCVALUEDEPENDENCY",
        "ACDBASSOCDEPENDENCY",
        "ASSOCDIMDEPENDENCYBODY",
        "AcDbAssocPersSubentManager",
    ] {
        assert!(objects::as_proxy(kind, ""), "{kind}");
    }
    // Fields and field lists not decoded (their data did not read), whose
    // groups a strict reader needs.
    assert!(objects::as_proxy("FIELD", ""));
    assert!(objects::as_proxy("FIELDLIST", ""));
    assert!(!objects::as_proxy("MITCADDATA", ""));
    assert!(!objects::as_proxy("ACAD_EVALUATION_GRAPH", ""));
    assert!(objects::as_proxy("MITCADDATA", "its data did not read"));
}

/// Fields and the field list (mitcad#5155), from R2007 in the sample
/// drawings' layout: each field with its DXF groups (its evaluator, code,
/// children, flags, data sets and value ended by `ACVALUE_END`), the list
/// with its fields; the text's field under its extension dictionary; the
/// table's field cell with its field's text. Not one is kept as stored.
#[test]
fn fields_convert_from_r2007() {
    for v in Version::ALL {
        if v < Version::R2007 {
            continue;
        }
        let c = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(c.failed, 0, "{v}: {:?}", c.warnings);
        assert_eq!(c.kept_raw.get("FIELD"), None, "{v}");
        assert_eq!(c.kept_raw.get("FIELDLIST"), None, "{v}");
        assert_eq!(c.proxies, 1, "{v}");
        let recs = records(&c.pairs);

        let (kind, text) = by_handle(&recs, handles::TEXT_FIELD);
        assert_eq!(kind, "FIELD", "{v}: {:?}", c.warnings);
        assert_eq!(value(text, 100), Some("AcDbField"), "{v}");
        assert_eq!(value(text, 1), Some("_text"), "{v}");
        assert_eq!(value(text, 2), Some("%<\\_FldIdx 0>%"), "{v}");
        assert_eq!(value(text, 90), Some("1"), "{v}");
        assert_eq!(values(text, 360), vec!["6E"], "{v}");
        assert_eq!(value(text, 91), Some("63"), "{v}");
        assert_eq!(value(text, 93), Some("1"), "{v}");
        assert_eq!(value(text, 6), Some("ACFD_FIELDTEXT_CHECKSUM"), "{v}");
        assert_eq!(values(text, 140), vec!["629"], "{v}");
        assert_eq!(values(text, 304), vec!["ACVALUE_END"; 2], "{v}");
        assert_eq!(value(text, 7), Some("ACFD_FIELD_VALUE"), "{v}");

        let (kind, var) = by_handle(&recs, handles::TEXT_FIELD_VALUE);
        assert_eq!(kind, "FIELD", "{v}");
        assert_eq!(value(var, 1), Some("AcVar"), "{v}");
        assert_eq!(value(var, 6), Some("Variable"), "{v}");
        // The data set's string, then the value's.
        assert_eq!(values(var, 1), vec!["AcVar", "Title", "Hello"], "{v}");
        assert_eq!(value(var, 301), Some("Hello"), "{v}");
        assert_eq!(value(var, 98), Some("5"), "{v}");
        let (_, owner) = by_handle(&recs, handles::TEXT_FIELDS);
        assert_eq!(value(owner, 3), Some("TEXT"), "{v}");
        let entry = value(owner, 350).or(value(owner, 360));
        assert_eq!(entry, Some("6D"), "{v}");

        let (_, expr) = by_handle(&recs, handles::CELL_FIELD_VALUE);
        assert_eq!(value(expr, 1), Some("AcExpr"), "{v}");
        assert_eq!(values(expr, 140), vec!["378"], "{v}");
        assert_eq!(value(expr, 300), Some(""), "{v}");
        assert!(values(expr, 300).contains(&"%lu2%ps[$,]"), "{v}");
        assert_eq!(value(expr, 302), Some("$378.00"), "{v}");

        let (kind, list) = by_handle(&recs, handles::FIELD_LIST);
        assert_eq!(kind, "FIELDLIST", "{v}");
        assert_eq!(values(list, 100), vec!["AcDbIdSet", "AcDbFieldList"], "{v}");
        assert_eq!(value(list, 90), Some("4"), "{v}");
        assert_eq!(
            values(list, 330)[1..].to_vec(),
            vec!["6D", "6E", "6F", "70"],
            "{v}"
        );

        let (_, table) = by_handle(&recs, handles::TABLE);
        assert_eq!(values(table, 344), vec!["6F"], "{v}");
        assert_eq!(values(table, 1).last().copied(), Some("$378.00"), "{v}");
        let (_, t) = by_handle(&recs, 0x34);
        assert_eq!(value(t, 360), Some("6B"), "{v}");
    }
    // R2004's drawing has none (the writer's tests write R2004's,
    // mitcad#4877).
    let c = convert(&sample2d::drawing(Version::R2004)).unwrap();
    assert!(!c.pairs.iter().any(|p| p.code == 0 && p.value == "FIELD"));
}

/// The 2D writer's empty drawing (mitcad#728) converts with no entity
/// but viewports: a drawing without 2D content, as File › Open of a
/// `.dwg` with only 3D content sees it (mitcad#4752).
#[test]
fn the_writer_s_empty_drawing_converts_without_entities() {
    let bytes = crate::write::drawing(&Default::default(), &Default::default()).unwrap();
    let c = convert(&bytes).unwrap();
    assert_eq!(c.failed, 0, "{:?}", c.warnings);
    assert!(
        c.entities.keys().all(|k| k == "VIEWPORT"),
        "{:?}",
        c.entities
    );
    assert_eq!(c.plane_entities, 0);
}

/// The 2D test drawing has 2D content in every version; the 3D import's
/// test drawing (block references of solids, a mesh, 3D faces, a line
/// rising off the plane) has none (mitcad#4752: File › Open adds no
/// drawing for it).
#[test]
fn the_2d_content_is_counted_in_every_version() {
    for v in Version::ALL {
        let c = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert!(c.plane_entities > 10, "{v}: {}", c.plane_entities);
        #[cfg(feature = "solids")]
        {
            let bytes = crate::testfile::write(&crate::testfile::test_drawing(), v);
            let c = convert(&bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
            assert_eq!(c.plane_entities, 0, "{v}: {:?}", c.entities);
        }
    }
}

/// The view table's records convert in every version (mitcad#5226): a
/// model space view with its twist and, from R2000, its UCS, and a paper
/// space view; a drawing without views has no view table, as before.
#[test]
fn named_views_convert_in_every_version() {
    for v in Version::ALL {
        let c = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let recs = records(&c.pairs);
        assert!(
            !recs
                .iter()
                .any(|(k, g)| *k == "TABLE" && value(g, 2) == Some("VIEW")),
            "{v}"
        );

        let c = convert(&sample2d::drawing_with_views(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(c.failed, 0, "{v}: {:?}", c.warnings);
        assert_eq!(c.kept_raw.get("VIEW"), None, "{v}");
        let recs = records(&c.pairs);
        let tables = section(&recs, "TABLES");
        let table = tables
            .iter()
            .position(|(k, g)| *k == "TABLE" && value(g, 2) == Some("VIEW"))
            .unwrap_or_else(|| panic!("{v}: no view table"));
        assert_eq!(value(tables[table].1, 70), Some("2"), "{v}");
        let (kind, detail) = by_handle(&recs, handles::VIEW_MODEL);
        assert_eq!(kind, "VIEW", "{v}");
        assert_eq!(value(detail, 2), Some("Detail"), "{v}");
        assert_eq!(value(detail, 70), Some("0"), "{v}");
        assert_eq!(value(detail, 330), Some("72"), "{v}");
        let number = |g: &[Pair], code: i32| -> f64 {
            value(g, code)
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| panic!("{v}: no {code} in {g:?}"))
        };
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(number(detail, 40), 40.0), "{v}");
        assert!(near(number(detail, 41), 60.0), "{v}");
        assert!(near(number(detail, 10), 30.0), "{v}");
        assert!(near(number(detail, 20), 20.0), "{v}");
        assert!(near(number(detail, 12), 10.0), "{v}");
        assert!(near(number(detail, 31), 1.0), "{v}");
        assert!(near(number(detail, 50), 30.0), "{v}");
        if v >= Version::R2000 {
            assert_eq!(value(detail, 72), Some("1"), "{v}");
            assert!(near(number(detail, 110), 5.0), "{v}");
            assert!(near(number(detail, 120), 5.0), "{v}");
            assert!(
                near(number(detail, 111), std::f64::consts::FRAC_1_SQRT_2),
                "{v}"
            );
            assert!(
                near(number(detail, 112), -std::f64::consts::FRAC_1_SQRT_2),
                "{v}"
            );
        } else {
            // No UCS before R2000: the view table's decoder (mitcad#4877)
            // writes no 72 then.
            assert_ne!(value(detail, 72), Some("1"), "{v}");
            assert_eq!(value(detail, 110), None, "{v}");
        }
        let (_, title) = by_handle(&recs, handles::VIEW_PAPER);
        assert_eq!(value(title, 2), Some("Title"), "{v}");
        assert_eq!(value(title, 70), Some("1"), "{v}");
        assert!(near(number(title, 10), 200.0), "{v}");
        assert!(near(number(title, 40), 50.0), "{v}");
        assert!(near(number(title, 41), 80.0), "{v}");
    }
}
