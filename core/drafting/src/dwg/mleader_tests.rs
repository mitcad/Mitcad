// SPDX-License-Identifier: MIT
//! Multileaders in a `.dwg` written (mitcad#4877): an annotative
//! multileader with its style and its context data at 1:1 and 1:2 comes
//! back from R2007 with all of it; from R2010 on, whose layout of one is
//! not checked against another program's drawing, it is left out of the
//! `.dwg`, counted and said, and the drawing keeps it; in R2000 and R2004
//! the `.dxf` and the `.dwg` have it as the format's older equivalent, a
//! leader with its arrowhead and hook line and the multiline text it
//! points from, each naming the other.

use mitcad_dwg::Version;
use mitcad_dwg::from_dxf::VERSIONS;

use super::probe_file_tests::keep;
use super::{read, write};
use crate::dxf::WriteOptions;
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::kinds::MLeaderContent;
use crate::space::{Drafting, SpaceId};

/// The multileader's kinds: none kept as stored from a `.dwg`.
const KINDS: [&str; 3] = [
    "MULTILEADER",
    "MLEADERSTYLE",
    "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS",
];

/// A DXF file from `code|value|…` (newlines between groups ignored).
fn dxf(text: &str) -> Vec<u8> {
    let flat: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("|");
    let parts: Vec<&str> = flat.split('|').collect();
    assert_eq!(parts.len() % 2, 0, "groups come in pairs");
    let mut out = String::new();
    for pair in parts.chunks(2) {
        out.push_str(pair[0]);
        out.push('\n');
        out.push_str(pair[1]);
        out.push('\n');
    }
    out.into_bytes()
}

/// The context data of the multileader: the text `Note` and one leader of
/// one line (the same at either scale here: what matters is that it is
/// written whole).
const CONTEXT: &str = "
40|1|10|12|20|6|30|0|41|2.5|140|3|145|1|174|1|175|1|176|0|177|0
290|1|304|Note|11|0|21|0|31|1|340|11|12|12|22|7|32|0|13|1|23|0|33|0|42|0
43|0|44|0|45|1|170|1|90|-1056964608|171|1|172|5|91|-1056964608|141|1.5|92|0|291|0|292|0
173|0|293|0|142|0|143|0|294|0|295|0|296|0|110|0|120|0|130|0|111|1|121|0|131|0|112|0|122|1|132|0
297|0
302|LEADER{|290|1|291|1|10|10|20|6|30|0|11|1|21|0|31|0|90|0|40|2
304|LEADER_LINE{|10|0|20|0|30|0|10|4|20|3|30|0|91|0|305|}
303|}
";

