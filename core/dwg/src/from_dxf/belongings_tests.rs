// SPDX-License-Identifier: MIT
//! A written file names only objects it has (mitcad#6524): what a
//! left-out entity owned is left out with it and counted, what something
//! else names stays, and every owner, dictionary, group and field list
//! entry, reactor and extension dictionary is an object of the file, in
//! every version, those of an object kept as stored too; and so is what a
//! hatch, a leader, a viewport, an image and a field name in their own data
//! (mitcad#6533), a table, a multileader and its style, annotative context
//! data and a multiline, and the material and plot style of a layer and of
//! every entity (mitcad#6535), a dimension style, a coordinate system, a
//! block record, a line type, a view, a viewport table entry, a layout and
//! the header (mitcad#6548), a page setup, an extended record and extended
//! data; and a block's list and the links of its entities have only those
//! written (mitcad#6551).

use std::collections::BTreeSet;

use mitcad_dxf::Pair;

use super::belongings::{common_of, extended_names, without_missing};
use super::kinds_tests::{SQUARE, binary_body};
use super::mleader_tests::{BY_BLOCK, context, drawing as mleaders, record, records};
use super::tests::{object, stored_group, with_stored};
use super::*;
use crate::sample2d::{self, handles};
use crate::to_dxf::context::{KINDS as CONTEXTS, TEXT};
use crate::to_dxf::convert;
use crate::to_dxf::frame::entity_common;

fn options(v: Version, kept: Version) -> Options {
    Options {
        version: v,
        kept_version: Some(kept),
        time: Some(1_800_000_000.0),
    }
}

fn pair(code: i32, value: &str) -> Pair {
    Pair {
        code,
        value: value.to_string(),
        line: 0,
    }
}

/// A handle that no object of the drawings has.
const NO_OBJECT: u64 = 0x7F1;

/// Whether a file of a version has its drawing's multileaders.
fn has_multileaders(v: Version) -> bool {
    mleader::written_in(v) && !refused("MULTILEADER", v)
}

/// Every reference of a file to an object it does not have, of the kinds
/// the writer looks after: owners, reactors, extension dictionaries, the
/// entries of dictionaries, groups and field lists, what hatches, leaders,
/// viewports, images, fields, tables, multileaders and their styles, context
/// data, multilines, the tables' entries, layouts, page setups and extended
/// records name, extended data's handles, and entities' materials, plot
/// styles and (R2000) links.
fn missing(bytes: &[u8]) -> Vec<String> {
    let (v, sections) = crate::container::read(bytes).unwrap();
    let map = crate::objmap::read(&sections.handles).unwrap();
    let classes = crate::classes::read(&sections.classes, v, sections.maintenance).unwrap();
    let mut out = Vec::new();
    for (&h, &at) in &map {
        let mut o =
            crate::to_dxf::frame::read(&sections.objects, at as usize, v, &classes).unwrap();
        let kind = o.type_name.clone();
        let common = common_of(&mut o).unwrap();
        let mut names = vec![("owner", common.owner), ("extension", common.xdic)];
        names.extend(common.reactors.iter().map(|r| ("reactor", *r)));
        let extended = extended_names(&o.eed, v);
        names.extend(extended.into_iter().map(|x| ("extended data", x)));
        let lists = ["DICTIONARY", "ACDBDICTIONARYWDFLT", "GROUP", "FIELDLIST"];
        let naming = [
            "HATCH",
            "LEADER",
            "VIEWPORT",
            "IMAGE",
            "FIELD",
            "ACAD_TABLE",
            "MULTILEADER",
            "MLEADERSTYLE",
            "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS",
            "MLINE",
            "LAYER",
            "BLOCK_RECORD",
            "DIMSTYLE",
            "LAYOUT",
            "LTYPE",
            "UCS",
            "VIEW",
            "VPORT",
            "PLOTSETTINGS",
        ];
        let naming = |kind: &str| {
            naming.contains(&kind) || CONTEXTS.iter().any(|(context, _)| *context == kind)
        };
        if lists.contains(&kind.as_str()) {
            names.extend(o.rest_handles().into_iter().map(|(_, x)| ("entry", x)));
        } else if naming(&kind) {
            names.extend(o.rest_handles().into_iter().map(|(_, x)| ("own", x)));
        }
        if o.entity {
            let mut o =
                crate::to_dxf::frame::read(&sections.objects, at as usize, v, &classes).unwrap();
            let common = entity_common(&mut o).unwrap();
            names.push(("material", common.material.unwrap_or(0)));
            names.push(("plot style", common.plot_style.1));
            if v <= Version::R2000 {
                names.push(("previous", links(bytes, h).0));
                names.push(("next", common.next.unwrap_or(0)));
            }
        }
        for (what, name) in names {
            if name != 0 && !map.contains_key(&name) {
                out.push(format!("{kind} {h:X}: {what} {name:X}"));
            }
        }
    }
    // An extended record's data, but the handles taken as they are.
    let pairs = convert(bytes).unwrap().pairs;
    for (kind, groups) in records(&pairs) {
        if kind != "XRECORD" {
            continue;
        }
        for p in groups.iter().skip_while(|p| p.code != 100) {
            let name = hex_handle(&p.value);
            if matches!(p.code, 330..=369 | 390..=399 | 480 | 481)
                && name != 0
                && !map.contains_key(&name)
            {
                out.push(format!("{kind}: {} {name:X}", p.code));
            }
        }
    }
    out
}

/// The entities before and after an entity of R2000 (0 for none).
fn links(bytes: &[u8], handle: u64) -> (u64, u64) {
    object(bytes, handle, |o| {
        let all = o.rest_handles();
        let common = entity_common(o).unwrap();
        // After its owner, its reactors and its extension dictionary.
        let at = usize::from(common.entmode == 0) + common.reactors.len() + 1;
        let previous = all.get(at).map_or(0, |(_, h)| *h);
        (previous, common.next.unwrap_or(0))
    })
}

/// The handles of a file's objects.
fn objects_of(bytes: &[u8]) -> BTreeSet<u64> {
    let (_, sections) = crate::container::read(bytes).unwrap();
    let map = crate::objmap::read(&sections.handles).unwrap();
    map.into_keys().collect()
}

/// The 2D test drawing of each version in its own version, the one of
/// R2007 (its table's and its text's fields) and the multileaders' drawing
/// in every version: no reference to an object left out.
#[test]
fn every_version_names_only_objects_of_its_file() {
    let fields = convert(&sample2d::drawing(Version::R2007)).unwrap().pairs;
    let notes = mleaders();
    for v in VERSIONS {
        let own = convert(&sample2d::drawing(v)).unwrap().pairs;
        for (what, pairs, kept) in [
            ("its own", &own, v),
            ("the fields", &fields, Version::R2007),
            ("the multileaders", &notes, v),
        ] {
            let written = write(pairs, &options(v, kept)).unwrap();
            assert_eq!(missing(&written.bytes), [""; 0], "{v}: {what}");
            let again = convert(&written.bytes).unwrap();
            assert_eq!(again.failed, 0, "{v}: {what}: {:?}", again.warnings);
        }
    }
}

/// A table left out takes its cell's field and that field's child with it,
/// counted and said; the text's fields stay, and the field list names
/// them only.
#[test]
fn a_left_out_table_takes_its_fields_with_it() {
    let pairs = convert(&sample2d::drawing(Version::R2007)).unwrap().pairs;
    let the_table_s = [handles::CELL_FIELD, handles::CELL_FIELD_VALUE];
    let the_text_s = [handles::TEXT_FIELD, handles::TEXT_FIELD_VALUE];
    for v in VERSIONS.into_iter().filter(|v| *v >= Version::R2004) {
        let written = write(&pairs, &options(v, Version::R2007)).unwrap();
        let has = objects_of(&written.bytes);
        let with_table = !refused("ACAD_TABLE", v);
        for h in the_table_s {
            assert_eq!(has.contains(&h), with_table, "{v}: {h:X}");
        }
        for h in the_text_s {
            assert!(has.contains(&h), "{v}: {h:X}");
        }
        let left = written.left_out.get("FIELD").copied().unwrap_or(0);
        assert_eq!(left, if with_table { 0 } else { 2 }, "{v}");
        let said = format!("FIELD left out: {}", belongings::WITHOUT_OWNER);
        assert_eq!(written.warnings.contains(&said), !with_table, "{v}");
        let listed: Vec<u64> = object(&written.bytes, handles::FIELD_LIST, |o| {
            common_of(o).unwrap();
            assert_eq!(o.data.bl().unwrap(), if with_table { 4 } else { 2 }, "{v}");
            o.rest_handles().into_iter().map(|(_, h)| h).collect()
        });
        let mut want = the_text_s.to_vec();
        if with_table {
            want.extend(the_table_s);
        }
        assert_eq!(listed, want, "{v}");
    }
}

