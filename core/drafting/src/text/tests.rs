// SPDX-License-Identifier: MIT
//! Tests of the drafting texts (mitcad#4744): fonts, formatting codes, the
//! layout of single-line and multiline texts and the text styles.

use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::codes::{
    ParagraphAlign, Stack, StackKind, mtext_to_typed, parse_line, parse_mtext, typed_to_mtext,
};
use super::fonts::{
    FontKind, FontMetrics, ShapeMetrics, SheetFont, metrics_for, style_shape_fonts, text_width,
};
use super::layout::{DESCENT, LINE_PITCH, Look, lay_out_mtext, lay_out_text, measure};
use super::style::{TextStyleEdit, TextStyleUse, free_text_style_name};
use crate::entity::{Color, MText, Text};
use crate::handle::{Handle, HandleSeed};
use crate::raw::Attached;
use crate::shx::{FontLibrary, FontMap, TextShape, fit_width_factor, measure_text};
use crate::tables::{Tables, TextStyle};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near_p(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn text(s: &str, height: f64) -> Text {
    Text {
        at: [10.0, 20.0],
        align_at: None,
        height,
        text: s.to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: Handle(1),
        halign: 0,
        valign: 0,
        flags: 0,
    }
}

fn mtext(s: &str, height: f64, width: f64, attachment: u8) -> MText {
    MText {
        at: [0.0, 0.0],
        height,
        width,
        attachment,
        rotation: 0.0,
        style: Handle(1),
        text: s.to_string(),
        line_spacing: 1.0,
        ..Default::default()
    }
}

/// What a style's font names.
#[test]
fn font_kinds() {
    assert_eq!(FontKind::of(""), FontKind::Sheet);
    assert_eq!(FontKind::of("arial.ttf"), FontKind::TrueType);
    assert_eq!(FontKind::of("NotoSans.OTF"), FontKind::TrueType);
    assert_eq!(FontKind::of("romans.shx"), FontKind::Shx);
    assert_eq!(FontKind::of("txt"), FontKind::Named);
    assert_eq!(FontKind::of("DejaVu Sans"), FontKind::Named);
}

/// The sheets' font measures a text as the sheets do.
#[test]
fn the_sheet_font_measures_as_the_sheets() {
    for s in ["ABCD", "Ø20 ±0.1", "도면"] {
        assert!(
            near(measure(s, &SheetFont, 2.5, 1.0), text_width(s, 2.5)),
            "{s}"
        );
    }
    assert!(near(
        measure("AB", &SheetFont, 2.0, 0.5),
        text_width("AB", 2.0) / 2.0
    ));
}

/// A text font of two letters (mitcad#4903's shape description): `I` 4
/// units wide, `L` 8, its capitals 10 tall.
const TWO_LETTERS: &str = "*0,4,Test Two
10,2,0,0
*73,6,ui
0A4,2,8,(4,-10),0
*76,12,ul
2,8,(0,10),1,0AC,060,2,8,(2,0),0
";

/// A font folder of its own holding `two.shp`.
fn two_letter_library() -> FontLibrary {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mitcad-text-fonts-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("two.shp"), TWO_LETTERS).unwrap();
    let library = FontLibrary::new();
    library.configure(vec![dir], FontMap::default());
    library
}

fn style_in(font: &str) -> TextStyle {
    TextStyle {
        handle: Handle(1),
        name: "Shapes".to_string(),
        font: font.to_string(),
        big_font: String::new(),
        height: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        flags: 0,
        attached: Attached::default(),
    }
}

