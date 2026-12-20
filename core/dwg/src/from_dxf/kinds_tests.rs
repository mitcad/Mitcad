// SPDX-License-Identifier: MIT
//! Regions, image definition reactors, annotative context data and an
//! object kept as stored of another version (mitcad#4877): written from
//! their groups and read back by the reader, the oracle, in every
//! version. A file a drawing gives leaves its regions out (DWG TrueView's
//! modeler stops on them as written, [`refused`]); with
//! `MITCAD_DXF_PROBE_DIR` set, each such file is kept under `4877/`
//! (`kinds-k-<version>.dwg`, R2007's in its own container) for a strict
//! reader's check.

use mitcad_dxf::Pair;

use super::*;
// The regions' layout: written too, though left out of a file
// ([`refused`]).
use super::write_refused_too as write;
use crate::to_dxf::context::{ALDIM, BLKREF, HATCH, MTEXT, RADIM, TEXT};
use crate::to_dxf::convert;

/// A square region's modeler data in the text form (10 by 10 at the
/// origin).
const SQUARE: &str = "700 0 1 0\n\
14 MitCad testing 7 ASM 7.0 24 Mon Jan 01 00:00:00 2024\n\
1 9.9999999999999995e-007 1e-010\n\
body $-1 -1 $-1 $1 $-1 $-1 #\n\
lump $-1 -1 $-1 $-1 $2 $0 #\n\
shell $-1 -1 $-1 $-1 $-1 $3 $-1 $1 #\n\
face $-1 -1 $-1 $-1 $4 $2 $-1 $5 forward double out #\n\
loop $-1 -1 $-1 $-1 $6 $3 #\n\
plane-surface $-1 -1 $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I #\n\
coedge $-1 -1 $-1 $7 $9 $-1 $10 forward $4 $-1 #\n\
coedge $-1 -1 $-1 $8 $6 $-1 $11 forward $4 $-1 #\n\
coedge $-1 -1 $-1 $9 $7 $-1 $12 forward $4 $-1 #\n\
coedge $-1 -1 $-1 $6 $8 $-1 $13 forward $4 $-1 #\n\
edge $-1 -1 $-1 $14 0 $15 10 $6 $18 forward @7 unknown #\n\
edge $-1 -1 $-1 $15 0 $16 10 $7 $19 forward @7 unknown #\n\
edge $-1 -1 $-1 $16 0 $17 10 $8 $20 forward @7 unknown #\n\
edge $-1 -1 $-1 $17 0 $14 10 $9 $21 forward @7 unknown #\n\
vertex $-1 -1 $-1 $10 $22 #\n\
vertex $-1 -1 $-1 $11 $23 #\n\
vertex $-1 -1 $-1 $12 $24 #\n\
vertex $-1 -1 $-1 $13 $25 #\n\
straight-curve $-1 -1 $-1 0 0 0 1 0 0 I I #\n\
straight-curve $-1 -1 $-1 10 0 0 0 1 0 I I #\n\
straight-curve $-1 -1 $-1 10 10 0 -1 0 0 I I #\n\
straight-curve $-1 -1 $-1 0 10 0 0 -1 0 I I #\n\
point $-1 -1 $-1 0 0 0 #\n\
point $-1 -1 $-1 10 0 0 #\n\
point $-1 -1 $-1 10 10 0 #\n\
point $-1 -1 $-1 0 10 0 #\n\
End-of-ASM-data\n";

/// The kinds of this file's drawing.
const KINDS: [&str; 8] = [
    "REGION",
    "IMAGEDEF_REACTOR",
    TEXT,
    MTEXT,
    ALDIM,
    RADIM,
    BLKREF,
    HATCH,
];

