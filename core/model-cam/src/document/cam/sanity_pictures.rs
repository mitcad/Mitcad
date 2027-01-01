// SPDX-License-Identifier: MIT
//! The Sanity Check's pictures (mitcad#8011): the stock with the work zero,
//! dimensioned, and each operation's toolpath from above and from the
//! front, as SVG images in work coordinates.
//!
//! - Rapids, plunges and cuts differ by the **kind of line** as well as by
//!   colour: rapids thin and dashed, plunges thick and dotted (a ring where
//!   one is seen from above), cuts solid.
//! - Arcs are drawn through points close enough to look round; rapids along
//!   the ways the posts write them.
//! - A line drawn already is not drawn again, so that a long surface
//!   finishing's picture stays small.
//!
//! Each is an `<img>` with its data in the page: one file to share, and the
//! application's window shows the same pictures.

use std::collections::HashSet;
use std::fmt::Write;

use super::SetupFrame;
use super::setup_sheet::{Words, esc};
use super::sheet_units::SheetUnits;
use crate::cam::engine::pattern::CopyPlace;
use crate::cam::engine::stock::rapid_legs;
use crate::cam::engine::toolpath::{Move, Toolpath, arc_sweep};

type P3 = [f64; 3];

/// A picture's size (px), and the room round what is drawn.
const WIDTH: f64 = 640.0;
const TALLEST: f64 = 360.0;
const LEFT: f64 = 150.0;
const RIGHT: f64 = 30.0;
const ABOVE: f64 = 30.0;
const BELOW: f64 = 46.0;
/// Lettering (px).
const TEXT: f64 = 12.0;

/// The way a picture looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    /// Down the work Z, X to the right and Y up.
    Top,
    /// Along the work Y, X to the right and Z up.
    Front,
}

impl View {
    fn up(self) -> usize {
        match self {
            View::Top => 1,
            View::Front => 2,
        }
    }

    fn up_name(self) -> &'static str {
        match self {
            View::Top => "Y",
            View::Front => "Z",
        }
    }

    fn of(self, p: P3) -> [f64; 2] {
        [p[0], p[self.up()]]
    }
}

/// Where the work coordinates are on a picture.
struct Canvas {
    lo: [f64; 2],
    scale: f64,
    height: f64,
    svg: String,
}

impl Canvas {
    fn new(lo: [f64; 2], hi: [f64; 2]) -> Canvas {
        let size = [(hi[0] - lo[0]).max(1e-6), (hi[1] - lo[1]).max(1e-6)];
        let scale = ((WIDTH - LEFT - RIGHT) / size[0]).min(TALLEST / size[1]);
        let height = size[1] * scale + ABOVE + BELOW;
        Canvas {
            lo,
            scale,
            height,
            svg: format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{WIDTH:.0}\" height=\"{height:.0}\" \
                 viewBox=\"0 0 {WIDTH:.0} {height:.0}\" font-family=\"sans-serif\" font-size=\"{TEXT:.0}\">\
                 <rect x=\"0\" y=\"0\" width=\"{WIDTH:.0}\" height=\"{height:.0}\" fill=\"#ffffff\"/>"
            ),
        }
    }

    fn at(&self, p: [f64; 2]) -> [f64; 2] {
        [
            LEFT + (p[0] - self.lo[0]) * self.scale,
            self.height - BELOW - (p[1] - self.lo[1]) * self.scale,
        ]
    }

    fn add(&mut self, element: &str) {
        self.svg.push_str(element);
    }

    fn line(&mut self, a: [f64; 2], b: [f64; 2], style: &str) {
        let _ = write!(
            self.svg,
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" {style}/>",
            a[0], a[1], b[0], b[1]
        );
    }

    /// `anchor`: "start", "middle" or "end".
    fn text(&mut self, at: [f64; 2], anchor: &str, words: &str) {
        let _ = write!(
            self.svg,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"{anchor}\" fill=\"#000000\">{}</text>",
            at[0],
            at[1],
            esc(words)
        );
    }

    /// The work zero with its two axes.
    fn work_zero(&mut self, view: View) {
        let o = self.at([0.0, 0.0]);
        let axis = "stroke=\"#000000\" stroke-width=\"2\"";
        self.line(o, [o[0] + 34.0, o[1]], axis);
        self.line(o, [o[0], o[1] - 34.0], axis);
        for d in [-4.0, 4.0] {
            self.line([o[0] + 34.0, o[1]], [o[0] + 27.0, o[1] + d], axis);
            self.line([o[0], o[1] - 34.0], [o[0] + d, o[1] - 27.0], axis);
        }
        self.add(&format!(
            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"2\"/>",
            o[0], o[1]
        ));
        self.text([o[0] + 38.0, o[1] - 4.0], "start", "X");
        self.text([o[0] + 5.0, o[1] - 36.0], "start", view.up_name());
    }

    /// The page's image, described by `alt`.
    fn image(mut self, alt: &str) -> String {
        self.svg.push_str("</svg>");
        format!(
            "<img src=\"data:image/svg+xml;base64,{}\" alt=\"{}\">",
            mitcad_model::internal::base64::encode(self.svg.as_bytes()),
            esc(alt)
        )
    }
}

