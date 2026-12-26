// SPDX-License-Identifier: MIT
//! Hangul on drawing sheets and the KS drafting coverage (mitcad#4011,
//! docs/user-guide.md "KS drawings"): a Hangul text is one em a syllable
//! wide where the sheet fits and places it, a title block filled in Hangul
//! keeps every value inside its field, the SVG (what File › Print prints)
//! and the DXF keep the text as it is, and the PDF writes it in its Korean
//! font. A KS sheet is the ISO dimensioning standard on an A-series sheet
//! in third angle projection: the sizes, the projection symbol and the
//! dimension placement that mapping rests on are checked here.

use crate::compose::{fitted, projection_symbol};
use crate::sheet::{Anchor, Group, Item, Sheet, font_size, is_wide, text_width};
use crate::template::{Filled, built_in, draw, fill};
use crate::{Projection, SheetSize, Standard};

/// The texts of groups.
fn texts(groups: &[Group]) -> Vec<String> {
    groups
        .iter()
        .flat_map(|g| &g.items)
        .filter_map(|i| match i {
            Item::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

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
fn the_iso_template_filled_in_hangul_in_third_angle_is_a_ks_sheet() {
    let iso = built_in().remove(0);
    assert_eq!(iso.id, "iso");
    let values: Vec<String> = iso
        .title_block
        .fields
        .iter()
        .map(|f| {
            fill(&f.text, &mut |key: &str| match key {
                "title" => "브래킷 조립도".to_owned(),
                "material" => "SS275 강판".to_owned(),
                other => format!("{other} 값"),
            })
        })
        .collect();
    let fields = iso.title_block.fields.clone();
    let filled = Filled {
        template: iso,
        values: values.clone(),
        revisions: Vec::new(),
        projection: Projection::ThirdAngle,
    };
    // A3 (KS A 0005 takes the A series of ISO 5457), landscape.
    let (width, height) = SheetSize::A3.landscape();
    let groups = draw(&filled, SheetSize::A3, width, height);
    let block = groups
        .iter()
        .find(|g| g.class == "title-block")
        .expect("a title block");
    let all = texts(std::slice::from_ref(block));
    assert!(all.iter().any(|t| t == "브래킷 조립도"), "{all:?}");
    assert!(all.iter().any(|t| t == "SS275 강판"), "{all:?}");
    // Every value inside its field (1.5 mm from either side).
    let (min, _) = filled.template.title_box(width, height);
    for (field, value) in fields.iter().zip(&values) {
        if value.trim().is_empty() {
            continue;
        }
        let x = min[0] + field.at[0] + 1.5;
        let (text, h) = block
            .items
            .iter()
            .find_map(|i| match i {
                Item::Text {
                    at, height, text, ..
                } if (at[0] - x).abs() < 1e-9
                    && (at[1] - (min[1] + field.at[1] + 2.0)).abs() < 1e-9 =>
                {
                    Some((text.clone(), *height))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{value}: {all:?}"));
        assert!(
            text_width(&text, h) <= field.size[0] - 3.0 + 1e-9,
            "{text} at {h} mm in {} mm",
            field.size[0]
        );
    }
    // The block's projection symbol is the third angle one.
    if let Some(p) = filled.template.title_block.projection_symbol {
        let at = [min[0] + p[0], min[1] + p[1]];
        let mut third = Group::new("title-block");
        projection_symbol(&mut third, Projection::ThirdAngle, at);
        let mut first = Group::new("title-block");
        projection_symbol(&mut first, Projection::FirstAngle, at);
        assert_ne!(third.items, first.items);
        for item in &third.items {
            assert!(block.items.contains(item), "{item:?}");
        }
    }
}

#[test]
fn ks_sheet_sizes_are_the_a_series_and_the_standard_is_iso() {
    // KS A 0005 takes the A series, A0 to A4, of ISO 216 and ISO 5457 (mm,
    // landscape).
    let sizes = [
        (SheetSize::A0, (1189.0, 841.0)),
        (SheetSize::A1, (841.0, 594.0)),
        (SheetSize::A2, (594.0, 420.0)),
        (SheetSize::A3, (420.0, 297.0)),
        (SheetSize::A4, (297.0, 210.0)),
    ];
    for (size, mm) in sizes {
        assert_eq!(size.landscape(), mm, "{size:?}");
    }
    // KS B ISO 129-1 writes values along their dimension lines, as the ISO
    // standard does; the default standard stays ISO and the default
    // projection third angle.
    assert_eq!(Standard::default(), Standard::Iso);
    assert!(!Standard::Iso.unidirectional());
    assert_eq!(Projection::default(), Projection::ThirdAngle);
}

#[test]
fn hangul_texts_reach_the_svg_dxf_and_pdf_readable() {
    let sheet = note_sheet(&["M10 볼트 체결", "주: 모서리 C0.5"]);
    // The SVG keeps the text and falls back to a sans-serif font that has
    // Hangul where Helvetica and Arial have none.
    let svg = crate::svg::write(&sheet);
    assert!(svg.contains(">M10 볼트 체결</text>"), "{svg}");
    assert!(svg.contains("주: 모서리 C0.5"), "{svg}");
    assert!(svg.contains("sans-serif"), "{svg}");
    // The DXF: the texts as they are, written as \U+ escapes and read back.
    let drawing = crate::dxf::drawing(&sheet);
    let contents: Vec<String> = drawing
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            mitcad_dxf::Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(contents, ["M10 볼트 체결", "주: 모서리 C0.5"]);
    let written = mitcad_dxf::write_string(&drawing, &mitcad_dxf::WriteOptions::default()).unwrap();
    assert!(written.contains("M10 \\U+BCFC\\U+D2B8"), "{written}");
    let read = mitcad_dxf::read_str(&written).unwrap();
    let back: Vec<String> = read
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            mitcad_dxf::Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(back, contents);
    // The PDF: no character lost to '?', the Korean font named, the title
    // in UTF-16.
    let pdf = crate::pdf::write(&[sheet], "도면1");
    let pdf = String::from_utf8_lossy(&pdf);
    assert!(pdf.contains("/Encoding /UniKS-UCS2-H"), "{pdf}");
    assert!(pdf.contains("<BCFCD2B8> Tj"), "{pdf}");
    assert!(pdf.contains("/Title <FEFFB3C4BA740031>"), "{pdf}");
    assert!(!pdf.contains("(?"), "{pdf}");
}
