// SPDX-License-Identifier: MIT
//! A block's draw order (`SORTENTSTABLE`, mitcad#6406): each entity (331)
//! goes with its sort handle (5) through a `.dxf` and through a `.dwg` of
//! every version; an erased entity has no entry in the file written, and
//! has it again when the erase is undone (the drawing keeps it).

use mitcad_dwg::from_dxf::VERSIONS;

use super::tests::dxf;
use super::{WriteOptions, read, write_bytes};
use crate::handle::Handle;
use crate::modify::erase;
use crate::raw::RawGroup;
use crate::space::{Drafting, SpaceId};

/// Two lines (30, 31), the second under the first by the draw order (61)
/// of the model space (18), under its block record's extension dictionary
/// (60).
const FILE: &str = "
0|SECTION|2|TABLES
0|TABLE|2|LAYER|5|2|330|0|100|AcDbSymbolTable|70|1
0|LAYER|5|10|330|2|100|AcDbSymbolTableRecord|100|AcDbLayerTableRecord|2|0|70|0|62|7|6|Continuous
0|ENDTAB
0|TABLE|2|BLOCK_RECORD|5|1|330|0|100|AcDbSymbolTable|70|1
0|BLOCK_RECORD|5|18|102|{ACAD_XDICTIONARY|360|60|102|}|330|1|100|AcDbSymbolTableRecord
100|AcDbBlockTableRecord|2|*Model_Space
0|ENDTAB
0|ENDSEC
0|SECTION|2|BLOCKS
0|BLOCK|5|20|330|18|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0
3|*Model_Space|1|
0|ENDBLK|5|21|330|18|100|AcDbEntity|8|0|100|AcDbBlockEnd
0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|30|330|18|100|AcDbEntity|8|0|100|AcDbLine|10|0|20|0|30|0|11|10|21|0|31|0
0|LINE|5|31|330|18|100|AcDbEntity|8|0|100|AcDbLine|10|0|20|0|30|0|11|0|21|10|31|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|40|330|0|100|AcDbDictionary|281|1
0|DICTIONARY|5|60|330|18|100|AcDbDictionary|280|1|281|1|3|ACAD_SORTENTS|360|61
0|SORTENTSTABLE|5|61|330|60|100|AcDbSortentsTable|330|18|331|30|5|31|331|31|5|30
0|ENDSEC
0|EOF";

const WHOLE: &[(i32, &str)] = &[
    (100, "AcDbSortentsTable"),
    (330, "18"),
    (331, "30"),
    (5, "31"),
    (331, "31"),
    (5, "30"),
];

/// The draw order of a drawing, from its subclass marker on.
fn order(d: &Drafting) -> Vec<(i32, String)> {
    let o = d.objects.get(Handle(0x61)).expect("the draw order");
    assert_eq!(o.kind, "SORTENTSTABLE");
    o.groups
        .iter()
        .skip_while(|g| g.0 != 100)
        .map(|RawGroup(code, value)| (*code, value.trim().to_string()))
        .collect()
}

fn groups(list: &[(i32, &str)]) -> Vec<(i32, String)> {
    list.iter().map(|(c, v)| (*c, v.to_string())).collect()
}

/// The draw order after the drawing went through a `.dxf`, then a `.dwg`
/// of each version.
fn through_files(d: &Drafting, want: &[(i32, &str)]) {
    let text = write_bytes(d, &WriteOptions::default());
    let back = read(&text).unwrap().drafting;
    assert_eq!(order(&back), groups(want), "dxf");
    for v in VERSIONS {
        let file = crate::dwg::write(d, &WriteOptions::default(), Some(v)).unwrap();
        assert!(!file.left_out.contains_key("SORTENTSTABLE"), "{v}");
        let back = crate::dwg::read(&file.bytes).unwrap();
        assert!(!back.kept.contains_key("SORTENTSTABLE"), "{v}");
        assert_eq!(order(&back.dxf.drafting), groups(want), "{v}");
    }
}

#[test]
fn a_draw_order_keeps_its_sort_handles() {
    let d = read(&dxf(FILE)).unwrap().drafting;
    assert_eq!(order(&d), groups(WHOLE));
    through_files(&d, WHOLE);
}

#[test]
fn an_erased_entity_has_no_place_in_the_written_draw_order() {
    let mut d = read(&dxf(FILE)).unwrap().drafting;
    assert_eq!(erase(&mut d, &SpaceId::Model, &[Handle(0x31)]), 1);
    through_files(&d, &WHOLE[..4]);
    // The drawing keeps the entry for an undone erase.
    assert_eq!(order(&d), groups(WHOLE));
}
