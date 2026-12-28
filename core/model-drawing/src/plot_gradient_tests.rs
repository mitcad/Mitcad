// SPDX-License-Identifier: MIT
//! Writer tests of a hatch's gradient as plotted (mitcad#5034): a linear
//! and a spherical gradient on a sheet's model space viewport, written as
//! a PDF and an SVG, each read back as a picture and compared with the
//! Model tab's painting of them (the app's `gradientBrush` in
//! `DraftingTiles.cpp`, written out here in its device's pixels) through
//! the viewport's window; every kind against that painting; a monochrome
//! plot's gradients black.

use std::f64::consts::FRAC_PI_6;

use serde_json::json;

use super::def::{Drawing, DrawingSheet};
use super::drafting_def::DrawingDrafting;
use super::pdf;
use super::plot::{PlotLayer, sheet_plot};
use super::plot_gradient::Paint;
use super::shade;
use super::sheet::Sheet;
use super::svg;
use mitcad_model::drafting::entity::{
    Boundary, Color, Common, EntityKind, GRADIENT_NAMES, Gradient, Hatch, HatchLoop, Vertex,
};
use mitcad_model::drafting::plot::PlotSettings;
use mitcad_model::drafting::render::GradientFill;
use mitcad_model::drafting::{Drafting, Handle, SpaceId};

type P2 = [f64; 2];
/// Red, green and blue from 0 to 255.
type Rgb = [f64; 3];
/// A triangle of a mesh: its corners and their colors.
type Triangle = ([P2; 3], [Rgb; 3]);
/// The clips a PDF paints inside: each rings (even-odd).
type Clips = Vec<Vec<Vec<P2>>>;

const WHITE: Rgb = [255.0; 3];
const RED: Rgb = [255.0, 0.0, 0.0];
const BLUE: Rgb = [0.0, 0.0, 255.0];

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// The greatest difference of two colors' channels.
fn difference(a: Rgb, b: Rgb) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f64::max)
}

// --- The Model tab's painting ----------------------------------------------------

/// A gradient as the Model tab paints it: the app's `gradientBrush`
/// (`app/drawings/DraftingTiles.cpp`) in a device of `PX` pixels per
/// unit with its y down.
struct Tab {
    kind: String,
    angle: f64,
    shift: f64,
    first: Rgb,
    last: Rgb,
    /// The area's box in the space: min and max.
    area: [P2; 2],
}

/// The Model tab's pixels per unit.
const PX: f64 = 4.0;

/// A point of the space on the Model tab's device.
fn device(p: P2) -> P2 {
    [PX * p[0], 1000.0 - PX * p[1]]
}

impl Tab {
    /// Its color at a point of the space inside its area.
    fn at(&self, p: P2) -> Rgb {
        let (mut first, mut last) = (self.first, self.last);
        let lower = self.kind.to_lowercase();
        let kind = match lower.strip_prefix("inv") {
            Some(rest) => {
                std::mem::swap(&mut first, &mut last);
                rest
            }
            None => lower.as_str(),
        };
        // The box of the area on the device, and the direction there.
        let [a, b] = [device(self.area[0]), device(self.area[1])];
        let (left, right) = (a[0].min(b[0]), a[0].max(b[0]));
        let (top, bottom) = (a[1].min(b[1]), a[1].max(b[1]));
        let (width, height) = (right - left, bottom - top);
        let origin = device([0.0, 0.0]);
        let to = device([self.angle.cos(), self.angle.sin()]);
        let along = [to[0] - origin[0], to[1] - origin[1]];
        let length = along[0].hypot(along[1]);
        let along = [along[0] / length, along[1] / length];
        let half = 0.5 * (along[0].abs() * width + along[1].abs() * height);
        let half = half.max(0.5);
        let shift = self.shift.clamp(0.0, 1.0);
        let middle = [
            (left + right) / 2.0 + along[0] * shift * half,
            (top + bottom) / 2.0 + along[1] * shift * half,
        ];
        let q = device(p);
        if kind == "spherical" || kind == "hemispherical" {
            let (center, radius) = if kind == "hemispherical" {
                let center = [middle[0] - along[0] * half, middle[1] - along[1] * half];
                (center, 2.0 * half)
            } else {
                (middle, half)
            };
            // QRadialGradient: the last at the center, the first at the
            // radius (at least a pixel).
            let distance = (q[0] - center[0]).hypot(q[1] - center[1]);
            let t = (distance / radius.max(1.0)).clamp(0.0, 1.0);
            return mix(last, first, t);
        }
        // QLinearGradient from the middle less half the extent to the
        // middle plus it.
        let start = [middle[0] - along[0] * half, middle[1] - along[1] * half];
        let into = (q[0] - start[0]) * along[0] + (q[1] - start[1]) * along[1];
        let t = (into / (2.0 * half)).clamp(0.0, 1.0);
        match kind {
            "cylinder" if t <= 0.5 => mix(first, last, t / 0.5),
            "cylinder" => mix(last, first, (t - 0.5) / 0.5),
            "curved" if t <= 0.3 => mix(first, last, t / 0.3),
            "curved" => last,
            _ => mix(first, last, t),
        }
    }
}