/// The outlines of the stock on a view: one for each copy of it.
fn stock_shapes(sf: &SetupFrame, places: &[CopyPlace], view: View) -> Vec<Shape> {
    let (lo, hi) = (sf.stock_min, sf.stock_max);
    let round = view == View::Top && sf.round_bar().is_some_and(|bar| bar.axis == 2);
    places
        .iter()
        .map(|place| {
            let (sin, cos) = place.turn.to_radians().sin_cos();
            let put = |x: f64, y: f64| {
                [
                    x * cos - y * sin + place.shift[0],
                    x * sin + y * cos + place.shift[1],
                ]
            };
            let corners = [
                put(lo[0], lo[1]),
                put(hi[0], lo[1]),
                put(hi[0], hi[1]),
                put(lo[0], hi[1]),
            ];
            match view {
                View::Top if round => Shape::Circle(
                    put((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0),
                    (hi[0] - lo[0]) / 2.0,
                ),
                View::Top => Shape::Outline(corners),
                View::Front => {
                    let x0 = corners.iter().map(|c| c[0]).fold(f64::INFINITY, f64::min);
                    let x1 = corners
                        .iter()
                        .map(|c| c[0])
                        .fold(f64::NEG_INFINITY, f64::max);
                    Shape::Outline([[x0, lo[2]], [x1, lo[2]], [x1, hi[2]], [x0, hi[2]]])
                }
            }
        })
        .collect()
}

enum Shape {
    Outline([[f64; 2]; 4]),
    Circle([f64; 2], f64),
}

impl Shape {
    fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        match self {
            Shape::Circle(c, r) => ([c[0] - r, c[1] - r], [c[0] + r, c[1] + r]),
            Shape::Outline(corners) => corners.iter().fold(
                ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
                |(lo, hi), c| {
                    (
                        [lo[0].min(c[0]), lo[1].min(c[1])],
                        [hi[0].max(c[0]), hi[1].max(c[1])],
                    )
                },
            ),
        }
    }

    fn draw(&self, canvas: &mut Canvas) {
        let style = "fill=\"#eeeeee\" stroke=\"#555555\" stroke-width=\"1.5\"";
        let element = match self {
            Shape::Circle(c, r) => {
                let at = canvas.at(*c);
                format!(
                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" {style}/>",
                    at[0],
                    at[1],
                    r * canvas.scale
                )
            }
            Shape::Outline(corners) => {
                let points: Vec<String> = corners
                    .iter()
                    .map(|c| canvas.at(*c))
                    .map(|p| format!("{:.1},{:.1}", p[0], p[1]))
                    .collect();
                format!("<polygon points=\"{}\" {style}/>", points.join(" "))
            }
        };
        canvas.add(&element);
    }
}

/// The extent of `shapes` and the work zero.
fn extent(shapes: &[Shape]) -> ([f64; 2], [f64; 2]) {
    shapes
        .iter()
        .map(Shape::bounds)
        .fold(([0.0; 2], [0.0; 2]), |(lo, hi), (a, b)| {
            (
                [lo[0].min(a[0]), lo[1].min(a[1])],
                [hi[0].max(b[0]), hi[1].max(b[1])],
            )
        })
}