/// A record of the drawing: its kind, handle, owner and groups (from its
/// first subclass marker on, as the reader gives them back).
type Record = (&'static str, &'static str, &'static str, Vec<(i32, String)>);

fn groups(list: &[(i32, &str)]) -> Vec<(i32, String)> {
    list.iter().map(|(c, v)| (*c, v.to_string())).collect()
}

/// The head of a context data object at the scale 50.
fn head(default: bool) -> Vec<(i32, String)> {
    groups(&[
        (100, "AcDbObjectContextData"),
        (70, "4"),
        (290, if default { "1" } else { "0" }),
        (100, "AcDbAnnotScaleObjectContextData"),
        (340, "50"),
    ])
}

fn with_head(default: bool, own: &[(i32, &str)]) -> Vec<(i32, String)> {
    let mut out = head(default);
    out.extend(groups(own));
    out
}

/// The region and the objects, each in the reader's groups.
fn kinds() -> Vec<Record> {
    let mut region = groups(&[
        (100, "AcDbEntity"),
        (8, "0"),
        (100, "AcDbModelerGeometry"),
        (70, "1"),
    ]);
    region.extend(crate::solid::dxf_lines(SQUARE.as_bytes()));
    let dimension = |sub: &str, b293: &str, at: [&str; 2]| -> Vec<(i32, String)> {
        let mut out = with_head(
            false,
            &[
                (100, "AcDbDimensionObjectContextData"),
                (2, "*D1"),
                (10, "5"),
                (20, "6"),
                (293, b293),
                (294, "1"),
                (140, "0"),
                (298, "0"),
                (291, "1"),
                (70, "0"),
                (292, "0"),
                (71, "1"),
                (280, "0"),
                (295, "0"),
                (296, "1"),
                (297, "0"),
            ],
        );
        out.extend(groups(&[(100, sub), (11, at[0]), (21, at[1]), (31, "0")]));
        out
    };
    let mut reactor = groups(&[(100, "AcDbRasterImageDefReactor"), (90, "2")]);
    reactor.push((330, "32".to_string()));
    vec![
        ("REGION", "32", "18", region),
        ("IMAGEDEF_REACTOR", "51", "32", reactor),
        (
            TEXT,
            "52",
            "C",
            with_head(
                true,
                &[
                    (100, "AcDbTextObjectContextData"),
                    (70, "1"),
                    (50, "0.5"),
                    (10, "1.5"),
                    (20, "2.5"),
                    (11, "3.5"),
                    (21, "4.5"),
                ],
            ),
        ),
        (
            MTEXT,
            "53",
            "C",
            with_head(
                false,
                &[
                    (100, "AcDbMTextObjectContextData"),
                    (70, "5"),
                    (10, "1"),
                    (20, "0"),
                    (30, "0"),
                    (11, "7"),
                    (21, "8"),
                    (31, "0"),
                    (12, "7"),
                    (22, "8"),
                    (32, "0"),
                    (40, "10"),
                    (41, "2"),
                    (42, "9"),
                    (43, "1.5"),
                    (71, "0"),
                ],
            ),
        ),
        (
            ALDIM,
            "54",
            "C",
            dimension("AcDbAlignedDimensionObjectContextData", "0", ["1", "2"]),
        ),
        (
            RADIM,
            "55",
            "C",
            dimension("AcDbRadialDimensionObjectContextData", "1", ["3", "4"]),
        ),
        (
            BLKREF,
            "56",
            "C",
            with_head(
                true,
                &[
                    (100, "AcDbBlkrefObjectContextData"),
                    (50, "0.25"),
                    (10, "1"),
                    (20, "2"),
                    (30, "0"),
                    (41, "2"),
                    (42, "2"),
                    (43, "1"),
                ],
            ),
        ),
        (
            HATCH,
            "57",
            "C",
            with_head(
                true,
                &[
                    (100, "AcDbHatchObjectContextData"),
                    (78, "1"),
                    (53, "45"),
                    (43, "0"),
                    (44, "0"),
                    (45, "-1"),
                    (46, "1"),
                    (79, "2"),
                    (49, "1"),
                    (49, "-0.5"),
                ],
            ),
        ),
    ]
}

/// A record as DXF's text.
fn record_text(kind: &str, handle: &str, owner: &str, list: &[(i32, String)]) -> String {
    let mut out = format!("0\n{kind}\n5\n{handle}\n330\n{owner}\n");
    for (code, value) in list {
        out.push_str(&format!("{code}\n{value}\n"));
    }
    out
}

/// The drawing: the tables, a dimension's block, the region in the model
/// space, a scale and the objects of [`kinds`], and a dimension's
/// context data in the fewer groups the drafting crate writes (59).
fn drawing() -> Vec<Pair> {
    let mut text = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nTABLES\n\
0\nTABLE\n2\nLAYER\n5\n2\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nLAYER\n5\n10\n330\n2\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n0\n70\n0\n62\n7\n6\nContinuous\n\
0\nENDTAB\n\
0\nTABLE\n2\nLTYPE\n5\n5\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nLTYPE\n5\n14\n330\n5\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nContinuous\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0\n\
0\nENDTAB\n\
0\nTABLE\n2\nSTYLE\n5\n3\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nSTYLE\n5\n11\n330\n3\n100\nAcDbSymbolTableRecord\n100\nAcDbTextStyleTableRecord\n2\nStandard\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n2.5\n3\ntxt\n4\n\n\
0\nENDTAB\n\
0\nTABLE\n2\nBLOCK_RECORD\n5\n1\n330\n0\n100\nAcDbSymbolTable\n70\n3\n\
0\nBLOCK_RECORD\n5\n18\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbBlockTableRecord\n2\n*Model_Space\n\
0\nBLOCK_RECORD\n5\n19\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbBlockTableRecord\n2\n*Paper_Space\n\
0\nBLOCK_RECORD\n5\n1A\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbBlockTableRecord\n2\n*D1\n\
0\nENDTAB\n0\nENDSEC\n\
0\nSECTION\n2\nBLOCKS\n\
0\nBLOCK\n5\n20\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockBegin\n2\n*Model_Space\n70\n0\n10\n0\n20\n0\n30\n0\n3\n*Model_Space\n1\n\n\
0\nENDBLK\n5\n21\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockEnd\n\
0\nBLOCK\n5\n22\n330\n19\n100\nAcDbEntity\n67\n1\n8\n0\n100\nAcDbBlockBegin\n2\n*Paper_Space\n70\n0\n10\n0\n20\n0\n30\n0\n3\n*Paper_Space\n1\n\n\
0\nENDBLK\n5\n23\n330\n19\n100\nAcDbEntity\n67\n1\n8\n0\n100\nAcDbBlockEnd\n\
0\nBLOCK\n5\n24\n330\n1A\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockBegin\n2\n*D1\n70\n1\n10\n0\n20\n0\n30\n0\n3\n*D1\n1\n\n\
0\nLINE\n5\n26\n330\n1A\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n10\n0\n20\n0\n30\n0\n11\n10\n21\n0\n31\n0\n\
0\nENDBLK\n5\n25\n330\n1A\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockEnd\n\
0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n",
    );
    let records = kinds();
    let (entities, objects): (Vec<&Record>, Vec<&Record>) =
        records.iter().partition(|r| r.0 == "REGION");
    for (kind, handle, owner, list) in entities {
        text.push_str(&record_text(kind, handle, owner, list));
    }
    text.push_str(
        "0\nENDSEC\n\
0\nSECTION\n2\nOBJECTS\n\
0\nDICTIONARY\n5\nC\n330\n0\n100\nAcDbDictionary\n281\n1\n3\nACAD_SCALELIST\n350\n4F\n\
0\nDICTIONARY\n5\n4F\n330\nC\n100\nAcDbDictionary\n281\n1\n3\nA0\n350\n50\n\
0\nSCALE\n5\n50\n330\n4F\n100\nAcDbScale\n70\n0\n300\n1:1\n140\n1.0\n141\n1.0\n290\n1\n",
    );
    for (kind, handle, owner, list) in objects {
        text.push_str(&record_text(kind, handle, owner, list));
    }
    text.push_str(&record_text(
        ALDIM,
        "59",
        "C",
        &with_head(true, &[(2, "*D1"), (10, "5"), (20, "6")]),
    ));
    text.push_str("0\nENDSEC\n0\nEOF\n");
    mitcad_dxf::tokenize(text.as_bytes()).unwrap()
}