// --- Every kind against the Model tab ----------------------------------------------

/// The color a triangle of these corners' colors has at `p`, when `p` is
/// in it.
fn in_triangle(corners: [P2; 3], colors: [Rgb; 3], p: P2) -> Option<Rgb> {
    let [a, b, c] = corners;
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if area.abs() < 1e-12 {
        return None;
    }
    let wb = ((p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1])) / area;
    let wc = ((b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])) / area;
    let wa = 1.0 - wb - wc;
    let e = -1e-9;
    if wa < e || wb < e || wc < e {
        return None;
    }
    let mixed = |k: usize| wa * colors[0][k] + wb * colors[1][k] + wc * colors[2][k];
    Some([mixed(0), mixed(1), mixed(2)])
}

/// A paint's color by its mesh (the PDF's shading): each polygon fanned
/// from its first corner, the corners in 8-bit colors and the colors
/// between mixed linearly, as a PDF viewer paints them.
fn mesh_at(mesh: &[(Vec<P2>, shade::Gradient)], p: P2) -> Option<Rgb> {
    let mut out = None;
    for (points, paint) in mesh {
        for i in 1..points.len() - 1 {
            let corners = [points[0], points[i], points[i + 1]];
            let colors = corners.map(|c| shade::bytes(paint.at(c)).map(f64::from));
            if let Some(color) = in_triangle(corners, colors, p) {
                out = Some(color);
            }
        }
    }
    out
}

#[test]
fn every_kind_is_laid_out_as_the_model_tab_paints_it() {
    // Placed on the sheet at twice its size, moved.
    let layer = PlotLayer {
        view: None,
        scale: 2.0,
        turn: Default::default(),
        offset: [30.0, 20.0],
        clip: None,
        circle: None,
        groups: Vec::new(),
    };
    let area: [P2; 2] = [[0.0, 0.0], [40.0, 20.0]];
    let ring = vec![0.0, 0.0, 40.0, 0.0, 40.0, 20.0, 0.0, 20.0];
    for kind in GRADIENT_NAMES {
        for (angle, shift) in [(0.0, 0.0), (FRAC_PI_6, 0.0), (2.0, 0.6)] {
            let fill = GradientFill {
                rings: vec![ring.clone()],
                kind: kind.to_lowercase(),
                angle,
                shift,
                // The last left out: the pen's.
                colors: vec![Some("#ff0000".to_string()), None],
            };
            let paint = Paint::of(&fill, &layer, [0.0, 0.0, 1.0]).unwrap();
            assert_eq!(paint.bounds, [[30.0, 20.0], [110.0, 60.0]]);
            let tab = Tab {
                kind: kind.to_string(),
                angle,
                shift,
                first: RED,
                last: BLUE,
                area,
            };
            let mesh = paint.mesh();
            for i in 0..40 {
                for j in 0..20 {
                    let at = [i as f64 + 0.5, j as f64 + 0.5];
                    let placed = layer.place(at[0], at[1]);
                    let want = tab.at(at);
                    let got = paint.at(placed).map(|c| c * 255.0);
                    assert!(
                        difference(got, want) < 0.01,
                        "{kind} {angle} {shift} at {at:?}: {got:?}, the Model tab {want:?}"
                    );
                    let meshed = mesh_at(&mesh, placed)
                        .unwrap_or_else(|| panic!("{kind} {angle}: no mesh at {at:?}"));
                    assert!(
                        difference(meshed, want) <= 1.5,
                        "{kind} {angle} {shift} at {at:?}: mesh {meshed:?}, tab {want:?}"
                    );
                }
            }
        }
    }
}