/// The stock with the work zero: its sizes, and where its sides are from
/// the work zero, signed.
pub(super) fn stock_picture(
    sf: &SetupFrame,
    view: View,
    units: SheetUnits,
    w: &Words<'_>,
) -> String {
    let shapes = stock_shapes(sf, &[CopyPlace::default()], view);
    let (lo, hi) = extent(&shapes);
    let mut canvas = Canvas::new(lo, hi);
    for shape in &shapes {
        shape.draw(&mut canvas);
    }
    let up = view.up();
    let (min, max) = (view.of(sf.stock_min), view.of(sf.stock_max));
    let (a, b) = (canvas.at(min), canvas.at(max));
    let thin = "stroke=\"#555555\" stroke-width=\"1\"";
    // Across: the sides' X at the ends of a line under the stock, the size
    // in its middle.
    let y = canvas.height - BELOW + 14.0;
    canvas.line([a[0], y], [b[0], y], thin);
    for x in [a[0], b[0]] {
        canvas.line([x, y - 5.0], [x, y + 5.0], thin);
    }
    canvas.text(
        [a[0], y + 22.0],
        "middle",
        &format!("X {}", units.number(min[0])),
    );
    canvas.text(
        [b[0], y + 22.0],
        "middle",
        &format!("X {}", units.number(max[0])),
    );
    let size = units.length(sf.stock_max[0] - sf.stock_min[0]);
    canvas.text([(a[0] + b[0]) / 2.0, y + 14.0], "middle", &size);
    // Up: the same beside it.
    let x = LEFT - 14.0;
    canvas.line([x, a[1]], [x, b[1]], thin);
    for y in [a[1], b[1]] {
        canvas.line([x - 5.0, y], [x + 5.0, y], thin);
    }
    let name = view.up_name();
    canvas.text(
        [x - 8.0, a[1] + 12.0],
        "end",
        &format!("{name} {}", units.number(min[1])),
    );
    canvas.text(
        [x - 8.0, b[1] - 3.0],
        "end",
        &format!("{name} {}", units.number(max[1])),
    );
    let size = units.length(sf.stock_max[up] - sf.stock_min[up]);
    canvas.text([4.0, (a[1] + b[1]) / 2.0 + 4.0], "start", &size);
    canvas.work_zero(view);
    canvas.image(&w.t(match view {
        View::Top => "Stock from above",
        View::Front => "Stock from the front",
    }))
}

/// A toolpath to draw, and where the tool is before its first move.
pub(super) struct Drawn<'a> {
    pub from: P3,
    pub path: &'a Toolpath,
}

/// The lines of one kind, each once.
#[derive(Default)]
struct Lines {
    seen: HashSet<[i32; 4]>,
    rings: HashSet<[i32; 2]>,
    d: String,
    end: Option<[i32; 2]>,
}

impl Lines {
    /// A line between two places of the picture, to half a pixel.
    fn add(&mut self, a: [f64; 2], b: [f64; 2]) {
        let half = |p: [f64; 2]| [(p[0] * 2.0).round() as i32, (p[1] * 2.0).round() as i32];
        let (a, b) = (half(a), half(b));
        if a == b {
            return;
        }
        let key = if a < b {
            [a[0], a[1], b[0], b[1]]
        } else {
            [b[0], b[1], a[0], a[1]]
        };
        if !self.seen.insert(key) {
            return;
        }
        let px = |v: i32| f64::from(v) / 2.0;
        if self.end != Some(a) {
            let _ = write!(self.d, "M{} {}", px(a[0]), px(a[1]));
        }
        let _ = write!(self.d, "L{} {}", px(b[0]), px(b[1]));
        self.end = Some(b);
    }

    fn draw(&self, canvas: &mut Canvas, style: &str) {
        if !self.d.is_empty() {
            canvas.add(&format!("<path d=\"{}\" fill=\"none\" {style}/>", self.d));
        }
    }
}

/// An arc's points after its start, close enough together to look round.
fn arc_points(from: P3, to: P3, center: [f64; 2], ccw: bool, scale: f64) -> Vec<P3> {
    let sweep = arc_sweep([from[0], from[1]], [to[0], to[1]], center, ccw);
    let r = (from[0] - center[0]).hypot(from[1] - center[1]);
    let start = (from[1] - center[1]).atan2(from[0] - center[0]);
    // A quarter of a pixel off the circle at most.
    let step = (2.0 * (1.0 - (0.25 / (r * scale)).min(1.0)).acos()).clamp(0.02, 0.6);
    let n = (sweep.abs() / step).ceil().max(1.0) as usize;
    (1..=n)
        .map(|k| {
            if k == n {
                return to;
            }
            let t = k as f64 / n as f64;
            let a = start + sweep * t;
            [
                center[0] + r * a.cos(),
                center[1] + r * a.sin(),
                from[2] + (to[2] - from[2]) * t,
            ]
        })
        .collect()
}