/// A shape font's widths come from mitcad#4903's font library: a style in
/// it measures its texts with the shape font's own widths (left, fitted),
/// a name without an extension only when the library has a shape font of
/// that name, and the sheets' font otherwise.
#[test]
fn shape_fonts_measure_with_the_font_library() {
    let library = two_letter_library();
    let fonts = style_shape_fonts(&library, "two.shx", "", None).expect("found");
    let metrics = ShapeMetrics::new(fonts.clone());
    assert!(near(metrics.advance('I'), 0.4) && near(metrics.advance('L'), 0.8));
    assert!(near(
        measure("LIL", &metrics, 10.0, 1.0),
        measure_text(&fonts, "LIL", &TextShape::new(10.0))
    ));
    // Named without its extension: the shape font of that name.
    assert!(style_shape_fonts(&library, "TWO", "", None).is_some());
    // A family the library has no shape font of, an outline font and no
    // font at all are not shape fonts.
    assert!(style_shape_fonts(&library, "DejaVu Sans", "", None).is_none());
    assert!(style_shape_fonts(&library, "arial.ttf", "", None).is_none());
    assert!(style_shape_fonts(&library, "", "", None).is_none());
    // A missing shape font is drawn with the default font, MitCad Lines.
    let missing = style_shape_fonts(&library, "nofont.shx", "", None).expect("default");
    assert_eq!(missing.main.name, FontLibrary::builtin().name);

    // A style in it: its texts laid out with its widths.
    let style = TextStyleUse::of_in(&style_in("two.shx"), &library, None);
    assert!(style.shapes.is_some());
    let laid = lay_out_text(&text("LIL", 10.0), &*style.metrics).unwrap();
    assert!(near(laid.size[0], 20.0), "{}", laid.size[0]);
    let mut fit = text("LIL", 10.0);
    fit.halign = 5;
    fit.align_at = Some([50.0, 20.0]);
    let laid = lay_out_text(&fit, &*style.metrics).unwrap();
    let factor = fit_width_factor(&fonts, "LIL", &TextShape::new(10.0), 40.0);
    assert!(near(laid.runs[0].width_factor, factor) && near(factor, 2.0));
    // A family keeps the sheets' widths.
    let family = TextStyleUse::of_in(&style_in("DejaVu Sans"), &library, None);
    assert!(family.shapes.is_none());
    assert!(near(family.metrics.advance('W'), SheetFont.advance('W')));
    assert!(near(metrics_for("").advance('i'), SheetFont.advance('i')));
}

/// A single-line text's specials and its underline and overline toggles.
#[test]
fn single_line_codes() {
    let spans = parse_line("%%c20 %%p0.1 90%%d %%%");
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].text, "Ø20 ±0.1 90° %");
    let spans = parse_line("a%%ub%%uc\\U+00C4");
    let texts: Vec<&str> = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["a", "b", "cÄ"]);
    assert!(!spans[0].format.underline && spans[1].format.underline);
    assert!(!spans[2].format.underline);
}

/// A multiline text's paragraphs, formats, stacks and escapes.
#[test]
fn multiline_codes() {
    let ps = parse_mtext("{\\fArial|b1|i0;Bold} plain\\Pnext {\\H2x;\\C1;big}\\P\\S1/2;\\{x\\}");
    assert_eq!(ps.len(), 3);
    assert_eq!(ps[0].plain(), "Bold plain");
    assert_eq!(ps[0].spans[0].format.font.as_deref(), Some("Arial"));
    assert!(ps[0].spans[0].format.bold);
    assert!(!ps[0].spans[1].format.bold);
    assert_eq!(ps[1].plain(), "next big");
    let big = &ps[1].spans[1];
    assert!(near(big.format.height, 2.0));
    assert_eq!(big.format.color, Some(Color::Index(1)));
    assert_eq!(
        ps[2].spans[0].stack,
        Some(Stack {
            top: "1".to_string(),
            bottom: "2".to_string(),
            kind: StackKind::Bar,
        })
    );
    assert_eq!(ps[2].plain(), "1/2{x}");
    // An absolute height, a width factor, an oblique angle, lines.
    let ps = parse_mtext("\\H5;\\W0.8;\\Q15;\\Lunder\\l over");
    let f = &ps[0].spans[0].format;
    assert!(near(f.height, -5.0));
    assert_eq!(f.width_factor, Some(0.8));
    assert!(near(f.oblique.unwrap_or(0.0), 15f64.to_radians()));
    assert!(f.underline && !ps[0].spans[1].format.underline);
    // A paragraph's alignment holds for the paragraphs after it until
    // its braces close (mitcad#5222).
    let ps = parse_mtext("{\\pxqc;middle\\Pmore}\\Pleft");
    assert_eq!(ps[0].align, Some(ParagraphAlign::Center));
    assert_eq!(ps[1].align, Some(ParagraphAlign::Center));
    assert_eq!(ps[2].align, None);
    // What an editor types and shows.
    assert_eq!(typed_to_mtext("one\r\ntwo\nthree"), "one\\Ptwo\\Pthree");
    assert_eq!(mtext_to_typed("one\\Ptwo"), "one\ntwo");
}

