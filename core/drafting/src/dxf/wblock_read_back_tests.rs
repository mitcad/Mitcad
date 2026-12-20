// SPDX-License-Identifier: MIT
//! Write Block (mitcad#5322, follow-up of mitcad#5223): a text style, a
//! dimension style, a multileader style, a table style, an image
//! definition, an annotation scale, a group and an entity's extended data
//! and extension dictionary each written when a written entity uses it
//! and left out when none does; a block, a selection with a nested block
//! and a hatch, and the entire drawing written, read back and compared
//! with the source (the entities with their properties, the nested
//! block's definition, the layers).

use std::collections::BTreeSet;
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::tests::dxf;
use super::write_tests::{hatch, text};
use super::{
    WblockPaths, WblockSource, WriteOptions, read, wblock_drawing, write_bytes, write_wblock,
};
use crate::annotation::{AnnoScale, Annotative, ScaleRep};
use crate::blocks::{InsertSpec, Originals};
use crate::entity::{Circle, Color, Common, Entity, EntityKind, HatchEdge, Line};
use crate::handle::Handle;
use crate::raw::RawGroup;
use crate::space::{Drafting, SpaceId};
use crate::transform::Similarity;

// --- What goes in only when used ------------------------------------------------

/// A drawing whose entities each use one entry of their own: a text on
/// the text style Labels (30), a dimension of the dimension style Fine
/// (31), a multileader of the style Callouts with its text in Notes
/// (A2), a table of the style Parts list with cells in Notes (A3), an
/// image of the definition site with its reactor (E1), an annotative
/// text at 1:50 (20) in a scale list of 1:1, 1:50 and 1:100, a line in
/// the group Pair (41), a line with extended data of an application of
/// its own (42), two lines each with an extension dictionary holding a
/// record (43, 44) and a line using nothing (40). The groups', the image
/// definition's and the styles' dictionaries are this drawing's.
const USED: &str = "
0|SECTION|2|TABLES
0|TABLE|2|LTYPE
0|LTYPE|5|6A|2|ByBlock|70|0|3||72|65|73|0|40|0
0|LTYPE|5|6B|2|ByLayer|70|0|3||72|65|73|0|40|0
0|LTYPE|5|6C|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
0|ENDTAB
0|TABLE|2|LAYER
0|LAYER|5|6D|2|0|70|0|62|7|6|Continuous
0|ENDTAB
0|TABLE|2|STYLE
0|STYLE|5|11|2|Standard|70|0|40|0|41|1|50|0|71|0|3|txt
0|STYLE|5|12|2|Notes|70|0|40|0|41|0.8|50|0|71|0|3|arial.ttf
0|STYLE|5|14|2|Labels|70|0|40|0|41|1|50|0|71|0|3|txt
0|ENDTAB
0|TABLE|2|DIMSTYLE
0|DIMSTYLE|105|13|2|Standard|70|0|41|3
0|DIMSTYLE|105|15|2|Fine|70|0|41|1.5|140|1.8
0|ENDTAB
0|TABLE|2|APPID
0|APPID|5|16|2|ACAD|70|0
0|APPID|5|17|2|MITCAD_WBLOCK_APP|70|0
0|ENDTAB
0|ENDSEC
0|SECTION|2|ENTITIES
0|MULTILEADER|5|A2|8|0|100|AcDbMLeader|270|2
300|CONTEXT_DATA{|40|1|10|12|20|6|30|0|41|2.5|140|3|145|1|174|1|175|1|176|0|177|0
290|1|304|Weld \\U+00E4|11|0|21|0|31|1|340|12|12|12|22|7|32|0|13|1|23|0|33|0|42|0
43|0|44|0|45|1|170|1|90|-1056964608|171|1|172|5|91|-939524096|141|1.5|92|0|291|0|292|0
173|0|142|0|143|0|294|0|295|0|296|0|110|0|120|0|130|0|111|1|121|0|131|0|112|0|122|1|132|0
297|0
302|LEADER{|290|1|291|1|10|10|20|6|30|0|11|1|21|0|31|0|90|0|40|2
304|LEADER_LINE{|10|0|20|0|30|0|10|4|20|3|30|0|91|0|170|1|92|-1056964608|171|-2|40|0
341|0|93|0|305|}
271|0
303|}
272|9|273|9
301|}
340|B1|90|0|170|1|91|-1056964608|341|0|171|-2|290|1|291|1|41|2|42|3|172|2|343|12
0|ACAD_TABLE|5|A3|8|0|100|AcDbBlockReference|2|*T9|10|50|20|80|30|0
100|AcDbTable|280|0|342|B2|343|0|11|1|21|0|31|0|90|22|91|2|92|2|93|0|94|0|95|0|96|0
141|10|141|8|142|30|142|20
171|1|172|0|173|0|174|0|175|2|176|1|91|0|178|0|145|0|92|0|301|CELL_VALUE|1|Parts
171|1|172|0|173|1|174|0|175|1|176|1|91|0|178|0|145|0|92|0
171|1|172|0|173|0|174|0|175|1|176|1|91|0|178|0|145|0|92|0|2|Hex-|1|bolt
171|1|172|0|173|0|174|0|175|1|176|1|91|0|178|0|145|0|92|0|1|4
0|TEXT|5|30|8|0|10|0|20|30|30|0|40|2.5|1|Label|7|Labels
0|DIMENSION|5|31|8|0|100|AcDbDimension|10|4|20|8|30|0|11|2|21|5|31|0|70|1
3|Fine|100|AcDbAlignedDimension|13|0|23|0|33|0|14|3|24|4|34|0
0|IMAGE|5|E1|8|0|100|AcDbRasterImage|90|0|10|0|20|0|30|0|11|0.1|21|0|31|0|12|0|22|0.1|32|0
13|640|23|480|340|E2|70|7|280|1|281|60|282|50|283|0|360|E3|71|1|91|2
14|-0.5|24|-0.5|14|639.5|24|479.5
0|TEXT|5|20|102|{ACAD_XDICTIONARY|360|21|102|}|8|0|10|0|20|40|40|2.5|1|NOTE
1001|AcadAnnotative|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
0|LINE|5|40|8|0|10|0|20|0|11|10|21|0
0|LINE|5|41|102|{ACAD_REACTORS|330|D1|102|}|8|0|10|0|20|5|11|10|21|5
0|LINE|5|42|8|0|10|0|20|10|11|10|21|10
1001|MITCAD_WBLOCK_APP|1000|kept|1070|7
0|LINE|5|43|102|{ACAD_XDICTIONARY|360|D5|102|}|8|0|10|0|20|15|11|10|21|15
0|LINE|5|44|102|{ACAD_XDICTIONARY|360|D8|102|}|8|0|10|0|20|20|11|10|21|20
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_GROUP|350|50
3|ACAD_IMAGE_DICT|350|E4|3|ACAD_MLEADERSTYLE|350|51|3|ACAD_SCALELIST|350|53
3|ACAD_TABLESTYLE|350|52
0|DICTIONARY|5|50|330|C|100|AcDbDictionary|281|1|3|Pair|350|D1
0|DICTIONARY|5|51|330|C|100|AcDbDictionary|3|Callouts|350|B1
0|DICTIONARY|5|52|330|C|100|AcDbDictionary|3|Parts list|350|B2
0|DICTIONARY|5|53|330|C|100|AcDbDictionary|3|A0|350|60|3|A1|350|61|3|A2|350|62
0|DICTIONARY|5|E4|330|C|100|AcDbDictionary|281|1|3|site|350|E2
0|GROUP|5|D1|102|{ACAD_REACTORS|330|50|102|}|330|50|100|AcDbGroup|300|one line|70|0|71|1
340|41
0|DICTIONARY|5|D5|330|43|100|AcDbDictionary|280|1|281|1|3|MITCAD_NOTE|360|D6
0|XRECORD|5|D6|330|D5|100|AcDbXrecord|280|1|1|written note
0|DICTIONARY|5|D8|330|44|100|AcDbDictionary|280|1|281|1|3|MITCAD_NOTE|360|D9
0|XRECORD|5|D9|330|D8|100|AcDbXrecord|280|1|1|other note
0|IMAGEDEF|5|E2|102|{ACAD_REACTORS|330|E4|330|E3|102|}|330|E4|100|AcDbRasterImageDef|90|0
1|pictures/site.png|10|640|20|480|11|0.1|21|0.1|280|1|281|0
0|IMAGEDEF_REACTOR|5|E3|330|E1|100|AcDbRasterImageDefReactor|90|2|330|E1
0|DICTIONARY|5|21|330|20|3|AcDbContextDataManager|360|22
0|DICTIONARY|5|22|330|21|3|ACDB_ANNOTATIONSCALES|360|23
0|DICTIONARY|5|23|330|22|3|*A1|360|24
0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|24|330|23|100|AcDbObjectContextData|70|4|290|1
100|AcDbAnnotScaleObjectContextData|340|61|70|0|50|0|10|0|20|40|30|0|11|0|21|0|31|0
0|MLEADERSTYLE|5|B1|100|AcDbMLeaderStyle|179|2|170|2|171|1|172|0|90|2|40|0|41|0
173|1|91|-1056964608|92|-2|290|1|42|1|291|1|43|2|3|Our callouts|341|0|44|3|300|
342|12|174|1|178|1|175|1|176|0|93|-1056964608|45|2.5|292|0|297|0|46|4|142|1|295|0
296|0|143|3.75|271|0|272|9|273|9
0|TABLESTYLE|5|B2|100|AcDbTableStyle|280|0|3|Our parts|70|0|71|0|40|1.5|41|1|280|0|281|0
7|Standard|140|2.5|170|1|62|0|63|7|283|0
7|Notes|140|3|170|5|62|0|63|7|283|0
7|Standard|140|4|170|2|62|1|63|7|283|1
0|SCALE|5|60|330|53|100|AcDbScale|70|0|300|1:1|140|1|141|1|290|1
0|SCALE|5|61|330|53|100|AcDbScale|70|0|300|1:50|140|1|141|50|290|0
0|SCALE|5|62|330|53|100|AcDbScale|70|0|300|1:100|140|1|141|100|290|0
0|ENDSEC
0|EOF";

