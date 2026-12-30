// SPDX-License-Identifier: MIT
//! Writer tests of plotted sheets (mitcad#4749): a sheet with two model
//! space viewports at different scales, one freezing a layer, written as a
//! PDF and compared with the picture the model's lines make through the
//! viewports; a viewport's dashes with `$PSLTSCALE` on and off; points by
//! `$PDMODE` and `$PDSIZE`; annotative objects in a 1:50 and a 1:5
//! viewport at the same paper size; plot styles and the plot's paper; a
//! polyline's width filled (mitcad#6196); the plot solid after a sheet that
//! ends in a chain line (mitcad#7743).

use std::sync::Arc;

use serde_json::json;

use super::def::{Drawing, DrawingSheet};
use super::drafting_def::DrawingDrafting;
use super::pdf;
use super::plot::{SheetPlot, plot_page, sheet_plot};
use super::sheet::{Group, Pen, Sheet, font_size};
use super::svg;
use super::trim_number;
use mitcad_model::drafting::entity::{
    Common, EntityKind, Line, LinetypeRef, Lineweight, Point, Polyline, Vertex,
};
use mitcad_model::drafting::plot::{PlotPaper, PlotSettings};
use mitcad_model::drafting::tables::BlockDef;
use mitcad_model::drafting::{
    AnnoScale, Annotative, Drafting, Entity, Handle, ScaleRep, SpaceId, Store,
};

type P2 = [f64; 2];

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// A drawing of one A3 landscape sheet (420 by 297) with these views and
/// this drafting.
fn drawing(d: Drafting, views: serde_json::Value) -> Drawing {
    let mut drawing: Drawing =
        serde_json::from_value(json!({"uid": "D1", "name": "Drawing1", "sheets": []})).unwrap();
    let mut sheet = DrawingSheet::new("Sheet1");
    sheet.size = super::SheetSize::A3;
    sheet.views = serde_json::from_value(views).unwrap_or_else(|e| panic!("{e}"));
    drawing.sheets.push(sheet.into());
    drawing.drafting = DrawingDrafting::of(d);
    drawing
}

/// A model space viewport's view.
fn viewport(id: u32, window: [P2; 2], scale: f64, at: P2, frozen: &[Handle]) -> serde_json::Value {
    json!({
        "id": id,
        "kind": {"type": "base", "direction": "front"},
        "place": at,
        "subject": {
            "type": "model_space",
            "window": {"min": window[0], "max": window[1]},
            "scale": scale,
            "frozen_layers": frozen,
        }
    })
}

/// The sheet's plot and the PDF of an empty sheet of its size with it.
fn plotted(drawing: &Drawing) -> (SheetPlot, String) {
    let (w, h) = drawing.sheets[0].dimensions();
    let plot = sheet_plot(drawing, 0, w, h).unwrap();
    let content = plotted_over(drawing, Vec::new(), &plot);
    (plot, content)
}

/// The PDF of a sheet of the drawing's size holding `groups`, `plot` over it.
fn plotted_over(drawing: &Drawing, groups: Vec<Group>, plot: &SheetPlot) -> String {
    let (w, h) = drawing.sheets[0].dimensions();
    let sheet = Sheet {
        width: w,
        height: h,
        title: "Plot".to_owned(),
        groups,
        widths: Default::default(),
    };
    page_content(&pdf::write_plotted(&[sheet], &[Some(plot.clone())], "Plot"))
}

/// A PDF's first stream: its first page's content.
fn page_content(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let start = text.find("stream\n").unwrap() + "stream\n".len();
    let end = start + text[start..].find("\nendstream").unwrap();
    text[start..end].to_owned()
}

/// The content of each clipped space (a viewport) in order: what follows
/// its clip up to the next one.
fn viewports(content: &str) -> Vec<&str> {
    content.split(" re W n\n").skip(1).collect()
}