// --- A sheet plotted -------------------------------------------------------------

/// A rectangle's hatch with this gradient.
fn gradient_hatch(min: P2, max: P2, gradient: Gradient) -> EntityKind {
    let corner = |x: f64, y: f64| Vertex::at([x, y]);
    EntityKind::Hatch(Hatch {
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
                    corner(min[0], min[1]),
                    corner(max[0], min[1]),
                    corner(max[0], max[1]),
                    corner(min[0], max[1]),
                ],
                closed: true,
            },
            sources: Vec::new(),
        }],
        pattern_lines: Vec::new(),
        seeds: Vec::new(),
        gradient: Some(gradient),
    })
}

/// The linear gradient's area, the spherical's, and the viewport's window
/// (which cuts the spherical's right part off), in the model space.
const LINEAR_AREA: [P2; 2] = [[0.0, 0.0], [100.0, 50.0]];
const SPHERICAL_AREA: [P2; 2] = [[0.0, 60.0], [100.0, 110.0]];
const WINDOW: [P2; 2] = [[-10.0, -10.0], [90.0, 120.0]];
/// Where the window's middle lies on the A3 sheet, at 1:1.
const PLACE: P2 = [200.0, 150.0];

/// The two gradients as the Model tab paints them: red to blue at 30
/// degrees, and spherical, blue in yellow.
fn tabs() -> [Tab; 2] {
    [
        Tab {
            kind: "LINEAR".to_string(),
            angle: FRAC_PI_6,
            shift: 0.0,
            first: RED,
            last: BLUE,
            area: LINEAR_AREA,
        },
        Tab {
            kind: "SPHERICAL".to_string(),
            angle: 0.0,
            shift: 0.0,
            first: [255.0, 255.0, 0.0],
            last: BLUE,
            area: SPHERICAL_AREA,
        },
    ]
}

/// A drawing of one A3 sheet whose model space viewport shows the two
/// gradients.
fn gradient_drawing() -> Drawing {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let linear = Gradient {
        name: "LINEAR".to_string(),
        angle: FRAC_PI_6,
        shift: 0.0,
        one_color: false,
        tint: 0.0,
        colors: vec![Color::Index(1), Color::Rgb([0, 0, 255])],
    };
    let spherical = Gradient {
        name: "SPHERICAL".to_string(),
        angle: 0.0,
        shift: 0.0,
        one_color: false,
        tint: 0.0,
        colors: vec![Color::Index(2), Color::Index(5)],
    };
    for (area, gradient) in [(LINEAR_AREA, linear), (SPHERICAL_AREA, spherical)] {
        d.add(
            &SpaceId::Model,
            Common::on(layer),
            gradient_hatch(area[0], area[1], gradient),
        )
        .unwrap();
    }
    let views = json!([{
        "id": 1,
        "kind": {"type": "base", "direction": "front"},
        "place": PLACE,
        "subject": {
            "type": "model_space",
            "window": {"min": WINDOW[0], "max": WINDOW[1]},
            "scale": 1.0,
            "frozen_layers": [],
        }
    }]);
    let mut drawing: Drawing =
        serde_json::from_value(json!({"uid": "D1", "name": "Drawing1", "sheets": []})).unwrap();
    let mut sheet = DrawingSheet::new("Sheet1");
    sheet.size = super::SheetSize::A3;
    sheet.paper = Some("P1".to_owned());
    sheet.views = serde_json::from_value(views).unwrap_or_else(|e| panic!("{e}"));
    drawing.sheets.push(sheet.into());
    drawing.drafting = DrawingDrafting::of(d);
    drawing
}