/// The application of the line 42's extended data.
const APP: &str = "MITCAD_WBLOCK_APP";

/// The entries the tests watch, as [`entries`] names them.
const WATCHED: [&str; 9] = [
    "text style Labels",
    "text style Notes",
    "dimension style Fine",
    "multileader style Callouts",
    "table style Parts list",
    "image site",
    "group Pair",
    "scale 1:50",
    "scale 1:100",
];

/// [`USED`] read, with a block Spare no entity shows holding an
/// annotative text at 1:100 (its scale is used by nothing written).
fn used() -> Drafting {
    let mut d = read(&dxf(USED)).unwrap().drafting;
    let model = SpaceId::Model;
    let mut common = d.new_common();
    common.annotative = Some(Box::new(Annotative {
        scales: vec![ScaleRep::new(AnnoScale::new("1:100", 1.0, 100.0))],
    }));
    let spare = d.add(&model, common, text([0.0, 50.0], "SPARE")).unwrap();
    d.define_block(&model, "Spare", [0.0, 0.0], &[spare], Originals::Delete)
        .unwrap();
    d
}

/// The watched entries a drawing has.
fn entries(d: &Drafting) -> BTreeSet<String> {
    let t = &d.tables;
    let mut all: BTreeSet<String> = BTreeSet::new();
    all.extend(
        t.text_styles
            .iter()
            .map(|s| format!("text style {}", s.name)),
    );
    all.extend(
        t.dim_styles
            .iter()
            .map(|s| format!("dimension style {}", s.name)),
    );
    all.extend(
        t.mleader_styles
            .iter()
            .map(|s| format!("multileader style {}", s.name)),
    );
    all.extend(
        t.table_styles
            .iter()
            .map(|s| format!("table style {}", s.name)),
    );
    all.extend(t.image_defs.iter().map(|s| format!("image {}", s.name)));
    all.extend(t.groups.iter().map(|s| format!("group {}", s.name)));
    all.extend(t.scales.iter().map(|s| format!("scale {}", s.scale.name)));
    all.into_iter()
        .filter(|n| WATCHED.contains(&n.as_str()))
        .collect()
}