/// A multileader left out takes its extension dictionary with the
/// dictionaries under it, counted; the drawing's scale and its style
/// dictionary stay, the latter without the style where the version has
/// none.
#[test]
fn a_left_out_multileader_takes_its_dictionaries_with_it() {
    let pairs = mleaders();
    for v in VERSIONS {
        let written = write(&pairs, &options(v, v)).unwrap();
        let has = objects_of(&written.bytes);
        let with_mleader = has_multileaders(v);
        for h in [0x50, 0x51, 0x52, 0x55, 0x56] {
            assert_eq!(has.contains(&h), with_mleader, "{v}: {h:X}");
        }
        for h in [0xC, 0x58, 0x5A, 0x61] {
            assert!(has.contains(&h), "{v}: {h:X}");
        }
        let left = written.left_out.get("DICTIONARY").copied().unwrap_or(0);
        assert_eq!(left, if with_mleader { 0 } else { 3 }, "{v}");
        let styles: Vec<u64> = object(&written.bytes, 0x61, |o| {
            common_of(o).unwrap();
            o.rest_handles().into_iter().map(|(_, h)| h).collect()
        });
        let want: &[u64] = if v >= Version::R2007 { &[0x60] } else { &[] };
        assert_eq!(styles, want, "{v}");
    }
}

/// What a left-out multileader owned stays when something else of the file
/// names it: as another dictionary's entry or by an extended record's hard
/// pointer, which is its owner then, with what it owns itself; a soft
/// pointer does not keep it.
#[test]
fn what_something_else_names_stays() {
    let record_of = |code: i32| {
        vec![
            pair(0, "XRECORD"),
            pair(5, "70"),
            pair(330, "C"),
            pair(100, "AcDbXrecord"),
            pair(280, "1"),
            pair(code, "52"),
        ]
    };
    for (by, owner) in [("entry", Some("C")), ("hard", Some("70")), ("soft", None)] {
        let mut pairs = mleaders();
        if by == "entry" {
            // One more entry of the root dictionary.
            let at = pairs
                .iter()
                .position(|p| p.code == 3 && p.value == "ACAD_SCALELIST")
                .unwrap();
            pairs.splice(at..at, [pair(3, "MITCAD_KEPT"), pair(350, "52")]);
        } else {
            let end = pairs.len() - 2;
            assert_eq!(pairs[end].value, "ENDSEC");
            pairs.splice(end..end, record_of(if by == "hard" { 340 } else { 330 }));
        }
        for v in VERSIONS.into_iter().filter(|v| !has_multileaders(*v)) {
            let what = format!("{v}: {by}");
            let written = write(&pairs, &options(v, v)).unwrap();
            assert_eq!(missing(&written.bytes), [""; 0], "{what}");
            let has = objects_of(&written.bytes);
            assert!(!has.contains(&0x51), "{what}");
            let left = if owner.is_some() { 1 } else { 3 };
            assert_eq!(written.left_out.get("DICTIONARY"), Some(&left), "{what}");
            let again = convert(&written.bytes).unwrap();
            assert_eq!(again.failed, 0, "{what}: {:?}", again.warnings);
            let recs = records(&again.pairs);
            let owner_of = |h: &str| {
                record(&recs, "DICTIONARY", h)
                    .and_then(|g| g.iter().find(|p| p.code == 330))
                    .map(|p| p.value.as_str())
            };
            assert_eq!(owner_of("52"), owner, "{what}");
            assert_eq!(owner_of("55"), owner.map(|_| "52"), "{what}");
        }
    }
}

/// A group of a left-out multileader and a line has the line only.
#[test]
fn a_group_has_only_members_of_the_file() {
    for v in VERSIONS {
        let mut pairs = convert(&sample2d::drawing(v)).unwrap().pairs;
        let group = pairs
            .iter()
            .position(|p| p.code == 100 && p.value == "AcDbGroup")
            .unwrap();
        let member = pairs[group..]
            .iter_mut()
            .find(|p| p.code == 340 && hex_handle(&p.value) == handles::CIRCLE)
            .unwrap();
        member.value = format!("{:X}", handles::MLEADER);
        let written = write(&pairs, &options(v, v)).unwrap();
        let members: Vec<u64> = object(&written.bytes, handles::GROUP, |o| {
            common_of(o).unwrap();
            o.rest_handles().into_iter().map(|(_, h)| h).collect()
        });
        let mut want = vec![handles::LINE];
        if has_multileaders(v) {
            want.push(handles::MLEADER);
        }
        assert_eq!(members, want, "{v}");
    }
}

/// An object kept as stored, whose bytes name reactors and an extension
/// dictionary the file does not have, is written with those it has, its
/// own data, strings and handles as they were; an entity likewise, with
/// its other groups the same.
#[test]
fn reactors_and_extension_dictionaries_are_those_of_the_file() {
    for v in VERSIONS {
        let bytes = sample2d::drawing_with(v, "ACDBASSOC2DCONSTRAINTGROUP");
        let first = convert(&bytes).unwrap();
        let mut w = ObjectWriter::new(v, 501, handles::UNKNOWN, false);
        w.data.bl(3);
        if v >= Version::R2004 {
            w.data.bit(false);
        }
        if v >= Version::R2013 {
            w.data.bit(false);
        }
        w.h(4, handles::ROOT);
        w.h(4, handles::LINE);
        w.h(4, NO_OBJECT);
        w.h(4, handles::CIRCLE);
        w.h(3, NO_OBJECT);
        w.data.bl(7).bd(2.5);
        w.text("kept");
        w.h(5, handles::INSERT);
        let unknown = format!("{:X}", handles::UNKNOWN);
        let mut pairs = with_stored(&first.pairs, &unknown, stored_group(v, 501, w));
        // The circle's reactors and extension dictionary.
        let circle = format!("{:X}", handles::CIRCLE);
        let at = pairs
            .windows(2)
            .position(|p| p[0].value == "CIRCLE" && p[1].code == 5 && p[1].value == circle)
            .unwrap();
        let no_object = format!("{NO_OBJECT:X}");
        let line = format!("{:X}", handles::LINE);
        pairs.splice(
            at + 2..at + 2,
            [
                pair(102, "{ACAD_REACTORS"),
                pair(330, &no_object),
                pair(330, &line),
                pair(102, "}"),
                pair(102, "{ACAD_XDICTIONARY"),
                pair(360, &no_object),
                pair(102, "}"),
            ],
        );
        let written = write(&pairs, &options(v, v)).unwrap();
        assert_eq!(missing(&written.bytes), [""; 0], "{v}");
        object(&written.bytes, handles::UNKNOWN, |o| {
            let common = common_of(o).unwrap();
            assert_eq!(common.owner, handles::ROOT, "{v}");
            assert_eq!(common.reactors, [handles::LINE, handles::CIRCLE], "{v}");
            assert_eq!(common.xdic, 0, "{v}");
            assert_eq!(o.data.bl().unwrap(), 7, "{v}");
            assert_eq!(o.data.bd().unwrap(), 2.5, "{v}");
            assert_eq!(o.text().unwrap(), "kept", "{v}");
            o.at_data_end().unwrap();
            assert_eq!(o.rest_handles(), [(5, handles::INSERT)], "{v}");
        });
        object(&written.bytes, handles::CIRCLE, |o| {
            assert_eq!(common_of(o).unwrap().reactors, [handles::LINE], "{v}");
        });
        // The circle's own groups as the drawing has them.
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let own = |pairs: &[Pair]| -> Vec<(i32, String)> {
            let recs = records(pairs);
            let groups = record(&recs, "CIRCLE", &circle).unwrap();
            groups
                .iter()
                .skip_while(|p| p.code != 100)
                .map(|p| (p.code, p.value.clone()))
                .collect()
        };
        assert_eq!(own(&again.pairs), own(&first.pairs), "{v}");
    }
}

/// The groups written again: a dictionary's missing entry goes with its
/// name, its missing default becomes none, an entry of no object (0)
/// stays; nothing is written again where nothing is missing.
#[test]
fn a_dictionary_loses_its_missing_entries_with_their_names() {
    let rec = |entries: &[(i32, &str)]| Rec {
        kind: "ACDBDICTIONARYWDFLT".to_string(),
        body: entries.iter().map(|(c, v)| (*c, v.to_string())).collect(),
        ..Rec::default()
    };
    let there = |h: u64| h == 0x10;
    let all = rec(&[(281, "1"), (3, "A"), (350, "10"), (3, "B"), (350, "0")]);
    assert_eq!(without_missing(&all, there), None);
    let some = rec(&[
        (281, "1"),
        (3, "A"),
        (350, "10"),
        (3, "Gone"),
        (360, "11"),
        (3, "B"),
        (350, "0"),
        (100, "AcDbDictionaryWithDefault"),
        (340, "11"),
    ]);
    let want = rec(&[
        (281, "1"),
        (3, "A"),
        (350, "10"),
        (3, "B"),
        (350, "0"),
        (100, "AcDbDictionaryWithDefault"),
        (340, "0"),
    ]);
    assert_eq!(without_missing(&some, there), Some(want.body));
}

