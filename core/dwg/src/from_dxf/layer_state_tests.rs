// SPDX-License-Identifier: MIT
//! Saved layer states through a `.dwg` (mitcad#5323): the LAYER table's
//! control keeps its extension dictionary, which holds the states'
//! dictionary (`ACAD_LAYERSTATES`) with one extended record per state,
//! when the writer writes it and when the reader reads it back, in every
//! version written.

use mitcad_dxf::Pair;

use super::*;
use crate::to_dxf::convert;

/// The groups of a drawing with two saved layer states, the way the
/// drafting crate writes them: the LAYER table's head names its extension
/// dictionary (50), which names the states' dictionary (51), which names
/// a record for each state (52, 53).
fn states_drawing() -> Vec<Pair> {
    let text = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nTABLES\n\
0\nTABLE\n2\nLAYER\n5\n2\n102\n{ACAD_XDICTIONARY\n360\n50\n102\n}\n330\n0\n100\nAcDbSymbolTable\n70\n2\n\
0\nLAYER\n5\n10\n330\n2\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n0\n70\n0\n62\n7\n6\nContinuous\n\
0\nLAYER\n5\n12\n330\n2\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\nWalls\n70\n0\n62\n1\n6\nContinuous\n370\n50\n\
0\nENDTAB\n\
0\nTABLE\n2\nLTYPE\n5\n5\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nLTYPE\n5\n14\n330\n5\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nContinuous\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0\n\
0\nENDTAB\n\
0\nTABLE\n2\nSTYLE\n5\n3\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nSTYLE\n5\n11\n330\n3\n100\nAcDbSymbolTableRecord\n100\nAcDbTextStyleTableRecord\n2\nStandard\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n2.5\n3\ntxt\n4\n\n\
0\nENDTAB\n\
0\nTABLE\n2\nBLOCK_RECORD\n5\n1\n330\n0\n100\nAcDbSymbolTable\n70\n2\n\
0\nBLOCK_RECORD\n5\n18\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbBlockTableRecord\n2\n*Model_Space\n\
0\nBLOCK_RECORD\n5\n19\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbBlockTableRecord\n2\n*Paper_Space\n\
0\nENDTAB\n0\nENDSEC\n\
0\nSECTION\n2\nBLOCKS\n\
0\nBLOCK\n5\n20\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockBegin\n2\n*Model_Space\n70\n0\n10\n0\n20\n0\n30\n0\n3\n*Model_Space\n1\n\n\
0\nENDBLK\n5\n21\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockEnd\n\
0\nBLOCK\n5\n22\n330\n19\n100\nAcDbEntity\n67\n1\n8\n0\n100\nAcDbBlockBegin\n2\n*Paper_Space\n70\n0\n10\n0\n20\n0\n30\n0\n3\n*Paper_Space\n1\n\n\
0\nENDBLK\n5\n23\n330\n19\n100\nAcDbEntity\n67\n1\n8\n0\n100\nAcDbBlockEnd\n\
0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n5\n30\n330\n18\n100\nAcDbEntity\n8\nWalls\n100\nAcDbLine\n10\n0\n20\n0\n30\n0\n11\n100\n21\n0\n31\n0\n\
0\nENDSEC\n\
0\nSECTION\n2\nOBJECTS\n\
0\nDICTIONARY\n5\nC\n330\n0\n100\nAcDbDictionary\n281\n1\n\
0\nDICTIONARY\n5\n50\n330\n2\n100\nAcDbDictionary\n280\n1\n281\n1\n3\nACAD_LAYERSTATES\n360\n51\n\
0\nDICTIONARY\n5\n51\n102\n{ACAD_REACTORS\n330\n50\n102\n}\n330\n50\n100\nAcDbDictionary\n281\n1\n3\nPlan\n350\n52\n3\nEmpty\n350\n53\n\
0\nXRECORD\n5\n52\n102\n{ACAD_REACTORS\n330\n51\n102\n}\n330\n51\n100\nAcDbXrecord\n280\n1\n91\n2047\n301\nGround floor\n290\n0\n302\nWalls\n\
330\n10\n90\n8\n62\n7\n370\n-3\n331\n14\n1\nColor_7\n440\n0\n\
330\n12\n90\n23\n62\n1\n370\n50\n331\n14\n1\nColor_1\n440\n33554559\n92\n-1039526882\n\
0\nXRECORD\n5\n53\n102\n{ACAD_REACTORS\n330\n51\n102\n}\n330\n51\n100\nAcDbXrecord\n280\n1\n91\n1\n301\n\n290\n0\n302\n0\n\
330\n10\n90\n9\n62\n7\n370\n-3\n331\n14\n1\nColor_7\n440\n0\n\
0\nENDSEC\n0\nEOF\n";
    mitcad_dxf::tokenize(text.as_bytes()).unwrap()
}