/// The straight pieces a content draws: `x y m`, `x y l`, … `S`.
fn segments(content: &str) -> Vec<(P2, P2)> {
    let mut out = Vec::new();
    let mut last: Option<P2> = None;
    for line in content.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [x, y, "m"] => last = Some([x.parse().unwrap(), y.parse().unwrap()]),
            [x, y, "l"] => {
                let p: P2 = [x.parse().unwrap(), y.parse().unwrap()];
                if let Some(a) = last {
                    out.push((a, p));
                }
                last = Some(p);
            }
            _ => {}
        }
    }
    out
}

/// Each stroked path of a content in order, its points and the dash pattern
/// in effect as it is stroked (`[] 0`: solid), through `q` and `Q`.
fn strokes(content: &str) -> Vec<(String, Vec<P2>)> {
    let mut out = Vec::new();
    let mut dash = "[] 0".to_owned();
    let mut saved = Vec::new();
    let mut path: Vec<P2> = Vec::new();
    let mut operands: Vec<&str> = Vec::new();
    for word in content.split_whitespace() {
        if !word.starts_with(|c: char| c.is_ascii_alphabetic()) {
            operands.push(word);
            continue;
        }
        let at = |back: usize| -> f64 { operands[operands.len() - back].parse().unwrap() };
        match word {
            "q" => saved.push(dash.clone()),
            "Q" => dash = saved.pop().unwrap(),
            "d" => dash = operands.join(" "),
            "m" => path = vec![[at(2), at(1)]],
            "l" => path.push([at(2), at(1)]),
            "S" | "s" => out.push((dash.clone(), std::mem::take(&mut path))),
            _ => {}
        }
        operands.clear();
    }
    out
}

fn length((a, b): &(P2, P2)) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

// --- A picture of line work --------------------------------------------------------

/// Pixels of a picture, millimeters.
const PIXEL: f64 = 0.25;

/// A picture of the sheet: the pixels its pieces cross inside their clips.
struct Picture {
    width: usize,
    height: usize,
    set: Vec<bool>,
}

impl Picture {
    fn new(w: f64, h: f64) -> Picture {
        let (width, height) = ((w / PIXEL) as usize + 1, (h / PIXEL) as usize + 1);
        Picture {
            width,
            height,
            set: vec![false; width * height],
        }
    }

    /// A piece drawn inside `clip` (min, max).
    fn draw(&mut self, (a, b): (P2, P2), clip: Option<[P2; 2]>) {
        let steps = ((length(&(a, b)) / (PIXEL / 5.0)).ceil() as usize).max(1);
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if let Some([min, max]) = clip
                && (p[0] < min[0] || p[0] > max[0] || p[1] < min[1] || p[1] > max[1])
            {
                continue;
            }
            let (x, y) = ((p[0] / PIXEL).floor(), (p[1] / PIXEL).floor());
            if x >= 0.0 && y >= 0.0 && (x as usize) < self.width && (y as usize) < self.height {
                self.set[y as usize * self.width + x as usize] = true;
            }
        }
    }

    /// The PDF content's line work, each piece in the clip it is drawn in
    /// (`x y w h re W n` in a `q` … `Q`).
    fn of_pdf(w: f64, h: f64, content: &str) -> Picture {
        let mut picture = Picture::new(w, h);
        let mut clips: Vec<Option<[P2; 2]>> = vec![None];
        let mut last: Option<P2> = None;
        for line in content.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let num = |s: &str| -> f64 { s.parse().unwrap() };
            match words.as_slice() {
                ["q", ..] => {
                    let top = *clips.last().unwrap();
                    clips.push(top);
                }
                ["Q"] => {
                    clips.pop();
                }
                [x, y, cw, ch, "re", "W", "n"] => {
                    let (x, y) = (num(x), num(y));
                    *clips.last_mut().unwrap() = Some([[x, y], [x + num(cw), y + num(ch)]]);
                }
                [x, y, "m"] => last = Some([num(x), num(y)]),
                [x, y, "l"] => {
                    let p = [num(x), num(y)];
                    if let Some(a) = last {
                        picture.draw((a, p), *clips.last().unwrap());
                    }
                    last = Some(p);
                }
                _ => {}
            }
        }
        picture
    }

    /// The pixels set in either picture, and those set in one only.
    fn compare(&self, other: &Picture) -> (usize, usize) {
        let mut any = 0;
        let mut differ = 0;
        for (a, b) in self.set.iter().zip(&other.set) {
            any += usize::from(*a || *b);
            differ += usize::from(a != b);
        }
        (any, differ)
    }
}