/// The region of [`naming`]: without a body, so every version leaves it
/// out.
const REGION: &str = "7A0";

/// Groups from `code|value|…`.
fn groups(text: &str) -> Vec<Pair> {
    mitcad_dxf::tokenize(text.replace('|', "\n").as_bytes()).unwrap()
}

/// The place of the first group at or after `from` of a code and value.
fn place(pairs: &[Pair], from: usize, code: i32, value: &str) -> usize {
    let found = pairs[from..]
        .iter()
        .position(|p| p.code == code && p.value == value);
    from + found.unwrap_or_else(|| panic!("{code} {value}"))
}

/// The place after a marker of the record of a kind and handle.
fn after_marker(pairs: &[Pair], kind: &str, handle: u64, marker: &str) -> usize {
    let handle = format!("{handle:X}");
    let at = pairs
        .windows(2)
        .position(|p| p[0].value == kind && p[1].code == 5 && p[1].value == handle)
        .unwrap();
    place(pairs, at, 100, marker) + 1
}

/// The 2D test drawing of R2007 with a region without its body and, naming
/// `named` in their own data (`None`: naming nothing there), a leader in
/// the model space and one in the block, an image, a hatch of two paths
/// (the first of `named` and the line, the second of `named` only), the
/// model's viewport (a frozen layer besides the layer of the walls, its
/// clip outline) and the text's field (an object before the line, a value
/// of its data set besides its own value, the line).
fn naming(named: Option<&str>) -> Vec<Pair> {
    let mut pairs = convert(&sample2d::drawing(Version::R2007)).unwrap().pairs;
    let name = |code: i32| named.map_or(String::new(), |h| format!("{code}|{h}|"));
    let or_none = named.unwrap_or("0");
    let line = format!("{:X}", handles::LINE);
    let leader = |handle: &str, owner: u64| {
        format!(
            "0|LEADER|5|{handle}|330|{owner:X}|100|AcDbEntity|8|0|100|AcDbLeader|3|ISO-25|\
             71|1|72|0|73|0|74|0|40|2.5|41|0|76|2|10|1|20|2|30|0|10|6|20|7|30|0|{}",
            name(340)
        )
    };
    // The field's own groups.
    let at = after_marker(&pairs, "FIELD", handles::TEXT_FIELD, "AcDbField");
    let end = at + pairs[at..].iter().position(|p| p.code == 0).unwrap();
    let field = format!(
        "1|AcObjProp|2|\\AcObjProp Object(%<\\_ObjIdx 1>%).Length|90|1|360|{:X}|\
         97|2|331|{or_none}|331|{line}|91|63|92|0|94|9|95|2|96|0|300||93|1|\
         6|ObjectPropertyId|93|0|90|64|330|{or_none}|94|0|300||302||304|ACVALUE_END|\
         7|ACFD_FIELD_VALUE|93|0|90|64|330|{line}|94|0|300||302||304|ACVALUE_END|\
         301||98|0|",
        handles::TEXT_FIELD_VALUE
    );
    pairs.splice(at..end, groups(&field));
    let at = after_marker(&pairs, "VIEWPORT", handles::MODEL_VIEWPORT, "AcDbViewport");
    let viewport = format!("331|{:X}|{}{}", handles::LAYER_WALLS, name(331), name(340));
    pairs.splice(at..at, groups(&viewport));
    // The model space's entities.
    let paths = |sources: &[&str]| {
        let mut out = "92|3|72|0|73|1|93|3|10|1|20|1|10|9|20|1|10|9|20|5|".to_string();
        out.push_str(&format!("97|{}|", sources.len()));
        for h in sources {
            out.push_str(&format!("330|{h}|"));
        }
        out
    };
    let first: Vec<&str> = named.into_iter().chain([line.as_str()]).collect();
    let second: Vec<&str> = named.into_iter().collect();
    let model = handles::MODEL;
    let entities = format!(
        "0|REGION|5|{REGION}|330|{model:X}|100|AcDbEntity|8|0|100|AcDbModelerGeometry|290|0|\
         {}\
         0|IMAGE|5|7A2|330|{model:X}|100|AcDbEntity|8|0|100|AcDbRasterImage|90|0|\
         10|0|20|0|30|0|11|0.1|21|0|31|0|12|0|22|0.1|32|0|13|640|23|480|{}70|7|\
         280|0|281|50|282|50|283|0|{}71|1|91|2|14|-0.5|24|-0.5|14|639.5|24|479.5|\
         0|HATCH|5|7A3|330|{model:X}|100|AcDbEntity|8|0|100|AcDbHatch|\
         10|0|20|0|30|0|210|0|220|0|230|1|2|SOLID|70|1|71|1|91|2|{}{}75|0|76|1|98|0|",
        leader("7A1", model),
        name(340),
        name(360),
        paths(&first),
        paths(&second)
    );
    let section = place(&pairs, 0, 2, "ENTITIES");
    let end = place(&pairs, section, 0, "ENDSEC");
    pairs.splice(end..end, groups(&entities));
    // The block's leader.
    let section = place(&pairs, 0, 2, "BLOCKS");
    let block = place(&pairs, section, 2, "Bolt");
    let end = place(&pairs, block, 0, "ENDBLK");
    pairs.splice(end..end, groups(&leader("7A5", handles::BOLT)));
    pairs
}

/// The values of a code among a record's own groups.
fn values(pairs: &[Pair], kind: &str, handle: &str, code: i32) -> Vec<String> {
    let recs = records(pairs);
    let groups = record(&recs, kind, handle).unwrap_or_else(|| panic!("{kind} {handle}"));
    groups
        .iter()
        .skip_while(|p| p.code != 100)
        .filter(|p| p.code == code)
        .map(|p| p.value.clone())
        .collect()
}

/// A hatch, leaders (one in a block), a viewport, an image and a field that
/// name a region the version leaves out, in every version: the file has no
/// reference to it, its hatch's boundary objects are counted without it,
/// and it reads back as the drawing that names nothing there, the hatch's
/// curves and the leaders' points among it. A field's objects keep their
/// places. What the file has is named as before.
#[test]
fn what_an_entity_or_a_field_names_is_in_the_file() {
    let line = format!("{:X}", handles::LINE);
    let line = line.as_str();
    let walls = format!("{:X}", handles::LAYER_WALLS);
    let walls = walls.as_str();
    let viewport = format!("{:X}", handles::MODEL_VIEWPORT);
    let field = format!("{:X}", handles::TEXT_FIELD);
    let without = naming(Some(REGION));
    let none = naming(None);
    let there = naming(Some(line));
    let read = |v: Version, pairs: &[Pair]| {
        let written = write(pairs, &options(v, Version::R2007)).unwrap();
        assert_eq!(written.left_out.get("REGION"), Some(&1), "{v}");
        assert_eq!(missing(&written.bytes), [""; 0], "{v}");
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        again.pairs
    };
    for v in VERSIONS {
        let got = read(v, &without);
        let of = |kind: &str, handle: &str, code: i32| values(&got, kind, handle, code);
        assert_eq!(of("HATCH", "7A3", 97), ["1", "0"], "{v}");
        assert_eq!(of("HATCH", "7A3", 330), [line], "{v}");
        assert_eq!(of("HATCH", "7A3", 93), ["3", "3"], "{v}");
        for leader in ["7A1", "7A5"] {
            assert_eq!(of("LEADER", leader, 340), [""; 0], "{v}");
            assert_eq!(of("LEADER", leader, 76), ["2"], "{v}");
        }
        assert_eq!(of("VIEWPORT", &viewport, 331), [walls], "{v}");
        assert_eq!(of("VIEWPORT", &viewport, 340), [""; 0], "{v}");
        assert_eq!(of("IMAGE", "7A2", 340), ["0"], "{v}");
        assert_eq!(of("IMAGE", "7A2", 360), [""; 0], "{v}");
        let has_fields = v >= Version::R2004;
        if has_fields {
            assert_eq!(of("FIELD", &field, 331), ["0", line], "{v}");
            // Its data set's value, then its own.
            assert_eq!(of("FIELD", &field, 330), ["0", line], "{v}");
        }
        let plain = |pairs: &[Pair]| -> Vec<(i32, String)> {
            pairs.iter().map(|p| (p.code, p.value.clone())).collect()
        };
        assert_eq!(plain(&got), plain(&read(v, &none)), "{v}");
        let got = read(v, &there);
        let of = |kind: &str, handle: &str, code: i32| values(&got, kind, handle, code);
        assert_eq!(of("HATCH", "7A3", 97), ["2", "1"], "{v}");
        assert_eq!(of("HATCH", "7A3", 330), [line; 3], "{v}");
        for leader in ["7A1", "7A5"] {
            assert_eq!(of("LEADER", leader, 340), [line], "{v}");
        }
        assert_eq!(of("VIEWPORT", &viewport, 331), [walls, line], "{v}");
        assert_eq!(of("VIEWPORT", &viewport, 340), [line], "{v}");
        assert_eq!(of("IMAGE", "7A2", 340), [line], "{v}");
        assert_eq!(of("IMAGE", "7A2", 360), [line], "{v}");
        if has_fields {
            assert_eq!(of("FIELD", &field, 331), [line; 2], "{v}");
            assert_eq!(of("FIELD", &field, 330), [line; 2], "{v}");
        }
    }
}

