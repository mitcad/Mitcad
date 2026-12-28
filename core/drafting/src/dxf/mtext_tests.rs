// SPDX-License-Identifier: MIT
//! Multiline texts' line spacing styles, background masks and columns
//! read and written (mitcad#5222): read from a file's own groups, R2018's
//! embedded object and R2007 to R2013's extended data; written in each
//! version's form and read back the same, as a text per column in R2000
//! and R2004 and without the mask in R2000, both counted in the notes.
//! With `MITCAD_DXF_PROBE_DIR` set, each file written is kept there
//! (`5222/<version>/`, each named in a manifest of its own) for a strict
//! reader's probe; its drawing also holds center, right and decimal tab
//! stops, a diagonal and a tolerance stack, the last's caret written in
//! DXF's caret notation (mitcad#5312).
//!
//! R2007 to R2013's linked column texts (mitcad#5249): a file's further
//! columns kept as `MTEXT`s of their own are read into the first text,
//! and a text filling more than one column is written so; a `.dwg` keeps
//! each version's form, or says what it wrote otherwise. Probe files of
//! these go to `5249/<version>/`, with manifests of their own in
//! `5249/`. An R2018 `.dwg` keeps the columns in the text's own fields
//! (mitcad#5254); its probe file also goes to `5254/r2018/`, with its
//! manifest in `5254/`.

use std::path::PathBuf;

use mitcad_dwg::from_dxf::VERSIONS;

use super::tests::dxf;
use super::{DxfVersion, WriteOptions, in_version, read, write_bytes};
use crate::entity::{Color, Entity, EntityKind, Line, MText};
use crate::space::{Drafting, SpaceId};
use crate::text::frame::{ColumnKind, Columns, Mask, SpacingStyle};
use crate::text::rich::to_rich;

fn options(v: DxfVersion) -> WriteOptions {
    WriteOptions {
        version: Some(v),
        ..WriteOptions::default()
    }
}

/// What the probe drawing holds, for its manifest.
const PROBE_HOLDS: &str = "a masked text in two static columns with a numbered list, a bar \
     stack and exact spacing; a text in dynamic columns of their own heights; a text with \
     center, right and decimal tab stops, a diagonal and a tolerance stack";

/// Keeps a file written for a strict reader's probe, when asked, named in
/// a manifest of its own (`5222/manifest-<name>-<version>.tsv`: file,
/// version and what it holds, mitcad#5193's form), so that each test's
/// files are probed whichever tests ran (mitcad#5312).
fn probe(bytes: &[u8], name: &str, v: DxfVersion) {
    probe_in("5222", bytes, &format!("{name}.dxf"), PROBE_HOLDS, v);
}

/// What [`LINKED_R2010`] holds, for its probe files' manifest.
const LINKED_HOLDS: &str = "a text in three static columns, its second and third kept as \
     linked texts";

/// What the probe drawing's `.dwg` holds: its texts in the version's own
/// form (linked column texts in R2007 to R2013, the text's own fields in
/// R2018 (mitcad#5254), a text per column in R2000 and R2004).
const DWG_HOLDS: &str = "a masked text in two static columns with a numbered list, a bar \
     stack and exact spacing; a text in dynamic columns of their own heights; a text with \
     center, right and decimal tab stops, a diagonal and a tolerance stack; columns in the \
     version's own form";

/// Keeps a file written for a strict reader's probe under a ticket's
/// folder, when asked (`file` with its extension), named in a manifest of
/// its own (`<ticket>/manifest-<name>-<version>.tsv`: a `.dxf` by its
/// name without the extension, another file with `-<extension>`).
fn probe_in(ticket: &str, bytes: &[u8], file: &str, holds: &str, v: DxfVersion) {
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let root = PathBuf::from(dir).join(ticket);
        let version = v.name();
        let dir = root.join(version);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), bytes).unwrap();
        let name = match file.strip_suffix(".dxf") {
            Some(stem) => stem.to_string(),
            None => file.replace('.', "-"),
        };
        std::fs::write(
            root.join(format!("manifest-{name}-{version}.tsv")),
            format!("file\tversion\tholds\n{version}/{file}\t{version}\t{holds}\n"),
        )
        .unwrap();
    }
}

