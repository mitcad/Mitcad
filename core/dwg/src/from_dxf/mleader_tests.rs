// SPDX-License-Identifier: MIT
//! Multileaders, their styles and a multileader's annotative context data
//! written (mitcad#4877): a drawing with them, written in each version
//! from R2007 on and read back, has them, its context data object at its
//! own scale with the multileader's layout, and written again from what
//! was read the same groups once more; R2000 and R2004 leave the
//! multileader, its context data and its style out, counted. The format's
//! own drawing with annotative
//! multileaders (`MITCAD_DWG_SAMPLES`) comes back with every one of them.

use mitcad_dxf::Pair;

use super::*;
use crate::to_dxf::convert;

/// The kinds written here.
const KINDS: [&str; 3] = [
    "MULTILEADER",
    "MLEADERSTYLE",
    "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS",
];

/// Colors as DXF gives a multileader's: by block, a true color
/// (255, 128, 0) and the index 5.
pub(super) const BY_BLOCK: i64 = -1_056_964_608;
const ORANGE: i64 = -1_023_442_944;
const BLUE: i64 = -1_023_410_171;

/// A multileader's context data, without its markers: the text `Note` at
/// `at` and one leader of one line, at `scale`.
pub(super) fn context(scale: f64, at: [f64; 2]) -> String {
    let [x, y] = at;
    let b = BY_BLOCK;
    format!(
        "40|{scale}|10|{x}|20|{y}|30|0|41|2.5|140|3|145|1|174|1|175|1|176|0|177|0|\
         290|1|304|Note|11|0|21|0|31|1|340|11|12|{x}|22|{y}|32|0|13|1|23|0|33|0|\
         42|0|43|20|44|0|45|1|170|1|90|{b}|171|1|172|5|91|{b}|141|1.5|92|0|\
         291|0|292|0|173|0|293|0|142|0|143|0|294|0|295|0|296|0|\
         110|0|120|0|130|0|111|1|121|0|131|0|112|0|122|1|132|0|297|0|\
         302|LEADER{{|290|1|291|1|10|{x}|20|{y}|30|0|11|-1|21|0|31|0|90|0|40|2|\
         304|LEADER_LINE{{|10|0|20|0|30|0|10|8|20|{y}|30|0|91|0|\
         170|1|92|{b}|340|0|171|-2|40|0|341|0|93|0|305|}}|271|0|303|}}|\
         273|9|272|9|"
    )
}

