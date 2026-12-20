// SPDX-License-Identifier: MIT
//! Tests of the DXF reader's file fidelity (follow-up of mitcad#4733):
//! the file's handles and `$HANDSEED`, other applications' data, an
//! entity and objects it does not read, kept through a save and a load;
//! no table entry the file did not have; a handle used twice; and the
//! further entity kinds and objects it reads.

use std::f64::consts::FRAC_PI_2;

use super::read;
use super::tests::dxf;
use crate::entity::{Color, Entity, EntityKind, PlotStyleRef};
use crate::handle::Handle;
use crate::raw::RawGroup;
use crate::save::{MemoryChunkStore, SaveCache, SavedDrafting, load, save, save_inline};
use crate::space::Drafting;
use crate::store::StoreItem;
use crate::tables::DxfValue;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn entity(d: &Drafting, handle: u64) -> Entity {
    let found = d.model.get(Handle(handle)).map(|e| (**e).clone());
    found.unwrap_or_else(|| panic!("no entity {handle:X}"))
}

/// Saved in one file and in chunk files, and loaded again: the same.
fn saved_and_loaded(d: &Drafting) {
    let text = serde_json::to_string(&save_inline(d)).unwrap();
    let saved: SavedDrafting = serde_json::from_str(&text).unwrap();
    assert!(load(&saved, None, None).unwrap() == *d, "in one file");
    let store = MemoryChunkStore::new();
    let mut cache = SaveCache::new();
    let (saved, _) = save(d, &store, &mut cache).unwrap();
    let text = serde_json::to_string(&saved).unwrap();
    let saved: SavedDrafting = serde_json::from_str(&text).unwrap();
    assert!(
        load(&saved, Some(&store), None).unwrap() == *d,
        "in chunk files"
    );
}

