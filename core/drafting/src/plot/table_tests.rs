// SPDX-License-Identifier: MIT
//! Plot style table files in the shape real ones have (mitcad#5035): the
//! tables another program installs were read and compared with what
//! their text says; these tables are written here in the same shape, for
//! what the real ones showed (a color chosen by index, 0xC3 in its top
//! byte, with its `mode_color` beside it; the colors' names listed in
//! `aci_table`; a weight table shown in inches) and for two things the
//! format allows that none of them had (a text value ending in a brace,
//! letters of the Windows Latin code page). The corpus test reads every
//! table under `MITCAD_PLOT_STYLES`.

use std::path::{Path, PathBuf};

use super::*;

/// A table file: the format's first line, the codec's name, a check sum
/// (not checked), the text's length, the compressed length and the zlib
/// stream of `text`'s bytes.
fn file_of(kind: &str, text: &[u8]) -> Vec<u8> {
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(text, 6);
    let mut out = format!("PIAFILEVERSION_2.0,{kind}VER1,compress\r\npmzlibcodec").into_bytes();
    out.extend_from_slice(&0x1234_5678_u32.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    out
}

/// A style block as the files write one: its color as a signed number,
/// `mode_color` the same, every field in the files' order.
fn style(n: usize, name: &str, color: u32, policy: u8, screen: u8) -> String {
    let color = color as i32;
    format!(
        " {n}{{\n  name=\"{name}\n  localized_name=\"{name}\n  description=\"\n  color={color}\n  \
         mode_color={color}\n  color_policy={policy}\n  physical_pen_number=0\n  \
         virtual_pen_number=0\n  screen={screen}\n  linepattern_size=0.5\n  linetype=31\n  \
         adaptive_linetype=TRUE\n  lineweight=0\n  fill_style=73\n  end_style=4\n  \
         join_style=5\n }}\n"
    )
}

/// The weight table every real table ends with, written as the files
/// write it (`0=0.0`).
fn weight_table() -> String {
    let mut text = String::from("custom_lineweight_table{\n");
    for (i, w) in DEFAULT_LINEWEIGHTS.iter().enumerate() {
        text += &format!(" {i}={w:?}\n");
    }
    text += "}\n";
    text
}

/// A named table whose colors were chosen from the indexed ones: black is
/// 0xC3000000 and plots black (it was read as the object's own color
/// before mitcad#5035), white's bytes with the same marker keep the
/// object's own; its weight table shown in inches still holds
/// millimeters.
#[test]
fn a_color_chosen_by_index_plots_in_its_red_green_and_blue() {
    let mut text = String::from(
        "description=\"\naci_table_available=FALSE\nscale_factor=1.0\napply_factor=FALSE\n\
         custom_lineweight_display_units=1\nplot_style{\n",
    );
    text += &style(0, "Normal", OBJECT_COLOR_INDEXED, 1, 100);
    text += &style(1, "Black", 0xC300_0000, 2, 100);
    text += &style(2, "Faint", 0xC300_0000, 3, 40);
    text += &style(3, "Dithered", 0xC300_0000, 5, 70);
    text += &style(4, "Own gray", OBJECT_COLOR_INDEXED, 3, 100);
    text += "}\n";
    text += &weight_table();
    let t = read_table(&file_of("STB", text.as_bytes()), "indexed.stb").unwrap();
    assert_eq!(t.kind, TableKind::Named);
    assert_eq!(t.styles.len(), 5);
    let normal = t.by_name(NORMAL).unwrap();
    assert_eq!(normal.color, None);
    assert_eq!(normal.color_of(Some([255, 0, 0])), Some([255, 0, 0]));
    let black = t.by_name("Black").unwrap();
    assert_eq!(black.color, Some([0, 0, 0]));
    assert!(black.grayscale);
    assert_eq!(black.color_of(Some([255, 0, 0])), Some([0, 0, 0]));
    let faint = t.by_name("Faint").unwrap();
    assert_eq!(faint.screening, 40);
    assert_eq!(faint.color_of(Some([255, 0, 0])), Some([153, 153, 153]));
    let dithered = t.by_name("Dithered").unwrap();
    assert_eq!(dithered.color, Some([0, 0, 0]));
    assert!(!dithered.grayscale, "5 is 1 and 4, without gray's 2");
    assert_eq!(dithered.screening, 70);
    let own = t.by_name("own GRAY").unwrap();
    assert_eq!(own.color, None);
    assert!(own.grayscale);
    assert_eq!(own.color_of(Some([0, 0, 255])), Some([29, 29, 29]));
    assert!(t.styles.iter().all(|s| s.lineweight.is_none()));
    assert!(t.styles.iter().all(|s| s.linetype.is_none()));

    // The same colors in a color-dependent table, its colors' names
    // listed first in `aci_table` as the files list them.
    let mut text = String::from(
        "description=\"\naci_table_available=TRUE\nscale_factor=1.0\napply_factor=FALSE\n\
         custom_lineweight_display_units=0\naci_table{\n",
    );
    for i in 0..255 {
        text += &format!(" {i}=\"Color_{}\n", i + 1);
    }
    text += "}\nplot_style{\n";
    for i in 0..255 {
        let color = if i == 0 { u32::MAX } else { 0xC300_0000 };
        text += &style(i, &format!("Color_{}", i + 1), color, 5, 100);
    }
    text += "}\n";
    text += &weight_table();
    let t = read_table(&file_of("CTB", text.as_bytes()), "indexed.ctb").unwrap();
    assert_eq!(t.kind, TableKind::Color);
    assert_eq!(t.styles.len(), 255);
    assert_eq!(t.by_index(1).unwrap().color, None);
    assert_eq!(t.by_index(2).unwrap().color, Some([0, 0, 0]));
    assert_eq!(t.by_index(255).unwrap().name, "Color_255");
    // A plain true color, 0xFF in the top byte, is its red, green and blue.
    assert_eq!(style_color(Some("-65536")), Some([255, 0, 0]));
    assert_eq!(style_color(Some("-1")), None);
    assert_eq!(style_color(Some("-1006632961")), None);
}

/// A text value may end in a brace, and the text's letters are the
/// Windows Latin code page's (0x80 is the euro sign there).
#[test]
fn a_value_ending_in_a_brace_and_the_latin_code_page() {
    let mut text = String::from("description=\"Pens {\naci_table_available=FALSE\n");
    text += "plot_style{\n";
    text += &style(0, "Normal", u32::MAX, 1, 100);
    text += &style(1, "Café € {", 0xFF00_0000, 5, 100);
    text += "}\n";
    text += &weight_table();
    let (bytes, _, unmapped) = WINDOWS_1252.encode(&text);
    assert!(!unmapped);
    assert!(bytes.contains(&0x80), "the euro sign is one byte");
    let t = read_table(&file_of("STB", &bytes), "latin.stb").unwrap();
    assert_eq!(t.description, "Pens {");
    assert_eq!(t.styles.len(), 2);
    let cafe = t.by_name("Café € {").unwrap();
    assert_eq!(cafe.color, Some([0, 0, 0]));
}

// --- The corpus -----------------------------------------------------------------

/// Whether a file is a plot style table by its extension.
fn is_table(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str());
    matches!(
        ext.map(str::to_ascii_lowercase).as_deref(),
        Some("ctb" | "stb")
    )
}