/// The drawing: a multileader of the style `Notes` in the model space,
/// annotative at 1:2 (its context data object under its extension
/// dictionary), the style under the named object dictionary.
pub(super) fn drawing() -> Vec<Pair> {
    let b = BY_BLOCK;
    let tables = "0|SECTION|2|HEADER|9|$ACADVER|1|AC1021|9|$INSUNITS|70|4|0|ENDSEC|\
0|SECTION|2|TABLES|\
0|TABLE|2|LAYER|5|2|330|0|100|AcDbSymbolTable|70|1|\
0|LAYER|5|10|330|2|100|AcDbSymbolTableRecord|100|AcDbLayerTableRecord|2|0|70|0|62|7|6|Continuous|\
0|ENDTAB|\
0|TABLE|2|LTYPE|5|5|330|0|100|AcDbSymbolTable|70|3|\
0|LTYPE|5|13|330|5|100|AcDbSymbolTableRecord|100|AcDbLinetypeTableRecord|2|ByBlock|70|0|3||72|65|73|0|40|0.0|\
0|LTYPE|5|15|330|5|100|AcDbSymbolTableRecord|100|AcDbLinetypeTableRecord|2|ByLayer|70|0|3||72|65|73|0|40|0.0|\
0|LTYPE|5|14|330|5|100|AcDbSymbolTableRecord|100|AcDbLinetypeTableRecord|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0.0|\
0|ENDTAB|\
0|TABLE|2|STYLE|5|3|330|0|100|AcDbSymbolTable|70|1|\
0|STYLE|5|11|330|3|100|AcDbSymbolTableRecord|100|AcDbTextStyleTableRecord|2|Standard|70|0|40|0.0|41|1.0|50|0.0|71|0|42|2.5|3|txt|4||\
0|ENDTAB|\
0|TABLE|2|BLOCK_RECORD|5|1|330|0|100|AcDbSymbolTable|70|2|\
0|BLOCK_RECORD|5|18|330|1|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Model_Space|\
0|BLOCK_RECORD|5|19|330|1|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|\
0|ENDTAB|0|ENDSEC|\
0|SECTION|2|BLOCKS|\
0|BLOCK|5|20|330|18|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0|3|*Model_Space|1||\
0|ENDBLK|5|21|330|18|100|AcDbEntity|8|0|100|AcDbBlockEnd|\
0|BLOCK|5|22|330|19|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space|70|0|10|0|20|0|30|0|3|*Paper_Space|1||\
0|ENDBLK|5|23|330|19|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd|\
0|ENDSEC|";
    let mleader = format!(
        "0|SECTION|2|ENTITIES|\
         0|MULTILEADER|5|50|102|{{ACAD_XDICTIONARY|360|51|102|}}|330|18|\
         100|AcDbEntity|8|0|100|AcDbMLeader|270|2|300|CONTEXT_DATA{{|{}301|}}|\
         340|60|90|0|170|1|91|{b}|341|13|171|-2|290|1|291|1|41|0|342|0|42|4|172|2|\
         343|11|173|1|95|1|174|1|175|2|92|{b}|292|0|344|0|93|{b}|10|1|20|1|30|1|\
         43|0|176|0|293|0|294|0|178|0|179|1|45|1|271|0|273|9|272|9|295|0|\
         0|ENDSEC|",
        context(1.0, [12.0, 6.0])
    );
    let objects = format!(
        "0|SECTION|2|OBJECTS|\
         0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|\
         3|ACAD_MLEADERSTYLE|350|61|3|ACAD_SCALELIST|350|58|\
         0|DICTIONARY|5|61|330|C|100|AcDbDictionary|281|1|3|Notes|350|60|\
         0|MLEADERSTYLE|5|60|330|61|100|AcDbMLeaderStyle|179|2|170|2|171|1|172|0|\
         90|2|40|0|41|0|173|1|91|{b}|340|13|92|-2|290|1|42|2|291|1|43|8|\
         3|Notes of the fixture|341|0|44|3|300||342|11|174|1|178|1|175|1|176|0|\
         93|{ORANGE}|45|3.5|292|0|297|0|46|3|343|0|94|{BLUE}|47|1|49|1|140|1|\
         293|1|141|0|294|1|177|0|142|1|295|0|296|0|143|3.75|271|0|272|9|273|9|298|0|\
         0|DICTIONARY|5|58|330|C|100|AcDbDictionary|281|1|3|A0|350|5A|\
         0|SCALE|5|5A|330|58|100|AcDbScale|70|0|300|1:2|140|1|141|2|290|0|\
         0|DICTIONARY|5|51|330|50|100|AcDbDictionary|281|1|3|AcDbContextDataManager|350|52|\
         0|DICTIONARY|5|52|330|51|100|AcDbDictionary|281|1|3|ACDB_ANNOTATIONSCALES|350|55|\
         0|DICTIONARY|5|55|330|52|100|AcDbDictionary|281|1|3|*A1|350|56|\
         0|ACDB_MLEADEROBJECTCONTEXTDATA_CLASS|5|56|330|55|\
         100|AcDbObjectContextData|70|4|290|1|100|AcDbAnnotScaleObjectContextData|340|5A|\
         {}0|ENDSEC|0|EOF|",
        context(2.0, [24.0, 12.0])
    );
    let text = [tables, mleader.as_str(), objects.as_str()]
        .concat()
        .replace('|', "\n");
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
pub(super) fn records(pairs: &[Pair]) -> Vec<(&str, &[Pair])> {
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

/// A record of a kind by its handle (group 5).
pub(super) fn record<'a>(
    recs: &[(&'a str, &'a [Pair])],
    kind: &str,
    handle: &str,
) -> Option<&'a [Pair]> {
    recs.iter()
        .find(|(k, g)| {
            *k == kind
                && g.iter()
                    .find(|p| p.code == 5)
                    .is_some_and(|p| p.value == handle)
        })
        .map(|(_, g)| *g)
}

fn value(groups: &[Pair], code: i32) -> Option<&str> {
    groups
        .iter()
        .find(|p| p.code == code)
        .map(|p| p.value.as_str())
}

fn number(groups: &[Pair], code: i32) -> f64 {
    value(groups, code)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(f64::NAN)
}