pub(super) const KEPT: &str = "
0|SECTION|2|HEADER|9|$HANDSEED|5|400|9|$CLAYER|8|Notes|9|$DIMSTYLE|2|Standard|0|ENDSEC
0|SECTION|2|CLASSES
0|CLASS|1|ACDBDICTIONARYWDFLT|2|AcDbDictionaryWithDefault|3|ObjectDBX Classes|90|0|91|1|280|0
0|ENDSEC
0|SECTION|2|TABLES
0|TABLE|2|VPORT|5|8|330|0|100|AcDbSymbolTable|70|1
0|VPORT|5|29|330|8|100|AcDbSymbolTableRecord|100|AcDbViewportTableRecord|2|*Active|70|0
0|ENDTAB
0|TABLE|2|LTYPE|5|5|330|0|100|AcDbSymbolTable|70|3
0|LTYPE|5|14|330|5|100|AcDbSymbolTableRecord|2|ByBlock|70|0|3||72|65|73|0|40|0
0|LTYPE|5|15|330|5|100|AcDbSymbolTableRecord|2|ByLayer|70|0|3||72|65|73|0|40|0
0|LTYPE|5|16|330|5|100|AcDbSymbolTableRecord|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
0|ENDTAB
0|TABLE|2|LAYER|5|2|330|0|100|AcDbSymbolTable|70|2
0|LAYER|5|10|330|2|100|AcDbSymbolTableRecord|2|0|70|0|62|7|6|Continuous|370|-3|390|F
0|LAYER|5|A0|330|2|100|AcDbSymbolTableRecord|2|Notes|70|0|62|3|6|Continuous|390|F
1001|MITCAD_TEST|1000|layer data
0|ENDTAB
0|TABLE|2|STYLE|5|3|330|0|100|AcDbSymbolTable|70|1
0|STYLE|5|11|330|3|100|AcDbSymbolTableRecord|2|Standard|70|0|40|0|41|1|50|0|71|0|3|txt
0|ENDTAB
0|TABLE|2|APPID|5|9|330|0|100|AcDbSymbolTable|70|2
0|APPID|5|12|330|9|100|AcDbSymbolTableRecord|2|ACAD|70|0
0|APPID|5|A1|330|9|100|AcDbSymbolTableRecord|2|MITCAD_TEST|70|0
0|ENDTAB
0|TABLE|2|DIMSTYLE|5|A|330|0|100|AcDbSymbolTable|70|1
0|DIMSTYLE|105|27|330|A|100|AcDbSymbolTableRecord|2|Standard|70|0
41|3|140|3.5|147|1|340|11|78|8|281|0
0|ENDTAB
0|TABLE|2|BLOCK_RECORD|5|1|330|0|100|AcDbSymbolTable|70|3
0|BLOCK_RECORD|5|1F|330|1|100|AcDbSymbolTableRecord|2|*Model_Space|340|22
0|BLOCK_RECORD|5|1B|330|1|100|AcDbSymbolTableRecord|2|*Paper_Space|340|1E
0|BLOCK_RECORD|5|B0|330|1|100|AcDbSymbolTableRecord|2|Mark|70|0|280|1|281|0
0|ENDTAB
0|ENDSEC
0|SECTION|2|BLOCKS
0|BLOCK|5|20|330|1F|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0
0|ENDBLK|5|21|330|1F|100|AcDbEntity|8|0|100|AcDbBlockEnd
0|BLOCK|5|1C|330|1B|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Paper_Space|70|0|10|0|20|0|30|0
0|ENDBLK|5|1D|330|1B|100|AcDbEntity|8|0|100|AcDbBlockEnd
0|BLOCK|5|B1|330|B0|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|Mark|70|0|10|0|20|0|30|0
0|CIRCLE|5|B2|330|B0|100|AcDbEntity|8|0|100|AcDbCircle|10|0|20|0|30|0|40|1
0|ENDBLK|5|B3|330|B0|100|AcDbEntity|8|0|100|AcDbBlockEnd
0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|C0|330|1F|100|AcDbEntity|8|Notes|100|AcDbLine|10|0|20|0|30|0|11|10|21|0|31|0
1001|MITCAD_TEST|1000|kept|1070|7
0|LINE|5|C1|102|{ACAD_XDICTIONARY|360|D5|102|}|102|{ACAD_REACTORS|330|D6|102|}|330|1F
100|AcDbEntity|8|0|380|3|390|E0|100|AcDbLine|10|0|20|5|30|0|11|10|21|5|31|0
0|WIDGET|5|C2|330|1F|100|AcDbEntity|8|Notes|62|1|100|AcDbWidget|10|1|20|2|40|3.5|1|hello
0|INSERT|5|C3|330|1F|100|AcDbEntity|8|0|100|AcDbBlockReference|2|Mark|10|50|20|0|30|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_GROUP|350|D|3|MITCAD_DATA|350|D0
0|DICTIONARY|5|D|330|C|100|AcDbDictionary|281|1|3|Pair|350|D1
0|XRECORD|5|D0|330|C|100|AcDbXrecord|280|1|1|raw object|70|42
0|GROUP|5|D1|330|D|100|AcDbGroup|300|two lines|70|0|71|1|340|C0|340|C1
0|DICTIONARY|5|D5|330|C1|100|AcDbDictionary|280|1|281|1
0|ENDSEC
0|EOF";

