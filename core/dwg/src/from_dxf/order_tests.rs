// SPDX-License-Identifier: MIT
//! A block's draw order, the raster variables, a named page setup and a
//! plot style's placeholder (mitcad#6406): kept as stored before, so that a file of another version
//! than the drawing's lost them; now decoded, written in every version and
//! read back with the same groups, from a file of each version into every
//! other. With `MITCAD_DXF_PROBE_DIR` set the files are kept as
//! `4877/draw-order-<version>.dwg` for a strict reader's check.

use mitcad_dxf::Pair;

use super::*;
use crate::to_dxf::convert;

const KINDS: [&str; 3] = ["SORTENTSTABLE", "RASTERVARIABLES", "PLOTSETTINGS"];

/// The draw order of the model space: its second line under its first (30
/// and 31 by each other's sort handles).
const ORDER: &str = "100|AcDbSortentsTable|330|18|331|30|5|31|331|31|5|30|";

const VARIABLES: &str = "100|AcDbRasterVariables|90|0|70|2|71|1|72|5|";

/// A page setup in millimeters on A3, with a shade plot's style (the
/// placeholder 46: any object of the file).
const SETUP: &str = "100|AcDbPlotSettings|1|Check plot|2|PDF writer|4|A3|\
40|5|41|6|42|7|43|8|44|420|45|297|46|1.5|47|2.5|48|0|49|0|140|0|141|0|142|1|143|2|\
70|688|72|1|73|1|74|5|7|mono.ctb|75|16|147|0.5|76|0|77|2|78|300|148|3|149|4|333|46|";

/// The drawing: two lines, with the objects under their dictionaries (the
/// draw order's under the model space's block record).
pub(super) fn drawing() -> Vec<Pair> {
    let tables = "0|SECTION|2|HEADER|9|$ACADVER|1|AC1015|9|$INSUNITS|70|4|0|ENDSEC|\
0|SECTION|2|TABLES|\
0|TABLE|2|LAYER|5|2|330|0|100|AcDbSymbolTable|70|1|\
0|LAYER|5|10|330|2|100|AcDbSymbolTableRecord|100|AcDbLayerTableRecord|2|0|70|0|62|7|6|Continuous|\
0|ENDTAB|\
0|TABLE|2|LTYPE|5|5|330|0|100|AcDbSymbolTable|70|1|\
0|LTYPE|5|14|330|5|100|AcDbSymbolTableRecord|100|AcDbLinetypeTableRecord|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0.0|\
0|ENDTAB|\
0|TABLE|2|STYLE|5|3|330|0|100|AcDbSymbolTable|70|1|\
0|STYLE|5|11|330|3|100|AcDbSymbolTableRecord|100|AcDbTextStyleTableRecord|2|Standard|70|0|40|0.0|41|1.0|50|0.0|71|0|42|2.5|3|txt|4||\
0|ENDTAB|\
0|TABLE|2|BLOCK_RECORD|5|1|330|0|100|AcDbSymbolTable|70|2|\
0|BLOCK_RECORD|5|18|102|{ACAD_XDICTIONARY|360|40|102|}|330|1|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Model_Space|\
0|BLOCK_RECORD|5|19|330|1|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|\
0|ENDTAB|0|ENDSEC|\
0|SECTION|2|BLOCKS|\
0|BLOCK|5|20|330|18|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0|3|*Model_Space|1||\
0|ENDBLK|5|21|330|18|100|AcDbEntity|8|0|100|AcDbBlockEnd|\
0|BLOCK|5|22|330|19|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space|70|0|10|0|20|0|30|0|3|*Paper_Space|1||\
0|ENDBLK|5|23|330|19|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd|\
0|ENDSEC|\
0|SECTION|2|ENTITIES|\
0|LINE|5|30|330|18|100|AcDbEntity|8|0|100|AcDbLine|10|0|20|0|30|0|11|10|21|0|31|0|\
0|LINE|5|31|330|18|100|AcDbEntity|8|0|100|AcDbLine|10|0|20|0|30|0|11|0|21|10|31|0|\
0|ENDSEC|";
    let objects = format!(
        "0|SECTION|2|OBJECTS|\
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_IMAGE_VARS|350|42|3|ACAD_PLOTSETTINGS|350|43|\
3|MITCAD_STYLES|350|45|\
0|DICTIONARY|5|40|330|18|100|AcDbDictionary|280|1|281|1|3|ACAD_SORTENTS|360|41|\
0|SORTENTSTABLE|5|41|330|40|{ORDER}\
0|RASTERVARIABLES|5|42|102|{{ACAD_REACTORS|330|C|102|}}|330|C|{VARIABLES}\
0|DICTIONARY|5|43|330|C|100|AcDbDictionary|281|1|3|Check plot|350|44|\
0|PLOTSETTINGS|5|44|102|{{ACAD_REACTORS|330|43|102|}}|330|43|{SETUP}\
0|DICTIONARY|5|45|330|C|100|AcDbDictionary|281|1|3|Plain|350|46|\
0|ACDBPLACEHOLDER|5|46|330|45|\
0|ENDSEC|0|EOF|"
    );
    let text = [tables, objects.as_str()].concat().replace('|', "\n");
    mitcad_dxf::tokenize(text.as_bytes()).unwrap()
}

