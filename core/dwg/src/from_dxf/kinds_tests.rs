// SPDX-License-Identifier: MIT
//! Regions, image definition reactors and annotative context data
//! (mitcad#4877): written from their groups and read back by the reader,
//! the oracle, in every version; a region with its body's text form up to
//! R2010 and with its binary form, in the file's data storage, from R2013
//! on. With `MITCAD_DXF_PROBE_DIR` set, each file is kept under `4877/`
//! (`kinds-k-<version>.dwg`, R2007's in its own container) for a strict
//! reader's check up to R2010; the bodies of the later ones are made-up
//! bytes, no modeller's.

use mitcad_dxf::Pair;

use super::*;
use crate::to_dxf::context::{ALDIM, BLKREF, HATCH, MTEXT, RADIM, TEXT};
use crate::to_dxf::convert;

/// A square region's modeler data in the text form (10 by 10 at the
/// origin), in the version and layout of the drafting crate's regions
/// (`core/drafting/src/region/sat.rs`), which a strict reader takes in a
/// `.dxf`: the count of the records in the header and no end marker
/// (mitcad#6601).
pub(super) const SQUARE: &str = "400 27 1 0\n\
6 MitCad 14 MitCad testing 24 Thu Jan 01 00:00:00 1970\n\
1 9.9999999999999995e-07 1e-10\n\
body $-1 $2 $-1 $1 #\n\
transform $-1 1 0 0 0 1 0 0 0 1 0 0 0 1 no_rotate no_reflect no_shear #\n\
lump $-1 $-1 $3 $0 #\n\
shell $-1 $-1 $-1 $4 $-1 $2 #\n\
face $-1 $-1 $6 $3 $-1 $5 forward double out #\n\
plane-surface $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I #\n\
loop $-1 $-1 $7 $4 #\n\
coedge $-1 $12 $22 $-1 $8 forward $6 $-1 #\n\
edge $-1 $10 $15 $7 $9 forward #\n\
straight-curve $-1 0 0 0 1 0 0 I I #\n\
vertex $-1 $8 $11 #\n\
point $-1 0 0 0 #\n\
coedge $-1 $17 $7 $-1 $13 forward $6 $-1 #\n\
edge $-1 $15 $20 $12 $14 forward #\n\
straight-curve $-1 10 0 0 0 1 0 I I #\n\
vertex $-1 $13 $16 #\n\
point $-1 10 0 0 #\n\
coedge $-1 $22 $12 $-1 $18 forward $6 $-1 #\n\
edge $-1 $20 $25 $17 $19 forward #\n\
straight-curve $-1 10 10 0 -1 0 0 I I #\n\
vertex $-1 $18 $21 #\n\
point $-1 10 10 0 #\n\
coedge $-1 $7 $17 $-1 $23 forward $6 $-1 #\n\
edge $-1 $25 $10 $22 $24 forward #\n\
straight-curve $-1 0 10 0 0 -1 0 I I #\n\
vertex $-1 $23 $26 #\n\
point $-1 0 10 0 #\n";

/// The revision of the region's body in the binary form.
const REVISION: &str = "{0123ABCD-89EF-4567-8899-AABBCCDDEEFF}";

/// A body in the binary form: its magic and bytes of every value (what a
/// modeller reads in them is not the file's matter).
pub(super) fn binary_body() -> Vec<u8> {
    let mut body = b"ASM BinaryFile4".to_vec();
    body.extend((0..5000u32).map(|k| (k * 7 % 256) as u8));
    body
}

/// Whether a file of `v` has its regions' bodies in the binary form.
fn binary(v: Version) -> bool {
    v >= Version::R2013
}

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