/// What [`referring`] names that no version has: the region without its
/// body, a material without its stored bytes, a scale of no size and a
/// field with a value of a type the writer has no layout for.
const LEFT_OUT: [&str; 4] = [REGION, "7A6", "7A7", "7A8"];

/// The handles of [`referring`]'s block `Bolt`: its `BLOCK` and `ENDBLK`.
const BOLT_ENDS: [u64; 2] = [0x1F, 0x20];

/// The 2D test drawing of R2007 with the objects of [`LEFT_OUT`], and
/// naming `names` (an object for the styles, blocks, line types, attribute
/// definitions and plot styles, a material, a scale, a field): the layer of
/// the walls, a line, a block reference's attribute and end, the block's
/// own entities and a region with its body (each its material and plot
/// style), a table of a text cell and a block cell, a multileader of a text
/// and a block with its style, a multileader's and a text's context data,
/// and a multiline. A second multiline has its style by its name only: one
/// kept as stored in a version before those written.
fn referring(names: [&str; 4]) -> Vec<Pair> {
    let [name, material, scale, field] = names;
    let mut pairs = convert(&sample2d::drawing(Version::R2007)).unwrap().pairs;
    let looks = format!("347|{material}|380|3|390|{name}|");
    let at = after_marker(
        &pairs,
        "LAYER",
        handles::LAYER_WALLS,
        "AcDbLayerTableRecord",
    );
    pairs.splice(at..at, groups(&format!("390|{name}|347|{material}|")));
    for (kind, handle) in ["BLOCK", "ENDBLK"].into_iter().zip(BOLT_ENDS) {
        let at = after_marker(&pairs, kind, handle, "AcDbEntity");
        pairs.splice(at..at, groups(&looks));
    }
    let b = BY_BLOCK;
    let model = handles::MODEL;
    let root = handles::ROOT;
    // The context data of the test's multileaders, a block beside its text.
    let content = context(1.0, [12.0, 6.0])
        .replace("|340|11|", &format!("|340|{name}|"))
        .replace("|340|0|171|", &format!("|340|{name}|171|"))
        .replace("|341|0|93|", &format!("|341|{name}|93|"))
        .replace(
            "|296|0|",
            &format!("|296|1|341|{name}|14|0|24|0|34|1|15|1|25|2|35|0|16|1|26|1|36|1|46|0|93|{b}|"),
        );
    let mline = |handle: &str, style: &str, named: &str| {
        let vertex =
            |x: i32| format!("11|{x}|21|0|31|0|12|1|22|0|32|0|13|0|23|1|33|0|74|1|41|0|75|0|");
        format!(
            "0|MLINE|5|{handle}|330|{model:X}|100|AcDbEntity|8|0|100|AcDbMline|2|{style}|\
             340|{named}|40|1|70|0|71|1|72|2|73|1|10|0|20|0|30|0|{}{}",
            vertex(0),
            vertex(5)
        )
    };
    let entities = format!(
        "0|REGION|5|{REGION}|330|{model:X}|100|AcDbEntity|8|0|100|AcDbModelerGeometry|290|0|\
         0|LINE|5|7B2|330|{model:X}|100|AcDbEntity|8|0|{looks}100|AcDbLine|\
         10|1|20|1|30|0|11|2|21|1|31|0|\
         0|INSERT|5|7B3|330|{model:X}|100|AcDbEntity|8|0|100|AcDbBlockReference|66|1|\
         2|Bolt|10|0|20|0|30|0|\
         0|ATTRIB|5|7B4|330|7B3|100|AcDbEntity|8|0|{looks}100|AcDbText|\
         10|0|20|0|30|0|40|2.5|1|M8|100|AcDbAttribute|2|SIZE|70|0|\
         0|SEQEND|5|7B5|330|7B3|100|AcDbEntity|8|0|{looks}\
         0|ACAD_TABLE|5|7AE|330|{model:X}|100|AcDbEntity|8|0|\
         100|AcDbBlockReference|2||10|0|20|0|30|0|100|AcDbTable|342|{name}|343|{name}|\
         11|1|21|0|31|0|90|22|91|1|92|2|141|5|142|20|142|20|\
         171|1|172|0|173|0|174|0|175|1|176|1|145|0|1|Seven|344|{field}|\
         171|2|172|0|173|0|174|0|175|1|176|1|145|0|144|1|179|1|179|1|300|A|\
         340|{name}|331|{name}|\
         0|MULTILEADER|5|7AB|330|{model:X}|100|AcDbEntity|8|0|100|AcDbMLeader|270|2|\
         300|CONTEXT_DATA{{|{content}301|}}|340|{name}|90|0|170|1|91|{b}|341|{name}|171|-2|\
         290|1|291|1|41|0|342|{name}|42|4|172|2|343|{name}|173|1|95|1|174|1|175|2|92|{b}|\
         292|0|344|{name}|93|{b}|10|1|20|1|30|1|43|0|176|0|293|0|94|1|345|{name}|\
         330|{name}|302|A|177|1|44|0|294|0|178|0|179|1|45|1|271|0|273|9|272|9|295|0|\
         {}{}",
        mline("7AD", "Standard", name),
        mline("7B7", "Walls", "0")
    );
    let mut entities = groups(&entities);
    // A region with its body: its lines up to R2010, the data section's
    // bytes from R2013 on.
    entities.extend(groups(&format!(
        "0|REGION|5|7B6|330|{model:X}|100|AcDbEntity|8|0|{looks}100|AcDbModelerGeometry|\
         290|0|2|{{0123ABCD-89EF-4567-8899-AABBCCDDEEFF}}|70|1|"
    )));
    let lines = crate::solid::dxf_lines(SQUARE.as_bytes());
    entities.extend(lines.iter().map(|(code, line)| pair(*code, line)));
    let section = place(&pairs, 0, 2, "ENTITIES");
    let end = place(&pairs, section, 0, "ENDSEC");
    pairs.splice(end..end, entities);
    let [_, no_material, no_scale, no_field] = LEFT_OUT;
    let objects = format!(
        "0|MATERIAL|5|{no_material}|330|{root:X}|100|AcDbMaterial|1|Steel|\
         0|SCALE|5|{no_scale}|330|{root:X}|100|AcDbScale|70|0|300|None|140|0|141|1|290|0|\
         0|FIELD|5|{no_field}|330|{:X}|100|AcDbField|1|AcVar|2|Title|90|0|97|0|\
         91|63|92|0|94|9|95|2|96|0|300||93|0|\
         7|ACFD_FIELD_VALUE|93|0|90|1024|91|0|94|0|300||302||304|ACVALUE_END|301||98|0|\
         0|{TEXT}|5|7A9|330|{root:X}|100|AcDbObjectContextData|70|4|290|1|\
         100|AcDbAnnotScaleObjectContextData|340|{scale}|100|AcDbTextObjectContextData|\
         70|0|50|0|10|1|20|2|11|1|21|2|\
         0|ACDB_MLEADEROBJECTCONTEXTDATA_CLASS|5|7AA|330|{root:X}|\
         100|AcDbObjectContextData|70|4|290|1|100|AcDbAnnotScaleObjectContextData|\
         340|{scale}|{content}\
         0|MLEADERSTYLE|5|7AC|330|{:X}|100|AcDbMLeaderStyle|179|2|170|2|171|1|172|0|\
         90|2|40|0|41|0|173|1|91|{b}|340|{name}|92|-2|290|1|42|2|291|1|43|8|3|Notes|\
         341|{name}|44|3|300||342|{name}|174|1|178|1|175|1|176|0|93|{b}|45|3.5|292|0|297|0|\
         46|3|343|{name}|94|{b}|47|1|49|1|140|1|293|1|141|0|294|1|177|0|142|1|295|0|296|0|\
         143|3.75|271|0|272|9|273|9|298|0|\
         0|MLINESTYLE|5|7B0|330|{root:X}|100|AcDbMlineStyle|2|Standard|70|0|3||62|256|\
         51|90|52|90|71|1|49|0|62|256|6|BYLAYER|\
         0|MLINESTYLE|5|7B1|102|{{MITCAD_DWG|1|AC1014|70|73|310|00|102|}}|330|{root:X}|\
         100|AcDbMlineStyle|2|Walls|70|0|",
        handles::TABLE,
        handles::MLEADER_STYLES
    );
    let end = pairs.len() - 2;
    assert_eq!(pairs[end].value, "ENDSEC");
    pairs.splice(end..end, groups(&objects));
    let body = binary_body();
    let mut data = format!(
        "0|SECTION|2|ACDSDATA|0|ACDSRECORD|90|0|2|AcDbDs::ID|280|10|320|7B6|2|ASM_Data|\
         280|15|94|{}|",
        body.len()
    );
    for chunk in body.chunks(127) {
        let hex: String = chunk.iter().map(|b| format!("{b:02X}")).collect();
        data.push_str(&format!("310|{hex}|"));
    }
    data.push_str("0|ENDSEC|");
    let end = pairs.len() - 1;
    assert_eq!(pairs[end].value, "EOF");
    pairs.splice(end..end, groups(&data));
    pairs
}