/// The probe drawing's third text (mitcad#5312): center, right and
/// decimal tab stops, a diagonal and a tolerance stack.
const TABS_AND_STACKS: &str = "{\\pxtc4,r10,d16;^ICenter^IRight^I12.5}\\P\\S1#2; and \\S+0.1^-0.1;";

/// The same as a file holds it: the tolerance stack's caret written `^ `
/// in DXF's caret notation, the tabs' `^I` as they are.
const TABS_AND_STACKS_WRITTEN: &str =
    "{\\pxtc4,r10,d16;^ICenter^IRight^I12.5}\\P\\S1#2; and \\S+0.1^ -0.1;";

/// A text as written and read back: a bare caret as the caret notation
/// writes it.
fn as_written(e: &Entity) -> MText {
    let mut m = mtext_of(e).clone();
    if m.text == TABS_AND_STACKS {
        m.text = TABS_AND_STACKS_WRITTEN.to_string();
    }
    m
}

fn mtexts(d: &Drafting) -> Vec<Entity> {
    d.model
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::MText(_)))
        .map(|e| (**e).clone())
        .collect()
}

fn mtext_of(e: &Entity) -> &MText {
    match &e.kind {
        EntityKind::MText(m) => m,
        _ => panic!("no multiline text"),
    }
}

const HEADER_2018: &str = "0|SECTION|2|HEADER|9|$ACADVER|1|AC1032|9|$INSUNITS|70|4|0|ENDSEC";

/// An R2018 file's text: its spacing style and factor, defined height and
/// mask among its own groups, its columns in the embedded object (whose
/// 10, 40, 44, 45 and 46 are not the text's).
#[test]
fn an_r2018_text_s_embedded_columns_are_read() {
    let file = format!(
        "{HEADER_2018}
        0|SECTION|2|ENTITIES
        0|MTEXT|5|40|8|0|100|AcDbEntity|100|AcDbMText|10|1|20|2|30|0|40|2.5|41|10|46|30
        71|1|72|5|1|One\\NTwo|7|Standard|73|2|44|1.5|90|1|63|1|45|1.25|441|0
        101|Embedded Object|70|1|10|1|20|0|30|0|11|1|21|2|31|0|40|10|41|30|42|22|43|30
        71|2|72|2|44|10|45|2|73|0|74|0|46|20|46|25
        0|ENDSEC|0|EOF"
    );
    let read = read(&dxf(&file)).unwrap();
    let texts = mtexts(&read.drafting);
    let m = mtext_of(&texts[0]);
    assert_eq!(m.at, [1.0, 2.0]);
    assert_eq!(m.height, 2.5);
    assert_eq!(m.width, 10.0);
    assert_eq!(m.rotation, 0.0);
    assert_eq!(m.text, "One\\NTwo");
    assert_eq!(m.spacing_style, SpacingStyle::Exactly);
    assert_eq!(m.line_spacing, 1.5);
    assert_eq!(m.defined_height, 30.0);
    assert_eq!(
        m.mask.as_deref(),
        Some(&Mask {
            color: Some(Color::Index(1)),
            offset: 1.25,
            frame: false,
        })
    );
    assert_eq!(
        m.columns.as_deref(),
        Some(&Columns {
            kind: ColumnKind::Dynamic,
            count: 2,
            width: 10.0,
            gutter: 2.0,
            auto_height: false,
            reversed: false,
            heights: vec![20.0, 25.0],
        })
    );
}