/// An annotative multileader of the style `Callouts` at 1:1, its context
/// data under its extension dictionary; the scale list 1:1 and 1:2.
fn drawing() -> Drafting {
    let text = [
        "
0|SECTION|2|TABLES
0|TABLE|2|STYLE
0|STYLE|5|11|2|Standard|70|0|40|0|41|1|50|0|71|0|3|txt
0|ENDTAB
0|TABLE|2|DIMSTYLE
0|DIMSTYLE|105|13|2|Standard|70|0|41|3
0|ENDTAB
0|ENDSEC
0|SECTION|2|ENTITIES
0|MULTILEADER|5|A2|102|{ACAD_XDICTIONARY|360|21|102|}|8|0|100|AcDbMLeader|270|2
300|CONTEXT_DATA{",
        CONTEXT,
        "301|}
340|B1|90|0|170|1|91|-1056964608|341|0|171|-2|290|1|291|1|41|2|42|3|172|2|343|11
1001|AcadAnnotative|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|3|ACAD_MLEADERSTYLE|350|D|3|ACAD_SCALELIST|350|40
0|DICTIONARY|5|D|330|C|100|AcDbDictionary|3|Callouts|350|B1
0|MLEADERSTYLE|5|B1|330|D|100|AcDbMLeaderStyle|179|2|170|2|171|1|172|0|90|2|40|0|41|0
173|1|91|-1056964608|92|-2|290|1|42|1|291|1|43|2|3|Our callouts|341|0|44|3|300|
342|11|174|1|178|1|175|1|176|0|93|-1056964608|45|2.5|292|0|297|0|46|4|142|1|295|0
296|0|143|3.75|271|0|272|9|273|9
0|DICTIONARY|5|40|330|C|100|AcDbDictionary|3|A0|350|30|3|A1|350|31
0|DICTIONARY|5|21|330|A2|100|AcDbDictionary|3|AcDbContextDataManager|360|22
0|DICTIONARY|5|22|330|21|100|AcDbDictionary|3|ACDB_ANNOTATIONSCALES|360|23
0|DICTIONARY|5|23|330|22|100|AcDbDictionary|3|*A1|360|24
0|ACDB_MLEADEROBJECTCONTEXTDATA_CLASS|5|24|330|23|100|AcDbObjectContextData|70|4|290|1
100|AcDbAnnotScaleObjectContextData|340|30",
        CONTEXT,
        "
0|SCALE|5|30|330|40|100|AcDbScale|70|0|300|1:1|140|1|141|1|290|1
0|SCALE|5|31|330|40|100|AcDbScale|70|0|300|1:2|140|1|141|2|290|0
0|ENDSEC
0|EOF",
    ]
    .join("\n");
    let read = crate::dxf::read(&dxf(&text)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    let mut d = read.drafting;
    let scales = |d: &Drafting| {
        let m = d.model.get(Handle(0xA2)).expect("the multileader");
        m.common.annotative.as_ref().map_or(0, |a| a.scales.len())
    };
    assert_eq!(scales(&d), 1);
    let done = d
        .add_object_scales(&SpaceId::Model, &[Handle(0xA2)], &["1:2".to_string()])
        .unwrap();
    assert_eq!(done.changed, 1);
    assert_eq!(scales(&d), 2);
    d
}

/// The annotative multileader comes back from R2007: its text, style and
/// leader, both its scales each with its context data object (the one
/// made at 1:2 holding its text whole), nothing of it left out or kept as
/// stored.
#[test]
fn an_annotative_multileader_comes_back_from_r2007() {
    let d = drawing();
    let v = Version::R2007;
    let written = write(&d, &WriteOptions::default(), Some(v)).unwrap();
    keep("mleader-annotative", &d, v, &written.bytes);
    let back = read(&written.bytes).unwrap();
    assert_eq!(back.failed, 0, "{:?}", back.warnings);
    for kind in KINDS {
        let left = &written.left_out;
        assert!(!left.contains_key(kind), "{left:?}");
        assert!(!back.kept.contains_key(kind), "{kind} kept");
    }
    let e = &back.dxf.drafting;
    let m = e.model.get(Handle(0xA2)).expect("the multileader");
    let EntityKind::MLeader(ml) = &m.kind else {
        panic!("{:?}", m.kind);
    };
    assert_eq!(ml.style, Handle(0xB1));
    let styles = &e.tables.mleader_styles;
    assert!(styles.iter().any(|s| s.handle == Handle(0xB1)), "its style");
    match &ml.content {
        MLeaderContent::Text { text, .. } => assert_eq!(text, "Note"),
        other => panic!("{other:?}"),
    }
    assert_eq!(ml.leaders.len(), 1);
    let a = m.common.annotative.as_ref().expect("annotative");
    let names: Vec<&str> = a.scales.iter().map(|r| r.scale.name.as_str()).collect();
    assert_eq!(names, ["1:1", "1:2"]);
    for r in &a.scales {
        let o = e.objects.get(r.context).expect("its context data");
        assert_eq!(o.kind, "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS");
        assert!(
            o.groups.iter().any(|g| g.0 == 304 && g.1 == "Note"),
            "{}: {:?}",
            r.scale.name,
            o.groups
        );
    }
}

/// The annotative multileader is left out of the `.dwg` of R2010 on,
/// counted and said ([`mitcad_dwg::from_dxf::REFUSED`]), not as a leader
/// either, nor its context data; the file reads, the drawing keeps it.
/// R2000 and R2004 have it as its older form (the test after this one).
#[test]
fn an_annotative_multileader_is_left_out_of_the_dwg_from_r2010_on() {
    let d = drawing();
    let before = d.clone();
    for v in VERSIONS.into_iter().filter(|v| *v >= Version::R2010) {
        let written =
            write(&d, &WriteOptions::default(), Some(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(written.version, v);
        keep("mleader-annotative", &d, v, &written.bytes);
        assert_eq!(
            written.left_out.get("MULTILEADER"),
            Some(&1),
            "{v}: {:?}",
            written.left_out
        );
        let said = written
            .warnings
            .iter()
            .any(|w| w.contains(mitcad_dwg::from_dxf::REFUSED));
        assert!(said, "{v}: {:?}", written.warnings);
        let back = read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        for kind in KINDS {
            assert!(!back.kept.contains_key(kind), "{v}: {kind} kept");
        }
        no_multileader(&back.dxf.drafting, &format!("{v}"));
    }
    assert_eq!(d, before);
}

/// Neither the multileader nor its older form in a drawing read back.
fn no_multileader(e: &Drafting, v: &str) {
    assert!(e.model.get(Handle(0xA2)).is_none(), "{v}: a multileader");
    let found: Vec<_> = e
        .model
        .iter()
        .filter(|x| {
            matches!(&x.kind, EntityKind::MLeader(_) | EntityKind::Leader(_))
                || matches!(&x.kind, EntityKind::MText(t) if t.text == "Note")
        })
        .collect();
    assert!(found.is_empty(), "{v}: {found:?}");
    let contexts = e
        .objects
        .iter()
        .filter(|o| o.kind == "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS")
        .count();
    assert_eq!(contexts, 0, "{v}");
}

/// The multileader's older form in a drawing read back from R2000 or
/// R2004 (`v` names the version and the file): a multiline text `Note`
/// and a leader from the arrow through the line's point and the landing
/// to the hook line's end, with its arrowhead and hook line, the leader
/// naming the text and the text the leader; no multileader.
fn older_form(e: &Drafting, v: &str) {
    assert!(e.model.get(Handle(0xA2)).is_none(), "{v}: a multileader");
    let all: Vec<_> = e.model.iter().collect();
    let texts: Vec<_> = all
        .iter()
        .copied()
        .filter(|x| matches!(&x.kind, EntityKind::MText(t) if t.text == "Note"))
        .collect();
    assert_eq!(texts.len(), 1, "{v}: {all:?}");
    let text = texts[0];
    let leaders: Vec<_> = all
        .iter()
        .copied()
        .filter(|x| matches!(x.kind, EntityKind::Leader(_)))
        .collect();
    assert_eq!(leaders.len(), 1, "{v}: {all:?}");
    let EntityKind::Leader(l) = &leaders[0].kind else {
        unreachable!()
    };
    let points = [[0.0, 0.0], [4.0, 3.0], [10.0, 6.0], [12.0, 6.0]];
    assert_eq!(l.vertices, points, "{v}");
    assert!(l.arrow && l.hookline && !l.spline, "{v}: {l:?}");
    assert_eq!(l.annotation, Some(text.handle), "{v}: its text");
    let reactors = &text.common.attached.reactors;
    assert!(reactors.contains(&leaders[0].handle), "{v}: {reactors:?}");
    assert!(text.common.annotative.is_none(), "{v}");
}

/// In R2000 and R2004, which have no multileaders, the `.dxf` and the
/// `.dwg` have the multileader as its older equivalent, counted, nothing
/// of it left out: a leader with its arrowhead and hook line and the
/// multiline text it points from, each naming the other (the `.dwg` so
/// since DWG TrueView opened the `mleader-older-*` probes, mitcad#4877);
/// the drawing itself keeps its multileader.
#[test]
fn r2000_and_r2004_have_the_multileader_as_a_leader_with_its_text() {
    let d = drawing();
    let before = d.clone();
    for v in [Version::R2000, Version::R2004] {
        let written =
            write(&d, &WriteOptions::default(), Some(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("mleader", &d, v, &written.bytes);
        // Nothing of the multileader is left out. R2004's `.dxf` also
        // has the multileader style, which that version has no use for
        // and the `.dwg` leaves out, said, as the probed `mleader-older`
        // file of R2004 had it left out too.
        assert!(
            written.left_out.keys().all(|k| k == "MLEADERSTYLE"),
            "{v}: {:?}",
            written.left_out
        );
        assert!(
            !written
                .warnings
                .iter()
                .any(|w| w.contains(mitcad_dwg::from_dxf::REFUSED)),
            "{v}: {:?}",
            written.warnings
        );
        let back = read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        older_form(&back.dxf.drafting, &format!("{v} .dwg"));
        // The `.dxf` of the version.
        let version = crate::dxf::DxfVersion::of_code(v.id());
        let options = WriteOptions {
            version,
            ..WriteOptions::default()
        };
        let text = crate::dxf::write_bytes(&d, &options);
        let back = crate::dxf::read(&text).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert!(back.defects.is_empty(), "{v}: {:?}", back.defects);
        older_form(&back.drafting, &format!("{v} .dxf"));
        // The older form's groups written as a `.dwg` by `mitcad-dwg`
        // alone (the leader with the fields the specification gives after
        // its hook line from R2000): the leader and its text come back.
        // Kept as `mleader-older-*` for the strict reader's probe.
        let pairs = mitcad_dxf::tokenize(&text).unwrap_or_else(|e| panic!("{v}: {e}"));
        let older = mitcad_dwg::from_dxf::write(&pairs, &mitcad_dwg::from_dxf::Options::new(v))
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("mleader-older", &back.drafting, v, &older.bytes);
        let again = read(&older.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let e = &again.dxf.drafting;
        let leaders = e
            .model
            .iter()
            .filter(|x| matches!(x.kind, EntityKind::Leader(_)))
            .count();
        let texts = e
            .model
            .iter()
            .filter(|x| matches!(&x.kind, EntityKind::MText(t) if t.text == "Note"))
            .count();
        assert_eq!((leaders, texts), (1, 1), "{v}: the older form's .dwg");
        let (_, left) = crate::dxf::in_version(&d, v.id());
        assert_eq!(left.multileaders_as_leaders, 1, "{v}");
        assert!(left.entities.is_empty(), "{v}: {:?}", left.entities);
    }
    assert_eq!(d, before);
}