/// [`write`] with the tables and multileaders written too in the versions
/// whose files leave them out ([`refused`]).
fn write_refused_too(pairs: &[Pair], options: &Options) -> Result<Written, DwgError> {
    let beyond = Beyond {
        tables: true,
        multileaders: true,
        ..Beyond::default()
    };
    write_beyond(pairs, options, beyond)
}

/// [`write`] or [`write_refused_too`].
type Writer = fn(&[Pair], &Options) -> Result<Written, DwgError>;

/// A table, a multileader and its style, context data, a multiline, a layer
/// and entities of every kind of record that name what the version leaves
/// out, in every version, also with the tables and multileaders a version's
/// file leaves out ([`refused`]) written: the file has no reference to it,
/// and is byte for byte the one of the drawing that names nothing there,
/// with the same left out. The table's cell shows its own text. What the
/// file has is named as before.
#[test]
fn what_tables_multileaders_layers_and_materials_name_is_in_the_file() {
    let bolt = format!("{:X}", handles::BOLT);
    let bolt = bolt.as_str();
    let value = format!("{:X}", handles::TEXT_FIELD_VALUE);
    let without = referring(LEFT_OUT);
    let none = referring(["0"; 4]);
    let there = referring([bolt, bolt, bolt, &value]);
    for v in VERSIONS {
        for (refused_too, write) in [
            (false, write as Writer),
            (true, write_refused_too as Writer),
        ] {
            let what = format!("{v}, refused too: {refused_too}");
            let written = |pairs: &[Pair]| {
                let written = write(pairs, &options(v, Version::R2007)).unwrap();
                for kind in ["REGION", "MATERIAL", "SCALE"] {
                    assert_eq!(written.left_out.get(kind), Some(&1), "{what}: {kind}");
                }
                assert!(written.left_out.contains_key("FIELD"), "{what}");
                assert_eq!(missing(&written.bytes), [""; 0], "{what}");
                written
            };
            let got = written(&without);
            let plain = written(&none);
            let kept = written(&there);
            assert_eq!(got.left_out, plain.left_out, "{what}");
            assert!(got.bytes == plain.bytes, "{what}: not the plain drawing");
            let has_table = table::written_in(v) && (refused_too || !refused("ACAD_TABLE", v));
            let has_mleader = mleader::written_in(v) && (refused_too || !refused("MULTILEADER", v));
            for (bytes, name) in [(&got.bytes, "0"), (&kept.bytes, bolt)] {
                let what = format!("{what}: {name}");
                let again = convert(bytes).unwrap();
                assert_eq!(again.failed, 0, "{what}: {:?}", again.warnings);
                let of =
                    |kind: &str, handle: &str, code: i32| values(&again.pairs, kind, handle, code);
                let named = |kind: &str, handle: &str, codes: &[i32]| {
                    for code in codes {
                        let got = of(kind, handle, *code);
                        let all = !got.is_empty() && got.iter().all(|x| x == name);
                        assert!(all, "{what}: {kind} {handle}, {code}: {got:?}");
                    }
                };
                named(TEXT, "7A9", &[340]);
                if has_table {
                    named("ACAD_TABLE", "7AE", &[331, 340, 342, 343]);
                    assert_eq!(of("ACAD_TABLE", "7AE", 300), ["A"], "{what}");
                    if name == "0" {
                        assert_eq!(of("ACAD_TABLE", "7AE", 344), [""; 0], "{what}");
                        assert_eq!(of("ACAD_TABLE", "7AE", 1), ["Seven"], "{what}");
                    } else {
                        assert_eq!(of("ACAD_TABLE", "7AE", 344), [value.as_str()], "{what}");
                    }
                }
                if has_mleader {
                    named("MULTILEADER", "7AB", &[330, 340, 341, 342, 343, 344]);
                    assert_eq!(of("MULTILEADER", "7AB", 304)[0], "Note", "{what}");
                    let context = "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS";
                    named(context, "7AA", &[340, 341]);
                }
                if has_mleader && v < Version::R2010 {
                    named("MULTILEADER", "7AB", &[345]);
                }
                if mleader::written_in(v) {
                    named("MLEADERSTYLE", "7AC", &[340, 341, 342, 343]);
                }
                // The standard style where the multiline's is not there.
                let style = if name == "0" { "7B0" } else { name };
                assert_eq!(of("MLINE", "7AD", 340), [style], "{what}");
                assert_eq!(of("MLINE", "7B7", 340), ["7B0"], "{what}");
                let has_materials = v >= Version::R2007;
                let one = |has: bool| if has { vec![bolt] } else { Vec::new() };
                let walls = format!("{:X}", handles::LAYER_WALLS);
                let named_there = name != "0";
                assert_eq!(of("LAYER", &walls, 390), one(named_there), "{what}");
                let material = one(named_there && has_materials);
                assert_eq!(of("LAYER", &walls, 347), material, "{what}");
                // The entities' own: by layer without them.
                for h in [0x7B2, 0x7B4, 0x7B5, 0x7B6].into_iter().chain(BOLT_ENDS) {
                    let (plot_style, material) = object(bytes, h, |o| {
                        let common = entity_common(o).unwrap();
                        (common.plot_style, common.material)
                    });
                    let want = if named_there {
                        (3, handles::BOLT)
                    } else {
                        (0, 0)
                    };
                    assert_eq!(plot_style, want, "{what}: {h:X}");
                    let want = (named_there && has_materials).then_some(handles::BOLT);
                    assert_eq!(material, want, "{what}: {h:X}");
                }
                // The region with its body.
                assert_eq!(again.entities.get("REGION"), Some(&1), "{what}");
                let bodies = Doc::parse(&again.pairs).unwrap().bodies;
                let want = (v >= Version::R2013).then(|| (0x7B6_u64, binary_body()));
                assert!(bodies.into_iter().eq(want), "{what}: the region's body");
            }
        }
    }
}

/// An image definition reactor has its image as its owner in a `.dwg`: it
/// goes with an image the file does not have, and is written with one it
/// has.
#[test]
fn an_image_definition_reactor_goes_with_its_image() {
    let reactor = |image: &str| {
        let mut pairs = naming(None);
        let end = pairs.len() - 2;
        assert_eq!(pairs[end].value, "ENDSEC");
        let reactor = format!(
            "0|IMAGEDEF_REACTOR|5|7B8|330|{image}|100|AcDbRasterImageDefReactor|90|2|330|{image}|"
        );
        pairs.splice(end..end, groups(&reactor));
        pairs
    };
    for v in VERSIONS {
        for (image, has) in [("7A2", true), (REGION, false)] {
            let what = format!("{v}: {image}");
            let written = write(&reactor(image), &options(v, Version::R2007)).unwrap();
            assert_eq!(missing(&written.bytes), [""; 0], "{what}");
            assert_eq!(objects_of(&written.bytes).contains(&0x7B8), has, "{what}");
            let left = written.left_out.get("IMAGEDEF_REACTOR");
            assert_eq!(left, (!has).then_some(&1), "{what}");
        }
    }
}

