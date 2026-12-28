// SPDX-License-Identifier: MIT
//! Tests of plotting (mitcad#4749): plot style table files read (a
//! color-dependent and a named one, written here in the format's
//! published form), MitCad's own tables, page setups from a file's raw
//! objects, and the plot's pens through the renderer: a table's colors
//! and weights, line weights without `$LWDISPLAY`, layers not plotted,
//! locked layers not faded.

use std::sync::Arc;

use super::*;
use crate::entity::{Color, Common, EntityKind, Line, Lineweight, PlotStyleRef};
use crate::raw::{RawGroup, RawObject};
use crate::rect::Rect;
use crate::render::PenGroup;

/// A plot style table file: the format's first line, the codec's name,
/// the check sum (not checked), the text's length, the compressed
/// length and the zlib stream.
fn table_file(kind: &str, text: &str) -> Vec<u8> {
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 6);
    let mut out = format!("PIAFILEVERSION_2.0,{kind}VER1,compress\r\npmzlibcodec").into_bytes();
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    out
}

/// A style block of a table's text.
fn style_text(n: usize, name: &str, color: i64, policy: u8, screen: u8, weight: u8) -> String {
    format!(
        " {n}{{\n  name=\"{name}\n  localized_name=\"{name}\n  description=\"\n  color={color}\n  \
         color_policy={policy}\n  physical_pen_number=0\n  virtual_pen_number=0\n  \
         screen={screen}\n  linepattern_size=0.5\n  linetype=31\n  adaptive_linetype=TRUE\n  \
         lineweight={weight}\n  fill_style=73\n  end_style=4\n  join_style=5\n }}\n"
    )
}

/// A color-dependent table: color 1 plots black at 0.70, color 3 in gray
/// 0x808080 screened to half, color 5 as it is in its gray.
fn ctb_text() -> String {
    let mut text = String::from(
        "description=\"Test table\naci_table_available=TRUE\nscale_factor=1.0\n\
         apply_factor=FALSE\ncustom_lineweight_display_units=0\nplot_style{\n",
    );
    for i in 0..255 {
        let (color, policy, screen, weight) = match i {
            0 => (0xC200_0000_u32 as i32 as i64, 1, 100, 17),
            2 => (0xC280_8080_u32 as i32 as i64, 1, 50, 0),
            4 => (-1, 3, 100, 0),
            _ => (-1, 1, 100, 0),
        };
        text += &style_text(
            i,
            &format!("Color_{}", i + 1),
            color,
            policy,
            screen,
            weight,
        );
    }
    text += "}\ncustom_lineweight_table{\n";
    for (i, w) in DEFAULT_LINEWEIGHTS.iter().enumerate() {
        text += &format!(" {i}={w:.6}\n");
    }
    text += "}\n";
    text
}

/// A named table: `Normal` and `Heavy` (red, 1.00).
fn stb_text() -> String {
    let mut text = String::from(
        "description=\"Named\naci_table_available=FALSE\nscale_factor=1.0\nplot_style{\n",
    );
    text += &style_text(0, "Normal", -1, 1, 100, 0);
    text += &style_text(1, "Heavy", 0xC2FF_0000_u32 as i32 as i64, 1, 100, 20);
    text += "}\n";
    text
}

#[test]
fn a_color_dependent_table_is_read() {
    let t = read_table(&table_file("CTB", &ctb_text()), "pens.ctb").unwrap();
    assert_eq!(t.kind, TableKind::Color);
    assert_eq!(t.description, "Test table");
    assert_eq!(t.styles.len(), 255);
    let one = t.by_index(1).unwrap();
    assert_eq!(one.color, Some([0, 0, 0]));
    assert_eq!(one.lineweight, Some(0.70));
    let three = t.by_index(3).unwrap();
    assert_eq!(three.color, Some([0x80, 0x80, 0x80]));
    assert_eq!(three.screening, 50);
    assert_eq!(three.color_of(None), Some([192, 192, 192]));
    let five = t.by_index(5).unwrap();
    assert!(five.grayscale);
    assert_eq!(five.color, None);
    assert_eq!(five.color_of(Some([0, 0, 255])), Some([29, 29, 29]));
    // The other colors keep the object's.
    let nine = t.by_index(9).unwrap();
    assert_eq!(nine.color_of(Some([1, 2, 3])), Some([1, 2, 3]));
    assert_eq!(nine.lineweight, None);
    assert!(t.by_index(0).is_none());
    assert!(t.by_name("Color_1").is_none(), "a color table has no names");
    // Its text alone is read too.
    let plain = read_table(ctb_text().as_bytes(), "pens.ctb").unwrap();
    assert_eq!(plain.styles, t.styles);
}

