// SPDX-License-Identifier: MIT
//! The shape fonts' tests (mitcad#4903): a text font, a Unicode font, a
//! big font and an extended big font compiled from source and written
//! here as compiled files (the tests' own writer, from the layouts the
//! reader's comments give), read back the same; every pen code drawn;
//! texts measured as each kind of font defines them, with the width
//! factor, obliquing angle, backward, upside down and fitting; damaged
//! files refused; the font folders, the font map, the alternatives and
//! the default font standing in for missing fonts; MitCad's own font.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// A text font: `above` 10, `below` 2; I (a 10-unit stroke up, advance 4),
/// L (down and along, advance 8), a space of 6, the degree sign at 127 (a
/// circle of radius 1) and J drawing I as a subshape.
const NORMAL: &str = "; SPDX-License-Identifier: MIT
*0,4,Test Normal
10,2,0,0
*32,5,space
2,8,(6,0),0
*73,6,ui
0A4,2,8,(4,-10),0
*76,12,ul
2,8,(0,10),1,0AC,060,2,8,(2,0),0
*74,3,uj
7,73,0
*127,13,degree
2,8,(1,8),1,10,(1,0),2,8,(3,-8),0
";

/// A Unicode font: `above` 10; I, a space, Ä made of I and a dot over it,
/// and the empty set sign (a circle of radius 3, advance 6).
const UNICODE: &str = "; SPDX-License-Identifier: MIT
*UNIFONT,6,Test Unicode
10,2,0,0,0,0
*00020,5,space
2,8,(6,0),0
*00049,6,ui
0A4,2,8,(4,-10),0
*000C4,14,adieresis
7,(0,049),2,8,(-2,12),1,014,2,8,(2,-13),0
*02205,13,emptyset
2,8,(5,5),1,10,(3,0),2,8,(1,-5),0
";

/// A Japanese big font: `above` 10; 漢 (0x8ABF) a 10-unit stroke along,
/// advance 12.
const BIG: &str = "; SPDX-License-Identifier: MIT
*BIGFONT 2,2,081,09F,0E0,0FC
*0,4,Test Big
10,2,0,0
*08ABF,6,kan
0A0,2,8,(2,0),0
";

/// An extended big font: character height 10, width 10; 0x8140 draws
/// 0x8141 (a 10-unit stroke) placed at (0, 0) half as wide.
const EXTENDED: &str = "; SPDX-License-Identifier: MIT
*BIGFONT 2,1,081,09F
*0,5,Test Extended
10,0,0,10,0
*08140,13,placed
7,0,(081,041),0,0,5,10,2,8,(10,0),0
*08141,2,part
0A0,0
";

fn compiled(source: &str) -> ShapeFont {
    compile_shp(source).unwrap_or_else(|e| panic!("{e}"))
}