/// Whether header variables name these handles one after another (each its
/// code and handle), wherever its bits start.
fn header_names(header: &[u8], names: &[(u8, u64)]) -> bool {
    let mut w = BitWriter::new(Version::R2000);
    for (code, handle) in names {
        w.handle(*code, *handle);
    }
    let bits = |bytes: &[u8]| -> Vec<bool> {
        let of = |b: &u8| {
            let b = *b;
            (0..8).rev().map(move |k| (b >> k) & 1 != 0)
        };
        bytes.iter().flat_map(of).collect()
    };
    let want = bits(&w.data);
    bits(header).windows(want.len()).any(|x| x == want)
}

/// What the tables' entries, the layouts and the header of [`setting`]
/// name that no version has: a material without its stored bytes, and a
/// dictionary whose owner is not there (named by soft pointers only, which
/// do not keep it).
const NOT_THERE: [&str; 2] = ["7C0", "7C1"];

/// The multiline style `Standard` of [`setting`].
const MLINE_STANDARD: u64 = 0x7C2;

/// The entries of the root dictionary the header names, in its order.
const HEADER_DICTIONARIES: [&str; 8] = [
    "ACAD_GROUP",
    "ACAD_MLINESTYLE",
    "ACAD_LAYOUT",
    "ACAD_PLOTSETTINGS",
    "ACAD_PLOTSTYLENAME",
    "ACAD_MATERIAL",
    "ACAD_COLOR",
    "ACAD_VISUALSTYLE",
];

/// The 2D test drawing of R2007 with the objects of [`NOT_THERE`], and
/// naming `names` (the second by soft pointers): its dimension style, the
/// block `Bolt`'s record and its layouts; a coordinate system, a line type
/// with a text, a view and the active viewport table entry added; and the
/// dictionaries the header names (no entries of them for the name 0). Its
/// multiline style is one kept as stored in a version before those written,
/// or, with `mline_style`, one the file has.
fn setting(names: [&str; 2], mline_style: bool) -> Vec<Pair> {
    let [name, soft] = names;
    let mut pairs = convert(&sample2d::drawing(Version::R2007)).unwrap().pairs;
    let header = place(&pairs, 0, 2, "HEADER") + 1;
    pairs.splice(header..header, groups("9|$DIMSTYLE|2|ISO-25|"));
    let mut dimension_style = String::new();
    for code in 340..=347 {
        dimension_style.push_str(&format!("{code}|{name}|"));
    }
    let at = place(&pairs, 0, 105, &format!("{:X}", handles::ISO25));
    let at = place(&pairs, at, 100, "AcDbDimStyleTableRecord") + 1;
    pairs.splice(at..at, groups(&dimension_style));
    let marker = "AcDbBlockTableRecord";
    let at = after_marker(&pairs, "BLOCK_RECORD", handles::BOLT, marker);
    pairs.splice(at..at, groups(&format!("340|{name}|")));
    for (table, entry) in [
        (
            "UCS",
            format!(
                "0|UCS|5|7C3|330|0|100|AcDbSymbolTableRecord|100|AcDbUCSTableRecord|2|Front|\
                 70|0|10|0|20|0|30|0|11|1|21|0|31|0|12|0|22|1|32|0|79|0|146|0|346|{name}|"
            ),
        ),
        (
            "LTYPE",
            format!(
                "0|LTYPE|5|7C4|330|{:X}|100|AcDbSymbolTableRecord|100|AcDbLinetypeTableRecord|\
                 2|Gas|70|0|3|Gas line|72|65|73|2|40|3|49|2|74|0|49|-1|74|2|75|0|340|{name}|\
                 46|1|50|0|44|0|45|0|9|GAS|",
                handles::LTYPE_CONTROL
            ),
        ),
    ] {
        let tables = place(&pairs, 0, 2, "TABLES");
        let at = place(&pairs, tables, 2, table);
        let end = place(&pairs, at, 0, "ENDTAB");
        pairs.splice(end..end, groups(&entry));
    }
    // The drawing has no view and no viewport table.
    let view = format!(
        "0|TABLE|2|VIEW|5|7C5|330|0|100|AcDbSymbolTable|70|1|\
         0|VIEW|5|7C6|330|7C5|100|AcDbSymbolTableRecord|100|AcDbViewTableRecord|2|Detail|70|0|\
         40|10|10|0|20|0|41|10|11|0|21|0|31|1|12|0|22|0|32|0|42|50|43|0|44|0|50|0|71|0|281|0|\
         72|1|73|0|332|{soft}|334|{soft}|348|{name}|361|{name}|110|0|120|0|130|0|\
         111|1|121|0|131|0|112|0|122|1|132|0|79|0|146|0|345|{name}|346|{name}|0|ENDTAB|\
         0|TABLE|2|VPORT|5|7C7|330|0|100|AcDbSymbolTable|70|1|\
         0|VPORT|5|7C8|330|7C7|100|AcDbSymbolTableRecord|100|AcDbViewportTableRecord|2|*Active|\
         70|0|332|{soft}|348|{name}|361|{name}|345|{name}|346|{name}|0|ENDTAB|"
    );
    let tables = place(&pairs, 0, 2, "TABLES");
    let end = place(&pairs, tables, 0, "ENDSEC");
    pairs.splice(end..end, groups(&view));
    for layout in [handles::MODEL_LAYOUT, handles::LAYOUT1] {
        let at = after_marker(&pairs, "LAYOUT", layout, "AcDbLayout");
        pairs.splice(
            at..at,
            groups(&format!("331|{name}|345|{name}|346|{name}|")),
        );
    }
    // The root dictionary: these entries instead of its own.
    let at = after_marker(&pairs, "DICTIONARY", handles::ROOT, "AcDbDictionary");
    for own in ["ACAD_GROUP", "ACAD_LAYOUT"] {
        let entry = place(&pairs, at, 3, own);
        pairs.drain(entry..entry + 2);
    }
    if name != "0" {
        let entries: String = HEADER_DICTIONARIES
            .iter()
            .map(|entry| format!("3|{entry}|350|{name}|"))
            .collect();
        pairs.splice(at..at, groups(&entries));
    }
    let [no_layout, no_owner] = NOT_THERE;
    let root = handles::ROOT;
    let stored = if mline_style {
        ""
    } else {
        "102|{MITCAD_DWG|1|AC1014|70|73|310|00|102|}|"
    };
    let objects = format!(
        "0|MATERIAL|5|{no_layout}|330|{root:X}|100|AcDbMaterial|1|Steel|\
         0|DICTIONARY|5|{no_owner}|330|{NO_OBJECT:X}|100|AcDbDictionary|280|0|281|1|\
         0|MLINESTYLE|5|{MLINE_STANDARD:X}|{stored}330|{root:X}|100|AcDbMlineStyle|\
         2|Standard|70|0|3||62|256|51|90|52|90|71|1|49|0|62|256|6|BYLAYER|"
    );
    let end = pairs.len() - 2;
    assert_eq!(pairs[end].value, "ENDSEC");
    pairs.splice(end..end, groups(&objects));
    pairs
}