/// A single-line text from its insertion point, at its height and width
/// factor, and its alignments.
#[test]
fn single_line_alignment() {
    let w = text_width("ABC", 2.0);
    let left = lay_out_text(&text("ABC", 2.0), &SheetFont).unwrap();
    assert!(near_p(left.origin, [10.0, 20.0]));
    assert!(near_p(left.min, [0.0, 0.0]) && near(left.size[0], w) && near(left.size[1], 2.0));
    assert!(near_p(left.runs[0].at, [0.0, 0.0]));

    let mut t = text("ABC", 2.0);
    t.halign = 1;
    t.align_at = Some([50.0, 20.0]);
    let center = lay_out_text(&t, &SheetFont).unwrap();
    assert!(near_p(center.origin, [50.0, 20.0]) && near(center.min[0], -w / 2.0));

    t.halign = 2;
    t.valign = 3;
    let right = lay_out_text(&t, &SheetFont).unwrap();
    assert!(near(right.min[0], -w) && near(right.min[1], -2.0));

    t.halign = 4;
    t.valign = 0;
    let middle = lay_out_text(&t, &SheetFont).unwrap();
    assert!(near(middle.min[1], -1.0));

    t.halign = 0;
    t.valign = 1;
    let bottom = lay_out_text(&t, &SheetFont).unwrap();
    assert!(near(bottom.min[1], 2.0 * DESCENT));

    // Aligned: the height scales with the width between the points.
    let mut t = text("ABC", 2.0);
    t.halign = 3;
    t.align_at = Some([10.0, 20.0 + 2.0 * w]);
    let aligned = lay_out_text(&t, &SheetFont).unwrap();
    assert!(near(aligned.rotation, FRAC_PI_2));
    assert!(near(aligned.size[0], 2.0 * w) && near(aligned.size[1], 4.0));
    // Fit: only the width does.
    t.halign = 5;
    let fit = lay_out_text(&t, &SheetFont).unwrap();
    assert!(near(fit.size[1], 2.0) && near(fit.runs[0].width_factor, 2.0));

    // A width factor narrows it; a backwards text runs to the left.
    let mut t = text("ABC", 2.0);
    t.width_factor = 0.5;
    t.flags = 2;
    let back = lay_out_text(&t, &SheetFont).unwrap();
    assert!(near(back.size[0], w / 2.0));
    let corners = back.corners();
    assert!(near_p(corners[1], [10.0 - w / 2.0, 20.0]), "{corners:?}");

    // Nothing to lay out.
    assert!(lay_out_text(&text("  ", 2.0), &SheetFont).is_none());
    assert!(lay_out_text(&text("A", 0.0), &SheetFont).is_none());
}

/// Underlining splits a single-line text into runs side by side.
#[test]
fn single_line_runs() {
    let laid = lay_out_text(&text("ab%%ucd", 1.0), &SheetFont).unwrap();
    assert_eq!(laid.runs.len(), 2);
    assert!(near(laid.runs[1].at[0], laid.runs[0].width));
    assert!(laid.runs[1].format.underline);
}