/// An operation's toolpaths (one, or one for each copy) with the stock's
/// outlines; from the front with a scale of Z beside them.
pub(super) fn path_picture(
    sf: &SetupFrame,
    places: &[CopyPlace],
    paths: &[Drawn<'_>],
    view: View,
    units: SheetUnits,
    w: &Words<'_>,
) -> String {
    let shapes = stock_shapes(sf, places, view);
    let (mut lo, mut hi) = extent(&shapes);
    let mut lowest = f64::INFINITY;
    let mut widen = |p: P3| {
        let q = view.of(p);
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    };
    for drawn in paths {
        widen(drawn.from);
        if let Some((a, b)) = drawn.path.bounds() {
            widen(a);
            widen(b);
            lowest = lowest.min(a[2]);
        }
    }
    let mut canvas = Canvas::new(lo, hi);
    for shape in &shapes {
        shape.draw(&mut canvas);
    }
    let (mut rapids, mut plunges, mut cuts) =
        (Lines::default(), Lines::default(), Lines::default());
    for drawn in paths {
        let mut at = drawn.from;
        for m in &drawn.path.moves {
            let to = m.to();
            let px = |p: P3| canvas.at(view.of(p));
            match *m {
                Move::Rapid { .. } => {
                    for (a, b) in rapid_legs(at, to) {
                        rapids.add(px(a), px(b));
                    }
                }
                Move::Line { .. } if is_plunge(at, m) => {
                    if view == View::Top {
                        let p = px(to);
                        let ring = [p[0].round() as i32, p[1].round() as i32];
                        plunges.rings.insert(ring);
                    } else {
                        plunges.add(px(at), px(to));
                    }
                }
                Move::Line { .. } => cuts.add(px(at), px(to)),
                Move::Arc { center, ccw, .. } => {
                    let mut before = at;
                    for p in arc_points(at, to, center, ccw, canvas.scale) {
                        cuts.add(px(before), px(p));
                        before = p;
                    }
                }
            }
            at = to;
        }
    }
    cuts.draw(&mut canvas, "stroke=\"#0050a0\" stroke-width=\"1.5\"");
    rapids.draw(
        &mut canvas,
        "stroke=\"#b05000\" stroke-width=\"1\" stroke-dasharray=\"7 4\"",
    );
    plunges.draw(
        &mut canvas,
        "stroke=\"#b00020\" stroke-width=\"3.5\" stroke-dasharray=\"2 2\"",
    );
    let mut rings: Vec<[i32; 2]> = plunges.rings.iter().copied().collect();
    rings.sort_unstable();
    for [x, y] in rings {
        canvas.add(&format!(
            "<circle cx=\"{x}\" cy=\"{y}\" r=\"5\" fill=\"none\" stroke=\"#b00020\" stroke-width=\"2\"/>"
        ));
    }
    if view == View::Front {
        depth_scale(&mut canvas, sf, lowest, units);
    }
    canvas.work_zero(view);
    canvas.image(&w.t(match view {
        View::Top => "Toolpath from above",
        View::Front => "Toolpath from the front",
    }))
}

/// The Z of the deepest cut, the stock's top and bottom and the work zero
/// at the left; one that has no room beside an earlier one is left out.
fn depth_scale(canvas: &mut Canvas, sf: &SetupFrame, lowest: f64, units: SheetUnits) {
    let x = LEFT - 14.0;
    let mut taken: Vec<f64> = Vec::new();
    let thin = "stroke=\"#555555\" stroke-width=\"1\"";
    for z in [lowest, sf.stock_max[2], sf.stock_min[2], 0.0] {
        if !z.is_finite() {
            continue;
        }
        let y = canvas.at([canvas.lo[0], z])[1];
        if taken.iter().any(|t| (t - y).abs() < TEXT) {
            continue;
        }
        taken.push(y);
        canvas.line([x - 5.0, y], [x + 5.0, y], thin);
        canvas.text([x - 8.0, y + 4.0], "end", &format!("Z {}", units.length(z)));
    }
    let ends = taken
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| {
            (a.min(*y), b.max(*y))
        });
    if ends.0 < ends.1 {
        canvas.line([x, ends.0], [x, ends.1], thin);
    }
}

/// Whether a move goes straight down at a feed.
pub(super) fn is_plunge(from: P3, m: &Move) -> bool {
    use crate::cam::engine::timeline::{MoveKind, kind_of};
    kind_of(Some(from), m) == MoveKind::Plunge
}