fn options(v: Version) -> Options {
    Options {
        version: v,
        kept_version: Some(v),
        time: Some(1_800_000_000.0),
    }
}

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

/// A record's handle (its group 5 before its first subclass marker).
fn handle_of(groups: &[Pair]) -> Option<&str> {
    for p in groups {
        if p.code == 100 {
            break;
        }
        if p.code == 5 {
            return Some(p.value.as_str());
        }
    }
    None
}

/// A record of a kind by its handle.
fn find<'a>(recs: &[(&'a str, &'a [Pair])], kind: &str, handle: &str) -> Option<&'a [Pair]> {
    recs.iter()
        .find(|(k, g)| *k == kind && handle_of(g) == Some(handle))
        .map(|(_, g)| *g)
}

/// A region's groups from its modeler part on (the entity's common groups
/// are the reader's).
fn modeler_part(list: Vec<(i32, String)>) -> Vec<(i32, String)> {
    let at = list
        .iter()
        .position(|g| g.1 == "AcDbModelerGeometry")
        .unwrap_or(0);
    list[at..].to_vec()
}

/// A record's groups from its first subclass marker on.
fn from_first_marker(groups: &[Pair]) -> Vec<(i32, String)> {
    groups
        .iter()
        .skip_while(|p| p.code != 100)
        .map(|p| (p.code, p.value.clone()))
        .collect()
}