/// The sheet's PDF and SVG with its drafting plotted, and its height.
fn written(drawing: &Drawing) -> (Vec<u8>, String, f64) {
    let (w, h) = drawing.sheets[0].dimensions();
    let plot = sheet_plot(drawing, 0, w, h).unwrap();
    assert!(plot.page.is_none(), "plotted on the sheet's own paper");
    let sheet = Sheet {
        width: w,
        height: h,
        title: "Plot".to_owned(),
        groups: Vec::new(),
        widths: Default::default(),
    };
    let bytes = pdf::write_plotted(std::slice::from_ref(&sheet), &[Some(plot.clone())], "Plot");
    let text = svg::write_plotted(&sheet, Some(&plot));
    (bytes, text, h)
}

/// A point of the model space on the sheet.
fn on_sheet(p: P2) -> P2 {
    let middle = [
        (WINDOW[0][0] + WINDOW[1][0]) / 2.0,
        (WINDOW[0][1] + WINDOW[1][1]) / 2.0,
    ];
    [p[0] - middle[0] + PLACE[0], p[1] - middle[1] + PLACE[1]]
}

fn inside(p: P2, [min, max]: [P2; 2]) -> bool {
    (min[0]..=max[0]).contains(&p[0]) && (min[1]..=max[1]).contains(&p[1])
}

/// The picture the Model tab's paintings make through the viewport's
/// window at a point of the sheet: `paint` of each gradient inside its
/// area and the window, white elsewhere.
fn expected(p: P2, paint: &dyn Fn(&Tab, P2) -> Rgb) -> Rgb {
    let window = [on_sheet(WINDOW[0]), on_sheet(WINDOW[1])];
    if !inside(p, window) {
        return WHITE;
    }
    let origin = on_sheet([0.0, 0.0]);
    for tab in tabs() {
        let area = [on_sheet(tab.area[0]), on_sheet(tab.area[1])];
        if inside(p, area) {
            return paint(&tab, [p[0] - origin[0], p[1] - origin[1]]);
        }
    }
    WHITE
}

/// Compares a picture with the expected one over the part of the sheet
/// the viewport lies on, a sample a millimeter, off the areas' edges: the
/// samples inside the gradients and the greatest difference.
fn compare(picture: &dyn Fn(P2) -> Rgb, paint: &dyn Fn(&Tab, P2) -> Rgb) -> (usize, f64) {
    let mut painted = 0;
    let mut worst: f64 = 0.0;
    for i in 0..130 {
        for j in 0..140 {
            let p = [135.25 + i as f64, 80.25 + j as f64];
            let want = expected(p, paint);
            let got = picture(p);
            painted += usize::from(want != WHITE);
            let d = difference(got, want);
            assert!(d <= 3.0, "at {p:?}: {got:?}, the Model tab's {want:?}");
            worst = worst.max(d);
        }
    }
    (painted, worst)
}

/// Whether a point is inside rings by the even-odd rule.
fn in_rings(rings: &[Vec<P2>], p: P2) -> bool {
    let mut crossings = 0;
    for ring in rings {
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if x > p[0] {
                    crossings += 1;
                }
            }
        }
    }
    crossings % 2 == 1
}

// --- The PDF read back as a picture ----------------------------------------------

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| i + from)
}

/// A PDF's first stream: its first page's content.
fn page_content(bytes: &[u8]) -> String {
    let start = find(bytes, b"stream\n", 0).unwrap() + "stream\n".len();
    let end = find(bytes, b"\nendstream", start).unwrap();
    String::from_utf8_lossy(&bytes[start..end]).into_owned()
}

/// What follows `key` in a text.
fn after<'a>(text: &'a str, key: &str) -> &'a str {
    &text[text.find(key).unwrap() + key.len()..]
}

/// A mesh shading's coordinate: its 32 bits between `low` and `high`.
fn decoded(v: u32, low: f64, high: f64) -> f64 {
    low + (high - low) * f64::from(v) / f64::from(u32::MAX)
}