/// An R2010 file's columns and defined height in the extended data of
/// the application `ACAD`: read into the text's fields and not kept as
/// the application's data (they are written from the fields); a mask of
/// the drawing's background.
#[test]
fn an_r2010_text_s_extended_data_columns_are_read() {
    let file = "0|SECTION|2|HEADER|9|$ACADVER|1|AC1024|0|ENDSEC
        0|SECTION|2|ENTITIES
        0|MTEXT|5|41|8|0|100|AcDbEntity|100|AcDbMText|10|0|20|0|30|0|40|2.5|41|10
        71|1|72|5|1|a\\Pb|7|Standard|90|3|63|256|45|1.5
        1001|ACAD|1000|ACAD_MTEXT_COLUMN_INFO_BEGIN
        1070|75|1070|1|1070|79|1070|0|1070|76|1070|2|1070|78|1070|0
        1070|48|1040|10|1070|49|1040|2|1000|ACAD_MTEXT_COLUMN_INFO_END
        1000|ACAD_MTEXT_DEFINED_HEIGHT_BEGIN|1070|46|1040|30
        1000|ACAD_MTEXT_DEFINED_HEIGHT_END
        0|ENDSEC|0|EOF";
    let read = read(&dxf(file)).unwrap();
    let texts = mtexts(&read.drafting);
    let m = mtext_of(&texts[0]);
    let c = m.columns.as_deref().unwrap();
    assert_eq!(
        (c.kind, c.count, c.width, c.gutter),
        (ColumnKind::Static, 2, 10.0, 2.0)
    );
    assert_eq!(m.defined_height, 30.0);
    assert_eq!(m.mask.as_deref(), Some(&Mask::default()));
    assert!(texts[0].common.attached.xdata.is_empty());
}

/// A drawing with a line under a masked text in two static columns,
/// exactly spaced, a text with dynamic columns of their own heights and
/// a text with center, right and decimal tab stops, a diagonal and a
/// tolerance stack.
fn drawing() -> Drafting {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    let common = d.new_common();
    d.add(
        &SpaceId::Model,
        common.clone(),
        EntityKind::Line(Line {
            start: [0.0, 45.0],
            end: [40.0, 45.0],
        }),
    )
    .unwrap();
    d.add(
        &SpaceId::Model,
        common.clone(),
        EntityKind::MText(MText {
            at: [5.0, 50.0],
            height: 2.5,
            width: 20.0,
            style,
            text: "{\\pxi-3,l3,t3;1.^IOne\\P2.^ITwo}\\P\\S1/2;\\PFour".to_string(),
            line_spacing: 1.25,
            spacing_style: SpacingStyle::Exactly,
            mask: Some(Box::new(Mask {
                color: Some(Color::Index(2)),
                offset: 1.5,
                frame: false,
            })),
            columns: Some(Box::new(Columns {
                kind: ColumnKind::Static,
                count: 2,
                width: 20.0,
                gutter: 2.0,
                auto_height: false,
                reversed: false,
                heights: Vec::new(),
            })),
            ..MText::default()
        }),
    )
    .unwrap();
    d.add(
        &SpaceId::Model,
        common.clone(),
        EntityKind::MText(MText {
            at: [60.0, 50.0],
            height: 2.5,
            width: 15.0,
            style,
            text: "a\\Pb\\Nc".to_string(),
            defined_height: 40.0,
            mask: Some(Box::new(Mask::default())),
            columns: Some(Box::new(Columns {
                kind: ColumnKind::Dynamic,
                count: 2,
                width: 15.0,
                gutter: 3.0,
                auto_height: false,
                reversed: false,
                heights: vec![8.0, 12.0],
            })),
            ..MText::default()
        }),
    )
    .unwrap();
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::MText(MText {
            at: [5.0, 20.0],
            height: 2.5,
            width: 60.0,
            style,
            text: TABS_AND_STACKS.to_string(),
            ..MText::default()
        }),
    )
    .unwrap();
    d
}

/// The third text's codes: the three kinds of tab stop and both stacks,
/// as typed and as a file holds them.
#[test]
fn the_probe_drawing_has_tab_stops_and_stacks_of_each_kind() {
    use crate::text::codes::{StackKind, TabKind, parse_mtext};
    for text in [TABS_AND_STACKS, TABS_AND_STACKS_WRITTEN] {
        let ps = parse_mtext(text);
        let kinds: Vec<TabKind> = ps[0].props.tabs.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            [TabKind::Center, TabKind::Right, TabKind::Decimal],
            "{text}"
        );
        let stacks: Vec<_> = ps[1].spans.iter().filter_map(|s| s.stack.clone()).collect();
        assert_eq!(stacks.len(), 2, "{text}");
        assert_eq!(stacks[0].kind, StackKind::Diagonal);
        assert_eq!(stacks[1].kind, StackKind::Tolerance);
        assert_eq!(
            (stacks[1].top.as_str(), stacks[1].bottom.as_str()),
            ("+0.1", "-0.1")
        );
    }
}

