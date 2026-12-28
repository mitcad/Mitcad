// SPDX-License-Identifier: MIT
//! A sheet as an SVG drawing in millimetres: one `<g class="…">` per group
//! (`view` with the view's `id`, `dimension`, `hole-row`, …), black lines (an
//! annotation of its own color, mitcad#3188, in that color) of ISO 128's
//! widths, texts in Helvetica (or the viewer's sans serif),
//! a title block's images (mitcad#1625) as `<image>`s with their files as
//! data URLs.
//!
//! A sheet's 2D drafting as plotted (mitcad#4749, [`super::plot`]) is drawn
//! over its groups by [`write_plotted`], on the paper its plot settings
//! name; a hatch's gradient as an SVG gradient filling its area
//! (mitcad#5034, [`super::plot_gradient`]).

use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;

use super::plot::{PlotLayer, SheetPlot, dot_width, group_rgb, group_width};
use super::plot_gradient::{Paint, Shape};
use super::plot_image;
use super::sheet::{Anchor, Item, LineWidths, Pen, Sheet, font_size, text_width};
use super::trim_number;

fn n(v: f64) -> String {
    trim_number(v, 3)
}

/// The width of the outline in its own paint that closes the seams between
/// a shaded view's faces (mitcad#2660), sheet millimetres: below the
/// thinnest pen, so that the view's lines cover what it adds at the
/// outline.
const SHADE_SEAM: f64 = 0.06;