fn add_line(d: &mut Drafting, common: Common, a: P2, b: P2) -> Handle {
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line { start: a, end: b }),
    )
    .unwrap()
}

/// A layer like layer 0 named `name`.
fn add_layer(d: &mut Drafting, name: &str) -> Handle {
    let mut layer = d.tables.layers.get(d.tables.current_layer).unwrap().clone();
    layer.handle = d.next_handle();
    layer.name = name.to_owned();
    let handle = layer.handle;
    d.tables_mut().layers.insert(layer);
    handle
}

const WINDOW: [P2; 2] = [[-10.0, -10.0], [110.0, 60.0]];

#[test]
fn two_viewports_at_different_scales_and_a_frozen_layer() {
    let mut d = Drafting::new();
    let layer0 = d.tables.current_layer;
    let notes = add_layer(&mut d, "Notes");
    let mut heavy = Common::on(layer0);
    heavy.lineweight = Lineweight::Hundredths(50);
    // Line work of the model space: two lines on layer 0 (one running out
    // of the windows) and one on Notes.
    let lines: [(Handle, P2, P2); 3] = [
        (layer0, [0.0, 0.0], [100.0, 0.0]),
        (layer0, [-50.0, 30.0], [150.0, 40.0]),
        (notes, [0.0, 50.0], [100.0, 50.0]),
    ];
    add_line(&mut d, heavy, lines[0].1, lines[0].2);
    add_line(&mut d, Common::on(layer0), lines[1].1, lines[1].2);
    add_line(&mut d, Common::on(notes), lines[2].1, lines[2].2);
    // At 1:2 and 1:4; the second freezes Notes.
    let views = json!([
        viewport(1, WINDOW, 0.5, [100.0, 100.0], &[]),
        viewport(2, WINDOW, 0.25, [300.0, 100.0], &[notes]),
    ]);
    let drawing = drawing(d, views);
    let (plot, content) = plotted(&drawing);
    assert_eq!(plot.layers.len(), 2, "no paper space: two viewports");
    assert!(plot.warnings.is_empty(), "{:?}", plot.warnings);
    // Each clipped to its window on the sheet.
    assert!(content.contains("70 82.5 60 35 re W n"), "{content}");
    assert!(content.contains("285 91.25 30 17.5 re W n"), "{content}");
    let parts = viewports(&content);
    assert_eq!(parts.len(), 2);
    // The first line at 1:2 and at 1:4, its weight plotted.
    let first = segments(parts[0]);
    assert!(first.contains(&([75.0, 87.5], [125.0, 87.5])), "{first:?}");
    assert!(parts[0].contains("0.5 w"), "{}", parts[0]);
    let second = segments(parts[1]);
    assert!(
        second.contains(&([287.5, 93.75], [312.5, 93.75])),
        "{second:?}"
    );
    // Notes in the first only.
    assert!(first.iter().any(|(a, b)| a[1] == 112.5 && b[1] == 112.5));
    assert!(!second.iter().any(|(a, b)| a[1] == 106.25 && b[1] == 106.25));

    // The picture the PDF draws is the model's lines through each
    // viewport, cut to its window, without the layer it freezes.
    let (w, h) = drawing.sheets[0].dimensions();
    let got = Picture::of_pdf(w, h, &content);
    let mut want = Picture::new(w, h);
    for (scale, at, frozen) in [
        (0.5, [100.0, 100.0], None),
        (0.25, [300.0, 100.0], Some(notes)),
    ] {
        let middle = [50.0, 25.0];
        let place = |p: P2| -> P2 {
            [
                at[0] + (p[0] - middle[0]) * scale,
                at[1] + (p[1] - middle[1]) * scale,
            ]
        };
        let clip = [place(WINDOW[0]), place(WINDOW[1])];
        for (layer, a, b) in lines {
            if Some(layer) != frozen {
                want.draw((place(a), place(b)), Some(clip));
            }
        }
    }
    let (any, differ) = got.compare(&want);
    assert!(any > 500, "{any} pixels drawn");
    assert!(
        differ * 100 <= any,
        "{differ} of {any} pixels differ from the model's picture"
    );
}