/// The records of the groups: each `0` group with the groups up to the
/// next one.
fn records_of(pairs: &[Pair]) -> Vec<(&str, &[Pair])> {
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

/// A record's handle (group 5 before its first subclass).
fn handle_of(groups: &[Pair]) -> Option<&str> {
    groups
        .iter()
        .take_while(|p| p.code != 100)
        .find(|p| p.code == 5)
        .map(|p| p.value.as_str())
}

/// A record by its type and handle.
fn record<'a>(recs: &[(&'a str, &'a [Pair])], kind: &str, handle: &str) -> Option<&'a [Pair]> {
    recs.iter()
        .find(|(k, g)| *k == kind && handle_of(g) == Some(handle))
        .map(|(_, g)| *g)
}

/// The groups after a record's subclass marker.
fn after<'a>(groups: &'a [Pair], marker: &str) -> Vec<(i32, &'a str)> {
    groups
        .iter()
        .skip_while(|p| !(p.code == 100 && p.value == marker))
        .skip(1)
        .map(|p| (p.code, p.value.as_str()))
        .collect()
}

/// Whether two groups' values are the same: texts equal, numbers equal.
fn same(a: &str, b: &str) -> bool {
    a == b
        || matches!(
            (a.trim().parse::<f64>(), b.trim().parse::<f64>()),
            (Ok(x), Ok(y)) if x == y
        )
}

fn assert_groups(v: Version, what: &str, got: &[(i32, &str)], expected: &[(i32, &str)]) {
    assert_eq!(got.len(), expected.len(), "{v} {what}: {got:?}");
    for (g, e) in got.iter().zip(expected) {
        assert!(g.0 == e.0 && same(g.1, e.1), "{v} {what}: {got:?}");
    }
}

/// The LAYER table's head names its extension dictionary again, and the
/// states' dictionary and records come back with their groups, in every
/// version written; written again from what was read, the same.
#[test]
fn the_layer_tables_extension_dictionary_and_its_states_come_back_in_every_version() {
    let pairs = states_drawing();
    for v in VERSIONS {
        let written = write(&pairs, &Options::new(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        for kind in ["DICTIONARY", "XRECORD"] {
            assert!(
                !written.left_out.contains_key(kind),
                "{v}: {:?}",
                written.left_out
            );
        }
        let read = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(read.failed, 0, "{v}: {:?}", read.warnings);
        // Once as written, once written again from what was read.
        let again = write(&read.pairs, &Options::new(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let read_again = convert(&again.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(read_again.failed, 0, "{v}: {:?}", read_again.warnings);
        for (round, back) in [("first", &read), ("again", &read_again)] {
            let recs = records_of(&back.pairs);
            let (_, head) = recs
                .iter()
                .find(|(k, g)| *k == "TABLE" && g.iter().any(|p| p.code == 2 && p.value == "LAYER"))
                .unwrap_or_else(|| panic!("{v} {round}: no LAYER table"));
            let at = head
                .iter()
                .position(|p| p.code == 102 && p.value == "{ACAD_XDICTIONARY")
                .unwrap_or_else(|| panic!("{v} {round}: {head:?}"));
            assert_eq!(head[at + 1].code, 360, "{v} {round}");
            assert_eq!(head[at + 1].value, "50", "{v} {round}");
            let xdict = record(&recs, "DICTIONARY", "50")
                .unwrap_or_else(|| panic!("{v} {round}: no extension dictionary"));
            assert_groups(
                v,
                "extension dictionary",
                &after(xdict, "AcDbDictionary"),
                &[(280, "1"), (281, "1"), (3, "ACAD_LAYERSTATES"), (360, "51")],
            );
            let states = record(&recs, "DICTIONARY", "51")
                .unwrap_or_else(|| panic!("{v} {round}: no states' dictionary"));
            assert_groups(
                v,
                "states' dictionary",
                &after(states, "AcDbDictionary"),
                &[
                    (281, "1"),
                    (3, "Plan"),
                    (350, "52"),
                    (3, "Empty"),
                    (350, "53"),
                ],
            );
            let plan = record(&recs, "XRECORD", "52")
                .unwrap_or_else(|| panic!("{v} {round}: no state Plan"));
            assert_groups(
                v,
                "Plan",
                &after(plan, "AcDbXrecord"),
                &[
                    (280, "1"),
                    (91, "2047"),
                    (301, "Ground floor"),
                    (290, "0"),
                    (302, "Walls"),
                    (330, "10"),
                    (90, "8"),
                    (62, "7"),
                    (370, "-3"),
                    (331, "14"),
                    (1, "Color_7"),
                    (440, "0"),
                    (330, "12"),
                    (90, "23"),
                    (62, "1"),
                    (370, "50"),
                    (331, "14"),
                    (1, "Color_1"),
                    (440, "33554559"),
                    (92, "-1039526882"),
                ],
            );
            let empty = record(&recs, "XRECORD", "53")
                .unwrap_or_else(|| panic!("{v} {round}: no state Empty"));
            assert_groups(
                v,
                "Empty",
                &after(empty, "AcDbXrecord"),
                &[
                    (280, "1"),
                    (91, "1"),
                    (301, ""),
                    (290, "0"),
                    (302, "0"),
                    (330, "10"),
                    (90, "9"),
                    (62, "7"),
                    (370, "-3"),
                    (331, "14"),
                    (1, "Color_7"),
                    (440, "0"),
                ],
            );
        }
    }
}