fn objects(handles: &[u64]) -> WblockSource {
    WblockSource::Objects {
        space: SpaceId::Model,
        handles: handles.iter().map(|h| Handle(*h)).collect(),
        base: [0.0, 0.0],
    }
}

/// A source as Write Block's drawing, its file's text and the file read
/// back.
fn written(d: &Drafting, source: &WblockSource) -> (Drafting, String, Drafting) {
    let paths = WblockPaths::default();
    let out = wblock_drawing(d, source, &paths).unwrap();
    let (bytes, _) = write_wblock(d, source, &paths, None).unwrap();
    let file = String::from_utf8_lossy(&bytes).into_owned();
    let back = read(&bytes)
        .unwrap_or_else(|e| panic!("{e}\n{file}"))
        .drafting;
    (out, file, back)
}

#[test]
fn each_style_definition_scale_and_group_goes_in_only_when_an_entity_written_uses_it() {
    let d = used();
    // The source has every one.
    let mut all: BTreeSet<String> = WATCHED.iter().map(|n| n.to_string()).collect();
    all.remove("scale 1:100");
    assert!(entries(&d).is_superset(&all), "{:?}", entries(&d));
    let cases: [(&[u64], &[&str]); 9] = [
        (&[0x40], &[]),
        (&[0x40, 0x30], &["text style Labels"]),
        (&[0x40, 0x31], &["dimension style Fine"]),
        (
            &[0x40, 0xA2],
            &["multileader style Callouts", "text style Notes"],
        ),
        (
            &[0x40, 0xA3],
            &["table style Parts list", "text style Notes"],
        ),
        (&[0x40, 0xE1], &["image site"]),
        (&[0x40, 0x20], &["scale 1:50"]),
        (&[0x40, 0x41], &["group Pair"]),
        // The block Spare is shown by nothing written: its scale goes too.
        (
            &[0x40, 0x30, 0x31, 0xA2, 0xA3, 0xE1, 0x20, 0x41],
            &[
                "text style Labels",
                "dimension style Fine",
                "multileader style Callouts",
                "text style Notes",
                "table style Parts list",
                "image site",
                "scale 1:50",
                "group Pair",
            ],
        ),
    ];
    for (handles, wanted) in cases {
        let wanted: BTreeSet<String> = wanted.iter().map(|n| n.to_string()).collect();
        let (out, _, back) = written(&d, &objects(handles));
        assert_eq!(entries(&out), wanted, "written of {handles:X?}");
        assert_eq!(entries(&back), wanted, "read back of {handles:X?}");
    }
    // The entire drawing: every one but the scale only Spare uses.
    let (out, _, back) = written(&d, &WblockSource::Entire);
    assert_eq!(entries(&out), all);
    assert_eq!(entries(&back), all);
    assert!(!out.tables.blocks.iter().any(|b| b.name == "Spare"));
}