/// A multiline text's lines a pitch apart from the top of its box, wrapped
/// at its width, placed by its attachment.
#[test]
fn multiline_layout() {
    let h = 2.0;
    let laid = lay_out_mtext(&mtext("one\\Ptwo", h, 0.0, 1), &SheetFont, &Look::default()).unwrap();
    assert_eq!(laid.runs.len(), 2);
    assert!(near(laid.runs[0].at[1], -h));
    assert!(near(laid.runs[1].at[1], -h - h * LINE_PITCH));
    assert!(near(laid.size[1], h + h * LINE_PITCH));
    assert!(near(
        laid.size[0],
        text_width("one", h).max(text_width("two", h))
    ));
    assert!(near_p(laid.min, [0.0, -laid.size[1]]));

    // Wrapped where the next word passes the width.
    let wrap = text_width("aaa bbb", h) - 0.01;
    let laid = lay_out_mtext(
        &mtext("aaa bbb ccc", h, wrap, 1),
        &SheetFont,
        &Look::default(),
    )
    .unwrap();
    let lines: Vec<&str> = laid.runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(lines, ["aaa", "bbb ccc"]);
    assert!(near(laid.size[0], wrap));

    // Bottom right: the box ends at the insertion point; lines to the
    // right.
    let laid = lay_out_mtext(&mtext("a\\Pbbb", h, 20.0, 9), &SheetFont, &Look::default()).unwrap();
    assert!(near_p(laid.min, [-20.0, 0.0]));
    let a = &laid.runs[0];
    assert!(near(a.at[0] + a.width, 0.0));

    // A paragraph's own alignment wins over the attachment's column.
    let laid = lay_out_mtext(&mtext("\\pxqc;a", h, 20.0, 1), &SheetFont, &Look::default()).unwrap();
    let a = &laid.runs[0];
    assert!(near(a.at[0], (20.0 - a.width) / 2.0));

    // The style's width factor and oblique angle; a taller span sets its
    // line's pitch.
    let look = Look {
        width_factor: 0.5,
        oblique: 0.2,
    };
    let laid = lay_out_mtext(&mtext("A\\P{\\H3x;B}", h, 0.0, 1), &SheetFont, &look).unwrap();
    assert!(near(laid.runs[0].width, text_width("A", h) / 2.0));
    assert!(near(laid.runs[0].oblique, 0.2));
    assert!(near(laid.runs[1].height, 3.0 * h));
    assert!(near(laid.runs[1].at[1], -h - 3.0 * h * LINE_PITCH));

    assert!(lay_out_mtext(&mtext("{}\\P", h, 0.0, 1), &SheetFont, &Look::default()).is_none());
}

/// The text style table's edits.
#[test]
fn text_styles() {
    let mut seed = HandleSeed::default();
    let mut tables = Tables::new(&mut seed);
    let standard = tables.current_text_style;
    assert_eq!(free_text_style_name(&tables), "Style1");
    let notes = tables.add_text_style(&mut seed, "Notes").unwrap();
    assert!(tables.add_text_style(&mut seed, "notes").is_err());
    assert!(tables.add_text_style(&mut seed, "a/b").is_err());
    assert!(tables.add_text_style(&mut seed, "").is_err());
    assert_eq!(tables.text_style_named("NOTES"), Some(notes));
    assert_eq!(tables.text_style_named(&notes.hex()), Some(notes));

    let edit = TextStyleEdit {
        font: Some("arial.ttf".to_string()),
        height: Some(3.5),
        width_factor: Some(0.8),
        oblique: Some(15f64.to_radians()),
        backwards: Some(true),
        current: true,
        ..TextStyleEdit::default()
    };
    tables.edit_text_style(notes, &edit).unwrap();
    assert_eq!(tables.current_text_style, notes);
    let used = tables.current_text_style_use();
    assert_eq!(used.kind, FontKind::TrueType);
    assert!(near(used.height, 3.5) && near(used.look.width_factor, 0.8));
    assert_eq!(used.flags, 2);
    // A new text takes the style's fixed height and copies its look.
    let t = used.text([1.0, 2.0], 2.5, 0.0, "x");
    assert!(near(t.height, 3.5) && near(t.width_factor, 0.8) && t.flags == 2);
    assert_eq!(t.style, notes);

    // Refused edits change nothing.
    let bad = TextStyleEdit {
        width_factor: Some(0.0),
        height: Some(1.0),
        ..TextStyleEdit::default()
    };
    assert!(tables.edit_text_style(notes, &bad).is_err());
    assert!(near(tables.text_styles.get(notes).unwrap().height, 3.5));
    let tilt = TextStyleEdit {
        oblique: Some(1.6),
        ..TextStyleEdit::default()
    };
    assert!(tables.edit_text_style(notes, &tilt).is_err());
    let rename = TextStyleEdit {
        name: Some("Other".to_string()),
        ..TextStyleEdit::default()
    };
    assert!(tables.edit_text_style(standard, &rename).is_err());
    tables.edit_text_style(notes, &rename).unwrap();
    assert_eq!(tables.text_styles.get(notes).unwrap().name, "Other");

    // A text of a missing style is drawn in the current one.
    assert_eq!(tables.text_style_for(Handle(0xFFFF)).handle, notes);
    tables.set_current_text_style(standard).unwrap();
    assert!(tables.set_current_text_style(Handle(0xFFFF)).is_err());
    assert_eq!(tables.text_style_for(Handle(0xFFFF)).handle, standard);
}