/// A colour (sRGB, 0 to 1) as `#rrggbb`.
fn hex(color: [f64; 3]) -> String {
    let [r, g, b] = super::shade::bytes(color);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// A line's paint: its pen's width (by the sheet's Line Widths,
/// mitcad#4683) and dashes in the group's ink (black, or an annotation's
/// own color, mitcad#3188).
fn stroke(pen: Pen, ink: &str, widths: &LineWidths) -> String {
    scaled_stroke(pen, ink, widths, 1.0)
}

/// [`stroke`] with the dashes and gaps `scale` times as long (mitcad#6007:
/// a title block line's Pattern Scale).
fn scaled_stroke(pen: Pen, ink: &str, widths: &LineWidths, scale: f64) -> String {
    let mut s = format!(
        r#" fill="none" stroke="{ink}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#,
        n(pen.width_in(widths))
    );
    if !pen.dashes().is_empty() {
        let dashes: Vec<String> = pen.dashes_scaled(scale).iter().map(|d| n(*d)).collect();
        let _ = write!(s, r#" stroke-dasharray="{}""#, dashes.join(" "));
    }
    s
}

/// The sheet as an SVG document.
pub fn write(sheet: &Sheet) -> String {
    write_plotted(sheet, None)
}

/// The sheet as an SVG document with its 2D drafting as plotted
/// (mitcad#4749) over its groups, on the paper its plot settings name.
pub fn write_plotted(sheet: &Sheet, plot: Option<&SheetPlot>) -> String {
    let h = sheet.height;
    // SVG's y runs down.
    let p = |x: f64, y: f64| format!("{} {}", n(x), n(h - y));
    let page = plot.and_then(|plot| plot.page.as_ref());
    let (page_w, page_h) = page.map_or((sheet.width, h), |page| (page.width, page.height));
    let mut out = String::new();
    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}mm" height="{hh}mm" viewBox="0 0 {w} {hh}">"#,
        w = n(page_w),
        hh = n(page_h)
    );
    let _ = writeln!(out, "<title>{}</title>", escape(&sheet.title));
    let _ = writeln!(
        out,
        r#"<rect x="0" y="0" width="{}" height="{}" fill="white"/>"#,
        n(page_w),
        n(page_h)
    );
    // A plot's paper (mitcad#4749): the sheet turned, scaled and centered
    // on it, its transform in SVG's y-down coordinates.
    if let Some(page) = page {
        let [a, b, c, d, e, f] = page.transform;
        let _ = writeln!(
            out,
            r#"<g transform="matrix({} {} {} {} {} {})">"#,
            n(a),
            n(-b),
            n(-c),
            n(d),
            n(c * h + e),
            n(page.height - d * h - f)
        );
    }
    // The shaded faces' gradients so far: their ids.
    let mut shades = 0usize;
    for group in &sheet.groups {
        match &group.id {
            Some(id) => {
                let _ = writeln!(out, r#"<g class="{}" id="{}">"#, group.class, escape(id));
            }
            None => {
                let _ = writeln!(out, r#"<g class="{}">"#, group.class);
            }
        }
        // An annotation's own color (mitcad#3188): its lines and arrows;
        // its texts in their own ink (mitcad#5680, its color unless given
        // another); the sheet's black otherwise, written as before.
        let ink = group.color.map_or("black", |c| c.hex());
        let text_fill = group
            .text_color
            .map(|c| format!(r#" fill="{}""#, c.hex()))
            .unwrap_or_default();
        for (index, item) in group.items.iter().enumerate() {
            match item {
                Item::Line { pen, a, b } => {
                    let _ = writeln!(
                        out,
                        r#"<line x1="{}" y1="{}" x2="{}" y2="{}"{}/>"#,
                        n(a[0]),
                        n(h - a[1]),
                        n(b[0]),
                        n(h - b[1]),
                        scaled_stroke(*pen, ink, &sheet.widths, group.dash_scale(index))
                    );
                }
                Item::Arc {
                    pen,
                    center,
                    radius,
                    start,
                    end,
                } => {
                    if end - start >= TAU - 1e-9 && !pen.dashes().is_empty() {
                        // A dashed circle's dashes start where the screen's
                        // and the PDF's do (mitcad#2477): at its start,
                        // counter-clockwise on paper, in two halves. An SVG
                        // circle starts at 0° and runs clockwise on paper,
                        // its dashes mirrored about its centre line.
                        let at =
                            |a: f64| p(center[0] + radius * a.cos(), center[1] + radius * a.sin());
                        let _ = writeln!(
                            out,
                            r#"<path d="M {} A {r} {r} 0 0 0 {} A {r} {r} 0 0 0 {}"{}/>"#,
                            at(*start),
                            at(start + PI),
                            at(*start),
                            stroke(*pen, ink, &sheet.widths),
                            r = n(*radius)
                        );
                    } else if end - start >= TAU - 1e-9 {
                        let _ = writeln!(
                            out,
                            r#"<circle cx="{}" cy="{}" r="{}"{}/>"#,
                            n(center[0]),
                            n(h - center[1]),
                            n(*radius),
                            stroke(*pen, ink, &sheet.widths)
                        );
                    } else {
                        let at =
                            |a: f64| p(center[0] + radius * a.cos(), center[1] + radius * a.sin());
                        // Counter-clockwise on paper is SVG's negative
                        // sweep, its y running down.
                        let large = i32::from(end - start > PI);
                        let _ = writeln!(
                            out,
                            r#"<path d="M {} A {r} {r} 0 {large} 0 {}"{}/>"#,
                            at(*start),
                            at(*end),
                            stroke(*pen, ink, &sheet.widths),
                            r = n(*radius)
                        );
                    }
                }
                Item::Polyline {
                    pen,
                    points,
                    closed,
                } => {
                    let list: Vec<String> = points
                        .iter()
                        .map(|q| format!("{},{}", n(q[0]), n(h - q[1])))
                        .collect();
                    let tag = if *closed { "polygon" } else { "polyline" };
                    let _ = writeln!(
                        out,
                        r#"<{tag} points="{}"{}/>"#,
                        list.join(" "),
                        stroke(*pen, ink, &sheet.widths)
                    );
                }
                Item::Fill { points } => {
                    let list: Vec<String> = points
                        .iter()
                        .map(|q| format!("{},{}", n(q[0]), n(h - q[1])))
                        .collect();
                    let _ = writeln!(
                        out,
                        r#"<polygon points="{}" fill="{ink}" stroke="none"/>"#,
                        list.join(" ")
                    );
                }
                Item::Shade { points, paint } => {
                    let list: Vec<String> = points
                        .iter()
                        .map(|q| format!("{},{}", n(q[0]), n(h - q[1])))
                        .collect();
                    // Its gradient in the sheet's coordinates (mitcad#2660),
                    // one colour when it has one; outlined in the same
                    // paint, a hair wide, so that no seam of the paper
                    // shows between neighbouring faces.
                    let fill = if paint.is_solid() {
                        hex(paint.colors[0])
                    } else {
                        shades += 1;
                        let _ = writeln!(
                            out,
                            r##"<defs><linearGradient id="shade-{shades}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs>"##,
                            n(paint.from[0]),
                            n(h - paint.from[1]),
                            n(paint.to[0]),
                            n(h - paint.to[1]),
                            hex(paint.colors[0]),
                            hex(paint.colors[1])
                        );
                        format!("url(#shade-{shades})")
                    };
                    let _ = writeln!(
                        out,
                        r#"<polygon points="{}" fill="{fill}" stroke="{fill}" stroke-width="{}" stroke-linejoin="round"/>"#,
                        list.join(" "),
                        n(SHADE_SEAM)
                    );
                }
                Item::Image {
                    at,
                    size,
                    kind,
                    data,
                } => {
                    // Stretched over its box, which has its proportions
                    // already; `xlink:href` for the readers of SVG 1.1.
                    let _ = writeln!(
                        out,
                        r#"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" xlink:href="data:{};base64,{}"/>"#,
                        n(at[0]),
                        n(h - at[1] - size[1]),
                        n(size[0]),
                        n(size[1]),
                        kind.media_type(),
                        data.base64()
                    );
                }
                Item::Text {
                    at,
                    height,
                    angle,
                    anchor,
                    text,
                    face,
                } => {
                    let anchor = match anchor {
                        Anchor::Start => "start",
                        Anchor::Middle => "middle",
                        Anchor::End => "end",
                    };
                    let (x, y) = (n(at[0]), n(h - at[1]));
                    let turn = if angle.abs() > 1e-12 {
                        format!(r#" transform="rotate({} {x} {y})""#, n(-angle.to_degrees()))
                    } else {
                        String::new()
                    };
                    // A table's styled header (mitcad#5247): its weight and
                    // slant; a regular text is written as before.
                    let mut letters = String::new();
                    if face.bold {
                        letters.push_str(r#" font-weight="bold""#);
                    }
                    if face.italic {
                        letters.push_str(r#" font-style="italic""#);
                    }
                    let _ = writeln!(
                        out,
                        r#"<text x="{x}" y="{y}" font-family="Helvetica, Arial, sans-serif" font-size="{}"{letters} text-anchor="{anchor}"{turn}{text_fill}>{}</text>"#,
                        n(font_size(*height)),
                        escape(text)
                    );
                }
            }
        }
        let _ = writeln!(out, "</g>");
    }
    if let Some(plot) = plot {
        plot_groups(&mut out, plot, h);
    }
    if page.is_some() {
        let _ = writeln!(out, "</g>");
    }
    let _ = writeln!(out, "</svg>");
    out
}

/// The thinnest line a plot draws in SVG, which has no device's thinnest
/// line, millimeters.
const PLOT_HAIRLINE: f64 = 0.05;

/// A `#rrggbb` color of red, green and blue from 0 to 1.
fn plot_hex(color: [f64; 3]) -> String {
    let byte = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    let [r, g, b] = color.map(byte);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A space's flat points on the sheet, in SVG's coordinates (`x,y x,y`).
fn plot_points(layer: &PlotLayer, points: &[f64], h: f64) -> String {
    let pairs: Vec<String> = points
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[x, y]| {
            let [x, y] = layer.place(*x, *y);
            format!("{},{}", n(x), n(h - y))
        })
        .collect();
    pairs.join(" ")
}

/// Rings as an SVG path's data, each closed.
fn plot_rings(layer: &PlotLayer, rings: &[Vec<f64>], h: f64) -> String {
    let mut d = String::new();
    for ring in rings {
        let points = plot_points(layer, ring, h);
        if !points.is_empty() {
            let _ = write!(d, "M{}Z", points.replace(' ', " L"));
        }
    }
    d
}

/// A hatch's gradient (mitcad#5034) as the Model tab paints it: its
/// paint, a `linearGradient` or `radialGradient` in the sheet's
/// coordinates (`plot-gradient-<number>`, `gradients` the ones so far)
/// written before it, or its one color (a monochrome plot's).
fn plot_paint(out: &mut String, paint: &Paint, gradients: &mut usize, h: f64) -> String {
    if let Some(color) = paint.solid() {
        return plot_hex(color);
    }
    *gradients += 1;
    let id = format!("plot-gradient-{gradients}");
    let stops: String = paint
        .stops
        .iter()
        .map(|(offset, color)| {
            format!(
                r#"<stop offset="{}" stop-color="{}"/>"#,
                n(*offset),
                plot_hex(*color)
            )
        })
        .collect();
    let _ = match paint.shape {
        Shape::Linear { from, to } => writeln!(
            out,
            r#"<defs><linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}">{stops}</linearGradient></defs>"#,
            n(from[0]),
            n(h - from[1]),
            n(to[0]),
            n(h - to[1])
        ),
        Shape::Radial { center, radius } => writeln!(
            out,
            r#"<defs><radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{}" cy="{}" r="{}">{stops}</radialGradient></defs>"#,
            n(center[0]),
            n(h - center[1]),
            n(radius)
        ),
    };
    format!("url(#{id})")
}

/// A sheet's drafting as plotted: each space a group, a viewport's
/// clipped to its window, a detail's to its circle; each pen group's wipeouts (white), fills,
/// polylines' widths, gradients ([`plot_paint`]), lines, dots and texts in
/// its color, line weight and opacity.
fn plot_groups(out: &mut String, plot: &SheetPlot, h: f64) {
    let mut gradients = 0usize;
    let mut rasters = 0usize;
    for (k, layer) in plot.layers.iter().enumerate() {
        let clip = match (layer.circle, layer.clip) {
            (Some((center, radius)), _) => {
                let _ = writeln!(
                    out,
                    r#"<clipPath id="plot-clip-{k}"><circle cx="{}" cy="{}" r="{}"/></clipPath>"#,
                    n(center[0]),
                    n(h - center[1]),
                    n(radius)
                );
                format!(r#" clip-path="url(#plot-clip-{k})""#)
            }
            (None, Some([min, max])) => {
                let _ = writeln!(
                    out,
                    r#"<clipPath id="plot-clip-{k}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath>"#,
                    n(min[0]),
                    n(h - max[1]),
                    n(max[0] - min[0]),
                    n(max[1] - min[1])
                );
                format!(r#" clip-path="url(#plot-clip-{k})""#)
            }
            (None, None) => String::new(),
        };
        let view = layer
            .view
            .map_or_else(String::new, |v| format!(r#" id="plot-V{v}""#));
        let _ = writeln!(out, r#"<g class="drafting"{view}{clip}>"#);
        for group in &layer.groups {
            let color = plot_hex(group_rgb(group));
            let opacity = group.alpha.map_or_else(String::new, |a| {
                format!(r#" opacity="{}""#, n(f64::from(a) / 255.0))
            });
            let _ = writeln!(out, r#"<g{opacity}>"#);
            // Raster images under the group's lines (mitcad#5219).
            for paint in &group.images {
                plot_raster(out, layer, paint, h, &mut rasters);
            }
            for ring in &group.wipeouts {
                let d = plot_rings(layer, std::slice::from_ref(ring), h);
                let _ = writeln!(out, r#"<path d="{d}" fill="white" stroke="none"/>"#);
            }
            for rings in &group.fills {
                let d = plot_rings(layer, rings, h);
                let _ = writeln!(
                    out,
                    r#"<path d="{d}" fill="{color}" fill-rule="evenodd" stroke="none"/>"#
                );
            }
            // Polylines' widths by the nonzero rule (mitcad#6196).
            for rings in &group.bands {
                let d = plot_rings(layer, rings, h);
                let _ = writeln!(
                    out,
                    r#"<path d="{d}" fill="{color}" fill-rule="nonzero" stroke="none"/>"#
                );
            }
            for gradient in &group.gradients {
                let Some(paint) = Paint::of(gradient, layer, group_rgb(group)) else {
                    continue;
                };
                let fill = plot_paint(out, &paint, &mut gradients, h);
                let d = plot_rings(layer, &gradient.rings, h);
                let _ = writeln!(
                    out,
                    r#"<path d="{d}" fill="{fill}" fill-rule="evenodd" stroke="none"/>"#
                );
            }
            let width = n(group_width(group).max(PLOT_HAIRLINE));
            for line in group.lines.iter().filter(|l| l.len() >= 4) {
                let _ = writeln!(
                    out,
                    r#"<polyline points="{}" fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                    plot_points(layer, line, h)
                );
            }
            let r = n(dot_width(group) / 2.0);
            for [x, y] in group.dots.as_chunks::<2>().0 {
                let [x, y] = layer.place(*x, *y);
                let _ = writeln!(
                    out,
                    r#"<circle cx="{}" cy="{}" r="{r}" fill="{color}"/>"#,
                    n(x),
                    n(h - y)
                );
            }
            for run in &group.texts {
                // Within the clip boundaries of the clipped references it
                // is drawn through (mitcad#5215).
                let opened = open_text_clips(out, layer, run, h);
                plot_text(out, layer, run, &color, h);
                for _ in 0..opened {
                    let _ = writeln!(out, "</g>");
                }
            }
            let _ = writeln!(out, "</g>");
        }
        let _ = writeln!(out, "</g>");
    }
}

/// A 2D drafting image plotted (mitcad#5219): the file as it is, its
/// media type and base64 in the image's `href`, drawn onto its
/// parallelogram, over white unless transparent, clipped by its boundary
/// (`plot-image-clip-<number>`; inverted: outside it), faded, its
/// brightness and contrast as a tone filter (`plot-image-tone-<number>`).
/// An image whose file is not there: its frame alone, which the renderer
/// drew.
fn plot_raster(
    out: &mut String,
    layer: &PlotLayer,
    paint: &mitcad_model::drafting::render::ImagePaint,
    h: f64,
    count: &mut usize,
) {
    let Some(file) = plot_image::read(paint) else {
        return;
    };
    *count += 1;
    let k = *count;
    let mut attrs = String::new();
    if paint.clip.len() >= 6 {
        let mut rings = vec![paint.clip.clone()];
        if paint.inverted {
            rings.insert(0, plot_image::outline(paint));
        }
        let d = plot_rings(layer, &rings, h);
        let _ = writeln!(
            out,
            r#"<clipPath id="plot-image-clip-{k}"><path d="{d}" clip-rule="evenodd"/></clipPath>"#
        );
        let _ = write!(attrs, r#" clip-path="url(#plot-image-clip-{k})""#);
    }
    // A PDF underlay page's image within the page's clip (mitcad#5319): a
    // group of its own round the image's.
    let page_rings: Vec<Vec<f64>> = paint
        .page_clip
        .iter()
        .filter(|r| r.len() >= 6)
        .cloned()
        .collect();
    let page_clipped = !page_rings.is_empty();
    if page_clipped {
        let d = plot_rings(layer, &page_rings, h);
        let _ = writeln!(
            out,
            r#"<clipPath id="plot-image-page-clip-{k}"><path d="{d}" clip-rule="evenodd"/></clipPath>"#
        );
        let _ = writeln!(out, r#"<g clip-path="url(#plot-image-page-clip-{k})">"#);
    }
    if paint.fade > 0 {
        let _ = write!(
            attrs,
            r#" opacity="{}""#,
            n(1.0 - f64::from(paint.fade.min(100)) / 100.0)
        );
    }
    let filter = match plot_image::tone_map(paint.brightness, paint.contrast) {
        Some((slope, intercept)) => {
            let f = format!(
                r#"type="linear" slope="{}" intercept="{}""#,
                n(slope),
                n(intercept)
            );
            let _ = writeln!(
                out,
                r#"<filter id="plot-image-tone-{k}" color-interpolation-filters="sRGB"><feComponentTransfer><feFuncR {f}/><feFuncG {f}/><feFuncB {f}/></feComponentTransfer></filter>"#
            );
            format!(r#" filter="url(#plot-image-tone-{k})""#)
        }
        None => String::new(),
    };
    let _ = writeln!(out, r#"<g class="image"{attrs}>"#);
    if !paint.transparent {
        let d = plot_rings(layer, &[plot_image::outline(paint)], h);
        let _ = writeln!(out, r#"<path d="{d}" fill="white" stroke="none"/>"#);
    }
    // The image's unit square, its top left corner first, onto the sheet.
    let [at, right, up] = plot_image::corners(layer, paint);
    let matrix = [
        right[0] - at[0],
        -(right[1] - at[1]),
        -(up[0] - at[0]),
        up[1] - at[1],
        up[0],
        h - up[1],
    ]
    .map(n)
    .join(" ");
    let data = mitcad_model::library::encode_base64(&file.bytes);
    let _ = writeln!(
        out,
        r#"<image x="0" y="0" width="1" height="1" preserveAspectRatio="none" transform="matrix({matrix})"{filter} href="data:{};base64,{data}"/>"#,
        file.mime
    );
    let _ = writeln!(out, "</g>");
    if page_clipped {
        let _ = writeln!(out, "</g>");
    }
}

/// Opens a group clipped by each clip boundary of a text run
/// (mitcad#5215), its clip path defined before it (an inverted one's the
/// sheet round its boundary, even-odd); how many groups it opened.
fn open_text_clips(
    out: &mut String,
    layer: &PlotLayer,
    run: &mitcad_model::drafting::TextRun,
    h: f64,
) -> usize {
    let mut opened = 0;
    for clip in &run.clips {
        if clip.ring.len() < 6 {
            continue;
        }
        let mut d = String::new();
        if clip.inverted {
            d.push_str("M-100000,-100000H100000V100000H-100000Z");
        }
        for (k, [x, y]) in clip.ring.as_chunks::<2>().0.iter().enumerate() {
            let [x, y] = layer.place(*x, *y);
            let _ = write!(d, "{}{},{}", if k == 0 { "M" } else { "L" }, n(x), n(h - y));
        }
        d.push('Z');
        // An id of its own: where it starts in the document.
        let id = format!("xclip{}", out.len());
        let _ = writeln!(
            out,
            r#"<clipPath id="{id}"><path d="{d}" clip-rule="evenodd"/></clipPath><g clip-path="url(#{id})">"#
        );
        opened += 1;
    }
    opened
}

/// A plotted text in Helvetica, stretched to its width, turned, slanted
/// and mirrored as the renderer laid it out.
fn plot_text(
    out: &mut String,
    layer: &PlotLayer,
    run: &mitcad_model::drafting::TextRun,
    color: &str,
    h: f64,
) {
    let height = run.height * layer.scale;
    if !(height.is_finite() && height > 0.0) || run.text.is_empty() {
        return;
    }
    let natural = text_width(&run.text, height);
    let width = run.width * layer.scale;
    let stretch = if natural > 0.0 && width > 0.0 {
        width / natural
    } else {
        1.0
    };
    let (s, c) = (run.rotation + layer.turn.radians()).sin_cos();
    let slant = run.oblique.tan();
    let (mut a, mut b) = (stretch * c, stretch * s);
    let (mut cc, mut d) = (-s + slant * c, c + slant * s);
    if run.mirror & 2 != 0 {
        a = -a;
        b = -b;
    }
    if run.mirror & 4 != 0 {
        cc = -cc;
        d = -d;
    }
    let [x, y] = layer.place(run.at[0], run.at[1]);
    // In SVG's y-down coordinates.
    let _ = writeln!(
        out,
        r#"<text transform="matrix({} {} {} {} {} {})" font-family="Helvetica, Arial, sans-serif" font-size="{}" fill="{color}">{}</text>"#,
        n(a),
        n(-b),
        n(-cc),
        n(d),
        n(x),
        n(h - y),
        n(font_size(height)),
        escape(&run.text)
    );
}

#[cfg(test)]
#[path = "svg_tests.rs"]
mod tests;
