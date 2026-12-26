// SPDX-License-Identifier: MIT
//! Single-line fonts whose strokes a TrueType file leaves open (the bundled
//! Relief SingleLine CAD): each goes back along itself
//! and none is closed across; a ring stays a ring; an outline font is read
//! as before.

use super::*;

fn font(name: &str) -> FontData {
    let path = format!("{}/../model/data/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    FontData::read(Path::new(&path), 0).unwrap()
}

/// The area a contour's points enclose, in ems squared.
fn area(contour: &[Vec<[f64; 2]>]) -> f64 {
    let points: Vec<[f64; 2]> = contour.iter().map(|p| p[0]).collect();
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            (a[0] * b[1] - a[1] * b[0]) / 2.0
        })
        .sum::<f64>()
        .abs()
}

fn letter(font: &FontData, c: char) -> Vec<Vec<Vec<[f64; 2]>>> {
    font.shape(&c.to_string(), false).glyphs.glyphs[0]
        .contours
        .clone()
}

#[test]
fn an_open_stroke_goes_back_along_itself() {
    let relief = bundled(SINGLE_LINE_FONT).unwrap();
    assert!(relief.has_open_strokes());
    assert_eq!(relief.family(), SINGLE_LINE_FONT);
    assert!(relief.licence().contains("SIL Open Font License"));
    assert!(bundled("Droid Sans").is_none());
    // An L: down and along, and the same way back; not a triangle.
    let l = letter(relief, 'L');
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].len(), 4, "{l:?}");
    assert!(area(&l[0]) < 1e-9, "{l:?}");
    assert_eq!(l[0][0][0], l[0][3][1]);
    assert_eq!(l[0][0], l[0][3].iter().rev().copied().collect::<Vec<_>>());
    // A T: its stem and its bar, a line there and back each.
    let t = letter(relief, 'T');
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|c| c.len() == 2 && area(c) < 1e-12), "{t:?}");
    // An open curve too, piece by piece; each piece has its way back.
    for c in ['S', 'C', '2', 'n', '1'] {
        for contour in letter(relief, c) {
            let n = contour.len();
            assert_eq!(n % 2, 0, "{c}: {contour:?}");
            for i in 0..n / 2 {
                let back: Vec<_> = contour[n - 1 - i].iter().rev().copied().collect();
                assert_eq!(contour[i], back, "{c}");
            }
        }
    }
    // An o is drawn all round: a ring once.
    let o = letter(relief, 'o');
    assert_eq!(o.len(), 1);
    assert!(area(&o[0]) > 0.05, "{o:?}");
    // Slanted all the same.
    let slanted = relief.shape("L", true).glyphs.glyphs[0].contours.clone();
    assert!(slanted[0].len() == 4 && area(&slanted[0]) < 1e-9);
}

#[test]
fn an_outline_font_is_closed_as_before() {
    let sans = font("LiberationSans-Regular.ttf");
    assert!(!sans.has_open_strokes());
    let l = letter(&sans, 'L');
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].len(), 6, "{l:?}");
    assert!(area(&l[0]) > 0.05);
}

/// A stroke a file draws there and back but for its last line, as any
/// TrueType contour ends, is not doubled again.
#[test]
fn a_stroke_drawn_back_already_is_left_so() {
    let mut outline = Outline::new(1.0, [0.0; 2], 0.0, true);
    outline.move_to(0.0, 0.0);
    for (x, y) in [(0.0, 0.7), (0.4, 0.7), (0.0, 0.7)] {
        outline.line_to(x, y);
    }
    OutlinePen::close(&mut outline);
    let drawn = outline.finish();
    assert_eq!(drawn[0].len(), 4, "{drawn:?}");
    // A stroke that comes back to its own middle, a b in one: back all the
    // way, for its line to the start is no way back of the bowl.
    let mut outline = Outline::new(1.0, [0.0; 2], 0.0, true);
    outline.move_to(0.0, 0.7);
    for (x, y) in [(0.0, 0.0), (0.4, 0.0), (0.4, 0.4), (0.0, 0.4)] {
        outline.line_to(x, y);
    }
    OutlinePen::close(&mut outline);
    let drawn = outline.finish();
    assert_eq!(drawn[0].len(), 8, "{drawn:?}");
}

/// One letter with a line in it does not make an outline font a single-line
/// one, unless the font has no other to ask.
#[test]
fn two_letters_tell_a_single_line_font() {
    let told = |letters: &[bool]| two_of(letters.iter().copied());
    assert!(told(&[true, true, false]));
    assert!(!told(&[true, false, false]));
    assert!(told(&[true]));
    assert!(!told(&[false]) && !told(&[]));
}