#[test]
fn a_group_and_an_image_definition_keep_only_the_reactors_written() {
    let d = used();
    // The group keeps the line written; the source's groups' dictionary
    // is not the new file's.
    let (out, _, back) = written(&d, &objects(&[0x41]));
    let pair = out.tables.groups.by_name("Pair").expect("the group");
    assert_eq!(pair.entities, [Handle(0x41)]);
    assert!(pair.attached.reactors.is_empty(), "{:?}", pair.attached);
    let line = out.model.get(Handle(0x41)).unwrap();
    assert_eq!(line.common.attached.reactors, [Handle(0xD1)]);
    let pair = back.tables.groups.by_name("Pair").expect("read back");
    assert_eq!(pair.entities, [Handle(0x41)]);
    // A group none of whose entities is written goes.
    let (out, _, _) = written(&d, &objects(&[0x40, 0x42]));
    assert!(out.tables.groups.is_empty());
    // The image definition keeps its image's reactor (written with the
    // image), not this drawing's dictionary.
    let (out, _, back) = written(&d, &objects(&[0xE1]));
    let site = out
        .tables
        .image_defs
        .by_name("site")
        .expect("the definition");
    assert_eq!(site.attached.reactors, [Handle(0xE3)]);
    assert!(out.objects.get(Handle(0xE3)).is_some());
    let image = back.model.get(Handle(0xE1)).expect("the image");
    let EntityKind::Image(i) = &image.kind else {
        panic!("not an image: {}", image.kind.dxf_type());
    };
    let def = back
        .tables
        .image_defs
        .get(i.definition)
        .expect("its definition");
    assert_eq!(def.path, "pictures/site.png");
}