/// The `.ctb` and `.stb` files under a folder, sorted, with their paths
/// relative to it.
fn table_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if is_table(&path) {
                let relative = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((relative, path));
            }
        }
    }
    out.sort();
    out
}

/// What a table's text says of one style, read line by line apart from
/// the reader's blocks.
#[derive(Debug, Default)]
struct Said {
    name: String,
    color: Option<i64>,
    policy: i64,
    screen: Option<i64>,
    weight: Option<i64>,
    linetype: Option<i64>,
    pen: Option<i64>,
    virtual_pen: Option<i64>,
    adaptive: Option<String>,
    end: Option<i64>,
    join: Option<i64>,
    fill: Option<i64>,
}

/// The styles a table's text lists in its `plot_style` block, in order,
/// and its weight table.
fn said(text: &str) -> (Vec<Said>, Vec<(i64, f64)>) {
    let mut styles: Vec<Said> = Vec::new();
    let mut weights = Vec::new();
    let mut path: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line == "}" {
            path.pop();
            continue;
        }
        if !line.contains('=') {
            let name = line.trim_end_matches('{').trim().to_string();
            if path.len() == 1 && path[0] == "plot_style" {
                styles.push(Said::default());
            }
            path.push(name);
            continue;
        }
        let (key, value) = line.split_once('=').unwrap();
        let (key, value) = (key.trim(), value.trim());
        let number = value.parse::<i64>().ok();
        match path.first().map(String::as_str) {
            Some("plot_style") if path.len() == 2 => {
                let s = styles.last_mut().unwrap();
                match key {
                    "name" => s.name = value.trim_start_matches('"').to_string(),
                    "color" => s.color = number,
                    "color_policy" => s.policy = number.unwrap_or(0),
                    "screen" => s.screen = number,
                    "lineweight" => s.weight = number,
                    "linetype" => s.linetype = number,
                    "physical_pen_number" => s.pen = number,
                    "virtual_pen_number" => s.virtual_pen = number,
                    "adaptive_linetype" => s.adaptive = Some(value.to_string()),
                    "end_style" => s.end = number,
                    "join_style" => s.join = number,
                    "fill_style" => s.fill = number,
                    _ => {}
                }
            }
            Some("custom_lineweight_table") => {
                if let (Ok(k), Ok(w)) = (key.parse::<i64>(), value.parse::<f64>()) {
                    weights.push((k, w));
                }
            }
            _ => {}
        }
    }
    (styles, weights)
}