/// A dimension style, a coordinate system, a block record, a line type, a
/// view, the active viewport table entry, layouts and the header that name
/// what the version leaves out, in every version: the file has no reference
/// to it and is byte for byte the one of the drawing that names nothing
/// there, a dimension style with the standard text style and the model's
/// layout with the active viewport table entry then. What the file has is
/// named as before.
#[test]
fn what_tables_layouts_and_the_header_name_is_in_the_file() {
    let group = format!("{:X}", handles::GROUP);
    let without = setting(NOT_THERE, false);
    let none = setting(["0"; 2], false);
    let there = setting([group.as_str(); 2], true);
    for v in VERSIONS {
        let written = |pairs: &[Pair]| {
            let written = write(pairs, &options(v, Version::R2007)).unwrap();
            assert_eq!(written.left_out.get("MATERIAL"), Some(&1), "{v}");
            let has = objects_of(&written.bytes);
            assert!(NOT_THERE.iter().all(|h| !has.contains(&hex_handle(h))));
            assert_eq!(missing(&written.bytes), [""; 0], "{v}");
            let again = convert(&written.bytes).unwrap();
            assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
            written
        };
        let got = written(&without);
        let plain = written(&none);
        let kept = written(&there);
        assert_eq!(got.left_out, plain.left_out, "{v}");
        assert!(got.bytes == plain.bytes, "{v}: not the plain drawing");
        let r2004 = v >= Version::R2004;
        let r2007 = v >= Version::R2007;
        for (bytes, name) in [(&got.bytes, 0), (&kept.bytes, handles::GROUP)] {
            let what = format!("{v}: {name:X}");
            let own = |handle: u64| -> Vec<u64> {
                object(bytes, handle, |o| {
                    common_of(o).unwrap();
                    o.rest_handles().into_iter().map(|(_, h)| h).collect()
                })
            };
            // The external reference's block first (none), as in each entry.
            let text_style = if name == 0 { handles::STANDARD } else { name };
            let mut style = vec![0, text_style];
            style.resize(if r2007 { 9 } else { 6 }, name);
            assert_eq!(own(handles::ISO25), style, "{what}: the dimension style");
            assert_eq!(own(0x7C3), [0, name], "{what}: the coordinate system");
            assert_eq!(own(0x7C4), [0, 0, name], "{what}: the line type");
            let bolt = own(handles::BOLT);
            assert_eq!(bolt.last(), Some(&name), "{what}: the block record");
            let mut view = vec![0];
            view.resize(if r2007 { 7 } else { 3 }, name);
            assert_eq!(own(0x7C6), view, "{what}: the view");
            view.truncate(6);
            assert_eq!(own(0x7C8), view, "{what}: the viewport table entry");
            // A layout: the view it plots and its visual style (none), its
            // block, active viewport and coordinate systems.
            let first = usize::from(r2004) + usize::from(r2007);
            let active = if name == 0 { 0x7C8 } else { name };
            let model = [handles::MODEL, active, name, name];
            assert_eq!(own(handles::MODEL_LAYOUT)[first..], model, "{what}");
            let paper = [handles::PAPER, name, name, name];
            let layout = own(handles::LAYOUT1);
            assert_eq!(layout[first..first + 4], paper, "{what}");
            // The header: hard pointers (5) and the root dictionary (3).
            let (_, sections) = crate::container::read(bytes).unwrap();
            let names = |handles: &[(u8, u64)]| header_names(&sections.header, handles);
            let mline_style = if name == 0 { 0 } else { MLINE_STANDARD };
            let styles = [(5, handles::ISO25), (5, mline_style)];
            assert!(names(&styles), "{what}: the header's styles");
            let root = [(5, name), (5, name), (3, handles::ROOT)];
            assert!(names(&root), "{what}: the header's groups and styles");
            // Layouts, plot settings and plot styles, from R2004 on
            // materials and colors, from R2007 on visual styles.
            let count = 3 + 2 * usize::from(r2004) + usize::from(r2007);
            let others = vec![(5u8, name); count];
            assert!(names(&others), "{what}: the header's dictionaries");
            for h in [hex_handle(NOT_THERE[0]), MLINE_STANDARD] {
                assert_eq!(names(&[(5, h)]), h == mline_style, "{what}: {h:X}");
            }
        }
    }
}

/// What carries extended data in [`saying`]: entities, what follows one, a
/// block's own entities, tables' entries and an object.
const SAYING: [(&str, u64); 8] = [
    ("LINE", handles::LINE),
    ("ATTRIB", 0x37),
    ("SEQEND", 0x38),
    ("BLOCK", BOLT_ENDS[0]),
    ("ENDBLK", BOLT_ENDS[1]),
    ("LAYER", handles::LAYER_WALLS),
    ("BLOCK_RECORD", handles::BOLT),
    ("GROUP", handles::GROUP),
];

/// The codes of [`saying`]'s extended record that name `names`: the first
/// of them the second (a soft pointer), the others the first.
const RECORD_CODES: [i32; 8] = [330, 340, 350, 360, 390, 399, 480, 481];

/// The 2D test drawing of R2007 with a region without its body, a
/// dictionary whose owner is not there and, naming `names` (the second by
/// what keeps nothing), extended data of every kind of item on the records
/// of [`SAYING`], an extended record and a page setup's visual style. The
/// record's 320 names the region all the same, its 369 the line.
fn saying(names: [&str; 2]) -> Vec<Pair> {
    let [name, soft] = names;
    let mut pairs = convert(&sample2d::drawing(Version::R2007)).unwrap().pairs;
    let line = handles::LINE;
    let extended = format!(
        "1001|MITCADTEST|1000|before|1005|{name}|1002|{{|1005|{soft}|1002|}}|\
         1010|1|1020|2|1030|3|1040|2.5|1070|7|1071|8|1004|0A0B|1003|0|1005|{line:X}|"
    );
    for (kind, handle) in SAYING {
        let handle = format!("{handle:X}");
        let at = pairs
            .windows(2)
            .position(|p| p[0].value == kind && p[1].code == 5 && p[1].value == handle)
            .unwrap_or_else(|| panic!("{kind} {handle}"));
        let end = pairs[at + 1..].iter().position(|p| p.code == 0).unwrap();
        let end = at + 1 + end;
        pairs.splice(end..end, groups(&extended));
    }
    let region = format!(
        "0|REGION|5|{REGION}|330|{:X}|100|AcDbEntity|8|0|100|AcDbModelerGeometry|290|0|",
        handles::MODEL
    );
    let section = place(&pairs, 0, 2, "ENTITIES");
    let end = place(&pairs, section, 0, "ENDSEC");
    pairs.splice(end..end, groups(&region));
    let mut data = format!("1|Data|320|{REGION}|");
    for (k, code) in RECORD_CODES.iter().enumerate() {
        data.push_str(&format!("{code}|{}|", if k == 0 { soft } else { name }));
    }
    let root = handles::ROOT;
    let objects = format!(
        "0|DICTIONARY|5|{}|330|{NO_OBJECT:X}|100|AcDbDictionary|280|0|281|1|\
         0|XRECORD|5|7D0|330|{root:X}|100|AcDbXrecord|280|1|{data}369|{line:X}|90|5|\
         0|PLOTSETTINGS|5|7D1|330|{root:X}|100|AcDbPlotSettings|1|Check plot|\
         2|PDF writer|4|A3|333|{soft}|",
        NOT_THERE[1]
    );
    let end = pairs.len() - 2;
    assert_eq!(pairs[end].value, "ENDSEC");
    pairs.splice(end..end, groups(&objects));
    pairs
}

/// Extended data of entities, their followers, blocks, tables' entries and
/// objects, an extended record and a page setup that name what the version
/// leaves out, in every version: the file has no reference to it and is
/// byte for byte the one of the drawing that names nothing there, every
/// other item in its place. An extended record's 320 stays as the drawing
/// has it. What the file has is named as before.
#[test]
fn what_extended_data_records_and_page_setups_name_is_in_the_file() {
    let group = format!("{:X}", handles::GROUP);
    let line = format!("{:X}", handles::LINE);
    let without = saying([REGION, NOT_THERE[1]]);
    let none = saying(["0"; 2]);
    let there = saying([group.as_str(); 2]);
    for v in VERSIONS {
        let written = |pairs: &[Pair]| {
            let written = write(pairs, &options(v, Version::R2007)).unwrap();
            assert_eq!(written.left_out.get("REGION"), Some(&1), "{v}");
            let has = objects_of(&written.bytes);
            assert!(!has.contains(&hex_handle(NOT_THERE[1])), "{v}");
            assert_eq!(missing(&written.bytes), [""; 0], "{v}");
            written
        };
        let got = written(&without);
        let plain = written(&none);
        let kept = written(&there);
        assert_eq!(got.left_out, plain.left_out, "{v}");
        assert!(got.bytes == plain.bytes, "{v}: not the plain drawing");
        for (bytes, name) in [(&got.bytes, "0"), (&kept.bytes, group.as_str())] {
            let what = format!("{v}: {name}");
            let mut want = vec![handles::MITCADTEST];
            if name != "0" {
                want.extend([handles::GROUP; 2]);
            }
            want.extend([handles::LAYER_0, handles::LINE]);
            for (kind, handle) in SAYING {
                let names = object(bytes, handle, |o| extended_names(&o.eed, v));
                assert!(names.ends_with(&want), "{what}: {kind}: {names:X?}");
            }
            let again = convert(bytes).unwrap();
            assert_eq!(again.failed, 0, "{what}: {:?}", again.warnings);
            let of = |kind: &str, handle: &str, code: i32| values(&again.pairs, kind, handle, code);
            assert_eq!(of("LINE", &line, 1005), [name, name, &line], "{what}");
            assert_eq!(of("LINE", &line, 1000), ["hello", "before"], "{what}");
            assert_eq!(of("LINE", &line, 1002), ["{", "}"], "{what}");
            assert_eq!(of("LINE", &line, 1071), ["8"], "{what}");
            for code in RECORD_CODES {
                assert_eq!(of("XRECORD", "7D0", code), [name], "{what}: {code}");
            }
            assert_eq!(of("XRECORD", "7D0", 320), [REGION], "{what}");
            assert_eq!(of("XRECORD", "7D0", 369), [line.as_str()], "{what}");
            assert_eq!(of("XRECORD", "7D0", 90), ["5"], "{what}");
            // A page setup has a visual style from R2007 on.
            let style = (v >= Version::R2007 && name != "0").then_some(name);
            let style: Vec<&str> = style.into_iter().collect();
            assert_eq!(of("PLOTSETTINGS", "7D1", 333), style, "{what}");
        }
    }
}