#[test]
fn handles_other_applications_data_and_raw_records_are_kept_through_a_save() {
    let read = read(&dxf(KEPT)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert_eq!(read.handle_clashes, 0);
    // The file has every table entry it uses: nothing is added or said.
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
    let d = &read.drafting;
    let tables = &d.tables;

    // Table entries keep the file's handles; only what MitCad models is a
    // table entry, and only what the file has.
    assert_eq!(
        tables.linetypes.handles().collect::<Vec<_>>(),
        vec![Handle(0x16)]
    );
    assert!(tables.linetypes.by_name("DASHED").is_none());
    assert!(
        Drafting::new().tables.linetypes.by_name("DASHED").is_some(),
        "a new drawing's"
    );
    assert_eq!(
        tables.layers.handles().collect::<Vec<_>>(),
        vec![Handle(0x10), Handle(0xA0)]
    );
    assert_eq!(
        tables.text_styles.handles().collect::<Vec<_>>(),
        vec![Handle(0x11)]
    );
    assert_eq!(
        tables.dim_styles.handles().collect::<Vec<_>>(),
        vec![Handle(0x27)]
    );
    assert_eq!(tables.current_layer, Handle(0xA0), "$CLAYER");
    assert_eq!(tables.current_dim_style, Handle(0x27), "$DIMSTYLE");
    let zero = tables.layers.get(Handle(0x10)).unwrap();
    assert_eq!(zero.plot_style, Handle(0xF), "the layer's plot style name");
    let notes = tables.layers.get(Handle(0xA0)).unwrap();
    assert_eq!(notes.attached.xdata.len(), 1);
    assert_eq!(notes.attached.xdata[0].app, "MITCAD_TEST");
    assert_eq!(
        notes.attached.xdata[0].groups,
        vec![RawGroup::new(1000, "layer data")]
    );
    let standard = tables.dim_styles.get(Handle(0x27)).unwrap();
    assert!(close(standard.text_height, 3.5) && close(standard.arrow_size, 3.0));
    assert_eq!((standard.text_style, standard.zeros), (Handle(0x11), 8));
    assert_eq!(
        standard.extra.get(&281),
        Some(&DxfValue::Int(0)),
        "kept as the file has it"
    );

    // The block: its record's, its begin's and its end's handles.
    assert_eq!(tables.blocks.len(), 1, "layouts are no blocks");
    let mark = tables.blocks.get(Handle(0xB0)).unwrap();
    assert_eq!((mark.begin, mark.end), (Handle(0xB1), Handle(0xB3)));
    assert!(mark.record.contains(&RawGroup::new(280, "1")));
    assert!(mark.entities.get(Handle(0xB2)).is_some());
    assert_eq!(tables.classes.len(), 1);
    assert_eq!(
        tables.classes[0][1],
        RawGroup::new(2, "AcDbDictionaryWithDefault")
    );

    // The group, named as its dictionary names it.
    let group = tables.groups.get(Handle(0xD1)).unwrap();
    assert_eq!(
        (group.name.as_str(), group.description.as_str()),
        ("Pair", "two lines")
    );
    assert_eq!(group.entities, vec![Handle(0xC0), Handle(0xC1)]);
    assert!(group.selectable && !group.unnamed);

    // Entities: their handles, their other applications' data.
    let first = entity(d, 0xC0);
    assert_eq!(first.common.layer, Handle(0xA0));
    assert_eq!(first.common.attached.xdata[0].app, "MITCAD_TEST");
    assert_eq!(
        first.common.attached.xdata[0].groups,
        vec![RawGroup::new(1000, "kept"), RawGroup::new(1070, "7")]
    );
    let second = entity(d, 0xC1);
    assert_eq!(second.common.attached.xdictionary, Handle(0xD5));
    assert_eq!(second.common.attached.reactors, vec![Handle(0xD6)]);
    assert_eq!(second.common.plot_style, PlotStyleRef::Handle(Handle(0xE0)));
    match &entity(d, 0xC3).kind {
        EntityKind::Insert(i) => assert_eq!(i.block, Handle(0xB0)),
        other => panic!("{other:?}"),
    }
    // The entity it does not read: its type and groups, but the common
    // properties, which it has as any entity.
    let widget = entity(d, 0xC2);
    assert_eq!(read.not_read.get("WIDGET"), Some(&1));
    assert_eq!(widget.common.color, Color::Index(1));
    assert_eq!(widget.kind.dxf_name(), "WIDGET");
    match &widget.kind {
        EntityKind::Unknown(raw) => assert_eq!(
            raw.groups,
            vec![
                RawGroup::new(100, "AcDbWidget"),
                RawGroup::new(10, "1"),
                RawGroup::new(20, "2"),
                RawGroup::new(40, "3.5"),
                RawGroup::new(1, "hello"),
            ]
        ),
        other => panic!("{other:?}"),
    }

    // Every other record and object, by its handle: the tables' own,
    // VPORT, the ByBlock and ByLayer line types, APPIDs, the layouts'
    // block records and blocks, dictionaries and the XRECORD.
    let raw: Vec<u64> = {
        let mut h: Vec<u64> = d.objects.iter().map(|o| o.handle.0).collect();
        h.sort_unstable();
        h
    };
    assert_eq!(
        raw,
        vec![
            0x1, 0x2, 0x3, 0x5, 0x8, 0x9, 0xA, 0xC, 0xD, 0x12, 0x14, 0x15, 0x1B, 0x1C, 0x1D, 0x1F,
            0x20, 0x21, 0x29, 0xA1, 0xD0, 0xD5,
        ]
    );
    let xrecord = d.objects.get(Handle(0xD0)).unwrap();
    assert_eq!(xrecord.kind, "XRECORD");
    assert_eq!(xrecord.value(1), Some("raw object"));
    let model_record = d.objects.get(Handle(0x1F)).unwrap();
    assert_eq!(model_record.kind, "BLOCK_RECORD");

    // New handles start at $HANDSEED.
    let mut next = d.clone();
    assert_eq!(next.next_handle(), Handle(0x400));

    saved_and_loaded(d);
}

#[test]
fn a_handle_used_twice_is_given_a_new_one_and_counted() {
    let text = "0|SECTION|2|ENTITIES
        0|LINE|5|2A|8|0|10|0|20|0|11|1|21|0
        0|LINE|5|2A|8|0|10|0|20|1|11|1|21|1
        0|LINE|5|2B|8|0|10|0|20|2|11|1|21|2
        0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    assert_eq!(read.handle_clashes, 1);
    assert!(
        read.warnings
            .iter()
            .any(|w| w.starts_with("handles used more than once in the file: 1;")),
        "{:?}",
        read.warnings
    );
    let d = &read.drafting;
    assert_eq!(d.model.len(), 3);
    let at_y = |y: f64| {
        d.model
            .iter()
            .find(|e| matches!(&e.kind, EntityKind::Line(l) if l.start[1] == y))
            .map(|e| e.handle)
            .unwrap()
    };
    assert_eq!(at_y(0.0), Handle(0x2A), "the first keeps it");
    assert_eq!(at_y(2.0), Handle(0x2B));
    assert!(at_y(1.0) > Handle(0x2B), "a new one past the file's");
    // The file has no tables: what DXF needs is added, and said.
    assert!(d.tables.layers.by_name("0").is_some());
    assert!(d.tables.linetypes.by_name("Continuous").is_some());
    assert!(
        read.warnings
            .iter()
            .any(|w| w.contains("“Continuous”: it was added"))
    );
    let mut handles = d.handles();
    let count = handles.len();
    handles.sort();
    handles.dedup();
    assert_eq!(handles.len(), count, "every handle once");
}

pub(super) const KINDS: &str = "
0|SECTION|2|TABLES
0|TABLE|2|LTYPE
0|LTYPE|5|16|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
0|ENDTAB
0|TABLE|2|LAYER
0|LAYER|5|10|2|0|70|0|62|7|6|Continuous|390|F4
0|ENDTAB
0|TABLE|2|STYLE
0|STYLE|5|11|2|Standard|70|0|40|0|41|1|50|0|71|0|3|txt
0|ENDTAB
0|ENDSEC
0|SECTION|2|ENTITIES
0|ATTDEF|5|EC|8|0|100|AcDbText|10|5|20|5|40|2.5|1|default|100|AcDbAttributeDefinition
3|Your name|2|NAME|70|8|73|12|74|2|280|0|280|1
0|SOLID|5|ED|8|0|380|3|390|F4|10|0|20|0|11|10|21|0|12|0|22|10|13|10|23|10
0|TRACE|5|EE|8|0|10|0|20|0|11|10|21|0|12|0|22|1|39|2
0|IMAGE|5|E1|8|0|100|AcDbRasterImage|90|0|10|0|20|0|30|0|11|0.1|21|0|31|0|12|0|22|0.1|32|0
13|640|23|480|340|E2|70|7|280|1|281|60|282|50|283|0|360|E3|71|1|91|2
14|-0.5|24|-0.5|14|639.5|24|479.5
0|TOLERANCE|5|E5|8|0|100|AcDbFcf|3|Standard|10|10|20|10|30|0|1|%%v0.1%%vA|11|1|21|0|31|0
0|MLINE|5|E6|8|0|100|AcDbMline|2|STANDARD|340|F0|40|1|70|0|71|1|72|2|73|2
10|0|20|0|30|0|210|0|220|0|230|1
11|0|21|0|31|0|12|1|22|0|32|0|13|0|23|1|33|0|74|1|41|0.5|75|0|74|1|41|-0.5|75|0
11|100|21|0|31|0|12|1|22|0|32|0|13|0|23|1|33|0|74|1|41|0.5|75|0|74|1|41|-0.5|75|0
0|REGION|5|E7|100|AcDbEntity|8|0|100|AcDbModelerGeometry|70|1|1|body line|3|more
0|VIEWPORT|5|E8|100|AcDbEntity|8|0|100|AcDbViewport|10|100|20|100|30|0|40|200|41|150|68|1
69|2|12|50|22|50|45|300|51|0|16|0|26|0|36|1|17|0|27|0|37|0|90|32768|331|10|281|0
0|MULTILEADER|5|E9|8|0|100|AcDbMLeader|270|2|300|CONTEXT_DATA{|40|1|301|}|340|F2
0|ACAD_TABLE|5|EA|8|0|100|AcDbBlockReference|2|*T1|10|0|20|0|100|AcDbTable|342|F3
91|1|92|1|141|5|142|20|171|1|1|Cell
0|ARC_DIMENSION|5|EB|8|0|100|AcDbDimension|2|*D2|10|0|20|0|100|AcDbArcDimension
13|0|23|0|14|1|24|1|15|0|25|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|E4|100|AcDbDictionary|281|1|3|site|350|E2
0|IMAGEDEF|5|E2|330|E4|100|AcDbRasterImageDef|90|0|1|pictures/site.png|10|640|20|480
11|0.1|21|0.1|280|1|281|0
0|IMAGEDEF_REACTOR|5|E3|330|E1|100|AcDbRasterImageDefReactor|90|2|330|E1
0|MLINESTYLE|5|F0|100|AcDbMlineStyle|2|STANDARD|70|0|3||62|256|51|90|52|90|71|2
49|0.5|62|256|6|BYLAYER|49|-0.5|62|1|6|BYLAYER
0|ENDSEC
0|EOF";

#[test]
fn the_further_kinds_are_read_and_kept_through_a_save() {
    let read = read(&dxf(KINDS)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    for kind in [
        "ATTDEF",
        "SOLID",
        "TRACE",
        "IMAGE",
        "TOLERANCE",
        "MLINE",
        "REGION",
        "VIEWPORT",
        // Read since mitcad#4744.
        "MULTILEADER",
        "ACAD_TABLE",
        // Read since mitcad#4745.
        "ARC_DIMENSION",
    ] {
        assert_eq!(read.read.get(kind), Some(&1), "{kind}: {:?}", read.not_read);
    }
    assert!(read.not_read.is_empty(), "{:?}", read.not_read);
    let d = &read.drafting;
    assert_eq!(d.model.len(), 11);

    match &entity(d, 0xEC).kind {
        EntityKind::AttDef(a) => {
            assert_eq!((a.tag.as_str(), a.prompt.as_str()), ("NAME", "Your name"));
            assert_eq!(a.text.text, "default");
            assert_eq!((a.modes, a.field_length, a.text.valign), (8, 12, 2));
            assert!(a.lock_position);
        }
        other => panic!("{other:?}"),
    }
    let solid = entity(d, 0xED);
    assert_eq!(solid.common.plot_style, PlotStyleRef::Handle(Handle(0xF4)));
    match &solid.kind {
        EntityKind::Solid(s) => assert_eq!(s.corners[3], [10.0, 10.0]),
        other => panic!("{other:?}"),
    }
    match &entity(d, 0xEE).kind {
        // No fourth corner: its third.
        EntityKind::Trace(t) => {
            assert_eq!(t.corners[3], [0.0, 1.0]);
            assert!(close(t.thickness, 2.0));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        d.tables.layers.get(Handle(0x10)).unwrap().plot_style,
        Handle(0xF4)
    );

    let image = entity(d, 0xE1);
    match &image.kind {
        EntityKind::Image(i) => {
            assert_eq!((i.definition, i.reactor), (Handle(0xE2), Handle(0xE3)));
            assert_eq!(i.size, [640.0, 480.0]);
            assert_eq!((i.display, i.clipping, i.brightness), (7, true, 60));
            assert_eq!(i.clip, vec![[-0.5, -0.5], [639.5, 479.5]]);
        }
        other => panic!("{other:?}"),
    }
    let extent = image.extent().rect().expect("the picture's place");
    assert!(
        close(extent.max[0], 64.0) && close(extent.max[1], 48.0),
        "{extent:?}"
    );
    let def = d.tables.image_defs.get(Handle(0xE2)).unwrap();
    assert_eq!(
        (def.name.as_str(), def.path.as_str()),
        ("site", "pictures/site.png")
    );
    assert_eq!((def.pixels, def.pixel_size), ([640.0, 480.0], [0.1, 0.1]));
    assert!(
        d.objects.get(Handle(0xE3)).is_some(),
        "the reactor object, raw"
    );

    match &entity(d, 0xE5).kind {
        EntityKind::Tolerance(t) => {
            assert_eq!(t.text, "%%v0.1%%vA");
            assert!(t.extent.is_some(), "placed by its dimension style");
            let style = d.tables.dim_styles.get(t.style).unwrap();
            assert_eq!(style.name, "Standard");
        }
        other => panic!("{other:?}"),
    }
    // The file has no dimension style: the one its tolerance takes is
    // added, and said.
    assert!(
        read.warnings
            .iter()
            .any(|w| w.contains("dimension style “Standard”"))
    );

    match &entity(d, 0xE6).kind {
        EntityKind::MLine(m) => {
            assert_eq!(m.style, Handle(0xF0));
            assert_eq!(m.vertices.len(), 2);
            assert_eq!(m.vertices[1].at, [100.0, 0.0]);
            assert_eq!(m.vertices[0].miter, [0.0, 1.0]);
            assert_eq!(m.vertices[0].elements.len(), 2);
            assert_eq!(m.vertices[0].elements[1].params, vec![-0.5]);
        }
        other => panic!("{other:?}"),
    }
    let style = d.tables.mline_styles.get(Handle(0xF0)).unwrap();
    assert_eq!(style.name, "STANDARD");
    assert_eq!(style.elements.len(), 2);
    assert!(close(style.elements[0].offset, 0.5) && close(style.elements[1].offset, -0.5));
    assert_eq!(style.elements[1].color, Color::Index(1));
    assert!(close(style.start_angle, FRAC_PI_2));

    match &entity(d, 0xE7).kind {
        EntityKind::Region(r) => assert_eq!(
            r.body,
            vec![
                RawGroup::new(100, "AcDbModelerGeometry"),
                RawGroup::new(70, "1"),
                RawGroup::new(1, "body line"),
                RawGroup::new(3, "more"),
            ]
        ),
        other => panic!("{other:?}"),
    }
    match &entity(d, 0xE8).kind {
        EntityKind::Viewport(v) => {
            assert_eq!((v.id, v.status, v.flags), (2, 1, 32768));
            assert_eq!(v.scale(), Some(2.0));
            assert_eq!(v.view_direction, [0.0, 0.0, 1.0]);
            assert_eq!(v.frozen_layers, vec![Handle(0x10)]);
            assert_eq!(v.extra, vec![RawGroup::new(281, "0")]);
        }
        other => panic!("{other:?}"),
    }
    match &entity(d, 0xE9).kind {
        EntityKind::MLeader(m) => {
            assert_eq!(m.style, Handle(0xF2));
            assert!(m.leaders.is_empty());
            assert_eq!(m.content, crate::kinds::MLeaderContent::Nothing);
        }
        other => panic!("{other:?}"),
    }
    match &entity(d, 0xEA).kind {
        EntityKind::Table(t) => {
            assert_eq!(
                (t.row_heights.clone(), t.column_widths.clone()),
                (vec![5.0], vec![20.0])
            );
            assert_eq!(t.cells.len(), 1);
            assert_eq!(t.cells[0].text, "Cell");
        }
        other => panic!("{other:?}"),
    }
    let e = entity(d, 0xEB);
    match &e.kind {
        EntityKind::ArcDimension(a) => {
            assert_eq!(a.dimension.p14, Some([1.0, 1.0]));
            assert_eq!(a.dimension.p15, Some([0.0, 0.0]));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(e.kind.dxf_name(), "ARC_DIMENSION");

    saved_and_loaded(d);
}