/// What the reader should have made of a style the text lists, with the
/// weight table the text has (the default one without).
fn expected(s: &Said, weights: &[(i64, f64)]) -> PlotStyle {
    let color = s.color.and_then(|c| {
        let c = c as u32;
        if c == u32::MAX || c == OBJECT_COLOR_INDEXED {
            None
        } else {
            Some([(c >> 16) as u8, (c >> 8) as u8, c as u8])
        }
    });
    let weight_of = |i: i64| match weights {
        [] => usize::try_from(i)
            .ok()
            .and_then(|i| DEFAULT_LINEWEIGHTS.get(i).copied()),
        _ => weights.iter().find(|(k, _)| *k == i).map(|(_, w)| *w),
    };
    let lineweight = s
        .weight
        .filter(|i| *i > 0)
        .and_then(weight_of)
        .filter(|w| *w > 0.0);
    PlotStyle {
        name: s.name.clone(),
        description: String::new(),
        color,
        grayscale: s.policy & 2 != 0,
        screening: s.screen.map_or(100, |v| v.clamp(0, 100) as u8),
        lineweight,
        linetype: s
            .linetype
            .filter(|v| (0..i64::from(OBJECT_LINETYPE)).contains(v))
            .map(|v| v as u8),
        dither: s.policy & 1 != 0,
        pen: s.pen.map_or(0, |v| v.clamp(0, 32) as u8),
        virtual_pen: s.virtual_pen.map_or(0, |v| v.clamp(0, 255) as u8),
        adaptive: s
            .adaptive
            .as_deref()
            .is_none_or(|v| !v.eq_ignore_ascii_case("FALSE")),
        line_end: s.end.map_or(LineEnd::Object, LineEnd::from_code),
        line_join: s.join.map_or(LineJoin::Object, LineJoin::from_code),
        fill: s.fill.map_or(FillStyle::Object, FillStyle::from_code),
    }
}

/// What a style plots of an object's color, line weight and line type
/// (mitcad#5225: MitCad's own tables are compared with a file of their
/// name by these alone, not by their pens, ends and fills).
fn plotted(s: &PlotStyle) -> (Option<[u8; 3]>, bool, u8, Option<f64>, Option<u8>) {
    (s.color, s.grayscale, s.screening, s.lineweight, s.linetype)
}