/// The longest piece of a viewport's dashed line, on paper.
fn longest_dash(psltscale: bool) -> (f64, f64) {
    let mut d = Drafting::new();
    let dashed = d.tables.linetypes.by_name("DASHED").unwrap();
    let (handle, dash) = (dashed.handle, dashed.pattern[0]);
    let ltscale = d.header.ltscale;
    Arc::make_mut(&mut d.header).psltscale = psltscale;
    let mut common = Common::on(d.tables.current_layer);
    common.linetype = LinetypeRef::Handle(handle);
    add_line(&mut d, common, [0.0, 0.0], [100.0, 0.0]);
    let views = json!([viewport(1, WINDOW, 0.5, [100.0, 100.0], &[])]);
    let (_, content) = plotted(&drawing(d, views));
    let longest = segments(&content).iter().map(length).fold(0.0, f64::max);
    (longest, dash * ltscale)
}

#[test]
fn a_viewports_dashes_with_psltscale_on_and_off() {
    // On: the dashes at their own length on paper whatever the scale.
    let (on, dash) = longest_dash(true);
    assert!(near(on, dash), "{on} against {dash}");
    // Off: the model's dashes, at the viewport's scale (1:2).
    let (off, dash) = longest_dash(false);
    assert!(near(off, dash * 0.5), "{off} against {dash}");
}

#[test]
fn points_plot_by_pdmode_and_pdsize() {
    let mut d = Drafting::new();
    let header = Arc::make_mut(&mut d.header);
    header.pdmode = 2;
    header.pdsize = 4.0;
    let layer = d.tables.current_layer;
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Point(Point {
            at: [50.0, 25.0],
            angle: 0.0,
        }),
    )
    .unwrap();
    let views = json!([viewport(1, WINDOW, 0.5, [100.0, 100.0], &[])]);
    let (_, content) = plotted(&drawing(d, views));
    // A plus 4 wide in the model: 2 on paper at 1:2.
    let pieces = segments(&content);
    assert!(
        pieces.contains(&([99.0, 100.0], [101.0, 100.0])),
        "{pieces:?}"
    );
    assert!(
        pieces.contains(&([100.0, 99.0], [100.0, 101.0])),
        "{pieces:?}"
    );
}

fn anno(name: &str) -> AnnoScale {
    AnnoScale::parse(name).unwrap()
}

/// Annotative at 1:50 (its default) and 1:5, the 1:5 representation
/// drawing `block` when given.
fn annotative(e: &mut Entity, block: Option<Handle>) {
    let mut five = ScaleRep::new(anno("1:5"));
    five.block = block;
    e.common.annotative = Some(Box::new(Annotative {
        scales: vec![ScaleRep::new(anno("1:50")), five],
    }));
}

/// A block of one text `height` high at its base.
fn text_block(d: &mut Drafting, name: &str, height: f64) -> Handle {
    let handle = d.next_handle();
    let mut def = BlockDef::new(handle, name, [0.0, 0.0]);
    let text: Entity = serde_json::from_value(json!({
        "handle": d.next_handle(), "layer": d.tables.current_layer, "type": "TEXT",
        "at": [0.0, 0.0], "height": height, "text": "100",
        "style": d.tables.current_text_style
    }))
    .unwrap();
    def.entities.push(text);
    d.tables_mut().blocks.insert(def);
    handle
}