pub(super) fn options(v: Version, kept: Version) -> Options {
    Options {
        version: v,
        kept_version: Some(kept),
        time: Some(1_800_000_000.0),
    }
}

/// The groups of the only object of a kind, from its first subclass marker
/// on, numbers without their form (`5` for `5.0`).
fn of_kind(pairs: &[Pair], kind: &str) -> Vec<(i32, String)> {
    let mut found: Vec<Vec<(i32, String)>> = records(pairs)
        .iter()
        .filter(|r| r.kind == kind)
        .map(|r| {
            r.pairs
                .iter()
                .skip_while(|p| p.code != 100)
                .map(|p| (p.code, number_form(p.code, &p.value)))
                .collect()
        })
        .collect();
    // A class record is of the kind `CLASS`: no other record of the kind.
    assert_eq!(found.len(), 1, "{kind}");
    found.remove(0)
}

/// The values of the only placeholder's groups.
fn placeholder(pairs: &[Pair]) -> Vec<String> {
    let found: Vec<Vec<String>> = records(pairs)
        .iter()
        .filter(|r| r.kind == "ACDBPLACEHOLDER")
        .map(|r| r.pairs.iter().map(|p| p.value.trim().to_string()).collect())
        .collect();
    assert_eq!(found.len(), 1);
    found.concat()
}

/// A real's value in its shortest form; any other as it is.
fn number_form(code: i32, value: &str) -> String {
    match value.trim().parse::<f64>() {
        Ok(x) if matches!(code, 40..=59 | 140..=149) => x.to_string(),
        _ => value.trim().to_string(),
    }
}

/// The groups wanted of a file of `v` whose content came through one of
/// `from`: without the shade plot before R2004, without its style when
/// either is before R2007.
fn want(list: &str, v: Version, from: Version) -> Vec<(i32, String)> {
    let items: Vec<&str> = list.trim_end_matches('|').split('|').collect();
    items
        .chunks(2)
        .map(|c| (c[0].parse().unwrap(), c[1].to_string()))
        .filter(|(code, _)| *code != 333 || v.min(from) >= Version::R2007)
        .filter(|(code, _)| !matches!(code, 76..=78) || v >= Version::R2004)
        .collect()
}

/// The controls of the viewport entity headers' table in a file.
fn viewport_header_controls(bytes: &[u8]) -> usize {
    let file = crate::read(bytes).unwrap();
    file.objects_of("VP_ENT_HDR_CONTROL").count()
}

/// Each of the kinds written in every version and read back with its
/// groups; the file read written in every other version, and those read
/// back the same: nothing is left out or kept as stored. A page setup's
/// shade plot's style has no place before R2007, and what went through such
/// a file has none after it.
#[test]
fn draw_order_raster_variables_and_page_setups_go_into_every_version() {
    let pairs = drawing();
    for from in VERSIONS {
        let first = write(&pairs, &options(from, from)).unwrap();
        super::probe_file_tests::keep("draw-order", from, &first.bytes);
        let read = convert(&first.bytes).unwrap();
        for v in VERSIONS {
            let what = format!("{from} into {v}");
            let written = write(&read.pairs, &options(v, from)).unwrap();
            assert_eq!(written.left_out, BTreeMap::new(), "{what}");
            let again = convert(&written.bytes).unwrap();
            assert_eq!(again.failed, 0, "{what}: {:?}", again.warnings);
            assert_eq!(again.kept_raw, BTreeMap::new(), "{what}");
            assert_eq!(viewport_header_controls(&written.bytes), 1, "{what}");
            for (kind, list) in KINDS.iter().zip([ORDER, VARIABLES, SETUP]) {
                assert_eq!(of_kind(&again.pairs, kind), want(list, v, from), "{what}");
            }
            // The placeholder: its handle and owner only.
            assert_eq!(placeholder(&again.pairs), ["46", "45"], "{what}");
        }
    }
}