/// The plot style tables under `MITCAD_PLOT_STYLES` (real tables, never
/// committed; mitcad#5035): each reads, a `.ctb` as a color-dependent
/// table of 255 styles, a `.stb` as a named one with `Normal` first;
/// each style is what the table's text says of it (name, color, gray,
/// screening, line weight, line type); a table named as one of MitCad's
/// own (`monochrome.ctb`, `grayscale.ctb`) plots as MitCad's. Skipped when
/// the variable is unset.
#[test]
#[ignore = "needs the tables of MITCAD_PLOT_STYLES (the ctest core.drafting-plot-styles)"]
fn the_plot_style_tables_corpus_reads() {
    let Some(root) = std::env::var_os("MITCAD_PLOT_STYLES") else {
        eprintln!("MITCAD_PLOT_STYLES is not set: the plot style table corpus is skipped");
        return;
    };
    let root = PathBuf::from(root);
    let files = table_files(&root);
    assert!(
        !files.is_empty(),
        "no .ctb or .stb files under {}",
        root.display()
    );
    let mut failures: Vec<String> = Vec::new();
    for (relative, path) in &files {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(relative)
            .to_string();
        let bytes = std::fs::read(path).unwrap();
        let table = match read_table(&bytes, &name) {
            Ok(table) => table,
            Err(e) => {
                failures.push(format!("{relative}: not read: {e}"));
                continue;
            }
        };
        let color = name.to_ascii_lowercase().ends_with(".ctb");
        let (kind, n) = (table.kind, table.styles.len());
        let mut wrong: Vec<String> = Vec::new();
        if color && (kind != TableKind::Color || n != 255) {
            wrong.push(format!("a {kind:?} table of {n} styles"));
        }
        let normal_first = table.styles.first().is_some_and(|s| s.name == NORMAL);
        if !color && (kind != TableKind::Named || !normal_first) {
            wrong.push(format!("a {kind:?} table without Normal first"));
        }
        let text = table_text(&bytes).unwrap();
        let (styles, weights) = said(&text);
        let listed = styles.len();
        if color && listed != 255 {
            wrong.push(format!("its text lists {listed} styles"));
        }
        if listed != n {
            wrong.push(format!("{n} styles read where its text lists {listed}"));
        }
        for (i, (s, read)) in styles.iter().zip(&table.styles).enumerate() {
            let mut want = expected(s, &weights);
            want.description = read.description.clone();
            // 31 and above all plot the object's own line type.
            let mut got = read.clone();
            got.linetype = got.linetype.filter(|t| *t < OBJECT_LINETYPE);
            if got != want {
                wrong.push(format!(
                    "style {i} read as {got:?} where its text says {want:?}"
                ));
            }
        }
        if let Some(own) = PlotStyleTable::builtin(&name)
            && !own
                .styles
                .iter()
                .map(plotted)
                .eq(table.styles.iter().map(plotted))
        {
            wrong.push("it differs from MitCad's table of its name".to_string());
        }
        let count = |f: &dyn Fn(&PlotStyle) -> bool| table.styles.iter().filter(|s| f(s)).count();
        eprintln!(
            "{relative}: {:?}, {} styles: {} with a color of their own, {} gray, {} screened, \
             {} with a line weight, {} with a line type of the table",
            table.kind,
            table.styles.len(),
            count(&|s: &PlotStyle| s.color.is_some()),
            count(&|s: &PlotStyle| s.grayscale),
            count(&|s: &PlotStyle| s.screening < 100),
            count(&|s: &PlotStyle| s.lineweight.is_some()),
            count(&|s: &PlotStyle| s.linetype.is_some())
        );
        failures.extend(wrong.into_iter().map(|w| format!("{relative}: {w}")));
    }
    assert!(
        failures.is_empty(),
        "{} of {} tables misread:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}
