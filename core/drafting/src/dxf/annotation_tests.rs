// SPDX-License-Identifier: MIT
//! Tests of the DXF reader's leaders, multileaders, tables and their
//! styles (mitcad#4744), kept through a save and a load.

use super::read;
use super::tests::dxf;
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::kinds::MLeaderContent;
use crate::raw::RawGroup;
use crate::save::{SavedDrafting, load, save_inline};
use crate::space::Drafting;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn entity(d: &Drafting, handle: u64) -> Entity {
    let found = d.model.get(Handle(handle)).map(|e| (**e).clone());
    found.unwrap_or_else(|| panic!("no entity {handle:X}"))
}

pub(super) const FILE: &str = "
0|SECTION|2|TABLES
0|TABLE|2|STYLE
0|STYLE|5|11|2|Standard|70|0|40|0|41|1|50|0|71|0|3|txt
0|STYLE|5|12|2|Notes|70|0|40|0|41|0.8|50|0|71|0|3|arial.ttf
0|ENDTAB
0|TABLE|2|DIMSTYLE
0|DIMSTYLE|105|13|2|Standard|70|0|41|3
0|ENDTAB
0|ENDSEC
0|SECTION|2|ENTITIES
0|LEADER|5|A1|8|0|100|AcDbLeader|3|Standard|71|1|72|0|73|3|75|1|40|2.5|41|10|76|3
10|0|20|0|30|0|10|5|20|5|30|0|10|9|20|5|30|0|211|1|221|0|231|0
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
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|100|AcDbDictionary|3|ACAD_MLEADERSTYLE|350|D|3|ACAD_TABLESTYLE|350|E
0|DICTIONARY|5|D|100|AcDbDictionary|3|Callouts|350|B1
0|DICTIONARY|5|E|100|AcDbDictionary|3|Parts list|350|B2
0|MLEADERSTYLE|5|B1|100|AcDbMLeaderStyle|179|2|170|2|171|1|172|0|90|2|40|0|41|0
173|1|91|-1056964608|92|-2|290|1|42|1|291|1|43|2|3|Our callouts|341|0|44|3|300|
342|12|174|1|178|1|175|1|176|0|93|-1056964608|45|2.5|292|0|297|0|46|4|142|1|295|0
296|0|143|3.75|271|0|272|9|273|9
0|TABLESTYLE|5|B2|100|AcDbTableStyle|280|0|3|Our parts|70|0|71|0|40|1.5|41|1|280|0|281|0
7|Standard|140|2.5|170|1|62|0|63|7|283|0
7|Notes|140|3|170|5|62|0|63|7|283|0
7|Standard|140|4|170|2|62|1|63|7|283|1
0|ENDSEC
0|EOF";

#[test]
fn leaders_multileaders_and_tables_are_read() {
    let read = read(&dxf(FILE)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert!(read.not_read.is_empty(), "{:?}", read.not_read);
    for kind in ["LEADER", "MULTILEADER", "ACAD_TABLE"] {
        assert_eq!(read.read.get(kind), Some(&1), "{kind}");
    }
    let d = &read.drafting;

    match &entity(d, 0xA1).kind {
        EntityKind::Leader(l) => {
            assert_eq!(l.vertices, vec![[0.0, 0.0], [5.0, 5.0], [9.0, 5.0]]);
            assert!(l.arrow && !l.spline && l.hookline);
            assert_eq!(l.style, Handle(0x13));
            // Its text's size and its hookline's direction, as the file
            // has them.
            assert!(l.extra.contains(&RawGroup::new(41, "10")));
            assert!(l.extra.contains(&RawGroup::new(211, "1")));
        }
        other => panic!("{other:?}"),
    }

    match &entity(d, 0xA2).kind {
        EntityKind::MLeader(m) => {
            assert_eq!(m.style, Handle(0xB1));
            assert!(close(m.arrow_size, 3.0) && close(m.landing_gap, 1.0));
            assert!(m.landing && m.dogleg && m.arrow.is_none());
            match &m.content {
                MLeaderContent::Text {
                    text,
                    at,
                    height,
                    style,
                    attachment,
                    ..
                } => {
                    assert_eq!(text, "Weld ä");
                    assert_eq!(*at, [12.0, 7.0]);
                    assert!(close(*height, 2.5));
                    assert_eq!(*style, Handle(0x12));
                    assert_eq!(*attachment, 1);
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(m.leaders.len(), 1);
            let b = &m.leaders[0];
            assert_eq!(b.landing, [10.0, 6.0]);
            assert_eq!(b.direction, [1.0, 0.0]);
            assert!(close(b.dogleg_length, 2.0));
            assert_eq!(b.lines, vec![vec![[0.0, 0.0], [4.0, 3.0]]]);
            // Its groups are kept for the writer, the context data's
            // among them.
            assert!(m.extra.contains(&RawGroup::new(300, "CONTEXT_DATA{")));
        }
        other => panic!("{other:?}"),
    }

    match &entity(d, 0xA3).kind {
        EntityKind::Table(t) => {
            assert_eq!(t.at, [50.0, 80.0]);
            assert_eq!(t.style, Handle(0xB2));
            assert_eq!(t.row_heights, vec![10.0, 8.0]);
            assert_eq!(t.column_widths, vec![30.0, 20.0]);
            assert_eq!(t.cells.len(), 4);
            assert_eq!(
                (t.cells[0].text.as_str(), t.cells[0].span),
                ("Parts", [2, 1])
            );
            assert!(t.cells[1].merged);
            assert_eq!(t.cells[2].text, "Hex-bolt");
            assert_eq!(t.cells[3].text, "4");
            // The file names a block it does not define: drawn by its
            // cells.
            assert_eq!(t.block, None);
        }
        other => panic!("{other:?}"),
    }

    let callouts = d.tables.mleader_styles.get(Handle(0xB1)).unwrap();
    assert_eq!(callouts.name, "Callouts");
    assert_eq!(callouts.description, "Our callouts");
    assert!(close(callouts.arrow_size, 3.0) && close(callouts.text_height, 2.5));
    assert_eq!(callouts.text_style, Some(Handle(0x12)));
    assert!(close(callouts.dogleg_length, 2.0));

    let parts = d.tables.table_styles.get(Handle(0xB2)).unwrap();
    assert_eq!(parts.name, "Parts list");
    assert!(close(parts.horizontal_margin, 1.5) && close(parts.vertical_margin, 1.0));
    assert_eq!(parts.cells.len(), 3);
    assert_eq!(parts.cells[1].text_style, Handle(0x12));
    assert!(close(parts.cells[1].text_height, 3.0));
    assert_eq!(parts.cells[1].alignment, 5);
    assert!(parts.cells[2].filled);

    // Kept through a save and a load.
    let text = serde_json::to_string(&save_inline(d)).unwrap();
    let saved: SavedDrafting = serde_json::from_str(&text).unwrap();
    assert!(load(&saved, None, None).unwrap() == *d);
}

/// A leader with one vertex is a defect, kept as the file has it.
#[test]
fn a_leader_needs_two_vertices() {
    let text = "0|SECTION|2|ENTITIES
        0|LEADER|5|A1|8|0|100|AcDbLeader|76|1|10|0|20|0|30|0
        0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    assert_eq!(read.defects.len(), 1);
    assert!(matches!(
        read.drafting.model.iter().next().map(|e| &e.kind),
        Some(EntityKind::Unknown(_))
    ));
}