/// The region, in the form a file of `v` has it, and the objects, each in
/// the reader's groups.
fn kinds(v: Version) -> Vec<Record> {
    let mut region = groups(&[(100, "AcDbEntity"), (8, "0"), (100, "AcDbModelerGeometry")]);
    if binary(v) {
        region.extend(groups(&[(290, "0"), (2, REVISION)]));
    } else {
        region.extend(groups(&[(70, "1")]));
        region.extend(crate::solid::dxf_lines(SQUARE.as_bytes()));
    }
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
/// space, a scale and the objects of [`kinds`], a dimension's context
/// data in the fewer groups the drafting crate writes (59), and the
/// region's body in the data section when it is the binary form.
fn drawing(v: Version) -> Vec<Pair> {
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
    let records = kinds(v);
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
    text.push_str("0\nENDSEC\n");
    if binary(v) {
        text.push_str("0\nSECTION\n2\nACDSDATA\n0\nACDSRECORD\n90\n0\n2\nAcDbDs::ID\n");
        text.push_str("280\n10\n320\n32\n2\nASM_Data\n280\n15\n");
        let body = binary_body();
        text.push_str(&format!("94\n{}\n", body.len()));
        for chunk in body.chunks(127) {
            let hex: String = chunk.iter().map(|b| format!("{b:02X}")).collect();
            text.push_str(&format!("310\n{hex}\n"));
        }
        text.push_str("0\nENDSEC\n");
    }
    text.push_str("0\nEOF\n");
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

/// Keeps the file of a version for a strict reader's check (R2007's in its
/// own container, as every R2007 file is written).
fn probe(v: Version, bytes: &[u8]) {
    super::probe_file_tests::keep("kinds-k", v, bytes);
}

/// Each kind written and read back gives its groups again, in every
/// version; the drafting crate's fewer groups of a dimension's context
/// data are written with what they lack as files have it. A region's body
/// in the binary form comes back byte for byte from the data storage.
#[test]
fn regions_reactors_and_context_data_come_back_in_every_version() {
    for v in VERSIONS {
        let pairs = drawing(v);
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        for kind in written.left_out.keys() {
            assert!(
                !KINDS.contains(&kind.as_str()),
                "{v}: {kind} left out: {:?}",
                written.warnings
            );
        }
        probe(v, &written.bytes);
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        assert_eq!(again.entities.get("REGION"), Some(&1), "{v}");
        for kind in KINDS {
            assert!(!again.kept_raw.contains_key(kind), "{v}: {kind} kept");
        }
        let recs = records(&again.pairs);
        let bodies = Doc::parse(&again.pairs).unwrap().bodies;
        let want: Vec<(u64, Vec<u8>)> = if binary(v) {
            vec![(0x32, binary_body())]
        } else {
            Vec::new()
        };
        assert!(bodies.into_iter().eq(want), "{v}: the region's body");
        for (kind, handle, _, want) in kinds(v) {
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

/// Up to R2010 the region's text is stored as the specification's example
/// has it (mitcad#6601): its spaces as spaces, each line ending in a
/// carriage return and a line feed.
#[test]
fn a_region_s_text_is_stored_with_its_spaces_and_line_ends() {
    use crate::objects::{BrepData, brep_body};
    for v in VERSIONS.into_iter().filter(|v| !binary(*v)) {
        let written = write(&drawing(v), &options(v)).unwrap();
        let body = super::tests::object(&written.bytes, 0x32, |o| {
            crate::to_dxf::frame::entity_common(o).unwrap();
            brep_body(&mut o.data).unwrap()
        });
        let BrepData::Text(stored) = body else {
            panic!("{v}: no text");
        };
        assert!(!stored.contains(&0x7f), "{v}");
        let text = String::from_utf8(crate::solid::unmask(&stored)).unwrap();
        assert_eq!(text, SQUARE.replace('\n', "\r\n"), "{v}");
    }
}

/// A region without its body in the version's form (its lines up to R2010,
/// its record in DXF's data section from R2013 on) is left out and said.
#[test]
fn a_region_without_its_body_is_left_out() {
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
    for v in [Version::R2010, Version::R2018] {
        let mut pairs = drawing(v);
        // Into the ENTITIES section, before the region there.
        let at = pairs
            .iter()
            .position(|p| p.code == 0 && p.value == "REGION")
            .unwrap();
        let extra = mitcad_dxf::tokenize(text.as_bytes()).unwrap();
        pairs.splice(at..at, extra);
        let written = write(&pairs, &options(v)).unwrap();
        assert_eq!(
            written.left_out.get("REGION"),
            Some(&1),
            "{v}: {:?}",
            written.left_out
        );
        assert!(
            written
                .warnings
                .iter()
                .any(|w| w.contains(region::WITHOUT_BODY)),
            "{v}: {:?}",
            written.warnings
        );
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.entities.get("REGION"), Some(&1), "{v}");
    }
}