#[test]
fn a_1_50_and_a_1_5_viewport_plot_annotative_objects_at_one_paper_size() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let style = d.tables.current_text_style;
    // A text 2.5 on paper at 1:50: 125 in the model.
    let mut text: Entity = serde_json::from_value(json!({
        "handle": d.next_handle(), "layer": layer, "type": "TEXT",
        "at": [10.0, 20.0], "height": 125.0, "text": "NOTE", "style": style
    }))
    .unwrap();
    annotative(&mut text, None);
    d.model.push(text);
    // A dimension drawing a block of each scale (its text 2.5 on paper).
    let at_50 = text_block(&mut d, "*D1", 125.0);
    let at_5 = text_block(&mut d, "*D2", 12.5);
    let mut dimension: Entity = serde_json::from_value(json!({
        "handle": d.next_handle(), "layer": layer, "type": "DIMENSION", "kind": "linear",
        "definition": [0.0, 0.0], "text_at": [5.0, 5.0], "style": d.tables.current_dim_style,
        "block": at_50
    }))
    .unwrap();
    annotative(&mut dimension, Some(at_5));
    d.model.push(dimension);
    // A hatch of lines 2.5 apart on paper: 125 in the model.
    let mut hatch: Entity = serde_json::from_value(json!({
        "handle": d.next_handle(), "layer": layer, "type": "HATCH", "pattern": "_USER",
        "pattern_type": 1,
        "loops": [{"flags": 1, "boundary": {"form": "polyline", "closed": true, "vertices": [
            {"at": [-1000.0, -1000.0]}, {"at": [1000.0, -1000.0]},
            {"at": [1000.0, 1000.0]}, {"at": [-1000.0, 1000.0]}]}}],
        "pattern_lines": [{"angle": 0.0, "base": [0.0, 0.0], "offset": [0.0, 125.0]}]
    }))
    .unwrap_or_else(|e| panic!("{e}"));
    annotative(&mut hatch, None);
    d.model.push(hatch);
    // One window 80 on paper at each scale.
    let views = json!([
        viewport(
            1,
            [[-2000.0, -2000.0], [2000.0, 2000.0]],
            0.02,
            [100.0, 150.0],
            &[]
        ),
        viewport(
            2,
            [[-200.0, -200.0], [200.0, 200.0]],
            0.2,
            [300.0, 150.0],
            &[]
        ),
    ]);
    let (_, content) = plotted(&drawing(d, views));
    let parts = viewports(&content);
    assert_eq!(parts.len(), 2);
    let size = format!("/F1 {} Tf", trim_number(font_size(2.5), 4));
    for part in &parts {
        // The text and the dimension's text, each 2.5 high on paper.
        assert_eq!(part.matches(" Tf ").count(), 2, "{part}");
        assert_eq!(part.matches(&size).count(), 2, "{size} in {part}");
        // The hatch's lines 2.5 apart on paper.
        let mut ys: Vec<f64> = segments(part)
            .iter()
            .filter(|(a, b)| a[1] == b[1] && length(&(*a, *b)) > 5.0)
            .map(|(a, _)| a[1])
            .collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup();
        assert!(ys.len() > 10, "{ys:?}");
        assert!(ys.windows(2).all(|w| near(w[1] - w[0], 2.5)), "{ys:?}");
    }
}