#[test]
fn extended_data_and_an_extension_dictionary_go_in_only_with_their_entity() {
    let d = used();
    // Written with the line: its application registered.
    let (out, file, back) = written(&d, &objects(&[0x42]));
    assert!(file.contains(APP));
    for drawing in [&out, &back] {
        let line = drawing.model.get(Handle(0x42)).expect("the line");
        let apps: Vec<&str> = line
            .common
            .attached
            .xdata
            .iter()
            .map(|x| x.app.as_str())
            .collect();
        assert_eq!(apps, [APP]);
        assert!(
            line.common.attached.xdata[0]
                .groups
                .contains(&RawGroup::new(1000, "kept"))
        );
    }
    // Without it: not in the file at all, its application neither.
    let (_, file, _) = written(&d, &objects(&[0x40, 0x43]));
    assert!(!file.contains(APP), "{file}");

    // An extension dictionary with its record goes with its line only.
    let has = |drawing: &Drafting, h: u64| drawing.objects.get(Handle(h)).is_some();
    for (owner, mine, other) in [
        (0x43, [0xD5, 0xD6], [0xD8, 0xD9]),
        (0x44, [0xD8, 0xD9], [0xD5, 0xD6]),
    ] {
        let (out, _, back) = written(&d, &objects(&[owner]));
        for drawing in [&out, &back] {
            let e = drawing.model.get(Handle(owner)).expect("the line");
            assert_eq!(e.common.attached.xdictionary, Handle(mine[0]));
            assert!(mine.iter().all(|h| has(drawing, *h)), "{owner:X}");
            assert!(!other.iter().any(|h| has(drawing, *h)), "{owner:X}");
        }
        let record = back.objects.get(Handle(mine[1])).unwrap();
        let note = if owner == 0x43 {
            "written note"
        } else {
            "other note"
        };
        assert!(record.groups.contains(&RawGroup::new(1, note)));
    }
    let (out, _, back) = written(&d, &objects(&[0x40]));
    for drawing in [&out, &back] {
        for h in [0xD5, 0xD6, 0xD8, 0xD9] {
            assert!(!has(drawing, h), "{h:X}");
        }
    }
}

// --- Read back and compared with the source -------------------------------------

/// A plan: a square of four lines on Walls (the first red), a solid
/// hatch of the square following its lines; a block Door (base 5,5: a
/// leaf on Walls and the block Bolt at half its size, nested) placed at
/// 5,5 and at 20,0; Bolt a circle on Inner and a line on layer 0; a text
/// on Walls. Written and read once, so that it is as the reader gives it.
struct Plan {
    d: Drafting,
    square: Vec<Handle>,
    fill: Handle,
    door_ref: Handle,
}