/// A mesh shading's triangles (type 4, 32-bit coordinates, 8-bit colors)
/// by its name in the first page's resources.
fn shading_triangles(bytes: &[u8], name: &str) -> Vec<Triangle> {
    let text = String::from_utf8_lossy(bytes);
    let entry = after(after(&text, "/Shading << "), &format!("{name} "));
    let number: usize = entry.split_whitespace().next().unwrap().parse().unwrap();
    let object = find(bytes, format!("\n{number} 0 obj\n").as_bytes(), 0).unwrap();
    let start = find(bytes, b"stream\n", object).unwrap();
    let dict = String::from_utf8_lossy(&bytes[object..start]).into_owned();
    assert!(dict.contains("/ShadingType 4"), "{dict}");
    let decode: Vec<f64> = after(&dict, "/Decode [")
        .split(']')
        .next()
        .unwrap()
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect();
    let length: usize = after(&dict, "/Length ")
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let stream = &bytes[start + "stream\n".len()..][..length];
    let corners: Vec<(P2, Rgb)> = stream
        .as_chunks::<12>()
        .0
        .iter()
        .map(|c| {
            let x = u32::from_be_bytes([c[1], c[2], c[3], c[4]]);
            let y = u32::from_be_bytes([c[5], c[6], c[7], c[8]]);
            let at = [
                decoded(x, decode[0], decode[1]),
                decoded(y, decode[2], decode[3]),
            ];
            (at, [c[9], c[10], c[11]].map(f64::from))
        })
        .collect();
    corners
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| ([t[0].0, t[1].0, t[2].0], [t[0].1, t[1].1, t[2].1]))
        .collect()
}

/// What a PDF content paints: rings in a color, or a shading's
/// triangles.
enum Painted {
    Fill(Vec<Vec<P2>>, Rgb),
    Shading(Vec<Triangle>),
}

/// The page's picture: its fills and shadings, each inside its clips, in
/// order over white (the page's scale to points left out: millimeters).
fn pdf_picture(bytes: &[u8]) -> impl Fn(P2) -> Rgb {
    let content = page_content(bytes);
    let mut operands: Vec<f64> = Vec::new();
    let mut name = String::new();
    // The graphics states: their clips and fill color (0 to 1).
    let mut states: Vec<(Clips, Rgb)> = vec![(Vec::new(), [0.0; 3])];
    let mut path: Vec<Vec<P2>> = Vec::new();
    let mut painted: Vec<(Clips, Painted)> = Vec::new();
    for token in content.split_whitespace() {
        if let Ok(v) = token.parse::<f64>() {
            operands.push(v);
            continue;
        }
        if token.starts_with('/') {
            name = token.to_string();
            continue;
        }
        let ops = std::mem::take(&mut operands);
        let arg = |i: usize| ops[ops.len() - i];
        match token {
            "q" => {
                let top = states.last().unwrap().clone();
                states.push(top);
            }
            "Q" => {
                states.pop();
            }
            "m" => path.push(vec![[arg(2), arg(1)]]),
            "l" => path.last_mut().unwrap().push([arg(2), arg(1)]),
            "re" => {
                let (x, y, w, h) = (arg(4), arg(3), arg(2), arg(1));
                path.push(vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]);
            }
            "W" | "W*" => states.last_mut().unwrap().0.push(path.clone()),
            "n" | "S" => path.clear(),
            "f" | "f*" => {
                let (clips, color) = states.last().unwrap().clone();
                let color = color.map(|c| (c * 255.0).round());
                painted.push((clips, Painted::Fill(std::mem::take(&mut path), color)));
            }
            "rg" => states.last_mut().unwrap().1 = [arg(3), arg(2), arg(1)],
            "g" => states.last_mut().unwrap().1 = [arg(1); 3],
            "sh" => {
                let clips = states.last().unwrap().0.clone();
                let triangles = shading_triangles(bytes, &name);
                painted.push((clips, Painted::Shading(triangles)));
            }
            _ => {}
        }
    }
    move |p: P2| {
        let mut color = WHITE;
        for (clips, paint) in &painted {
            if !clips.iter().all(|c| in_rings(c, p)) {
                continue;
            }
            match paint {
                Painted::Fill(rings, c) => {
                    if in_rings(rings, p) {
                        color = *c;
                    }
                }
                Painted::Shading(triangles) => {
                    for (corners, colors) in triangles {
                        if let Some(c) = in_triangle(*corners, *colors, p) {
                            color = c;
                        }
                    }
                }
            }
        }
        color
    }
}