#[test]
fn a_named_table_is_read() {
    let t = read_table(&table_file("STB", &stb_text()), "named.stb").unwrap();
    assert_eq!(t.kind, TableKind::Named);
    assert_eq!(t.styles.len(), 2);
    let heavy = t.by_name("heavy").unwrap();
    assert_eq!(heavy.color, Some([255, 0, 0]));
    assert_eq!(heavy.lineweight, Some(1.00));
    assert_eq!(t.by_name(NORMAL).unwrap().color, None);
    assert!(t.by_index(1).is_none());
}

#[test]
fn damaged_tables_are_refused_in_words() {
    let mut file = table_file("CTB", &ctb_text());
    let cut = file.len() - 40;
    file.truncate(cut);
    let e = read_table(&file, "pens.ctb").unwrap_err();
    assert!(e.contains("damaged") || e.contains("bytes long"), "{e}");
    let e = read_table(b"plot_style{\n", "x.ctb").unwrap_err();
    assert!(e.contains("not closed"), "{e}");
    let e = read_table(b"description=\"x\n", "x.ctb").unwrap_err();
    assert!(e.contains("no plot styles"), "{e}");
    let e = read_table(&[0xff, 0xfe, 0x00], "x.ctb").unwrap_err();
    assert!(e.contains("no plot style table"), "{e}");
}

#[test]
fn mitcads_own_tables() {
    for name in BUILTIN_TABLES {
        let t = PlotStyleTable::builtin(&name.to_uppercase()).unwrap();
        assert_eq!(t.name, name);
        assert_eq!(t.styles.len(), 255);
    }
    let mono = PlotStyleTable::monochrome();
    assert_eq!(
        mono.by_index(1).unwrap().color_of(Some([255, 0, 0])),
        Some([0, 0, 0])
    );
    let gray = PlotStyleTable::grayscale();
    assert_eq!(
        gray.by_index(1).unwrap().color_of(Some([255, 0, 0])),
        Some([76, 76, 76])
    );
    // Saved and read back.
    let text = serde_json::to_string(&mono).unwrap();
    assert_eq!(serde_json::from_str::<PlotStyleTable>(&text).unwrap(), mono);
}

fn raw(kind: &str, handle: u64, groups: &[(i32, &str)]) -> RawObject {
    RawObject {
        kind: kind.to_string(),
        handle: Handle(handle),
        groups: groups.iter().map(|(c, v)| RawGroup::new(*c, *v)).collect(),
    }
}

#[test]
fn page_setups_are_read_from_the_files_objects() {
    let mut d = Drafting::new();
    let settings = |name: &str| -> Vec<(i32, String)> {
        vec![
            (100, "AcDbPlotSettings".to_string()),
            (1, name.to_string()),
            (2, "PDF writer".to_string()),
            (4, "ISO_A3_(420.00_x_297.00_MM)".to_string()),
            (6, String::new()),
            (40, "5.0".to_string()),
            (41, "6.0".to_string()),
            (42, "7.0".to_string()),
            (43, "8.0".to_string()),
            (44, "297.0".to_string()),
            (45, "420.0".to_string()),
            (70, "688".to_string()),
            (72, "1".to_string()),
            (73, "1".to_string()),
            (74, "5".to_string()),
            (7, "monochrome.ctb".to_string()),
            (75, "0".to_string()),
        ]
    };
    let named: Vec<(i32, String)> = settings("Check plot");
    let mut layout: Vec<(i32, String)> = settings("");
    layout.extend([
        (100, "AcDbLayout".to_string()),
        (1, "Sheet A".to_string()),
        (70, "1".to_string()),
        (71, "1".to_string()),
    ]);
    let groups_of = |g: &[(i32, String)]| -> Vec<RawGroup> {
        g.iter()
            .map(|(c, v)| RawGroup::new(*c, v.clone()))
            .collect()
    };
    d.objects.push(RawObject {
        kind: "LAYOUT".to_string(),
        handle: Handle(0x40),
        groups: groups_of(&layout),
    });
    d.objects.push(RawObject {
        kind: "PLOTSETTINGS".to_string(),
        handle: Handle(0x41),
        groups: groups_of(&named),
    });
    let setups = page_setups(&d);
    assert_eq!(setups.len(), 2);
    // The named ones first.
    let p = &setups[0];
    assert_eq!(p.name, "Check plot");
    assert_eq!(p.source, SetupSource::Named);
    assert_eq!(p.device, "PDF writer");
    let paper = p.paper.as_ref().unwrap();
    assert_eq!((paper.width, paper.height), (297.0, 420.0));
    assert_eq!(p.margins, [5.0, 6.0, 7.0, 8.0]);
    assert_eq!(p.style_table, "monochrome.ctb");
    // 688 = 512 + 128 + 32 + 16: plot styles, line weights, a standard
    // scale of type 0 (scaled to fit), not scaled line weights.
    assert!(p.plot_styles && p.lineweights && p.fit && !p.scale_lineweights);
    assert_eq!(p.rotation, 1);
    // A layout's name from its own groups, its flags from the settings'.
    let l = &setups[1];
    assert_eq!(l.name, "Sheet A");
    assert_eq!(l.source, SetupSource::Layout);
    assert!(l.plot_styles);
    let s = find_page_setup(&d, "check PLOT").unwrap().settings();
    assert_eq!(s.page_setup, "Check plot");
    assert_eq!(s.style_table, "monochrome.ctb");
    assert!(s.fit);
    // Saved settings leave the defaults out and read back.
    let text = serde_json::to_value(PlotSettings::default()).unwrap();
    assert_eq!(text, serde_json::json!({}));
    let back: PlotSettings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(back, s);
}