/// A multiline text's paragraph codes, columns, mask and line spacing
/// styles laid out (mitcad#5222).
mod rich_layout {
    use super::{LINE_PITCH, Look, SheetFont, lay_out_mtext, mtext, near, parse_mtext, text_width};
    use crate::text::codes::{StackKind, TabKind, TabStop};
    use crate::text::frame::{ColumnKind, Columns, Mask, SpacingStyle};
    use crate::text::layout::{DESCENT, Laid};

    fn laid(m: &crate::entity::MText) -> Laid {
        lay_out_mtext(m, &SheetFont, &Look::default()).unwrap()
    }

    fn shown(l: &Laid) -> Vec<&str> {
        l.runs.iter().map(|r| r.text.as_str()).collect()
    }

    fn columns(kind: ColumnKind, count: u16, auto_height: bool) -> Columns {
        Columns {
            kind,
            count,
            width: 10.0,
            gutter: 2.0,
            auto_height,
            reversed: false,
            heights: Vec::new(),
        }
    }

    /// `\p`'s fields: indents, tab stops of each kind (a stop's `r` not
    /// the right indent), spacing before and after, its own line spacing;
    /// they hold until their braces close; `^I` a tab, `\N` a column
    /// break.
    #[test]
    fn paragraph_codes_are_parsed() {
        let ps =
            parse_mtext("{\\pxi-2,l3,r1,b0.5,a1,se1.5,qc,t2,c8,r12,d16;1.^Ione\\Ntwo}\\Pthree");
        let p = &ps[0].props;
        assert!(near(p.first, -2.0) && near(p.left, 3.0) && near(p.right, 1.0));
        assert!(near(p.before, 0.5) && near(p.after, 1.0));
        assert_eq!(p.spacing, Some((SpacingStyle::Exactly, 1.5)));
        assert_eq!(
            p.tabs,
            vec![
                TabStop {
                    at: 2.0,
                    kind: TabKind::Left
                },
                TabStop {
                    at: 8.0,
                    kind: TabKind::Center
                },
                TabStop {
                    at: 12.0,
                    kind: TabKind::Right
                },
                TabStop {
                    at: 16.0,
                    kind: TabKind::Decimal
                },
            ]
        );
        assert_eq!(ps[0].plain(), "1.\tone");
        assert!(!ps[0].column_break && ps[1].column_break);
        assert_eq!(ps[1].props, ps[0].props, "it holds in the braces");
        assert_eq!(ps[2].props, Default::default(), "and not after them");
        // `tz` clears the stops; `sa`/`sm` is at least.
        let ps = parse_mtext("\\pxt4;a\\P\\pxtz,sm2;b");
        assert_eq!(ps[0].props.tabs.len(), 1);
        assert!(ps[1].props.tabs.is_empty());
        assert_eq!(ps[1].props.spacing, Some((SpacingStyle::AtLeast, 2.0)));
        // The three stacks.
        for (code, kind) in [
            ("\\S1/2;", StackKind::Bar),
            ("\\S1#2;", StackKind::Diagonal),
            ("\\S+0.1^-0.2;", StackKind::Tolerance),
            ("\\S+0.1^ -0.1;", StackKind::Tolerance),
        ] {
            let ps = parse_mtext(code);
            assert_eq!(ps[0].spans[0].stack.as_ref().unwrap().kind, kind, "{code}");
        }
        // A caret as a file holds it, a space after it: no part has the
        // space.
        let ps = parse_mtext("\\S+0.1^ -0.1;");
        let stack = ps[0].spans[0].stack.as_ref().unwrap();
        assert_eq!(
            (stack.top.as_str(), stack.bottom.as_str()),
            ("+0.1", "-0.1")
        );
    }