/// The groups after a subclass's marker, to the end.
fn after<'a>(groups: &'a [Pair], marker: &str) -> &'a [Pair] {
    groups
        .iter()
        .position(|p| p.code == 100 && p.value == marker)
        .map_or(&[][..], |k| &groups[k + 1..])
}

/// A multileader's context data: the groups between its markers.
fn context_of(groups: &[Pair]) -> &[Pair] {
    let start = groups
        .iter()
        .position(|p| p.code == 300 && p.value == "CONTEXT_DATA{")
        .map_or(groups.len(), |k| k + 1);
    let end = groups[start..]
        .iter()
        .position(|p| p.code == 301 && p.value == "}")
        .map_or(groups.len(), |k| start + k);
    &groups[start..end]
}

fn codes(groups: &[Pair]) -> Vec<i32> {
    groups.iter().map(|p| p.code).collect()
}

/// The groups of two records the same: codes, and values to a part in
/// 10^9.
fn same(a: &[Pair], b: &[Pair]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.code == y.code
                && (x.value == y.value
                    || matches!(
                        (x.value.trim().parse::<f64>(), y.value.trim().parse::<f64>()),
                        (Ok(p), Ok(q)) if (p - q).abs() <= 1e-9 * p.abs().max(q.abs()).max(1.0)
                    ))
        })
}

/// Keeps a file as a layout's probe ([`super::probe_file_tests`]):
/// `layout-<name>-<version>.dwg`, though a drawing's file may leave the
/// layout out.
fn keep(name: &str, v: Version, bytes: &[u8]) {
    super::probe_file_tests::keep(&format!("layout-{name}"), v, bytes);
}