/// Whether two values are the same: texts equal, numbers to a part in
/// 10^9 (an angle goes through radians and back).
fn same_value(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
        _ => false,
    }
}

/// The groups compared: the first difference.
fn compare(want: &[(i32, String)], got: &[(i32, String)]) -> Result<(), String> {
    for (k, (x, y)) in want.iter().zip(got).enumerate() {
        if x.0 != y.0 || !same_value(&x.1, &y.1) {
            return Err(format!("group {k}: {x:?} against {y:?}"));
        }
    }
    if want.len() != got.len() {
        return Err(format!("{} groups against {}", want.len(), got.len()));
    }
    Ok(())
}

/// With `MITCAD_DXF_PROBE_DIR` set, the file of a version is kept for a
/// strict reader's check (R2007's in its own container, as every R2007
/// file is written).
fn probe(v: Version, bytes: &[u8]) {
    let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir).join("4877");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("kinds-k-{}.dwg", v.name())), bytes).unwrap();
}

/// Each kind written and read back gives its groups again, in every
/// version; the drafting crate's fewer groups of a dimension's context
/// data are written with what they lack as files have it. The file a
/// drawing gives leaves the region out, counted, and the rest in.
#[test]
fn regions_reactors_and_context_data_come_back_in_every_version() {
    let pairs = drawing();
    for v in VERSIONS {
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        for kind in written.left_out.keys() {
            assert!(
                !KINDS.contains(&kind.as_str()),
                "{v}: {kind} left out: {:?}",
                written.warnings
            );
        }
        let file = super::write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(file.left_out.get("REGION"), Some(&1), "{v}");
        for kind in file.left_out.keys() {
            assert!(
                kind == "REGION" || !KINDS.contains(&kind.as_str()),
                "{v}: {kind} left out: {:?}",
                file.warnings
            );
        }
        probe(v, &file.bytes);
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        assert_eq!(again.entities.get("REGION"), Some(&1), "{v}");
        for kind in KINDS {
            assert!(!again.kept_raw.contains_key(kind), "{v}: {kind} kept");
        }
        let recs = records(&again.pairs);
        for (kind, handle, _, want) in kinds() {
            let got = find(&recs, kind, handle).unwrap_or_else(|| panic!("{v}: no {kind}"));
            let got = from_first_marker(got);
            let (want, got) = if kind == "REGION" {
                (modeler_part(want), modeler_part(got))
            } else {
                (want, got)
            };
            compare(&want, &got).unwrap_or_else(|e| panic!("{v}: {kind} {handle}: {e}"));
        }
        let fewer = find(&recs, ALDIM, "59").unwrap_or_else(|| panic!("{v}: no 59"));
        let fewer = from_first_marker(fewer);
        let value = |code: i32| {
            fewer
                .iter()
                .rev()
                .find(|g| g.0 == code)
                .map(|g| g.1.clone())
                .unwrap_or_default()
        };
        assert_eq!(value(2), "*D1", "{v}: {fewer:?}");
        assert_eq!(value(340), "50", "{v}: {fewer:?}");
        assert!(same_value(&value(11), "5"), "{v}: {fewer:?}");
        assert!(same_value(&value(21), "6"), "{v}: {fewer:?}");
        assert!(same_value(&value(294), "0"), "{v}: {fewer:?}");
    }
}

/// A region without its modeler data's lines (its record in DXF's data
/// section, R2013 on) is left out and said.
#[test]
fn a_region_without_its_lines_is_left_out() {
    let text = record_text(
        "REGION",
        "33",
        "18",
        &groups(&[
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbModelerGeometry"),
            (290, "0"),
            (2, "{00000000-0000-0000-0000-000000000000}"),
        ]),
    );
    let mut pairs = drawing();
    let extra = mitcad_dxf::tokenize(text.as_bytes()).unwrap();
    // Into the ENTITIES section, after the region there.
    let at = pairs
        .iter()
        .position(|p| p.code == 0 && p.value == "REGION")
        .unwrap();
    for (k, p) in extra.into_iter().enumerate() {
        pairs.insert(at + k, p);
    }
    let written = write(&pairs, &options(Version::R2018)).unwrap();
    assert_eq!(
        written.left_out.get("REGION"),
        Some(&1),
        "{:?}",
        written.left_out
    );
    let again = convert(&written.bytes).unwrap();
    assert_eq!(again.entities.get("REGION"), Some(&1));
}