#[test]
fn the_plot_style_mode_and_names() {
    let mut d = Drafting::new();
    assert!(color_dependent(&d.header));
    Arc::make_mut(&mut d.header)
        .others
        .push(crate::header::HeaderVar {
            name: "$PSTYLEMODE".to_string(),
            groups: vec![RawGroup::new(290, "0")],
        });
    assert!(!color_dependent(&d.header));
    d.objects.push(raw(
        "ACDBDICTIONARYWDFLT",
        0x30,
        &[
            (3, "Normal"),
            (350, "31"),
            (3, "Heavy"),
            (350, "32"),
            (340, "31"),
        ],
    ));
    d.objects.push(raw("ACDBPLACEHOLDER", 0x31, &[]));
    d.objects.push(raw("ACDBPLACEHOLDER", 0x32, &[]));
    let names = plot_style_names(&d);
    assert_eq!(names.get(&Handle(0x32)).map(String::as_str), Some("Heavy"));
    assert_eq!(names.len(), 2);
}

/// Every pen group a plot of the model space draws.
fn plotted(d: &Drafting, pens: &PlotPens) -> Vec<PenGroup> {
    let spec = ViewSpec {
        window: Rect::new([-100.0, -100.0], [100.0, 100.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    plot_view(d, &SpaceId::Model, &spec, pens, &|_| false)
        .unwrap()
        .tiles
        .into_iter()
        .flat_map(|t| t.groups)
        .collect()
}

fn line(d: &mut Drafting, common: Common, y: f64) -> Handle {
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line {
            start: [0.0, y],
            end: [10.0, y],
        }),
    )
    .unwrap()
}

#[test]
fn a_plot_takes_its_tables_pens() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    // Red, 0.35, on the current layer.
    let mut red = Common::on(layer);
    red.color = Color::Index(1);
    red.lineweight = Lineweight::Hundredths(35);
    line(&mut d, red, 0.0);
    assert!(!d.header.lwdisplay, "a new drawing does not show weights");

    // No table: the object's color and weight, plotted without
    // $LWDISPLAY.
    let own = plotted(&d, &PlotPens::new(&d, None, true, 1.0));
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].color.as_deref(), Some("#ff0000"));
    assert_eq!(own[0].weight, Some(0.35));
    // Line weights off: the thinnest line; scaled: times the scale.
    let thin = plotted(&d, &PlotPens::new(&d, None, false, 1.0));
    assert_eq!(thin[0].weight, None);
    let scaled = plotted(&d, &PlotPens::new(&d, None, true, 0.5));
    assert_eq!(scaled[0].weight, Some(0.175));

    // A color-dependent table: color 1 black at 0.70.
    let table = read_table(&table_file("CTB", &ctb_text()), "pens.ctb").unwrap();
    let pens = PlotPens::new(&d, Some(table.clone()), true, 1.0);
    let g = plotted(&d, &pens);
    assert_eq!(g[0].color.as_deref(), Some("#000000"));
    assert_eq!(g[0].weight, Some(0.70));
    // A true color takes the style of the indexed color nearest it.
    let mut d2 = Drafting::new();
    let mut near_red = Common::on(d2.tables.current_layer);
    near_red.color = Color::Rgb([250, 5, 5]);
    line(&mut d2, near_red, 0.0);
    assert_eq!(nearest_index([250, 5, 5]), 1);
    let g = plotted(&d2, &PlotPens::new(&d2, Some(table), true, 1.0));
    assert_eq!(g[0].color.as_deref(), Some("#000000"));

    // MitCad's monochrome table by name.
    let mut settings = PlotSettings {
        style_table: "Monochrome.ctb".to_string(),
        ..PlotSettings::default()
    };
    let (pens, missing) = PlotPens::of_settings(&d, &settings, 1.0);
    assert_eq!(missing, None);
    assert_eq!(plotted(&d, &pens)[0].color.as_deref(), Some("#000000"));
    // Plot styles off: the object's own color.
    settings.plot_styles = false;
    let (pens, _) = PlotPens::of_settings(&d, &settings, 1.0);
    assert_eq!(plotted(&d, &pens)[0].color.as_deref(), Some("#ff0000"));
    // A table that is not there is said; the object's own color.
    settings.plot_styles = true;
    settings.style_table = "nowhere.ctb".to_string();
    let (pens, missing) = PlotPens::of_settings(&d, &settings, 1.0);
    assert_eq!(missing.as_deref(), Some("nowhere.ctb"));
    assert_eq!(plotted(&d, &pens)[0].color.as_deref(), Some("#ff0000"));
    // A table loaded into the drawing is found before MitCad's.
    let mut own = PlotStyleTable::grayscale();
    own.name = "nowhere.ctb".to_string();
    Arc::make_mut(&mut d.tables).plot_style_tables.push(own);
    let (pens, missing) = PlotPens::of_settings(&d, &settings, 1.0);
    assert_eq!(missing, None);
    assert_eq!(plotted(&d, &pens)[0].color.as_deref(), Some("#4c4c4c"));
}