// --- The SVG read back as a picture -----------------------------------------------

/// An attribute's value in an element's text.
fn attribute<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = element.find(&key)? + key.len();
    let end = start + element[start..].find('"')?;
    Some(&element[start..end])
}

fn number(element: &str, name: &str) -> f64 {
    attribute(element, name).unwrap().parse().unwrap()
}

fn hex_rgb(hex: &str) -> Rgb {
    let hex = hex.strip_prefix('#').unwrap();
    let byte = |k: usize| u8::from_str_radix(&hex[2 * k..2 * k + 2], 16).unwrap();
    [byte(0), byte(1), byte(2)].map(f64::from)
}

/// An SVG gradient's stop: its offset and color.
fn stop_of(stop: &str) -> (f64, Rgb) {
    let color = hex_rgb(attribute(stop, "stop-color").unwrap());
    (number(stop, "offset"), color)
}

/// An SVG path's ring: `x,y Lx,y Lx,yZ`.
fn svg_ring(text: &str) -> Vec<P2> {
    text.trim_end_matches('Z')
        .split(" L")
        .map(|xy| {
            let (x, y) = xy.split_once(',').unwrap();
            [x.trim().parse().unwrap(), y.trim().parse().unwrap()]
        })
        .collect()
}

/// An SVG gradient: linear (its two points) or radial (its center and
/// radius).
enum SvgShape {
    Linear(P2, P2),
    Radial(P2, f64),
}

/// Where a point lies on an SVG gradient: 0 to 1.
fn svg_offset(shape: &SvgShape, q: P2) -> f64 {
    let t = match shape {
        SvgShape::Linear(a, b) => {
            let d = [b[0] - a[0], b[1] - a[1]];
            let into = (q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1];
            into / (d[0] * d[0] + d[1] * d[1])
        }
        SvgShape::Radial(c, r) => (q[0] - c[0]).hypot(q[1] - c[1]) / r,
    };
    t.clamp(0.0, 1.0)
}

/// The color of SVG stops at an offset.
fn stop_color(stops: &[(f64, Rgb)], t: f64) -> Rgb {
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if t <= b {
            let k = if b > a { (t - a) / (b - a) } else { 1.0 };
            return mix(ca, cb, k);
        }
    }
    stops[stops.len() - 1].1
}

/// An SVG gradient: its id, its shape and its stops.
type SvgGradient = (String, SvgShape, Vec<(f64, Rgb)>);

/// An SVG path: its group's clip, its rings and its fill.
type SvgPath = (Option<[P2; 2]>, Vec<Vec<P2>>, String);

/// The picture of the plotted part of an SVG of a sheet `h` high: its
/// paths' fills, each in its group's clip, over white.
fn svg_picture(svg: &str, h: f64) -> impl Fn(P2) -> Rgb {
    let mut clips: Vec<(String, [P2; 2])> = Vec::new();
    let mut gradients: Vec<SvgGradient> = Vec::new();
    let mut clip: Option<[P2; 2]> = None;
    let mut paths: Vec<SvgPath> = Vec::new();
    for line in svg.lines() {
        if line.starts_with("<clipPath ") {
            let rect = &line[line.find("<rect").unwrap()..];
            let (x, y) = (number(rect, "x"), number(rect, "y"));
            let size = [number(rect, "width"), number(rect, "height")];
            let id = attribute(line, "id").unwrap().to_string();
            clips.push((id, [[x, y], [x + size[0], y + size[1]]]));
        } else if line.starts_with("<g class=\"drafting\"") {
            clip = attribute(line, "clip-path").map(|url| {
                let id = url.trim_start_matches("url(#").trim_end_matches(')');
                clips.iter().find(|c| c.0 == id).unwrap().1
            });
        } else if let Some(open) = line.find("Gradient id=") {
            let head = &line[open..open + line[open..].find('>').unwrap()];
            let shape = if line.contains("<linearGradient") {
                let from = [number(head, "x1"), number(head, "y1")];
                let to = [number(head, "x2"), number(head, "y2")];
                SvgShape::Linear(from, to)
            } else {
                let center = [number(head, "cx"), number(head, "cy")];
                SvgShape::Radial(center, number(head, "r"))
            };
            let stops: Vec<(f64, Rgb)> = line.split("<stop").skip(1).map(stop_of).collect();
            let id = attribute(head, "id").unwrap().to_string();
            gradients.push((id, shape, stops));
        } else if line.starts_with("<path d=\"M") {
            let d = attribute(line, "d").unwrap();
            let rings: Vec<Vec<P2>> = d
                .split('M')
                .filter(|r| !r.is_empty())
                .map(svg_ring)
                .collect();
            let fill = attribute(line, "fill").unwrap().to_string();
            paths.push((clip, rings, fill));
        }
    }
    move |p: P2| {
        // In the SVG's coordinates, y down.
        let q = [p[0], h - p[1]];
        let mut color = WHITE;
        for (clip, rings, fill) in &paths {
            if clip.is_some_and(|c| !inside(q, c)) || !in_rings(rings, q) {
                continue;
            }
            color = match fill.strip_prefix("url(#") {
                None => hex_rgb(fill),
                Some(id) => {
                    let id = id.trim_end_matches(')');
                    let gradient = gradients.iter().find(|g| g.0 == id).unwrap();
                    stop_color(&gradient.2, svg_offset(&gradient.1, q))
                }
            };
        }
        color
    }
}