/// DXF's caret notation (mitcad#5312): a caret before a letter of the
/// notation or a space is written as it is, a bare one (a tolerance
/// stack's divider, one at the end) with a space after it; a long text's
/// pieces never end in a caret.
#[test]
fn a_bare_caret_is_written_in_the_caret_notation() {
    use super::write::{caret_safe, chunks};
    assert_eq!(caret_safe("1.^IOne^J^ x"), "1.^IOne^J^ x");
    assert!(matches!(caret_safe("plain"), std::borrow::Cow::Borrowed(_)));
    assert_eq!(caret_safe("\\S+0.1^-0.1;"), "\\S+0.1^ -0.1;");
    assert_eq!(caret_safe("a^b^1^é^"), "a^ b^ 1^ é^ ");
    let long = format!("{}^I{}", "x".repeat(249), "y".repeat(10));
    let pieces = chunks(&long);
    assert!(pieces.iter().all(|p| !p.ends_with('^')), "{pieces:?}");
    assert_eq!(pieces.concat(), long);
}

/// The texts of the test drawing as they come back where a text's
/// columns are linked texts (R2007 to R2013, mitcad#5249), as written
/// ([`as_written`]): the first, in two static columns of two paragraphs
/// each, with a column break before its third paragraph (where its second
/// column starts); the second, which breaks its columns itself, and the
/// third, without columns, as they were.
fn as_linked(e: &Entity, first: bool) -> MText {
    let m = as_written(e);
    let mut paragraphs = to_rich(&m.text);
    if first {
        paragraphs[2].column_break = true;
    }
    MText {
        text: crate::text::rich::from_rich(&paragraphs),
        ..m
    }
}

/// Two texts alike: their paragraphs, and all their other fields.
fn assert_alike(a: &MText, b: &MText, what: &str) {
    assert_eq!(to_rich(&a.text), to_rich(&b.text), "{what}");
    let plain = |m: &MText| MText {
        text: String::new(),
        ..m.clone()
    };
    assert_eq!(plain(a), plain(b), "{what}");
}

/// The lines of a DXF file's text that start an `MTEXT`.
fn mtext_records(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|l| l.trim() == "MTEXT")
        .count()
}

/// From R2007 on, the texts come back as they were: columns in the
/// extended data (R2007 to R2013, a text filling two columns with a
/// linked text for its second, mitcad#5249) or the embedded object
/// (R2018), the mask, the spacing style; nothing is counted as left out.
#[test]
fn texts_come_back_from_r2007_on() {
    let d = drawing();
    let before = mtexts(&d);
    for v in [
        DxfVersion::R2007,
        DxfVersion::R2010,
        DxfVersion::R2013,
        DxfVersion::R2018,
    ] {
        let bytes = write_bytes(&d, &options(v));
        probe(&bytes, "mtext-rich", v);
        let back = read(&bytes).unwrap_or_else(|e| panic!("{e}"));
        let after = mtexts(&back.drafting);
        assert_eq!(after.len(), 3, "{}", v.name());
        let linked = v != DxfVersion::R2018;
        // Two texts in two columns each: a linked text each.
        assert_eq!(
            mtext_records(&bytes),
            if linked { 5 } else { 3 },
            "{}",
            v.name()
        );
        for (k, (a, b)) in before.iter().zip(&after).enumerate() {
            assert_eq!(a.handle, b.handle, "{}", v.name());
            if linked {
                assert_alike(&as_linked(a, k == 0), mtext_of(b), v.name());
            } else {
                assert_eq!(&as_written(a), mtext_of(b), "{}", v.name());
            }
            assert!(b.common.attached.xdata.is_empty(), "{}", v.name());
        }
        let (_, left) = in_version(&d, v.code());
        assert!(left.is_empty(), "{}", v.name());
        let text = String::from_utf8_lossy(&bytes);
        assert_eq!(
            text.contains("Embedded Object"),
            v == DxfVersion::R2018,
            "{}",
            v.name()
        );
        assert_eq!(
            text.contains("ACAD_MTEXT_COLUMN_INFO_BEGIN"),
            v != DxfVersion::R2018,
            "{}",
            v.name()
        );
        assert_eq!(
            text.contains("ACAD_MTEXT_COLUMNS_BEGIN"),
            linked,
            "{}",
            v.name()
        );
    }
}