fn add_layer(d: &mut Drafting, name: &str, color: u8) -> Handle {
    let h = Arc::make_mut(&mut d.tables)
        .add_layer(&mut d.seed, name)
        .unwrap();
    if let Some(layer) = d.tables_mut().layers.get_mut(h) {
        layer.color = Color::Index(color);
    }
    h
}

fn line(d: &mut Drafting, common: Common, start: P2, end: P2) -> Handle {
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line { start, end }),
    )
    .unwrap()
}

fn plan() -> Plan {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let walls = add_layer(&mut d, "Walls", 5);
    let inner = add_layer(&mut d, "Inner", 3);
    let corners: [P2; 4] = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let square: Vec<Handle> = (0..4)
        .map(|i| {
            let mut common = Common::on(walls);
            if i == 0 {
                common.color = Color::Index(1);
            }
            line(&mut d, common, corners[i], corners[(i + 1) % 4])
        })
        .collect();
    let edges = (0..4)
        .map(|i| HatchEdge::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect();
    let mut kind = hatch(edges);
    if let EntityKind::Hatch(h) = &mut kind {
        h.associative = true;
        h.loops[0].sources = square.clone();
    }
    let mut common = Common::on(walls);
    common.color = Color::Index(8);
    let fill = d.add(&model, common, kind).unwrap();
    // The bolt, nested in the door.
    let circle = d
        .add(
            &model,
            Common::on(inner),
            EntityKind::Circle(Circle {
                center: [0.0, 0.0],
                radius: 0.5,
            }),
        )
        .unwrap();
    let layer0 = d.tables.layers.by_name("0").unwrap().handle;
    let pin = line(&mut d, Common::on(layer0), [-1.0, 0.0], [1.0, 0.0]);
    let (_, bolt_ref) = d
        .define_block(
            &model,
            "Bolt",
            [0.0, 0.0],
            &[circle, pin],
            Originals::Convert,
        )
        .unwrap();
    let bolt_ref = bolt_ref.unwrap();
    d.model.modify(bolt_ref, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            i.at = [6.0, 6.0];
            i.scale = [0.5, 0.5];
        }
    });
    let leaf = line(&mut d, Common::on(walls), [5.0, 5.0], [5.0, 8.0]);
    let (door, door_ref) = d
        .define_block(
            &model,
            "Door",
            [5.0, 5.0],
            &[leaf, bolt_ref],
            Originals::Convert,
        )
        .unwrap();
    let common = d.new_common();
    d.insert_block(&model, common, &InsertSpec::at(door, [20.0, 0.0]))
        .unwrap();
    let mut note = text([0.0, 12.0], "PLAN");
    if let EntityKind::Text(t) = &mut note {
        t.style = d.tables.current_text_style;
    }
    d.add(&model, Common::on(walls), note).unwrap();
    let bytes = write_bytes(&d, &WriteOptions::default());
    let d = read(&bytes)
        .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
        .drafting;
    Plan {
        d,
        square,
        fill,
        door_ref: door_ref.unwrap(),
    }
}

/// A source's entity as written from `base`: moved so that `base` is the
/// origin, a block reference's extent where it is then.
fn from_base(src: &Drafting, e: &Entity, base: P2) -> Entity {
    let mut e = e.clone();
    if base != [0.0, 0.0] {
        e.transform(&Similarity::translation([-base[0], -base[1]]), false);
        src.place(&mut e);
    }
    e
}

/// The file read back holds the source's entities given, from `base`,
/// and nothing else in its model space.
fn same_entities<'a>(
    src: &Drafting,
    entities: impl Iterator<Item = &'a Entity>,
    base: P2,
    back: &Drafting,
) {
    let mut n = 0;
    for e in entities {
        n += 1;
        let want = from_base(src, e, base);
        let got = back.model.get(e.handle).map(|x| &**x);
        assert_eq!(got, Some(&want), "{}", e.handle.hex());
    }
    assert_eq!(back.model.len(), n);
}

