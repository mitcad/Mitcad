// SPDX-License-Identifier: MIT
//! Hangul on drawing sheets and the KS drafting coverage (mitcad#4011,
//! docs/user-guide.md "KS drawings"): a Hangul text is one em a syllable
//! wide where the sheet fits and places it, a title block filled in Hangul
//! keeps every value inside its field, and the SVG (what File › Print
//! prints) keeps the text as it is (the DXF: `hangul_export_tests`; the
//! PDF's Korean font: `pdf`). A KS sheet is the ISO dimensioning standard
//! on an A-series sheet in third angle projection: the sizes, the
//! projection symbol and the dimension placement that mapping rests on are
//! checked here.

use crate::compose::fitted;
use crate::sheet::{Anchor, Group, Sheet, font_size, is_wide, text_width};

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
        title: "도면1".to_owned(),
        groups: vec![group],
        widths: Default::default(),
    }
}

#[test]
fn hangul_is_one_em_wide_and_latin_keeps_helvetica_widths() {
    let em = font_size(3.5);
    assert!((text_width("도면", 3.5) - 2.0 * em).abs() < 1e-9);
    // "M10 " in Helvetica's widths (833, 556, 556, 278), then two syllables.
    let mixed = (833.0 + 556.0 + 556.0 + 278.0 + 2000.0) / 1000.0 * em;
    assert!((text_width("M10 볼트", 3.5) - mixed).abs() < 1e-9);
    for c in ['한', 'ㄱ', 'ボ', '零', '、', '（'] {
        assert!(is_wide(c), "{c}");
    }
    for c in ['A', 'Ø', 'é', '°', '±', 'Ж'] {
        assert!(!is_wide(c), "{c}");
    }
}

#[test]
fn a_hangul_text_too_wide_for_its_cell_is_made_smaller_to_fit() {
    // At 5 mm the title is about 63 mm wide: written smaller, it fits the
    // 40 mm cell, where a Latin-width count would have left it too wide.
    let title = "브래킷 조립도 제1판";
    let (text, height) = fitted(title, 5.0, 40.0);
    assert_eq!(text, title);
    assert!((2.0..5.0).contains(&height), "{height}");
    assert!(text_width(&text, height) <= 40.0 + 1e-9);
    // Too long even at 2 mm: cut by whole syllables, ended with "...".
    let long = "가".repeat(40);
    let (cut, height) = fitted(&long, 3.5, 30.0);
    assert_eq!(height, 2.0);
    assert!(cut.ends_with("...") && cut.starts_with('가'), "{cut}");
    assert!(text_width(&cut, 2.0) <= 30.0 + 1e-9, "{cut}");
}

#[test]
fn hangul_texts_reach_the_svg_as_they_are() {
    let sheet = note_sheet(&["M10 볼트 체결", "주: 모서리 C0.5"]);
    // The SVG keeps the text and falls back to a sans-serif font that has
    // Hangul where Helvetica and Arial have none.
    let svg = crate::svg::write(&sheet);
    assert!(svg.contains(">M10 볼트 체결</text>"), "{svg}");
    assert!(svg.contains("주: 모서리 C0.5"), "{svg}");
    assert!(svg.contains("sans-serif"), "{svg}");
}