#[test]
fn plot_styles_and_the_plots_paper() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let mut red = Common::on(layer);
    red.color = mitcad_model::drafting::Color::Index(1);
    add_line(&mut d, red, [0.0, 0.0], [100.0, 0.0]);
    let views = json!([viewport(1, WINDOW, 0.5, [100.0, 100.0], &[])]);
    let mut drawing = drawing(d, views);
    drawing.sheets[0].paper = Some("P1".to_owned());
    // Its own color without settings.
    let (_, content) = plotted(&drawing);
    assert!(content.contains("1 0 0 RG"), "{content}");
    // MitCad's monochrome table, on A4 portrait turned a quarter, fitted.
    let settings = PlotSettings {
        style_table: "monochrome.ctb".to_owned(),
        paper: Some(PlotPaper {
            name: "ISO A4".to_owned(),
            width: 210.0,
            height: 297.0,
        }),
        fit: true,
        rotation: 1,
        ..PlotSettings::default()
    };
    let d = drawing.drafting.make_mut(Handle(1)).unwrap();
    d.tables_mut()
        .plot_settings
        .insert("P1".to_owned(), settings);
    let (plot, content) = plotted(&drawing);
    assert!(content.contains("0 0 0 RG"), "{content}");
    assert!(!content.contains("1 0 0 RG"), "{content}");
    // A3 landscape (420 by 297) turned onto A4 portrait: 297 by 420 at
    // 210 / 297.
    let page = plot.page.as_ref().unwrap();
    assert!(near(page.scale, 210.0 / 297.0), "{}", page.scale);
    let (w, h) = drawing.sheets[0].dimensions();
    let sheet = Sheet {
        width: w,
        height: h,
        title: "Plot".to_owned(),
        groups: Vec::new(),
        widths: Default::default(),
    };
    let bytes = pdf::write_plotted(std::slice::from_ref(&sheet), &[Some(plot.clone())], "Plot");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/MediaBox [0 0 595.2756 841.8898]"), "{text}");
    // The line weight kept at its size on paper: divided by the scale
    // the sheet is fitted at.
    let weight = trim_number(0.25 * 297.0 / 210.0, 4);
    assert!(
        content.contains(&format!("{weight} w")),
        "{weight} in {content}"
    );
    // The SVG on the same paper, the viewport clipped.
    let svg = svg::write_plotted(&sheet, Some(&plot));
    assert!(svg.contains(r#"width="210mm" height="297mm""#), "{svg}");
    assert!(svg.contains("clip-path=\"url(#plot-clip-0)\""), "{svg}");
    assert!(svg.contains("<polyline"), "{svg}");
    // A table that is not there: said, and the objects' own colors.
    let d = drawing.drafting.make_mut(Handle(1)).unwrap();
    d.tables_mut().plot_settings.insert(
        "P1".to_owned(),
        PlotSettings {
            style_table: "missing.ctb".to_owned(),
            ..PlotSettings::default()
        },
    );
    let (plot, content) = plotted(&drawing);
    assert_eq!(plot.warnings.len(), 1);
    assert!(
        plot.warnings[0].contains("missing.ctb"),
        "{:?}",
        plot.warnings
    );
    assert!(content.contains("1 0 0 RG"), "{content}");
}

/// A polyline 40 long and 4 wide in a 1:1 viewport (mitcad#6196) is a
/// filled area 40 by 4 on the sheet, in the PDF and in the SVG, not a thin
/// line.
#[test]
fn a_polyline_s_width_is_plotted_filled() {
    let mut d = Drafting::new();
    let common = Common::on(d.tables.current_layer);
    let kind = EntityKind::Polyline(Polyline {
        vertices: vec![Vertex::at([10.0, 20.0]), Vertex::at([50.0, 20.0])],
        closed: false,
        width: 4.0,
        linetype_gen: false,
        curve: None,
    });
    d.add(&SpaceId::Model, common, kind).unwrap();
    // The window's middle (50, 50) lies at (100, 100) on the sheet.
    let window = [[0.0, 0.0], [100.0, 100.0]];
    let views = json!([viewport(1, window, 1.0, [100.0, 100.0], &[])]);
    let drawing = drawing(d, views);
    let (plot, content) = plotted(&drawing);
    let groups: Vec<_> = plot.layers.iter().flat_map(|l| &l.groups).collect();
    assert!(groups.iter().all(|g| g.lines.is_empty()), "{groups:?}");
    assert_eq!(groups.iter().map(|g| g.bands.len()).sum::<usize>(), 1);
    let view = viewports(&content)[0];
    let corners: Vec<P2> = segments(view).iter().flat_map(|(a, b)| [*a, *b]).collect();
    let reach = |k: usize| {
        let of = |f: fn(f64, f64) -> f64, from: f64| corners.iter().map(|p| p[k]).fold(from, f);
        (of(f64::min, f64::INFINITY), of(f64::max, f64::NEG_INFINITY))
    };
    let ((x0, x1), (y0, y1)) = (reach(0), reach(1));
    assert!(near(x0, 60.0) && near(x1, 100.0), "{view}");
    assert!(near(y0, 68.0) && near(y1, 72.0), "{view}");
    assert!(view.lines().any(|l| l == "f"), "filled: {view}");
    assert!(!view.lines().any(|l| l == "S"), "not stroked: {view}");
    let (w, h) = drawing.sheets[0].dimensions();
    let sheet = Sheet {
        width: w,
        height: h,
        title: "Plot".to_owned(),
        groups: Vec::new(),
        widths: Default::default(),
    };
    let svg = svg::write_plotted(&sheet, Some(&plot));
    assert!(svg.contains(r#"fill-rule="nonzero""#), "{svg}");
    assert!(!svg.contains("<polyline"), "{svg}");
}

#[test]
fn the_paper_a_sheet_lies_on() {
    // No paper and no turn: the sheet's own.
    assert_eq!(plot_page(&PlotSettings::default(), 420.0, 297.0), None);
    // Turned a quarter on a paper of its own size.
    let turned = PlotSettings {
        rotation: 1,
        ..PlotSettings::default()
    };
    let page = plot_page(&turned, 420.0, 297.0).unwrap();
    assert_eq!((page.width, page.height), (297.0, 420.0));
    // The sheet's corner (420, 0) goes to (297, 420).
    let [a, b, c, d, e, f] = page.transform;
    let at = |x: f64, y: f64| [a * x + c * y + e, b * x + d * y + f];
    assert_eq!(at(420.0, 0.0), [297.0, 420.0]);
    assert_eq!(at(0.0, 297.0), [0.0, 0.0]);
    // At 1:1 on a larger paper: centered.
    let larger = PlotSettings {
        paper: Some(PlotPaper {
            name: String::new(),
            width: 594.0,
            height: 420.0,
        }),
        ..PlotSettings::default()
    };
    let page = plot_page(&larger, 420.0, 297.0).unwrap();
    assert_eq!(page.scale, 1.0);
    assert_eq!(page.transform, [1.0, 0.0, 0.0, 1.0, 87.0, 61.5]);
}

/// A turned model space view (mitcad#6837): its lines, a text and its frame
/// turned about the frame's middle.
#[test]
fn a_turned_viewport_plots_its_drafting_and_its_frame_turned() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    add_line(&mut d, Common::on(layer), [0.0, 0.0], [100.0, 0.0]);
    let style = d.tables.current_text_style;
    let label: Entity = serde_json::from_value(json!({
        "handle": d.next_handle(), "layer": layer, "type": "TEXT",
        "at": [20.0, 40.0], "height": 10.0, "text": "UP", "style": style,
    }))
    .unwrap();
    d.model.push(label);
    let mut turned = viewport(1, WINDOW, 0.5, [100.0, 100.0], &[]);
    turned["rotation"] = json!(90.0);
    let (plot, content) = plotted(&drawing(d, json!([turned])));
    // The window 120 by 70 at 1:2, upright: 35 wide and 60 high.
    assert!(content.contains("82.5 70 35 60 re W n"), "{content}");
    let parts = viewports(&content);
    // The line, 50 long below the window's middle, runs up right of it.
    let lines = segments(parts[0]);
    assert!(
        lines.iter().any(|(a, b)| near(a[0], 112.5)
            && near(a[1], 75.0)
            && near(b[0], 112.5)
            && near(b[1], 125.0)),
        "{lines:?}"
    );
    // The text reads upwards from its place.
    let text = parts[0]
        .lines()
        .find(|l| l.contains(" Tm "))
        .unwrap_or_else(|| panic!("no text: {content}"));
    let words: Vec<&str> = text.split_whitespace().collect();
    let tm = words.iter().position(|w| *w == "Tm").unwrap();
    let m: Vec<f64> = words[tm - 6..tm]
        .iter()
        .map(|w| w.parse().unwrap())
        .collect();
    assert!(
        near(m[0], 0.0) && m[1] > 0.0 && m[2] < 0.0 && near(m[3], 0.0),
        "{m:?}"
    );
    assert!(near(m[4], 92.5) && near(m[5], 85.0), "{m:?}");
    // The SVG's clip is the same frame.
    let layer = &plot.layers[0];
    assert_eq!(layer.clip, Some([[82.5, 70.0], [117.5, 130.0]]));
}

/// A sheet whose own items end in a chain line, as the projection symbol's
/// center lines end the title block (mitcad#7743): the paper space, a
/// viewport and a detail's circle over it are stroked solid, a continuous
/// line whole and a dashed one in the renderer's own dashes; the sheet's
/// lines keep their pens.
#[test]
fn a_plot_over_a_sheet_that_ends_in_a_chain_line_is_solid() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    add_line(&mut d, Common::on(layer), [0.0, 0.0], [100.0, 0.0]);
    let mut dashed = Common::on(layer);
    dashed.linetype = LinetypeRef::Handle(d.tables.linetypes.by_name("DASHED").unwrap().handle);
    add_line(&mut d, dashed, [0.0, 40.0], [100.0, 40.0]);
    // The paper space's own outline (its lines are the sheet's items).
    d.papers.insert("P1".to_owned(), Store::new());
    let outline = EntityKind::Polyline(Polyline {
        vertices: vec![Vertex::at([10.0, 200.0]), Vertex::at([90.0, 200.0])],
        closed: false,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    });
    d.add(&SpaceId::Paper("P1".to_owned()), Common::on(layer), outline)
        .unwrap();
    let views = json!([viewport(1, WINDOW, 0.5, [100.0, 100.0], &[])]);
    let mut drawing = drawing(d, views);
    drawing.sheets[0].paper = Some("P1".to_owned());
    let (mut plot, _) = plotted(&drawing);
    assert_eq!(plot.layers.len(), 2, "the paper space and the viewport");
    // The same view as a detail, clipped to a circle.
    let mut detail = plot.layers[1].clone();
    detail.circle = Some(([100.0, 100.0], 30.0));
    plot.layers.push(detail);

    let mut own = Group::new("title-block");
    own.line(Pen::Thin, [300.0, 20.0], [400.0, 20.0]);
    own.line(Pen::Chain, [300.0, 30.0], [400.0, 30.0]);
    let content = plotted_over(&drawing, vec![own], &plot);
    let drawn = strokes(&content);
    let patterns: Vec<&str> = drawn.iter().map(|(dash, _)| dash.as_str()).collect();
    assert_eq!(patterns[..2], ["[] 0", "[12 1.5 0.5 1.5] 0"], "{content}");
    assert!(patterns[2..].iter().all(|p| *p == "[] 0"), "{content}");
    let whole = |a: P2, b: P2| {
        let same = |path: &Vec<P2>| path.len() == 2 && path[0] == a && path[1] == b;
        drawn[2..].iter().filter(|(_, path)| same(path)).count()
    };
    assert_eq!(whole([10.0, 200.0], [90.0, 200.0]), 1, "{content}");
    assert_eq!(whole([75.0, 87.5], [125.0, 87.5]), 2, "{content}");
    // The dashed line, 50 long on paper: pieces with gaps between them.
    let mut dashes: Vec<P2> = drawn[2..]
        .iter()
        .filter(|(_, path)| path.iter().all(|p| near(p[1], 107.5)))
        .map(|(_, path)| [path[0][0], path[path.len() - 1][0]])
        .collect();
    assert_eq!(dashes.len() % 2, 0, "as many in the detail: {dashes:?}");
    dashes.truncate(dashes.len() / 2);
    assert!(dashes.len() >= 2, "{dashes:?}");
    assert!(
        dashes.windows(2).all(|w| w[1][0] - w[0][1] > 1.0),
        "{dashes:?}"
    );
}