    /// A first-line indent; a hanging one with a list's marker before a
    /// tab: the marker at the left side, the item at the left indent, its
    /// wrapped line there too.
    #[test]
    fn indents_and_a_list_item() {
        let h = 2.0;
        let l = laid(&mtext("\\pxi1,l2;one", h, 0.0, 1));
        assert!(near(l.runs[0].at[0], 6.0));

        let wrap = 4.0 + text_width("aaa bbb", h) - 0.01;
        let l = laid(&mtext("\\pxi-2,l2,t2;1.^Iaaa bbb", h, wrap, 1));
        assert_eq!(shown(&l), ["1.", "aaa", "bbb"]);
        assert!(near(l.runs[0].at[0], 0.0));
        assert!(near(l.runs[1].at[0], 4.0));
        assert!(near(l.runs[2].at[0], 4.0));
        assert!(near(l.runs[1].at[1], -h));
        assert!(near(l.runs[2].at[1], -h - h * LINE_PITCH));

        // A numbered list: each paragraph's marker and item, the
        // properties holding for the next paragraph.
        let l = laid(&mtext("\\pxi-3,l3,t3;1.^IOne\\P2.^ITwo", h, 0.0, 1));
        assert_eq!(shown(&l), ["1.", "One", "2.", "Two"]);
        assert!(near(l.runs[2].at[0], 0.0) && near(l.runs[3].at[0], 6.0));
    }

    /// Left, right, center and decimal tab stops; past the paragraph's
    /// stops, every four heights.
    #[test]
    fn tab_stops_place_what_follows_them() {
        let l = laid(&mtext("\\pxtr10,c20,d30;^Iab^Icd^I1.25", 1.0, 0.0, 1));
        assert_eq!(shown(&l), ["ab", "cd", "1.25"]);
        assert!(near(l.runs[0].at[0], 10.0 - text_width("ab", 1.0)));
        assert!(near(l.runs[1].at[0], 20.0 - text_width("cd", 1.0) / 2.0));
        assert!(near(l.runs[2].at[0], 30.0 - text_width("1", 1.0)));

        let l = laid(&mtext("a^Ib", 1.0, 0.0, 1));
        assert!(near(l.runs[1].at[0], 4.0));
    }

    /// The space before and after a paragraph and its own line spacing;
    /// the text's spacing style: at least grows with taller letters,
    /// exactly does not.
    #[test]
    fn spacing_before_after_and_its_styles() {
        let h = 2.0;
        let pitch = h * LINE_PITCH;
        let l = laid(&mtext("{\\pxa2;one}\\Ptwo", h, 0.0, 1));
        assert!(near(l.runs[1].at[1], -(h + pitch + 4.0)));
        let l = laid(&mtext("one\\P{\\pxb1;two}", h, 0.0, 1));
        assert!(near(l.runs[1].at[1], -(h + pitch + 2.0)));

        let l = laid(&mtext("\\pxse2;a\\Pb", h, 0.0, 1));
        assert!(near(l.runs[1].at[1], -(h + 2.0 * pitch)));
        let l = laid(&mtext("\\pxsa1.5;a\\P{\\H2x;b}", h, 0.0, 1));
        assert!(near(l.runs[1].at[1], -(h + 2.0 * pitch * 1.5)));

        let mut m = mtext("A\\P{\\H3x;B}", h, 0.0, 1);
        assert!(near(laid(&m).runs[1].at[1], -(h + 3.0 * pitch)));
        m.spacing_style = SpacingStyle::Exactly;
        assert!(near(laid(&m).runs[1].at[1], -(h + pitch)));
    }

    /// A fraction over a bar, a diagonal one beside a slash, a tolerance
    /// without a line: their parts smaller.
    #[test]
    fn three_stacks() {
        let h = 2.0;
        let l = laid(&mtext("\\S1/2;", h, 0.0, 1));
        assert_eq!(shown(&l), ["1", "2"]);
        assert!(l.runs.iter().all(|r| near(r.height, 0.7 * h)));
        assert_eq!(l.bars.len(), 1);
        let [a, b] = l.bars[0];
        assert!(near(a[1], b[1]), "a horizontal bar");
        assert!(l.runs[0].at[1] > a[1] && l.runs[1].at[1] + 0.7 * h < a[1]);

        let l = laid(&mtext("\\S1#2;", h, 0.0, 1));
        assert_eq!(shown(&l), ["1", "2"]);
        assert!(l.runs[0].at[0] < l.runs[1].at[0]);
        assert!(l.runs[0].at[1] > l.runs[1].at[1]);
        let [a, b] = l.bars[0];
        assert!(b[0] > a[0] && b[1] > a[1], "a slash");

        let l = laid(&mtext("\\S+0.1^-0.2;", h, 0.0, 1));
        assert_eq!(shown(&l), ["+0.1", "-0.2"]);
        assert!(near(l.runs[0].at[0], l.runs[1].at[0]));
        assert!(l.bars.is_empty());
    }

