// SPDX-License-Identifier: MIT
//! A Korean note in the DXF and DWG files of a drawing (mitcad#4020): the
//! files kept the Hangul, but in the text style `Standard`, whose shape
//! font `txt` has none, so a receiving program showed `?` or a box for
//! each syllable. The note now names the style `Korean` with the TrueType
//! font Malgun Gothic; the Latin notes stay in `Standard`.
#![cfg(test)]

use std::collections::BTreeMap;

use crate::sheet::{Anchor, Group, Sheet};

/// A sheet of one note group with these texts.
fn note_sheet(values: &[&str]) -> Sheet {
    let mut group = Group::new("note");
    for (i, value) in values.iter().enumerate() {
        group.text(
            [20.0, 20.0 + 10.0 * i as f64],
            3.5,
            0.0,
            Anchor::Start,
            *value,
        );
    }
    Sheet {
        width: 420.0,
        height: 297.0,
        title: "Drawing1".to_owned(),
        groups: vec![group],
        widths: Default::default(),
    }
}

#[test]
fn a_korean_note_names_a_font_with_hangul_in_the_dxf_and_dwg() {
    let sheet = note_sheet(&["SCALE 1:2", "주: 모서리 C0.5", "M10 x 1.5"]);

    // The DXF: a second style `Korean` in Malgun Gothic, named by the
    // Korean note alone; the Latin notes stay in Standard (`txt`).
    let drawing = crate::dxf::drawing(&sheet);
    let written = mitcad_dxf::write_string(&drawing, &mitcad_dxf::WriteOptions::default()).unwrap();
    let problems = mitcad_dxf::check_r2000(&written);
    assert!(problems.is_empty(), "{problems:#?}");
    let records: Vec<&str> = written.split("\n  0\n").collect();
    let styles: Vec<&&str> = records
        .iter()
        .filter(|r| r.starts_with("STYLE\n"))
        .collect();
    assert_eq!(styles.len(), 2, "{written}");
    assert!(styles[0].contains("  2\nStandard\n") && styles[0].contains("  3\ntxt\n"));
    assert!(styles[1].contains("  2\nKorean\n") && styles[1].contains("  3\nmalgun.ttf\n"));
    let texts: Vec<&&str> = records.iter().filter(|r| r.starts_with("TEXT\n")).collect();
    assert_eq!(texts.len(), 3, "{written}");
    for text in &texts {
        // 모서리 as written.
        let korean = text.contains("\\U+BAA8\\U+C11C\\U+B9AC");
        assert_eq!(text.contains("  7\nKorean\n"), korean, "{text}");
        assert_eq!(text.contains("\n  7\n"), korean, "{text}");
    }
    // The texts read back as they were.
    let back: Vec<String> = mitcad_dxf::read_str(&written)
        .unwrap()
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            mitcad_dxf::Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(back, ["SCALE 1:2", "주: 모서리 C0.5", "M10 x 1.5"]);

    // The DWG: the same two styles; the Korean note's TEXT points to the
    // Korean one, the others to Standard.
    let bytes = crate::dwg::write(&sheet).unwrap();
    let file = mitcad_dwg::read(&bytes).unwrap();
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    let styles: BTreeMap<u64, (String, String)> = file
        .objects
        .values()
        .filter_map(|o| match &o.kind {
            mitcad_dwg::objects::Kind::Style(s) => {
                Some((o.handle, (s.name.clone(), s.font.clone())))
            }
            _ => None,
        })
        .collect();
    let fonts: Vec<(&str, &str)> = styles
        .values()
        .map(|(name, font)| (name.as_str(), font.as_str()))
        .collect();
    assert_eq!(fonts, [("Standard", "txt"), ("Korean", "malgun.ttf")]);
    let texts: Vec<(String, String)> = file
        .objects
        .values()
        .filter_map(|o| match &o.kind {
            mitcad_dwg::objects::Kind::Entity(
                _,
                mitcad_dwg::objects::EntityData::Text { value, style, .. },
            ) => {
                let name = style
                    .and_then(|h| styles.get(&h))
                    .map(|s| s.0.clone())
                    .unwrap_or_default();
                Some((mitcad_dwg::write::decode(value), name))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        [
            ("SCALE 1:2".to_owned(), "Standard".to_owned()),
            ("주: 모서리 C0.5".to_owned(), "Korean".to_owned()),
            ("M10 x 1.5".to_owned(), "Standard".to_owned()),
        ]
    );
}

/// Every character the sheet writes full width (mitcad#4011) names an East
/// Asian font in the DXF and DWG files, never the shape font `txt`.
#[test]
fn every_full_width_character_takes_an_east_asian_font() {
    for c in (0..=0xFFFFu32).filter_map(char::from_u32) {
        if crate::sheet::is_wide(c) {
            let style = mitcad_dxf::TextStyle::of(&c.to_string());
            assert_ne!(style, mitcad_dxf::TextStyle::STANDARD, "U+{:04X}", c as u32);
        }
    }
    assert_eq!(
        mitcad_dxf::TextStyle::of("볼트"),
        mitcad_dxf::TextStyle::KOREAN
    );
}

#[test]
fn a_drawing_of_latin_texts_names_the_standard_style_alone() {
    let sheet = note_sheet(&["SCALE 1:2", "\u{2300}6.6 THRU", "\u{B1}0.1"]);
    let written = mitcad_dxf::write_string(
        &crate::dxf::drawing(&sheet),
        &mitcad_dxf::WriteOptions::default(),
    )
    .unwrap();
    assert_eq!(written.matches("\n  0\nSTYLE\n").count(), 1, "{written}");
    assert!(!written.contains("\n  7\n"), "{written}");
    assert!(!written.contains(".ttf") && !written.contains(".ttc"));
}
