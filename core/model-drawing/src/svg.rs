// SPDX-License-Identifier: MIT
//! A sheet as an SVG drawing in millimetres: one `<g class="…">` per group
//! (`view` with the view's `id`, `dimension`, `hole-row`, …), black lines (an
//! annotation of its own color, mitcad#3188, in that color) of ISO 128's
//! widths, texts in Helvetica (or the viewer's sans serif),
//! a title block's images (mitcad#1625) as `<image>`s with their files as
//! data URLs.

use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;

use super::sheet::{Anchor, Item, LineWidths, Pen, Sheet, font_size};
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
    let mut s = format!(
        r#" fill="none" stroke="{ink}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#,
        n(pen.width_in(widths))
    );
    if !pen.dashes().is_empty() {
        let dashes: Vec<String> = pen.dashes().iter().map(|d| n(*d)).collect();
        let _ = write!(s, r#" stroke-dasharray="{}""#, dashes.join(" "));
    }
    s
}

/// The sheet as an SVG document.
pub fn write(sheet: &Sheet) -> String {
    let h = sheet.height;
    // SVG's y runs down.
    let p = |x: f64, y: f64| format!("{} {}", n(x), n(h - y));
    let mut out = String::new();
    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}mm" height="{hh}mm" viewBox="0 0 {w} {hh}">"#,
        w = n(sheet.width),
        hh = n(h)
    );
    let _ = writeln!(out, "<title>{}</title>", escape(&sheet.title));
    let _ = writeln!(
        out,
        r#"<rect x="0" y="0" width="{}" height="{}" fill="white"/>"#,
        n(sheet.width),
        n(h)
    );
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
        // An annotation's own color (mitcad#3188): its lines, arrows and
        // texts; the sheet's black otherwise, written as before.
        let ink = group.color.map_or("black", |c| c.hex());
        let text_fill = group
            .color
            .map(|c| format!(r#" fill="{}""#, c.hex()))
            .unwrap_or_default();
        for item in &group.items {
            match item {
                Item::Line { pen, a, b } => {
                    let _ = writeln!(
                        out,
                        r#"<line x1="{}" y1="{}" x2="{}" y2="{}"{}/>"#,
                        n(a[0]),
                        n(h - a[1]),
                        n(b[0]),
                        n(h - b[1]),
                        stroke(*pen, ink, &sheet.widths)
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
    let _ = writeln!(out, "</svg>");
    out
}

#[cfg(test)]
#[path = "svg_tests.rs"]
mod tests;