/// A shape source of one shape, number 1, from its bytes.
fn one_shape(bytes: &str) -> ShapeFont {
    let count = bytes
        .split(',')
        .map(|t| t.trim().trim_matches(|c| c == '(' || c == ')').trim())
        .filter(|t| !t.is_empty())
        .count();
    compiled(&format!("*1,{count},probe\n{bytes}\n"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near_point(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

// The tests' own writer of compiled files.

fn record(name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut out = name.as_bytes().to_vec();
    out.push(0);
    out.extend_from_slice(bytes);
    out
}

fn head(kind: &str) -> Vec<u8> {
    format!("Test-86 {kind} 1.0\r\n\x1a").into_bytes()
}

fn header_bytes(font: &ShapeFont) -> Vec<u8> {
    match (font.kind, font.width) {
        (FontKind::Unicode, _) => vec![
            font.above,
            font.below,
            font.modes,
            font.encoding,
            font.embedding,
            0,
        ],
        (FontKind::Big, Some(width)) => vec![font.above, 0, font.modes, width, 0],
        _ => vec![font.above, font.below, font.modes, 0],
    }
}

fn write_shx(font: &ShapeFont) -> Vec<u8> {
    let codes = font.codes();
    let header = record(&font.name, &header_bytes(font));
    let shapes: Vec<(u16, Vec<u8>)> = codes
        .iter()
        .map(|code| {
            let s = font.shape(*code).unwrap();
            (*code as u16, record(&s.name, &s.bytes))
        })
        .collect();
    match font.kind {
        FontKind::Shapes => {
            let mut out = head("shapes");
            let mut records: Vec<(u16, Vec<u8>)> = Vec::new();
            if font.has_header {
                records.push((0, header));
            }
            records.extend(shapes);
            let first = records.first().map_or(0, |r| r.0);
            let last = records.last().map_or(0, |r| r.0);
            for v in [first, last, records.len() as u16] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for (code, rec) in &records {
                out.extend_from_slice(&code.to_le_bytes());
                out.extend_from_slice(&(rec.len() as u16).to_le_bytes());
            }
            for (_, rec) in &records {
                out.extend_from_slice(rec);
            }
            out
        }
        FontKind::Unicode => {
            let mut out = head("unifont");
            out.extend_from_slice(&(shapes.len() as u32 + 1).to_le_bytes());
            out.extend_from_slice(&(header.len() as u16).to_le_bytes());
            out.extend_from_slice(&header);
            for (code, rec) in &shapes {
                out.extend_from_slice(&code.to_le_bytes());
                out.extend_from_slice(&(rec.len() as u16).to_le_bytes());
                out.extend_from_slice(rec);
            }
            out
        }
        FontKind::Big => {
            let mut out = head("bigfont");
            let mut records: Vec<(u16, Vec<u8>)> = vec![(0, header)];
            records.extend(shapes);
            let index_start = out.len() + 6 + 4 * font.ranges.len();
            let mut offset = index_start + 8 * records.len();
            for v in [0u16, records.len() as u16, font.ranges.len() as u16] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for (first, last) in &font.ranges {
                out.extend_from_slice(&first.to_le_bytes());
                out.extend_from_slice(&last.to_le_bytes());
            }
            for (code, rec) in &records {
                out.extend_from_slice(&code.to_le_bytes());
                out.extend_from_slice(&(rec.len() as u16).to_le_bytes());
                out.extend_from_slice(&(offset as u32).to_le_bytes());
                offset += rec.len();
            }
            for (_, rec) in &records {
                out.extend_from_slice(rec);
            }
            out
        }
    }
}

fn fonts_of(main: ShapeFont, big: Option<ShapeFont>) -> StyleFonts {
    let big = big.map(Arc::new);
    let encoding = big
        .as_deref()
        .map(BigEncoding::guess)
        .unwrap_or(BigEncoding::ShiftJis);
    StyleFonts {
        main: Arc::new(main),
        big,
        encoding,
    }
}

// Reading and compiling.

#[test]
fn a_text_font_compiles_with_its_header_and_shapes() {
    let font = compiled(NORMAL);
    assert_eq!(font.kind, FontKind::Shapes);
    assert!(font.has_header);
    assert_eq!(font.name, "Test Normal");
    assert_eq!((font.above, font.below, font.modes), (10, 2, 0));
    assert_eq!(font.codes(), vec![32, 73, 74, 76, 127]);
    assert_eq!(font.shape_named("UL"), Some(76));
    assert_eq!(font.shape(73).unwrap().bytes, vec![0xA4, 2, 8, 4, 0xF6, 0]);
}

#[test]
fn each_kind_of_compiled_file_reads_as_its_source() {
    for source in [NORMAL, UNICODE, BIG, EXTENDED] {
        let font = compiled(source);
        let read = read_shx(&write_shx(&font)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read, font, "{}", font.name);
    }
    let unicode = compiled(UNICODE);
    assert_eq!(unicode.kind, FontKind::Unicode);
    assert_eq!(unicode.above, 10);
    let big = compiled(BIG);
    assert_eq!(big.kind, FontKind::Big);
    assert_eq!(big.ranges, vec![(0x81, 0x9F), (0xE0, 0xFC)]);
    assert!(big.is_lead_byte(0x8A) && !big.is_lead_byte(0x41));
    let extended = compiled(EXTENDED);
    assert_eq!(extended.width, Some(10));
    assert_eq!(extended.above, 10);
}

#[test]
fn a_shape_file_without_a_header_is_no_text_font() {
    let shapes = compiled("*1,3,track\n040,020,0\n*2,2,dot\n010,0\n");
    assert!(!shapes.has_header);
    assert_eq!(shapes.shape_named("DOT"), Some(2));
    let read = read_shx(&write_shx(&shapes)).unwrap();
    assert_eq!(read, shapes);
    // A line type's shape at scale 2, turned a quarter, at (10, 0).
    let outline = shapes
        .shape_outline(1, 2.0, std::f64::consts::FRAC_PI_2, [10.0, 0.0])
        .unwrap();
    let last = *outline[0].last().unwrap();
    assert!(near_point(last, [10.0, 12.0]), "{last:?}");
}

#[test]
fn damaged_files_are_refused_in_words() {
    assert!(read_shx(b"no mark here").is_err());
    assert!(read_shx(b"Test-86 pictures 1.0\r\n\x1a").is_err());
    let mut bytes = write_shx(&compiled(NORMAL));
    bytes.truncate(bytes.len() - 3);
    let err = read_shx(&bytes).unwrap_err();
    assert!(err.to_string().contains("ends inside"), "{err}");
    // A big font's entry outside the file is left out.
    let mut big = write_shx(&compiled(BIG));
    let at = big.len() - 7;
    big.truncate(at);
    let read = read_shx(&big).unwrap();
    assert!(read.shape(0x8ABF).is_none());
    // Sources: a wrong count, no end, bytes before a shape.
    assert!(compile_shp("*1,3,a\n010,0\n").is_err());
    assert!(compile_shp("*1,1,a\n010\n").is_err());
    assert!(compile_shp("010,0\n").is_err());
    assert!(compile_shp("*1,2,a\n999,0\n").is_err());
    let err = compile_shp("; one\n*1,3,a\n010,0\n").unwrap_err();
    assert!(err.to_string().starts_with("line 2:"), "{err}");
}

// The pen.

#[test]
fn vectors_go_by_length_and_direction() {
    let g = one_shape("021,02F,0").glyph(1, false).unwrap();
    assert_eq!(g.strokes, vec![vec![[0.0, 0.0], [2.0, 1.0], [4.0, 0.0]]]);
    assert!(near_point(g.advance, [4.0, 0.0]));
}

#[test]
fn pen_up_and_down_split_strokes_and_scale_multiplies_and_divides() {
    let g = one_shape("4,2,014,3,2,014,2,020,1,010,0")
        .glyph(1, false)
        .unwrap();
    assert_eq!(g.strokes.len(), 2);
    assert_eq!(g.strokes[0], vec![[0.0, 0.0], [0.0, 2.0], [0.0, 3.0]]);
    assert_eq!(g.strokes[1], vec![[2.0, 3.0], [3.0, 3.0]]);
}

#[test]
fn push_and_pop_return_without_drawing() {
    let g = one_shape("5,020,6,044,0").glyph(1, false).unwrap();
    assert_eq!(
        g.strokes,
        vec![vec![[0.0, 0.0], [2.0, 0.0]], vec![[0.0, 0.0], [0.0, 4.0]]]
    );
    // A pop with nothing pushed is ignored.
    assert!(one_shape("6,010,0").glyph(1, false).is_some());
}

#[test]
fn moves_by_bytes() {
    let g = one_shape("8,(1,-1),9,(1,1),(2,0),(0,0),0")
        .glyph(1, false)
        .unwrap();
    assert_eq!(
        g.strokes,
        vec![vec![[0.0, 0.0], [1.0, -1.0], [2.0, 0.0], [4.0, 0.0]]]
    );
}

#[test]
fn octant_arcs_and_fractional_arcs() {
    // A whole circle of radius 2 from angle 0: back where it started.
    let g = one_shape("10,(2,0),0").glyph(1, false).unwrap();
    let b = g.bounds().unwrap();
    assert!(
        near_point(b.min, [-4.0, -2.0]) && near_point(b.max, [0.0, 2.0]),
        "{b:?}"
    );
    assert!(near_point(g.advance, [0.0, 0.0]), "{:?}", g.advance);
    // Two octants from octant 1, counterclockwise, radius 3: from 45° to
    // 135°.
    let g = one_shape("10,(3,012),0").glyph(1, false).unwrap();
    let c = [
        -3.0 * 45f64.to_radians().cos(),
        -3.0 * 45f64.to_radians().sin(),
    ];
    let end = [
        c[0] + 3.0 * 135f64.to_radians().cos(),
        c[1] + 3.0 * 135f64.to_radians().sin(),
    ];
    assert!(near_point(g.advance, end), "{:?}", g.advance);
    // Clockwise: the sign.
    let g = one_shape("10,(3,-012),0").glyph(1, false).unwrap();
    let end = [
        c[0] + 3.0 * (-45f64).to_radians().cos(),
        c[1] + 3.0 * (-45f64).to_radians().sin(),
    ];
    assert!(near_point(g.advance, end), "{:?}", g.advance);
    // From about 55° to about 100°, radius 3: offsets of 56 256ths of an
    // octant.
    let g = one_shape("11,(56,56,0,3,012),0").glyph(1, false).unwrap();
    let (a0, a1) = (
        (45.0 + 56.0 / 256.0 * 45.0f64).to_radians(),
        (90.0 + 56.0 / 256.0 * 45.0f64).to_radians(),
    );
    let c = [-3.0 * a0.cos(), -3.0 * a0.sin()];
    let end = [c[0] + 3.0 * a1.cos(), c[1] + 3.0 * a1.sin()];
    assert!(near_point(g.advance, end), "{:?}", g.advance);
}

#[test]
fn bulge_arcs() {
    // Up 4 as a half circle counterclockwise: out to x 2.
    let g = one_shape("12,(0,4,127),0").glyph(1, false).unwrap();
    let b = g.bounds().unwrap();
    assert!(near(b.max[0], 2.0) && near(b.min[0], 0.0), "{b:?}");
    assert!(near_point(g.advance, [0.0, 4.0]));
    // Two, the second clockwise, then a straight one.
    let g = one_shape("13,(0,4,127),(0,4,-127),(4,0,0),(0,0),0")
        .glyph(1, false)
        .unwrap();
    let b = g.bounds().unwrap();
    assert!(near(b.max[0], 4.0) && near(b.min[0], -2.0), "{b:?}");
    assert!(near_point(g.advance, [4.0, 8.0]));
}

#[test]
fn a_subshape_draws_on_with_the_pen() {
    let font = compiled(NORMAL);
    assert_eq!(font.glyph(74, false), font.glyph(73, false));
}

#[test]
fn vertical_only_commands_run_for_vertical_text() {
    let font = one_shape("14,8,(2,0),014,0");
    let flat = font.glyph(1, false).unwrap();
    assert_eq!(flat.strokes, vec![vec![[0.0, 0.0], [0.0, 1.0]]]);
    let upright = font.glyph(1, true).unwrap();
    assert_eq!(
        upright.strokes,
        vec![vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0]]]
    );
}

#[test]
fn an_extended_big_font_places_its_parts() {
    let font = compiled(EXTENDED);
    let g = font.glyph(0x8140, false).unwrap();
    assert_eq!(g.strokes, vec![vec![[0.0, 0.0], [5.0, 0.0]]]);
    assert!(near_point(g.advance, [10.0, 0.0]));
}

// Texts measured as each kind of font defines them.

#[test]
fn a_text_font_measures_its_shapes() {
    let fonts = fonts_of(compiled(NORMAL), None);
    let text = outline_text(&fonts, "LIL", &TextShape::new(10.0));
    assert!(near(text.width(), 20.0), "{}", text.width());
    assert_eq!(text.missing, 0);
    assert_eq!(text.strokes.len(), 3);
    // Half the height: half as wide; the width factor 2: twice.
    assert!(near(
        measure_text(&fonts, "LIL", &TextShape::new(5.0)),
        10.0
    ));
    let mut wide = TextShape::new(10.0);
    wide.width_factor = 2.0;
    assert!(near(measure_text(&fonts, "LIL", &wide), 40.0));
    // A space, the degree sign at 127, a character the font has not.
    let text = outline_text(&fonts, "I °Z", &TextShape::new(10.0));
    assert_eq!(text.missing, 1);
    assert!(
        near(text.width(), 4.0 + 6.0 + 4.0 + 5.0),
        "{}",
        text.width()
    );
}

#[test]
fn a_unicode_font_measures_by_code_points() {
    let fonts = fonts_of(compiled(UNICODE), None);
    let shape = TextShape::new(20.0);
    let text = outline_text(&fonts, "IÄ\u{2300}", &shape);
    assert_eq!(text.missing, 0, "the diameter sign is the empty set's");
    assert!(
        near(text.width(), 2.0 * (4.0 + 4.0 + 6.0)),
        "{}",
        text.width()
    );
    // Ä: I and its dot, 13 units up.
    let b = text.bounds.unwrap();
    assert!(near(b.max[1], 26.0), "{b:?}");
}

#[test]
fn a_big_font_draws_asian_characters_by_their_code_page() {
    assert_eq!(BigEncoding::ShiftJis.code('漢'), Some(0x8ABF));
    assert_eq!(BigEncoding::Gbk.code('汉'), Some(0xBABA));
    assert_eq!(
        BigEncoding::from_codepage("ANSI_932"),
        Some(BigEncoding::ShiftJis)
    );
    assert_eq!(BigEncoding::from_codepage("ANSI_1252"), None);
    let big = compiled(BIG);
    assert_eq!(BigEncoding::guess(&big), BigEncoding::ShiftJis);
    let fonts = fonts_of(compiled(NORMAL), Some(big));
    let text = outline_text(&fonts, "L漢I", &TextShape::new(10.0));
    assert_eq!(text.missing, 0);
    assert!(near(text.width(), 8.0 + 12.0 + 4.0), "{}", text.width());
    // Without the big font the character is counted, not drawn.
    let fonts = fonts_of(compiled(NORMAL), None);
    let text = outline_text(&fonts, "L漢I", &TextShape::new(10.0));
    assert_eq!(text.missing, 1);
}

#[test]
fn oblique_backward_upside_down_and_fitted_texts() {
    let fonts = fonts_of(compiled(NORMAL), None);
    let mut slanted = TextShape::new(10.0);
    slanted.oblique = std::f64::consts::FRAC_PI_4;
    let text = outline_text(&fonts, "I", &slanted);
    assert!(near_point(*text.strokes[0].last().unwrap(), [10.0, 10.0]));
    assert!(near(text.width(), 4.0), "the slant leaves the advance");
    let mut backward = TextShape::new(10.0);
    backward.backward = true;
    let text = outline_text(&fonts, "LI", &backward);
    assert!(near(text.end[0], -12.0));
    assert!(text.bounds.unwrap().max[0] <= 0.0);
    let mut upside_down = TextShape::new(10.0);
    upside_down.upside_down = true;
    let text = outline_text(&fonts, "LI", &upside_down);
    assert!(near(text.bounds.unwrap().min[1], -10.0) && text.bounds.unwrap().max[1] <= 0.0);
    // Fitted to 30: half as wide again.
    let factor = fit_width_factor(&fonts, "LIL", &TextShape::new(10.0), 30.0);
    assert!(near(factor, 1.5), "{factor}");
    // Placed: turned a quarter about its start, then moved.
    let text = outline_text(&fonts, "I", &TextShape::new(10.0));
    let placed = text.placed([100.0, 0.0], std::f64::consts::FRAC_PI_2);
    assert!(near_point(*placed[0].last().unwrap(), [90.0, 0.0]));
}

// MitCad's own font.

#[test]
fn mitcad_lines_compiles_with_every_printable_character() {
    let font = FontLibrary::builtin();
    assert_eq!(font.kind, FontKind::Unicode);
    assert_eq!(font.name, "MitCad Lines");
    assert_eq!((font.above, font.below), (12, 4));
    for code in 0x20..=0x7E_u32 {
        assert!(font.glyph(code, false).is_some(), "{code:#x}");
    }
    let fonts = StyleFonts {
        main: font.clone(),
        big: None,
        encoding: BigEncoding::ShiftJis,
    };
    // H, E and O are 8 wide, L 7, each with 2 between.
    let shape = TextShape::new(12.0);
    assert!(near(measure_text(&fonts, "HELLO", &shape), 48.0));
    let text = outline_text(
        &fonts,
        "\u{B0}\u{B1}\u{2300}\u{C4}\u{D6}\u{E5}\u{E9} \u{B5}\u{D7}\u{D8}\u{F8}",
        &shape,
    );
    assert_eq!(text.missing, 0);
    // Ä's dots above the capitals.
    let a = font.glyph(0xC4, false).unwrap();
    assert!(a.bounds().unwrap().max[1] > 12.0);
    assert!(near_point(a.advance, [10.0, 0.0]));
}

// The library: font folders, the font map, alternatives and the default.

fn temp_folder(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mitcad-shx-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(folder: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(folder.join(name), bytes).unwrap();
}

#[test]
fn font_keys_and_the_font_map() {
    assert_eq!(font_key("ROMANS").as_deref(), Some("romans.shx"));
    assert_eq!(
        font_key(" C:\\Fonts\\Isocp.SHX ").as_deref(),
        Some("isocp.shx")
    );
    assert_eq!(
        font_key("/usr/share/fonts/mine.shp").as_deref(),
        Some("mine.shp")
    );
    assert_eq!(font_key("arial.ttf"), None);
    assert_eq!(font_key(""), None);
    let (map, problems) = FontMap::parse("# mine\nromans.shx;simplex.shx\nnot a line\nTXT;ISOCP\n");
    assert_eq!(map.len(), 2);
    assert_eq!(map.get("romans.shx"), Some("simplex.shx"));
    assert_eq!(map.get("txt.shx"), Some("isocp.shx"));
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("Line 3 "), "{}", problems[0]);
}

#[test]
fn missing_fonts_are_substituted_step_by_step() {
    let folder = temp_folder("library");
    let normal = compiled(NORMAL);
    // A source font, a compiled one in another case, an unreadable one.
    write(&folder, "mine.shp", NORMAL.as_bytes());
    write(&folder, "Romans.SHX", &write_shx(&normal));
    write(&folder, "broken.shx", b"not a font");
    write(&folder, "extfont.shx", &write_shx(&compiled(BIG)));
    let library = FontLibrary::new();
    let (map, _) = FontMap::parse("gone.shx;mine.shx\n");
    library.configure(vec![folder.clone()], map);

    let found = library.resolve("Mine", FontRole::Text).unwrap();
    assert_eq!(found.by, ResolvedBy::Found);
    assert!(!found.substituted());
    assert_eq!(
        found.file.as_deref(),
        Some(folder.join("mine.shp").as_path())
    );
    assert_eq!(found.font.as_deref(), Some(&normal));

    let mapped = library.resolve("gone.shx", FontRole::Text).unwrap();
    assert_eq!(
        (mapped.by, mapped.used_name()),
        (ResolvedBy::Map, Some("mine.shx"))
    );

    let alternative = library.resolve("simplex.shx", FontRole::Text).unwrap();
    assert_eq!(alternative.by, ResolvedBy::Table);
    assert_eq!(alternative.used.as_deref(), Some("romans.shx"));
    let file = alternative.file.unwrap();
    let name = file.file_name().unwrap().to_string_lossy().to_lowercase();
    assert_eq!(name, "romans.shx");

    // No alternative and no default font: MitCad's own.
    let default = library.resolve("nothing.shx", FontRole::Text).unwrap();
    assert_eq!(default.by, ResolvedBy::Default);
    assert_eq!(default.used_name(), Some(BUILTIN_FONT));
    assert!(default.file.is_none());
    assert_eq!(
        default.font.as_deref().map(|f| f.kind),
        Some(FontKind::Unicode)
    );

    let broken = library.resolve("broken.shx", FontRole::Text).unwrap();
    assert_eq!(broken.by, ResolvedBy::Default);
    assert!(broken.unreadable.is_some());

    // Big fonts: the same code page's alternative, else nothing.
    let big = library.resolve("bigfont.shx", FontRole::Big).unwrap();
    assert_eq!(
        (big.by, big.used.as_deref()),
        (ResolvedBy::Table, Some("extfont.shx"))
    );
    let missing = library.resolve("gbcbig.shx", FontRole::Big).unwrap();
    assert_eq!(missing.by, ResolvedBy::Missing);
    assert!(missing.font.is_none() && missing.substituted());
    // A line type's shape file has no stand-in.
    let shapes = library.resolve("ltypeshp.shx", FontRole::Shapes).unwrap();
    assert_eq!(shapes.by, ResolvedBy::Missing);

    // Outline fonts and the drawing's own font are no shape fonts.
    assert!(library.resolve("arial.ttf", FontRole::Text).is_none());
    assert!(library.style_fonts("", "", None).is_none());

    // A style's fonts: its big font's ranges give the code page.
    let style = library.style_fonts("mine", "extfont", None).unwrap();
    assert_eq!(style.encoding, BigEncoding::ShiftJis);
    assert!(style.big.is_some());
    assert!(near(
        measure_text(&style, "L漢", &TextShape::new(10.0)),
        20.0
    ));

    // The default font once it is there.
    write(&folder, "simplex.shx", &write_shx(&normal));
    let (map, _) = FontMap::parse("");
    library.configure(vec![folder.clone()], map);
    let default = library.resolve("nothing.shx", FontRole::Text).unwrap();
    assert_eq!(
        (default.by, default.used_name()),
        (ResolvedBy::Default, Some(DEFAULT_FONT))
    );
    // MitCad's own font by its file name.
    let own = library.resolve(BUILTIN_FILE, FontRole::Text).unwrap();
    assert_eq!(own.by, ResolvedBy::Found);
    let _ = std::fs::remove_dir_all(&folder);
}
