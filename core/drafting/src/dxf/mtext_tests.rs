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

use std::path::PathBuf;

use super::tests::dxf;
use super::{DxfVersion, WriteOptions, in_version, read, write_bytes};
use crate::entity::{Color, Entity, EntityKind, Line, MText};
use crate::space::{Drafting, SpaceId};
use crate::text::frame::{ColumnKind, Columns, Mask, SpacingStyle};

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
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let root = PathBuf::from(dir).join("5222");
        let version = v.name();
        let dir = root.join(version);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.dxf")), bytes).unwrap();
        std::fs::write(
            root.join(format!("manifest-{name}-{version}.tsv")),
            format!("file\tversion\tholds\n{version}/{name}.dxf\t{version}\t{PROBE_HOLDS}\n"),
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

/// From R2007 on, the texts come back as they were: columns in the
/// extended data (R2007 to R2013) or the embedded object (R2018), the
/// mask, the spacing style; nothing is counted as left out.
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
        for (a, b) in before.iter().zip(&after) {
            assert_eq!(&as_written(a), mtext_of(b), "{}", v.name());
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
/// groups, not those of the embedded object after them (whose 11 is no
/// direction): the texts come back unturned at their places, their spacing
/// and mask kept.
#[test]
fn a_dwg_takes_the_text_s_own_groups() {
    let d = drawing();
    let written = crate::dwg::write(
        &d,
        &WriteOptions::default(),
        Some(mitcad_dwg::Version::R2018),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let back = crate::dwg::read(&written.bytes).unwrap_or_else(|e| panic!("{e}"));
    let after = mtexts(&back.dxf.drafting);
    assert_eq!(after.len(), 3);
    for (a, b) in mtexts(&d).iter().zip(&after) {
        let (a, b) = (mtext_of(a), mtext_of(b));
        assert_eq!((b.at, b.rotation, b.height), (a.at, 0.0, a.height));
        assert_eq!(
            (b.spacing_style, b.line_spacing),
            (a.spacing_style, a.line_spacing)
        );
        assert_eq!(b.mask, a.mask);
    }
}
