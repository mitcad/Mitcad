// SPDX-License-Identifier: MIT
//! A board's markings (mitcad#3192) on the markings board
//! (`testdata/markings.kicad_pcb`) and the fonts board
//! (`testdata/fonts.kicad_pcb`), both written for these tests: the
//! artwork on the solder mask, the texts shown and hidden, the footprints
//! that are only artwork, and the fonts the file embeds.

use crate::*;

fn markings() -> Board {
    parse_board(MARKINGS_BOARD).expect("the markings board reads")
}

/// Whether every area lies within `lo`..`hi`.
fn within(areas: &[Area], lo: P2, hi: P2) -> bool {
    areas.iter().all(|a| {
        let [l, h] = a.outer.bounds();
        l[0] >= lo[0] - 1e-9 && l[1] >= lo[1] - 1e-9 && h[0] <= hi[0] + 1e-9 && h[1] <= hi[1] + 1e-9
    })
}

fn footprint<'a>(board: &'a Board, reference: &str) -> &'a Footprint {
    board
        .footprints
        .iter()
        .find(|f| f.reference == reference)
        .unwrap_or_else(|| panic!("no footprint {reference}"))
}

#[test]
fn the_solder_mask_s_artwork_is_read_without_the_pads_openings() {
    let board = markings();
    // The top's: the board's filled square (x 35..37, y -4..-2 with y up)
    // and the four bands of its 0.2 mm stroke; R1's pads, whose layers
    // name the mask, are no artwork.
    let top = mask(&board, true);
    assert_eq!(top.len(), 5, "{top:?}");
    assert!(within(&top, [34.8, -4.2], [37.2, -1.8]), "{top:?}");
    // The bottom's: LOGO1's ring about (10, -10), 1.5 mm in radius and
    // 0.2 mm wide, and LOGO2's filled square about (20, -10).
    let bottom = mask(&board, false);
    let ring: Vec<Area> = bottom
        .iter()
        .filter(|a| a.outer.bounds()[1][0] < 15.0)
        .cloned()
        .collect();
    assert!(!ring.is_empty(), "{bottom:?}");
    assert!(within(&ring, [8.3, -11.7], [11.7, -8.3]), "{ring:?}");
    let square: Vec<&Area> = bottom
        .iter()
        .filter(|a| a.outer.bounds()[0][0] > 15.0)
        .collect();
    assert_eq!(square.len(), 1, "{bottom:?}");
    let [lo, hi] = square[0].outer.bounds();
    let close = |a: P2, b: P2| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    assert!(
        close(lo, [19.0, -11.0]) && close(hi, [21.0, -9.0]),
        "{lo:?} {hi:?}"
    );
    // Its silkscreen has no drawn item: the logos are on the mask alone.
    assert!(silkscreen(&board, false).is_empty());
}

#[test]
fn shown_texts_of_the_silkscreen_and_mask_are_read_hidden_labels_are_not() {
    let board = markings();
    let mut texts: Vec<(&str, &str, bool)> = board
        .texts
        .iter()
        .map(|t| (t.text.as_str(), t.layer.as_str(), t.mirrored))
        .collect();
    texts.sort();
    // LOGO1's and LOGO2's references and R1's value are hidden.
    assert_eq!(
        texts,
        [
            ("BACK", "B.SilkS", true),
            ("C", "B.Mask", true),
            ("MARK", "F.SilkS", false),
            ("OPEN", "F.Mask", false),
            ("R1", "F.SilkS", false),
        ]
    );
    // The C inside LOGO1's ring, at its middle.
    let c = board.texts.iter().find(|t| t.text == "C").unwrap();
    assert!(
        (c.at[0] - 10.0).abs() < 1e-9 && (c.at[1] + 10.0).abs() < 1e-9,
        "{c:?}"
    );
}

#[test]
fn footprints_that_are_only_artwork_make_no_component() {
    let board = markings();
    // The logos: parts of the bill of materials as the file has them, but
    // with no pads, model or courtyard, only artwork on the mask.
    for logo in ["LOGO1", "LOGO2"] {
        let f = footprint(&board, logo);
        assert!(f.is_part(), "{logo}");
        assert!(f.is_artwork(), "{logo}");
        assert!(!f.is_component(), "{logo}");
    }
    // R1 has pads, a courtyard and a model (missing): a component.
    let r1 = footprint(&board, "R1");
    assert!(r1.artwork && !r1.is_artwork() && r1.is_component());
    // The sample board's footprints all have pads: each part a component.
    let sample = parse_board(SAMPLE_BOARD).unwrap();
    for f in &sample.footprints {
        assert_eq!(f.is_component(), f.is_part(), "{}", f.reference);
    }
}

#[test]
fn an_embedded_font_is_read_back_from_its_data() {
    let board = parse_board(FONTS_BOARD).unwrap();
    assert_eq!(board.embedded_fonts.len(), 1);
    let font = &board.embedded_fonts[0];
    assert_eq!(font.name, "MitCadEmbeddedTest-Regular.ttf");
    // The TrueType file the fixture's script made: 1232 bytes.
    let data = font.data.as_deref().expect("the font's data decodes");
    assert_eq!(data.len(), 1232);
    assert_eq!(&data[..4], &[0, 1, 0, 0]);
    let faces: Vec<Option<&str>> = board.texts.iter().map(|t| t.face.as_deref()).collect();
    assert_eq!(
        faces,
        [
            Some("MitCad Embedded Test"),
            Some("Mock Sans"),
            Some("No Such Face")
        ]
    );
    // A damaged copy (its first bytes changed): no data.
    let damaged = FONTS_BOARD.replacen("|KLUv/", "|KLUw/", 1);
    assert_ne!(damaged, FONTS_BOARD);
    let board = parse_board(&damaged).unwrap();
    assert_eq!(board.embedded_fonts.len(), 1);
    assert!(board.embedded_fonts[0].data.is_none());
    // A footprint's embedded fonts are the board's too.
    let in_footprint = MARKINGS_BOARD.replacen(
        "\t\t(embedded_fonts no)\n",
        &format!(
            "\t\t(embedded_fonts yes)\n{}",
            &FONTS_BOARD
                [FONTS_BOARD.find("\t(embedded_files").unwrap()..FONTS_BOARD.rfind(')').unwrap()]
        ),
        1,
    );
    let board = parse_board(&in_footprint).unwrap();
    assert_eq!(board.embedded_fonts.len(), 1);
    assert!(board.embedded_fonts[0].data.is_some());
}