/// R2000 and R2004 have no columns: a text per column, each of the
/// column's width at its top with its paragraphs, the first keeping the
/// text's handle; R2000 has no mask either. Both are counted.
#[test]
fn texts_with_columns_are_a_text_per_column_before_r2007() {
    let d = drawing();
    for v in [DxfVersion::R2000, DxfVersion::R2004] {
        let bytes = write_bytes(&d, &options(v));
        probe(&bytes, "mtext-rich", v);
        let back = read(&bytes).unwrap_or_else(|e| panic!("{e}"));
        let after = mtexts(&back.drafting);
        assert_eq!(after.len(), 5, "{}", v.name());
        let original = mtexts(&d)[0].handle;
        let first = mtext_of(after.iter().find(|e| e.handle == original).unwrap());
        let second = after
            .iter()
            .map(mtext_of)
            .find(|m| m.at == [27.0, 50.0])
            .expect("the second column's text");
        assert!(first.columns.is_none() && second.columns.is_none());
        assert_eq!(first.width, 20.0);
        assert_eq!(first.at, [5.0, 50.0]);
        assert_eq!(first.mask.is_some(), v == DxfVersion::R2004);
        // The text without columns as it was, its caret in the notation.
        let tabs = mtexts(&d)[2].handle;
        let third = mtext_of(after.iter().find(|e| e.handle == tabs).unwrap());
        assert_eq!(third.text, TABS_AND_STACKS_WRITTEN, "{}", v.name());
        // The second paragraph holds its list's properties of its own.
        assert!(
            first.text.starts_with("{\\pxi-3,l3,t3;1.^IOne}"),
            "{}",
            first.text
        );
        let (_, left) = in_version(&d, v.code());
        assert_eq!(left.column_texts, 2, "{}", v.name());
        assert_eq!(left.masks, usize::from(v == DxfVersion::R2000) * 2);
        assert!(
            left.notes(v.code())
                .iter()
                .any(|n| n.contains("a text per column"))
        );
    }
}