/// A draw order names the entities of the file only: one erased has no
/// entry; the draw order of a block that is gone is left out.
#[test]
fn a_draw_order_names_the_entities_of_the_file() {
    let mut pairs = drawing();
    // The second line out, its entry left.
    let at = pairs
        .iter()
        .position(|p| p.code == 5 && p.value == "31")
        .unwrap()
        - 1;
    let end = pairs[at + 1..].iter().position(|p| p.code == 0).unwrap();
    pairs.drain(at..at + 1 + end);
    for v in VERSIONS {
        let written = write(&pairs, &options(v, v)).unwrap();
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let only = "100|AcDbSortentsTable|330|18|331|30|5|31|";
        assert_eq!(
            of_kind(&again.pairs, "SORTENTSTABLE"),
            want(only, v, v),
            "{v}"
        );
    }
    // Of a block the drawing does not have.
    let marker = pairs
        .iter()
        .position(|p| p.code == 100 && p.value == "AcDbSortentsTable")
        .unwrap();
    pairs[marker + 1].value = "7F".to_string();
    let v = Version::R2010;
    let written = write(&pairs, &options(v, v)).unwrap();
    assert_eq!(written.left_out.get("SORTENTSTABLE"), Some(&1));
}

/// Raster variables whose data does not end where their fields do are kept
/// as stored under their own type, with the reason in the warnings.
#[test]
fn an_object_that_does_not_read_is_kept_as_stored() {
    let v = Version::R2010;
    let mut w = ObjectWriter::new(v, 500, 0x42, false);
    // A number more than the layout has.
    w.data.bl(0).bit(true).bl(0).bs(1).bs(1).bs(1).rd(1.0);
    w.h(4, 0xC);
    let group = super::tests::stored_group(v, 500, w)
        .into_iter()
        .map(|(code, value)| Pair {
            code,
            value,
            line: 0,
        });
    let mut pairs = drawing();
    let at = pairs
        .iter()
        .position(|p| p.code == 100 && p.value == "AcDbRasterVariables")
        .unwrap();
    pairs.splice(at..at + 5, group);
    let written = write(&pairs, &options(v, v)).unwrap();
    assert_eq!(written.left_out, BTreeMap::new());
    let again = convert(&written.bytes).unwrap();
    assert_eq!(again.failed, 0, "{:?}", again.warnings);
    assert_eq!(again.kept_raw.get("RASTERVARIABLES"), Some(&1));
    let said = again.warnings.iter().any(|w| w.contains("RASTERVARIABLES"));
    assert!(said, "{:?}", again.warnings);
}

/// The control of the viewport entity headers' table is the writer's own,
/// one in each file: the one that groups of before mitcad#6406 keep as
/// stored, under its own type or as a proxy object, is not written beside
/// it, in its own version or another.
#[test]
fn a_kept_viewport_header_control_is_not_written_again() {
    let from = Version::R2000;
    for kind in ["VP_ENT_HDR_CONTROL", "ACAD_PROXY_OBJECT"] {
        let code = crate::objects::VP_ENT_HDR_CONTROL;
        let mut w = ObjectWriter::new(from, code, 0x50, false);
        w.data.bl(0).bl(0);
        w.h(4, 0);
        w.h(3, 0);
        let head = [(0, kind.to_string()), (5, "50".to_string())];
        let kept = head
            .into_iter()
            .chain(super::tests::stored_group(from, code, w))
            .map(|(code, value)| Pair {
                code,
                value,
                line: 0,
            });
        let mut pairs = drawing();
        // At the end of the objects.
        let at = pairs.len() - 2;
        assert_eq!(pairs[at].value, "ENDSEC");
        pairs.splice(at..at, kept);
        for v in VERSIONS {
            let written = write(&pairs, &options(v, from)).unwrap();
            assert_eq!(written.left_out, BTreeMap::new(), "{kind} {v}");
            assert_eq!(viewport_header_controls(&written.bytes), 1, "{kind} {v}");
            let again = convert(&written.bytes).unwrap();
            assert_eq!(again.failed, 0, "{kind} {v}: {:?}", again.warnings);
            assert_eq!(again.kept_raw, BTreeMap::new(), "{kind} {v}");
        }
    }
}