/// The extended data of an object kept as stored names what the file has:
/// the handles of an object and a layer it does not have are none, a run of
/// an application it does not have goes; its other items and runs, its data,
/// strings and handles are as they were.
#[test]
fn the_extended_data_of_a_kept_object_is_that_of_the_file() {
    for v in VERSIONS {
        let run = |handle: u64, layer: u64| {
            let mut run = if v >= Version::R2007 {
                vec![0, 2, 0, b'o', 0, b'k', 0]
            } else {
                vec![0, 2, 30, 0, b'o', b'k']
            };
            for h in [handles::LINE, handle] {
                run.push(5);
                run.extend(h.to_be_bytes());
            }
            run.push(3);
            run.extend(layer.to_le_bytes());
            run.extend([70, 7, 0]);
            run
        };
        let whole = run(handles::CIRCLE, handles::LAYER_0);
        let bytes = sample2d::drawing_with(v, "ACDBASSOC2DCONSTRAINTGROUP");
        let mut w = ObjectWriter::new(v, 501, handles::UNKNOWN, false);
        w.eed.push((handles::ACAD, whole.clone()));
        w.eed.push((NO_OBJECT, whole.clone()));
        w.eed.push((handles::MITCADTEST, run(NO_OBJECT, NO_OBJECT)));
        w.data.bl(0);
        if v >= Version::R2004 {
            w.data.bit(true);
        }
        if v >= Version::R2013 {
            w.data.bit(false);
        }
        w.h(4, handles::ROOT);
        if v < Version::R2004 {
            w.h(3, 0);
        }
        w.data.bl(7).bd(2.5);
        w.text("kept");
        w.h(5, handles::INSERT);
        let unknown = format!("{:X}", handles::UNKNOWN);
        let pairs = convert(&bytes).unwrap().pairs;
        let pairs = with_stored(&pairs, &unknown, stored_group(v, 501, w));
        let written = write(&pairs, &options(v, v)).unwrap();
        assert_eq!(missing(&written.bytes), [""; 0], "{v}");
        object(&written.bytes, handles::UNKNOWN, |o| {
            let want = [(handles::ACAD, whole), (handles::MITCADTEST, run(0, 0))];
            assert_eq!(o.eed, want, "{v}");
            assert_eq!(common_of(o).unwrap().owner, handles::ROOT, "{v}");
            assert_eq!(o.data.bl().unwrap(), 7, "{v}");
            assert_eq!(o.data.bd().unwrap(), 2.5, "{v}");
            assert_eq!(o.text().unwrap(), "kept", "{v}");
            o.at_data_end().unwrap();
            assert_eq!(o.rest_handles(), [(5, handles::INSERT)], "{v}");
        });
    }
}

/// The line of [`crowded`] beside the spaces' entities that names the block
/// `Bolt` as its owner.
const BOLT_LINE: u64 = 0x7DF;

/// The 2D test drawing of a version with [`BOLT_LINE`], and with
/// `left_out` entities found not to be written only by their own data:
/// dimensions of an unknown kind first and last in the model space and last
/// in the block `Bolt`, and an entity among the model's and the paper's last
/// viewport kept as stored, whose bytes do not read. Without `left_out` it
/// has none of these.
fn crowded(v: Version, left_out: bool) -> Vec<Pair> {
    let mut pairs = convert(&sample2d::drawing(v)).unwrap().pairs;
    let proxy = format!("{:X}", handles::PROXY);
    if left_out {
        let stored = groups(&format!(
            "102|{{MITCAD_DWG|1|{}|70|500|310|00|102|}}|",
            v.id()
        ));
        let stored = stored.into_iter().map(|p| (p.code, p.value)).collect();
        pairs = with_stored(&pairs, &proxy, stored);
    } else {
        let at = pairs
            .windows(2)
            .position(|p| p[0].code == 0 && p[1].code == 5 && p[1].value == proxy)
            .unwrap();
        let end = pairs[at + 1..].iter().position(|p| p.code == 0).unwrap();
        pairs.drain(at..at + 1 + end);
    }
    let dimension = |handle: &str, owner: u64| {
        let text = format!(
            "0|DIMENSION|5|{handle}|330|{owner:X}|100|AcDbEntity|8|0|100|AcDbDimension|70|7|"
        );
        groups(if left_out { &text } else { "" })
    };
    let section = place(&pairs, 0, 2, "ENTITIES");
    let end = place(&pairs, section, 0, "ENDSEC");
    let bolt = handles::BOLT;
    let mut last = dimension("7D3", handles::MODEL);
    if left_out {
        last.extend(groups(&format!(
            "0|VIEWPORT|5|7D4|102|{{MITCAD_DWG|1|{}|70|34|310|00|102|}}|330|{:X}|\
             100|AcDbEntity|67|1|8|0|",
            v.id(),
            handles::PAPER
        )));
    }
    last.extend(groups(&format!(
        "0|LINE|5|{BOLT_LINE:X}|330|{bolt:X}|100|AcDbEntity|8|0|100|AcDbLine|\
         10|0|20|0|30|0|11|1|21|1|31|0|"
    )));
    pairs.splice(end..end, last);
    pairs.splice(section + 1..section + 1, dimension("7D2", handles::MODEL));
    let section = place(&pairs, 0, 2, "BLOCKS");
    let block = place(&pairs, section, 2, "Bolt");
    let end = place(&pairs, block, 0, "ENDBLK");
    pairs.splice(end..end, dimension("7D5", bolt));
    pairs
}

/// Entities found not to be written by their own data (a dimension of an
/// unknown kind, one kept as stored whose bytes do not read) are in no list
/// of the file, in every version: it is byte for byte the one of the drawing
/// without them, each left out counted and said. A block record lists the
/// entities written, in R2000 linked from its first to its last, and an
/// entity beside the spaces' that a block owns is written in that block.
#[test]
fn a_block_lists_and_links_only_entities_that_are_written() {
    for v in VERSIONS {
        let plain_pairs = crowded(v, false);
        let plain = write(&plain_pairs, &options(v, v)).unwrap();
        let got = write(&crowded(v, true), &options(v, v)).unwrap();
        assert_eq!(missing(&got.bytes), [""; 0], "{v}");
        assert!(got.bytes == plain.bytes, "{v}: not the plain drawing");
        for (kind, count, why) in [
            ("DIMENSION", 3, "a dimension of an unknown kind"),
            ("ACAD_PROXY_ENTITY", 1, "its stored bytes do not read"),
            ("VIEWPORT", 1, "its stored bytes do not read"),
        ] {
            assert_eq!(plain.left_out.get(kind), None, "{v}: {kind}");
            assert_eq!(got.left_out.get(kind), Some(&count), "{v}: {kind}");
            let said = format!("{kind} left out: {why}");
            let says = got.warnings.iter().any(|w| w.starts_with(&said));
            assert!(says, "{v}: {kind}: {:?}", got.warnings);
        }
        let has = objects_of(&got.bytes);
        let doc = Doc::parse(&plain_pairs).unwrap();
        let of_model = |e: &&Ent| e.rec.owner != handles::BOLT && e.rec.g().id(67, 0) != 1;
        let model: Vec<&Rec> = doc
            .entities
            .iter()
            .filter(of_model)
            .map(|e| &e.rec)
            .collect();
        let model: Vec<&Rec> = model
            .into_iter()
            .filter(|r| has.contains(&r.handle))
            .collect();
        let kept: Vec<u64> = model
            .iter()
            .filter(|r| r.stored.is_some())
            .map(|r| r.handle)
            .collect();
        let model: Vec<u64> = model.iter().map(|r| r.handle).collect();
        for (block, want) in [
            (handles::MODEL, model),
            (handles::BOLT, vec![0x21, 0x22, BOLT_LINE]),
        ] {
            let what = format!("{v}: {block:X}");
            let own: Vec<u64> = object(&got.bytes, block, |o| {
                common_of(o).unwrap();
                o.rest_handles().into_iter().map(|(_, h)| h).collect()
            });
            // After the external reference's block (none) and its BLOCK,
            // before its ENDBLK and its layout.
            let listed = &own[2..own.len() - 2];
            if v >= Version::R2004 {
                assert_eq!(listed, want, "{what}");
                continue;
            }
            // The first and the last, linked.
            assert_eq!(listed, [want[0], want[want.len() - 1]], "{what}");
            for (k, h) in want.iter().enumerate() {
                let (previous, next) = links(&got.bytes, *h);
                let after = want.get(k + 1).copied().unwrap_or(0);
                assert_eq!(next, after, "{what}: after {h:X}");
                // One kept as stored may have its links implied.
                if !kept.contains(h) {
                    let before = k.checked_sub(1).map_or(0, |k| want[k]);
                    assert_eq!(previous, before, "{what}: before {h:X}");
                }
            }
        }
    }
}