// --- The tests -------------------------------------------------------------------

#[test]
fn a_linear_and_a_spherical_gradient_plot_as_the_model_tab_paints_them() {
    let drawing = gradient_drawing();
    let (bytes, svg, h) = written(&drawing);
    let content = page_content(&bytes);
    // Each a mesh shading clipped to its area inside the viewport's
    // window.
    let viewport = after(&content, " re W n");
    assert!(viewport.contains("W* n\n/Sh0 sh"), "{content}");
    assert!(viewport.contains("W* n\n/Sh1 sh"), "{content}");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Shading << /Sh0 "), "{text}");
    // An SVG gradient of each kind filling its area, in the viewport's
    // clip.
    assert!(
        svg.contains("<linearGradient id=\"plot-gradient-1\""),
        "{svg}"
    );
    assert!(
        svg.contains("<radialGradient id=\"plot-gradient-2\""),
        "{svg}"
    );
    assert!(svg.contains("fill=\"url(#plot-gradient-1)\""), "{svg}");
    assert!(svg.contains("clip-path=\"url(#plot-clip-0)\""), "{svg}");
    // Both pictures the Model tab's through the window.
    let model_tab = |tab: &Tab, p: P2| tab.at(p);
    let (painted, worst) = compare(&pdf_picture(&bytes), &model_tab);
    assert!(painted > 8000, "{painted} samples in the gradients");
    assert!(worst <= 2.0, "the PDF differs by {worst} of 255");
    let (_, worst) = compare(&svg_picture(&svg, h), &model_tab);
    assert!(worst <= 1.0, "the SVG differs by {worst} of 255");
}

#[test]
fn a_monochrome_plot_draws_gradients_black() {
    let mut drawing = gradient_drawing();
    let settings = PlotSettings {
        style_table: "monochrome.ctb".to_owned(),
        ..PlotSettings::default()
    };
    let d = drawing.drafting.make_mut(Handle(1)).unwrap();
    d.tables_mut()
        .plot_settings
        .insert("P1".to_owned(), settings);
    let (bytes, svg, h) = written(&drawing);
    let content = page_content(&bytes);
    // Solid black fills: no shading, no gradient.
    assert!(!content.contains(" sh"), "{content}");
    assert!(content.contains("q 0 0 0 rg"), "{content}");
    assert!(!svg.contains("Gradient"), "{svg}");
    assert!(svg.contains("fill=\"#000000\" fill-rule"), "{svg}");
    let black = |_: &Tab, _: P2| [0.0; 3];
    let (painted, worst) = compare(&pdf_picture(&bytes), &black);
    assert!(painted > 8000, "{painted}");
    assert_eq!(worst, 0.0);
    let (_, worst) = compare(&svg_picture(&svg, h), &black);
    assert_eq!(worst, 0.0);
}