/// A block of the source read back the same: its base and its entities.
fn same_block(src: &Drafting, back: &Drafting, name: &str) {
    let a = src.tables.blocks.by_name(name).unwrap();
    let b = back.tables.blocks.by_name(name).expect(name);
    assert_eq!(a.base, b.base, "{name}");
    assert_eq!(a.entities.len(), b.entities.len(), "{name}");
    for e in a.entities.iter() {
        let got = b.entities.get(e.handle).map(|x| &**x);
        assert_eq!(got, Some(&**e), "{name} {}", e.handle.hex());
    }
}

/// A layer of the source read back the same, but for its plot style
/// (the new file's default).
fn same_layer(src: &Drafting, back: &Drafting, name: &str) {
    let mut a = src.tables.layers.by_name(name).unwrap().clone();
    let mut b = back.tables.layers.by_name(name).expect(name).clone();
    a.plot_style = Handle::NONE;
    b.plot_style = Handle::NONE;
    assert_eq!(a, b);
}

fn back_of(src: &Drafting, source: &WblockSource) -> Drafting {
    let (_, _, back) = written(src, source);
    back
}

#[test]
fn a_block_read_back_is_its_entities_from_its_base_with_its_nested_block() {
    let p = plan();
    let src = &p.d;
    let door = src.tables.blocks.by_name("Door").unwrap();
    let back = back_of(src, &WblockSource::Block(door.handle));
    same_entities(src, door.entities.iter().map(|e| &**e), door.base, &back);
    same_block(src, &back, "Bolt");
    assert!(back.tables.blocks.by_name("Door").is_none());
    for name in ["Walls", "Inner"] {
        same_layer(src, &back, name);
    }
}

#[test]
fn a_selection_with_a_nested_block_and_a_hatch_read_back_is_as_it_was() {
    let p = plan();
    let src = &p.d;
    let mut handles = p.square.clone();
    handles.extend([p.fill, p.door_ref]);
    let base = [10.0, 0.0];
    let source = WblockSource::Objects {
        space: SpaceId::Model,
        handles: handles.clone(),
        base,
    };
    // The door's reference moved with its extent (mitcad#5322).
    let out = wblock_drawing(src, &source, &WblockPaths::default()).unwrap();
    let door = out.model.get(p.door_ref).unwrap();
    let EntityKind::Insert(i) = &door.kind else {
        panic!("not a reference: {}", door.kind.dxf_type());
    };
    assert_eq!(i.at, [-5.0, 5.0]);
    assert!(i.extent.is_some());
    assert_eq!(i.extent, out.tables.insert_extent(i));
    // Read back: the hatch following its lines, the door with the bolt in
    // it.
    let back = back_of(src, &source);
    let picked = src.model.iter().filter(|e| handles.contains(&e.handle));
    same_entities(src, picked.map(|e| &**e), base, &back);
    match &back.model.get(p.fill).unwrap().kind {
        EntityKind::Hatch(h) => {
            assert!(h.associative);
            assert_eq!(h.loops[0].sources, p.square);
        }
        other => panic!("not a hatch: {}", other.dxf_type()),
    }
    same_block(src, &back, "Door");
    same_block(src, &back, "Bolt");
    for name in ["Walls", "Inner"] {
        same_layer(src, &back, name);
    }
}

#[test]
fn the_entire_drawing_read_back_is_its_model_space_with_its_blocks() {
    let p = plan();
    let src = &p.d;
    let back = back_of(src, &WblockSource::Entire);
    same_entities(src, src.model.iter().map(|e| &**e), [0.0, 0.0], &back);
    same_block(src, &back, "Door");
    same_block(src, &back, "Bolt");
    for name in ["Walls", "Inner"] {
        same_layer(src, &back, name);
    }
}