/// A `.dwg` of R2018 written from the DXF groups takes the text's own
/// groups, and its columns from the embedded object as the object's own
/// fields after its background (mitcad#5254), which the DWG read gives
/// back as the embedded object: the texts come back unturned at their
/// places, each one text, their spacing, mask, defined height and columns
/// kept (static, dynamic of their own heights, and none for the third,
/// whose bit is clear), with no note.
#[test]
fn a_dwg_takes_the_text_s_own_groups() {
    let d = drawing();
    let written = crate::dwg::write(
        &d,
        &WriteOptions::default(),
        Some(mitcad_dwg::Version::R2018),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(written.notes.is_empty(), "{:?}", written.notes);
    let back = crate::dwg::read(&written.bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.failed, 0, "{:?}", back.warnings);
    let after = mtexts(&back.dxf.drafting);
    // Each text one text: the two in columns and the third.
    assert_eq!(after.len(), 3);
    for a in mtexts(&d) {
        let b = after
            .iter()
            .find(|b| b.handle == a.handle)
            .expect("the text by its handle");
        let (a, b) = (as_written(&a), mtext_of(b));
        assert_eq!(to_rich(&b.text), to_rich(&a.text), "{}", a.text);
        assert_eq!((b.at, b.rotation, b.height), (a.at, 0.0, a.height));
        assert_eq!(
            (b.spacing_style, b.line_spacing),
            (a.spacing_style, a.line_spacing)
        );
        assert_eq!(b.mask, a.mask);
        assert_eq!(
            (b.width, b.defined_height, &b.columns),
            (a.width, a.defined_height, &a.columns),
            "{}",
            a.text
        );
    }
}

/// An R2010 file whose text keeps its second and third columns as
/// linked texts (mitcad#5249): the first text's `ACAD_MTEXT_COLUMNS`
/// block lists them (the count of all three columns, then the two
/// handles; one of them comes before the text in the file).
const LINKED_R2010: &str = "0|SECTION|2|HEADER|9|$ACADVER|1|AC1024|9|$INSUNITS|70|4|0|ENDSEC
    0|SECTION|2|ENTITIES
    0|MTEXT|5|44|8|0|100|AcDbEntity|100|AcDbMText|10|49|20|50|30|0|40|2.5|41|20|46|30
    71|1|72|5|1|Three|7|Standard
    0|MTEXT|5|41|8|0|100|AcDbEntity|100|AcDbMText|10|5|20|50|30|0|40|2.5|41|20|46|30
    71|1|72|5|1|One|7|Standard
    1001|ACAD|1000|ACAD_MTEXT_COLUMN_INFO_BEGIN
    1070|75|1070|1|1070|79|1070|0|1070|76|1070|3|1070|78|1070|0
    1070|48|1040|20|1070|49|1040|2|1000|ACAD_MTEXT_COLUMN_INFO_END
    1000|ACAD_MTEXT_COLUMNS_BEGIN|1070|47|1070|3|1005|43|1005|44
    1000|ACAD_MTEXT_COLUMNS_END
    1000|ACAD_MTEXT_DEFINED_HEIGHT_BEGIN|1070|46|1040|30
    1000|ACAD_MTEXT_DEFINED_HEIGHT_END
    0|MTEXT|5|43|8|0|100|AcDbEntity|100|AcDbMText|10|27|20|50|30|0|40|2.5|41|20|46|30
    71|1|72|5|1|Two|7|Standard
    0|LINE|5|45|8|0|100|AcDbEntity|100|AcDbLine|10|0|20|0|30|0|11|10|21|0|31|0
    0|ENDSEC|0|EOF";

/// The one text [`LINKED_R2010`] holds: its three columns' texts with a
/// column break before each further one, in three static columns.
fn assert_linked_text(d: &Drafting, what: &str) {
    let texts = mtexts(d);
    assert_eq!(texts.len(), 1, "{what}");
    let m = mtext_of(&texts[0]);
    assert_eq!(m.text, "One\\NTwo\\NThree", "{what}");
    assert_eq!(m.at, [5.0, 50.0], "{what}");
    assert_eq!(m.defined_height, 30.0, "{what}");
    assert_eq!(
        m.columns.as_deref(),
        Some(&Columns {
            kind: ColumnKind::Static,
            count: 3,
            width: 20.0,
            gutter: 2.0,
            auto_height: false,
            reversed: false,
            heights: Vec::new(),
        }),
        "{what}"
    );
    assert!(texts[0].common.attached.xdata.is_empty(), "{what}");
    assert_eq!(d.model.iter().count(), 2, "{what}: the text and the line");
}

/// R2007 to R2013's linked column texts are read into their first
/// text, not as texts of their own, and written back so: the text with
/// its first column, a linked text per further column after it, which
/// its extended data lists; read again, the same one text.
#[test]
fn an_r2010_text_s_linked_columns_are_read_and_written_back() {
    let first = read(&dxf(LINKED_R2010)).unwrap_or_else(|e| panic!("{e}"));
    assert_linked_text(&first.drafting, "read");
    assert_eq!(texts_handle(&first.drafting), 0x41);
    for v in [DxfVersion::R2010, DxfVersion::R2013] {
        let bytes = write_bytes(&first.drafting, &options(v));
        probe_in("5249", &bytes, "mtext-linked.dxf", LINKED_HOLDS, v);
        assert_eq!(mtext_records(&bytes), 3, "{}", v.name());
        let text = String::from_utf8_lossy(&bytes);
        for column in ["One", "Two", "Three"] {
            assert!(text.contains(&format!("  1\n{column}\n")), "{}", v.name());
        }
        assert!(text.contains("ACAD_MTEXT_COLUMNS_BEGIN"), "{}", v.name());
        let back = read(&bytes).unwrap_or_else(|e| panic!("{e}"));
        assert_linked_text(&back.drafting, v.name());
        assert_eq!(texts_handle(&back.drafting), 0x41, "{}", v.name());
        let (_, left) = in_version(&first.drafting, v.code());
        assert!(left.is_empty(), "{}", v.name());
    }
}

/// The handle of a drawing's first multiline text.
fn texts_handle(d: &Drafting) -> u64 {
    mtexts(d)[0].handle.0
}

/// A linked column a text that does not read does not take: the text is
/// kept as the file has it and its linked columns are texts of their own,
/// in its list's order.
#[test]
fn linked_columns_of_a_text_that_does_not_read_stay_texts() {
    let file = LINKED_R2010.replace(
        "0|MTEXT|5|41|8|0|100|AcDbEntity|100|AcDbMText|10|5|20|50|30|0|40|2.5",
        "0|MTEXT|5|41|8|0|100|AcDbEntity|100|AcDbMText|10|5|20|50|30|0|40|-1",
    );
    let read = read(&dxf(&file)).unwrap_or_else(|e| panic!("{e}"));
    let texts: Vec<String> = mtexts(&read.drafting)
        .iter()
        .map(|e| mtext_of(e).text.clone())
        .collect();
    assert_eq!(texts, ["Two", "Three"]);
    assert_eq!(read.defects.len(), 1, "{:?}", read.defects);
}

/// A `.dwg` keeps each version's form of a multiline text's spacing,
/// mask, defined height and columns (mitcad#5249): R2007 to R2013 the
/// text with its linked column texts, which come back as one text; R2018
/// the text in columns, its columns the object's own fields (mitcad#5254),
/// no note either; R2000 and R2004 a text per column, R2000 without the
/// mask, each said in the notes. The R2018 file is kept for the probe
/// under `5254/` too.
#[test]
fn a_dwg_keeps_each_version_s_form_of_the_texts() {
    let d = drawing();
    let before = mtexts(&d);
    for v in VERSIONS {
        let written = crate::dwg::write(&d, &WriteOptions::default(), Some(v))
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        if let Some(form) = DxfVersion::of_code(v.id()) {
            probe_in("5249", &written.bytes, "mtext-rich.dwg", DWG_HOLDS, form);
            if v == mitcad_dwg::Version::R2018 {
                probe_in("5254", &written.bytes, "mtext-rich.dwg", DWG_HOLDS, form);
            }
        }
        let back = crate::dwg::read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        let after = mtexts(&back.dxf.drafting);
        let linked = v >= mitcad_dwg::Version::R2007 && v < mitcad_dwg::Version::R2018;
        // R2018: the text in columns, its columns the object's own fields
        // (mitcad#5254).
        let embedded = v >= mitcad_dwg::Version::R2018;
        if linked || embedded {
            assert_eq!(after.len(), 3, "{v}");
            assert!(written.notes.is_empty(), "{v}: {:?}", written.notes);
            for (k, (a, b)) in before.iter().zip(&after).enumerate() {
                assert_eq!(a.handle, b.handle, "{v}");
                let want = if linked {
                    as_linked(a, k == 0)
                } else {
                    as_written(a)
                };
                let got = mtext_of(b);
                assert_eq!(to_rich(&got.text), to_rich(&want.text), "{v}");
                assert_eq!(
                    (got.at, got.height, got.width, got.rotation),
                    (want.at, want.height, want.width, 0.0),
                    "{v}"
                );
                assert_eq!(
                    (got.spacing_style, got.line_spacing, got.defined_height),
                    (want.spacing_style, want.line_spacing, want.defined_height),
                    "{v}"
                );
                assert_eq!(
                    (&got.mask, &got.columns),
                    (&want.mask, &want.columns),
                    "{v}"
                );
            }
            continue;
        }
        // The two texts in two columns: a text per column; the third as it is.
        assert_eq!(after.len(), 5, "{v}");
        for a in &before {
            let b = after
                .iter()
                .find(|b| b.handle == a.handle)
                .unwrap_or_else(|| panic!("{v}: the text by its handle"));
            let (a, b) = (mtext_of(a), mtext_of(b));
            assert!(b.columns.is_none(), "{v}");
            assert_eq!((b.at, b.height), (a.at, a.height), "{v}");
            assert_eq!(
                (b.spacing_style, b.line_spacing),
                (a.spacing_style, a.line_spacing),
                "{v}"
            );
            assert_eq!(
                b.mask.is_some(),
                a.mask.is_some() && v >= mitcad_dwg::Version::R2004,
                "{v}"
            );
        }
        let said = |words: &str| written.notes.iter().any(|n| n.contains(words));
        assert!(said("a text per column"), "{v}: {:?}", written.notes);
        assert_eq!(
            said("background mask"),
            v == mitcad_dwg::Version::R2000,
            "{v}: {:?}",
            written.notes
        );
        assert!(written.notes.iter().all(|n| !n.contains("DXF")), "{v}");
    }
}