    /// Static columns share the lines evenly when they have no height;
    /// dynamic ones take lines until their height, a column break starts
    /// the next; reversed columns from the right.
    #[test]
    fn lines_flow_from_column_to_column() {
        let h = 2.0;
        let pitch = h * LINE_PITCH;
        let mut m = mtext("a\\Pb\\Pc\\Pd", h, 0.0, 1);
        m.columns = Some(Box::new(columns(ColumnKind::Static, 2, false)));
        let l = laid(&m);
        assert_eq!(shown(&l), ["a", "b", "c", "d"]);
        assert!(near(l.runs[2].at[0], 12.0) && near(l.runs[2].at[1], l.runs[0].at[1]));
        assert!(near(l.size[0], 22.0) && near(l.size[1], h + pitch));
        assert_eq!(l.column_starts, vec![(0, true), (2, true)]);

        let mut m = mtext("a\\Pb\\Pc", h, 0.0, 1);
        m.defined_height = 8.0;
        m.columns = Some(Box::new(columns(ColumnKind::Dynamic, 1, true)));
        assert!(h + 2.0 * pitch + DESCENT * h > 8.0);
        let l = laid(&m);
        assert!(near(l.runs[1].at[0], 0.0) && near(l.runs[2].at[0], 12.0));
        assert!(near(l.runs[2].at[1], -h));
        assert!(near(l.size[1], 8.0));

        // A manual height per column.
        let mut c = columns(ColumnKind::Dynamic, 2, false);
        c.heights = vec![4.0, 100.0];
        m.columns = Some(Box::new(c));
        let l = laid(&m);
        assert!(near(l.runs[1].at[0], 12.0) && near(l.runs[2].at[0], 12.0));

        let mut m = mtext("a\\Nb", h, 0.0, 1);
        m.defined_height = 100.0;
        m.columns = Some(Box::new(columns(ColumnKind::Dynamic, 1, true)));
        assert!(near(laid(&m).runs[1].at[0], 12.0));

        let mut m = mtext("a\\Pb", h, 0.0, 1);
        let mut c = columns(ColumnKind::Static, 2, false);
        c.reversed = true;
        m.columns = Some(Box::new(c));
        let l = laid(&m);
        assert!(near(l.runs[0].at[0], 12.0) && near(l.runs[1].at[0], 0.0));
    }

    /// A mask reaches past the box by its offset factor less one, in
    /// heights; its flags say its fill.
    #[test]
    fn a_mask_s_border_and_flags() {
        let mask = Mask::default();
        assert!(near(mask.border(2.0), 1.0));
        assert_eq!(mask.flags(), 3);
        let own = Mask {
            color: Some(crate::entity::Color::Index(1)),
            offset: 1.0,
            frame: true,
        };
        assert!(near(own.border(2.0), 0.0));
        assert_eq!(own.flags(), 17);
        let l = laid(&mtext("one", 2.0, 10.0, 1));
        let grown = l.grown_corners(1.0);
        assert!(near(grown[0][0], l.min[0] - 1.0) && near(grown[0][1], l.min[1] - 1.0));
        assert!(near(grown[2][0], l.min[0] + l.size[0] + 1.0));
    }

    /// A list of a thousand paragraphs is laid out once, each item a
    /// marker and a text.
    #[test]
    fn a_long_list_is_laid_out() {
        let items: Vec<String> = (1..=1000).map(|i| format!("•^Iitem {i}")).collect();
        let text = format!("\\pxi-3,l3,t3;{}", items.join("\\P"));
        let l = laid(&mtext(&text, 2.0, 50.0, 1));
        assert_eq!(l.runs.len(), 2000);
        assert!(near(l.runs[1998].at[0], 0.0) && near(l.runs[1999].at[0], 6.0));
    }
}