#[test]
fn a_named_table_chooses_by_the_plot_style_name() {
    let mut d = Drafting::new();
    d.objects.push(raw(
        "ACDBDICTIONARYWDFLT",
        0x30,
        &[(3, "Normal"), (350, "31"), (3, "Heavy"), (350, "32")],
    ));
    d.objects.push(raw("ACDBPLACEHOLDER", 0x31, &[]));
    d.objects.push(raw("ACDBPLACEHOLDER", 0x32, &[]));
    let layer = d.tables.current_layer;
    let mut heavy = Common::on(layer);
    heavy.plot_style = PlotStyleRef::Handle(Handle(0x32));
    line(&mut d, heavy, 0.0);
    // By layer: the layer's plot style, none here: Normal.
    let mut plain = Common::on(layer);
    plain.color = Color::Index(3);
    line(&mut d, plain, 5.0);
    let table = read_table(&table_file("STB", &stb_text()), "named.stb").unwrap();
    let groups = plotted(&d, &PlotPens::new(&d, Some(table.clone()), true, 1.0));
    let red = groups
        .iter()
        .find(|g| g.color.as_deref() == Some("#ff0000"))
        .unwrap();
    assert_eq!(red.weight, Some(1.00));
    assert!(groups.iter().any(|g| g.color.as_deref() == Some("#00ff00")));
    // The layer's plot style, by layer.
    Arc::make_mut(&mut d.tables)
        .layers
        .get_mut(layer)
        .unwrap()
        .plot_style = Handle(0x32);
    let groups = plotted(&d, &PlotPens::new(&d, Some(table), true, 1.0));
    assert!(!groups.is_empty());
    assert!(groups.iter().all(|g| g.color.as_deref() == Some("#ff0000")));
    assert!(groups.iter().all(|g| g.weight == Some(1.00)));
}