/// The multileader, its style and its context data object come back in
/// each version from R2007 on: the multileader's text and style, the
/// style's description and colors (by block, a true color, an index),
/// the object's scale, flags and context data at its scale in the
/// multileader's layout; written again from the groups read, the same
/// groups.
#[test]
fn multileaders_with_their_styles_and_context_data_come_back() {
    let pairs = drawing();
    for v in VERSIONS.into_iter().filter(|v| mleader::written_in(*v)) {
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("mleader", v, &written.bytes);
        for kind in KINDS {
            assert!(
                !written.left_out.contains_key(kind),
                "{v}: {:?} {:?}",
                written.left_out,
                written.warnings
            );
        }
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        assert_eq!(again.entities.get("MULTILEADER"), Some(&1), "{v}");
        for kind in KINDS {
            assert!(
                !again.kept_raw.contains_key(kind),
                "{v}: {kind} kept: {:?}",
                again.warnings
            );
        }
        let recs = records(&again.pairs);
        let m = record(&recs, "MULTILEADER", "50").unwrap_or_else(|| panic!("{v}: lost"));
        let own = after(m, "AcDbMLeader");
        let inner = context_of(own);
        assert_eq!(value(inner, 304), Some("Note"), "{v}");
        assert_eq!(number(inner, 40), 1.0, "{v}");
        assert_eq!(number(inner, 12), 12.0, "{v}");
        assert_eq!(
            own.iter().filter(|p| p.code == 302).count(),
            1,
            "{v}: one leader"
        );
        // Its own fields after its context data.
        let end = own
            .iter()
            .position(|p| p.code == 301 && p.value == "}")
            .unwrap_or_else(|| panic!("{v}: no end of its context data"));
        let top = &own[end + 1..];
        assert_eq!(value(top, 340), Some("60"), "{v}: its style");
        assert_eq!(value(top, 343), Some("11"), "{v}: its text style");
        // The style.
        let s = record(&recs, "MLEADERSTYLE", "60").unwrap_or_else(|| panic!("{v}: no style"));
        assert_eq!(value(s, 3), Some("Notes of the fixture"), "{v}");
        assert_eq!(number(s, 91), BY_BLOCK as f64, "{v}");
        assert_eq!(number(s, 93), ORANGE as f64, "{v}");
        assert_eq!(number(s, 94), BLUE as f64, "{v}");
        assert_eq!(number(s, 45), 3.5, "{v}");
        // A style and a multileader of R2007 marked as laid out in the new
        // format (a style's text angle type and always-left alignment
        // written), by their application's data (1070: 2), the application
        // made.
        for r in [s, m] {
            let marked = value(r, 1001) == Some(mleader::NEW_FORMAT_APP) && number(r, 1070) == 2.0;
            assert_eq!(marked, v == Version::R2007, "{v}: {r:?}");
        }
        if v == Version::R2007 {
            let app = recs
                .iter()
                .any(|(kind, g)| *kind == "APPID" && value(g, 2) == Some(mleader::NEW_FORMAT_APP));
            assert!(app, "{v}: no application of the new format");
        }
        // The context data object at 1:2.
        let o = record(&recs, "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS", "56")
            .unwrap_or_else(|| panic!("{v}: no context data"));
        let head = after(o, "AcDbObjectContextData");
        assert_eq!(number(head, 70), 4.0, "{v}");
        assert_eq!(number(head, 290), 1.0, "{v}");
        let scaled = after(o, "AcDbAnnotScaleObjectContextData");
        let scale = scaled.first().map(|p| (p.code, p.value.as_str()));
        assert_eq!(scale, Some((340, "5A")), "{v}");
        let theirs = &scaled[1..];
        assert_eq!(codes(theirs), codes(inner), "{v}: its layout");
        assert_eq!(number(theirs, 40), 2.0, "{v}");
        assert_eq!(number(theirs, 12), 24.0, "{v}");
        assert_eq!(value(theirs, 304), Some("Note"), "{v}");
        // Written again from the groups read: the same groups.
        let twice = write(&again.pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let back = convert(&twice.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        let recs2 = records(&back.pairs);
        for (kind, h) in [
            ("MULTILEADER", "50"),
            ("MLEADERSTYLE", "60"),
            ("ACDB_MLEADEROBJECTCONTEXTDATA_CLASS", "56"),
        ] {
            let a = record(&recs, kind, h).unwrap();
            let b = record(&recs2, kind, h).unwrap_or_else(|| panic!("{v}: {kind} lost"));
            assert!(same(a, b), "{v}: {kind}\n{a:?}\n{b:?}");
        }
    }
}

/// A multileader without scales of its own (mitcad#6406): no extension
/// dictionary and no context data object. Kept for a strict reader as
/// `4877/layout-mleader-alone-<version>`, beside the whole one
/// (`layout-mleader-…`), to tell which record a refusal is about.
#[test]
fn a_multileader_without_context_data_objects_comes_back() {
    let all = drawing();
    let mut pairs: Vec<Pair> = Vec::new();
    let mut k = 0;
    while k < all.len() {
        let end = all[k + 1..]
            .iter()
            .position(|p| p.code == 0)
            .map_or(all.len(), |p| k + 1 + p);
        let record = &all[k..end];
        k = end;
        let handle = value(record, 5).unwrap_or_default();
        if matches!(handle, "51" | "52" | "55" | "56") {
            continue;
        }
        let mut dictionary = false;
        for p in record {
            dictionary |= p.code == 102 && p.value == "{ACAD_XDICTIONARY";
            if !dictionary {
                pairs.push(Pair {
                    code: p.code,
                    value: p.value.clone(),
                    line: 0,
                });
            }
            dictionary &= p.code != 102 || p.value != "}";
        }
    }
    for v in VERSIONS.into_iter().filter(|v| mleader::written_in(*v)) {
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("mleader-alone", v, &written.bytes);
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let recs = records(&again.pairs);
        let m = record(&recs, "MULTILEADER", "50").unwrap_or_else(|| panic!("{v}: lost"));
        assert!(!m.iter().any(|p| p.value == "{ACAD_XDICTIONARY"), "{v}");
        let inner = context_of(after(m, "AcDbMLeader"));
        assert_eq!(value(inner, 304), Some("Note"), "{v}");
        assert_eq!(again.kept_raw.get("MULTILEADER"), None, "{v}");
    }
}

/// A file of R2000 or R2004 has no multileaders: the multileader, its
/// context data and its style are left out, each counted (the drafting
/// crate's writer gives such a file leaders instead,
/// [`mleader::BEFORE_R2007`]), and the file reads.
#[test]
fn r2000_and_r2004_leave_multileaders_and_their_styles_out() {
    let pairs = drawing();
    for v in [Version::R2000, Version::R2004] {
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("mleader-groups", v, &written.bytes);
        for kind in KINDS {
            assert_eq!(
                written.left_out.get(kind),
                Some(&1),
                "{v}: {:?}",
                written.left_out
            );
        }
        assert!(
            written
                .warnings
                .iter()
                .any(|w| w.contains(mleader::BEFORE_R2007)),
            "{v}: {:?}",
            written.warnings
        );
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        assert_eq!(again.entities.get("MULTILEADER"), None, "{v}");
        assert!(!again.kept_raw.contains_key("MLEADERSTYLE"), "{v}");
        let recs = records(&again.pairs);
        assert!(record(&recs, "MLEADERSTYLE", "60").is_none(), "{v}");
    }
}

/// The groups with only those entities of the spaces whose kind is
/// `wanted`, each with what follows it.
fn with_entities(pairs: &[Pair], wanted: impl Fn(&str) -> bool) -> Vec<Pair> {
    let mut out: Vec<Pair> = Vec::new();
    let mut entities = false;
    let mut takes = true;
    for (k, p) in pairs.iter().enumerate() {
        if p.code == 0 {
            let kind = p.value.as_str();
            if kind == "SECTION" {
                entities = pairs.get(k + 1).is_some_and(|n| n.value == "ENTITIES");
            }
            takes = match kind {
                _ if !entities => true,
                "SECTION" | "ENDSEC" => true,
                "VERTEX" | "ATTRIB" | "SEQEND" => takes,
                kind => wanted(kind),
            };
        }
        if takes {
            out.push(Pair {
                code: p.code,
                value: p.value.clone(),
                line: p.line,
            });
        }
    }
    out
}

/// The format's own drawing with annotative multileaders
/// (`mitcad_testfiles/dwg/samples/a` in `MITCAD_DWG_SAMPLES`): its
/// multileaders, their styles and context data read, written in each
/// version from R2007 on, and read back the same in number, none kept as
/// stored. The drawing has no context data objects of its own (its
/// multileaders hold their one scale's data themselves): their number,
/// none, is compared. Skipped when the variable is unset (the ctest
/// `core.dwg-samples` runs it); the files written are kept as probes. A
/// strict reader opened those of R2007 and R2010 and refused R2013's and
/// R2018's, though the small drawings with multileaders of these versions
/// opened (mitcad#6601): to tell whether the refusal is about the
/// multileaders, the drawing is kept without them too (`annotation-none`),
/// and with no other entity in its model space
/// (`annotation-only-multileaders`).
#[test]
#[ignore = "needs the sample drawings of MITCAD_DWG_SAMPLES"]
fn the_sample_s_multileaders_come_back() {
    let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") else {
        eprintln!("MITCAD_DWG_SAMPLES is not set: the sample drawings are skipped");
        return;
    };
    let path = std::path::PathBuf::from(root)
        .join("a")
        .join("architectural_-_annotation_scaling_and_multileaders.dwg");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let first = convert(&file).unwrap();
    let count =
        |pairs: &[Pair], kind: &str| records(pairs).iter().filter(|(k, _)| *k == kind).count();
    for kind in KINDS {
        assert!(
            !first.kept_raw.contains_key(kind),
            "{kind} kept: {:?}",
            first.warnings
        );
        assert!(
            count(&first.pairs, kind) > 0 || kind == "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS",
            "no {kind}"
        );
    }
    for v in VERSIONS.into_iter().filter(|v| mleader::written_in(*v)) {
        let options = Options {
            version: v,
            kept_version: Some(first.version),
            time: Some(1_800_000_000.0),
        };
        let written = write(&first.pairs, &options).unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("annotation-multileaders", v, &written.bytes);
        for (name, multileaders) in [
            ("annotation-none", false),
            ("annotation-only-multileaders", true),
        ] {
            let some = with_entities(&first.pairs, |kind| (kind == "MULTILEADER") == multileaders);
            let some = write(&some, &options).unwrap_or_else(|e| panic!("{v}: {e}"));
            keep(name, v, &some.bytes);
            let back = convert(&some.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
            assert_eq!(back.failed, 0, "{v}: {name}: {:?}", back.warnings);
        }
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        for kind in KINDS {
            assert_eq!(
                count(&again.pairs, kind),
                count(&first.pairs, kind),
                "{v}: {kind} {:?}",
                written.warnings
            );
            assert!(!again.kept_raw.contains_key(kind), "{v}: {kind} kept");
        }
    }
}