#[test]
fn layers_not_plotted_are_left_out_and_locked_ones_not_faded() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let mut hidden = d.tables.layers.get(layer).unwrap().clone();
    hidden.handle = d.next_handle();
    hidden.name = "Notes".to_string();
    hidden.plot = false;
    let notes = hidden.handle;
    Arc::make_mut(&mut d.tables).layers.insert(hidden);
    line(&mut d, Common::on(layer), 0.0);
    line(&mut d, Common::on(notes), 5.0);
    let pens = PlotPens::new(&d, None, true, 1.0);
    let lines: usize = plotted(&d, &pens).iter().map(|g| g.lines.len()).sum();
    assert_eq!(lines, 1, "the Notes layer is not plotted");
    Arc::make_mut(&mut d.tables)
        .layers
        .get_mut(layer)
        .unwrap()
        .locked = true;
    let g = plotted(&d, &pens);
    let lines: usize = g.iter().map(|g| g.lines.len()).sum();
    assert_eq!(lines, 1, "the locked layer is plotted");
    assert!(g.iter().all(|g| g.alpha.is_none()), "{g:?}");
}

/// A plot style's own line type (0 to 30) plots its objects dashed in
/// the pen's widths on paper; 31 and above, the object's own (mitcad#4749).
#[test]
fn a_plot_style_s_own_line_type_dashes_its_objects() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    line(&mut d, Common::on(layer), 0.0);
    let pieces = |n: Option<u8>| {
        let mut table = PlotStyleTable::grayscale();
        for s in &mut table.styles {
            s.linetype = n;
        }
        let g = plotted(&d, &PlotPens::new(&d, Some(table), false, 1.0));
        g.iter().map(|g| g.lines.len()).sum::<usize>()
    };
    assert_eq!(pieces(None), 1, "its own, continuous");
    assert_eq!(pieces(Some(31)), 1, "the object's own line type");
    assert_eq!(pieces(Some(0)), 1, "solid");
    // ISO dash: 3 mm dashes, 0.75 mm gaps at a quarter millimetre: three
    // dashes on 10 mm.
    assert_eq!(pieces(Some(17)), 3);
    assert_eq!(table::fixed_linetype(17), Some(&[12.0, -3.0][..]));
    assert!(table::fixed_linetype(31).is_none());
}

/// A gradient's colors plot through the plot style table as a solid
/// fill's would (mitcad#5034): each by its own color's style,
/// monochrome black, grayscale each in its gray.
#[test]
fn a_gradient_plots_its_colors_through_the_table() {
    use crate::entity::{Boundary, Gradient, Hatch, HatchLoop, Vertex};
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let hatch = Hatch {
        pattern: "SOLID".to_string(),
        solid: true,
        associative: false,
        style: 0,
        pattern_type: 1,
        angle: 0.0,
        scale: 1.0,
        double: false,
        loops: vec![HatchLoop {
            flags: 1,
            boundary: Boundary::Polyline {
                vertices: vec![
                    Vertex::at([0.0, 0.0]),
                    Vertex::at([10.0, 0.0]),
                    Vertex::at([10.0, 5.0]),
                    Vertex::at([0.0, 5.0]),
                ],
                closed: true,
            },
            sources: Vec::new(),
        }],
        pattern_lines: Vec::new(),
        seeds: Vec::new(),
        gradient: Some(Gradient {
            name: "LINEAR".to_string(),
            angle: 0.0,
            shift: 0.0,
            one_color: false,
            tint: 0.0,
            colors: vec![Color::Index(1), Color::Rgb([0, 0, 255])],
        }),
    };
    d.add(&SpaceId::Model, Common::on(layer), EntityKind::Hatch(hatch))
        .unwrap();
    let colors = |pens: &PlotPens| -> Vec<Vec<Option<String>>> {
        plotted(&d, pens)
            .iter()
            .flat_map(|g| g.gradients.iter())
            .map(|g| g.colors.clone())
            .collect()
    };
    let own = |c: &str| Some(c.to_string());
    // Its own colors without a table.
    assert_eq!(
        colors(&PlotPens::new(&d, None, true, 1.0)),
        vec![vec![own("#ff0000"), own("#0000ff")]]
    );
    // Monochrome: black, as a solid fill.
    let mono = PlotPens::new(&d, Some(PlotStyleTable::monochrome()), true, 1.0);
    assert_eq!(colors(&mono), vec![vec![own("#000000"), own("#000000")]]);
    // Grayscale: red's gray and blue's (the true color by the style of
    // the indexed color nearest it).
    let gray = PlotPens::new(&d, Some(PlotStyleTable::grayscale()), true, 1.0);
    assert_eq!(colors(&gray), vec![vec![own("#4c4c4c"), own("#1d1d1d")]]);
}
